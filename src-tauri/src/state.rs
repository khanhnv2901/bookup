//! Trạng thái dùng chung của app (DESIGN §7.2).

use bookup_core::{library::Library, Settings};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

pub struct AppState {
    pub library: Library,
    pub settings: Mutex<Settings>,
    pub cancel_translate: AtomicBool,
    pub cancel_audiobook: AtomicBool,
}

impl AppState {
    pub fn new() -> anyhow::Result<Self> {
        let library = Library::open(Library::default_root())?;
        let settings = library.load_settings();
        Ok(Self {
            library,
            settings: Mutex::new(settings),
            cancel_translate: AtomicBool::new(false),
            cancel_audiobook: AtomicBool::new(false),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}
