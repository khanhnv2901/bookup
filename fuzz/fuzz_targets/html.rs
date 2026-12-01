#![no_main]
//! Fuzz bộ phân tích HTML (dùng cho nhập HTML, chương EPUB và trang web): chuỗi bất kỳ → không panic/treo.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    let _ = bookup_core::import::html::parse(&s);
    let _ = bookup_core::import::html::decode_entities(&s);
});
