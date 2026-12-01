//! Sửa đoạn văn của sách đã lưu (bản gốc hoặc bản dịch), kèm lịch sử để hoàn tác.
//!
//! Hệ quả của việc sửa văn bản gốc được xử lý tại đây (xem `docs/EDITING.md`):
//! - tô sáng / ghi chú neo theo vị trí chữ được dịch vị trí theo chữ mới ([`AnchorMap`]); mất chữ thì giữ nguyên, không xóa;
//! - dấu trang neo theo (chương, đoạn) nên không đổi, chỉ cập nhật trích đoạn;
//! - bản dịch của đoạn được đánh dấu cũ (`Translation::stale`) ở mọi ngôn ngữ để dịch lại;
//! - chỉ mục `meta.json` (số từ…) dựng lại; sách nói và xuất file đọc thẳng từ `book.json` nên tự theo chữ mới.

use super::*;
use crate::edit::{
    normalize_paragraph, refresh_bookmark, Anchor, AnchorMap, EditOutcome, ParaChange, ParaEdit, MAX_PARAGRAPH_CHARS,
};

/// Việc cần làm với một đoạn.
#[derive(Debug, Clone)]
pub enum EditOp {
    /// Đặt nội dung mới (do người dùng gõ hoặc duyệt từ gợi ý AI).
    Set(String),
    /// Quay lại nội dung ngay trước lần sửa gần nhất.
    Undo,
    /// Quay lại bản gốc ban đầu (trước mọi lần sửa).
    Restore,
}

/// Một đoạn / tiêu đề vừa được tác vụ dịch dịch xong, để gộp vào file bản dịch (xem `save_translation_merge`).
#[derive(Debug, Clone)]
pub struct MergeItem {
    /// `None` = tiêu đề chương.
    pub paragraph: Option<usize>,
    /// Bản dịch mới.
    pub text: String,
    /// Chữ gốc đã gửi đi dịch.
    pub source: String,
    /// Bản dịch của đoạn lúc tác vụ bắt đầu (`None` = chưa dịch); trên đĩa khác đi nghĩa là người dùng đã đụng tới.
    pub seen: Option<String>,
}

/// Lớp văn bản của một đoạn: bản gốc hoặc bản dịch sang `lang`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layer {
    Orig,
    Trans(String),
}

impl Layer {
    pub fn parse(s: &str) -> Result<Self> {
        if s.is_empty() || s == "orig" {
            return Ok(Self::Orig);
        }
        match s.strip_prefix("trans:") {
            Some(l) if !l.is_empty() && l.len() <= 16 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => {
                Ok(Self::Trans(l.to_string()))
            }
            _ => anyhow::bail!("lớp văn bản không hợp lệ: {s} (orig | trans:<ngôn ngữ>)"),
        }
    }

    pub fn as_str(&self) -> String {
        match self {
            Self::Orig => "orig".into(),
            Self::Trans(l) => format!("trans:{l}"),
        }
    }
}

impl Library {
    fn edits_path(&self, id: &str) -> PathBuf {
        self.book_dir(id).join("edits.json")
    }

    /// Lịch sử sửa của sách (rỗng nếu chưa sửa gì hoặc file hỏng).
    pub fn load_edits(&self, id: &str) -> Vec<ParaEdit> {
        if validate_id(id).is_err() {
            return Vec::new();
        }
        let mut v: Vec<ParaEdit> = read_json(&self.edits_path(id)).unwrap_or_default();
        v.sort_by(|a, b| (&a.layer, a.chapter, a.paragraph).cmp(&(&b.layer, b.chapter, b.paragraph)));
        v
    }

    /// Sửa nhiều đoạn của một chương trong một lần đọc-ghi (duyệt gợi ý AI cho cả chương dùng đường này).
    pub fn edit_paragraphs(&self, id: &str, layer: &str, chapter: usize, items: &[(usize, String)]) -> Result<EditOutcome> {
        let ops = items.iter().map(|(p, t)| (*p, EditOp::Set(t.clone()))).collect();
        self.apply_edits(id, layer, chapter, ops)
    }

    /// Sửa một đoạn.
    pub fn edit_paragraph(&self, id: &str, layer: &str, chapter: usize, paragraph: usize, text: &str) -> Result<EditOutcome> {
        self.apply_edits(id, layer, chapter, vec![(paragraph, EditOp::Set(text.to_string()))])
    }

    /// Hoàn tác lần sửa gần nhất của đoạn.
    pub fn undo_paragraph_edit(&self, id: &str, layer: &str, chapter: usize, paragraph: usize) -> Result<EditOutcome> {
        self.apply_edits(id, layer, chapter, vec![(paragraph, EditOp::Undo)])
    }

    /// Khôi phục đoạn về bản gốc ban đầu.
    pub fn restore_paragraph_original(&self, id: &str, layer: &str, chapter: usize, paragraph: usize) -> Result<EditOutcome> {
        self.apply_edits(id, layer, chapter, vec![(paragraph, EditOp::Restore)])
    }

    /// Ghi bản dịch lại của một đoạn (nút "Dịch lại đoạn này"): thay bản dịch cũ, bỏ dấu "cũ", không tính là một lần sửa tay.
    pub fn set_retranslated(&self, id: &str, lang: &str, chapter: usize, paragraph: usize, text: &str) -> Result<()> {
        validate_id(id)?;
        let Layer::Trans(lang) = Layer::parse(&format!("trans:{lang}"))? else { unreachable!() };
        let book = self.load_book(id)?;
        {
            lock_book!(self, id);
            let mut t = self.load_translation(&book, &lang);
            let slot = t
                .chapters
                .get_mut(chapter)
                .and_then(|c| c.get_mut(paragraph))
                .ok_or_else(|| anyhow::anyhow!("không có đoạn {} trong chương {}", paragraph + 1, chapter + 1))?;
            *slot = Some(text.to_string());
            t.clear_stale(chapter, paragraph);
            write_json(&self.book_dir(id).join(format!("translation.{lang}.json")), &t)?;
            // Bản dịch mới thay bản cũ: lịch sử sửa tay của bản dịch đoạn đó hết ý nghĩa.
            let mut edits = self.load_edits(id);
            let layer = Layer::Trans(lang.clone()).as_str();
            edits.retain(|e| !(e.layer == layer && e.chapter == chapter && e.paragraph == paragraph));
            self.write_edits(id, &edits)?;
        }
        self.write_index(&self.build_index(&book));
        Ok(())
    }

    /// Ghi các đoạn vừa dịch xong của một chương vào bản dịch **hiện có trên đĩa** (đọc–gộp–ghi dưới khóa sách;
    /// sách và bản dịch đều được đọc trong khóa nên không lệch với một lần sửa xen vào).
    /// - Đoạn mà bản dịch trên đĩa đã khác bản lúc tác vụ bắt đầu ([`MergeItem::seen`]: người dùng sửa tay, dịch lại hoặc
    ///   điền tay *sau* đó) → không ghi đè. Đoạn từng được sửa tay *trước* khi tác vụ bắt đầu thì vẫn được dịch lại
    ///   (lịch sử sửa tay của đoạn đó bị bỏ vì chữ đã thay mới).
    /// - Chữ gốc hiện tại khác chữ đã gửi đi (bị sửa trong lúc dịch) → vẫn lưu bản dịch nhưng giữ/đặt dấu "cũ".
    pub fn save_translation_merge(&self, id: &str, lang: &str, chapter: usize, items: &[MergeItem]) -> Result<()> {
        validate_id(id)?;
        let Layer::Trans(lang) = Layer::parse(&format!("trans:{lang}"))? else { unreachable!() };
        {
            lock_book!(self, id);
            let book = self.load_book(id)?;
            let mut t = self.load_translation(&book, &lang);
            let mut edits = self.load_edits(id);
            let layer = Layer::Trans(lang.clone()).as_str();
            let mut edits_changed = false;
            for it in items {
                match it.paragraph {
                    None => {
                        if let Some(slot) = t.chapter_titles.get_mut(chapter) {
                            if slot.is_none() {
                                *slot = Some(it.text.clone());
                            }
                        }
                    }
                    Some(pi) => {
                        let Some(slot) = t.chapters.get(chapter).and_then(|c| c.get(pi)) else { continue };
                        if *slot != it.seen {
                            continue; // đổi sau khi tác vụ bắt đầu: giữ bản của người dùng
                        }
                        let Some(cur) = book.chapters.get(chapter).and_then(|c| c.paragraphs.get(pi)) else { continue };
                        t.chapters[chapter][pi] = Some(it.text.clone());
                        if *cur == it.source {
                            t.clear_stale(chapter, pi);
                        } else {
                            t.mark_stale(chapter, pi);
                        }
                        let n = edits.len();
                        edits.retain(|e| !(e.layer == layer && e.chapter == chapter && e.paragraph == pi));
                        edits_changed |= edits.len() != n;
                    }
                }
            }
            write_json(&self.book_dir(id).join(format!("translation.{lang}.json")), &t)?;
            if edits_changed {
                self.write_edits(id, &edits)?;
            }
        }
        // Chỉ mục dựng từ sách mới đọc lại sau khi nhả khóa.
        self.write_index(&self.build_index(&self.load_book(id)?));
        Ok(())
    }

    fn write_edits(&self, id: &str, edits: &[ParaEdit]) -> Result<()> {
        let path = self.edits_path(id);
        if edits.is_empty() {
            let _ = std::fs::remove_file(&path);
            Ok(())
        } else {
            write_json(&path, &edits.to_vec())
        }
    }

    fn apply_edits(&self, id: &str, layer: &str, chapter: usize, ops: Vec<(usize, EditOp)>) -> Result<EditOutcome> {
        validate_id(id)?;
        let layer = Layer::parse(layer)?;
        let layer_s = layer.as_str();
        let mut book = self.load_book(id)?;
        let n_para = book
            .chapters
            .get(chapter)
            .ok_or_else(|| anyhow::anyhow!("không có chương {} trong sách này", chapter + 1))?
            .paragraphs
            .len();
        for (p, _) in &ops {
            if *p >= n_para {
                anyhow::bail!("không có đoạn {} trong chương {} (chương có {n_para} đoạn)", p + 1, chapter + 1);
            }
        }
        let mut out = EditOutcome { layer: layer_s.clone(), chapter, ..Default::default() };
        {
            lock_book!(self, id);
            let mut edits = self.load_edits(id);
            let mut trans = match &layer {
                Layer::Orig => None,
                Layer::Trans(l) => Some(self.load_translation(&book, l)),
            };
            let mut anns = self.load_annotations(id);
            let mut marks = self.load_bookmarks(id);
            let (mut anns_dirty, mut marks_dirty) = (false, false);
            let mut stale_langs: Vec<String> = Vec::new();
            let mut other_trans: Vec<Translation> = Vec::new();

            for (pi, op) in ops {
                let old = match (&layer, &trans) {
                    (Layer::Orig, _) => book.chapters[chapter].paragraphs[pi].clone(),
                    (Layer::Trans(_), Some(t)) => t.chapters[chapter][pi]
                        .clone()
                        .ok_or_else(|| anyhow::anyhow!("đoạn {} của chương {} chưa có bản dịch để sửa", pi + 1, chapter + 1))?,
                    _ => unreachable!(),
                };
                let pos = edits.iter().position(|e| e.layer == layer_s && e.chapter == chapter && e.paragraph == pi);
                let new = match &op {
                    EditOp::Set(t) => {
                        if t.chars().count() > MAX_PARAGRAPH_CHARS {
                            anyhow::bail!("đoạn quá dài (tối đa {MAX_PARAGRAPH_CHARS} ký tự)");
                        }
                        let n = normalize_paragraph(t);
                        if n.is_empty() {
                            anyhow::bail!("đoạn không được để trống (muốn bỏ đoạn thì hãy xóa chữ trong file gốc rồi nhập lại)");
                        }
                        n
                    }
                    EditOp::Undo => match pos.and_then(|i| edits[i].previous.clone()) {
                        Some(p) => p,
                        None => anyhow::bail!("đoạn {} chưa có lần sửa nào để hoàn tác", pi + 1),
                    },
                    EditOp::Restore => match pos {
                        Some(i) => edits[i].original.clone(),
                        None => anyhow::bail!("đoạn {} chưa được sửa nên không có bản gốc để khôi phục", pi + 1),
                    },
                };
                if new == old {
                    continue;
                }
                // Lịch sử: giữ `original` từ lần sửa đầu; về đúng bản gốc thì bỏ mục.
                let now = chrono::Local::now().to_rfc3339();
                let original = pos.map_or_else(|| old.clone(), |i| edits[i].original.clone());
                let previous = match op {
                    EditOp::Set(_) => Some(old.clone()),
                    _ => None,
                };
                let entry = (new != original).then(|| ParaEdit {
                    layer: layer_s.clone(),
                    chapter,
                    paragraph: pi,
                    original,
                    previous,
                    updated_at: now,
                });
                if let Some(i) = pos {
                    edits.remove(i);
                }
                if let Some(e) = &entry {
                    edits.push(e.clone());
                }

                // Neo ghi chú / tô sáng của lớp này theo chữ mới.
                let map = AnchorMap::new(&old, &new);
                for a in anns.iter_mut().filter(|a| a.chapter == chapter && a.paragraph == pi && layer_matches(&a.layer, &layer))
                {
                    match map.reanchor(a) {
                        Anchor::Unchanged => {}
                        Anchor::Moved => {
                            out.moved += 1;
                            anns_dirty = true;
                        }
                        Anchor::Orphaned => out.orphaned += 1,
                    }
                }
                match &layer {
                    Layer::Orig => {
                        book.chapters[chapter].paragraphs[pi] = new.clone();
                        for b in marks.iter_mut().filter(|b| b.chapter == chapter && b.paragraph == pi) {
                            marks_dirty |= refresh_bookmark(b, &old, &new);
                        }
                    }
                    Layer::Trans(_) => {
                        let t = trans.as_mut().expect("lớp bản dịch luôn có bản dịch đã nạp");
                        t.chapters[chapter][pi] = Some(new.clone());
                        t.clear_stale(chapter, pi); // người dùng tự xem lại bản dịch đoạn này
                    }
                }
                out.changes.push(ParaChange { paragraph: pi, text: new, edit: entry });
            }

            if out.changes.is_empty() {
                // Không có gì đổi (nội dung trùng bản hiện tại): không ghi gì, không chạm tới chỉ mục.
                out.annotations = anns;
                out.bookmarks = marks;
                return Ok(out);
            }

            // Sửa văn bản gốc → bản dịch của các đoạn đó (mọi ngôn ngữ) thành cũ.
            if layer == Layer::Orig {
                if let Ok(rd) = std::fs::read_dir(self.book_dir(id)) {
                    for e in rd.flatten() {
                        let name = e.file_name().to_string_lossy().to_string();
                        let Some(lang) = name.strip_prefix("translation.").and_then(|s| s.strip_suffix(".json")) else {
                            continue;
                        };
                        let mut t = self.load_translation(&book, lang);
                        let mut hit = false;
                        for c in &out.changes {
                            hit |= t.mark_stale(chapter, c.paragraph);
                        }
                        if hit {
                            stale_langs.push(t.lang.clone());
                            other_trans.push(t);
                        }
                    }
                }
            }

            // Ghi: sách / bản dịch trước (dữ liệu chính), rồi neo, dấu trang, lịch sử.
            match (&layer, &trans) {
                (Layer::Orig, _) => write_json(&self.book_dir(id).join("book.json"), &book)?,
                (Layer::Trans(l), Some(t)) => write_json(&self.book_dir(id).join(format!("translation.{l}.json")), t)?,
                _ => {}
            }
            for t in &other_trans {
                write_json(&self.book_dir(id).join(format!("translation.{}.json", t.lang)), t)?;
            }
            if anns_dirty {
                write_json(&self.book_dir(id).join("annotations.json"), &anns)?;
            }
            if marks_dirty {
                write_json(&self.book_dir(id).join("bookmarks.json"), &marks)?;
            }
            self.write_edits(id, &edits)?;
            stale_langs.sort();
            stale_langs.dedup();
            out.stale_langs = stale_langs;
            out.annotations = anns;
            out.bookmarks = marks;
        }
        // Chỉ mục (số từ, % dịch) và dấu vân tay book.json dựng lại sau khi nhả khóa.
        self.write_index(&self.build_index(&book));
        Ok(out)
    }
}

/// Ghi chú thuộc lớp này không? (`layer` rỗng ở dữ liệu cũ = bản gốc.)
fn layer_matches(ann_layer: &str, layer: &Layer) -> bool {
    match layer {
        Layer::Orig => ann_layer.is_empty() || ann_layer == "orig",
        Layer::Trans(l) => ann_layer == format!("trans:{l}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Annotation, Bookmark, Chapter};

    fn lib_with_book() -> (tempfile::TempDir, Library, Book) {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        let book = Book {
            id: "b1".into(),
            title: "Sách thử".into(),
            author: None,
            source_file: String::new(),
            format: "txt".into(),
            imported_at: "2026-01-01T00:00:00+07:00".into(),
            ocr_pages: 0,
            language: Some("en".into()),
            chapters: vec![
                Chapter {
                    title: "One".into(),
                    paragraphs: vec!["I recieve teh letter today.".into(), "Second paragraph here.".into()],
                },
                Chapter { title: "Two".into(), paragraphs: vec!["Another chapter.".into()] },
            ],
            web: None,
        };
        lib.save_book(&book).unwrap();
        (d, lib, book)
    }

    fn ann(layer: &str, ci: usize, pi: usize, text: &str, quote: &str, note: &str) -> Annotation {
        let byte = text.find(quote).unwrap();
        let start = text[..byte].encode_utf16().count();
        Annotation {
            chapter: ci,
            paragraph: pi,
            layer: layer.into(),
            start,
            end: start + quote.encode_utf16().count(),
            quote: quote.into(),
            color: "yellow".into(),
            note: note.into(),
            ..Default::default()
        }
    }

    fn translate_all(lib: &Library, book: &Book) -> Translation {
        let mut t = Translation::empty_for(book, "vi");
        for (ci, row) in t.chapters.iter_mut().enumerate() {
            for (pi, slot) in row.iter_mut().enumerate() {
                *slot = Some(format!("Bản dịch {ci}.{pi}"));
            }
        }
        lib.save_translation(&book.id, &t).unwrap();
        t
    }

    #[test]
    fn sua_doan_goc_luu_xuong_dia_va_chi_doi_dung_doan_do() {
        let (_d, lib, book) = lib_with_book();
        let out = lib.edit_paragraph("b1", "orig", 0, 0, "I receive the letter today.").unwrap();
        assert_eq!(out.changes.len(), 1);
        assert_eq!(out.changes[0].text, "I receive the letter today.");
        let e = out.changes[0].edit.as_ref().unwrap();
        assert_eq!(e.original, "I recieve teh letter today.", "lưu bản gốc ban đầu");
        let re = lib.load_book("b1").unwrap();
        assert_eq!(re.chapters[0].paragraphs[0], "I receive the letter today.");
        assert_eq!(re.chapters[0].paragraphs[1], book.chapters[0].paragraphs[1]);
        assert_eq!(re.chapters[1].paragraphs, book.chapters[1].paragraphs);
        assert_eq!(lib.load_edits("b1").len(), 1);
        // chỉ mục dựng lại: số từ phản ánh chữ mới
        assert_eq!(lib.meta_of("b1").unwrap().words, re.word_count());
    }

    #[test]
    fn kiem_tra_chi_so_va_noi_dung() {
        let (_d, lib, _) = lib_with_book();
        assert!(lib.edit_paragraph("b1", "orig", 9, 0, "x").unwrap_err().to_string().contains("chương 10"));
        assert!(lib.edit_paragraph("b1", "orig", 0, 7, "x").unwrap_err().to_string().contains("đoạn 8"));
        assert!(lib.edit_paragraph("b1", "orig", 0, 0, "  \n ").unwrap_err().to_string().contains("không được để trống"));
        assert!(lib.edit_paragraph("b1", "weird", 0, 0, "x").is_err());
        assert!(lib.edit_paragraph("../x", "orig", 0, 0, "x").is_err());
        assert!(lib.edit_paragraph("b1", "trans:../../x", 0, 0, "x").is_err());
        // Bản dịch chưa có thì không sửa được.
        assert!(lib.edit_paragraph("b1", "trans:vi", 0, 0, "x").unwrap_err().to_string().contains("chưa có bản dịch"));
        // Không có gì bị ghi sau các lần lỗi.
        assert!(lib.load_edits("b1").is_empty());
        assert!(!lib.edits_path("b1").exists());
    }

    #[test]
    fn xuong_dong_duoc_gop_va_noi_dung_trung_khong_tao_lich_su() {
        let (_d, lib, _) = lib_with_book();
        let out = lib.edit_paragraph("b1", "orig", 0, 1, "Second paragraph here.").unwrap();
        assert!(out.changes.is_empty());
        assert!(lib.load_edits("b1").is_empty());
        let out = lib.edit_paragraph("b1", "orig", 0, 1, "Second\nparagraph  there.").unwrap();
        assert_eq!(out.changes[0].text, "Second paragraph  there.");
    }

    #[test]
    fn hoan_tac_va_khoi_phuc_ban_goc() {
        let (_d, lib, _) = lib_with_book();
        let orig = "I recieve teh letter today.";
        lib.edit_paragraph("b1", "orig", 0, 0, "I receive teh letter today.").unwrap();
        lib.edit_paragraph("b1", "orig", 0, 0, "I receive the letter today.").unwrap();
        let e = lib.load_edits("b1");
        assert_eq!((e[0].original.as_str(), e[0].previous.as_deref()), (orig, Some("I receive teh letter today.")));
        // Hoàn tác lần gần nhất → về bước giữa, chưa về gốc.
        let out = lib.undo_paragraph_edit("b1", "orig", 0, 0).unwrap();
        assert_eq!(out.changes[0].text, "I receive teh letter today.");
        assert_eq!(lib.load_book("b1").unwrap().chapters[0].paragraphs[0], "I receive teh letter today.");
        assert!(lib.undo_paragraph_edit("b1", "orig", 0, 0).is_err(), "chỉ hoàn tác được một bước");
        // Khôi phục bản gốc → hết lịch sử.
        let out = lib.restore_paragraph_original("b1", "orig", 0, 0).unwrap();
        assert_eq!(out.changes[0].text, orig);
        assert!(out.changes[0].edit.is_none());
        assert!(lib.load_edits("b1").is_empty());
        assert!(lib.restore_paragraph_original("b1", "orig", 0, 0).is_err());
        // Sửa rồi sửa ngược về đúng bản gốc → mục lịch sử cũng biến mất.
        lib.edit_paragraph("b1", "orig", 0, 0, "khác hẳn").unwrap();
        lib.edit_paragraph("b1", "orig", 0, 0, orig).unwrap();
        assert!(lib.load_edits("b1").is_empty());
    }

    #[test]
    fn ghi_chu_va_to_sang_giu_neo_khi_sua_ban_goc() {
        let (_d, lib, book) = lib_with_book();
        let text = &book.chapters[0].paragraphs[0];
        let hl = lib.upsert_annotation("b1", ann("orig", 0, 0, text, "letter today", "ghi chú 1")).unwrap();
        let typo = lib.upsert_annotation("b1", ann("orig", 0, 0, text, "teh letter", "ghi chú 2")).unwrap();
        let whole = lib
            .upsert_annotation(
                "b1",
                Annotation { chapter: 0, paragraph: 0, color: "blue".into(), note: "cả đoạn".into(), ..Default::default() },
            )
            .unwrap();
        let other = lib.upsert_annotation("b1", ann("orig", 0, 1, "Second paragraph here.", "paragraph", "đoạn khác")).unwrap();
        lib.toggle_bookmark("b1", 0, 0, text).unwrap();

        let out = lib.edit_paragraph("b1", "orig", 0, 0, "Yesterday I receive the letter today.").unwrap();
        assert_eq!(out.orphaned, 0);
        assert!(out.moved >= 2);
        let new_text = "Yesterday I receive the letter today.";
        let find = |id: &str| out.annotations.iter().find(|a| a.id == id).unwrap().clone();
        let h = find(&hl.id);
        assert_eq!(h.quote, "letter today");
        assert_eq!(
            new_text.encode_utf16().skip(h.start).take(h.end - h.start).collect::<Vec<_>>(),
            "letter today".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(h.note, "ghi chú 1", "ghi chú còn nguyên");
        // Chữ sai nằm ngay trong vùng tô được sửa → quote cập nhật theo chữ mới
        assert_eq!(find(&typo.id).quote, "the letter");
        assert_eq!(find(&whole.id).note, "cả đoạn");
        assert_eq!(find(&other.id), other, "đoạn khác không bị động tới");
        // Đã ghi xuống đĩa
        assert_eq!(lib.load_annotations("b1").len(), 4);
        assert_eq!(lib.load_annotations("b1").iter().find(|a| a.id == hl.id).unwrap().quote, "letter today");
        // Dấu trang giữ nguyên chỗ, trích đoạn theo chữ mới
        let marks = lib.load_bookmarks("b1");
        assert_eq!((marks[0].chapter, marks[0].paragraph), (0, 0));
        assert!(marks[0].snippet.starts_with("Yesterday I receive"));
    }

    #[test]
    fn viet_lai_het_vung_to_thi_giu_ghi_chu_va_bao_mo_coi() {
        let (_d, lib, book) = lib_with_book();
        let text = &book.chapters[0].paragraphs[1];
        let a = lib.upsert_annotation("b1", ann("orig", 0, 1, text, "Second paragraph", "quan trọng")).unwrap();
        let out = lib.edit_paragraph("b1", "orig", 0, 1, "Qqqq wwww here.").unwrap();
        assert_eq!(out.orphaned, 1);
        let got = lib.load_annotations("b1");
        assert_eq!(got.len(), 1, "không được mất ghi chú");
        assert_eq!(got[0].note, "quan trọng");
        assert_eq!(got[0].quote, a.quote);
        // Hoàn tác thì ghi chú khớp lại như cũ.
        let out = lib.undo_paragraph_edit("b1", "orig", 0, 1).unwrap();
        assert_eq!(out.changes[0].text, *text);
        let back = lib.load_annotations("b1");
        assert_eq!((back[0].start, back[0].end, back[0].quote.as_str()), (a.start, a.end, "Second paragraph"));
    }

    #[test]
    fn sua_goc_danh_dau_ban_dich_cu_o_moi_ngon_ngu_va_dich_lai_xoa_dau() {
        let (_d, lib, book) = lib_with_book();
        translate_all(&lib, &book);
        // Thêm một bản dịch ngôn ngữ khác, chỉ dịch đoạn đầu.
        let mut fr = Translation::empty_for(&book, "fr");
        fr.chapters[0][0] = Some("Reçu".into());
        lib.save_translation("b1", &fr).unwrap();

        let out = lib.edit_paragraph("b1", "orig", 0, 0, "I receive the letter today.").unwrap();
        assert_eq!(out.stale_langs, vec!["fr", "vi"]);
        let vi = lib.load_translation(&book, "vi");
        assert!(vi.is_stale(0, 0));
        assert!(!vi.is_stale(0, 1), "chỉ đoạn bị sửa mới cũ");
        assert_eq!(vi.chapters[0][0].as_deref(), Some("Bản dịch 0.0"), "bản dịch cũ vẫn được giữ, không xóa");
        assert!(vi.needs_translation(0, 0) && !vi.needs_translation(0, 1));
        // Đoạn chưa có bản dịch thì không cần đánh dấu.
        lib.edit_paragraph("b1", "orig", 0, 1, "Second paragraph there.").unwrap();
        assert!(!lib.load_translation(&book, "fr").is_stale(0, 1));
        // Dịch lại một đoạn: thay chữ + bỏ dấu cũ.
        lib.set_retranslated("b1", "vi", 0, 0, "Tôi nhận được thư hôm nay.").unwrap();
        let vi = lib.load_translation(&book, "vi");
        assert!(!vi.is_stale(0, 0));
        assert_eq!(vi.chapters[0][0].as_deref(), Some("Tôi nhận được thư hôm nay."));
        assert!(lib.set_retranslated("b1", "vi", 0, 99, "x").is_err());
    }

    #[test]
    fn sua_ban_dich_giu_neo_lop_dich_xoa_dau_cu_va_khong_dong_toi_goc() {
        let (_d, lib, book) = lib_with_book();
        translate_all(&lib, &book);
        lib.edit_paragraph("b1", "orig", 0, 0, "I receive the letter today.").unwrap(); // làm bản dịch đoạn 0 thành cũ
        let tr_text = "Bản dịch 0.0";
        let on_tr = lib.upsert_annotation("b1", ann("trans:vi", 0, 0, tr_text, "dịch 0", "trên bản dịch")).unwrap();
        let on_orig =
            lib.upsert_annotation("b1", ann("orig", 0, 0, "I receive the letter today.", "letter", "trên gốc")).unwrap();

        let out = lib.edit_paragraph("b1", "trans:vi", 0, 0, "Thêm: Bản dịch 0.0 đã sửa").unwrap();
        assert_eq!(out.changes[0].edit.as_ref().unwrap().original, tr_text);
        let anns = lib.load_annotations("b1");
        let t = anns.iter().find(|a| a.id == on_tr.id).unwrap();
        assert_eq!(t.quote, "dịch 0");
        assert_eq!(t.start, "Thêm: Bản ".encode_utf16().count());
        assert_eq!(anns.iter().find(|a| a.id == on_orig.id).unwrap(), &on_orig, "lớp gốc không bị động tới");
        let tr = lib.load_translation(&book, "vi");
        assert_eq!(tr.chapters[0][0].as_deref(), Some("Thêm: Bản dịch 0.0 đã sửa"));
        assert!(!tr.is_stale(0, 0), "tự sửa bản dịch = đã xem lại, bỏ dấu cũ");
        assert_eq!(lib.load_book("b1").unwrap().chapters[0].paragraphs[0], "I receive the letter today.", "bản gốc không đổi");
        // Hoàn tác & khôi phục hoạt động theo lớp.
        lib.restore_paragraph_original("b1", "trans:vi", 0, 0).unwrap();
        assert_eq!(lib.load_translation(&book, "vi").chapters[0][0].as_deref(), Some(tr_text));
        // Lịch sử của lớp gốc và lớp dịch tách biệt.
        assert_eq!(lib.load_edits("b1").iter().filter(|e| e.layer == "orig").count(), 1);
        assert_eq!(lib.load_edits("b1").iter().filter(|e| e.layer == "trans:vi").count(), 0);
    }

    #[test]
    fn luu_ban_dich_gop_khong_de_mat_sua_tay_va_dau_cu() {
        let (_d, lib, book) = lib_with_book();
        // Tác vụ dịch chương 0 bắt đầu: nhớ chữ gốc lúc gửi đi.
        let src0 = book.chapters[0].paragraphs[0].clone();
        let src1 = book.chapters[0].paragraphs[1].clone();
        let mut t = Translation::empty_for(&book, "vi");
        t.chapters[0][1] = Some("Bản dịch cũ đoạn 1".into());
        lib.save_translation("b1", &t).unwrap();
        lib.edit_paragraph("b1", "orig", 0, 1, "Second paragraph here, edited.").unwrap(); // đoạn 1 thành cũ → cần dịch lại

        // Trong lúc tác vụ chạy, người dùng: dịch lại đoạn 1; điền + sửa tay đoạn 0 lớp dịch; sửa gốc đoạn 0.
        lib.set_retranslated("b1", "vi", 0, 1, "Dịch lại tay đoạn 1").unwrap();
        let mut t = lib.load_translation(&book, "vi");
        t.chapters[0][0] = Some("Đoạn 0 người dùng điền".into());
        lib.save_translation("b1", &t).unwrap();
        lib.edit_paragraph("b1", "trans:vi", 0, 0, "Đoạn 0 sửa tay").unwrap();
        lib.edit_paragraph("b1", "orig", 0, 0, "I receive the letter today.").unwrap();

        // Tác vụ lưu lô của nó (lúc bắt đầu đoạn 0 chưa dịch, đoạn 1 có bản cũ).
        lib.save_translation_merge(
            "b1",
            "vi",
            0,
            &[
                MergeItem { paragraph: None, text: "Chương một".into(), source: "One".into(), seen: None },
                MergeItem { paragraph: Some(0), text: "Dịch máy 0".into(), source: src0, seen: None },
                MergeItem {
                    paragraph: Some(1),
                    text: "Dịch máy 1".into(),
                    source: src1,
                    seen: Some("Bản dịch cũ đoạn 1".into()),
                },
            ],
        )
        .unwrap();
        let t = lib.load_translation(&book, "vi");
        assert_eq!(t.chapter_titles[0].as_deref(), Some("Chương một"));
        assert_eq!(t.chapters[0][0].as_deref(), Some("Đoạn 0 sửa tay"), "chỗ sửa tay còn nguyên");
        assert_eq!(t.chapters[0][1].as_deref(), Some("Dịch lại tay đoạn 1"), "đoạn đã được dịch lại không bị đè");
        assert_eq!(
            lib.load_edits("b1").iter().filter(|e| e.layer == "trans:vi").count(),
            1,
            "lịch sử sửa còn khớp với file dịch"
        );

        // Chữ gốc đổi sau khi gửi đi: vẫn có bản dịch nhưng dấu cũ phải còn; khớp chữ hiện tại thì bỏ dấu.
        let mut t2 = Translation::empty_for(&book, "en");
        t2.chapters[1][0] = Some("old".into());
        lib.save_translation("b1", &t2).unwrap();
        lib.edit_paragraph("b1", "orig", 1, 0, "Another chapter edited twice.").unwrap();
        assert!(lib.load_translation(&book, "en").is_stale(1, 0));
        lib.save_translation_merge(
            "b1",
            "en",
            1,
            &[MergeItem { paragraph: Some(0), text: "new".into(), source: "Another chapter.".into(), seen: Some("old".into()) }],
        )
        .unwrap();
        let en = lib.load_translation(&book, "en");
        assert_eq!(en.chapters[1][0].as_deref(), Some("new"));
        assert!(en.is_stale(1, 0), "chữ gốc đã đổi sau khi gửi đi: dấu cũ phải còn");
        lib.save_translation_merge(
            "b1",
            "en",
            1,
            &[MergeItem {
                paragraph: Some(0),
                text: "newest".into(),
                source: "Another chapter edited twice.".into(),
                seen: Some("new".into()),
            }],
        )
        .unwrap();
        let en = lib.load_translation(&book, "en");
        assert_eq!(en.chapters[1][0].as_deref(), Some("newest"));
        assert!(!en.is_stale(1, 0), "khớp chữ gốc hiện tại thì bỏ dấu cũ");
    }

    #[test]
    fn dich_lai_doan_tung_sua_tay_van_ghi_duoc_nhung_sua_tay_sau_khi_bat_dau_thi_khong() {
        let (_d, lib, book) = lib_with_book();
        let src = book.chapters[0].paragraphs[0].clone();
        let mut t = Translation::empty_for(&book, "vi");
        t.chapters[0][0] = Some("Bản dịch máy".into());
        lib.save_translation("b1", &t).unwrap();
        // Sửa tay bản dịch, rồi sửa bản gốc → đoạn cũ; sau đó người dùng bấm "Dịch chương này".
        lib.edit_paragraph("b1", "trans:vi", 0, 0, "Bản dịch sửa tay").unwrap();
        lib.edit_paragraph("b1", "orig", 0, 0, "I receive the letter today.").unwrap();
        assert!(lib.load_translation(&book, "vi").is_stale(0, 0));
        let seen = Some("Bản dịch sửa tay".to_string());
        let item = |text: &str, seen: Option<String>| MergeItem {
            paragraph: Some(0),
            text: text.into(),
            source: "I receive the letter today.".into(),
            seen,
        };
        lib.save_translation_merge("b1", "vi", 0, &[item("Dịch lại mới", seen.clone())]).unwrap();
        let t = lib.load_translation(&book, "vi");
        assert_eq!(t.chapters[0][0].as_deref(), Some("Dịch lại mới"), "phải dịch lại được dù từng sửa tay");
        assert!(!t.is_stale(0, 0), "hết cũ");
        assert!(lib.load_edits("b1").iter().all(|e| e.layer != "trans:vi"), "lịch sử sửa tay cũ của đoạn bị bỏ");

        // Lần này người dùng sửa tay SAU khi tác vụ bắt đầu (seen là bản trước đó) → không ghi đè.
        lib.edit_paragraph("b1", "trans:vi", 0, 0, "Sửa tay lúc đang dịch").unwrap();
        lib.edit_paragraph("b1", "orig", 0, 0, "I receive a letter today.").unwrap();
        lib.save_translation_merge("b1", "vi", 0, &[item("Dịch máy muộn", Some("Dịch lại mới".into()))]).unwrap();
        let t = lib.load_translation(&book, "vi");
        assert_eq!(t.chapters[0][0].as_deref(), Some("Sửa tay lúc đang dịch"));
        assert!(t.is_stale(0, 0), "dấu cũ do sửa gốc vẫn còn");
        assert_eq!(lib.load_edits("b1").iter().filter(|e| e.layer == "trans:vi").count(), 1);
        let _ = src;
    }

    #[test]
    fn sua_nhieu_doan_mot_lan_va_chi_ghi_mot_lan() {
        let (_d, lib, _) = lib_with_book();
        let out = lib.edit_paragraphs("b1", "orig", 0, &[(0, "Một.".into()), (1, "Hai.".into())]).unwrap();
        assert_eq!(out.changes.len(), 2);
        let b = lib.load_book("b1").unwrap();
        assert_eq!(b.chapters[0].paragraphs, vec!["Một.", "Hai."]);
        assert_eq!(lib.load_edits("b1").len(), 2);
        // Một đoạn sai chỉ số → cả lô bị từ chối, không đoạn nào bị ghi.
        assert!(lib.edit_paragraphs("b1", "orig", 1, &[(0, "X.".into()), (5, "Y.".into())]).is_err());
        assert_eq!(lib.load_book("b1").unwrap().chapters[1].paragraphs[0], "Another chapter.");
    }

    #[test]
    fn dau_trang_tu_ban_dich_khong_bi_ghi_de_trich_doan() {
        let (_d, lib, book) = lib_with_book();
        lib.toggle_bookmark("b1", 0, 1, "Bản dịch đang xem").unwrap();
        lib.edit_paragraph("b1", "orig", 0, 1, "Changed second.").unwrap();
        let m: Vec<Bookmark> = lib.load_bookmarks("b1");
        assert_eq!(m[0].snippet, "Bản dịch đang xem");
        let _ = book;
    }
}
