//! Xuất Kindle KF8 (.azw3), chỉ phần KF8 (không kèm MOBI 6) — đúng loại file Calibre gọi là "AZW3".
//!
//! Bố cục bám theo file Calibre sinh (đã đối chiếu từng byte bằng `calibre-debug --inspect-mobi`):
//!
//! ```text
//! bản ghi 0       PalmDOC + MOBI header (bản 8, dài 264) + EXTH + tên đầy đủ + 8192 byte đệm
//! 1..=n           văn bản, mỗi bản ghi 4096 byte trước nén (PalmDOC LZ77) + phần đuôi:
//!                 byte UTF-8 bị cắt ngang (multibyte) rồi TBS (chỉ mục chương chạm vào bản ghi)
//! n+1             một byte 0 (Calibre cũng có)
//! ...             chỉ mục mảnh (FRAG/"chunk") + CNCX, chỉ mục khung (SKEL), chỉ mục mục lục (NCX) + CNCX
//! ...             FDST (ranh giới luồng: 0 = HTML, 1 = CSS), FLIS, FCIS, EOF
//! ```
//!
//! Văn bản KF8 gồm từng "file" HTML tách làm khung (skeleton: `<html>…<body aid=…>` rỗng) và các mảnh
//! (≤ 8 KB, cắt ở ranh giới đoạn) chèn vào trong `<body>`. Mỗi chương là một file.
//! Ảnh trong thân sách chưa có (mô hình sách của BookUp chỉ có chữ); ảnh bìa JPEG (nếu có) là bản ghi tài nguyên duy nhất.

use crate::model::{Book, ResolvedChapter};
use anyhow::{bail, Result};
use sha2::{Digest, Sha256};
use std::path::Path;

const RECORD_SIZE: usize = 4096;
/// Kích thước mảnh tối đa (Calibre/kindlegen dùng ~8 KB).
const CHUNK_MAX: usize = 8192;
const NULL: u32 = 0xFFFF_FFFF;
/// Bản ghi INDX/CNCX tối đa (offset trong IDXT chỉ có 2 byte).
const INDX_MAX: usize = 0xF000;

const CSS: &str = "body{margin:0;padding:0}\n\
h2{text-align:center;font-weight:bold;margin:2em 0 1em;page-break-before:always}\n\
p{text-indent:1.2em;margin:0 0 .4em;text-align:justify}\n\
p.first{text-indent:0}\n";

pub fn azw3(book: &Book, chapters: &[ResolvedChapter], lang: &str, cover: Option<&[u8]>, out: &Path) -> Result<()> {
    let bytes = build(book, chapters, lang, cover)?;
    std::fs::write(out, bytes)?;
    Ok(())
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

// ───────────────────────── mã hóa số ─────────────────────────

/// Số nguyên độ dài thay đổi "xuôi": 7 bit mỗi byte, byte CUỐI có bit cao (định dạng chỉ mục MOBI).
fn vwi(mut v: u32) -> Vec<u8> {
    let mut b = vec![(v & 0x7F) as u8 | 0x80];
    v >>= 7;
    while v > 0 {
        b.push((v & 0x7F) as u8);
        v >>= 7;
    }
    b.reverse();
    b
}

/// Dạng "ngược": byte ĐẦU có bit cao (đọc từ cuối bản ghi về trước — kích thước phần đuôi).
fn vwi_backward(v: u32) -> Vec<u8> {
    let mut b = vwi(v);
    let last = b.len() - 1;
    b[last] &= 0x7F;
    b[0] |= 0x80;
    b
}

fn be32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_be_bytes());
}
fn be16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_be_bytes());
}
fn pad4(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}

// ───────────────────────── PalmDOC LZ77 ─────────────────────────

fn is_literal(c: u8) -> bool {
    c == 0 || (0x09..=0x7F).contains(&c)
}

/// Nén PalmDOC một bản ghi (≤ 4096 byte). Khớp dài 3–10 byte trong 2047 byte trước, "dấu cách + ASCII" gộp
/// thành một byte, byte nhị phân đi theo nhóm ≤ 8 có tiền tố độ dài.
pub(crate) fn palmdoc_compress(data: &[u8]) -> Vec<u8> {
    let n = data.len();
    let mut out = Vec::with_capacity(n);
    let hash = |i: usize| ((data[i] as usize) << 8 ^ (data[i + 1] as usize) << 4 ^ data[i + 2] as usize) & 0xFFF;
    let mut head = vec![usize::MAX; 0x1000];
    let mut prev = vec![usize::MAX; n];
    let insert = |i: usize, head: &mut [usize], prev: &mut [usize]| {
        if i + 3 <= n {
            let h = hash(i);
            prev[i] = head[h];
            head[h] = i;
        }
    };
    let mut i = 0;
    while i < n {
        if i + 3 <= n {
            let (mut best_len, mut best_dist) = (0usize, 0usize);
            let mut cand = head[hash(i)];
            let mut tries = 0;
            let max = (n - i).min(10);
            while cand != usize::MAX && i - cand <= 2047 && tries < 64 {
                let l = (0..max).take_while(|&k| data[cand + k] == data[i + k]).count();
                if l > best_len {
                    (best_len, best_dist) = (l, i - cand);
                    if l == max {
                        break;
                    }
                }
                cand = prev[cand];
                tries += 1;
            }
            if best_len >= 3 {
                let code = 0x8000 | (best_dist << 3) as u16 | (best_len - 3) as u16;
                out.extend_from_slice(&code.to_be_bytes());
                for k in i..i + best_len {
                    insert(k, &mut head, &mut prev);
                }
                i += best_len;
                continue;
            }
        }
        let c = data[i];
        if c == b' ' && i + 1 < n && (0x40..=0x7F).contains(&data[i + 1]) {
            out.push(data[i + 1] ^ 0x80);
            insert(i, &mut head, &mut prev);
            insert(i + 1, &mut head, &mut prev);
            i += 2;
        } else if is_literal(c) {
            out.push(c);
            insert(i, &mut head, &mut prev);
            i += 1;
        } else {
            let start = i;
            while i < n && i - start < 8 && !is_literal(data[i]) {
                insert(i, &mut head, &mut prev);
                i += 1;
            }
            out.push((i - start) as u8);
            out.extend_from_slice(&data[start..i]);
        }
    }
    out
}

// ───────────────────────── chỉ mục INDX ─────────────────────────

/// Một thẻ trong bảng TAGX: (mã thẻ, số giá trị mỗi mục, mặt nạ bit trong byte điều khiển).
type Tag = (u8, u8, u8);

/// Chuỗi trong bản ghi CNCX; trả offset `số_bản_ghi << 16 | vị_trí`.
#[derive(Default)]
struct Cncx {
    records: Vec<Vec<u8>>,
}

impl Cncx {
    fn add(&mut self, s: &str) -> u32 {
        let mut item = vwi(s.len() as u32);
        item.extend_from_slice(s.as_bytes());
        if self.records.last().is_none_or(|r| r.len() + item.len() > INDX_MAX) {
            self.records.push(Vec::new());
        }
        let idx = self.records.len() - 1;
        let rec = self.records.last_mut().expect("vừa thêm");
        let off = rec.len() as u32;
        rec.extend_from_slice(&item);
        ((idx as u32) << 16) | off
    }
    fn finish(mut self) -> Vec<Vec<u8>> {
        for r in &mut self.records {
            pad4(r);
        }
        self.records
    }
}

/// Dựng một chỉ mục: bản ghi đầu (TAGX + nhãn cuối của từng bản ghi dữ liệu) rồi các bản ghi dữ liệu.
/// `entries`: (nhãn, giá trị theo thứ tự thẻ — mỗi thẻ một danh sách, rỗng = vắng mặt).
fn build_index(tags: &[Tag], entries: &[(String, Vec<Vec<u32>>)], cncx_count: usize) -> Vec<Vec<u8>> {
    // Mã hóa từng mục.
    let encoded: Vec<Vec<u8>> = entries
        .iter()
        .map(|(label, values)| {
            let mut e = vec![label.len() as u8];
            e.extend_from_slice(label.as_bytes());
            let mut ctrl = 0u8;
            for ((_, per, mask), vals) in tags.iter().zip(values) {
                if vals.is_empty() {
                    continue;
                }
                let count = (vals.len() / *per as usize) as u8;
                let shift = mask.trailing_zeros();
                debug_assert!(count << shift & !mask == 0, "số giá trị không vừa mặt nạ");
                ctrl |= count << shift;
            }
            e.push(ctrl);
            for v in values.iter().flatten() {
                e.extend(vwi(*v));
            }
            e
        })
        .collect();

    // Chia vào các bản ghi dữ liệu.
    let mut groups: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0;
    let mut size = 0;
    for (i, e) in encoded.iter().enumerate() {
        let need = e.len() + 2;
        if i > start && 192 + size + need + 16 > INDX_MAX {
            groups.push(start..i);
            start = i;
            size = 0;
        }
        size += need;
    }
    groups.push(start..encoded.len());

    let mut data_records = Vec::new();
    for g in &groups {
        let mut r = b"INDX".to_vec();
        for v in [192, 0, 1, 0, 0 /* IDXT, điền sau */, g.len() as u32, NULL, NULL] {
            be32(&mut r, v);
        }
        r.resize(192, 0);
        let mut offsets = Vec::new();
        for e in &encoded[g.clone()] {
            offsets.push(r.len() as u16);
            r.extend_from_slice(e);
        }
        pad4(&mut r);
        let idxt = r.len() as u32;
        r[20..24].copy_from_slice(&idxt.to_be_bytes());
        r.extend_from_slice(b"IDXT");
        for o in offsets {
            be16(&mut r, o);
        }
        pad4(&mut r);
        data_records.push(r);
    }

    // Bản ghi đầu.
    let mut tagx = b"TAGX".to_vec();
    be32(&mut tagx, 12 + 4 * (tags.len() as u32 + 1));
    be32(&mut tagx, 1); // một byte điều khiển
    for (tag, per, mask) in tags {
        tagx.extend_from_slice(&[*tag, *per, *mask, 0]);
    }
    tagx.extend_from_slice(&[0, 0, 0, 1]);

    let mut h = b"INDX".to_vec();
    for v in [
        192,
        0,
        0,
        2,
        0, /* IDXT, điền sau */
        data_records.len() as u32,
        65001,
        NULL,
        entries.len() as u32,
        0,
        0,
        0,
        cncx_count as u32,
    ] {
        be32(&mut h, v);
    }
    h.resize(180, 0);
    be32(&mut h, 192); // vị trí TAGX
    h.resize(192, 0);
    h.extend_from_slice(&tagx);
    let mut offsets = Vec::new();
    for g in &groups {
        offsets.push(h.len() as u16);
        let last = &entries[g.end - 1].0;
        h.push(last.len() as u8);
        h.extend_from_slice(last.as_bytes());
        be16(&mut h, g.len() as u16);
    }
    pad4(&mut h);
    let idxt = h.len() as u32;
    h[20..24].copy_from_slice(&idxt.to_be_bytes());
    h.extend_from_slice(b"IDXT");
    for o in offsets {
        be16(&mut h, o);
    }
    pad4(&mut h);

    let mut out = vec![h];
    out.extend(data_records);
    out
}

// ───────────────────────── TBS ─────────────────────────

/// Một mục mục lục (NCX) theo vị trí trong văn bản.
struct NcxEntry {
    start: usize,
    len: usize,
}

/// Chuỗi TBS cho bản ghi [rec_start, rec_start+rec_len) — mục lục phẳng (mọi mục ở độ sâu 0), giống Calibre:
/// giá trị đầu = chỉ số mục đầu tiên chạm bản ghi << 3 | cờ; cờ 0b10 → loại TBS (8),
/// 0b100 → số mục chạm bản ghi (khi > 1), 0b1 → mục cuối "trùm" cả bản ghi.
fn tbs(ncx: &[NcxEntry], rec_start: usize, rec_len: usize) -> Vec<u8> {
    let rec_end = rec_start + rec_len;
    let touching: Vec<(usize, &NcxEntry)> =
        ncx.iter().enumerate().filter(|(_, e)| e.start < rec_end && e.start + e.len > rec_start).collect();
    let mut raw = Vec::new();
    if let (Some((first, _)), Some((_, last))) = (touching.first(), touching.last()) {
        let spans = last.start < rec_start && last.start + last.len > rec_end;
        let mut flags = 0b10;
        if touching.len() > 1 {
            flags |= 0b100;
        }
        if spans {
            flags |= 0b1;
        }
        raw.extend(vwi(((*first as u32) << 3) | flags));
        raw.extend(vwi(8));
        if touching.len() > 1 {
            raw.push(touching.len().min(255) as u8);
        }
        if spans {
            raw.extend(vwi(0));
        }
    }
    // Kích thước (tính cả chính nó) ở cuối, đọc ngược.
    let mut lsize = 1;
    loop {
        let enc = vwi_backward((raw.len() + lsize) as u32);
        if enc.len() == lsize {
            raw.extend(enc);
            return raw;
        }
        lsize += 1;
    }
}

// ───────────────────────── văn bản ─────────────────────────

/// Mã aid kiểu Calibre (cơ số 32).
fn aid(mut n: usize) -> String {
    const D: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
    let mut s = Vec::new();
    loop {
        s.push(D[n % 32]);
        n /= 32;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

struct Skel {
    start: usize,
    len: usize,
    chunks: usize,
}
struct Chunk {
    insert_pos: usize,
    selector: String,
    file: usize,
    seq: usize,
    start_pos: usize,
    len: usize,
}

struct Text {
    bytes: Vec<u8>,
    /// Độ dài luồng 0 (HTML); phần sau là CSS.
    html_len: usize,
    skels: Vec<Skel>,
    chunks: Vec<Chunk>,
    /// (vị trí bắt đầu, số thứ tự mảnh đầu) của từng chương.
    starts: Vec<(usize, usize)>,
}

fn build_text(book: &Book, chapters: &[ResolvedChapter], lang: &str) -> Text {
    let mut t = Text { bytes: Vec::new(), html_len: 0, skels: Vec::new(), chunks: Vec::new(), starts: Vec::new() };
    let book_title = esc(&book.title);
    for (fi, ch) in chapters.iter().enumerate() {
        let a = aid(fi);
        let head = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\">\n  <head>\n    <title>{book_title}</title>\n    \
<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n  <link rel=\"stylesheet\" type=\"text/css\" href=\"kindle:flow:0001?mime=text/css\"/>\n</head>\n  <body aid=\"{a}\">"
        );
        let tail = "\n</body>\n</html>\n";
        let skel_start = t.bytes.len();
        t.bytes.extend_from_slice(head.as_bytes());
        t.bytes.extend_from_slice(tail.as_bytes());
        let skel_len = head.len() + tail.len();

        // Các phần tử thân chương, gom thành mảnh ≤ CHUNK_MAX (một đoạn quá dài thành mảnh riêng).
        let mut pieces = vec![format!("<h2>{}</h2>\n", esc(&ch.title))];
        for (i, p) in ch.paragraphs.iter().enumerate() {
            let cls = if i == 0 { " class=\"first\"" } else { "" };
            pieces.push(format!("<p{cls}>{}</p>\n", esc(p)));
        }
        let mut chunks: Vec<String> = Vec::new();
        for p in pieces {
            match chunks.last_mut() {
                Some(c) if c.len() + p.len() <= CHUNK_MAX => c.push_str(&p),
                _ => chunks.push(p),
            }
        }
        let selector = format!("P-//*[@aid='{a}']");
        let insert_base = skel_start + head.len();
        let mut cp = 0;
        t.starts.push((insert_base, t.chunks.len()));
        for c in &chunks {
            t.chunks.push(Chunk {
                insert_pos: insert_base + cp,
                selector: selector.clone(),
                file: fi,
                seq: t.chunks.len(),
                start_pos: cp,
                len: c.len(),
            });
            t.bytes.extend_from_slice(c.as_bytes());
            cp += c.len();
        }
        t.skels.push(Skel { start: skel_start, len: skel_len, chunks: chunks.len() });
    }
    t.html_len = t.bytes.len();
    t.bytes.extend_from_slice(CSS.as_bytes());
    t
}

/// Mã ngôn ngữ MOBI (trường locale trong header); 0 = không rõ.
fn mobi_locale(lang: &str) -> u32 {
    match crate::text::lang_base(lang).as_str() {
        "zh" => 4,
        "cs" => 5,
        "da" => 6,
        "de" => 7,
        "el" => 8,
        "en" => 9,
        "es" => 10,
        "fi" => 11,
        "fr" => 12,
        "he" => 13,
        "hu" => 14,
        "it" => 16,
        "ja" => 17,
        "ko" => 18,
        "nl" => 19,
        "no" | "nb" => 20,
        "pl" => 21,
        "pt" => 22,
        "ro" => 24,
        "ru" => 25,
        "sv" => 29,
        "th" => 30,
        "tr" => 31,
        "id" => 33,
        "uk" => 34,
        "vi" => 42,
        _ => 0,
    }
}

fn exth(records: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (t, data) in records {
        be32(&mut body, *t);
        be32(&mut body, 8 + data.len() as u32);
        body.extend_from_slice(data);
    }
    let mut e = b"EXTH".to_vec();
    be32(&mut e, 12 + body.len() as u32);
    be32(&mut e, records.len() as u32);
    e.extend(body);
    pad4(&mut e);
    e
}

/// Tên cơ sở dữ liệu PDB: ASCII, ≤ 31 byte.
fn pdb_name(title: &str) -> Vec<u8> {
    let mut s: Vec<u8> = crate::text::slugify(title).replace('-', "_").into_bytes();
    s.truncate(31);
    s.resize(32, 0);
    s
}

pub(crate) fn build(book: &Book, chapters: &[ResolvedChapter], lang: &str, cover: Option<&[u8]>) -> Result<Vec<u8>> {
    // Chỉ nhận JPEG (bìa thư viện luôn là JPEG); dữ liệu lạ thì bỏ bìa chứ không làm hỏng file.
    let cover = cover.filter(|c| c.len() > 4 && c.starts_with(&[0xFF, 0xD8]) && c.len() < 0x00FF_0000);
    if chapters.is_empty() {
        bail!("Sách không có chương nào để xuất.");
    }
    let lang = if lang.trim().is_empty() || lang == "und" { "en" } else { lang.trim() };
    let text = build_text(book, chapters, lang);
    if text.bytes.len() / RECORD_SIZE >= 0xFFF0 {
        bail!("Sách quá lớn cho định dạng Kindle (hơn 250 MB chữ).");
    }

    // Mục lục: mỗi chương một mục, dài tới đầu chương sau (chương cuối: tới hết luồng HTML).
    let ncx: Vec<NcxEntry> = text
        .starts
        .iter()
        .enumerate()
        .map(|(i, (s, _))| {
            let end = text.starts.get(i + 1).map(|(n, _)| *n).unwrap_or(text.html_len);
            NcxEntry { start: *s, len: end - s }
        })
        .collect();

    let mut records: Vec<Vec<u8>> = vec![Vec::new()]; // bản ghi 0 điền sau

    // Bản ghi văn bản.
    let mut pos = 0;
    while pos < text.bytes.len() {
        let end = (pos + RECORD_SIZE).min(text.bytes.len());
        let mut r = palmdoc_compress(&text.bytes[pos..end]);
        // Byte còn lại của ký tự UTF-8 bị cắt ở ranh giới bản ghi.
        let overlap: Vec<u8> = text.bytes[end..].iter().take(3).take_while(|b| (0x80..0xC0).contains(*b)).copied().collect();
        r.extend_from_slice(&overlap);
        r.push(overlap.len() as u8);
        r.extend(tbs(&ncx, pos, end - pos));
        records.push(r);
        pos = end;
    }
    let text_records = records.len() - 1;
    records.push(vec![0]);

    // Chỉ mục mảnh.
    let first_non_text = records.len();
    let chunk_index = records.len();
    let mut cncx = Cncx::default();
    let chunk_entries: Vec<(String, Vec<Vec<u32>>)> = text
        .chunks
        .iter()
        .map(|c| {
            (
                format!("{:010}", c.insert_pos),
                vec![
                    vec![cncx.add(&c.selector)],
                    vec![c.file as u32],
                    vec![c.seq as u32],
                    vec![c.start_pos as u32, c.len as u32],
                ],
            )
        })
        .collect();
    let cncx_recs = cncx.finish();
    records.extend(build_index(&[(2, 1, 1), (3, 1, 2), (4, 1, 4), (6, 2, 8)], &chunk_entries, cncx_recs.len()));
    records.extend(cncx_recs);

    // Chỉ mục khung (Calibre: "các giá trị phải lặp hai lần").
    let skel_index = records.len();
    let skel_entries: Vec<(String, Vec<Vec<u32>>)> = text
        .skels
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (st, ln, n) = (s.start as u32, s.len as u32, s.chunks as u32);
            (format!("SKEL{i:010}"), vec![vec![n, n], vec![st, ln, st, ln]])
        })
        .collect();
    records.extend(build_index(&[(1, 1, 3), (6, 2, 12)], &skel_entries, 0));

    // Mục lục.
    let ncx_index = records.len();
    let mut cncx = Cncx::default();
    let ncx_entries: Vec<(String, Vec<Vec<u32>>)> = ncx
        .iter()
        .zip(&text.starts)
        .zip(chapters)
        .enumerate()
        .map(|(i, ((e, (_, fid)), ch))| {
            let label = if ch.title.trim().is_empty() { format!("{}", i + 1) } else { ch.title.clone() };
            (
                format!("{i:02X}"),
                vec![vec![e.start as u32], vec![e.len as u32], vec![cncx.add(&label)], vec![0], vec![*fid as u32, 0]],
            )
        })
        .collect();
    let cncx_recs = cncx.finish();
    records.extend(build_index(&[(1, 1, 1), (2, 1, 2), (3, 1, 4), (4, 1, 8), (6, 2, 0x80)], &ncx_entries, cncx_recs.len()));
    records.extend(cncx_recs);

    // Tài nguyên: ảnh bìa (kindle:embed:0001).
    let first_resource = match cover {
        Some(c) => {
            records.push(c.to_vec());
            (records.len() - 1) as u32
        }
        None => NULL,
    };

    // FDST: luồng 0 = HTML, luồng 1 = CSS.
    let fdst_index = records.len();
    let mut fdst = b"FDST".to_vec();
    for v in [12, 2, 0, text.html_len as u32, text.html_len as u32, text.bytes.len() as u32] {
        be32(&mut fdst, v);
    }
    records.push(fdst);
    let flis_index = records.len();
    records.push(
        [
            &b"FLIS"[..],
            &[0, 0, 0, 8, 0, 0x41, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 1, 0, 3, 0, 0, 0, 3, 0, 0, 0, 1],
            &[0xFF; 4],
        ]
        .concat(),
    );
    let fcis_index = records.len();
    let mut fcis = b"FCIS".to_vec();
    for v in [0x14, 0x10, 2, 0, text.bytes.len() as u32, 0, 0x28, 0, 0x28, 8, 0x0001_0001, 0] {
        be32(&mut fcis, v);
    }
    records.push(fcis);
    records.push(vec![0xE9, 0x8E, 0x0D, 0x0A]);

    // Định danh ổn định theo sách + nội dung xuất (gửi lại cùng bản thì Kindle giữ vị trí đọc).
    let digest = {
        let mut h = Sha256::new();
        h.update(book.id.as_bytes());
        h.update(lang.as_bytes());
        for c in chapters {
            h.update(c.title.as_bytes());
            h.update([0]);
        }
        h.finalize()
    };
    let uid = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    let asin = uuid::Builder::from_random_bytes(digest[..16].try_into().expect("16 byte")).into_uuid().to_string();

    let mut ex: Vec<(u32, Vec<u8>)> = Vec::new();
    if let Some(a) = book.author.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        ex.push((100, a.as_bytes().to_vec()));
    }
    ex.push((113, asin.as_bytes().to_vec()));
    ex.push((125, (cover.is_some() as u32).to_be_bytes().to_vec()));
    if cover.is_some() {
        ex.push((129, b"kindle:embed:0001".to_vec()));
        ex.push((201, 0u32.to_be_bytes().to_vec())); // bìa = tài nguyên 0
        ex.push((203, 0u32.to_be_bytes().to_vec())); // không phải bìa giả
    }
    ex.push((131, 0u32.to_be_bytes().to_vec()));
    for (t, v) in [(204u32, 200u32), (205, 2), (206, 9), (207, 0)] {
        ex.push((t, v.to_be_bytes().to_vec()));
    }
    ex.push((501, b"EBOK".to_vec()));
    ex.push((503, book.title.as_bytes().to_vec()));
    ex.push((524, lang.as_bytes().to_vec()));
    ex.push((535, b"0730-890adc2".to_vec()));
    let exth = exth(&ex);

    let title = book.title.as_bytes();
    let mut r0 = Vec::new();
    be16(&mut r0, 2); // nén PalmDOC
    be16(&mut r0, 0);
    be32(&mut r0, text.bytes.len() as u32);
    be16(&mut r0, text_records as u16);
    be16(&mut r0, RECORD_SIZE as u16);
    be16(&mut r0, 0); // không mã hóa
    be16(&mut r0, 0);
    r0.extend_from_slice(b"MOBI");
    for v in [264, 2, 65001, uid, 8] {
        be32(&mut r0, v);
    }
    for _ in 0..10 {
        be32(&mut r0, NULL); // 40..80: chỉ mục từ điển/phụ
    }
    let full_name_offset = 16 + 264 + exth.len();
    for v in [
        first_non_text as u32,
        full_name_offset as u32,
        title.len() as u32,
        mobi_locale(lang),
        0,
        0,
        8, // phiên bản tối thiểu
        first_resource,
        0,
        0,
        0,
        0,
        0x50, // có EXTH
    ] {
        be32(&mut r0, v);
    }
    r0.extend_from_slice(&[0; 32]);
    for v in [NULL, NULL, 0, 0, 0, 0, 0] {
        be32(&mut r0, v); // 164..192: DRM: không có
    }
    for v in [
        fdst_index as u32,
        2,
        fcis_index as u32,
        1,
        flis_index as u32,
        1,
        0,
        0,
        NULL, // SRCS
        0,
        NULL,
        NULL,
        0b11, // đuôi bản ghi: multibyte + TBS
        ncx_index as u32,
        chunk_index as u32,
        skel_index as u32,
        NULL, // DATP
        NULL, // guide
        NULL,
        0,
        NULL,
        0,
    ] {
        be32(&mut r0, v);
    }
    debug_assert_eq!(r0.len(), 16 + 264);
    r0.extend(exth);
    r0.extend_from_slice(title);
    r0.extend_from_slice(&[0; 8192]);
    records[0] = r0;

    // Header PDB.
    let n = records.len();
    let now = chrono::Utc::now().timestamp().max(0) as u32;
    let mut out = pdb_name(&book.title);
    be16(&mut out, 0);
    be16(&mut out, 0);
    for v in [now, now, 0, 0, 0, 0] {
        be32(&mut out, v);
    }
    out.extend_from_slice(b"BOOKMOBI");
    be32(&mut out, (2 * n - 1) as u32);
    be32(&mut out, 0);
    be16(&mut out, n as u16);
    let mut off = 78 + 8 * n + 2;
    for (i, r) in records.iter().enumerate() {
        be32(&mut out, off as u32);
        be32(&mut out, (2 * i) as u32 & 0x00FF_FFFF);
        off += r.len();
    }
    be16(&mut out, 0);
    for r in &records {
        out.extend_from_slice(r);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Giải nén PalmDOC (cho test).
    pub(crate) fn palmdoc_decompress(d: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < d.len() {
            let c = d[i];
            i += 1;
            match c {
                1..=8 => {
                    out.extend_from_slice(&d[i..i + c as usize]);
                    i += c as usize;
                }
                0 | 0x09..=0x7F => out.push(c),
                0xC0..=0xFF => {
                    out.push(b' ');
                    out.push(c ^ 0x80);
                }
                _ => {
                    let m = ((c as usize) << 8 | d[i] as usize) & 0x3FFF;
                    i += 1;
                    let (dist, len) = (m >> 3, (m & 7) + 3);
                    for _ in 0..len {
                        out.push(out[out.len() - dist]);
                    }
                }
            }
        }
        out
    }

    #[test]
    fn nen_palmdoc_giai_nen_lai_dung() {
        let samples: Vec<Vec<u8>> = vec![
            b"".to_vec(),
            b"a".to_vec(),
            b"abcabcabcabcabcabc hello Hello world world world".to_vec(),
            "Tiếng Việt có dấu: ằ ẳ ẵ ặ — “ngoặc” ‘đơn’ \u{1}\u{2}\u{8}\0 \t\n".repeat(60).into_bytes(),
            (0..=255u8).cycle().take(4096).collect(),
            vec![b'x'; 4096],
        ];
        for s in samples {
            let c = palmdoc_compress(&s);
            assert_eq!(palmdoc_decompress(&c), s);
        }
        let s = "Lặp lại nhiều lần. ".repeat(200).into_bytes();
        assert!(palmdoc_compress(&s[..4096]).len() < 1500, "phải nén được");
    }

    #[test]
    fn vwi_xuoi_va_nguoc() {
        assert_eq!(vwi(0), vec![0x80]);
        assert_eq!(vwi(15), vec![0x8F]);
        assert_eq!(vwi(492), vec![0x03, 0xEC]);
        assert_eq!(vwi_backward(4), vec![0x84]);
        assert_eq!(vwi_backward(200), vec![0x81, 0x48]);
    }

    #[test]
    fn tbs_khop_calibre() {
        // Số liệu lấy từ file Calibre sinh (calibre-debug --inspect-mobi): 3 chương trong một bản ghi.
        let ncx = [NcxEntry { start: 407, len: 918 }, NcxEntry { start: 1325, len: 816 }, NcxEntry { start: 2141, len: 311 }];
        assert_eq!(tbs(&ncx, 0, 2895), vec![0x86, 0x88, 3, 0x84]);
        // Sách 20 chương: bản ghi 2 chứa cuối chương 1 và đầu chương 2.
        let ncx: Vec<NcxEntry> =
            [(389, 4566), (4955, 4662), (9617, 4694)].iter().map(|&(start, len)| NcxEntry { start, len }).collect();
        assert_eq!(tbs(&ncx, 4096, 4096), vec![0x86, 0x88, 2, 0x84]);
        assert_eq!(tbs(&ncx, 8192, 4096), vec![0x8E, 0x88, 2, 0x84]);
        // Không chạm mục nào: chỉ có byte kích thước.
        assert_eq!(tbs(&ncx, 20000, 4096), vec![0x81]);
        // Một mục trùm cả bản ghi.
        let big = [NcxEntry { start: 10, len: 100_000 }];
        assert_eq!(tbs(&big, 8192, 4096), vec![0x83, 0x88, 0x80, 0x84]);
    }

    // ───── bộ đọc tối giản để kiểm cấu trúc file vừa ghi ─────

    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_be_bytes(b[o..o + 4].try_into().unwrap())
    }
    fn u16_at(b: &[u8], o: usize) -> u16 {
        u16::from_be_bytes(b[o..o + 2].try_into().unwrap())
    }
    fn read_vwi(b: &[u8], pos: &mut usize) -> u32 {
        let mut v = 0u32;
        loop {
            let c = b[*pos];
            *pos += 1;
            v = (v << 7) | (c & 0x7F) as u32;
            if c & 0x80 != 0 {
                return v;
            }
        }
    }
    /// Bỏ phần đuôi bản ghi văn bản (TBS rồi multibyte), trả phần dữ liệu nén.
    fn strip_trailing(r: &[u8], flags: u32) -> &[u8] {
        let mut end = r.len();
        for bit in 1..16 {
            if flags & (1 << bit) != 0 {
                // Kích thước đọc ngược: đi lùi tới byte có bit cao (byte đầu của số).
                let mut v = 0u32;
                let mut shift = 0;
                let mut i = end;
                loop {
                    i -= 1;
                    let c = r[i];
                    v |= ((c & 0x7F) as u32) << shift;
                    shift += 7;
                    if c & 0x80 != 0 || end - i >= 4 {
                        break;
                    }
                }
                end -= v as usize;
            }
        }
        if flags & 1 != 0 {
            end -= (r[end - 1] & 3) as usize + 1;
        }
        &r[..end]
    }
    type Entry = (String, std::collections::BTreeMap<u8, Vec<u32>>);
    /// Đọc một chỉ mục: (nhãn, {thẻ: giá trị}).
    fn read_index(recs: &[&[u8]], first: usize) -> Vec<Entry> {
        let h = recs[first];
        assert_eq!(&h[..4], b"INDX");
        let ndata = u32_at(h, 24) as usize;
        let tagx = u32_at(h, 180) as usize;
        assert_eq!(&h[tagx..tagx + 4], b"TAGX");
        let tl = u32_at(h, tagx + 4) as usize;
        assert_eq!(u32_at(h, tagx + 8), 1);
        let tags: Vec<[u8; 4]> = h[tagx + 12..tagx + tl].chunks(4).map(|c| c.try_into().unwrap()).collect();
        let mut out = Vec::new();
        for d in &recs[first + 1..first + 1 + ndata] {
            assert_eq!(&d[..4], b"INDX");
            let idxt = u32_at(d, 20) as usize;
            assert_eq!(&d[idxt..idxt + 4], b"IDXT");
            let n = u32_at(d, 24) as usize;
            for k in 0..n {
                let mut p = u16_at(d, idxt + 4 + 2 * k) as usize;
                let ll = d[p] as usize;
                let label = String::from_utf8(d[p + 1..p + 1 + ll].to_vec()).unwrap();
                p += 1 + ll;
                let ctrl = d[p];
                p += 1;
                let mut m = std::collections::BTreeMap::new();
                for t in &tags {
                    if t[3] == 1 {
                        continue;
                    }
                    let count = (ctrl & t[2]) >> t[2].trailing_zeros();
                    let vals: Vec<u32> = (0..count as usize * t[1] as usize).map(|_| read_vwi(d, &mut p)).collect();
                    if !vals.is_empty() {
                        m.insert(t[0], vals);
                    }
                }
                out.push((label, m));
            }
        }
        out
    }
    fn cncx_str(recs: &[&[u8]], first_cncx: usize, off: u32) -> String {
        let r = recs[first_cncx + (off >> 16) as usize];
        let mut p = (off & 0xFFFF) as usize;
        let n = read_vwi(r, &mut p) as usize;
        String::from_utf8(r[p..p + n].to_vec()).unwrap()
    }

    fn sample(chapters: usize, paras: usize) -> (Book, Vec<ResolvedChapter>) {
        let book = Book {
            id: "kindle-mau".into(),
            title: "Truyện thử Kindle & <bạn>".into(),
            author: Some("Nguyễn Văn Thử".into()),
            source_file: "x.txt".into(),
            format: "txt".into(),
            imported_at: "2026-01-01T00:00:00Z".into(),
            ocr_pages: 0,
            language: Some("vi".into()),
            chapters: vec![],
            web: None,
        };
        let chs = (0..chapters)
            .map(|c| ResolvedChapter {
                title: format!("Chương {}: “Đi xa” & về", c + 1),
                paragraphs: (0..paras)
                    .map(|p| {
                        format!(
                            "Đoạn {p} của chương {c}: tiếng Việt có dấu ằẳẵặ, ký tự <đặc biệt> & \"ngoặc\". {}",
                            "Lặp chữ. ".repeat(p % 7)
                        )
                    })
                    .collect(),
            })
            .collect();
        (book, chs)
    }

    /// Đọc lại file: header, văn bản, khung + mảnh dựng lại thành XHTML hợp lệ chứa đủ chương, mục lục đúng.
    fn check_roundtrip(chapters: usize, paras: usize, cover: Option<&[u8]>) {
        let (book, chs) = sample(chapters, paras);
        let data = build(&book, &chs, "vi", cover).unwrap();
        assert_eq!(&data[60..68], b"BOOKMOBI");
        let n = u16_at(&data, 76) as usize;
        let mut offs: Vec<usize> = (0..n).map(|i| u32_at(&data, 78 + 8 * i) as usize).collect();
        offs.push(data.len());
        let recs: Vec<&[u8]> = (0..n).map(|i| &data[offs[i]..offs[i + 1]]).collect();
        let r0 = recs[0];
        assert_eq!(&r0[16..20], b"MOBI");
        assert_eq!(u32_at(r0, 20), 264);
        assert_eq!(u32_at(r0, 36), 8, "phiên bản KF8");
        assert_eq!(&r0[280..284], b"EXTH");
        let text_len = u32_at(r0, 4) as usize;
        let ntext = u16_at(r0, 8) as usize;
        let flags = u32_at(r0, 240);
        let name_off = u32_at(r0, 84) as usize;
        assert_eq!(&r0[name_off..name_off + u32_at(r0, 88) as usize], book.title.as_bytes());
        let ecount = u32_at(r0, 288) as usize;
        let mut p = 292;
        let mut exth = std::collections::HashMap::new();
        for _ in 0..ecount {
            let (t, l) = (u32_at(r0, p), u32_at(r0, p + 4) as usize);
            exth.insert(t, r0[p + 8..p + l].to_vec());
            p += l;
        }
        assert_eq!(exth[&503], book.title.as_bytes());
        assert_eq!(exth[&100], "Nguyễn Văn Thử".as_bytes());
        assert_eq!(exth[&524], b"vi");
        assert_eq!(exth[&501], b"EBOK");

        let mut text = Vec::new();
        for r in &recs[1..=ntext] {
            let d = palmdoc_decompress(strip_trailing(r, flags));
            assert!(d.len() <= RECORD_SIZE);
            text.extend(d);
        }
        assert_eq!(text.len(), text_len);
        assert_eq!(text, build_text(&book, &chs, "vi").bytes);

        let fdst = recs[u32_at(r0, 192) as usize];
        assert_eq!(&fdst[..4], b"FDST");
        let html_end = u32_at(fdst, 16) as usize;
        assert_eq!(u32_at(fdst, 24) as usize, text_len);
        assert!(std::str::from_utf8(&text[html_end..]).unwrap().contains("text-indent"));

        // SKEL + FRAG → từng file XHTML.
        let skel = read_index(&recs, u32_at(r0, 252) as usize);
        let chunk_first = u32_at(r0, 248) as usize;
        let frag = read_index(&recs, chunk_first);
        let frag_cncx = chunk_first + 1 + u32_at(recs[chunk_first], 24) as usize;
        assert_eq!(skel.len(), chapters);
        let mut fi = 0;
        let mut files = Vec::new();
        for (label, s) in &skel {
            assert!(label.starts_with("SKEL"));
            let (cnt, pos, len) = (s[&1][0] as usize, s[&6][0] as usize, s[&6][1] as usize);
            assert_eq!(s[&1], vec![cnt as u32, cnt as u32]);
            let mut sk = text[pos..pos + len].to_vec();
            let mut base = pos + len;
            for _ in 0..cnt {
                let (lab, f) = &frag[fi];
                let insert = lab.parse::<usize>().unwrap();
                assert_eq!(f[&4][0] as usize, fi, "số thứ tự mảnh");
                assert!(cncx_str(&recs, frag_cncx, f[&2][0]).starts_with("P-//*[@aid='"));
                let flen = f[&6][1] as usize;
                assert!(flen <= CHUNK_MAX || cnt > 1);
                let at = insert - pos;
                sk.splice(at..at, text[base..base + flen].iter().copied());
                base += flen;
                fi += 1;
            }
            files.push(String::from_utf8(sk).unwrap());
        }
        assert_eq!(fi, frag.len());
        for (f, ch) in files.iter().zip(&chs) {
            let doc = roxmltree::Document::parse(f).unwrap_or_else(|e| panic!("XHTML hỏng: {e}\n{f}"));
            let texts: Vec<String> = doc
                .descendants()
                .filter(|n| {
                    n.has_tag_name(("http://www.w3.org/1999/xhtml", "p"))
                        || n.has_tag_name(("http://www.w3.org/1999/xhtml", "h2"))
                })
                .map(|n| n.text().unwrap_or("").to_string())
                .collect();
            assert_eq!(texts[0], ch.title);
            assert_eq!(&texts[1..], &ch.paragraphs[..]);
        }

        // Mục lục: nhãn = tên chương, vị trí trỏ đúng đầu chương.
        let ncx_first = u32_at(r0, 244) as usize;
        let ncx = read_index(&recs, ncx_first);
        let ncx_cncx = ncx_first + 1 + u32_at(recs[ncx_first], 24) as usize;
        assert_eq!(ncx.len(), chapters);
        for (i, (label, e)) in ncx.iter().enumerate() {
            assert_eq!(label, &format!("{i:02X}"));
            assert_eq!(cncx_str(&recs, ncx_cncx, e[&3][0]), chs[i].title);
            let fid = e[&6][0] as usize;
            assert_eq!(frag[fid].0.parse::<usize>().unwrap(), e[&1][0] as usize);
            assert_eq!(frag[fid].1[&3][0] as usize, i, "mảnh đầu thuộc đúng file");
        }
        assert_eq!(recs[n - 1], &[0xE9, 0x8E, 0x0D, 0x0A]);

        // Bìa: tài nguyên 0, EXTH 201 = 0, 125 = số tài nguyên.
        let first_res = u32_at(r0, 108);
        match cover {
            Some(c) => {
                assert_eq!(recs[first_res as usize], c);
                assert_eq!(exth[&201], 0u32.to_be_bytes());
                assert_eq!(exth[&125], 1u32.to_be_bytes());
                assert_eq!(exth[&129], b"kindle:embed:0001");
                assert!(first_res as usize > ncx_first && (first_res as usize) < u32_at(r0, 192) as usize);
            }
            None => {
                assert_eq!(first_res, NULL);
                assert!(!exth.contains_key(&201));
                assert_eq!(exth[&125], 0u32.to_be_bytes());
            }
        }
    }

    #[test]
    fn doc_lai_sach_co_bia() {
        let jpeg = [&[0xFF, 0xD8, 0xFF, 0xE0][..], &[7u8; 300], &[0xFF, 0xD9]].concat();
        check_roundtrip(2, 3, Some(&jpeg));
    }

    #[test]
    fn bia_khong_phai_jpeg_bi_bo_qua() {
        let (book, chs) = sample(1, 1);
        let with = build(&book, &chs, "vi", Some(b"GIF89a....")).unwrap();
        let without = build(&book, &chs, "vi", None).unwrap();
        assert_eq!(with.len(), without.len());
    }

    #[test]
    fn doc_lai_sach_nho() {
        check_roundtrip(3, 4, None);
    }

    #[test]
    fn doc_lai_sach_lon_nhieu_ban_ghi_va_manh() {
        // Chương dài hơn 8 KB → nhiều mảnh; tổng nhiều bản ghi 4096 byte, có ký tự bị cắt ngang ranh giới.
        check_roundtrip(40, 120, None);
    }

    #[test]
    fn sach_khong_chuong_bao_loi() {
        let (book, _) = sample(0, 0);
        assert!(build(&book, &[], "vi", None).is_err());
    }

    #[test]
    fn aid_co_so_32() {
        assert_eq!(aid(0), "0");
        assert_eq!(aid(31), "V");
        assert_eq!(aid(32), "10");
    }
}
