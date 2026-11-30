//! Đọc từ link: lấy bài báo / truyện chữ từ một đường link và biến thành [`Book`] (docs/WEB-IMPORT.md).
//!
//! - [`preview`]: xem trước (tiêu đề, 5 đoạn đầu, có chương sau / mục lục không, có bị chặn không).
//! - [`import`]: nhập bài đơn, một chuỗi chương, hoặc một khoảng mục lục.
//! - [`update`]: lấy tiếp chương mới cho sách web đã có.
//! - [`import_html`]: nhập từ HTML do người dùng tự mở trong cửa sổ "Mở trang trong app".

pub mod chain;
pub mod clean;
pub mod extract;
pub mod fetch;
pub mod sites;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use serde::Serialize;
use url::Url;

pub use fetch::{Fetcher, WebError};

use crate::import::{report, ProgressFn};
use crate::model::{Book, Chapter, WebSource};
use extract::{parse_page, Page};

const EPUB_MAX_BYTES: usize = 60 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Chỉ trang này (bài đơn, hoặc một chương).
    Single,
    /// Trang này rồi đi theo "chương sau", tối đa `max` chương.
    Chain { max: usize },
    /// Khoảng mục lục, đánh số từ 1, gồm cả hai đầu.
    Toc { from: usize, to: usize },
}

#[derive(Debug, Clone, Serialize)]
pub struct WebPreview {
    pub url: String,
    /// "article" | "serial" | "book"
    pub kind: String,
    pub title: String,
    pub site: Option<String>,
    pub author: Option<String>,
    pub lang: Option<String>,
    pub first_chapter_title: Option<String>,
    /// 5 đoạn đầu.
    pub paragraphs_preview: Vec<String>,
    pub has_next: bool,
    /// Số chương trong mục lục (nếu tìm được).
    pub toc_count: Option<usize>,
    /// Mục lục còn trang chưa đọc (số chương thật lớn hơn `toc_count`).
    pub toc_more: bool,
    /// Link người dùng dán là trang truyện / mục lục.
    pub is_toc: bool,
    /// Trang này đi đường EPUB (Gutenberg…).
    pub epub: bool,
    /// Lý do không đọc được (bị chặn, không tìm thấy nội dung…).
    pub blocked: Option<String>,
    /// UI nên đề nghị "Mở trang trong app".
    pub can_open_in_app: bool,
}

#[derive(Debug)]
pub struct Outcome {
    pub book: Book,
    /// Lý do dừng sớm (lỗi, robots, hủy…) — các chương đã lấy vẫn được giữ.
    pub notice: Option<String>,
    /// Số chương mới thêm (khi `update`).
    pub added: usize,
}

fn site_label(page: &Page, url: &Url) -> String {
    page.site_name
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| url.host_str().unwrap_or("").trim_start_matches("www.").to_string())
}

fn is_epub_url(u: &Url, content_type: &str) -> bool {
    content_type.contains("epub") || u.path().to_ascii_lowercase().ends_with(".epub") || u.path().contains(".epub.")
}

fn is_toc_page(p: &Page) -> bool {
    p.toc_links.len() >= 5 && p.char_count() < 3000
}

fn failure(msg: String, can_open: bool, url: &Url, page: Option<&Page>) -> WebPreview {
    WebPreview {
        url: url.to_string(),
        kind: "article".into(),
        title: page.map(|p| p.title.clone()).unwrap_or_default(),
        site: page.and_then(|p| p.site_name.clone()),
        author: None,
        lang: None,
        first_chapter_title: None,
        paragraphs_preview: Vec::new(),
        has_next: false,
        toc_count: None,
        toc_more: false,
        is_toc: false,
        epub: false,
        blocked: Some(msg),
        can_open_in_app: can_open,
    }
}

/// Tải trang đầu; báo tổng hợp (Báo Mới) thì đi theo link tới báo gốc.
async fn fetch_first(f: &Fetcher, url: &Url) -> Result<(Page, fetch::Fetched), WebError> {
    let fetched = f.get(url, false).await?;
    if is_epub_url(&fetched.url, &fetched.content_type) {
        return Ok((Page { url: Some(fetched.url.clone()), epub_url: Some(fetched.url.clone()), ..Default::default() }, fetched));
    }
    let page = parse_page(&fetched.text(), &fetched.url);
    if let Some(origin) = page.origin_url.clone() {
        let f2 = f.get(&origin, true).await?;
        let p2 = parse_page(&f2.text(), &f2.url);
        return Ok((p2, f2));
    }
    Ok((page, fetched))
}

pub async fn preview(f: &Fetcher, url: &str) -> Result<WebPreview, WebError> {
    let url = chain::normalize_url(url)?;
    let (page, fetched) = match fetch_first(f, &url).await {
        Ok(x) => x,
        Err(e) if e.can_open_in_app() && !matches!(e, WebError::NoContent) => {
            return Ok(failure(e.to_string(), true, &url, None))
        }
        Err(e) => return Err(e),
    };
    let final_url = fetched.url.clone();
    let site = Some(site_label(&page, &final_url));

    if let Some(epub) = page.epub_url.clone().filter(|_| page.site_kind.as_deref() == Some("book") || page.paragraphs.is_empty())
    {
        let mut p = failure(String::new(), false, &final_url, Some(&page));
        p.blocked = None;
        p.kind = "book".into();
        p.title = if page.title.is_empty() {
            epub.path_segments().and_then(|mut s| s.next_back()).unwrap_or("EPUB").to_string()
        } else {
            page.title.clone()
        };
        p.site = site;
        p.author = page.author.clone();
        p.epub = true;
        return Ok(p);
    }

    let is_toc = is_toc_page(&page);
    let mut first_title = page.chapter_title.clone();
    let mut paragraphs = page.paragraphs.clone();
    if is_toc {
        // Lấy chương đầu để xem trước.
        let first = &page.toc_links[0];
        match fetch_chapter_for_preview(f, &first.1).await {
            Ok(p) => {
                first_title = p.chapter_title.clone().or(Some(first.0.clone()));
                paragraphs = p.paragraphs;
            }
            Err(e) => return Ok(failure(e.to_string(), e.can_open_in_app(), &final_url, Some(&page))),
        }
    } else if !page.is_sufficient() {
        let e = WebError::NoContent;
        let mut msg = e.to_string();
        msg.push_str(" Trang có thể nạp nội dung bằng JavaScript hoặc cần đăng nhập.");
        return Ok(failure(msg, true, &final_url, Some(&page)));
    }

    // Mục lục
    let mut toc_count = None;
    let mut toc_more = false;
    if is_toc {
        if let Ok((all, more)) = chain::collect_toc(f, &page, 3).await {
            toc_count = Some(all.len());
            toc_more = more;
        }
    } else if let Some(tp) = page.toc_page.clone() {
        if let Ok(tf) = f.get(&tp, true).await {
            let toc_page = parse_page(&tf.text(), &tf.url);
            if let Ok((all, more)) = chain::collect_toc(f, &toc_page, 3).await {
                if !all.is_empty() {
                    toc_count = Some(all.len());
                    toc_more = more;
                }
            }
        }
    }

    let kind =
        if is_toc || page.next_url.is_some() || page.site_kind.as_deref() == Some("serial") { "serial" } else { "article" };
    Ok(WebPreview {
        url: final_url.to_string(),
        kind: kind.into(),
        title: page.title.clone(),
        site,
        author: page.author.clone(),
        lang: page.lang.clone(),
        first_chapter_title: first_title,
        paragraphs_preview: paragraphs.into_iter().take(5).collect(),
        has_next: page.next_url.is_some() || is_toc,
        toc_count,
        toc_more,
        is_toc,
        epub: false,
        blocked: None,
        can_open_in_app: false,
    })
}

async fn fetch_chapter_for_preview(f: &Fetcher, url: &Url) -> Result<Page, WebError> {
    let fetched = f.get(url, true).await?;
    let p = parse_page(&fetched.text(), &fetched.url);
    if p.paragraphs.is_empty() {
        return Err(WebError::NoContent);
    }
    Ok(p)
}

fn new_id(title: &str) -> String {
    let short = uuid::Uuid::new_v4().simple().to_string();
    format!("{}-{}", crate::text::slugify(title), &short[..6])
}

fn build_book(page: &Page, url: &Url, kind: &str, g: chain::Gathered, toc_url: Option<Url>) -> Book {
    let title = if page.title.trim().is_empty() { url.host_str().unwrap_or("Bài web").to_string() } else { page.title.clone() };
    let language =
        crate::text::detect_book_lang(g.chapters.iter().flat_map(|c| c.paragraphs.iter())).or_else(|| page.lang.clone());
    let mut chapters = g.chapters;
    if kind == "article" {
        if let Some(c) = chapters.first_mut() {
            c.title = title.clone();
        }
    }
    Book {
        id: new_id(&title),
        title,
        author: page.author.clone(),
        source_file: url.to_string(),
        format: "web".into(),
        imported_at: chrono::Local::now().to_rfc3339(),
        ocr_pages: 0,
        language,
        chapters,
        web: Some(WebSource {
            url: url.to_string(),
            kind: kind.into(),
            site: Some(site_label(page, url)),
            chapter_urls: g.urls,
            next_url: g.next_url.map(|u| u.to_string()),
            toc_url: toc_url.map(|u| u.to_string()),
            fetched_at: chrono::Local::now().to_rfc3339(),
        }),
    }
}

/// Nhập sách: EPUB tải về (Gutenberg…) hoặc trang chữ theo `mode`.
pub async fn import(f: &Fetcher, url: &str, mode: Mode, progress: ProgressFn<'_>) -> Result<Outcome, WebError> {
    let url = chain::normalize_url(url)?;
    report(progress, "web", 0, 1, "Đang tải trang…");
    let (page, fetched) = fetch_first(f, &url).await?;
    let page_url = fetched.url.clone();

    // Đường EPUB: trang sách (Gutenberg), link EPUB trực tiếp, hoặc AO3 khi lấy cả truyện.
    let epub_route = page.epub_url.is_some()
        && (page.site_kind.as_deref() == Some("book")
            || page.paragraphs.is_empty()
            || matches!(mode, Mode::Toc { .. }) && page.site_adapter.as_deref() == Some("ao3"));
    if epub_route {
        return import_epub(f, &page, &page_url, progress).await;
    }

    let is_toc = is_toc_page(&page);
    if !is_toc && (page.paragraphs.is_empty() || clean::looks_like_ui_text(&page.paragraphs)) {
        return Err(WebError::NoContent);
    }
    if !is_toc && !page.is_sufficient() && matches!(mode, Mode::Single) && page.next_url.is_none() {
        return Err(WebError::NoContent);
    }

    let mut visited: HashSet<String> = HashSet::new();
    let mut toc_url = if is_toc { Some(page_url.clone()) } else { page.toc_page.clone() };
    let g = match mode {
        Mode::Single if !is_toc => {
            chain::follow_next(f, Some(page.clone()), page_url.clone(), 1, 1, &mut visited, progress).await
        }
        Mode::Chain { max } if !is_toc => {
            chain::follow_next(f, Some(page.clone()), page_url.clone(), max, 1, &mut visited, progress).await
        }
        _ => {
            // Dựa trên mục lục.
            let toc = if is_toc {
                chain::collect_toc(f, &page, usize::MAX).await?.0
            } else if matches!(mode, Mode::Toc { .. }) {
                let tp = page
                    .toc_page
                    .clone()
                    .ok_or_else(|| WebError::Other("Không tìm thấy mục lục của truyện này. Hãy dán link trang truyện.".into()))?;
                let tf = f.get(&tp, true).await?;
                let tpage = parse_page(&tf.text(), &tf.url);
                toc_url = Some(tf.url.clone());
                chain::collect_toc(f, &tpage, usize::MAX).await?.0
            } else {
                Vec::new()
            };
            if toc.is_empty() {
                return Err(WebError::Other("Không tìm thấy mục lục của truyện này.".into()));
            }
            let (from, to) = match mode {
                Mode::Single => (1, 1),
                Mode::Chain { max } => (1, max.clamp(1, chain::HARD_MAX)),
                Mode::Toc { from, to } => (from.max(1), to.clamp(1, chain::HARD_MAX + from.max(1))),
            };
            let from = from.min(toc.len());
            let to = to.clamp(from, toc.len()).min(from + chain::HARD_MAX - 1);
            let items = &toc[from - 1..to];
            let mut g = chain::fetch_list(f, items, Some(&page), from, &mut visited, progress).await;
            if g.notice.is_none() {
                g.next_url = toc.get(to).map(|(_, u)| u.clone());
            }
            g
        }
    };
    if g.chapters.is_empty() {
        return Err(g.notice.as_deref().map(|n| WebError::Other(n.to_string())).unwrap_or(WebError::NoContent));
    }
    let kind = if is_toc || g.chapters.len() > 1 || page.next_url.is_some() || page.site_kind.as_deref() == Some("serial") {
        "serial"
    } else {
        "article"
    };
    let notice = g.notice.clone();
    let book = build_book(&page, &page_url, kind, g, toc_url);
    Ok(Outcome { book, notice, added: 0 })
}

async fn import_epub(f: &Fetcher, page: &Page, page_url: &Url, progress: ProgressFn<'_>) -> Result<Outcome, WebError> {
    let epub = page.epub_url.clone().ok_or(WebError::NoContent)?;
    report(progress, "web", 0, 1, "Đang tải EPUB…");
    let got = f.get_limit(&epub, false, EPUB_MAX_BYTES).await?;
    let dir = tempfile::tempdir().map_err(|e| WebError::Other(e.to_string()))?;
    let path = dir.path().join("book.epub");
    std::fs::write(&path, &got.bytes).map_err(|e| WebError::Other(e.to_string()))?;
    let ocr = crate::settings::OcrSettings::default();
    let mut book = crate::import::import_file(&path, &ocr, progress)
        .map_err(|e| WebError::Other(format!("Không đọc được EPUB tải về: {e}")))?;
    if !page.title.trim().is_empty() && (book.title.starts_with("book") || book.title.trim().is_empty()) {
        book.title = page.title.clone();
        book.id = new_id(&book.title);
    }
    if book.author.is_none() {
        book.author = page.author.clone();
    }
    book.format = "web".into();
    book.source_file = page_url.to_string();
    book.web = Some(WebSource {
        url: page_url.to_string(),
        kind: "book".into(),
        site: Some(site_label(page, page_url)),
        chapter_urls: Vec::new(),
        next_url: None,
        toc_url: None,
        fetched_at: chrono::Local::now().to_rfc3339(),
    });
    Ok(Outcome { book, notice: None, added: 0 })
}

/// Lấy tiếp chương mới cho sách web (`max` chương tối đa; mặc định [`chain::DEFAULT_MAX`]).
pub async fn update(f: &Fetcher, mut book: Book, max: Option<usize>, progress: ProgressFn<'_>) -> Result<Outcome, WebError> {
    let max = max.unwrap_or(chain::DEFAULT_MAX).clamp(1, chain::HARD_MAX);
    let web = book.web.clone().ok_or_else(|| WebError::Other("Sách này không nhập từ link.".into()))?;
    if web.kind != "serial" {
        return Err(WebError::Other("Chỉ truyện nhiều chương mới cập nhật được.".into()));
    }
    let mut visited: HashSet<String> =
        web.chapter_urls.iter().filter_map(|u| Url::parse(u).ok()).map(|u| chain::visit_key(&u)).collect();
    let first_new = book.chapters.len() + 1;

    let mut g = chain::Gathered::default();
    let mut used_toc = false;
    if let Some(toc_url) = web.toc_url.as_deref().and_then(|u| Url::parse(u).ok()) {
        let tf = f.get(&toc_url, false).await?;
        let tpage = parse_page(&tf.text(), &tf.url);
        let (toc, _) = chain::collect_toc(f, &tpage, usize::MAX).await?;
        if !toc.is_empty() {
            used_toc = true;
            let items: Vec<(String, Url)> =
                toc.into_iter().filter(|(_, u)| !visited.contains(&chain::visit_key(u))).take(max).collect();
            g = chain::fetch_list(f, &items, None, first_new, &mut visited, progress).await;
        }
    }
    if !used_toc {
        // Bắt đầu từ link chương sau đã lưu; chưa có thì mở lại chương cuối để tìm.
        let start = match web.next_url.as_deref().and_then(|u| Url::parse(u).ok()) {
            Some(u) => Some(u),
            None => match web.chapter_urls.last().and_then(|u| Url::parse(u).ok()) {
                Some(last) => {
                    let lf = f.get(&last, false).await?;
                    parse_page(&lf.text(), &lf.url).next_url
                }
                None => None,
            },
        };
        if let Some(start) = start {
            g = chain::follow_next(f, None, start, max, first_new, &mut visited, progress).await;
        }
    }

    let added = g.chapters.len();
    let notice = g.notice.clone();
    let mut w = web;
    if added > 0 {
        w.chapter_urls.extend(g.urls);
        book.chapters.extend(g.chapters);
    }
    if !used_toc {
        w.next_url = g.next_url.map(|u| u.to_string()).or(if added == 0 { w.next_url } else { None });
    }
    w.fetched_at = chrono::Local::now().to_rfc3339();
    book.web = Some(w);
    Ok(Outcome { book, notice, added })
}

/// Nhập từ HTML do người dùng tự mở trong cửa sổ "Mở trang trong app" (§6). Chỉ một trang.
/// `html` được coi là dữ liệu không tin cậy: chỉ giữ chữ.
pub fn import_html(url: &str, html: &str) -> Result<Outcome, WebError> {
    let url = chain::normalize_url(url)?;
    if html.len() > fetch::MAX_BYTES {
        return Err(WebError::TooLarge);
    }
    let page = parse_page(html, &url);
    if page.char_count() < 120 || clean::looks_like_ui_text(&page.paragraphs) {
        return Err(WebError::NoContent);
    }
    let kind = if page.next_url.is_some() || page.site_kind.as_deref() == Some("serial") { "serial" } else { "article" };
    let g = chain::Gathered {
        chapters: vec![Chapter { title: page.display_title().to_string(), paragraphs: page.paragraphs.clone() }],
        urls: vec![url.to_string()],
        next_url: page.next_url.clone(),
        notice: None,
    };
    let toc_url = page.toc_page.clone();
    Ok(Outcome { book: build_book(&page, &url, kind, g, toc_url), notice: None, added: 0 })
}

/// Thêm một chương từ HTML lấy trong cửa sổ web vào sách web đã có (người dùng "Lấy tiếp" từng chương).
pub fn append_html(mut book: Book, url: &str, html: &str) -> Result<Outcome, WebError> {
    let url = chain::normalize_url(url)?;
    if html.len() > fetch::MAX_BYTES {
        return Err(WebError::TooLarge);
    }
    let page = parse_page(html, &url);
    if page.paragraphs.is_empty() {
        return Err(WebError::NoContent);
    }
    let mut w = book.web.clone().ok_or_else(|| WebError::Other("Sách này không nhập từ link.".into()))?;
    if w.chapter_urls.iter().any(|u| Url::parse(u).ok().map(|x| chain::visit_key(&x)) == Some(chain::visit_key(&url))) {
        return Err(WebError::Other("Chương này đã có trong sách.".into()));
    }
    let n = book.chapters.len() + 1;
    let title = page.chapter_title.clone().unwrap_or_else(|| format!("Chương {n}"));
    book.chapters.push(Chapter { title, paragraphs: page.paragraphs });
    w.chapter_urls.push(url.to_string());
    w.next_url = page.next_url.map(|u| u.to_string());
    w.fetched_at = chrono::Local::now().to_rfc3339();
    book.web = Some(w);
    Ok(Outcome { book, notice: None, added: 1 })
}
