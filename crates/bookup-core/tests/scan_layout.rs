//! Sách scan có bố cục: đoạn thụt đầu dòng không có dòng trống, tiêu đề chương cỡ to (không có chữ "Chapter"),
//! số trang, đoạn bị cắt qua trang, trang hai cột → phải ra đúng số đoạn/chương (docs/DESIGN.md §6.2).
//!
//! Fixture sinh ngay trong test: pdfium dựng trang có chữ đặt đúng vị trí → render thành ảnh → nhúng ảnh vào PDF
//! mới không có lớp chữ. Cần pdfium (tự bỏ qua nếu chưa có) và một engine OCR:
//! - Windows/macOS: OCR của hệ điều hành (tự bỏ qua nếu máy chưa cài ngôn ngữ);
//! - mọi nền tảng: `ocrs` với `BOOKUP_OCRS_MODEL_DIR` — `cargo test -p bookup-core --test scan_layout -- --ignored`.

use bookup_core::import::import_file;
use bookup_core::pdf_render::{self, PdfRenderer, TextRun};
use bookup_core::settings::OcrSettings;
use bookup_core::Book;
use std::path::{Path, PathBuf};

const NOOP: &(dyn Fn(bookup_core::import::ImportProgress) + Send + Sync) = &|_| {};

const PARAS: [&str; 8] = [
    "Alice was beginning to get very tired of sitting by her sister on the bank, and of having nothing to do: once or twice she had peeped into the book her sister was reading, but it had no pictures or conversations in it.",
    "So she was considering in her own mind whether the pleasure of making a daisy-chain would be worth the trouble of getting up and picking the daisies, when suddenly a White Rabbit with pink eyes ran close by her.",
    "There was nothing so very remarkable in that, nor did Alice think it so very much out of the way to hear the Rabbit say to itself that it should be late. When she thought it over afterwards, it occurred to her that she ought to have wondered at this, but at the time it all seemed quite natural.",
    "In another moment down went Alice after it, never once considering how in the world she was to get out again. The rabbit-hole went straight on like a tunnel for some way, and then dipped suddenly down.",
    "Either the well was very deep, or she fell very slowly, for she had plenty of time as she went down to look about her and to wonder what was going to happen next.",
    "Curiouser and curiouser, cried Alice, she was so much surprised that for the moment she quite forgot how to speak good English. Now I am opening out like the largest telescope that ever was.",
    "Soon her eye fell on a little glass box that was lying under the table, and she opened it, and found in it a very small cake, on which the words eat me were beautifully marked in currants.",
    "She ate a little bit and said anxiously to herself which way, which way, holding her hand on the top of her head to feel which way it was growing.",
];

const LEFT: [&str; 3] = [
    "The garden was full of bright flowers and cool fountains where the roses grew along the old stone wall.",
    "Beyond the garden there was a small wooden gate that nobody had opened for many years.",
    "A narrow path led from the gate down to the quiet village by the hill.",
];
const RIGHT: [&str; 3] = [
    "The river ran slowly through the green valley and carried small boats toward the distant sea.",
    "Fishermen mended their nets on the bank while children played in the shallow water nearby.",
    "At sunset the whole river turned to gold and the birds flew home across the sky.",
];

fn have_pdfium() -> bool {
    let ok = pdf_render::pdfium_available();
    if !ok {
        eprintln!("BỎ QUA: chưa có pdfium (chạy scripts/fetch-pdfium rồi đặt BOOKUP_PDFIUM_DIR)");
    }
    ok
}

/// OCR hệ điều hành nếu dùng được trên máy này.
fn system_ocr() -> Option<OcrSettings> {
    let s = OcrSettings { engine: "system".into(), tesseract_path: "khong-ton-tai".into(), ..OcrSettings::default() };
    if cfg!(any(windows, target_os = "macos")) && bookup_core::ocr::status(&s).windows_available {
        Some(s)
    } else {
        eprintln!("BỎ QUA: máy này không có OCR hệ điều hành (Windows OCR / macOS Vision)");
        None
    }
}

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

const LEFT_MARGIN: f32 = 60.0;
const PITCH: f32 = 21.0;
const BODY: f32 = 14.0;

fn run(text: impl Into<String>, x: f32, y: f32, size: f32, bold: bool) -> TextRun {
    TextRun { text: text.into(), x, y, size, bold }
}

fn centered(text: &str, y: f32, size: f32) -> TextRun {
    run(text, (595.0 - text.len() as f32 * size * 0.55) / 2.0, y, size, true)
}

/// Các dòng của một đoạn, đánh dấu dòng đầu (để thụt vào).
fn wrapped(para: &str, width_chars: usize) -> Vec<(String, bool)> {
    bookup_core::text::wrap(para, width_chars).into_iter().enumerate().map(|(i, l)| (l, i == 0)).collect()
}

/// Đặt các dòng từ `top` xuống dưới; dòng đầu đoạn thụt 26pt (không có khoảng cách giữa các đoạn).
fn flow(lines: &[(String, bool)], x: f32, top: f32) -> Vec<TextRun> {
    lines
        .iter()
        .enumerate()
        .map(|(i, (t, first))| run(t.clone(), x + if *first { 26.0 } else { 0.0 }, top - i as f32 * PITCH, BODY, false))
        .collect()
}

/// 3 trang: chương 1 (tiêu đề to) trang 1–2 với đoạn thứ 3 bị cắt qua trang, chương 2 ở trang 3.
fn book_pages() -> Vec<Vec<TextRun>> {
    let lines: Vec<Vec<(String, bool)>> = PARAS.iter().map(|p| wrapped(p, 58)).collect();
    let flat = |from: usize, to: usize| -> Vec<(String, bool)> { lines[from..to].iter().flatten().cloned().collect() };
    // Trang 1: tiêu đề + đoạn 1, 2 + 2 dòng đầu của đoạn 3; trang 2: phần còn lại của đoạn 3 + đoạn 4, 5.
    let cut = lines[0].len() + lines[1].len() + 2;
    let ch1 = flat(0, 5);
    let (p1, p2) = ch1.split_at(cut);
    let page_no = |n: u32| run(n.to_string(), 292.0, 40.0, 12.0, false);

    let mut page1 = vec![centered("Down the Rabbit-Hole", 842.0 - 130.0, 30.0)];
    page1.extend(flow(p1, LEFT_MARGIN, 842.0 - 200.0));
    page1.push(page_no(1));
    let mut page2 = flow(p2, LEFT_MARGIN, 842.0 - 100.0);
    page2.push(page_no(2));
    let mut page3 = vec![centered("The Pool of Tears", 842.0 - 130.0, 30.0)];
    page3.extend(flow(&flat(5, 8), LEFT_MARGIN, 842.0 - 200.0));
    page3.push(page_no(3));
    vec![page1, page2, page3]
}

fn scan_book(dir: &Path) -> PathBuf {
    scan_of(dir, "scan.pdf", &book_pages())
}

fn two_column(dir: &Path) -> PathBuf {
    let col = |paras: &[&str], x: f32| -> Vec<TextRun> {
        let lines: Vec<(String, bool)> = paras.iter().flat_map(|p| wrapped(p, 34)).collect();
        flow(&lines, x, 842.0 - 110.0)
    };
    let mut page = col(&LEFT, 45.0);
    page.extend(col(&RIGHT, 345.0));
    scan_of(dir, "columns.pdf", &[page])
}

/// Dựng PDF có chữ → render ảnh → PDF chỉ có ảnh (không có lớp chữ).
fn scan_of(dir: &Path, name: &str, pages: &[Vec<TextRun>]) -> PathBuf {
    let text_pdf = pdf_render::runs_to_pdf(pages).unwrap();
    let r = PdfRenderer::open_bytes(&text_pdf, None).unwrap();
    let imgs: Vec<_> =
        (0..pages.len() as u32).map(|i| image::load_from_memory(&r.render_png(i, 1600).unwrap()).unwrap()).collect();
    let path = dir.join(name);
    std::fs::write(&path, pdf_render::images_to_pdf(&imgs).unwrap()).unwrap();
    path
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect()
}

fn check_book(book: &Book) {
    let titles: Vec<String> = book.chapters.iter().map(|c| norm(&c.title)).collect();
    let counts: Vec<usize> = book.chapters.iter().map(|c| c.paragraphs.len()).collect();
    let dump = format!("{:#?}", book.chapters.iter().map(|c| (&c.title, &c.paragraphs)).collect::<Vec<_>>());
    assert_eq!(book.chapters.len(), 2, "phải có 2 chương: {dump}");
    assert!(titles[0].contains("rabbit") && titles[1].contains("pool"), "tên chương sai: {titles:?}");
    assert_eq!(counts, vec![5, 3], "số đoạn mỗi chương: {dump}");
    // Tiêu đề không dính vào đoạn đầu; số trang không thành đoạn.
    assert!(!norm(&book.chapters[0].paragraphs[0]).contains("rabbit hole"), "{dump}");
    for p in book.chapters.iter().flat_map(|c| c.paragraphs.iter()) {
        assert!(p.chars().filter(|c| c.is_alphabetic()).count() > 20, "đoạn quá ngắn/rác (số trang?): {p:?}");
    }
    // Đoạn thứ 3 bị cắt qua trang 1→2 phải được nối lại thành một đoạn.
    let third = norm(&book.chapters[0].paragraphs[2]);
    assert!(third.contains("nothing so very") && third.contains("seemed quite"), "đoạn qua trang chưa nối: {third}");
}

fn check_columns(book: &Book) {
    let paras: Vec<String> = book.chapters.iter().flat_map(|c| c.paragraphs.iter().map(|p| norm(p))).collect();
    let dump = format!("{paras:#?}");
    assert_eq!(paras.len(), 6, "{dump}");
    let order = ["garden was full", "beyond the garden", "narrow path", "river ran slowly", "fishermen", "at sunset"];
    for (p, want) in paras.iter().zip(order) {
        assert!(p.contains(want), "sai thứ tự đọc: cần '{want}', có '{p}'\n{dump}");
    }
}

/// PDF có lớp chữ (không cần OCR): vị trí chữ lấy từ pdfium, cùng cách dựng đoạn/chương.
#[test]
fn pdf_lop_chu_doan_va_chuong_dung_bo_cuc() {
    if !have_pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text.pdf");
    std::fs::write(&path, pdf_render::runs_to_pdf(&book_pages()).unwrap()).unwrap();
    let off = OcrSettings { engine: "off".into(), ..OcrSettings::default() };
    let book = import_file(&path, &off, NOOP).unwrap();
    assert_eq!(book.ocr_pages, 0);
    check_book(&book);
}

#[test]
fn scan_he_thong_doan_va_chuong_dung_bo_cuc() {
    if !have_pdfium() {
        return;
    }
    let Some(s) = system_ocr() else { return };
    let dir = tempfile::tempdir().unwrap();
    let book = import_file(&scan_book(dir.path()), &s, NOOP).unwrap();
    assert_eq!(book.ocr_pages, 3);
    check_book(&book);
}

#[test]
fn scan_he_thong_hai_cot() {
    if !have_pdfium() {
        return;
    }
    let Some(s) = system_ocr() else { return };
    let dir = tempfile::tempdir().unwrap();
    let book = import_file(&two_column(dir.path()), &s, NOOP).unwrap();
    check_columns(&book);
}

fn ocrs_settings(models: &Path) -> OcrSettings {
    OcrSettings {
        engine: "ocrs".into(),
        tesseract_path: "khong-ton-tai".into(),
        ocrs_model_dir: models.display().to_string(),
        ..OcrSettings::default()
    }
}

#[test]
#[ignore = "cần tải mô hình ocrs qua mạng và thư viện pdfium"]
fn scan_ocrs_doan_va_chuong_dung_bo_cuc() {
    assert!(pdf_render::pdfium_available(), "cần pdfium");
    let dir = tempfile::tempdir().unwrap();
    let models = model_dir(dir.path());
    let book = import_file(&scan_book(dir.path()), &ocrs_settings(&models), NOOP).unwrap();
    check_book(&book);
}

#[test]
#[ignore = "cần tải mô hình ocrs qua mạng và thư viện pdfium"]
fn scan_ocrs_hai_cot() {
    assert!(pdf_render::pdfium_available(), "cần pdfium");
    let dir = tempfile::tempdir().unwrap();
    let models = model_dir(dir.path());
    let book = import_file(&two_column(dir.path()), &ocrs_settings(&models), NOOP).unwrap();
    check_columns(&book);
}
