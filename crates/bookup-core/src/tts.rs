//! Sách nói.
//! - Edge TTS: giọng neural của Microsoft Edge "Read aloud" qua WebSocket (miễn phí, cần mạng), xuất MP3.
//! - Windows: giọng hệ thống (offline), xuất WAV.

use crate::settings::Settings;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct Audio {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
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

impl Audio {
    pub fn extension(&self) -> &'static str {
        if self.mime == "audio/wav" { "wav" } else { "mp3" }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceInfo {
    pub id: String,
    pub label: String,
    pub lang: String,
}

/// Một số giọng Edge neural phổ biến.
pub fn edge_voices() -> Vec<VoiceInfo> {
    [
        ("vi-VN-HoaiMyNeural", "Hoài My (nữ, Việt)"),
        ("vi-VN-NamMinhNeural", "Nam Minh (nam, Việt)"),
        ("en-US-AriaNeural", "Aria (nữ, Mỹ)"),
        ("en-US-GuyNeural", "Guy (nam, Mỹ)"),
        ("en-US-JennyNeural", "Jenny (nữ, Mỹ)"),
        ("en-GB-SoniaNeural", "Sonia (nữ, Anh)"),
        ("en-GB-RyanNeural", "Ryan (nam, Anh)"),
        ("zh-CN-XiaoxiaoNeural", "Xiaoxiao (nữ, Trung)"),
        ("zh-CN-YunxiNeural", "Yunxi (nam, Trung)"),
        ("ja-JP-NanamiNeural", "Nanami (nữ, Nhật)"),
        ("ko-KR-SunHiNeural", "SunHi (nữ, Hàn)"),
        ("fr-FR-DeniseNeural", "Denise (nữ, Pháp)"),
        ("de-DE-KatjaNeural", "Katja (nữ, Đức)"),
        ("es-ES-ElviraNeural", "Elvira (nữ, TBN)"),
    ]
    .into_iter()
    .map(|(id, label)| VoiceInfo { id: id.into(), label: label.into(), lang: id[..5].into() })
    .collect()
}

fn voice_lang(voice: &str) -> String {
    voice.split('-').take(2).collect::<Vec<_>>().join("-")
}

/// Tổng hợp giọng nói cho một đoạn văn bản. Edge lỗi thì tự chuyển sang giọng Windows.
pub async fn synthesize(settings: &Settings, text: &str, voice: &str) -> Result<Audio> {
    let text = text.trim();
    if text.is_empty() {
        bail!("không có chữ để đọc");
    }
    let voice = if voice.is_empty() { settings.tts_voice.as_str() } else { voice };
    if settings.tts_engine != "windows" {
        match edge::synthesize(text, voice, settings.tts_rate).await {
            Ok(a) => return Ok(a),
            Err(e) => {
                #[cfg(not(windows))]
                return Err(e);
                #[cfg(windows)]
                {
                    let lang = voice_lang(voice);
                    let t = text.to_string();
                    let rate = settings.tts_rate;
                    return tokio::task::spawn_blocking(move || crate::winrt::speak_wav(&t, &lang, rate))
                        .await?
                        .map(|bytes| Audio { bytes, mime: "audio/wav" })
                        .map_err(|e2| anyhow!("Edge TTS lỗi ({e}); giọng Windows cũng lỗi ({e2})"));
                }
            }
        }
    }
    #[cfg(windows)]
    {
        let lang = voice_lang(voice);
        let t = text.to_string();
        let rate = settings.tts_rate;
        let bytes = tokio::task::spawn_blocking(move || crate::winrt::speak_wav(&t, &lang, rate)).await??;
        return Ok(Audio { bytes, mime: "audio/wav" });
    }
    #[allow(unreachable_code)]
    Err(anyhow!("giọng Windows chỉ có trên Windows"))
}

/// Tổng hợp một văn bản dài (cả chương) thành một file. MP3 có thể nối khung trực tiếp.
pub async fn synthesize_long(settings: &Settings, paragraphs: &[String], voice: &str) -> Result<Audio> {
    if settings.tts_engine == "windows" {
        return synthesize(settings, &paragraphs.join("\n\n"), voice).await;
    }
    let mut bytes = Vec::new();
    let mut chunk = String::new();
    let flush = |chunk: &mut String| std::mem::take(chunk);
    let mut pieces = Vec::new();
    for p in paragraphs {
        for part in crate::text::chunk_text(p, 2500) {
            if !chunk.is_empty() && chunk.len() + part.len() > 2500 {
                pieces.push(flush(&mut chunk));
            }
            if !chunk.is_empty() {
                chunk.push('\n');
            }
            chunk.push_str(&part);
        }
    }
    if !chunk.is_empty() {
        pieces.push(chunk);
    }
    for piece in pieces {
        let a = edge::synthesize(&piece, voice, settings.tts_rate).await?;
        bytes.extend_from_slice(&a.bytes);
    }
    Ok(Audio { bytes, mime: "audio/mpeg" })
}

pub mod edge {
    use super::Audio;
    use anyhow::{anyhow, bail, Result};
    use futures_util::{SinkExt, StreamExt};
    use sha2::{Digest, Sha256};
    use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http::HeaderValue, Message};

    const TRUSTED_CLIENT_TOKEN: &str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";
    const WSS_URL: &str = "wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1";
    const CHROMIUM_FULL_VERSION: &str = "143.0.3650.75";
    const CHROMIUM_MAJOR: &str = "143";

    /// Token chống lạm dụng mà dịch vụ yêu cầu: SHA256(ticks làm tròn 5 phút + token).
    fn sec_ms_gec() -> String {
        let unix = chrono::Utc::now().timestamp() as u64;
        let mut ticks = unix + 11_644_473_600; // tính từ 1601-01-01 (Windows file time)
        ticks -= ticks % 300;
        let ticks = ticks as u128 * 10_000_000;
        let digest = Sha256::digest(format!("{ticks}{TRUSTED_CLIENT_TOKEN}").as_bytes());
        hex::encode_upper(digest)
    }

    fn timestamp() -> String {
        chrono::Utc::now().format("%a %b %d %Y %H:%M:%S GMT+0000 (Coordinated Universal Time)").to_string()
    }

    fn escape_xml(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
    }

    pub async fn synthesize(text: &str, voice: &str, rate_percent: i32) -> Result<Audio> {
        let conn_id = uuid::Uuid::new_v4().simple().to_string();
        let url = format!(
            "{WSS_URL}?TrustedClientToken={TRUSTED_CLIENT_TOKEN}&Sec-MS-GEC={}&Sec-MS-GEC-Version=1-{CHROMIUM_FULL_VERSION}&ConnectionId={conn_id}",
            sec_ms_gec()
        );
        let mut req = url.into_client_request()?;
        let h = req.headers_mut();
        h.insert("Pragma", HeaderValue::from_static("no-cache"));
        h.insert("Cache-Control", HeaderValue::from_static("no-cache"));
        h.insert("Origin", HeaderValue::from_static("chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold"));
        h.insert("Accept-Encoding", HeaderValue::from_static("gzip, deflate, br"));
        h.insert("Accept-Language", HeaderValue::from_static("en-US,en;q=0.9"));
        h.insert(
            "User-Agent",
            HeaderValue::from_str(&format!(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{CHROMIUM_MAJOR}.0.0.0 Safari/537.36 Edg/{CHROMIUM_MAJOR}.0.0.0"
            ))?,
        );
        let muid = uuid::Uuid::new_v4().simple().to_string().to_uppercase();
        h.insert("Cookie", HeaderValue::from_str(&format!("muid={muid};"))?);

        let (mut ws, _) = tokio::time::timeout(std::time::Duration::from_secs(15), tokio_tungstenite::connect_async(req))
            .await
            .map_err(|_| anyhow!("Edge TTS: hết thời gian kết nối"))?
            .map_err(|e| anyhow!("Edge TTS: không kết nối được ({e}). Kiểm tra mạng; nếu lỗi 403 thì cập nhật CHROMIUM_FULL_VERSION."))?;

        let config = format!(
            "X-Timestamp:{}\r\nContent-Type:application/json; charset=utf-8\r\nPath:speech.config\r\n\r\n\
             {{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":{{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"}},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}}}}}",
            timestamp()
        );
        ws.send(Message::Text(config)).await?;

        let lang = voice.split('-').take(2).collect::<Vec<_>>().join("-");
        let rate = format!("{}{}%", if rate_percent >= 0 { "+" } else { "" }, rate_percent);
        let ssml = format!(
            "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{lang}'><voice name='{voice}'><prosody pitch='+0Hz' rate='{rate}' volume='+0%'>{}</prosody></voice></speak>",
            escape_xml(text)
        );
        let request_id = uuid::Uuid::new_v4().simple().to_string();
        let msg = format!(
            "X-RequestId:{request_id}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:{}Z\r\nPath:ssml\r\n\r\n{ssml}",
            timestamp()
        );
        ws.send(Message::Text(msg)).await?;

        let mut audio = Vec::new();
        loop {
            let next = tokio::time::timeout(std::time::Duration::from_secs(30), ws.next())
                .await
                .map_err(|_| anyhow!("Edge TTS: hết thời gian chờ dữ liệu"))?;
            match next {
                Some(Ok(Message::Binary(data))) => {
                    if data.len() < 2 {
                        continue;
                    }
                    let header_len = u16::from_be_bytes([data[0], data[1]]) as usize;
                    if data.len() < 2 + header_len {
                        continue;
                    }
                    let header = String::from_utf8_lossy(&data[2..2 + header_len]);
                    if header.contains("Path:audio") {
                        audio.extend_from_slice(&data[2 + header_len..]);
                    }
                }
                Some(Ok(Message::Text(t))) => {
                    if t.contains("Path:turn.end") {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(anyhow!("Edge TTS: {e}")),
            }
        }
        let _ = ws.close(None).await;
        if audio.is_empty() {
            bail!("Edge TTS không trả về âm thanh (giọng '{voice}' có thể không tồn tại)");
        }
        Ok(Audio { bytes: audio, mime: "audio/mpeg" })
    }
}
