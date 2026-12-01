#![no_main]
//! Fuzz bộ đọc EPUB (zip + XML): dữ liệu bất kỳ → chỉ được Ok/Err, không panic/treo.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fuzz.epub");
    std::fs::write(&path, data).unwrap();
    let _ = bookup_core::import::epub::import(&path);
});
