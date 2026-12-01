//! Tích hợp Windows Runtime (có sẵn trên Windows 10/11, không cần cài thêm):
//! - Windows.Data.Pdf: render trang PDF thành ảnh (để OCR trang scan)
//! - Windows.Media.Ocr: nhận diện chữ
//! - Windows.Media.SpeechSynthesis: giọng đọc offline

use crate::layout::{LayoutLine, PageLayout};
use anyhow::{anyhow, Context, Result};
use std::path::Path;
use windows::core::HSTRING;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
use windows::Media::Ocr::OcrEngine;
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, DataWriter, IInputStream, InMemoryRandomAccessStream};

fn init() {
    // Có thể đã được khởi tạo ở luồng này -> bỏ qua lỗi.
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
}

fn read_all(input: &IInputStream, size: u32) -> Result<Vec<u8>> {
    let reader = DataReader::CreateDataReader(input)?;
    reader.LoadAsync(size)?.get()?;
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf)?;
    Ok(buf)
}

fn bytes_to_stream(bytes: &[u8]) -> Result<InMemoryRandomAccessStream> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.FlushAsync()?.get()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    Ok(stream)
}

pub struct PdfRenderer {
    doc: PdfDocument,
}

impl PdfRenderer {
    pub fn open(path: &Path) -> Result<Self> {
        init();
        let abs = std::path::absolute(path)?;
        let s = abs.display().to_string();
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(s))?.get().context("Windows không mở được file PDF")?;
        let doc = PdfDocument::LoadFromFileAsync(&file)?.get().context("Windows không đọc được PDF (có thể có mật khẩu)")?;
        Ok(Self { doc })
    }

    pub fn page_count(&self) -> Result<u32> {
        Ok(self.doc.PageCount()?)
    }

    /// Render trang (0-based) thành PNG rộng `width` px.
    pub fn render_png(&self, index: u32, width: u32) -> Result<Vec<u8>> {
        let page = self.doc.GetPage(index)?;
        let size = page.Size()?;
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth(width)?;
        let ratio = if size.Width > 0.0 { size.Height / size.Width } else { 1.4 };
        opts.SetDestinationHeight((width as f32 * ratio) as u32)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)?.get()?;
        let size = stream.Size()? as u32;
        read_all(&stream.GetInputStreamAt(0)?, size)
    }
}

fn ocr_engine(lang: &str) -> Result<OcrEngine> {
    if !lang.trim().is_empty() {
        let l = Language::CreateLanguage(&HSTRING::from(lang.trim()))?;
        if OcrEngine::IsLanguageSupported(&l)? {
            return OcrEngine::TryCreateFromLanguage(&l).map_err(|e| anyhow!("Windows OCR: {e}"));
        }
        return Err(anyhow!(
            "Windows OCR chưa có ngôn ngữ '{lang}'. Vào Settings > Time & Language > Language để cài gói ngôn ngữ, hoặc dùng Tesseract."
        ));
    }
    OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| anyhow!("Windows OCR không khả dụng: {e}"))
}

pub fn ocr_languages() -> Result<Vec<String>> {
    init();
    let mut out = Vec::new();
    for l in OcrEngine::AvailableRecognizerLanguages()? {
        out.push(l.LanguageTag()?.to_string());
    }
    Ok(out)
}

pub fn ocr_layout(png: &[u8], lang: &str) -> Result<PageLayout> {
    init();
    // Thu nhỏ nếu vượt kích thước tối đa engine cho phép.
    let max = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let img = crate::safe::decode_image(png)?;
    let bytes = if img.width() > max || img.height() > max {
        let resized = img.resize(max, max, image::imageops::FilterType::Lanczos3);
        let mut out = std::io::Cursor::new(Vec::new());
        resized.write_to(&mut out, image::ImageFormat::Png)?;
        out.into_inner()
    } else {
        png.to_vec()
    };
    let stream = bytes_to_stream(&bytes)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let bitmap = decoder.GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?.get()?;
    let engine = ocr_engine(lang)?;
    let result = engine.RecognizeAsync(&bitmap)?.get()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        // Hộp dòng = hợp hộp các từ (OcrLine không có BoundingRect riêng).
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for w in line.Words()? {
            let r = w.BoundingRect()?;
            x0 = x0.min(r.X);
            y0 = y0.min(r.Y);
            x1 = x1.max(r.X + r.Width);
            y1 = y1.max(r.Y + r.Height);
        }
        let text = line.Text()?.to_string();
        if x0 <= x1 && !text.trim().is_empty() {
            lines.push(LayoutLine::new(text.trim(), x0, y0, x1 - x0, y1 - y0));
        }
    }
    Ok(PageLayout { width: bitmap.PixelWidth()? as f32, height: bitmap.PixelHeight()? as f32, lines })
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SystemVoice {
    pub name: String,
    pub lang: String,
    /// Id ổn định của giọng (VoiceInformation.Id), dùng khi khớp chính xác.
    pub id: String,
}

pub fn system_voices() -> Result<Vec<SystemVoice>> {
    init();
    let mut out = Vec::new();
    for v in SpeechSynthesizer::AllVoices()? {
        out.push(SystemVoice { name: v.DisplayName()?.to_string(), lang: v.Language()?.to_string(), id: v.Id()?.to_string() });
    }
    Ok(out)
}

/// Đọc văn bản bằng giọng Windows, trả về WAV. `lang` vd "vi-VN".
pub fn speak_wav(text: &str, voice: &str, lang: &str, rate_percent: i32) -> Result<Vec<u8>> {
    init();
    let synth = SpeechSynthesizer::new()?;
    let lang_lower = lang.to_ascii_lowercase();
    let prefix = lang_lower.split('-').next().unwrap_or("").to_string();
    let voices: Vec<_> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
    // Khớp giọng được yêu cầu theo thứ tự: id → tên đúng → tên không phân biệt hoa/thường (bỏ tiền tố
    // "Microsoft ") → tên chứa chuỗi yêu cầu. Chỉ khi không có tên giọng mới chọn theo ngôn ngữ.
    let mut chosen = None;
    let want = voice.trim();
    if !want.is_empty() {
        let canon = |s: &str| s.trim().to_lowercase().trim_start_matches("microsoft ").to_string();
        let w = canon(want);
        let name =
            |v: &windows::Media::SpeechSynthesis::VoiceInformation| v.DisplayName().map(|n| n.to_string()).unwrap_or_default();
        chosen = voices
            .iter()
            .find(|v| v.Id().map(|i| i == want).unwrap_or(false))
            .or_else(|| voices.iter().find(|v| name(v) == want))
            .or_else(|| voices.iter().find(|v| canon(&name(v)) == w))
            .or_else(|| voices.iter().find(|v| canon(&name(v)).contains(&w)))
            .cloned();
    }
    if chosen.is_none() {
        for v in &voices {
            let vl = v.Language()?.to_string().to_ascii_lowercase();
            if vl == lang_lower {
                chosen = Some(v.clone());
                break;
            }
            if chosen.is_none() && vl.starts_with(&prefix) {
                chosen = Some(v.clone());
            }
        }
    }
    match chosen {
        Some(v) => synth.SetVoice(&v)?,
        None => {
            return Err(anyhow!(
            "Windows chưa có giọng đọc cho '{lang}'. Cài thêm trong Settings > Time & Language > Speech, hoặc tải giọng VieNeu."
        ))
        }
    }
    let rate = (1.0 + rate_percent as f64 / 100.0).clamp(0.5, 3.0);
    if let Ok(opts) = synth.Options() {
        let _ = opts.SetSpeakingRate(rate);
    }
    let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?;
    let size = stream.Size()? as u32;
    read_all(&stream.GetInputStreamAt(0)?, size)
}
