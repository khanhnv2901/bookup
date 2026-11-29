//! Chọn đúng giọng hệ thống theo tên/id (trước đây chọn theo ngôn ngữ nên David/Zira/Mark nghe như nhau).
//! Chỉ chạy trên Windows và cần ≥ 2 giọng cùng ngôn ngữ; không đủ thì bỏ qua.
#![cfg(windows)]

use bookup_core::settings::Settings;
use bookup_core::tts::{self, VieneuService};

#[tokio::test]
async fn giong_he_thong_chon_theo_ten_va_id() {
    let voices = tts::system_voices();
    let Some(first) = voices.first() else { return };
    let Some(second) = voices.iter().find(|v| v.lang == first.lang && v.name != first.name) else {
        eprintln!("bỏ qua: máy chỉ có một giọng {}", first.lang);
        return;
    };
    assert!(!first.id.is_empty());
    let s = Settings::default();
    let tmp = tempfile::tempdir().unwrap();
    let svc = VieneuService::new(tmp.path(), &s);
    let say = |v: String| {
        let (s, svc) = (&s, &svc);
        async move { tts::synthesize(s, svc, "Hello world, this is a voice test.", &v, None).await.unwrap().bytes }
    };
    let a = say(first.name.clone()).await;
    let b = say(second.name.clone()).await;
    assert!(a != b, "{} và {} phải cho âm thanh khác nhau", first.name, second.name);
    // Gọi bằng id phải ra đúng giọng đó.
    assert!(say(second.id.clone()).await == b, "khớp theo id");
}
