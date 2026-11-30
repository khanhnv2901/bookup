//! Test không cần mạng: HTML mẫu (fixtures/) + server HTTP cục bộ trong test.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use url::Url;

use super::extract::parse_page;
use super::*;

fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

fn has_junk(p: &[String]) -> bool {
    p.iter().any(|x| {
        x.contains("Báo lỗi")
            || x.contains("Bạn đang đọc")
            || x.contains("Nguồn:")
            || x.contains("Chương trước")
            || x.contains("QUẢNG CÁO")
            || x.contains("Đọc truyện online")
            || x.contains("Stolen from")
    })
}

// ---------- fixtures: bộ trích chung ----------

#[test]
fn generic_article() {
    let p = parse_page(include_str!("fixtures/article_generic.html"), &u("https://baothu.vn/the-gioi/con-ngo-nho-1.html"));
    assert_eq!(p.title, "Con ngõ nhỏ và người lạ");
    assert_eq!(p.author.as_deref(), Some("Nguyễn Văn Thử"));
    assert_eq!(p.site_name.as_deref(), Some("Báo Thử Nghiệm"));
    assert_eq!(p.published.as_deref(), Some("2026-11-01T08:00:00+07:00"));
    assert_eq!(p.lang.as_deref(), Some("vi"));
    assert!(p.is_sufficient(), "{:?}", p.paragraphs);
    assert_eq!(p.paragraphs.len(), 5, "{:?}", p.paragraphs);
    assert!(p.paragraphs[0].starts_with("Buổi sáng hôm ấy"));
    assert!(!has_junk(&p.paragraphs), "{:?}", p.paragraphs);
    assert!(p.next_url.is_none());
}

#[test]
fn br_separated_chapter_without_adapter() {
    let p = parse_page(include_str!("fixtures/brsep.html"), &u("https://truyenthu.vn/truyen/x/chuong-3/"));
    assert_eq!(p.chapter_title.as_deref(), Some("Chương 3: Người lạ"));
    assert_eq!(p.paragraphs.len(), 5, "{:?}", p.paragraphs);
    assert!(!has_junk(&p.paragraphs), "{:?}", p.paragraphs);
    assert_eq!(p.next_url.as_ref().map(|x| x.path()), Some("/truyen/x/chuong-4/"));
}

// ---------- fixtures: bộ chuyển ----------

#[test]
fn truyenfull_adapter() {
    let p = parse_page(include_str!("fixtures/truyenfull_chapter.html"), &u("https://truyenfull.vn/thu-nghiem-truyen/chuong-3/"));
    assert_eq!(p.site_adapter.as_deref(), Some("truyenfull"));
    assert_eq!(p.title, "Thử Nghiệm Truyện");
    assert_eq!(p.chapter_title.as_deref(), Some("Chương 3: Người lạ"));
    assert_eq!(p.paragraphs.len(), 5, "{:?}", p.paragraphs);
    assert!(!has_junk(&p.paragraphs), "{:?}", p.paragraphs);
    assert_eq!(p.next_url.as_ref().map(|x| x.path()), Some("/thu-nghiem-truyen/chuong-4/"));

    let t = parse_page(include_str!("fixtures/truyenfull_toc.html"), &u("https://truyenfull.vn/thu-nghiem-truyen/"));
    assert_eq!(t.toc_links.len(), 12);
    assert_eq!(t.toc_links[0].1.path(), "/thu-nghiem-truyen/chuong-1/");
    assert_eq!(t.toc_next_page.as_ref().map(|x| x.path()), Some("/thu-nghiem-truyen/trang-3/"));
    assert_eq!(t.author.as_deref(), Some("Tác Giả A"));
    assert!(extract_is_toc(&t));
}

fn extract_is_toc(p: &extract::Page) -> bool {
    p.toc_links.len() >= 5 && p.char_count() < 3000
}

#[test]
fn royalroad_adapter() {
    let p = parse_page(
        include_str!("fixtures/royalroad_chapter.html"),
        &u("https://www.royalroad.com/fiction/1/the-quay/chapter/13/chapter-3"),
    );
    assert_eq!(p.site_adapter.as_deref(), Some("royalroad"));
    assert_eq!(p.paragraphs.len(), 5, "{:?}", p.paragraphs);
    assert!(!has_junk(&p.paragraphs), "{:?}", p.paragraphs);
    assert_eq!(p.chapter_title.as_deref(), Some("Chapter 3: The Quay"));
    assert_eq!(p.title, "The Quay Chronicle");
    assert_eq!(p.next_url.as_ref().map(|x| x.path()), Some("/fiction/1/the-quay/chapter/14/chapter-4"));
    assert_eq!(p.lang.as_deref(), Some("en"));

    let f = parse_page(include_str!("fixtures/royalroad_fiction.html"), &u("https://www.royalroad.com/fiction/1/the-quay"));
    assert_eq!(f.toc_links.len(), 8);
    assert_eq!(f.author.as_deref(), Some("Test Author"));
}

#[test]
fn scribblehub_adapter() {
    let p = parse_page(
        include_str!("fixtures/scribblehub_chapter.html"),
        &u("https://www.scribblehub.com/read/9-harbor-lights/chapter/3/"),
    );
    assert_eq!(p.site_adapter.as_deref(), Some("scribblehub"));
    assert_eq!(p.title, "Harbor Lights");
    assert_eq!(p.chapter_title.as_deref(), Some("Chapter 3: The Quay"));
    assert_eq!(p.paragraphs.len(), 5);
    assert_eq!(p.next_url.as_ref().map(|x| x.path()), Some("/read/9-harbor-lights/chapter/4/"));
}

#[test]
fn ao3_adapter_and_epub_link() {
    let p = parse_page(include_str!("fixtures/ao3_chapter.html"), &u("https://archiveofourown.org/works/55/chapters/101"));
    assert_eq!(p.site_adapter.as_deref(), Some("ao3"));
    assert_eq!(p.title, "Test Work");
    assert_eq!(p.author.as_deref(), Some("Test Author"));
    assert_eq!(p.paragraphs.len(), 5, "{:?}", p.paragraphs);
    assert_eq!(p.next_url.as_ref().map(|x| x.path()), Some("/works/55/chapters/102"));
    assert!(p.epub_url.as_ref().is_some_and(|e| e.path() == "/downloads/55/Test_Work.epub"));
}

#[test]
fn gutenberg_epub_link() {
    let p = parse_page(include_str!("fixtures/gutenberg_ebook.html"), &u("https://www.gutenberg.org/ebooks/77"));
    assert_eq!(p.site_adapter.as_deref(), Some("gutenberg"));
    assert_eq!(p.title, "The Test Book");
    assert_eq!(p.author.as_deref(), Some("Anon"));
    assert_eq!(p.epub_url.as_ref().map(|e| e.path()), Some("/ebooks/77.epub.noimages"));
}

#[test]
fn news_adapters() {
    for (file, host, title, sapo) in [
        (include_str!("fixtures/vnexpress.html"), "vnexpress.net", "Giá vàng tăng mạnh phiên sáng", "Sapo: giá vàng"),
        (include_str!("fixtures/dantri.html"), "dantri.com.vn", "Học sinh đoạt giải toán quốc tế", "Sapo của Dân trí"),
        (include_str!("fixtures/tuoitre.html"), "tuoitre.vn", "Cầu mới thông xe dịp cuối năm", "Sapo Tuổi Trẻ"),
        (include_str!("fixtures/thanhnien.html"), "thanhnien.vn", "Mùa lúa chín ở miền Tây", "Sapo Thanh Niên"),
        (include_str!("fixtures/vietnamnet.html"), "vietnamnet.vn", "Thị trường sách trực tuyến sôi động", "Sapo VietNamNet"),
    ] {
        let p = parse_page(file, &u(&format!("https://{host}/bai-viet-123.html")));
        assert!(p.site_adapter.is_some(), "{host}");
        assert_eq!(p.chapter_title.as_deref(), Some(title), "{host}");
        assert!(p.paragraphs[0].starts_with(sapo), "{host}: {:?}", p.paragraphs);
        assert_eq!(p.paragraphs.len(), 6, "{host}: {:?}", p.paragraphs);
        assert!(!p.paragraphs.iter().any(|x| x.contains("Tin liên quan") || x == title), "{host}");
        assert!(p.is_sufficient(), "{host}");
    }
}

#[test]
fn vnexpress_video_page_is_not_a_book() {
    // Trang video: bộ chuyển không khớp, bộ chung chỉ thấy chữ giao diện → phải coi là trích thất bại.
    let p = parse_page(include_str!("fixtures/vnexpress_video.html"), &u("https://vnexpress.net/tong-bi-thu-5150528.html"));
    assert!(!p.is_sufficient(), "{:?}", p.paragraphs);
    assert!(import_html("https://vnexpress.net/x.html", include_str!("fixtures/vnexpress_video.html")).is_err());
}

#[test]
fn tuoitre_trailing_junk_removed() {
    let p = parse_page(include_str!("fixtures/tuoitre_tail.html"), &u("https://tuoitre.vn/cau-moi-2026.htm"));
    assert_eq!(p.paragraphs.len(), 3, "{:?}", p.paragraphs);
    assert!(!p.paragraphs.last().unwrap().contains("Đọc tiếp"));
}

#[tokio::test]
async fn ui_only_page_preview_offers_open_in_app() {
    let srv = serve(|_, _| ok(include_str!("fixtures/vnexpress_video.html")));
    let (f, _) = fast_fetcher();
    let p = preview(&f, &srv.url("/v")).await.unwrap();
    assert!(p.blocked.is_some() && p.can_open_in_app);
    assert!(import(&f, &srv.url("/v"), Mode::Single, NOP).await.is_err());
}

#[test]
fn baomoi_follows_origin() {
    let p = parse_page(include_str!("fixtures/baomoi.html"), &u("https://baomoi.com/tin-tong-hop-c1.epi"));
    assert_eq!(p.origin_url.as_ref().map(|x| x.as_str()), Some("https://baogoc.example.vn/bai-1"));
}

#[test]
fn wrong_selector_falls_back_to_generic() {
    // Trang truyenfull đổi giao diện: không còn #chapter-c → bộ trích chung vẫn lấy được thân bài.
    let html = include_str!("fixtures/article_generic.html");
    let p = parse_page(html, &u("https://truyenfull.vn/x/chuong-1/"));
    assert_eq!(p.site_adapter.as_deref(), Some("truyenfull"));
    assert!(p.paragraphs.len() >= 4, "{:?}", p.paragraphs);
}

// ---------- server cục bộ ----------

struct Resp {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

fn ok(body: impl Into<Vec<u8>>) -> Resp {
    Resp { status: 200, headers: vec![("Content-Type", "text/html; charset=utf-8".into())], body: body.into() }
}

struct Srv {
    base: String,
    hits: Arc<Mutex<Vec<(String, Instant)>>>,
    server: Arc<tiny_http::Server>,
}

impl Srv {
    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }
    fn count(&self, path: &str) -> usize {
        self.hits.lock().unwrap().iter().filter(|(p, _)| p == path).count()
    }
    fn paths(&self) -> Vec<String> {
        self.hits.lock().unwrap().iter().map(|(p, _)| p.clone()).collect()
    }
}

impl Drop for Srv {
    fn drop(&mut self) {
        self.server.unblock();
    }
}

fn serve(handler: impl Fn(&str, usize) -> Resp + Send + 'static) -> Srv {
    let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
    let port = server.server_addr().to_ip().unwrap().port();
    let hits: Arc<Mutex<Vec<(String, Instant)>>> = Arc::new(Mutex::new(Vec::new()));
    let (s2, h2) = (server.clone(), hits.clone());
    std::thread::spawn(move || {
        for req in s2.incoming_requests() {
            let path = req.url().to_string();
            let n = {
                let mut h = h2.lock().unwrap();
                h.push((path.clone(), Instant::now()));
                h.iter().filter(|(p, _)| *p == path).count()
            };
            let r = handler(&path, n);
            let mut resp = tiny_http::Response::from_data(r.body).with_status_code(r.status);
            for (k, v) in r.headers {
                resp.add_header(tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap());
            }
            let _ = req.respond(resp);
        }
    });
    Srv { base: format!("http://127.0.0.1:{port}"), hits, server }
}

fn chapter_page(n: usize, has_next: bool) -> String {
    let paras: String = (1..=5)
        .map(|i| format!("<p>Đây là đoạn {i} của chương {n}, được viết đủ dài để bộ trích nội dung nhận ra thân bài và không nhầm với phần điều hướng của trang.</p>"))
        .collect();
    let next = if has_next { format!(r#"<a id="next_chap" href="/c/{}">Chương sau</a>"#, n + 1) } else { String::new() };
    format!(
        r#"<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>Chương {n} - Truyện Thử</title></head><body><h1>Chương {n}: Tên {n}</h1><article>{paras}</article><a href="/c/{}">Chương trước</a>{next}</body></html>"#,
        n.saturating_sub(1).max(1)
    )
}

fn fast_fetcher() -> (Fetcher, Arc<AtomicBool>) {
    let cancel = Arc::new(AtomicBool::new(false));
    let mut f = Fetcher::new(cancel.clone()).allow_local(true);
    f.min_gap = Duration::from_millis(60);
    f.jitter = Duration::ZERO;
    f.retry_cap = Duration::from_millis(150);
    (f, cancel)
}

const NOP: ProgressFn<'static> = &|_| {};

fn chain_server(max: Arc<AtomicUsize>) -> Srv {
    serve(move |path, _| {
        if let Some(n) = path.strip_prefix("/c/").and_then(|s| s.parse::<usize>().ok()) {
            if n >= 1 && n <= max.load(Ordering::SeqCst) {
                return ok(chapter_page(n, n < max.load(Ordering::SeqCst)));
            }
        }
        Resp { status: 404, headers: vec![], body: b"no".to_vec() }
    })
}

#[tokio::test]
async fn chain_rate_limit_and_max() {
    let srv = chain_server(Arc::new(AtomicUsize::new(10)));
    let (f, _) = fast_fetcher();
    let out = import(&f, &srv.url("/c/1"), Mode::Chain { max: 4 }, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 4);
    assert_eq!(out.book.chapters[0].title, "Chương 1: Tên 1");
    let w = out.book.web.as_ref().unwrap();
    assert_eq!(w.kind, "serial");
    assert_eq!(w.chapter_urls.len(), 4);
    assert!(w.next_url.as_deref().unwrap().ends_with("/c/5"));
    assert_eq!(out.book.format, "web");
    // Giãn cách giữa các request chương (trừ trang đầu).
    let hits = srv.hits.lock().unwrap().clone();
    let chap: Vec<&(String, Instant)> = hits.iter().filter(|(p, _)| p.starts_with("/c/")).collect();
    assert_eq!(chap.len(), 4, "{:?}", srv.paths());
    for pair in chap.windows(2).skip(1) {
        assert!(pair[1].1.duration_since(pair[0].1) >= Duration::from_millis(50), "request quá sát nhau");
    }
}

#[tokio::test]
async fn chain_stops_at_end_and_loop() {
    // Chương 3 trỏ ngược về chương 1: không được lặp vòng.
    let srv = serve(|path, _| match path {
        "/c/1" => ok(chapter_page(1, true)),
        "/c/2" => ok(chapter_page(2, true)),
        "/c/3" => ok(chapter_page(3, true).replace("/c/4", "/c/1")),
        _ => Resp { status: 404, headers: vec![], body: vec![] },
    });
    let (f, _) = fast_fetcher();
    let out = import(&f, &srv.url("/c/1"), Mode::Chain { max: 50 }, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 3);
    assert_eq!(srv.count("/c/1"), 1);
}

#[tokio::test]
async fn robots_disallow_stops_chain() {
    let srv = serve(|path, _| match path {
        "/robots.txt" => ok("User-agent: *\nDisallow: /c/3\n"),
        p => match p.strip_prefix("/c/").and_then(|s| s.parse::<usize>().ok()) {
            Some(n) if n < 8 => ok(chapter_page(n, true)),
            _ => Resp { status: 404, headers: vec![], body: vec![] },
        },
    });
    let (f, _) = fast_fetcher();
    let out = import(&f, &srv.url("/c/1"), Mode::Chain { max: 10 }, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 2);
    assert!(out.notice.as_deref().unwrap().contains("robots.txt"), "{:?}", out.notice);
    assert_eq!(srv.count("/c/3"), 0, "không được tải đường dẫn bị cấm");
}

#[tokio::test]
async fn cancel_midway_keeps_chapters() {
    let srv = chain_server(Arc::new(AtomicUsize::new(10)));
    let (f, cancel) = fast_fetcher();
    let c2 = cancel.clone();
    let progress = move |p: crate::import::ImportProgress| {
        if p.current >= 2 {
            c2.store(true, Ordering::SeqCst);
        }
    };
    let out = import(&f, &srv.url("/c/1"), Mode::Chain { max: 10 }, &progress).await.unwrap();
    assert!(out.book.chapters.len() >= 2 && out.book.chapters.len() < 10, "{}", out.book.chapters.len());
    assert!(out.notice.as_deref().unwrap().contains("dừng"), "{:?}", out.notice);
}

#[tokio::test]
async fn retry_after_429() {
    let srv = serve(|path, n| match path {
        "/c/1" => ok(chapter_page(1, true)),
        "/c/2" if n == 1 => Resp { status: 429, headers: vec![("Retry-After", "1".into())], body: b"slow down".to_vec() },
        "/c/2" => ok(chapter_page(2, false)),
        _ => Resp { status: 404, headers: vec![], body: vec![] },
    });
    let (mut f, _) = fast_fetcher();
    f.retry_cap = Duration::from_secs(2);
    let t = Instant::now();
    let out = import(&f, &srv.url("/c/1"), Mode::Chain { max: 5 }, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 2);
    assert_eq!(srv.count("/c/2"), 2, "phải thử lại sau 429");
    assert!(t.elapsed() >= Duration::from_millis(900), "phải chờ theo Retry-After");
}

#[tokio::test]
async fn huge_retry_after_gives_up() {
    let srv = serve(|_, _| Resp { status: 503, headers: vec![("Retry-After", "21600".into())], body: b"maintenance".to_vec() });
    let (f, _) = fast_fetcher();
    let t = Instant::now();
    let e = f.get(&u(&srv.url("/x")), false).await.unwrap_err();
    assert_eq!(e, WebError::Status(503));
    assert_eq!(srv.count("/x"), 1);
    assert!(t.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn blocked_page_reports_open_in_app() {
    let srv = serve(|_, _| Resp {
        status: 403,
        headers: vec![("Content-Type", "text/html".into())],
        body: b"<title>Just a moment...</title><div id=cf-chl>x</div>".to_vec(),
    });
    let (f, _) = fast_fetcher();
    let p = preview(&f, &srv.url("/x")).await.unwrap();
    assert!(p.blocked.as_deref().unwrap().contains("Mở trang trong app"));
    assert!(p.can_open_in_app);
    let e = import(&f, &srv.url("/x"), Mode::Single, NOP).await.unwrap_err();
    assert!(matches!(e, WebError::Blocked(_)));
}

#[tokio::test]
async fn js_only_page_is_no_content() {
    let srv = serve(|_, _| {
        ok(r#"<html><head><title>App</title></head><body><div id="root"></div><script>render()</script></body></html>"#)
    });
    let (f, _) = fast_fetcher();
    let p = preview(&f, &srv.url("/x")).await.unwrap();
    assert!(p.blocked.as_deref().unwrap().contains("Không tìm thấy nội dung chính"));
    assert!(p.can_open_in_app);
}

#[tokio::test]
async fn toc_under_ten_links_not_recognised() {
    let srv = serve(|path, _| {
        let list = |range: std::ops::RangeInclusive<usize>, next: Option<&str>| {
            let links: String = range.map(|i| format!(r#"<li><a href="/t/chuong-{i}">Chương {i}</a></li>"#)).collect();
            let nx = next.map(|n| format!(r#"<a class="pg-next" href="{n}">Trang sau</a>"#)).unwrap_or_default();
            ok(format!("<html><head><title>Truyện Thử</title></head><body><h1>Truyện Thử</h1><ul>{links}</ul>{nx}</body></html>"))
        };
        match path {
            "/t/" => list(1..=6, None),
            p => match p.strip_prefix("/t/chuong-").and_then(|s| s.parse::<usize>().ok()) {
                Some(n) => ok(chapter_page(n, false)),
                None => Resp { status: 404, headers: vec![], body: vec![] },
            },
        }
    });
    // Mục lục < 10 link và không có bộ chuyển: bộ chung không nhận → báo lỗi rõ ràng.
    let (f, _) = fast_fetcher();
    let e = import(&f, &srv.url("/t/"), Mode::Toc { from: 2, to: 4 }, NOP).await;
    assert!(e.is_err());
}

#[tokio::test]
async fn toc_range_generic_twelve_links() {
    let srv = serve(|path, _| match path {
        "/t/" => {
            let links: String = (1..=12).map(|i| format!(r#"<li><a href="/t/chuong-{i}">Chương {i}</a></li>"#)).collect();
            ok(format!("<html><head><title>Truyện Thử</title></head><body><h1>Truyện Thử</h1><ul>{links}</ul></body></html>"))
        }
        p => match p.strip_prefix("/t/chuong-").and_then(|s| s.parse::<usize>().ok()) {
            Some(n) => ok(chapter_page(n, false)),
            None => Resp { status: 404, headers: vec![], body: vec![] },
        },
    });
    let (f, _) = fast_fetcher();
    let pv = preview(&f, &srv.url("/t/")).await.unwrap();
    assert!(pv.is_toc);
    assert_eq!(pv.toc_count, Some(12));
    assert_eq!(pv.first_chapter_title.as_deref(), Some("Chương 1: Tên 1"));
    let out = import(&f, &srv.url("/t/"), Mode::Toc { from: 3, to: 5 }, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 3);
    assert_eq!(out.book.chapters[0].title, "Chương 3: Tên 3");
    let w = out.book.web.unwrap();
    assert_eq!(w.toc_url.as_deref(), Some(srv.url("/t/").as_str()));
    // Cập nhật theo mục lục: chương 6.. chưa có → lấy tiếp.
    let book = Book { web: Some(w), ..out.book };
    let up = update(&f, book, Some(2), NOP).await.unwrap();
    assert_eq!(up.added, 2, "{:?}", up.notice);
    // chương 1, 2 chưa có trong sách nên được lấy trước (thứ tự mục lục)
    assert_eq!(up.book.chapters.len(), 5);
}

#[tokio::test]
async fn update_finds_new_chapters_via_next_link() {
    let max = Arc::new(AtomicUsize::new(3));
    let srv = chain_server(max.clone());
    let (f, _) = fast_fetcher();
    let out = import(&f, &srv.url("/c/1"), Mode::Chain { max: 10 }, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 3);
    assert!(out.book.web.as_ref().unwrap().next_url.is_none());
    let none = update(&f, out.book.clone(), None, NOP).await.unwrap();
    assert_eq!(none.added, 0);
    max.store(6, Ordering::SeqCst);
    let up = update(&f, out.book, None, NOP).await.unwrap();
    assert_eq!(up.added, 3);
    assert_eq!(up.book.chapters.len(), 6);
    assert_eq!(up.book.chapters[5].title, "Chương 6: Tên 6");
    assert_eq!(up.book.web.as_ref().unwrap().chapter_urls.len(), 6);
}

#[tokio::test]
async fn single_article_and_preview() {
    let srv = serve(|_, _| ok(include_str!("fixtures/article_generic.html")));
    let (f, _) = fast_fetcher();
    let pv = preview(&f, &srv.url("/bai")).await.unwrap();
    assert_eq!(pv.kind, "article");
    assert_eq!(pv.title, "Con ngõ nhỏ và người lạ");
    assert_eq!(pv.paragraphs_preview.len(), 5);
    assert!(pv.blocked.is_none());
    let out = import(&f, &srv.url("/bai"), Mode::Single, NOP).await.unwrap();
    assert_eq!(out.book.chapters.len(), 1);
    assert_eq!(out.book.chapters[0].paragraphs.len(), 5);
    assert_eq!(out.book.language.as_deref(), Some("vi"));
    assert_eq!(out.book.web.as_ref().unwrap().kind, "article");
}

#[tokio::test]
async fn charset_windows_1258_served() {
    let html = include_str!("fixtures/article_generic.html").replace("charset=\"utf-8\"", "charset=\"windows-1258\"");
    let (bytes, _, _) = encoding_rs::WINDOWS_1258.encode(&html);
    let body = bytes.into_owned();
    let srv = serve(move |_, _| Resp { status: 200, headers: vec![("Content-Type", "text/html".into())], body: body.clone() });
    let (f, _) = fast_fetcher();
    let out = import(&f, &srv.url("/bai"), Mode::Single, NOP).await.unwrap();
    assert!(out.book.chapters[0].paragraphs[0].starts_with("Buổi sáng hôm ấy"), "{:?}", out.book.chapters[0].paragraphs);
}

#[tokio::test]
async fn redirect_to_internal_is_blocked() {
    let srv =
        serve(|_, _| Resp { status: 302, headers: vec![("Location", "http://169.254.169.254/latest".into())], body: vec![] });
    // allow_local cho phép server test, nhưng chuyển hướng cũng đi qua kiểm tra; ở chế độ bình thường đích nội bộ bị chặn.
    let f = Fetcher::new(Arc::new(AtomicBool::new(false))).allow_local(false);
    let e = f.get(&u(&srv.url("/x")), false).await.unwrap_err();
    assert!(matches!(e, WebError::InvalidUrl(_)), "{e:?}");
}

#[tokio::test]
async fn too_many_redirects_and_big_body() {
    let srv = serve(|p, _| {
        if p == "/big" {
            ok(vec![b'a'; 11 * 1024 * 1024])
        } else {
            Resp { status: 302, headers: vec![("Location", "/loop".into())], body: vec![] }
        }
    });
    let (f, _) = fast_fetcher();
    assert!(matches!(f.get(&u(&srv.url("/loop")), false).await.unwrap_err(), WebError::Network(_)));
    assert_eq!(f.get(&u(&srv.url("/big")), false).await.unwrap_err(), WebError::TooLarge);
}

fn tiny_epub() -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("mimetype", stored).unwrap();
        z.write_all(b"application/epub+zip").unwrap();
        z.start_file("META-INF/container.xml", o).unwrap();
        z.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        z.start_file("OEBPS/content.opf", o).unwrap();
        z.write_all(r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Sách Thử EPUB</dc:title><dc:creator>Tác Giả</dc:creator><dc:identifier id="id">x</dc:identifier></metadata><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#.as_bytes()).unwrap();
        z.start_file("OEBPS/c1.xhtml", o).unwrap();
        z.write_all("<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>c</title></head><body><h1>Chương Một</h1><p>Đoạn một của sách EPUB tải về từ link.</p><p>Đoạn hai của sách EPUB tải về từ link.</p></body></html>".as_bytes()).unwrap();
        z.finish().unwrap();
    }
    buf.into_inner()
}

#[tokio::test]
async fn direct_epub_link_goes_through_epub_importer() {
    let epub = tiny_epub();
    let srv = serve(move |_, _| Resp {
        status: 200,
        headers: vec![("Content-Type", "application/epub+zip".into())],
        body: epub.clone(),
    });
    let (f, _) = fast_fetcher();
    let pv = preview(&f, &srv.url("/ebooks/1.epub")).await.unwrap();
    assert!(pv.epub);
    let out = import(&f, &srv.url("/ebooks/1.epub"), Mode::Single, NOP).await.unwrap();
    assert_eq!(out.book.title, "Sách Thử EPUB");
    assert_eq!(out.book.format, "web");
    assert_eq!(out.book.web.as_ref().unwrap().kind, "book");
    assert!(out.book.paragraph_count() >= 2);
}

#[test]
fn import_html_from_user_opened_page() {
    let out = import_html("https://baothu.vn/bai-1", include_str!("fixtures/article_generic.html")).unwrap();
    assert_eq!(out.book.chapters[0].paragraphs.len(), 5);
    assert!(matches!(import_html("https://baothu.vn/x", "<html><body><p>ngắn</p></body></html>"), Err(WebError::NoContent)));
    let append = append_html(
        Book {
            web: Some(WebSource { url: "https://a.vn/c/1".into(), kind: "serial".into(), ..Default::default() }),
            ..out.book.clone()
        },
        "https://a.vn/c/2",
        &chapter_page(2, false),
    )
    .unwrap();
    assert_eq!(append.book.chapters.len(), 2);
}

#[test]
fn book_json_backward_compatible() {
    // Sách cũ (không có trường web) vẫn đọc được; sách không phải web không ghi trường web.
    let old =
        r#"{"id":"a-1","title":"T","author":null,"source_file":"x.pdf","format":"pdf","imported_at":"2026-01-01","chapters":[]}"#;
    let b: Book = serde_json::from_str(old).unwrap();
    assert!(b.web.is_none());
    assert!(!serde_json::to_string(&b).unwrap().contains("\"web\""));
    let with_web = Book { web: Some(WebSource { url: "https://a.vn".into(), ..Default::default() }), ..b };
    let back: Book = serde_json::from_str(&serde_json::to_string(&with_web).unwrap()).unwrap();
    assert_eq!(back.web.unwrap().url, "https://a.vn");
}

// ---------- mạng thật (chạy tay: cargo test -p bookup-core web:: -- --ignored) ----------

#[tokio::test]
#[ignore]
async fn live_vnexpress() {
    let f = Fetcher::new(Arc::new(AtomicBool::new(false)));
    let pv = preview(&f, "https://vnexpress.net/").await;
    println!("{pv:?}");
}

#[tokio::test]
#[ignore]
async fn live_gutenberg() {
    let f = Fetcher::new(Arc::new(AtomicBool::new(false)));
    let out = import(&f, "https://www.gutenberg.org/ebooks/1342", Mode::Single, NOP).await.unwrap();
    println!("{} — {} chương", out.book.title, out.book.chapters.len());
    assert!(out.book.chapters.len() > 5);
}

#[tokio::test]
#[ignore]
async fn live_royalroad() {
    let f = Fetcher::new(Arc::new(AtomicBool::new(false)));
    let out =
        import(&f, "https://www.royalroad.com/fiction/21220/mother-of-learning", Mode::Chain { max: 5 }, NOP).await.unwrap();
    println!("{} — {} chương; {:?}", out.book.title, out.book.chapters.len(), out.notice);
}
