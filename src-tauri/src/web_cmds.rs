//! Các command "Đọc từ link" (docs/WEB-IMPORT.md §5): xem trước, nhập, cập nhật, dừng.

use crate::state::AppState;
use bookup_core::web::{self, Fetcher, Mode, WebError, WebPreview};
use bookup_core::BookMeta;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

type Res<T> = Result<T, String>;

/// Lỗi gửi cho UI. Lỗi mà "Mở trang trong app" giúp được mang tiền tố `web-blocked:`.
pub fn werr(e: WebError) -> String {
    if e.can_open_in_app() {
        format!("web-blocked:{e}")
    } else {
        e.to_string()
    }
}

#[derive(Serialize)]
pub struct WebPreviewOut {
    #[serde(flatten)]
    pub preview: WebPreview,
    /// Link này đã có trong thư viện (dán lại thì mở cuốn đó).
    pub existing_id: Option<String>,
}

#[derive(Serialize)]
pub struct WebImportOut {
    pub meta: BookMeta,
    /// Lý do dừng sớm (lỗi, robots, hủy…); chương đã lấy vẫn được giữ.
    pub notice: Option<String>,
    /// Link đã có trong thư viện nên không nhập lại.
    pub existing: bool,
    /// Số chương mới thêm (cập nhật).
    pub added: usize,
}

/// Chỉ một tác vụ web tại một thời điểm.
struct Busy<'a>(&'a std::sync::atomic::AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn begin(state: &AppState) -> Res<(Fetcher, Busy<'_>)> {
    if state.web_busy.swap(true, Ordering::SeqCst) {
        return Err("Đang lấy một trang khác. Hãy chờ hoặc bấm Dừng.".into());
    }
    state.cancel_web.store(false, Ordering::SeqCst);
    Ok((Fetcher::new(state.cancel_web.clone()), Busy(&state.web_busy)))
}

fn parse_mode(mode: &str, max: Option<usize>, from: Option<usize>, to: Option<usize>) -> Res<Mode> {
    Ok(match mode {
        "single" => Mode::Single,
        "chain" => Mode::Chain { max: max.unwrap_or(web::chain::DEFAULT_MAX) },
        "toc" => Mode::Toc { from: from.unwrap_or(1), to: to.unwrap_or(web::chain::DEFAULT_MAX) },
        _ => return Err(format!("chế độ không hợp lệ: {mode}")),
    })
}

#[tauri::command]
pub async fn web_preview(state: State<'_, AppState>, url: String) -> Res<WebPreviewOut> {
    let (fetcher, _busy) = begin(&state)?;
    let preview = web::preview(&fetcher, &url).await.map_err(werr)?;
    let existing_id = state.library.find_web_book(&url).or_else(|| state.library.find_web_book(&preview.url));
    Ok(WebPreviewOut { preview, existing_id })
}

#[tauri::command]
pub async fn web_import(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    mode: String,
    max: Option<usize>,
    from: Option<usize>,
    to: Option<usize>,
) -> Res<WebImportOut> {
    if let Some(id) = state.library.find_web_book(&url) {
        let book = state.library.load_book(&id).map_err(|e| format!("{e:#}"))?;
        return Ok(WebImportOut { meta: state.library.meta(&book), notice: None, existing: true, added: 0 });
    }
    let mode = parse_mode(&mode, max, from, to)?;
    let (fetcher, _busy) = begin(&state)?;
    let out = web::import(&fetcher, &url, mode, &|p| {
        let _ = app.emit("import-progress", p);
    })
    .await
    .map_err(werr)?;
    state.library.save_book(&out.book).map_err(|e| format!("{e:#}"))?;
    Ok(WebImportOut { meta: state.library.meta(&out.book), notice: out.notice, existing: false, added: out.book.chapters.len() })
}

#[tauri::command]
pub async fn web_update(app: AppHandle, state: State<'_, AppState>, id: String, max: Option<usize>) -> Res<WebImportOut> {
    let book = state.library.load_book(&id).map_err(|e| format!("{e:#}"))?;
    let (fetcher, _busy) = begin(&state)?;
    let out = web::update(&fetcher, book, max, &|p| {
        let _ = app.emit("import-progress", p);
    })
    .await
    .map_err(werr)?;
    if out.added > 0 {
        state.library.save_book(&out.book).map_err(|e| format!("{e:#}"))?;
    }
    Ok(WebImportOut { meta: state.library.meta(&out.book), notice: out.notice, existing: false, added: out.added })
}

#[tauri::command]
pub fn web_cancel(state: State<'_, AppState>) {
    state.cancel_web.store(true, Ordering::SeqCst);
}
