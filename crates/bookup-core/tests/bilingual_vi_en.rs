//! Dịch hai chiều đầu-cuối với provider `fake`: sách tiếng Việt → bản `en` → xuất song ngữ; nhiều bản dịch song song.

use bookup_core::export;
use bookup_core::library::Library;
use bookup_core::model::{resolve_content, Book, Chapter, ContentMode};
use bookup_core::settings::Settings;
use bookup_core::translate::{self, Translator};
use std::io::Read;
use std::sync::atomic::AtomicBool;

fn vi_book() -> Book {
    Book {
        id: "truyen-kieu-1".into(),
        title: "Truyện ngắn".into(),
        author: Some("Nguyễn Du".into()),
        source_file: "x.txt".into(),
        format: "txt".into(),
        imported_at: "2026-01-01T00:00:00+07:00".into(),
        ocr_pages: 0,
        language: Some("vi".into()),
        web: None,
        chapters: vec![
            Chapter {
                title: "Chương một".into(),
                paragraphs: vec!["Trời đã sang thu, gió heo may thổi về.".into(), "Hà Nội vắng lặng vào buổi sớm.".into()],
            },
            Chapter { title: "Chương hai".into(), paragraphs: vec!["Cô bé ngồi bên cửa sổ đọc sách.".into()] },
        ],
    }
}

fn read_zip(path: &std::path::Path, name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[tokio::test]
async fn sach_viet_dich_sang_anh_roi_xuat_song_ngu() {
    std::env::set_var(translate::FAKE_ENV, "1");
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    let book = vi_book();
    lib.save_book(&book).unwrap();
    let settings = Settings { translator: "fake".into(), ..Settings::default() };

    // Quy tắc mặc định: sách Việt → en; có thể ghi đè riêng cho từng cuốn.
    assert_eq!(lib.target_for(&book, &settings), "en");
    assert_eq!(lib.meta(&book).target_lang, "en");

    let cancel = AtomicBool::new(false);
    let translate_to = |lang: &str| {
        let translator = Translator::from_settings(&settings).unwrap().with_langs(book.detect_language().as_deref(), lang);
        let lib = &lib;
        let book = &book;
        let cancel = &cancel;
        let lang = lang.to_string();
        async move {
            let mut tr = lib.load_translation(book, &lang);
            for c in 0..book.chapters.len() {
                translate::translate_chapter(lib, book, &mut tr, c, &translator, cancel, &|_, _| {}).await.unwrap();
            }
            tr
        }
    };
    let en = translate_to("en").await;
    assert_eq!(en.lang, "en");
    assert_eq!(en.chapter_titles[0].as_deref(), Some("[en] Chương một"));
    assert_eq!(en.translated_count(), book.paragraph_count());

    // Nhiều bản dịch song song: dịch thêm sang fr, hai file độc lập, % theo từng ngôn ngữ.
    let fr = translate_to("fr").await;
    assert_eq!(fr.chapters[0][0].as_deref(), Some("[fr] Trời đã sang thu, gió heo may thổi về."));
    let meta = lib.meta(&book);
    let mut langs: Vec<_> = meta.translations.to_vec();
    langs.sort();
    assert_eq!(langs, vec![("en".to_string(), 100), ("fr".to_string(), 100)]);
    assert!(lib.load_translation(&book, "en").chapters[0][0].as_deref().unwrap().starts_with("[en] "));

    // Đổi đích riêng cho sách rồi đổi lại.
    lib.set_book_target(&book.id, Some("fr")).unwrap();
    assert_eq!(lib.target_for(&book, &settings), "fr");
    lib.set_book_target(&book.id, None).unwrap();
    assert_eq!(lib.target_for(&book, &settings), "en");

    // Xuất song ngữ Việt–Anh: gốc rồi bản dịch, `lang` = tiếng Việt (ngôn ngữ sách).
    let all = resolve_content(&book, Some(&en), ContentMode::Bilingual);
    assert_eq!(all[0].paragraphs[0], "Trời đã sang thu, gió heo may thổi về.");
    assert_eq!(all[0].paragraphs[1], "[en] Trời đã sang thu, gió heo may thổi về.");
    let bi = dir.path().join("bi.epub");
    export::export(&book, Some(&en), ContentMode::Bilingual, "epub", &bi).unwrap();
    assert!(read_zip(&bi, "OEBPS/ch0001.xhtml").contains("[en] Hà Nội vắng lặng"));
    assert!(read_zip(&bi, "OEBPS/content.opf").contains("<dc:language>vi</dc:language>"));

    // Xuất bản tiếng Anh: `lang` = en, mục lục tiếng Anh.
    let out = dir.path().join("en.epub");
    export::export(&book, Some(&en), ContentMode::Translated, "epub", &out).unwrap();
    assert!(read_zip(&out, "OEBPS/content.opf").contains("<dc:language>en</dc:language>"));
    assert!(read_zip(&out, "OEBPS/ch0001.xhtml").contains("xml:lang=\"en\""));
    assert!(read_zip(&out, "OEBPS/nav.xhtml").contains("Contents"));
    let html = dir.path().join("en.html");
    export::export(&book, Some(&en), ContentMode::Translated, "html", &html).unwrap();
    assert!(std::fs::read_to_string(&html).unwrap().contains("<html lang=\"en\">"));
    // Định dạng ngụy trang dùng đúng nội dung bản en.
    let csv = dir.path().join("x.csv");
    export::export(&book, Some(&en), ContentMode::Translated, "csv", &csv).unwrap();
    assert!(std::fs::read_to_string(&csv).unwrap().contains("[en] Cô bé ngồi"));
    // Bản gốc: lang tiếng Việt.
    let orig = dir.path().join("orig.epub");
    export::export(&book, None, ContentMode::Original, "epub", &orig).unwrap();
    assert!(read_zip(&orig, "OEBPS/content.opf").contains("<dc:language>vi</dc:language>"));
}

#[test]
fn prompt_noi_ro_chieu_dich() {
    let p = translate::system_prompt(Some("vi"), "en");
    assert!(p.contains("from Vietnamese into natural, fluent English"), "{p}");
    assert!(p.contains("diacritics") && p.contains("phonetic"));
    let p = translate::system_prompt(Some("en"), "vi");
    assert!(p.contains("from English into natural, fluent Vietnamese"));
    assert!(!p.contains("diacritics"));
    assert!(translate::system_prompt(None, "vi").contains("detect the source language"));
    assert_eq!(translate::google_code("zh"), "zh-CN");
    assert_eq!(translate::google_code("en-US"), "en");
}
