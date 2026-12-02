//! Giọng hệ thống dự phòng ngoài Windows (docs/DISTRIBUTION.md §4.7):
//! - macOS: `say -v <giọng> -o out.wav --data-format=LEI16@22050`
//! - Linux: `espeak-ng -v <mã> -w out.wav` (hoặc `espeak`). `spd-say` (speech-dispatcher) không ghi
//!   được ra file nên không dùng được cho sách nói.
//!
//! Phần phân tích kết quả liệt kê giọng là hàm thuần để test trên mọi OS.
#![allow(dead_code)]

use super::SystemVoice;
use anyhow::{anyhow, bail, Context, Result};
use std::io::Write;
use std::process::{Command, Stdio};

/// Giọng + id dùng khi gọi lệnh (`say -v <id>`, `espeak-ng -v <id>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawVoice {
    pub name: String,
    pub lang: String,
    pub id: String,
}

/// "vi_VN" → "vi-VN", "en-us" → "en-US", "vi" → "vi".
pub(crate) fn normalize_lang(raw: &str) -> String {
    let raw = raw.trim().replace('_', "-");
    let mut parts = raw.split('-');
    let lang = parts.next().unwrap_or("").to_ascii_lowercase();
    match parts.next() {
        Some(region) if !region.is_empty() => format!("{lang}-{}", region.to_ascii_uppercase()),
        _ => lang,
    }
}

/// Đầu ra `say -v ?`: `Linh                vi_VN    # Xin chào...`
pub(crate) fn parse_say_voices(out: &str) -> Vec<RawVoice> {
    out.lines()
        .filter_map(|line| {
            let before = line.split('#').next()?.trim_end();
            let (name, lang) = before.rsplit_once(char::is_whitespace)?;
            let (name, lang) = (name.trim(), lang.trim());
            if name.is_empty() || lang.is_empty() || !lang.chars().next()?.is_ascii_alphabetic() {
                return None;
            }
            Some(RawVoice { name: name.to_string(), lang: normalize_lang(lang), id: name.to_string() })
        })
        .collect()
}

/// Đầu ra `espeak-ng --voices`: ` 5  vi   --/M   Vietnamese_(Northern)  asia/vi`
pub(crate) fn parse_espeak_voices(out: &str) -> Vec<RawVoice> {
    out.lines()
        .skip(1) // dòng tiêu đề "Pty Language Age/Gender VoiceName File Other Languages"
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 || !cols[0].chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(RawVoice { name: cols[3].replace('_', " "), lang: normalize_lang(cols[1]), id: cols[1].to_string() })
        })
        .collect()
}

/// Chọn giọng theo tên (khớp chính xác) rồi theo ngôn ngữ (khớp đủ, rồi khớp tiền tố "vi").
pub(crate) fn pick_voice<'a>(voices: &'a [RawVoice], voice: &str, lang: &str) -> Option<&'a RawVoice> {
    if let Some(v) = voices.iter().find(|v| v.name == voice) {
        return Some(v);
    }
    let want = normalize_lang(lang);
    let prefix = want.split('-').next().unwrap_or("");
    voices
        .iter()
        .find(|v| v.lang == want)
        .or_else(|| voices.iter().find(|v| v.lang.split('-').next() == Some(prefix) && !prefix.is_empty()))
}

/// Tốc độ nói (từ/phút) từ phần trăm (-50..100); mặc định ~175 wpm cho cả `say` và `espeak-ng`.
pub(crate) fn words_per_minute(rate_percent: i32) -> u32 {
    (175.0 * (1.0 + rate_percent as f64 / 100.0)).clamp(80.0, 450.0).round() as u32
}

fn run(mut cmd: Command, text: &str) -> Result<()> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("không chạy được `{name}`"))?;
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("không mở được stdin của `{name}`"))?;
    let text = text.to_string();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(text.as_bytes());
    });
    let out = child.wait_with_output()?;
    let _ = writer.join();
    if !out.status.success() {
        bail!("`{name}` lỗi: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    fn raw_voices() -> Vec<RawVoice> {
        Command::new("say")
            .args(["-v", "?"])
            .output()
            .map(|o| parse_say_voices(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }

    pub fn voices() -> Vec<RawVoice> {
        raw_voices()
    }

    pub fn speak_wav(text: &str, voice: &str, lang: &str, rate_percent: i32) -> Result<Vec<u8>> {
        let voices = raw_voices();
        let v = pick_voice(&voices, voice, lang).ok_or_else(|| {
            anyhow!("macOS chưa có giọng đọc cho '{lang}'. Mở System Settings > Accessibility > Spoken Content để thêm giọng.")
        })?;
        let tmp = tempfile::Builder::new().suffix(".wav").tempfile()?;
        let mut cmd = Command::new("say");
        cmd.args(["-v", &v.id, "-r", &words_per_minute(rate_percent).to_string()])
            .args(["--file-format=WAVE", "--data-format=LEI16@22050", "-o"])
            .arg(tmp.path())
            .args(["-f", "-"]);
        run(cmd, text)?;
        Ok(std::fs::read(tmp.path())?)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;

    /// `espeak-ng` hoặc `espeak` (cùng giao diện dòng lệnh).
    fn espeak_exe() -> Option<&'static str> {
        ["espeak-ng", "espeak"].into_iter().find(|exe| {
            crate::child_env::clean_std(&mut Command::new(exe))
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    }

    pub fn voices() -> Vec<RawVoice> {
        let Some(exe) = espeak_exe() else { return Vec::new() };
        crate::child_env::clean_std(&mut Command::new(exe))
            .arg("--voices")
            .output()
            .map(|o| parse_espeak_voices(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }

    pub fn speak_wav(text: &str, voice: &str, lang: &str, rate_percent: i32) -> Result<Vec<u8>> {
        let exe = espeak_exe().ok_or_else(|| {
            anyhow!("Chưa cài espeak-ng. Cài bằng: sudo apt install espeak-ng (hoặc tải giọng VieNeu để có giọng tốt hơn).")
        })?;
        let voices = voices();
        let id = pick_voice(&voices, voice, lang)
            .map(|v| v.id.clone())
            .unwrap_or_else(|| normalize_lang(lang).split('-').next().unwrap_or("vi").to_string());
        let tmp = tempfile::Builder::new().suffix(".wav").tempfile()?;
        let mut cmd = Command::new(exe);
        crate::child_env::clean_std(&mut cmd);
        cmd.args(["-v", &id, "-s", &words_per_minute(rate_percent).to_string(), "--stdin", "-w"]).arg(tmp.path());
        run(cmd, text)?;
        let bytes = std::fs::read(tmp.path())?;
        if bytes.len() < 64 {
            bail!("espeak không tạo được âm thanh cho giọng '{id}'");
        }
        Ok(bytes)
    }
}

#[cfg(unix)]
pub fn system_voices() -> Vec<SystemVoice> {
    imp::voices().into_iter().map(|v| SystemVoice { id: v.name.clone(), name: v.name, lang: v.lang }).collect()
}

#[cfg(unix)]
pub fn speak_wav(text: &str, voice: &str, lang: &str, rate_percent: i32) -> Result<Vec<u8>> {
    imp::speak_wav(text, voice, lang, rate_percent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chuan_hoa_ngon_ngu() {
        assert_eq!(normalize_lang("vi_VN"), "vi-VN");
        assert_eq!(normalize_lang("en-us"), "en-US");
        assert_eq!(normalize_lang("vi"), "vi");
    }

    #[test]
    fn phan_tich_say() {
        let out = "Eddy (English (US))   en_US    # Hello! My name is Eddy.\nLinh                vi_VN    # Xin chào, tên tôi là Linh.\n";
        let v = parse_say_voices(out);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "Eddy (English (US))");
        assert_eq!(v[0].lang, "en-US");
        assert_eq!(v[1], RawVoice { name: "Linh".into(), lang: "vi-VN".into(), id: "Linh".into() });
    }

    #[test]
    fn phan_tich_espeak() {
        let out = "Pty Language       Age/Gender VoiceName          File                 Other Languages\n \
                   5  af              --/M      Afrikaans          gmw/af\n \
                   5  vi              --/M      Vietnamese_(Northern) asia/vi\n \
                   2  en-us           --/M      English_(America)  en-us                (en 3)\n";
        let v = parse_espeak_voices(out);
        assert_eq!(v.len(), 3);
        assert_eq!(v[1], RawVoice { name: "Vietnamese (Northern)".into(), lang: "vi".into(), id: "vi".into() });
        assert_eq!(v[2].lang, "en-US");
        assert_eq!(v[2].id, "en-us");
    }

    #[test]
    fn chon_giong() {
        let v = vec![
            RawVoice { name: "Samantha".into(), lang: "en-US".into(), id: "Samantha".into() },
            RawVoice { name: "Linh".into(), lang: "vi-VN".into(), id: "Linh".into() },
            RawVoice { name: "Vietnamese".into(), lang: "vi".into(), id: "vi".into() },
        ];
        assert_eq!(pick_voice(&v, "Samantha", "vi-VN").unwrap().name, "Samantha");
        assert_eq!(pick_voice(&v, "", "vi-VN").unwrap().name, "Linh");
        assert_eq!(pick_voice(&v, "", "vi").unwrap().name, "Vietnamese");
        assert_eq!(pick_voice(&v[..1], "", "vi-VN"), None);
        assert_eq!(pick_voice(&v, "", "en-GB").unwrap().name, "Samantha");
    }

    #[test]
    fn toc_do() {
        assert_eq!(words_per_minute(0), 175);
        assert_eq!(words_per_minute(100), 350);
        assert_eq!(words_per_minute(-50), 88);
    }
}
