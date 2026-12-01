//! Tìm chương sau, mục lục; lấy chuỗi chương có tiến độ, hủy, giãn cách (docs/WEB-IMPORT.md §3.2).

use std::collections::HashSet;

use dom_smoothie::dom_query::{Document, Matcher};
use regex::Regex;
use std::sync::LazyLock;
use url::Url;

use super::extract::{parse_page, Page};
use super::fetch::{Fetcher, WebError};
use super::sites::Site;
use crate::import::{report, ProgressFn};
use crate::model::Chapter;

pub const DEFAULT_MAX: usize = 300;
pub const HARD_MAX: usize = 2000;
/// Số trang mục lục tối đa đi theo (phòng mục lục vô hạn).
const MAX_TOC_PAGES: usize = 60;

pub fn normalize_url(s: &str) -> Result<Url, WebError> {
    let t = s.trim();
    let with_scheme = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let mut u = Url::parse(&with_scheme).map_err(|e| WebError::InvalidUrl(e.to_string()))?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err(WebError::InvalidUrl("chỉ hỗ trợ http và https".into()));
    }
    if u.host_str().is_none() {
        return Err(WebError::InvalidUrl("thiếu tên miền".into()));
    }
    u.set_fragment(None);
    Ok(u)
}

fn bare_host(u: &Url) -> String {
    u.host_str().unwrap_or("").trim_start_matches("www.").to_ascii_lowercase()
}

pub fn same_host(a: &Url, b: &Url) -> bool {
    bare_host(a) == bare_host(b)
}

fn sel_first_href(doc: &Document, sel: &str, base: &Url) -> Option<Url> {
    let m = Matcher::new(sel).ok()?;
    let s = doc.select_matcher(&m);
    for n in s.nodes() {
        if let Some(h) = n.attr("href") {
            if let Ok(u) = base.join(h.trim()) {
                if matches!(u.scheme(), "http" | "https") {
                    return Some(u);
                }
            }
        }
    }
    None
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(|c| c.to_lowercase()).collect()
}

const NEXT_LABELS: &[&str] = &[
    "chươngsau",
    "chươngtiếp",
    "chươngkế",
    "tiếptheo",
    "nextchapter",
    "next",
    "→",
    "»",
    "chươngtiếptheo",
    "chapsau",
    "sau›",
    "next›",
    "next»",
    "next→",
];

/// Hai URL có "hình dáng" giống nhau (cùng truyện): so các đoạn đường dẫn, số được che; đoạn cuối được phép khác.
fn similar_shape(a: &Url, b: &Url) -> bool {
    static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
    let seg = |u: &Url| -> Vec<String> {
        u.path_segments()
            .map(|s| s.filter(|x| !x.is_empty()).map(|x| DIGITS.replace_all(x, "#").to_string()).collect())
            .unwrap_or_default()
    };
    let (sa, sb) = (seg(a), seg(b));
    if sa.is_empty() || sb.is_empty() {
        return false;
    }
    if sa == sb {
        return true;
    }
    // Cho phép khác ở đoạn cuối (slug tên chương) nếu phần còn lại giống nhau.
    let (pa, pb) = (&sa[..sa.len() - 1], &sb[..sb.len() - 1]);
    pa == pb && !pa.is_empty()
}

/// Link chương sau của một trang (§3.2). `None` nếu không có / không đáng tin.
pub fn find_next(doc: &Document, base: &Url, site: Option<&Site>) -> Option<Url> {
    let accept = |u: &Url, strict: bool| -> bool {
        same_host(u, base) && u.path() != base.path() && !is_home(u) && (!strict || similar_shape(u, base))
    };
    if let Some(u) = site.and_then(|s| s.next.as_deref()).and_then(|s| sel_first_href(doc, s, base)) {
        if accept(&u, false) {
            return Some(u);
        }
    }
    for sel in ["link[rel~=next]", "a[rel~=next]"] {
        if let Some(u) = sel_first_href(doc, sel, base) {
            if accept(&u, true) {
                return Some(u);
            }
        }
    }
    let m = Matcher::new("a[href]").ok()?;
    for n in doc.select_matcher(&m).nodes() {
        let href = n.attr_or("href", "");
        let label = squash(&n.text());
        let extra = squash(&format!("{} {}", n.attr_or("title", ""), n.attr_or("aria-label", "")));
        let idc = format!("{} {}", n.attr_or("id", ""), n.attr_or("class", "")).to_ascii_lowercase();
        let by_label = |l: &str| !l.is_empty() && l.chars().count() <= 30 && NEXT_LABELS.contains(&l);
        let by_idclass = idc.split(|c: char| !c.is_alphanumeric()).any(|w| w == "next");
        if by_label(&label) || by_label(&extra) || by_idclass {
            if let Ok(u) = base.join(href.trim()) {
                if matches!(u.scheme(), "http" | "https") && accept(&u, true) {
                    return Some(u);
                }
            }
        }
    }
    None
}

fn is_home(u: &Url) -> bool {
    matches!(u.path(), "" | "/")
}

static CHAPTER_PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(chuong|chương|chapter|chap|ch)[-_/ ]?\d+").unwrap());

/// Mục lục của trang: bộ chuyển → hoặc ≥ 10 link cùng mẫu `chuong-N` / `chapter-N`.
/// Trả (danh sách (nhãn, url) theo thứ tự, link trang mục lục kế tiếp).
pub fn find_toc(doc: &Document, base: &Url, site: Option<&Site>) -> (Vec<(String, Url)>, Option<Url>) {
    let mut out: Vec<(String, Url)> = Vec::new();
    let mut seen = HashSet::new();
    if let Some(m) = site.and_then(|s| s.toc_links.as_deref()).and_then(|s| Matcher::new(s).ok()) {
        for n in doc.select_matcher(&m).nodes() {
            toc_add(&mut out, &mut seen, base, n.text().to_string(), &n.attr_or("href", ""));
        }
    }
    if out.len() < 5 && site.map(|s| s.toc_links.is_none()).unwrap_or(true) {
        // Bộ chung: gom các link có đường dẫn dạng chương, giữ nhóm cùng thư mục lớn nhất.
        let mut cands: Vec<(String, Url)> = Vec::new();
        if let Ok(m) = Matcher::new("a[href]") {
            for n in doc.select_matcher(&m).nodes() {
                let h = n.attr_or("href", "");
                if let Ok(u) = base.join(h.trim()) {
                    if same_host(&u, base) && CHAPTER_PATH.is_match(u.path()) {
                        cands.push((n.text().to_string(), u));
                    }
                }
            }
        }
        let mut by_dir: std::collections::HashMap<String, usize> = Default::default();
        for (_, u) in &cands {
            *by_dir.entry(dir_of(u)).or_default() += 1;
        }
        if let Some((dir, n)) = by_dir.iter().max_by_key(|(_, n)| **n).map(|(d, n)| (d.clone(), *n)) {
            if n >= 10 {
                out.clear();
                seen.clear();
                for (label, u) in cands.into_iter().filter(|(_, u)| dir_of(u) == dir) {
                    toc_add(&mut out, &mut seen, base, label, u.as_str());
                }
            }
        }
    }
    let next_page =
        site.and_then(|s| s.toc_next_page.as_deref()).and_then(|s| sel_first_href(doc, s, base)).filter(|u| same_host(u, base));
    (out, next_page)
}

fn toc_add(out: &mut Vec<(String, Url)>, seen: &mut HashSet<String>, base: &Url, label: String, href: &str) {
    if let Ok(mut u) = base.join(href.trim()) {
        u.set_fragment(None);
        if matches!(u.scheme(), "http" | "https") && same_host(&u, base) && u.path() != base.path() && seen.insert(u.to_string())
        {
            out.push((crate::text::clean(&label), u));
        }
    }
}

fn dir_of(u: &Url) -> String {
    let mut segs: Vec<&str> = u.path_segments().map(|s| s.collect()).unwrap_or_default();
    segs.pop();
    segs.join("/")
}

/// Link tới trang mục lục / trang truyện từ một trang chương.
pub fn find_toc_page(doc: &Document, base: &Url, site: Option<&Site>) -> Option<Url> {
    if let Some(u) = site.and_then(|s| s.toc_page.as_deref()).and_then(|s| sel_first_href(doc, s, base)) {
        return Some(u);
    }
    let m = Matcher::new("a[href]").ok()?;
    for n in doc.select_matcher(&m).nodes() {
        let l = squash(&n.text());
        if ["mụclục", "danhsáchchương", "tableofcontents", "allchapters", "chapterlist", "danhsachchuong"].contains(&l.as_str())
        {
            if let Ok(u) = base.join(n.attr_or("href", "").trim()) {
                if same_host(&u, base) && matches!(u.scheme(), "http" | "https") && u.path() != base.path() {
                    return Some(u);
                }
            }
        }
    }
    None
}

// ---------- lấy chuỗi chương ----------

#[derive(Default)]
pub struct Gathered {
    pub chapters: Vec<Chapter>,
    pub urls: Vec<String>,
    /// Link chương sau chưa lấy.
    pub next_url: Option<Url>,
    /// Lý do dừng sớm (lỗi, robots, hủy) — chương đã lấy vẫn được giữ.
    pub notice: Option<String>,
}

pub fn visit_key(u: &Url) -> String {
    let mut c = u.clone();
    c.set_fragment(None);
    c.to_string()
}

/// Lấy một trang chương (có giãn cách + robots). Trả lỗi nếu không lấy được / không có chữ.
async fn fetch_chapter_page(f: &Fetcher, url: &Url) -> Result<Page, WebError> {
    f.check_cancel()?;
    if !f.robots_allowed(url).await {
        return Err(WebError::Robots);
    }
    let fetched = f.get(url, true).await?;
    let page = parse_page(&fetched.text(), &fetched.url);
    if page.paragraphs.is_empty() {
        return Err(WebError::NoContent);
    }
    Ok(page)
}

fn chapter_name(page: &Page, label: Option<&str>, number: usize) -> String {
    let t = page.chapter_title.as_deref().filter(|t| !t.is_empty()).or(label.filter(|l| !l.is_empty()));
    match t {
        Some(t) => t.to_string(),
        None => format!("Chương {number}"),
    }
}

fn stop_notice(done: usize, e: &WebError) -> String {
    match e {
        WebError::Cancelled => format!("Đã dừng sau {done} chương."),
        e => format!("Dừng sau {done} chương: {e}"),
    }
}

/// Đi theo link "chương sau" từ trang `first` (tính là chương đầu) tối đa `max` chương.
/// `numbering_start`: số chương của chương đầu (để đặt tên "Chương N" khi trang không có tiêu đề).
/// Dòng tiến độ khi đi theo link "chương sau". Nhập mới: "Đang lấy chương 3/300". Cập nhật sách đã có
/// (`numbering_start` > 1): ghi số chương thật và số chương mới, vì `max` chỉ là giới hạn mỗi lần,
/// không phải tổng số chương (trước đây "16/300" khiến người dùng tưởng đang tải lại từ đầu).
fn step_label(numbering_start: usize, n: usize, max: usize, name: Option<&str>) -> String {
    let base = if numbering_start > 1 {
        format!("Đang lấy chương {} (chương mới thứ {n})", numbering_start + n - 1)
    } else {
        format!("Đang lấy chương {n}/{max}")
    };
    match name {
        Some(name) => format!("{base}: {name}"),
        None => base,
    }
}

pub async fn follow_next(
    f: &Fetcher,
    first: Option<Page>,
    start: Url,
    max: usize,
    numbering_start: usize,
    visited: &mut HashSet<String>,
    progress: ProgressFn<'_>,
) -> Gathered {
    let max = max.clamp(1, HARD_MAX);
    let mut g = Gathered::default();
    let mut page = first;
    let mut next = Some(start.clone());
    let mut cur_url = start.clone();
    while g.chapters.len() < max {
        let p = match page.take() {
            Some(p) => p,
            None => {
                let Some(u) = next.take() else { break };
                if visited.contains(&visit_key(&u)) || !same_host(&u, &start) {
                    break;
                }
                report(progress, "web", g.chapters.len(), max, step_label(numbering_start, g.chapters.len() + 1, max, None));
                match fetch_chapter_page(f, &u).await {
                    Ok(p) => {
                        cur_url = u;
                        p
                    }
                    Err(e) => {
                        g.notice = Some(stop_notice(g.chapters.len(), &e));
                        g.next_url = Some(u);
                        return g;
                    }
                }
            }
        };
        let name = chapter_name(&p, None, numbering_start + g.chapters.len());
        report(progress, "web", g.chapters.len() + 1, max, step_label(numbering_start, g.chapters.len() + 1, max, Some(&name)));
        visited.insert(visit_key(p.url.as_ref().unwrap_or(&cur_url)));
        g.urls.push(p.url.as_ref().unwrap_or(&cur_url).to_string());
        g.chapters.push(Chapter { title: name, paragraphs: p.paragraphs.clone() });
        next = p.next_url.clone().filter(|u| !visited.contains(&visit_key(u)));
    }
    g.next_url = next;
    g
}

/// Lấy các chương theo danh sách (mục lục). `reuse`: trang đã tải sẵn của một trong các URL.
pub async fn fetch_list(
    f: &Fetcher,
    items: &[(String, Url)],
    reuse: Option<&Page>,
    numbering_start: usize,
    visited: &mut HashSet<String>,
    progress: ProgressFn<'_>,
) -> Gathered {
    let total = items.len();
    let mut g = Gathered::default();
    for (i, (label, url)) in items.iter().enumerate() {
        if visited.contains(&visit_key(url)) {
            continue;
        }
        let reused = reuse.filter(|p| p.url.as_ref().map(visit_key) == Some(visit_key(url))).cloned();
        let page = match reused {
            Some(p) => p,
            None => {
                report(progress, "web", i, total, format!("Đang lấy chương {}/{}: {}", i + 1, total, label));
                match fetch_chapter_page(f, url).await {
                    Ok(p) => p,
                    Err(e) => {
                        g.notice = Some(stop_notice(g.chapters.len(), &e));
                        g.next_url = Some(url.clone());
                        return g;
                    }
                }
            }
        };
        let name = chapter_name(&page, Some(label), numbering_start + i);
        report(progress, "web", i + 1, total, format!("Đã lấy chương {}/{}: {name}", i + 1, total));
        visited.insert(visit_key(url));
        g.urls.push(url.to_string());
        g.chapters.push(Chapter { title: name, paragraphs: page.paragraphs });
    }
    g
}

/// Gom mục lục đi theo phân trang (tối đa `limit_pages` trang). Trả (danh sách, còn trang chưa đọc?).
pub async fn collect_toc(f: &Fetcher, first: &Page, limit_pages: usize) -> Result<(Vec<(String, Url)>, bool), WebError> {
    let mut all: Vec<(String, Url)> = first.toc_links.clone();
    let mut seen: HashSet<String> = all.iter().map(|(_, u)| visit_key(u)).collect();
    let mut next = first.toc_next_page.clone();
    let mut pages = 1usize;
    let mut visited_pages: HashSet<String> = first.url.iter().map(visit_key).collect();
    while let Some(u) = next.take() {
        if pages >= limit_pages.min(MAX_TOC_PAGES) {
            return Ok((all, true));
        }
        if !visited_pages.insert(visit_key(&u)) {
            break;
        }
        f.check_cancel()?;
        if !f.robots_allowed(&u).await {
            return Err(WebError::Robots);
        }
        let fetched = f.get(&u, true).await?;
        let page = parse_page(&fetched.text(), &fetched.url);
        for (l, cu) in page.toc_links {
            if seen.insert(visit_key(&cu)) {
                all.push((l, cu));
            }
        }
        next = page.toc_next_page;
        pages += 1;
    }
    Ok((all, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn next_by_label_and_shape() {
        let doc = Document::from(
            r#"<body><a href="/truyen/x/chuong-2/">Chương trước</a><a href="/truyen/x/chuong-4/" id="next">Chương sau →</a><a href="/other">Next stories</a></body>"#,
        );
        let n = find_next(&doc, &u("https://a.vn/truyen/x/chuong-3/"), None).unwrap();
        assert_eq!(n.path(), "/truyen/x/chuong-4/");
    }

    #[test]
    fn next_rel_and_rejects_other_host() {
        let doc = Document::from(r#"<head><link rel="next" href="https://evil.com/chuong-4"></head><body></body>"#);
        assert!(find_next(&doc, &u("https://a.vn/x/chuong-3"), None).is_none());
        let doc = Document::from(r#"<body><a rel="next" href="/x/chuong-4">hi</a></body>"#);
        assert_eq!(find_next(&doc, &u("https://a.vn/x/chuong-3"), None).unwrap().path(), "/x/chuong-4");
    }

    #[test]
    fn next_rejects_article_noise() {
        let doc = Document::from(r#"<body><a href="/tin-khac/bai-khac">Next</a></body>"#);
        assert!(find_next(&doc, &u("https://a.vn/the-gioi/bai-viet-1"), None).is_none());
    }

    #[test]
    fn generic_toc_needs_ten_links() {
        let many: String = (1..=12).map(|i| format!(r#"<a href="/t/x/chuong-{i}">Chương {i}</a>"#)).collect();
        let doc = Document::from(format!("<body>{many}<a href=\"/\">home</a></body>"));
        let (toc, _) = find_toc(&doc, &u("https://a.vn/t/x"), None);
        assert_eq!(toc.len(), 12);
        let few: String = (1..=4).map(|i| format!(r#"<a href="/t/x/chuong-{i}">Chương {i}</a>"#)).collect();
        let (toc, _) = find_toc(&Document::from(format!("<body>{few}</body>")), &u("https://a.vn/t/x"), None);
        assert!(toc.is_empty());
    }
}

#[cfg(test)]
mod step_label_tests {
    use super::step_label;

    #[test]
    fn nhap_moi_va_cap_nhat() {
        assert_eq!(step_label(1, 3, 300, None), "Đang lấy chương 3/300");
        assert_eq!(step_label(51, 16, 300, Some("Chương 66")), "Đang lấy chương 66 (chương mới thứ 16): Chương 66");
    }
}
