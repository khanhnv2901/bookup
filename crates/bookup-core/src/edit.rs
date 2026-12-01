//! Sửa chữ trong sách: kiểu dữ liệu và phần tính toán thuần (không đụng đĩa).
//!
//! - [`ParaEdit`]: lịch sử sửa của một đoạn (bản gốc ban đầu + bản ngay trước lần sửa gần nhất) để "Hoàn tác" / "Khôi phục bản gốc".
//! - [`AnchorMap`]: ánh xạ vị trí chữ từ bản cũ sang bản mới của đoạn, để tô sáng / ghi chú neo theo vị trí vẫn bám đúng chữ.
//!
//! Mọi vị trí (`start`/`end`) là UTF-16 code unit, khớp với JS và với [`Annotation`].

use crate::model::{Annotation, Bookmark};
use serde::{Deserialize, Serialize};

/// Đoạn dài hơn mức này (ký tự) bị từ chối khi sửa tay: chặn dán nhầm cả cuốn vào một đoạn.
pub const MAX_PARAGRAPH_CHARS: usize = 200_000;

/// Lịch sử sửa của một đoạn (lưu ở `edits.json`). Chỉ có mục khi nội dung hiện tại khác bản gốc ban đầu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParaEdit {
    /// "orig" | "trans:<lang>"
    pub layer: String,
    pub chapter: usize,
    pub paragraph: usize,
    /// Văn bản trước lần sửa đầu tiên (không đổi qua các lần sửa sau).
    pub original: String,
    /// Văn bản ngay trước lần sửa gần nhất; `None` sau khi đã hoàn tác (không hoàn tác được thêm nữa).
    #[serde(default)]
    pub previous: Option<String>,
    #[serde(default)]
    pub updated_at: String,
}

/// Một đoạn vừa đổi nội dung.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParaChange {
    pub paragraph: usize,
    pub text: String,
    /// Lịch sử sửa sau thay đổi; `None` = đoạn đã về đúng bản gốc ban đầu.
    pub edit: Option<ParaEdit>,
}

/// Kết quả một lệnh sửa: UI cập nhật trạng thái từ đây mà không phải tải lại sách.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EditOutcome {
    pub layer: String,
    pub chapter: usize,
    pub changes: Vec<ParaChange>,
    /// Toàn bộ ghi chú / tô sáng của sách sau khi điều chỉnh neo.
    pub annotations: Vec<Annotation>,
    pub bookmarks: Vec<Bookmark>,
    /// Số tô sáng / ghi chú đã dịch vị trí cho khớp chữ mới.
    pub moved: usize,
    /// Số tô sáng / ghi chú mất chữ gốc (đoạn bị sửa quá nhiều): vẫn giữ nguyên, UI ghi "không còn khớp".
    pub orphaned: usize,
    /// Các ngôn ngữ có bản dịch vừa bị đánh dấu cũ (khi sửa văn bản gốc).
    pub stale_langs: Vec<String>,
}

/// Đưa chữ người dùng gõ về dạng một đoạn: bỏ ngắt dòng (mỗi đoạn là một dòng), cắt khoảng trắng hai đầu.
pub fn normalize_paragraph(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut brk = false;
    for ch in s.chars() {
        if ch == '\n' || ch == '\r' {
            brk = true;
            continue;
        }
        if brk {
            // Gộp ngắt dòng (và khoảng trắng kề nó) thành đúng một dấu cách.
            while out.ends_with([' ', '\t']) {
                out.pop();
            }
            if !out.is_empty() && !ch.is_whitespace() {
                out.push(' ');
            }
            brk = false;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

/// Trích đoạn ngắn cho dấu trang (giống `toggle_bookmark`).
pub fn snippet_of(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
}

fn offsets16(chars: &[char]) -> Vec<usize> {
    let mut v = Vec::with_capacity(chars.len() + 1);
    let mut n = 0;
    v.push(0);
    for c in chars {
        n += c.len_utf16();
        v.push(n);
    }
    v
}

/// Số ký tự đứng trọn trong `u` đơn vị UTF-16 đầu (vị trí rơi giữa cặp surrogate được làm tròn lên).
fn char_index(off: &[usize], u: usize) -> usize {
    off.partition_point(|&x| x < u).min(off.len() - 1)
}

/// Ánh xạ từng ký tự của bản cũ sang bản mới (`None` = ký tự đã bị xóa/thay).
pub struct AnchorMap {
    old: Vec<char>,
    new: Vec<char>,
    old16: Vec<usize>,
    new16: Vec<usize>,
    map: Vec<Option<usize>>,
}

/// Bảng quy hoạch động tối đa ~4 triệu ô (16 MB); đoạn sửa lớn hơn thì chỉ giữ phần đầu/cuối không đổi.
const MAX_LCS_CELLS: usize = 4_000_000;

impl AnchorMap {
    pub fn new(old: &str, new: &str) -> Self {
        let old: Vec<char> = old.chars().collect();
        let new: Vec<char> = new.chars().collect();
        let mut map = vec![None; old.len()];
        let max_pre = old.len().min(new.len());
        let mut p = 0;
        while p < max_pre && old[p] == new[p] {
            map[p] = Some(p);
            p += 1;
        }
        let mut s = 0;
        while s < max_pre - p && old[old.len() - 1 - s] == new[new.len() - 1 - s] {
            map[old.len() - 1 - s] = Some(new.len() - 1 - s);
            s += 1;
        }
        let (a, b) = (&old[p..old.len() - s], &new[p..new.len() - s]);
        if !a.is_empty() && !b.is_empty() && a.len().saturating_mul(b.len()) <= MAX_LCS_CELLS {
            let w = b.len() + 1;
            let mut t = vec![0u32; (a.len() + 1) * w];
            for i in (0..a.len()).rev() {
                for j in (0..b.len()).rev() {
                    t[i * w + j] =
                        if a[i] == b[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
                }
            }
            let (mut i, mut j) = (0, 0);
            while i < a.len() && j < b.len() {
                if a[i] == b[j] {
                    map[p + i] = Some(p + j);
                    i += 1;
                    j += 1;
                } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
        let (old16, new16) = (offsets16(&old), offsets16(&new));
        Self { old, new, old16, new16, map }
    }

    fn old_slice(&self, a: usize, b: usize) -> String {
        self.old[char_index(&self.old16, a)..char_index(&self.old16, b)].iter().collect()
    }

    /// Chữ nằm ở [start, end) (UTF-16) của bản mới.
    fn new_slice(&self, a: usize, b: usize) -> String {
        self.new[char_index(&self.new16, a)..char_index(&self.new16, b)].iter().collect()
    }

    /// Tìm `quote` trong bản mới nếu chỉ có đúng một chỗ → [start, end) UTF-16.
    fn unique_in_new(&self, quote: &str) -> Option<(usize, usize)> {
        let q: Vec<char> = quote.chars().collect();
        if q.is_empty() || q.len() > self.new.len() {
            return None;
        }
        let mut found = None;
        for i in 0..=self.new.len() - q.len() {
            if self.new[i..i + q.len()] == q[..] {
                if found.is_some() {
                    return None;
                }
                found = Some(i);
            }
        }
        found.map(|i| (self.new16[i], self.new16[i + q.len()]))
    }

    /// Điều chỉnh một tô sáng / ghi chú theo chữ mới. Ghi chú cho cả đoạn (không có `quote`) luôn nguyên vẹn.
    pub fn reanchor(&self, ann: &mut Annotation) -> Anchor {
        if ann.quote.is_empty() {
            return Anchor::Unchanged;
        }
        if self.old_slice(ann.start, ann.end) != ann.quote {
            // Neo đã lệch từ trước: chỉ cứu được nếu chữ trích vẫn xuất hiện đúng một chỗ trong bản mới.
            return match self.unique_in_new(&ann.quote) {
                Some((s, e)) if (s, e) != (ann.start, ann.end) => {
                    (ann.start, ann.end) = (s, e);
                    Anchor::Moved
                }
                Some(_) => Anchor::Unchanged,
                None => Anchor::Orphaned,
            };
        }
        let (cs, ce) = (char_index(&self.old16, ann.start), char_index(&self.old16, ann.end));
        let kept: Vec<usize> = (cs..ce).filter_map(|i| self.map[i]).collect();
        // Vùng được tô bị xóa/thay gần hết: không đoán, giữ nguyên để người dùng tự xử lý.
        if kept.is_empty() || kept.len() * 2 < ce - cs {
            return Anchor::Orphaned;
        }
        let (first, last) = (kept[0], kept[kept.len() - 1] + 1);
        let (s, e) = (self.new16[first], self.new16[last]);
        let quote = self.new_slice(s, e);
        if (s, e) == (ann.start, ann.end) && quote == ann.quote {
            return Anchor::Unchanged;
        }
        (ann.start, ann.end, ann.quote) = (s, e, quote);
        Anchor::Moved
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Unchanged,
    Moved,
    Orphaned,
}

/// Cập nhật trích đoạn của dấu trang nếu nó đang là trích đoạn của bản cũ (không đè trích đoạn lấy từ bản dịch).
pub fn refresh_bookmark(b: &mut Bookmark, old: &str, new: &str) -> bool {
    if b.snippet == snippet_of(old) && b.snippet != snippet_of(new) {
        b.snippet = snippet_of(new);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ann(text: &str, quote: &str) -> Annotation {
        let byte = text.find(quote).unwrap();
        let start = text[..byte].encode_utf16().count();
        Annotation { id: "a".into(), start, end: start + quote.encode_utf16().count(), quote: quote.into(), ..Default::default() }
    }

    #[test]
    fn normalize_gop_ngat_dong_va_cat_hai_dau() {
        assert_eq!(normalize_paragraph("  Xin chào\r\nthế giới  "), "Xin chào thế giới");
        assert_eq!(normalize_paragraph("a \n\n b"), "a b");
        assert_eq!(normalize_paragraph("\n\n"), "");
        assert_eq!(normalize_paragraph("giữ  hai dấu cách"), "giữ  hai dấu cách");
    }

    #[test]
    fn them_chu_truoc_vung_to_thi_dich_vi_tri() {
        let old = "The quick brown fox";
        let new = "Oh! The quick brown fox";
        let mut a = ann(old, "brown fox");
        assert_eq!(AnchorMap::new(old, new).reanchor(&mut a), Anchor::Moved);
        assert_eq!((a.start, a.end, a.quote.as_str()), (14, 23, "brown fox"));
        assert_eq!(&new[a.start..a.end], "brown fox");
    }

    #[test]
    fn sua_loi_ngay_trong_vung_to_thi_cap_nhat_quote() {
        let old = "I recieve the letter and teh book";
        let new = "I receive the letter and the book";
        let mut a = ann(old, "recieve the letter");
        let mut b = ann(old, "teh book");
        let m = AnchorMap::new(old, new);
        assert_eq!(m.reanchor(&mut a), Anchor::Moved);
        assert_eq!(a.quote, "receive the letter");
        assert_eq!(&new[a.start..a.end], "receive the letter");
        assert_eq!(m.reanchor(&mut b), Anchor::Moved);
        assert_eq!(b.quote, "the book");
        assert_eq!(&new[b.start..b.end], "the book");
    }

    #[test]
    fn vung_to_khong_doi_thi_giu_nguyen() {
        let old = "Một hai ba bốn năm";
        let new = "Một hai ba bốn năm.";
        let mut a = ann(old, "hai ba");
        let before = a.clone();
        assert_eq!(AnchorMap::new(old, new).reanchor(&mut a), Anchor::Unchanged);
        assert_eq!(a, before);
    }

    #[test]
    fn thay_ca_vung_to_thi_mo_coi_nhung_khong_mat() {
        let old = "Mở đầu. Câu này sẽ bị viết lại hoàn toàn. Kết thúc.";
        let new = "Mở đầu. Xxxx. Kết thúc.";
        let mut a = ann(old, "Câu này sẽ bị viết lại hoàn toàn");
        a.note = "ghi chú quý".into();
        let before = a.clone();
        assert_eq!(AnchorMap::new(old, new).reanchor(&mut a), Anchor::Orphaned);
        assert_eq!(a, before, "mồ côi: giữ nguyên cả vị trí, chữ trích và ghi chú");
    }

    #[test]
    fn vi_tri_tinh_theo_utf16_voi_emoji_va_dau_tieng_viet() {
        let old = "😀 Việt Nam thân yêu";
        let new = "😀😀 Việt Nam thân yêu";
        let mut a = ann(old, "Nam thân");
        assert_eq!(a.start, 8, "😀 chiếm 2 đơn vị UTF-16");
        assert_eq!(AnchorMap::new(old, new).reanchor(&mut a), Anchor::Moved);
        assert_eq!(a.start, 10);
        assert_eq!(a.quote, "Nam thân");
        let units: Vec<u16> = new.encode_utf16().collect();
        assert_eq!(String::from_utf16(&units[a.start..a.end]).unwrap(), "Nam thân");
    }

    #[test]
    fn ghi_chu_ca_doan_khong_bi_dong_toi() {
        let mut a = Annotation { id: "w".into(), note: "cả đoạn".into(), ..Default::default() };
        assert_eq!(AnchorMap::new("abc", "xyz hoàn toàn khác").reanchor(&mut a), Anchor::Unchanged);
        assert_eq!((a.start, a.end), (0, 0));
    }

    #[test]
    fn neo_da_lech_tu_truoc_duoc_cuu_neu_quote_duy_nhat() {
        let old = "alpha beta gamma";
        let new = "alpha beta gamma delta";
        let mut a = Annotation { id: "x".into(), start: 0, end: 4, quote: "gamma".into(), ..Default::default() };
        assert_eq!(AnchorMap::new(old, new).reanchor(&mut a), Anchor::Moved);
        assert_eq!((a.start, a.end), (11, 16));
        let mut lost = Annotation { id: "y".into(), start: 0, end: 4, quote: "omega".into(), ..Default::default() };
        assert_eq!(AnchorMap::new(old, new).reanchor(&mut lost), Anchor::Orphaned);
    }

    #[test]
    fn doan_rat_dai_van_chay_nhanh_khong_tran_bang() {
        let old: String = "a".repeat(3000) + "XYZ" + &"b".repeat(3000);
        let new: String = "c".repeat(3000) + "XYZ" + &"d".repeat(3000);
        let mut a = ann(&old, "XYZ");
        // 6000×6000 > ngưỡng: không LCS cho phần giữa, nhưng không panic và không hỏng dữ liệu.
        let r = AnchorMap::new(&old, &new).reanchor(&mut a);
        assert_eq!(r, Anchor::Orphaned);
    }

    #[test]
    fn dau_trang_chi_doi_trich_doan_khi_no_la_cua_ban_cu() {
        let mut b = Bookmark { chapter: 0, paragraph: 0, snippet: "teh book".into(), created_at: String::new() };
        assert!(refresh_bookmark(&mut b, "teh book", "the book"));
        assert_eq!(b.snippet, "the book");
        let mut tr = Bookmark { chapter: 0, paragraph: 0, snippet: "bản dịch".into(), created_at: String::new() };
        assert!(!refresh_bookmark(&mut tr, "teh book", "the book"));
        assert_eq!(tr.snippet, "bản dịch");
    }
}
