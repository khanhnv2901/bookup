//! BookUp — app desktop Tauri 2: nối `bookup_core` với frontend tĩnh `ui/`.

mod commands;
mod edit_cmds;
mod kindle_cmds;
mod open_files;
mod state;
mod updater;
mod vocab_cmds;
mod web_cmds;
mod web_window;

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
        // Phải đăng ký đầu tiên: bản chạy thứ hai chuyển tham số (file cần mở) cho bản đang chạy rồi thoát.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            open_files::focus_main(app);
            open_files::dispatch(app, open_files::files_from_args(argv.iter().skip(1)));
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Ảnh bìa: <img src="bookup://localhost/cover/<id>"> (Windows/Android: http://bookup.localhost/cover/<id>) nạp lười, không qua base64.
        .register_asynchronous_uri_scheme_protocol("bookup", |ctx, request, responder| {
            let lib = ctx.app_handle().state::<state::AppState>().library.clone();
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn_blocking(move || {
                let resp = match commands::serve_cover(&lib, &path) {
                    Some(jpg) => tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "image/jpeg")
                        .header("Cache-Control", "max-age=3600")
                        .body(jpg),
                    None => tauri::http::Response::builder().status(404).body(Vec::new()),
                };
                responder.respond(resp.expect("phản hồi bìa hợp lệ"));
            });
        })
        .manage(state)
        .manage(open_files::OpenFiles::default())
        .manage(updater::PendingUpdate::default())
        .setup(|app| {
            // Khởi động lạnh bằng "Mở bằng BookUp": file nằm trong tham số dòng lệnh.
            open_files::dispatch(app.handle(), open_files::files_from_args(std::env::args().skip(1)));
            updater::spawn_startup_check(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let paths = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                let _ = window.emit("file-dropped", FileDropped { paths });
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::api_key_status,
            commands::set_api_key,
            commands::clear_api_key,
            commands::open_url,
            commands::cli_ai_detect,
            commands::cli_ai_check,
            commands::ocr_status,
            commands::tts_voices,
            commands::third_party_licenses,
            commands::vieneu_status,
            commands::vieneu_setup,
            commands::vieneu_start,
            commands::vieneu_add_voice,
            commands::components_list,
            commands::component_install,
            commands::component_cancel,
            commands::component_remove,
            commands::first_run,
            commands::library_info,
            commands::library_move,
            commands::library_move_cancel,
            commands::restart_app,
            commands::list_books,
            commands::get_book_meta,
            commands::open_book_bundle,
            commands::pick_book_file,
            commands::pick_folder,
            commands::import_book,
            commands::import_cancel,
            commands::touch_book,
            commands::get_cover,
            commands::ensure_cover,
            commands::get_book,
            commands::delete_book,
            commands::get_translation,
            commands::get_book_target,
            commands::set_book_target,
            commands::translate_chapter,
            commands::translate_book,
            commands::cancel_translation,
            commands::translate_text,
            commands::tts_speak,
            commands::save_progress,
            commands::list_bookmarks,
            commands::toggle_bookmark,
            commands::list_annotations,
            commands::save_annotation,
            commands::delete_annotation,
            commands::export_notes,
            commands::export_formats,
            commands::export_book,
            commands::export_audiobook,
            commands::cancel_audiobook,
            kindle_cmds::convert_formats,
            kindle_cmds::convert_books,
            kindle_cmds::convert_cancel,
            kindle_cmds::kindle_devices,
            kindle_cmds::kindle_send_usb,
            kindle_cmds::kindle_mail_config,
            kindle_cmds::kindle_mail_save,
            kindle_cmds::kindle_mail_forget_password,
            kindle_cmds::kindle_send_email,
            commands::reveal_path,
            commands::set_window_title,
            commands::set_window_fullscreen,
            commands::set_window_disguise_icon,
            edit_cmds::list_edits,
            edit_cmds::edit_paragraph,
            edit_cmds::edit_paragraphs,
            edit_cmds::undo_paragraph_edit,
            edit_cmds::restore_paragraph_original,
            edit_cmds::translate_paragraph,
            edit_cmds::proofread_text,
            edit_cmds::proofread_chapter,
            edit_cmds::cancel_proofread,
            vocab_cmds::vocab_list,
            vocab_cmds::vocab_add,
            vocab_cmds::vocab_update,
            vocab_cmds::vocab_delete,
            vocab_cmds::vocab_due,
            vocab_cmds::vocab_review,
            vocab_cmds::vocab_preview,
            vocab_cmds::vocab_stats,
            vocab_cmds::vocab_lookup,
            vocab_cmds::vocab_export,
            web_cmds::web_preview,
            web_cmds::web_import,
            web_cmds::web_update,
            web_cmds::web_cancel,
            web_window::web_open_window,
            web_window::web_capture,
            web_window::web_window_close,
            web_window::web_window_hide,
            open_files::take_pending_open_files,
            updater::check_update,
            updater::install_update,
            updater::skip_update_version,
        ])
        .build(tauri::generate_context!())
        .expect("lỗi khi khởi tạo BookUp")
        .run(|app, event| {
            // Tắt sidecar VieNeu khi thoát app (sidecar cũng tự thoát nếu app chết đột ngột).
            match event {
                RunEvent::Exit => app.state::<state::AppState>().vieneu.shutdown(),
                // macOS: Finder gửi file qua sự kiện, không qua tham số dòng lệnh.
                #[cfg(target_os = "macos")]
                RunEvent::Opened { urls } => {
                    let paths: Vec<String> =
                        urls.iter().filter_map(|u| u.to_file_path().ok()).map(|p| p.to_string_lossy().into_owned()).collect();
                    open_files::focus_main(app);
                    open_files::dispatch(app, open_files::files_from_args(paths));
                }
                _ => {}
            }
        });
}
