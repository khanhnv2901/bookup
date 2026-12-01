//! Sổ từ vựng chung cho cả thư viện (`<root>/vocab.json`) và lịch ôn tập (SM-2 rút gọn).
//!
//! - Dữ liệu là JSON đọc được, ghi atomic, nằm trong thư mục thư viện nên di chuyển thư viện là mang theo.
//! - Không có gì tự gửi lên mạng: chỉ [`lookup`] gọi dịch vụ dịch, và UI chỉ gọi khi người dùng bấm "Lưu từ".
//! - Mọi trường mới dùng `#[serde(default)]` để đọc được file cũ.

use crate::library::{read_json, write_json, Library};
use crate::translate::Translator;
use anyhow::{bail, Result};
use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

pub const MAX_EXAMPLES: usize = 5;
const MAX_TERM_CHARS: usize = 100;
const MAX_SENTENCE_CHARS: usize = 300;
const EASE_MIN: f32 = 1.3;
const EASE_MAX: f32 = 3.0;
/// Từ có khoảng cách ôn từ ngần này ngày trở lên được tính là "đã thuộc".
pub const LEARNED_DAYS: f32 = 21.0;

/// Khóa chung cho mọi lần đọc-sửa-ghi `vocab.json` trong tiến trình (lệnh Tauri chạy song song).
static LOCK: Mutex<()> = Mutex::new(());

fn default_ease() -> f32 {
    2.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct VocabExample {
    /// Câu chứa từ (cắt theo dấu câu quanh vùng chọn, tối đa ~300 ký tự).
    #[serde(default)]
    pub sentence: String,
    /// Bản dịch (đoạn tương ứng) nếu bản dịch của sách đã có sẵn; không gọi mạng thêm.
    #[serde(default)]
    pub translation: String,
    #[serde(default)]
    pub book_id: String,
    #[serde(default)]
    pub book_title: String,
    #[serde(default)]
    pub chapter: usize,
    #[serde(default)]
    pub paragraph: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VocabEntry {
    #[serde(default)]
    pub id: String,
    /// Như người dùng bôi đen, đã trim; so trùng theo (lang, term.to_lowercase()).
    pub term: String,
    #[serde(default)]
    pub lang: String,
    /// Nghĩa ngắn bằng ngôn ngữ đích. Trống khi chưa tra / không có mạng (người dùng tự gõ).
    #[serde(default)]
    pub meaning: String,
    /// Từ loại, phiên âm, giải thích trong ngữ cảnh (chỉ khi dùng LLM).
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub examples: Vec<VocabExample>,
    #[serde(default)]
    pub created_at: String,
    /// RFC 3339; từ mới lưu = ngay bây giờ.
    #[serde(default)]
    pub due: String,
    #[serde(default)]
    pub interval_days: f32,
    #[serde(default = "default_ease")]
    pub ease: f32,
    #[serde(default)]
    pub reps: u32,
    #[serde(default)]
    pub lapses: u32,
    /// "Đã thuộc, không ôn nữa".
    #[serde(default)]
    pub suspended: bool,
}

impl VocabEntry {
    /// Từ mới: đến hạn ngay, chưa có nghĩa. `id` để trống, `add_or_merge` sẽ cấp.
    pub fn new(term: &str, lang: &str, now: DateTime<Local>) -> Self {
        Self {
            id: String::new(),
            term: clean_term(term),
            lang: crate::text::lang_base(lang),
            meaning: String::new(),
            detail: String::new(),
            examples: Vec::new(),
            created_at: now.to_rfc3339(),
            due: now.to_rfc3339(),
            interval_days: 0.0,
            ease: default_ease(),
            reps: 0,
            lapses: 0,
            suspended: false,
        }
    }

    fn key(&self) -> (String, String) {
        (self.lang.clone(), self.term.to_lowercase())
    }

    /// Đã thuộc theo thống kê (khoảng ôn ≥ 21 ngày) hoặc được đánh dấu bỏ qua.
    pub fn is_learned(&self) -> bool {
        self.interval_days >= LEARNED_DAYS
    }
}

fn clean_term(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TERM_CHARS).collect()
}

fn clip(s: &str, max: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        t
    } else {
        let mut o: String = t.chars().take(max.saturating_sub(1)).collect();
        o.push('…');
        o
    }
}

// ---------- lịch ôn ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Forgot,
    Hard,
    Good,
    Easy,
}

impl Grade {
    pub const ALL: [Grade; 4] = [Grade::Forgot, Grade::Hard, Grade::Good, Grade::Easy];

    /// 1 = Quên, 2 = Khó, 3 = Nhớ, 4 = Dễ (khớp phím 1–4 trên giao diện).
    pub fn from_index(n: u8) -> Option<Self> {
        match n {
            1 => Some(Grade::Forgot),
            2 => Some(Grade::Hard),
            3 => Some(Grade::Good),
            4 => Some(Grade::Easy),
            _ => None,
        }
    }
}

/// Hàm thuần: bản ghi sau khi ôn với mức `grade` tại thời điểm `now`.
/// - Quên: khoảng ôn về 0, ôn lại sau 10 phút, `lapses += 1`, `ease -= 0.2`.
/// - Khó: `interval = max(1, interval × 1.2)`, `ease -= 0.15`.
/// - Nhớ: `interval = 1` nếu mới, ngược lại `interval × ease`.
/// - Dễ: `interval = 3` nếu mới, ngược lại `interval × ease × 1.3`; `ease += 0.15`.
///
/// Khoảng ôn mới luôn tính theo `ease` **trước** khi đổi; `ease` kẹp trong [1.3, 3.0].
pub fn schedule(e: &VocabEntry, grade: Grade, now: DateTime<Local>) -> VocabEntry {
    let mut n = e.clone();
    let old_ease = e.ease.clamp(EASE_MIN, EASE_MAX);
    let i = e.interval_days.max(0.0);
    match grade {
        Grade::Forgot => {
            n.interval_days = 0.0;
            n.lapses += 1;
            n.reps = 0;
            n.ease = old_ease - 0.2;
            n.due = (now + Duration::minutes(10)).to_rfc3339();
        }
        Grade::Hard => {
            n.interval_days = (i * 1.2).max(1.0);
            n.reps += 1;
            n.ease = old_ease - 0.15;
        }
        Grade::Good => {
            n.interval_days = if i == 0.0 { 1.0 } else { i * old_ease };
            n.reps += 1;
            n.ease = old_ease;
        }
        Grade::Easy => {
            n.interval_days = if i == 0.0 { 3.0 } else { i * old_ease * 1.3 };
            n.reps += 1;
            n.ease = old_ease + 0.15;
        }
    }
    n.ease = n.ease.clamp(EASE_MIN, EASE_MAX);
    if grade != Grade::Forgot {
        n.due = (now + Duration::seconds((n.interval_days * 86_400.0) as i64)).to_rfc3339();
    }
    n
}

/// Khoảng thời gian (ngày) tới lần ôn sau cho từng mức Quên / Khó / Nhớ / Dễ, để ghi lên nút.
pub fn preview_days(e: &VocabEntry, now: DateTime<Local>) -> [f32; 4] {
    Grade::ALL.map(|g| {
        let n = schedule(e, g, now);
        let due = DateTime::parse_from_rfc3339(&n.due).map(|d| d.with_timezone(&Local)).unwrap_or(now);
        (due - now).num_seconds().max(0) as f32 / 86_400.0
    })
}

fn is_due(e: &VocabEntry, now: DateTime<Local>) -> bool {
    if e.suspended {
        return false;
    }
    match DateTime::parse_from_rfc3339(&e.due) {
        Ok(d) => d <= now,
        Err(_) => true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VocabStats {
    pub total: usize,
    pub due: usize,
    /// Khoảng ôn ≥ 21 ngày.
    pub learned: usize,
    pub suspended: usize,
}

// ---------- lưu trữ ----------

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string().chars().take(12).collect()
}

fn sanitize(e: &mut VocabEntry) -> Result<()> {
    e.term = clean_term(&e.term);
    if e.term.is_empty() {
        bail!("Từ trống.");
    }
    e.lang = crate::text::lang_base(&e.lang);
    if e.lang.is_empty() {
        e.lang = "en".into();
    }
    e.meaning = clip(&e.meaning, 500);
    e.detail = e.detail.trim().chars().take(2000).collect();
    for x in &mut e.examples {
        x.sentence = clip(&x.sentence, MAX_SENTENCE_CHARS);
        x.translation = clip(&x.translation, 600);
    }
    e.examples.retain(|x| !x.sentence.is_empty());
    e.examples.truncate(MAX_EXAMPLES);
    e.ease = e.ease.clamp(EASE_MIN, EASE_MAX);
    e.interval_days = e.interval_days.max(0.0);
    Ok(())
}

fn same_example(a: &VocabExample, b: &VocabExample) -> bool {
    a.sentence == b.sentence
        || (a.book_id == b.book_id && a.chapter == b.chapter && a.paragraph == b.paragraph && !a.book_id.is_empty())
}

impl Library {
    fn vocab_file(&self) -> std::path::PathBuf {
        self.root().join("vocab.json")
    }

    /// Toàn bộ sổ, mới nhất trước. Chưa có file → rỗng. File hỏng → lỗi (không ghi đè để khỏi mất dữ liệu).
    pub fn load_vocab(&self) -> Result<Vec<VocabEntry>> {
        let path = self.vocab_file();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let mut v: Vec<VocabEntry> = read_json(&path).map_err(|e| {
            anyhow::anyhow!(
                "Không đọc được sổ từ vựng ({}). File giữ nguyên, hãy kiểm tra hoặc xóa nó.\nchi tiết: {e}",
                path.display()
            )
        })?;
        v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(v)
    }

    fn save_vocab(&self, v: &[VocabEntry]) -> Result<()> {
        let path = self.vocab_file();
        if v.is_empty() {
            let _ = std::fs::remove_file(&path);
            Ok(())
        } else {
            write_json(&path, &v)
        }
    }

    /// Thêm từ; trùng (lang, term không phân biệt hoa thường) thì gộp: thêm ví dụ mới (không trùng, tối đa 5),
    /// giữ nghĩa/detail cũ nếu bản mới rỗng, còn bản mới có nghĩa thì chỉ điền vào chỗ trống. Trả (bản ghi, đã có từ trước).
    pub fn vocab_add_or_merge(&self, mut entry: VocabEntry) -> Result<(VocabEntry, bool)> {
        sanitize(&mut entry)?;
        let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = self.load_vocab()?;
        if let Some(old) = all.iter_mut().find(|o| o.key() == entry.key()) {
            for x in entry.examples {
                if old.examples.len() < MAX_EXAMPLES && !old.examples.iter().any(|o| same_example(o, &x)) {
                    old.examples.push(x);
                }
            }
            if old.meaning.trim().is_empty() {
                old.meaning = entry.meaning;
            }
            if old.detail.trim().is_empty() {
                old.detail = entry.detail;
            }
            let merged = old.clone();
            self.save_vocab(&all)?;
            return Ok((merged, true));
        }
        if entry.id.is_empty() || all.iter().any(|o| o.id == entry.id) {
            entry.id = new_id();
        }
        if entry.created_at.is_empty() {
            entry.created_at = Local::now().to_rfc3339();
        }
        if entry.due.is_empty() {
            entry.due = entry.created_at.clone();
        }
        all.push(entry.clone());
        self.save_vocab(&all)?;
        Ok((entry, false))
    }

    /// Ghi đè một bản ghi theo `id` (sửa nghĩa, đánh dấu đã thuộc…). `created_at` và lịch ôn lấy từ `entry`.
    pub fn vocab_update(&self, mut entry: VocabEntry) -> Result<VocabEntry> {
        sanitize(&mut entry)?;
        let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = self.load_vocab()?;
        let Some(slot) = all.iter_mut().find(|o| o.id == entry.id) else { bail!("Không tìm thấy từ này trong sổ.") };
        entry.created_at = slot.created_at.clone();
        *slot = entry.clone();
        self.save_vocab(&all)?;
        Ok(entry)
    }

    pub fn vocab_delete(&self, id: &str) -> Result<()> {
        let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = self.load_vocab()?;
        all.retain(|o| o.id != id);
        self.save_vocab(&all)
    }

    /// Từ đến hạn ôn (không tính từ đã thuộc), cái đến hạn sớm nhất trước.
    pub fn vocab_due(&self, now: DateTime<Local>) -> Result<Vec<VocabEntry>> {
        let mut v: Vec<VocabEntry> = self.load_vocab()?.into_iter().filter(|e| is_due(e, now)).collect();
        v.sort_by(|a, b| a.due.cmp(&b.due));
        Ok(v)
    }

    /// Ghi nhận một lần ôn; trả bản ghi mới.
    pub fn vocab_review(&self, id: &str, grade: Grade, now: DateTime<Local>) -> Result<VocabEntry> {
        let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = self.load_vocab()?;
        let Some(slot) = all.iter_mut().find(|o| o.id == id) else { bail!("Không tìm thấy từ này trong sổ.") };
        *slot = schedule(slot, grade, now);
        let out = slot.clone();
        self.save_vocab(&all)?;
        Ok(out)
    }

    pub fn vocab_stats(&self, now: DateTime<Local>) -> Result<VocabStats> {
        let all = self.load_vocab()?;
        Ok(VocabStats {
            total: all.len(),
            due: all.iter().filter(|e| is_due(e, now)).count(),
            learned: all.iter().filter(|e| e.is_learned()).count(),
            suspended: all.iter().filter(|e| e.suspended).count(),
        })
    }
}

// ---------- tra nghĩa ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LookupResult {
    pub meaning: String,
    pub detail: String,
}

/// Tra nghĩa `term` (xuất hiện trong `sentence`) theo chiều `from` → `to`. Chỉ gọi mạng khi dịch vụ đã chọn là online.
pub async fn lookup(translator: &Translator, term: &str, sentence: &str, from: &str, to: &str) -> Result<LookupResult> {
    let t = translator.clone().with_langs(Some(from), to);
    let (meaning, detail) = t.lookup_term(&clean_term(term), &clip(sentence, MAX_SENTENCE_CHARS)).await?;
    Ok(LookupResult { meaning: clip(&meaning, 500), detail: detail.trim().to_string() })
}

// ---------- xuất ----------

/// Ô CSV an toàn cho bảng tính: ô bắt đầu bằng `=`, `+`, `-`, `@`, tab hoặc CR sẽ bị Excel/Sheets hiểu là công thức
/// (CSV formula injection), nên thêm `'` phía trước để thành chữ thường.
fn csv_field(s: &str) -> String {
    let guarded;
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        guarded = format!("'{s}");
        guarded.as_str()
    } else {
        s
    };
    if s.contains(['"', ',', '\n', '\r', ';']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// CSV UTF-8 (có BOM để Excel đọc đúng tiếng Việt): term, meaning, detail, example, translation, book.
pub fn vocab_csv(entries: &[VocabEntry]) -> String {
    let mut out = String::from("\u{feff}term,meaning,detail,example,translation,book\r\n");
    for e in entries {
        let ex = e.examples.first();
        let row = [
            e.term.as_str(),
            e.meaning.as_str(),
            e.detail.as_str(),
            ex.map(|x| x.sentence.as_str()).unwrap_or(""),
            ex.map(|x| x.translation.as_str()).unwrap_or(""),
            ex.map(|x| x.book_title.as_str()).unwrap_or(""),
        ];
        out.push_str(&row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn bold_term(sentence: &str, term: &str) -> String {
    let s = html_escape(sentence);
    let t = html_escape(term);
    match regex::Regex::new(&format!("(?i){}", regex::escape(&t))) {
        Ok(re) if !t.is_empty() => re.replace(&s, |c: &regex::Captures| format!("<b>{}</b>", &c[0])).into_owned(),
        _ => s,
    }
}

/// Văn bản nhập được vào Anki ("Text files"): `#separator:tab`, `#html:true`, mỗi dòng một thẻ (mặt trước ⇥ mặt sau).
/// Mặt trước: từ + câu ví dụ có từ in đậm. Mặt sau: nghĩa + detail + bản dịch câu.
pub fn vocab_anki_tsv(entries: &[VocabEntry]) -> String {
    let mut out = String::from("#separator:tab\n#html:true\n#deck:BookUp\n");
    for e in entries {
        let ex = e.examples.first();
        let mut front = format!("<b>{}</b>", html_escape(&e.term));
        if let Some(x) = ex {
            front.push_str(&format!("<br>{}", bold_term(&x.sentence, &e.term)));
        }
        let mut back: Vec<String> = Vec::new();
        if !e.meaning.is_empty() {
            back.push(html_escape(&e.meaning));
        }
        if !e.detail.is_empty() {
            back.push(html_escape(&e.detail));
        }
        if let Some(x) = ex.filter(|x| !x.translation.is_empty()) {
            back.push(format!("<i>{}</i>", html_escape(&x.translation)));
        }
        let cell = |s: &str| s.replace(['\t', '\r'], " ").replace('\n', "<br>");
        out.push_str(&format!("{}\t{}\n", cell(&front), cell(&back.join("<br>"))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_field_chan_cong_thuc() {
        for s in ["=1+1", "+cmd", "-2", "@SUM(A1)", "\tx", "\rx"] {
            assert!(csv_field(s).trim_matches('"').starts_with('\''), "{s:?} -> {:?}", csv_field(s));
        }
        assert_eq!(csv_field("=A1"), "'=A1");
        assert_eq!(csv_field("bình thường"), "bình thường");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
    }
    use chrono::TimeZone;

    fn t0() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap()
    }

    fn entry(term: &str) -> VocabEntry {
        VocabEntry::new(term, "en", t0())
    }

    fn due_in(e: &VocabEntry) -> Duration {
        DateTime::parse_from_rfc3339(&e.due).unwrap().with_timezone(&Local) - t0()
    }

    #[test]
    fn the_moi_den_han_ngay() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        lib.vocab_add_or_merge(entry("resilient")).unwrap();
        assert_eq!(lib.vocab_due(t0()).unwrap().len(), 1);
        assert_eq!(lib.vocab_stats(t0()).unwrap(), VocabStats { total: 1, due: 1, learned: 0, suspended: 0 });
    }

    #[test]
    fn schedule_quen() {
        let mut e = entry("a");
        e.interval_days = 10.0;
        e.reps = 4;
        let n = schedule(&e, Grade::Forgot, t0());
        assert_eq!(n.interval_days, 0.0);
        assert_eq!(n.lapses, 1);
        assert_eq!(n.reps, 0);
        assert!((n.ease - 2.3).abs() < 1e-6);
        assert_eq!(due_in(&n), Duration::minutes(10));
    }

    #[test]
    fn schedule_kho() {
        let mut e = entry("a");
        let n = schedule(&e, Grade::Hard, t0());
        assert_eq!(n.interval_days, 1.0); // mới: max(1, 0)
        assert!((n.ease - 2.35).abs() < 1e-6);
        e.interval_days = 10.0;
        let n = schedule(&e, Grade::Hard, t0());
        assert!((n.interval_days - 12.0).abs() < 1e-5);
        assert_eq!(due_in(&n), Duration::seconds(12 * 86_400));
    }

    #[test]
    fn schedule_nho() {
        let mut e = entry("a");
        let n = schedule(&e, Grade::Good, t0());
        assert_eq!(n.interval_days, 1.0);
        assert_eq!(n.ease, 2.5);
        assert_eq!(n.reps, 1);
        e.interval_days = 4.0;
        assert!((schedule(&e, Grade::Good, t0()).interval_days - 10.0).abs() < 1e-5);
    }

    #[test]
    fn schedule_de() {
        let mut e = entry("a");
        let n = schedule(&e, Grade::Easy, t0());
        assert_eq!(n.interval_days, 3.0);
        assert!((n.ease - 2.65).abs() < 1e-6);
        e.interval_days = 4.0; // 4 × 2.5 × 1.3 = 13 (tính theo ease cũ)
        assert!((schedule(&e, Grade::Easy, t0()).interval_days - 13.0).abs() < 1e-4);
    }

    #[test]
    fn schedule_kep_ease() {
        let mut e = entry("a");
        e.ease = 1.35;
        assert_eq!(schedule(&e, Grade::Forgot, t0()).ease, EASE_MIN);
        e.ease = 2.95;
        assert_eq!(schedule(&e, Grade::Easy, t0()).ease, EASE_MAX);
        e.ease = 9.0; // dữ liệu hỏng: kẹp lại trước khi tính
        let n = schedule(&e, Grade::Good, t0());
        assert!(n.ease <= EASE_MAX);
        e.ease = 0.1;
        assert!(schedule(&e, Grade::Hard, t0()).ease >= EASE_MIN);
    }

    #[test]
    fn preview_cho_the_moi() {
        let p = preview_days(&entry("a"), t0());
        assert!((p[0] - 10.0 / 1440.0).abs() < 1e-5);
        assert_eq!((p[1], p[2], p[3]), (1.0, 1.0, 3.0));
    }

    fn ex(sentence: &str, book: &str, para: usize) -> VocabExample {
        VocabExample {
            sentence: sentence.into(),
            translation: String::new(),
            book_id: book.into(),
            book_title: book.into(),
            chapter: 0,
            paragraph: para,
        }
    }

    #[test]
    fn gop_cung_tu_khong_nhan_doi() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let mut a = entry("Resilient");
        a.examples.push(ex("She was resilient.", "b1", 1));
        a.meaning = "kiên cường".into();
        let (a, existed) = lib.vocab_add_or_merge(a).unwrap();
        assert!(!existed && a.id.len() == 12);
        let mut b = entry("resilient");
        b.examples.push(ex("A resilient plant.", "b2", 3));
        b.examples.push(ex("She was resilient.", "b1", 1)); // trùng câu: bỏ
        let (m, existed) = lib.vocab_add_or_merge(b).unwrap();
        assert!(existed);
        assert_eq!(m.id, a.id);
        assert_eq!(m.meaning, "kiên cường"); // giữ nghĩa cũ khi nghĩa mới rỗng
        assert_eq!(m.examples.len(), 2);
        assert_eq!(lib.load_vocab().unwrap().len(), 1);
        // ngôn ngữ khác thì là từ khác
        let mut fr = VocabEntry::new("resilient", "fr", t0());
        fr.meaning = "x".into();
        assert!(!lib.vocab_add_or_merge(fr).unwrap().1);
        assert_eq!(lib.load_vocab().unwrap().len(), 2);
    }

    #[test]
    fn toi_da_5_vi_du() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        for i in 0..8 {
            let mut e = entry("run");
            e.examples.push(ex(&format!("Câu số {i}."), "b", i));
            lib.vocab_add_or_merge(e).unwrap();
        }
        assert_eq!(lib.load_vocab().unwrap()[0].examples.len(), MAX_EXAMPLES);
    }

    #[test]
    fn sua_xoa_on_va_thong_ke() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let (a, _) = lib.vocab_add_or_merge(entry("alpha")).unwrap();
        let (b, _) = lib.vocab_add_or_merge(entry("beta")).unwrap();
        let mut a2 = a.clone();
        a2.meaning = "  đầu tiên ".into();
        assert_eq!(lib.vocab_update(a2).unwrap().meaning, "đầu tiên");
        let r = lib.vocab_review(&a.id, Grade::Easy, t0()).unwrap();
        assert_eq!(r.interval_days, 3.0);
        assert_eq!(lib.vocab_due(t0()).unwrap().len(), 1); // chỉ còn beta
        assert!(lib.vocab_review("nope", Grade::Good, t0()).is_err());
        let mut b2 = b.clone();
        b2.suspended = true;
        lib.vocab_update(b2).unwrap();
        assert_eq!(lib.vocab_due(t0()).unwrap().len(), 0);
        let st = lib.vocab_stats(t0()).unwrap();
        assert_eq!((st.total, st.due, st.suspended, st.learned), (2, 0, 1, 0));
        lib.vocab_delete(&a.id).unwrap();
        lib.vocab_delete(&b.id).unwrap();
        assert!(!dir.path().join("vocab.json").exists(), "sổ rỗng thì xóa file");
    }

    #[test]
    fn doc_file_cu_thieu_truong_va_khong_ghi_de_file_hong() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        std::fs::write(dir.path().join("vocab.json"), r#"[{"id":"x1","term":"old"}]"#).unwrap();
        let v = lib.load_vocab().unwrap();
        assert_eq!((v[0].ease, v[0].interval_days, v[0].suspended), (2.5, 0.0, false));
        std::fs::write(dir.path().join("vocab.json"), "{hỏng").unwrap();
        assert!(lib.vocab_add_or_merge(entry("new")).is_err());
        assert_eq!(std::fs::read_to_string(dir.path().join("vocab.json")).unwrap(), "{hỏng");
    }

    #[test]
    fn di_chuyen_thu_vien_mang_theo_vocab() {
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("a"), d.path().join("b"));
        let lib = Library::open(&from).unwrap();
        lib.vocab_add_or_merge(entry("carry")).unwrap();
        crate::library::move_library(&from, &to, &d.path().join("default"), &|_| {}, &std::sync::atomic::AtomicBool::new(false))
            .unwrap();
        assert_eq!(Library::open(&to).unwrap().load_vocab().unwrap().len(), 1);
    }

    #[test]
    fn xuat_csv() {
        let mut e = entry("well, done");
        e.meaning = "tốt \"lắm\"".into();
        e.examples.push(ex("Well, done!", "Sách A", 0));
        let csv = vocab_csv(&[e]);
        assert!(csv.starts_with("\u{feff}term,meaning,detail,example,translation,book\r\n"));
        assert!(csv.contains("\"well, done\",\"tốt \"\"lắm\"\"\",,\"Well, done!\",,Sách A\r\n"), "{csv}");
    }

    #[test]
    fn xuat_anki_dung_dinh_dang() {
        let mut e = entry("Resilient");
        e.meaning = "kiên cường".into();
        e.detail = "adj.\n/rɪˈzɪliənt/".into();
        let mut x = ex("She is <very> resilient\tand strong.", "A", 0);
        x.translation = "Cô ấy rất kiên cường.".into();
        e.examples.push(x);
        let tsv = vocab_anki_tsv(&[e, entry("bare")]);
        let lines: Vec<&str> = tsv.lines().collect();
        assert_eq!(&lines[..2], ["#separator:tab", "#html:true"]);
        let cols: Vec<&str> = lines[3].split('\t').collect();
        assert_eq!(cols.len(), 2, "{tsv}");
        assert_eq!(cols[0], "<b>Resilient</b><br>She is &lt;very&gt; <b>resilient</b> and strong.");
        assert_eq!(cols[1], "kiên cường<br>adj.<br>/rɪˈzɪliənt/<br><i>Cô ấy rất kiên cường.</i>");
        assert_eq!(lines[4], "<b>bare</b>\t"); // thẻ chưa có nghĩa/ví dụ vẫn đủ hai cột
    }

    #[tokio::test]
    async fn lookup_fake() {
        std::env::set_var(crate::translate::FAKE_ENV, "1");
        let s = crate::settings::Settings { translator: "fake".into(), ..Default::default() };
        let t = Translator::from_settings(&s).unwrap();
        let r = lookup(&t, "  resilient ", "She was resilient.", "en", "vi").await.unwrap();
        assert_eq!(r.meaning, "[vi] resilient");
        assert_eq!(r.detail, "");
    }
}
