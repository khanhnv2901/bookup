//! Cửa sổ "Mở trang trong app" (docs/WEB-IMPORT.md §6): dự phòng khi trang chặn tải tự động.
//!
//! Một cửa sổ gồm hai webview: thanh trên cùng của BookUp (`web-bar`, nội dung cục bộ) và trang web
//! (`web-page`, nội dung từ xa). Người dùng tự cuộn, tự qua bước kiểm tra nếu có, rồi bấm
//! "Lấy nội dung trang này" trên thanh.
//!
//! An toàn: trang từ xa **không có capability nào** và không gọi được lệnh nào của app. Việc đọc
//! trang do phía Rust làm bằng `Webview::eval_with_callback` (kết quả trả thẳng về Rust, không đi
//! qua IPC của trang). Mọi lệnh ở đây chỉ nhận từ webview `web-bar` (hoặc cửa sổ chính).

use crate::state::AppState;
use crate::web_cmds::werr;
use bookup_core::web::{self, WebError};
use bookup_core::BookMeta;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, Webview, WebviewUrl, WindowEvent};

type Res<T> = Result<T, String>;

pub const WIN: &str = "web-view";
pub const BAR: &str = "web-bar";
pub const PAGE: &str = "web-page";
/// Chiều cao thanh trên (px logic).
const BAR_H: f64 = 54.0;

#[derive(Serialize, Clone)]
pub struct WebCaptured {
    pub meta: BookMeta,
    pub added: usize,
    pub notice: Option<String>,
    pub kind: String,
    /// Sách mới được tạo (không phải thêm chương vào sách cũ).
    pub created: bool,
}

fn layout(app: &AppHandle) {
    let Some(window) = app.get_window(WIN) else { return };
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else { return };
    let bar = ((BAR_H * scale).round() as u32).min(size.height);
    let rest = size.height.saturating_sub(bar);
    if let Some(b) = app.get_webview(BAR) {
        let _ = b.set_position(PhysicalPosition::new(0, 0));
        let _ = b.set_size(PhysicalSize::new(size.width, bar));
    }
    if let Some(p) = app.get_webview(PAGE) {
        let _ = p.set_position(PhysicalPosition::new(0, bar as i32));
        let _ = p.set_size(PhysicalSize::new(size.width, rest));
    }
}

fn from_bar(w: &Webview) -> Res<()> {
    if w.label() == BAR {
        Ok(())
    } else {
        Err("lệnh chỉ nhận từ thanh của cửa sổ web".into())
    }
}

fn terr(e: tauri::Error) -> String {
    format!("{e}")
}

/// Mở cửa sổ web tới `url`. `book_id`: các lần "Lấy nội dung" sau sẽ thêm chương vào cuốn đó.
#[tauri::command]
pub async fn web_open_window(
    app: AppHandle,
    state: State<'_, AppState>,
    webview: Webview,
    url: String,
    book_id: Option<String>,
) -> Res<()> {
    if webview.label() != "main" {
        return Err("lệnh chỉ nhận từ cửa sổ chính".into());
    }
    open_window(&app, &state, &url, book_id).await
}

pub(crate) async fn open_window(app: &AppHandle, state: &AppState, url: &str, book_id: Option<String>) -> Res<()> {
    let parsed = web::chain::normalize_url(url).map_err(|e| e.to_string())?;
    // Chặn loopback/LAN/link-local như bộ tải trang (SSRF): trang web không được trỏ vào dịch vụ nội bộ.
    web::fetch::check_public_url(&parsed).await.map_err(|e| e.to_string())?;
    *state.web_target.lock().unwrap_or_else(|p| p.into_inner()) = book_id;

    if let Some(win) = app.get_window(WIN) {
        if let Some(page) = app.get_webview(PAGE) {
            page.navigate(parsed).map_err(terr)?;
        }
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let window = WindowBuilder::new(app, WIN)
        .title("BookUp — Mở trang trong app")
        .inner_size(1100.0, 820.0)
        .min_inner_size(640.0, 420.0)
        .build()
        .map_err(terr)?;
    let (size, scale) = (window.inner_size().map_err(terr)?, window.scale_factor().map_err(terr)?);
    let bar = ((BAR_H * scale).round() as u32).min(size.height);
    window
        .add_child(
            WebviewBuilder::new(BAR, WebviewUrl::App("web-bar.html".into())),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(size.width, bar),
        )
        .map_err(terr)?;
    // Trang từ xa: chỉ http/https; không có capability nào (xem ghi chú đầu file).
    // `on_navigation` chạy trên luồng giao diện: chỉ kiểm không cần DNS ở đây (tránh đứng app khi DNS chậm);
    // phần phân giải tên miền làm nền, nếu trỏ vào mạng nội bộ thì đưa trang về about:blank.
    let nav_app = app.clone();
    let page = WebviewBuilder::new(PAGE, WebviewUrl::External(parsed)).on_navigation(move |u| {
        if u.scheme() == "about" {
            return true;
        }
        if web::fetch::check_public_url_no_dns(u).is_err() {
            return false;
        }
        let (app, u) = (nav_app.clone(), u.clone());
        tauri::async_runtime::spawn(async move {
            if let Err(e) = web::fetch::check_public_url(&u).await {
                if let Some(page) = app.get_webview(PAGE) {
                    if let Ok(blank) = "about:blank".parse() {
                        let _ = page.navigate(blank);
                    }
                }
                let _ = app.emit("web-navigation-blocked", e.to_string());
            }
        });
        true
    });
    window
        .add_child(page, PhysicalPosition::new(0, bar as i32), PhysicalSize::new(size.width, size.height.saturating_sub(bar)))
        .map_err(terr)?;

    let handle = app.clone();
    window.on_window_event(move |e| match e {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => layout(&handle),
        WindowEvent::Destroyed => *handle.state::<AppState>().web_target.lock().unwrap_or_else(|p| p.into_inner()) = None,
        _ => {}
    });
    Ok(())
}

/// Người dùng bấm "Lấy nội dung trang này" trên thanh: đọc DOM của trang đang hiển thị, đưa vào bộ trích chung.
#[tauri::command]
pub async fn web_capture(app: AppHandle, state: State<'_, AppState>, webview: Webview) -> Res<WebCaptured> {
    from_bar(&webview)?;
    capture(&app, &state).await
}

pub(crate) async fn capture(app: &AppHandle, state: &AppState) -> Res<WebCaptured> {
    let page = app.get_webview(PAGE).ok_or("Cửa sổ trang web chưa mở.")?;
    let url = page.url().map_err(terr)?;
    // Trang có thể đã tự chuyển sang địa chỉ nội bộ trước khi bị đưa về about:blank: kiểm lại, không đọc DOM.
    web::fetch::check_public_url(&url).await.map_err(werr)?;

    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx = Mutex::new(Some(tx));
    page.eval_with_callback("document.documentElement.outerHTML", move |s| {
        if let Some(tx) = tx.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = tx.send(s);
        }
    })
    .map_err(terr)?;
    let raw = tokio::time::timeout(Duration::from_secs(15), rx)
        .await
        .map_err(|_| werr(WebError::Timeout))?
        .map_err(|_| "Không đọc được trang.".to_string())?;
    // Kết quả là chuỗi JSON (một chuỗi ký tự). Dữ liệu không tin cậy: giới hạn 10 MB, chỉ giữ chữ.
    if raw.len() > web::fetch::MAX_BYTES * 2 {
        return Err(werr(WebError::TooLarge));
    }
    let html: String = serde_json::from_str(&raw).map_err(|_| "Trang trả về dữ liệu không hợp lệ.".to_string())?;

    let target = state.web_target.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let book = match &target {
        Some(id) => Some(state.library.load_book(id).map_err(|e| format!("{e:#}"))?),
        None => None,
    };
    let created = book.is_none();
    let u = url.to_string();
    let out = tokio::task::spawn_blocking(move || match book {
        Some(b) => web::append_html(b, &u, &html),
        None => web::import_html(&u, &html),
    })
    .await
    .map_err(|e| format!("tác vụ nền bị lỗi: {e}"))?
    .map_err(werr)?;
    state.library.save_book(&out.book).map_err(|e| format!("{e:#}"))?;
    let kind = out.book.web.as_ref().map(|w| w.kind.clone()).unwrap_or_default();
    if created && kind == "serial" {
        // Các lần bấm tiếp theo sẽ thêm chương vào chính cuốn này.
        *state.web_target.lock().unwrap_or_else(|p| p.into_inner()) = Some(out.book.id.clone());
    }
    let result = WebCaptured { meta: state.library.meta(&out.book), added: out.added.max(1), notice: out.notice, kind, created };
    let _ = app.emit_to("main", "web-captured", &result);
    Ok(result)
}

#[tauri::command]
pub fn web_window_close(app: AppHandle, webview: Webview) -> Res<()> {
    from_bar(&webview)?;
    if let Some(w) = app.get_window(WIN) {
        w.destroy().map_err(terr)?;
    }
    Ok(())
}

/// Boss key: ẩn/hiện cửa sổ web (chỉ từ cửa sổ chính).
#[tauri::command]
pub fn web_window_hide(app: AppHandle, webview: Webview, hidden: bool) -> Res<()> {
    if webview.label() != "main" {
        return Err("lệnh chỉ nhận từ cửa sổ chính".into());
    }
    if let Some(w) = app.get_window(WIN) {
        if hidden {
            w.hide().map_err(terr)?;
        } else {
            w.show().map_err(terr)?;
        }
    }
    Ok(())
}
