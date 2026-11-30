//! Bố cục trang sau OCR (docs/DESIGN.md §6.2): dòng chữ có vị trí → đoạn văn và tiêu đề chương.
//!
//! OCR chỉ cho biết "dòng nào ở đâu, cao bao nhiêu". Sách in thể hiện cấu trúc bằng hình thức, không bằng
//! ký tự: đoạn mới = dòng thụt đầu / khoảng cách dọc lớn / dòng trước ngắn hẳn; tiêu đề chương = chữ to hơn
//! thân bài, ngắn, căn giữa hoặc đứng riêng. Module này dựng lại từ các tín hiệu đó, không phụ thuộc engine OCR
//! (Tesseract, ocrs, Windows OCR, macOS Vision đều quy về [`PageLayout`]).

use crate::model::Chapter;
use crate::text;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Một dòng chữ trên trang; toạ độ theo điểm ảnh của ảnh đã OCR, gốc ở góc trên trái.
#[derive(Debug, Clone, Default)]
pub struct LayoutLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Chiều cao hộp chữ của dòng (xấp xỉ cỡ chữ).
    pub h: f32,
    /// Độ tin cậy 0–1 nếu engine có.
    pub conf: Option<f32>,
}

impl LayoutLine {
    pub fn new(text: impl Into<String>, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { text: text.into(), x, y, w, h, conf: None }
    }
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }
}

/// Kết quả OCR một trang: kích thước ảnh và các dòng (thứ tự bất kỳ — [`build_blocks`] tự sắp lại).
#[derive(Debug, Clone, Default)]
pub struct PageLayout {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<LayoutLine>,
}

impl PageLayout {
    /// Văn bản thuần theo thứ tự engine trả về (API cũ của OCR).
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for l in &self.lines {
            out.push_str(&l.text);
            out.push('\n');
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading,
}

/// Một khối nội dung đã dựng: đoạn văn hoặc tiêu đề, kèm trang (0-based) nơi nó bắt đầu.
#[derive(Debug, Clone)]
pub struct Block {
    pub kind: BlockKind,
    pub text: String,
    pub page: usize,
}

static PAGE_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?i)(page\s*|trang\s*)?[-–—.\s]*\d{1,4}[-–—.\s]*$|^[-–—\s]*([ivxlcdm]{1,6})[-–—.\s]*$").unwrap()
});

/// Phần trên/dưới trang (theo tỉ lệ chiều cao) coi là vùng header/footer.
const EDGE_BAND: f32 = 0.08;

fn sorted(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    v
}

/// Phân vị `p` (0–1) của danh sách; rỗng → `default`.
fn percentile(v: &[f32], p: f32, default: f32) -> f32 {
    if v.is_empty() {
        return default;
    }
    let s = sorted(v.to_vec());
    s[((s.len() - 1) as f32 * p).round() as usize]
}

fn key_of(text: &str) -> String {
    text.chars().filter(|c| !c.is_ascii_digit()).collect::<String>().trim().to_lowercase()
}

fn alpha_count(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphabetic()).count()
}

/// Bỏ số trang, header/footer lặp lại theo vị trí (đầu/cuối trang). Trả về các dòng còn lại của mỗi trang.
fn strip_page_furniture(pages: &[PageLayout]) -> Vec<Vec<LayoutLine>> {
    let in_edge = |p: &PageLayout, l: &LayoutLine| {
        let cy = l.y + l.h / 2.0;
        p.height > 0.0 && (cy < p.height * EDGE_BAND || cy > p.height * (1.0 - EDGE_BAND))
    };
    // Tần suất xuất hiện của dòng ở mép trang (bỏ chữ số để "Trang 3" / "Trang 4" cùng khoá).
    let mut freq: HashMap<String, usize> = HashMap::new();
    for p in pages {
        let mut seen = HashSet::new();
        for l in p.lines.iter().filter(|l| in_edge(p, l)) {
            let k = key_of(&l.text);
            if !k.is_empty() && seen.insert(k.clone()) {
                *freq.entry(k).or_default() += 1;
            }
        }
    }
    let threshold = (pages.len() / 3).max(3);
    pages
        .iter()
        .map(|p| {
            p.lines
                .iter()
                .filter(|l| !l.text.trim().is_empty())
                .filter(|l| {
                    if !in_edge(p, l) {
                        return true;
                    }
                    let t = l.text.trim();
                    !(PAGE_NUMBER.is_match(t) || (pages.len() >= 4 && freq.get(&key_of(t)).is_some_and(|n| *n >= threshold)))
                })
                .cloned()
                .collect()
        })
        .collect()
}

/// Cột của một dòng khi sắp theo thứ tự đọc: 0 = cột trái / trang một cột, 1 = cột phải,
/// 2 = dòng vắt ngang hai cột (thường là tiêu đề).
type Col = u8;

/// Tìm khe giữa hai cột (toạ độ x giữa khe). Cần ≥ 8 dòng, mỗi cột ≥ 4 dòng và ≥ 25% số dòng.
fn find_gutter(lines: &[LayoutLine], width: f32) -> Option<(f32, f32)> {
    if lines.len() < 8 || width <= 0.0 {
        return None;
    }
    const BINS: usize = 100;
    let mut cover = [0usize; BINS];
    for l in lines {
        let a = ((l.x / width) * BINS as f32).floor().clamp(0.0, (BINS - 1) as f32) as usize;
        let b = ((l.right() / width) * BINS as f32).ceil().clamp(1.0, BINS as f32) as usize;
        for c in cover.iter_mut().take(b).skip(a) {
            *c += 1;
        }
    }
    let allow = (lines.len() * 15 / 100).max(1);
    // Đoạn liên tiếp dài nhất trong vùng giữa trang mà ít dòng chạm vào.
    let (mut best, mut start) = ((0usize, 0usize), None::<usize>);
    for i in 30..=70usize {
        let free = cover.get(i).is_some_and(|c| i < 70 && *c <= allow);
        match (free, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s > best.1 - best.0 {
                    best = (s, i);
                }
                start = None;
            }
            _ => {}
        }
    }
    if best.1 - best.0 < 2 {
        return None;
    }
    let (g0, g1) = (best.0 as f32 / BINS as f32 * width, best.1 as f32 / BINS as f32 * width);
    let left = lines.iter().filter(|l| l.right() <= g1 && l.center_x() < (g0 + g1) / 2.0).count();
    let right = lines.iter().filter(|l| l.x >= g0 && l.center_x() >= (g0 + g1) / 2.0).count();
    let min_each = (lines.len() / 4).max(4);
    (left >= min_each && right >= min_each).then_some((g0, g1))
}

/// Sắp dòng theo thứ tự đọc: trên xuống dưới; trang hai cột thì hết cột trái rồi mới tới cột phải
/// (dòng vắt ngang chia trang thành các đoạn, mỗi đoạn đọc cột trái trước).
fn reading_order(lines: &[LayoutLine], width: f32) -> Vec<(LayoutLine, Col)> {
    let mut by_y: Vec<LayoutLine> = lines.to_vec();
    by_y.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });
    let Some((g0, g1)) = find_gutter(lines, width) else {
        return by_y.into_iter().map(|l| (l, 0)).collect();
    };
    let mid = (g0 + g1) / 2.0;
    let mut out = Vec::with_capacity(by_y.len());
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let flush = |left: &mut Vec<LayoutLine>, right: &mut Vec<LayoutLine>, out: &mut Vec<(LayoutLine, Col)>| {
        out.extend(left.drain(..).map(|l| (l, 0)));
        out.extend(right.drain(..).map(|l| (l, 1)));
    };
    for l in by_y {
        if l.x < g0 && l.right() > g1 {
            flush(&mut left, &mut right, &mut out);
            out.push((l, 2));
        } else if l.center_x() < mid {
            left.push(l);
        } else {
            right.push(l);
        }
    }
    flush(&mut left, &mut right, &mut out);
    out
}

/// Ghép các mảnh của cùng một hàng chữ mà engine OCR tách rời (từ in nghiêng, dấu gạch, chữ lệch dòng)
/// thành một dòng; chỉ ghép trong cùng một cột và khi hai mảnh nằm sát nhau.
fn merge_row_fragments(ordered: &mut Vec<(LayoutLine, Col)>, body_h: f32) {
    let mut out: Vec<(LayoutLine, Col)> = Vec::with_capacity(ordered.len());
    for (l, col) in ordered.drain(..) {
        if let Some((p, pc)) = out.last_mut() {
            let overlap = p.bottom().min(l.bottom()) - p.y.max(l.y);
            let (left_is_p, gap) = if p.x <= l.x { (true, l.x - p.right()) } else { (false, p.x - l.right()) };
            if *pc == col && overlap >= 0.5 * p.h.min(l.h) && gap > -0.5 * body_h && gap < 1.6 * body_h {
                let (a, b) = if left_is_p { (p.text.clone(), l.text.clone()) } else { (l.text.clone(), p.text.clone()) };
                let (x0, y0) = (p.x.min(l.x), p.y.min(l.y));
                let (x1, y1) = (p.right().max(l.right()), p.bottom().max(l.bottom()));
                *p = LayoutLine { text: format!("{a} {b}"), x: x0, y: y0, w: x1 - x0, h: y1 - y0, conf: None };
                continue;
            }
        }
        out.push((l, col));
    }
    *ordered = out;
}

/// Bỏ dòng chỉ có chữ số / số La Mã ở nửa trên trang (số chương trang trí, số trang đặt ở đầu trang).
fn drop_stray_numerals(ordered: &mut Vec<(LayoutLine, Col)>, page: &PageLayout) {
    ordered.retain(|(l, _)| {
        let t = l.text.trim();
        !(page.height > 0.0 && l.y < page.height * 0.15 && t.chars().count() <= 5 && PAGE_NUMBER.is_match(t))
    });
}

/// Số đo dùng chung cho một trang.
struct PageMetrics {
    body_h: f32,
    /// Khoảng trắng dọc điển hình giữa hai dòng liền nhau trong một đoạn.
    norm_gap: f32,
    /// Lề trái và mép phải điển hình của từng cột (chỉ số = [`Col`]).
    margin: [f32; 3],
    full_right: [f32; 3],
}

fn metrics(ordered: &[(LayoutLine, Col)], body_h: f32) -> PageMetrics {
    let mut gaps = Vec::new();
    for w in ordered.windows(2) {
        if w[0].1 == w[1].1 {
            let g = w[1].0.y - w[0].0.bottom();
            if g > -body_h && g < body_h * 3.0 {
                gaps.push(g.max(0.0));
            }
        }
    }
    let norm_gap = percentile(&gaps, 0.5, body_h * 0.25);
    let col = |c: Col| -> (f32, f32) {
        let xs: Vec<f32> = ordered.iter().filter(|(_, k)| *k == c).map(|(l, _)| l.x).collect();
        let rs: Vec<f32> = ordered.iter().filter(|(_, k)| *k == c).map(|(l, _)| l.right()).collect();
        (percentile(&xs, 0.15, 0.0), percentile(&rs, 0.9, 0.0))
    };
    let (m0, r0) = col(0);
    let (m1, r1) = col(1);
    // Dòng vắt ngang: dùng lề toàn trang.
    let all_x: Vec<f32> = ordered.iter().map(|(l, _)| l.x).collect();
    let all_r: Vec<f32> = ordered.iter().map(|(l, _)| l.right()).collect();
    PageMetrics {
        body_h,
        norm_gap,
        margin: [m0, if m1 > 0.0 { m1 } else { m0 }, percentile(&all_x, 0.15, 0.0)],
        full_right: [r0, if r1 > 0.0 { r1 } else { r0 }, percentile(&all_r, 0.9, 0.0)],
    }
}

fn ends_sentence(s: &str) -> bool {
    s.trim_end().ends_with(['.', '!', '?', '…', '。', '！', '？', '"', '”', '’', '»', ')', ':'])
}

/// Khối đang dựng, trải qua nhiều dòng và nhiều trang.
struct Builder {
    blocks: Vec<Block>,
    cur: String,
    cur_page: usize,
    /// Thông tin dòng trước (đang thuộc `cur`): có ngắn hẳn và kết thúc bằng dấu câu không.
    prev_short_end: bool,
    prev_col: Option<Col>,
    prev_was_heading: bool,
    prev_bottom: f32,
}

impl Builder {
    fn flush(&mut self) {
        let c = text::clean(&self.cur);
        // Mảnh rác (1–2 ký tự, không dấu câu) do OCR nhận nhầm hoa văn/chữ cái đầu đoạn: bỏ.
        let junk = c.chars().count() <= 2 && !ends_sentence(&c);
        if !c.is_empty() && !junk {
            self.blocks.push(Block { kind: BlockKind::Paragraph, text: c, page: self.cur_page });
        }
        self.cur.clear();
        self.prev_short_end = false;
    }
}

/// Dựng các khối (đoạn / tiêu đề) từ các trang liên tiếp. `first_page` là chỉ số trang (0-based) của `pages[0]`
/// trong tài liệu, dùng để gắn `Block::page`. Đoạn bị cắt qua trang được nối lại.
pub fn build_blocks(pages: &[PageLayout], first_page: usize) -> Vec<Block> {
    let kept = strip_page_furniture(pages);

    // Cỡ chữ thân bài của cả tài liệu (theo tỉ lệ với bề rộng trang) làm dự phòng cho trang ít dòng.
    let mut ratios = Vec::new();
    for (p, lines) in pages.iter().zip(&kept) {
        if p.width > 0.0 {
            ratios.extend(lines.iter().filter(|l| alpha_count(&l.text) >= 3).map(|l| l.h / p.width));
        }
    }
    let doc_ratio = percentile(&ratios, 0.5, 0.0);

    let mut b = Builder {
        blocks: Vec::new(),
        cur: String::new(),
        cur_page: first_page,
        prev_short_end: false,
        prev_col: None,
        prev_was_heading: false,
        prev_bottom: 0.0,
    };

    for (pi, (page, lines)) in pages.iter().zip(&kept).enumerate() {
        if lines.is_empty() {
            continue;
        }
        let page_no = first_page + pi;
        let hs: Vec<f32> = lines.iter().filter(|l| alpha_count(&l.text) >= 3).map(|l| l.h).collect();
        let body_h = if hs.len() >= 8 || doc_ratio <= 0.0 { percentile(&hs, 0.5, 20.0) } else { doc_ratio * page.width };
        let mut ordered = reading_order(lines, page.width);
        merge_row_fragments(&mut ordered, body_h);
        drop_stray_numerals(&mut ordered, page);
        if ordered.is_empty() {
            continue;
        }
        let m = metrics(&ordered, body_h);
        // Bề rộng ký tự trung bình của thân bài; chữ tiêu đề (to/đậm) rộng hơn rõ rệt.
        let cws: Vec<f32> = ordered
            .iter()
            .filter(|(l, _)| l.text.chars().count() >= 25)
            .map(|(l, _)| l.w / l.text.chars().count() as f32)
            .collect();
        let body_cw = percentile(&cws, 0.5, 0.0);
        let n = ordered.len();
        // Trang mới: dòng đầu coi như bắt đầu sau khoảng trống, trừ khi nó nối đoạn từ trang trước.
        b.prev_col = None;
        b.prev_was_heading = false;

        for i in 0..n {
            let (line, col) = (&ordered[i].0, ordered[i].1);
            let c = col as usize;
            let same_col_prev = i > 0 && ordered[i - 1].1 == col;
            let same_col_next = i + 1 < n && ordered[i + 1].1 == col;
            let gap_above = if same_col_prev { Some(line.y - ordered[i - 1].0.bottom()) } else { None };
            let gap_below = if same_col_next { Some(ordered[i + 1].0.y - line.bottom()) } else { None };
            let big_gap = m.norm_gap + 0.6 * m.body_h;
            let iso_gap = m.norm_gap + 0.8 * m.body_h;
            let isolated_above = gap_above.is_none_or(|g| g > iso_gap);
            let isolated_below = gap_below.is_none_or(|g| g > iso_gap);
            let text_w = (m.full_right[c] - m.margin[c]).max(1.0);
            let col_center = (m.margin[c] + m.full_right[c]) / 2.0;
            let centered = (line.center_x() - col_center).abs() < text_w * 0.06 && line.w < text_w * 0.75;

            let trimmed = line.text.trim();
            let words = trimmed.split_whitespace().count();
            let chars = trimmed.chars().count();
            let big = line.h >= m.body_h * 1.28;
            let wide = body_cw > 0.0 && chars >= 6 && line.w / chars as f32 >= body_cw * 1.12;
            let short = words <= 14 && chars <= 90 && line.w < text_w * 0.9;
            let letters = alpha_count(trimmed) >= 2;
            let indent_thr = (m.body_h * 0.7).max(page.width * 0.012);
            // Thụt đầu dòng thật nằm trong khoảng vừa phải; lệch quá xa lề thường là OCR bỏ sót chữ đầu dòng.
            let indent_max = (m.body_h * 3.0).max(page.width * 0.07);
            let offset = line.x - m.margin[c];
            let indented = offset > indent_thr && offset <= indent_max;
            let starts_para = indented || gap_above.is_none_or(|g| g > big_gap);
            let next_starts_para = ordered.get(i + 1).is_none_or(|(nl, nc)| {
                *nc != col
                    || (nl.x - m.margin[c] > indent_thr && nl.x - m.margin[c] <= indent_max)
                    || nl.y - line.bottom() > big_gap
            });
            // Điểm hình thức của tiêu đề: chữ to/rộng, căn giữa, đứng riêng (trên/dưới trống hoặc cả hai đầu
            // đều là chỗ bắt đầu đoạn), không kết thúc bằng dấu câu.
            let terminal = ends_sentence(trimmed) || trimmed.ends_with([';', ',']);
            let score = (if big { 2.0 } else { 0.0 })
                + (if wide { 1.5 } else { 0.0 })
                + (if centered { 1.0 } else { 0.0 })
                + (if isolated_above { 1.0 } else { 0.0 })
                + (if isolated_below { 1.0 } else { 0.0 })
                + (if starts_para && next_starts_para { 1.0 } else { 0.0 })
                - (if terminal { 1.5 } else { 0.0 });
            let compact = words <= 10 && line.w < text_w * 0.65;
            let by_size = short && letters && score >= 3.0 && (big || ((wide || centered) && compact));
            // Tiêu đề chỉ khác thân bài ở vị trí (OCR đo cỡ chữ không đáng tin): ngắn, không dấu câu cuối, đầu trang
            // (hoặc sau khoảng trống), có khoảng trống phía dưới rồi mới tới đoạn thụt đầu dòng.
            let by_structure = letters
                && words <= 8
                && line.w < text_w * 0.5
                && !terminal
                && isolated_above
                && starts_para
                && next_starts_para
                && gap_below.is_some_and(|g| g > 1.5 * m.norm_gap + 0.1 * m.body_h)
                && line.y < page.height * 0.35;
            let by_regex = letters
                && chars <= 60
                && text::looks_like_heading(trimmed)
                && (centered || (isolated_above && isolated_below) || (big && isolated_above));
            // Dòng nối tiếp ngay dưới một tiêu đề to (tiêu đề xuống dòng, hoặc "Chương 1" rồi tên chương).
            let continues_heading = b.prev_was_heading
                && same_col_prev
                && letters
                && short
                && gap_above.is_some_and(|g| g < m.body_h * 1.2)
                && (big || centered);
            let is_heading = by_size || by_regex || by_structure || continues_heading;

            if is_heading {
                b.flush();
                if b.prev_was_heading
                    && b.blocks.last().is_some_and(|k| k.kind == BlockKind::Heading)
                    && (continues_heading || gap_above.is_some_and(|g| g < m.body_h * 1.2))
                {
                    if let Some(last) = b.blocks.last_mut() {
                        last.text = format!("{} {}", last.text, text::clean(trimmed));
                    }
                } else {
                    b.blocks.push(Block { kind: BlockKind::Heading, text: text::clean(trimmed), page: page_no });
                }
                b.prev_was_heading = true;
                b.prev_col = Some(col);
                b.prev_bottom = line.bottom();
                continue;
            }

            let gap_break = gap_above.is_some_and(|g| g > big_gap);
            let after_heading = b.prev_was_heading;
            let col_changed = b.prev_col.is_some_and(|pc| pc != col);
            let brk = !b.cur.is_empty() && (gap_break || indented || b.prev_short_end || (after_heading && !col_changed));
            if brk || (after_heading && !b.cur.is_empty()) {
                b.flush();
            }
            if b.cur.is_empty() {
                b.cur_page = page_no;
            }
            text::append_line(&mut b.cur, trimmed);
            b.prev_short_end = (line.right() - m.margin[c]) < 0.75 * text_w && ends_sentence(trimmed);
            b.prev_was_heading = false;
            b.prev_col = Some(col);
            b.prev_bottom = line.bottom();
        }
    }
    b.flush();
    demote_noisy_headings(&mut b.blocks);
    b.blocks
}

/// Quá nhiều "tiêu đề" so với đoạn văn (mục lục, bài thơ in chữ to…) thì chỉ giữ tiêu đề khớp mẫu
/// "Chương…/Chapter…", còn lại coi là đoạn văn thường.
fn demote_noisy_headings(blocks: &mut [Block]) {
    let headings = blocks.iter().filter(|b| b.kind == BlockKind::Heading).count();
    if headings > 3 && headings * 3 > blocks.len() {
        for b in blocks.iter_mut().filter(|b| b.kind == BlockKind::Heading) {
            if !text::looks_like_heading(&b.text) {
                b.kind = BlockKind::Paragraph;
            }
        }
    }
}

/// Chia khối thành chương theo tiêu đề. `None` nếu không đủ tiêu đề để chia (xem quy tắc dưới).
///
/// - ≥ 2 tiêu đề: chia theo chúng; phần trước tiêu đề đầu (nếu có chữ) thành chương `fallback_title`.
/// - đúng 1 tiêu đề ở đầu sách: cả sách là một chương mang tên đó.
/// - ngược lại: `None` (người gọi dùng cách chia khác).
pub fn chapters_from_blocks(blocks: &[Block], fallback_title: &str) -> Option<Vec<Chapter>> {
    let headings = blocks.iter().filter(|b| b.kind == BlockKind::Heading).count();
    let first_is_heading = blocks.first().is_some_and(|b| b.kind == BlockKind::Heading);
    if headings == 0 || (headings == 1 && !first_is_heading) {
        return None;
    }
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut cur = Chapter { title: fallback_title.to_string(), paragraphs: Vec::new() };
    for b in blocks {
        match b.kind {
            BlockKind::Heading => {
                if !cur.paragraphs.is_empty() {
                    chapters.push(cur);
                }
                cur = Chapter { title: b.text.clone(), paragraphs: Vec::new() };
            }
            BlockKind::Paragraph => cur.paragraphs.push(b.text.clone()),
        }
    }
    if !cur.paragraphs.is_empty() {
        chapters.push(cur);
    }
    (!chapters.is_empty()).then_some(chapters)
}

/// Các đoạn văn của khối nằm trong khoảng trang `[start, end)` (0-based); tiêu đề giữa chương thành đoạn thường,
/// tiêu đề trùng `skip_title` (tên chương lấy từ mục lục) ở đầu thì bỏ.
pub fn paragraphs_in_pages(blocks: &[Block], start: usize, end: usize, skip_title: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in blocks.iter().filter(|b| b.page >= start && b.page < end) {
        if out.is_empty() && b.kind == BlockKind::Heading {
            if let Some(t) = skip_title {
                let (a, c) = (key_of(&b.text), key_of(t));
                if a.contains(&c) || c.contains(&a) {
                    continue;
                }
            }
        }
        out.push(b.text.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 1000.0;
    const H: f32 = 1400.0;
    const LINE_H: f32 = 30.0;
    const PITCH: f32 = 40.0;
    const MARGIN: f32 = 100.0;
    const INDENT: f32 = 50.0;
    const FULL: f32 = 800.0;

    /// Dựng trang một cột từ các "đoạn" (mỗi đoạn là danh sách dòng), thụt đầu dòng đầu mỗi đoạn,
    /// không có khoảng cách thêm giữa các đoạn.
    fn page_of(paras: &[&[&str]], top: f32, indent: f32, gap_between: f32) -> (PageLayout, f32) {
        let mut lines = Vec::new();
        let mut y = top;
        for p in paras {
            for (i, t) in p.iter().enumerate() {
                let last = i + 1 == p.len();
                let x = MARGIN + if i == 0 { indent } else { 0.0 };
                let right = if last { x + 330.0 } else { MARGIN + FULL };
                lines.push(LayoutLine::new(*t, x, y, right - x, LINE_H));
                y += PITCH;
            }
            y += gap_between;
        }
        (PageLayout { width: W, height: H, lines }, y)
    }

    fn heading_line(text: &str, y: f32, h: f32) -> LayoutLine {
        let w = 18.0 * text.len() as f32 * h / 40.0;
        LayoutLine::new(text, (W - w) / 2.0, y, w, h)
    }

    fn texts(blocks: &[Block], kind: BlockKind) -> Vec<&str> {
        blocks.iter().filter(|b| b.kind == kind).map(|b| b.text.as_str()).collect()
    }

    #[test]
    fn doan_thut_dau_dong_khong_co_dong_trong() {
        let (page, _) = page_of(
            &[
                &[
                    "Alice was beginning to get very tired of",
                    "sitting by her sister on the bank, and of",
                    "having nothing to do.",
                ],
                &["So she was considering in her own mind", "whether the pleasure would be worth it."],
                &["There was nothing so very remarkable in that", "nor did Alice think it so very much."],
            ],
            200.0,
            INDENT,
            0.0,
        );
        let blocks = build_blocks(&[page], 0);
        assert_eq!(blocks.len(), 3, "{blocks:#?}");
        assert!(blocks[0].text.starts_with("Alice was") && blocks[0].text.ends_with("nothing to do."));
    }

    #[test]
    fn doan_cach_nhau_bang_khoang_trong_khong_thut() {
        let (page, _) = page_of(
            &[
                &["First paragraph runs across", "two lines and then stops."],
                &["Second paragraph also runs", "across two lines here too."],
            ],
            200.0,
            0.0,
            30.0,
        );
        assert_eq!(build_blocks(&[page], 0).len(), 2);
    }

    #[test]
    fn dong_ngan_ket_thuc_bang_dau_cau_la_het_doan() {
        // Không thụt, không có khoảng trống, nhưng dòng cuối đoạn ngắn hẳn và kết thúc bằng dấu chấm.
        let (page, _) = page_of(
            &[
                &["The first paragraph fills the line fully", "and then a short end."],
                &["The second paragraph fills the line fully", "and again ends short."],
            ],
            200.0,
            0.0,
            0.0,
        );
        assert_eq!(build_blocks(&[page], 0).len(), 2);
    }

    #[test]
    fn tieu_de_chu_to_tach_khoi_doan_dau() {
        let (mut page, _) =
            page_of(&[&["Alice was beginning to get very tired of", "sitting by her sister on the bank."]], 400.0, INDENT, 0.0);
        page.lines.push(heading_line("Down the Rabbit-Hole", 200.0, 60.0));
        let blocks = build_blocks(&[page], 0);
        assert_eq!(texts(&blocks, BlockKind::Heading), vec!["Down the Rabbit-Hole"]);
        assert_eq!(texts(&blocks, BlockKind::Paragraph).len(), 1);
        assert!(blocks[0].kind == BlockKind::Heading);
    }

    #[test]
    fn bo_so_trang_va_header_footer() {
        let mut pages = Vec::new();
        for n in 0..6 {
            let (mut p, _) =
                page_of(&[&["Some body text that goes on and on", "for a while and ends here."]], 300.0, INDENT, 0.0);
            p.lines.push(LayoutLine::new(format!("ALICE IN WONDERLAND {n}"), 300.0, 40.0, 400.0, LINE_H));
            p.lines.push(LayoutLine::new(format!("{}", n + 1), 480.0, H - 60.0, 40.0, LINE_H));
            pages.push(p);
        }
        let blocks = build_blocks(&pages, 0);
        assert!(blocks.iter().all(|b| !b.text.contains("ALICE IN") && b.text != "1"), "{blocks:#?}");
        assert!(blocks.iter().all(|b| b.kind == BlockKind::Paragraph));
    }

    #[test]
    fn noi_doan_bi_cat_qua_trang() {
        let (p1, _) = page_of(
            &[&[
                "First para ends cleanly here.",
                "Second para starts here and keeps going on and",
                "on until the page is full of words and",
            ]],
            200.0,
            INDENT,
            0.0,
        );
        // Dòng cuối trang 1 đầy đủ chiều rộng; trang 2 mở đầu bằng dòng không thụt nối tiếp.
        let mut p1 = p1;
        p1.lines[0].w = FULL - INDENT; // dòng đầy
        let (p2, _) = page_of(&[&["then finally finishes on the next page.", "A fresh paragraph follows"]], 200.0, 0.0, 0.0);
        let mut p2 = p2;
        p2.lines[0].w = 330.0;
        let blocks = build_blocks(&[p1, p2], 0);
        let joined = blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("|");
        assert!(joined.contains("full of words and then finally finishes"), "{joined}");
    }

    #[test]
    fn trang_hai_cot_doc_het_cot_trai_roi_cot_phai() {
        let mut lines = Vec::new();
        let left = [
            "L1 left column first line of text",
            "L2 left column second line of text",
            "L3 left column third line of text",
            "L4 left column fourth line of text",
            "L5 left column last line.",
        ];
        let right = [
            "R1 right column first line of text",
            "R2 right column second line of text",
            "R3 right column third line of text",
            "R4 right column fourth line of text",
            "R5 right column last line.",
        ];
        for i in 0..5 {
            lines.push(LayoutLine::new(left[i], 80.0, 300.0 + i as f32 * PITCH, 380.0, LINE_H));
            lines.push(LayoutLine::new(right[i], 540.0, 300.0 + i as f32 * PITCH, 380.0, LINE_H));
        }
        let page = PageLayout { width: W, height: H, lines };
        let blocks = build_blocks(&[page], 0);
        let all: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
        let joined = all.join(" | ");
        let l5 = joined.find("L5").unwrap();
        let r1 = joined.find("R1").unwrap();
        assert!(l5 < r1, "cột trái phải đứng trước cột phải: {joined}");
        assert!(!joined.contains("L1 left column first line of text R1"), "{joined}");
    }

    #[test]
    fn chia_chuong_theo_tieu_de() {
        let mut pages = Vec::new();
        for title in ["Down the Rabbit-Hole", "The Pool of Tears"] {
            let (mut p, _) = page_of(
                &[
                    &["Body text line that is long enough to fill", "and finishes here."],
                    &["Another paragraph of the same chapter", "ends here too."],
                ],
                400.0,
                INDENT,
                0.0,
            );
            p.lines.push(heading_line(title, 200.0, 60.0));
            pages.push(p);
        }
        let blocks = build_blocks(&pages, 0);
        let chapters = chapters_from_blocks(&blocks, "Toàn văn").unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Down the Rabbit-Hole");
        assert_eq!(chapters[1].title, "The Pool of Tears");
        assert_eq!(chapters[0].paragraphs.len(), 2);
    }

    #[test]
    fn tieu_de_khop_mau_chapter_chi_can_dung_rieng() {
        let (mut page, _) = page_of(&[&["Body text line that is long enough to fill", "and finishes here."]], 400.0, INDENT, 0.0);
        page.lines.push(LayoutLine::new("Chapter 2", 420.0, 250.0, 160.0, LINE_H));
        let blocks = build_blocks(&[page], 0);
        assert_eq!(texts(&blocks, BlockKind::Heading), vec!["Chapter 2"]);
    }

    #[test]
    fn dong_than_bai_bat_dau_bang_chu_part_khong_thanh_tieu_de() {
        let (page, _) = page_of(
            &[
                &["Part of the reason was that she had", "never seen such a thing before."],
                &["Chapter and verse were quoted by him", "on every occasion he could."],
            ],
            300.0,
            INDENT,
            0.0,
        );
        let blocks = build_blocks(&[page], 0);
        assert!(blocks.iter().all(|b| b.kind == BlockKind::Paragraph), "{blocks:#?}");
    }

    #[test]
    fn tieu_de_chi_khac_than_bai_o_vi_tri() {
        // OCR đo cỡ chữ không đáng tin (tiêu đề không cao hơn thân bài): ngắn, không dấu câu, đầu trang, có
        // khoảng trống phía dưới rồi tới đoạn thụt đầu dòng.
        let (mut page, _) = page_of(
            &[
                &["Alice was beginning to get very tired of", "sitting by her sister on the bank."],
                &["So she was considering in her own mind", "whether the pleasure would be worth it."],
            ],
            280.0,
            INDENT,
            0.0,
        );
        page.lines.push(LayoutLine::new("The Pool of Tears", MARGIN + INDENT, 200.0, 300.0, LINE_H));
        let blocks = build_blocks(&[page], 0);
        assert_eq!(texts(&blocks, BlockKind::Heading), vec!["The Pool of Tears"], "{blocks:#?}");
    }

    #[test]
    fn dong_ngan_cuoi_trang_khong_dau_cau_khong_thanh_tieu_de() {
        // Dòng đầu trang là đoạn cuối của đoạn trước (kết thúc bằng dấu chấm) → không phải tiêu đề.
        let (mut page, _) = page_of(
            &[
                &["So she called softly after it and the mouse", "turned round."],
                &["It was high time to go for the pool was", "getting quite crowded now."],
            ],
            250.0,
            INDENT,
            0.0,
        );
        page.lines.insert(0, LayoutLine::new("cats and dogs.", MARGIN, 200.0, 200.0, LINE_H));
        let blocks = build_blocks(&[page], 0);
        assert!(blocks.iter().all(|b| b.kind == BlockKind::Paragraph), "{blocks:#?}");
    }

    #[test]
    fn ghep_manh_dong_bi_ocr_tach_roi() {
        let (mut page, _) = page_of(
            &[&[
                "Down, down, down. Would the fall never come to an end! I wonder how",
                "many miles I have fallen by this time she said aloud.",
            ]],
            300.0,
            0.0,
            0.0,
        );
        // Một từ của dòng đầu bị tách thành "dòng" riêng, lệch nhẹ theo chiều dọc.
        page.lines[0].w = 600.0;
        page.lines.push(LayoutLine::new("fancy", MARGIN + 640.0, 305.0, 80.0, LINE_H));
        let blocks = build_blocks(&[page], 0);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].text.contains("how fancy many"), "{}", blocks[0].text);
    }

    #[test]
    fn dong_lech_qua_xa_le_khong_phai_dau_doan() {
        // OCR bỏ sót chữ đầu dòng nên dòng bắt đầu rất xa lề: là phần giữa đoạn, không phải đoạn mới.
        let (mut page, _) = page_of(
            &[&[
                "Alice was beginning to get very tired of",
                "sitting by her sister on the bank and",
                "of having nothing to do at all today.",
            ]],
            300.0,
            INDENT,
            0.0,
        );
        page.lines[1].x = MARGIN + 350.0;
        page.lines[1].w = FULL - 350.0;
        assert_eq!(build_blocks(&[page], 0).len(), 1);
    }

    #[test]
    fn bo_so_chuong_trang_tri_o_dau_trang() {
        let (mut page, _) = page_of(
            &[
                &["Body text line that is long enough to fill", "and finishes here."],
                &["Another paragraph that is long enough to fill", "and ends here too."],
            ],
            400.0,
            INDENT,
            0.0,
        );
        page.lines.push(LayoutLine::new("II", MARGIN, 150.0, 40.0, 50.0));
        page.lines.push(heading_line("The Pool of Tears", 250.0, 60.0));
        let blocks = build_blocks(&[page], 0);
        assert_eq!(texts(&blocks, BlockKind::Heading), vec!["The Pool of Tears"]);
        assert!(blocks.iter().all(|b| b.text != "II"), "{blocks:#?}");
    }

    #[test]
    fn mot_tieu_de_giua_sach_khong_chia_chuong() {
        let blocks = vec![
            Block { kind: BlockKind::Paragraph, text: "a".into(), page: 0 },
            Block { kind: BlockKind::Heading, text: "H".into(), page: 1 },
            Block { kind: BlockKind::Paragraph, text: "b".into(), page: 1 },
        ];
        assert!(chapters_from_blocks(&blocks, "x").is_none());
    }
}
