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
    /// Dòng bắt đầu bằng ký hiệu liệt kê đứng riêng: vị trí x nơi chữ của mục bắt đầu (dòng tiếp theo của mục thụt đúng chỗ này).
    pub hang: Option<f32>,
    /// Dòng là một hàng của bảng (các ô đã gộp lại, thứ tự trái → phải).
    pub table: bool,
}

impl LayoutLine {
    pub fn new(text: impl Into<String>, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { text: text.into(), x, y, w, h, conf: None, hang: None, table: false }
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

/// Token "số trang": chữ số hoặc số La Mã ngắn (i, xii, XLV…), hoặc chỉ toàn dấu câu.
fn is_numeral_token(t: &str) -> bool {
    let t = t.trim_matches(|c: char| !c.is_alphanumeric());
    if t.is_empty() {
        return true;
    }
    let n = t.chars().count();
    if t.chars().all(|c| c.is_ascii_digit()) {
        return n <= 4;
    }
    n <= 6 && t.chars().all(|c| "ivxlcdmIVXLCDM".contains(c))
}

/// Khoá so khớp của một hàng header/footer: bỏ số trang/số La Mã, chỉ giữ chữ cái, viết thường.
fn furniture_key(text: &str) -> String {
    text.split_whitespace()
        .filter(|t| !is_numeral_token(t))
        .flat_map(|t| t.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase))
        .collect()
}

/// Khoảng cách Levenshtein giữa hai chuỗi ký tự.
fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Hai khoá giống nhau (cho phép OCR sai vài ký tự: "ULTRALEABNING" ≈ "ULTRALEARNING").
fn furniture_match(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (ca, cb): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let allowed = ca.len().min(cb.len()) / 7;
    allowed > 0 && ca.len().abs_diff(cb.len()) <= allowed && edit_distance(&ca, &cb) <= allowed
}

/// Một hàng chữ ở mép trên/dưới trang (các mảnh cùng hàng gộp lại), dùng để dò header/footer chạy.
struct EdgeRow {
    top: bool,
    key: String,
    lines: Vec<usize>,
}

/// Số trang lân cận (mỗi phía) được xét khi dò header chạy; sách in hai mặt xen kẽ tên sách / tên chương
/// nên cần đủ rộng để thấy cả hai trang cùng loại.
const FURNITURE_WINDOW: usize = 8;

fn edge_rows(p: &PageLayout, in_edge: impl Fn(&LayoutLine) -> bool) -> Vec<EdgeRow> {
    let mut idx: Vec<usize> =
        (0..p.lines.len()).filter(|&i| !p.lines[i].text.trim().is_empty() && in_edge(&p.lines[i])).collect();
    idx.sort_by(|&a, &b| {
        let (la, lb) = (&p.lines[a], &p.lines[b]);
        (la.y + la.h / 2.0).partial_cmp(&(lb.y + lb.h / 2.0)).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in idx {
        let l = &p.lines[i];
        let cy = l.y + l.h / 2.0;
        match groups.last_mut() {
            Some(g)
                if {
                    let f = &p.lines[g[0]];
                    (cy - (f.y + f.h / 2.0)).abs() < 0.8 * f.h.max(l.h).max(1.0)
                } =>
            {
                g.push(i)
            }
            _ => groups.push(vec![i]),
        }
    }
    groups
        .into_iter()
        .map(|mut g| {
            g.sort_by(|&a, &b| p.lines[a].x.partial_cmp(&p.lines[b].x).unwrap_or(std::cmp::Ordering::Equal));
            let text = g.iter().map(|&i| p.lines[i].text.trim()).collect::<Vec<_>>().join(" ");
            let first = &p.lines[g[0]];
            EdgeRow { top: first.y + first.h / 2.0 < p.height / 2.0, key: furniture_key(&text), lines: g }
        })
        .collect()
}

/// Bỏ số trang, header/footer lặp lại theo vị trí (đầu/cuối trang). Trả về các dòng còn lại của mỗi trang.
///
/// Header chạy có hai dạng: lặp ở rất nhiều trang (tên sách, số trang) hoặc chỉ lặp ở vài trang liền nhau
/// (tên chương, xen kẽ với tên sách ở trang đối diện). Dạng sau dò bằng cách so khớp mờ hàng ở mép trang
/// với các trang lân cận; một tiêu đề chương thật chỉ xuất hiện một lần nên không bị bỏ.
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

    // Hàng mép trang trùng với hàng cùng phía ở trang lân cận → header/footer chạy.
    let rows: Vec<Vec<EdgeRow>> = pages.iter().map(|p| edge_rows(p, |l| in_edge(p, l))).collect();
    let mut drop: Vec<HashSet<usize>> = vec![HashSet::new(); pages.len()];
    if pages.len() >= 3 {
        for (pi, prow) in rows.iter().enumerate() {
            for r in prow.iter().filter(|r| r.key.chars().count() >= 3) {
                let lo = pi.saturating_sub(FURNITURE_WINDOW);
                let hi = (pi + FURNITURE_WINDOW + 1).min(pages.len());
                let repeated = (lo..hi)
                    .filter(|&q| q != pi)
                    .any(|q| rows[q].iter().any(|o| o.top == r.top && furniture_match(&o.key, &r.key)));
                if repeated {
                    drop[pi].extend(r.lines.iter().copied());
                }
            }
        }
    }

    pages
        .iter()
        .enumerate()
        .map(|(pi, p)| {
            p.lines
                .iter()
                .enumerate()
                .filter(|(_, l)| !l.text.trim().is_empty())
                .filter(|(i, l)| {
                    if !in_edge(p, l) {
                        return true;
                    }
                    let t = l.text.trim();
                    !(PAGE_NUMBER.is_match(t)
                        || drop[pi].contains(i)
                        || (pages.len() >= 4 && freq.get(&key_of(t)).is_some_and(|n| *n >= threshold)))
                })
                .map(|(_, l)| l.clone())
                .collect()
        })
        .collect()
}

/// Ký hiệu đầu dòng liệt kê (một mình hoặc đứng riêng thành một mảnh chữ như PDF xuất từ Word).
const BULLETS: &str = "•◦▪▫●○■□‣⁃∙·";

/// Mảnh chữ chỉ là ký hiệu liệt kê: "•", "-", "–", "1.", "a)", "(2)".
fn is_marker_token(t: &str) -> bool {
    static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(?(\d{1,3}|[A-Za-z]|[ivxIVX]{1,4})[.)]$").unwrap());
    let mut it = t.chars();
    match (it.next(), it.next()) {
        (Some(c), None) => BULLETS.contains(c) || "-–—*+".contains(c),
        _ => NUM.is_match(t),
    }
}

fn union_line(p: &LayoutLine, l: &LayoutLine, text: String, hang: Option<f32>) -> LayoutLine {
    let (x0, y0) = (p.x.min(l.x), p.y.min(l.y));
    let (x1, y1) = (p.right().max(l.right()), p.bottom().max(l.bottom()));
    LayoutLine { text, x: x0, y: y0, w: x1 - x0, h: y1 - y0, conf: None, hang, table: false }
}

/// Lớp chữ có sẵn của một số PDF (Internet Archive, Word…) tách từng từ / từng ô thành một "dòng". Ghép các từ nằm
/// sát nhau trên cùng một hàng (khoảng cách nhỏ hơn một chiều cao chữ) trước khi dò cột, kẻo khe giữa các từ bị
/// nhận nhầm là khe giữa hai cột. Khe giữa hai cột thật rộng hơn nhiều nên không bị ghép. Kết quả sắp theo hàng
/// (trên xuống dưới) rồi theo x (trái sang phải) — đây là thứ tự đọc cho trang một cột.
///
/// - Ký hiệu đầu dòng đứng riêng ("•" rồi chữ cách xa) được ghép vào chữ kèm `hang` = vị trí x bắt đầu chữ.
/// - Hàng có ≥ 3 mảnh cách xa nhau, ở trang có ≥ 2 hàng như vậy, là hàng của bảng: gộp thành một dòng `table`.
fn join_words(lines: &[LayoutLine]) -> Vec<LayoutLine> {
    let cy = |l: &LayoutLine| l.y + l.h / 2.0;
    let body = percentile(&lines.iter().filter(|l| alpha_count(&l.text) >= 2).map(|l| l.h).collect::<Vec<_>>(), 0.5, 10.0);
    let mut sorted: Vec<&LayoutLine> = lines.iter().collect();
    sorted.sort_by(|a, b| cy(a).partial_cmp(&cy(b)).unwrap_or(std::cmp::Ordering::Equal));
    // Gom thành hàng theo toạ độ y trung bình của hàng (chữ nghiêng nhẹ vẫn cùng một hàng).
    let mut rows: Vec<Vec<&LayoutLine>> = Vec::new();
    for l in sorted {
        if let Some(r) = rows.last_mut() {
            let mean = r.iter().map(|x| cy(x)).sum::<f32>() / r.len() as f32;
            let h = r.iter().map(|x| x.h).fold(0.0f32, f32::max).max(l.h).max(1.0);
            if (cy(l) - mean).abs() <= 0.5 * h {
                r.push(l);
                continue;
            }
        }
        rows.push(vec![l]);
    }
    let mut row_frags: Vec<Vec<LayoutLine>> = Vec::new();
    for mut r in rows {
        r.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        let mut frags: Vec<LayoutLine> = Vec::new();
        let mut cur: Option<LayoutLine> = None;
        for l in r {
            cur = match cur.take() {
                Some(p)
                    if p.hang.is_none()
                        && is_marker_token(p.text.trim())
                        && l.x - p.right() >= 0.0
                        && l.x - p.right() < 3.0 * body =>
                {
                    let hang = Some(l.x);
                    Some(union_line(&p, l, format!("{} {}", p.text, l.text), hang))
                }
                Some(p) if l.x - p.right() < p.h.min(l.h).max(1.0) => {
                    Some(union_line(&p, l, format!("{} {}", p.text, l.text), p.hang))
                }
                Some(p) => {
                    frags.push(p);
                    Some(l.clone())
                }
                None => Some(l.clone()),
            };
        }
        frags.extend(cur);
        row_frags.push(frags);
    }
    let is_table = row_frags.iter().filter(|f| f.len() >= 3).count() >= 2;
    let mut out = Vec::new();
    for frags in row_frags {
        if is_table && frags.len() >= 3 {
            let mut it = frags.iter();
            if let Some(first) = it.next() {
                let mut row = first.clone();
                for f in it {
                    row = union_line(&row, f, format!("{} {}", row.text, f.text), None);
                }
                row.table = true;
                out.push(row);
            }
        } else {
            out.extend(frags);
        }
    }
    out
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
    // `lines` đã theo hàng rồi tới x (xem `join_words`): giữ nguyên để các ô cùng hàng không bị đảo theo chênh lệch y nhỏ.
    let by_y: Vec<LayoutLine> = lines.to_vec();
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
                let (hang, table) = (if left_is_p { p.hang } else { l.hang }, p.table || l.table);
                *p = LayoutLine { text: format!("{a} {b}"), x: x0, y: y0, w: x1 - x0, h: y1 - y0, conf: None, hang, table };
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
        // Chỉ tính khoảng cách giữa các dòng cỡ thân bài: khối mã/chú thích cỡ nhỏ có dòng sít nhau hơn nhiều và sẽ kéo
        // ngưỡng "khoảng trống giữa hai đoạn" xuống thấp, khiến mọi dòng thân bài bị cắt thành đoạn riêng.
        let body_like = |l: &LayoutLine| l.h >= 0.85 * body_h && l.h <= 1.4 * body_h;
        if w[0].1 == w[1].1 && body_like(&w[0].0) && body_like(&w[1].0) {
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

/// Dòng chỉ gồm chấm dẫn và số trang ("2.1. Phạm vi ........ 4"): dòng của trang mục lục.
static LEADER_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\.\s*){4,}\s*(?:\d{1,4}|[ivxlcIVXLC]{1,6})\s*$|…{2,}\s*\d{1,4}\s*$").unwrap());

/// Tiêu đề của trang mục lục.
static TOC_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*(mục\s+lục|nội\s+dung|danh\s+mục|contents|table\s+of\s+contents)\s*$").unwrap());

/// Tiêu đề đánh số ("1. Mục tiêu", "2.1. Phạm vi", "I. Chung", "A. Phụ lục").
static NUM_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:\d{1,2}(?:\.\d{1,2}){0,3}\.?|[IVXLC]{1,5}\.|[A-Z]\.)\s+\S").unwrap());

/// Mục liệt kê đánh số hoặc chữ ("1. …", "a) …", "(2) …").
static NUM_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(?(?:\d{1,3}|[a-z]|[ivx]{1,4})[.)]\s+\S").unwrap());

/// Dòng bắt đầu bằng ký hiệu gạch đầu dòng (•, ◦…) dính liền chữ ("• Cung cấp…").
fn starts_with_bullet(t: &str) -> bool {
    let mut it = t.chars();
    it.next().is_some_and(|c| BULLETS.contains(c)) && it.next().is_none_or(char::is_whitespace)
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
    /// Mục liệt kê đang dựng: x nơi chữ của mục bắt đầu; dòng thụt đúng chỗ này là phần tiếp của mục.
    item_hang: Option<f32>,
    /// Dòng trước (đang thuộc `cur`) dài gần hết bề rộng chữ.
    prev_full: bool,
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
        item_hang: None,
        prev_full: false,
    };

    for (pi, (page, lines)) in pages.iter().zip(&kept).enumerate() {
        if lines.is_empty() {
            continue;
        }
        let page_no = first_page + pi;
        let hs: Vec<f32> = lines.iter().filter(|l| alpha_count(&l.text) >= 3).map(|l| l.h).collect();
        let body_h = if hs.len() >= 8 || doc_ratio <= 0.0 { percentile(&hs, 0.5, 20.0) } else { doc_ratio * page.width };
        let mut joined = join_words(lines);
        // Trang mục lục: bỏ dòng "tiêu đề ..... số trang"; trang gần như chỉ có chúng thì bỏ luôn tiêu đề "MỤC LỤC".
        let before = joined.len();
        joined.retain(|l| !LEADER_LINE.is_match(l.text.trim()));
        if before - joined.len() >= 3 {
            joined.retain(|l| !TOC_TITLE.is_match(&l.text));
        }
        let mut ordered = reading_order(&joined, page.width);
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
        b.item_hang = None;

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
                b.item_hang = None;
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

            // Hàng của bảng: một đoạn riêng, không dính vào đoạn trước/sau.
            if line.table {
                b.flush();
                b.item_hang = None;
                b.blocks.push(Block { kind: BlockKind::Paragraph, text: text::clean(trimmed), page: page_no });
                b.prev_was_heading = false;
                b.prev_col = Some(col);
                b.prev_bottom = line.bottom();
                continue;
            }
            // Tiêu đề mục đánh số ("1. Mục tiêu tài liệu", "2.1. Phạm vi bao gồm") hoặc dòng ngắn cỡ chữ lớn hơn thân bài,
            // không dấu câu cuối: đoạn riêng (không phải tiêu đề chương), dòng sau bắt đầu đoạn mới.
            let section_title = same_col_next
                && letters
                && words <= 12
                && chars <= 90
                && !terminal
                && line.w < text_w * 0.8
                && !starts_with_bullet(trimmed)
                && line.hang.is_none()
                && (NUM_HEADING.is_match(trimmed) || (words <= 10 && line.h >= m.body_h * 1.08));
            if section_title {
                b.flush();
                b.item_hang = None;
                b.blocks.push(Block { kind: BlockKind::Paragraph, text: text::clean(trimmed), page: page_no });
                b.prev_was_heading = false;
                b.prev_col = Some(col);
                b.prev_bottom = line.bottom();
                continue;
            }

            // Mục liệt kê: ký hiệu đầu dòng luôn mở đoạn mới; dòng tiếp theo thụt đúng chỗ chữ của mục thì nối vào mục
            // (thay vì bị coi là đoạn thụt đầu dòng); dòng lùi hẳn ra lề thì hết mục.
            let bullet = line.hang.is_some() || starts_with_bullet(trimmed);
            let numbered_item = !bullet && NUM_ITEM.is_match(trimmed) && (b.prev_short_end || ends_sentence(&b.cur) || indented);
            let mut item_end = false;
            let mut continues_item = false;
            if !bullet {
                if let Some(h) = b.item_hang {
                    if same_col_prev && !gap_above.is_some_and(|g| g > big_gap) {
                        if (line.x - h).abs() <= m.body_h {
                            continues_item = true;
                        } else if line.x < h - m.body_h {
                            item_end = true;
                        }
                    } else {
                        item_end = true;
                    }
                }
            }
            if bullet {
                b.item_hang = Some(line.hang.unwrap_or(line.x + 1.5 * m.body_h));
            } else if item_end || numbered_item {
                b.item_hang = None;
            }

            // Khoảng trống giữa hai đoạn phải lớn hơn cả mức "điển hình của trang" lẫn khoảng cách dòng thông thường của
            // chính cỡ chữ này (trang nhiều khối mã nhỏ kéo mức điển hình xuống thấp).
            let line_floor = if same_col_prev { 1.15 * line.h.min(ordered[i - 1].0.h) } else { 0.0 };
            let gap_break = gap_above.is_some_and(|g| g > big_gap.max(line_floor));
            let after_heading = b.prev_was_heading;
            let col_changed = b.prev_col.is_some_and(|pc| pc != col);
            // Đầu trang mới mà đoạn trước chưa hết câu (không kết thúc bằng dấu câu): nối tiếp, kể cả khi dòng đầu trang
            // có vẻ thụt đầu dòng.
            let joins_across_page = i == 0 && !b.cur.is_empty() && !ends_sentence(&b.cur) && !bullet && !numbered_item;
            // Khối thụt cả lề (hộp ghi chú, trích dẫn): dòng trước dài hết cỡ mà chưa hết câu thì dòng thụt này là phần tiếp,
            // không phải đoạn mới.
            let block_indent = b.prev_full && !ends_sentence(&b.cur) && !col_changed;
            let indented_para = indented && !continues_item && !joins_across_page && !block_indent;
            let brk = !b.cur.is_empty()
                && (gap_break
                    || indented_para
                    || bullet
                    || numbered_item
                    || item_end
                    || b.prev_short_end
                    || (after_heading && !col_changed));
            if brk || (after_heading && !b.cur.is_empty()) {
                b.flush();
            }
            if b.cur.is_empty() {
                b.cur_page = page_no;
            }
            text::append_line(&mut b.cur, trimmed);
            b.prev_short_end = (line.right() - m.margin[c]) < 0.75 * text_w && ends_sentence(trimmed);
            b.prev_full = (line.right() - m.margin[c]) >= 0.85 * text_w;
            b.prev_was_heading = false;
            b.prev_col = Some(col);
            b.prev_bottom = line.bottom();
        }
    }
    b.flush();
    // Chỉ lọc rác ở trang mà lớp chữ nói chung đã kém (bìa, tay gấp bìa, dấu thư viện…); trang sạch có thể chứa lệnh,
    // mã, tên riêng… trông giống rác nhưng là nội dung thật.
    let page_ratio: Vec<f32> = pages.iter().map(|p| layout_quality(p).1).collect();
    drop_gibberish(&mut b.blocks, |pg| {
        pg.checked_sub(first_page).and_then(|i| page_ratio.get(i)).is_none_or(|r| *r < CLEAN_PAGE)
    });
    demote_noisy_headings(&mut b.blocks);
    b.blocks
}

/// Bỏ khối chữ vô nghĩa; giữ số chương đứng riêng ngay sau dấu hiệu chương ("PRINCIPLE" rồi "6").
fn drop_gibberish(blocks: &mut Vec<Block>, filter_page: impl Fn(usize) -> bool) {
    let mut keep = vec![true; blocks.len()];
    for i in 0..blocks.len() {
        let b = &blocks[i];
        let after_marker = i > 0
            && blocks[i - 1].page == b.page
            && parse_marker(&blocks[i - 1].text).is_some_and(|m| m.num.is_none())
            && standalone_number(&b.text).is_some();
        keep[i] = after_marker || !filter_page(b.page) || !is_gibberish(&b.text, b.kind == BlockKind::Heading);
    }
    let mut it = keep.into_iter();
    blocks.retain(|_| it.next().unwrap_or(true));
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

// ---------------------------------------------------------------------------------------------------------------
// Chữ rác và chất lượng lớp chữ
// ---------------------------------------------------------------------------------------------------------------

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) || ('\u{1E00}'..='\u{1EFF}').contains(&c)
}

fn has_vowel(s: &str) -> bool {
    s.chars().any(|c| matches!(text::fold_vietnamese(c).to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u' | 'y'))
}

/// Từ 1–2 chữ cái thường gặp (Anh, Pháp, Tây Ban Nha, Việt không dấu…). Từ ngắn khác coi là mảnh rác của OCR.
const SHORT_WORDS: &[&str] = &[
    "a", "i", "o", "y", "am", "an", "as", "at", "be", "by", "do", "go", "he", "if", "in", "is", "it", "me", "my", "no", "of",
    "oh", "ok", "on", "or", "so", "to", "up", "us", "we", "ah", "ha", "hi", "mr", "ms", "dr", "st", "vs", "tv", "pc", "de", "la",
    "le", "el", "en", "es", "un", "du", "je", "tu", "il", "ce", "se", "da", "ja", "zu", "al", "ai", "ao", "ba", "bo", "ca", "co",
    "cu", "di", "em", "ta",
];

/// Phân loại một từ: `Some(true)` từ thật, `Some(false)` mảnh rác, `None` bỏ qua (số nhiều chữ số, dấu gạch…).
fn word_quality(tok: &str) -> Option<bool> {
    let core = tok.trim_matches(|c: char| !c.is_alphanumeric());
    if core.is_empty() {
        // Dấu gạch/ngoặc/& đứng riêng là bình thường; ký tự lạ đứng riêng ("@", "?", "°") là rác.
        let normal = tok.chars().all(|c| "-–—&“”‘’\"'()[]/*…".contains(c));
        return if normal { None } else { Some(false) };
    }
    let digits = core.chars().filter(char::is_ascii_digit).count();
    let letters = core.chars().filter(|c| c.is_alphabetic()).count();
    if digits > 0 {
        // "1999", "3rd", "10%" là bình thường; số lẻ một chữ số hoặc lẫn chữ vô nghĩa ("C0", "6") là rác.
        let starts_digit = core.chars().next().is_some_and(|c| c.is_ascii_digit());
        return if letters == 0 || (starts_digit && letters <= 2) { None } else { Some(false) };
    }
    // Ký tự ASCII lạ ("@", "=", "#"…) giữa từ là rác; dấu câu CJK/Unicode (，。…) thì bình thường.
    if core.chars().any(|c| !(c.is_alphabetic() || "'’-.".contains(c) || (!c.is_ascii() && !c.is_alphanumeric()))) {
        return Some(false);
    }
    if !core.chars().any(is_latin) {
        return Some(true); // chữ Hán, Cyrillic, Hy Lạp… không kiểm bằng nguyên âm
    }
    let lower = core.to_lowercase();
    if letters <= 2 {
        let ascii: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
        return Some(SHORT_WORDS.contains(&ascii.as_str()) || (letters == 2 && !ascii.is_ascii()));
    }
    // Chữ hoa chen giữa chữ thường ("aiiaGuam"), thiếu nguyên âm, hoặc một chữ cái lặp ≥ 3 lần liền nhau.
    let chars: Vec<char> = core.chars().collect();
    let inner_upper = chars.len() <= 10 && chars.windows(2).any(|w| w[0].is_lowercase() && w[1].is_uppercase());
    let repeat = chars.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]);
    Some(has_vowel(&lower) && !inner_upper && !repeat)
}

/// (số từ có tính điểm, tỉ lệ từ thật) của một đoạn chữ.
fn text_quality(text: &str) -> (usize, f32) {
    let (mut n, mut good) = (0usize, 0usize);
    for t in text.split_whitespace() {
        if let Some(ok) = word_quality(t) {
            n += 1;
            good += usize::from(ok);
        }
    }
    (n, if n == 0 { 0.0 } else { good as f32 / n as f32 })
}

/// Khối chữ vô nghĩa do OCR đọc nhầm hoa văn / ảnh bìa / dấu thư viện ("ce N e", "Se ine ae e@ e").
/// Tiêu đề (ngắn) bị xét khắt khe hơn đoạn văn.
pub fn is_gibberish(text: &str, heading: bool) -> bool {
    if heading && parse_marker(text).is_some() {
        return false; // "CHAPTER II", "PRINCIPLE 1": số La Mã/số lẻ không phải rác
    }
    let (n, ratio) = text_quality(text);
    if n == 0 {
        return text.chars().filter(|c| c.is_alphabetic()).count() < 2;
    }
    if heading {
        ratio < 0.75 || (n <= 3 && ratio < 1.0)
    } else {
        ratio < 0.6 || (n <= 3 && ratio < 0.8)
    }
}

/// Trang có tỉ lệ từ thật từ mức này trở lên được tin cậy: không lọc chữ rác ở trang đó.
const CLEAN_PAGE: f32 = 0.75;

/// Điểm chất lượng của lớp chữ một trang: (số từ, tỉ lệ từ thật).
pub fn layout_quality(p: &PageLayout) -> (usize, f32) {
    let joined: String = p.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
    text_quality(&joined)
}

/// Lớp chữ có sẵn của trang tệ đến mức nên OCR lại (nếu có engine): đủ nhiều từ mà quá nửa là rác.
pub fn needs_reocr(p: &PageLayout) -> bool {
    let (n, ratio) = layout_quality(p);
    n >= 15 && ratio < 0.6
}

// ---------------------------------------------------------------------------------------------------------------
// Chia chương theo mẫu "CHAPTER / PRINCIPLE / PART / CHƯƠNG / PHẦN + số"
// ---------------------------------------------------------------------------------------------------------------

/// Số La Mã (có sửa lỗi OCR: `l`, `i`, `|`, `!` → I) → chuỗi chuẩn hoá; `None` nếu không phải số La Mã hợp lệ.
fn roman_token(tok: &str) -> Option<String> {
    if tok.is_empty() || tok.chars().count() > 8 {
        return None;
    }
    let up: String = tok
        .chars()
        .map(|c| match c {
            'l' | 'i' | '|' | '!' | '1' => 'I',
            c => c.to_ascii_uppercase(),
        })
        .collect();
    static ROMAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^M{0,3}(CM|CD|D?C{0,3})(XC|XL|L?X{0,3})(IX|IV|V?I{0,3})$").unwrap());
    (up.chars().all(|c| "IVXLCDM".contains(c)) && ROMAN.is_match(&up)).then_some(up)
}

/// Dấu hiệu chương đã phân tích: từ khoá chuẩn hoá ("Chapter"), số ("IV", "12") nếu có, phần tên còn lại ở cùng dòng.
struct Marker {
    kw: &'static str,
    num: Option<String>,
    rest: String,
}

fn parse_marker(raw: &str) -> Option<Marker> {
    let t = raw.trim();
    if t.chars().count() > 120 || t.split_whitespace().count() > 14 {
        return None;
    }
    let first_end = t.find(|c: char| c.is_whitespace() || ":—–".contains(c)).unwrap_or(t.len());
    let (first, mut rest) = (&t[..first_end], t[first_end..].trim_start());
    let kw = match first.trim_matches('.').to_lowercase().as_str() {
        "chapter" => "Chapter",
        "chương" | "chuong" => "Chương",
        // OCR hay tách "PRINCIPLE" thành "PRINCIPL" + "E 5".
        "principle" | "principl" => "Principle",
        "part" => "Part",
        "phần" | "phan" => "Phần",
        _ => return None,
    };
    if first.eq_ignore_ascii_case("principl") {
        if let Some(r) = rest.strip_prefix(['E', 'e']) {
            if r.is_empty() || r.starts_with(char::is_whitespace) {
                rest = r.trim_start();
            }
        }
    }
    // Số: chữ số hoặc La Mã, dừng ở khoảng trắng / dấu hai chấm / gạch.
    let num_end = rest.find(|c: char| c.is_whitespace() || ":—–-.".contains(c)).unwrap_or(rest.len());
    let tok = &rest[..num_end];
    let num = if !tok.is_empty() && tok.len() <= 3 && tok.chars().all(|c| c.is_ascii_digit()) {
        Some(tok.to_string())
    } else {
        roman_token(tok)
    };
    let tail = if num.is_some() { &rest[num_end..] } else { rest };
    let tail = tail.trim_start_matches(|c: char| c.is_whitespace() || ":—–-.".contains(c)).trim();
    if num.is_none() && !tail.is_empty() {
        return None; // "Part of the problem…" không phải dấu hiệu chương
    }
    // Phần còn lại là tên chương (ngắn, không phải câu văn).
    if tail.split_whitespace().count() > 9 || tail.ends_with(['.', '!', '?']) {
        return None;
    }
    Some(Marker { kw, num, rest: tail.to_string() })
}

/// Khối chỉ gồm một số (chữ số hoặc La Mã): số chương đứng riêng.
fn standalone_number(t: &str) -> Option<String> {
    let t = t.trim().trim_matches(|c: char| ":—–-.".contains(c));
    if !t.is_empty() && t.len() <= 3 && t.chars().all(|c| c.is_ascii_digit()) {
        return Some(t.to_string());
    }
    roman_token(t)
}

fn all_caps(s: &str) -> bool {
    let mut it = s.chars().filter(|c| c.is_alphabetic()).peekable();
    it.peek().is_some() && it.all(|c| !c.is_lowercase())
}

/// "FOREWORD" → "Foreword"; chuỗi đã có chữ thường giữ nguyên.
fn sentence_case(s: &str) -> String {
    if !all_caps(s) {
        return s.to_string();
    }
    let lower = s.to_lowercase();
    let mut c = lower.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Tiêu đề phần đầu/cuối sách không mang số ("Foreword", "Conclusion", "Lời nói đầu"…).
static MATTER_HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^(foreword|preface|introduction|prologue|epilogue|afterword|conclusion|acknowledg\w*|appendix|notes|index|bibliography|glossary|references|further\s+reading|about\s+the\s+author|lời\s+(nói\s+đầu|mở\s+đầu|giới\s+thiệu|kết|cảm\s+ơn|tựa)|mở\s+đầu|kết\s+luận|phụ\s+lục|tài\s+liệu\s+tham\s+khảo)\b",
    )
    .unwrap()
});

fn is_matter_heading(b: &Block) -> bool {
    b.kind == BlockKind::Heading && b.text.split_whitespace().count() <= 6 && MATTER_HEADING.is_match(b.text.trim())
}

/// Dòng ngắn nối tiếp dấu hiệu chương coi là một phần tên chương (tên, phụ đề).
fn title_like(b: &Block) -> bool {
    let t = b.text.trim();
    let words = t.split_whitespace().count();
    if t.starts_with(['—', '–', '-']) || words == 0 || words > 12 || t.chars().count() > 90 {
        return false;
    }
    match b.kind {
        BlockKind::Heading => true,
        BlockKind::Paragraph => words <= 8 && !t.ends_with(['.', '!', '?', '"', '”', '’', ',', ';']),
    }
}

/// Số dấu hiệu chương tối thiểu để coi sách có cấu trúc "CHAPTER/PRINCIPLE…" rõ ràng.
const MIN_MARKERS: usize = 3;

/// Giá trị số của số La Mã đã chuẩn hoá ("XII" → 12).
fn roman_value(r: &str) -> Option<u32> {
    let v = |c| match c {
        'I' => Some(1u32),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let vals: Vec<u32> = r.chars().map(v).collect::<Option<_>>()?;
    let mut total = 0;
    for (i, x) in vals.iter().enumerate() {
        if vals.get(i + 1).is_some_and(|n| n > x) {
            total -= *x as i64;
        } else {
            total += *x as i64;
        }
    }
    u32::try_from(total).ok()
}

fn to_roman(mut n: u32) -> String {
    const T: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    for (v, r) in T {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

fn number_value(num: &str) -> Option<(u32, bool)> {
    match num.parse::<u32>() {
        Ok(n) => Some((n, false)),
        Err(_) => roman_value(num).map(|n| (n, true)),
    }
}

/// Một tiêu đề chương dựng từ dấu hiệu: các nhãn ("Chapter IV", "Principle 1") + phần tên.
struct Group {
    labels: Vec<(&'static str, Option<String>)>,
    names: Vec<String>,
    page: usize,
}

impl Group {
    fn text(&self) -> String {
        let head = self
            .labels
            .iter()
            .map(|(kw, n)| n.as_ref().map_or_else(|| kw.to_string(), |n| format!("{kw} {n}")))
            .collect::<Vec<_>>()
            .join(" · ");
        text::clean(&if self.names.is_empty() { head } else { format!("{head} — {}", self.names.join(": ")) })
    }
}

enum Item {
    Block(Block),
    Group(Group),
}

/// Số thứ tự chương phải tăng dần: sửa số OCR sai lệch một nét ("XIII" thay cho "XII") theo số kỳ vọng, và loại
/// dấu hiệu lùi lại (tiêu đề trong phần Ghi chú, "Chapter 3" nhắc lại…). `false` = không phải đầu chương.
fn check_sequence(group: &mut Group, last: &mut HashMap<&'static str, (u32, bool)>) -> bool {
    for (kw, num) in group.labels.iter_mut() {
        let Some((v, roman)) = num.as_deref().and_then(number_value) else {
            // Số bị OCR bỏ sót hẳn ("PRINCIPLE" không kèm số): suy ra từ số trước + 1.
            if let Some(&(p, roman)) = last.get(kw) {
                *num = Some(if roman { to_roman(p + 1) } else { (p + 1).to_string() });
                last.insert(kw, (p + 1, roman));
            }
            continue;
        };
        let prev = last.get(kw).map(|x| x.0);
        let mut value = v;
        if let Some(p) = prev {
            let expected = p + 1;
            if v == expected {
            } else if v == expected + 1
                && roman
                && edit_distance(&to_roman(v).chars().collect::<Vec<_>>(), &to_roman(expected).chars().collect::<Vec<_>>()) <= 1
            {
                value = expected;
                *num = Some(to_roman(expected));
            } else if v <= p {
                return false;
            }
        }
        last.insert(kw, (value, roman));
    }
    true
}

/// Sách có mẫu "CHAPTER/PRINCIPLE/PART/CHƯƠNG/PHẦN + số" lặp lại: dựng lại tiêu đề từ mẫu đó (gộp các dòng tiêu đề
/// kế tiếp vào tên chương), bỏ trang mục lục, và hạ mọi tiêu đề khác (đầu đề mục con, header chạy sót) xuống đoạn
/// thường — trừ Lời nói đầu/Kết luận/Phụ lục… Trả `None` nếu sách không có đủ dấu hiệu (giữ cách chia cũ).
fn promote_markers(blocks: &[Block]) -> Option<Vec<Block>> {
    let marker_of = |b: &Block| -> Option<Marker> {
        let ok_kind = match b.kind {
            BlockKind::Heading => true,
            BlockKind::Paragraph => b.text.split_whitespace().count() <= 4,
        };
        if ok_kind {
            parse_marker(&b.text)
        } else {
            None
        }
    };
    // Trang mục lục: có ≥ 3 dấu hiệu, hoặc nhắc "Chapter/Chương/Principle + số" từ 4 lần trở lên (các dòng mục lục có
    // thể đã bị ghép lại với nhau), hoặc có tiêu đề "MỤC LỤC / CONTENTS".
    static MENTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(chapter|chương|principle)\s*[ivxlc0-9|]{1,6}").unwrap());
    let mut per_page: HashMap<usize, usize> = HashMap::new();
    for b in blocks {
        let n = usize::from(marker_of(b).is_some()).max(MENTION.find_iter(&b.text).count());
        let toc_title = TOC_TITLE.is_match(&b.text);
        if n > 0 || toc_title {
            *per_page.entry(b.page).or_default() += if toc_title { 4 } else { n };
        }
    }
    let toc_page = |p: usize| per_page.get(&p).is_some_and(|n| *n >= 3);
    let starts = blocks.iter().filter(|b| !toc_page(b.page)).filter(|b| marker_of(b).is_some()).count();
    if starts < MIN_MARKERS {
        return None;
    }

    let mut items: Vec<Item> = Vec::with_capacity(blocks.len());
    let mut i = 0;
    while i < blocks.len() {
        let b = &blocks[i];
        if toc_page(b.page) {
            i += 1; // trang mục lục: chữ OCR rối và đã có tiêu đề thật ở các chương, bỏ
            continue;
        }
        if let Some(first) = marker_of(b) {
            let mut g = Group { labels: vec![(first.kw, first.num.clone())], names: Vec::new(), page: b.page };
            if !first.rest.is_empty() {
                g.names.push(first.rest.clone());
            }
            let mut caps = all_caps(&b.text);
            let mut j = i + 1;
            // Số chương bị OCR tách thành khối riêng ("PRINCIPLE" rồi "6").
            if first.num.is_none() {
                if let Some(n) = blocks.get(j).filter(|nb| nb.page == b.page).and_then(|nb| standalone_number(&nb.text)) {
                    g.labels[0].1 = Some(n);
                    j += 1;
                }
            }
            while j < blocks.len() && blocks[j].page == b.page && g.names.len() < 3 && g.labels.len() < 3 {
                let nb = &blocks[j];
                if let Some(m) = marker_of(nb) {
                    if !g.names.is_empty() {
                        break; // dấu hiệu mới sau khi đã có tên: chương kế
                    }
                    g.labels.push((m.kw, m.num));
                    if !m.rest.is_empty() {
                        g.names.push(m.rest);
                    }
                } else if title_like(nb) && (!all_caps(&nb.text) || caps) && (nb.kind == BlockKind::Heading || g.names.len() < 2)
                {
                    caps &= all_caps(&nb.text);
                    g.names.push(nb.text.trim().to_string());
                } else {
                    break;
                }
                j += 1;
            }
            items.push(Item::Group(g));
            i = j;
            continue;
        }
        if b.kind == BlockKind::Heading && is_matter_heading(b) {
            items.push(Item::Block(Block { kind: BlockKind::Heading, text: sentence_case(b.text.trim()), page: b.page }));
        } else {
            items.push(Item::Block(Block { kind: BlockKind::Paragraph, text: b.text.clone(), page: b.page }));
        }
        i += 1;
    }

    let mut last: HashMap<&'static str, (u32, bool)> = HashMap::new();
    let mut out: Vec<Block> = Vec::with_capacity(items.len());
    // Tiêu đề "Acknowledgments" lặp ở trang kế (header chạy sót) không mở chương mới.
    let mut last_matter: Option<(String, usize)> = None;
    for item in items {
        match item {
            Item::Block(b) if b.kind == BlockKind::Heading => {
                let key = key_of(&b.text);
                if last_matter.as_ref().is_some_and(|(k, p)| *k == key && b.page <= p + 3) {
                    last_matter = Some((key, b.page));
                    continue;
                }
                last_matter = Some((key, b.page));
                out.push(b);
            }
            Item::Block(b) => out.push(b),
            Item::Group(mut g) => {
                let ok = check_sequence(&mut g, &mut last);
                out.push(Block {
                    kind: if ok { BlockKind::Heading } else { BlockKind::Paragraph },
                    text: g.text(),
                    page: g.page,
                });
            }
        }
    }
    Some(out)
}

/// Chia khối thành chương theo tiêu đề. `None` nếu không đủ tiêu đề để chia (xem quy tắc dưới).
///
/// - ≥ 2 tiêu đề: chia theo chúng; phần trước tiêu đề đầu (nếu có chữ) thành chương `fallback_title`.
/// - đúng 1 tiêu đề ở đầu sách: cả sách là một chương mang tên đó.
/// - ngược lại: `None` (người gọi dùng cách chia khác).
pub fn chapters_from_blocks(blocks: &[Block], fallback_title: &str) -> Option<Vec<Chapter>> {
    let promoted = promote_markers(blocks);
    let blocks = promoted.as_deref().unwrap_or(blocks);
    // Có cấu trúc chương rõ ràng: phần trước chương đầu (bìa, bản quyền…) gom vào một mục "Mở đầu".
    let fallback_title = if promoted.is_some() { "Mở đầu" } else { fallback_title };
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

    // --- header chạy, chữ rác, mẫu CHAPTER/PRINCIPLE, quyết định OCR lại ---------------------------------------

    /// Trang mô phỏng lớp chữ IA: mỗi từ là một "dòng"; header chạy ở mép trên (số trang rồi tên chương, hoặc ngược lại).
    fn word_page(top_header: &str, body: &str, left_header: bool) -> PageLayout {
        let mut lines = Vec::new();
        let words: Vec<&str> = top_header.split_whitespace().collect();
        let mut x = if left_header { 60.0 } else { 600.0 };
        for w in &words {
            let wd = 14.0 * w.len() as f32 * 0.6;
            lines.push(LayoutLine::new(*w, x, 30.0, wd, 14.0));
            x += wd + 8.0;
        }
        for (row, chunk) in body.split_whitespace().collect::<Vec<_>>().chunks(7).enumerate() {
            let mut x = 100.0;
            for w in chunk {
                let wd = 16.0 * w.len() as f32 * 0.55;
                lines.push(LayoutLine::new(*w, x, 300.0 + row as f32 * 40.0, wd, 16.0));
                x += wd + 6.0;
            }
        }
        PageLayout { width: W, height: H, lines }
    }

    const BODY: &str = "The quick brown fox jumps over the lazy dog and keeps running through the forest until night falls.";

    #[test]
    fn header_chay_chi_lap_o_vai_trang_lien_nhau_bi_bo_ke_ca_khi_ocr_sai_va_tach_tu() {
        let mut pages: Vec<PageLayout> = Vec::new();
        for n in 0..30usize {
            let header = match n {
                // Chương 1 (trang 3–8): tên chương ở trang lẻ, tên sách (có lỗi OCR) ở trang chẵn.
                3..=8 if n % 2 == 1 => format!("THE MIT CHALLENGE {}", n + 10),
                3..=8 if n % 2 == 0 => format!("{} {}", n + 10, if n == 6 { "ULTRALEARNING" } else { "ULTRALEABNING" }),
                _ => format!("{n} xii"),
            };
            pages.push(word_page(&header, BODY, n % 2 == 0));
        }
        // Tiêu đề thật ở giữa trang, chỉ xuất hiện một lần.
        pages[5].lines.push(LayoutLine::new("EPILOGUE", 400.0, 600.0, 200.0, 40.0));
        let kept = strip_page_furniture(&pages);
        for (n, page) in kept.iter().enumerate().take(9).skip(3) {
            let texts: Vec<&str> = page.iter().map(|l| l.text.as_str()).collect();
            assert!(
                !texts.iter().any(|t| ["THE", "MIT", "CHALLENGE", "ULTRALEABNING", "ULTRALEARNING"].contains(t)),
                "trang {n}: {texts:?}"
            );
        }
        assert!(kept[5].iter().any(|l| l.text == "EPILOGUE"), "tiêu đề thật không được bị coi là header");
        // Thân bài còn nguyên.
        assert!(kept[4].iter().any(|l| l.text == "quick"));
    }

    #[test]
    fn header_lap_trong_layout_khong_tao_chuong_moi() {
        let mut pages: Vec<PageLayout> = (0..12).map(|n| word_page(&format!("FOREWORD {}", n + 10), BODY, n % 2 == 1)).collect();
        // Chữ to ở mép trên (header chạy in đậm) cũng không được thành tiêu đề.
        for p in pages.iter_mut() {
            for l in p.lines.iter_mut().filter(|l| l.y < 100.0) {
                l.h = 24.0;
            }
        }
        let blocks = build_blocks(&pages, 0);
        assert!(blocks.iter().all(|b| b.kind == BlockKind::Paragraph && !b.text.contains("FOREWORD")), "{blocks:#?}");
    }

    #[test]
    fn so_la_ma_lan_hoa_thuong_o_header_khong_lam_khoa_khac_nhau() {
        assert_eq!(furniture_key("Xi FOREWORD"), furniture_key("FOREWORD XIV"));
        assert_eq!(furniture_key("14 ULTRALEARNING"), furniture_key("ULTRALEARNING 47"));
        assert!(furniture_match(&furniture_key("ULTRALEABNING 12"), &furniture_key("ULTRALEARNING")));
        assert!(!furniture_match(&furniture_key("METALEARNING"), &furniture_key("RETRIEVAL")));
    }

    #[test]
    fn chu_rac_bi_nhan_ra_nhung_tieng_viet_va_van_ban_that_thi_khong() {
        for junk in [
            "ce N e",
            "Se ine ae e@ e",
            "ee Les Lae e e = e e ee e",
            "Oot ae O8 © Oe",
            "tea 0 6 ees te C0 ? a e 6 ere ony",
            "aiiaGuam m uam al",
        ] {
            assert!(is_gibberish(junk, false), "phải là rác: {junk}");
        }
        for ok in [
            "Ultralearning is like a superpower in our competitive economy.",
            "Chương này chưa dịch sang tiếng Việt — đang hiển thị bản gốc.",
            "Tôi đã đọc cuốn sách ấy ba lần và vẫn chưa chán.",
            "—CAL NEWPORT, author of Digital Minimalism and Deep Work",
            "ISBN 978-0-06-285268-7",
            "春天来了，花儿都开了。",
            "Мы пошли в лес и нашли гриб.",
            "I am a boy. It is I.",
        ] {
            assert!(!is_gibberish(ok, false), "không được coi là rác: {ok}");
        }
        assert!(!is_gibberish("Foreword", true));
        assert!(!is_gibberish("Why Ultralearning Matters", true));
        assert!(!is_gibberish("CHAPTER II", true), "số La Mã của dấu hiệu chương không phải rác");
        assert!(is_gibberish("ce N e", true));
    }

    #[test]
    fn khoi_rac_bi_bo_khi_dung_doan() {
        let (mut p, _) =
            page_of(&[&["A normal paragraph of ordinary words that makes sense", "and ends properly here."]], 300.0, INDENT, 0.0);
        p.lines.push(LayoutLine::new("ee Lae e e = e e ee e", MARGIN, 700.0, 500.0, LINE_H));
        let blocks = build_blocks(&[p], 0);
        assert_eq!(blocks.len(), 1, "{blocks:#?}");
        assert!(blocks[0].text.starts_with("A normal paragraph"));
    }

    fn blk(kind: BlockKind, text: &str, page: usize) -> Block {
        Block { kind, text: text.to_string(), page }
    }

    fn body(page: usize) -> Block {
        blk(BlockKind::Paragraph, "Some ordinary body text that continues on and on for quite a while.", page)
    }

    #[test]
    fn nhan_mau_chapter_principle_gop_dong_tieu_de_va_bo_tieu_de_con() {
        use BlockKind::{Heading as H, Paragraph as P};
        let blocks = vec![
            blk(P, "Cover blurb with some perfectly readable words on it.", 0),
            // Trang mục lục (≥ 3 dấu hiệu trên một trang) bị bỏ.
            blk(H, "CONTENTS", 1),
            blk(P, "CHAPTER I:", 1),
            blk(H, "CHAPTER II: Why It Matters", 1),
            blk(H, "CHAPTER III: How To", 1),
            blk(H, "FOREWORD", 2),
            body(2),
            blk(H, "CHAPTER |", 4),
            blk(H, "Can You Get an MIT Education Without Going to MIT?", 4),
            blk(H, "THE MIT CHALLENGE", 4), // chữ hoa sau tên thường: tiêu đề mục con, không nuốt vào tên chương
            body(4),
            blk(H, "A SUBSECTION", 5),
            body(5),
            blk(H, "CHAPTER II", 8),
            blk(H, "Why Ultralearning Matters", 8),
            body(8),
            blk(H, "CHAPTER III", 12),
            blk(H, "PRINCIPL E 1", 12),
            blk(H, "Metalearning", 12),
            blk(P, "First Draw a Map", 12),
            blk(P, "Everybody has a plan until they get punched", 12),
            body(12),
            blk(H, "CHAPTER IV", 16),
            blk(H, "PRINCIPLE", 16), // số bị OCR bỏ sót: suy ra từ thứ tự
            blk(H, "Focus", 16),
            body(16),
            blk(H, "CHAPTER Vl", 20), // OCR đọc V thành "Vl": sửa theo số kỳ vọng
            blk(H, "Directness", 20),
            body(20),
            blk(H, "CONCLUSION", 24),
            body(24),
            blk(H, "CHAPTER II", 28), // lặp lại trong phần Ghi chú: số lùi, không mở chương
            body(28),
        ];
        let ch = chapters_from_blocks(&blocks, "Sách").unwrap();
        let titles: Vec<&str> = ch.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Mở đầu",
                "Foreword",
                "Chapter I — Can You Get an MIT Education Without Going to MIT?",
                "Chapter II — Why Ultralearning Matters",
                "Chapter III · Principle 1 — Metalearning: First Draw a Map",
                "Chapter IV · Principle 2 — Focus",
                "Chapter V — Directness",
                "Conclusion",
            ]
        );
        // Tiêu đề mục con thành đoạn thường; trang mục lục không để lại gì.
        assert!(ch[2].paragraphs.iter().any(|p| p == "THE MIT CHALLENGE"));
        assert!(ch.iter().all(|c| c.paragraphs.iter().all(|p| !p.starts_with("CONTENTS"))));
        // Epigraph (câu dài, không phải tên) không bị nuốt vào tiêu đề.
        assert!(ch[4].paragraphs.iter().any(|p| p.starts_with("Everybody has a plan")));
        // Dấu hiệu lùi số ở Ghi chú thành đoạn thường của chương cuối.
        assert!(ch[7].paragraphs.iter().any(|p| p == "Chapter II"));
    }

    #[test]
    fn mau_chuong_tieng_viet_va_it_dau_hieu_thi_giu_cach_cu() {
        use BlockKind::{Heading as H, Paragraph as P};
        let viet = vec![
            blk(H, "CHƯƠNG 1", 1),
            blk(H, "Khởi đầu", 1),
            body(1),
            blk(H, "Một mục con", 2),
            body(2),
            blk(H, "CHƯƠNG 2", 5),
            blk(H, "Hành trình", 5),
            body(5),
            blk(H, "CHƯƠNG 3", 9),
            body(9),
        ];
        let ch = chapters_from_blocks(&viet, "Sách").unwrap();
        let titles: Vec<&str> = ch.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Chương 1 — Khởi đầu", "Chương 2 — Hành trình", "Chương 3"]);

        // Chỉ hai dấu hiệu: không đủ để coi là có cấu trúc, tiêu đề giữ nguyên như trước.
        let few = vec![
            blk(H, "Down the Rabbit-Hole", 0),
            body(0),
            blk(H, "The Pool of Tears", 3),
            blk(P, "Text of the second chapter goes here.", 3),
        ];
        let ch = chapters_from_blocks(&few, "Alice").unwrap();
        assert_eq!(ch.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Down the Rabbit-Hole", "The Pool of Tears"]);
    }

    #[test]
    fn quyet_dinh_ocr_lai_trang_co_lop_chu_te() {
        let junk = "ee Les Lae e e = e e ee e Se ine ae e@ e ce N e tea 0 6 ees te C0 ? a e 6 ere ony oO o- @.@ ® ° e e ee";
        let bad = word_page("", junk, true);
        assert!(needs_reocr(&bad), "{:?}", layout_quality(&bad));
        let good = word_page("", BODY, true);
        assert!(!needs_reocr(&good), "{:?}", layout_quality(&good));
        // Quá ít chữ (trang gần trắng) thì chưa đủ cơ sở để OCR lại.
        let sparse = word_page("", "ee ae e", true);
        assert!(!needs_reocr(&sparse));
        let viet = word_page(
            "",
            "Chương này chưa dịch sang tiếng Việt và đang hiển thị bản gốc của sách nên bạn hãy bấm nút dịch.",
            true,
        );
        assert!(!needs_reocr(&viet));
    }

    #[test]
    fn ghep_tu_cung_hang_truoc_khi_do_cot_khong_nham_thanh_hai_cot() {
        // Tiêu đề to gồm nhiều "từ" rời, mỗi từ một dòng: không được xáo thành hai cột.
        let mut lines = Vec::new();
        let mut x = 100.0;
        for w in ["Can", "You", "Get", "an", "MIT"] {
            lines.push(LayoutLine::new(w, x, 130.0, 60.0, 22.0));
            x += 68.0;
        }
        let mut x = 100.0;
        for w in ["Education", "Without"] {
            lines.push(LayoutLine::new(w, x, 162.0, 120.0, 23.0));
            x += 128.0;
        }
        for (i, w) in "Only a few hours left I caught myself glancing out the window".split(' ').enumerate() {
            lines.push(LayoutLine::new(w, 100.0 + i as f32 * 55.0, 292.0, 50.0, 11.0));
        }
        let rows = join_words(&lines);
        let texts: Vec<&str> = rows.iter().map(|l| l.text.as_str()).collect();
        assert!(texts.contains(&"Can You Get an MIT"), "{texts:?}");
        assert!(texts.contains(&"Education Without"), "{texts:?}");
    }

    // --- PDF chữ thường: gạch đầu dòng, tiêu đề đánh số, bảng, mục lục, nối đoạn qua trang -------------------------

    /// Mục gạch đầu dòng kiểu Word: "•" là một mảnh chữ riêng (nhỏ, lệch y), chữ của mục bắt đầu ở x = `hang`.
    fn bullet_item(y: f32, hang: f32, rows: &[&str]) -> Vec<LayoutLine> {
        let mut v = vec![LayoutLine::new("•", hang - 40.0, y + 12.0, 10.0, 10.0)];
        for (i, t) in rows.iter().enumerate() {
            let last = i + 1 == rows.len();
            let w = if last { 380.0 } else { MARGIN + FULL - hang };
            v.push(LayoutLine::new(*t, hang, y + i as f32 * PITCH, w, LINE_H));
        }
        v
    }

    #[test]
    fn dong_tiep_cua_gach_dau_dong_noi_vao_muc_va_tieu_de_danh_so_la_doan_rieng() {
        let (mut p, y) = page_of(
            &[&[
                "Tài liệu này cung cấp hướng dẫn chi tiết về việc vận hành và cấu hình hệ thống",
                "đã được xây dựng cho quản trị viên.",
            ]],
            300.0,
            0.0,
            0.0,
        );
        let mut lines = std::mem::take(&mut p.lines);
        // Tiêu đề đánh số cao hơn thân bài một chút, đứng riêng, rồi tới đoạn thân bài.
        let title = LayoutLine::new("1. Mục tiêu tài liệu", MARGIN, y + 30.0, 330.0, 34.0);
        lines.push(title);
        let (body, y2) = page_of(
            &[&["Mục tiêu cụ thể của tài liệu này bao gồm các nội dung sau đây và còn nhiều hơn nữa", "được liệt kê bên dưới:"]],
            y + 90.0,
            0.0,
            0.0,
        );
        lines.extend(body.lines);
        let mut y = y2 + 20.0;
        for rows in [
            vec![
                "Cung cấp cho quản trị viên hệ thống nền tảng kiến thức cần thiết để triển khai",
                "cấu hình và vận hành OpenShift ACM.",
            ],
            vec![
                "Hỗ trợ đội ngũ kỹ thuật hiểu rõ kiến trúc Hub và Spoke, cơ chế quản lý đa cụm và khả",
                "năng áp dụng chính sách tập trung.",
            ],
            vec!["Định nghĩa các quy trình chuẩn cho các tác vụ thường gặp như import cụm, tạo cụm mới."],
        ] {
            lines.extend(bullet_item(y, 160.0, &rows));
            y += rows.len() as f32 * PITCH + 12.0;
        }
        let page = PageLayout { width: W, height: H, lines };
        let blocks = build_blocks(&[page], 0);
        let texts: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts.len(), 6, "{texts:#?}");
        assert!(texts[0].ends_with("quản trị viên."), "{texts:#?}");
        assert_eq!(texts[1], "1. Mục tiêu tài liệu");
        assert!(texts[2].starts_with("Mục tiêu cụ thể") && texts[2].ends_with("bên dưới:"), "{texts:#?}");
        assert!(
            texts[3].starts_with("• Cung cấp") && texts[3].ends_with("OpenShift ACM."),
            "dòng tiếp phải nối vào bullet: {texts:#?}"
        );
        assert!(texts[4].starts_with("• Hỗ trợ") && texts[4].ends_with("chính sách tập trung."), "{texts:#?}");
        assert!(texts[5].starts_with("• Định nghĩa"), "{texts:#?}");
    }

    #[test]
    fn tieu_de_danh_so_nhieu_cap_va_dong_dai_ket_thuc_bang_cham_khong_nham() {
        let (mut p, y) = page_of(
            &[&["Đoạn dẫn nhập của tài liệu nói về nhiều điều khác nhau rất dài", "và kết thúc ở đây."]],
            300.0,
            0.0,
            0.0,
        );
        p.lines.push(LayoutLine::new("2. Phạm vi tài liệu", MARGIN, y + 20.0, 300.0, 34.0));
        p.lines.push(LayoutLine::new("2.1. Phạm vi bao gồm", MARGIN, y + 70.0, 320.0, 34.0));
        // Mục danh sách đánh số: câu hoàn chỉnh kết thúc bằng dấu chấm, không phải tiêu đề.
        p.lines.push(LayoutLine::new(
            "6. Chọn tab MultiClusterHub rồi bấm Create MultiClusterHub.",
            MARGIN,
            y + 130.0,
            600.0,
            LINE_H,
        ));
        p.lines.push(LayoutLine::new(
            "7. Nhập tên và bấm Create để hoàn tất việc khởi tạo đối tượng.",
            MARGIN,
            y + 170.0,
            700.0,
            LINE_H,
        ));
        let blocks = build_blocks(&[p], 0);
        let texts: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts[1], "2. Phạm vi tài liệu", "{texts:#?}");
        assert_eq!(texts[2], "2.1. Phạm vi bao gồm", "{texts:#?}");
        assert_eq!(texts.len(), 5, "{texts:#?}");
        assert!(texts[3].starts_with("6. Chọn tab") && texts[4].starts_with("7. Nhập tên"), "{texts:#?}");
    }

    #[test]
    fn dong_cuoi_trang_chua_het_cau_noi_voi_dau_trang_sau_ke_ca_khi_dau_trang_thut_le() {
        let (a, _) = page_of(
            &[&["Thân bài của trang một nói về nhiều chuyện rất dài dòng và kéo mãi", "Cô ấy lấy một cái lọ xuống"]],
            300.0,
            INDENT,
            0.0,
        );
        // Đầu trang sau trông như đoạn thụt đầu dòng (OCR/xuất PDF), nhưng câu ở trang trước chưa kết thúc.
        let (b, _) = page_of(
            &[&["về những chiếc kệ mà cô ấy với tới được từ chỗ đứng.", "Câu kế tiếp nằm ngay sau đó."]],
            300.0,
            INDENT,
            0.0,
        );
        let blocks = build_blocks(&[a, b], 0);
        assert_eq!(blocks.len(), 1, "{blocks:#?}");
        assert!(blocks[0].text.contains("cái lọ xuống về những chiếc kệ"), "{blocks:#?}");

        // Nếu trang trước đã hết câu thì đầu trang sau vẫn là đoạn mới.
        let (a, _) = page_of(
            &[&["Thân bài của trang một nói về nhiều chuyện rất dài dòng và kéo mãi", "Cô ấy lấy một cái lọ xuống."]],
            300.0,
            INDENT,
            0.0,
        );
        let (b, _) = page_of(
            &[&["Về những chiếc kệ mà cô ấy với tới được từ chỗ đứng.", "Câu kế tiếp nằm ngay sau đó."]],
            300.0,
            INDENT,
            0.0,
        );
        assert_eq!(build_blocks(&[a, b], 0).len(), 2);
    }

    fn cell(text: &str, x: f32, y: f32) -> LayoutLine {
        LayoutLine::new(text, x, y, 12.0 * text.chars().count() as f32 * 0.6, 22.0)
    }

    #[test]
    fn hang_cua_bang_giu_thu_tu_trai_sang_phai_va_khong_dinh_voi_dong_sau() {
        let mut lines = Vec::new();
        // Hàng tiêu đề: y lệch nhẹ ngược chiều x (như file Word xuất ra) — không được đảo thứ tự cột.
        for (t, x, y) in [
            ("Phiên bản", 100.0, 400.4),
            ("Ngày", 300.0, 400.3),
            ("Người thực hiện", 500.0, 400.2),
            ("Mô tả thay đổi", 700.0, 399.9),
        ] {
            lines.push(cell(t, x, y));
        }
        for (t, x) in [("1.0", 100.0), ("04/2026", 300.0), ("Quản trị", 500.0), ("Khởi tạo tài liệu", 700.0)] {
            lines.push(cell(t, x, 450.0));
        }
        let (body, _) =
            page_of(&[&["Đoạn văn thường nằm ngay sau bảng và dài đủ để tính là thân bài", "kết thúc ở đây."]], 120.0, 0.0, 0.0);
        let (more, _) =
            page_of(&[&["Một đoạn nữa ở phía dưới bảng để có thêm dữ liệu cho lề trang", "kết thúc ở đây."]], 560.0, 0.0, 0.0);
        lines.extend(body.lines);
        lines.extend(more.lines);
        let blocks = build_blocks(&[PageLayout { width: W, height: H, lines }], 0);
        let texts: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
        assert!(texts.contains(&"Phiên bản Ngày Người thực hiện Mô tả thay đổi"), "{texts:#?}");
        assert!(texts.contains(&"1.0 04/2026 Quản trị Khởi tạo tài liệu"), "{texts:#?}");
        assert!(
            !texts.iter().any(|t| t.contains("kết thúc ở đây. Một đoạn nữa") || t.contains("Khởi tạo tài liệu Một")),
            "{texts:#?}"
        );
    }

    #[test]
    fn trang_muc_luc_co_dau_cham_dan_bi_bo() {
        let toc = PageLayout {
            width: W,
            height: H,
            lines: vec![
                LayoutLine::new("MỤC LỤC", 400.0, 120.0, 200.0, 40.0),
                LayoutLine::new("I. Thông tin chung .......................... 4", MARGIN, 300.0, 700.0, LINE_H),
                LayoutLine::new("1. Mục tiêu tài liệu ..................... 4", MARGIN, 340.0, 650.0, LINE_H),
                LayoutLine::new("II. Quản lý cụm ................ 6", MARGIN, 380.0, 600.0, LINE_H),
                LayoutLine::new("2. Khởi tạo cụm . . . . . . . . . 9", MARGIN, 420.0, 600.0, LINE_H),
            ],
        };
        let (body, _) =
            page_of(&[&["Nội dung thật của tài liệu bắt đầu từ trang này và dài đủ", "kết thúc ở đây."]], 300.0, INDENT, 0.0);
        let blocks = build_blocks(&[toc, body], 0);
        assert_eq!(blocks.len(), 1, "{blocks:#?}");
        assert!(blocks[0].text.starts_with("Nội dung thật"));
    }

    #[test]
    fn hop_ghi_chu_thut_ca_le_la_mot_doan_khong_bi_cat_moi_dong() {
        let (mut p, y) = page_of(
            &[&["Đoạn thân bài ở lề trái nói về nhiều điều khác nhau và kéo dài cả dòng", "rồi kết thúc ở đây."]],
            300.0,
            0.0,
            0.0,
        );
        // Hộp ghi chú: mọi dòng thụt cùng một khoảng, dòng đầu dài hết cỡ, chưa hết câu.
        p.lines.push(LayoutLine::new(
            "Lưu ý: Token service account cần có quyền cluster-admin hoặc ít",
            MARGIN + 60.0,
            y + 30.0,
            740.0,
            LINE_H,
        ));
        p.lines.push(LayoutLine::new(
            "nhất là quyền tạo namespace và deployment trong namespace open-cluster",
            MARGIN + 60.0,
            y + 70.0,
            740.0,
            LINE_H,
        ));
        p.lines.push(LayoutLine::new("management-agent.", MARGIN + 60.0, y + 110.0, 200.0, LINE_H));
        let blocks = build_blocks(&[p], 0);
        assert_eq!(blocks.len(), 2, "{blocks:#?}");
        assert!(
            blocks[1].text.starts_with("Lưu ý:") && blocks[1].text.ends_with("open-cluster management-agent."),
            "{blocks:#?}"
        );
    }
}
