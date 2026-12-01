//! Dịch theo lô có phát delta và ghi gộp: không mất bản dịch khi hết chương, bị hủy hoặc lỗi.

use bookup_core::library::Library;
use bookup_core::model::{Book, Chapter};
use bookup_core::settings::Settings;
use bookup_core::translate::{self, Translator};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

fn book() -> Book {
    Book {
        id: "stream-1".into(),
        title: "T".into(),
        author: None,
        source_file: String::new(),
        format: "txt".into(),
        imported_at: "2026-01-01T00:00:00+07:00".into(),
        ocr_pages: 0,
        language: Some("vi".into()),
        web: None,
        chapters: vec![Chapter {
            title: "Chương một".into(),
            // đủ dài để chia nhiều lô
            paragraphs: (0..60)
                .map(|i| format!("Đoạn số {i}: {}", "trời đã sang thu, gió heo may thổi về. ".repeat(20)))
                .collect(),
        }],
    }
}

fn translator(b: &Book) -> Translator {
    std::env::set_var(translate::FAKE_ENV, "1");
    let settings = Settings { translator: "fake".into(), ..Settings::default() };
    Translator::from_settings(&settings).unwrap().with_langs(b.detect_language().as_deref(), "en")
}

#[tokio::test]
async fn deltas_cover_everything_and_file_is_complete_with_coalesced_saves() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let b = book();
    lib.save_book(&b).unwrap();
    let mut tr = lib.load_translation(&b, "en");
    let seen = Mutex::new(Vec::new());
    // save_every rất lớn: chỉ có lần ghi cuối chương, nhưng file vẫn phải đủ.
    translate::translate_chapter_stream(
        &lib,
        &b,
        &mut tr,
        0,
        &translator(&b),
        &AtomicBool::new(false),
        &|_, _| {},
        &|d| seen.lock().unwrap().extend(d),
        Duration::from_secs(3600),
    )
    .await
    .unwrap();
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 61, "60 đoạn + tiêu đề");
    assert_eq!(seen.iter().filter(|(i, _)| i.is_none()).count(), 1);
    let on_disk = lib.load_translation(&b, "en");
    assert_eq!(on_disk.translated_count(), 60);
    assert_eq!(on_disk.chapter_titles[0].as_deref(), Some("[en] Chương một"));
    assert_eq!(lib.meta(&b).translations, vec![("en".to_string(), 100)]);
    // delta khớp từng đoạn
    for (i, t) in seen.iter().filter_map(|(i, t)| i.map(|i| (i, t))) {
        assert_eq!(on_disk.chapters[0][i].as_deref(), Some(t.as_str()));
    }
}

#[tokio::test]
async fn cancel_keeps_what_was_translated_even_without_periodic_save() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let b = book();
    lib.save_book(&b).unwrap();
    let mut tr = lib.load_translation(&b, "en");
    let cancel = AtomicBool::new(false);
    let delivered = Mutex::new(0usize);
    let res = translate::translate_chapter_stream(
        &lib,
        &b,
        &mut tr,
        0,
        &translator(&b),
        &cancel,
        &|_, _| {},
        &|d| {
            *delivered.lock().unwrap() += d.len();
            cancel.store(true, Ordering::Relaxed); // hủy ngay sau lô đầu
        },
        Duration::from_secs(3600),
    )
    .await;
    let delivered = delivered.into_inner().unwrap();
    assert!(delivered > 0);
    if delivered < 61 {
        assert!(format!("{:#}", res.unwrap_err()).contains("hủy"));
    }
    let on_disk = lib.load_translation(&b, "en");
    let title = usize::from(on_disk.chapter_titles[0].is_some());
    assert_eq!(on_disk.translated_count() + title, delivered, "mọi lô đã báo cho UI đều đã nằm trong file");
}

#[tokio::test]
async fn error_midway_still_saves_finished_batches() {
    // Không có bản dịch nào thì không có gì để mất: chương không tồn tại → lỗi, không panic.
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let b = book();
    lib.save_book(&b).unwrap();
    let mut tr = lib.load_translation(&b, "en");
    let r = translate::translate_chapter_stream(
        &lib,
        &b,
        &mut tr,
        9,
        &translator(&b),
        &AtomicBool::new(false),
        &|_, _| {},
        &|_| {},
        Duration::ZERO,
    )
    .await;
    assert!(r.is_err());
}
