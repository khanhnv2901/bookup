//! Mở file từ hệ điều hành ("Mở bằng BookUp", `bookup-app file.epub`, macOS `RunEvent::Opened`).
//!
//! Hợp đồng với UI (xem `docs/DESIGN.md` §7.3–7.4):
//! - event `open-files` `{ paths: string[] }`: có file cần nhập và mở;
//! - command `take_pending_open_files() -> string[]`: lấy (và xóa) các file đến trước khi UI sẵn sàng.
//!
//! Cho tới khi UI gọi `take_pending_open_files` lần đầu, file được giữ trong hàng chờ (không phát
//! event, vì lúc khởi động lạnh UI chưa nghe kịp). Sau đó mọi file mới được phát thẳng bằng event.

use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Định dạng BookUp nhập được qua "Mở bằng" (khớp `bundle.fileAssociations` + các định dạng khác).
const EXTS: &[&str] = &[
    "epub", "pdf", "docx", "txt", "md", "markdown", "html", "htm", "png", "jpg", "jpeg", "webp",
    "bmp", "tif", "tiff",
];

#[derive(Default)]
pub struct OpenFiles {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    ui_ready: bool,
    pending: Vec<String>,
}

#[derive(Serialize, Clone)]
struct OpenFilesPayload {
    paths: Vec<String>,
}

/// Lọc tham số dòng lệnh: giữ các đường dẫn là file có đuôi được hỗ trợ.
pub fn files_from_args<I, S>(args: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .map(|a| a.as_ref().trim_matches('"').to_string())
        .filter(|a| !a.starts_with('-'))
        .filter(|a| {
            let p = Path::new(a);
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        })
        .collect()
}

/// Chuyển file vào UI: phát event nếu UI đã sẵn sàng, ngược lại xếp hàng chờ.
pub fn dispatch(app: &AppHandle, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    let state = app.state::<OpenFiles>();
    let mut g = state.inner.lock().unwrap();
    if g.ui_ready {
        drop(g);
        let _ = app.emit("open-files", OpenFilesPayload { paths });
    } else {
        g.pending.extend(paths);
    }
}

/// Đưa cửa sổ chính lên trước (khi mở file lúc app đang chạy).
pub fn focus_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[tauri::command]
pub fn take_pending_open_files(state: tauri::State<'_, OpenFiles>) -> Vec<String> {
    let mut g = state.inner.lock().unwrap();
    g.ui_ready = true;
    std::mem::take(&mut g.pending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_args() {
        let dir = std::env::temp_dir().join(format!("bookup-of-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("a.EPUB");
        let bad = dir.join("a.exe");
        std::fs::write(&ok, b"x").unwrap();
        std::fs::write(&bad, b"x").unwrap();
        let got = files_from_args([
            "bookup-app".to_string(),
            "--flag".to_string(),
            ok.to_string_lossy().into_owned(),
            bad.to_string_lossy().into_owned(),
            dir.join("missing.pdf").to_string_lossy().into_owned(),
        ]);
        assert_eq!(got, vec![ok.to_string_lossy().into_owned()]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
