//! Kiểm thử đầu-cuối cho lõi: fixture sinh bằng code (không commit sách có bản quyền).

use bookup_core::export::{self, formats};
use bookup_core::import::import_file;
use bookup_core::library::Library;
use bookup_core::settings::{OcrSettings, Settings};
use bookup_core::{Book, Chapter, ContentMode, Translation};
use std::io::{Read, Write};
use std::path::Path;

const NOOP: &(dyn Fn(bookup_core::import::ImportProgress) + Send + Sync) = &|_| {};

fn sample_book() -> Book {
    let para = |n: usize| {
        format!(
            "Đây là đoạn số {n}. Nó có vài câu để thử tách cụm, kể cả dấu phẩy, \"ngoặc kép\" và dấu chấm hỏi? \
             Câu cuối cùng của đoạn dài hơn một chút để vượt qua giới hạn hai trăm hai mươi ký tự trong một ô Excel, \
             vì vậy nó phải được gom thành nhiều cụm khác nhau mà không bị cắt giữa từ. Xem thêm */ và \"\"\" và \\u12."
        )
    };
    Book {
        id: "sach-mau-abc123".into(),
        title: "Sách mẫu".into(),
        author: Some("Tác Giả".into()),
        source_file: "x.txt".into(),
        format: "txt".into(),
        imported_at: "2026-01-01T00:00:00+07:00".into(),
        ocr_pages: 0,
        language: Some("vi".into()),
        web: None,
        chapters: (1..=3)
            .map(|c| Chapter {
                title: format!("Chương {c}: Khởi đầu"), paragraphs: (1..=4).map(|p| para(c * 10 + p)).collect()
            })
            .collect(),
    }
}

fn sample_translation(book: &Book) -> Translation {
    let mut t = Translation::empty_for(book, "vi");
    t.chapter_titles[0] = Some("Chương 1: Bắt đầu".into());
    t.chapters[0][0] = Some("Bản dịch đoạn một.".into());
    t.chapters[0][1] = Some("Bản dịch đoạn hai.".into());
    t
}

fn read(p: &Path) -> String {
    String::from_utf8(std::fs::read(p).unwrap()).unwrap()
}

#[test]
fn every_format_exports_and_is_deterministic() {
    let book = sample_book();
    let tr = sample_translation(&book);
    let dir = tempfile::tempdir().unwrap();
    for f in formats() {
        for mode in [ContentMode::Original, ContentMode::Translated, ContentMode::Bilingual] {
            let a = dir.path().join(format!("a-{}-{:?}.{}", f.id, mode, f.ext));
            let b = dir.path().join(format!("b-{}-{:?}.{}", f.id, mode, f.ext));
            export::export(&book, Some(&tr), mode, f.id, &a).unwrap_or_else(|e| panic!("{} {mode:?}: {e:#}", f.id));
            export::export(&book, Some(&tr), mode, f.id, &b).unwrap();
            let (ba, bb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
            assert!(!ba.is_empty(), "{} rỗng", f.id);
            // EPUB/XLSX/AZW3 nhúng timestamp/uuid/zip time nên chỉ so sánh các định dạng còn lại.
            if !matches!(f.id, "epub" | "xlsx" | "azw3") {
                assert_eq!(ba, bb, "{} không xác định", f.id);
            }
        }
    }
}

#[test]
fn untranslated_book_rejects_translated_mode() {
    let book = sample_book();
    let dir = tempfile::tempdir().unwrap();
    let err = export::export(&book, None, ContentMode::Translated, "txt", &dir.path().join("x.txt")).unwrap_err();
    assert!(err.to_string().contains("chưa được dịch"));
}

/// Mọi câu của sách phải xuất hiện liền mạch theo thứ tự trong định dạng ngụy trang văn bản.
#[test]
fn disguised_text_keeps_book_readable() {
    let book = sample_book();
    let dir = tempfile::tempdir().unwrap();
    for id in ["py", "ts", "java", "sql", "log", "json", "eml", "minutes"] {
        let out = dir.path().join(format!("o.{id}"));
        export::export(&book, None, ContentMode::Original, id, &out).unwrap();
        let s = read(&out);
        for c in &book.chapters {
            assert!(s.contains(&c.title), "{id} thiếu tiêu đề {}", c.title);
        }
        assert!(s.contains("Đây là đoạn số 11."), "{id} thiếu đoạn");
        let (a, b) = (s.find("đoạn số 11.").unwrap(), s.find("đoạn số 31.").unwrap());
        assert!(a < b, "{id} sai thứ tự");
    }
}

#[test]
fn json_parses_and_comments_are_escaped() {
    let book = sample_book();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.json");
    export::export(&book, None, ContentMode::Original, "json", &p).unwrap();
    let v: serde_json::Value = serde_json::from_str(&read(&p)).unwrap();
    let mods = v["modules"].as_array().unwrap();
    assert_eq!(mods.len(), 3);
    assert_eq!(mods[0]["description"].as_array().unwrap().len(), 4);
    assert_eq!(v["version"], "2.4.1");

    // "*/" trong nội dung không được đóng sớm comment; """ không đóng docstring.
    let ts = dir.path().join("a.ts");
    export::export(&book, None, ContentMode::Original, "ts", &ts).unwrap();
    let s = read(&ts);
    assert_eq!(s.matches("*/").count(), s.matches("/**").count());
    let py = dir.path().join("a.py");
    export::export(&book, None, ContentMode::Original, "py", &py).unwrap();
    let pys = read(&py);
    assert_eq!(pys.matches("\"\"\"").count() % 2, 0);
    // Docstring thô để `\u12` trong nội dung không làm hỏng cú pháp Python.
    assert!(pys.contains("r\"\"\"") && pys.contains("\\u12"));
}

#[test]
fn csv_has_seven_columns_per_row() {
    let book = sample_book();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("d.csv");
    export::export(&book, None, ContentMode::Original, "csv", &p).unwrap();
    let bytes = std::fs::read(&p).unwrap();
    assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    let s = String::from_utf8(bytes[3..].to_vec()).unwrap();
    // Parse RFC 4180 tối giản.
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut row, mut field, mut quoted) = (vec![], String::new(), false);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match (c, quoted) {
            ('"', true) if it.peek() == Some(&'"') => {
                field.push('"');
                it.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => row.push(std::mem::take(&mut field)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (c, _) => field.push(c),
        }
    }
    assert!(rows.len() > 10);
    assert!(rows.iter().all(|r| r.len() == 7), "mỗi dòng phải đủ 7 cột");
    assert_eq!(rows[0][6], "Ghi chú");
    assert!(rows.iter().all(|r| r[6].chars().count() <= 220 || r[4] == "Nhóm"));
    assert_eq!(rows[1][4], "Nhóm");
    assert_eq!(rows[1][6], "— Chương 1: Khởi đầu —");
}

#[test]
fn xlsx_is_valid_zip_with_two_sheets_and_formulas() {
    let book = sample_book();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("r.xlsx");
    export::export(&book, None, ContentMode::Original, "xlsx", &p).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&p).unwrap()).unwrap();
    let mut wbxml = String::new();
    z.by_name("xl/workbook.xml").unwrap().read_to_string(&mut wbxml).unwrap();
    assert!(wbxml.contains("name=\"Data\"") && wbxml.contains("T\u{1ED5}ng h\u{1EE3}p"));
    let mut s2 = String::new();
    z.by_name("xl/worksheets/sheet2.xml").unwrap().read_to_string(&mut s2).unwrap();
    assert!(s2.contains("SUMIF(Data!"));
    let mut s1 = String::new();
    z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
    assert!(s1.contains("<autoFilter") && s1.contains("<pane"));
    // Chuỗi dùng sharedStrings.
    let mut ss = String::new();
    z.by_name("xl/sharedStrings.xml").unwrap().read_to_string(&mut ss).unwrap();
    assert!(ss.contains("Đây là đoạn số 11."));
}

#[test]
fn eml_has_mime_headers() {
    let book = sample_book();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("m.eml");
    export::export(&book, None, ContentMode::Original, "eml", &p).unwrap();
    let s = read(&p);
    let (head, body) = s.split_once("\r\n\r\n").unwrap();
    for h in ["MIME-Version: 1.0", "Subject: =?UTF-8?B?", "charset=utf-8", "8bit", "@company.local"] {
        assert!(head.contains(h), "thiếu {h}");
    }
    assert!(head.lines().all(|l| l.len() <= 78), "header quá dài");
    assert!(body.contains("1. Chương 1: Khởi đầu") && body.contains("\r\n> "));
}

#[test]
fn epub_export_reimports() {
    let book = sample_book();
    let tr = sample_translation(&book);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("b.epub");
    export::export(&book, Some(&tr), ContentMode::Translated, "epub", &p).unwrap();
    let back = import_file(&p, &OcrSettings::default(), NOOP).unwrap();
    assert_eq!(back.chapters.len(), 3);
    assert_eq!(back.chapters[0].title, "Chương 1: Bắt đầu");
    assert_eq!(back.chapters[0].paragraphs[0], "Bản dịch đoạn một.");
    // mimetype phải đứng đầu và không nén.
    let mut z = zip::ZipArchive::new(std::fs::File::open(&p).unwrap()).unwrap();
    let first = z.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    assert_eq!(first.compression(), zip::CompressionMethod::Stored);
}

#[test]
fn import_txt_md_html_docx() {
    let dir = tempfile::tempdir().unwrap();
    let ocr = OcrSettings::default();

    let txt = dir.path().join("truyen.txt");
    std::fs::write(&txt, "Chương 1\n\nMột đoạn.\n\nChương 2\n\nĐoạn khác.\n").unwrap();
    let b = import_file(&txt, &ocr, NOOP).unwrap();
    assert_eq!(b.format, "txt");
    assert_eq!(b.chapters.len(), 2);
    assert!(b.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));

    let md = dir.path().join("n.md");
    std::fs::write(&md, "# Tên sách\n\nĐoạn **đậm**.\n").unwrap();
    let b = import_file(&md, &ocr, NOOP).unwrap();
    assert_eq!(b.title, "Tên sách");
    assert_eq!(b.chapters[0].paragraphs[0], "Đoạn đậm.");

    let html = dir.path().join("p.html");
    std::fs::write(&html, "<html><head><title>T</title><style>p{}</style></head><body><h1>A</h1><p>Một &amp; hai.</p><h1>B</h1><p>Ba.</p></body></html>").unwrap();
    let b = import_file(&html, &ocr, NOOP).unwrap();
    assert_eq!(b.chapters.len(), 2);
    assert_eq!(b.chapters[0].paragraphs[0], "Một & hai.");

    // DOCX tối giản.
    let docx = dir.path().join("d.docx");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&docx).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("word/document.xml", o).unwrap();
        let p = |style: Option<&str>, t: &str| {
            let st = style.map(|s| format!("<w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>")).unwrap_or_default();
            format!("<w:p>{st}<w:r><w:t>{t}</w:t></w:r></w:p>")
        };
        let body =
            [p(Some("Heading1"), "Một"), p(None, "Nội dung A."), p(Some("Heading1"), "Hai"), p(None, "Nội dung B.")].concat();
        write!(z, "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>").unwrap();
        z.start_file("docProps/core.xml", o).unwrap();
        z.write_all(
            "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>Tài liệu</dc:title><dc:creator>Ai đó</dc:creator></cp:coreProperties>"
            .as_bytes(),
        )
        .unwrap();
        z.finish().unwrap();
    }
    let b = import_file(&docx, &ocr, NOOP).unwrap();
    assert_eq!(b.title, "Tài liệu");
    assert_eq!(b.author.as_deref(), Some("Ai đó"));
    assert_eq!(b.chapters.len(), 2);
    assert_eq!(b.chapters[1].paragraphs[0], "Nội dung B.");
}

#[test]
fn import_pdf_generated_with_lopdf() {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"});
    let resources_id = doc.add_object(dictionary! {"Font" => dictionary! {"F1" => font_id}});
    let mut kids = vec![];
    for page in 0..2 {
        let mut ops = vec![Operation::new("BT", vec![]), Operation::new("Tf", vec!["F1".into(), 12.into()])];
        for line in 0..12 {
            ops.push(Operation::new("Td", vec![0.into(), (if line == 0 { 700 } else { -20 }).into()]));
            ops.push(Operation::new(
                "Tj",
                vec![Object::string_literal(format!("Page {page} line {line} of the generated sample text for the test."))],
            ));
            if line == 0 {
                ops.push(Operation::new("Td", vec![72.into(), 0.into()]));
            }
        }
        ops.push(Operation::new("ET", vec![]));
        let content_id = doc.add_object(Stream::new(dictionary! {}, Content { operations: ops }.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        kids.push(page_id.into());
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {"Type" => "Pages", "Kids" => kids, "Count" => 2, "Resources" => resources_id}),
    );
    let catalog_id = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
    doc.trailer.set("Root", catalog_id);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("mau.pdf");
    doc.save(&p).unwrap();

    let book = import_file(&p, &OcrSettings { engine: "off".into(), ..OcrSettings::default() }, NOOP).unwrap();
    assert_eq!(book.format, "pdf");
    let all: String = book.chapters.iter().flat_map(|c| c.paragraphs.iter().cloned()).collect::<Vec<_>>().join(" ");
    assert!(all.contains("generated sample text"), "PDF không trích được chữ: {all}");
}

#[test]
fn library_roundtrip_and_path_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let book = sample_book();
    lib.save_book(&book).unwrap();
    let mut t = sample_translation(&book);
    t.fit_to(&book);
    lib.save_translation(&book.id, &t).unwrap();
    lib.save_progress(&book.id, 1, 2).unwrap();
    let list = lib.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].chapters, 3);
    assert_eq!(list[0].progress.as_ref().unwrap().chapter, 1);
    assert_eq!(list[0].translations[0].0, "vi");
    assert!(lib.load_book("../evil").is_err());
    lib.delete_book(&book.id).unwrap();
    assert!(lib.list().unwrap().is_empty());
    let s = Settings::default();
    lib.save_settings(&s).unwrap();
    assert_eq!(lib.load_settings().target_for(Some("en"), None), "vi");
}

#[test]
fn bookmarks_toggle_persist_export_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let book = sample_book();
    lib.save_book(&book).unwrap();
    assert!(lib.load_bookmarks(&book.id).is_empty());
    lib.toggle_bookmark(&book.id, 2, 1, "đoạn   sau").unwrap();
    let v = lib.toggle_bookmark(&book.id, 0, 3, &"x".repeat(500)).unwrap();
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].chapter, v[0].paragraph), (0, 3), "sắp theo chương rồi đoạn");
    assert_eq!(v[0].snippet.chars().count(), 160);
    assert_eq!(v[1].snippet, "đoạn sau");
    // Mở lại từ đĩa vẫn còn.
    let lib2 = Library::open(dir.path()).unwrap();
    assert_eq!(lib2.load_bookmarks(&book.id).len(), 2);
    let md = lib2.notes_markdown(&book);
    assert!(md.contains("Chương 3") && md.contains("đoạn sau"), "{md}");
    // Bấm lần nữa thì bỏ; hết thì xóa file.
    lib.toggle_bookmark(&book.id, 2, 1, "").unwrap();
    let v = lib.toggle_bookmark(&book.id, 0, 3, "").unwrap();
    assert!(v.is_empty());
    assert!(!dir.path().join("books").join(&book.id).join("bookmarks.json").exists());
    // Sách không tồn tại / id xấu: lỗi; xóa sách kéo theo file đánh dấu.
    assert!(lib.toggle_bookmark("khong-co", 0, 0, "").is_err());
    assert!(lib.toggle_bookmark("../evil", 0, 0, "").is_err());
    lib.toggle_bookmark(&book.id, 1, 1, "a").unwrap();
    lib.delete_book(&book.id).unwrap();
    assert!(lib.load_bookmarks(&book.id).is_empty());
    assert!(!dir.path().join("books").join(&book.id).exists());
}

#[test]
fn resolve_content_modes() {
    let book = sample_book();
    let tr = sample_translation(&book);
    let t = bookup_core::model::resolve_content(&book, Some(&tr), ContentMode::Translated);
    assert_eq!(t[0].title, "Chương 1: Bắt đầu");
    assert_eq!(t[0].paragraphs[0], "Bản dịch đoạn một.");
    assert_eq!(t[0].paragraphs[2], book.chapters[0].paragraphs[2]); // chưa dịch → lấy gốc
    let b = bookup_core::model::resolve_content(&book, Some(&tr), ContentMode::Bilingual);
    assert_eq!(b[0].paragraphs[1], "Bản dịch đoạn một.");
    assert_eq!(b[0].paragraphs.len(), 4 + 2);
}

// ───────────── Test cần mạng: chạy tay bằng `cargo test -- --ignored` ─────────────

#[tokio::test]
#[ignore = "cần mạng"]
async fn net_google_translate() {
    let s = Settings::default();
    let t = bookup_core::translate::Translator::from_settings(&s).unwrap();
    let out = t.translate_batch(&["Hello, world.".to_string(), "It was a bright cold day in April.".to_string()]).await.unwrap();
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|x| !x.trim().is_empty()));
    println!("{out:?}");
}

#[test]
fn import_cancel_bails_without_side_effects() {
    use bookup_core::import::{import_file_cancellable, is_cancelled};
    use std::sync::atomic::AtomicBool;
    let dir = tempfile::tempdir().unwrap();
    let txt = dir.path().join("t.txt");
    std::fs::write(&txt, "Chương 1\n\nMột đoạn.\n").unwrap();
    let before: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
    let err = import_file_cancellable(&txt, &OcrSettings::default(), NOOP, &AtomicBool::new(true)).unwrap_err();
    assert!(is_cancelled(&err), "{err:#}");
    // không tạo gì thêm
    let after: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(before, after);
    // cờ không đặt thì nhập bình thường
    assert!(import_file_cancellable(&txt, &OcrSettings::default(), NOOP, &AtomicBool::new(false)).is_ok());
    // lỗi thường không bị nhầm là hủy
    let e = import_file_cancellable(&dir.path().join("khong-co.txt"), &OcrSettings::default(), NOOP, &AtomicBool::new(false))
        .unwrap_err();
    assert!(!is_cancelled(&e));
}

#[test]
fn annotations_upsert_edit_delete_and_markdown() {
    use bookup_core::model::Annotation;
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let book = sample_book();
    lib.save_book(&book).unwrap();
    let file = dir.path().join("books").join(&book.id).join("annotations.json");
    assert!(lib.load_annotations(&book.id).is_empty());
    let mk = |ch, p, s, e, q: &str, note: &str| Annotation {
        chapter: ch,
        paragraph: p,
        start: s,
        end: e,
        quote: q.into(),
        color: "yellow".into(),
        note: note.into(),
        ..Default::default()
    };
    let a2 = lib.upsert_annotation(&book.id, mk(2, 1, 0, 3, "abc", "")).unwrap();
    let a1 = lib.upsert_annotation(&book.id, mk(0, 0, 5, 9, "xin chào", "ghi chú một")).unwrap();
    let a0 = lib.upsert_annotation(&book.id, mk(0, 0, 0, 2, "ab", "")).unwrap();
    assert_eq!(a1.id.len(), 12);
    assert!(!a1.created_at.is_empty() && a1.layer == "orig");
    let v = lib.load_annotations(&book.id);
    assert_eq!(
        v.iter().map(|a| a.id.clone()).collect::<Vec<_>>(),
        vec![a0.id.clone(), a1.id.clone(), a2.id.clone()],
        "sắp theo chương, đoạn, vị trí"
    );
    // Sửa giữ created_at.
    let mut edit = a1.clone();
    edit.color = "pink".into();
    edit.note = "đã sửa".into();
    let saved = lib.upsert_annotation(&book.id, edit).unwrap();
    assert_eq!(saved.created_at, a1.created_at);
    assert_eq!(lib.load_annotations(&book.id).len(), 3);
    assert_eq!(Library::open(dir.path()).unwrap().load_annotations(&book.id)[1].color, "pink");
    // Kiểm tra đầu vào.
    assert!(lib.upsert_annotation(&book.id, mk(0, 0, 5, 2, "x", "")).is_err());
    let mut bad = mk(0, 0, 0, 1, "x", "");
    bad.color = "red".into();
    assert!(lib.upsert_annotation(&book.id, bad).is_err());
    assert!(lib.upsert_annotation(&book.id, mk(0, 0, 0, 1, "x", &"n".repeat(10_001))).is_err());
    assert!(lib.upsert_annotation("khong-co", mk(0, 0, 0, 1, "x", "")).is_err());
    let mut ghost = mk(0, 0, 0, 1, "x", "");
    ghost.id = "khongco".into();
    assert!(lib.upsert_annotation(&book.id, ghost).is_err());
    // Markdown: theo chương; đánh dấu trang trước, tô sáng sau.
    lib.toggle_bookmark(&book.id, 0, 3, "đoạn đánh dấu").unwrap();
    let md = lib.notes_markdown(&book);
    let (c1, c3) = (md.find("## Chương 1").unwrap(), md.find("## Chương 3").unwrap());
    let (bm, q) = (md.find("- 🔖 Đoạn 4: đoạn đánh dấu").unwrap(), md.find("> xin chào").unwrap());
    assert!(c1 < bm && bm < q && q < c3, "{md}");
    assert!(md.contains("> xin chào\n\nđã sửa"), "{md}");
    // Xóa; hết thì xóa file.
    lib.delete_annotation(&book.id, &a0.id).unwrap();
    lib.delete_annotation(&book.id, &a2.id).unwrap();
    assert!(file.exists());
    assert!(lib.delete_annotation(&book.id, &a1.id).unwrap().is_empty());
    assert!(!file.exists());
    // Xóa sách kéo theo file.
    lib.upsert_annotation(&book.id, mk(0, 0, 0, 1, "x", "")).unwrap();
    lib.delete_book(&book.id).unwrap();
    assert!(lib.load_annotations(&book.id).is_empty());
}

#[test]
fn old_bookmarks_still_export_without_annotations() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let book = sample_book();
    lib.save_book(&book).unwrap();
    lib.toggle_bookmark(&book.id, 1, 0, "cũ").unwrap();
    assert!(lib.notes_markdown(&book).contains("- 🔖 Đoạn 1: cũ"));
}
