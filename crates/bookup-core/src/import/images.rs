//! Nhập ảnh chụp/scan trang sách (một ảnh hoặc cả thư mục) bằng OCR.

use super::{check_cancel, report, Imported, ProgressFn};
use crate::ocr::Ocr;
use crate::settings::OcrSettings;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif"];

pub fn import_dir(dir: &Path, ocr: &OcrSettings, progress: ProgressFn, cancel: &AtomicBool) -> Result<Imported> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str())))
        .collect();
    // Sắp xếp "tự nhiên": trang2 < trang10
    files.sort_by_key(|p| natural_key(&p.file_name().unwrap_or_default().to_string_lossy()));
    if files.is_empty() {
        bail!("Thư mục không có ảnh nào ({})", IMAGE_EXT.join(", "));
    }
    let mut imported = import_files(&files, ocr, progress, cancel)?;
    imported.title = dir.file_name().map(|n| n.to_string_lossy().to_string());
    Ok(imported)
}

pub fn import_files(files: &[PathBuf], ocr: &OcrSettings, progress: ProgressFn, cancel: &AtomicBool) -> Result<Imported> {
    let engine = Ocr::from_settings(ocr)?;
    let mut pages = Vec::with_capacity(files.len());
    for (i, f) in files.iter().enumerate() {
        check_cancel(cancel)?;
        report(progress, "ocr", i, files.len(), format!("OCR ảnh {}/{}", i + 1, files.len()));
        let png = to_png(f)?;
        pages.push(engine.recognize_layout_png(&png)?);
    }
    report(progress, "ocr", files.len(), files.len(), "Đã OCR xong");
    // Mỗi ảnh là một trang: dựng đoạn/chương từ bố cục; không có tiêu đề thì rơi về cách chia theo regex/số từ.
    let blocks = crate::layout::build_blocks(&pages, 0);
    let chapters = crate::layout::chapters_from_blocks(&blocks, "Toàn văn").unwrap_or_else(|| {
        let paragraphs = blocks.into_iter().map(|b| b.text).collect();
        crate::text::detect_chapters(paragraphs, "Toàn văn")
    });
    Ok(Imported { title: None, author: None, chapters, ocr_pages: files.len() })
}

/// Chuẩn hoá ảnh về PNG xám (OCR ổn định hơn với ảnh xám, nhẹ hơn khi truyền).
pub fn to_png(path: &Path) -> Result<Vec<u8>> {
    let img = crate::safe::open_image(path)?;
    let gray = img.to_luma8();
    let mut out = std::io::Cursor::new(Vec::new());
    gray.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

fn natural_key(s: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else {
            if !num.is_empty() {
                out.push((std::mem::take(&mut text), num.parse().unwrap_or(0)));
                num.clear();
            }
            text.push(c.to_ascii_lowercase());
        }
    }
    out.push((text, num.parse().unwrap_or(0)));
    out
}
