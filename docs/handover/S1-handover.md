# S1 hand-over (core + CLI)
Public API for S3 (crate `bookup_core`):
- import::import_file(&Path, &OcrSettings, ProgressFn) -> Result<Book>   (blocking; spawn_blocking)
- Library::{open(root), default_root(), load_settings, save_settings, save_book, load_book, delete_book, load_translation(&Book,&str)->Translation, save_translation(&str,&Translation), load_progress, save_progress(id,ch,para), list()->Vec<BookMeta>, meta(&Book)}
- translate::Translator::from_settings(&Settings)?; translate::translate_chapter(&Library,&Book,&mut Translation,chapter,&Translator,&AtomicBool,&dyn Fn(done,total)).await
- tts::synthesize(&Settings,&str,&str).await / synthesize_long(&Settings,&[String],&str).await -> Audio{bytes,mime}; tts::edge_voices(); tts::system_voices()
- ocr::status(&OcrSettings) -> OcrStatus
- export::{formats(), export(&Book,Option<&Translation>,ContentMode,&str,&Path), suggested_file_name(&Book,&str)}
- Edge TTS currently 403 (needs Sec-MS-GEC v2); Windows fallback works only if vi-VN voice installed.
- Root Cargo.toml: re-add "src-tauri" to workspace members.
