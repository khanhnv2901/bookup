//! Xử lý văn bản: ghép dòng thành đoạn, tách câu, nhận diện chương.

use crate::model::Chapter;
use regex::Regex;
use std::sync::LazyLock;

pub fn word_count(s: &str) -> usize {
    // Chữ CJK không có khoảng trắng: đếm mỗi ký tự là một "từ".
    let cjk = s.chars().filter(|c| is_cjk(*c)).count();
    let words = s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric() && !is_cjk(c))).count();
    words + cjk
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
}

/// Gom khoảng trắng thừa, bỏ ký tự điều khiển.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        let c = match c {
            '\u{00A0}' | '\u{2007}' | '\u{202F}' | '\t' => ' ',
            '\u{00AD}' | '\u{200B}' | '\u{FEFF}' => continue,
            c if c.is_control() && c != '\n' => continue,
            c => c,
        };
        if c == ' ' {
            if !space && !out.is_empty() {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out.trim().to_string()
}

static PAGE_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?i)(page\s*)?[-–—\s]*\d{1,4}[-–—\s]*$|^[ivxlcdm]{1,6}$").unwrap());

/// Ghép các dòng (từ PDF/OCR, vốn bị ngắt theo bố cục trang) thành đoạn văn.
pub fn lines_to_paragraphs(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
    // Độ dài dòng "đầy" điển hình (phân vị 80%) để đoán dòng cuối đoạn.
    let mut lens: Vec<usize> = lines.iter().filter(|l| !l.is_empty()).map(|l| l.chars().count()).collect();
    lens.sort_unstable();
    let full = lens.get(lens.len().saturating_mul(8) / 10).copied().unwrap_or(60).max(20);

    let mut paras = Vec::new();
    let mut cur = String::new();
    let mut prev_len = 0usize;
    let flush = |cur: &mut String, paras: &mut Vec<String>| {
        let c = clean(cur);
        if !c.is_empty() {
            paras.push(c);
        }
        cur.clear();
    };

    for line in lines {
        if line.is_empty() {
            flush(&mut cur, &mut paras);
            prev_len = 0;
            continue;
        }
        if PAGE_NUMBER.is_match(line) {
            continue;
        }
        if !cur.is_empty() {
            let ends_sentence = cur.trim_end().ends_with(['.', '!', '?', '。', '！', '？', '"', '”', ':', '»']);
            let short_prev = prev_len * 10 < full * 7;
            if ends_sentence && short_prev {
                flush(&mut cur, &mut paras);
            }
        }
        append_line(&mut cur, line);
        prev_len = line.chars().count();
    }
    flush(&mut cur, &mut paras);
    paras
}

/// Nối thêm một dòng vào đoạn đang dựng: nối liền chữ bị gạch ngang khi xuống dòng ("exam-" + "ple"),
/// nối liền chữ CJK, còn lại cách nhau một dấu cách.
pub(crate) fn append_line(cur: &mut String, line: &str) {
    if cur.is_empty() {
        cur.push_str(line);
    } else if cur.ends_with('-')
        && cur.chars().rev().nth(1).is_some_and(|c| c.is_alphabetic())
        && line.chars().next().is_some_and(|c| c.is_lowercase())
    {
        cur.pop();
        cur.push_str(line);
    } else if cur.chars().last().is_some_and(is_cjk) && line.chars().next().is_some_and(is_cjk) {
        cur.push_str(line);
    } else {
        cur.push(' ');
        cur.push_str(line);
    }
}

/// Tách đoạn thành các đoạn văn khi gặp dòng trống (dùng cho TXT/MD).
pub fn split_blank_lines(text: &str) -> Vec<String> {
    let mut paras = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !cur.trim().is_empty() {
                paras.push(clean(&cur));
            }
            cur.clear();
        } else {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(line.trim());
        }
    }
    if !cur.trim().is_empty() {
        paras.push(clean(&cur));
    }
    // File TXT kiểu "mỗi dòng một đoạn" (không có dòng trống): tách theo dòng.
    if paras.len() <= 2 && text.lines().count() > 20 {
        return text.lines().map(clean).filter(|l| !l.is_empty()).collect();
    }
    paras
}

static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([.!?…]+["”’»)]*)\s+|([。！？]+["”」』]*)"#).unwrap());

/// Tách câu (đủ dùng cho hiển thị / TTS, không cần hoàn hảo).
pub fn split_sentences(p: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut last = 0;
    for m in SENTENCE_END.find_iter(p) {
        let s = p[last..m.end()].trim();
        if !s.is_empty() {
            out.push(s.to_string());
        }
        last = m.end();
    }
    let rest = p[last..].trim();
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    // Gộp các mẩu quá ngắn (vd "Mr.", "Dr.") vào câu trước.
    let mut merged: Vec<String> = Vec::new();
    for s in out {
        match merged.last_mut() {
            Some(prev)
                if (s.chars().count() < 4 && !s.chars().any(is_cjk))
                    || (prev.chars().count() < 4 && !prev.chars().any(is_cjk)) =>
            {
                prev.push(' ');
                prev.push_str(&s);
            }
            _ => merged.push(s),
        }
    }
    merged
}

/// Chia văn bản dài thành các khúc không quá `max_chars`, cắt ở ranh giới câu.
pub fn chunk_text(p: &str, max_chars: usize) -> Vec<String> {
    if p.chars().count() <= max_chars {
        return vec![p.to_string()];
    }
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for s in split_sentences(p) {
        if !cur.is_empty() && cur.chars().count() + s.chars().count() + 1 > max_chars {
            chunks.push(std::mem::take(&mut cur));
        }
        if s.chars().count() > max_chars {
            // Câu siêu dài: cắt cứng theo khoảng trắng.
            for w in s.split(' ') {
                if cur.chars().count() + w.chars().count() + 1 > max_chars && !cur.is_empty() {
                    chunks.push(std::mem::take(&mut cur));
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(w);
            }
        } else {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(&s);
        }
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

static HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^(
            (chapter|chương|chuong|hồi|hoi|part|phần|phan|book|quyển|quyen|tập|tap|section)\s+([0-9]+|[ivxlcdm]+|[a-zà-ỹ]+)\b
          | (prologue|epilogue|introduction|preface|foreword|afterword|lời\s+mở\s+đầu|lời\s+nói\s+đầu|lời\s+giới\s+thiệu|lời\s+kết|phần\s+kết|mở\s+đầu|kết\s+thúc)\b
          | 第[0-9零一二三四五六七八九十百千两]+[章节回卷部集篇]
          | \#{1,2}\s+\S
        )",
    )
    .unwrap()
});

pub fn looks_like_heading(p: &str) -> bool {
    p.chars().count() <= 90 && HEADING.is_match(p.trim())
}

/// Chia danh sách đoạn thành chương dựa trên tiêu đề nhận diện được;
/// nếu không có, chia đều theo số từ.
pub fn detect_chapters(paragraphs: Vec<String>, fallback_title: &str) -> Vec<Chapter> {
    let heading_count = paragraphs.iter().filter(|p| looks_like_heading(p)).count();
    if heading_count >= 2 {
        let mut chapters: Vec<Chapter> = Vec::new();
        let mut cur = Chapter { title: fallback_title.to_string(), paragraphs: Vec::new() };
        for p in paragraphs {
            if looks_like_heading(&p) {
                if !cur.paragraphs.is_empty() {
                    chapters.push(cur);
                }
                cur = Chapter { title: p.trim_start_matches('#').trim().to_string(), paragraphs: Vec::new() };
            } else {
                cur.paragraphs.push(p);
            }
        }
        if !cur.paragraphs.is_empty() {
            chapters.push(cur);
        }
        if !chapters.is_empty() {
            return chapters;
        }
        return vec![];
    }
    chunk_by_words(paragraphs, 3000, "Phần")
}

pub fn chunk_by_words(paragraphs: Vec<String>, words_per_chunk: usize, label: &str) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let mut cur = Vec::new();
    let mut words = 0;
    for p in paragraphs {
        words += word_count(&p);
        cur.push(p);
        if words >= words_per_chunk {
            chapters.push(Chapter { title: format!("{label} {}", chapters.len() + 1), paragraphs: std::mem::take(&mut cur) });
            words = 0;
        }
    }
    if !cur.is_empty() {
        chapters.push(Chapter { title: format!("{label} {}", chapters.len() + 1), paragraphs: cur });
    }
    if chapters.len() == 1 {
        chapters[0].title = "Toàn văn".to_string();
    }
    chapters
}

/// Ngắt dòng mềm ở `width` ký tự (cho file code / log).
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Giải mã file văn bản: UTF-8 / UTF-16 (có BOM), nếu không thì UTF-8 "lossy".
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if bytes.len() >= 2 && (bytes[..2] == [0xFF, 0xFE] || bytes[..2] == [0xFE, 0xFF]) {
        let le = bytes[0] == 0xFF;
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| if le { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        // Không phải UTF-8: thử Latin-1 (đủ cho sách tiếng Anh cũ).
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = fold_vietnamese(c).to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "book".into()
    } else {
        out
    }
}

/// Bỏ dấu tiếng Việt (để làm tên file / id).
pub fn fold_vietnamese(c: char) -> char {
    const MAP: &[(&str, char)] = &[
        ("àáạảãâầấậẩẫăằắặẳẵ", 'a'),
        ("ÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴ", 'A'),
        ("èéẹẻẽêềếệểễ", 'e'),
        ("ÈÉẸẺẼÊỀẾỆỂỄ", 'E'),
        ("ìíịỉĩ", 'i'),
        ("ÌÍỊỈĨ", 'I'),
        ("òóọỏõôồốộổỗơờớợởỡ", 'o'),
        ("ÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠ", 'O'),
        ("ùúụủũưừứựửữ", 'u'),
        ("ÙÚỤỦŨƯỪỨỰỬỮ", 'U'),
        ("ỳýỵỷỹ", 'y'),
        ("ỲÝỴỶỸ", 'Y'),
        ("đ", 'd'),
        ("Đ", 'D'),
    ];
    for (set, r) in MAP {
        if set.contains(c) {
            return *r;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_pdf_lines() {
        let t = "This is a long line of text that goes all the way to the\nright margin of the page and keeps going on and\non until it ends.\n\nSecond para-\ngraph here.";
        let p = lines_to_paragraphs(t);
        assert_eq!(p.len(), 2);
        assert!(p[0].contains("going on and on until"));
        assert_eq!(p[1], "Second paragraph here.");
    }

    #[test]
    fn sentences() {
        let s = split_sentences("Hello world. How are you? I am fine! 你好。再见。");
        assert_eq!(s.len(), 5);
    }

    #[test]
    fn headings() {
        assert!(looks_like_heading("Chapter 12"));
        assert!(looks_like_heading("CHƯƠNG I"));
        assert!(looks_like_heading("第三章 风起"));
        assert!(!looks_like_heading("The chapter was long and boring, and he slept."));
    }

    #[test]
    fn slug() {
        assert_eq!(slugify("Đắc Nhân Tâm: Bản đầy đủ"), "dac-nhan-tam-ban-day-du");
    }
}

// ---------- nhận diện ngôn ngữ (docs/TTS-Kokoro.md §3) ----------

/// Đổi mã ISO 639-3 của `whatlang` sang ISO 639-1 cho các ngôn ngữ thường gặp; còn lại giữ mã 3 ký tự.
fn iso1(lang: whatlang::Lang) -> String {
    use whatlang::Lang::*;
    match lang {
        Eng => "en",
        Vie => "vi",
        Cmn => "zh",
        Jpn => "ja",
        Kor => "ko",
        Fra => "fr",
        Deu => "de",
        Spa => "es",
        Ita => "it",
        Por => "pt",
        Rus => "ru",
        Nld => "nl",
        Pol => "pl",
        Tur => "tr",
        Ukr => "uk",
        Ara => "ar",
        Hin => "hi",
        Tha => "th",
        Ind => "id",
        Swe => "sv",
        other => return other.code().to_string(),
    }
    .to_string()
}

/// Đoán ngôn ngữ của một đoạn chữ (mã ISO 639-1). Trả `None` khi quá ngắn hoặc không đủ tin cậy.
pub fn detect_lang(text: &str) -> Option<String> {
    let t = text.trim();
    if t.chars().filter(|c| c.is_alphabetic()).count() < 12 {
        return None;
    }
    let info = whatlang::detect(t)?;
    (info.is_reliable() || info.confidence() > 0.25).then(|| iso1(info.lang()))
}

/// Ngôn ngữ của cả sách: lấy mẫu vài đoạn đầu/giữa/cuối (tối đa ~6000 ký tự) rồi đoán.
pub fn detect_book_lang<'a>(paragraphs: impl Iterator<Item = &'a String>) -> Option<String> {
    let all: Vec<&String> = paragraphs.filter(|p| p.chars().count() >= 40).collect();
    if all.is_empty() {
        return None;
    }
    let step = (all.len() / 40).max(1);
    let mut sample = String::new();
    for p in all.iter().step_by(step) {
        sample.push_str(p);
        sample.push('\n');
        if sample.len() > 6000 {
            break;
        }
    }
    let info = whatlang::detect(&sample)?;
    Some(iso1(info.lang()))
}

/// Mã ngôn ngữ chuẩn hóa về 2 ký tự đầu, chữ thường: "en-US" → "en", "vi-VN" → "vi".
pub fn lang_base(code: &str) -> String {
    let c = code.trim().to_ascii_lowercase();
    c.split(['-', '_']).next().unwrap_or("").to_string()
}

#[cfg(test)]
mod lang_tests {
    use super::*;

    #[test]
    fn nhan_dien_anh_viet_trung() {
        assert_eq!(
            detect_lang("She opened the window and listened to the rain falling softly on the garden.").as_deref(),
            Some("en")
        );
        assert_eq!(detect_lang("Hôm nay trời đẹp nên chúng tôi cùng nhau đi dạo quanh hồ Hoàn Kiếm.").as_deref(), Some("vi"));
        assert_eq!(detect_lang("今天天气很好，我们一起去公园散步，然后在湖边喝茶聊天。").as_deref(), Some("zh"));
        assert_eq!(detect_lang("Hi"), None);
        assert_eq!(lang_base("en-US"), "en");
    }
}
