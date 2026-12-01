//! Thành phần tải thêm (docs/DISTRIBUTION.md §4.2–4.3): manifest có chữ ký, tải có resume,
//! kiểm sha256, giải nén `tar.zst` atomic, `installed.json`, gỡ.
//!
//! Bố cục trên đĩa (`<root>` = thư mục dữ liệu BookUp):
//! ```text
//! <root>/components/installed.json
//! <root>/components/<id>/…            thành phần đã cài (vd ocr-latin/text-detection.rten)
//! <root>/components/.staging/…        file .part và thư mục giải nén dở (cùng ổ đĩa để đổi tên atomic)
//! <root>/components/manifest-cache.json   manifest đã xác minh lần gần nhất (xem danh sách khi offline)
//! ```
//!
//! Chữ ký: định dạng minisign (cùng loại với khóa updater của Tauri). `components.json.sig` là chữ ký
//! tách rời của `components.json`; khóa công khai nhúng trong app (`components.pub`).
//!
//! Chế độ dev: đặt `BOOKUP_COMPONENTS_DIR=<thư mục>` → đọc `components.json` và gói từ thư mục đó
//! (không cần mạng, **bỏ qua chữ ký** nhưng vẫn kiểm sha256). `BOOKUP_COMPONENTS_URL` đổi URL manifest.
//! Cả hai chỉ có hiệu lực ở bản debug/test; bản phát hành bỏ qua.

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Khóa công khai minisign (cùng cặp khóa với updater của Tauri).
pub const EMBEDDED_PUBKEY: &str = include_str!("components.pub");
/// URL manifest mặc định (asset của Release `components`).
pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/khanhnv2901/bookup-release/releases/download/components/components.json";

const CANCELLED: &str = "Đã hủy tải.";

// ---------- manifest ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub components: Vec<ComponentDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentDef {
    pub id: String,
    pub version: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    /// Khóa: `windows-x86_64`, `macos-aarch64`, `linux-x86_64`… hoặc `any` (gói không phụ thuộc nền tảng).
    pub platforms: BTreeMap<String, PackageDef>,
    /// Lượng tải thêm sau khi cài (mô hình AI…), chỉ để hiển thị ước lượng.
    #[serde(default)]
    pub extra_download_mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageDef {
    /// Một URL; hoặc `urls` (mirror, thử lần lượt). Chấp nhận cả đường dẫn file cục bộ ở chế độ dev.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub urls: Vec<String>,
    pub size: u64,
    pub sha256: String,
}

impl PackageDef {
    pub fn all_urls(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for u in self.url.iter().chain(self.urls.iter()) {
            if !v.contains(u) {
                v.push(u.clone());
            }
        }
        v
    }
}

impl ComponentDef {
    pub fn package(&self, platform: &str) -> Option<&PackageDef> {
        self.platforms.get(platform).or_else(|| self.platforms.get("any"))
    }
}

/// Khóa nền tảng hiện tại, ví dụ `windows-x86_64`.
pub fn platform_key() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

// ---------- đã cài ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstalledFile {
    #[serde(default)]
    pub components: BTreeMap<String, InstalledEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledEntry {
    pub version: String,
    pub installed_at: String,
    pub size_bytes: u64,
}

// ---------- tiến độ & thông tin hiển thị ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    /// `manifest` | `download` | `verify` | `extract` | `model` (do app đặt khi tải mô hình sau cài).
    pub phase: String,
    pub downloaded: u64,
    pub total: u64,
    /// 0–100.
    pub percent: f64,
    /// Byte/giây (trung bình trượt vài giây gần nhất).
    pub speed_bps: f64,
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub license: String,
    /// Phiên bản mới nhất trong manifest.
    pub version: String,
    pub installed_version: Option<String>,
    /// `absent` | `installed` | `update`
    pub state: String,
    /// Có gói cho nền tảng này không.
    pub available: bool,
    /// Dung lượng tải (byte).
    pub size: u64,
    pub extra_download_mb: u64,
    /// Dung lượng đang chiếm trên đĩa (byte), 0 nếu chưa cài.
    pub installed_bytes: u64,
}

// ---------- nguồn ----------

#[derive(Debug, Clone)]
pub enum Source {
    Remote { manifest_urls: Vec<String> },
    Local(PathBuf),
}

impl Source {
    /// Hai biến môi trường chỉ có hiệu lực ở bản debug/test; bản phát hành luôn dùng manifest ký chính thức.
    pub fn from_env() -> Self {
        if !(cfg!(debug_assertions) || cfg!(test)) {
            return Source::Remote { manifest_urls: vec![DEFAULT_MANIFEST_URL.to_string()] };
        }
        if let Some(d) = std::env::var_os("BOOKUP_COMPONENTS_DIR") {
            return Source::Local(PathBuf::from(d));
        }
        let url = std::env::var("BOOKUP_COMPONENTS_URL").unwrap_or_else(|_| DEFAULT_MANIFEST_URL.to_string());
        Source::Remote { manifest_urls: vec![url] }
    }
}

pub struct Manager {
    root: PathBuf,
    source: Source,
    http: reqwest::Client,
    pubkey: String,
}

impl Manager {
    pub fn new(root: &Path) -> Self {
        Self::with(root, Source::from_env(), EMBEDDED_PUBKEY)
    }

    pub fn with(root: &Path, source: Source, pubkey: &str) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .user_agent("BookUp-components/1")
            .build()
            .unwrap_or_default();
        Self { root: root.to_path_buf(), source, http, pubkey: pubkey.to_string() }
    }

    fn base(&self) -> PathBuf {
        self.root.join("components")
    }
    pub fn dir(&self, id: &str) -> PathBuf {
        self.base().join(id)
    }
    fn staging(&self) -> PathBuf {
        self.base().join(".staging")
    }
    fn installed_path(&self) -> PathBuf {
        self.base().join("installed.json")
    }
    fn cache_path(&self) -> PathBuf {
        self.base().join("manifest-cache.json")
    }

    // ----- manifest -----

    /// Tải và xác minh manifest. Thất bại mạng → dùng bản cache đã xác minh (nếu có).
    pub async fn fetch_manifest(&self) -> Result<Manifest> {
        match self.fetch_manifest_online().await {
            Ok((m, raw)) => {
                let _ = std::fs::create_dir_all(self.base());
                let _ = std::fs::write(self.cache_path(), raw);
                Ok(m)
            }
            Err(e) => match self.cached_manifest() {
                Some(m) => Ok(m),
                None => Err(manifest_unavailable(e)),
            },
        }
    }

    pub fn cached_manifest(&self) -> Option<Manifest> {
        let t = std::fs::read(self.cache_path()).ok()?;
        serde_json::from_slice(&t).ok()
    }

    async fn fetch_manifest_online(&self) -> Result<(Manifest, Vec<u8>)> {
        let (raw, sig) = match &self.source {
            Source::Local(dir) => {
                let raw = std::fs::read(dir.join("components.json"))
                    .with_context(|| format!("không đọc được {}", dir.join("components.json").display()))?;
                (raw, None)
            }
            Source::Remote { manifest_urls } => {
                let mut last = anyhow!("không có địa chỉ manifest");
                let mut got = None;
                for u in manifest_urls {
                    match self.get_bytes(u).await {
                        Ok(raw) => match self.get_bytes(&format!("{u}.sig")).await {
                            Ok(sig) => {
                                got = Some((raw, Some(sig)));
                                break;
                            }
                            Err(e) => last = e.context("không tải được chữ ký manifest"),
                        },
                        Err(e) => last = e,
                    }
                }
                got.ok_or(last)?
            }
        };
        if let Some(sig) = sig {
            verify_minisign(&raw, &String::from_utf8_lossy(&sig), &self.pubkey)
                .context("manifest thành phần không có chữ ký hợp lệ")?;
        }
        let m: Manifest = serde_json::from_slice(&raw).context("manifest sai định dạng")?;
        if m.schema != 1 {
            bail!("manifest schema {} chưa được hỗ trợ — hãy cập nhật BookUp", m.schema);
        }
        Ok((m, raw))
    }

    async fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let r = self.http.get(url).timeout(Duration::from_secs(30)).send().await.map_err(net_err)?;
        if !r.status().is_success() {
            bail!("{HTTP_ERR} {} cho {url}", r.status());
        }
        Ok(r.bytes().await.map_err(net_err)?.to_vec())
    }

    // ----- trạng thái -----

    pub fn installed(&self) -> InstalledFile {
        std::fs::read_to_string(self.installed_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn write_installed(&self, f: &InstalledFile) -> Result<()> {
        std::fs::create_dir_all(self.base())?;
        let tmp = self.base().join("installed.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(f)?)?;
        std::fs::rename(&tmp, self.installed_path())?;
        Ok(())
    }

    pub fn installed_version(&self, id: &str) -> Option<String> {
        let f = self.installed();
        let e = f.components.get(id)?;
        // installed.json nói đã cài nhưng thư mục biến mất (người dùng xóa tay) → coi như chưa cài.
        self.dir(id).is_dir().then(|| e.version.clone())
    }

    /// Danh sách hiển thị: manifest (mạng hoặc cache) ghép với trạng thái đã cài.
    pub async fn list(&self) -> Result<Vec<ComponentInfo>> {
        let m = self.fetch_manifest().await?;
        Ok(self.describe(&m))
    }

    pub fn describe(&self, m: &Manifest) -> Vec<ComponentInfo> {
        let plat = platform_key();
        let inst = self.installed();
        m.components
            .iter()
            .map(|c| {
                let pkg = c.package(&plat);
                let installed_version = self.installed_version(&c.id);
                let state = match &installed_version {
                    None => "absent",
                    Some(v) if *v == c.version => "installed",
                    Some(_) => "update",
                };
                ComponentInfo {
                    id: c.id.clone(),
                    title: c.title.clone(),
                    description: c.description.clone(),
                    license: c.license.clone(),
                    version: c.version.clone(),
                    installed_bytes: inst
                        .components
                        .get(&c.id)
                        .filter(|_| installed_version.is_some())
                        .map(|e| e.size_bytes)
                        .unwrap_or(0),
                    installed_version,
                    state: state.into(),
                    available: pkg.is_some(),
                    size: pkg.map(|p| p.size).unwrap_or(0),
                    extra_download_mb: c.extra_download_mb,
                }
            })
            .collect()
    }

    // ----- cài đặt -----

    /// Tải, kiểm, giải nén và ghi `installed.json`. Gọi lại an toàn (tiếp tục từ file `.part`).
    pub async fn install(&self, id: &str, cancel: &AtomicBool, on_progress: &(dyn Fn(&Progress) + Sync)) -> Result<()> {
        let prog = |phase: &str, d: u64, t: u64, speed: f64, eta: Option<u64>| {
            on_progress(&Progress {
                id: id.into(),
                phase: phase.into(),
                downloaded: d,
                total: t,
                percent: if t > 0 { (d as f64 / t as f64 * 100.0).min(100.0) } else { 0.0 },
                speed_bps: speed,
                eta_secs: eta,
            })
        };
        prog("manifest", 0, 0, 0.0, None);
        let manifest = self.fetch_manifest().await?;
        let def = manifest
            .components
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| anyhow!("không có thành phần \"{id}\" trong danh sách"))?
            .clone();
        let plat = platform_key();
        let pkg = def.package(&plat).ok_or_else(|| anyhow!("\"{}\" chưa có bản cho {plat}", def.title))?.clone();
        let urls: Vec<String> = pkg.all_urls().into_iter().map(|u| self.resolve_url(&u)).collect();
        if urls.is_empty() {
            bail!("gói \"{}\" không có địa chỉ tải", def.title);
        }
        let stg = self.staging();
        std::fs::create_dir_all(&stg)?;
        let part = stg.join(format!("{id}-{}.part", def.version));

        // 1. tải (resume)
        self.download(&urls, &part, pkg.size, cancel, &mut |d, t, s, e| prog("download", d, t, s, e)).await?;
        if cancel.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        // 2. sha256
        prog("verify", pkg.size, pkg.size, 0.0, None);
        let want = pkg.sha256.to_lowercase();
        let part2 = part.clone();
        let got = tokio::task::spawn_blocking(move || sha256_file(&part2)).await.map_err(|e| anyhow!("{e}"))??;
        if got != want {
            let _ = std::fs::remove_file(&part);
            bail!("File tải về bị lỗi (sai mã kiểm tra sha256). Đã xóa file, hãy thử tải lại.");
        }
        // 3. giải nén vào thư mục tạm rồi đổi tên
        prog("extract", 0, 1, 0.0, None);
        let new_dir = stg.join(format!("{id}.new"));
        let old_dir = stg.join(format!("{id}.old"));
        let _ = std::fs::remove_dir_all(&new_dir);
        let _ = std::fs::remove_dir_all(&old_dir);
        {
            let (part, new_dir) = (part.clone(), new_dir.clone());
            tokio::task::spawn_blocking(move || extract_tar_zst(&part, &new_dir)).await.map_err(|e| anyhow!("{e}"))??;
        }
        let size_bytes = dir_size(&new_dir);
        let final_dir = self.dir(id);
        if final_dir.exists() {
            std::fs::rename(&final_dir, &old_dir)
                .with_context(|| format!("không thay được bản cũ ở {} (đang được dùng?)", final_dir.display()))?;
        }
        if let Err(e) = std::fs::rename(&new_dir, &final_dir) {
            let _ = std::fs::rename(&old_dir, &final_dir); // hoàn tác
            return Err(anyhow!(e).context("không đặt được thành phần vào thư mục dữ liệu"));
        }
        let mut f = self.installed();
        f.components.insert(
            id.to_string(),
            InstalledEntry { version: def.version.clone(), installed_at: chrono::Local::now().to_rfc3339(), size_bytes },
        );
        self.write_installed(&f)?;
        let _ = std::fs::remove_dir_all(&old_dir);
        let _ = std::fs::remove_file(&part);
        prog("extract", 1, 1, 0.0, None);
        Ok(())
    }

    fn resolve_url(&self, u: &str) -> String {
        match &self.source {
            Source::Local(dir) if !u.contains("://") && !Path::new(u).is_absolute() => dir.join(u).to_string_lossy().into_owned(),
            _ => u.to_string(),
        }
    }

    /// Gỡ: xóa thư mục và mục trong `installed.json`. Trả về số byte giải phóng.
    pub fn remove(&self, id: &str) -> Result<u64> {
        if id.is_empty() || id.contains(['/', '\\', '.']) {
            bail!("id thành phần không hợp lệ");
        }
        let dir = self.dir(id);
        let freed = dir_size(&dir);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).with_context(|| format!("không xóa được {} (đang được dùng?)", dir.display()))?;
        }
        let mut f = self.installed();
        f.components.remove(id);
        self.write_installed(&f)?;
        if let Ok(rd) = std::fs::read_dir(self.staging()) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(&format!("{id}-")) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(freed)
    }

    // ----- tải có resume -----

    /// Tải `urls` (thử lần lượt các mirror) vào `part`, tiếp tục từ phần đã có.
    pub async fn download(
        &self,
        urls: &[String],
        part: &Path,
        size: u64,
        cancel: &AtomicBool,
        tick: &mut (dyn FnMut(u64, u64, f64, Option<u64>) + Send),
    ) -> Result<()> {
        let mut last = anyhow!("không tải được");
        for url in urls {
            for attempt in 0..4u32 {
                match self.download_once(url, part, size, cancel, tick).await {
                    Ok(()) => return Ok(()),
                    Err(e) if cancel.load(Ordering::Relaxed) => return Err(e),
                    Err(e) => {
                        last = e;
                        tokio::time::sleep(Duration::from_millis(400 * 2u64.pow(attempt))).await;
                    }
                }
            }
        }
        Err(last)
    }

    async fn download_once(
        &self,
        url: &str,
        part: &Path,
        size: u64,
        cancel: &AtomicBool,
        tick: &mut (dyn FnMut(u64, u64, f64, Option<u64>) + Send),
    ) -> Result<()> {
        let mut have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        if size > 0 && have > size {
            let _ = std::fs::remove_file(part);
            have = 0;
        }
        if size > 0 && have == size {
            tick(size, size, 0.0, None);
            return Ok(());
        }
        let mut meter = Meter::default();
        let mut file;
        let total;
        let mut chunks: Chunks;
        if url.contains("://") {
            let mut rb = self.http.get(url);
            if have > 0 {
                rb = rb.header(reqwest::header::RANGE, format!("bytes={have}-"));
            }
            let r = rb.send().await.map_err(net_err)?;
            let status = r.status();
            if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                // File .part không khớp với nguồn: xóa và tải lại từ đầu (lần thử sau).
                let _ = std::fs::remove_file(part);
                bail!("máy chủ không chấp nhận tiếp tục tải, sẽ tải lại từ đầu");
            }
            if !status.is_success() {
                if status == reqwest::StatusCode::NOT_FOUND {
                    bail!("Máy chủ chưa có gói này.\nchi tiết: {HTTP_ERR} {status} cho {url}");
                }
                bail!("Máy chủ tải đang gặp sự cố. Hãy thử lại sau ít phút.\nchi tiết: {HTTP_ERR} {status} cho {url}");
            }
            let resumed = status == reqwest::StatusCode::PARTIAL_CONTENT;
            if !resumed {
                have = 0; // máy chủ bỏ qua Range: tải lại từ đầu
            }
            total = if size > 0 { size } else { have + r.content_length().unwrap_or(0) };
            file = open_part(part, have)?;
            chunks = Chunks::Http(r);
        } else {
            let mut f = std::fs::File::open(url).with_context(|| format!("không mở được {url}"))?;
            let len = f.metadata()?.len();
            f.seek(SeekFrom::Start(have))?;
            total = if size > 0 { size } else { len };
            file = open_part(part, have)?;
            chunks = Chunks::Local(f);
        }
        let mut done = have;
        meter.push(done);
        let mut last_tick = Instant::now() - Duration::from_secs(1);
        while let Some(chunk) = chunks.next().await? {
            if cancel.load(Ordering::Relaxed) {
                file.flush()?;
                bail!(CANCELLED);
            }
            file.write_all(&chunk)?;
            done += chunk.len() as u64;
            if last_tick.elapsed() >= Duration::from_millis(250) {
                last_tick = Instant::now();
                meter.push(done);
                let sp = meter.speed();
                let eta = (sp > 1.0 && total > done).then(|| ((total - done) as f64 / sp) as u64);
                tick(done, total, sp, eta);
            }
        }
        file.flush()?;
        drop(file);
        if size > 0 && done != size {
            bail!("kết nối bị ngắt ({done}/{size} byte)");
        }
        tick(done, total.max(done), 0.0, None);
        Ok(())
    }
}

enum Chunks {
    Http(reqwest::Response),
    Local(std::fs::File),
}
impl Chunks {
    async fn next(&mut self) -> Result<Option<Vec<u8>>> {
        match self {
            Chunks::Http(r) => Ok(r.chunk().await.map_err(net_err)?.map(|b| b.to_vec())),
            Chunks::Local(f) => {
                let mut buf = vec![0u8; 256 * 1024];
                let n = f.read(&mut buf)?;
                if n == 0 {
                    return Ok(None);
                }
                buf.truncate(n);
                Ok(Some(buf))
            }
        }
    }
}

fn open_part(part: &Path, have: u64) -> Result<std::fs::File> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(part)
        .with_context(|| format!("không ghi được {}", part.display()))?;
    f.set_len(have)?;
    f.seek(SeekFrom::Start(have))?;
    Ok(f)
}

fn net_err(e: reqwest::Error) -> anyhow::Error {
    if e.is_connect() || e.is_timeout() {
        anyhow!("Không kết nối được mạng. Hãy kiểm tra Internet rồi thử lại.\nchi tiết: {e}")
    } else {
        anyhow!("Kết nối mạng bị gián đoạn. Hãy thử lại.\nchi tiết: {e}")
    }
}

/// Tiền tố câu lỗi HTTP (dùng để nhận ra "máy chủ có phản hồi nhưng không có file").
const HTTP_ERR: &str = "máy chủ trả lỗi";

/// Tiền tố đánh dấu lỗi "chưa có gói phát hành" để UI hiện trạng thái thay vì lỗi đỏ.
pub const NO_RELEASE_TAG: &str = "no-release:";

/// Không lấy được manifest (và chưa có bản cache): câu tiếng người ở dòng đầu, chi tiết ở dòng sau.
/// Máy chủ phản hồi lỗi HTTP (thường 404: chưa phát hành) → gắn thẻ `no-release:`.
fn manifest_unavailable(e: anyhow::Error) -> anyhow::Error {
    let detail = format!("{e:#}").replace('\n', " ");
    if detail.contains(HTTP_ERR) {
        anyhow!("{NO_RELEASE_TAG}Chưa có gói phát hành: máy chủ chưa có danh sách thành phần.\nchi tiết: {detail}")
    } else if detail.contains("Không kết nối được mạng") || detail.contains("Kết nối mạng") {
        anyhow!("Không kết nối được máy chủ tải thành phần. Hãy kiểm tra Internet rồi thử lại.\nchi tiết: {detail}")
    } else {
        anyhow!("Không đọc được danh sách thành phần.\nchi tiết: {detail}")
    }
}

/// Tốc độ trung bình trượt trong ~4 giây gần nhất.
#[derive(Default)]
struct Meter {
    samples: VecDeque<(Instant, u64)>,
}
impl Meter {
    fn push(&mut self, bytes: u64) {
        let now = Instant::now();
        self.samples.push_back((now, bytes));
        while self.samples.len() > 2 && now.duration_since(self.samples[0].0) > Duration::from_secs(4) {
            self.samples.pop_front();
        }
    }
    fn speed(&self) -> f64 {
        match (self.samples.front(), self.samples.back()) {
            (Some((t0, b0)), Some((t1, b1))) if t1 > t0 => (*b1 - *b0) as f64 / t1.duration_since(*t0).as_secs_f64(),
            _ => 0.0,
        }
    }
}

// ---------- sha256 / giải nén / dung lượng ----------

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let mut f = std::fs::File::open(p).with_context(|| format!("không mở được {}", p.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// Giải nén `tar.zst` vào `dest` (tạo mới). Từ chối đường dẫn thoát khỏi `dest`.
pub fn extract_tar_zst(archive: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    let f = std::fs::File::open(archive).with_context(|| format!("không mở được {}", archive.display()))?;
    let dec = zstd::stream::read::Decoder::new(f).context("file nén không hợp lệ")?;
    let mut ar = tar::Archive::new(dec);
    ar.set_preserve_permissions(true);
    ar.set_overwrite(true);
    for entry in ar.entries().context("không đọc được gói")? {
        let mut entry = entry.context("gói bị hỏng")?;
        let ok = entry.unpack_in(dest).context("giải nén lỗi")?;
        if !ok {
            bail!("gói chứa đường dẫn không an toàn");
        }
    }
    Ok(())
}

/// Giải nén `tar.gz` (gói uv) vào `dest`; từ chối đường dẫn không an toàn.
pub fn extract_tar_gz_flat(archive: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    let f = std::fs::File::open(archive).with_context(|| format!("không mở được {}", archive.display()))?;
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    for entry in ar.entries().context("không đọc được gói")? {
        let mut entry = entry.context("gói bị hỏng")?;
        if !entry.unpack_in(dest).context("giải nén lỗi")? {
            bail!("gói chứa đường dẫn không an toàn");
        }
    }
    Ok(())
}

pub fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

// ---------- chữ ký minisign ----------

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// Chấp nhận văn bản minisign thô hoặc dạng base64 của nó (kiểu Tauri), rồi trả về dòng dữ liệu đầu tiên
/// không phải chú thích, đã giải mã base64.
fn minisign_payload(text: &str) -> Result<Vec<u8>> {
    let mut t = text.trim().to_string();
    if !t.contains("untrusted comment") {
        // dạng Tauri: base64 của cả file; hoặc chỉ dòng base64 trần
        if let Ok(raw) = b64().decode(t.replace(['\n', '\r'], "")) {
            if let Ok(s) = String::from_utf8(raw.clone()) {
                if s.contains("untrusted comment") {
                    t = s;
                } else {
                    return Ok(raw);
                }
            } else {
                return Ok(raw);
            }
        }
    }
    let line = t
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("untrusted comment") && !l.starts_with("trusted comment"))
        .ok_or_else(|| anyhow!("không có dữ liệu khóa/chữ ký"))?;
    b64().decode(line).context("khóa/chữ ký không phải base64")
}

/// Xác minh chữ ký minisign (`Ed` hoặc `ED` — băm trước bằng BLAKE2b-512) của `message`.
pub fn verify_minisign(message: &[u8], sig_text: &str, pubkey_text: &str) -> Result<()> {
    use blake2::{Blake2b512, Digest as _};
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let pk = minisign_payload(pubkey_text).context("khóa công khai không đọc được")?;
    if pk.len() != 42 || &pk[..2] != b"Ed" {
        bail!("khóa công khai không đúng định dạng minisign");
    }
    let sg = minisign_payload(sig_text).context("chữ ký không đọc được")?;
    if sg.len() != 74 {
        bail!("chữ ký không đúng định dạng minisign");
    }
    if sg[2..10] != pk[2..10] {
        bail!("chữ ký được tạo bằng khóa khác");
    }
    let key = VerifyingKey::from_bytes(pk[10..42].try_into().unwrap()).map_err(|e| anyhow!("khóa công khai hỏng: {e}"))?;
    let sig = Signature::from_bytes(sg[10..74].try_into().unwrap());
    let ok = match &sg[..2] {
        b"ED" => key.verify(&Blake2b512::digest(message), &sig).is_ok(),
        b"Ed" => key.verify(message, &sig).is_ok(),
        _ => bail!("thuật toán chữ ký không hỗ trợ"),
    };
    if !ok {
        bail!("chữ ký không khớp nội dung");
    }
    Ok(())
}

// ---------- test ----------

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const FIX_JSON: &[u8] = include_bytes!("components_fixtures/sample.json");
    const FIX_SIG: &str = include_str!("components_fixtures/sample.json.sig");
    const FIX_PUB: &str = include_str!("components_fixtures/test.pub");

    #[test]
    fn chu_ky_that_cua_tauri() {
        verify_minisign(FIX_JSON, FIX_SIG, FIX_PUB).unwrap();
        // sai nội dung
        assert!(verify_minisign(b"{\"schema\":1,\"components\":[1]}", FIX_SIG, FIX_PUB).is_err());
        // sai khóa (khóa app thật)
        let e = verify_minisign(FIX_JSON, FIX_SIG, EMBEDDED_PUBKEY).unwrap_err();
        assert!(format!("{e:#}").contains("khóa khác"), "{e:#}");
        // rác
        assert!(verify_minisign(FIX_JSON, "abc", FIX_PUB).is_err());
        assert!(verify_minisign(FIX_JSON, FIX_SIG, "xyz").is_err());
    }

    #[test]
    fn khoa_nhung_trong_app_doc_duoc() {
        let pk = minisign_payload(EMBEDDED_PUBKEY).unwrap();
        assert_eq!(pk.len(), 42);
        assert_eq!(&pk[..2], b"Ed");
    }

    #[test]
    fn chu_ky_ed_thuan_va_ed_bam_truoc() {
        use blake2::{Blake2b512, Digest as _};
        use ed25519_dalek::{Signer, SigningKey};
        let sk = SigningKey::from_bytes(&[9u8; 32]);
        let keyid = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let mut pk = b"Ed".to_vec();
        pk.extend(keyid);
        pk.extend(sk.verifying_key().to_bytes());
        let pub_text = format!("untrusted comment: test\n{}\n", b64().encode(&pk));
        let msg = b"noi dung";
        for (alg, data) in [(b"Ed", msg.to_vec()), (b"ED", Blake2b512::digest(msg).to_vec())] {
            let mut sg = alg.to_vec();
            sg.extend(keyid);
            sg.extend(sk.sign(&data).to_bytes());
            let sig_text = format!("untrusted comment: s\n{}\ntrusted comment: t\nxx\n", b64().encode(&sg));
            verify_minisign(msg, &sig_text, &pub_text).unwrap();
            assert!(verify_minisign(b"khac", &sig_text, &pub_text).is_err());
        }
    }

    fn make_tar_zst(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tarbuf = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tarbuf);
            for (name, data) in files {
                let mut h = tar::Header::new_gnu();
                h.set_size(data.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append_data(&mut h, name, *data).unwrap();
            }
            b.finish().unwrap();
        }
        zstd::stream::encode_all(&tarbuf[..], 3).unwrap()
    }

    #[test]
    fn giai_nen_tar_zst() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.tar.zst");
        std::fs::write(&a, make_tar_zst(&[("x/y.txt", b"xin chao"), ("z.bin", &[1, 2, 3])])).unwrap();
        let out = d.path().join("out");
        extract_tar_zst(&a, &out).unwrap();
        assert_eq!(std::fs::read(out.join("x").join("y.txt")).unwrap(), b"xin chao");
        assert_eq!(dir_size(&out), 11);
        // file hỏng
        std::fs::write(&a, b"khong phai zstd").unwrap();
        assert!(extract_tar_zst(&a, &d.path().join("out2")).is_err());
    }

    #[test]
    fn sha256_dung() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Server HTTP tối thiểu hỗ trợ Range. `cut_first`: lần phục vụ đầu chỉ gửi nửa thân rồi ngắt kết nối.
    async fn serve(body: Vec<u8>, cut_first: bool, ranges: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let mut first = true;
            loop {
                let Ok((mut s, _)) = l.accept().await else { return };
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let range = req.lines().find_map(|l| {
                    l.to_ascii_lowercase().strip_prefix("range: bytes=").map(|r| r.trim_end_matches('-').to_string())
                });
                ranges.lock().unwrap().push(range.clone().unwrap_or_default());
                let start: usize = range.as_deref().and_then(|r| r.parse().ok()).unwrap_or(0);
                let slice = &body[start.min(body.len())..];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\n\r\n",
                        slice.len(),
                        start,
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", slice.len())
                };
                let _ = s.write_all(head.as_bytes()).await;
                if first && cut_first {
                    let _ = s.write_all(&slice[..slice.len() / 2]).await;
                    let _ = s.flush().await;
                    first = false;
                    continue; // đóng kết nối giữa chừng
                }
                first = false;
                let _ = s.write_all(slice).await;
                let _ = s.flush().await;
            }
        });
        format!("http://{addr}/pack.tar.zst")
    }

    fn mgr(root: &Path, src: Source) -> Manager {
        Manager::with(root, src, FIX_PUB)
    }

    #[tokio::test]
    async fn tai_tiep_tu_sau_khi_mat_ket_noi() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let ranges = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = serve(body.clone(), true, ranges.clone()).await;
        let d = tempfile::tempdir().unwrap();
        let m = mgr(d.path(), Source::Local(d.path().into()));
        let part = d.path().join("p.part");
        let cancel = AtomicBool::new(false);
        m.download(&[url], &part, body.len() as u64, &cancel, &mut |_, _, _, _| {}).await.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
        let r = ranges.lock().unwrap().clone();
        assert_eq!(r.len(), 2, "{r:?}");
        assert_eq!(r[0], "");
        assert!(r[1].parse::<usize>().unwrap() > 0, "lần 2 phải xin Range: {r:?}");
    }

    #[tokio::test]
    async fn tai_tiep_tu_tu_file_part_co_san() {
        let body: Vec<u8> = (0..100_000u32).map(|i| (i % 7) as u8).collect();
        let ranges = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = serve(body.clone(), false, ranges.clone()).await;
        let d = tempfile::tempdir().unwrap();
        let m = mgr(d.path(), Source::Local(d.path().into()));
        let part = d.path().join("p.part");
        std::fs::write(&part, &body[..40_000]).unwrap();
        let cancel = AtomicBool::new(false);
        m.download(&[url], &part, body.len() as u64, &cancel, &mut |_, _, _, _| {}).await.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
        assert_eq!(ranges.lock().unwrap().clone(), vec!["40000".to_string()]);
    }

    #[tokio::test]
    async fn mirror_du_phong_va_huy() {
        let body = vec![5u8; 50_000];
        let ranges = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let good = serve(body.clone(), false, ranges).await;
        let d = tempfile::tempdir().unwrap();
        let m = mgr(d.path(), Source::Local(d.path().into()));
        let part = d.path().join("p.part");
        let cancel = AtomicBool::new(false);
        // URL đầu chết (cổng đóng) → dùng mirror
        m.download(&["http://127.0.0.1:1/x".into(), good.clone()], &part, 50_000, &cancel, &mut |_, _, _, _| {}).await.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
        // hủy
        let part2 = d.path().join("q.part");
        let cancelled = AtomicBool::new(true);
        let e = m.download(&[good], &part2, 50_000, &cancelled, &mut |_, _, _, _| {}).await.unwrap_err();
        assert!(format!("{e:#}").contains("hủy"), "{e:#}");
    }

    /// Dựng thư mục nguồn cục bộ có `components.json` + gói, rồi cài / cài lại / gỡ.
    fn local_source(dir: &Path, files: &[(&str, &[u8])], version: &str, bad_sha: bool) {
        let pack = make_tar_zst(files);
        std::fs::write(dir.join("ocr.tar.zst"), &pack).unwrap();
        let sha = if bad_sha { "0".repeat(64) } else { hex(&Sha256::digest(&pack)) };
        let m = serde_json::json!({"schema":1,"components":[{
            "id":"ocr-latin","version":version,"title":"Nhận diện chữ",
            "platforms":{"any":{"url":"ocr.tar.zst","size":pack.len(),"sha256":sha}}}]});
        std::fs::write(dir.join("components.json"), m.to_string()).unwrap();
    }

    #[tokio::test]
    async fn cai_cap_nhat_va_go_tu_thu_muc_cuc_bo() {
        let src = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        local_source(src.path(), &[("text-detection.rten", b"DET"), ("text-recognition.rten", b"RECOG")], "1", false);
        let m = mgr(root.path(), Source::Local(src.path().into()));
        let cancel = AtomicBool::new(false);
        let phases = std::sync::Mutex::new(Vec::<String>::new());
        m.install("ocr-latin", &cancel, &|p| {
            let mut v = phases.lock().unwrap();
            if v.last() != Some(&p.phase) {
                v.push(p.phase.clone());
            }
        })
        .await
        .unwrap();
        assert_eq!(phases.lock().unwrap().clone(), ["manifest", "download", "verify", "extract"]);
        let dir = m.dir("ocr-latin");
        assert_eq!(std::fs::read(dir.join("text-detection.rten")).unwrap(), b"DET");
        assert_eq!(m.installed_version("ocr-latin").as_deref(), Some("1"));
        let info = &m.list().await.unwrap()[0];
        assert_eq!(info.state, "installed");
        assert_eq!(info.installed_bytes, 8);
        // không còn rác trong staging
        assert!(std::fs::read_dir(m.staging()).unwrap().next().is_none());

        // bản mới → state update → cài lại thay nguyên thư mục (file cũ biến mất)
        local_source(src.path(), &[("text-detection.rten", b"DET2"), ("moi.txt", b"x")], "2", false);
        assert_eq!(m.list().await.unwrap()[0].state, "update");
        m.install("ocr-latin", &cancel, &|_| {}).await.unwrap();
        assert_eq!(std::fs::read(dir.join("text-detection.rten")).unwrap(), b"DET2");
        assert!(!dir.join("text-recognition.rten").exists());
        assert_eq!(m.installed_version("ocr-latin").as_deref(), Some("2"));

        // gỡ
        assert_eq!(m.remove("ocr-latin").unwrap(), 5);
        assert!(!dir.exists());
        assert_eq!(m.list().await.unwrap()[0].state, "absent");
        assert!(m.remove("../x").is_err());
    }

    #[tokio::test]
    async fn sai_sha256_bi_tu_choi_va_khong_de_lai_thanh_phan() {
        let src = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        local_source(src.path(), &[("a", b"1")], "1", true);
        let m = mgr(root.path(), Source::Local(src.path().into()));
        let e = m.install("ocr-latin", &AtomicBool::new(false), &|_| {}).await.unwrap_err();
        assert!(format!("{e:#}").contains("sha256"), "{e:#}");
        assert!(!m.dir("ocr-latin").exists());
        assert!(m.installed_version("ocr-latin").is_none());
        let e = m.install("khong-co", &AtomicBool::new(false), &|_| {}).await.unwrap_err();
        assert!(format!("{e:#}").contains("khong-co"));
    }

    /// Server tĩnh theo đường dẫn (không Range).
    async fn serve_paths(routes: Vec<(&'static str, Vec<u8>)>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = l.accept().await else { return };
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                let resp = match routes.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => [
                        format!(
                            "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

",
                            body.len()
                        )
                        .into_bytes(),
                        body.clone(),
                    ]
                    .concat(),
                    None => b"HTTP/1.1 404 Not Found
Content-Length: 0
Connection: close

"
                    .to_vec(),
                };
                let _ = s.write_all(&resp).await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn manifest_tu_mang_phai_co_chu_ky_hop_le() {
        let root = tempfile::tempdir().unwrap();
        // hợp lệ
        let base =
            serve_paths(vec![("/components.json", FIX_JSON.to_vec()), ("/components.json.sig", FIX_SIG.as_bytes().to_vec())])
                .await;
        let m = mgr(root.path(), Source::Remote { manifest_urls: vec![format!("{base}/components.json")] });
        assert_eq!(m.fetch_manifest().await.unwrap().components.len(), 0);
        assert!(m.cached_manifest().is_some());
        // bị sửa nội dung → từ chối (root mới, không có cache)
        let root2 = tempfile::tempdir().unwrap();
        let base = serve_paths(vec![
            ("/components.json", b"{\"schema\":1,\"components\":[]} ".to_vec()),
            ("/components.json.sig", FIX_SIG.as_bytes().to_vec()),
        ])
        .await;
        let m = mgr(root2.path(), Source::Remote { manifest_urls: vec![format!("{base}/components.json")] });
        let e = m.fetch_manifest().await.unwrap_err();
        assert!(format!("{e:#}").contains("chữ ký"), "{e:#}");
        // thiếu file .sig → từ chối
        let base = serve_paths(vec![("/components.json", FIX_JSON.to_vec())]).await;
        let m = mgr(root2.path(), Source::Remote { manifest_urls: vec![format!("{base}/components.json")] });
        assert!(m.fetch_manifest().await.is_err());
        // mất mạng nhưng có cache đã xác minh → dùng cache
        let m = mgr(root.path(), Source::Remote { manifest_urls: vec!["http://127.0.0.1:1/components.json".into()] });
        assert!(m.fetch_manifest().await.is_ok());
    }

    #[test]
    fn nen_tang_va_url() {
        assert!(platform_key().contains('-'));
        let p = PackageDef { url: Some("a".into()), urls: vec!["b".into(), "a".into()], size: 1, sha256: String::new() };
        assert_eq!(p.all_urls(), ["a", "b"]);
    }
}
