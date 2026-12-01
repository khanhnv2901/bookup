//! Lệnh Tauri sửa chữ trong sách và soát lỗi bằng AI (`bookup_core::edit`, `proofread`).
//!
//! - Sửa / hoàn tác / khôi phục ghi thẳng vào `book.json` (hoặc bản dịch) và xử lý neo ghi chú, bản dịch cũ trong lõi.
//! - Soát lỗi chỉ **đề xuất**: các lệnh `proofread_*` không ghi gì; người dùng duyệt rồi UI gọi `edit_paragraph(s)`.
//! - Lệnh soát gửi chữ của sách tới dịch vụ AI người dùng đã chọn trong Cài đặt (giống khi dịch); chỉ chạy khi người dùng bấm nút.

use crate::commands::{aerr, translator_for};
use crate::state::AppState;
use bookup_core::edit::{EditOutcome, ParaEdit};
use bookup_core::library::edit::Layer;
use bookup_core::proofread::{self, Fix, ProofreadReport};
use bookup_core::translate::Translator;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

type Res<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Res<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| format!("tác vụ nền bị lỗi: {e}"))
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProofreadProgress {
    book_id: String,
    chapter: usize,
    done: usize,
    total: usize,
}

#[tauri::command]
pub fn list_edits(state: State<'_, AppState>, id: String) -> Vec<ParaEdit> {
    state.library.load_edits(&id)
}

/// Sửa một đoạn (`layer`: "orig" | "trans:<lang>"). Có kiểm tra chỉ số chương/đoạn.
#[tauri::command]
pub async fn edit_paragraph(
    state: State<'_, AppState>,
    id: String,
    layer: String,
    chapter: usize,
    paragraph: usize,
    text: String,
) -> Res<EditOutcome> {
    let lib = state.library.clone();
    blocking(move || lib.edit_paragraph(&id, &layer, chapter, paragraph, &text)).await?.map_err(aerr)
}

/// Sửa nhiều đoạn của một chương trong một lần ghi (áp dụng các đề xuất AI đã duyệt). `items`: `[[đoạn, văn bản mới], …]`.
#[tauri::command]
pub async fn edit_paragraphs(
    state: State<'_, AppState>,
    id: String,
    layer: String,
    chapter: usize,
    items: Vec<(usize, String)>,
) -> Res<EditOutcome> {
    let lib = state.library.clone();
    blocking(move || lib.edit_paragraphs(&id, &layer, chapter, &items)).await?.map_err(aerr)
}

#[tauri::command]
pub async fn undo_paragraph_edit(
    state: State<'_, AppState>,
    id: String,
    layer: String,
    chapter: usize,
    paragraph: usize,
) -> Res<EditOutcome> {
    let lib = state.library.clone();
    blocking(move || lib.undo_paragraph_edit(&id, &layer, chapter, paragraph)).await?.map_err(aerr)
}

#[tauri::command]
pub async fn restore_paragraph_original(
    state: State<'_, AppState>,
    id: String,
    layer: String,
    chapter: usize,
    paragraph: usize,
) -> Res<EditOutcome> {
    let lib = state.library.clone();
    blocking(move || lib.restore_paragraph_original(&id, &layer, chapter, paragraph)).await?.map_err(aerr)
}

/// Dịch lại một đoạn (bản dịch cũ vì bản gốc đã sửa) và lưu. Trả bản dịch mới.
#[tauri::command]
pub async fn translate_paragraph(
    state: State<'_, AppState>,
    id: String,
    chapter: usize,
    paragraph: usize,
    lang: String,
) -> Res<String> {
    let lang = bookup_core::text::lang_base(&lang);
    let (lib, cache, settings) = (state.library.clone(), state.books.clone(), state.settings());
    let book = {
        let id = id.clone();
        blocking(move || cache.get(&lib, &id)).await?.map_err(aerr)?
    };
    let text = book
        .chapters
        .get(chapter)
        .and_then(|c| c.paragraphs.get(paragraph))
        .cloned()
        .ok_or_else(|| format!("Không có đoạn {} trong chương {}.", paragraph + 1, chapter + 1))?;
    let translator = translator_for(&state.http, &settings, &book, &lang)?;
    bookup_core::cli_ai::reset_cancel();
    let out = translator.translate_batch(&[text]).await.map_err(aerr)?;
    let tr = out.into_iter().next().ok_or_else(|| "Không nhận được bản dịch.".to_string())?;
    let lib = state.library.clone();
    let saved = tr.clone();
    blocking(move || lib.set_retranslated(&id, &lang, chapter, paragraph, &saved)).await?.map_err(aerr)?;
    Ok(tr)
}

/// Bộ AI để soát lỗi. Google Dịch không soát được: báo rõ ràng thay vì lặng lẽ dịch.
fn proofreader(state: &AppState) -> Res<Translator> {
    let t = Translator::from_settings_with(&state.settings(), state.http.clone()).map_err(aerr)?;
    if t.provider_name().starts_with("Google") {
        return Err(proofread::NEEDS_AI.to_string());
    }
    Ok(t)
}

/// Ngôn ngữ của một lớp văn bản: bản gốc = ngôn ngữ sách, bản dịch = ngôn ngữ ghi trong tên lớp.
fn lang_of(layer: &Layer, book_lang: Option<String>) -> String {
    match layer {
        Layer::Trans(l) => l.clone(),
        Layer::Orig => book_lang.unwrap_or_default(),
    }
}

/// Soát một đoạn đang gõ dở trong ô sửa (`text` là nội dung hiện tại của ô, không phải bản trên đĩa). Không ghi gì.
#[tauri::command]
pub async fn proofread_text(state: State<'_, AppState>, id: String, layer: String, text: String) -> Res<Vec<Fix>> {
    let layer = Layer::parse(&layer).map_err(aerr)?;
    let translator = proofreader(&state)?;
    let (lib, cache) = (state.library.clone(), state.books.clone());
    let book = blocking(move || cache.get(&lib, &id)).await?.map_err(aerr)?;
    let lang = lang_of(&layer, book.detect_language());
    state.cancel_proofread.store(false, Ordering::Relaxed);
    bookup_core::cli_ai::reset_cancel();
    let mut all = translator.proofread_batch(&[text], &lang).await.map_err(aerr)?;
    Ok(all.pop().unwrap_or_default())
}

/// Soát cả chương: trả các đoạn có đề xuất (không ghi gì). Hủy bằng `cancel_proofread` → trả phần đã soát với `cancelled`.
#[tauri::command]
pub async fn proofread_chapter(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    layer: String,
    chapter: usize,
) -> Res<ProofreadReport> {
    let layer = Layer::parse(&layer).map_err(aerr)?;
    let translator = proofreader(&state)?;
    if state.proofread_busy.swap(true, Ordering::SeqCst) {
        return Err("Đang soát lỗi một chương khác. Hãy chờ xong hoặc hủy trước.".into());
    }
    let result = async {
        let (lib, cache) = (state.library.clone(), state.books.clone());
        let (book, tr) = {
            let (id, layer) = (id.clone(), layer.clone());
            blocking(move || -> anyhow::Result<_> {
                let book = cache.get(&lib, &id)?;
                let tr = match &layer {
                    Layer::Trans(l) => Some(lib.load_translation(&book, l)),
                    Layer::Orig => None,
                };
                Ok((book, tr))
            })
            .await?
            .map_err(aerr)?
        };
        let ch = book.chapters.get(chapter).ok_or_else(|| format!("Không có chương {} trong sách này.", chapter + 1))?;
        let items: Vec<(usize, String)> = ch
            .paragraphs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match &tr {
                None => Some((i, p.clone())),
                Some(t) => t.chapters.get(chapter)?.get(i)?.clone().map(|x| (i, x)),
            })
            .filter(|(_, t)| !t.trim().is_empty())
            .collect();
        if items.is_empty() {
            return Err("Chương này chưa có chữ nào để soát (bản dịch chưa có?).".to_string());
        }
        let lang = lang_of(&layer, book.detect_language());
        state.cancel_proofread.store(false, Ordering::Relaxed);
        bookup_core::cli_ai::reset_cancel();
        let book_id = id.clone();
        proofread::proofread_texts(&translator, items, &lang, &state.cancel_proofread, &|done, total| {
            let _ = app.emit("proofread-progress", ProofreadProgress { book_id: book_id.clone(), chapter, done, total });
        })
        .await
        .map_err(aerr)
    }
    .await;
    state.proofread_busy.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
pub fn cancel_proofread(state: State<'_, AppState>) {
    state.cancel_proofread.store(true, Ordering::Relaxed);
    bookup_core::cli_ai::cancel();
}
