//! Kiểm thử ngẫu nhiên (fuzz nhẹ, chạy được trên stable) cho các bộ đọc file ở `import/`: EPUB (zip), DOCX,
//! HTML, TXT/MD và ảnh. Đưa dữ liệu hỏng vào và đòi hỏi: KHÔNG panic, KHÔNG treo (giới hạn thời gian), chỉ trả
//! `Ok`/`Err`. Hạt giống (seed) cố định nên chạy lại cho đúng kết quả cũ; đổi số ca bằng `BOOKUP_FUZZ_CASES`
//! (mặc định 150) và seed bằng `BOOKUP_FUZZ_SEED`. Fuzz thật sự (coverage-guided) nằm ở thư mục `fuzz/` (cần nightly).

use bookup_core::import::{self, import_file, ImportProgress};
use bookup_core::settings::OcrSettings;
use bookup_core::{Book, Chapter, ContentMode};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestCaseError, TestRng, TestRunner};
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

const NOOP: &(dyn Fn(ImportProgress) + Send + Sync) = &|_| {};
/// Một ca mà quá ngần này giây là "treo".
const DEADLINE: Duration = Duration::from_secs(20);

fn env_u32(name: &str, default: u32) -> u32 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn runner(salt: u8) -> TestRunner {
    let seed = env_u32("BOOKUP_FUZZ_SEED", 20260101) as u64;
    let mut bytes = [salt; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    let cfg = Config {
        cases: env_u32("BOOKUP_FUZZ_CASES", 150),
        failure_persistence: None,
        max_shrink_iters: 200,
        ..Config::default()
    };
    TestRunner::new_with_rng(cfg, TestRng::from_seed(RngAlgorithm::ChaCha, &bytes))
}

/// Chạy `f` trong thread riêng (stack mặc định như pool của app): panic hoặc quá hạn → lỗi.
fn guarded<F: FnOnce() + Send + 'static>(what: &str, f: F) -> Result<(), TestCaseError> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = catch_unwind(AssertUnwindSafe(f));
        let _ = tx.send(r.map_err(|p| {
            p.downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "panic".into())
        }));
    });
    match rx.recv_timeout(DEADLINE) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(msg)) => Err(TestCaseError::fail(format!("{what}: panic: {msg}"))),
        Err(_) => Err(TestCaseError::fail(format!("{what}: treo quá {DEADLINE:?}"))),
    }
}

fn write_tmp(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

/// Nhập `bytes` như file `name`; chỉ cần không panic/treo (Ok hay Err đều chấp nhận).
fn import_bytes(name: &'static str, bytes: Vec<u8>) -> Result<(), TestCaseError> {
    let dir = tempfile::tempdir().unwrap();
    let p = write_tmp(&dir, name, &bytes);
    guarded(name, move || {
        let _ = import_file(&p, &OcrSettings::default(), NOOP);
    })
}

// ---------- hạt giống hợp lệ ----------

fn sample_book() -> Book {
    Book {
        id: "fuzz-abc123".into(),
        title: "Sách thử".into(),
        author: Some("Tác Giả".into()),
        source_file: "x.txt".into(),
        format: "txt".into(),
        imported_at: "2026-01-01T00:00:00+07:00".into(),
        ocr_pages: 0,
        language: Some("vi".into()),
        web: None,
        chapters: (1..=3)
            .map(|c| Chapter {
                title: format!("Chương {c}"),
                paragraphs: (1..=3).map(|p| format!("Đoạn {c}.{p} có chữ & <dấu> \"lạ\".")).collect(),
            })
            .collect(),
    }
}

fn valid_epub() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("s.epub");
    bookup_core::export::export(&sample_book(), None, ContentMode::Original, "epub", &p).unwrap();
    std::fs::read(p).unwrap()
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

const DOC_XML: &str = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Chương 1</w:t></w:r></w:p><w:p><w:r><w:t>Đoạn một.</w:t></w:r></w:p></w:body></w:document>"#;
const CORE_XML: &str = r#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Tiêu đề</dc:title><dc:creator>Ai đó</dc:creator></cp:coreProperties>"#;

fn valid_docx() -> Vec<u8> {
    zip_of(&[("word/document.xml", DOC_XML.as_bytes()), ("docProps/core.xml", CORE_XML.as_bytes())])
}

fn valid_png() -> Vec<u8> {
    let img = image::GrayImage::from_fn(16, 16, |x, y| image::Luma([(x * 16 + y) as u8]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Phá hỏng `seed`: ghi đè/lật byte, chèn rác, cắt cụt.
fn corrupt(seed: Vec<u8>) -> impl Strategy<Value = Vec<u8>> {
    let n = seed.len().max(1);
    (
        prop::collection::vec((0..n, any::<u8>()), 0..24),
        prop::option::of((0..n, prop::collection::vec(any::<u8>(), 0..64))),
        prop::option::of(0..n),
    )
        .prop_map(move |(edits, insert, cut)| {
            let mut b = seed.clone();
            for (i, v) in edits {
                if let Some(x) = b.get_mut(i) {
                    *x = v;
                }
            }
            if let Some((i, junk)) = insert {
                let i = i.min(b.len());
                b.splice(i..i, junk);
            }
            if let Some(c) = cut {
                b.truncate(c);
            }
            b
        })
}

fn run<S: Strategy>(salt: u8, strat: S, f: impl Fn(S::Value) -> Result<(), TestCaseError>) {
    if let Err(e) = runner(salt).run(&strat, f) {
        panic!("{e}");
    }
}

// ---------- EPUB / DOCX (zip) ----------

#[test]
fn epub_random_bytes_never_panic() {
    run(1, prop::collection::vec(any::<u8>(), 0..2048), |b| import_bytes("r.epub", b));
}

#[test]
fn epub_corrupted_valid_file_never_panics() {
    run(2, corrupt(valid_epub()), |b| import_bytes("c.epub", b));
}

#[test]
fn epub_with_hostile_xml_never_panics() {
    // zip hợp lệ nhưng nội dung container/opf/xhtml là rác hoặc XML lệch cấu trúc.
    let junk = prop_oneof![
        Just(String::new()),
        "[<>/a-z=\" &#;0-9\\n]{0,200}",
        Just("<container><rootfile full-path=\"../../etc/passwd\"/></container>".to_string()),
        Just("<container><rootfile full-path=\"\"/></container>".to_string()),
        Just("<!DOCTYPE x [<!ENTITY a \"&b;&b;&b;&b;\"><!ENTITY b \"&c;&c;&c;&c;\"><!ENTITY c \"xxxxxxxx\">]><container>&a;</container>".to_string()),
    ];
    run(3, (junk.clone(), junk.clone(), junk), |(container, opf, page)| {
        let bytes = zip_of(&[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/c1.xhtml", page.as_bytes()),
        ]);
        import_bytes("h.epub", bytes)
    });
}

#[test]
fn docx_random_and_corrupted_never_panic() {
    run(4, prop::collection::vec(any::<u8>(), 0..2048), |b| import_bytes("r.docx", b));
    run(5, corrupt(valid_docx()), |b| import_bytes("c.docx", b));
    let xml = prop_oneof![Just(String::new()), "[<>/a-zA-Z:=\" 0-9\\n]{0,300}", Just(DOC_XML.replace("</w:body>", ""))];
    run(6, (xml.clone(), xml), |(doc, core)| {
        import_bytes("h.docx", zip_of(&[("word/document.xml", doc.as_bytes()), ("docProps/core.xml", core.as_bytes())]))
    });
}

// ---------- Kindle (MOBI / AZW / AZW3) ----------

fn kindle_fixture(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kindle").join(name)).unwrap()
}

/// Ghi đè `v` (u32 big-endian) ở `off` nếu còn chỗ.
fn put_u32(b: &mut [u8], off: usize, v: u32) {
    if let Some(s) = b.get_mut(off..off + 4) {
        s.copy_from_slice(&v.to_be_bytes());
    }
}

#[test]
fn kindle_random_bytes_never_panic() {
    run(30, prop::collection::vec(any::<u8>(), 0..2048), |b| import_bytes("r.mobi", b));
    // Đầu PDB hợp lệ ("BOOKMOBI", số bản ghi) + rác: đi sâu hơn vào bộ đọc.
    run(31, (prop::collection::vec(any::<u8>(), 78..2048), 1u16..64), |(mut b, n)| {
        b[60..68].copy_from_slice(b"BOOKMOBI");
        b[76..78].copy_from_slice(&n.to_be_bytes());
        import_bytes("p.azw3", b)
    });
}

#[test]
fn kindle_corrupted_valid_files_never_panic() {
    for (salt, name) in [(32u8, "sample.mobi"), (33, "sample.azw3"), (34, "sample-joint.mobi")] {
        let ext: &'static str = if name.ends_with("azw3") { "c.azw3" } else { "c.mobi" };
        run(salt, corrupt(kindle_fixture(name)), move |b| {
            let dir = tempfile::tempdir().unwrap();
            let p = write_tmp(&dir, ext, &b);
            guarded(ext, move || {
                let _ = import_file(&p, &OcrSettings::default(), NOOP);
                let _ = import::mobi::cover(&p);
            })
        });
    }
}

/// Trường tiêu đề bị sửa thành giá trị cực đoan: số bản ghi văn bản, chỉ mục, bảng HUFF, EXTH, ranh giới KF8.
#[test]
fn kindle_hostile_header_fields_never_panic() {
    let fields: &[usize] = &[4, 8, 0x14, 0x6C, 0x70, 0x74, 0x80, 0xC0, 0xF4, 0xF8, 0xFC];
    let values = prop_oneof![Just(0u32), Just(1), Just(2), Just(0xFFFF), Just(0x7FFF_FFFF), Just(u32::MAX), any::<u32>()];
    for name in ["sample.mobi", "sample.azw3", "sample-joint.mobi"] {
        let seed = kindle_fixture(name);
        let rec0 = u32::from_be_bytes(seed[78..82].try_into().unwrap()) as usize;
        run(35, prop::collection::vec((prop::sample::select(fields.to_vec()), values.clone()), 1..6), |edits| {
            let mut b = seed.clone();
            for (off, v) in edits {
                put_u32(&mut b, rec0 + off, v);
            }
            import_bytes("h.azw3", b)
        });
    }
    // Bảng bản ghi trỏ lung tung (chồng lấn, lùi, vượt cuối file).
    let seed = kindle_fixture("sample.azw3");
    let n = u16::from_be_bytes([seed[76], seed[77]]) as usize;
    run(36, prop::collection::vec((0..n, any::<u32>()), 1..4), |edits| {
        let mut b = seed.clone();
        for (i, v) in edits {
            put_u32(&mut b, 78 + i * 8, v);
        }
        import_bytes("t.azw3", b)
    });
}

#[test]
fn kindle_drm_and_kfx_are_refused_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let mut drm = kindle_fixture("sample.azw3");
    let rec0 = u32::from_be_bytes(drm[78..82].try_into().unwrap()) as usize;
    drm[rec0 + 13] = 1;
    for (name, bytes) in [
        ("drm.azw3", drm),
        ("x.kfx", b"CONT\x02\x00\x00\x00junk".to_vec()),
        ("y.azw", b"\xeaDRMION\xee".to_vec()),
        ("z.azw3", b"TPZ0".to_vec()),
    ] {
        let p = write_tmp(&dir, name, &bytes);
        let err = import_file(&p, &OcrSettings::default(), NOOP).unwrap_err().to_string();
        assert!(err.contains("DRM") || err.contains("KFX") || err.contains("Topaz"), "{name}: {err}");
    }
}

// ---------- HTML / TXT / MD ----------

fn html_soup() -> impl Strategy<Value = String> {
    let tok = prop_oneof![
        Just("<p>"),
        Just("</p>"),
        Just("<h1>"),
        Just("</h1>"),
        Just("<h2>"),
        Just("<div>"),
        Just("</div>"),
        Just("<br>"),
        Just("<script>"),
        Just("</script>"),
        Just("<style>"),
        Just("<!--"),
        Just("-->"),
        Just("<![CDATA["),
        Just("]]>"),
        Just("<"),
        Just(">"),
        Just("</"),
        Just("<a href='"),
        Just("'>"),
        Just("&amp;"),
        Just("&#x110000;"),
        Just("&#xD800;"),
        Just("&#99999999999;"),
        Just("&#;"),
        Just("&;"),
        Just("&nbsp"),
        Just("<title>"),
        Just("</title>"),
        Just("\u{0}"),
        Just("Xin chào"),
        Just(" "),
        Just("\n"),
        Just("<meta charset=\"x\">"),
        Just("<![if"),
        Just("<?xml"),
        Just("<!DOCTYPE"),
    ];
    prop::collection::vec(tok, 0..300).prop_map(|v| v.concat())
}

#[test]
fn html_parse_never_panics_on_tag_soup() {
    run(7, html_soup(), |s| {
        guarded("html::parse", move || {
            let _ = import::html::parse(&s);
            let _ = import::html::decode_entities(&s);
        })
    });
    run(8, any::<String>(), |s| {
        guarded("html::parse(any)", move || {
            let _ = import::html::parse(&s);
        })
    });
}

#[test]
fn html_file_random_bytes_and_soup_never_panic() {
    run(9, prop::collection::vec(any::<u8>(), 0..2048), |b| import_bytes("r.html", b));
    run(10, html_soup(), |s| import_bytes("s.html", s.into_bytes()));
}

#[test]
fn html_pathological_nesting_does_not_hang_or_overflow() {
    // Lồng sâu: parser đệ quy sẽ tràn stack (abort cả tiến trình) — thread mặc định 2 MiB như pool của app.
    for n in [1_000usize, 20_000, 200_000] {
        for open in ["<div>", "<span>", "<p>", "<b>", "<ul><li>", "<!--"] {
            let s = format!("<html><body>{}x", open.repeat(n));
            guarded(&format!("lồng {open} x{n}"), move || {
                let _ = import::html::parse(&s);
            })
            .unwrap();
        }
    }
    // Hàng loạt thực thể và thuộc tính dài.
    let ents = "&amp;".repeat(500_000);
    guarded("nhiều thực thể", move || {
        let _ = import::html::decode_entities(&ents);
    })
    .unwrap();
    let attr = format!("<a href=\"{}\">x</a>", "a".repeat(5_000_000));
    guarded("thuộc tính dài", move || {
        let _ = import::html::parse(&attr);
    })
    .unwrap();
}

#[test]
fn txt_md_random_bytes_never_panic() {
    run(11, prop::collection::vec(any::<u8>(), 0..4096), |b| import_bytes("r.txt", b));
    run(12, prop::collection::vec(any::<u8>(), 0..4096), |b| import_bytes("r.md", b));
    // UTF-16 BOM, UTF-8 BOM, nửa ký tự UTF-8, nhiều dòng trống, tiêu đề markdown lạ.
    let piece = prop_oneof![
        Just(vec![0xFF, 0xFE]),
        Just(vec![0xFE, 0xFF]),
        Just(vec![0xEF, 0xBB, 0xBF]),
        Just(vec![0xE1, 0xBB]),
        Just(b"\n\n\n".to_vec()),
        Just(b"# ".to_vec()),
        Just(b"Chuong 1\n".to_vec()),
        Just("Chương 12. Hết\r\n".as_bytes().to_vec()),
        Just(b"**".to_vec()),
        prop::collection::vec(any::<u8>(), 0..16),
    ];
    run(13, prop::collection::vec(piece, 0..200).prop_map(|v| v.concat()), |b| {
        import_bytes("m.md", b.clone())?;
        import_bytes("m.txt", b)
    });
}

// ---------- ảnh ----------

/// `to_png` là bước đọc/giải mã ảnh của OCR (không cần mô hình OCR).
fn decode_image(dir: &std::path::Path, name: &'static str, bytes: Vec<u8>) -> Result<(), TestCaseError> {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    guarded(name, move || {
        let _ = import::images::to_png(&p);
    })
}

#[test]
fn image_decoders_never_panic_on_corrupt_data() {
    let dir = tempfile::tempdir().unwrap();
    run(14, prop::collection::vec(any::<u8>(), 0..1024), |b| decode_image(dir.path(), "r.png", b));
    run(15, corrupt(valid_png()), |b| decode_image(dir.path(), "c.png", b));
    // Cùng dữ liệu nhưng đuôi file khác (decoder suy theo nội dung chứ không theo đuôi).
    run(16, corrupt(valid_png()), |b| {
        for name in ["c.jpg", "c.tiff", "c.webp", "c.gif", "c.bmp"] {
            decode_image(dir.path(), name, b.clone())?;
        }
        Ok(())
    });
}

#[test]
fn image_header_claiming_huge_size_is_rejected_quickly() {
    // PNG hợp lệ ở phần đầu nhưng IHDR khai 60000x60000 (≈3,6 GB nếu cấp phát thật).
    let mut png = valid_png();
    png[16..20].copy_from_slice(&60000u32.to_be_bytes());
    png[20..24].copy_from_slice(&60000u32.to_be_bytes());
    let dir = tempfile::tempdir().unwrap();
    let p = write_tmp(&dir, "big.png", &png);
    guarded("png khổng lồ", move || {
        let _ = import::images::to_png(&p);
    })
    .unwrap();
}

// ---------- import_file: đường dẫn/ngữ cảnh lạ ----------

#[test]
fn unusual_paths_and_extensions_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["noext", ".epub", "a.EPUB", "a.tar.gz", "x.mobi", "x.doc", "x.pdf.txt", "rỗng.txt"] {
        let p = write_tmp(&dir, name, b"");
        let q = p.clone();
        guarded(name, move || {
            let _ = import_file(&q, &OcrSettings::default(), NOOP);
        })
        .unwrap();
        assert!(import_file(&p, &OcrSettings::default(), NOOP).is_err(), "file rỗng {name} phải trả lỗi");
    }
    // Thư mục không có ảnh.
    let d = tempfile::tempdir().unwrap();
    assert!(import_file(d.path(), &OcrSettings::default(), NOOP).is_err());
}
