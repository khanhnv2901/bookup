//! Thư viện sách lưu trên đĩa:
//!
//! ```text
//! <root>/settings.json
//! <root>/vocab.json            (sổ từ vựng chung cho cả thư viện, xem vocab.rs)
//! <root>/books/<id>/book.json
//! <root>/books/<id>/meta.json      (chỉ mục nhỏ suy ra từ book.json + bản dịch, để liệt kê thư viện không phải đọc cả sách)
//! <root>/books/<id>/translation.<lang>.json
//! <root>/books/<id>/progress.json
//! <root>/books/<id>/bookmarks.json
//! <root>/books/<id>/annotations.json
//! ```

use crate::model::{Annotation, Book, BookMeta, BookPrefs, Bookmark, Progress, Translation};
use crate::settings::Settings;
use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// `lock_book!(self, id)`: giữ khóa của sách `id` đến hết phạm vi hiện tại.
macro_rules! lock_book {
    ($self:expr, $id:expr) => {
        let _lk = $self.book_lock($id);
        let _g = _lk.lock().unwrap_or_else(|e| e.into_inner());
    };
}

pub mod edit;

#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
    /// Khóa theo sách (dùng chung giữa các bản `clone`) cho mọi đọc-sửa-ghi của progress/meta/annotations/bookmarks.
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl Library {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(root.join("books"))
            .with_context(|| format!("không tạo được thư mục thư viện {}", root.display()))?;
        Ok(Self { root, locks: Arc::default() })
    }

    /// Thư mục dữ liệu mặc định: %APPDATA%\BookUp (Windows) / ~/.local/share/BookUp. Luôn chứa `location.json`.
    pub fn default_root() -> PathBuf {
        // BOOKUP_DEFAULT_ROOT: đổi thư mục dữ liệu mặc định (chạy thử cô lập, chế độ portable).
        if let Some(p) = std::env::var_os("BOOKUP_DEFAULT_ROOT").filter(|p| !p.is_empty()) {
            return PathBuf::from(p);
        }
        dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("BookUp")
    }

    /// Thư mục thư viện đang dùng: theo `location.json` (đặt ở thư mục mặc định) nếu có, không thì mặc định.
    pub fn configured_root() -> PathBuf {
        read_location(&Self::default_root()).unwrap_or_else(Self::default_root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Khóa ghi của một sách; dùng qua `lock_book!`, giữ suốt đoạn đọc-sửa-ghi. Không khóa lồng nhau (không tái nhập).
    fn book_lock(&self, id: &str) -> Arc<Mutex<()>> {
        let m = {
            let mut map = self.locks.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(id.to_string()).or_default().clone()
        };
        m
    }

    fn book_dir(&self, id: &str) -> PathBuf {
        // id chỉ gồm [a-z0-9-] nên an toàn làm tên thư mục
        self.root.join("books").join(id)
    }

    pub fn load_settings(&self) -> Settings {
        let path = self.root.join("settings.json");
        let mut s: Settings = read_json(&path).unwrap_or_default();
        s.normalize();
        // Khóa API còn nằm trong file (bản cũ) → chuyển vào kho mật khẩu rồi ghi lại file (atomic) không còn khóa.
        if path.exists() && crate::secrets::migrate(&mut s) {
            if let Err(e) = write_json(&path, &s) {
                eprintln!("BookUp: không ghi lại được settings.json sau khi di trú khóa API: {e:#}");
            }
        }
        s
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        write_json(&self.root.join("settings.json"), s)
    }

    pub fn save_book(&self, book: &Book) -> Result<()> {
        let dir = self.book_dir(&book.id);
        std::fs::create_dir_all(&dir)?;
        write_json(&dir.join("book.json"), book)?;
        // Chỉ mục là bản sao suy ra được: ghi lỗi không làm hỏng việc lưu sách (lần đọc sau tự dựng lại).
        self.write_index(&self.build_index(book));
        Ok(())
    }

    /// Dấu vân tay của `book.json` (kích thước, thời điểm sửa) — đổi là chỉ mục `meta.json` và bộ nhớ đệm sách hết hiệu lực.
    pub fn book_stamp(&self, id: &str) -> Option<(u64, u64)> {
        validate_id(id).ok()?;
        let m = std::fs::metadata(self.book_dir(id).join("book.json")).ok()?;
        let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64;
        Some((m.len(), t))
    }

    pub fn load_book(&self, id: &str) -> Result<Book> {
        validate_id(id)?;
        let mut book: Book =
            read_json(&self.book_dir(id).join("book.json")).with_context(|| format!("không tìm thấy sách {id}"))?;
        if book.language.is_none() {
            // Sách nhập trước khi có nhận diện ngôn ngữ: tính lại và lưu (lỗi ghi không chặn việc mở sách).
            book.language = book.detect_language();
            if book.language.is_some() {
                let _ = self.save_book(&book);
            }
        }
        Ok(book)
    }

    /// Tìm sách web đã nhập từ link này (khớp link gốc hoặc link một chương) — để dán lại thì mở lại, không nhân đôi.
    pub fn find_web_book(&self, url: &str) -> Option<String> {
        let want = web_key(url)?;
        let rd = std::fs::read_dir(self.root.join("books")).ok()?;
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            let Some(ix) = self.index(&id) else { continue };
            if ix.web_keys.contains(&want) {
                return Some(id);
            }
        }
        None
    }

    pub fn delete_book(&self, id: &str) -> Result<()> {
        validate_id(id)?;
        let dir = self.book_dir(id);
        if dir.exists() {
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn load_translation(&self, book: &Book, lang: &str) -> Translation {
        let path = self.book_dir(&book.id).join(format!("translation.{lang}.json"));
        match read_json::<Translation>(&path) {
            Ok(mut t) => {
                t.fit_to(book);
                t
            }
            Err(_) => Translation::empty_for(book, lang),
        }
    }

    pub fn save_translation(&self, book_id: &str, t: &Translation) -> Result<()> {
        validate_id(book_id)?;
        let path = self.book_dir(book_id).join(format!("translation.{}.json", t.lang));
        write_json(&path, t)?;
        // Cập nhật % dịch trong chỉ mục (lỗi ở đây không làm mất bản dịch vừa lưu).
        if let Some(mut ix) = self.index(book_id) {
            let pct = translated_pct(t, &ix.meta.chapter_paragraphs, ix.meta.paragraphs);
            match ix.meta.translations.iter_mut().find(|(l, _)| *l == t.lang) {
                Some(e) => e.1 = pct,
                None => {
                    ix.meta.translations.push((t.lang.clone(), pct));
                    ix.meta.translations.sort();
                }
            }
            self.write_index(&ix);
        }
        Ok(())
    }

    pub fn load_prefs(&self, id: &str) -> BookPrefs {
        read_json(&self.book_dir(id).join("prefs.json")).unwrap_or_default()
    }

    /// Đặt ngôn ngữ đích riêng cho sách (`None` = quay về quy tắc mặc định).
    pub fn set_book_target(&self, id: &str, lang: Option<&str>) -> Result<()> {
        validate_id(id)?;
        let mut p = self.load_prefs(id);
        p.target_lang = lang.map(crate::text::lang_base).filter(|l| !l.is_empty());
        write_json(&self.book_dir(id).join("prefs.json"), &p)
    }

    /// Ngôn ngữ đích hiện hành của sách.
    pub fn target_for(&self, book: &Book, settings: &Settings) -> String {
        settings.target_for(book.detect_language().as_deref(), self.load_prefs(&book.id).target_lang.as_deref())
    }

    pub fn load_progress(&self, id: &str) -> Option<Progress> {
        read_json(&self.book_dir(id).join("progress.json")).ok()
    }

    pub fn save_progress(&self, id: &str, chapter: usize, paragraph: usize) -> Result<()> {
        validate_id(id)?;
        lock_book!(self, id);
        // Giữ `opened_at` / `mode` đã ghi trước đó.
        let old = self.load_progress(id).unwrap_or_default();
        let p = Progress { chapter, paragraph, updated_at: chrono::Local::now().to_rfc3339(), ..old };
        write_json(&self.book_dir(id).join("progress.json"), &p)
    }

    /// Ghi nhận vừa mở/rời sách (và đọc hay nghe) để dải "Tiếp tục đọc" biết sách mở gần nhất.
    /// Chưa có `progress.json` thì tạo mới ở đầu sách (chưa tính là đã đọc gì).
    pub fn touch_book(&self, id: &str, mode: Option<&str>) -> Result<()> {
        validate_id(id)?;
        if !self.book_dir(id).join("book.json").is_file() {
            anyhow::bail!("không tìm thấy sách {id}");
        }
        lock_book!(self, id);
        let mut p = self.load_progress(id).unwrap_or_default();
        p.opened_at = chrono::Local::now().to_rfc3339();
        if let Some(m) = mode.filter(|m| matches!(*m, "read" | "listen")) {
            p.mode = Some(m.to_string());
        }
        write_json(&self.book_dir(id).join("progress.json"), &p)
    }

    // ---------- ảnh bìa ----------

    fn cover_file(&self, id: &str) -> PathBuf {
        self.book_dir(id).join("cover.jpg")
    }
    fn cover_none_file(&self, id: &str) -> PathBuf {
        self.book_dir(id).join("cover.none")
    }

    pub fn save_cover(&self, id: &str, jpeg: &[u8]) -> Result<()> {
        validate_id(id)?;
        let path = self.cover_file(id);
        let tmp = path.with_extension("jpg.tmp");
        std::fs::write(&tmp, jpeg)?;
        std::fs::rename(&tmp, &path)?;
        let _ = std::fs::remove_file(self.cover_none_file(id));
        Ok(())
    }

    pub fn load_cover(&self, id: &str) -> Option<Vec<u8>> {
        validate_id(id).ok()?;
        std::fs::read(self.cover_file(id)).ok()
    }

    /// Lấy bìa từ file gốc của sách và lưu lại (dùng lúc nhập). Lỗi/không có thì ghi dấu "không có bìa".
    pub fn make_cover(&self, book: &Book) -> Option<Vec<u8>> {
        if !crate::cover::can_have_cover(&book.format) {
            return None;
        }
        let source = Path::new(&book.source_file);
        if !source.exists() {
            return None; // file gốc đã chuyển đi: không đánh dấu, thử lại được khi file quay lại
        }
        match crate::cover::extract(source, &book.format) {
            Some(jpg) if self.save_cover(&book.id, &jpg).is_ok() => Some(jpg),
            _ => {
                let _ = std::fs::write(self.cover_none_file(&book.id), b"");
                None
            }
        }
    }

    /// Sách cũ chưa có bìa: tạo khi cần. Trả ảnh JPEG nếu có.
    pub fn ensure_cover(&self, id: &str) -> Result<Option<Vec<u8>>> {
        validate_id(id)?;
        if let Some(c) = self.load_cover(id) {
            return Ok(Some(c));
        }
        if self.cover_none_file(id).exists() {
            return Ok(None);
        }
        let book = self.load_book(id)?;
        Ok(self.make_cover(&book))
    }

    fn cover_state(&self, id: &str, format: &str) -> Option<bool> {
        if self.cover_file(id).is_file() {
            Some(true)
        } else if !crate::cover::can_have_cover(format) || self.cover_none_file(id).exists() {
            Some(false)
        } else {
            None
        }
    }

    /// Đánh dấu trang của sách, sắp theo chương rồi đoạn. Chưa có file hoặc file hỏng → danh sách rỗng.
    pub fn load_bookmarks(&self, id: &str) -> Vec<Bookmark> {
        if validate_id(id).is_err() {
            return Vec::new();
        }
        let mut v: Vec<Bookmark> = read_json(&self.book_dir(id).join("bookmarks.json")).unwrap_or_default();
        v.sort_by_key(|b| (b.chapter, b.paragraph));
        v
    }

    /// Bật/tắt đánh dấu ở (chương, đoạn): chưa có thì thêm, có rồi thì bỏ. Trả danh sách mới. `snippet` được cắt còn 160 ký tự.
    pub fn toggle_bookmark(&self, id: &str, chapter: usize, paragraph: usize, snippet: &str) -> Result<Vec<Bookmark>> {
        validate_id(id)?;
        if !self.book_dir(id).join("book.json").exists() {
            anyhow::bail!("không tìm thấy sách {id}");
        }
        lock_book!(self, id);
        let mut v = self.load_bookmarks(id);
        if let Some(pos) = v.iter().position(|b| b.chapter == chapter && b.paragraph == paragraph) {
            v.remove(pos);
        } else {
            let snippet: String = snippet.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
            v.push(Bookmark { chapter, paragraph, snippet, created_at: chrono::Local::now().to_rfc3339() });
            v.sort_by_key(|b| (b.chapter, b.paragraph));
        }
        let path = self.book_dir(id).join("bookmarks.json");
        if v.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            write_json(&path, &v)?;
        }
        Ok(v)
    }

    /// Tô sáng và ghi chú của sách, sắp theo (chương, đoạn, vị trí). Chưa có file hoặc file hỏng → rỗng.
    pub fn load_annotations(&self, id: &str) -> Vec<Annotation> {
        if validate_id(id).is_err() {
            return Vec::new();
        }
        let mut v: Vec<Annotation> = read_json(&self.book_dir(id).join("annotations.json")).unwrap_or_default();
        v.sort_by(|a, b| (a.chapter, a.paragraph, a.start, &a.created_at).cmp(&(b.chapter, b.paragraph, b.start, &b.created_at)));
        v
    }

    /// Thêm (`ann.id` rỗng) hoặc sửa (có `id`) một tô sáng / ghi chú. Trả bản đã lưu.
    pub fn upsert_annotation(&self, id: &str, mut ann: Annotation) -> Result<Annotation> {
        validate_id(id)?;
        if !self.book_dir(id).join("book.json").exists() {
            anyhow::bail!("không tìm thấy sách {id}");
        }
        if ann.start > ann.end {
            anyhow::bail!("vùng tô không hợp lệ (start > end)");
        }
        if !["yellow", "green", "blue", "pink"].contains(&ann.color.as_str()) {
            anyhow::bail!("màu tô không hợp lệ: {}", ann.color);
        }
        if ann.note.chars().count() > 10_000 {
            anyhow::bail!("ghi chú quá dài (tối đa 10 000 ký tự)");
        }
        if ann.layer.is_empty() {
            ann.layer = "orig".into();
        }
        let now = chrono::Local::now().to_rfc3339();
        lock_book!(self, id);
        let mut v = self.load_annotations(id);
        if ann.id.is_empty() {
            ann.id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            ann.created_at = now.clone();
            ann.updated_at = now;
            v.push(ann.clone());
        } else if let Some(old) = v.iter_mut().find(|a| a.id == ann.id) {
            ann.created_at = old.created_at.clone();
            ann.updated_at = now;
            *old = ann.clone();
        } else {
            anyhow::bail!("không tìm thấy ghi chú {}", ann.id);
        }
        write_json(&self.book_dir(id).join("annotations.json"), &v)?;
        Ok(ann)
    }

    /// Xóa một tô sáng / ghi chú; hết thì xóa file. Trả danh sách còn lại.
    pub fn delete_annotation(&self, id: &str, ann_id: &str) -> Result<Vec<Annotation>> {
        validate_id(id)?;
        lock_book!(self, id);
        let mut v = self.load_annotations(id);
        v.retain(|a| a.id != ann_id);
        let path = self.book_dir(id).join("annotations.json");
        if v.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            write_json(&path, &v)?;
        }
        Ok(v)
    }

    /// Đánh dấu trang + tô sáng + ghi chú dạng Markdown, gộp theo chương (để xuất).
    pub fn notes_markdown(&self, book: &Book) -> String {
        let marks = self.load_bookmarks(&book.id);
        let anns = self.load_annotations(&book.id);
        let mut out = format!("# Ghi chú — {}\n", book.title);
        let mut chapters: Vec<usize> = marks.iter().map(|b| b.chapter).chain(anns.iter().map(|a| a.chapter)).collect();
        chapters.sort_unstable();
        chapters.dedup();
        for ci in chapters {
            let ch = book.chapters.get(ci).map(|c| c.title.trim()).unwrap_or("");
            out.push_str(&format!("\n## Chương {}{}\n\n", ci + 1, if ch.is_empty() { String::new() } else { format!(": {ch}") }));
            for b in marks.iter().filter(|b| b.chapter == ci) {
                out.push_str(&format!("- 🔖 Đoạn {}: {}\n", b.paragraph + 1, b.snippet));
            }
            for a in anns.iter().filter(|a| a.chapter == ci) {
                let quote = a.quote.split_whitespace().collect::<Vec<_>>().join(" ");
                if quote.is_empty() {
                    out.push_str(&format!("\n> (cả đoạn {})\n", a.paragraph + 1));
                } else {
                    out.push_str(&format!("\n> {quote}\n"));
                }
                if !a.note.trim().is_empty() {
                    out.push_str(&format!("\n{}\n", a.note.trim()));
                }
            }
        }
        out
    }

    pub fn list(&self) -> Result<Vec<BookMeta>> {
        let mut out = Vec::new();
        let settings = self.load_settings();
        for entry in std::fs::read_dir(self.root.join("books"))? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().to_string();
            let Some(ix) = self.index(&id) else { continue };
            out.push(self.meta_from_index(ix, &settings));
        }
        out.sort_by_key(|m| std::cmp::Reverse(last_used(m)));
        Ok(out)
    }

    /// Thông tin một cuốn (đọc từ chỉ mục; chưa có thì dựng từ sách).
    pub fn meta_of(&self, id: &str) -> Result<BookMeta> {
        validate_id(id)?;
        let ix = self.index(id).with_context(|| format!("không tìm thấy sách {id}"))?;
        Ok(self.meta_from_index(ix, &self.load_settings()))
    }

    /// Ngôn ngữ (đã đoán nếu chưa lưu) và ngôn ngữ đích hiện hành của sách, không phải đọc cả sách.
    pub fn languages_of(&self, id: &str, settings: &Settings) -> Option<(Option<String>, String)> {
        let ix = self.index(id)?;
        let target = settings.target_for(ix.lang.as_deref(), self.load_prefs(id).target_lang.as_deref());
        Some((ix.lang, target))
    }

    pub fn meta(&self, book: &Book) -> BookMeta {
        let ix = self.index(&book.id).unwrap_or_else(|| self.build_index(book));
        self.meta_from_index(ix, &self.load_settings())
    }

    /// Phần "sống" (tiến độ, ngôn ngữ đích, bìa) đọc/tính lúc cần từ file nhỏ nên không bao giờ lệch; phần nặng lấy từ chỉ mục.
    fn meta_from_index(&self, ix: MetaFile, settings: &Settings) -> BookMeta {
        let mut m = ix.meta;
        m.target_lang = settings.target_for(ix.lang.as_deref(), self.load_prefs(&m.id).target_lang.as_deref());
        m.progress = self.load_progress(&m.id);
        m.cover = self.cover_state(&m.id, &m.format);
        m
    }

    /// Chỉ mục hợp lệ của sách: đọc `meta.json`; thiếu, cũ hoặc không khớp `book.json` thì dựng lại từ sách và ghi lại.
    fn index(&self, id: &str) -> Option<MetaFile> {
        let stamp = self.book_stamp(id)?;
        if let Ok(ix) = read_json::<MetaFile>(&self.book_dir(id).join("meta.json")) {
            if ix.v == META_VERSION && ix.stamp == stamp && ix.meta.id == id {
                return Some(ix);
            }
        }
        let book = self.load_book(id).ok()?;
        let ix = self.build_index(&book);
        self.write_index(&ix);
        Some(ix)
    }

    fn build_index(&self, book: &Book) -> MetaFile {
        let total = book.paragraph_count().max(1);
        let mut translations = Vec::new();
        if let Ok(rd) = std::fs::read_dir(self.book_dir(&book.id)) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(lang) = name.strip_prefix("translation.").and_then(|s| s.strip_suffix(".json")) {
                    let t = self.load_translation(book, lang);
                    translations.push((lang.to_string(), (t.translated_count() * 100 / total).min(100) as u8));
                }
            }
        }
        translations.sort();
        let mut web_keys = Vec::new();
        if let Some(w) = &book.web {
            web_keys.extend(std::iter::once(&w.url).chain(w.chapter_urls.iter()).filter_map(|u| web_key(u)));
            web_keys.sort();
            web_keys.dedup();
        }
        MetaFile {
            v: META_VERSION,
            stamp: self.book_stamp(&book.id).unwrap_or_default(),
            lang: book.detect_language(),
            web_keys,
            meta: BookMeta {
                id: book.id.clone(),
                title: book.title.clone(),
                author: book.author.clone(),
                format: book.format.clone(),
                imported_at: book.imported_at.clone(),
                chapters: book.chapters.len(),
                paragraphs: book.paragraph_count(),
                words: book.word_count(),
                ocr_pages: book.ocr_pages,
                language: book.language.clone(),
                web: book.web.as_ref().map(|w| crate::model::WebMeta {
                    url: w.url.clone(),
                    kind: w.kind.clone(),
                    site: w.site.clone(),
                    can_update: w.kind == "serial",
                }),
                target_lang: String::new(),
                translations,
                progress: None,
                chapter_paragraphs: book.chapters.iter().map(|c| c.paragraphs.len()).collect(),
                cover: None,
            },
        }
    }

    fn write_index(&self, ix: &MetaFile) {
        let mut ix = ix.clone();
        // Dấu vân tay lấy lúc ghi để khớp book.json hiện có.
        if let Some(s) = self.book_stamp(&ix.meta.id) {
            ix.stamp = s;
        }
        lock_book!(self, &ix.meta.id);
        if let Err(e) = write_json(&self.book_dir(&ix.meta.id).join("meta.json"), &ix) {
            eprintln!("BookUp: không ghi được meta.json của {}: {e:#}", ix.meta.id);
        }
    }
}

const META_VERSION: u32 = 1;

/// `books/<id>/meta.json`: bản tóm tắt suy ra từ `book.json` và `translation.*.json`.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
struct MetaFile {
    v: u32,
    /// (kích thước, thời điểm sửa) của `book.json` lúc dựng.
    stamp: (u64, u64),
    /// Ngôn ngữ sách (đã đoán từ nội dung nếu chưa lưu) — để tính ngôn ngữ đích mà không đọc sách.
    #[serde(default)]
    lang: Option<String>,
    /// Khóa đã chuẩn hóa của link gốc và link từng chương (sách web), để `find_web_book` khỏi đọc sách.
    #[serde(default)]
    web_keys: Vec<String>,
    meta: BookMeta,
}

fn web_key(u: &str) -> Option<String> {
    crate::web::chain::normalize_url(u).ok().map(|u| crate::web::chain::visit_key(&u))
}

/// % đã dịch, tính như `fit_to` rồi đếm (bỏ phần thừa nếu bản dịch dài hơn sách).
fn translated_pct(t: &Translation, chapter_paragraphs: &[usize], paragraphs: usize) -> u8 {
    let n: usize = chapter_paragraphs
        .iter()
        .enumerate()
        .map(|(i, &len)| t.chapters.get(i).map(|c| c.iter().take(len).filter(|p| p.is_some()).count()).unwrap_or(0))
        .sum();
    (n * 100 / paragraphs.max(1)).min(100) as u8
}

/// Thời điểm dùng sách gần nhất: mở/rời sách, đọc, hoặc lúc nhập (RFC 3339 cùng múi giờ nên so chuỗi được).
pub fn last_used(m: &BookMeta) -> String {
    let p = m.progress.as_ref();
    [p.map(|p| p.opened_at.as_str()), p.map(|p| p.updated_at.as_str()), Some(m.imported_at.as_str())]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or_default()
        .to_string()
}

fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        anyhow::bail!("id sách không hợp lệ: {id}");
    }
    Ok(())
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let data = std::fs::read(path)?;
    Ok(serde_json::from_slice(&data)?)
}

/// Ghi qua file tạm rồi đổi tên để không bao giờ để lại JSON hỏng.
pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// ---------- đổi / di chuyển thư mục thư viện (docs/DISTRIBUTION.md §5 bước 2) ----------

const LOCATION_FILE: &str = "location.json";

#[derive(serde::Serialize, serde::Deserialize)]
struct Location {
    root: String,
}

fn read_location(default_root: &Path) -> Option<PathBuf> {
    let loc: Location = read_json(&default_root.join(LOCATION_FILE)).ok()?;
    let t = loc.root.trim();
    (!t.is_empty()).then(|| PathBuf::from(t))
}

/// Ghi vị trí thư viện vào `<mặc định>/location.json`; đặt về thư mục mặc định thì xóa file.
pub fn set_location(default_root: &Path, new_root: &Path) -> Result<()> {
    std::fs::create_dir_all(default_root)?;
    let file = default_root.join(LOCATION_FILE);
    if same_path(default_root, new_root) {
        if file.exists() {
            std::fs::remove_file(&file)?;
        }
        return Ok(());
    }
    write_json(&file, &Location { root: new_root.to_string_lossy().into_owned() })
}

/// Chuẩn hóa để so sánh: tuyệt đối, bỏ `\\?\`, bỏ dấu phân cách cuối, không phân biệt hoa/thường trên Windows.
fn norm(p: &Path) -> PathBuf {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let s = abs.to_string_lossy().into_owned();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).trim_end_matches(['\\', '/']).to_string();
    PathBuf::from(if cfg!(windows) { s.to_lowercase() } else { s })
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    norm(a) == norm(b)
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveProgress {
    /// "copy" | "verify" | "cleanup"
    pub phase: &'static str,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveReport {
    pub files: usize,
    pub bytes: u64,
    /// Số mục ở thư mục cũ chưa xóa được (an toàn: dữ liệu đã nằm đủ ở nơi mới).
    pub leftover: usize,
}

/// Số file và dung lượng trong một thư mục thư viện (bỏ `location.json`).
pub fn dir_usage(root: &Path) -> (usize, u64) {
    let mut files = Vec::new();
    let _ = collect(root, root, &mut files);
    (files.len(), files.iter().map(|f| f.1).sum())
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, u64)>) -> Result<()> {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for e in rd {
        let e = e?;
        let path = e.path();
        let ty = e.file_type()?;
        if ty.is_dir() {
            collect(base, &path, out)?;
        } else if ty.is_file() {
            let rel = path.strip_prefix(base).unwrap_or(&path).to_path_buf();
            if rel.as_os_str() == LOCATION_FILE {
                continue;
            }
            out.push((rel, e.metadata()?.len()));
        }
    }
    Ok(())
}

/// Kiểm tra thư mục đích trước khi di chuyển (không lồng nhau, trống hoặc chưa có, ghi được).
pub fn check_target(from: &Path, to: &Path) -> Result<()> {
    let (f, t) = (norm(from), norm(to));
    if f == t {
        anyhow::bail!("Thư mục mới trùng với thư mục hiện tại.");
    }
    if t.starts_with(&f) || f.starts_with(&t) {
        anyhow::bail!("Thư mục mới không được nằm trong thư mục thư viện hiện tại (hoặc ngược lại).");
    }
    if to.exists() {
        if !to.is_dir() {
            anyhow::bail!("{} không phải là thư mục.", to.display());
        }
        // `location.json` ở thư mục mặc định không tính là "có dữ liệu".
        if std::fs::read_dir(to)?.flatten().any(|e| e.file_name() != LOCATION_FILE) {
            anyhow::bail!("Thư mục {} chưa trống. Hãy chọn hoặc tạo một thư mục trống.", to.display());
        }
    }
    std::fs::create_dir_all(to).with_context(|| format!("không tạo được thư mục {}", to.display()))?;
    let probe = to.join(".bookup-write-test");
    std::fs::write(&probe, b"x").with_context(|| format!("không ghi được vào {}", to.display()))?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// Di chuyển cả thư viện (sách, bản dịch, cài đặt, thành phần đã tải) từ `from` sang `to`:
/// sao chép → xác minh từng file (kích thước) → ghi `location.json` (vào `default_root`) → rồi mới xóa bản cũ.
/// Lỗi hoặc hủy trước bước ghi vị trí: bản cũ còn nguyên, phần đã chép sang `to` được dọn lại.
pub fn move_library(
    from: &Path,
    to: &Path,
    default_root: &Path,
    on_progress: &(dyn Fn(MoveProgress) + Sync),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<MoveReport> {
    use std::sync::atomic::Ordering;
    check_target(from, to)?;
    let mut files = Vec::new();
    collect(from, from, &mut files)?;
    let (files_total, bytes_total) = (files.len(), files.iter().map(|f| f.1).sum::<u64>());
    let mut prog = MoveProgress { phase: "copy", files_total, bytes_total, ..Default::default() };
    on_progress(prog.clone());

    let rollback = || {
        for (rel, _) in &files {
            let _ = std::fs::remove_file(to.join(rel));
        }
        remove_empty_dirs(to, false);
    };
    for (rel, size) in &files {
        if cancel.load(Ordering::Relaxed) {
            rollback();
            anyhow::bail!("Đã hủy di chuyển thư viện; dữ liệu cũ vẫn nguyên vẹn.");
        }
        let (src, dst) = (from.join(rel), to.join(rel));
        let res = (|| -> Result<()> {
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&src, &dst)?;
            Ok(())
        })();
        if let Err(e) = res {
            rollback();
            return Err(e.context(format!("không chép được {}; dữ liệu cũ vẫn nguyên vẹn", rel.display())));
        }
        prog.files_done += 1;
        prog.bytes_done += size;
        on_progress(prog.clone());
    }

    prog.phase = "verify";
    on_progress(prog.clone());
    for (rel, size) in &files {
        let ok = std::fs::metadata(to.join(rel)).map(|m| m.len() == *size).unwrap_or(false);
        if !ok {
            rollback();
            anyhow::bail!("Xác minh thất bại ở {}; dữ liệu cũ vẫn nguyên vẹn.", rel.display());
        }
    }

    if let Err(e) = set_location(default_root, to) {
        rollback();
        return Err(e.context("không ghi được vị trí thư viện mới; dữ liệu cũ vẫn nguyên vẹn"));
    }

    prog.phase = "cleanup";
    on_progress(prog.clone());
    let mut leftover = 0;
    for (rel, _) in &files {
        if std::fs::remove_file(from.join(rel)).is_err() {
            leftover += 1;
        }
    }
    // Thư mục mặc định còn giữ location.json nên không xóa chính nó.
    remove_empty_dirs(from, !same_path(from, default_root));
    Ok(MoveReport { files: files_total, bytes: bytes_total, leftover })
}

/// Xóa các thư mục rỗng bên dưới `dir` (và cả `dir` nếu `remove_self`).
fn remove_empty_dirs(dir: &Path, remove_self: bool) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                remove_empty_dirs(&e.path(), true);
            }
        }
    }
    if remove_self {
        let _ = std::fs::remove_dir(dir);
    }
}

#[cfg(test)]
mod move_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn seed(root: &Path) {
        std::fs::create_dir_all(root.join("books/a")).unwrap();
        std::fs::write(root.join("books/a/book.json"), b"{\"x\":1}").unwrap();
        std::fs::write(root.join("settings.json"), b"{}").unwrap();
        std::fs::create_dir_all(root.join("components/p")).unwrap();
        std::fs::write(root.join("components/p/f.bin"), vec![7u8; 5000]).unwrap();
    }

    #[test]
    fn check_target_rejects_nested_and_nonempty() {
        let d = tempfile::tempdir().unwrap();
        let from = d.path().join("lib");
        seed(&from);
        assert!(check_target(&from, &from.join("sub")).is_err());
        assert!(check_target(&from, &from).is_err());
        assert!(check_target(&from, d.path()).is_err()); // chứa thư viện cũ
        let full = d.path().join("full");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::write(full.join("x"), b"1").unwrap();
        assert!(check_target(&from, &full).is_err());
        assert!(check_target(&from, &d.path().join("new")).is_ok());
    }

    #[test]
    fn copy_verify_delete_old_and_remember_location() {
        let d = tempfile::tempdir().unwrap();
        let (from, to, def) = (d.path().join("lib"), d.path().join("moved"), d.path().join("default"));
        seed(&from);
        let seen = std::sync::Mutex::new(Vec::new());
        let rep = move_library(&from, &to, &def, &|p| seen.lock().unwrap().push(p.phase), &AtomicBool::new(false)).unwrap();
        assert_eq!((rep.files, rep.leftover), (3, 0));
        assert!(to.join("books/a/book.json").is_file());
        assert_eq!(std::fs::metadata(to.join("components/p/f.bin")).unwrap().len(), 5000);
        assert!(!from.exists(), "thư mục cũ phải được dọn");
        assert_eq!(read_location(&def).as_deref(), Some(to.as_path()));
        let seen = seen.lock().unwrap();
        assert!(seen.contains(&"copy") && seen.contains(&"verify") && seen.contains(&"cleanup"));
        // Đưa về mặc định: xóa location.json
        set_location(&def, &def).unwrap();
        assert!(read_location(&def).is_none());
    }

    #[test]
    fn cancel_keeps_old_and_cleans_new() {
        let d = tempfile::tempdir().unwrap();
        let (from, to, def) = (d.path().join("lib"), d.path().join("moved"), d.path().join("default"));
        seed(&from);
        let err = move_library(&from, &to, &def, &|_| {}, &AtomicBool::new(true)).unwrap_err();
        assert!(format!("{err:#}").contains("hủy"));
        assert!(from.join("books/a/book.json").is_file());
        assert!(!to.join("books").exists());
        assert!(read_location(&def).is_none());
    }
}

#[cfg(test)]
mod library_ux_tests {
    use super::*;
    use crate::model::Chapter;

    fn book(id: &str, format: &str, source: &str) -> Book {
        Book {
            id: id.into(),
            title: id.into(),
            author: None,
            source_file: source.into(),
            format: format.into(),
            imported_at: "2026-01-01T00:00:00+07:00".into(),
            ocr_pages: 0,
            language: Some("vi".into()),
            chapters: vec![
                Chapter { title: "A".into(), paragraphs: vec!["x".into(); 3] },
                Chapter { title: "B".into(), paragraphs: vec!["y".into(); 7] },
            ],
            web: None,
        }
    }

    #[test]
    fn concurrent_progress_touch_and_bookmarks_lose_no_update() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save_book(&book("a", "txt", "")).unwrap();
        let mut hs = Vec::new();
        for t in 0..4usize {
            let l = lib.clone();
            hs.push(std::thread::spawn(move || {
                for i in 0..25usize {
                    l.save_progress("a", 1, i).unwrap();
                    l.touch_book("a", Some("listen")).unwrap();
                    l.toggle_bookmark("a", 0, t * 100 + i, "x").unwrap();
                }
            }));
        }
        for h in hs {
            h.join().unwrap();
        }
        // touch không được xóa chương/đoạn do save_progress ghi, và không bookmark nào bị mất.
        let p = lib.load_progress("a").unwrap();
        assert_eq!(p.chapter, 1);
        assert_eq!(p.mode.as_deref(), Some("listen"));
        assert_eq!(lib.load_bookmarks("a").len(), 100);
    }

    #[test]
    fn old_progress_json_still_loads_and_touch_keeps_position() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save_book(&book("a", "txt", "")).unwrap();
        // progress.json bản 0.1.1: không có opened_at / mode
        std::fs::write(
            d.path().join("books/a/progress.json"),
            br#"{"chapter":1,"paragraph":4,"updated_at":"2026-02-01T00:00:00+07:00"}"#,
        )
        .unwrap();
        let p = lib.load_progress("a").unwrap();
        assert_eq!((p.chapter, p.paragraph, p.opened_at.as_str(), p.mode.clone()), (1, 4, "", None));
        lib.touch_book("a", Some("listen")).unwrap();
        let p = lib.load_progress("a").unwrap();
        assert_eq!((p.chapter, p.paragraph), (1, 4));
        assert_eq!(p.mode.as_deref(), Some("listen"));
        assert!(!p.opened_at.is_empty());
        // lưu vị trí đọc không làm mất opened_at/mode
        lib.save_progress("a", 1, 6).unwrap();
        let p = lib.load_progress("a").unwrap();
        assert_eq!((p.paragraph, p.mode.as_deref()), (6, Some("listen")));
        assert!(!p.opened_at.is_empty());
        assert!(lib.touch_book("khong-co", None).is_err());
    }

    #[test]
    fn delete_and_move_carry_cover_and_bookmarks() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path().join("lib")).unwrap();
        lib.save_book(&book("a", "txt", "")).unwrap();
        lib.save_cover("a", &[0xFF, 0xD8, 1, 2]).unwrap();
        lib.toggle_bookmark("a", 0, 1, "đoạn").unwrap();
        lib.upsert_annotation("a", Annotation { color: "green".into(), quote: "x".into(), end: 1, ..Default::default() })
            .unwrap();
        let (to, def) = (d.path().join("moved"), d.path().join("default"));
        move_library(&d.path().join("lib"), &to, &def, &|_| {}, &std::sync::atomic::AtomicBool::new(false)).unwrap();
        assert!(to.join("books/a/cover.jpg").is_file() && to.join("books/a/bookmarks.json").is_file());
        assert!(to.join("books/a/annotations.json").is_file());
        let moved = Library::open(&to).unwrap();
        assert_eq!(moved.load_bookmarks("a").len(), 1);
        assert_eq!(moved.load_annotations("a").len(), 1);
        assert!(moved.load_cover("a").is_some());
        moved.delete_book("a").unwrap();
        assert!(!to.join("books/a").exists());
    }

    #[test]
    fn touch_orders_list_and_meta_has_chapter_paragraphs() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save_book(&book("a", "txt", "")).unwrap();
        lib.save_book(&book("b", "txt", "")).unwrap();
        lib.touch_book("b", Some("read")).unwrap();
        let l = lib.list().unwrap();
        assert_eq!(l[0].id, "b");
        assert_eq!(l[0].chapter_paragraphs, vec![3, 7]);
        assert_eq!(l[0].paragraphs, 10);
        // JSON của BookMeta cũ (không có trường mới) vẫn đọc được
        let old = r#"{"id":"x","title":"t","author":null,"format":"txt","imported_at":"","chapters":1,"paragraphs":1,"words":1,"ocr_pages":0,"translations":[],"progress":null}"#;
        let m: BookMeta = serde_json::from_str(old).unwrap();
        assert!(m.chapter_paragraphs.is_empty() && m.cover.is_none());
    }

    #[test]
    fn ensure_cover_makes_once_and_marks_none() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path().join("lib")).unwrap();
        let img = d.path().join("c.png");
        image::RgbImage::from_pixel(200, 300, image::Rgb([10, 90, 200])).save(&img).unwrap();
        lib.save_book(&book("pic", "image", img.to_str().unwrap())).unwrap();
        lib.save_book(&book("txt", "txt", "")).unwrap();
        lib.save_book(&book("gone", "pdf", "/khong/co/file.pdf")).unwrap();

        assert_eq!(lib.list().unwrap().iter().find(|m| m.id == "pic").unwrap().cover, None);
        let jpg = lib.ensure_cover("pic").unwrap().unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        assert!(d.path().join("lib/books/pic/cover.jpg").is_file());
        let metas = lib.list().unwrap();
        assert_eq!(metas.iter().find(|m| m.id == "pic").unwrap().cover, Some(true));
        // định dạng không có bìa: biết ngay là không có, không tạo file
        assert_eq!(metas.iter().find(|m| m.id == "txt").unwrap().cover, Some(false));
        assert!(lib.ensure_cover("txt").unwrap().is_none());
        // file gốc mất: không có bìa nhưng chưa đánh dấu vĩnh viễn
        assert!(lib.ensure_cover("gone").unwrap().is_none());
        assert_eq!(lib.list().unwrap().iter().find(|m| m.id == "gone").unwrap().cover, None);
        // ảnh hỏng: đánh dấu không có bìa để khỏi thử lại
        let bad = d.path().join("bad.png");
        std::fs::write(&bad, b"hong").unwrap();
        lib.save_book(&book("bad", "image", bad.to_str().unwrap())).unwrap();
        assert!(lib.ensure_cover("bad").unwrap().is_none());
        assert_eq!(lib.list().unwrap().iter().find(|m| m.id == "bad").unwrap().cover, Some(false));
    }
}

#[cfg(test)]
mod index_tests {
    use super::*;
    use crate::model::{Chapter, WebSource};

    fn book(id: &str, chapters: usize) -> Book {
        Book {
            id: id.into(),
            title: id.into(),
            author: None,
            source_file: String::new(),
            format: "txt".into(),
            imported_at: "2026-01-01T00:00:00+07:00".into(),
            ocr_pages: 0,
            language: Some("vi".into()),
            chapters: (0..chapters)
                .map(|i| Chapter { title: format!("C{i}"), paragraphs: vec!["đoạn một hai".into(); 4] })
                .collect(),
            web: None,
        }
    }

    fn web_book(id: &str, urls: &[&str]) -> Book {
        let mut b = book(id, urls.len());
        b.format = "web".into();
        b.web = Some(WebSource {
            url: urls[0].into(),
            kind: "serial".into(),
            chapter_urls: urls.iter().map(|u| u.to_string()).collect(),
            ..Default::default()
        });
        b
    }

    /// `meta.json` đang có phải đúng bằng chỉ mục dựng mới từ dữ liệu thật.
    fn assert_index_matches_data(lib: &Library, id: &str) {
        let on_disk: MetaFile = read_json(&lib.book_dir(id).join("meta.json")).expect("meta.json phải tồn tại");
        let fresh = lib.build_index(&lib.load_book(id).unwrap());
        assert_eq!(on_disk.v, fresh.v);
        assert_eq!(on_disk.stamp, lib.book_stamp(id).unwrap(), "dấu vân tay phải khớp book.json");
        assert_eq!(on_disk.lang, fresh.lang);
        assert_eq!(on_disk.web_keys, fresh.web_keys);
        assert_eq!(serde_json::to_value(&on_disk.meta).unwrap(), serde_json::to_value(&fresh.meta).unwrap());
    }

    fn translation(b: &Book, done: usize) -> Translation {
        let mut t = Translation::empty_for(b, "en");
        let mut n = 0;
        for ch in t.chapters.iter_mut() {
            for p in ch.iter_mut() {
                if n < done {
                    *p = Some("x".into());
                    n += 1;
                }
            }
        }
        t
    }

    #[test]
    fn save_book_writes_index_and_list_uses_it() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        let b = book("a", 3);
        lib.save_book(&b).unwrap();
        assert!(d.path().join("books/a/meta.json").is_file());
        assert_index_matches_data(&lib, "a");
        let m = lib.list().unwrap();
        assert_eq!((m[0].chapters, m[0].paragraphs, m[0].chapter_paragraphs.clone()), (3, 12, vec![4, 4, 4]));
        // list() đọc chỉ mục: sửa meta.json (giữ dấu vân tay) thì list phản ánh → chứng tỏ không đọc book.json
        let mut ix: MetaFile = read_json(&d.path().join("books/a/meta.json")).unwrap();
        ix.meta.title = "từ chỉ mục".into();
        write_json(&d.path().join("books/a/meta.json"), &ix).unwrap();
        assert_eq!(lib.list().unwrap()[0].title, "từ chỉ mục");
        // lưu lại sách → chỉ mục dựng lại đúng
        lib.save_book(&b).unwrap();
        assert_eq!(lib.list().unwrap()[0].title, "a");
    }

    #[test]
    fn save_translation_updates_percent_and_matches_data() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        let b = book("a", 2); // 8 đoạn
        lib.save_book(&b).unwrap();
        assert!(lib.list().unwrap()[0].translations.is_empty());
        lib.save_translation("a", &translation(&b, 2)).unwrap();
        assert_eq!(lib.list().unwrap()[0].translations, vec![("en".to_string(), 25)]);
        assert_index_matches_data(&lib, "a");
        lib.save_translation("a", &translation(&b, 8)).unwrap();
        assert_eq!(lib.list().unwrap()[0].translations, vec![("en".to_string(), 100)]);
        assert_index_matches_data(&lib, "a");
        // ngôn ngữ thứ hai
        let mut t2 = translation(&b, 4);
        t2.lang = "fr".into();
        lib.save_translation("a", &t2).unwrap();
        assert_eq!(lib.list().unwrap()[0].translations, vec![("en".to_string(), 100), ("fr".to_string(), 50)]);
        assert_index_matches_data(&lib, "a");
        // bản dịch dài hơn sách (sách bị nhập lại ngắn đi): % tính như fit_to, không vượt 100
        let mut long = translation(&b, 8);
        long.chapters.push(vec![Some("thừa".into()); 50]);
        lib.save_translation("a", &long).unwrap();
        assert_eq!(lib.list().unwrap()[0].translations[0], ("en".to_string(), 100));
        assert_index_matches_data(&lib, "a");
    }

    #[test]
    fn resaving_longer_book_recomputes_translation_percent() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save_book(&book("a", 2)).unwrap();
        lib.save_translation("a", &translation(&book("a", 2), 8)).unwrap();
        assert_eq!(lib.list().unwrap()[0].translations[0].1, 100);
        lib.save_book(&book("a", 4)).unwrap(); // truyện web thêm chương
        assert_eq!(lib.list().unwrap()[0].translations[0].1, 50);
        assert_eq!(lib.list().unwrap()[0].chapters, 4);
        assert_index_matches_data(&lib, "a");
    }

    #[test]
    fn delete_removes_index_and_web_lookup() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save_book(&web_book("w", &["https://a.example/t/", "https://a.example/t/c1", "https://a.example/t/c2"])).unwrap();
        assert_eq!(lib.find_web_book("https://a.example/t/c2").as_deref(), Some("w"));
        assert_eq!(lib.find_web_book("https://a.example/t/").as_deref(), Some("w"));
        assert!(lib.find_web_book("https://a.example/khac").is_none());
        lib.delete_book("w").unwrap();
        assert!(!d.path().join("books/w/meta.json").exists());
        assert!(lib.find_web_book("https://a.example/t/c2").is_none());
        assert!(lib.list().unwrap().is_empty());
    }

    #[test]
    fn missing_or_stale_index_is_rebuilt_lazily() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        let b = book("old", 2);
        lib.save_book(&b).unwrap();
        lib.save_translation("old", &translation(&b, 4)).unwrap();
        // sách của bản cũ: chưa có meta.json
        std::fs::remove_file(d.path().join("books/old/meta.json")).unwrap();
        let m = lib.list().unwrap();
        assert_eq!(m[0].translations, vec![("en".to_string(), 50)]);
        assert_index_matches_data(&lib, "old");
        // book.json bị sửa ngoài luồng → chỉ mục tự dựng lại
        let mut b2 = book("old", 3);
        b2.title = "đổi tên".into();
        write_json(&d.path().join("books/old/book.json"), &b2).unwrap();
        let m = lib.list().unwrap();
        assert_eq!((m[0].title.as_str(), m[0].chapters), ("đổi tên", 3));
        assert_index_matches_data(&lib, "old");
        // meta.json hỏng → dựng lại
        std::fs::write(d.path().join("books/old/meta.json"), b"{hong").unwrap();
        assert_eq!(lib.list().unwrap()[0].chapters, 3);
        assert_index_matches_data(&lib, "old");
        // thư mục không có book.json bị bỏ qua
        std::fs::create_dir_all(d.path().join("books/rac")).unwrap();
        assert_eq!(lib.list().unwrap().len(), 1);
    }

    #[test]
    fn live_fields_follow_progress_target_and_cover() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save_book(&book("a", 2)).unwrap();
        assert_eq!(lib.list().unwrap()[0].target_lang, "en");
        lib.set_book_target("a", Some("fr")).unwrap();
        assert_eq!(lib.list().unwrap()[0].target_lang, "fr");
        assert!(lib.list().unwrap()[0].progress.is_none());
        lib.save_progress("a", 1, 2).unwrap();
        let p = lib.list().unwrap()[0].progress.clone().unwrap();
        assert_eq!((p.chapter, p.paragraph), (1, 2));
        assert_eq!(lib.list().unwrap()[0].cover, Some(false)); // txt không có bìa
        lib.save_cover("a", &[0xFF, 0xD8, 1]).unwrap();
        assert_eq!(lib.list().unwrap()[0].cover, Some(true));
        assert_eq!(lib.meta_of("a").unwrap().cover, Some(true));
        assert!(lib.meta_of("khong-co").is_err());
    }

    #[test]
    fn move_library_carries_index() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path().join("lib")).unwrap();
        let b = book("a", 2);
        lib.save_book(&b).unwrap();
        lib.save_translation("a", &translation(&b, 6)).unwrap();
        lib.save_book(&book("b", 1)).unwrap();
        std::fs::remove_file(d.path().join("lib/books/b/meta.json")).unwrap(); // sách cũ chưa có chỉ mục
        let to = d.path().join("moved");
        move_library(&d.path().join("lib"), &to, &d.path().join("default"), &|_| {}, &std::sync::atomic::AtomicBool::new(false))
            .unwrap();
        assert!(to.join("books/a/meta.json").is_file());
        let moved = Library::open(&to).unwrap();
        let m = moved.list().unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(m.iter().find(|x| x.id == "a").unwrap().translations, vec![("en".to_string(), 75)]);
        assert_index_matches_data(&moved, "a");
        assert_index_matches_data(&moved, "b"); // tạo lười ở thư viện mới
    }
}
