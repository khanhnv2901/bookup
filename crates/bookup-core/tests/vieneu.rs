//! Test tích hợp Rust ↔ sidecar HTTP bằng `--fake` (sóng sin, không cần mô hình),
//! và test thật `#[ignore]` (cài venv + vieneu, cần mạng, vài phút).

use bookup_core::settings::Settings;
use bookup_core::tts::{self, audio, VieneuService};

/// Các test đổi biến môi trường của cả tiến trình nên phải chạy tuần tự.
static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn python() -> String {
    std::env::var("BOOKUP_TEST_PYTHON").unwrap_or_else(|_| "python".into())
}

fn fake_service(root: &std::path::Path) -> VieneuService {
    std::env::set_var("BOOKUP_VIENEU_PYTHON", python());
    std::env::set_var("BOOKUP_VIENEU_FAKE", "1");
    VieneuService::new(root, &Settings::default())
}

#[tokio::test]
async fn sidecar_gia_tong_hop_va_xuat_chuong() {
    let _env = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let svc = fake_service(tmp.path());
    let st = svc.status().await;
    assert!(st.installed && !st.running, "{st:?}");

    let url = svc.ensure_running().await.unwrap();
    assert!(url.starts_with("http://127.0.0.1:"));
    let st = svc.status().await;
    assert!(st.running && !st.loading, "{st:?}");

    let voices = svc.voices().await.unwrap();
    assert!(voices.iter().any(|v| v.id == "vieneu:Hải Đăng"), "{voices:?}");

    let s = Settings::default();
    // Gọi thẳng sidecar trước để lỗi (nếu có) không bị che bởi đường dự phòng giọng hệ thống.
    svc.synthesize_pcm("Xin chào", "vieneu:Hải Đăng", 1.0).await.expect("sidecar tổng hợp được");
    let a = tts::synthesize(&s, &svc, "Xin chào, đây là một câu tiếng Việt đủ dài để thử.", "Hải Đăng", None).await.unwrap();
    assert_eq!(a.mime, "audio/wav");
    let (rate, pcm) = audio::parse_wav(&a.bytes).expect("WAV hợp lệ");
    assert_eq!(rate, 24000);
    assert!(audio::pcm_seconds(pcm, rate) > 0.5);

    // Giọng không có ở model này → server dùng giọng mặc định thay vì lỗi (vd đổi sang Nano).
    let (pcm, _) = svc.synthesize_pcm("xin chào", "Không Có Giọng Này", 1.0).await.unwrap();
    assert!(pcm.len() > 1000);

    // Cả chương → MP3, có báo tiến độ.
    let paras: Vec<String> = (0..3).map(|i| format!("Đoạn số {i}. Đây là nội dung thử nghiệm của sách nói.")).collect();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let long = tts::synthesize_long_with(&s, &svc, &paras, "Ngọc Lan", &[], &|d, t| {
        assert_eq!(t, 3);
        done.store(d, std::sync::atomic::Ordering::Relaxed);
        true
    })
    .await
    .unwrap();
    assert_eq!(long.mime, "audio/mpeg");
    assert_eq!(long.extension(), "mp3");
    assert!(long.bytes.len() > 2000);
    assert_eq!(done.load(std::sync::atomic::Ordering::Relaxed), 3);

    // Hủy giữa chừng.
    let e = tts::synthesize_long_with(&s, &svc, &paras, "", &[], &|d, _| d < 2).await.unwrap_err();
    assert!(format!("{e:#}").contains("hủy"), "{e:#}");

    // Nhân bản giọng (sidecar giả nhận mọi file).
    let wav = tmp.path().join("mau.wav");
    std::fs::write(&wav, audio::pcm_to_wav(&audio::silence(24000, 3000), 24000)).unwrap();
    svc.add_voice("Giọng của tôi", &wav).await.unwrap();
    let voices = svc.voices().await.unwrap();
    assert!(voices.iter().any(|v| v.id == "vieneu:Giọng của tôi" && v.custom), "{voices:?}");

    // External: trỏ tới đúng sidecar đang chạy.
    let ext = Settings { vieneu_mode: "external".into(), vieneu_url: st.url.clone().unwrap(), ..Settings::default() };
    let svc2 = VieneuService::new(tmp.path(), &ext);
    assert!(svc2.status().await.running);
    assert!(svc2.synthesize_pcm("thử external", "Hải Đăng", 1.0).await.unwrap().0.len() > 1000);

    svc.shutdown();
    assert!(!svc.status().await.running);
    // Sau shutdown, lần dùng sau tự khởi động lại.
    assert!(svc.synthesize_pcm("lại nào", "", 1.0).await.is_ok());
    svc.shutdown();
}

#[tokio::test]
async fn chua_cai_thi_bao_loi_huong_dan() {
    let _env = ENV_LOCK.lock().await;
    std::env::remove_var("BOOKUP_VIENEU_PYTHON");
    let tmp = tempfile::tempdir().unwrap();
    let svc = VieneuService::new(tmp.path(), &Settings::default());
    assert!(!svc.status().await.installed);
    let e = svc.ensure_running().await.unwrap_err();
    assert!(e.downcast_ref::<tts::NeedsComponent>().is_some(), "{e:#}");
}

/// Cài thật + chạy mô hình thật. Chạy tay: `cargo test -p bookup-core --test vieneu -- --ignored --nocapture`
#[tokio::test]
#[ignore = "cài venv + tải mô hình, cần mạng, vài phút"]
async fn that_cai_va_tong_hop() {
    let _env = ENV_LOCK.lock().await;
    std::env::remove_var("BOOKUP_VIENEU_PYTHON");
    std::env::remove_var("BOOKUP_VIENEU_FAKE");
    let root =
        std::env::var("BOOKUP_TEST_ROOT").map(std::path::PathBuf::from).unwrap_or_else(|_| tempfile::tempdir().unwrap().keep());
    let t = std::time::Instant::now();
    if !tts::vieneu::is_installed(&root) {
        tts::vieneu::setup(&root, |l| println!("[setup] {l}")).unwrap();
    }
    println!("cài: {:.0}s", t.elapsed().as_secs_f64());
    let svc = VieneuService::new(&root, &Settings::default());
    let t = std::time::Instant::now();
    svc.ensure_running().await.unwrap();
    println!("khởi động + nạp mô hình: {:.1}s", t.elapsed().as_secs_f64());
    let voices = svc.voices().await.unwrap();
    println!("{} giọng, ví dụ {:?}", voices.len(), voices.iter().take(3).collect::<Vec<_>>());
    for (text, voice) in [
        ("Xin chào, đây là sách nói của BookUp.", "Hải Đăng"),
        ("The light is lit at dusk, whatever you think of the sea.", "Hải Đăng"),
    ] {
        let t = std::time::Instant::now();
        let (pcm, rate) = svc.synthesize_pcm(text, voice, 1.0).await.unwrap();
        let secs = audio::pcm_seconds(&pcm, rate);
        let took = t.elapsed().as_secs_f64();
        println!("'{text}' -> {secs:.2}s audio trong {took:.2}s (RTF {:.2})", took / secs);
        assert!(secs > 0.5);
    }
    svc.shutdown();
}

/// Tần số chủ đạo (Hz) của PCM s16le mono, đếm điểm cắt không (đủ cho sóng sin của sidecar giả).
fn dominant_hz(pcm: &[u8], rate: u32) -> f64 {
    let v: Vec<i16> = pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let crossings = v.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
    crossings as f64 / 2.0 / (v.len() as f64 / rate as f64)
}

#[tokio::test]
async fn kokoro_gia_va_song_ngu_doi_giong_theo_doan() {
    let _env = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let svc = fake_service(tmp.path());
    let mut s = Settings::default();
    s.normalize();

    // Giọng Kokoro (engine nạp lười) và giọng VieNeu cùng một sidecar, tần số khác nhau.
    let (en, rate) = svc.synthesize_pcm("hello there", "kokoro:af_heart", 1.0).await.unwrap();
    let (vi, _) = svc.synthesize_pcm("xin chào", "vieneu:Hải Đăng", 1.0).await.unwrap();
    assert_eq!(rate, 24000);
    assert!((dominant_hz(&en, rate) - 440.0).abs() < 15.0, "{}", dominant_hz(&en, rate));
    assert!((dominant_hz(&vi, rate) - 220.0).abs() < 15.0, "{}", dominant_hz(&vi, rate));

    let kv = svc.fetch_voices(tts::Engine::Kokoro).await.unwrap();
    assert!(kv.iter().any(|v| v.id == "kokoro:af_heart" && v.grade == "A" && v.gender == "female"), "{kv:?}");
    assert!(svc.status().await.kokoro.running);

    // Song ngữ: đoạn Anh → af_heart (440 Hz), đoạn Việt → Hải Đăng (220 Hz), xen kẽ đúng thứ tự.
    let paras: Vec<String> = vec![
        "The old house stood at the end of the lane, silent and grey in the morning light.".into(),
        "Ngôi nhà cũ nằm ở cuối con ngõ, lặng lẽ và xám xịt dưới ánh nắng ban mai.".into(),
        "She opened the window and listened to the rain falling softly on the garden.".into(),
        "Cô mở cửa sổ và lắng nghe tiếng mưa rơi nhẹ nhàng trên khu vườn của mình.".into(),
    ];
    let langs = tts::chapter_langs(Some("en"), "vi", bookup_core::ContentMode::Bilingual, &paras);
    assert_eq!(langs, vec![Some("en".into()), Some("vi".into()), Some("en".into()), Some("vi".into())]);
    let mut pcm = Vec::new();
    for (p, l) in paras.iter().zip(&langs) {
        let voice = if l.as_deref() == Some("en") { "kokoro:af_heart" } else { "vieneu:Hải Đăng" };
        pcm.push((dominant_hz(&svc.synthesize_pcm(p, voice, 1.0).await.unwrap().0, 24000) / 110.0).round() as i32);
    }
    assert_eq!(pcm, vec![4, 2, 4, 2]);
    let out = tts::synthesize_long_with(&s, &svc, &paras, "", &langs, &|_, _| true).await.unwrap();
    assert_eq!(out.mime, "audio/mpeg");
    assert!(out.bytes.len() > 4000);

    // synthesize() theo ngôn ngữ: en → Kokoro, vi → VieNeu.
    let a = tts::synthesize(&s, &svc, "Hello from the English voice, nice to meet you.", "", Some("en")).await.unwrap();
    let (r, p) = audio::parse_wav(&a.bytes).unwrap();
    assert!((dominant_hz(p, r) - 440.0).abs() < 15.0);
    svc.shutdown();
}

#[tokio::test]
async fn thieu_kokoro_thi_bao_can_tai_thanh_phan() {
    let _env = ENV_LOCK.lock().await;
    std::env::set_var("BOOKUP_VIENEU_PYTHON", python());
    std::env::remove_var("BOOKUP_VIENEU_FAKE");
    let tmp = tempfile::tempdir().unwrap();
    let svc = VieneuService::new(tmp.path(), &Settings::default());
    let e = svc.synthesize_pcm("hello", "kokoro:af_heart", 1.0).await.unwrap_err();
    let n = e.downcast_ref::<tts::NeedsComponent>().expect("NeedsComponent");
    assert_eq!(n.id, "voice-en-kokoro");
    assert!(!svc.status().await.kokoro.installed);
}
