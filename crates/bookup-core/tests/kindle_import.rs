//! Nhập sách Kindle (MOBI6, AZW3/KF8, file kết hợp) từ các file mẫu trong `tests/fixtures/kindle/`.
//!
//! Các file mẫu do Calibre (`ebook-convert`) sinh từ `source.html` (truyện tự viết, không bản quyền):
//! `sample.mobi` (`--mobi-file-type old`), `sample.azw3`, `sample-joint.mobi` (`--mobi-file-type both`).

use bookup_core::import::{import_file, mobi, ImportProgress};
use bookup_core::settings::OcrSettings;
use std::path::PathBuf;

const NOOP: &(dyn Fn(ImportProgress) + Send + Sync) = &|_| {};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kindle").join(name)
}

fn check(name: &str) {
    let book = import_file(&fixture(name), &OcrSettings::default(), NOOP).unwrap_or_else(|e| panic!("{name}: {e:#}"));
    assert_eq!(book.format, "kindle");
    assert_eq!(book.title, "Truyện thử Kindle", "{name}");
    assert_eq!(book.author.as_deref(), Some("Nguyễn Văn Thử"), "{name}");
    let titles: Vec<&str> = book.chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Chương 1. Khởi đầu", "Chương 2. Chuyến đi", "Chương 3. Thành phố"], "{name}");
    let all: Vec<&str> = book.chapters.iter().flat_map(|c| c.paragraphs.iter().map(String::as_str)).collect();
    assert!(all.contains(&"Mỗi sáng cô ra bờ sông nhìn những con thuyền đi qua & mơ về thành phố."), "{name}: {all:?}");
    assert!(all.contains(&"Con đường dài, nhưng cô không sợ — “Mình sẽ đến nơi,” cô nói."), "{name}: {all:?}");
    assert_eq!(book.chapters[2].paragraphs.last().map(String::as_str), Some("Đây là đoạn cuối cùng của cuốn sách thử nghiệm."));
    // Không lọt CSS (luồng phụ của KF8) hay tiêu đề trùng vào nội dung.
    assert!(!all.iter().any(|p| p.contains('{') || p.contains("Chương 1. Khởi đầu")), "{name}: {all:?}");
    assert_eq!(book.language.as_deref(), Some("vi"));
}

#[test]
fn mobi6_imports_title_author_chapters() {
    check("sample.mobi");
}

#[test]
fn azw3_kf8_imports_title_author_chapters() {
    check("sample.azw3");
}

#[test]
fn joint_mobi_kf8_imports_title_author_chapters() {
    check("sample-joint.mobi");
}

#[test]
fn azw_extension_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("Sách.AZW");
    std::fs::copy(fixture("sample.mobi"), &p).unwrap();
    assert_eq!(import_file(&p, &OcrSettings::default(), NOOP).unwrap().chapters.len(), 3);
}

#[test]
fn covers_are_extracted() {
    for name in ["sample.mobi", "sample.azw3", "sample-joint.mobi"] {
        let raw = mobi::cover(&fixture(name)).unwrap().unwrap_or_else(|| panic!("{name}: không có bìa"));
        let jpg = bookup_core::cover::thumbnail_jpeg(&raw).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8], "{name}");
        assert!(bookup_core::cover::extract(&fixture(name), "kindle").is_some(), "{name}");
    }
}

/// Đặt cờ mã hóa trong tiêu đề PalmDOC (bản ghi 0, byte 12-13) => báo DRM, không đọc tiếp.
#[test]
fn drm_books_are_refused_with_vietnamese_message() {
    for name in ["sample.mobi", "sample.azw3", "sample-joint.mobi"] {
        let mut data = std::fs::read(fixture(name)).unwrap();
        let rec0 = u32::from_be_bytes(data[78..82].try_into().unwrap()) as usize;
        data[rec0 + 13] = 2;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("drm.azw3");
        std::fs::write(&p, data).unwrap();
        let err = import_file(&p, &OcrSettings::default(), NOOP).unwrap_err().to_string();
        assert!(err.contains("Sách có DRM, BookUp không mở được"), "{name}: {err}");
        assert!(mobi::cover(&p).is_err());
    }
}

#[test]
fn kfx_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [("a.kfx", &b"CONT\x02\x00\x00\x00"[..]), ("b.azw", b"CONT\x02\x00"), ("c.azw3", b"\xeaDRMION\xee\x00")]
    {
        let p = dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        let err = import_file(&p, &OcrSettings::default(), NOOP).unwrap_err().to_string();
        assert!(err.contains("KFX") || err.contains("DRM"), "{name}: {err}");
    }
}
