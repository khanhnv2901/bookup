//! Lệnh Tauri cho sổ từ vựng (`bookup_core::vocab`). Chỉ `vocab_lookup` gọi mạng, và UI chỉ gọi khi người dùng bấm "Lưu từ".

use crate::state::AppState;
use bookup_core::translate::Translator;
use bookup_core::vocab::{self, Grade, LookupResult, VocabEntry, VocabStats};
use chrono::Local;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

type Res<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command]
pub fn vocab_list(state: State<'_, AppState>) -> Res<Vec<VocabEntry>> {
    state.library.load_vocab().map_err(err)
}

/// Lưu từ (trùng thì gộp ví dụ). Trả bản ghi sau khi lưu.
#[tauri::command]
pub fn vocab_add(state: State<'_, AppState>, entry: VocabEntry) -> Res<VocabEntry> {
    state.library.vocab_add_or_merge(entry).map(|(e, _)| e).map_err(err)
}

#[tauri::command]
pub fn vocab_update(state: State<'_, AppState>, entry: VocabEntry) -> Res<VocabEntry> {
    state.library.vocab_update(entry).map_err(err)
}

#[tauri::command]
pub fn vocab_delete(state: State<'_, AppState>, id: String) -> Res<()> {
    state.library.vocab_delete(&id).map_err(err)
}

#[tauri::command]
pub fn vocab_due(state: State<'_, AppState>) -> Res<Vec<VocabEntry>> {
    state.library.vocab_due(Local::now()).map_err(err)
}

/// `grade`: 1 = Quên, 2 = Khó, 3 = Nhớ, 4 = Dễ.
#[tauri::command]
pub fn vocab_review(state: State<'_, AppState>, id: String, grade: u8) -> Res<VocabEntry> {
    let g = Grade::from_index(grade).ok_or_else(|| "Mức ôn tập phải từ 1 đến 4.".to_string())?;
    state.library.vocab_review(&id, g, Local::now()).map_err(err)
}

/// Số ngày tới lần ôn sau cho 4 mức (Quên, Khó, Nhớ, Dễ) của một từ, để ghi lên nút.
#[tauri::command]
pub fn vocab_preview(state: State<'_, AppState>, id: String) -> Res<[f32; 4]> {
    let all = state.library.load_vocab().map_err(err)?;
    let e = all.iter().find(|e| e.id == id).ok_or_else(|| "Không tìm thấy từ này trong sổ.".to_string())?;
    Ok(vocab::preview_days(e, Local::now()))
}

#[tauri::command]
pub fn vocab_stats(state: State<'_, AppState>) -> Res<VocabStats> {
    state.library.vocab_stats(Local::now()).map_err(err)
}

/// Tra nghĩa theo ngữ cảnh bằng dịch vụ dịch đã chọn (Google: chỉ dịch từ; LLM: nghĩa + chi tiết).
#[tauri::command]
pub async fn vocab_lookup(
    state: State<'_, AppState>,
    term: String,
    sentence: Option<String>,
    from: String,
    to: String,
) -> Res<LookupResult> {
    let translator = Translator::from_settings_with(&state.settings(), state.http.clone()).map_err(err)?;
    vocab::lookup(&translator, &term, sentence.as_deref().unwrap_or(""), &from, &to).await.map_err(err)
}

/// Xuất sổ ra CSV hoặc Anki (.txt) qua hộp thoại lưu. Trả đường dẫn, hoặc None nếu người dùng bỏ qua.
#[tauri::command]
pub async fn vocab_export(app: AppHandle, state: State<'_, AppState>, format: String) -> Res<Option<String>> {
    let all = state.library.load_vocab().map_err(err)?;
    if all.is_empty() {
        return Err("Sổ từ vựng đang trống.".into());
    }
    let (content, name, label, ext) = match format.as_str() {
        "csv" => (vocab::vocab_csv(&all), "tu-vung.csv", "CSV", "csv"),
        "anki" => (vocab::vocab_anki_tsv(&all), "tu-vung-anki.txt", "Anki (văn bản)", "txt"),
        _ => return Err("Định dạng xuất phải là csv hoặc anki.".into()),
    };
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog().file().set_file_name(name).add_filter(label, &[ext]).blocking_save_file().and_then(|f| f.into_path().ok())
    })
    .await
    .map_err(|e| format!("tác vụ nền bị lỗi: {e}"))?;
    let Some(path) = picked else { return Ok(None) };
    std::fs::write(&path, content).map_err(|e| format!("Không ghi được file: {e}"))?;
    state.note_exported(&path);
    Ok(Some(path.to_string_lossy().into_owned()))
}
