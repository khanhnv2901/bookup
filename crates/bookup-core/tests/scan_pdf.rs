//! PDF scan đa nền tảng: pdfium render trang → OCR (docs/DISTRIBUTION.md §4.5–4.6).
//!
//! PDF "scan" sinh ngay trong test: dựng PDF có chữ bằng pdfium, render thành ảnh, rồi nhúng ảnh vào PDF
//! mới không có lớp chữ. Test cần pdfium tự bỏ qua (có in cảnh báo) nếu chưa có thư viện — chạy
//! `scripts/fetch-pdfium.*` rồi đặt `BOOKUP_PDFIUM_DIR`. Test cần mô hình `ocrs` (tải mạng) là `#[ignore]`:
//! `cargo test -p bookup-core --test scan_pdf -- --ignored`.

use bookup_core::import::import_file;
use bookup_core::pdf_render::{self, PdfRenderer};
use bookup_core::settings::OcrSettings;
use std::path::{Path, PathBuf};

const NOOP: &(dyn Fn(bookup_core::import::ImportProgress) + Send + Sync) = &|_| {};

const LINES: [&str; 3] = ["The quick brown fox jumps", "over the lazy dog near the river", "Chapter one begins here today"];

fn have_pdfium() -> bool {
    let ok = pdf_render::pdfium_available();
    if !ok {
        eprintln!("BỎ QUA: chưa có pdfium (chạy scripts/fetch-pdfium rồi đặt BOOKUP_PDFIUM_DIR)");
    }
    ok
}

/// PDF chỉ có ảnh (không có lớp chữ), `pages` trang giống nhau.
fn scan_pdf(dir: &Path, pages: usize) -> PathBuf {
    let text_pdf = pdf_render::text_to_pdf(&[LINES.iter().map(|s| s.to_string()).collect()]).unwrap();
    let png = PdfRenderer::open_bytes(&text_pdf, None).unwrap().render_png(0, 1600).unwrap();
    let img = image::load_from_memory(&png).unwrap();
    let bytes = pdf_render::images_to_pdf(&vec![img; pages]).unwrap();
    let path = dir.join("scan.pdf");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn settings(engine: &str, model_dir: &Path) -> OcrSettings {
    OcrSettings {
        engine: engine.into(),
        // Tránh vô tình dùng Tesseract trên máy dev làm kết quả test không ổn định.
        tesseract_path: "khong-ton-tai".into(),
        ocrs_model_dir: model_dir.display().to_string(),
        ..OcrSettings::default()
    }
}

#[test]
fn pdf_co_lop_chu_khong_can_ocr() {
    if !have_pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let bytes = pdf_render::text_to_pdf(&[LINES.iter().map(|s| s.to_string()).collect()]).unwrap();
    let path = dir.path().join("text.pdf");
    std::fs::write(&path, bytes).unwrap();
    let book = import_file(&path, &settings("off", dir.path()), NOOP).unwrap();
    assert_eq!(book.ocr_pages, 0);
    let all: String = book.chapters.iter().flat_map(|c| c.paragraphs.iter()).cloned().collect::<Vec<_>>().join(" ");
    assert!(all.contains("quick brown fox"), "{all}");
}

#[test]
fn pdf_scan_thieu_mo_hinh_bao_can_tai_goi() {
    if !have_pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = scan_pdf(dir.path(), 2);
    // pdfium phải render được trang scan; còn engine ocrs chưa có mô hình thì báo cần tải gói.
    let err = import_file(&path, &settings("ocrs", dir.path()), NOOP).err().unwrap().to_string();
    assert!(err.contains("Nhận diện chữ"), "{err}");
}

fn normalized(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>()
}

fn check_ocr(book: &bookup_core::Book, pages: usize) {
    assert_eq!(book.ocr_pages, pages);
    let all = normalized(&book.chapters.iter().flat_map(|c| c.paragraphs.iter()).cloned().collect::<Vec<_>>().join(" "));
    for word in ["quick", "brown", "lazy", "river", "chapter"] {
        assert!(all.contains(word), "thiếu '{word}' trong kết quả OCR: {all}");
    }
}

/// Dùng `BOOKUP_OCRS_MODEL_DIR` nếu có, không thì tải mô hình ocrs vào thư mục tạm.
fn model_dir(tmp: &Path) -> PathBuf {
    if let Some(d) = std::env::var_os("BOOKUP_OCRS_MODEL_DIR") {
        return PathBuf::from(d);
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    for f in ["text-detection.onnx", "text-recognition.onnx"] {
        let url = format!("https://ocrs-models.s3-accelerate.amazonaws.com/{f}");
        let bytes = rt.block_on(async { reqwest::get(&url).await?.error_for_status()?.bytes().await }).unwrap();
        std::fs::write(tmp.join(f), &bytes).unwrap();
    }
    tmp.to_path_buf()
}

/// Đầu-cuối: PDF scan → pdfium → ocrs. Cần mạng (hoặc BOOKUP_OCRS_MODEL_DIR) và pdfium.
#[test]
#[ignore = "cần tải mô hình ocrs qua mạng và thư viện pdfium"]
fn pdf_scan_pdfium_va_ocrs() {
    assert!(pdf_render::pdfium_available(), "cần pdfium: scripts/fetch-pdfium + BOOKUP_PDFIUM_DIR");
    let dir = tempfile::tempdir().unwrap();
    let models = model_dir(dir.path());
    let path = scan_pdf(dir.path(), 2);
    let book = import_file(&path, &settings("ocrs", &models), NOOP).unwrap();
    check_ocr(&book, 2);
}

/// `auto` chọn ocrs khi đã có mô hình (máy không cài Tesseract).
#[test]
#[ignore = "cần tải mô hình ocrs qua mạng và thư viện pdfium"]
fn auto_chon_ocrs_khi_co_mo_hinh() {
    assert!(pdf_render::pdfium_available(), "cần pdfium");
    let dir = tempfile::tempdir().unwrap();
    let models = model_dir(dir.path());
    let ocr = bookup_core::ocr::Ocr::from_settings(&settings("auto", &models)).unwrap();
    assert!(matches!(ocr.engine, bookup_core::ocr::Engine::Ocrs { .. }));
    let st = bookup_core::ocr::status(&settings("auto", &models));
    assert!(st.ocrs_available && st.needs_component.is_none());
}

/// Hủy giữa các trang OCR: đặt cờ ngay khi báo trang đầu → dừng trước trang kế, không trả sách dở.
#[test]
#[ignore = "cần tải mô hình ocrs qua mạng và thư viện pdfium"]
fn huy_giua_cac_trang_ocr() {
    use std::sync::atomic::{AtomicBool, Ordering};
    assert!(pdf_render::pdfium_available(), "cần pdfium");
    let dir = tempfile::tempdir().unwrap();
    let models = model_dir(dir.path());
    let path = scan_pdf(dir.path(), 4);
    let cancel = AtomicBool::new(false);
    let pages_seen = std::sync::atomic::AtomicUsize::new(0);
    let err = bookup_core::import::import_file_cancellable(
        &path,
        &settings("ocrs", &models),
        &|p| {
            if p.stage == "ocr" && p.current < p.total {
                pages_seen.fetch_add(1, Ordering::Relaxed);
                cancel.store(true, Ordering::Relaxed);
            }
        },
        &cancel,
    )
    .unwrap_err();
    assert!(bookup_core::import::is_cancelled(&err));
    // Trang đang OCR dở lúc bấm Hủy vẫn có thể xong (ocrs chạy 1 trang/lần, kênh đệm 1 trang), nhưng không OCR nốt cả sách.
    let seen = pages_seen.load(Ordering::Relaxed);
    assert!((1..=2).contains(&seen), "phải dừng ngay sau trang đầu (thấy {seen} trang)");
}
