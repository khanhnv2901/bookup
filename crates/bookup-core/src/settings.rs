use serde::{Deserialize, Serialize};

/// Giọng VieNeu mặc định.
pub const DEFAULT_VOICE: &str = "Hải Đăng";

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

    /// "vieneu" (mặc định) | "windows"
    pub tts_engine: String,
    /// "managed" (BookUp tự cài và chạy sidecar) | "external" (server tương thích do người dùng chạy)
    pub vieneu_mode: String,
    /// "v3turbo" (chất lượng, 48 kHz) | "v3nano" (nhẹ, nhanh)
    pub vieneu_model: String,
    /// "fp32" | "int8" (int8 cần CPU có VNNI, nếu không có thể rè)
    pub vieneu_precision: String,
    /// Chỉ dùng khi `vieneu_mode = "external"`, vd "http://127.0.0.1:8000".
    pub vieneu_url: String,
    /// Khóa API cho server external (tùy chọn).
    pub vieneu_api_key: String,
    /// Giọng đọc bản dịch.
    pub tts_voice: String,
    /// Giọng đọc bản gốc (VieNeu song ngữ Việt–Anh nên mặc định cũng là giọng VieNeu).
    pub tts_voice_original: String,
    /// Tốc độ, % (-50..100). VieNeu bỏ qua tham số tốc độ → UI áp dụng bằng playbackRate.
    pub tts_rate: i32,

    pub ocr: OcrSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrSettings {
    /// "auto" | "tesseract" | "ocrs" | "system" (Windows OCR / macOS Vision; "windows" là tên cũ) | "off"
    pub engine: String,
    /// Đường dẫn tesseract.exe; để trống = tự tìm.
    pub tesseract_path: String,
    /// Mã ngôn ngữ Tesseract, vd "eng", "eng+fra", "chi_sim", "jpn".
    pub tesseract_langs: String,
    /// Thẻ ngôn ngữ Windows OCR, vd "en-US"; trống = theo ngôn ngữ hệ thống.
    pub windows_lang: String,
    /// Thư mục mô hình `ocrs` (.rten); trống = `<dữ liệu app>/components/ocr-latin`.
    pub ocrs_model_dir: String,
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
            ocrs_model_dir: String::new(),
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
            tts_engine: "vieneu".into(),
            vieneu_mode: "managed".into(),
            vieneu_model: "v3turbo".into(),
            vieneu_precision: "fp32".into(),
            vieneu_url: "http://127.0.0.1:8000".into(),
            vieneu_api_key: String::new(),
            tts_voice: DEFAULT_VOICE.into(),
            tts_voice_original: DEFAULT_VOICE.into(),
            tts_rate: 0,
            ocr: OcrSettings::default(),
        }
    }
}

impl Settings {
    /// Đưa settings cũ (Edge TTS) về dạng hiện tại: `"edge"` → `"vieneu"`, id giọng Edge
    /// (vd `vi-VN-HoaiMyNeural`) → giọng VieNeu mặc định. Gọi sau khi đọc từ đĩa.
    pub fn normalize(&mut self) {
        if self.tts_engine != "windows" {
            self.tts_engine = "vieneu".into();
        }
        for v in [&mut self.tts_voice, &mut self.tts_voice_original] {
            if v.is_empty() || is_edge_voice_id(v) {
                *v = DEFAULT_VOICE.into();
            }
        }
        if self.vieneu_mode != "external" {
            self.vieneu_mode = "managed".into();
        }
        if self.vieneu_model != "v3nano" {
            self.vieneu_model = "v3turbo".into();
        }
        if self.vieneu_precision != "int8" {
            self.vieneu_precision = "fp32".into();
        }
    }
}

/// Id giọng Edge có dạng `xx-XX-NameNeural`.
fn is_edge_voice_id(v: &str) -> bool {
    v.ends_with("Neural") && v.matches('-').count() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_cu_co_edge_duoc_doc_thanh_vieneu() {
        let old = r#"{"tts_engine":"edge","tts_voice":"vi-VN-HoaiMyNeural","tts_voice_original":"en-US-AriaNeural","tts_rate":10,"translator":"claude"}"#;
        let mut s: Settings = serde_json::from_str(old).unwrap();
        s.normalize();
        assert_eq!(s.tts_engine, "vieneu");
        assert_eq!(s.tts_voice, DEFAULT_VOICE);
        assert_eq!(s.tts_voice_original, DEFAULT_VOICE);
        assert_eq!(s.tts_rate, 10);
        assert_eq!(s.translator, "claude");
        assert_eq!(s.vieneu_mode, "managed");
    }

    #[test]
    fn giong_windows_va_vieneu_duoc_giu() {
        let mut s: Settings = serde_json::from_str(r#"{"tts_engine":"windows","tts_voice":"Microsoft An"}"#).unwrap();
        s.normalize();
        assert_eq!(s.tts_engine, "windows");
        assert_eq!(s.tts_voice, "Microsoft An");
    }
}
