//! DOCX: đọc word/document.xml, mỗi <w:p> là một đoạn; style Heading1/2/Title là tiêu đề chương.

use super::Imported;
use crate::model::Chapter;
use anyhow::{Context, Result};
use std::path::Path;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub fn import(path: &Path) -> Result<Imported> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).context("file DOCX hỏng")?;
    let xml = {
        let f = zip.by_name("word/document.xml").context("DOCX thiếu word/document.xml")?;
        crate::text::decode_text(&crate::safe::read_limited(f, crate::safe::MAX_ENTRY_BYTES, "Nội dung DOCX")?)
    };

    // core.xml chỉ đọc một lần; hỏng hay quá lớn thì bỏ qua siêu dữ liệu (không làm hỏng việc nhập).
    let core = match zip.by_name("docProps/core.xml") {
        Ok(f) => crate::safe::read_limited(f, crate::safe::MAX_ENTRY_BYTES, "Siêu dữ liệu DOCX")
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        Err(_) => None,
    };
    let core_field = |tag: &str| -> Option<String> {
        let d = roxmltree::Document::parse(core.as_deref()?).ok()?;
        let t = d.descendants().find(|n| n.tag_name().name() == tag)?.text()?.trim().to_string();
        (!t.is_empty()).then_some(t)
    };
    let title = core_field("title");
    let author = core_field("creator");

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
        let heading =
            style == "title" || style.starts_with("heading1") || style.starts_with("heading2") || style == "1" || style == "2";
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_docx(path: &Path, document: &[u8], core: Option<&[u8]>) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("word/document.xml", o).unwrap();
        z.write_all(document).unwrap();
        if let Some(c) = core {
            z.start_file("docProps/core.xml", o).unwrap();
            z.write_all(c).unwrap();
        }
        z.finish().unwrap();
    }

    const DOC: &str = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Xin chào</w:t></w:r></w:p></w:body></w:document>"#;

    #[test]
    fn docx_binh_thuong_doc_duoc_title_va_author() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.docx");
        let core = r#"<cp:coreProperties xmlns:cp="x" xmlns:dc="y"><dc:title>Tên sách</dc:title><dc:creator>Tác giả</dc:creator></cp:coreProperties>"#;
        make_docx(&p, DOC.as_bytes(), Some(core.as_bytes()));
        let im = import(&p).unwrap();
        assert_eq!(im.title.as_deref(), Some("Tên sách"));
        assert_eq!(im.author.as_deref(), Some("Tác giả"));
    }

    #[test]
    fn docx_bomb_document_xml_bi_tu_choi() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("bomb.docx");
        // ~65 MB toàn khoảng trắng: nén còn vài chục KB nhưng giải nén vượt trần.
        let mut big = DOC.as_bytes().to_vec();
        big.extend(std::iter::repeat_n(b' ', crate::safe::MAX_ENTRY_BYTES as usize + 1024));
        make_docx(&p, &big, None);
        assert!(std::fs::metadata(&p).unwrap().len() < 1024 * 1024);
        let err = import(&p).err().expect("phải bị từ chối").to_string();
        assert!(err.contains(crate::safe::TOO_BIG_MARK), "{err}");
    }

    #[test]
    fn docx_bomb_core_xml_bi_bo_qua_khong_lam_hong_nhap() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("bomb2.docx");
        let big = vec![b' '; crate::safe::MAX_ENTRY_BYTES as usize + 1024];
        make_docx(&p, DOC.as_bytes(), Some(&big));
        let im = import(&p).unwrap();
        assert!(im.title.is_none() && im.author.is_none());
        assert!(!im.chapters.is_empty());
    }
}
