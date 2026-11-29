//! Sách nói (docs/TTS-VieNeu.md).
//! - VieNeu-TTS: mô hình TTS tiếng Việt chạy offline qua sidecar Python ([`vieneu`]), xuất WAV 24 kHz.
//! - Windows: giọng hệ thống (offline), dự phòng khi VieNeu lỗi, xuất WAV.

pub mod audio;
pub mod vieneu;
pub mod vieneu_uv;

use crate::settings::Settings;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
pub use vieneu::{VieneuService, VieneuStatus, VoiceInfo};

/// Số ký tự tối đa mỗi lần gửi tới VieNeu (câu ngắn cho chất lượng ổn định hơn).
const CHUNK_CHARS: usize = 400;
/// Khoảng lặng giữa các đoạn khi ghép cả chương.
const PARAGRAPH_GAP_MS: u32 = 350;

#[derive(Debug, Clone)]
pub struct Audio {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

impl Audio {
    pub fn extension(&self) -> &'static str {
        if self.mime == "audio/wav" { "wav" } else { "mp3" }
    }
}

/// Giọng đọc có sẵn trong hệ điều hành (chỉ Windows; nơi khác trả rỗng).
#[derive(Debug, Clone, Serialize)]
pub struct SystemVoice {
    pub name: String,
    pub lang: String,
}

pub fn system_voices() -> Vec<SystemVoice> {
    #[cfg(windows)]
    {
        crate::winrt::system_voices()
            .unwrap_or_default()
            .into_iter()
            .map(|v| SystemVoice { name: v.name, lang: v.lang })
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Giọng cần đọc: rỗng → mặc định theo cài đặt (bản dịch).
fn effective_voice<'a>(settings: &'a Settings, voice: &'a str) -> &'a str {
    if voice.is_empty() { settings.tts_voice.as_str() } else { voice }
}

/// Nếu `voice` là tên một giọng Windows thì trả mã ngôn ngữ của nó.
fn windows_lang_of(voice: &str) -> Option<String> {
    system_voices().into_iter().find(|v| v.name == voice).map(|v| v.lang)
}

/// Engine thực sự sẽ dùng: giọng được chọn là giọng Windows → Windows; engine = "windows" → Windows;
/// còn lại VieNeu. Trả `Some(lang)` khi dùng Windows.
fn windows_choice(settings: &Settings, voice: &str) -> Option<String> {
    if let Some(l) = windows_lang_of(voice) {
        return Some(l);
    }
    (settings.tts_engine == "windows").then(|| {
        // `voice` có thể là mã ngôn ngữ ("vi-VN") hoặc tên không khớp → mặc định tiếng Việt.
        if voice.len() == 5 && voice.as_bytes()[2] == b'-' { voice.to_string() } else { "vi-VN".to_string() }
    })
}

#[cfg(windows)]
async fn speak_windows(text: &str, lang: String, rate: i32) -> Result<Audio> {
    let t = text.to_string();
    let bytes = tokio::task::spawn_blocking(move || crate::winrt::speak_wav(&t, &lang, rate)).await??;
    Ok(Audio { bytes, mime: "audio/wav" })
}
#[cfg(not(windows))]
async fn speak_windows(_text: &str, _lang: String, _rate: i32) -> Result<Audio> {
    Err(anyhow!("giọng Windows chỉ có trên Windows"))
}

/// Gửi văn bản (đã cắt đoạn) tới VieNeu, nối PCM. Trả (PCM, sample_rate).
async fn vieneu_pcm(svc: &VieneuService, text: &str, voice: &str) -> Result<(Vec<u8>, u32)> {
    let mut pcm = Vec::new();
    let mut rate = vieneu::SAMPLE_RATE;
    for chunk in crate::text::chunk_text(text, CHUNK_CHARS) {
        if chunk.trim().is_empty() {
            continue;
        }
        let (p, r) = svc.synthesize_pcm(&chunk, voice).await?;
        rate = r;
        pcm.extend_from_slice(&p);
    }
    if pcm.is_empty() {
        bail!("VieNeu không trả về âm thanh");
    }
    Ok((pcm, rate))
}

/// Tổng hợp giọng nói cho một đoạn văn bản → WAV. VieNeu lỗi thì rơi về giọng Windows (nếu có).
pub async fn synthesize(settings: &Settings, svc: &VieneuService, text: &str, voice: &str) -> Result<Audio> {
    let text = text.trim();
    if text.is_empty() {
        bail!("không có chữ để đọc");
    }
    let voice = effective_voice(settings, voice);
    if let Some(lang) = windows_choice(settings, voice) {
        return speak_windows(text, lang, settings.tts_rate).await;
    }
    match vieneu_pcm(svc, text, voice).await {
        Ok((pcm, rate)) => Ok(Audio { bytes: audio::pcm_to_wav(&pcm, rate), mime: "audio/wav" }),
        Err(e) => {
            if cfg!(windows) && !system_voices().is_empty() {
                let lang = system_voices().into_iter().next().map(|v| v.lang).unwrap_or_else(|| "vi-VN".into());
                speak_windows(text, lang, settings.tts_rate)
                    .await
                    .map_err(|e2| anyhow!("VieNeu lỗi ({e:#}); giọng Windows cũng lỗi ({e2:#})"))
            } else {
                Err(e)
            }
        }
    }
}

/// Tổng hợp cả chương → một file: MP3 64 kbps mono (nhỏ hơn WAV ~6 lần) cho VieNeu, WAV cho giọng Windows.
/// `on_chunk(đã_xong, tổng)` báo tiến độ theo đoạn; trả `false` để hủy (hàm trả lỗi "đã hủy").
pub async fn synthesize_long_with(
    settings: &Settings,
    svc: &VieneuService,
    paragraphs: &[String],
    voice: &str,
    on_chunk: &(dyn Fn(usize, usize) -> bool + Sync),
) -> Result<Audio> {
    let voice = effective_voice(settings, voice);
    if let Some(lang) = windows_choice(settings, voice) {
        return speak_windows(&paragraphs.join("\n\n"), lang, settings.tts_rate).await;
    }
    let paras: Vec<&String> = paragraphs.iter().filter(|p| !p.trim().is_empty()).collect();
    if paras.is_empty() {
        bail!("không có chữ để đọc");
    }
    let mut pcm: Vec<u8> = Vec::new();
    let mut rate = vieneu::SAMPLE_RATE;
    for (i, p) in paras.iter().enumerate() {
        let (c, r) = vieneu_pcm(svc, p, voice).await?;
        rate = r;
        if !pcm.is_empty() {
            pcm.extend_from_slice(&audio::silence(rate, PARAGRAPH_GAP_MS));
        }
        pcm.extend_from_slice(&c);
        if !on_chunk(i + 1, paras.len()) {
            bail!("Đã hủy tạo sách nói.");
        }
    }
    match audio::pcm_to_mp3(&pcm, rate) {
        Ok(bytes) => Ok(Audio { bytes, mime: "audio/mpeg" }),
        Err(_) => Ok(Audio { bytes: audio::pcm_to_wav(&pcm, rate), mime: "audio/wav" }),
    }
}

pub async fn synthesize_long(settings: &Settings, svc: &VieneuService, paragraphs: &[String], voice: &str) -> Result<Audio> {
    synthesize_long_with(settings, svc, paragraphs, voice, &|_, _| true).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chon_engine() {
        let mut s = Settings::default();
        assert_eq!(windows_choice(&s, "Hải Đăng"), None);
        s.tts_engine = "windows".into();
        assert_eq!(windows_choice(&s, "vi-VN").as_deref(), Some("vi-VN"));
        assert_eq!(windows_choice(&s, "Hải Đăng").as_deref(), Some("vi-VN"));
    }
}
