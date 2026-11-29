//! OCR (docs/DISTRIBUTION.md §4.5). Thứ tự engine khi `auto`:
//! 1. Tesseract do người dùng cài (nhiều ngôn ngữ, chính xác)
//! 2. `ocrs` — thuần Rust, mô hình `.rten` từ gói tải thêm "Nhận diện chữ" (`ocr-latin`), mọi OS, chữ Latin
//! 3. OCR của hệ điều hành: Windows.Media.Ocr, macOS Vision (không cần tải)

use crate::settings::OcrSettings;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Id thành phần tải thêm chứa mô hình `ocrs` (docs/DISTRIBUTION.md §4.1).
pub const OCRS_COMPONENT_ID: &str = "ocr-latin";
/// Tên file mô hình (không đuôi). Chấp nhận `.rten` (định dạng riêng của rten, nhỏ/nhanh hơn) hoặc `.onnx`
/// (định dạng ocrs hiện phát hành: ~2,5 MB + ~9,7 MB).
pub const OCRS_DETECTION_MODEL: &str = "text-detection";
pub const OCRS_RECOGNITION_MODEL: &str = "text-recognition";
const MODEL_EXTS: [&str; 2] = ["onnx", "rten"];

pub enum Engine {
    Tesseract {
        exe: PathBuf,
        langs: String,
    },
    /// `ocrs` thuần Rust, mô hình đọc từ `model_dir`.
    Ocrs {
        engine: Arc<ocrs::OcrEngine>,
        model_dir: PathBuf,
    },
    /// OCR của hệ điều hành: Windows.Media.Ocr hoặc macOS Vision.
    #[cfg(any(windows, target_os = "macos"))]
    System {
        lang: String,
    },
}

pub struct Ocr {
    pub engine: Engine,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrStatus {
    pub tesseract_path: Option<String>,
    pub tesseract_langs: Vec<String>,
    /// OCR hệ điều hành dùng được (Windows OCR / macOS Vision).
    pub windows_available: bool,
    pub windows_langs: Vec<String>,
    /// Đã có mô hình `ocrs` (gói "Nhận diện chữ" / `ocr-latin`).
    pub ocrs_available: bool,
    /// Thư mục mô hình `ocrs` đang dùng (kể cả khi chưa có mô hình).
    pub ocrs_model_dir: String,
    /// Engine sẽ được dùng với cài đặt hiện tại.
    pub active: String,
    /// Id thành phần cần tải khi không có engine nào dùng được (vd `ocr-latin`).
    pub needs_component: Option<String>,
}

/// Thư mục mô hình `ocrs`: theo cài đặt, mặc định `<dữ liệu app>/components/ocr-latin`.
pub fn ocrs_model_dir(s: &OcrSettings) -> PathBuf {
    if s.ocrs_model_dir.trim().is_empty() {
        crate::library::Library::configured_root().join("components").join(OCRS_COMPONENT_ID)
    } else {
        PathBuf::from(s.ocrs_model_dir.trim())
    }
}

fn find_model(dir: &Path, stem: &str) -> Option<PathBuf> {
    MODEL_EXTS.iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.is_file())
}

fn ocrs_model_files(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    Some((find_model(dir, OCRS_DETECTION_MODEL)?, find_model(dir, OCRS_RECOGNITION_MODEL)?))
}

/// Đã có đủ hai file mô hình `ocrs` chưa.
pub fn ocrs_models_present(dir: &Path) -> bool {
    ocrs_model_files(dir).is_some()
}

const MISSING_MODEL_MSG: &str =
    "Chưa có mô hình nhận diện chữ. Hãy tải gói \"Nhận diện chữ\" (ocr-latin) trong Cài đặt > Thành phần, hoặc cài Tesseract.";

type CachedEngine = Option<(PathBuf, Arc<ocrs::OcrEngine>)>;
static OCRS_CACHE: Mutex<CachedEngine> = Mutex::new(None);

/// Nạp mô hình `ocrs` (cache theo thư mục vì nạp mất vài trăm ms).
fn load_ocrs(dir: &Path) -> Result<Arc<ocrs::OcrEngine>> {
    let mut cache = OCRS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, e)) = cache.as_ref() {
        if d == dir {
            return Ok(e.clone());
        }
    }
    let Some((det, rec)) = ocrs_model_files(dir) else {
        bail!("{MISSING_MODEL_MSG} (không thấy mô hình trong {})", dir.display());
    };
    let detection_model = rten::Model::load_file(&det).with_context(|| format!("không nạp được {}", det.display()))?;
    let recognition_model = rten::Model::load_file(&rec).with_context(|| format!("không nạp được {}", rec.display()))?;
    let engine = ocrs::OcrEngine::new(ocrs::OcrEngineParams {
        detection_model: Some(detection_model),
        recognition_model: Some(recognition_model),
        ..Default::default()
    })
    .map_err(|e| anyhow!("không khởi tạo được ocrs: {e}"))?;
    let engine = Arc::new(engine);
    *cache = Some((dir.to_path_buf(), engine.clone()));
    Ok(engine)
}

impl Ocr {
    pub fn from_settings(s: &OcrSettings) -> Result<Self> {
        let tess = find_tesseract(&s.tesseract_path);
        let langs = if s.tesseract_langs.trim().is_empty() { "eng".to_string() } else { s.tesseract_langs.trim().to_string() };
        let model_dir = ocrs_model_dir(s);
        let ocrs = |dir: &Path| -> Result<Self> {
            Ok(Self { engine: Engine::Ocrs { engine: load_ocrs(dir)?, model_dir: dir.to_path_buf() } })
        };
        match s.engine.as_str() {
            "off" => bail!("OCR đang tắt trong Cài đặt nên không đọc được trang scan/ảnh."),
            "tesseract" => {
                let exe = tess.ok_or_else(|| {
                    anyhow!("Không tìm thấy Tesseract. Hãy cài Tesseract, hoặc chọn engine khác trong Cài đặt.")
                })?;
                Ok(Self { engine: Engine::Tesseract { exe, langs } })
            }
            "ocrs" => ocrs(&model_dir),
            // "windows" giữ lại để tương thích cài đặt cũ.
            "system" | "windows" => system_engine(s),
            // auto: Tesseract → ocrs (nếu đã có mô hình) → OCR hệ điều hành.
            _ => {
                if let Some(exe) = tess {
                    return Ok(Self { engine: Engine::Tesseract { exe, langs } });
                }
                let mut ocrs_err = None;
                if ocrs_models_present(&model_dir) {
                    match ocrs(&model_dir) {
                        Ok(o) => return Ok(o),
                        Err(e) => ocrs_err = Some(e),
                    }
                }
                system_engine(s).map_err(|e| ocrs_err.unwrap_or(e))
            }
        }
    }

    pub fn name(&self) -> String {
        match &self.engine {
            Engine::Tesseract { langs, .. } => format!("Tesseract ({langs})"),
            Engine::Ocrs { .. } => "ocrs (chữ Latin)".to_string(),
            #[cfg(windows)]
            Engine::System { lang } => format!("Windows OCR ({})", if lang.is_empty() { "mặc định" } else { lang }),
            #[cfg(target_os = "macos")]
            Engine::System { lang } => format!("macOS Vision ({})", if lang.is_empty() { "tự nhận" } else { lang }),
        }
    }

    /// Nhận diện chữ trong ảnh PNG, trả về văn bản theo dòng.
    pub fn recognize_png(&self, png: &[u8]) -> Result<String> {
        match &self.engine {
            Engine::Tesseract { exe, langs } => tesseract(exe, langs, png),
            Engine::Ocrs { engine, .. } => ocrs_recognize(engine, png),
            #[cfg(windows)]
            Engine::System { lang } => crate::winrt::ocr_png(png, lang),
            #[cfg(target_os = "macos")]
            Engine::System { lang } => crate::macos::ocr_png(png, lang),
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn system_engine(s: &OcrSettings) -> Result<Ocr> {
    Ok(Ocr { engine: Engine::System { lang: s.windows_lang.clone() } })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_engine(_s: &OcrSettings) -> Result<Ocr> {
    Err(anyhow!("{MISSING_MODEL_MSG}"))
}

fn ocrs_recognize(engine: &ocrs::OcrEngine, png: &[u8]) -> Result<String> {
    let img = image::load_from_memory(png)?.into_rgb8();
    let source = ocrs::ImageSource::from_bytes(img.as_raw(), img.dimensions()).map_err(|e| anyhow!("ocrs: {e}"))?;
    let input = engine.prepare_input(source).map_err(|e| anyhow!("ocrs: {e}"))?;
    let words = engine.detect_words(&input).map_err(|e| anyhow!("ocrs: {e}"))?;
    let lines = engine.find_text_lines(&input, &words);
    let texts = engine.recognize_text(&input, &lines).map_err(|e| anyhow!("ocrs: {e}"))?;
    let mut out = String::new();
    for line in texts.into_iter().flatten() {
        let t = line.to_string();
        // Lọc vùng bị nhận nhầm (1 ký tự).
        if t.trim().chars().count() > 1 {
            out.push_str(t.trim());
            out.push('\n');
        }
    }
    Ok(out)
}

fn tesseract(exe: &PathBuf, langs: &str, png: &[u8]) -> Result<String> {
    let mut tmp = tempfile::Builder::new().suffix(".png").tempfile()?;
    std::io::Write::write_all(&mut tmp, png)?;
    let out = hidden_command(exe)
        .arg(tmp.path())
        .arg("stdout")
        .args(["-l", langs, "--psm", "3"])
        .output()
        .with_context(|| format!("không chạy được {}", exe.display()))?;
    if !out.status.success() {
        bail!("Tesseract lỗi: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Tạo Command không bật cửa sổ console (quan trọng khi chạy trong app GUI; chỉ có tác dụng trên Windows).
pub(crate) fn hidden_command(exe: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn find_tesseract(configured: &str) -> Option<PathBuf> {
    if !configured.trim().is_empty() {
        let p = PathBuf::from(configured.trim());
        return p.exists().then_some(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join(if cfg!(windows) { "tesseract.exe" } else { "tesseract" }));
        }
    }
    #[cfg(windows)]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\Tesseract-OCR\tesseract.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Tesseract-OCR\tesseract.exe"));
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join(r"Programs\Tesseract-OCR\tesseract.exe"));
            candidates.push(local.join(r"Tesseract-OCR\tesseract.exe"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        // App GUI trên macOS không thừa hưởng PATH của shell → thử các chỗ Homebrew thường cài.
        candidates.push(PathBuf::from("/opt/homebrew/bin/tesseract"));
        candidates.push(PathBuf::from("/usr/local/bin/tesseract"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn tesseract_languages(exe: &PathBuf) -> Vec<String> {
    let Ok(out) = hidden_command(exe).arg("--list-langs").output() else { return vec![] };
    // Một số bản in danh sách ra stderr.
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    text.lines()
        .skip_while(|l| !l.to_ascii_lowercase().contains("list of available"))
        .skip(1)
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && l != "osd")
        .collect()
}

pub fn status(s: &OcrSettings) -> OcrStatus {
    let tess = find_tesseract(&s.tesseract_path);
    let tesseract_langs = tess.as_ref().map(tesseract_languages).unwrap_or_default();
    #[cfg(windows)]
    let windows_langs = crate::winrt::ocr_languages().unwrap_or_default();
    #[cfg(target_os = "macos")]
    let windows_langs = crate::macos::ocr_languages();
    #[cfg(not(any(windows, target_os = "macos")))]
    let windows_langs: Vec<String> = vec![];
    let model_dir = ocrs_model_dir(s);
    let ocrs_available = ocrs_models_present(&model_dir);
    let engine = Ocr::from_settings(s);
    let needs_component = match &engine {
        Err(_) if !ocrs_available && s.engine != "off" && s.engine != "tesseract" => Some(OCRS_COMPONENT_ID.to_string()),
        _ => None,
    };
    let active = engine.map(|o| o.name()).unwrap_or_else(|e| format!("Không khả dụng: {e}"));
    OcrStatus {
        tesseract_path: tess.map(|p| p.display().to_string()),
        tesseract_langs,
        windows_available: !windows_langs.is_empty(),
        windows_langs,
        ocrs_available,
        ocrs_model_dir: model_dir.display().to_string(),
        active,
        needs_component,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thieu_mo_hinh_bao_ro_rang() {
        let dir = tempfile::tempdir().unwrap();
        let s = OcrSettings { engine: "ocrs".into(), ocrs_model_dir: dir.path().display().to_string(), ..Default::default() };
        let err = Ocr::from_settings(&s).err().unwrap().to_string();
        assert!(err.contains("Nhận diện chữ"), "{err}");
        let st = status(&s);
        assert!(!st.ocrs_available);
        assert_eq!(st.needs_component.as_deref(), Some("ocr-latin"));
    }

    #[test]
    fn auto_khong_co_gi_thi_bao_can_tai_goi() {
        let dir = tempfile::tempdir().unwrap();
        let s = OcrSettings {
            engine: "auto".into(),
            tesseract_path: "khong-ton-tai-tesseract".into(),
            ocrs_model_dir: dir.path().display().to_string(),
            ..Default::default()
        };
        // Tesseract được cấu hình sai đường dẫn nên bị bỏ qua; chưa có mô hình ocrs.
        let r = Ocr::from_settings(&s);
        // Windows/macOS: rơi về OCR hệ điều hành.
        #[cfg(any(windows, target_os = "macos"))]
        assert!(matches!(r.unwrap().engine, Engine::System { .. }));
        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(r.err().unwrap().to_string().contains("Nhận diện chữ"));
    }
}
