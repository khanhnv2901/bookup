use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Ngôn ngữ đích (hiện tại "vi").
    pub target_lang: String,
    /// "google" | "claude" | "openai"
    pub translator: String,
    pub claude_api_key: String,
    pub claude_model: String,
    /// Endpoint kiểu OpenAI (OpenAI, OpenRouter, Ollama, LM Studio...).
    pub openai_base_url: String,
    pub openai_api_key: String,
    pub openai_model: String,

    /// "edge" | "windows"
    pub tts_engine: String,
    /// Giọng đọc bản dịch.
    pub tts_voice: String,
    /// Giọng đọc bản gốc.
    pub tts_voice_original: String,
    /// Tốc độ, % so với bình thường (-50..100).
    pub tts_rate: i32,

    pub ocr: OcrSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrSettings {
    /// "auto" | "tesseract" | "windows" | "off"
    pub engine: String,
    /// Đường dẫn tesseract.exe; để trống = tự tìm.
    pub tesseract_path: String,
    /// Mã ngôn ngữ Tesseract, vd "eng", "eng+fra", "chi_sim", "jpn".
    pub tesseract_langs: String,
    /// Thẻ ngôn ngữ Windows OCR, vd "en-US"; trống = theo ngôn ngữ hệ thống.
    pub windows_lang: String,
    /// Trang PDF có ít hơn số ký tự này sẽ được coi là trang scan và OCR.
    pub min_chars_per_page: usize,
}

impl Default for OcrSettings {
    fn default() -> Self {
        Self {
            engine: "auto".into(),
            tesseract_path: String::new(),
            tesseract_langs: "eng".into(),
            windows_lang: String::new(),
            min_chars_per_page: 30,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            target_lang: "vi".into(),
            translator: "google".into(),
            claude_api_key: String::new(),
            claude_model: "claude-opus-5-5".into(),
            openai_base_url: "https://api.openai.com/v1".into(),
            openai_api_key: String::new(),
            openai_model: String::new(),
            tts_engine: "edge".into(),
            tts_voice: "vi-VN-HoaiMyNeural".into(),
            tts_voice_original: "en-US-AriaNeural".into(),
            tts_rate: 0,
            ocr: OcrSettings::default(),
        }
    }
}
