//! Test đầu-cuối không cần mạng (chạy bằng `cargo test --workspace`):
//! tạo EPUB + PDF mẫu → nhập → lưu thư viện → dịch bằng provider giả (`fake`) →
//! sinh audio bằng sidecar `--fake` → xuất mọi định dạng (+ MP3 sách nói) → kiểm tra file hợp lệ →
//! di chuyển thư viện sang thư mục khác và mở lại.
//!
//! Cần Python 3 (biến `BOOKUP_TEST_PYTHON`, mặc định `python`) để chạy sidecar `--fake`.

use bookup_core::export::{self, formats};
use bookup_core::import::import_file;
use bookup_core::library::{self, Library};
use bookup_core::model::resolve_content;
use bookup_core::settings::{OcrSettings, Settings};
use bookup_core::translate::{self, Translator};
use bookup_core::tts::{self, audio, VieneuService};
use bookup_core::{Book, ContentMode};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

const NOOP: &(dyn Fn(bookup_core::import::ImportProgress) + Send + Sync) = &|_| {};

fn make_epub(path: &Path) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default();
    z.start_file("mimetype", stored).unwrap();
    z.write_all(b"application/epub+zip").unwrap();
    z.start_file("META-INF/container.xml", deflated).unwrap();
    z.write_all(
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    )
    .unwrap();
    z.start_file("OEBPS/content.opf", deflated).unwrap();
    z.write_all(
        r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">e2e-1</dc:identifier>
<dc:title>The Lighthouse Keeper</dc:title><dc:creator>A. Writer</dc:creator><dc:language>en</dc:language></metadata>
<manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/></manifest>
<spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#
            .as_bytes(),
    )
    .unwrap();
    for (n, title) in [(1, "The Storm"), (2, "The Calm")] {
        z.start_file(format!("OEBPS/c{n}.xhtml"), deflated).unwrap();
        z.write_all(
            format!(
                r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>{title}</title></head>
<body><h1>{title}</h1><p>The keeper climbed the stairs of chapter {n}. The wind howled outside.</p>
<p>He lit the lamp and watched the sea until dawn came, as he did every night.</p></body></html>"#
            )
            .as_bytes(),
        )
        .unwrap();
    }
    z.finish().unwrap();
}

fn make_pdf(path: &Path) {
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
    doc.save(path).unwrap();
}

fn zip_entry(path: &Path, name: &str) -> String {
    let mut z =
        zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap_or_else(|e| panic!("{path:?} không phải zip: {e}"));
    let mut s = String::new();
    z.by_name(name).unwrap_or_else(|_| panic!("{path:?} thiếu {name}")).read_to_string(&mut s).unwrap();
    s
}

/// Kiểm tra một file xuất ra: không rỗng, đúng cấu trúc của định dạng, chứa bản dịch (`[vi] ...`).
fn check_export(format: &str, path: &Path, marker: &str) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{format}: không đọc được {path:?}: {e}"));
    assert!(bytes.len() > 200, "{format}: file quá nhỏ ({} byte)", bytes.len());
    match format {
        "epub" => {
            assert_eq!(zip_entry(path, "mimetype"), "application/epub+zip");
            assert!(zip_entry(path, "META-INF/container.xml").contains("rootfile"));
            let back = import_file(path, &OcrSettings::default(), NOOP).unwrap();
            assert!(
                back.chapters.iter().flat_map(|c| &c.paragraphs).any(|p| p.contains(marker)),
                "epub nhập lại không thấy bản dịch"
            );
        }
        "docx" => {
            assert!(zip_entry(path, "word/document.xml").contains(marker));
            let back = import_file(path, &OcrSettings::default(), NOOP).unwrap();
            assert!(
                back.chapters.iter().flat_map(|c| &c.paragraphs).any(|p| p.contains(marker)),
                "docx nhập lại không thấy bản dịch"
            );
        }
        "azw3" => {
            // Cấu trúc chi tiết kiểm ở export::azw3::tests; ở đây chỉ kiểm vỏ PDB/MOBI KF8.
            assert_eq!(&bytes[60..68], b"BOOKMOBI");
            let rec0 = u32::from_be_bytes(bytes[78..82].try_into().unwrap()) as usize;
            assert_eq!(&bytes[rec0 + 16..rec0 + 20], b"MOBI");
            assert_eq!(u32::from_be_bytes(bytes[rec0 + 36..rec0 + 40].try_into().unwrap()), 8);
        }
        "xlsx" => {
            assert!(zip_entry(path, "xl/workbook.xml").contains("<sheet "));
            assert!(zip_entry(path, "xl/sharedStrings.xml").contains(marker));
        }
        _ => {
            let text = String::from_utf8(bytes).unwrap_or_else(|_| panic!("{format}: không phải UTF-8"));
            match format {
                "json" => {
                    serde_json::from_str::<serde_json::Value>(&text).expect("json hợp lệ");
                }
                "html" => assert!(text.contains("<html") && text.contains("</html>")),
                "eml" => assert!(text.contains("MIME-Version: 1.0") && text.contains("Subject:")),
                "csv" => assert!(text.lines().count() > 3),
                _ => {}
            }
            // Định dạng "ngụy trang" có thể cắt/ghép cụm nên chỉ kiểm tra dấu hiệu của bản dịch ở phần chung.
            assert!(text.contains(marker) || text.contains("[vi]"), "{format}: không thấy bản dịch trong file xuất");
        }
    }
}

#[tokio::test]
async fn nhap_dich_nghe_xuat_va_doi_thu_muc() {
    std::env::set_var(translate::FAKE_ENV, "1");
    std::env::set_var("BOOKUP_VIENEU_PYTHON", std::env::var("BOOKUP_TEST_PYTHON").unwrap_or_else(|_| "python".into()));
    std::env::set_var("BOOKUP_VIENEU_FAKE", "1");

    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let (epub, pdf) = (src.join("keeper.epub"), src.join("mau.pdf"));
    make_epub(&epub);
    make_pdf(&pdf);

    // 1. Nhập
    let lib_root = tmp.path().join("lib");
    let lib = Library::open(&lib_root).unwrap();
    let off = OcrSettings { engine: "off".into(), ..OcrSettings::default() };
    let epub_book = import_file(&epub, &off, NOOP).unwrap();
    assert_eq!((epub_book.format.as_str(), epub_book.chapters.len()), ("epub", 2));
    assert_eq!(epub_book.title, "The Lighthouse Keeper");
    let pdf_book = import_file(&pdf, &off, NOOP).unwrap();
    assert_eq!(pdf_book.format, "pdf");
    assert!(pdf_book.word_count() > 20);
    for b in [&epub_book, &pdf_book] {
        lib.save_book(b).unwrap();
    }
    assert_eq!(lib.list().unwrap().len(), 2);

    // 2. Dịch bằng provider giả (không mạng)
    let mut settings = Settings { translator: "fake".into(), ..Settings::default() };
    lib.save_settings(&settings).unwrap();
    settings = lib.load_settings();
    let translator = Translator::from_settings(&settings).unwrap();
    let cancel = AtomicBool::new(false);
    for book in [&epub_book, &pdf_book] {
        let mut tr = lib.load_translation(book, "vi");
        for c in 0..book.chapters.len() {
            translate::translate_chapter(&lib, book, &mut tr, c, &translator, &cancel, &|_, _| {}).await.unwrap();
        }
        assert_eq!(tr.translated_count(), book.paragraph_count());
    }
    let tr = lib.load_translation(&epub_book, "vi");
    assert_eq!(tr.chapter_titles[0].as_deref(), Some("[vi] The Storm"));
    assert!(lib.meta(&epub_book).translations.iter().any(|(l, pct)| l == "vi" && *pct == 100));
    // Không bật biến môi trường thì provider giả bị từ chối (không lọt ra bản phát hành).
    std::env::remove_var(translate::FAKE_ENV);
    assert!(Translator::from_settings(&settings).is_err());
    std::env::set_var(translate::FAKE_ENV, "1");

    // 3. Audio bằng sidecar --fake
    let svc = VieneuService::new(&lib_root, &settings);
    let all = resolve_content(&epub_book, Some(&tr), ContentMode::Translated);
    let a = tts::synthesize_long_with(&settings, &svc, &all[0].paragraphs, "Hải Đăng", &[], &|_, _| true).await.unwrap();
    svc.shutdown();
    match a.mime {
        "audio/mpeg" => assert!(a.bytes.starts_with(b"ID3") || a.bytes[0] == 0xFF, "MP3 sai header"),
        "audio/wav" => assert!(audio::parse_wav(&a.bytes).is_some()),
        m => panic!("mime lạ: {m}"),
    }
    assert!(a.bytes.len() > 2000);
    let audio_path = tmp.path().join(format!("chuong-1.{}", a.extension()));
    std::fs::write(&audio_path, &a.bytes).unwrap();

    // 4. Xuất mọi định dạng × cả 3 chế độ nội dung
    let out = tmp.path().join("out");
    let fs = formats();
    assert!(fs.len() >= 14);
    for f in &fs {
        let p = out.join(format!("{}.{}", f.id, f.ext));
        export::export(&epub_book, Some(&tr), ContentMode::Translated, f.id, &p)
            .unwrap_or_else(|e| panic!("xuất {} lỗi: {e:#}", f.id));
        check_export(f.id, &p, "[vi] The keeper climbed");
        for mode in [ContentMode::Original, ContentMode::Bilingual] {
            let q = out.join(format!("{}-{mode:?}.{}", f.id, f.ext));
            export::export(&epub_book, Some(&tr), mode, f.id, &q).unwrap_or_else(|e| panic!("xuất {} {mode:?} lỗi: {e:#}", f.id));
            assert!(std::fs::metadata(&q).unwrap().len() > 200);
        }
    }
    // Sách PDF cũng xuất được.
    let tr_pdf = lib.load_translation(&pdf_book, "vi");
    export::export(&pdf_book, Some(&tr_pdf), ContentMode::Translated, "epub", &out.join("pdf.epub")).unwrap();
    check_export("epub", &out.join("pdf.epub"), "[vi] Page 0");

    // 5. Di chuyển thư viện: dữ liệu còn nguyên, bản cũ bị xóa, mở lại được.
    let moved = tmp.path().join("lib-moved");
    let default_root = tmp.path().join("default-root");
    let rep = library::move_library(&lib_root, &moved, &default_root, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert!(rep.files >= 5 && rep.leftover == 0, "{rep:?}");
    assert!(!lib_root.join("books").exists());
    let lib2 = Library::open(&moved).unwrap();
    let books: Vec<Book> = lib2.list().unwrap().iter().map(|m| lib2.load_book(&m.id).unwrap()).collect();
    assert_eq!(books.len(), 2);
    assert_eq!(lib2.load_settings().translator, "fake");
    let tr2 = lib2.load_translation(&epub_book, "vi");
    assert_eq!(tr2.translated_count(), epub_book.paragraph_count());
}
