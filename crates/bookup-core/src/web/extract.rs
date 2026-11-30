//! Trích nội dung chính của một trang: bộ chuyển riêng (nếu có) → bộ trích chung (Readability) → đoạn văn sạch.

use dom_smoothie::dom_query::{Document, Matcher, NodeRef, Selection};
use dom_smoothie::Readability;
use url::Url;

use super::sites::{self, Site};
use super::{chain, clean};

/// Dưới ngần này thì coi là trích thất bại (§3.1).
pub const MIN_PARAGRAPHS: usize = 3;
pub const MIN_CHARS: usize = 300;

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub url: Option<Url>,
    /// Tên bài / tên truyện.
    pub title: String,
    pub chapter_title: Option<String>,
    pub author: Option<String>,
    pub site_name: Option<String>,
    pub published: Option<String>,
    pub lang: Option<String>,
    pub paragraphs: Vec<String>,
    pub next_url: Option<Url>,
    /// Mục lục tìm thấy trên trang này: (nhãn, URL) theo thứ tự.
    pub toc_links: Vec<(String, Url)>,
    pub toc_next_page: Option<Url>,
    /// Link về trang mục lục / trang truyện (từ trang chương).
    pub toc_page: Option<Url>,
    pub epub_url: Option<Url>,
    /// Báo tổng hợp: link tới bài gốc.
    pub origin_url: Option<Url>,
    /// Tên bộ chuyển đã dùng (nếu có).
    pub site_adapter: Option<String>,
    /// Loại trang theo bộ chuyển ("article", "serial", "book"…).
    pub site_kind: Option<String>,
}

impl Page {
    pub fn char_count(&self) -> usize {
        self.paragraphs.iter().map(|p| p.chars().count()).sum()
    }

    /// Đủ dài để coi là một bài (§3.1).
    pub fn is_sufficient(&self) -> bool {
        self.paragraphs.len() >= MIN_PARAGRAPHS && self.char_count() >= MIN_CHARS && !clean::looks_like_ui_text(&self.paragraphs)
    }

    /// Tên hiển thị của chương/bài.
    pub fn display_title(&self) -> &str {
        self.chapter_title.as_deref().filter(|t| !t.is_empty()).unwrap_or(&self.title)
    }
}

fn matcher(sel: &str) -> Option<Matcher> {
    Matcher::new(sel).ok()
}

fn select_in<'a>(doc: &'a Document, sel: &str) -> Option<Selection<'a>> {
    let m = matcher(sel)?;
    let s = doc.select_matcher(&m);
    (!s.is_empty()).then_some(s)
}

fn text_of(doc: &Document, sel: &str) -> Option<String> {
    let s = select_in(doc, sel)?;
    let t = crate::text::clean(&s.first().text().replace('\n', " "));
    (!t.is_empty()).then_some(t)
}

fn meta_content(doc: &Document, key: &str) -> Option<String> {
    for sel in [format!("meta[property='{key}']"), format!("meta[name='{key}']")] {
        if let Some(s) = select_in(doc, &sel) {
            let v = crate::text::clean(&s.first().attr_or("content", ""));
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn json_ld(doc: &Document) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    if let Some(s) = select_in(doc, "script[type='application/ld+json']") {
        for n in s.nodes() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(n.text().trim()) {
                match v {
                    serde_json::Value::Array(a) => out.extend(a),
                    serde_json::Value::Object(ref o) if o.contains_key("@graph") => {
                        if let Some(serde_json::Value::Array(a)) = o.get("@graph") {
                            out.extend(a.iter().cloned());
                        }
                    }
                    v => out.push(v),
                }
            }
        }
    }
    out
}

fn ld_author(v: &serde_json::Value) -> Option<String> {
    match v.get("author")? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Object(o) => o.get("name")?.as_str().map(String::from),
        serde_json::Value::Array(a) => a.iter().find_map(|x| match x {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Object(o) => o.get("name")?.as_str().map(String::from),
            _ => None,
        }),
        _ => None,
    }
    .map(|s| crate::text::clean(&s))
    .filter(|s| !s.is_empty())
}

/// Bỏ đuôi " - Tên trang" / " | Tên trang" khỏi tiêu đề.
pub fn strip_site_suffix(title: &str, site_name: Option<&str>) -> String {
    let t = crate::text::clean(title);
    for sep in [" | ", " - ", " – ", " — ", " :: ", " » "] {
        if let Some((head, tail)) = t.rsplit_once(sep) {
            let tail_l = tail.to_lowercase();
            let by_name = site_name
                .is_some_and(|s| !s.is_empty() && (tail_l.contains(&s.to_lowercase()) || s.to_lowercase().contains(&tail_l)));
            let looks_site = tail.chars().count() <= 30 && head.chars().count() > tail.chars().count();
            if !head.trim().is_empty() && (by_name || looks_site) {
                return head.trim().to_string();
            }
        }
    }
    t
}

/// Cho `<title>` kiểu "Chương 5 - Tên truyện | Trang", bỏ phần tên chương khỏi tiêu đề để ra tên truyện.
fn book_title_from(title: &str, chapter: &str) -> String {
    if chapter.is_empty() || chapter == title {
        return title.to_string();
    }
    if let Some(i) = title.find(chapter) {
        let rest = format!("{}{}", &title[..i], &title[i + chapter.len()..]);
        let rest = rest.trim_matches(|c: char| c.is_whitespace() || "-–—|:»«".contains(c)).to_string();
        if rest.chars().count() >= 2 {
            return rest;
        }
    }
    title.to_string()
}

/// Phân tích một trang HTML. Luôn trả về `Page` (có thể rỗng đoạn); người gọi kiểm tra `is_sufficient`.
pub fn parse_page(html: &str, url: &Url) -> Page {
    let doc = Document::from(html);
    let site: Option<&'static Site> = url.host_str().and_then(sites::for_host);

    // --- metadata ---
    let ld = json_ld(&doc);
    let site_name = meta_content(&doc, "og:site_name");
    // Tiêu đề chương: tiêu đề đầu tiên (h1/h2) nằm trong phần nội dung chính; không có thì h1 đầu tiên của trang
    // (nhiều trang có h1 tên sách ở thanh trên, còn tiêu đề chương là h2).
    let h1 = ["article", "main", "[role=main]", "#content"]
        .iter()
        .find_map(|scope| text_of(&doc, &format!("{scope} h1, {scope} h2")))
        .or_else(|| text_of(&doc, "h1"));
    let html_title = text_of(&doc, "title");
    let og_title = meta_content(&doc, "og:title");
    let title_raw = og_title.clone().or(h1.clone()).or(html_title.clone()).unwrap_or_default();
    let mut title = strip_site_suffix(&title_raw, site_name.as_deref());
    let mut chapter_title = site.and_then(|s| s.chapter_title.as_deref()).and_then(|s| text_of(&doc, s));
    let book_title = site.and_then(|s| s.book_title.as_deref()).and_then(|s| text_of(&doc, s));
    if chapter_title.is_none() {
        chapter_title = h1.clone().filter(|h| h.chars().count() <= 150);
    }
    if let Some(b) = book_title {
        title = b;
    } else if let Some(c) = &chapter_title {
        title = book_title_from(&title, c);
    }
    let author = site
        .and_then(|s| s.author.as_deref())
        .and_then(|s| text_of(&doc, s))
        .or_else(|| meta_content(&doc, "author"))
        .or_else(|| meta_content(&doc, "article:author").filter(|a| !a.starts_with("http")))
        .or_else(|| ld.iter().find_map(ld_author));
    let published = meta_content(&doc, "article:published_time")
        .or_else(|| ld.iter().find_map(|v| v.get("datePublished")?.as_str().map(String::from)));
    let lang = select_in(&doc, "html").map(|h| crate::text::lang_base(&h.first().attr_or("lang", ""))).filter(|l| !l.is_empty());

    let mut page = Page {
        url: Some(url.clone()),
        title,
        chapter_title,
        author,
        site_name,
        published,
        lang,
        site_adapter: site.map(|s| s.name.clone()),
        site_kind: site.map(|s| s.kind.clone()).filter(|k| !k.is_empty()),
        ..Default::default()
    };

    // --- liên kết (đọc trước khi bộ chuyển xoá bớt node) ---
    page.next_url = chain::find_next(&doc, url, site);
    let (toc, toc_next) = chain::find_toc(&doc, url, site);
    page.toc_links = toc;
    page.toc_next_page = toc_next;
    page.toc_page = chain::find_toc_page(&doc, url, site);
    // Trang chương của truyện (có chương sau / mục lục) mà bộ chuyển không cho tên truyện: lấy từ `<title>` ("Chương - Tên truyện | Trang").
    if site.and_then(|s| s.book_title.as_ref()).is_none() && (page.next_url.is_some() || page.toc_page.is_some()) {
        if let (Some(c), Some(ht)) = (page.chapter_title.clone(), html_title.as_deref()) {
            if ht.contains(c.as_str()) && ht != c {
                let rest = book_title_from(ht, &c);
                if rest != ht {
                    page.title = strip_site_suffix(&rest, page.site_name.as_deref());
                }
            }
        }
    }
    if let Some(sel) = site.and_then(|s| s.epub.as_deref()) {
        if let Some(s) = select_in(&doc, sel) {
            // Ưu tiên bản không ảnh (nhỏ hơn nhiều; BookUp chỉ giữ chữ), không có thì lấy link đầu tiên.
            let hrefs: Vec<String> = s.nodes().iter().map(|n| n.attr_or("href", "").to_string()).collect();
            let pick = hrefs.iter().find(|h| h.contains("noimages")).or(hrefs.first());
            page.epub_url = pick.and_then(|h| url.join(h).ok());
        }
    }
    if let Some(sel) = site.and_then(|s| s.origin_link.as_deref()) {
        if let Some(s) = select_in(&doc, sel) {
            page.origin_url = url.join(&s.first().attr_or("href", "")).ok().filter(|u| u.host_str() != url.host_str());
        }
    }

    // --- thân bài ---
    let mut paragraphs = Vec::new();
    if let Some(site) = site {
        paragraphs = site_paragraphs(&doc, site);
    }
    if paragraphs.len() < MIN_PARAGRAPHS || clean::looks_like_ui_text(&paragraphs) {
        let generic = readability_paragraphs(html, url, &mut page);
        let generic_ok = !clean::looks_like_ui_text(&generic);
        if generic.len() > paragraphs.len() || (generic_ok && clean::looks_like_ui_text(&paragraphs)) {
            paragraphs = generic;
        }
    }
    let title_refs: Vec<&str> = [page.chapter_title.as_deref(), Some(page.title.as_str()), og_title.as_deref(), h1.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    page.paragraphs = clean::clean_paragraphs(paragraphs, &title_refs, page.author.as_deref());
    if page.lang.is_none() {
        page.lang = crate::text::detect_book_lang(page.paragraphs.iter());
    }
    page
}

/// Bỏ các khối giao diện (form, nút, hộp thoại, trình phát, khảo sát…) trước khi trích.
const PRUNE_TAGS: &str = "form, label, button, select, dialog, [role=dialog], [aria-hidden=true]";
const PRUNE_WORDS: &[&str] = &["modal", "popup", "survey", "player", "video-control"];

fn prune_ui(doc: &Document) {
    if let Some(m) = matcher(PRUNE_TAGS) {
        doc.select_matcher(&m).remove();
    }
    let body_len = doc.select("body").text().len().max(1);
    let mut sel = String::new();
    for w in PRUNE_WORDS {
        sel.push_str(&format!("[class*='{w}'], [id*='{w}'], "));
    }
    let sel = sel.trim_end_matches(", ");
    if let Some(m) = matcher(sel) {
        for n in doc.select_matcher(&m).nodes() {
            let name = n.node_name().map(|x| x.to_string()).unwrap_or_default();
            // Không xoá cả thân trang vì một lớp CSS đặt tên "popup-open"…
            if matches!(name.as_str(), "html" | "body") || n.text().len() * 2 > body_len {
                continue;
            }
            n.remove_from_parent();
        }
    }
}

fn site_paragraphs(doc: &Document, site: &Site) -> Vec<String> {
    for sel in &site.remove {
        if let Some(m) = matcher(sel) {
            doc.select_matcher(&m).remove();
        }
    }
    let mut out = Vec::new();
    if let Some(sel) = site.summary.as_deref() {
        if let Some(t) = text_of(doc, sel) {
            out.push(t);
        }
    }
    prune_ui(doc);
    let Some(sel) = site.content.as_deref().and_then(|s| select_in(doc, s)) else {
        return Vec::new();
    };
    // Lấy node đầu tiên khớp (bộ chọn có thể liệt kê nhiều ứng viên bằng dấu phẩy).
    let root = sel.nodes().first().cloned();
    if let Some(root) = root {
        out.extend(node_paragraphs(&root));
    }
    out
}

fn readability_paragraphs(html: &str, url: &Url, page: &mut Page) -> Vec<String> {
    let pruned = Document::from(html);
    prune_ui(&pruned);
    let pruned_html = pruned.html().to_string();
    let Ok(mut r) = Readability::new(pruned_html, Some(url.as_str()), None) else { return Vec::new() };
    let Ok(article) = r.parse() else { return Vec::new() };
    if page.author.is_none() {
        page.author = article.byline.map(|b| crate::text::clean(&b)).filter(|b| !b.is_empty() && b.chars().count() < 80);
    }
    if page.site_name.is_none() {
        page.site_name = article.site_name;
    }
    if page.published.is_none() {
        page.published = article.published_time;
    }
    let content = Document::from(article.content.to_string());
    let root = content.select("body");
    let root = root.nodes().first().cloned();
    match root {
        Some(n) => node_paragraphs(&n),
        None => Vec::new(),
    }
}

// ---------- HTML → đoạn ----------

const BLOCK: &[&str] = &[
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "blockquote",
    "section",
    "article",
    "tr",
    "table",
    "pre",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "figure",
    "figcaption",
    "dd",
    "dt",
    "hr",
    "header",
    "footer",
    "main",
];
const SKIP: &[&str] = &["script", "style", "noscript", "svg", "iframe", "form", "button", "nav", "select", "template", "head"];

struct Walker {
    out: Vec<String>,
    cur: String,
    /// Số `<br>` liên tiếp đang chờ.
    br_run: usize,
    /// Trang chỉ dùng `<br>` đơn để ngăn đoạn.
    single_br_splits: bool,
}

impl Walker {
    fn flush(&mut self) {
        let t = crate::text::clean(&self.cur);
        if !t.is_empty() {
            self.out.push(t);
        }
        self.cur.clear();
        self.br_run = 0;
    }

    fn walk(&mut self, node: &NodeRef) {
        for c in node.children() {
            if c.is_text() {
                let t = c.text();
                if !t.trim().is_empty() {
                    self.br_run = 0;
                }
                self.cur.push_str(&t);
            } else if c.is_element() {
                let name = c.node_name().map(|n| n.to_ascii_lowercase()).unwrap_or_default();
                if SKIP.contains(&name.as_str()) {
                    continue;
                }
                if name == "br" {
                    self.br_run += 1;
                    if self.single_br_splits || self.br_run >= 2 {
                        self.flush();
                    } else {
                        self.cur.push(' ');
                    }
                    continue;
                }
                if name == "img" {
                    continue;
                }
                if BLOCK.contains(&name.as_str()) {
                    self.flush();
                    self.walk(&c);
                    self.flush();
                } else {
                    self.walk(&c);
                }
            }
        }
    }
}

/// Chuyển nội dung dưới `root` thành danh sách đoạn.
pub fn node_paragraphs(root: &NodeRef) -> Vec<String> {
    let html = root.html().to_string();
    let lower = html.to_ascii_lowercase();
    let br_count = lower.matches("<br").count();
    let has_p = lower.contains("<p>") || lower.contains("<p ");
    let double_br =
        lower.contains("<br><br") || lower.contains("<br/><br") || lower.contains("<br /><br") || lower.contains("<br>\n<br");
    let mut w =
        Walker { out: Vec::new(), cur: String::new(), br_run: 0, single_br_splits: !has_p && !double_br && br_count >= 3 };
    w.walk(root);
    w.flush();
    w.out
}

/// Chuyển một đoạn HTML rời (vd HTML lấy từ cửa sổ "Mở trang trong app") — dùng cho `parse_page`.
pub fn paragraphs_from_html(html: &str) -> Vec<String> {
    let doc = Document::from(html);
    let body = doc.select("body");
    match body.nodes().first() {
        Some(n) => node_paragraphs(n),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn br_separated() {
        let doc = Document::from("<body><div id=c>Đoạn một.<br><br>Đoạn hai.<br/><br/>Đoạn ba.</div></body>");
        let s = doc.select("#c");
        let p = node_paragraphs(&s.nodes()[0]);
        assert_eq!(p, vec!["Đoạn một.", "Đoạn hai.", "Đoạn ba."]);
    }

    #[test]
    fn single_br_when_no_p() {
        let doc = Document::from("<body><div id=c>Một.<br>Hai.<br>Ba.<br>Bốn.</div></body>");
        let p = node_paragraphs(&doc.select("#c").nodes()[0]);
        assert_eq!(p.len(), 4);
    }

    #[test]
    fn title_suffix() {
        assert_eq!(strip_site_suffix("Giá vàng tăng mạnh - VnExpress", Some("VnExpress")), "Giá vàng tăng mạnh");
        assert_eq!(
            strip_site_suffix("A very long headline about something | News", None),
            "A very long headline about something"
        );
        assert_eq!(strip_site_suffix("Không có đuôi", None), "Không có đuôi");
    }
}
