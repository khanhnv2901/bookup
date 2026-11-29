//! BookUp — app desktop Tauri 2: nối `bookup_core` với frontend tĩnh `ui/`.

mod commands;
mod state;

use serde::Serialize;
use tauri::{DragDropEvent, Emitter, Manager, RunEvent, WindowEvent};

#[derive(Serialize, Clone)]
struct FileDropped {
    paths: Vec<String>,
}

pub fn run() {
    let state = match state::AppState::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Không mở được thư viện BookUp: {e:#}");
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let paths = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                let _ = window.emit("file-dropped", FileDropped { paths });
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::ocr_status,
            commands::tts_voices,
            commands::vieneu_status,
            commands::vieneu_setup,
            commands::vieneu_start,
            commands::vieneu_add_voice,
            commands::components_list,
            commands::component_install,
            commands::component_cancel,
            commands::component_remove,
            commands::first_run,
            commands::list_books,
            commands::pick_book_file,
            commands::pick_folder,
            commands::import_book,
            commands::get_book,
            commands::delete_book,
            commands::get_translation,
            commands::translate_chapter,
            commands::translate_book,
            commands::cancel_translation,
            commands::translate_text,
            commands::tts_speak,
            commands::save_progress,
            commands::export_formats,
            commands::export_book,
            commands::export_audiobook,
            commands::cancel_audiobook,
            commands::reveal_path,
            commands::set_window_title,
        ])
        .build(tauri::generate_context!())
        .expect("lỗi khi khởi tạo BookUp")
        .run(|app, event| {
            // Tắt sidecar VieNeu khi thoát app (sidecar cũng tự thoát nếu app chết đột ngột).
            if let RunEvent::Exit = event {
                app.state::<state::AppState>().vieneu.shutdown();
            }
        });
}
