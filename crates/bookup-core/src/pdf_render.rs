//! Render trang PDF thành ảnh PNG (để OCR sách scan), đa nền tảng (docs/DISTRIBUTION.md §4.6).
//!
//! - Chính: **pdfium** (thư viện động lấy từ bblanchon/pdfium-binaries, gói kèm trình cài).
//! - Dự phòng trên Windows: `Windows.Data.Pdf` (WinRT) khi không tìm thấy/không nạp được pdfium.
//!
//! Thứ tự tìm thư viện pdfium (`pdfium.dll` / `libpdfium.so` / `libpdfium.dylib`):
//! 1. biến môi trường `BOOKUP_PDFIUM_DIR`
//! 2. thư mục `pdfium/` cạnh file thực thi, thư mục resource của Tauri (xem [`search_dirs`])
//! 3. thư mục dữ liệu app: `<dữ liệu>/BookUp/pdfium/`
//! 4. thư viện hệ thống (trình nạp động của hệ điều hành tự tìm)

use anyhow::{anyhow, bail, Result};
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Trần cạnh bitmap render PDF (trang khổ cực lớn không được phình bộ nhớ vô hạn).
const MAX_RENDER_SIDE: u32 = 8192;

/// Biến môi trường chỉ định thư mục chứa thư viện pdfium.
pub const PDFIUM_DIR_ENV: &str = "BOOKUP_PDFIUM_DIR";

/// Các thư mục sẽ được tìm thư viện pdfium, theo thứ tự ưu tiên.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os(PDFIUM_DIR_ENV) {
        if !d.is_empty() {
            dirs.push(PathBuf::from(d));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // Windows / Linux AppImage: pdfium/ cạnh file thực thi; Tauri `bundle.resources` cũng đặt ở đây.
            dirs.push(dir.join("pdfium"));
            dirs.push(dir.join("resources").join("pdfium"));
            dirs.push(dir.to_path_buf());
            // macOS .app: Contents/MacOS/<exe> → Contents/Resources/...
            dirs.push(dir.join("../Resources/pdfium"));
            dirs.push(dir.join("../Resources/resources/pdfium"));
            // Linux .deb/.rpm: /usr/bin/<exe> → /usr/lib/<tên app>/...
            for name in ["BookUp", "bookup", "bookup-app"] {
                dirs.push(dir.join("../lib").join(name).join("pdfium"));
                dirs.push(dir.join("../lib").join(name).join("resources/pdfium"));
            }
        }
    }
    dirs.push(crate::library::Library::configured_root().join("pdfium"));
    dirs
}

fn library_file(dir: &Path) -> PathBuf {
    Pdfium::pdfium_platform_library_name_at_path(dir)
}

/// Đường dẫn thư viện pdfium tìm thấy (nếu có) — không nạp.
pub fn find_library() -> Option<PathBuf> {
    search_dirs().into_iter().map(|d| library_file(&d)).find(|p| p.is_file())
}

/// pdfium chỉ được khởi tạo một lần cho cả tiến trình.
static PDFIUM: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();

fn init_pdfium() -> std::result::Result<Pdfium, String> {
    let mut errors: Vec<String> = Vec::new();
    for dir in search_dirs() {
        let lib = library_file(&dir);
        if !lib.is_file() {
            continue;
        }
        match Pdfium::bind_to_library(&lib) {
            Ok(b) => return Ok(Pdfium::new(b)),
            Err(e) => errors.push(format!("{}: {e}", lib.display())),
        }
    }
    match Pdfium::bind_to_system_library() {
        Ok(b) => Ok(Pdfium::new(b)),
        Err(e) => {
            if errors.is_empty() {
                errors.push(format!("không tìm thấy thư viện pdfium (đặt {PDFIUM_DIR_ENV} hoặc chạy scripts/fetch-pdfium): {e}"));
            }
            Err(errors.join("; "))
        }
    }
}

fn pdfium() -> Result<&'static Pdfium> {
    PDFIUM.get_or_init(init_pdfium).as_ref().map_err(|e| anyhow!("pdfium không khả dụng: {e}"))
}

/// pdfium có dùng được không (đã nạp được thư viện).
pub fn pdfium_available() -> bool {
    pdfium().is_ok()
}

pub enum PdfRenderer {
    Pdfium(Box<PdfDocument<'static>>),
    #[cfg(windows)]
    WinRt(crate::winrt::PdfRenderer),
}

impl PdfRenderer {
    /// Mở PDF để render. pdfium trước; Windows thì rơi về WinRT nếu pdfium lỗi.
    pub fn open(path: &Path) -> Result<Self> {
        // pdfium đọc thẳng từ file theo nhu cầu, không chép cả PDF vào RAM.
        let first_err = match pdfium()
            .and_then(|p| p.load_pdf_from_file(path, None).map_err(|e| anyhow!("pdfium không mở được PDF: {e}")))
        {
            Ok(doc) => return Ok(Self::Pdfium(Box::new(doc))),
            Err(e) => e,
        };
        #[cfg(windows)]
        if let Ok(r) = crate::winrt::PdfRenderer::open(path) {
            return Ok(Self::WinRt(r));
        }
        if !path.is_file() {
            return Err(anyhow!("không đọc được {}", path.display()));
        }
        Err(first_err)
    }

    /// `path` chỉ dùng cho đường dự phòng WinRT (cần file trên đĩa).
    pub fn open_bytes(bytes: &[u8], #[allow(unused_variables)] path: Option<&Path>) -> Result<Self> {
        let first_err = match pdfium()
            .and_then(|p| p.load_pdf_from_byte_vec(bytes.to_vec(), None).map_err(|e| anyhow!("pdfium không mở được PDF: {e}")))
        {
            Ok(doc) => return Ok(Self::Pdfium(Box::new(doc))),
            Err(e) => e,
        };
        #[cfg(windows)]
        if let Some(p) = path {
            if let Ok(r) = crate::winrt::PdfRenderer::open(p) {
                return Ok(Self::WinRt(r));
            }
        }
        Err(first_err)
    }

    pub fn backend(&self) -> &'static str {
        match self {
            Self::Pdfium(_) => "pdfium",
            #[cfg(windows)]
            Self::WinRt(_) => "WinRT",
        }
    }

    pub fn page_count(&self) -> Result<u32> {
        match self {
            Self::Pdfium(d) => Ok(d.pages().len() as u32),
            #[cfg(windows)]
            Self::WinRt(r) => r.page_count(),
        }
    }

    /// Render trang (0-based) thành PNG rộng `width` px.
    pub fn render_png(&self, index: u32, width: u32) -> Result<Vec<u8>> {
        match self {
            Self::Pdfium(d) => {
                let page = d.pages().get(index as _).map_err(|e| anyhow!("không lấy được trang {}: {e}", index + 1))?;
                let cfg = PdfRenderConfig::new()
                    .set_target_width(width.clamp(1, MAX_RENDER_SIDE) as i32)
                    .set_maximum_height(MAX_RENDER_SIDE as i32)
                    .render_form_data(false);
                let img = page
                    .render_with_config(&cfg)
                    .map_err(|e| anyhow!("pdfium không render được trang {}: {e}", index + 1))?
                    .as_image()
                    .map_err(|e| anyhow!("pdfium: {e}"))?;
                // Nền trong suốt/không đồng nhất làm OCR kém → luôn xuất ảnh xám.
                let gray = img.into_luma8();
                let mut out = std::io::Cursor::new(Vec::new());
                gray.write_to(&mut out, image::ImageFormat::Png)?;
                Ok(out.into_inner())
            }
            #[cfg(windows)]
            Self::WinRt(r) => r.render_png(index, width),
        }
    }
}

/// Một đoạn chữ của pdfium: văn bản và hộp bao (toạ độ PDF, gốc ở góc dưới trái).
struct Seg {
    text: String,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

/// `seg.text()` của pdfium lấy mọi ký tự chạm vào hộp của đoạn nên kéo theo chữ đầu của từ kế bên ("is l" + "like",
/// "A f" + "few", chữ cái đầu to + thân đoạn). Hai hộp chồng nhau trên cùng hàng mà đuôi đoạn trước lặp lại đúng
/// đầu đoạn sau thì cắt phần lặp (tối đa 3 ký tự) khỏi đoạn trước.
fn dedupe_overlaps(segs: &mut [Seg]) {
    for k in 0..segs.len().saturating_sub(1) {
        let (a, b) = (&segs[k], &segs[k + 1]);
        let same_row = a.top.min(b.top) - a.bottom.max(b.bottom) > 0.5 * (a.top - a.bottom).min(b.top - b.bottom);
        if !(same_row && a.right > b.left && b.right > a.left) {
            continue;
        }
        let (ac, bc): (Vec<char>, Vec<char>) = (a.text.chars().collect(), b.text.chars().collect());
        let max = 3.min(ac.len().saturating_sub(1)).min(bc.len());
        if let Some(n) =
            (1..=max).rev().find(|&n| ac[ac.len() - n..] == bc[..n] && !ac[ac.len() - n..].iter().all(|c| c.is_whitespace()))
        {
            let keep: String = ac[..ac.len() - n].iter().collect();
            segs[k].text = keep.trim_end().to_string();
        }
    }
}

impl PdfRenderer {
    /// Các dòng chữ của lớp chữ trang `index` (0-based) kèm vị trí, để dựng đoạn/chương như trang OCR.
    /// Chỉ pdfium có; `None` nếu trang không có chữ hoặc backend không hỗ trợ.
    // Trên Linux/macOS enum chỉ có biến thể Pdfium nên mẫu luôn khớp; Windows có thêm WinRT.
    #[allow(irrefutable_let_patterns)]
    pub fn text_layout(&self, index: u32) -> Option<crate::layout::PageLayout> {
        let Self::Pdfium(d) = self else { return None };
        let page = d.pages().get(index as _).ok()?;
        let text = page.text().ok()?;
        let height = page.height().value;
        // `seg.text()` lấy mọi ký tự chạm vào hộp của đoạn nên kéo theo chữ đầu của từ kế bên ("is l" + "like",
        // "A f" + "few", chữ cái đầu to + thân đoạn). Hai hộp chồng nhau trên cùng hàng mà đuôi đoạn trước lặp lại
        // đúng đầu đoạn sau thì cắt phần lặp khỏi đoạn trước.
        let mut segs: Vec<Seg> = Vec::new();
        for seg in text.segments().iter() {
            let t = seg.text().replace(['\r', '\n', '\t'], " ");
            let b = seg.bounds();
            segs.push(Seg {
                text: t.trim().to_string(),
                left: b.left().value,
                right: b.right().value,
                top: b.top().value,
                bottom: b.bottom().value,
            });
        }
        dedupe_overlaps(&mut segs);
        let mut lines = Vec::new();
        for s in segs {
            if s.text.is_empty() {
                continue;
            }
            lines.push(crate::layout::LayoutLine::new(s.text, s.left, height - s.top, s.right - s.left, s.top - s.bottom));
        }
        (!lines.is_empty()).then_some(crate::layout::PageLayout { width: page.width().value, height, lines })
    }
}

/// Dựng PDF "scan" (mỗi trang chỉ có một ảnh, không có lớp chữ) từ các ảnh. Dùng cho test và công cụ dev.
pub fn images_to_pdf(images: &[image::DynamicImage]) -> Result<Vec<u8>> {
    let pdf = pdfium()?;
    let mut doc = pdf.create_new_pdf().map_err(|e| anyhow!("{e}"))?;
    for img in images {
        let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).map_err(|e| anyhow!("{e}"))?;
        let (pw, ph) = (page.width(), page.height());
        page.objects_mut()
            .create_image_object(PdfPoints::ZERO, PdfPoints::ZERO, img, Some(pw), Some(ph))
            .map_err(|e| anyhow!("{e}"))?;
    }
    let bytes = doc.save_to_bytes().map_err(|e| anyhow!("{e}"))?;
    if bytes.is_empty() {
        bail!("PDF rỗng");
    }
    Ok(bytes)
}

/// Dựng PDF có lớp chữ (font chuẩn Helvetica), mỗi phần tử `pages` là các dòng của một trang.
pub fn text_to_pdf(pages: &[Vec<String>]) -> Result<Vec<u8>> {
    let pdf = pdfium()?;
    let mut doc = pdf.create_new_pdf().map_err(|e| anyhow!("{e}"))?;
    let font = doc.fonts_mut().helvetica();
    for lines in pages {
        let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).map_err(|e| anyhow!("{e}"))?;
        let top = page.height().value - 90.0;
        for (i, line) in lines.iter().enumerate() {
            page.objects_mut()
                .create_text_object(PdfPoints::new(60.0), PdfPoints::new(top - i as f32 * 40.0), line, font, PdfPoints::new(28.0))
                .map_err(|e| anyhow!("{e}"))?;
        }
    }
    doc.save_to_bytes().map_err(|e| anyhow!("{e}"))
}

/// Một đoạn chữ đặt tại vị trí cụ thể (đơn vị điểm PDF, gốc ở góc dưới trái) — để dựng trang có bố cục
/// (tiêu đề cỡ to, thụt đầu dòng, hai cột…) cho test và công cụ dev.
#[derive(Debug, Clone)]
pub struct TextRun {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub bold: bool,
}

/// Dựng PDF có lớp chữ với từng đoạn chữ đặt ở vị trí tùy ý (A4: 595 × 842 điểm).
pub fn runs_to_pdf(pages: &[Vec<TextRun>]) -> Result<Vec<u8>> {
    let pdf = pdfium()?;
    let mut doc = pdf.create_new_pdf().map_err(|e| anyhow!("{e}"))?;
    let (regular, bold) = (doc.fonts_mut().helvetica(), doc.fonts_mut().helvetica_bold());
    for runs in pages {
        let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).map_err(|e| anyhow!("{e}"))?;
        for r in runs {
            page.objects_mut()
                .create_text_object(
                    PdfPoints::new(r.x),
                    PdfPoints::new(r.y),
                    &r.text,
                    if r.bold { bold } else { regular },
                    PdfPoints::new(r.size),
                )
                .map_err(|e| anyhow!("{e}"))?;
        }
    }
    doc.save_to_bytes().map_err(|e| anyhow!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test cần pdfium: bỏ qua (có in cảnh báo) nếu máy chưa có thư viện. CI đặt BOOKUP_PDFIUM_DIR.
    pub(crate) fn have_pdfium() -> bool {
        if pdfium_available() {
            true
        } else {
            eprintln!("BỎ QUA: chưa có pdfium (chạy scripts/fetch-pdfium rồi đặt {PDFIUM_DIR_ENV})");
            false
        }
    }

    #[test]
    fn thu_muc_tim_kiem_co_du_lieu_app() {
        assert!(search_dirs().last().unwrap().ends_with("pdfium"));
    }

    fn seg(text: &str, left: f32, right: f32) -> Seg {
        Seg { text: text.into(), left, right, top: 40.0, bottom: 30.0 }
    }

    #[test]
    fn lop_chu_khong_lap_chu_dau_cua_tu_ke_ben() {
        // Dữ liệu thật của sách scan Internet Archive: hộp đoạn trước chồng lên đoạn sau nên chữ đầu bị lặp.
        let mut segs = vec![
            seg("is l", 129.5, 138.4),
            seg("like", 138.3, 154.7),
            seg("A f", 224.5, 233.2),
            seg("few", 230.3, 248.1),
            seg("📌 Lưu ý: K", 108.1, 156.9),
            seg("Không cần mở port", 156.8, 534.2),
            seg("ll", 10.0, 20.0),
            seg("l", 30.0, 40.0), // hộp không chồng nhau: chữ lặp là thật, giữ nguyên
        ];
        dedupe_overlaps(&mut segs);
        let texts: Vec<&str> = segs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["is", "like", "A", "few", "📌 Lưu ý:", "Không cần mở port", "ll", "l"]);
    }

    #[test]
    fn render_trang_pdf() {
        if !have_pdfium() {
            return;
        }
        let bytes = text_to_pdf(&[vec!["Hello BookUp".into()], vec!["Trang hai".into()]]).unwrap();
        let r = PdfRenderer::open_bytes(&bytes, None).unwrap();
        assert_eq!(r.backend(), "pdfium");
        assert_eq!(r.page_count().unwrap(), 2);
        let png = r.render_png(0, 800).unwrap();
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!(img.width(), 800);
        // Trang có chữ đen trên nền trắng → có điểm ảnh tối.
        assert!(img.to_luma8().pixels().any(|p| p.0[0] < 100));
    }
}
