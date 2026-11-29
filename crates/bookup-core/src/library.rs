//! Thư viện sách lưu trên đĩa:
//!
//! ```text
//! <root>/settings.json
//! <root>/books/<id>/book.json
//! <root>/books/<id>/translation.<lang>.json
//! <root>/books/<id>/progress.json
//! ```

use crate::model::{Book, BookMeta, Progress, Translation};
use crate::settings::Settings;
use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(root.join("books"))
            .with_context(|| format!("không tạo được thư mục thư viện {}", root.display()))?;
        Ok(Self { root })
    }

    /// Thư mục mặc định: %APPDATA%\BookUp (Windows) / ~/.local/share/BookUp.
    pub fn default_root() -> PathBuf {
        dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("BookUp")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn book_dir(&self, id: &str) -> PathBuf {
        // id chỉ gồm [a-z0-9-] nên an toàn làm tên thư mục
        self.root.join("books").join(id)
    }

    pub fn load_settings(&self) -> Settings {
        let mut s: Settings = read_json(&self.root.join("settings.json")).unwrap_or_default();
        s.normalize();
        s
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        write_json(&self.root.join("settings.json"), s)
    }

    pub fn save_book(&self, book: &Book) -> Result<()> {
        let dir = self.book_dir(&book.id);
        std::fs::create_dir_all(&dir)?;
        write_json(&dir.join("book.json"), book)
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
        write_json(&path, t)
    }

    pub fn load_progress(&self, id: &str) -> Option<Progress> {
        read_json(&self.book_dir(id).join("progress.json")).ok()
    }

    pub fn save_progress(&self, id: &str, chapter: usize, paragraph: usize) -> Result<()> {
        validate_id(id)?;
        let p = Progress { chapter, paragraph, updated_at: chrono::Local::now().to_rfc3339() };
        write_json(&self.book_dir(id).join("progress.json"), &p)
    }

    pub fn list(&self) -> Result<Vec<BookMeta>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(self.root.join("books"))? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().to_string();
            let Ok(book) = self.load_book(&id) else { continue };
            out.push(self.meta(&book));
        }
        out.sort_by(|a, b| {
            let ka = a.progress.as_ref().map(|p| p.updated_at.clone()).unwrap_or_else(|| a.imported_at.clone());
            let kb = b.progress.as_ref().map(|p| p.updated_at.clone()).unwrap_or_else(|| b.imported_at.clone());
            kb.cmp(&ka)
        });
        Ok(out)
    }

    pub fn meta(&self, book: &Book) -> BookMeta {
        let total = book.paragraph_count().max(1);
        let mut translations = Vec::new();
        if let Ok(rd) = std::fs::read_dir(self.book_dir(&book.id)) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(lang) = name.strip_prefix("translation.").and_then(|s| s.strip_suffix(".json")) {
                    let t = self.load_translation(book, lang);
                    let pct = (t.translated_count() * 100 / total).min(100) as u8;
                    translations.push((lang.to_string(), pct));
                }
            }
        }
        BookMeta {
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
            translations,
            progress: self.load_progress(&book.id),
        }
    }
}

fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        anyhow::bail!("id sách không hợp lệ: {id}");
    }
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let data = std::fs::read(path)?;
    Ok(serde_json::from_slice(&data)?)
}

/// Ghi qua file tạm rồi đổi tên để không bao giờ để lại JSON hỏng.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
