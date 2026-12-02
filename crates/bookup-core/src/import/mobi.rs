//! Sách Kindle không DRM: MOBI (Mobipocket 6), AZW và AZW3 (KF8), kể cả file kết hợp MOBI6 + KF8.
//!
//! Cấu trúc: file Palm Database (PDB) gồm nhiều bản ghi. Bản ghi 0 là tiêu đề (PalmDOC + MOBI + EXTH);
//! các bản ghi kế tiếp là văn bản HTML nén (PalmDOC LZ77 hoặc HUFF/CDIC), rồi đến mục lục (INDX) và ảnh.
//! KF8 lưu HTML thành "khung" (skeleton) + "mảnh" (fragment); FDST tách luồng HTML khỏi CSS.
//!
//! Dữ liệu không tin cậy: mọi phép đọc đều kiểm biên, có trần kích thước file, số bản ghi, số mục lục
//! và dung lượng giải nén; lỗi trả `Err`, không panic. Sách có DRM chỉ báo lỗi, không xử lý gì thêm.

use super::html;
use super::Imported;
use crate::model::Chapter;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::Path;

/// File Kindle lớn hơn mức này bị từ chối (sách thật hiếm khi quá 100 MB).
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Tổng văn bản HTML sau giải nén.
const MAX_TEXT_BYTES: usize = crate::safe::MAX_ENTRY_BYTES as usize;
/// Một bản ghi văn bản giải nén (thường 4096 byte).
const MAX_RECORD_OUT: usize = 64 * 1024;
/// Tổng số mục trong một bảng chỉ mục (mục lục, khung, mảnh).
const MAX_INDEX_ENTRIES: usize = 100_000;
/// Độ sâu đệ quy của từ điển HUFF/CDIC.
const MAX_HUFF_DEPTH: usize = 32;

/// Lỗi khi sách có DRM. Không gợi ý cách gỡ DRM.
pub const DRM_MSG: &str = "Sách có DRM, BookUp không mở được. BookUp chỉ đọc được sách Kindle không khóa DRM.";
/// Lỗi cho sách KFX (định dạng riêng của Amazon).
pub const KFX_MSG: &str = "Sách KFX là định dạng riêng của Amazon, BookUp không mở được. \
Nếu có bản MOBI, AZW3 hoặc EPUB không khóa DRM của sách, hãy nhập bản đó.";
const NOT_KINDLE: &str = "File không phải sách Kindle (MOBI/AZW/AZW3) hợp lệ hoặc đã bị hỏng.";

const NONE: u32 = 0xFFFF_FFFF;

// ---------------------------------------------------------------- đọc byte an toàn

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// Số nguyên độ dài thay đổi "xuôi" (byte cuối có bit 0x80). Trả (số byte đã đọc, giá trị).
fn decint(b: &[u8]) -> Option<(usize, u64)> {
    let mut v: u64 = 0;
    for (i, &x) in b.iter().enumerate().take(8) {
        v = (v << 7) | u64::from(x & 0x7F);
        if x & 0x80 != 0 {
            return Some((i + 1, v));
        }
    }
    None
}

// ---------------------------------------------------------------- PDB

struct Pdb<'a> {
    data: &'a [u8],
    /// (đầu, cuối) của từng bản ghi.
    records: Vec<(usize, usize)>,
}

impl<'a> Pdb<'a> {
    fn parse(data: &'a [u8]) -> Result<Self> {
        check_magic(data)?;
        if data.len() < 78 {
            bail!(NOT_KINDLE);
        }
        let kind = &data[60..68];
        if kind != b"BOOKMOBI" && kind != b"TEXtREAd" {
            bail!(NOT_KINDLE);
        }
        let n = usize::from(u16_at(data, 76).unwrap_or(0));
        if n == 0 || 78 + n * 8 > data.len() {
            bail!(NOT_KINDLE);
        }
        let starts: Vec<usize> = (0..n).map(|i| u32_at(data, 78 + i * 8).unwrap_or(0) as usize).collect();
        let mut records = Vec::with_capacity(n);
        for i in 0..n {
            let start = starts[i];
            let end = starts.get(i + 1).copied().unwrap_or(data.len());
            if start < 78 + n * 8 || start > end || end > data.len() {
                bail!("{NOT_KINDLE} (bảng bản ghi sai)");
            }
            records.push((start, end));
        }
        Ok(Self { data, records })
    }

    fn get(&self, i: usize) -> Option<&'a [u8]> {
        let &(s, e) = self.records.get(i)?;
        self.data.get(s..e)
    }

    fn rec(&self, i: usize) -> Result<&'a [u8]> {
        self.get(i).ok_or_else(|| anyhow::anyhow!("{NOT_KINDLE} (thiếu bản ghi {i})"))
    }
}

/// Nhận diện các loại file Kindle không đọc được (KFX, Topaz, DRM bọc ngoài).
fn check_magic(data: &[u8]) -> Result<()> {
    if data.starts_with(b"\xeaDRMION\xee") {
        bail!(DRM_MSG);
    }
    if data.starts_with(b"CONT") || data.starts_with(b"PK\x03\x04") {
        bail!(KFX_MSG);
    }
    if data.starts_with(b"TPZ") {
        bail!("Sách Topaz (định dạng Kindle cũ) BookUp không mở được.");
    }
    Ok(())
}

// ---------------------------------------------------------------- tiêu đề MOBI + EXTH

#[derive(Debug, Default)]
struct Header {
    compression: u16,
    text_records: usize,
    text_len: usize,
    encryption: u16,
    utf8: bool,
    version: u32,
    full_name: Option<Vec<u8>>,
    first_image: u32,
    huff_rec: u32,
    huff_count: u32,
    extra_flags: u16,
    fdst: u32,
    ncx: u32,
    skel: u32,
    frag: u32,
    exth: Vec<(u32, Vec<u8>)>,
}

impl Header {
    fn parse(rec0: &[u8]) -> Result<Self> {
        if rec0.len() < 16 {
            bail!(NOT_KINDLE);
        }
        let mut h = Header {
            compression: u16_at(rec0, 0).unwrap_or(0),
            text_len: u32_at(rec0, 4).unwrap_or(0) as usize,
            text_records: usize::from(u16_at(rec0, 8).unwrap_or(0)),
            encryption: u16_at(rec0, 12).unwrap_or(0),
            first_image: NONE,
            huff_rec: NONE,
            fdst: NONE,
            ncx: NONE,
            skel: NONE,
            frag: NONE,
            ..Default::default()
        };
        if h.encryption != 0 {
            bail!(DRM_MSG);
        }
        if rec0.get(16..20) != Some(b"MOBI") {
            // PalmDOC thuần (TEXtREAd): chỉ có văn bản cp1252.
            return Ok(h);
        }
        let hlen = u32_at(rec0, 20).unwrap_or(0) as usize;
        let field = |off: usize| if off + 4 <= 16 + hlen { u32_at(rec0, off).unwrap_or(NONE) } else { NONE };
        h.utf8 = field(28) == 65001;
        h.version = field(36);
        h.first_image = field(108);
        h.huff_rec = field(112);
        h.huff_count = field(116);
        if h.version >= 5 && hlen >= 0xE4 {
            h.extra_flags = u16_at(rec0, 0xF2).unwrap_or(0);
        }
        h.ncx = field(0xF4);
        if h.version >= 8 {
            h.fdst = field(0xC0);
            h.frag = field(0xF8);
            h.skel = field(0xFC);
        }
        let (name_off, name_len) = (field(84) as usize, field(88) as usize);
        if name_len > 0 && name_len < 4096 {
            h.full_name = rec0.get(name_off..name_off.saturating_add(name_len)).map(<[u8]>::to_vec);
        }
        if field(128) != NONE && field(128) & 0x40 != 0 {
            h.exth = parse_exth(rec0.get(16 + hlen..).unwrap_or(&[]));
        }
        Ok(h)
    }

    fn text(&self, b: &[u8]) -> String {
        decode(b, self.utf8)
    }

    fn exth_str(&self, kind: u32) -> Vec<String> {
        self.exth
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, v)| crate::text::clean(&html::decode_entities(&self.text(v))))
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn exth_u32(&self, kind: u32) -> Option<u32> {
        self.exth.iter().find(|(k, _)| *k == kind).and_then(|(_, v)| u32_at(v, 0)).filter(|&v| v != NONE)
    }

    fn title(&self) -> Option<String> {
        self.exth_str(503).into_iter().next().or_else(|| {
            let t = crate::text::clean(&self.text(self.full_name.as_deref()?));
            (!t.is_empty()).then_some(t)
        })
    }

    fn author(&self) -> Option<String> {
        let a = self.exth_str(100);
        (!a.is_empty()).then(|| a.join(", "))
    }
}

fn parse_exth(b: &[u8]) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    if b.get(0..4) != Some(b"EXTH") {
        return out;
    }
    let count = u32_at(b, 8).unwrap_or(0).min(10_000);
    let mut pos = 12usize;
    for _ in 0..count {
        let (Some(kind), Some(len)) = (u32_at(b, pos), u32_at(b, pos + 4)) else { break };
        let len = len as usize;
        if len < 8 {
            break;
        }
        let Some(data) = b.get(pos + 8..pos.saturating_add(len)) else { break };
        out.push((kind, data.to_vec()));
        pos += len;
    }
    out
}

fn decode(b: &[u8], utf8: bool) -> String {
    if utf8 {
        String::from_utf8_lossy(b).into_owned()
    } else {
        encoding_rs::WINDOWS_1252.decode_without_bom_handling(b).0.into_owned()
    }
}

// ---------------------------------------------------------------- giải nén

/// Số byte "đuôi" (dữ liệu phụ) cuối mỗi bản ghi văn bản, theo cờ `extra_flags`.
fn trailing_size(rec: &[u8], flags: u16) -> usize {
    let mut num = 0usize;
    let mut f = flags >> 1;
    while f != 0 {
        if f & 1 != 0 {
            // Số nguyên ghi ngược từ cuối, đã gồm chính nó.
            let mut end = rec.len().saturating_sub(num);
            let (mut v, mut bits) = (0usize, 0u32);
            while end > 0 {
                let x = rec[end - 1];
                v |= usize::from(x & 0x7F) << bits;
                bits += 7;
                end -= 1;
                if x & 0x80 != 0 || bits >= 28 {
                    break;
                }
            }
            num = num.saturating_add(v);
        }
        f >>= 1;
    }
    if flags & 1 != 0 {
        if let Some(&x) = rec.len().checked_sub(num + 1).and_then(|i| rec.get(i)) {
            num += usize::from(x & 3) + 1;
        }
    }
    num.min(rec.len())
}

/// PalmDOC LZ77.
fn palmdoc(src: &[u8]) -> Result<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(src.len() * 2);
    let mut i = 0;
    while i < src.len() {
        let c = src[i];
        i += 1;
        match c {
            1..=8 => {
                let n = usize::from(c);
                let lit = src.get(i..i + n).context("dữ liệu PalmDOC bị cắt cụt")?;
                out.extend_from_slice(lit);
                i += n;
            }
            0x80..=0xBF => {
                let lo = *src.get(i).context("dữ liệu PalmDOC bị cắt cụt")?;
                i += 1;
                let pair = (usize::from(c) << 8) | usize::from(lo);
                let dist = (pair >> 3) & 0x7FF;
                let len = (pair & 7) + 3;
                if dist == 0 || dist > out.len() {
                    bail!("dữ liệu PalmDOC hỏng (tham chiếu ngược sai)");
                }
                for _ in 0..len {
                    out.push(out[out.len() - dist]);
                }
            }
            0xC0..=0xFF => {
                out.push(b' ');
                out.push(c ^ 0x80);
            }
            _ => out.push(c),
        }
        if out.len() > MAX_RECORD_OUT {
            bail!("bản ghi văn bản giải nén quá lớn — có thể là file độc hại");
        }
    }
    Ok(out)
}

/// Bộ giải mã HUFF/CDIC (Mobipocket).
struct Huff {
    dict1: Vec<(u32, bool, u64)>,
    mincode: [u64; 33],
    maxcode: [u64; 33],
    /// Cụm từ: `None` = đang mở rộng (phát hiện vòng lặp); `bool` = đã mở rộng xong.
    dict: Vec<Option<(Vec<u8>, bool)>>,
}

impl Huff {
    fn load(huff: &[u8], cdics: &[&[u8]]) -> Result<Self> {
        if huff.get(0..8) != Some(b"HUFF\x00\x00\x00\x18") {
            bail!("bảng HUFF hỏng");
        }
        let off1 = u32_at(huff, 8).unwrap_or(0) as usize;
        let off2 = u32_at(huff, 12).unwrap_or(0) as usize;
        let mut dict1 = Vec::with_capacity(256);
        for i in 0..256 {
            let v = u32_at(huff, off1 + i * 4).context("bảng HUFF hỏng")?;
            let codelen = v & 0x1F;
            let term = v & 0x80 != 0;
            if codelen == 0 || (codelen <= 8 && !term) {
                bail!("bảng HUFF hỏng");
            }
            let maxcode = ((u64::from(v >> 8) + 1) << (32 - codelen)) - 1;
            dict1.push((codelen, term, maxcode));
        }
        let mut mincode = [0u64; 33];
        let mut maxcode = [u64::from(u32::MAX); 33];
        for len in 1..=32usize {
            let lo = u64::from(u32_at(huff, off2 + (len - 1) * 8).context("bảng HUFF hỏng")?);
            let hi = u64::from(u32_at(huff, off2 + (len - 1) * 8 + 4).context("bảng HUFF hỏng")?);
            mincode[len] = lo << (32 - len);
            maxcode[len] = ((hi + 1) << (32 - len)).wrapping_sub(1);
        }
        let mut dict = Vec::new();
        for c in cdics {
            if c.get(0..8) != Some(b"CDIC\x00\x00\x00\x10") {
                bail!("bảng CDIC hỏng");
            }
            let phrases = u32_at(c, 8).unwrap_or(0) as usize;
            let bits = u32_at(c, 12).unwrap_or(0);
            if bits > 16 || phrases > 1 << 22 {
                bail!("bảng CDIC hỏng");
            }
            let n = (1usize << bits).min(phrases.saturating_sub(dict.len()));
            for j in 0..n {
                let off = usize::from(u16_at(c, 16 + j * 2).context("bảng CDIC hỏng")?);
                let blen = u16_at(c, 16 + off).context("bảng CDIC hỏng")?;
                let slice = c.get(18 + off..18 + off + usize::from(blen & 0x7FFF)).context("bảng CDIC hỏng")?;
                dict.push(Some((slice.to_vec(), blen & 0x8000 != 0)));
            }
        }
        Ok(Self { dict1, mincode, maxcode, dict })
    }

    fn unpack(&mut self, data: &[u8], depth: usize) -> Result<Vec<u8>> {
        if depth > MAX_HUFF_DEPTH {
            bail!("từ điển HUFF lồng quá sâu — có thể là file độc hại");
        }
        let window = |pos: usize| -> u64 {
            let mut b = [0u8; 8];
            for (k, x) in b.iter_mut().enumerate() {
                *x = data.get(pos + k).copied().unwrap_or(0);
            }
            u64::from_be_bytes(b)
        };
        let mut bitsleft = data.len() as i64 * 8;
        let mut pos = 0usize;
        let mut x = window(0);
        let mut n: i32 = 32;
        let mut out = Vec::new();
        loop {
            if n <= 0 {
                pos += 4;
                x = window(pos);
                n += 32;
            }
            let code = (x >> n) & 0xFFFF_FFFF;
            let (mut codelen, term, mut maxcode) = self.dict1[(code >> 24) as usize];
            if !term {
                while (codelen as usize) < 32 && code < self.mincode[codelen as usize] {
                    codelen += 1;
                }
                maxcode = self.maxcode[codelen as usize];
            }
            n -= codelen as i32;
            bitsleft -= i64::from(codelen);
            if bitsleft < 0 {
                break;
            }
            let r = (maxcode.checked_sub(code).context("dữ liệu HUFF hỏng")? >> (32 - codelen)) as usize;
            let entry = self.dict.get_mut(r).context("dữ liệu HUFF hỏng")?.take();
            let Some((slice, done)) = entry else { bail!("từ điển HUFF có vòng lặp — file hỏng") };
            let slice = if done { slice } else { self.unpack(&slice, depth + 1)? };
            out.extend_from_slice(&slice);
            self.dict[r] = Some((slice, true));
            if out.len() > MAX_RECORD_OUT {
                bail!("bản ghi văn bản giải nén quá lớn — có thể là file độc hại");
            }
        }
        Ok(out)
    }
}

/// Giải nén toàn bộ văn bản HTML của phần sách bắt đầu ở bản ghi `base`.
fn read_text(pdb: &Pdb, base: usize, h: &Header) -> Result<Vec<u8>> {
    let mut huff = None;
    match h.compression {
        1 | 2 => {}
        17480 => {
            let first = base + h.huff_rec as usize;
            let count = (h.huff_count as usize).min(1024);
            if h.huff_rec == NONE || count == 0 {
                bail!("sách nén HUFF/CDIC nhưng thiếu bảng mã");
            }
            let cdics: Vec<&[u8]> = (1..count).map(|i| pdb.rec(first + i)).collect::<Result<_>>()?;
            huff = Some(Huff::load(pdb.rec(first)?, &cdics)?);
        }
        c => bail!("kiểu nén chưa hỗ trợ ({c})"),
    }
    if h.text_records == 0 {
        bail!("sách không có văn bản");
    }
    let mut text = Vec::new();
    for i in 1..=h.text_records {
        let rec = pdb.rec(base + i)?;
        let rec = &rec[..rec.len() - trailing_size(rec, h.extra_flags)];
        let part = match (&mut huff, h.compression) {
            (Some(hf), _) => hf.unpack(rec, 0)?,
            (None, 2) => palmdoc(rec)?,
            _ => rec.to_vec(),
        };
        text.extend_from_slice(&part);
        if text.len() > MAX_TEXT_BYTES {
            bail!("văn bản sách giải nén quá lớn (trên {} MB) — có thể là file độc hại", MAX_TEXT_BYTES / 1024 / 1024);
        }
    }
    if h.text_len > 0 && text.len() > h.text_len {
        text.truncate(h.text_len);
    }
    Ok(text)
}

// ---------------------------------------------------------------- bảng chỉ mục INDX

struct IndexEntry {
    ident: Vec<u8>,
    tags: Vec<(u8, Vec<u64>)>,
}

impl IndexEntry {
    fn tag(&self, t: u8) -> Option<&[u64]> {
        self.tags.iter().find(|(k, _)| *k == t).map(|(_, v)| v.as_slice())
    }
}

struct Index<'a> {
    entries: Vec<IndexEntry>,
    cncx: Vec<&'a [u8]>,
}

impl Index<'_> {
    /// Chuỗi trong bảng CNCX ở `off` (nhãn mục lục).
    fn label(&self, off: u64, utf8: bool) -> Option<String> {
        let rec = self.cncx.get((off / 0x10000) as usize)?;
        let local = (off % 0x10000) as usize;
        let (n, len) = decint(rec.get(local..)?)?;
        let s = rec.get(local + n..(local + n).checked_add(len as usize)?)?;
        let t = crate::text::clean(&html::decode_entities(&decode(s, utf8)));
        (!t.is_empty()).then_some(t)
    }
}

fn read_index<'a>(pdb: &Pdb<'a>, first: usize) -> Result<Index<'a>> {
    let hdr = pdb.rec(first)?;
    if hdr.get(0..4) != Some(b"INDX") {
        bail!("chỉ mục hỏng");
    }
    let hlen = u32_at(hdr, 4).unwrap_or(0) as usize;
    let count = u32_at(hdr, 24).unwrap_or(0) as usize;
    let ncncx = u32_at(hdr, 52).unwrap_or(0) as usize;
    if count > pdb.records.len() || ncncx > pdb.records.len() {
        bail!("chỉ mục hỏng");
    }
    let tagx = hdr.get(hlen..).context("chỉ mục hỏng")?;
    if tagx.get(0..4) != Some(b"TAGX") {
        bail!("chỉ mục hỏng (thiếu TAGX)");
    }
    let tagx_len = u32_at(tagx, 4).unwrap_or(0) as usize;
    let ctrl_count = u32_at(tagx, 8).unwrap_or(0) as usize;
    let tag_table: Vec<[u8; 4]> = tagx.get(12..tagx_len.max(12)).context("chỉ mục hỏng")?.as_chunks::<4>().0.to_vec();

    let mut entries = Vec::new();
    for r in 1..=count {
        let rec = pdb.rec(first + r)?;
        if rec.get(0..4) != Some(b"INDX") {
            bail!("chỉ mục hỏng");
        }
        let idxt = u32_at(rec, 20).unwrap_or(0) as usize;
        let n = u32_at(rec, 24).unwrap_or(0) as usize;
        if rec.get(idxt..idxt + 4) != Some(b"IDXT") || entries.len() + n > MAX_INDEX_ENTRIES {
            bail!("chỉ mục hỏng");
        }
        let offs: Vec<usize> =
            (0..n).map(|j| u16_at(rec, idxt + 4 + j * 2).map(usize::from)).collect::<Option<_>>().context("chỉ mục hỏng")?;
        for j in 0..n {
            let end = offs.get(j + 1).copied().unwrap_or(idxt);
            let e = rec.get(offs[j]..end).context("chỉ mục hỏng")?;
            entries.push(parse_entry(e, &tag_table, ctrl_count).context("chỉ mục hỏng")?);
        }
    }
    let cncx = (0..ncncx).filter_map(|k| pdb.get(first + count + 1 + k)).collect();
    Ok(Index { entries, cncx })
}

fn parse_entry(e: &[u8], tags: &[[u8; 4]], ctrl_count: usize) -> Option<IndexEntry> {
    let ilen = usize::from(*e.first()?);
    let ident = e.get(1..1 + ilen)?.to_vec();
    let ctrl = e.get(1 + ilen..1 + ilen + ctrl_count)?;
    let mut pos = 1 + ilen + ctrl_count;
    // (tag, số lượng giá trị, số byte, giá trị mỗi mục)
    let mut pending: Vec<(u8, Option<u64>, Option<u64>, u64)> = Vec::new();
    let mut ci = 0usize;
    for &[tag, per, mask, end] in tags {
        if end == 1 {
            ci += 1;
            continue;
        }
        let Some(&cb) = ctrl.get(ci) else { break };
        let mut value = cb & mask;
        if value == 0 || mask == 0 {
            continue;
        }
        if value == mask {
            if mask.count_ones() > 1 {
                let (n, v) = decint(e.get(pos..)?)?;
                pos += n;
                pending.push((tag, None, Some(v), u64::from(per)));
            } else {
                pending.push((tag, Some(1), None, u64::from(per)));
            }
        } else {
            let mut m = mask;
            while m & 1 == 0 {
                m >>= 1;
                value >>= 1;
            }
            pending.push((tag, Some(u64::from(value)), None, u64::from(per)));
        }
    }
    let mut out = Vec::new();
    for (tag, count, bytes, per) in pending {
        let mut vals = Vec::new();
        if let Some(count) = count {
            for _ in 0..(count * per).min(64) {
                let (n, v) = decint(e.get(pos..)?)?;
                pos += n;
                vals.push(v);
            }
        } else if let Some(total) = bytes {
            let mut used = 0u64;
            while used < total && vals.len() < 64 {
                let (n, v) = decint(e.get(pos..)?)?;
                pos += n;
                used += n as u64;
                vals.push(v);
            }
        }
        out.push((tag, vals));
    }
    Some(IndexEntry { ident, tags: out })
}

// ---------------------------------------------------------------- dựng chương

/// Một đoạn HTML -> chương (tiêu đề từ mục lục, tiêu đề đầu tiên trong chương, hoặc "Chương N").
fn chapter_from_html(src: &str, toc_title: Option<String>, n: usize) -> Option<Chapter> {
    let doc = html::parse(src);
    let mut blocks = doc.blocks;
    if blocks.is_empty() {
        return None;
    }
    let mut first_heading = blocks.iter().position(|b| b.heading.is_some());
    // MOBI6 thường không dùng <h1> mà dùng <font size> + <b>: dòng đầu trông như tiêu đề chương thì lấy làm tiêu đề.
    if first_heading.is_none() && blocks.len() > 1 && crate::text::looks_like_heading(&blocks[0].text) {
        first_heading = Some(0);
    }
    let title = toc_title.or_else(|| first_heading.map(|i| blocks[i].text.clone())).unwrap_or_else(|| format!("Chương {n}"));
    if let Some(i) = first_heading {
        if i <= 1 && blocks[i].text.eq_ignore_ascii_case(&title) {
            blocks.remove(i);
        }
    }
    let paragraphs: Vec<String> = blocks.into_iter().map(|b| b.text).collect();
    (!paragraphs.is_empty()).then_some(Chapter { title, paragraphs })
}

/// Cắt `text` tại các vị trí byte đã sắp xếp; trả (vị trí đầu, đoạn).
fn split_at_positions(text: &[u8], mut cuts: Vec<usize>) -> Vec<(usize, &[u8])> {
    cuts.retain(|&p| p > 0 && p < text.len());
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    let mut prev = 0;
    for c in cuts.into_iter().chain(std::iter::once(text.len())) {
        out.push((prev, &text[prev..c]));
        prev = c;
    }
    out
}

fn find_all_ci(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return Vec::new();
    }
    (0..=hay.len() - needle.len()).filter(|&i| hay[i..i + needle.len()].eq_ignore_ascii_case(needle)).collect()
}

/// MOBI6: một khối HTML; chia chương theo mục lục NCX (vị trí byte), không có thì theo `<mbp:pagebreak>`.
fn mobi6_chapters(pdb: &Pdb, h: &Header, text: &[u8]) -> Vec<Chapter> {
    let mut toc: Vec<(usize, String)> = Vec::new();
    if h.ncx != NONE {
        if let Ok(idx) = read_index(pdb, h.ncx as usize) {
            for e in &idx.entries {
                let (Some(pos), Some(lbl)) = (e.tag(1).and_then(|v| v.first()), e.tag(3).and_then(|v| v.first())) else {
                    continue;
                };
                if let Some(label) = idx.label(*lbl, h.utf8) {
                    toc.push((*pos as usize, label));
                }
            }
        }
    }
    let cuts: Vec<usize> =
        if toc.is_empty() { find_all_ci(text, b"<mbp:pagebreak") } else { toc.iter().map(|(p, _)| *p).collect() };
    let mut chapters = Vec::new();
    for (start, piece) in split_at_positions(text, cuts) {
        let title = toc.iter().find(|(p, _)| *p == start).map(|(_, t)| t.clone());
        if let Some(c) = chapter_from_html(&h.text(piece), title, chapters.len() + 1) {
            chapters.push(c);
        }
    }
    chapters
}

/// KF8: lấy luồng HTML (FDST), chia theo tệp (bảng khung), dựng lại mảnh, tiêu đề từ NCX.
fn kf8_chapters(pdb: &Pdb, base: usize, h: &Header, text: &[u8]) -> Vec<Chapter> {
    let rel = |v: u32| (v != NONE).then(|| base + v as usize);
    // Luồng 0 = HTML; các luồng sau là CSS/SVG.
    let mut flow = text;
    if let Some(r) = rel(h.fdst).and_then(|i| pdb.get(i)) {
        if r.get(0..4) == Some(b"FDST") {
            let off = u32_at(r, 4).unwrap_or(12) as usize;
            if let (Some(s), Some(e)) = (u32_at(r, off), u32_at(r, off + 4)) {
                if let Some(f) = text.get(s as usize..e as usize) {
                    flow = f;
                }
            }
        }
    }
    let skels: Vec<(usize, usize, usize)> = rel(h.skel)
        .and_then(|i| read_index(pdb, i).ok())
        .map(|idx| {
            idx.entries
                .iter()
                .filter_map(|e| {
                    let frags = *e.tag(1)?.first()? as usize;
                    let pl = e.tag(6)?;
                    Some((*pl.first()? as usize, *pl.get(1)? as usize, frags))
                })
                .collect()
        })
        .unwrap_or_default();
    // Mảnh: (vị trí chèn, độ dài).
    let frags: Vec<(usize, usize)> = rel(h.frag)
        .and_then(|i| read_index(pdb, i).ok())
        .map(|idx| {
            idx.entries
                .iter()
                .filter_map(|e| {
                    let ins = std::str::from_utf8(&e.ident).ok()?.trim().parse::<usize>().ok()?;
                    Some((ins, *e.tag(6)?.get(1)? as usize))
                })
                .collect()
        })
        .unwrap_or_default();

    // Tệp: (vị trí đầu trong flow, html đã dựng).
    let files: Vec<(usize, Vec<u8>)> = rebuild_files(flow, &skels, &frags).unwrap_or_else(|| {
        let mut cuts = find_all_ci(flow, b"<html");
        cuts.retain(|&p| p > 0);
        split_at_positions(flow, cuts).into_iter().map(|(s, b)| (s, b.to_vec())).collect()
    });

    // Mục lục: vị trí (mảnh, độ lệch) -> tệp chứa nó.
    let mut toc: HashMap<usize, String> = HashMap::new();
    if let Some(idx) = rel(h.ncx).and_then(|i| read_index(pdb, i).ok()) {
        for e in &idx.entries {
            let Some(label) = e.tag(3).and_then(|v| v.first()).and_then(|&o| idx.label(o, h.utf8)) else { continue };
            let pos = match e.tag(6) {
                Some([fid, off, ..]) => frags.get(*fid as usize).map(|f| f.0 + *off as usize),
                _ => e.tag(1).and_then(|v| v.first()).map(|&p| p as usize),
            };
            let Some(pos) = pos else { continue };
            if let Some(fi) = files.iter().rposition(|(s, _)| *s <= pos) {
                toc.entry(fi).or_insert(label);
            }
        }
    }
    let mut chapters = Vec::new();
    for (i, (_, body)) in files.iter().enumerate() {
        if let Some(c) = chapter_from_html(&h.text(body), toc.get(&i).cloned(), chapters.len() + 1) {
            chapters.push(c);
        }
    }
    chapters
}

/// Dựng lại từng tệp XHTML: khung + chèn các mảnh theo thứ tự. `None` nếu bảng không khớp dữ liệu.
fn rebuild_files(flow: &[u8], skels: &[(usize, usize, usize)], frags: &[(usize, usize)]) -> Option<Vec<(usize, Vec<u8>)>> {
    if skels.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(skels.len());
    let mut fi = 0usize;
    for &(start, len, nfrag) in skels {
        let mut skel = flow.get(start..start.checked_add(len)?)?.to_vec();
        let mut ptr = start + len;
        for _ in 0..nfrag {
            let &(ins, flen) = frags.get(fi)?;
            fi += 1;
            let piece = flow.get(ptr..ptr.checked_add(flen)?)?;
            let at = ins.checked_sub(start)?;
            if at > skel.len() || skel.len() + piece.len() > MAX_TEXT_BYTES {
                return None;
            }
            skel.splice(at..at, piece.iter().copied());
            ptr += flen;
        }
        out.push((start, skel));
    }
    Some(out)
}

// ---------------------------------------------------------------- điểm vào

fn read_file(path: &Path) -> Result<Vec<u8>> {
    let len = std::fs::metadata(path)?.len();
    if len > MAX_FILE_BYTES {
        bail!("File Kindle quá lớn ({} MB, tối đa {} MB).", len / 1024 / 1024, MAX_FILE_BYTES / 1024 / 1024);
    }
    Ok(std::fs::read(path)?)
}

/// Phần KF8 (nếu có): bản ghi 0 của nó và tiêu đề.
fn kf8_part(pdb: &Pdb, h0: &Header) -> Result<Option<(usize, Header)>> {
    if h0.version >= 8 {
        return Ok(None); // file chỉ có KF8: chính là bản ghi 0
    }
    let Some(b) = h0.exth_u32(121) else { return Ok(None) };
    let Some(rec) = pdb.get(b as usize) else { return Ok(None) };
    if rec.get(16..20) != Some(b"MOBI") {
        return Ok(None);
    }
    let h = Header::parse(rec)?; // DRM ở phần KF8 cũng báo lỗi
    Ok((h.version >= 8).then_some((b as usize, h)))
}

pub fn import(path: &Path) -> Result<Imported> {
    import_bytes(&read_file(path)?)
}

pub fn import_bytes(data: &[u8]) -> Result<Imported> {
    let pdb = Pdb::parse(data)?;
    let h0 = Header::parse(pdb.rec(0)?)?;

    let mut chapters = Vec::new();
    let mut meta_from = &h0;
    let kf8 = kf8_part(&pdb, &h0)?;
    let kf8 = match (&kf8, h0.version >= 8) {
        (Some((b, h)), _) => Some((*b, h)),
        (None, true) => Some((0, &h0)),
        _ => None,
    };
    let mut kf8_err = None;
    if let Some((base, h)) = kf8 {
        match read_text(&pdb, base, h) {
            Ok(text) => chapters = kf8_chapters(&pdb, base, h, &text),
            Err(e) => kf8_err = Some(e),
        }
        meta_from = h;
    }
    // File kết hợp mà phần KF8 hỏng: dùng phần MOBI6.
    if chapters.is_empty() && h0.version < 8 {
        let text = read_text(&pdb, 0, &h0)?;
        chapters = mobi6_chapters(&pdb, &h0, &text);
    } else if let Some(e) = kf8_err {
        return Err(e);
    }
    if chapters.len() == 1 {
        // Không có mục lục/ngắt trang: đoán chương từ nội dung như file TXT.
        let only = chapters.remove(0);
        chapters = crate::text::detect_chapters(only.paragraphs, &only.title);
    }
    if chapters.is_empty() {
        bail!("Sách Kindle không có nội dung văn bản (có thể là sách toàn ảnh).");
    }
    Ok(Imported {
        title: meta_from.title().or_else(|| h0.title()),
        author: meta_from.author().or_else(|| h0.author()),
        chapters,
        ocr_pages: 0,
    })
}

/// Ảnh bìa (EXTH 201, rồi ảnh thu nhỏ EXTH 202) — dữ liệu ảnh gốc, chưa thu nhỏ.
pub fn cover(path: &Path) -> Result<Option<Vec<u8>>> {
    let data = read_file(path)?;
    let pdb = Pdb::parse(&data)?;
    let h0 = Header::parse(pdb.rec(0)?)?;
    let kf8 = kf8_part(&pdb, &h0)?;
    for h in std::iter::once(&h0).chain(kf8.as_ref().map(|(_, h)| h)) {
        // Chỉ số ảnh đầu tiên là tuyệt đối với phần MOBI6 / file chỉ KF8; với phần KF8 của file kết hợp thì tính từ ranh giới.
        let base = if std::ptr::eq(h, &h0) { 0 } else { kf8.as_ref().map_or(0, |(b, _)| *b) };
        if h.first_image == NONE {
            continue;
        }
        for kind in [201, 202] {
            let Some(off) = h.exth_u32(kind) else { continue };
            let i = base + h.first_image as usize + off as usize;
            if let Some(img) = pdb.get(i).filter(|r| is_image(r)) {
                return Ok(Some(img.to_vec()));
            }
        }
    }
    Ok(None)
}

fn is_image(b: &[u8]) -> bool {
    b.starts_with(&[0xFF, 0xD8]) || b.starts_with(b"\x89PNG") || b.starts_with(b"GIF8") || b.starts_with(b"BM")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palmdoc_literals_backrefs_and_spaces() {
        // "ab" + (cặp lùi 2, dài 3) => "ababa"; 0xE1 => " a"; 2 byte nguyên văn.
        let dist = 2usize;
        let pair = 0x8000 | (dist << 3); // độ dài 3 = (0 + 3)
        let src = [b'a', b'b', (pair >> 8) as u8, pair as u8, 0xE1, 2, 0xC3, 0x80];
        assert_eq!(palmdoc(&src).unwrap(), b"ababa a\xC3\x80");
        assert!(palmdoc(&[0x80, 0x08]).is_err(), "tham chiếu trước đầu dữ liệu phải lỗi");
        assert!(palmdoc(&[5, b'a']).is_err(), "cắt cụt phải lỗi");
    }

    #[test]
    fn trailing_entries() {
        // Cờ 0b11: một mục đuôi dài 3 (giá trị 0x83 ở cuối) + 1 byte đa byte (x & 3 = 0 => 1 byte).
        let rec = [b'x', b'y', 0, 9, 9, 0x83];
        assert_eq!(trailing_size(&rec, 0b10), 3);
        assert_eq!(trailing_size(&rec, 0b11), 4);
        assert_eq!(trailing_size(&[0xFF], 0xFFFF), 1, "không vượt độ dài bản ghi");
    }

    /// HUFF tự dựng: mã 8 bit cố định, byte b -> cụm từ 255-b.
    pub(crate) fn huff_tables(phrases: &[&[u8]]) -> (Vec<u8>, Vec<u8>) {
        let mut huff = b"HUFF\x00\x00\x00\x18".to_vec();
        huff.extend_from_slice(&24u32.to_be_bytes());
        huff.extend_from_slice(&(24u32 + 1024).to_be_bytes());
        huff.extend_from_slice(&[0; 8]);
        for _ in 0..256 {
            huff.extend_from_slice(&((255u32 << 8) | 0x80 | 8).to_be_bytes());
        }
        huff.extend_from_slice(&[0; 256]);
        let mut cdic = b"CDIC\x00\x00\x00\x10".to_vec();
        cdic.extend_from_slice(&256u32.to_be_bytes());
        cdic.extend_from_slice(&8u32.to_be_bytes());
        let mut body = Vec::new();
        let mut offs = Vec::new();
        for i in 0..256 {
            let p = phrases.get(i).copied().unwrap_or(b"");
            offs.push((512 + body.len()) as u16);
            body.extend_from_slice(&(0x8000u16 | p.len() as u16).to_be_bytes());
            body.extend_from_slice(p);
        }
        for o in offs {
            cdic.extend_from_slice(&o.to_be_bytes());
        }
        cdic.extend_from_slice(&body);
        (huff, cdic)
    }

    #[test]
    fn huff_cdic_decodes_and_detects_loops() {
        let (huff, cdic) = huff_tables(&[b"Xin ", b"ch\xc3\xa0o", b"!"]);
        let mut h = Huff::load(&huff, &[&cdic]).unwrap();
        // byte b -> cụm từ (255-b): 255 -> "Xin ", 254 -> "chào", 253 -> "!"
        assert_eq!(h.unpack(&[255, 254, 253], 0).unwrap(), "Xin chào!".as_bytes());
        // Cụm từ chưa mở rộng tự trỏ vào chính nó: phải báo lỗi chứ không đệ quy vô hạn.
        let mut cdic2 = cdic.clone();
        let off = 16 + 512; // cụm từ 0 (byte 255)
        cdic2[off] = 0x00; // bỏ cờ "đã mở rộng", độ dài 1
        cdic2[off + 1] = 0x01;
        cdic2[off + 2] = 255;
        let mut h = Huff::load(&huff, &[&cdic2]).unwrap();
        assert!(h.unpack(&[255], 0).is_err());
        assert!(Huff::load(b"HUFF", &[]).is_err());
    }

    /// File AZW3 thật (Calibre sinh): các bảng FDST/khung/mảnh/NCX phải đọc được, không rơi vào đường dự phòng.
    #[test]
    fn kf8_indexes_are_parsed() {
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/kindle/sample.azw3")).unwrap();
        let pdb = Pdb::parse(&data).unwrap();
        let h = Header::parse(pdb.rec(0).unwrap()).unwrap();
        assert!(h.version >= 8 && h.utf8);
        let text = read_text(&pdb, 0, &h).unwrap();
        let skel = read_index(&pdb, h.skel as usize).unwrap();
        let frag = read_index(&pdb, h.frag as usize).unwrap();
        let ncx = read_index(&pdb, h.ncx as usize).unwrap();
        assert!(!skel.entries.is_empty() && frag.entries.len() >= skel.entries.len());
        let labels: Vec<String> = ncx.entries.iter().filter_map(|e| ncx.label(*e.tag(3)?.first()?, true)).collect();
        assert_eq!(labels, ["Chương 1. Khởi đầu", "Chương 2. Chuyến đi", "Chương 3. Thành phố"]);
        let skels: Vec<(usize, usize, usize)> = skel
            .entries
            .iter()
            .map(|e| (e.tag(6).unwrap()[0] as usize, e.tag(6).unwrap()[1] as usize, e.tag(1).unwrap()[0] as usize))
            .collect();
        let frags: Vec<(usize, usize)> = frag
            .entries
            .iter()
            .map(|e| (std::str::from_utf8(&e.ident).unwrap().parse().unwrap(), e.tag(6).unwrap()[1] as usize))
            .collect();
        let files = rebuild_files(&text, &skels, &frags).expect("dựng lại tệp từ khung + mảnh");
        assert!(files.iter().all(|(_, f)| f.windows(7).any(|w| w == b"</html>")));
        let chapters = kf8_chapters(&pdb, 0, &h, &text);
        assert_eq!(chapters.len(), 3);
    }

    /// PDB tối giản: bản ghi 0 = PalmDOC + MOBI (UTF-8, `hlen` 232) + EXTH tác giả.
    fn build_pdb(compression: u16, text_recs: &[Vec<u8>], extra: &[Vec<u8>], huff_rec: u32, huff_count: u32) -> Vec<u8> {
        let mut r0 = Vec::new();
        r0.extend_from_slice(&compression.to_be_bytes());
        r0.extend_from_slice(&[0, 0]);
        r0.extend_from_slice(&0u32.to_be_bytes());
        r0.extend_from_slice(&(text_recs.len() as u16).to_be_bytes());
        r0.extend_from_slice(&4096u16.to_be_bytes());
        r0.extend_from_slice(&[0; 4]);
        let mut mobi = vec![0u8; 232];
        mobi[0..4].copy_from_slice(b"MOBI");
        mobi[4..8].copy_from_slice(&232u32.to_be_bytes());
        mobi[12..16].copy_from_slice(&65001u32.to_be_bytes());
        mobi[20..24].copy_from_slice(&6u32.to_be_bytes());
        for off in [92usize, 0xF4 - 16] {
            mobi[off..off + 4].copy_from_slice(&NONE.to_be_bytes());
        }
        mobi[96..100].copy_from_slice(&huff_rec.to_be_bytes());
        mobi[100..104].copy_from_slice(&huff_count.to_be_bytes());
        mobi[112..116].copy_from_slice(&0x40u32.to_be_bytes());
        r0.extend_from_slice(&mobi);
        let author = "Tác giả".as_bytes();
        r0.extend_from_slice(b"EXTH");
        r0.extend_from_slice(&(12 + 8 + author.len() as u32).to_be_bytes());
        r0.extend_from_slice(&1u32.to_be_bytes());
        r0.extend_from_slice(&100u32.to_be_bytes());
        r0.extend_from_slice(&(8 + author.len() as u32).to_be_bytes());
        r0.extend_from_slice(author);
        let recs: Vec<Vec<u8>> = std::iter::once(r0).chain(text_recs.iter().cloned()).chain(extra.iter().cloned()).collect();
        let mut out = vec![0u8; 78];
        out[..4].copy_from_slice(b"thu\0");
        out[60..68].copy_from_slice(b"BOOKMOBI");
        out[76..78].copy_from_slice(&(recs.len() as u16).to_be_bytes());
        let mut pos = 78 + recs.len() * 8;
        for r in &recs {
            out.extend_from_slice(&(pos as u32).to_be_bytes());
            out.extend_from_slice(&[0; 4]);
            pos += r.len();
        }
        for r in &recs {
            out.extend_from_slice(r);
        }
        out
    }

    #[test]
    fn huff_compressed_book_imports_end_to_end() {
        let (huff, cdic) =
            huff_tables(&[b"<html><body><h1>Ch\xc6\xb0\xc6\xa1ng 1</h1><p>", "Xin chào bạn.".as_bytes(), b"</p></body></html>"]);
        let data = build_pdb(17480, &[vec![255, 254, 253]], &[huff, cdic], 2, 2);
        let b = import_bytes(&data).unwrap();
        assert_eq!(b.author.as_deref(), Some("Tác giả"));
        assert_eq!(b.chapters.len(), 1);
        assert_eq!(b.chapters[0].paragraphs, ["Xin chào bạn."]);
        // Thiếu bảng mã HUFF / kiểu nén lạ: lỗi chứ không panic.
        assert!(import_bytes(&build_pdb(17480, &[vec![255]], &[], 2, 2)).is_err());
        assert!(import_bytes(&build_pdb(9, &[vec![1]], &[], NONE, 0)).is_err());
        // Không nén (1) cũng đọc được.
        let plain = build_pdb(1, &[b"<p>Mot doan van.</p><p>Hai.</p>".to_vec()], &[], NONE, 0);
        assert_eq!(import_bytes(&plain).unwrap().chapters[0].paragraphs.len(), 2);
    }

    #[test]
    fn mobi6_ncx_labels_are_parsed() {
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/kindle/sample.mobi")).unwrap();
        let pdb = Pdb::parse(&data).unwrap();
        let h = Header::parse(pdb.rec(0).unwrap()).unwrap();
        assert!(h.version < 8 && h.ncx != NONE);
        let ncx = read_index(&pdb, h.ncx as usize).unwrap();
        let toc: Vec<(u64, String)> =
            ncx.entries.iter().filter_map(|e| Some((*e.tag(1)?.first()?, ncx.label(*e.tag(3)?.first()?, h.utf8)?))).collect();
        assert_eq!(toc.len(), 3);
        assert_eq!(toc[1].1, "Chương 2. Chuyến đi");
        assert!(toc[0].0 < toc[1].0 && toc[1].0 < toc[2].0);
    }

    #[test]
    fn rejects_drm_kfx_and_junk() {
        assert!(import_bytes(b"\xeaDRMION\xee rest").err().unwrap().to_string().contains("DRM"));
        assert!(import_bytes(b"CONT\x02\x00").err().unwrap().to_string().contains("KFX"));
        assert!(import_bytes(&[0u8; 100]).is_err());
        assert!(import_bytes(b"").is_err());
    }
}
