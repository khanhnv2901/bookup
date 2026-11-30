use crate::model::{Book, ResolvedChapter};
use anyhow::Result;
use std::io::Write;
use std::path::Path;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn txt(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    let mut s = String::new();
    s.push_str(&book.title);
    s.push('\n');
    if let Some(a) = &book.author {
        s.push_str(a);
        s.push('\n');
    }
    for c in chapters {
        s.push_str("\n\n");
        s.push_str(&c.title.to_uppercase());
        s.push_str("\n\n");
        for p in &c.paragraphs {
            s.push_str(p);
            s.push_str("\n\n");
        }
    }
    // BOM để Notepad cũ nhận đúng UTF-8 tiếng Việt.
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(s.as_bytes());
    std::fs::write(out, bytes)?;
    Ok(())
}

pub fn markdown(book: &Book, chapters: &[ResolvedChapter], lang: &str, out: &Path) -> Result<()> {
    let mut s = format!("# {}\n\n", book.title);
    if let Some(a) = &book.author {
        s.push_str(&format!("*{a}*\n\n"));
    }
    s.push_str(&format!("## {}\n\n", toc_label(lang)));
    for (i, c) in chapters.iter().enumerate() {
        s.push_str(&format!("{}. {}\n", i + 1, c.title));
    }
    for c in chapters {
        s.push_str(&format!("\n## {}\n\n", c.title));
        for p in &c.paragraphs {
            s.push_str(p);
            s.push_str("\n\n");
        }
    }
    std::fs::write(out, s)?;
    Ok(())
}

/// Nhãn "Mục lục" theo ngôn ngữ bản xuất.
fn toc_label(lang: &str) -> &'static str {
    if crate::text::lang_base(lang) == "vi" {
        "Mục lục"
    } else {
        "Contents"
    }
}

pub fn html(book: &Book, chapters: &[ResolvedChapter], lang: &str, out: &Path) -> Result<()> {
    let mut s = String::new();
    s.push_str(&format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title>\
<style>body{{max-width:42em;margin:2em auto;padding:0 1em;font:18px/1.7 Georgia,'Times New Roman',serif;color:#222;background:#fbf8f1}}\
h1{{text-align:center}}h2{{margin-top:3em;border-bottom:1px solid #ddd}}nav a{{display:block;padding:2px 0}}p{{text-align:justify}}\
@media(prefers-color-scheme:dark){{body{{background:#1b1b1b;color:#ddd}}a{{color:#8ab4f8}}}}</style></head><body>",
        esc(lang),
        esc(&book.title)
    ));
    s.push_str(&format!("<h1>{}</h1>", esc(&book.title)));
    if let Some(a) = &book.author {
        s.push_str(&format!("<p style=\"text-align:center\"><em>{}</em></p>", esc(a)));
    }
    s.push_str(&format!("<nav><h2>{}</h2>", toc_label(lang)));
    for (i, c) in chapters.iter().enumerate() {
        s.push_str(&format!("<a href=\"#c{i}\">{}</a>", esc(&c.title)));
    }
    s.push_str("</nav>");
    for (i, c) in chapters.iter().enumerate() {
        s.push_str(&format!("<h2 id=\"c{i}\">{}</h2>", esc(&c.title)));
        for p in &c.paragraphs {
            s.push_str(&format!("<p>{}</p>", esc(p)));
        }
    }
    s.push_str("</body></html>");
    std::fs::write(out, s)?;
    Ok(())
}

pub fn epub(book: &Book, chapters: &[ResolvedChapter], lang: &str, out: &Path) -> Result<()> {
    use zip::write::SimpleFileOptions;
    let file = std::fs::File::create(out)?;
    let mut zip = zip::ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // "mimetype" phải là file đầu tiên và không nén.
    zip.start_file("mimetype", stored)?;
    zip.write_all(b"application/epub+zip")?;

    zip.start_file("META-INF/container.xml", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#,
    )?;

    let toc = toc_label(lang);
    let uid = format!("urn:uuid:{}", uuid::Uuid::new_v4());
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav = String::new();
    for (i, c) in chapters.iter().enumerate() {
        let name = format!("ch{:04}.xhtml", i + 1);
        manifest.push_str(&format!("<item id=\"c{i}\" href=\"{name}\" media-type=\"application/xhtml+xml\"/>\n"));
        spine.push_str(&format!("<itemref idref=\"c{i}\"/>\n"));
        nav.push_str(&format!("<li><a href=\"{name}\">{}</a></li>\n", esc(&c.title)));

        let mut body = format!("<h2>{}</h2>\n", esc(&c.title));
        for p in &c.paragraphs {
            body.push_str(&format!("<p>{}</p>\n", esc(p)));
        }
        zip.start_file(format!("OEBPS/{name}"), deflated)?;
        zip.write_all(
            format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\"><head><title>{}</title>\
<style>p{{text-indent:1.2em;margin:0 0 .5em;text-align:justify}}h2{{text-align:center;margin:2em 0 1em}}</style></head><body>\n{body}</body></html>",
                esc(&c.title)
            )
            .as_bytes(),
        )?;
    }
    zip.start_file("OEBPS/nav.xhtml", deflated)?;
    zip.write_all(
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>{toc}</title></head>\
<body><nav epub:type=\"toc\" id=\"toc\"><h1>{toc}</h1><ol>\n{nav}</ol></nav></body></html>"
        )
        .as_bytes(),
    )?;
    let modified = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    zip.start_file("OEBPS/content.opf", deflated)?;
    zip.write_all(
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\">\
<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier id=\"uid\">{uid}</dc:identifier><dc:title>{}</dc:title>\
<dc:creator>{}</dc:creator><dc:language>{lang}</dc:language><meta property=\"dcterms:modified\">{modified}</meta></metadata>\
<manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n{manifest}</manifest>\
<spine>\n{spine}</spine></package>",
            esc(&book.title),
            esc(book.author.as_deref().unwrap_or("BookUp")),
        )
        .as_bytes(),
    )?;
    zip.finish()?;
    Ok(())
}
