//! Giới hạn tài nguyên khi đọc dữ liệu không tin cậy (zip bomb, ảnh khai báo kích thước khổng lồ).

use anyhow::{anyhow, bail, Result};
use std::io::{Cursor, Read};
use std::path::Path;

/// Tối đa byte giải nén của MỘT mục trong file zip (EPUB).
pub const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
/// Tối đa tổng byte giải nén của cả file zip trong một lần nhập.
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// Cạnh ảnh tối đa (điểm ảnh) khi giải mã; scan 1200dpi A4 vẫn dưới mức này.
pub const MAX_IMAGE_SIDE: u32 = 20_000;
/// Bộ nhớ tối đa bộ giải mã ảnh được cấp phát.
pub const MAX_IMAGE_ALLOC: u64 = 768 * 1024 * 1024;

/// Cụm từ có trong mọi lỗi vượt trần giải nén (để chỗ gọi nhận ra và dừng hẳn).
pub const TOO_BIG_MARK: &str = "giải nén quá lớn";

/// Đọc hết `r` nhưng không quá `max` byte; vượt thì báo lỗi (không cấp phát quá trần).
pub fn read_limited<R: Read>(r: R, max: u64, what: &str) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    r.take(max + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        bail!("{what} {TOO_BIG_MARK} (trên {} MB) — có thể là file độc hại (zip bomb), đã dừng", max / 1024 / 1024);
    }
    Ok(buf)
}

/// Giải mã ảnh có giới hạn kích thước/bộ nhớ.
pub fn decode_image(bytes: &[u8]) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC);
    reader.limits(limits);
    reader.decode().map_err(|e| anyhow!("không đọc được ảnh (hỏng hoặc quá lớn, tối đa {MAX_IMAGE_SIDE}px/cạnh): {e}"))
}

/// Mở và giải mã file ảnh có giới hạn.
pub fn open_image(path: &Path) -> Result<image::DynamicImage> {
    let len = std::fs::metadata(path)?.len();
    if len > MAX_TOTAL_BYTES {
        bail!("file ảnh quá lớn ({} MB)", len / 1024 / 1024);
    }
    decode_image(&std::fs::read(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_limited_chan_vuot_tran() {
        assert_eq!(read_limited(&[1u8; 10][..], 10, "x").unwrap().len(), 10);
        assert!(read_limited(&[1u8; 11][..], 10, "x").is_err());
    }

    /// PNG nhỏ xíu nhưng khai báo 60000×60000: phải báo lỗi, không cấp phát.
    #[test]
    fn anh_khai_bao_khong_lo_bi_tu_choi() {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&60000u32.to_be_bytes());
        ihdr.extend_from_slice(&60000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 0, 0, 0, 0]); // 8-bit xám
        png.extend_from_slice(&13u32.to_be_bytes());
        let mut chunk = b"IHDR".to_vec();
        chunk.extend_from_slice(&ihdr);
        png.extend_from_slice(&chunk);
        png.extend_from_slice(&crc32(&chunk).to_be_bytes());
        let err = decode_image(&png).unwrap_err().to_string();
        assert!(err.contains("quá lớn"), "{err}");
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
}
