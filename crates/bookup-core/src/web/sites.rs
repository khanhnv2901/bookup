//! Bộ chuyển riêng cho từng trang (`sites/*.toml`, nhúng bằng `include_str!`).
//! Selector sai (trang đổi giao diện) → bộ trích chung tự thay thế, không báo lỗi.

use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Site {
    pub name: String,
    /// "article" | "serial" | "book" | "aggregator"
    pub kind: String,
    /// Tên miền (khớp cả tên miền con).
    pub hosts: Vec<String>,
    pub content: Option<String>,
    pub chapter_title: Option<String>,
    pub book_title: Option<String>,
    pub author: Option<String>,
    /// Đoạn sapo của báo (đứng trước thân bài).
    pub summary: Option<String>,
    pub next: Option<String>,
    pub toc_links: Option<String>,
    pub toc_next_page: Option<String>,
    /// Từ trang chương: link về trang truyện / mục lục.
    pub toc_page: Option<String>,
    /// Link tải EPUB chính thức (nếu trang có) — ưu tiên nhập bằng bộ đọc EPUB.
    pub epub: Option<String>,
    /// Báo tổng hợp: link tới bài gốc.
    pub origin_link: Option<String>,
    pub remove: Vec<String>,
}

const RAW: &[&str] = &[
    include_str!("sites/truyenfull.toml"),
    include_str!("sites/royalroad.toml"),
    include_str!("sites/scribblehub.toml"),
    include_str!("sites/ao3.toml"),
    include_str!("sites/gutenberg.toml"),
    include_str!("sites/vnexpress.toml"),
    include_str!("sites/dantri.toml"),
    include_str!("sites/tuoitre.toml"),
    include_str!("sites/thanhnien.toml"),
    include_str!("sites/vietnamnet.toml"),
    include_str!("sites/baomoi.toml"),
];

static SITES: LazyLock<Vec<Site>> =
    LazyLock::new(|| RAW.iter().map(|s| toml::from_str(s).expect("sites/*.toml hợp lệ")).collect());

pub fn all() -> &'static [Site] {
    &SITES
}

pub fn for_host(host: &str) -> Option<&'static Site> {
    let h = host.to_ascii_lowercase();
    SITES.iter().find(|s| s.hosts.iter().any(|d| h == *d || h.ends_with(&format!(".{d}"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sites_parse_and_selectors_valid() {
        assert!(all().len() >= 10);
        for s in all() {
            assert!(!s.hosts.is_empty(), "{}", s.name);
            for sel in [
                &s.content,
                &s.chapter_title,
                &s.book_title,
                &s.author,
                &s.summary,
                &s.next,
                &s.toc_links,
                &s.toc_next_page,
                &s.toc_page,
                &s.epub,
                &s.origin_link,
            ]
            .into_iter()
            .flatten()
            .chain(s.remove.iter())
            {
                assert!(dom_smoothie::dom_query::Matcher::new(sel).is_ok(), "{}: selector sai {sel}", s.name);
            }
        }
    }

    #[test]
    fn host_matching() {
        assert_eq!(for_host("www.royalroad.com").unwrap().name, "royalroad");
        assert_eq!(for_host("vnexpress.net").unwrap().name, "vnexpress");
        assert!(for_host("notroyalroad.com").is_none());
        assert!(for_host("example.com").is_none());
    }
}
