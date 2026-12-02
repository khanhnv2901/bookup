use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chapter {
    pub title: String,
    pub paragraphs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    /// Đường dẫn file gốc người dùng đưa vào.
    pub source_file: String,
    /// pdf, epub, kindle (mobi/azw/azw3), docx, txt, md, html, image
    pub format: String,
    pub imported_at: String,
    /// Số trang phải OCR (trang scan / ảnh).
    #[serde(default)]
    pub ocr_pages: usize,
    /// Ngôn ngữ chính của sách (ISO 639-1, đoán lúc nhập; sách cũ được tính lại khi mở).
    #[serde(default)]
    pub language: Option<String>,
    pub chapters: Vec<Chapter>,
    /// Nguồn web (sách nhập từ link). Sách cũ không có trường này.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<WebSource>,
}

/// Thông tin nguồn của sách nhập từ link (xem `docs/WEB-IMPORT.md`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSource {
    /// Link người dùng dán (đã chuẩn hoá).
    pub url: String,
    /// "article" | "serial"
    pub kind: String,
    pub site: Option<String>,
    /// URL từng chương, cùng thứ tự với `Book::chapters`.
    pub chapter_urls: Vec<String>,
    /// Link chương sau chưa lấy (để "Cập nhật chương mới").
    pub next_url: Option<String>,
    pub toc_url: Option<String>,
    pub fetched_at: String,
}

impl Book {
    pub fn paragraph_count(&self) -> usize {
        self.chapters.iter().map(|c| c.paragraphs.len()).sum()
    }

    /// Ngôn ngữ của sách: dùng giá trị đã lưu, chưa có thì đoán từ nội dung.
    pub fn detect_language(&self) -> Option<String> {
        self.language.clone().or_else(|| crate::text::detect_book_lang(self.chapters.iter().flat_map(|c| c.paragraphs.iter())))
    }

    pub fn word_count(&self) -> usize {
        self.chapters.iter().flat_map(|c| c.paragraphs.iter()).map(|p| crate::text::word_count(p)).sum()
    }
}

/// Bản dịch căn theo từng đoạn: `chapters[i][j]` là bản dịch của đoạn j chương i.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Translation {
    pub lang: String,
    pub chapter_titles: Vec<Option<String>>,
    pub chapters: Vec<Vec<Option<String>>>,
    /// Các đoạn `[chương, đoạn]` mà văn bản gốc đã được sửa sau khi dịch: bản dịch còn giữ nguyên nhưng đã cũ,
    /// lần "Dịch chương này" / "Dịch cả sách" kế tiếp sẽ dịch lại các đoạn này.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<[usize; 2]>,
}

impl Translation {
    pub fn empty_for(book: &Book, lang: &str) -> Self {
        Self {
            lang: lang.to_string(),
            chapter_titles: vec![None; book.chapters.len()],
            chapters: book.chapters.iter().map(|c| vec![None; c.paragraphs.len()]).collect(),
            stale: Vec::new(),
        }
    }

    pub fn is_stale(&self, chapter: usize, paragraph: usize) -> bool {
        self.stale.contains(&[chapter, paragraph])
    }

    /// Đánh dấu bản dịch của đoạn là đã cũ (chỉ khi đoạn đã có bản dịch). Trả `true` nếu có thay đổi.
    pub fn mark_stale(&mut self, chapter: usize, paragraph: usize) -> bool {
        let has = self.chapters.get(chapter).and_then(|c| c.get(paragraph)).is_some_and(|p| p.is_some());
        if !has || self.is_stale(chapter, paragraph) {
            return false;
        }
        self.stale.push([chapter, paragraph]);
        self.stale.sort_unstable();
        true
    }

    pub fn clear_stale(&mut self, chapter: usize, paragraph: usize) {
        self.stale.retain(|s| *s != [chapter, paragraph]);
    }

    /// Đoạn nào của chương cần dịch: chưa có bản dịch, hoặc bản dịch đã cũ.
    pub fn needs_translation(&self, chapter: usize, paragraph: usize) -> bool {
        self.chapters.get(chapter).and_then(|c| c.get(paragraph)).is_none_or(|p| p.is_none()) || self.is_stale(chapter, paragraph)
    }

    /// Đảm bảo kích thước khớp với sách (phòng khi sách bị nhập lại).
    pub fn fit_to(&mut self, book: &Book) {
        self.chapter_titles.resize(book.chapters.len(), None);
        self.chapters.resize(book.chapters.len(), Vec::new());
        for (t, c) in self.chapters.iter_mut().zip(&book.chapters) {
            t.resize(c.paragraphs.len(), None);
        }
        let shape: Vec<usize> = self.chapters.iter().map(Vec::len).collect();
        self.stale.retain(|[c, p]| shape.get(*c).is_some_and(|n| p < n));
    }

    pub fn translated_count(&self) -> usize {
        self.chapters.iter().flatten().filter(|p| p.is_some()).count()
    }

    pub fn is_chapter_done(&self, idx: usize) -> bool {
        self.chapters.get(idx).map(|c| c.iter().all(|p| p.is_some())).unwrap_or(false)
    }
}

/// Tùy chọn riêng của từng cuốn (lưu ở `prefs.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BookPrefs {
    /// Ngôn ngữ đích do người dùng chọn cho cuốn này; `None` = theo quy tắc mặc định trong Settings.
    pub target_lang: Option<String>,
}

/// Một đánh dấu trang (lưu ở `bookmarks.json`): đoạn `paragraph` của chương `chapter`, kèm trích đoạn ngắn để hiện trong danh sách.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub chapter: usize,
    pub paragraph: usize,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub created_at: String,
}

/// Một tô sáng / ghi chú (lưu ở `annotations.json`). `start`/`end` tính theo UTF-16 code unit trong đoạn (khớp JS), lõi không diễn giải.
/// Ghi chú cho cả đoạn: `start = end = 0`, `quote` rỗng.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Annotation {
    pub id: String,
    pub chapter: usize,
    pub paragraph: usize,
    /// "orig" | "trans:<lang>"
    pub layer: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
    /// "yellow" | "green" | "blue" | "pink"
    pub color: String,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub chapter: usize,
    pub paragraph: usize,
    pub updated_at: String,
    /// Lần cuối mở/rời sách (RFC 3339). Trống ở dữ liệu cũ → dùng `updated_at`.
    pub opened_at: String,
    /// Lần cuối dùng sách theo cách nào: "read" | "listen". Trống = không rõ.
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookMeta {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub format: String,
    pub imported_at: String,
    pub chapters: usize,
    pub paragraphs: usize,
    pub words: usize,
    pub ocr_pages: usize,
    #[serde(default)]
    pub language: Option<String>,
    /// Sách nhập từ link: tên trang, loại, còn chương để cập nhật không.
    #[serde(default)]
    pub web: Option<WebMeta>,
    /// Ngôn ngữ đích hiện hành của sách (lựa chọn riêng hoặc theo quy tắc mặc định).
    #[serde(default)]
    pub target_lang: String,
    /// lang -> % đã dịch
    pub translations: Vec<(String, u8)>,
    pub progress: Option<Progress>,
    /// Số đoạn của từng chương (tính từ nội dung sách, để tính % đã đọc chính xác).
    #[serde(default)]
    pub chapter_paragraphs: Vec<usize>,
    /// Ảnh bìa: `Some(true)` đã có `cover.jpg`; `Some(false)` không có/không lấy được; `None` chưa thử.
    #[serde(default)]
    pub cover: Option<bool>,
}

/// Phần thông tin web hiển thị trên thẻ sách.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebMeta {
    pub url: String,
    pub kind: String,
    pub site: Option<String>,
    pub can_update: bool,
}

/// Nội dung muốn xuất / đọc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentMode {
    Original,
    Translated,
    Bilingual,
}

impl std::str::FromStr for ContentMode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "original" | "goc" | "orig" => Self::Original,
            "translated" | "dich" | "vi" => Self::Translated,
            "bilingual" | "songngu" | "both" => Self::Bilingual,
            _ => anyhow::bail!("chế độ nội dung không hợp lệ: {s} (original|translated|bilingual)"),
        })
    }
}

/// Một chương đã "giải" theo chế độ nội dung, sẵn sàng để xuất.
#[derive(Debug, Clone)]
pub struct ResolvedChapter {
    pub title: String,
    pub paragraphs: Vec<String>,
}

pub fn resolve_content(book: &Book, translation: Option<&Translation>, mode: ContentMode) -> Vec<ResolvedChapter> {
    book.chapters
        .iter()
        .enumerate()
        .map(|(ci, ch)| {
            let tr_title = translation.and_then(|t| t.chapter_titles.get(ci).cloned().flatten());
            let tr = |pi: usize| -> Option<String> { translation.and_then(|t| t.chapters.get(ci)?.get(pi)?.clone()) };
            match mode {
                ContentMode::Original => ResolvedChapter { title: ch.title.clone(), paragraphs: ch.paragraphs.clone() },
                ContentMode::Translated => ResolvedChapter {
                    title: tr_title.unwrap_or_else(|| ch.title.clone()),
                    paragraphs: ch.paragraphs.iter().enumerate().map(|(pi, p)| tr(pi).unwrap_or_else(|| p.clone())).collect(),
                },
                ContentMode::Bilingual => {
                    let title = match tr_title {
                        Some(t) if t != ch.title => format!("{} — {}", ch.title, t),
                        _ => ch.title.clone(),
                    };
                    let mut paragraphs = Vec::with_capacity(ch.paragraphs.len() * 2);
                    for (pi, p) in ch.paragraphs.iter().enumerate() {
                        paragraphs.push(p.clone());
                        if let Some(t) = tr(pi) {
                            paragraphs.push(t);
                        }
                    }
                    ResolvedChapter { title, paragraphs }
                }
            }
        })
        .collect()
}
