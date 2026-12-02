//! Sidecar giọng đọc (VieNeu tiếng Việt + Kokoro tiếng Anh) nói HTTP trên localhost (docs/TTS-VieNeu.md §2, docs/TTS-Kokoro.md §2).
//!
//! - Gói dựng sẵn (ưu tiên): thành phần `voice-vieneu` (Python + `vieneu`) do `components::Manager` tải về
//!   `<root>/components/voice-vieneu/` (docs/DISTRIBUTION.md §4.4).
//! - [`setup`]: dự phòng — cài môi trường Python (venv + gói `vieneu`) vào `<root>/vieneu/`, tự tải `uv`.
//! - [`VieneuService`]: khởi động lười / dừng sidecar, gọi HTTP (tổng hợp, danh sách giọng, thêm giọng).

use super::vieneu_uv;
use crate::settings::Settings;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bản `vieneu` đã kiểm chứng; cài đặt luôn ghim đúng bản này.
pub const VIENEU_VERSION: &str = "3.8.5";
/// Mã nguồn sidecar được nhúng vào thư viện và ghi ra đĩa khi cài/khởi động.
pub const SIDECAR_SOURCE: &str = include_str!("../../../../sidecar/voice_server.py");
/// Tần số lấy mẫu BookUp yêu cầu từ sidecar.
pub const SAMPLE_RATE: u32 = 24_000;

/// Thời gian chờ nạp mô hình khi không có tiến triển; đang tải mô hình thì đồng hồ được đặt lại.
const START_TIMEOUT: Duration = Duration::from_secs(180);
/// Id thành phần gói giọng đọc dựng sẵn.
pub const PACK_ID: &str = "voice-vieneu";
/// Id thành phần mô hình Kokoro (tiếng Anh).
pub const KOKORO_ID: &str = "voice-en-kokoro";
/// Bản `kokoro-onnx` ghim khi cài dự phòng (khớp `build_pack.py`).
pub const KOKORO_ONNX_VERSION: &str = "0.6.1";
/// Bản tối thiểu của phụ thuộc gián tiếp để tránh lỗ hổng đã công bố (pip-audit); khớp `build_pack.py` và
/// `sidecar/requirements.txt`. Chỉ áp từ Python 3.11 (pillow 13 bỏ 3.10; đường dự phòng Python hệ thống có thể là 3.10).
pub const SECURITY_FLOORS: &[&str] = &["pillow>=13.0.0; python_version >= '3.11'", "filelock>=4.2.1; python_version >= '3.11'"];

/// Engine của sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Vieneu,
    Kokoro,
}

impl Engine {
    pub fn key(self) -> &'static str {
        match self {
            Engine::Vieneu => "vieneu",
            Engine::Kokoro => "kokoro",
        }
    }
    /// Engine của một id giọng; không tiền tố → VieNeu.
    pub fn of_voice(id: &str) -> Engine {
        match crate::settings::split_voice(id).0 {
            crate::settings::VoiceKind::Kokoro => Engine::Kokoro,
            _ => Engine::Vieneu,
        }
    }
}

/// Lỗi "thiếu thành phần cần tải" — UI dựa vào đây để gợi ý tải đúng lúc.
#[derive(Debug)]
pub struct NeedsComponent {
    pub id: &'static str,
    pub message: String,
}
impl std::fmt::Display for NeedsComponent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for NeedsComponent {}
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn quiet(cmd: &mut Command) -> &mut Command {
    crate::child_env::clean_std(cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceInfo {
    /// Có tiền tố engine: `vieneu:Hải Đăng`, `kokoro:af_heart`.
    pub id: String,
    pub label: String,
    pub custom: bool,
    pub engine: String,
    /// "vi" | "en-us" | "en-gb"
    pub lang: String,
    /// "female" | "male" | ""
    pub gender: String,
    /// Điểm chất lượng của Kokoro (A…F), rỗng nếu không có.
    pub grade: String,
}

/// Trạng thái engine Kokoro (tiếng Anh).
#[derive(Debug, Clone, Serialize, Default)]
pub struct KokoroStatus {
    /// Đã tải thành phần mô hình (hoặc đang dùng server external).
    pub installed: bool,
    pub running: bool,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VieneuStatus {
    /// Managed: đã cài venv + gói. External: luôn true.
    pub installed: bool,
    pub running: bool,
    /// Tiến trình đã chạy nhưng mô hình đang nạp.
    pub loading: bool,
    pub url: Option<String>,
    pub mode: String,
    pub error: Option<String>,
    /// Đang tải mô hình từ Hugging Face: tiến độ 0–1 (sidecar báo qua `/health`).
    pub download_progress: Option<f64>,
    /// `pack` (gói dựng sẵn) | `venv` (cài dự phòng) | `external` | `none`.
    pub source: String,
    pub kokoro: KokoroStatus,
}

// ---------- thư mục & cài đặt ----------

pub fn dir(root: &Path) -> PathBuf {
    root.join("vieneu")
}
fn venv_python(root: &Path) -> PathBuf {
    let v = dir(root).join("venv");
    if cfg!(windows) {
        v.join("Scripts").join("python.exe")
    } else {
        v.join("bin").join("python")
    }
}
fn marker(root: &Path) -> PathBuf {
    dir(root).join("venv").join(".bookup-vieneu-ok")
}
fn sidecar_path(root: &Path) -> PathBuf {
    dir(root).join("voice_server.py")
}

/// Python trong gói dựng sẵn (`<root>/components/voice-vieneu/python/…`), nếu đã tải.
pub fn pack_python(root: &Path) -> Option<PathBuf> {
    let p = root.join("components").join(PACK_ID).join("python");
    let exe = if cfg!(windows) { p.join("python.exe") } else { p.join("bin").join("python3") };
    exe.exists().then_some(exe)
}

/// Thư mục mô hình Kokoro (`<root>/components/voice-en-kokoro`).
pub fn kokoro_dir(root: &Path) -> PathBuf {
    root.join("components").join(KOKORO_ID)
}

/// Đã tải đủ file mô hình Kokoro?
pub fn kokoro_installed(root: &Path) -> bool {
    let d = kokoro_dir(root);
    d.join("voices-v1.0.bin").exists()
        && ["kokoro-v1.0.fp16.onnx", "kokoro-v1.0.int8.onnx", "kokoro-v1.0.onnx"].iter().any(|n| d.join(n).exists())
}

/// Thư mục cache mô hình Hugging Face của BookUp.
pub fn hf_home(root: &Path) -> PathBuf {
    dir(root).join("hf")
}

/// Python dùng để chạy sidecar: `BOOKUP_VIENEU_PYTHON` > gói dựng sẵn > venv dự phòng.
fn managed_python(root: &Path) -> Option<(PathBuf, &'static str)> {
    if let Some(p) = std::env::var_os("BOOKUP_VIENEU_PYTHON") {
        return Some((PathBuf::from(p), "venv"));
    }
    if let Some(p) = pack_python(root) {
        return Some((p, "pack"));
    }
    (venv_python(root).exists() && marker(root).exists()).then(|| (venv_python(root), "venv"))
}

/// Đã cài môi trường managed (gói dựng sẵn, hoặc venv dự phòng cài `vieneu` thành công)?
pub fn is_installed(root: &Path) -> bool {
    managed_python(root).is_some()
}

/// Ghi `voice_server.py` ra đĩa (chỉ khi nội dung khác) và trả về đường dẫn.
pub fn write_sidecar(root: &Path) -> Result<PathBuf> {
    let p = sidecar_path(root);
    std::fs::create_dir_all(dir(root))?;
    if std::fs::read_to_string(&p).map(|s| s != SIDECAR_SOURCE).unwrap_or(true) {
        std::fs::write(&p, SIDECAR_SOURCE).with_context(|| format!("không ghi được {}", p.display()))?;
    }
    Ok(p)
}

/// Cách chạy một Python/uv đã tìm thấy.
#[derive(Debug, Clone)]
enum Tool {
    Uv(PathBuf),
    /// Python hệ thống (chương trình + tham số đứng trước, vd `py -3.12`).
    Python(PathBuf, Vec<String>),
}

fn run_capture(cmd: &mut Command) -> Option<String> {
    let out = quiet(cmd).stdin(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn find_uv() -> Option<PathBuf> {
    if run_capture(Command::new("uv").arg("--version")).is_some() {
        return Some(PathBuf::from("uv"));
    }
    let home = dirs::home_dir()?;
    let p = home.join(".local").join("bin").join(if cfg!(windows) { "uv.exe" } else { "uv" });
    (p.exists() && run_capture(Command::new(&p).arg("--version")).is_some()).then_some(p)
}

/// Python 3.10–3.13 trên hệ thống.
fn find_python() -> Option<(PathBuf, Vec<String>)> {
    let ok = |prog: &Path, pre: &[String]| -> bool {
        let mut c = Command::new(prog);
        c.args(pre).args(["-c", "import sys;print('%d.%d' % sys.version_info[:2])"]);
        run_capture(&mut c)
            .and_then(|v| v.split_once('.').map(|(a, b)| (a.parse::<u32>().ok(), b.parse::<u32>().ok())))
            .map(|(a, b)| a == Some(3) && b.is_some_and(|b| (10..=13).contains(&b)))
            .unwrap_or(false)
    };
    let mut cands: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for v in ["-3.12", "-3.11", "-3.13", "-3.10"] {
        cands.push(("py".into(), vec![v.into()]));
    }
    cands.push(("python".into(), vec![]));
    cands.push(("python3".into(), vec![]));
    if let Some(local) = dirs::data_local_dir() {
        for v in ["Python312", "Python311", "Python313", "Python310"] {
            cands.push((local.join("Programs").join("Python").join(v).join("python.exe"), vec![]));
        }
    }
    cands.into_iter().find(|(p, pre)| (p.components().count() == 1 || p.exists()) && ok(p, pre))
}

/// Chạy một lệnh, đẩy từng dòng stdout/stderr tới `on_line` và vào `setup.log`.
fn run_logged(cmd: &mut Command, on_line: &(impl Fn(&str) + Sync), log: &Mutex<std::fs::File>) -> Result<()> {
    use std::io::Write;
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    quiet(cmd);
    let mut child = cmd.spawn().with_context(|| format!("không chạy được lệnh {:?}", cmd.get_program()))?;
    let emit = |line: &str| {
        let line = line.trim_end();
        if line.is_empty() {
            return;
        }
        on_line(line);
        if let Ok(mut f) = log.lock() {
            let _ = writeln!(f, "{line}");
        }
    };
    std::thread::scope(|sc| {
        let so = child.stdout.take();
        let se = child.stderr.take();
        let emit = &emit;
        if let Some(so) = so {
            sc.spawn(move || BufReader::new(so).lines().map_while(|l| l.ok()).for_each(|l| emit(&l)));
        }
        if let Some(se) = se {
            sc.spawn(move || BufReader::new(se).lines().map_while(|l| l.ok()).for_each(|l| emit(&l)));
        }
    });
    let status = child.wait()?;
    if !status.success() {
        bail!("lệnh {:?} thất bại (mã {})", cmd.get_program(), status.code().map(|c| c.to_string()).unwrap_or("?".into()));
    }
    Ok(())
}

/// Cài môi trường managed (blocking): venv + `pip install vieneu==<bản ghim>`. Gọi lại an toàn.
pub fn setup(root: &Path, on_line: impl Fn(&str) + Sync) -> Result<()> {
    let base = dir(root);
    std::fs::create_dir_all(base.join("voices"))?;
    let log = Mutex::new(std::fs::File::create(base.join("setup.log")).context("không tạo được setup.log")?);
    let on_line = &on_line;
    let started = Instant::now();
    write_sidecar(root)?;

    let tool = if let Some(uv) = find_uv() {
        on_line(&format!("Dùng uv: {}", uv.display()));
        Tool::Uv(uv)
    } else {
        match vieneu_uv::ensure_uv(&base.join("tools"), &on_line) {
            Ok(uv) => Tool::Uv(uv),
            Err(e) => {
                // Không tải được uv (mạng chặn GitHub…): thử Python hệ thống.
                on_line(&format!("Không lấy được uv ({e:#}), thử Python hệ thống…"));
                let (py, pre) = find_python().ok_or_else(|| {
                    anyhow!("Không tải được công cụ cài đặt (uv) và máy không có Python 3.10–3.13. Hãy kiểm tra kết nối mạng rồi bấm Cài lại. Chi tiết: {e:#}")
                })?;
                Tool::Python(py, pre)
            }
        }
    };

    let venv = base.join("venv");
    if venv.exists() {
        on_line("Xóa môi trường cũ…");
        let _ = std::fs::remove_dir_all(&venv);
    }
    let spec = format!("vieneu=={VIENEU_VERSION}");
    let kokoro_spec = format!("kokoro-onnx=={KOKORO_ONNX_VERSION}");
    on_line("Tạo môi trường Python…");
    match &tool {
        Tool::Uv(uv) => {
            run_logged(Command::new(uv).args(["venv", "--python", "3.12"]).arg(&venv), on_line, &log)?;
            on_line(&format!("Cài {spec} (tải vài trăm MB, vài phút)…"));
            run_logged(
                Command::new(uv)
                    .args(["pip", "install", "--python"])
                    .arg(venv_python(root))
                    .arg(&spec)
                    .arg(&kokoro_spec)
                    .args(SECURITY_FLOORS),
                on_line,
                &log,
            )?;
        }
        Tool::Python(py, pre) => {
            run_logged(Command::new(py).args(pre).args(["-m", "venv"]).arg(&venv), on_line, &log)?;
            on_line(&format!("Cài {spec} (tải vài trăm MB, vài phút)…"));
            run_logged(
                Command::new(venv_python(root))
                    .args(["-m", "pip", "install", "--disable-pip-version-check", &spec, &kokoro_spec])
                    .args(SECURITY_FLOORS),
                on_line,
                &log,
            )?;
        }
    }
    on_line("Kiểm tra gói vieneu…");
    run_logged(Command::new(venv_python(root)).args(["-I", "-c", "import vieneu;print('vieneu import OK')"]), on_line, &log)?;
    std::fs::write(marker(root), VIENEU_VERSION)?;
    on_line(&format!("Cài xong sau {:.0} giây. Mô hình sẽ được tải ở lần đọc đầu tiên.", started.elapsed().as_secs_f64()));
    Ok(())
}

// ---------- dịch vụ ----------

struct Running {
    child: Option<Child>,
    base_url: String,
    /// Token Bearer ngẫu nhiên của sidecar do ta khởi động (None với server ngoài).
    token: Option<String>,
    /// Chữ ký cấu hình đã khởi động, để biết khi nào phải khởi động lại.
    sig: String,
}

struct Inner {
    root: PathBuf,
    settings: Mutex<Settings>,
    running: Mutex<Option<Running>>,
    /// Chỉ một luồng khởi động tại một thời điểm.
    start_lock: tokio::sync::Mutex<()>,
    last_error: Mutex<Option<String>>,
    http: reqwest::Client,
}

#[derive(Clone)]
pub struct VieneuService {
    inner: Arc<Inner>,
}

/// Dung lượng ước lượng mô hình sẽ tải (MB), để tính % tiến độ tải mô hình.
pub fn model_size_hint_mb(model: &str) -> u64 {
    if model == "v3nano" {
        282
    } else {
        450
    }
}

fn sig_of(s: &Settings) -> String {
    if s.vieneu_mode == "external" {
        format!("external|{}", s.vieneu_url.trim_end_matches('/'))
    } else {
        format!("managed|{}|{}", s.vieneu_model, s.vieneu_precision)
    }
}

/// Token Bearer 256 bit ngẫu nhiên (SHA-256 của nhiều UUID v4 lấy từ CSPRNG của hệ điều hành), hex.
fn new_token() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for _ in 0..3 {
        h.update(uuid::Uuid::new_v4().as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl VieneuService {
    pub fn new(root: &Path, settings: &Settings) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy() // luôn là localhost / mạng nội bộ
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_default();
        Self {
            inner: Arc::new(Inner {
                root: root.to_path_buf(),
                settings: Mutex::new(settings.clone()),
                running: Mutex::new(None),
                start_lock: tokio::sync::Mutex::new(()),
                last_error: Mutex::new(None),
                http,
            }),
        }
    }

    /// Báo cài đặt mới; đổi mode/model/precision/url thì dừng sidecar cũ (lần dùng sau sẽ khởi động lại).
    pub fn update_settings(&self, s: &Settings) {
        let changed = sig_of(&lock(&self.inner.settings)) != sig_of(s);
        *lock(&self.inner.settings) = s.clone();
        if changed {
            self.shutdown();
        }
    }

    fn settings(&self) -> Settings {
        lock(&self.inner.settings).clone()
    }

    fn auth(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let s = self.settings();
        let key = if s.vieneu_mode == "external" {
            crate::secrets::resolve(crate::secrets::KeyId::Vieneu, &s.vieneu_api_key)
        } else {
            lock(&self.inner.running).as_ref().and_then(|r| r.token.clone())
        };
        match key {
            Some(k) if !k.is_empty() => rb.bearer_auth(k),
            _ => rb,
        }
    }

    fn current_url(&self) -> Option<String> {
        lock(&self.inner.running).as_ref().map(|r| r.base_url.clone())
    }

    /// Sidecar đã chạy mà tiến trình con vẫn sống? (external: coi như còn)
    fn child_alive(&self) -> bool {
        match lock(&self.inner.running).as_mut() {
            Some(r) => match r.child.as_mut() {
                Some(c) => matches!(c.try_wait(), Ok(None)),
                None => true,
            },
            None => false,
        }
    }

    /// `/health`; `engine = Some(e)` còn yêu cầu sidecar bắt đầu nạp engine đó (nạp lười).
    async fn health(&self, url: &str, engine: Option<Engine>) -> Option<serde_json::Value> {
        let q = engine.map(|e| format!("?load={}", e.key())).unwrap_or_default();
        let r = self.auth(self.inner.http.get(format!("{url}/health{q}"))).timeout(Duration::from_secs(3)).send().await.ok()?;
        r.status().is_success().then_some(())?;
        r.json().await.ok()
    }

    pub async fn status(&self) -> VieneuStatus {
        let root = self.inner.root.clone();
        let s = self.settings();
        let external = s.vieneu_mode == "external";
        let mut st = VieneuStatus {
            installed: external || is_installed(&self.inner.root),
            mode: s.vieneu_mode.clone(),
            source: if external { "external" } else { managed_python(&self.inner.root).map(|(_, k)| k).unwrap_or("none") }
                .to_string(),
            error: lock(&self.inner.last_error).clone(),
            kokoro: KokoroStatus { installed: external || kokoro_installed(&root), ..Default::default() },
            ..Default::default()
        };
        let url = if external { Some(s.vieneu_url.trim_end_matches('/').to_string()) } else { self.current_url() };
        if let Some(url) = url {
            if external || self.child_alive() {
                match self.health(&url, None).await {
                    Some(h) => {
                        st.url = Some(url);
                        let (vs, vp, _) = engine_state(&h, Engine::Vieneu);
                        match vs.as_str() {
                            "ok" => st.running = true,
                            "loading" => st.loading = true,
                            "downloading" => {
                                st.loading = true;
                                st.download_progress = vp;
                            }
                            _ => {}
                        }
                        let (ks, _, ke) = engine_state(&h, Engine::Kokoro);
                        st.kokoro.running = ks == "ok";
                        st.kokoro.loading = ks == "loading";
                        st.kokoro.error = ke;
                    }
                    None if external => {
                        st.error.get_or_insert_with(|| format!("Không kết nối được {url}"));
                    }
                    None => {}
                }
            }
        }
        st
    }

    /// Bảo đảm sidecar và engine VieNeu sẵn sàng (khởi động lười) và trả về URL gốc.
    pub async fn ensure_running(&self) -> Result<String> {
        self.ensure_engine(Engine::Vieneu).await
    }

    /// Bảo đảm sidecar chạy và `engine` đã nạp xong; trả về URL gốc.
    pub async fn ensure_engine(&self, engine: Engine) -> Result<String> {
        let _guard = self.inner.start_lock.lock().await;
        let r = self.start_locked(engine).await;
        match &r {
            Ok(_) => *lock(&self.inner.last_error) = None,
            Err(e) => *lock(&self.inner.last_error) = Some(format!("{e:#}")),
        }
        r
    }

    async fn start_locked(&self, engine: Engine) -> Result<String> {
        let s = self.settings();
        let sig = sig_of(&s);
        if s.vieneu_mode == "external" {
            let url = s.vieneu_url.trim_end_matches('/').to_string();
            if url.is_empty() {
                bail!("Chưa nhập URL server VieNeu (Cài đặt › Sách nói).");
            }
            match self.health(&url, Some(engine)).await {
                Some(_) => {
                    *lock(&self.inner.running) = Some(Running { child: None, base_url: url.clone(), token: None, sig });
                    return self.wait_ready_with(&url, engine, &|_| {}).await;
                }
                None => bail!("Không kết nối được server VieNeu tại {url}. Hãy kiểm tra server đang chạy."),
            }
        }
        // Managed: đã chạy đúng cấu hình và còn sống?
        if engine == Engine::Kokoro && !kokoro_installed(&self.inner.root) && std::env::var_os("BOOKUP_VIENEU_FAKE").is_none() {
            return Err(kokoro_missing().into());
        }
        let reuse = {
            let g = lock(&self.inner.running);
            g.as_ref().filter(|r| r.sig == sig).map(|r| r.base_url.clone())
        };
        if let Some(url) = reuse {
            if self.child_alive() {
                if let Some(h) = self.health(&url, Some(engine)).await {
                    if engine_state(&h, engine).0 == "ok" {
                        return Ok(url);
                    }
                }
                return self.wait_ready_with(&url, engine, &|_| {}).await;
            }
        }
        self.shutdown();
        if !is_installed(&self.inner.root) {
            return Err(NeedsComponent {
                id: PACK_ID,
                message: "Gói giọng đọc chưa được cài. Hãy cài trong Cài đặt › Sách nói.".into(),
            }
            .into());
        }
        let url = self.spawn(&s)?;
        self.wait_ready_with(&url, engine, &|_| {}).await
    }

    fn spawn(&self, s: &Settings) -> Result<String> {
        let root = &self.inner.root;
        let script = write_sidecar(root)?;
        let voices = dir(root).join("voices");
        std::fs::create_dir_all(&voices)?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let log = std::fs::File::create(dir(root).join("server.log")).context("không tạo được server.log")?;
        let python = managed_python(root).map(|(p, _)| p).unwrap_or_else(|| venv_python(root));
        let mut cmd = Command::new(python);
        cmd.arg("-u")
            .arg(&script)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--mode", &s.vieneu_model, "--precision", &s.vieneu_precision])
            .args(["--size-hint-mb", &model_size_hint_mb(&s.vieneu_model).to_string()])
            .arg("--voices-dir")
            .arg(&voices)
            .arg("--kokoro-dir")
            .arg(kokoro_dir(root))
            .args(["--parent-pid", &std::process::id().to_string()]);
        if std::env::var_os("BOOKUP_VIENEU_FAKE").is_some() {
            cmd.arg("--fake");
        }
        let token = new_token();
        cmd.env("BOOKUP_SIDECAR_TOKEN", &token) // qua biến môi trường, không qua tham số dòng lệnh
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .env("HF_HUB_DISABLE_SYMLINKS_WARNING", "1")
            .env("HF_HOME", hf_home(root));
        cmd.stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
        quiet(&mut cmd);
        let child = cmd.spawn().context("không khởi động được sidecar VieNeu")?;
        let url = format!("http://127.0.0.1:{port}");
        *lock(&self.inner.running) =
            Some(Running { child: Some(child), base_url: url.clone(), token: Some(token), sig: sig_of(s) });
        Ok(url)
    }

    fn server_log_tail(&self) -> String {
        let p = dir(&self.inner.root).join("server.log");
        let t = std::fs::read_to_string(p).unwrap_or_default();
        let lines: Vec<&str> = t.lines().rev().take(8).collect();
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    }

    /// Chờ sidecar sẵn sàng; `on_progress` nhận tiến độ tải mô hình (0–1) khi có. Đồng hồ chờ được đặt lại
    /// mỗi khi tiến độ tải tăng, nên mô hình lớn trên mạng chậm không bị coi là treo.
    async fn wait_ready_with(&self, url: &str, engine: Engine, on_progress: &(dyn Fn(f64) + Sync)) -> Result<String> {
        let mut t0 = Instant::now();
        let mut last_p = -1.0f64;
        loop {
            if !self.child_alive() {
                let tail = self.server_log_tail();
                self.shutdown();
                bail!("Sidecar VieNeu đã dừng đột ngột.\n{tail}");
            }
            if let Some(h) = self.health(url, Some(engine)).await {
                let (state, progress, error) = engine_state(&h, engine);
                match state.as_str() {
                    "ok" => return Ok(url.to_string()),
                    "not_installed" if engine == Engine::Kokoro => return Err(kokoro_missing().into()),
                    "error" => {
                        let msg = error.unwrap_or_else(|| "không rõ".into());
                        self.shutdown();
                        bail!("Không nạp được mô hình {}: {msg}", if engine == Engine::Kokoro { "Kokoro" } else { "VieNeu" });
                    }
                    "downloading" => {
                        let p = progress.unwrap_or(0.0);
                        if p > last_p {
                            last_p = p;
                            t0 = Instant::now();
                        }
                        on_progress(p);
                    }
                    _ => {}
                }
            }
            if t0.elapsed() > START_TIMEOUT {
                self.shutdown();
                bail!(
                    "Hết thời gian chờ giọng đọc nạp mô hình ({} giây). Xem {}",
                    START_TIMEOUT.as_secs(),
                    dir(&self.inner.root).join("server.log").display()
                );
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Khởi động sidecar và chờ mô hình tải/nạp xong, báo tiến độ tải mô hình (0–1). Dùng ngay sau khi cài gói giọng.
    pub async fn warm_up(&self, on_progress: &(dyn Fn(f64) + Sync)) -> Result<()> {
        let _guard = self.inner.start_lock.lock().await;
        let r = async {
            if !is_installed(&self.inner.root) {
                bail!("VieNeu chưa được cài.");
            }
            let s = self.settings();
            if s.vieneu_mode == "external" {
                return Ok(());
            }
            self.shutdown();
            let url = self.spawn(&s)?;
            self.wait_ready_with(&url, Engine::Vieneu, on_progress).await.map(|_| ())
        }
        .await;
        match &r {
            Ok(_) => *lock(&self.inner.last_error) = None,
            Err(e) => *lock(&self.inner.last_error) = Some(format!("{e:#}")),
        }
        r
    }

    /// Dừng sidecar (nếu có). An toàn khi gọi nhiều lần; dùng được từ luồng đồng bộ.
    pub fn shutdown(&self) {
        if let Some(mut r) = lock(&self.inner.running).take() {
            if let Some(mut c) = r.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }

    /// Gọi `f(url)`; nếu lỗi kết nối và sidecar managed đã chết thì khởi động lại một lần rồi thử lại.
    async fn with_retry<T, F, Fut>(&self, engine: Engine, f: F) -> Result<T>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<T, CallError>>,
    {
        let url = self.ensure_engine(engine).await?;
        match f(url).await {
            Ok(v) => Ok(v),
            Err(CallError::Server(e)) => Err(e),
            Err(CallError::Connect(e)) => {
                if self.settings().vieneu_mode == "external" {
                    return Err(e);
                }
                self.shutdown();
                let url = self.ensure_engine(engine).await.map_err(|e2| anyhow!("{e:#}; khởi động lại cũng lỗi: {e2:#}"))?;
                f(url).await.map_err(CallError::into_inner)
            }
        }
    }

    fn cache_path(&self) -> PathBuf {
        dir(&self.inner.root).join("voices-cache.json")
    }

    /// Danh sách giọng VieNeu lần gần nhất lấy được cho model hiện tại (đọc từ đĩa, không khởi động sidecar).
    /// Dùng cho màn Cài đặt để không phải nạp mô hình chỉ để xem danh sách.
    pub fn cached_voices(&self) -> Vec<VoiceInfo> {
        let model = self.settings().vieneu_model;
        let Ok(t) = std::fs::read_to_string(self.cache_path()) else { return Vec::new() };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { return Vec::new() };
        if v.get("model").and_then(|m| m.as_str()) != Some(model.as_str()) {
            return Vec::new();
        }
        v.get("voices").map(|x| parse_voices(&x.to_string()).unwrap_or_default()).unwrap_or_default()
    }

    /// Lấy danh sách giọng VieNeu từ sidecar (khởi động nếu cần) và ghi cache.
    pub async fn voices(&self) -> Result<Vec<VoiceInfo>> {
        let list = self.fetch_voices(Engine::Vieneu).await?;
        if self.settings().vieneu_mode != "external" {
            let doc = serde_json::json!({ "model": self.settings().vieneu_model, "voices": list });
            let _ = std::fs::create_dir_all(dir(&self.inner.root));
            let _ = std::fs::write(self.cache_path(), doc.to_string());
        }
        Ok(list)
    }

    /// Danh sách giọng của một engine, hỏi thẳng sidecar.
    pub async fn fetch_voices(&self, engine: Engine) -> Result<Vec<VoiceInfo>> {
        self.with_retry(engine, |url| async move {
            let r = self
                .auth(self.inner.http.get(format!("{url}/v1/voices?engine={}", engine.key())))
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(CallError::from_reqwest)?;
            let status = r.status();
            let body = r.text().await.map_err(CallError::from_reqwest)?;
            if !status.is_success() {
                return Err(CallError::Server(anyhow!("giọng đọc /v1/voices: {}", error_message(status, &body))));
            }
            parse_voices(&body).map_err(CallError::Server)
        })
        .await
    }

    /// Tổng hợp một đoạn → (PCM s16le mono, tần số lấy mẫu).
    pub async fn synthesize_pcm(&self, text: &str, voice: &str, speed: f32) -> Result<(Vec<u8>, u32)> {
        let body = serde_json::json!({
            "input": text, "voice": voice, "response_format": "pcm", "sample_rate": SAMPLE_RATE, "speed": speed,
        });
        self.with_retry(Engine::of_voice(voice), |url| {
            let body = body.clone();
            async move {
                let r = self
                    .auth(self.inner.http.post(format!("{url}/v1/audio/speech")))
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
                    .send()
                    .await
                    .map_err(CallError::from_reqwest)?;
                let status = r.status();
                let rate = r
                    .headers()
                    .get("X-Sample-Rate")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(SAMPLE_RATE);
                let bytes = r.bytes().await.map_err(CallError::from_reqwest)?;
                if !status.is_success() {
                    return Err(CallError::Server(anyhow!(
                        "Giọng đọc: {}",
                        error_message(status, &String::from_utf8_lossy(&bytes))
                    )));
                }
                if bytes.len() < 2 {
                    return Err(CallError::Server(anyhow!("VieNeu không trả về âm thanh")));
                }
                Ok((bytes.to_vec(), rate))
            }
        })
        .await
    }

    /// Nhân bản giọng từ file audio mẫu (managed lưu vào `voices/`).
    pub async fn add_voice(&self, name: &str, audio_path: &Path) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Hãy đặt tên cho giọng.");
        }
        let data = std::fs::read(audio_path).with_context(|| format!("không đọc được {}", audio_path.display()))?;
        let file_name = audio_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "mau.wav".into());
        self.with_retry(Engine::Vieneu, |url| {
            let (data, file_name, name) = (data.clone(), file_name.clone(), name.to_string());
            async move {
                let form = reqwest::multipart::Form::new()
                    .text("name", name)
                    .part("file", reqwest::multipart::Part::bytes(data).file_name(file_name));
                let r = self
                    .auth(self.inner.http.post(format!("{url}/v1/voices")))
                    .multipart(form)
                    .timeout(Duration::from_secs(120))
                    .send()
                    .await
                    .map_err(CallError::from_reqwest)?;
                let status = r.status();
                let body = r.text().await.map_err(CallError::from_reqwest)?;
                if !status.is_success() {
                    return Err(CallError::Server(anyhow!("Thêm giọng thất bại: {}", error_message(status, &body))));
                }
                Ok(())
            }
        })
        .await
    }
}

enum CallError {
    /// Không kết nối được (sidecar có thể đã chết).
    Connect(anyhow::Error),
    /// Server trả lỗi rõ ràng.
    Server(anyhow::Error),
}
impl CallError {
    fn from_reqwest(e: reqwest::Error) -> Self {
        if e.is_connect() || e.is_request() && !e.is_timeout() {
            CallError::Connect(anyhow!("không kết nối được sidecar VieNeu: {e}"))
        } else if e.is_timeout() {
            CallError::Server(anyhow!("VieNeu phản hồi quá lâu"))
        } else {
            CallError::Server(anyhow!("lỗi HTTP VieNeu: {e}"))
        }
    }
    fn into_inner(self) -> anyhow::Error {
        match self {
            CallError::Connect(e) | CallError::Server(e) => e,
        }
    }
}

fn kokoro_missing() -> NeedsComponent {
    NeedsComponent {
        id: KOKORO_ID,
        message: "Chưa có giọng tiếng Anh (Kokoro). Hãy tải thành phần «Giọng tiếng Anh» (~190 MB).".into(),
    }
}

/// Trạng thái một engine trong phản hồi `/health`: (status, progress, error). Server cũ không có `engines`
/// thì trường gốc chính là VieNeu.
fn engine_state(h: &serde_json::Value, engine: Engine) -> (String, Option<f64>, Option<String>) {
    let node = match h.get("engines").and_then(|e| e.get(engine.key())) {
        Some(n) => n,
        None if engine == Engine::Vieneu => h,
        None => return ("not_installed".into(), None, None),
    };
    (
        node.get("status").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        node.get("progress").and_then(|v| v.as_f64()),
        node.get("error").and_then(|v| v.as_str()).map(str::to_string),
    )
}

/// Lấy thông điệp lỗi từ JSON kiểu OpenAI `{"error":{"message":...}}`, nếu không thì dùng nguyên văn.
pub fn error_message(status: reqwest::StatusCode, body: &str) -> String {
    let msg = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.get("detail"))
                .or_else(|| v.get("error"))
                .and_then(|m| m.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    format!("{status} {msg}")
}

/// Parse `/v1/voices`: `{"voices":[{"id","label","custom"}]}`; chấp nhận thêm `data`, `name`, và mảng trần.
pub fn parse_voices(body: &str) -> Result<Vec<VoiceInfo>> {
    let v: serde_json::Value = serde_json::from_str(body).context("danh sách giọng không phải JSON")?;
    let arr = v
        .get("voices")
        .or_else(|| v.get("data"))
        .and_then(|a| a.as_array())
        .or_else(|| v.as_array())
        .ok_or_else(|| anyhow!("danh sách giọng sai định dạng"))?;
    let mut out = Vec::new();
    for item in arr {
        let get = |k: &str| item.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let (id, label, custom) = if let Some(s) = item.as_str() {
            (s.to_string(), s.to_string(), false)
        } else {
            let id = item.get("id").or_else(|| item.get("name")).and_then(|x| x.as_str());
            let Some(id) = id else { continue };
            let label = item.get("label").or_else(|| item.get("name")).and_then(|x| x.as_str()).unwrap_or(id);
            (id.to_string(), label.to_string(), item.get("custom").and_then(|x| x.as_bool()).unwrap_or(false))
        };
        // Id không tiền tố (server cũ, cache cũ) là giọng VieNeu.
        let (kind, _) = crate::settings::split_voice(&id);
        let (engine, id) = match kind {
            crate::settings::VoiceKind::Kokoro => ("kokoro", id),
            crate::settings::VoiceKind::Vieneu => ("vieneu", id),
            crate::settings::VoiceKind::Plain => ("vieneu", format!("vieneu:{id}")),
        };
        let lang = match get("lang") {
            l if !l.is_empty() => l,
            _ => if engine == "kokoro" { "en-us" } else { "vi" }.to_string(),
        };
        out.push(VoiceInfo { id, label, custom, engine: engine.into(), lang, gender: get("gender"), grade: get("grade") });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn token_sidecar_du_dai_va_khong_lap() {
        let (a, b) = (super::new_token(), super::new_token());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }

    use super::*;

    #[test]
    fn parse_voices_cac_dang() {
        let a = parse_voices(r#"{"voices":[{"id":"Hải Đăng","label":"Hải Đăng (Nam, Bắc)","custom":false},{"id":"toi","label":"toi","custom":true}]}"#).unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].id, "vieneu:Hải Đăng");
        assert_eq!(a[0].engine, "vieneu");
        let k = parse_voices(r#"{"voices":[{"id":"kokoro:af_heart","label":"Heart","engine":"kokoro","lang":"en-us","gender":"female","grade":"A"}]}"#).unwrap();
        assert_eq!((k[0].engine.as_str(), k[0].grade.as_str(), k[0].gender.as_str()), ("kokoro", "A", "female"));
        assert!(a[1].custom);
        let b = parse_voices(r#"{"data":[{"name":"x"}]}"#).unwrap();
        assert_eq!(b[0].label, "x");
        let c = parse_voices(r#"["a","b"]"#).unwrap();
        assert_eq!(c.len(), 2);
        assert!(parse_voices("khong phai json").is_err());
        assert!(parse_voices(r#"{"x":1}"#).is_err());
    }

    #[test]
    fn thong_diep_loi_kieu_openai() {
        let m = error_message(reqwest::StatusCode::BAD_REQUEST, r#"{"error":{"message":"thiếu input"}}"#);
        assert!(m.contains("thiếu input"), "{m}");
        let m = error_message(reqwest::StatusCode::INTERNAL_SERVER_ERROR, "boom");
        assert!(m.contains("boom"));
    }

    #[test]
    fn chu_ky_cau_hinh() {
        let mut s = Settings::default();
        let a = sig_of(&s);
        s.vieneu_model = "v3nano".into();
        assert_ne!(a, sig_of(&s));
        s.vieneu_mode = "external".into();
        assert!(sig_of(&s).starts_with("external|"));
    }
}
