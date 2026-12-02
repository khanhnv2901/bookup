use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Giọng VieNeu mặc định (id có tiền tố engine).
pub const DEFAULT_VOICE: &str = "vieneu:Hải Đăng";
/// Giọng Kokoro mặc định cho tiếng Anh.
pub const DEFAULT_VOICE_EN: &str = "kokoro:af_heart";

/// Model Gemini mặc định: Flash ổn định hiện hành (theo aistudio.google.com/docs/models, 2026-11-30).
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Quy tắc ngôn ngữ đích mặc định: sách tiếng Việt → dịch sang ngôn ngữ này (mặc định "en").
    pub target_for_vi: String,
    /// Sách ngôn ngữ khác (hoặc chưa nhận diện được) → dịch sang ngôn ngữ này (mặc định "vi").
    pub target_for_other: String,
    /// Trường cũ (một ngôn ngữ đích cố định cho mọi sách): chỉ đọc để di trú, không ghi lại.
    #[serde(skip_serializing)]
    pub target_lang: Option<String>,
    /// "google" | "claude" | "gemini" | "openai" | "claude-cli" | "gemini-cli"
    pub translator: String,
    /// Các trường `*_api_key`: khóa thật nằm trong kho mật khẩu của hệ điều hành (secrets.rs). Trường chỉ có giá trị
    /// khi kho không khả dụng (dự phòng) hoặc ở file bản cũ chờ di trú. Không bao giờ gửi lên UI.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub claude_api_key: String,
    pub claude_model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gemini_api_key: String,
    /// Model Gemini (mặc định: Flash ổn định hiện hành).
    pub gemini_model: String,
    /// Người dùng đã BẬT cho phép dịch qua CLI AI cài sẵn trên máy ("claude", "gemini"). Mặc định tắt.
    pub cli_consent: BTreeMap<String, bool>,
    /// Endpoint kiểu OpenAI (OpenAI, OpenRouter, Ollama, LM Studio...).
    pub openai_base_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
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
    /// Giọng đọc theo ngôn ngữ (ISO 639-1 → id giọng): `vieneu:<tên>` | `kokoro:<tên>` | tên giọng hệ thống.
    pub tts_voices: BTreeMap<String, String>,
    /// Tốc độ, % (-50..100). Nghe trực tiếp: UI dùng playbackRate; xuất sách nói: Kokoro dùng `speed`, VieNeu bỏ qua.
    pub tts_rate: i32,
    /// Trường cũ (trước khi có `tts_voices`): chỉ đọc để di trú, không ghi lại.
    #[serde(skip_serializing)]
    pub tts_voice: Option<String>,
    #[serde(skip_serializing)]
    pub tts_voice_original: Option<String>,

    pub ocr: OcrSettings,

    /// Gửi tới Kindle qua email. Mật khẩu SMTP KHÔNG nằm ở đây (chỉ trong kho mật khẩu hệ điều hành).
    pub kindle: KindleSettings,
}

/// Cấu hình "Send to Kindle" qua email (SMTP của người dùng).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct KindleSettings {
    /// Địa chỉ Send to Kindle, vd `ten_abc@kindle.com`.
    pub kindle_email: String,
    /// Email gửi đi (phải nằm trong danh sách được phép của Amazon).
    pub from_email: String,
    pub smtp_host: String,
    pub smtp_port: u16,
    /// "starttls" (cổng 587) | "tls" (SSL/TLS, cổng 465)
    pub smtp_security: String,
    /// Tên đăng nhập SMTP; trống = dùng `from_email`.
    pub smtp_user: String,
}

impl Default for KindleSettings {
    fn default() -> Self {
        Self {
            kindle_email: String::new(),
            from_email: String::new(),
            smtp_host: String::new(),
            smtp_port: 587,
            smtp_security: "starttls".into(),
            smtp_user: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrSettings {
    /// "auto" | "tesseract" | "ocrs" | "system" (Windows OCR / macOS Vision; "windows" là tên cũ) | "off"
    pub engine: String,
    /// Đường dẫn tesseract.exe; để trống = tự tìm.
    pub tesseract_path: String,
    /// "auto" (tự chọn theo tên sách / trang đầu, trong các gói đã tải) hoặc mã Tesseract, vd "eng", "eng+fra", "chi_sim".
    pub tesseract_langs: String,
    /// Thẻ ngôn ngữ Windows OCR, vd "en-US"; trống = theo ngôn ngữ hệ thống.
    pub windows_lang: String,
    /// Thư mục mô hình `ocrs` (.rten); trống = `<dữ liệu app>/components/ocr-latin`.
    pub ocrs_model_dir: String,
    /// Trang PDF có ít hơn số ký tự này sẽ được coi là trang scan và OCR.
    pub min_chars_per_page: usize,
    /// Mã ngôn ngữ đoán từ tên sách; app đặt lúc nhập, không lưu vào file cài đặt.
    #[serde(skip)]
    pub lang_hint: Option<String>,
    /// Người dùng đã chọn "Bỏ qua" gợi ý tải gói ngôn ngữ cho lần nhập này.
    #[serde(skip)]
    pub skip_pack_prompt: bool,
}

impl Default for OcrSettings {
    fn default() -> Self {
        Self {
            engine: "auto".into(),
            tesseract_path: String::new(),
            tesseract_langs: "auto".into(),
            windows_lang: String::new(),
            ocrs_model_dir: String::new(),
            min_chars_per_page: 30,
            lang_hint: None,
            skip_pack_prompt: false,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            target_for_vi: "en".into(),
            target_for_other: "vi".into(),
            target_lang: None,
            translator: "google".into(),
            claude_api_key: String::new(),
            claude_model: "claude-opus-5-5".into(),
            gemini_api_key: String::new(),
            gemini_model: DEFAULT_GEMINI_MODEL.into(),
            cli_consent: BTreeMap::new(),
            openai_base_url: "https://api.openai.com/v1".into(),
            openai_api_key: String::new(),
            openai_model: String::new(),
            tts_engine: "vieneu".into(),
            vieneu_mode: "managed".into(),
            vieneu_model: "v3turbo".into(),
            vieneu_precision: "fp32".into(),
            vieneu_url: "http://127.0.0.1:8000".into(),
            vieneu_api_key: String::new(),
            tts_voices: default_voices(),
            tts_rate: 0,
            tts_voice: None,
            tts_voice_original: None,
            ocr: OcrSettings::default(),
            kindle: KindleSettings::default(),
        }
    }
}

fn default_voices() -> BTreeMap<String, String> {
    BTreeMap::from([("vi".to_string(), DEFAULT_VOICE.to_string()), ("en".to_string(), DEFAULT_VOICE_EN.to_string())])
}

/// Giọng này thuộc engine nào của sidecar?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceKind {
    Vieneu,
    Kokoro,
    /// Không có tiền tố: tên giọng hệ thống (hoặc giọng VieNeu kiểu cũ — lõi tra danh sách giọng hệ thống để biết).
    Plain,
}

/// Tách id giọng: `("kokoro", "af_heart")`. Không tiền tố → `Plain`.
pub fn split_voice(id: &str) -> (VoiceKind, &str) {
    if let Some(n) = id.strip_prefix("vieneu:") {
        (VoiceKind::Vieneu, n)
    } else if let Some(n) = id.strip_prefix("kokoro:") {
        (VoiceKind::Kokoro, n)
    } else {
        (VoiceKind::Plain, id)
    }
}

impl Settings {
    /// Đã cho phép dùng CLI này chưa (mặc định chưa).
    pub fn cli_allowed(&self, id: &str) -> bool {
        self.cli_consent.get(id).copied().unwrap_or(false)
    }

    /// Trường khóa trong file (chỉ là dự phòng; xem `secrets`).
    pub fn key_field(&mut self, id: crate::secrets::KeyId) -> &mut String {
        use crate::secrets::KeyId;
        match id {
            KeyId::Claude => &mut self.claude_api_key,
            KeyId::OpenAi => &mut self.openai_api_key,
            KeyId::Gemini => &mut self.gemini_api_key,
            KeyId::Vieneu => &mut self.vieneu_api_key,
        }
    }

    /// Bản gửi lên UI: bỏ hết khóa.
    pub fn redacted(&self) -> Settings {
        let mut s = self.clone();
        for id in crate::secrets::KeyId::ALL {
            s.key_field(id).clear();
        }
        s
    }

    /// Ngôn ngữ đích cho một cuốn: lựa chọn riêng của cuốn đó (nếu có) > quy tắc mặc định theo ngôn ngữ sách.
    /// Không bao giờ trùng ngôn ngữ sách (trùng thì lùi về "vi", hoặc "en" nếu sách là tiếng Việt).
    pub fn target_for(&self, book_lang: Option<&str>, book_pref: Option<&str>) -> String {
        let book = book_lang.map(crate::text::lang_base);
        let valid = |l: &str| !l.trim().is_empty();
        let chosen = match book_pref.filter(|l| valid(l)) {
            Some(l) => crate::text::lang_base(l),
            None if book.as_deref() == Some("vi") => crate::text::lang_base(&self.target_for_vi),
            None => crate::text::lang_base(&self.target_for_other),
        };
        if book.as_deref() == Some(chosen.as_str()) || !valid(&chosen) {
            return if book.as_deref() == Some("vi") { "en".into() } else { "vi".into() };
        }
        chosen
    }

    /// Giọng cho một ngôn ngữ (mã ISO 639-1 hoặc thẻ như "en-US"). `None` nếu chưa đặt.
    pub fn voice_for(&self, lang: &str) -> Option<&str> {
        self.tts_voices.get(&crate::text::lang_base(lang)).map(|s| s.as_str()).filter(|v| !v.is_empty())
    }

    /// Đưa settings cũ về dạng hiện tại: Edge → VieNeu; `tts_voice`/`tts_voice_original` → `tts_voices`;
    /// id VieNeu không tiền tố → `vieneu:<tên>`. Gọi sau khi đọc từ đĩa.
    pub fn normalize(&mut self) {
        // Di trú `target_lang` cố định: chỉ ngôn ngữ khác "vi" mới đáng giữ (nó thay quy tắc cho sách không phải tiếng Việt).
        if let Some(l) = self.target_lang.take() {
            if !l.trim().is_empty() && l != "vi" {
                self.target_for_other = l;
            }
        }
        if self.target_for_vi.trim().is_empty() {
            self.target_for_vi = "en".into();
        }
        if self.target_for_other.trim().is_empty() {
            self.target_for_other = "vi".into();
        }
        if self.tts_engine != "windows" {
            self.tts_engine = "vieneu".into();
        }
        // Di trú trường cũ (một lần: sau khi lưu lại chúng biến mất).
        if let Some(v) = self.tts_voice.take() {
            if !v.is_empty() && !is_edge_voice_id(&v) {
                let id = legacy_voice_id(&v);
                self.tts_voices.insert("vi".into(), id);
            }
        }
        if let Some(v) = self.tts_voice_original.take() {
            // Giọng bản gốc cũ là giọng VieNeu (đọc được tiếng Anh) hoặc giọng hệ thống: chỉ giữ giọng hệ thống tiếng Anh.
            if !v.is_empty()
                && !is_edge_voice_id(&v)
                && split_voice(&v).0 == VoiceKind::Plain
                && crate::tts::system_lang_of(&v).is_some_and(|l| crate::text::lang_base(&l) == "en")
            {
                self.tts_voices.insert("en".into(), v);
            }
        }
        for (lang, v) in self.tts_voices.iter_mut() {
            if v.is_empty() || is_edge_voice_id(v) {
                *v = if lang == "en" { DEFAULT_VOICE_EN } else { DEFAULT_VOICE }.into();
            }
        }
        for (lang, def) in default_voices() {
            self.tts_voices.entry(lang).or_insert(def);
        }
        if self.gemini_model.trim().is_empty() {
            self.gemini_model = DEFAULT_GEMINI_MODEL.into();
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

/// Id giọng kiểu cũ → id có tiền tố: tên giọng hệ thống giữ nguyên, còn lại là giọng VieNeu.
fn legacy_voice_id(v: &str) -> String {
    if split_voice(v).0 != VoiceKind::Plain || crate::tts::system_lang_of(v).is_some() {
        v.to_string()
    } else {
        format!("vieneu:{v}")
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
        assert_eq!(s.voice_for("vi"), Some(DEFAULT_VOICE));
        assert_eq!(s.voice_for("en"), Some(DEFAULT_VOICE_EN));
        assert_eq!(s.tts_rate, 10);
        assert_eq!(s.translator, "claude");
        assert_eq!(s.vieneu_mode, "managed");
    }

    #[test]
    fn di_tru_tts_voice_cu_sang_tts_voices() {
        let mut s: Settings = serde_json::from_str(r#"{"tts_voice":"Ngọc Lan","tts_voice_original":"Hải Đăng"}"#).unwrap();
        s.normalize();
        assert_eq!(s.voice_for("vi"), Some("vieneu:Ngọc Lan"));
        assert_eq!(s.voice_for("en"), Some(DEFAULT_VOICE_EN)); // giọng VieNeu không phải giọng tiếng Anh → bỏ
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("tts_voice\""), "{json}");
        assert!(json.contains("tts_voices"));
        // Đọc lại bản đã di trú vẫn giữ nguyên.
        let mut s2: Settings = serde_json::from_str(&json).unwrap();
        s2.normalize();
        assert_eq!(s2.voice_for("vi"), Some("vieneu:Ngọc Lan"));
    }

    #[test]
    fn quy_tac_chon_dich() {
        let s = Settings::default();
        assert_eq!(s.target_for(Some("vi"), None), "en");
        assert_eq!(s.target_for(Some("en"), None), "vi");
        assert_eq!(s.target_for(Some("fr"), None), "vi");
        assert_eq!(s.target_for(None, None), "vi");
        // Lựa chọn riêng của sách thắng quy tắc.
        assert_eq!(s.target_for(Some("vi"), Some("fr")), "fr");
        assert_eq!(s.target_for(Some("en"), Some("ja")), "ja");
        // Không bao giờ dịch sang chính ngôn ngữ sách.
        assert_eq!(s.target_for(Some("en"), Some("en")), "vi");
        assert_eq!(s.target_for(Some("vi"), Some("vi")), "en");
        let s2 = Settings { target_for_other: "en".into(), ..Settings::default() };
        assert_eq!(s2.target_for(Some("en"), None), "vi");
        assert_eq!(s2.target_for(Some("de"), None), "en");
    }

    #[test]
    fn di_tru_target_lang_cu() {
        let mut s: Settings = serde_json::from_str(r#"{"target_lang":"vi"}"#).unwrap();
        s.normalize();
        assert_eq!((s.target_for_vi.as_str(), s.target_for_other.as_str()), ("en", "vi"));
        let mut s: Settings = serde_json::from_str(r#"{"target_lang":"fr"}"#).unwrap();
        s.normalize();
        assert_eq!(s.target_for_other, "fr");
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("target_lang"), "{json}");
        let mut s2: Settings = serde_json::from_str(&json).unwrap();
        s2.normalize();
        assert_eq!(s2.target_for_other, "fr");
        // File settings không có trường nào → mặc định mới.
        let s3: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s3.target_for_vi, "en");
    }

    #[test]
    fn mac_dinh_va_tach_id_giong() {
        let mut s = Settings::default();
        s.normalize();
        assert_eq!(s.voice_for("en-US"), Some("kokoro:af_heart"));
        assert_eq!(s.voice_for("fr"), None);
        assert_eq!(split_voice("kokoro:bm_george"), (VoiceKind::Kokoro, "bm_george"));
        assert_eq!(split_voice("vieneu:Hải Đăng"), (VoiceKind::Vieneu, "Hải Đăng"));
        assert_eq!(split_voice("Microsoft An"), (VoiceKind::Plain, "Microsoft An"));
    }

    #[test]
    fn engine_windows_duoc_giu() {
        let mut s: Settings = serde_json::from_str(r#"{"tts_engine":"windows","tts_voices":{"vi":"Microsoft An"}}"#).unwrap();
        s.normalize();
        assert_eq!(s.tts_engine, "windows");
        assert_eq!(s.voice_for("vi"), Some("Microsoft An"));
        assert_eq!(s.voice_for("en"), Some(DEFAULT_VOICE_EN));
    }
}
