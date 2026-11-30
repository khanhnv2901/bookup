//! Sách nói (docs/TTS-VieNeu.md, docs/TTS-Kokoro.md).
//! - VieNeu-TTS (tiếng Việt) và Kokoro (tiếng Anh): hai engine trong một sidecar Python ([`vieneu`]), PCM 24 kHz.
//!   Giọng được chọn theo ngôn ngữ của đoạn (`Settings::tts_voices`).
//! - Giọng hệ thống (offline), dự phòng khi engine neural lỗi hoặc chưa tải, xuất WAV: Windows (WinRT),
//!   macOS (`say`), Linux (`espeak-ng`) — xem [`system`].

pub mod audio;
#[cfg(unix)]
pub mod system;
pub mod vieneu;
pub mod vieneu_uv;

use crate::settings::Settings;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
pub use vieneu::{Engine, KokoroStatus, NeedsComponent, VieneuService, VieneuStatus, VoiceInfo};
/// Tên mới của dịch vụ sidecar chung (giữ `VieneuService` để mã cũ vẫn dùng được).
pub type VoiceService = VieneuService;

/// Số ký tự tối đa mỗi lần gửi tới sidecar (câu ngắn cho chất lượng ổn định hơn).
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
        if self.mime == "audio/wav" {
            "wav"
        } else {
            "mp3"
        }
    }
}

/// Giọng đọc có sẵn trong hệ điều hành: Windows (WinRT), macOS (`say`), Linux (`espeak-ng`).
#[derive(Debug, Clone, Serialize)]
pub struct SystemVoice {
    pub name: String,
    pub lang: String,
    /// Id ổn định của giọng (Windows: VoiceInformation.Id; nơi khác: cùng tên).
    pub id: String,
}

/// Danh sách giọng hệ thống, nhớ tạm 30 giây: được gọi cho mỗi đoạn khi chọn giọng, và WinRT trên Windows
/// không chịu được việc liệt kê giọng lặp lại từ nhiều luồng (lỗi truy cập bộ nhớ khi luồng đầu đã thoát).
pub fn system_voices() -> Vec<SystemVoice> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Vec<SystemVoice>)>> = Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((t, v)) = g.as_ref() {
        if t.elapsed() < Duration::from_secs(30) {
            return v.clone();
        }
    }
    let v = system_voices_uncached();
    *g = Some((Instant::now(), v.clone()));
    v
}

fn system_voices_uncached() -> Vec<SystemVoice> {
    #[cfg(windows)]
    {
        crate::winrt::system_voices()
            .unwrap_or_default()
            .into_iter()
            .map(|v| SystemVoice { name: v.name, lang: v.lang, id: v.id })
            .collect()
    }
    #[cfg(unix)]
    {
        system::system_voices()
    }
}

/// Nếu `voice` là tên một giọng hệ thống thì trả mã ngôn ngữ của nó.
pub(crate) fn system_lang_of(voice: &str) -> Option<String> {
    system_voices().into_iter().find(|v| v.name == voice || v.id == voice).map(|v| v.lang)
}

/// Thẻ ngôn ngữ BCP-47 mặc định cho giọng hệ thống: "vi" → "vi-VN", "en" → "en-US".
fn lang_tag(lang: &str) -> String {
    match crate::text::lang_base(lang).as_str() {
        "vi" => "vi-VN".into(),
        "en" => "en-US".into(),
        other => other.to_string(),
    }
}

/// Giọng hệ thống đầu tiên đọc được ngôn ngữ `lang`.
fn system_voice_for(lang: &str) -> Option<SystemVoice> {
    let base = crate::text::lang_base(lang);
    system_voices().into_iter().find(|v| crate::text::lang_base(&v.lang) == base)
}

/// Giọng sẽ đọc một đoạn: `voice` khác rỗng → ép dùng giọng đó; không thì theo ngôn ngữ (mặc định "vi"):
/// `Settings::tts_voices[lang]`, rồi giọng hệ thống của ngôn ngữ đó; không có → lỗi rõ ràng.
fn pick_voice(settings: &Settings, voice: &str, lang: Option<&str>) -> Result<String> {
    if !voice.is_empty() {
        return Ok(voice.to_string());
    }
    let lang = lang.filter(|l| !l.is_empty()).unwrap_or("vi");
    if let Some(v) = settings.voice_for(lang) {
        return Ok(v.to_string());
    }
    system_voice_for(lang).map(|v| v.name).ok_or_else(|| {
        anyhow!(
            "Chưa có giọng đọc cho ngôn ngữ «{}». Hãy chọn giọng hệ thống trong Cài đặt › Sách nói.",
            crate::text::lang_base(lang)
        )
    })
}

/// Dùng giọng hệ thống? Trả `(tên giọng, thẻ ngôn ngữ)`. Giọng được chọn là giọng hệ thống → hệ thống;
/// `tts_engine = "windows"` (tên cũ của "system") → luôn hệ thống theo ngôn ngữ của đoạn.
fn system_choice(settings: &Settings, voice: &str, lang: Option<&str>) -> Option<(String, String)> {
    if let Some(l) = system_lang_of(voice) {
        return Some((voice.to_string(), l));
    }
    (settings.tts_engine == "windows").then(|| {
        // `voice` có thể là thẻ ngôn ngữ ("vi-VN") hoặc id neural/tên lạ → theo `lang`.
        if voice.len() == 5 && voice.as_bytes()[2] == b'-' {
            (String::new(), voice.to_string())
        } else {
            (String::new(), lang_tag(lang.filter(|l| !l.is_empty()).unwrap_or("vi")))
        }
    })
}

/// Tốc độ tổng hợp từ `tts_rate` (% −50..100): 0,5–2,0. Chỉ Kokoro dùng khi xuất sách nói.
pub fn speed_of(rate: i32) -> f32 {
    (1.0 + rate as f32 / 100.0).clamp(0.5, 2.0)
}

/// Đọc bằng giọng hệ thống → WAV. `voice` là tên giọng (có thể rỗng), `lang` vd "vi-VN".
async fn speak_system(text: &str, voice: &str, lang: String, rate: i32) -> Result<Audio> {
    let (t, v) = (text.to_string(), voice.to_string());
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        #[cfg(windows)]
        {
            crate::winrt::speak_wav(&t, &v, &lang, rate)
        }
        #[cfg(unix)]
        {
            system::speak_wav(&t, &v, &lang, rate)
        }
    })
    .await??;
    Ok(Audio { bytes, mime: "audio/wav" })
}

/// Gửi văn bản (đã cắt đoạn) tới sidecar, nối PCM. Trả (PCM, sample_rate).
async fn neural_pcm(svc: &VoiceService, text: &str, voice: &str, speed: f32) -> Result<(Vec<u8>, u32)> {
    let mut pcm = Vec::new();
    let mut rate = vieneu::SAMPLE_RATE;
    for chunk in crate::text::chunk_text(text, CHUNK_CHARS) {
        if chunk.trim().is_empty() {
            continue;
        }
        let (p, r) = svc.synthesize_pcm(&chunk, voice, speed).await?;
        rate = r;
        pcm.extend_from_slice(&p);
    }
    if pcm.is_empty() {
        bail!("Giọng đọc không trả về âm thanh");
    }
    Ok((pcm, rate))
}

/// Ngôn ngữ mà engine của `voice` đọc (để chọn giọng hệ thống dự phòng).
fn engine_lang(voice: &str) -> &'static str {
    if Engine::of_voice(voice) == Engine::Kokoro {
        "en"
    } else {
        "vi"
    }
}

/// Tổng hợp giọng nói cho một đoạn văn bản → WAV. `voice` rỗng → chọn theo `lang` (mặc định "vi") từ cài đặt.
/// Engine neural lỗi thì rơi về giọng hệ thống cùng ngôn ngữ (nếu có); thiếu thành phần cần tải thì trả lỗi
/// [`NeedsComponent`] để UI gợi ý tải.
pub async fn synthesize(settings: &Settings, svc: &VoiceService, text: &str, voice: &str, lang: Option<&str>) -> Result<Audio> {
    let text = text.trim();
    if text.is_empty() {
        bail!("không có chữ để đọc");
    }
    let voice = pick_voice(settings, voice, lang)?;
    if let Some((name, tag)) = system_choice(settings, &voice, lang) {
        return speak_system(text, &name, tag, settings.tts_rate).await;
    }
    match neural_pcm(svc, text, &voice, 1.0).await {
        Ok((pcm, rate)) => Ok(Audio { bytes: audio::pcm_to_wav(&pcm, rate), mime: "audio/wav" }),
        Err(e) if e.downcast_ref::<NeedsComponent>().is_some() => Err(e),
        Err(e) => match system_voice_for(engine_lang(&voice)) {
            Some(v) => speak_system(text, &v.name, v.lang.clone(), settings.tts_rate)
                .await
                .map_err(|e2| anyhow!("Giọng đọc lỗi ({e:#}); giọng hệ thống cũng lỗi ({e2:#})")),
            None => Err(e),
        },
    }
}

/// PCM 24 kHz của một đoạn bằng giọng hệ thống (giải WAV rồi đổi tần số lấy mẫu nếu cần).
async fn system_pcm(settings: &Settings, text: &str, name: &str, tag: String) -> Result<Vec<u8>> {
    let a = speak_system(text, name, tag, settings.tts_rate).await?;
    let (rate, pcm) = audio::parse_wav(&a.bytes).ok_or_else(|| anyhow!("giọng hệ thống trả về WAV không hợp lệ"))?;
    Ok(audio::resample_s16(pcm, rate, vieneu::SAMPLE_RATE))
}

/// Tổng hợp cả chương → một file: MP3 64 kbps mono (nhỏ hơn WAV ~6 lần), hoặc WAV nếu không mã hóa được MP3.
/// `langs[i]` là ngôn ngữ của đoạn i (thiếu/`None` → "vi"); mỗi đoạn dùng giọng của ngôn ngữ mình, nên sách song ngữ
/// đổi giọng theo đoạn. `voice` khác rỗng → ép một giọng cho mọi đoạn.
/// `on_chunk(đã_xong, tổng)` báo tiến độ theo đoạn; trả `false` để hủy (hàm trả lỗi "đã hủy").
pub async fn synthesize_long_with(
    settings: &Settings,
    svc: &VoiceService,
    paragraphs: &[String],
    voice: &str,
    langs: &[Option<String>],
    on_chunk: &(dyn Fn(usize, usize) -> bool + Sync),
) -> Result<Audio> {
    let paras: Vec<(usize, &String)> = paragraphs.iter().enumerate().filter(|(_, p)| !p.trim().is_empty()).collect();
    if paras.is_empty() {
        bail!("không có chữ để đọc");
    }
    let speed = speed_of(settings.tts_rate);
    let rate = vieneu::SAMPLE_RATE;
    // Mã hóa MP3 từng đoạn một (trong spawn_blocking) nên không giữ cả chương ở PCM. Không mở được bộ mã hóa
    // thì rơi về WAV như trước (khi đó mới phải gom PCM).
    let mut enc = audio::Mp3Stream::new(rate).ok();
    let mut mp3: Vec<u8> = Vec::new();
    let mut pcm_fallback: Vec<u8> = Vec::new();
    for (n, (i, p)) in paras.iter().enumerate() {
        let lang = langs.get(*i).and_then(|l| l.as_deref());
        let v = pick_voice(settings, voice, lang)?;
        let c = match system_choice(settings, &v, lang) {
            Some((name, tag)) => system_pcm(settings, p, &name, tag).await?,
            None => neural_pcm(svc, p, &v, speed).await?.0,
        };
        let mut chunk = if n > 0 { audio::silence(rate, PARAGRAPH_GAP_MS) } else { Vec::new() };
        chunk.extend_from_slice(&c);
        drop(c);
        match enc.take() {
            Some(mut e) => {
                let r = tokio::task::spawn_blocking(move || {
                    let out = e.push(&chunk);
                    (e, chunk, out)
                })
                .await
                .map_err(|e| anyhow!("mã hóa MP3 bị gián đoạn: {e}"))?;
                match r {
                    (e, _, Ok(bytes)) => {
                        mp3.extend_from_slice(&bytes);
                        enc = Some(e);
                    }
                    (_, chunk, Err(_)) => {
                        // Bộ mã hóa lỗi giữa chừng: bỏ MP3 đã có, các đoạn sau (và đoạn này) gom lại thành WAV.
                        mp3.clear();
                        pcm_fallback.extend_from_slice(&chunk);
                    }
                }
            }
            None => pcm_fallback.extend_from_slice(&chunk),
        }
        if !on_chunk(n + 1, paras.len()) {
            bail!("Đã hủy tạo sách nói.");
        }
    }
    if let Some(e) = enc {
        if let Ok(Ok(tail)) = tokio::task::spawn_blocking(move || e.finish()).await {
            mp3.extend_from_slice(&tail);
            return Ok(Audio { bytes: mp3, mime: "audio/mpeg" });
        }
    }
    Ok(Audio { bytes: audio::pcm_to_wav(&pcm_fallback, rate), mime: "audio/wav" })
}

pub async fn synthesize_long(settings: &Settings, svc: &VoiceService, paragraphs: &[String], voice: &str) -> Result<Audio> {
    synthesize_long_with(settings, svc, paragraphs, voice, &[], &|_, _| true).await
}

/// Ngôn ngữ từng đoạn của một chương đã "giải": `fixed` (chế độ gốc/dịch thuần) → mọi đoạn cùng ngôn ngữ; không thì
/// nhận diện từng đoạn, đoạn quá ngắn/không chắc dùng `fallback(i)` (song ngữ: đoạn chẵn là bản gốc, lẻ là bản dịch).
pub fn paragraph_langs(
    paragraphs: &[String],
    fixed: Option<&str>,
    fallback: impl Fn(usize) -> Option<String>,
) -> Vec<Option<String>> {
    paragraphs
        .iter()
        .enumerate()
        .map(|(i, p)| match fixed {
            Some(l) => Some(l.to_string()),
            None => crate::text::detect_lang(p).or_else(|| fallback(i)),
        })
        .collect()
}

/// Ngôn ngữ từng đoạn của một chương theo chế độ nội dung: gốc → ngôn ngữ sách; dịch → nhận diện từng đoạn (đoạn chưa dịch
/// vẫn là bản gốc), không chắc thì coi là `target`; song ngữ → nhận diện, không chắc thì đoạn chẵn là gốc, lẻ là bản dịch.
pub fn chapter_langs(
    book_lang: Option<&str>,
    target: &str,
    mode: crate::model::ContentMode,
    paragraphs: &[String],
) -> Vec<Option<String>> {
    use crate::model::ContentMode::*;
    match mode {
        Original => paragraph_langs(paragraphs, book_lang, |_| None),
        Translated => paragraph_langs(paragraphs, None, |_| Some(target.to_string())),
        Bilingual => {
            paragraph_langs(
                paragraphs,
                None,
                |i| if i % 2 == 0 { book_lang.map(str::to_string) } else { Some(target.to_string()) },
            )
        }
    }
}

/// Giọng Kokoro tiếng Anh (danh mục cố định theo VOICES.md): để UI liệt kê được trước khi nạp mô hình.
pub fn kokoro_catalog() -> Vec<VoiceInfo> {
    const V: &[(&str, &str)] = &[
        ("af_heart", "A"),
        ("af_bella", "A-"),
        ("af_nicole", "B-"),
        ("af_aoede", "C+"),
        ("af_kore", "C+"),
        ("af_sarah", "C+"),
        ("af_alloy", "C"),
        ("af_nova", "C"),
        ("af_sky", "C-"),
        ("af_jessica", "D"),
        ("af_river", "D"),
        ("am_fenrir", "C+"),
        ("am_michael", "C+"),
        ("am_puck", "C+"),
        ("am_echo", "D"),
        ("am_eric", "D"),
        ("am_liam", "D"),
        ("am_onyx", "D"),
        ("am_santa", "D-"),
        ("am_adam", "F+"),
        ("bf_emma", "B-"),
        ("bf_isabella", "C"),
        ("bf_alice", "D"),
        ("bf_lily", "D"),
        ("bm_fable", "C"),
        ("bm_george", "C"),
        ("bm_lewis", "D+"),
        ("bm_daniel", "D"),
    ];
    V.iter()
        .map(|(n, g)| {
            let rest = n[3..].replace('_', " ");
            let label = rest[..1].to_uppercase() + &rest[1..];
            VoiceInfo {
                id: format!("kokoro:{n}"),
                label,
                custom: false,
                engine: "kokoro".into(),
                lang: if n.starts_with('a') { "en-us" } else { "en-gb" }.into(),
                gender: if n.as_bytes()[1] == b'f' { "female" } else { "male" }.into(),
                grade: (*g).into(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chon_engine() {
        let mut s = Settings::default();
        assert_eq!(system_choice(&s, "vieneu:Hải Đăng", Some("vi")), None);
        s.tts_engine = "windows".into();
        assert_eq!(system_choice(&s, "vi-VN", None), Some((String::new(), "vi-VN".into())));
        assert_eq!(system_choice(&s, "vieneu:Hải Đăng", Some("vi")).unwrap().1, "vi-VN");
        assert_eq!(system_choice(&s, "kokoro:af_heart", Some("en")).unwrap().1, "en-US");
    }

    #[test]
    fn chon_giong_theo_ngon_ngu() {
        let mut s = Settings::default();
        s.normalize();
        assert_eq!(pick_voice(&s, "", Some("en")).unwrap(), "kokoro:af_heart");
        assert_eq!(pick_voice(&s, "", Some("en-GB")).unwrap(), "kokoro:af_heart");
        assert_eq!(pick_voice(&s, "", Some("vi")).unwrap(), "vieneu:Hải Đăng");
        assert_eq!(pick_voice(&s, "", None).unwrap(), "vieneu:Hải Đăng");
        assert_eq!(pick_voice(&s, "kokoro:bm_george", Some("vi")).unwrap(), "kokoro:bm_george"); // ép giọng
        s.tts_voices.insert("en".into(), "kokoro:bm_george".into());
        assert_eq!(pick_voice(&s, "", Some("en")).unwrap(), "kokoro:bm_george");
        assert_eq!(Engine::of_voice("kokoro:bm_george"), Engine::Kokoro);
        assert_eq!(Engine::of_voice("vieneu:X"), Engine::Vieneu);
        assert_eq!(Engine::of_voice("Hải Đăng"), Engine::Vieneu);
    }

    #[test]
    fn toc_do_va_danh_muc() {
        assert_eq!(speed_of(0), 1.0);
        assert_eq!(speed_of(-80), 0.5);
        assert_eq!(speed_of(300), 2.0);
        let k = kokoro_catalog();
        assert!(k.iter().any(|v| v.id == "kokoro:af_heart" && v.grade == "A" && v.gender == "female" && v.lang == "en-us"));
        assert!(k.iter().any(|v| v.id == "kokoro:bm_george" && v.lang == "en-gb" && v.gender == "male"));
    }

    #[test]
    fn ngon_ngu_tung_doan() {
        let paras = vec![
            "The old house stood at the end of the lane, silent and grey in the morning light.".to_string(),
            "Ngôi nhà cũ nằm ở cuối con ngõ, lặng lẽ và xám xịt dưới ánh nắng ban mai.".to_string(),
            "Hi".to_string(),
        ];
        let l = paragraph_langs(&paras, None, |i| Some(if i % 2 == 0 { "en" } else { "vi" }.into()));
        assert_eq!(l, vec![Some("en".into()), Some("vi".into()), Some("en".into())]);
        let l = paragraph_langs(&paras, Some("en"), |_| None);
        assert!(l.iter().all(|x| x.as_deref() == Some("en")));
    }
}
