//! Tự cập nhật (DISTRIBUTION §7) bằng `tauri-plugin-updater`.
//!
//! Hợp đồng với UI:
//! - event `update-available` `{ currentVersion, version, notes?, date? }`: tự kiểm tra lúc khởi động
//!   (tối đa 1 lần/ngày, bỏ qua bản đã chọn "Bỏ qua") thấy có bản mới;
//! - command `check_update() -> UpdateInfo | null` (nút "Kiểm tra cập nhật", luôn hỏi máy chủ);
//! - command `install_update()`: tải + cài + khởi động lại; phát event `update-progress`
//!   `{ phase: "downloading" | "installing" | "done", downloaded, total? }`;
//! - command `skip_update_version(version)`: "Bỏ qua bản này".

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

const CHECK_INTERVAL_SECS: u64 = 24 * 3600;

#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    phase: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct UpdaterState {
    last_check: u64,
    skipped_version: Option<String>,
}

fn state_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("updater.json"))
}

fn load_state(app: &AppHandle) -> UpdaterState {
    state_path(app)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_state(app: &AppHandle, st: &UpdaterState) {
    if let Some(p) = state_path(app) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(b) = serde_json::to_vec_pretty(st) {
            let _ = std::fs::write(p, b);
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|e| format!("{e:#}"))?;
    let found = updater.check().await.map_err(|e| format!("{e:#}"))?;
    let pending = app.state::<PendingUpdate>();
    Ok(match found {
        Some(u) => {
            let info = UpdateInfo {
                current_version: u.current_version.clone(),
                version: u.version.clone(),
                notes: u.body.clone(),
                date: u.date.map(|d| d.to_string()),
            };
            *pending.0.lock().unwrap() = Some(u);
            Some(info)
        }
        None => {
            *pending.0.lock().unwrap() = None;
            None
        }
    })
}

/// Kiểm tra nền lúc khởi động; im lặng khi lỗi mạng. Bản phát triển (debug) không tự kiểm tra.
pub fn spawn_startup_check(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut st = load_state(&app);
        if now_secs().saturating_sub(st.last_check) < CHECK_INTERVAL_SECS {
            return;
        }
        let result = check(&app).await;
        // Chỉ ghi nhận đã kiểm tra khi hỏi được máy chủ; mất mạng thì lần mở sau thử lại.
        if result.is_ok() {
            st.last_check = now_secs();
            save_state(&app, &st);
        }
        if let Ok(Some(info)) = result {
            if st.skipped_version.as_deref() != Some(info.version.as_str()) {
                let _ = app.emit("update-available", info);
            }
        }
    });
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    check(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let cached = app.state::<PendingUpdate>().0.lock().unwrap().take();
    let update = match cached {
        Some(u) => u,
        None => {
            check(&app).await?;
            let found = app.state::<PendingUpdate>().0.lock().unwrap().take();
            found.ok_or_else(|| "Không có bản cập nhật nào.".to_string())?
        }
    };
    // Tắt sidecar giọng đọc trước khi trình cài ghi đè file (Windows khóa file đang chạy).
    app.state::<crate::state::AppState>().vieneu.shutdown();
    let mut downloaded: u64 = 0;
    let handle = app.clone();
    let done_handle = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = handle.emit(
                    "update-progress",
                    Progress {
                        phase: "downloading",
                        downloaded,
                        total,
                    },
                );
            },
            move || {
                let _ = done_handle.emit(
                    "update-progress",
                    Progress {
                        phase: "installing",
                        downloaded: 0,
                        total: None,
                    },
                );
            },
        )
        .await
        .map_err(|e| format!("{e:#}"))?;
    let _ = app.emit(
        "update-progress",
        Progress {
            phase: "done",
            downloaded: 0,
            total: None,
        },
    );
    app.restart()
}

#[tauri::command]
pub fn skip_update_version(app: AppHandle, version: String) {
    let mut st = load_state(&app);
    st.skipped_version = Some(version);
    save_state(&app, &st);
}
