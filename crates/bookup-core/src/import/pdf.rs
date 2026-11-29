//! PDF: trích lớp chữ có sẵn; trang nào không có chữ (sách scan) thì render
//! thành ảnh và OCR. Chia chương theo mục lục (bookmark) nếu có.

use super::{report, Imported, ProgressFn};
use crate::model::Chapter;
use crate::ocr::Ocr;
use crate::settings::OcrSettings;
use anyhow::{bail, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub fn import(path: &Path, ocr: &OcrSettings, progress: ProgressFn) -> Result<Imported> {
    let bytes = std::fs::read(path)?;
    report(progress, "extract", 0, 1, "Đang trích xuất lớp chữ của PDF");

    // pdf-extract có thể panic với PDF lạ -> bắt lại, coi như không có lớp chữ.
    let mut pages: Vec<String> = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes))
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    let lo = lopdf::Document::load_mem(&bytes).ok();
    let lo_pages = lo.as_ref().map(|d| d.get_pages().len()).unwrap_or(0);

    #[cfg(windows)]
    let renderer = crate::winrt::PdfRenderer::open(path).ok();
    #[cfg(windows)]
    let render_pages = renderer.as_ref().and_then(|r| r.page_count().ok()).unwrap_or(0) as usize;
    #[cfg(not(windows))]
    let render_pages = 0usize;

    let page_count = pages.len().max(lo_pages).max(render_pages);
    if page_count == 0 {
        bail!("Không đọc được PDF (file hỏng hoặc có mật khẩu)");
    }
    pages.resize(page_count, String::new());

    let min_chars = ocr.min_chars_per_page.max(1);
    let need_ocr: Vec<usize> = (0..page_count)
        .filter(|&i| pages[i].chars().filter(|c| !c.is_whitespace()).count() < min_chars)
        .collect();

    let mut ocr_pages = 0;
    if !need_ocr.is_empty() {
        let mostly_scanned = need_ocr.len() * 2 > page_count;
        match Ocr::from_settings(ocr) {
            Ok(engine) => {
                #[cfg(windows)]
                {
                    let Some(r) = renderer.as_ref() else {
                        bail!("Không render được trang PDF để OCR");
                    };
                    for (n, &i) in need_ocr.iter().enumerate() {
                        report(
                            progress,
                            "ocr",
                            n,
                            need_ocr.len(),
                            format!("OCR trang {} ({}/{}) bằng {}", i + 1, n + 1, need_ocr.len(), engine.name()),
                        );
                        let png = r.render_png(i as u32, 2000)?;
                        pages[i] = engine.recognize_png(&png)?;
                        ocr_pages += 1;
                    }
                    report(progress, "ocr", need_ocr.len(), need_ocr.len(), "Đã OCR xong");
                }
                #[cfg(not(windows))]
                {
                    let _ = engine;
                    if mostly_scanned {
                        bail!("OCR PDF scan hiện chỉ hỗ trợ trên Windows");
                    }
                }
            }
            // Chỉ vài trang trống (bìa, trang trắng) thì bỏ qua; sách scan thì báo lỗi.
            Err(e) if mostly_scanned => return Err(e),
            Err(_) => {}
        }
    }

    report(progress, "layout", 0, 1, "Đang dựng lại đoạn văn và chương");
    strip_running_lines(&mut pages);

    let title = lo.as_ref().and_then(info_title);
    let author = lo.as_ref().and_then(info_author);
    let toc = lo.as_ref().map(read_toc).unwrap_or_default();

    let chapters = if toc.len() >= 2 {
        chapters_from_toc(&pages, &toc)
    } else {
        let all = pages.join("\n");
        let paragraphs = crate::text::lines_to_paragraphs(&all);
        let by_heading = crate::text::detect_chapters(paragraphs.clone(), title.as_deref().unwrap_or("Toàn văn"));
        if by_heading.len() >= 2 && by_heading.iter().all(|c| !c.title.starts_with("Phần ")) {
            by_heading
        } else {
            // Không có mục lục lẫn tiêu đề: chia mỗi 10 trang.
            let mut chapters = Vec::new();
            for (k, group) in pages.chunks(10).enumerate() {
                let paragraphs = crate::text::lines_to_paragraphs(&group.join("\n"));
                if !paragraphs.is_empty() {
                    let start = k * 10 + 1;
                    let end = (start + group.len() - 1).min(page_count);
                    chapters.push(Chapter { title: format!("Trang {start}–{end}"), paragraphs });
                }
            }
            chapters
        }
    };

    Ok(Imported { title, author, chapters, ocr_pages })
}

/// Bỏ header/footer lặp lại (tên sách, tên chương, số trang) ở đầu/cuối mỗi trang.
fn strip_running_lines(pages: &mut [String]) {
    if pages.len() < 6 {
        return;
    }
    let key = |l: &str| -> String {
        l.chars().filter(|c| !c.is_ascii_digit()).collect::<String>().trim().to_lowercase()
    };
    let mut freq: HashMap<String, usize> = HashMap::new();
    for p in pages.iter() {
        let lines: Vec<&str> = p.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut seen = HashSet::new();
        for l in lines.iter().take(2).chain(lines.iter().rev().take(2)) {
            let k = key(l);
            if !k.is_empty() && seen.insert(k.clone()) {
                *freq.entry(k).or_default() += 1;
            }
        }
    }
    let threshold = (pages.len() / 3).max(3);
    let frequent: HashSet<String> = freq.into_iter().filter(|(_, n)| *n >= threshold).map(|(k, _)| k).collect();
    if frequent.is_empty() {
        return;
    }
    for p in pages.iter_mut() {
        let lines: Vec<&str> = p.lines().collect();
        let non_empty: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(i, _)| i).collect();
        let edge: HashSet<usize> = non_empty.iter().take(2).chain(non_empty.iter().rev().take(2)).copied().collect();
        let kept: Vec<&str> = lines
            .iter()
            .enumerate()
            .filter(|(i, l)| !(edge.contains(i) && frequent.contains(&key(l.trim()))))
            .map(|(_, l)| *l)
            .collect();
        *p = kept.join("\n");
    }
}

/// (tiêu đề, trang bắt đầu 1-based) của các mục cấp cao nhất.
fn read_toc(doc: &lopdf::Document) -> Vec<(String, usize)> {
    let Ok(toc) = doc.get_toc() else { return vec![] };
    let min_level = toc.toc.iter().map(|t| t.level).min().unwrap_or(1);
    let mut entries: Vec<(String, usize)> = toc
        .toc
        .iter()
        .filter(|t| t.level == min_level && t.page > 0)
        .map(|t| (crate::text::clean(&t.title), t.page))
        .collect();
    entries.sort_by_key(|e| e.1);
    entries.dedup_by_key(|e| e.1);
    entries
}

fn chapters_from_toc(pages: &[String], toc: &[(String, usize)]) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let first = toc[0].1.saturating_sub(1).min(pages.len());
    if first > 0 {
        let paragraphs = crate::text::lines_to_paragraphs(&pages[..first].join("\n"));
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: "Mở đầu".into(), paragraphs });
        }
    }
    for (k, (title, start)) in toc.iter().enumerate() {
        let s = start.saturating_sub(1).min(pages.len());
        let e = toc.get(k + 1).map(|n| n.1.saturating_sub(1)).unwrap_or(pages.len()).min(pages.len());
        if s >= e {
            continue;
        }
        let mut paragraphs = crate::text::lines_to_paragraphs(&pages[s..e].join("\n"));
        // Bỏ dòng tiêu đề lặp ở đầu chương.
        if paragraphs.first().is_some_and(|p| p.eq_ignore_ascii_case(title)) {
            paragraphs.remove(0);
        }
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: title.clone(), paragraphs });
        }
    }
    chapters
}

fn info_string(doc: &lopdf::Document, key: &[u8]) -> Option<String> {
    let info = doc.trailer.get(b"Info").ok()?;
    let dict = match info {
        lopdf::Object::Reference(id) => doc.get_dictionary(*id).ok()?,
        lopdf::Object::Dictionary(d) => d,
        _ => return None,
    };
    let raw = match dict.get(key).ok()? {
        lopdf::Object::String(bytes, _) => bytes.clone(),
        lopdf::Object::Reference(id) => match doc.get_object(*id).ok()? {
            lopdf::Object::String(bytes, _) => bytes.clone(),
            _ => return None,
        },
        _ => return None,
    };
    let s = if raw.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = raw[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        raw.iter().map(|&b| b as char).collect()
    };
    let s = crate::text::clean(&s);
    (s.chars().count() > 1 && !s.to_lowercase().starts_with("microsoft word")).then_some(s)
}

fn info_title(doc: &lopdf::Document) -> Option<String> {
    info_string(doc, b"Title")
}

fn info_author(doc: &lopdf::Document) -> Option<String> {
    info_string(doc, b"Author")
}
