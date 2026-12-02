//! Trạng thái dùng chung của app (DESIGN §7.2).

use bookup_core::{components::Manager, library::Library, tts::VieneuService, Book, Settings};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

type CacheEntry = (String, (u64, u64), Arc<Book>);

/// Giữ vài cuốn sách mở gần nhất dạng `Arc<Book>` để mở lại / dịch / xuất không phải đọc và parse lại JSON nhiều MB.
/// Mỗi mục kèm dấu vân tay của `book.json`: file đổi (lưu sách, thêm chương web, nhập lại) thì tự bị bỏ, không cần nhớ gọi vô hiệu.
#[derive(Default)]
pub struct BookCache {
    items: Mutex<VecDeque<CacheEntry>>,
}

impl BookCache {
    const CAPACITY: usize = 3;

    pub fn get(&self, lib: &Library, id: &str) -> anyhow::Result<Arc<Book>> {
        // Dấu vân tay lấy trước khi đọc: file đổi giữa chừng thì lần sau lệch và đọc lại.
        let stamp = lib.book_stamp(id);
        if let Some(st) = stamp {
            let mut items = self.items.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(pos) = items.iter().position(|(i, s, _)| i == id && *s == st) {
                let hit = items.remove(pos).expect("vị trí vừa tìm thấy");
                let book = hit.2.clone();
                items.push_front(hit);
                return Ok(book);
            }
        }
        let book = Arc::new(lib.load_book(id)?);
        if let Some(st) = stamp {
            let mut items = self.items.lock().unwrap_or_else(|p| p.into_inner());
            items.retain(|(i, _, _)| i != id);
            items.push_front((id.to_string(), st, book.clone()));
            items.truncate(Self::CAPACITY);
        }
        Ok(book)
    }

    pub fn invalidate(&self, id: &str) {
        self.items.lock().unwrap_or_else(|p| p.into_inner()).retain(|(i, _, _)| i != id);
    }
}

pub struct AppState {
    pub library: Library,
    pub books: Arc<BookCache>,
    pub settings: Mutex<Settings>,
    pub cancel_translate: AtomicBool,
    /// Hủy lần "Soát lỗi bằng AI" đang chạy; `proofread_busy`: chỉ một lần soát cả chương tại một thời điểm.
    pub cancel_proofread: AtomicBool,
    pub proofread_busy: AtomicBool,
    pub cancel_audiobook: AtomicBool,
    /// Chuyển định dạng hàng loạt: hủy sau cuốn đang chuyển; chỉ một đợt tại một thời điểm.
    pub cancel_convert: AtomicBool,
    pub convert_busy: AtomicBool,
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
    /// Đường dẫn app vừa xuất (file/thư mục) — `reveal_path` chỉ mở các đường này hoặc nơi trong thư viện.
    pub exported: Mutex<Vec<PathBuf>>,
}

/// Số đường dẫn xuất gần nhất được nhớ để "Mở thư mục".
const EXPORTED_KEEP: usize = 64;

/// Chuẩn hóa đường dẫn cho Explorer: bỏ tiền tố `\?\` do `canonicalize` thêm trên Windows.
fn plain(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// Chỉ cho phép mở đường dẫn nằm trong thư mục thư viện hoặc là (nằm trong) đường app vừa xuất.
/// Trả đường dẫn đã chuẩn hóa (canonicalize) hoặc lỗi tiếng Việt.
pub fn reveal_target(root: &Path, exported: &[PathBuf], requested: &str) -> Result<PathBuf, String> {
    if requested.contains('"') || requested.chars().any(|c| c.is_control()) {
        return Err("Đường dẫn không hợp lệ.".into());
    }
    let canon = std::fs::canonicalize(requested).map_err(|_| "Đường dẫn không tồn tại.".to_string())?;
    let allowed = std::fs::canonicalize(root).map(|r| canon.starts_with(r)).unwrap_or(false)
        || exported.iter().filter_map(|e| std::fs::canonicalize(e).ok()).any(|e| canon.starts_with(e));
    if !allowed {
        return Err("Chỉ mở được thư mục thư viện hoặc file BookUp vừa xuất.".into());
    }
    Ok(plain(canon))
}

impl AppState {
    /// Ghi nhớ một đường dẫn app vừa xuất để cho phép "Mở thư mục".
    pub fn note_exported(&self, p: &Path) {
        let mut v = self.exported.lock().unwrap_or_else(|e| e.into_inner());
        v.retain(|x| x != p);
        v.push(p.to_path_buf());
        if v.len() > EXPORTED_KEEP {
            v.remove(0);
        }
    }
}

impl AppState {
    pub fn new() -> anyhow::Result<Self> {
        let library = Library::open(Library::configured_root())?;
        let settings = library.load_settings();
        let vieneu = VieneuService::new(library.root(), &settings);
        let components = Manager::new(library.root());
        Ok(Self {
            library,
            books: Arc::new(BookCache::default()),
            settings: Mutex::new(settings),
            cancel_translate: AtomicBool::new(false),
            cancel_proofread: AtomicBool::new(false),
            proofread_busy: AtomicBool::new(false),
            cancel_audiobook: AtomicBool::new(false),
            cancel_convert: AtomicBool::new(false),
            convert_busy: AtomicBool::new(false),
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
            exported: Mutex::new(Vec::new()),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_chi_cho_thu_vien_hoac_file_vua_xuat() {
        let base = std::env::temp_dir().join(format!("bookup-reveal-{}", std::process::id()));
        let (root, out, other) = (base.join("lib"), base.join("out"), base.join("khac"));
        for d in [&root, &out, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        let exported_file = out.join("a.csv");
        std::fs::write(&exported_file, "x").unwrap();
        std::fs::write(other.join("b.txt"), "x").unwrap();
        let ex = vec![exported_file.clone()];
        assert!(reveal_target(&root, &ex, root.to_str().unwrap()).is_ok());
        assert!(reveal_target(&root, &ex, exported_file.to_str().unwrap()).is_ok());
        assert!(reveal_target(&root, &ex, other.join("b.txt").to_str().unwrap()).is_err());
        assert!(reveal_target(&root, &ex, out.to_str().unwrap()).is_err(), "cha của file xuất không được phép");
        // thoát bằng ..
        assert!(reveal_target(&root, &ex, root.join("..").join("khac").to_str().unwrap()).is_err());
        assert!(reveal_target(&root, &ex, "C:\\x\"y").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    use bookup_core::model::Chapter;

    fn book(id: &str, title: &str) -> Book {
        Book {
            id: id.into(),
            title: title.into(),
            author: None,
            source_file: String::new(),
            format: "txt".into(),
            imported_at: "2026-01-01T00:00:00+07:00".into(),
            ocr_pages: 0,
            language: Some("vi".into()),
            chapters: vec![Chapter { title: "A".into(), paragraphs: vec!["x".into()] }],
            web: None,
        }
    }

    #[test]
    fn cache_hits_then_drops_on_save_delete_and_keeps_three() {
        let d = std::env::temp_dir().join(format!("bookup-cache-test-{}", uuid_like()));
        let lib = Library::open(&d).unwrap();
        let cache = BookCache::default();
        lib.save_book(&book("a", "Một")).unwrap();
        let a1 = cache.get(&lib, "a").unwrap();
        assert!(Arc::ptr_eq(&a1, &cache.get(&lib, "a").unwrap()), "lần hai phải trúng bộ nhớ đệm");
        // lưu sách (đổi nội dung) → mục cũ tự hết hiệu lực
        lib.save_book(&book("a", "Hai chữ nữa")).unwrap();
        let a2 = cache.get(&lib, "a").unwrap();
        assert_eq!(a2.title, "Hai chữ nữa");
        // xóa → vô hiệu → lỗi, không trả sách cũ
        cache.invalidate("a");
        lib.delete_book("a").unwrap();
        assert!(cache.get(&lib, "a").is_err());
        // chỉ giữ 3 cuốn gần nhất
        for i in 0..5 {
            lib.save_book(&book(&format!("b{i}"), "t")).unwrap();
            cache.get(&lib, &format!("b{i}")).unwrap();
        }
        assert_eq!(cache.items.lock().unwrap().len(), 3);
        let _ = std::fs::remove_dir_all(d);
    }

    fn uuid_like() -> String {
        format!(
            "{:?}-{}",
            std::thread::current().id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        )
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
    }
}
