//! Xử lý âm thanh thô: bọc WAV, nối PCM, mã hóa MP3.

/// Bọc PCM s16le mono thành một file WAV đầy đủ header.
pub fn pcm_to_wav(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // kích thước khối fmt
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte/giây
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bit/mẫu
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Đoạn lặng (PCM s16le mono) dài `ms` mili giây.
pub fn silence(sample_rate: u32, ms: u32) -> Vec<u8> {
    vec![0u8; (sample_rate as usize * ms as usize / 1000) * 2]
}

/// Thời lượng (giây) của PCM s16le mono.
pub fn pcm_seconds(pcm: &[u8], sample_rate: u32) -> f64 {
    pcm.len() as f64 / 2.0 / sample_rate as f64
}

/// Đọc WAV 16-bit mono do `pcm_to_wav` tạo ra: (sample_rate, dữ liệu PCM). Dùng cho test và kiểm tra.
pub fn parse_wav(wav: &[u8]) -> Option<(u32, &[u8])> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    // Duyệt các chunk (giọng hệ thống có thể chèn `fmt ` dài 18 byte hoặc chunk LIST/fact trước `data`).
    let (mut rate, mut pos) = (None, 12usize);
    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let len = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body = pos + 8;
        if id == b"fmt " {
            rate = Some(u32::from_le_bytes(wav.get(body + 4..body + 8)?.try_into().ok()?));
        } else if id == b"data" {
            // Luồng có thể ghi độ dài 0 hoặc quá lớn: lấy tới hết file.
            let end = if len == 0 || body + len > wav.len() { wav.len() } else { body + len };
            return rate.map(|r| (r, &wav[body..end]));
        }
        pos = body + len + (len & 1);
    }
    None
}

/// Bộ mã hóa MP3 64 kbps mono theo luồng: đưa từng đoạn PCM s16le vào, nhận ngay phần MP3 tương ứng
/// (không phải giữ cả chương ở dạng PCM trong RAM).
pub struct Mp3Stream {
    enc: mp3lame_encoder::Encoder,
}

impl Mp3Stream {
    pub fn new(sample_rate: u32) -> anyhow::Result<Self> {
        use anyhow::anyhow;
        use mp3lame_encoder::Builder;
        let mut b = Builder::new().ok_or_else(|| anyhow!("không khởi tạo được bộ mã hóa MP3"))?;
        b.set_num_channels(1).map_err(|e| anyhow!("MP3: {e:?}"))?;
        b.set_sample_rate(sample_rate).map_err(|e| anyhow!("MP3: {e:?}"))?;
        b.set_brate(mp3lame_encoder::Bitrate::Kbps64).map_err(|e| anyhow!("MP3: {e:?}"))?;
        b.set_quality(mp3lame_encoder::Quality::Good).map_err(|e| anyhow!("MP3: {e:?}"))?;
        Ok(Self { enc: b.build().map_err(|e| anyhow!("MP3: {e:?}"))? })
    }

    /// Mã hóa một đoạn PCM, trả về các byte MP3 đã sẵn sàng.
    pub fn push(&mut self, pcm: &[u8]) -> anyhow::Result<Vec<u8>> {
        use anyhow::anyhow;
        use mp3lame_encoder::MonoPcm;
        let samples: Vec<i16> = pcm.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let mut out: Vec<u8> = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(samples.len()));
        let n = self.enc.encode(MonoPcm(&samples), out.spare_capacity_mut()).map_err(|e| anyhow!("MP3: {e:?}"))?;
        // SAFETY: bộ mã hóa đã ghi `n` byte vào vùng dự phòng.
        unsafe { out.set_len(out.len() + n) };
        Ok(out)
    }

    /// Xả nốt phần còn lại.
    pub fn finish(mut self) -> anyhow::Result<Vec<u8>> {
        use anyhow::anyhow;
        use mp3lame_encoder::FlushNoGap;
        let mut out: Vec<u8> = Vec::with_capacity(7200);
        let n = self.enc.flush::<FlushNoGap>(out.spare_capacity_mut()).map_err(|e| anyhow!("MP3: {e:?}"))?;
        // SAFETY: như trên.
        unsafe { out.set_len(out.len() + n) };
        Ok(out)
    }
}

/// Mã hóa PCM s16le mono thành MP3 64 kbps (mono, tiếng nói; nhỏ hơn WAV ~6 lần).
pub fn pcm_to_mp3(pcm: &[u8], sample_rate: u32) -> anyhow::Result<Vec<u8>> {
    let mut s = Mp3Stream::new(sample_rate)?;
    let mut out = s.push(pcm)?;
    out.extend(s.finish()?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_dung() {
        let pcm = vec![1u8, 0, 2, 0, 3, 0];
        let w = pcm_to_wav(&pcm, 24000);
        assert_eq!(w.len(), 44 + 6);
        let (rate, data) = parse_wav(&w).unwrap();
        assert_eq!(rate, 24000);
        assert_eq!(data, &pcm[..]);
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 6);
        assert!(parse_wav(b"khong phai wav").is_none());
    }

    #[test]
    fn silence_dung_do_dai() {
        assert_eq!(silence(24000, 500).len(), 24000);
        assert!((pcm_seconds(&silence(24000, 500), 24000) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn mp3_nho_hon_wav() {
        // 1 giây sóng sin 440 Hz
        let pcm: Vec<u8> = (0..24000)
            .flat_map(|i| (((i as f32 * 440.0 * std::f32::consts::TAU / 24000.0).sin() * 8000.0) as i16).to_le_bytes())
            .collect();
        let mp3 = pcm_to_mp3(&pcm, 24000).unwrap();
        assert!(mp3.len() > 1000 && mp3.len() < pcm.len() / 4, "mp3 = {} byte", mp3.len());
        assert!(mp3.starts_with(&[0xFF]) || mp3.starts_with(b"ID3"));
    }
}

/// Đổi tần số lấy mẫu PCM s16le mono bằng nội suy tuyến tính (đủ cho lời nói; dùng cho giọng hệ thống).
pub fn resample_s16(pcm: &[u8], from: u32, to: u32) -> Vec<u8> {
    if from == to || from == 0 || pcm.len() < 4 {
        return pcm.to_vec();
    }
    let src: Vec<i16> = pcm.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let n = (src.len() as u64 * to as u64 / from as u64) as usize;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let pos = i as f64 * from as f64 / to as f64;
        let k = pos as usize;
        let frac = pos - k as f64;
        let a = src[k.min(src.len() - 1)] as f64;
        let b = src[(k + 1).min(src.len() - 1)] as f64;
        out.extend_from_slice(&((a + (b - a) * frac).round() as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod resample_tests {
    use super::*;

    #[test]
    fn doi_tan_so() {
        let pcm: Vec<u8> = (0..2205i16).flat_map(|i| (i * 10).to_le_bytes()).collect();
        let out = resample_s16(&pcm, 22050, 24000);
        assert_eq!(out.len() / 2, 2400);
        assert_eq!(resample_s16(&pcm, 24000, 24000), pcm);
    }
}
