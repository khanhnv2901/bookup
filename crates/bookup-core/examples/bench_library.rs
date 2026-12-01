//! Đo tốc độ mở thư viện / mở sách trên một thư viện giả.
//!
//! ```text
//! cargo run --release -p bookup-core --example bench_library -- <thư mục> gen    # tạo ~100 sách giả
//! cargo run --release -p bookup-core --example bench_library -- <thư mục> bench  # đo
//! ```
//! Chỉ dùng API có từ trước (list, find_web_book, load_book, load_translation, save_*) nên chạy được cả trước lẫn sau khi có `meta.json`.

use bookup_core::library::Library;
use bookup_core::model::{Book, Chapter, Translation, WebSource};
use std::time::Instant;

fn para(i: usize, len: usize) -> String {
    let base =
        format!("Đoạn {i}: Một buổi sáng đẹp trời, con mèo ngồi bên cửa sổ ngắm những chiếc lá rơi và nghĩ về chuyện đã qua. ");
    base.repeat(len / base.chars().count() + 1).chars().take(len).collect()
}

fn make(id: &str, chapters: usize, paras: usize, plen: usize, web: bool) -> Book {
    Book {
        id: id.into(),
        title: format!("Sách {id}"),
        author: Some("Tác giả".into()),
        source_file: String::new(),
        format: if web { "web".into() } else { "txt".into() },
        imported_at: "2026-01-01T00:00:00+07:00".into(),
        ocr_pages: 0,
        language: Some("vi".into()),
        chapters: (0..chapters)
            .map(|c| Chapter {
                title: format!("Chương {}", c + 1),
                paragraphs: (0..paras).map(|p| para(c * paras + p, plen)).collect(),
            })
            .collect(),
        web: web.then(|| WebSource {
            url: format!("https://truyen.example/{id}/"),
            kind: "serial".into(),
            site: Some("truyen.example".into()),
            chapter_urls: (0..chapters).map(|c| format!("https://truyen.example/{id}/chuong-{}", c + 1)).collect(),
            ..Default::default()
        }),
    }
}

fn translate(lib: &Library, b: &Book, frac: f32) {
    let mut t = Translation::empty_for(b, "en");
    for (ci, ch) in b.chapters.iter().enumerate() {
        if (ci as f32) < b.chapters.len() as f32 * frac {
            for (pi, p) in ch.paragraphs.iter().enumerate() {
                t.chapters[ci][pi] = Some(format!("[en] {p}"));
            }
        }
    }
    lib.save_translation(&b.id, &t).unwrap();
}

fn time<T>(label: &str, n: usize, mut f: impl FnMut() -> T) {
    let mut v: Vec<f64> = (0..n)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(f());
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("{label:<46} trung vị {:>9.1} ms   (min {:.1}, max {:.1}, {n} lần)", v[v.len() / 2], v[0], v[v.len() - 1]);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&args[1]);
    let lib = Library::open(&dir).unwrap();
    if args.get(2).map(String::as_str) == Some("gen") {
        // 80 sách thường (~300 KB), 12 truyện web dài (800 chương × 20 đoạn × 300 ký tự ≈ 5 MB),
        // 8 sách lớn có bản dịch nhiều MB (400 chương × 30 đoạn × 600 ký tự ≈ 7 MB, dịch 60–100%).
        for i in 0..80 {
            let b = make(&format!("small-{i:03}"), 20, 30, 400, false);
            lib.save_book(&b).unwrap();
            if i % 3 == 0 {
                translate(&lib, &b, 0.5);
            }
        }
        for i in 0..12 {
            let b = make(&format!("web-{i:03}"), 800, 20, 300, true);
            lib.save_book(&b).unwrap();
            if i % 2 == 0 {
                translate(&lib, &b, 0.3);
            }
        }
        for i in 0..8 {
            let b = make(&format!("big-{i:03}"), 400, 30, 600, false);
            lib.save_book(&b).unwrap();
            translate(&lib, &b, if i % 2 == 0 { 1.0 } else { 0.6 });
        }
        lib.save_progress("web-001", 10, 3).unwrap();
        println!("đã tạo {} sách tại {}", lib.list().unwrap().len(), dir.display());
        return;
    }
    let (dir_bytes, files) = {
        let (f, b) = bookup_core::library::dir_usage(&dir);
        (b, f)
    };
    println!("thư viện: {} sách, {} file, {:.1} MB", lib.list().unwrap().len(), files, dir_bytes as f64 / 1e6);
    time("list() — mở thư viện", 5, || lib.list().unwrap());
    time("find_web_book() — dán lại link đã nhập", 5, || lib.find_web_book("https://truyen.example/web-011/chuong-800"));
    time("load_book(web-003) + load_translation(en)", 5, || {
        let b = lib.load_book("web-003").unwrap();
        lib.load_translation(&b, "en")
    });
    time("load_book(big-000) + load_translation(en)", 5, || {
        let b = lib.load_book("big-000").unwrap();
        lib.load_translation(&b, "en")
    });
    // Mở sách theo đường cũ của UI: list_books + get_book + get_translation (+ load_book lần nữa cho target).
    time("mở sách big-000 (đường cũ: list + 3×load_book)", 5, || {
        let m = lib.list().unwrap();
        let b = lib.load_book("big-000").unwrap();
        let _ = lib.load_book("big-000").unwrap();
        let tr = lib.load_translation(&lib.load_book("big-000").unwrap(), "en");
        (m.len(), b.chapters.len(), tr.chapters.len())
    });
    let b = lib.load_book("big-000").unwrap();
    let tr = lib.load_translation(&b, "en");
    time("save_translation(big-000) — một lần lưu", 5, || lib.save_translation("big-000", &tr).unwrap());
}
