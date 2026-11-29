//! Các command Tauri (DESIGN §7.3). Mọi lỗi trả về `format!("{e:#}")`.

use crate::state::AppState;
use base64::Engine as _;
use bookup_core::{
    export::{self, FormatInfo},
    import::{self, SUPPORTED_EXTENSIONS},
    model::resolve_content,
    ocr::{self, OcrStatus},
    translate::{self, Translator},
    tts::{self, SystemVoice, VoiceInfo},
    Book, BookMeta, ContentMode, Settings, Translation,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type Res<T> = Result<T, String>;

fn aerr(e: anyhow::Error) -> String {
    format!("{e:#}")
}
fn join_err(e: tokio::task::JoinError) -> String {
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
    edge: Vec<VoiceInfo>,
    system: Vec<SystemVoice>,
}
#[derive(Serialize)]
pub struct Speech {
    mime: String,
    base64: String,
}

// ---------- cài đặt ----------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> Res<()> {
    state.library.save_settings(&settings).map_err(aerr)?;
    *state.settings.lock().unwrap_or_else(|p| p.into_inner()) = settings;
    Ok(())
}

#[tauri::command]
pub async fn ocr_status(state: State<'_, AppState>) -> Res<OcrStatus> {
    let s = state.settings().ocr;
    tokio::task::spawn_blocking(move || ocr::status(&s)).await.map_err(join_err)
}

#[tauri::command]
pub async fn tts_voices() -> Res<Voices> {
    let system = tokio::task::spawn_blocking(tts::system_voices).await.map_err(join_err)?;
    Ok(Voices { edge: tts::edge_voices(), system })
}

// ---------- thư viện ----------

#[tauri::command]
pub fn list_books(state: State<'_, AppState>) -> Res<Vec<BookMeta>> {
    state.library.list().map_err(aerr)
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
        app.dialog()
            .file()
            .blocking_pick_folder()
            .and_then(|f| f.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(join_err)
}

#[tauri::command]
pub async fn import_book(app: AppHandle, state: State<'_, AppState>, path: String) -> Res<BookMeta> {
    let ocr_settings = state.settings().ocr;
    let handle = app.clone();
    let book = tokio::task::spawn_blocking(move || {
        import::import_file(&PathBuf::from(path), &ocr_settings, &|p| {
            let _ = handle.emit("import-progress", p);
        })
    })
    .await
    .map_err(join_err)?
    .map_err(aerr)?;
    state.library.save_book(&book).map_err(aerr)?;
    Ok(state.library.meta(&book))
}

#[tauri::command]
pub fn get_book(state: State<'_, AppState>, id: String) -> Res<Book> {
    state.library.load_book(&id).map_err(aerr)
}

#[tauri::command]
pub fn delete_book(state: State<'_, AppState>, id: String) -> Res<()> {
    state.library.delete_book(&id).map_err(aerr)
}

#[tauri::command]
pub fn save_progress(state: State<'_, AppState>, id: String, chapter: usize, paragraph: usize) -> Res<()> {
    state.library.save_progress(&id, chapter, paragraph).map_err(aerr)
}

// ---------- dịch ----------

#[tauri::command]
pub fn get_translation(state: State<'_, AppState>, id: String, lang: Option<String>) -> Res<Translation> {
    let book = state.library.load_book(&id).map_err(aerr)?;
    let lang = lang.unwrap_or_else(|| state.settings().target_lang);
    Ok(state.library.load_translation(&book, &lang))
}

#[tauri::command]
pub async fn translate_chapter(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    chapter: usize,
) -> Res<Translation> {
    let settings = state.settings();
    let book = state.library.load_book(&id).map_err(aerr)?;
    let translator = Translator::from_settings(&settings).map_err(aerr)?;
    let mut tr = state.library.load_translation(&book, &settings.target_lang);
    state.cancel_translate.store(false, Ordering::Relaxed);
    let book_id = id.clone();
    let handle = app.clone();
    translate::translate_chapter(
        &state.library,
        &book,
        &mut tr,
        chapter,
        &translator,
        &state.cancel_translate,
        &move |done, total| {
            let _ = handle.emit(
                "translate-progress",
                TranslateProgress {
                    book_id: book_id.clone(),
                    chapter,
                    done,
                    total,
                    message: format!("Đang dịch chương {}", chapter + 1),
                },
            );
        },
    )
    .await
    .map_err(aerr)?;
    Ok(tr)
}

#[tauri::command]
pub fn translate_book(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<()> {
    let settings = state.settings();
    let book = state.library.load_book(&id).map_err(aerr)?;
    let translator = Translator::from_settings(&settings).map_err(aerr)?;
    state.cancel_translate.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let result = run_translate_book(&app, &state, &book, &settings, &translator).await;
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
    book: &Book,
    settings: &Settings,
    translator: &Translator,
) -> anyhow::Result<()> {
    let mut tr = state.library.load_translation(book, &settings.target_lang);
    tr.fit_to(book);
    // Tổng số đoạn cần dịch cho cả phiên (tính theo đoạn, gồm tiêu đề chương).
    let pending = |tr: &Translation, c: usize| -> usize {
        let ch = &book.chapters[c];
        let title = usize::from(tr.chapter_titles[c].is_none() && !ch.title.trim().is_empty());
        title + tr.chapters[c].iter().filter(|p| p.is_none()).count()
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
        translate::translate_chapter(
            &state.library,
            book,
            &mut tr,
            c,
            translator,
            &state.cancel_translate,
            &move |d, _| {
                let _ = handle.emit(
                    "translate-progress",
                    TranslateProgress {
                        book_id: book_id.clone(),
                        chapter: c,
                        done: base + d,
                        total,
                        message: format!("Chương {}: {}", c + 1, title),
                    },
                );
            },
        )
        .await?;
        finished += chapter_total;
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_translation(state: State<'_, AppState>) {
    state.cancel_translate.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn translate_text(state: State<'_, AppState>, text: String) -> Res<String> {
    let translator = Translator::from_settings(&state.settings()).map_err(aerr)?;
    let out = translator.translate_batch(&[text]).await.map_err(aerr)?;
    out.into_iter().next().ok_or_else(|| "không nhận được bản dịch".to_string())
}

// ---------- sách nói ----------

/// `voice` có thể là id Edge (vd `vi-VN-HoaiMyNeural`) hoặc `name` giọng Windows
/// (vd `Microsoft David - English (United States)`). Giọng Windows được tìm theo tên, rồi
/// ép dùng engine Windows với mã ngôn ngữ của nó (core chọn giọng Windows theo ngôn ngữ).
async fn resolve_voice(settings: &Settings, voice: &str) -> (Settings, String) {
    let mut s = settings.clone();
    if voice.is_empty() {
        return (s, String::new());
    }
    let sys = tokio::task::spawn_blocking(tts::system_voices).await.unwrap_or_default();
    if let Some(v) = sys.into_iter().find(|v| v.name == voice) {
        s.tts_engine = "windows".into();
        return (s, v.lang);
    }
    (s, voice.to_string())
}

fn encode_audio(a: tts::Audio) -> Speech {
    Speech { mime: a.mime.to_string(), base64: base64::engine::general_purpose::STANDARD.encode(&a.bytes) }
}

#[tauri::command]
pub async fn tts_speak(state: State<'_, AppState>, text: String, voice: Option<String>) -> Res<Speech> {
    let (settings, voice) = resolve_voice(&state.settings(), voice.as_deref().unwrap_or("")).await;
    let audio = tts::synthesize(&settings, &text, &voice).await.map_err(aerr)?;
    Ok(encode_audio(audio))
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
) -> Res<Option<String>> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    let settings = state.settings();
    let book = state.library.load_book(&id).map_err(aerr)?;
    let tr = state.library.load_translation(&book, &settings.target_lang);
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
    Ok(Some(path.to_string_lossy().into_owned()))
}

fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c })
        .collect();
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
) -> Res<Option<String>> {
    let mode: ContentMode = mode.parse().map_err(aerr)?;
    if mode == ContentMode::Bilingual {
        return Err("Sách nói chỉ hỗ trợ bản gốc hoặc bản dịch.".into());
    }
    let settings = state.settings();
    let book = state.library.load_book(&id).map_err(aerr)?;
    let tr = state.library.load_translation(&book, &settings.target_lang);
    if mode == ContentMode::Translated && tr.translated_count() == 0 {
        return Err("Sách chưa được dịch. Hãy dịch trước hoặc chọn bản gốc.".into());
    }
    let dir = {
        let app = app.clone();
        tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok()))
            .await
            .map_err(join_err)?
    };
    let Some(dir) = dir else { return Ok(None) };
    let voice = voice.filter(|v| !v.is_empty()).unwrap_or_else(|| {
        if mode == ContentMode::Original {
            settings.tts_voice_original.clone()
        } else {
            settings.tts_voice.clone()
        }
    });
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
    let (settings, voice) = resolve_voice(settings, voice).await;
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
        let audio = tts::synthesize_long(&settings, &c.paragraphs, &voice).await?;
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

#[tauri::command]
pub fn reveal_path(path: String) -> Res<()> {
    let p = PathBuf::from(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let win = path.replace('/', "\\");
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
        std::process::Command::new(opener).arg(target).spawn().map_err(|e| format!("{e:#}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_window_title(window: WebviewWindow, title: String) -> Res<()> {
    window.set_title(&title).map_err(|e| format!("{e:#}"))
}
