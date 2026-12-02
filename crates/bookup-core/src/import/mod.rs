//! Nhập sách từ nhiều định dạng.

pub mod docx;
pub mod epub;
pub mod html;
pub mod images;
pub mod mobi;
pub mod pdf;

use crate::model::{Book, Chapter};
use crate::settings::OcrSettings;
use anyhow::{bail, Result};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Serialize)]
pub struct ImportProgress {
    pub stage: String,
    pub current: usize,
    pub total: usize,
    pub message: String,
}

/// Thông điệp lỗi khi người dùng hủy nhập (UI nhận biết bằng [`is_cancelled`]).
pub const CANCELLED: &str = "Đã hủy nhập sách.";

pub fn is_cancelled(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.to_string() == CANCELLED)
}

/// Kiểm tra cờ hủy (gọi giữa các trang OCR / giữa các bước nặng).
pub fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        bail!(CANCELLED);
    }
    Ok(())
}

pub type ProgressFn<'a> = &'a (dyn Fn(ImportProgress) + Send + Sync);

pub fn report(p: ProgressFn, stage: &str, current: usize, total: usize, message: impl Into<String>) {
    p(ImportProgress { stage: stage.into(), current, total, message: message.into() });
}

/// Kết quả thô từ một bộ đọc định dạng.
pub struct Imported {
    pub title: Option<String>,
    pub author: Option<String>,
    pub chapters: Vec<Chapter>,
    pub ocr_pages: usize,
}

pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "pdf", "epub", "mobi", "azw", "azw3", "docx", "txt", "md", "markdown", "html", "htm", "xhtml", "png", "jpg", "jpeg", "tif",
    "tiff", "bmp", "webp", "gif",
];

pub fn format_of(path: &Path) -> Option<&'static str> {
    if path.is_dir() {
        return Some("images");
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "pdf" => "pdf",
        "epub" => "epub",
        "docx" => "docx",
        "txt" => "txt",
        "md" | "markdown" => "md",
        "html" | "htm" | "xhtml" => "html",
        "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" | "webp" | "gif" => "image",
        "mobi" | "azw" | "azw3" => "kindle",
        "kfx" => "kfx",
        "doc" => "doc",
        _ => return None,
    })
}

/// Nhập một file (hoặc một thư mục ảnh chụp trang sách) thành [`Book`].
pub fn import_file(path: &Path, ocr: &OcrSettings, progress: ProgressFn) -> Result<Book> {
    import_file_cancellable(path, ocr, progress, &AtomicBool::new(false))
}

/// Như [`import_file`] nhưng kiểm tra `cancel` giữa các trang OCR; bị hủy thì trả lỗi [`CANCELLED`]
/// và không để lại gì (hàm này không ghi file nào).
pub fn import_file_cancellable(path: &Path, ocr: &OcrSettings, progress: ProgressFn, cancel: &AtomicBool) -> Result<Book> {
    check_cancel(cancel)?;
    if !path.exists() {
        bail!("không tìm thấy file: {}", path.display());
    }
    let format = format_of(path).unwrap_or("unknown");
    report(progress, "read", 0, 1, format!("Đang đọc {}", path.display()));

    let imported = match format {
        "pdf" => pdf::import(path, ocr, progress, cancel)?,
        "epub" => epub::import(path)?,
        "docx" => docx::import(path)?,
        "txt" | "md" => import_plain(path, format == "md")?,
        "html" => import_html(path)?,
        "image" => images::import_files(&[path.to_path_buf()], ocr, progress, cancel)?,
        "images" => images::import_dir(path, ocr, progress, cancel)?,
        "kindle" => mobi::import(path)?,
        "kfx" => bail!(mobi::KFX_MSG),
        "doc" => bail!("File .doc (Word 97-2003) chưa hỗ trợ. Hãy mở bằng Word và lưu thành .docx."),
        _ => bail!("Định dạng chưa hỗ trợ: {}. Hỗ trợ: {}", path.display(), SUPPORTED_EXTENSIONS.join(", ")),
    };

    check_cancel(cancel)?;
    let mut chapters: Vec<Chapter> = imported
        .chapters
        .into_iter()
        .map(|mut c| {
            c.paragraphs.retain(|p| !p.trim().is_empty());
            c
        })
        .filter(|c| !c.paragraphs.is_empty())
        .collect();
    if chapters.is_empty() {
        bail!("Không trích xuất được chữ nào từ file. Nếu là sách scan, hãy kiểm tra cài đặt OCR.");
    }
    // Chương quá dài (vd PDF không mục lục) => chia nhỏ để đọc/dịch thoải mái.
    chapters = chapters
        .into_iter()
        .flat_map(|c| {
            let words: usize = c.paragraphs.iter().map(|p| crate::text::word_count(p)).sum();
            if words > 12_000 {
                let title = c.title.clone();
                crate::text::chunk_by_words(c.paragraphs, 5000, &title)
            } else {
                vec![c]
            }
        })
        .collect();

    let file_stem = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_else(|| "Sách".into());
    let title = imported.title.filter(|t| t.chars().count() > 1).unwrap_or(file_stem);
    let short = uuid::Uuid::new_v4().simple().to_string();
    let id = format!("{}-{}", crate::text::slugify(&title), &short[..6]);

    let language = crate::text::detect_book_lang(chapters.iter().flat_map(|c| c.paragraphs.iter()));
    Ok(Book {
        id,
        title,
        author: imported.author,
        source_file: path.display().to_string(),
        format: format.to_string(),
        imported_at: chrono::Local::now().to_rfc3339(),
        ocr_pages: imported.ocr_pages,
        language,
        chapters,
        web: None,
    })
}

fn import_plain(path: &Path, markdown: bool) -> Result<Imported> {
    let text = crate::text::decode_text(&std::fs::read(path)?);
    let mut paragraphs = crate::text::split_blank_lines(&text);
    let mut title = None;
    if markdown {
        if let Some(first) = paragraphs.first() {
            if let Some(t) = first.strip_prefix("# ") {
                title = Some(t.trim().to_string());
                paragraphs.remove(0);
            }
        }
        // Bỏ bớt cú pháp markdown đơn giản.
        for p in paragraphs.iter_mut() {
            if !p.starts_with('#') {
                *p = p.replace("**", "").replace("__", "");
            }
        }
    }
    let fallback = title.clone().unwrap_or_else(|| "Toàn văn".into());
    Ok(Imported { title, author: None, chapters: crate::text::detect_chapters(paragraphs, &fallback), ocr_pages: 0 })
}

fn import_html(path: &Path) -> Result<Imported> {
    let text = crate::text::decode_text(&std::fs::read(path)?);
    let doc = html::parse(&text);
    let mut chapters = Vec::new();
    let mut cur = Chapter { title: doc.title.clone().unwrap_or_else(|| "Toàn văn".into()), paragraphs: vec![] };
    let has_headings = doc.blocks.iter().filter(|b| matches!(b.heading, Some(1 | 2))).count() >= 2;
    for b in doc.blocks {
        if has_headings && matches!(b.heading, Some(1 | 2)) {
            if !cur.paragraphs.is_empty() {
                chapters.push(cur);
            }
            cur = Chapter { title: b.text, paragraphs: vec![] };
        } else {
            cur.paragraphs.push(b.text);
        }
    }
    if !cur.paragraphs.is_empty() {
        chapters.push(cur);
    }
    Ok(Imported { title: doc.title, author: None, chapters, ocr_pages: 0 })
}
