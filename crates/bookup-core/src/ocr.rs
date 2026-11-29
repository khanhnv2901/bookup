//! OCR: ưu tiên Tesseract (nhiều ngôn ngữ, chính xác), nếu không có thì dùng
//! Windows OCR tích hợp sẵn trong Windows 10/11 (không cần cài gì thêm).

use crate::settings::OcrSettings;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

pub enum Engine {
    Tesseract { exe: PathBuf, langs: String },
    #[cfg(windows)]
    Windows { lang: String },
}

pub struct Ocr {
    pub engine: Engine,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrStatus {
    pub tesseract_path: Option<String>,
    pub tesseract_langs: Vec<String>,
    pub windows_available: bool,
    pub windows_langs: Vec<String>,
    /// Engine sẽ được dùng với cài đặt hiện tại.
    pub active: String,
}

impl Ocr {
    pub fn from_settings(s: &OcrSettings) -> Result<Self> {
        let tess = find_tesseract(&s.tesseract_path);
        let langs = if s.tesseract_langs.trim().is_empty() { "eng".to_string() } else { s.tesseract_langs.trim().to_string() };
        match s.engine.as_str() {
            "off" => bail!("OCR đang tắt trong Cài đặt nên không đọc được trang scan/ảnh."),
            "tesseract" => {
                let exe = tess.ok_or_else(|| anyhow!(
                    "Không tìm thấy Tesseract. Cài bằng: winget install UB-Mannheim.TesseractOCR, hoặc chọn engine Windows OCR."
                ))?;
                Ok(Self { engine: Engine::Tesseract { exe, langs } })
            }
            #[cfg(windows)]
            "windows" => Ok(Self { engine: Engine::Windows { lang: s.windows_lang.clone() } }),
            _ => {
                if let Some(exe) = tess {
                    return Ok(Self { engine: Engine::Tesseract { exe, langs } });
                }
                #[cfg(windows)]
                {
                    return Ok(Self { engine: Engine::Windows { lang: s.windows_lang.clone() } });
                }
                #[allow(unreachable_code)]
                Err(anyhow!("Không có engine OCR nào. Hãy cài Tesseract."))
            }
        }
    }

    pub fn name(&self) -> String {
        match &self.engine {
            Engine::Tesseract { langs, .. } => format!("Tesseract ({langs})"),
            #[cfg(windows)]
            Engine::Windows { lang } => format!("Windows OCR ({})", if lang.is_empty() { "mặc định" } else { lang }),
        }
    }

    /// Nhận diện chữ trong ảnh PNG, trả về văn bản theo dòng.
    pub fn recognize_png(&self, png: &[u8]) -> Result<String> {
        match &self.engine {
            Engine::Tesseract { exe, langs } => tesseract(exe, langs, png),
            #[cfg(windows)]
            Engine::Windows { lang } => crate::winrt::ocr_png(png, lang),
        }
    }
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

/// Tạo Command không bật cửa sổ console (quan trọng khi chạy trong app GUI).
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
    #[cfg(not(windows))]
    let windows_langs: Vec<String> = vec![];
    let active = Ocr::from_settings(s).map(|o| o.name()).unwrap_or_else(|e| format!("Không khả dụng: {e}"));
    OcrStatus {
        tesseract_path: tess.map(|p| p.display().to_string()),
        tesseract_langs,
        windows_available: !windows_langs.is_empty(),
        windows_langs,
        active,
    }
}
