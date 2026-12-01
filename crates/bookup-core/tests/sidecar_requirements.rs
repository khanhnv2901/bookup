//! `sidecar/requirements.txt` (đầu vào của `pip-audit`) phải khớp bản ghim trong mã, kẻo quét lỗ hổng một bộ phụ thuộc
//! khác với bộ thực sự được cài cho người dùng.

use bookup_core::tts::vieneu::{KOKORO_ONNX_VERSION, SECURITY_FLOORS, VIENEU_VERSION};

#[test]
fn requirements_match_pinned_versions() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar/requirements.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("không đọc được {}: {e}", path.display()));
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    assert!(lines.contains(&format!("vieneu=={VIENEU_VERSION}").as_str()), "requirements.txt phải có vieneu=={VIENEU_VERSION}");
    assert!(
        lines.contains(&format!("kokoro-onnx=={KOKORO_ONNX_VERSION}").as_str()),
        "requirements.txt phải có kokoro-onnx=={KOKORO_ONNX_VERSION}"
    );
    for floor in SECURITY_FLOORS {
        assert!(lines.contains(floor), "requirements.txt phải có {floor}");
    }
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/scripts/build_pack.py");
    let pack = std::fs::read_to_string(&pack).unwrap();
    for floor in SECURITY_FLOORS {
        assert!(pack.contains(&format!("\"{floor}\"")), "build_pack.py phải có {floor} trong SECURITY_FLOORS");
    }
}
