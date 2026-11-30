//! Trạng thái dùng chung của app (DESIGN §7.2).

use bookup_core::{components::Manager, library::Library, tts::VieneuService, Settings};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub struct AppState {
    pub library: Library,
    pub settings: Mutex<Settings>,
    pub cancel_translate: AtomicBool,
    pub cancel_audiobook: AtomicBool,
    /// Hủy `import_book` đang chạy (kiểm tra giữa các trang OCR).
    pub cancel_import: Arc<AtomicBool>,
    /// Dừng tác vụ "Đọc từ link" đang chạy.
    pub cancel_web: Arc<AtomicBool>,
    /// Đang có tác vụ "Đọc từ link" (chỉ một tại một thời điểm).
    pub web_busy: AtomicBool,
    /// Cuốn sách mà cửa sổ web đang thêm chương vào (None = tạo sách mới ở lần lấy đầu).
    pub web_target: Mutex<Option<String>>,
    pub vieneu: VieneuService,
    /// Đang cài môi trường VieNeu (chặn cài song song).
    pub vieneu_installing: AtomicBool,
    /// Trình quản lý thành phần tải thêm (docs/DISTRIBUTION.md §4).
    pub components: Manager,
    /// Id thành phần đang tải/cài (chỉ một thành phần tại một thời điểm).
    pub component_busy: Mutex<Option<String>>,
    pub cancel_component: AtomicBool,
    /// Đang di chuyển thư viện sang thư mục khác (chặn thao tác ghi song song).
    pub library_moving: AtomicBool,
    pub cancel_library_move: AtomicBool,
    /// Client HTTP dùng chung cho dịch thuật (giữ kết nối, tránh bắt tay DNS/TLS mỗi lần).
    pub http: bookup_core::translate::HttpClient,
}

impl AppState {
    pub fn new() -> anyhow::Result<Self> {
        let library = Library::open(Library::configured_root())?;
        let settings = library.load_settings();
        let vieneu = VieneuService::new(library.root(), &settings);
        let components = Manager::new(library.root());
        Ok(Self {
            library,
            settings: Mutex::new(settings),
            cancel_translate: AtomicBool::new(false),
            cancel_audiobook: AtomicBool::new(false),
            cancel_import: Arc::new(AtomicBool::new(false)),
            cancel_web: Arc::new(AtomicBool::new(false)),
            web_busy: AtomicBool::new(false),
            web_target: Mutex::new(None),
            vieneu,
            vieneu_installing: AtomicBool::new(false),
            components,
            component_busy: Mutex::new(None),
            cancel_component: AtomicBool::new(false),
            library_moving: AtomicBool::new(false),
            cancel_library_move: AtomicBool::new(false),
            http: bookup_core::translate::shared_client(),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}
