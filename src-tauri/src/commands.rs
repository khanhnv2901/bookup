//! Các command Tauri (DESIGN §7.3). Mọi lỗi trả về `format!("{e:#}")`.

use crate::state::AppState;
use base64::Engine as _;
use bookup_core::{
    components::{ComponentInfo, Progress},
    export::{self, FormatInfo},
    import::{self, SUPPORTED_EXTENSIONS},
    library::{self, Library},
    model::resolve_content,
    ocr::{self, OcrStatus},
    ocr_lang,
    secrets::{self, KeyId},
    translate::{self, Translator},
    tts::{self, SystemVoice, VieneuStatus, VoiceInfo},
    Book, BookMeta, ContentMode, Settings, Translation,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type Res<T> = Result<T, String>;

pub(crate) fn aerr(e: anyhow::Error) -> String {
    // Thiếu thành phần cần tải (vd giọng Kokoro): UI nhận diện tiền tố để gợi ý tải đúng lúc.
    if let Some(n) = e.downcast_ref::<ocr::NeedsOcrPack>() {
        return n.to_string(); // need-ocr-pack:<mã>:<id,id>:<thông báo>
    }
    match e.downcast_ref::<tts::NeedsComponent>() {
        Some(n) => format!("need-component:{}:{}", n.id, n.message),
        None => format!("{e:#}"),
    }
}
pub(crate) fn join_err(e: tokio::task::JoinError) -> String {
    format!("tác vụ nền bị lỗi: {e}")
}

// ---------- payload sự kiện (camelCase) ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TranslateProgress {
    book_id: String,
    chapter: usize,
    done: usize,
    total: usize,
    message: String,
    /// Các đoạn vừa dịch xong ở lô này: `[chỉ số đoạn, bản dịch]`; tiêu đề chương là chỉ số `-1`. UI tự vá vào bản dịch đang mở.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<(i64, String)>,
}

/// Gom delta của lô vừa dịch để gửi kèm sự kiện tiến độ ngay sau đó.
#[derive(Default)]
struct DeltaBuf(std::sync::Mutex<Vec<(i64, String)>>);
impl DeltaBuf {
    fn push(&self, d: Vec<(Option<usize>, String)>) {
        let mut v = self.0.lock().unwrap_or_else(|p| p.into_inner());
        v.extend(d.into_iter().map(|(i, t)| (i.map_or(-1, |i| i as i64), t)));
    }
    fn take(&self) -> Vec<(i64, String)> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

/// Ghi gộp bản dịch: tối đa vài giây một lần (cộng thêm lần cuối khi hết chương / hủy / lỗi).
const TRANSLATION_SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// Chạy việc nặng (đọc/ghi đĩa, parse JSON) ngoài luồng IPC.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Res<T> {
    tokio::task::spawn_blocking(f).await.map_err(join_err)
}

/// `Arc<Book>` từ bộ nhớ đệm, chuyển thẳng ra JSON mà không nhân bản.
pub struct ArcBook(std::sync::Arc<Book>);
impl Serialize for ArcBook {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (*self.0).serialize(s)
    }
}

/// Mọi thứ trình đọc cần để mở một cuốn, trong một lần gọi.
#[derive(Serialize)]
pub struct BookBundle {
    book: ArcBook,
    meta: BookMeta,
    target: String,
    translation: Translation,
    bookmarks: Vec<bookup_core::model::Bookmark>,
    annotations: Vec<bookup_core::model::Annotation>,
    /// Lịch sử sửa đoạn (để hiện "Khôi phục bản gốc" / "Hoàn tác").
    edits: Vec<bookup_core::edit::ParaEdit>,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TranslateDone {
    book_id: String,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AudiobookProgress {
    book_id: String,
    chapter: usize,
    total: usize,
    message: String,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AudiobookDone {
    book_id: String,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}
#[derive(Serialize)]
pub struct Voices {
    vieneu: Vec<VoiceInfo>,
    /// Danh mục giọng Kokoro (cố định, liệt kê được trước khi tải mô hình).
    kokoro: Vec<VoiceInfo>,
    system: Vec<SystemVoice>,
}
/// `VieneuStatus` của lõi + cờ đang cài (do app giữ).
#[derive(Serialize)]
pub struct VieneuStatusOut {
    #[serde(flatten)]
    status: VieneuStatus,
    installing: bool,
}
#[derive(Serialize, Clone)]
struct VieneuSetupProgress {
    line: String,
    stage: String,
}
#[derive(Serialize, Clone)]
struct VieneuSetupDone {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}
#[derive(Serialize)]
pub struct LicenseSection {
    title: String,
    text: String,
}
#[derive(Serialize)]
pub struct Licenses {
    /// Đã cài gói giọng đọc (nơi chứa `LICENSES/`).
    installed: bool,
    sections: Vec<LicenseSection>,
}

// ---------- cài đặt ----------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    // Khóa API không bao giờ rời backend: UI chỉ nhận trạng thái qua `api_key_status`.
    state.settings().redacted()
}

/// Trạng thái các khóa API (đã lưu chưa, 4 ký tự cuối, lưu ở đâu) — không chứa khóa đầy đủ.
#[derive(Serialize)]
pub struct ApiKeys {
    claude: secrets::KeyStatus,
    openai: secrets::KeyStatus,
    gemini: secrets::KeyStatus,
    /// Kho mật khẩu hệ điều hành không dùng được → khóa đang nằm trong settings.json (không mã hóa).
    file_fallback: bool,
}

fn api_keys(state: &AppState) -> ApiKeys {
    let mut s = state.settings();
    let mut st = |id| secrets::status(id, s.key_field(id));
    let (claude, openai, gemini) = (st(KeyId::Claude), st(KeyId::OpenAi), st(KeyId::Gemini));
    let file_fallback = [&claude, &openai, &gemini].iter().any(|k| k.storage == Some(secrets::Storage::File));
    ApiKeys { claude, openai, gemini, file_fallback }
}

#[tauri::command]
pub fn api_key_status(state: State<'_, AppState>) -> ApiKeys {
    api_keys(&state)
}

/// Lưu khóa mới vào kho mật khẩu (rơi về file nếu kho không dùng được).
#[tauri::command]
pub fn set_api_key(state: State<'_, AppState>, name: String, value: String) -> Res<ApiKeys> {
    let id = KeyId::parse(&name).ok_or_else(|| "Tên khóa không hợp lệ.".to_string())?;
    if value.trim().is_empty() {
        return Err("Khóa trống. Hãy dán khóa API vào ô nhập.".into());
    }
    {
        let mut s = state.settings.lock().unwrap_or_else(|p| p.into_inner());
        secrets::save(id, &value, &mut s);
        state.library.save_settings(&s).map_err(aerr)?;
    }
    Ok(api_keys(&state))
}

#[tauri::command]
pub fn clear_api_key(state: State<'_, AppState>, name: String) -> Res<ApiKeys> {
    let id = KeyId::parse(&name).ok_or_else(|| "Tên khóa không hợp lệ.".to_string())?;
    {
        let mut s = state.settings.lock().unwrap_or_else(|p| p.into_inner());
        secrets::delete(id, &mut s);
        state.library.save_settings(&s).map_err(aerr)?;
    }
    Ok(api_keys(&state))
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, mut settings: Settings) -> Res<()> {
    // UI không có khóa: giữ nguyên khóa dự phòng (nếu có) của bản đang chạy, không để UI ghi đè.
    {
        let mut cur = state.settings();
        for id in KeyId::ALL {
            *settings.key_field(id) = std::mem::take(cur.key_field(id));
        }
        // Cấu hình Send to Kindle có lệnh lưu riêng (kindle_mail_save); bản UI gửi kèm có thể đã cũ.
        settings.kindle = cur.kindle;
    }
    state.library.save_settings(&settings).map_err(aerr)?;
    state.vieneu.update_settings(&settings);
    *state.settings.lock().unwrap_or_else(|p| p.into_inner()) = settings;
    Ok(())
}

#[tauri::command]
pub async fn ocr_status(state: State<'_, AppState>) -> Res<OcrStatus> {
    let s = state.settings().ocr;
    tokio::task::spawn_blocking(move || ocr::status(&s)).await.map_err(join_err)
}

/// Giọng VieNeu lấy từ cache (không khởi động sidecar) hoặc trực tiếp nếu sidecar đang chạy.
#[tauri::command]
pub async fn tts_voices(state: State<'_, AppState>) -> Res<Voices> {
    let system = tokio::task::spawn_blocking(tts::system_voices).await.map_err(join_err)?;
    let vieneu = if state.vieneu.status().await.running {
        state.vieneu.voices().await.unwrap_or_else(|_| state.vieneu.cached_voices())
    } else {
        state.vieneu.cached_voices()
    };
    Ok(Voices { vieneu, kokoro: tts::kokoro_catalog(), system })
}

/// "Giới thiệu › Giấy phép bên thứ ba": nội dung `LICENSES/` trong gói giọng đọc (docs/TTS-Kokoro.md §7)
/// và ghi chú giấy phép của mô hình Kokoro.
#[tauri::command]
pub async fn third_party_licenses(state: State<'_, AppState>) -> Res<Licenses> {
    let root = state.library.root().to_path_buf();
    tokio::task::spawn_blocking(move || {
        const MAX_TOTAL: usize = 3 * 1024 * 1024;
        let read = |p: &std::path::Path| std::fs::read_to_string(p).ok().filter(|t| !t.trim().is_empty());
        let pack = root.join("components").join(tts::vieneu::PACK_ID);
        let lic = pack.join("LICENSES");
        let mut sections = Vec::new();
        let mut total = 0usize;
        let mut add = |title: String, text: String| {
            if total + text.len() <= MAX_TOTAL {
                total += text.len();
                sections.push(LicenseSection { title, text });
            }
        };
        // LAME (LGPL, liên kết tĩnh để xuất MP3): luôn có, không phụ thuộc gói tải thêm.
        add("LAME — mã hóa MP3 (LGPL)".into(), include_str!("../../licenses/LAME-NOTICE.txt").into());
        add("LAME — giấy phép (LGPL)".into(), include_str!("../../licenses/LAME-COPYING.txt").into());
        if let Some(t) = read(&lic.join("README.txt")) {
            add("Tổng quan".into(), t);
        }
        if let Some(t) = read(&lic.join("pip-licenses.md")) {
            add("Báo cáo giấy phép các gói Python".into(), t);
        }
        let mut files: Vec<_> =
            std::fs::read_dir(lic.join("files")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        // espeak-ng (GPL-3.0) lên đầu vì cần nêu rõ nhất.
        files.sort_by_key(|p| (!p.to_string_lossy().contains("espeak-ng"), p.file_name().map(|n| n.to_os_string())));
        for p in files {
            if let Some(t) = read(&p) {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                add(name.trim_end_matches(".txt").trim_end_matches(".LICENSE").to_string(), t);
            }
        }
        let kdir = tts::vieneu::kokoro_dir(&root);
        if let Ok(d) = std::fs::read_dir(&kdir) {
            for p in d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt" || e == "md")) {
                if let Some(t) = read(&p) {
                    add(
                        format!("Kokoro-82M ({})", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                        t,
                    );
                }
            }
        }
        // Tesseract (Apache-2.0) và dữ liệu ngôn ngữ tessdata_fast: file trong `ocr-tesseract/LICENSES/`.
        let tess = root.join("components").join(ocr::TESSERACT_COMPONENT_ID);
        if let Ok(d) = std::fs::read_dir(tess.join("LICENSES")) {
            let mut v: Vec<_> = d.flatten().map(|e| e.path()).collect();
            v.sort();
            for p in v {
                if let Some(t) = read(&p) {
                    add(
                        format!("Tesseract ({})", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                        t,
                    );
                }
            }
        }
        for lang in ocr::installed_tessdata(&root.join("components")) {
            if let Some(t) = read(&root.join("components").join(ocr::tessdata_component_id(&lang)).join("README.txt")) {
                add(format!("Dữ liệu ngôn ngữ Tesseract ({lang})"), t);
            }
        }
        Licenses { installed: pack.exists() || tess.exists(), sections }
    })
    .await
    .map_err(join_err)
}

// ---------- VieNeu (docs/TTS-VieNeu.md §4) ----------

async fn vieneu_status_out(state: &AppState) -> VieneuStatusOut {
    VieneuStatusOut { status: state.vieneu.status().await, installing: state.vieneu_installing.load(Ordering::Relaxed) }
}

#[tauri::command]
pub async fn vieneu_status(state: State<'_, AppState>) -> Res<VieneuStatusOut> {
    Ok(vieneu_status_out(&state).await)
}

/// Cài môi trường VieNeu chạy nền; tiến độ qua `vieneu-setup-progress`, kết quả qua `vieneu-setup-done`.
#[tauri::command]
pub fn vieneu_setup(app: AppHandle, state: State<'_, AppState>) -> Res<()> {
    if state.vieneu_installing.swap(true, Ordering::SeqCst) {
        return Err("VieNeu đang được cài, vui lòng chờ.".into());
    }
    // Venv sắp bị thay → dừng sidecar đang chạy (nếu có).
    state.vieneu.shutdown();
    let root = state.library.root().to_path_buf();
    tauri::async_runtime::spawn(async move {
        let handle = app.clone();
        let result = tokio::task::spawn_blocking(move || {
            let stage = std::sync::Mutex::new("start".to_string());
            tts::vieneu::setup(&root, |line| {
                let mut st = stage.lock().unwrap_or_else(|p| p.into_inner());
                if line.starts_with("Tạo môi trường") {
                    *st = "venv".into();
                } else if line.starts_with("Cài vieneu") {
                    *st = "install".into();
                } else if line.starts_with("Kiểm tra") {
                    *st = "verify".into();
                }
                let _ = handle.emit("vieneu-setup-progress", VieneuSetupProgress { line: line.to_string(), stage: st.clone() });
            })
        })
        .await;
        let done = match result {
            Ok(Ok(())) => VieneuSetupDone { ok: true, error: None },
            Ok(Err(e)) => VieneuSetupDone { ok: false, error: Some(format!("{e:#}")) },
            Err(e) => VieneuSetupDone { ok: false, error: Some(join_err(e)) },
        };
        app.state::<AppState>().vieneu_installing.store(false, Ordering::SeqCst);
        let _ = app.emit("vieneu-setup-done", done);
    });
    Ok(())
}

/// Khởi động sidecar (nếu chưa chạy) và chờ tới khi sẵn sàng.
#[tauri::command]
pub async fn vieneu_start(state: State<'_, AppState>) -> Res<VieneuStatusOut> {
    state.vieneu.ensure_running().await.map_err(aerr)?;
    Ok(vieneu_status_out(&state).await)
}

/// Thêm giọng nhân bản. `path` rỗng → mở hộp thoại chọn file audio mẫu (3–8 giây).
#[tauri::command]
pub async fn vieneu_add_voice(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    path: Option<String>,
) -> Res<Vec<VoiceInfo>> {
    let path = match path.filter(|p| !p.is_empty()) {
        Some(p) => Some(PathBuf::from(p)),
        None => tokio::task::spawn_blocking(move || {
            app.dialog()
                .file()
                .add_filter("Audio mẫu", &["wav", "mp3", "flac", "ogg", "m4a"])
                .blocking_pick_file()
                .and_then(|f| f.into_path().ok())
        })
        .await
        .map_err(join_err)?,
    };
    if let Some(p) = path {
        state.vieneu.add_voice(&name, &p).await.map_err(aerr)?;
    }
    state.vieneu.voices().await.map_err(aerr)
}

// ---------- thành phần tải thêm (DISTRIBUTION §4, DESIGN §7.3) ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentsOut {
    components: Vec<ComponentInfo>,
    /// Id thành phần đang tải/cài, nếu có.
    installing: Option<String>,
    platform: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ComponentDone {
    id: String,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// Đã hủy (không phải lỗi).
    cancelled: bool,
}

fn busy(state: &AppState) -> Option<String> {
    state.component_busy.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[tauri::command]
pub async fn components_list(state: State<'_, AppState>) -> Res<ComponentsOut> {
    let components = state.components.list().await.map_err(|e| format!("{e:#}"))?;
    Ok(ComponentsOut { components, installing: busy(&state), platform: bookup_core::components::platform_key() })
}

/// Tải + cài một thành phần chạy nền. Tiến độ qua `component-progress`, kết quả qua `component-done`.
#[tauri::command]
pub fn component_install(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<()> {
    {
        let mut b = state.component_busy.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(cur) = b.as_ref() {
            return Err(format!("Đang tải \"{cur}\", vui lòng chờ xong hoặc hủy trước."));
        }
        *b = Some(id.clone());
    }
    state.cancel_component.store(false, Ordering::SeqCst);
    tauri::async_runtime::spawn(async move {
        let result = run_component_install(&app, &id).await;
        let state = app.state::<AppState>();
        let cancelled = state.cancel_component.load(Ordering::Relaxed);
        *state.component_busy.lock().unwrap_or_else(|p| p.into_inner()) = None;
        let done = match result {
            Ok(()) => ComponentDone { id, ok: true, error: None, cancelled: false },
            Err(e) => ComponentDone { id, ok: false, error: Some(format!("{e:#}")), cancelled },
        };
        let _ = app.emit("component-done", done);
    });
    Ok(())
}

async fn run_component_install(app: &AppHandle, id: &str) -> anyhow::Result<()> {
    let state = app.state::<AppState>();
    let emit = |p: &Progress| {
        let _ = app.emit("component-progress", p.clone());
    };
    let is_voice = id == tts::vieneu::PACK_ID;
    let is_kokoro = id == tts::vieneu::KOKORO_ID;
    // Đã cài đúng phiên bản (vd lần trước chỉ lỗi ở bước tải mô hình) → bỏ qua tải gói.
    let manifest = state.components.fetch_manifest().await?;
    let current = manifest.components.iter().find(|c| c.id == id).map(|c| c.version.clone());
    let up_to_date = current.is_some() && state.components.installed_version(id) == current;
    if !up_to_date {
        if is_voice || is_kokoro {
            state.vieneu.shutdown(); // gói/mô hình cũ sắp bị thay (sidecar đang giữ file)
        }
        state.components.install(id, &state.cancel_component, &emit).await?;
    }
    if is_voice {
        // Tải mô hình giọng đọc (Hugging Face) ngay để lần bấm 🎧 đầu tiên nghe được liền.
        let pr = |p: f64| {
            emit(&Progress {
                id: id.to_string(),
                phase: "model".into(),
                downloaded: 0,
                total: 0,
                percent: (p * 100.0).min(100.0),
                speed_bps: 0.0,
                eta_secs: None,
            })
        };
        pr(0.0);
        tokio::select! {
            r = state.vieneu.warm_up(&pr) => {
                r.map_err(|e| anyhow::anyhow!("Đã cài gói giọng đọc nhưng chưa tải được mô hình: {e:#}"))?;
            }
            _ = wait_cancel(&state.cancel_component) => {
                state.vieneu.shutdown();
                anyhow::bail!("Đã hủy tải.");
            }
        }
    }
    Ok(())
}

async fn wait_cancel(flag: &std::sync::atomic::AtomicBool) {
    while !flag.load(Ordering::Relaxed) {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

#[tauri::command]
pub fn component_cancel(state: State<'_, AppState>) {
    state.cancel_component.store(true, Ordering::SeqCst);
}

/// Gỡ thành phần. Trả về số byte giải phóng.
#[tauri::command]
pub async fn component_remove(state: State<'_, AppState>, id: String) -> Res<u64> {
    if let Some(cur) = busy(&state) {
        return Err(format!("Đang tải \"{cur}\", hãy chờ xong hoặc hủy trước khi gỡ."));
    }
    let is_voice = id == tts::vieneu::PACK_ID;
    if is_voice || id == tts::vieneu::KOKORO_ID {
        state.vieneu.shutdown();
    }
    let root = state.library.root().to_path_buf();
    let freed = state.components.remove(&id).map_err(aerr)?;
    // Mô hình đã tải (Hugging Face) của giọng đọc cũng được xóa để giải phóng dung lượng.
    let extra = if is_voice {
        let hf = tts::vieneu::hf_home(&root);
        let n = bookup_core::components::dir_size(&hf);
        let _ = std::fs::remove_dir_all(&hf);
        n
    } else {
        0
    };
    Ok(freed + extra)
}

/// Lần chạy đầu tiên (chưa có settings.json) → hiện wizard.
#[tauri::command]
pub fn first_run(state: State<'_, AppState>) -> bool {
    !state.library.root().join("settings.json").exists()
}

// ---------- vị trí thư viện (docs/DISTRIBUTION.md §5 bước 2) ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    root: String,
    default_root: String,
    is_default: bool,
    files: usize,
    bytes: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LibraryMoveDone {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    root: String,
    leftover: usize,
}

#[tauri::command]
pub async fn library_info(state: State<'_, AppState>) -> Res<LibraryInfo> {
    let root = state.library.root().to_path_buf();
    let default_root = Library::default_root();
    let r2 = root.clone();
    let (files, bytes) = tokio::task::spawn_blocking(move || library::dir_usage(&r2)).await.map_err(join_err)?;
    Ok(LibraryInfo {
        is_default: library::same_path(&root, &default_root),
        root: root.to_string_lossy().into_owned(),
        default_root: default_root.to_string_lossy().into_owned(),
        files,
        bytes,
    })
}

/// Di chuyển thư viện sang `path` (chạy nền): `library-move-progress` rồi `library-move-done`.
/// Xong thì UI mời khởi động lại app (`restart_app`) để dùng thư mục mới.
#[tauri::command]
pub fn library_move(app: AppHandle, state: State<'_, AppState>, path: String) -> Res<()> {
    if state.library_moving.load(Ordering::SeqCst) {
        return Err("Đang di chuyển thư viện, vui lòng chờ.".into());
    }
    if state.vieneu_installing.load(Ordering::Relaxed) || busy(&state).is_some() {
        return Err("Đang tải/cài thành phần. Hãy chờ xong hoặc hủy rồi thử lại.".into());
    }
    let from = state.library.root().to_path_buf();
    let to = PathBuf::from(path.trim());
    library::check_target(&from, &to).map_err(aerr)?;
    if state.library_moving.swap(true, Ordering::SeqCst) {
        return Err("Đang di chuyển thư viện, vui lòng chờ.".into());
    }
    state.cancel_library_move.store(false, Ordering::SeqCst);
    // Giải phóng file đang mở (sidecar VieNeu giữ venv/log trong thư viện).
    state.vieneu.shutdown();
    tauri::async_runtime::spawn(async move {
        let handle = app.clone();
        let (f, t) = (from.clone(), to.clone());
        let result = tokio::task::spawn_blocking(move || {
            let st = handle.state::<AppState>();
            library::move_library(
                &f,
                &t,
                &Library::default_root(),
                &|p| {
                    let _ = handle.emit("library-move-progress", p);
                },
                &st.cancel_library_move,
            )
        })
        .await;
        let done = match result {
            Ok(Ok(rep)) => {
                LibraryMoveDone { ok: true, error: None, root: to.to_string_lossy().into_owned(), leftover: rep.leftover }
            }
            Ok(Err(e)) => {
                LibraryMoveDone { ok: false, error: Some(aerr(e)), root: from.to_string_lossy().into_owned(), leftover: 0 }
            }
            Err(e) => {
                LibraryMoveDone { ok: false, error: Some(join_err(e)), root: from.to_string_lossy().into_owned(), leftover: 0 }
            }
        };
        app.state::<AppState>().library_moving.store(false, Ordering::SeqCst);
        let _ = app.emit("library-move-done", done);
    });
    Ok(())
}

#[tauri::command]
pub fn library_move_cancel(state: State<'_, AppState>) {
    state.cancel_library_move.store(true, Ordering::SeqCst);
}

/// Khởi động lại app (sau khi đổi thư mục thư viện).
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart()
}

// ---------- thư viện ----------

#[tauri::command]
pub async fn list_books(state: State<'_, AppState>) -> Res<Vec<BookMeta>> {
    let lib = state.library.clone();
    blocking(move || lib.list()).await?.map_err(aerr)
}

/// Thông tin một cuốn (từ chỉ mục `meta.json`) — hộp Xuất dùng thay vì liệt kê cả thư viện.
#[tauri::command]
pub async fn get_book_meta(state: State<'_, AppState>, id: String) -> Res<BookMeta> {
    let lib = state.library.clone();
    blocking(move || lib.meta_of(&id)).await?.map_err(aerr)
}

/// Mở sách trong một lần gọi: nội dung, thông tin + tiến độ, ngôn ngữ đích, bản dịch, đánh dấu và ghi chú.
#[tauri::command]
pub async fn open_book_bundle(state: State<'_, AppState>, id: String) -> Res<BookBundle> {
    let (lib, cache) = (state.library.clone(), state.books.clone());
    blocking(move || -> anyhow::Result<BookBundle> {
        let book = cache.get(&lib, &id)?;
        let meta = lib.meta_of(&id)?;
        let target = meta.target_lang.clone();
        let translation = lib.load_translation(&book, &target);
        Ok(BookBundle {
            bookmarks: lib.load_bookmarks(&id),
            annotations: lib.load_annotations(&id),
            edits: lib.load_edits(&id),
            book: ArcBook(book),
            meta,
            target,
            translation,
        })
    })
    .await?
    .map_err(aerr)
}

#[tauri::command]
pub async fn pick_book_file(app: AppHandle) -> Res<Option<String>> {
    tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Sách và tài liệu", SUPPORTED_EXTENSIONS)
            .blocking_pick_file()
            .and_then(|f| f.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(join_err)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Res<Option<String>> {
    tokio::task::spawn_blocking(move || {
        app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(join_err)
}

#[tauri::command]
pub async fn import_book(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    skip_pack_prompt: Option<bool>,
) -> Res<BookMeta> {
    let mut ocr_settings = state.settings().ocr;
    // Đoán ngôn ngữ từ tên file để chọn gói OCR; thiếu gói thì báo `need-ocr-pack:` để UI gợi ý tải.
    ocr_settings.lang_hint =
        PathBuf::from(&path).file_name().and_then(|n| n.to_str()).and_then(ocr_lang::guess_from_name).map(str::to_string);
    ocr_settings.skip_pack_prompt = skip_pack_prompt.unwrap_or(false);
    let handle = app.clone();
    state.cancel_import.store(false, Ordering::SeqCst);
    let cancel = state.cancel_import.clone();
    let book = tokio::task::spawn_blocking(move || {
        import::import_file_cancellable(
            &PathBuf::from(path),
            &ocr_settings,
            &|p| {
                let _ = handle.emit("import-progress", p);
            },
            &cancel,
        )
    })
    .await
    .map_err(join_err)?
    .map_err(aerr)?;
    // Bấm Hủy đúng lúc nhập vừa xong: vẫn không tạo sách.
    if state.cancel_import.load(Ordering::SeqCst) {
        return Err(import::CANCELLED.to_string());
    }
    state.library.save_book(&book).map_err(aerr)?;
    state.library.make_cover(&book);
    Ok(state.library.meta(&book))
}

/// Hủy lần nhập đang chạy. Lỗi trả về của `import_book` khi đó là `Đã hủy nhập sách.`
#[tauri::command]
pub fn import_cancel(state: State<'_, AppState>) {
    state.cancel_import.store(true, Ordering::SeqCst);
}

/// Ghi nhận mở/rời sách (`mode`: "read" | "listen") cho dải "Tiếp tục đọc".
#[tauri::command]
pub fn touch_book(state: State<'_, AppState>, id: String, mode: Option<String>) -> Res<()> {
    state.library.touch_book(&id, mode.as_deref()).map_err(aerr)
}

fn data_url(jpeg: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg))
}

/// Ảnh bìa đã lưu (data URL JPEG), `None` nếu chưa có.
/// (Còn giữ cho tương thích) UI nay nạp bìa qua giao thức `bookup://localhost/cover/<id>`, xem `serve_cover`.
#[tauri::command]
pub async fn get_cover(state: State<'_, AppState>, id: String) -> Res<Option<String>> {
    let lib = state.library.clone();
    blocking(move || lib.load_cover(&id).map(|j| data_url(&j))).await
}

/// Nội dung ảnh bìa cho giao thức `bookup://` (đường dẫn `/cover/<id>`); `None` nếu chưa có / không hợp lệ.
pub fn serve_cover(lib: &Library, path: &str) -> Option<Vec<u8>> {
    let id = path.trim_start_matches('/').strip_prefix("cover/")?;
    lib.load_cover(id.split(['?', '#']).next().unwrap_or(id))
}

/// Sách cũ chưa có bìa: tạo từ file gốc (EPUB/PDF/ảnh). Trả `true` nếu có bìa (UI nạp qua `bookup://`).
/// Chạy nền, UI gọi lần lượt để không treo máy.
#[tauri::command]
pub async fn ensure_cover(state: State<'_, AppState>, id: String) -> Res<bool> {
    let lib = state.library.clone();
    blocking(move || lib.ensure_cover(&id).map(|o| o.is_some())).await?.map_err(aerr)
}

#[tauri::command]
pub async fn get_book(state: State<'_, AppState>, id: String) -> Res<ArcBook> {
    let (lib, cache) = (state.library.clone(), state.books.clone());
    blocking(move || cache.get(&lib, &id).map(ArcBook)).await?.map_err(aerr)
}

#[tauri::command]
pub async fn delete_book(state: State<'_, AppState>, id: String) -> Res<()> {
    let (lib, cache) = (state.library.clone(), state.books.clone());
    blocking(move || {
        cache.invalidate(&id);
        lib.delete_book(&id)
    })
    .await?
    .map_err(aerr)
}

#[tauri::command]
pub async fn save_progress(state: State<'_, AppState>, id: String, chapter: usize, paragraph: usize) -> Res<()> {
    let lib = state.library.clone();
    blocking(move || lib.save_progress(&id, chapter, paragraph)).await?.map_err(aerr)
}

// ---------- đánh dấu trang ----------

#[tauri::command]
pub fn list_bookmarks(state: State<'_, AppState>, id: String) -> Vec<bookup_core::model::Bookmark> {
    state.library.load_bookmarks(&id)
}

/// Bật/tắt đánh dấu ở đoạn; trả danh sách đánh dấu mới của sách.
#[tauri::command]
pub fn toggle_bookmark(
    state: State<'_, AppState>,
    id: String,
    chapter: usize,
    paragraph: usize,
    snippet: String,
) -> Res<Vec<bookup_core::model::Bookmark>> {
    state.library.toggle_bookmark(&id, chapter, paragraph, &snippet).map_err(aerr)
}

#[tauri::command]
pub fn list_annotations(state: State<'_, AppState>, id: String) -> Vec<bookup_core::model::Annotation> {
    state.library.load_annotations(&id)
}

/// Thêm (id rỗng) hoặc sửa một tô sáng / ghi chú; trả bản đã lưu.
#[tauri::command]
pub fn save_annotation(
    state: State<'_, AppState>,
    id: String,
    annotation: bookup_core::model::Annotation,
) -> Res<bookup_core::model::Annotation> {
    state.library.upsert_annotation(&id, annotation).map_err(aerr)
}

/// Xóa một tô sáng / ghi chú; trả danh sách còn lại.
#[tauri::command]
pub fn delete_annotation(state: State<'_, AppState>, id: String, ann_id: String) -> Res<Vec<bookup_core::model::Annotation>> {
    state.library.delete_annotation(&id, &ann_id).map_err(aerr)
}

/// Xuất đánh dấu trang + tô sáng + ghi chú ra file Markdown (hộp thoại lưu). Trả đường dẫn, hoặc None nếu người dùng bỏ qua.
#[tauri::command]
pub async fn export_notes(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<Option<String>> {
    let book = state.library.load_book(&id).map_err(aerr)?;
    if state.library.load_bookmarks(&id).is_empty() && state.library.load_annotations(&id).is_empty() {
        return Err("Sách này chưa có đánh dấu hay ghi chú nào.".into());
    }
    let md = state.library.notes_markdown(&book);
    let name = format!("{} - ghi chu.md", safe_name(&book.title));
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(name)
            .add_filter("Markdown", &["md"])
            .blocking_save_file()
            .and_then(|f| f.into_path().ok())
    })
    .await
    .map_err(join_err)?;
    let Some(path) = picked else { return Ok(None) };
    std::fs::write(&path, md).map_err(|e| format!("Không ghi được file: {e}"))?;
    state.note_exported(&path);
    Ok(Some(path.to_string_lossy().into_owned()))
}

// ---------- dịch ----------

/// Ngôn ngữ đích cần dùng: tham số do UI truyền (nếu có) > lựa chọn riêng của sách > quy tắc mặc định.
pub(crate) fn resolve_lang(state: &AppState, book: &Book, lang: Option<String>) -> String {
    match lang.map(|l| bookup_core::text::lang_base(&l)).filter(|l| !l.is_empty()) {
        Some(l) => l,
        None => state.library.target_for(book, &state.settings()),
    }
}

/// Bộ dịch cho chiều (ngôn ngữ sách → `target`). Từ chối dịch sang chính ngôn ngữ của sách.
pub(crate) fn translator_for(
    http: &bookup_core::translate::HttpClient,
    settings: &Settings,
    book: &Book,
    target: &str,
) -> Result<Translator, String> {
    let book_lang = book.detect_language();
    if book_lang.as_deref() == Some(target) {
        return Err(format!("Sách này đã là tiếng {}; hãy chọn ngôn ngữ đích khác.", translate::language_name(target)));
    }
    Ok(Translator::from_settings_with(settings, http.clone()).map_err(aerr)?.with_langs(book_lang.as_deref(), target))
}

#[tauri::command]
pub async fn get_translation(state: State<'_, AppState>, id: String, lang: Option<String>) -> Res<Translation> {
    let (lib, cache, settings) = (state.library.clone(), state.books.clone(), state.settings());
    blocking(move || -> anyhow::Result<Translation> {
        let book = cache.get(&lib, &id)?;
        let lang = match lang.map(|l| bookup_core::text::lang_base(&l)).filter(|l| !l.is_empty()) {
            Some(l) => l,
            None => lib.target_for(&book, &settings),
        };
        Ok(lib.load_translation(&book, &lang))
    })
    .await?
    .map_err(aerr)
}

/// Ngôn ngữ đích hiện hành của sách (riêng hoặc theo quy tắc) và các ngôn ngữ đã có bản dịch.
#[tauri::command]
pub fn get_book_target(state: State<'_, AppState>, id: String) -> Res<String> {
    // Đọc từ chỉ mục, không đọc cả sách (lệnh đồng bộ chạy trên luồng chính).
    state.library.languages_of(&id, &state.settings()).map(|(_, t)| t).ok_or_else(|| format!("không tìm thấy sách {id}"))
}

/// Đặt ngôn ngữ đích riêng cho một cuốn (`None`/rỗng = quay về quy tắc mặc định). Trả về ngôn ngữ đích hiện hành.
#[tauri::command]
pub fn set_book_target(state: State<'_, AppState>, id: String, lang: Option<String>) -> Res<String> {
    let (book_lang, _) = state.library.languages_of(&id, &state.settings()).ok_or_else(|| format!("không tìm thấy sách {id}"))?;
    let lang = lang.filter(|l| !l.trim().is_empty());
    if let (Some(l), Some(b)) = (lang.as_deref(), book_lang) {
        if bookup_core::text::lang_base(l) == b {
            return Err(format!("Sách này đã là tiếng {}; hãy chọn ngôn ngữ đích khác.", translate::language_name(&b)));
        }
    }
    state.library.set_book_target(&id, lang.as_deref()).map_err(aerr)?;
    state.library.languages_of(&id, &state.settings()).map(|(_, t)| t).ok_or_else(|| format!("không tìm thấy sách {id}"))
}

#[tauri::command]
pub async fn translate_chapter(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    chapter: usize,
    lang: Option<String>,
) -> Res<Translation> {
    let settings = state.settings();
    let (lib, cache) = (state.library.clone(), state.books.clone());
    let book = {
        let id = id.clone();
        blocking(move || cache.get(&lib, &id)).await?.map_err(aerr)?
    };
    let lang = resolve_lang(&state, &book, lang);
    let translator = translator_for(&state.http, &settings, &book, &lang)?;
    let mut tr = {
        let (lib, book, lang) = (state.library.clone(), book.clone(), lang.clone());
        blocking(move || lib.load_translation(&book, &lang)).await?
    };
    state.cancel_translate.store(false, Ordering::Relaxed);
    bookup_core::cli_ai::reset_cancel();
    let book_id = id.clone();
    let handle = app.clone();
    let buf = DeltaBuf::default();
    translate::translate_chapter_stream(
        &state.library,
        &book,
        &mut tr,
        chapter,
        &translator,
        &state.cancel_translate,
        &|done, total| {
            let _ = handle.emit(
                "translate-progress",
                TranslateProgress {
                    book_id: book_id.clone(),
                    chapter,
                    done,
                    total,
                    message: format!("Đang dịch chương {}", chapter + 1),
                    items: buf.take(),
                },
            );
        },
        &|d| buf.push(d),
        TRANSLATION_SAVE_EVERY,
    )
    .await
    .map_err(aerr)?;
    Ok(tr)
}

#[tauri::command]
pub async fn translate_book(app: AppHandle, state: State<'_, AppState>, id: String, lang: Option<String>) -> Res<()> {
    let settings = state.settings();
    let (lib, cache) = (state.library.clone(), state.books.clone());
    let book = {
        let id = id.clone();
        blocking(move || cache.get(&lib, &id)).await?.map_err(aerr)?
    };
    let lang = resolve_lang(&state, &book, lang);
    let translator = translator_for(&state.http, &settings, &book, &lang)?;
    state.cancel_translate.store(false, Ordering::Relaxed);
    bookup_core::cli_ai::reset_cancel();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let result = run_translate_book(&app, &state, &book, &lang, &translator).await;
        let done = match result {
            Ok(()) => TranslateDone { book_id: book.id.clone(), ok: true, error: None },
            Err(e) => TranslateDone { book_id: book.id.clone(), ok: false, error: Some(format!("{e:#}")) },
        };
        let _ = app.emit("translate-done", done);
    });
    Ok(())
}

async fn run_translate_book(
    app: &AppHandle,
    state: &AppState,
    book: &std::sync::Arc<Book>,
    lang: &str,
    translator: &Translator,
) -> anyhow::Result<()> {
    let mut tr = {
        let (lib, book, lang) = (state.library.clone(), book.clone(), lang.to_string());
        blocking(move || lib.load_translation(&book, &lang)).await.map_err(|e| anyhow::anyhow!(e))?
    };
    tr.fit_to(book);
    // Tổng số đoạn cần dịch cho cả phiên (tính theo đoạn, gồm tiêu đề chương).
    let pending = |tr: &Translation, c: usize| -> usize {
        let ch = &book.chapters[c];
        let title = usize::from(tr.chapter_titles[c].is_none() && !ch.title.trim().is_empty());
        title + (0..ch.paragraphs.len()).filter(|&i| tr.needs_translation(c, i)).count()
    };
    let total: usize = (0..book.chapters.len()).map(|c| pending(&tr, c)).sum();
    let mut finished = 0usize;
    for c in 0..book.chapters.len() {
        let chapter_total = pending(&tr, c);
        if chapter_total == 0 {
            continue;
        }
        let base = finished;
        let handle = app.clone();
        let book_id = book.id.clone();
        let title = book.chapters[c].title.clone();
        let buf = DeltaBuf::default();
        translate::translate_chapter_stream(
            &state.library,
            book,
            &mut tr,
            c,
            translator,
            &state.cancel_translate,
            &|d, _| {
                let _ = handle.emit(
                    "translate-progress",
                    TranslateProgress {
                        book_id: book_id.clone(),
                        chapter: c,
                        done: base + d,
                        total,
                        message: format!("Chương {}: {}", c + 1, title),
                        items: buf.take(),
                    },
                );
            },
            &|d| buf.push(d),
            TRANSLATION_SAVE_EVERY,
        )
        .await?;
        finished += chapter_total;
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_translation(state: State<'_, AppState>) {
    state.cancel_translate.store(true, Ordering::Relaxed);
    bookup_core::cli_ai::cancel();
}

#[tauri::command]
pub async fn translate_text(
    state: State<'_, AppState>,
    text: String,
    source: Option<String>,
    lang: Option<String>,
) -> Res<String> {
    let target = lang.map(|l| bookup_core::text::lang_base(&l)).filter(|l| !l.is_empty()).unwrap_or_else(|| "vi".into());
    let translator = Translator::from_settings_with(&state.settings(), state.http.clone())
        .map_err(aerr)?
        .with_langs(source.as_deref(), &target);
    let out = translator.translate_batch(&[text]).await.map_err(aerr)?;
    out.into_iter().next().ok_or_else(|| "không nhận được bản dịch".to_string())
}

// ---------- sách nói ----------

#[tauri::command]
pub async fn tts_speak(
    state: State<'_, AppState>,
    text: String,
    voice: Option<String>,
    lang: Option<String>,
) -> Res<tauri::ipc::Response> {
    let settings = state.settings();
    let audio =
        tts::synthesize(&settings, &state.vieneu, &text, voice.as_deref().unwrap_or(""), lang.as_deref()).await.map_err(aerr)?;
    // Byte thô qua IPC nhị phân (không base64 trong JSON). Định dạng (WAV/MP3) do phía UI nhận ra từ phần đầu file.
    Ok(tauri::ipc::Response::new(audio.bytes))
}

// ---------- xuất ----------

#[tauri::command]
pub fn export_formats() -> Vec<FormatInfo> {
    export::formats()
}

#[tauri::command]
pub async fn export_book(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    format: String,
    mode: String,
    lang: Option<String>,
) -> Res<Option<String>> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    let book = state.library.load_book(&id).map_err(aerr)?;
    let lang = resolve_lang(&state, &book, lang);
    let tr = state.library.load_translation(&book, &lang);
    if mode != ContentMode::Original && tr.translated_count() == 0 {
        return Err("Sách chưa được dịch. Hãy dịch trước hoặc chọn xuất bản gốc.".into());
    }
    let info = export::format_info(&format).ok_or_else(|| format!("định dạng xuất không hỗ trợ: {format}"))?;
    let name = export::suggested_file_name(&book, &format);
    let picked = {
        let app = app.clone();
        let ext = info.ext.to_string();
        let label = info.label.to_string();
        tokio::task::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_file_name(name)
                .add_filter(label, &[ext.as_str()])
                .blocking_save_file()
                .and_then(|f| f.into_path().ok())
        })
        .await
        .map_err(join_err)?
    };
    let Some(path) = picked else { return Ok(None) };
    let out = path.clone();
    tokio::task::spawn_blocking(move || export::export(&book, Some(&tr), mode, &format, &out))
        .await
        .map_err(join_err)?
        .map_err(aerr)?;
    state.note_exported(&path);
    Ok(Some(path.to_string_lossy().into_owned()))
}

fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(60).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() {
        "chuong".into()
    } else {
        t
    }
}

#[tauri::command]
pub async fn export_audiobook(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    mode: String,
    voice: Option<String>,
    lang: Option<String>,
) -> Res<Option<String>> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    let settings = state.settings();
    let book = state.library.load_book(&id).map_err(aerr)?;
    let lang = resolve_lang(&state, &book, lang);
    let tr = state.library.load_translation(&book, &lang);
    if mode != ContentMode::Original && tr.translated_count() == 0 {
        return Err("Sách chưa được dịch. Hãy dịch trước hoặc chọn bản gốc.".into());
    }
    let dir = {
        let app = app.clone();
        tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok()))
            .await
            .map_err(join_err)?
    };
    let Some(dir) = dir else { return Ok(None) };
    state.note_exported(&dir);
    // Rỗng = chọn giọng theo ngôn ngữ từng đoạn (Cài đặt › Sách nói); khác rỗng = ép một giọng cho cả sách.
    let voice = voice.unwrap_or_default();
    state.cancel_audiobook.store(false, Ordering::Relaxed);
    let out_dir = dir.clone();
    tauri::async_runtime::spawn(async move {
        let result = run_audiobook(&app, &book, &tr, mode, &settings, &voice, &out_dir).await;
        let done = match result {
            Ok(()) => AudiobookDone {
                book_id: book.id.clone(),
                ok: true,
                path: Some(out_dir.to_string_lossy().into_owned()),
                error: None,
            },
            Err(e) => AudiobookDone { book_id: book.id.clone(), ok: false, path: None, error: Some(format!("{e:#}")) },
        };
        let _ = app.emit("audiobook-done", done);
    });
    Ok(Some(dir.to_string_lossy().into_owned()))
}

async fn run_audiobook(
    app: &AppHandle,
    book: &Book,
    tr: &Translation,
    mode: ContentMode,
    settings: &Settings,
    voice: &str,
    dir: &std::path::Path,
) -> anyhow::Result<()> {
    let state = app.state::<AppState>();
    let book_lang = book.detect_language();
    let chapters = resolve_content(book, Some(tr), mode);
    let total = chapters.len();
    std::fs::create_dir_all(dir)?;
    for (i, c) in chapters.iter().enumerate() {
        if state.cancel_audiobook.load(Ordering::Relaxed) {
            anyhow::bail!("Đã hủy tạo sách nói.");
        }
        let _ = app.emit(
            "audiobook-progress",
            AudiobookProgress {
                book_id: book.id.clone(),
                chapter: i,
                total,
                message: format!("Chương {}/{}: {}", i + 1, total, c.title),
            },
        );
        if c.paragraphs.is_empty() {
            continue;
        }
        let progress = |done: usize, parts: usize| {
            let _ = app.emit(
                "audiobook-progress",
                AudiobookProgress {
                    book_id: book.id.clone(),
                    chapter: i,
                    total,
                    message: format!("Chương {}/{}: {} (đoạn {done}/{parts})", i + 1, total, c.title),
                },
            );
            !state.cancel_audiobook.load(Ordering::Relaxed)
        };
        let langs = tts::chapter_langs(book_lang.as_deref(), &tr.lang, mode, &c.paragraphs);
        let audio = tts::synthesize_long_with(settings, &state.vieneu, &c.paragraphs, voice, &langs, &progress).await?;
        let file = dir.join(format!("{:02} - {}.{}", i + 1, safe_name(&c.title), audio.extension()));
        std::fs::write(file, &audio.bytes)?;
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_audiobook(state: State<'_, AppState>) {
    state.cancel_audiobook.store(true, Ordering::Relaxed);
}

// ---------- hệ thống ----------

/// Tìm các CLI AI cài sẵn (đường dẫn + phiên bản); chưa gọi dịch vụ nào.
#[tauri::command]
pub async fn cli_ai_detect() -> Vec<bookup_core::cli_ai::CliInfo> {
    bookup_core::cli_ai::detect().await
}

/// Gọi thử thật ngắn để biết đã đăng nhập chưa. Chỉ chạy khi người dùng đã bật cho phép CLI đó.
#[tauri::command]
pub async fn cli_ai_check(state: State<'_, AppState>, id: String) -> Res<bookup_core::cli_ai::CliInfo> {
    let kind = bookup_core::cli_ai::CliKind::parse(&id).ok_or_else(|| "Tên CLI không hợp lệ.".to_string())?;
    let s = state.settings();
    if !s.cli_allowed(kind.id()) {
        return Err(format!("Bạn chưa bật cho phép dùng {} để dịch.", kind.name()));
    }
    bookup_core::cli_ai::reset_cancel();
    Ok(bookup_core::cli_ai::check(kind, &translate::system_prompt(None, "vi")).await)
}

/// Mở trang hướng dẫn lấy khóa API trong trình duyệt mặc định. Chỉ cho phép vài địa chỉ https đã biết.
#[tauri::command]
pub fn open_url(url: String) -> Res<()> {
    const ALLOWED: [&str; 3] = ["https://aistudio.google.com/", "https://console.anthropic.com/", "https://platform.openai.com/"];
    if !ALLOWED.iter().any(|a| url.starts_with(a)) || url.contains(char::is_whitespace) {
        return Err("Địa chỉ này không được phép mở từ BookUp.".into());
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&url).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = bookup_core::child_env::clean_std(&mut std::process::Command::new("xdg-open")).arg(&url).spawn();
    r.map(|_| ()).map_err(|e| format!("Không mở được trình duyệt: {e}"))
}

#[tauri::command]
pub fn reveal_path(state: State<'_, AppState>, path: String) -> Res<()> {
    let exported = state.exported.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let p = crate::state::reveal_target(state.library.root(), &exported, &path)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Đã canonicalize và đã từ chối `"`/ký tự điều khiển, nên ghép chuỗi cho explorer là an toàn.
        let win = p.to_string_lossy().replace('/', "\\");
        let mut cmd = std::process::Command::new("explorer");
        if p.is_dir() {
            cmd.raw_arg(format!("\"{win}\""));
        } else {
            cmd.raw_arg(format!("/select,\"{win}\""));
        }
        // explorer trả mã thoát 1 dù thành công, nên chỉ kiểm tra việc khởi chạy được.
        cmd.spawn().map_err(|e| format!("{e:#}"))?;
    }
    #[cfg(not(windows))]
    {
        let target = if p.is_dir() { p } else { p.parent().map(|x| x.to_path_buf()).unwrap_or(p) };
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        bookup_core::child_env::clean_std(&mut std::process::Command::new(opener))
            .arg(target)
            .spawn()
            .map_err(|e| format!("{e:#}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_window_title(window: WebviewWindow, title: String) -> Res<()> {
    window.set_title(&title).map_err(|e| format!("{e:#}"))
}

/// Bật/tắt toàn màn hình (ngụy trang). Trả về trạng thái toàn màn hình TRƯỚC khi đổi để UI khôi phục khi thoát skin.
#[tauri::command]
pub fn set_window_fullscreen(window: WebviewWindow, on: bool) -> Res<bool> {
    let was = window.is_fullscreen().map_err(|e| format!("{e:#}"))?;
    if was != on {
        window.set_fullscreen(on).map_err(|e| format!("{e:#}"))?;
    }
    Ok(was)
}

/// Icon cửa sổ trung tính khi ngụy trang (tự vẽ: tờ giấy xám, không logo của hãng nào); `on = false` trả icon BookUp.
#[tauri::command]
pub fn set_window_disguise_icon(app: AppHandle, window: WebviewWindow, on: bool) -> Res<()> {
    if on {
        static RGBA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        const N: u32 = 32;
        // Dựng một lần, các lần đổi giao diện sau dùng lại.
        let rgba = RGBA.get_or_init(|| {
            let mut rgba = Vec::with_capacity((N * N * 4) as usize);
            for y in 0..N {
                for x in 0..N {
                    let in_page = (7..25).contains(&x) && (4..28).contains(&y);
                    let fold = x >= 19 && y <= 10 && (x - 19) + (10 - y) >= 6; // góc gập
                    let line = in_page && (14..24).contains(&y) && (y % 4 == 2) && (10..22).contains(&x);
                    let px: [u8; 4] = if !in_page || fold {
                        [0, 0, 0, 0]
                    } else if line {
                        [150, 156, 166, 255]
                    } else {
                        [226, 229, 234, 255]
                    };
                    rgba.extend_from_slice(&px);
                }
            }
            rgba
        });
        window.set_icon(tauri::image::Image::new_owned(rgba.clone(), N, N)).map_err(|e| format!("{e:#}"))
    } else if let Some(icon) = app.default_window_icon() {
        window.set_icon(icon.clone()).map_err(|e| format!("{e:#}"))
    } else {
        Ok(())
    }
}
