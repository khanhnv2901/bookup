//! BookUp core: mọi logic không phụ thuộc giao diện.
//!
//! - [`import`]: đọc PDF / EPUB / DOCX / TXT / MD / HTML / ảnh thành [`model::Book`]
//! - [`ocr`]: nhận diện chữ cho trang scan (Tesseract, ocrs, hoặc OCR của hệ điều hành)
//! - [`translate`]: dịch sang tiếng Việt (Google miễn phí, Claude, hoặc API kiểu OpenAI)
//! - [`tts`]: sách nói (VieNeu offline, giọng hệ thống dự phòng)
//! - [`export`]: xuất bản mềm (TXT/MD/HTML/EPUB) và các định dạng "ngụy trang"
//! - [`web`]: đọc bài báo / truyện chữ từ đường link
//! - [`library`]: lưu thư viện sách, bản dịch, tiến độ đọc, cài đặt

pub mod child_env;
pub mod cli_ai;
pub mod components;
pub mod cover;
pub mod edit;
pub mod export;
pub mod import;
pub mod kindle;
pub mod layout;
pub mod library;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
pub mod model;
pub mod ocr;
pub mod ocr_lang;
pub mod pdf_render;
pub mod proofread;
pub mod safe;
pub mod secrets;
pub mod settings;
pub mod text;
pub mod translate;
pub mod tts;
pub mod vocab;
pub mod web;
#[cfg(windows)]
pub(crate) mod winrt;

pub use model::{Book, BookMeta, Bookmark, Chapter, ContentMode, Progress, Translation, WebSource};
pub use settings::Settings;
