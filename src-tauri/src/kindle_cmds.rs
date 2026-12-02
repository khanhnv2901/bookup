//! Chuyển định dạng hàng loạt và gửi sách tới Kindle (USB / email Send to Kindle).

use crate::commands::{aerr, join_err, resolve_lang};
use crate::state::AppState;
use bookup_core::{
    export::{self, FormatInfo},
    kindle::{self, KindleDevice},
    secrets,
    settings::KindleSettings,
    Book, ContentMode, Translation,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

type Res<T> = Result<T, String>;

// ───────────────────────── chuyển hàng loạt ─────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ConvertProgress {
    /// Số thứ tự cuốn (0-based) và tổng số.
    index: usize,
    total: usize,
    book_id: String,
    title: String,
    /// "start" | "done" | "error"
    status: &'static str,
    path: Option<String>,
    error: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ConvertDone {
    ok: usize,
    failed: usize,
    cancelled: bool,
    dir: String,
}

fn progress(app: &AppHandle, p: ConvertProgress) {
    let _ = app.emit("convert-progress", p);
}

#[tauri::command]
pub fn convert_formats() -> Vec<FormatInfo> {
    export::batch_formats()
}

/// Sách + bản dịch đã kiểm (bản dịch/song ngữ mà chưa dịch → lỗi riêng cho cuốn đó).
fn load_for_export(
    state: &AppState,
    id: &str,
    mode: ContentMode,
    lang: Option<String>,
) -> anyhow::Result<(Book, Translation, String)> {
    let book = state.library.load_book(id)?;
    let lang = resolve_lang(state, &book, lang);
    let tr = state.library.load_translation(&book, &lang);
    if mode != ContentMode::Original && tr.translated_count() == 0 {
        anyhow::bail!("Sách chưa được dịch sang {lang}. Hãy dịch trước hoặc chọn bản gốc.");
    }
    Ok((book, tr, lang))
}

/// Chuyển nhiều sách sang `format` vào thư mục `dir`. Chạy nền; tiến độ qua `convert-progress`, kết thúc `convert-done`.
#[tauri::command]
pub fn convert_books(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    format: String,
    mode: String,
    lang: Option<String>,
    dir: String,
) -> Res<()> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    if !export::batch_formats().iter().any(|f| f.id == format) {
        return Err(format!("định dạng không dùng được khi chuyển hàng loạt: {format}"));
    }
    if ids.is_empty() {
        return Err("Chưa chọn cuốn nào.".into());
    }
    let dir = PathBuf::from(dir);
    if !dir.is_dir() {
        return Err("Thư mục lưu không tồn tại.".into());
    }
    if state.convert_busy.swap(true, Ordering::SeqCst) {
        return Err("Đang chuyển định dạng một đợt khác.".into());
    }
    state.cancel_convert.store(false, Ordering::SeqCst);
    state.note_exported(&dir);
    tauri::async_runtime::spawn(async move {
        let st = app.state::<AppState>();
        let total = ids.len();
        let (mut ok, mut failed) = (0, 0);
        let mut cancelled = false;
        for (index, id) in ids.iter().enumerate() {
            if st.cancel_convert.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
            let emit = |app: &AppHandle, title: &str, status, path, error| {
                progress(app, ConvertProgress { index, total, book_id: id.clone(), title: title.into(), status, path, error })
            };
            // Đọc sách + xuất đều là I/O chặn: chạy trọn trong luồng chặn; trả (tên sách, kết quả).
            let job = {
                let app = app.clone();
                let (id, format, lang, dir) = (id.clone(), format.clone(), lang.clone(), dir.clone());
                tokio::task::spawn_blocking(move || -> (String, anyhow::Result<PathBuf>) {
                    let st = app.state::<AppState>();
                    let title = st.library.meta_of(&id).map(|m| m.title).unwrap_or_else(|_| id.clone());
                    let pid = id.clone();
                    progress(
                        &app,
                        ConvertProgress {
                            index,
                            total,
                            book_id: pid,
                            title: title.clone(),
                            status: "start",
                            path: None,
                            error: None,
                        },
                    );
                    let res = (|| {
                        let (book, tr, lang) = load_for_export(&st, &id, mode, lang)?;
                        let out = export::unique_path(&dir, &export::batch_file_name(&book, &format, mode, &lang));
                        export::export_with_cover(
                            &book,
                            Some(&tr),
                            mode,
                            &format,
                            &out,
                            cover_for(&st, &id, &format).as_deref(),
                        )?;
                        Ok(out)
                    })();
                    (title, res)
                })
                .await
            };
            match job {
                Ok((title, Ok(p))) => {
                    ok += 1;
                    emit(&app, &title, "done", Some(p.to_string_lossy().into_owned()), None);
                }
                Ok((title, Err(e))) => {
                    failed += 1;
                    emit(&app, &title, "error", None, Some(format!("{e:#}")));
                }
                Err(e) => {
                    failed += 1;
                    emit(&app, id, "error", None, Some(join_err(e)));
                }
            }
        }
        st.convert_busy.store(false, Ordering::SeqCst);
        let _ = app.emit("convert-done", ConvertDone { ok, failed, cancelled, dir: dir.to_string_lossy().into_owned() });
    });
    Ok(())
}

/// Ảnh bìa cho định dạng có nhúng bìa (AZW3); định dạng khác không cần đọc.
fn cover_for(state: &AppState, id: &str, format: &str) -> Option<Vec<u8>> {
    (format == "azw3").then(|| state.library.ensure_cover(id).ok().flatten()).flatten()
}

/// Dừng sau cuốn đang chuyển.
#[tauri::command]
pub fn convert_cancel(state: State<'_, AppState>) {
    state.cancel_convert.store(true, Ordering::SeqCst);
}

// ───────────────────────── Kindle ─────────────────────────

/// Thư mục tạm riêng cho một lần gửi; tự xóa khi ra khỏi phạm vi.
struct TempDir(PathBuf);
impl TempDir {
    fn new() -> std::io::Result<Self> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let p = std::env::temp_dir().join(format!("bookup-kindle-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p)?;
        Ok(Self(p))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Xuất sách ra file tạm với `format`; trả (thư mục tạm, file, tên hiển thị trên Kindle, tên sách).
fn export_temp(
    state: &AppState,
    id: &str,
    mode: ContentMode,
    lang: Option<String>,
    format: &str,
) -> anyhow::Result<(TempDir, PathBuf, String, String)> {
    let (book, tr, lang) = load_for_export(state, id, mode, lang)?;
    let tmp = TempDir::new()?;
    let ascii = export::batch_file_name(&book, format, mode, &lang);
    let file = tmp.0.join(&ascii);
    export::export_with_cover(&book, Some(&tr), mode, format, &file, cover_for(state, id, format).as_deref())?;
    let suffix = match mode {
        ContentMode::Original => String::new(),
        ContentMode::Translated => format!(" ({lang})"),
        ContentMode::Bilingual => " (song ngữ)".into(),
    };
    let display = kindle::device_file_name(&format!("{}{suffix}", book.title), format);
    Ok((tmp, file, display, format!("{}{suffix}", book.title)))
}

#[tauri::command]
pub async fn kindle_devices() -> Res<Vec<KindleDevice>> {
    tokio::task::spawn_blocking(kindle::detect).await.map_err(join_err)
}

/// Chuyển sang AZW3 rồi chép vào `documents/` của Kindle ở `root`. Trả đường dẫn trên Kindle.
#[tauri::command]
pub async fn kindle_send_usb(app: AppHandle, id: String, mode: String, lang: Option<String>, root: String) -> Res<String> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    tokio::task::spawn_blocking(move || -> anyhow::Result<String> {
        let st = app.state::<AppState>();
        let root = PathBuf::from(root);
        if !kindle::is_kindle(&root) {
            anyhow::bail!("Không thấy Kindle ở {}. Hãy cắm lại cáp, mở khóa Kindle rồi bấm Tìm lại.", root.display());
        }
        let (_tmp, file, name, _) = export_temp(&st, &id, mode, lang, "azw3")?;
        let dest = kindle::copy_to_device(&root, &file, &name)?;
        Ok(dest.to_string_lossy().into_owned())
    })
    .await
    .map_err(join_err)?
    .map_err(aerr)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindleMailConfig {
    #[serde(flatten)]
    settings: KindleSettings,
    password_saved: bool,
}

fn mail_config(state: &AppState) -> KindleMailConfig {
    KindleMailConfig { settings: state.settings().kindle, password_saved: secrets::smtp_password_saved() }
}

#[tauri::command]
pub fn kindle_mail_config(state: State<'_, AppState>) -> KindleMailConfig {
    mail_config(&state)
}

/// Lưu cấu hình email. `password` (nếu có) chỉ vào kho mật khẩu hệ điều hành.
#[tauri::command]
pub fn kindle_mail_save(state: State<'_, AppState>, config: KindleSettings, password: Option<String>) -> Res<KindleMailConfig> {
    let mut config = config;
    for f in [&mut config.kindle_email, &mut config.from_email, &mut config.smtp_host, &mut config.smtp_user] {
        *f = f.trim().to_string();
    }
    if !matches!(config.smtp_security.as_str(), "starttls" | "tls") {
        config.smtp_security = "starttls".into();
    }
    if let Some(p) = password.filter(|p| !p.trim().is_empty()) {
        secrets::save_smtp_password(&p)?;
    }
    let mut s = state.settings();
    s.kindle = config;
    state.library.save_settings(&s).map_err(aerr)?;
    *state.settings.lock().unwrap_or_else(|p| p.into_inner()) = s;
    Ok(mail_config(&state))
}

#[tauri::command]
pub fn kindle_mail_forget_password(state: State<'_, AppState>) -> Res<KindleMailConfig> {
    secrets::delete_smtp_password()?;
    Ok(mail_config(&state))
}

/// Chuyển sang EPUB rồi gửi email tới địa chỉ Kindle. Trả địa chỉ đã gửi tới.
#[tauri::command]
pub async fn kindle_send_email(app: AppHandle, id: String, mode: String, lang: Option<String>) -> Res<String> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    let cfg = app.state::<AppState>().settings().kindle;
    kindle::validate(&cfg).map_err(aerr)?;
    let Some(password) = secrets::smtp_password() else {
        return Err("Chưa lưu mật khẩu ứng dụng của email gửi đi.".into());
    };
    let app2 = app.clone();
    let (tmp, file, name, title) =
        tokio::task::spawn_blocking(move || export_temp(&app2.state::<AppState>(), &id, mode, lang, "epub"))
            .await
            .map_err(join_err)?
            .map_err(aerr)?;
    let res = kindle::send_email(&cfg, &password, &file, &name, &title).await;
    drop(tmp);
    res.map_err(aerr)?;
    Ok(cfg.kindle_email)
}
