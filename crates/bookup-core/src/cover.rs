//! Ảnh bìa nhỏ (`cover.jpg` trong thư mục sách): EPUB lấy ảnh bìa có sẵn, PDF render trang 1,
//! file ảnh dùng chính ảnh đó. Các định dạng khác không có bìa (UI vẽ monogram).

use anyhow::{anyhow, Context, Result};
use std::io::Read;
use std::path::Path;

/// Kích thước tối đa của bìa lưu lại (tỉ lệ giữ nguyên; đủ nét cho thẻ ~200px ở màn hình 2x).
pub const MAX_W: u32 = 360;
pub const MAX_H: u32 = 540;

/// Định dạng có thể có bìa thật.
pub fn can_have_cover(format: &str) -> bool {
    matches!(format, "pdf" | "epub" | "kindle" | "image" | "images")
}

/// Thu nhỏ ảnh bất kỳ (PNG/JPEG/…) về JPEG ≤ MAX_W×MAX_H.
pub fn thumbnail_jpeg(bytes: &[u8]) -> Result<Vec<u8>> {
    let img = crate::safe::decode_image(bytes).context("không đọc được ảnh bìa")?;
    let small = img.thumbnail(MAX_W, MAX_H).to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

/// Lấy bìa (JPEG đã thu nhỏ) từ file nguồn; `None` nếu không có / không lấy được.
pub fn extract(source: &Path, format: &str) -> Option<Vec<u8>> {
    let raw = match format {
        "epub" => epub_cover(source).ok().flatten()?,
        "kindle" => crate::import::mobi::cover(source).ok().flatten()?,
        "pdf" => pdf_cover(source).ok()?,
        "image" => read_capped(source)?,
        "images" => first_image_in(source)?,
        _ => return None,
    };
    thumbnail_jpeg(&raw).ok()
}

fn pdf_cover(path: &Path) -> Result<Vec<u8>> {
    let r = crate::pdf_render::PdfRenderer::open(path)?;
    if r.page_count()? == 0 {
        return Err(anyhow!("PDF không có trang"));
    }
    r.render_png(0, MAX_W * 2)
}

/// Đọc file ảnh nguồn nhưng bỏ qua nếu quá lớn (tránh nạp file khổng lồ vào RAM).
fn read_capped(p: &Path) -> Option<Vec<u8>> {
    if std::fs::metadata(p).ok()?.len() > crate::safe::MAX_TOTAL_BYTES {
        return None;
    }
    std::fs::read(p).ok()
}

fn first_image_in(dir: &Path) -> Option<Vec<u8>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                ["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif"].contains(&e.to_ascii_lowercase().as_str())
            })
        })
        .collect();
    files.sort();
    read_capped(files.first()?)
}

/// Ảnh bìa khai báo trong OPF: `properties="cover-image"` (EPUB3), `<meta name="cover">` (EPUB2),
/// rồi đến mục ảnh có id/tên chứa "cover".
pub fn epub_cover(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?).context("file EPUB hỏng")?;
    let container = read_text(&mut zip, "META-INF/container.xml")?;
    let cdoc = roxmltree::Document::parse(&container)?;
    let Some(opf_path) = cdoc.descendants().find(|n| n.tag_name().name() == "rootfile").and_then(|n| n.attribute("full-path"))
    else {
        return Ok(None);
    };
    let opf_dir = opf_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let opf = read_text(&mut zip, opf_path)?;
    let doc = roxmltree::Document::parse(&opf)?;
    // (id, href, properties) của các mục ảnh
    let items: Vec<(String, String, String)> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "item")
        .filter(|n| n.attribute("media-type").is_some_and(|m| m.starts_with("image/")))
        .filter_map(|n| {
            Some((
                n.attribute("id")?.to_string(),
                n.attribute("href")?.to_string(),
                n.attribute("properties").unwrap_or("").to_string(),
            ))
        })
        .collect();
    let meta_id = doc
        .descendants()
        .find(|n| n.tag_name().name() == "meta" && n.attribute("name") == Some("cover"))
        .and_then(|n| n.attribute("content"));
    let pick = items
        .iter()
        .find(|i| i.2.split_whitespace().any(|p| p == "cover-image"))
        .or_else(|| meta_id.and_then(|id| items.iter().find(|i| i.0 == id)))
        .or_else(|| items.iter().find(|i| i.0.to_lowercase().contains("cover") || i.1.to_lowercase().contains("cover")));
    let Some((_, href, _)) = pick else { return Ok(None) };
    let name = resolve(opf_dir, href);
    let f = zip.by_name(&name).with_context(|| format!("EPUB thiếu {name}"))?;
    Ok(Some(crate::safe::read_limited(f, crate::safe::MAX_ENTRY_BYTES, "Ảnh bìa EPUB")?))
}

fn read_text<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Result<String> {
    let f = zip.by_name(name).with_context(|| format!("EPUB thiếu {name}"))?;
    Ok(crate::text::decode_text(&crate::safe::read_limited(f, crate::safe::MAX_ENTRY_BYTES, "Mục EPUB")?))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 40, 40]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn epub_with(dir: &Path, opf_item: &str, meta: &str) -> std::path::PathBuf {
        let p = dir.join("b.epub");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("META-INF/container.xml", o).unwrap();
        z.write_all(br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#).unwrap();
        z.start_file("OEBPS/content.opf", o).unwrap();
        z.write_all(format!(r#"<package><metadata>{meta}</metadata><manifest>{opf_item}</manifest></package>"#).as_bytes())
            .unwrap();
        z.start_file("OEBPS/img/c x.png", o).unwrap();
        z.write_all(&png(800, 1200)).unwrap();
        z.finish().unwrap();
        p
    }

    #[test]
    fn thumbnail_shrinks_to_jpeg_keeping_ratio() {
        let jpg = thumbnail_jpeg(&png(1000, 1500)).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        let img = image::load_from_memory(&jpg).unwrap();
        assert!(img.width() <= MAX_W && img.height() <= MAX_H);
        assert!((img.height() as f32 / img.width() as f32 - 1.5).abs() < 0.05);
        assert!(thumbnail_jpeg(b"khong phai anh").is_err());
    }

    #[test]
    fn epub_cover_by_properties_meta_and_name() {
        let d = tempfile::tempdir().unwrap();
        let p = epub_with(d.path(), r#"<item id="i" href="img/c%20x.png" media-type="image/png" properties="cover-image"/>"#, "");
        assert!(extract(&p, "epub").is_some());
        let p = epub_with(
            d.path(),
            r#"<item id="pic" href="img/c%20x.png" media-type="image/png"/>"#,
            r#"<meta name="cover" content="pic"/>"#,
        );
        assert!(extract(&p, "epub").is_some());
        let p = epub_with(d.path(), r#"<item id="cover-img" href="img/c%20x.png" media-type="image/png"/>"#, "");
        assert!(extract(&p, "epub").is_some());
        let p = epub_with(d.path(), r#"<item id="x" href="img/c%20x.png" media-type="image/png"/>"#, "");
        assert!(extract(&p, "epub").is_none(), "không có khai báo bìa thì không đoán");
    }

    #[test]
    fn image_and_other_formats() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.png");
        std::fs::write(&f, png(300, 400)).unwrap();
        assert!(extract(&f, "image").is_some());
        assert!(extract(d.path(), "images").is_some());
        assert!(extract(&f, "txt").is_none());
        assert!(can_have_cover("pdf") && !can_have_cover("web"));
    }
}
