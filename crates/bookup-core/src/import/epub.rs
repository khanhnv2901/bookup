//! EPUB = file zip chứa XHTML. Đọc container.xml -> OPF -> spine theo thứ tự.

use super::html;
use super::Imported;
use crate::model::Chapter;
use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::path::Path;

pub fn import(path: &Path) -> Result<Imported> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).context("file EPUB hỏng (không phải zip)")?;
    let mut budget = crate::safe::MAX_TOTAL_BYTES;

    let container = read_entry(&mut zip, "META-INF/container.xml", &mut budget)?;
    let cdoc = roxmltree::Document::parse(&container)?;
    let opf_path = cdoc
        .descendants()
        .find(|n| n.has_tag_name("rootfile") || n.tag_name().name() == "rootfile")
        .and_then(|n| n.attribute("full-path"))
        .ok_or_else(|| anyhow!("EPUB thiếu rootfile"))?
        .to_string();
    let opf_dir = opf_path.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();

    let opf = read_entry(&mut zip, &opf_path, &mut budget)?;
    let odoc = roxmltree::Document::parse(&opf)?;
    let text_of = |name: &str| {
        odoc.descendants()
            .find(|n| n.tag_name().name() == name)
            .and_then(|n| n.text())
            .map(crate::text::clean)
            .filter(|t| !t.is_empty())
    };
    let title = text_of("title");
    let author = text_of("creator");

    // manifest: id -> (href, media-type, properties)
    let mut manifest: HashMap<String, (String, String, String)> = HashMap::new();
    for n in odoc.descendants().filter(|n| n.tag_name().name() == "item") {
        if let (Some(id), Some(href)) = (n.attribute("id"), n.attribute("href")) {
            manifest.insert(
                id.to_string(),
                (
                    resolve(&opf_dir, href),
                    n.attribute("media-type").unwrap_or("").to_string(),
                    n.attribute("properties").unwrap_or("").to_string(),
                ),
            );
        }
    }
    let spine: Vec<String> = odoc
        .descendants()
        .filter(|n| n.tag_name().name() == "itemref")
        .filter(|n| n.attribute("linear") != Some("no"))
        .filter_map(|n| n.attribute("idref").map(String::from))
        .collect();

    let toc = read_toc(&mut zip, &manifest, &mut budget).unwrap_or_default();

    let mut chapters = Vec::new();
    for idref in spine {
        let Some((href, media, _)) = manifest.get(&idref) else { continue };
        if !(media.contains("html") || href.ends_with(".html") || href.ends_with(".xhtml") || href.ends_with(".htm")) {
            continue;
        }
        let content = match read_entry(&mut zip, href, &mut budget) {
            Ok(c) => c,
            // Vượt trần giải nén là dấu hiệu file độc hại: dừng hẳn, không lặng lẽ bỏ qua chương.
            Err(e) if e.to_string().contains(crate::safe::TOO_BIG_MARK) => return Err(e),
            Err(_) => continue,
        };
        let doc = html::parse(&content);
        if doc.blocks.is_empty() {
            continue;
        }
        let mut blocks = doc.blocks;
        let first_heading = blocks.iter().position(|b| b.heading.is_some());
        let title = toc
            .get(href.as_str())
            .cloned()
            .or_else(|| first_heading.map(|i| blocks[i].text.clone()))
            .or(doc.title.clone())
            .unwrap_or_else(|| format!("Chương {}", chapters.len() + 1));
        // Bỏ tiêu đề trùng ở đầu chương.
        if let Some(i) = first_heading {
            if i <= 1 && blocks[i].text.eq_ignore_ascii_case(&title) {
                blocks.remove(i);
            }
        }
        let paragraphs: Vec<String> = blocks.into_iter().map(|b| b.text).collect();
        if paragraphs.is_empty() {
            continue;
        }
        chapters.push(Chapter { title, paragraphs });
    }

    if chapters.is_empty() {
        anyhow::bail!("EPUB không có nội dung văn bản (có thể là sách toàn ảnh hoặc có DRM)");
    }
    Ok(Imported { title, author, chapters, ocr_pages: 0 })
}

/// Đọc một mục trong EPUB, có trần mỗi mục và trần tổng (`budget` = số byte còn được giải nén).
fn read_entry<R: std::io::Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str, budget: &mut u64) -> Result<String> {
    let f = zip.by_name(name).with_context(|| format!("EPUB thiếu {name}"))?;
    let max = crate::safe::MAX_ENTRY_BYTES.min(*budget);
    let buf = crate::safe::read_limited(f, max, &format!("Mục «{name}» trong EPUB"))?;
    *budget -= buf.len() as u64;
    Ok(crate::text::decode_text(&buf))
}

/// Nối đường dẫn tương đối trong zip, xử lý "../" và %20.
fn resolve(base_dir: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or(href);
    let href = urlencoding::decode(href).map(|s| s.into_owned()).unwrap_or_else(|_| href.to_string());
    let mut parts: Vec<&str> = if base_dir.is_empty() { vec![] } else { base_dir.split('/').collect() };
    for seg in href.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Đọc mục lục (EPUB3 nav hoặc EPUB2 NCX) -> map href -> tiêu đề.
fn read_toc<R: std::io::Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
    manifest: &HashMap<String, (String, String, String)>,
    budget: &mut u64,
) -> Result<HashMap<String, String>> {
    let mut map = HashMap::new();
    if let Some((href, _, _)) = manifest.values().find(|(_, _, props)| props.split_whitespace().any(|p| p == "nav")) {
        let dir = href.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let content = read_entry(zip, href, budget)?;
        // Tìm các <a href="...">tiêu đề</a> trong nav.
        let mut rest = content.as_str();
        while let Some(pos) = rest.find("<a ") {
            rest = &rest[pos..];
            let Some(close) = rest.find("</a>") else { break };
            let tag = &rest[..close];
            if let Some(h) = tag.find("href=\"").map(|i| &tag[i + 6..]).and_then(|s| s.split('"').next()) {
                let text_start = tag.find('>').map(|i| i + 1).unwrap_or(0);
                let text = html::parse(&tag[text_start..]).blocks.into_iter().map(|b| b.text).collect::<Vec<_>>().join(" ");
                let key = resolve(dir, h);
                if !text.is_empty() {
                    map.entry(key).or_insert(text);
                }
            }
            rest = &rest[close + 4..];
        }
        if !map.is_empty() {
            return Ok(map);
        }
    }
    if let Some((href, _, _)) = manifest.values().find(|(_, m, _)| m == "application/x-dtbncx+xml") {
        let dir = href.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let content = read_entry(zip, href, budget)?;
        let doc = roxmltree::Document::parse(&content)?;
        for np in doc.descendants().filter(|n| n.tag_name().name() == "navPoint") {
            let label = np.descendants().find(|n| n.tag_name().name() == "text").and_then(|n| n.text()).map(crate::text::clean);
            let src = np.children().find(|n| n.tag_name().name() == "content").and_then(|n| n.attribute("src"));
            if let (Some(label), Some(src)) = (label, src) {
                map.entry(resolve(dir, src)).or_insert(label);
            }
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    #[test]
    fn resolve_paths() {
        assert_eq!(super::resolve("OEBPS/text", "../images/a%20b.png"), "OEBPS/images/a b.png");
        assert_eq!(super::resolve("", "ch1.xhtml#x"), "ch1.xhtml");
    }

    /// Zip bomb nhỏ: một mục XHTML giải nén vượt trần phải báo lỗi rõ ràng, không phình RAM.
    #[test]
    fn zip_bomb_bi_chan() {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            w.start_file("META-INF/container.xml", o).unwrap();
            // 65 MB số 0 nén còn vài chục KB.
            let chunk = vec![b' '; 1024 * 1024];
            for _ in 0..(crate::safe::MAX_ENTRY_BYTES / 1024 / 1024 + 1) {
                w.write_all(&chunk).unwrap();
            }
            w.finish().unwrap();
        }
        let bytes = buf.into_inner();
        assert!(bytes.len() < 1024 * 1024, "zip bomb thử phải nhỏ, thực tế {}", bytes.len());
        let dir = std::env::temp_dir().join(format!("bookup-bomb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bomb.epub");
        std::fs::write(&path, bytes).unwrap();
        let err = super::import(&path).err().expect("phải lỗi").to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(err.contains("quá lớn"), "{err}");
    }
}
