//! Tích hợp riêng macOS: OCR bằng Vision (`VNRecognizeTextRequest`), có sẵn từ macOS 10.15, không cần tải.

use crate::layout::{LayoutLine, PageLayout};
use anyhow::{anyhow, Result};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

/// Ngôn ngữ Vision nhận diện được (vd "en-US", "vi-VT", "zh-Hans"); rỗng nếu không lấy được.
pub fn ocr_languages() -> Vec<String> {
    autoreleasepool(|_| {
        // SAFETY: `init` ngay sau `alloc` là mẫu khởi tạo chuẩn của Objective-C.
        let request = unsafe { VNRecognizeTextRequest::init(VNRecognizeTextRequest::alloc()) };
        // SAFETY: gọi phương thức đồng bộ không có tiền điều kiện đặc biệt.
        match unsafe { request.supportedRecognitionLanguagesAndReturnError() } {
            Ok(langs) => langs.iter().map(|s| s.to_string()).collect(),
            Err(_) => Vec::new(),
        }
    })
}

/// Nhận diện chữ trong ảnh PNG bằng Vision, trả về văn bản theo dòng (đúng thứ tự đọc Vision trả về).
/// `lang`: mã ngôn ngữ ưu tiên (vd "en-US"); rỗng = để Vision tự chọn.
pub fn ocr_layout(png: &[u8], lang: &str) -> Result<PageLayout> {
    autoreleasepool(|_| {
        let data = NSData::with_bytes(png);
        let options: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::new();
        let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &options);

        // SAFETY: `init` ngay sau `alloc` là mẫu khởi tạo chuẩn của Objective-C.
        let request = unsafe { VNRecognizeTextRequest::init(VNRecognizeTextRequest::alloc()) };
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        if !lang.trim().is_empty() {
            request.setRecognitionLanguages(&NSArray::from_retained_slice(&[NSString::from_str(lang.trim())]));
        }

        let base: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
        let requests = NSArray::from_retained_slice(&[base]);
        handler.performRequests_error(&requests).map_err(|e| anyhow!("Vision OCR lỗi: {}", e.localizedDescription()))?;

        // Vision trả toạ độ chuẩn hoá 0–1, gốc ở góc DƯỚI trái → đổi sang điểm ảnh, gốc ở góc trên trái.
        let (width, height) = crate::safe::decode_image(png).map(|i| (i.width() as f32, i.height() as f32))?;
        let mut lines = Vec::new();
        if let Some(results) = request.results() {
            for obs in results.iter() {
                let candidates = obs.topCandidates(1);
                if let Some(best) = candidates.iter().next() {
                    let text = best.string().to_string();
                    // SAFETY: `boundingBox` chỉ đọc thuộc tính của quan sát Vision hợp lệ.
                    let bb = unsafe { obs.boundingBox() };
                    let (x, w, h) = (bb.origin.x as f32 * width, bb.size.width as f32 * width, bb.size.height as f32 * height);
                    let y = (1.0 - (bb.origin.y + bb.size.height) as f32) * height;
                    if !text.trim().is_empty() {
                        let mut l = LayoutLine::new(text.trim(), x, y, w, h);
                        l.conf = Some(best.confidence());
                        lines.push(l);
                    }
                }
            }
        }
        Ok(PageLayout { width, height, lines })
    })
}
