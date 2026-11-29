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
    assert!(voices.iter().any(|v| v.id == "Hải Đăng"), "{voices:?}");

    let s = Settings::default();
    // Gọi thẳng sidecar trước để lỗi (nếu có) không bị che bởi đường dự phòng giọng hệ thống.
    svc.synthesize_pcm("Xin chào", "Hải Đăng").await.expect("sidecar tổng hợp được");
    let a = tts::synthesize(&s, &svc, "Xin chào, đây là một câu tiếng Việt đủ dài để thử.", "Hải Đăng").await.unwrap();
    assert_eq!(a.mime, "audio/wav");
    let (rate, pcm) = audio::parse_wav(&a.bytes).expect("WAV hợp lệ");
    assert_eq!(rate, 24000);
    assert!(audio::pcm_seconds(pcm, rate) > 0.5);

    // Giọng không có ở model này → server dùng giọng mặc định thay vì lỗi (vd đổi sang Nano).
    let (pcm, _) = svc.synthesize_pcm("xin chào", "Không Có Giọng Này").await.unwrap();
    assert!(pcm.len() > 1000);

    // Cả chương → MP3, có báo tiến độ.
    let paras: Vec<String> = (0..3).map(|i| format!("Đoạn số {i}. Đây là nội dung thử nghiệm của sách nói.")).collect();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let long = tts::synthesize_long_with(&s, &svc, &paras, "Ngọc Lan", &|d, t| {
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
    let e = tts::synthesize_long_with(&s, &svc, &paras, "", &|d, _| d < 2).await.unwrap_err();
    assert!(format!("{e:#}").contains("hủy"), "{e:#}");

    // Nhân bản giọng (sidecar giả nhận mọi file).
    let wav = tmp.path().join("mau.wav");
    std::fs::write(&wav, audio::pcm_to_wav(&audio::silence(24000, 3000), 24000)).unwrap();
    svc.add_voice("Giọng của tôi", &wav).await.unwrap();
    let voices = svc.voices().await.unwrap();
    assert!(voices.iter().any(|v| v.id == "Giọng của tôi" && v.custom), "{voices:?}");

    // External: trỏ tới đúng sidecar đang chạy.
    let ext = Settings { vieneu_mode: "external".into(), vieneu_url: st.url.clone().unwrap(), ..Settings::default() };
    let svc2 = VieneuService::new(tmp.path(), &ext);
    assert!(svc2.status().await.running);
    assert!(svc2.synthesize_pcm("thử external", "Hải Đăng").await.unwrap().0.len() > 1000);

    svc.shutdown();
    assert!(!svc.status().await.running);
    // Sau shutdown, lần dùng sau tự khởi động lại.
    assert!(svc.synthesize_pcm("lại nào", "").await.is_ok());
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
    assert!(format!("{e:#}").contains("Cài VieNeu"), "{e:#}");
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
        let (pcm, rate) = svc.synthesize_pcm(text, voice).await.unwrap();
        let secs = audio::pcm_seconds(&pcm, rate);
        let took = t.elapsed().as_secs_f64();
        println!("'{text}' -> {secs:.2}s audio trong {took:.2}s (RTF {:.2})", took / secs);
        assert!(secs > 0.5);
    }
    svc.shutdown();
}
