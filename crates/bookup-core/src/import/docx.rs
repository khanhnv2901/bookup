//! DOCX: đọc word/document.xml, mỗi <w:p> là một đoạn; style Heading1/2/Title là tiêu đề chương.

use super::Imported;
use crate::model::Chapter;
use anyhow::{Context, Result};
use std::io::Read;
use std::path::Path;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub fn import(path: &Path) -> Result<Imported> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).context("file DOCX hỏng")?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .context("DOCX thiếu word/document.xml")?
        .read_to_string(&mut xml)?;

    let title = zip.by_name("docProps/core.xml").ok().and_then(|mut f| {
        let mut s = String::new();
        f.read_to_string(&mut s).ok()?;
        let d = roxmltree::Document::parse(&s).ok()?;
        let t = d.descendants().find(|n| n.tag_name().name() == "title")?.text()?.trim().to_string();
        (!t.is_empty()).then_some(t)
    });
    let author = zip.by_name("docProps/core.xml").ok().and_then(|mut f| {
        let mut s = String::new();
        f.read_to_string(&mut s).ok()?;
        let d = roxmltree::Document::parse(&s).ok()?;
        let t = d.descendants().find(|n| n.tag_name().name() == "creator")?.text()?.trim().to_string();
        (!t.is_empty()).then_some(t)
    });

    let doc = roxmltree::Document::parse(&xml)?;
    let mut items: Vec<(String, bool)> = Vec::new(); // (text, is_heading)
    for p in doc.descendants().filter(|n| n.has_tag_name((W, "p"))) {
        let style = p
            .descendants()
            .find(|n| n.has_tag_name((W, "pStyle")))
            .and_then(|n| n.attribute((W, "val")))
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut text = String::new();
        for n in p.descendants() {
            if n.has_tag_name((W, "t")) {
                text.push_str(n.text().unwrap_or(""));
            } else if n.has_tag_name((W, "tab")) || n.has_tag_name((W, "br")) {
                text.push(' ');
            }
        }
        let text = crate::text::clean(&text);
        if text.is_empty() {
            continue;
        }
        let heading = style == "title"
            || style.starts_with("heading1")
            || style.starts_with("heading2")
            || style == "1"
            || style == "2";
        items.push((text, heading));
    }

    let fallback = title.clone().unwrap_or_else(|| "Toàn văn".into());
    let chapters = if items.iter().filter(|(_, h)| *h).count() >= 2 {
        let mut chapters = Vec::new();
        let mut cur = Chapter { title: fallback.clone(), paragraphs: vec![] };
        for (t, h) in items {
            if h {
                if !cur.paragraphs.is_empty() {
                    chapters.push(cur);
                }
                cur = Chapter { title: t, paragraphs: vec![] };
            } else {
                cur.paragraphs.push(t);
            }
        }
        if !cur.paragraphs.is_empty() {
            chapters.push(cur);
        }
        chapters
    } else {
        crate::text::detect_chapters(items.into_iter().map(|(t, _)| t).collect(), &fallback)
    };
    Ok(Imported { title, author, chapters, ocr_pages: 0 })
}
