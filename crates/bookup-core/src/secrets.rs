//! Khóa API nằm trong kho mật khẩu của hệ điều hành (Windows Credential Manager, macOS Keychain,
//! Secret Service trên Linux), không nằm trong `settings.json` (docs/DESIGN.md §9.2).
//!
//! Thứ tự tra khóa: biến môi trường `BOOKUP_<TÊN>_API_KEY` → kho hệ điều hành → giá trị dự phòng trong file
//! (chỉ có khi kho không khả dụng). Kho không khả dụng không bao giờ làm app lỗi: rơi về lưu trong file và báo ở UI.

use crate::settings::Settings;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tên dịch vụ trong kho mật khẩu.
pub const SERVICE: &str = "BookUp";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyId {
    Claude,
    OpenAi,
    Gemini,
    /// Khóa Bearer của server VieNeu bên ngoài (chế độ `external`).
    Vieneu,
}

impl KeyId {
    pub const ALL: [KeyId; 4] = [KeyId::Claude, KeyId::OpenAi, KeyId::Gemini, KeyId::Vieneu];

    /// Tên mục trong kho (và tên trường cũ trong settings.json).
    pub fn entry(self) -> &'static str {
        match self {
            KeyId::Claude => "claude_api_key",
            KeyId::OpenAi => "openai_api_key",
            KeyId::Gemini => "gemini_api_key",
            KeyId::Vieneu => "vieneu_api_key",
        }
    }

    pub fn env_var(self) -> &'static str {
        match self {
            KeyId::Claude => "BOOKUP_CLAUDE_API_KEY",
            KeyId::OpenAi => "BOOKUP_OPENAI_API_KEY",
            KeyId::Gemini => "BOOKUP_GEMINI_API_KEY",
            KeyId::Vieneu => "BOOKUP_VIENEU_API_KEY",
        }
    }

    pub fn parse(name: &str) -> Option<KeyId> {
        KeyId::ALL.into_iter().find(|k| k.entry() == name || k.entry().trim_end_matches("_api_key") == name)
    }
}

/// Khóa nằm ở đâu (cho UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Storage {
    /// Kho mật khẩu của hệ điều hành.
    Keyring,
    /// Dự phòng: trong settings.json, không mã hóa.
    File,
    /// Biến môi trường (chỉ đọc).
    Env,
}

/// Trạng thái một khóa gửi lên UI: không bao giờ chứa khóa đầy đủ.
#[derive(Debug, Clone, Serialize)]
pub struct KeyStatus {
    pub saved: bool,
    /// "••••1234" (4 ký tự cuối) khi đã lưu.
    pub hint: String,
    pub storage: Option<Storage>,
}

pub fn hint(key: &str) -> String {
    let t: Vec<char> = key.trim().chars().collect();
    let tail: String = t[t.len().saturating_sub(4)..].iter().collect();
    if t.len() <= 8 {
        "••••".to_string() // khóa quá ngắn: không lộ ký tự nào
    } else {
        format!("••••{tail}")
    }
}

// ---------- backend ----------

static MEMORY_MODE: AtomicBool = AtomicBool::new(false);
static MEMORY: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Chỉ cho test: dùng kho giả trong bộ nhớ thay vì kho hệ điều hành.
#[doc(hidden)]
pub fn use_memory_backend() {
    MEMORY_MODE.store(true, Ordering::SeqCst);
}

fn mem() -> std::sync::MutexGuard<'static, Vec<(String, String)>> {
    MEMORY.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())
}

/// Chạy thao tác kho mật khẩu ngoài runtime tokio. Trên Linux, keyring dùng zbus bản đồng bộ, tự `block_on` một
/// runtime riêng → panic "Cannot start a runtime from within a runtime" nếu gọi từ trong tác vụ async
/// (lệnh Tauri async, dịch, VieNeu). Đang ở trong runtime thì chạy trên một luồng thường riêng.
fn off_runtime<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::scope(|s| s.spawn(f).join().expect("luồng kho mật khẩu bị panic"))
    } else {
        f()
    }
}

/// Đọc từ kho. `Ok(None)` = không có mục; `Err` = kho không khả dụng.
fn store_get(name: &str) -> Result<Option<String>, String> {
    if MEMORY_MODE.load(Ordering::SeqCst) {
        return Ok(mem().iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()));
    }
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        match off_runtime(|| entry(name).map(|e| e.get_password()))? {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = name;
        Err("hệ điều hành này không có kho mật khẩu".into())
    }
}

fn store_set(name: &str, value: &str) -> Result<(), String> {
    if MEMORY_MODE.load(Ordering::SeqCst) {
        let mut m = mem();
        m.retain(|(k, _)| k != name);
        m.push((name.to_string(), value.to_string()));
        return Ok(());
    }
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        off_runtime(|| entry(name).map(|e| e.set_password(value)))?.map_err(|e| e.to_string())?;
        // Đọc lại để chắc chắn kho thật sự giữ được khóa (một số kho ghi "thành công" rồi mất).
        match store_get(name)? {
            Some(v) if v == value => Ok(()),
            _ => Err("kho mật khẩu không giữ lại giá trị vừa ghi".into()),
        }
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (name, value);
        Err("hệ điều hành này không có kho mật khẩu".into())
    }
}

pub(crate) fn store_delete(name: &str) -> Result<(), String> {
    if MEMORY_MODE.load(Ordering::SeqCst) {
        mem().retain(|(k, _)| k != name);
        return Ok(());
    }
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        match off_runtime(|| entry(name).map(|e| e.delete_credential()))? {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = name;
        Ok(())
    }
}

// ---------- API ----------

fn env_key(id: KeyId) -> Option<String> {
    std::env::var(id.env_var()).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Khóa dùng để gọi API: biến môi trường → kho → `file_value` (dự phòng).
pub fn resolve(id: KeyId, file_value: &str) -> Option<String> {
    if let Some(v) = env_key(id) {
        return Some(v);
    }
    if let Ok(Some(v)) = store_get(id.entry()) {
        if !v.trim().is_empty() {
            return Some(v.trim().to_string());
        }
    }
    Some(file_value.trim().to_string()).filter(|v| !v.is_empty())
}

/// Trạng thái để hiển thị (không lộ khóa).
pub fn status(id: KeyId, file_value: &str) -> KeyStatus {
    if let Some(v) = env_key(id) {
        return KeyStatus { saved: true, hint: hint(&v), storage: Some(Storage::Env) };
    }
    if let Ok(Some(v)) = store_get(id.entry()) {
        if !v.trim().is_empty() {
            return KeyStatus { saved: true, hint: hint(&v), storage: Some(Storage::Keyring) };
        }
    }
    if !file_value.trim().is_empty() {
        return KeyStatus { saved: true, hint: hint(file_value), storage: Some(Storage::File) };
    }
    KeyStatus { saved: false, hint: String::new(), storage: None }
}

/// Lưu khóa mới. Ưu tiên kho hệ điều hành; nếu không được thì đặt vào `settings` (dự phòng, trả `Storage::File`).
/// Người gọi phải lưu `settings` ra đĩa khi kết quả là `File`.
pub fn save(id: KeyId, value: &str, settings: &mut Settings) -> Storage {
    let value = value.trim();
    match store_set(id.entry(), value) {
        Ok(()) => {
            *settings.key_field(id) = String::new();
            Storage::Keyring
        }
        Err(e) => {
            eprintln!("BookUp: kho mật khẩu không khả dụng ({e}); lưu khóa trong file cài đặt.");
            *settings.key_field(id) = value.to_string();
            Storage::File
        }
    }
}

/// Xóa khóa ở mọi nơi (kho + file).
pub fn delete(id: KeyId, settings: &mut Settings) {
    if let Err(e) = store_delete(id.entry()) {
        eprintln!("BookUp: không xóa được khóa khỏi kho mật khẩu: {e}");
    }
    settings.key_field(id).clear();
}

/// Di trú: khóa còn nằm trong settings (bản cũ) → chuyển vào kho rồi xóa khỏi `settings`.
/// Khóa chỉ bị xóa khỏi `settings` sau khi kho đã xác nhận giữ được (đọc lại khớp), nên không bao giờ mất khóa.
/// Trả `true` nếu `settings` đã thay đổi (người gọi ghi lại file).
pub fn migrate(settings: &mut Settings) -> bool {
    let mut changed = false;
    for id in KeyId::ALL {
        let v = settings.key_field(id).trim().to_string();
        if v.is_empty() {
            continue;
        }
        // Đã có khóa khác trong kho (người dùng đã thay): không ghi đè, chỉ bỏ bản cũ trong file.
        if matches!(store_get(id.entry()), Ok(Some(ref s)) if !s.is_empty() && *s != v) {
            settings.key_field(id).clear();
            changed = true;
            continue;
        }
        if store_set(id.entry(), &v).is_ok() {
            settings.key_field(id).clear();
            changed = true;
        }
    }
    changed
}

// ---------- mật khẩu SMTP (Send to Kindle) ----------

/// Tên mục mật khẩu SMTP trong kho.
const SMTP_PASSWORD: &str = "smtp_password";

/// Mật khẩu SMTP đã lưu (chỉ trong kho hệ điều hành; không có dự phòng trong file).
pub fn smtp_password() -> Option<String> {
    store_get(SMTP_PASSWORD).ok().flatten().filter(|v| !v.is_empty())
}

pub fn smtp_password_saved() -> bool {
    smtp_password().is_some()
}

/// Lưu mật khẩu SMTP vào kho. Khác khóa API: kho không khả dụng thì báo lỗi chứ KHÔNG rơi về settings.json.
pub fn save_smtp_password(value: &str) -> Result<(), String> {
    let v = value.trim();
    if v.is_empty() {
        return Err("Mật khẩu trống.".into());
    }
    store_set(SMTP_PASSWORD, v).map_err(|e| {
        eprintln!("BookUp: kho mật khẩu không khả dụng khi lưu mật khẩu email ({e}).");
        "Kho mật khẩu của hệ điều hành không khả dụng nên BookUp không lưu mật khẩu email (không bao giờ ghi vào file cài đặt)."
            .to_string()
    })
}

pub fn delete_smtp_password() -> Result<(), String> {
    store_delete(SMTP_PASSWORD)
}

#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use_memory_backend();
    L.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_khong_lo_khoa() {
        assert_eq!(hint("sk-ant-abcdefgh1234"), "••••1234");
        assert_eq!(hint("short"), "••••");
        assert_eq!(hint(""), "••••");
    }

    #[test]
    fn mat_khau_smtp_chi_nam_trong_kho_khong_vao_settings() {
        let _g = test_lock();
        delete_smtp_password().unwrap();
        assert!(!smtp_password_saved());
        assert!(save_smtp_password("   ").is_err());
        save_smtp_password(" abcd efgh ijkl mnop ").unwrap();
        assert_eq!(smtp_password().as_deref(), Some("abcd efgh ijkl mnop"));
        let mut s = Settings::default();
        s.kindle.kindle_email = "a@kindle.com".into();
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("abcd efgh"), "mật khẩu lọt vào settings.json");
        assert!(json.contains("a@kindle.com"));
        delete_smtp_password().unwrap();
        assert!(smtp_password().is_none());
    }

    #[test]
    fn di_tru_chuyen_vao_kho_va_xoa_khoi_settings() {
        let _g = test_lock();
        store_delete("claude_api_key").unwrap();
        store_delete("gemini_api_key").unwrap();
        let mut s = Settings { claude_api_key: "sk-ant-fake-0001".into(), ..Settings::default() };
        assert!(migrate(&mut s));
        assert!(s.claude_api_key.is_empty());
        assert_eq!(store_get("claude_api_key").unwrap().as_deref(), Some("sk-ant-fake-0001"));
        assert_eq!(resolve(KeyId::Claude, &s.claude_api_key).as_deref(), Some("sk-ant-fake-0001"));
        assert!(!migrate(&mut s)); // chạy lại: không đổi gì
        let st = status(KeyId::Claude, "");
        assert!(st.saved && st.storage == Some(Storage::Keyring));
        assert!(!status(KeyId::Gemini, "").saved);
    }

    #[test]
    fn load_settings_di_tru_khoa_va_ghi_lai_file_khong_con_khoa() {
        let _g = test_lock();
        store_delete("gemini_api_key").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), r#"{"translator":"gemini","gemini_api_key":"AIza-file-key-4321"}"#)
            .unwrap();
        let lib = crate::library::Library::open(dir.path().to_path_buf()).unwrap();
        let s = lib.load_settings();
        assert!(s.gemini_api_key.is_empty());
        let file = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(!file.contains("AIza-file-key-4321") && !file.contains("gemini_api_key"), "{file}");
        assert_eq!(s.translator, "gemini");
        assert_eq!(resolve(KeyId::Gemini, "").as_deref(), Some("AIza-file-key-4321"));
        // UI không nhận khóa nào.
        assert!(s.redacted().gemini_api_key.is_empty());
    }

    #[test]
    fn khoa_vieneu_di_tru_vao_kho() {
        let _g = test_lock();
        use_memory_backend();
        store_delete("vieneu_api_key").unwrap();
        let mut s = Settings { vieneu_api_key: "vn-secret-123456".into(), ..Settings::default() };
        assert!(migrate(&mut s));
        assert!(s.vieneu_api_key.is_empty());
        assert_eq!(store_get("vieneu_api_key").unwrap().as_deref(), Some("vn-secret-123456"));
        assert_eq!(resolve(KeyId::Vieneu, &s.vieneu_api_key).as_deref(), Some("vn-secret-123456"));
        assert!(s.redacted().vieneu_api_key.is_empty());
        store_delete("vieneu_api_key").unwrap();
    }

    #[test]
    fn luu_thay_xoa() {
        let _g = test_lock();
        let mut s = Settings::default();
        assert_eq!(save(KeyId::Gemini, "  AIza-test-key-9999 ", &mut s), Storage::Keyring);
        assert_eq!(resolve(KeyId::Gemini, "").as_deref(), Some("AIza-test-key-9999"));
        delete(KeyId::Gemini, &mut s);
        assert_eq!(resolve(KeyId::Gemini, ""), None);
    }

    #[test]
    fn khoa_cu_trong_file_van_dung_duoc_khi_chua_di_tru() {
        let _g = test_lock();
        store_delete("openai_api_key").unwrap();
        assert_eq!(resolve(KeyId::OpenAi, "sk-file").as_deref(), Some("sk-file"));
        assert_eq!(status(KeyId::OpenAi, "sk-file-12345").storage, Some(Storage::File));
    }
}
