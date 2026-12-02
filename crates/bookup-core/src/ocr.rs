//! OCR (docs/DISTRIBUTION.md §4.5). Thứ tự engine khi `auto`:
//! 1. Tesseract: bản tải trong app (thành phần `ocr-tesseract` + gói `tessdata-<mã>`), rồi bản người dùng tự cài (nhiều ngôn ngữ, chính xác)
//! 2. `ocrs` — thuần Rust, mô hình `.rten` từ gói tải thêm "Nhận diện chữ" (`ocr-latin`), mọi OS, chữ Latin
//! 3. OCR của hệ điều hành: Windows.Media.Ocr, macOS Vision (không cần tải)

use crate::layout::{LayoutLine, PageLayout};
use crate::settings::OcrSettings;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Id thành phần tải thêm chứa mô hình `ocrs` (docs/DISTRIBUTION.md §4.1).
pub const OCRS_COMPONENT_ID: &str = "ocr-latin";
/// Thành phần chương trình Tesseract (gói theo nền tảng) và tiền tố id gói ngôn ngữ `tessdata-<mã>`.
pub const TESSERACT_COMPONENT_ID: &str = "ocr-tesseract";
const TESSDATA_PREFIX_ID: &str = "tessdata-";
/// Tên file mô hình (không đuôi). Chấp nhận `.rten` (định dạng riêng của rten, nhỏ/nhanh hơn) hoặc `.onnx`
/// (định dạng ocrs hiện phát hành: ~2,5 MB + ~9,7 MB).
pub const OCRS_DETECTION_MODEL: &str = "text-detection";
pub const OCRS_RECOGNITION_MODEL: &str = "text-recognition";
const MODEL_EXTS: [&str; 2] = ["onnx", "rten"];

/// Cách chọn ngôn ngữ của Tesseract.
#[derive(Clone)]
pub enum LangState {
    /// Đã biết: truyền thẳng vào `-l`.
    Fixed(String),
    /// Tự chọn: OCR trang đầu với các gói đã có, đoán ngôn ngữ từ chữ nhận được rồi khóa lại.
    Detect(Vec<String>),
}

pub enum Engine {
    Tesseract {
        exe: PathBuf,
        /// Thư mục tessdata dùng cho bản trong app (gộp các gói ngôn ngữ đã tải); `None` = để Tesseract tự tìm.
        tessdata: Option<PathBuf>,
        lang: Mutex<LangState>,
    },
    /// `ocrs` thuần Rust, mô hình đọc từ `model_dir`.
    Ocrs { engine: Arc<ocrs::OcrEngine>, model_dir: PathBuf },
    /// OCR của hệ điều hành: Windows.Media.Ocr hoặc macOS Vision.
    #[cfg(any(windows, target_os = "macos"))]
    System { lang: String },
}

pub struct Ocr {
    pub engine: Engine,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrStatus {
    pub tesseract_path: Option<String>,
    pub tesseract_langs: Vec<String>,
    /// Tesseract đang dùng từ đâu: `component` (tải trong app) | `custom` (đường dẫn người dùng nhập) | `system` (máy tự cài).
    pub tesseract_source: Option<String>,
    /// Mã các gói ngôn ngữ đã tải trong app (`tessdata-<mã>`).
    pub tessdata_installed: Vec<String>,
    /// Hệ điều hành này có gói Tesseract để tải không (Windows/Linux x86_64); macOS dùng Vision.
    pub tesseract_downloadable: bool,
    /// OCR hệ điều hành dùng được (Windows OCR / macOS Vision).
    pub windows_available: bool,
    pub windows_langs: Vec<String>,
    /// Đã có mô hình `ocrs` (gói "Nhận diện chữ" / `ocr-latin`).
    pub ocrs_available: bool,
    /// Thư mục mô hình `ocrs` đang dùng (kể cả khi chưa có mô hình).
    pub ocrs_model_dir: String,
    /// Engine sẽ được dùng với cài đặt hiện tại.
    pub active: String,
    /// Id thành phần cần tải khi không có engine nào dùng được (vd `ocr-latin`).
    pub needs_component: Option<String>,
}

/// Thư mục mô hình `ocrs`: theo cài đặt, mặc định `<dữ liệu app>/components/ocr-latin`.
pub fn ocrs_model_dir(s: &OcrSettings) -> PathBuf {
    if s.ocrs_model_dir.trim().is_empty() {
        crate::library::Library::configured_root().join("components").join(OCRS_COMPONENT_ID)
    } else {
        PathBuf::from(s.ocrs_model_dir.trim())
    }
}

fn find_model(dir: &Path, stem: &str) -> Option<PathBuf> {
    MODEL_EXTS.iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.is_file())
}

fn ocrs_model_files(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    Some((find_model(dir, OCRS_DETECTION_MODEL)?, find_model(dir, OCRS_RECOGNITION_MODEL)?))
}

/// Đã có đủ hai file mô hình `ocrs` chưa.
pub fn ocrs_models_present(dir: &Path) -> bool {
    ocrs_model_files(dir).is_some()
}

const MISSING_MODEL_MSG: &str =
    "Chưa có mô hình nhận diện chữ. Hãy tải gói \"Nhận diện chữ\" (ocr-latin) trong Cài đặt > Nhận diện chữ (OCR), hoặc tải Tesseract ở đó.";

type CachedEngine = Option<(PathBuf, Arc<ocrs::OcrEngine>)>;
static OCRS_CACHE: Mutex<CachedEngine> = Mutex::new(None);

/// Nạp mô hình `ocrs` (cache theo thư mục vì nạp mất vài trăm ms).
fn load_ocrs(dir: &Path) -> Result<Arc<ocrs::OcrEngine>> {
    let mut cache = OCRS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, e)) = cache.as_ref() {
        if d == dir {
            return Ok(e.clone());
        }
    }
    let Some((det, rec)) = ocrs_model_files(dir) else {
        bail!("{MISSING_MODEL_MSG} (không thấy mô hình trong {})", dir.display());
    };
    let detection_model = rten::Model::load_file(&det).with_context(|| format!("không nạp được {}", det.display()))?;
    let recognition_model = rten::Model::load_file(&rec).with_context(|| format!("không nạp được {}", rec.display()))?;
    let engine = ocrs::OcrEngine::new(ocrs::OcrEngineParams {
        detection_model: Some(detection_model),
        recognition_model: Some(recognition_model),
        ..Default::default()
    })
    .map_err(|e| anyhow!("không khởi tạo được ocrs: {e}"))?;
    let engine = Arc::new(engine);
    *cache = Some((dir.to_path_buf(), engine.clone()));
    Ok(engine)
}

/// Tesseract tìm được kèm nguồn.
struct FoundTess {
    exe: PathBuf,
    source: &'static str,
}

/// Cần tải thêm thành phần OCR (chương trình Tesseract và/hoặc gói ngôn ngữ) để đọc sách này.
/// Hiện ra dưới dạng chuỗi `need-ocr-pack:<mã>:<id1,id2>:<thông báo>` để UI gợi ý tải đúng lúc.
#[derive(Debug, Clone)]
pub struct NeedsOcrPack {
    pub lang: String,
    pub ids: Vec<String>,
    pub message: String,
}

impl std::fmt::Display for NeedsOcrPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "need-ocr-pack:{}:{}:{}", self.lang, self.ids.join(","), self.message)
    }
}
impl std::error::Error for NeedsOcrPack {}

fn need_pack(lang: &str, has_exe: bool) -> anyhow::Error {
    let mut ids = Vec::new();
    if !has_exe {
        ids.push(TESSERACT_COMPONENT_ID.to_string());
    }
    ids.push(tessdata_component_id(lang));
    // "Tiếng Việt" → "tiếng Việt" (giữ nguyên hoa/thường của tên ngôn ngữ).
    let full = crate::ocr_lang::lang_name(lang);
    let name = full.strip_prefix("Tiếng ").map(|r| format!("tiếng {r}")).unwrap_or_else(|| full.to_string());
    anyhow::Error::new(NeedsOcrPack {
        lang: lang.to_string(),
        ids,
        message: format!("Sách này có vẻ là sách scan {name}, nên cần tải thêm gói nhận diện chữ tương ứng để đọc."),
    })
}

/// Thư mục thành phần: `<dữ liệu app>/components`.
pub fn components_dir() -> PathBuf {
    crate::library::Library::configured_root().join("components")
}

pub fn tessdata_component_id(lang: &str) -> String {
    format!("{TESSDATA_PREFIX_ID}{lang}")
}

/// `tesseract` trong thành phần `ocr-tesseract` (nếu đã cài).
pub fn bundled_tesseract(comp: &Path) -> Option<PathBuf> {
    let exe = comp.join(TESSERACT_COMPONENT_ID).join(if cfg!(windows) { "tesseract.exe" } else { "tesseract" });
    exe.is_file().then_some(exe)
}

/// Mã các gói `tessdata-<mã>` đã cài (có file `<mã>.traineddata`), theo thứ tự `LANGS` rồi bảng chữ cái.
pub fn installed_tessdata(comp: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(comp)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let lang = name.strip_prefix(TESSDATA_PREFIX_ID)?.to_string();
            comp.join(&name).join(format!("{lang}.traineddata")).is_file().then_some(lang)
        })
        .collect();
    let rank = |l: &String| crate::ocr_lang::LANGS.iter().position(|(c, _)| c == l).unwrap_or(usize::MAX);
    v.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
    v
}

/// Gộp cấu hình (`configs/tsv`…) của `ocr-tesseract` và mọi gói ngôn ngữ đã tải vào một thư mục tessdata
/// (`<components>/.tessdata`) — Tesseract chỉ nhận một thư mục tessdata.
pub fn tessdata_view(comp: &Path) -> Result<PathBuf> {
    let view = comp.join(".tessdata");
    std::fs::create_dir_all(&view)?;
    let cfg_src = comp.join(TESSERACT_COMPONENT_ID).join("tessdata").join("configs");
    let cfg_dst = view.join("configs");
    if cfg_src.is_dir() && !cfg_dst.join("tsv").is_file() {
        std::fs::create_dir_all(&cfg_dst)?;
        for e in std::fs::read_dir(&cfg_src)?.flatten() {
            if e.path().is_file() {
                std::fs::copy(e.path(), cfg_dst.join(e.file_name()))?;
            }
        }
    }
    let langs = installed_tessdata(comp);
    for lang in &langs {
        let src = comp.join(tessdata_component_id(lang)).join(format!("{lang}.traineddata"));
        let dst = view.join(format!("{lang}.traineddata"));
        let want = std::fs::metadata(&src)?.len();
        if std::fs::metadata(&dst).map(|m| m.len()).ok() != Some(want) {
            let _ = std::fs::remove_file(&dst);
            if std::fs::hard_link(&src, &dst).is_err() {
                std::fs::copy(&src, &dst)?;
            }
        }
    }
    // Gói đã gỡ thì dọn bản gộp.
    for e in std::fs::read_dir(&view)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(l) = name.strip_suffix(".traineddata") {
            if !langs.iter().any(|x| x == l) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(view)
}

/// Hệ điều hành này có gói Tesseract tải được không (khớp `build_pack.py tesseract`).
pub fn tesseract_downloadable() -> bool {
    matches!(crate::components::platform_key().as_str(), "windows-x86_64" | "linux-x86_64")
}

fn find_tesseract_any(s: &OcrSettings, comp: &Path) -> Option<FoundTess> {
    if !s.tesseract_path.trim().is_empty() {
        return find_tesseract(&s.tesseract_path).map(|exe| FoundTess { exe, source: "custom" });
    }
    if let Some(exe) = bundled_tesseract(comp) {
        return Some(FoundTess { exe, source: "component" });
    }
    find_tesseract("").map(|exe| FoundTess { exe, source: "system" })
}

fn is_explicit_langs(l: &str) -> bool {
    let l = l.trim();
    !l.is_empty() && !l.eq_ignore_ascii_case("auto")
}

/// Chọn ngôn ngữ cho Tesseract trong thành phần: cài đặt cụ thể > gợi ý theo tên sách > tự đoán trên trang đầu.
fn plan_langs(s: &OcrSettings, installed: &[String]) -> Result<LangState> {
    if is_explicit_langs(&s.tesseract_langs) {
        return Ok(LangState::Fixed(s.tesseract_langs.trim().to_string()));
    }
    let hint = s.lang_hint.as_deref().filter(|h| crate::ocr_lang::LANGS.iter().any(|(c, _)| c == h));
    if let Some(h) = hint {
        if installed.iter().any(|l| l == h) {
            return Ok(LangState::Fixed(h.to_string()));
        }
        if !s.skip_pack_prompt {
            return Err(need_pack(h, true));
        }
    }
    match installed.len() {
        0 => Err(need_pack("eng", true)),
        1 => Ok(LangState::Fixed(installed[0].clone())),
        _ => Ok(LangState::Detect(installed.iter().take(6).cloned().collect())),
    }
}

impl Ocr {
    pub fn from_settings(s: &OcrSettings) -> Result<Self> {
        let comp = components_dir();
        let tess = find_tesseract_any(s, &comp);
        let model_dir = ocrs_model_dir(s);
        let ocrs = |dir: &Path| -> Result<Self> {
            Ok(Self { engine: Engine::Ocrs { engine: load_ocrs(dir)?, model_dir: dir.to_path_buf() } })
        };
        match s.engine.as_str() {
            "off" => bail!("OCR đang tắt trong Cài đặt nên không đọc được trang scan/ảnh."),
            "tesseract" => {
                let t = tess.ok_or_else(|| {
                    anyhow!("Chưa có Tesseract. Hãy bấm Tải ở mục Nhận diện chữ (OCR) trong Cài đặt, hoặc chọn engine khác.")
                })?;
                Self::tesseract_engine(s, &comp, t)
            }
            "ocrs" => ocrs(&model_dir),
            // "windows" giữ lại để tương thích cài đặt cũ.
            "system" | "windows" => system_engine(s),
            // auto: Tesseract → ocrs (nếu đã có mô hình) → OCR hệ điều hành.
            _ => {
                let mut pack: Option<NeedsOcrPack> = None;
                match tess {
                    Some(t) => match Self::tesseract_engine(s, &comp, t) {
                        Ok(o) => return Ok(o),
                        // Lỗi khác "thiếu gói" thì trả nguyên lỗi; thiếu gói thì thử tiếp engine khác / gợi ý tải.
                        Err(e) => pack = Some(e.downcast::<NeedsOcrPack>()?),
                    },
                    // Chưa có Tesseract: chỉ gợi ý tải khi biết sách không phải tiếng Anh (OCR hệ điều hành/ocrs đọc tiếng Anh được).
                    None => {
                        let hint =
                            s.lang_hint.as_deref().filter(|h| *h != "eng" && crate::ocr_lang::LANGS.iter().any(|(c, _)| c == h));
                        if let Some(h) = hint {
                            if !s.skip_pack_prompt && !is_explicit_langs(&s.tesseract_langs) && tesseract_downloadable() {
                                pack = need_pack(h, false).downcast::<NeedsOcrPack>().ok();
                            }
                        }
                    }
                }
                if let Some(n) = pack {
                    return Err(anyhow::Error::new(n));
                }
                let mut ocrs_err = None;
                if ocrs_models_present(&model_dir) {
                    match ocrs(&model_dir) {
                        Ok(o) => return Ok(o),
                        Err(e) => ocrs_err = Some(e),
                    }
                }
                system_engine(s).map_err(|e| ocrs_err.unwrap_or(e))
            }
        }
    }

    fn tesseract_engine(s: &OcrSettings, comp: &Path, t: FoundTess) -> Result<Self> {
        if t.source == "component" {
            let lang = plan_langs(s, &installed_tessdata(comp))?;
            let tessdata = tessdata_view(comp).context("không dựng được thư mục dữ liệu ngôn ngữ")?;
            return Ok(Self { engine: Engine::Tesseract { exe: t.exe, tessdata: Some(tessdata), lang: Mutex::new(lang) } });
        }
        // Tesseract tự cài / đường dẫn riêng: dùng các ngôn ngữ nó có.
        let langs = if is_explicit_langs(&s.tesseract_langs) {
            s.tesseract_langs.trim().to_string()
        } else {
            let have = tesseract_languages(&t.exe, None);
            match s.lang_hint.as_deref() {
                Some(h) if have.iter().any(|l| l == h) => h.to_string(),
                _ if have.iter().any(|l| l == "eng") => "eng".to_string(),
                _ => have.first().cloned().unwrap_or_else(|| "eng".to_string()),
            }
        };
        Ok(Self { engine: Engine::Tesseract { exe: t.exe, tessdata: None, lang: Mutex::new(LangState::Fixed(langs)) } })
    }

    pub fn name(&self) -> String {
        match &self.engine {
            Engine::Tesseract { lang, .. } => match &*lang.lock().unwrap_or_else(|e| e.into_inner()) {
                LangState::Fixed(l) => format!("Tesseract ({l})"),
                LangState::Detect(c) => format!("Tesseract (tự chọn: {})", c.join("+")),
            },
            Engine::Ocrs { .. } => "ocrs (chữ Latin)".to_string(),
            #[cfg(windows)]
            Engine::System { lang } => format!("Windows OCR ({})", if lang.is_empty() { "mặc định" } else { lang }),
            #[cfg(target_os = "macos")]
            Engine::System { lang } => format!("macOS Vision ({})", if lang.is_empty() { "tự nhận" } else { lang }),
        }
    }

    /// Nhận diện chữ trong ảnh PNG, trả về văn bản theo dòng (không có bố cục).
    pub fn recognize_png(&self, png: &[u8]) -> Result<String> {
        Ok(self.recognize_layout_png(png)?.plain_text())
    }

    /// Nhận diện chữ trong ảnh PNG, trả về từng dòng kèm vị trí/cỡ chữ để dựng đoạn và chương
    /// (xem [`crate::layout`]).
    pub fn recognize_layout_png(&self, png: &[u8]) -> Result<PageLayout> {
        self.recognize_layout_png_with(png, false)
    }

    /// Số trang nên OCR cùng lúc: chỉ Tesseract (tiến trình riêng) chạy song song an toàn.
    pub fn parallelism(&self) -> usize {
        match &self.engine {
            Engine::Tesseract { .. } => std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 3),
            _ => 1,
        }
    }

    /// `parallel`: đang chạy nhiều trang cùng lúc nên mỗi tiến trình Tesseract chỉ dùng 1 luồng.
    pub fn recognize_layout_png_with(&self, png: &[u8], parallel: bool) -> Result<PageLayout> {
        match &self.engine {
            Engine::Tesseract { exe, tessdata, lang } => tesseract_auto(exe, tessdata.as_deref(), lang, png, parallel),
            Engine::Ocrs { engine, .. } => ocrs_recognize(engine, png),
            #[cfg(windows)]
            Engine::System { lang } => crate::winrt::ocr_layout(png, lang),
            #[cfg(target_os = "macos")]
            Engine::System { lang } => crate::macos::ocr_layout(png, lang),
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn system_engine(s: &OcrSettings) -> Result<Ocr> {
    Ok(Ocr { engine: Engine::System { lang: s.windows_lang.clone() } })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_engine(_s: &OcrSettings) -> Result<Ocr> {
    Err(anyhow!("{MISSING_MODEL_MSG}"))
}

fn ocrs_recognize(engine: &ocrs::OcrEngine, png: &[u8]) -> Result<PageLayout> {
    use ocrs::TextItem;
    let img = crate::safe::decode_image(png)?.into_rgb8();
    let (width, height) = img.dimensions();
    let source = ocrs::ImageSource::from_bytes(img.as_raw(), (width, height)).map_err(|e| anyhow!("ocrs: {e}"))?;
    let input = engine.prepare_input(source).map_err(|e| anyhow!("ocrs: {e}"))?;
    let words = engine.detect_words(&input).map_err(|e| anyhow!("ocrs: {e}"))?;
    let lines = engine.find_text_lines(&input, &words);
    let texts = engine.recognize_text(&input, &lines).map_err(|e| anyhow!("ocrs: {e}"))?;
    let mut out = Vec::new();
    for line in texts.into_iter().flatten() {
        let t = line.to_string();
        let t = t.trim();
        // Lọc vùng bị nhận nhầm (1 ký tự).
        if t.chars().count() > 1 {
            let r = line.bounding_rect();
            out.push(LayoutLine::new(t, r.left() as f32, r.top() as f32, r.width() as f32, r.height() as f32));
        }
    }
    Ok(PageLayout { width: width as f32, height: height as f32, lines: out })
}

/// Chạy Tesseract; với chế độ tự chọn thì đoán ngôn ngữ từ trang đầu rồi khóa lại cho các trang sau.
fn tesseract_auto(
    exe: &Path,
    tessdata: Option<&Path>,
    lang: &Mutex<LangState>,
    png: &[u8],
    single_thread: bool,
) -> Result<PageLayout> {
    // Chỉ giữ khóa lúc đọc/ghi trạng thái ngôn ngữ, không giữ khi chạy Tesseract (để nhiều trang chạy song song).
    let state = lang.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match state {
        LangState::Fixed(l) => tesseract(exe, tessdata, &l, png, single_thread),
        LangState::Detect(cands) => {
            let all = cands.join("+");
            let page = tesseract(exe, tessdata, &all, png, single_thread)?;
            let chosen = crate::ocr_lang::detect_text(&page.plain_text())
                .filter(|d| cands.iter().any(|c| c == d))
                .map(str::to_string)
                .or_else(|| cands.iter().find(|c| *c == "eng").cloned())
                .unwrap_or_else(|| cands[0].clone());
            let out = if chosen == all { page } else { tesseract(exe, tessdata, &chosen, png, single_thread)? };
            *lang.lock().unwrap_or_else(|e| e.into_inner()) = LangState::Fixed(chosen);
            Ok(out)
        }
    }
}

fn tesseract(exe: &Path, tessdata: Option<&Path>, langs: &str, png: &[u8], single_thread: bool) -> Result<PageLayout> {
    let mut tmp = tempfile::Builder::new().suffix(".png").tempfile()?;
    std::io::Write::write_all(&mut tmp, png)?;
    let mut cmd = hidden_command(exe);
    cmd.arg(tmp.path()).arg("stdout");
    if let Some(td) = tessdata {
        cmd.arg("--tessdata-dir").arg(td).env("TESSDATA_PREFIX", td);
    }
    cmd.args(["-l", langs, "--psm", "3", "tsv"]);
    if single_thread {
        // Nhiều tiến trình Tesseract chạy song song thì mỗi tiến trình một luồng OpenMP, tránh tranh nhân.
        cmd.env("OMP_THREAD_LIMIT", "1");
    }
    let out = cmd.output().with_context(|| format!("không chạy được {}", exe.display()))?;
    if !out.status.success() {
        bail!("Tesseract lỗi: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(parse_tesseract_tsv(&String::from_utf8_lossy(&out.stdout)))
}

/// Phân tích đầu ra TSV của Tesseract (`tesseract ... tsv`): cột
/// `level page block par line word left top width height conf text`. Mỗi (block, par, line) thành một dòng,
/// hộp dòng = hợp các hộp từ; level 1 cho kích thước trang.
pub fn parse_tesseract_tsv(tsv: &str) -> PageLayout {
    use std::collections::HashMap;
    // (block, par, line) -> (các từ, x0, y0, x1, y1, tổng conf, số từ)
    type Acc = (Vec<String>, f32, f32, f32, f32, f32, u32);
    let mut page = PageLayout::default();
    let mut order: Vec<(u32, u32, u32)> = Vec::new();
    let mut acc: HashMap<(u32, u32, u32), Acc> = HashMap::new();
    for row in tsv.lines().skip(1) {
        let c: Vec<&str> = row.splitn(12, '\t').collect();
        if c.len() < 12 {
            continue;
        }
        let num = |i: usize| c[i].trim().parse::<f32>().unwrap_or(0.0);
        let level = num(0) as u32;
        if level == 1 {
            page.width = num(8);
            page.height = num(9);
            continue;
        }
        let word = c[11].trim();
        if level != 5 || word.is_empty() {
            continue;
        }
        let key = (num(2) as u32, num(3) as u32, num(4) as u32);
        let (x, y, w, h) = (num(6), num(7), num(8), num(9));
        let e = acc.entry(key).or_insert_with(|| {
            order.push(key);
            (Vec::new(), f32::MAX, f32::MAX, f32::MIN, f32::MIN, 0.0, 0)
        });
        e.0.push(word.to_string());
        e.1 = e.1.min(x);
        e.2 = e.2.min(y);
        e.3 = e.3.max(x + w);
        e.4 = e.4.max(y + h);
        e.5 += num(10).max(0.0);
        e.6 += 1;
    }
    for key in order {
        let (words, x0, y0, x1, y1, conf, n) = &acc[&key];
        let mut line = LayoutLine::new(words.join(" "), *x0, *y0, x1 - x0, y1 - y0);
        line.conf = Some(conf / (*n as f32 * 100.0));
        if line.text.chars().any(|c| c.is_alphanumeric()) {
            page.lines.push(line);
        }
    }
    if page.width <= 0.0 || page.height <= 0.0 {
        page.width = page.lines.iter().map(|l| l.x + l.w).fold(0.0, f32::max);
        page.height = page.lines.iter().map(|l| l.y + l.h).fold(0.0, f32::max);
    }
    page
}

/// Tạo Command không bật cửa sổ console (quan trọng khi chạy trong app GUI; chỉ có tác dụng trên Windows).
pub(crate) fn hidden_command(exe: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(exe);
    crate::child_env::clean_std(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn find_tesseract(configured: &str) -> Option<PathBuf> {
    if !configured.trim().is_empty() {
        let p = PathBuf::from(configured.trim());
        return p.exists().then_some(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join(if cfg!(windows) { "tesseract.exe" } else { "tesseract" }));
        }
    }
    #[cfg(windows)]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\Tesseract-OCR\tesseract.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Tesseract-OCR\tesseract.exe"));
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join(r"Programs\Tesseract-OCR\tesseract.exe"));
            candidates.push(local.join(r"Tesseract-OCR\tesseract.exe"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        // App GUI trên macOS không thừa hưởng PATH của shell → thử các chỗ Homebrew thường cài.
        candidates.push(PathBuf::from("/opt/homebrew/bin/tesseract"));
        candidates.push(PathBuf::from("/usr/local/bin/tesseract"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn tesseract_languages(exe: &Path, tessdata: Option<&Path>) -> Vec<String> {
    let mut cmd = hidden_command(exe);
    if let Some(td) = tessdata {
        cmd.arg("--tessdata-dir").arg(td);
    }
    let Ok(out) = cmd.arg("--list-langs").output() else { return vec![] };
    // Một số bản in danh sách ra stderr.
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    text.lines()
        .skip_while(|l| !l.to_ascii_lowercase().contains("list of available"))
        .skip(1)
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && l != "osd")
        .collect()
}

pub fn status(s: &OcrSettings) -> OcrStatus {
    let comp = components_dir();
    let tess = find_tesseract_any(s, &comp);
    let tessdata_installed = installed_tessdata(&comp);
    let tesseract_langs = match &tess {
        Some(t) if t.source == "component" => tessdata_installed.clone(),
        Some(t) => tesseract_languages(&t.exe, None),
        None => vec![],
    };
    #[cfg(windows)]
    let windows_langs = crate::winrt::ocr_languages().unwrap_or_default();
    #[cfg(target_os = "macos")]
    let windows_langs = crate::macos::ocr_languages();
    #[cfg(not(any(windows, target_os = "macos")))]
    let windows_langs: Vec<String> = vec![];
    let model_dir = ocrs_model_dir(s);
    let ocrs_available = ocrs_models_present(&model_dir);
    let engine = Ocr::from_settings(s);
    let needs_component = match &engine {
        Err(e) if e.downcast_ref::<NeedsOcrPack>().is_some() => None,
        Err(_) if !ocrs_available && s.engine != "off" && s.engine != "tesseract" => Some(OCRS_COMPONENT_ID.to_string()),
        _ => None,
    };
    let active = match engine {
        Ok(o) => o.name(),
        // Chưa có gói ngôn ngữ chỉ là thiếu dữ liệu, không phải "không khả dụng".
        Err(e) if e.downcast_ref::<NeedsOcrPack>().is_some() => "Tesseract (chưa có gói ngôn ngữ)".to_string(),
        Err(e) => format!("Không khả dụng: {e}"),
    };
    OcrStatus {
        tesseract_source: tess.as_ref().map(|t| t.source.to_string()),
        tesseract_path: tess.map(|t| t.exe.display().to_string()),
        tesseract_langs,
        tessdata_installed,
        tesseract_downloadable: tesseract_downloadable(),
        windows_available: !windows_langs.is_empty(),
        windows_langs,
        ocrs_available,
        ocrs_model_dir: model_dir.display().to_string(),
        active,
        needs_component,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_tsv_tesseract_thanh_dong_co_vi_tri() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
1\t1\t0\t0\t0\t0\t0\t0\t1000\t1400\t-1\t\n\
4\t1\t1\t1\t1\t0\t100\t200\t500\t30\t-1\t\n\
5\t1\t1\t1\t1\t1\t100\t200\t100\t30\t96\tHello\n\
5\t1\t1\t1\t1\t2\t220\t205\t380\t25\t90\tworld.\n\
5\t1\t1\t1\t2\t1\t150\t240\t80\t30\t80\tNext\n\
5\t1\t1\t1\t2\t2\t240\t240\t10\t30\t-1\t \n";
        let p = parse_tesseract_tsv(tsv);
        assert_eq!((p.width, p.height), (1000.0, 1400.0));
        assert_eq!(p.lines.len(), 2);
        assert_eq!(p.lines[0].text, "Hello world.");
        assert_eq!((p.lines[0].x, p.lines[0].y, p.lines[0].w, p.lines[0].h), (100.0, 200.0, 500.0, 30.0));
        assert_eq!(p.lines[1].text, "Next");
        assert!(p.lines[0].conf.unwrap() > 0.9);
    }

    #[test]
    fn thieu_mo_hinh_bao_ro_rang() {
        let dir = tempfile::tempdir().unwrap();
        let s = OcrSettings { engine: "ocrs".into(), ocrs_model_dir: dir.path().display().to_string(), ..Default::default() };
        let err = Ocr::from_settings(&s).err().unwrap().to_string();
        assert!(err.contains("Nhận diện chữ"), "{err}");
        let st = status(&s);
        assert!(!st.ocrs_available);
        assert_eq!(st.needs_component.as_deref(), Some("ocr-latin"));
    }

    #[test]
    fn auto_khong_co_gi_thi_bao_can_tai_goi() {
        let dir = tempfile::tempdir().unwrap();
        let s = OcrSettings {
            engine: "auto".into(),
            tesseract_path: "khong-ton-tai-tesseract".into(),
            ocrs_model_dir: dir.path().display().to_string(),
            ..Default::default()
        };
        // Tesseract được cấu hình sai đường dẫn nên bị bỏ qua; chưa có mô hình ocrs.
        let r = Ocr::from_settings(&s);
        // Windows/macOS: rơi về OCR hệ điều hành.
        #[cfg(any(windows, target_os = "macos"))]
        assert!(matches!(r.unwrap().engine, Engine::System { .. }));
        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(r.err().unwrap().to_string().contains("Nhận diện chữ"));
    }

    fn fake_comp(langs: &[&str], with_exe: bool) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for l in langs {
            let dir = d.path().join(format!("tessdata-{l}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{l}.traineddata")), format!("data-{l}")).unwrap();
        }
        if with_exe {
            let t = d.path().join("ocr-tesseract");
            std::fs::create_dir_all(t.join("tessdata").join("configs")).unwrap();
            std::fs::write(
                t.join("tessdata").join("configs").join("tsv"),
                "tessedit_create_tsv 1
",
            )
            .unwrap();
            std::fs::write(t.join(if cfg!(windows) { "tesseract.exe" } else { "tesseract" }), "x").unwrap();
        }
        d
    }

    #[test]
    fn tessdata_view_gop_goi_ngon_ngu_va_cau_hinh() {
        let d = fake_comp(&["vie", "eng"], true);
        assert_eq!(installed_tessdata(d.path()), vec!["eng", "vie"]);
        assert!(bundled_tesseract(d.path()).is_some());
        let v = tessdata_view(d.path()).unwrap();
        assert_eq!(std::fs::read_to_string(v.join("eng.traineddata")).unwrap(), "data-eng");
        assert!(v.join("configs").join("tsv").is_file());
        // Gỡ gói vie → bản gộp được dọn.
        std::fs::remove_dir_all(d.path().join("tessdata-vie")).unwrap();
        let v = tessdata_view(d.path()).unwrap();
        assert!(!v.join("vie.traineddata").exists() && v.join("eng.traineddata").exists());
    }

    #[test]
    fn chon_ngon_ngu_theo_goi_y_va_bao_thieu_goi() {
        let inst = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let base = OcrSettings::default();
        // Một gói → dùng luôn; nhiều gói → tự đoán trang đầu.
        assert!(matches!(plan_langs(&base, &inst(&["eng"])).unwrap(), LangState::Fixed(l) if l == "eng"));
        assert!(matches!(plan_langs(&base, &inst(&["eng", "vie"])).unwrap(), LangState::Detect(c) if c.len() == 2));
        // Gợi ý có sẵn gói → khóa theo gợi ý.
        let s = OcrSettings { lang_hint: Some("vie".into()), ..Default::default() };
        assert!(matches!(plan_langs(&s, &inst(&["eng", "vie"])).unwrap(), LangState::Fixed(l) if l == "vie"));
        // Gợi ý thiếu gói → lỗi need-ocr-pack; "Bỏ qua" thì dùng gói có.
        let s = OcrSettings { lang_hint: Some("chi_sim".into()), ..Default::default() };
        let e = plan_langs(&s, &inst(&["eng"])).err().unwrap();
        let n = e.downcast_ref::<NeedsOcrPack>().unwrap();
        assert_eq!((n.lang.as_str(), n.ids.clone()), ("chi_sim", vec!["tessdata-chi_sim".to_string()]));
        assert!(n.to_string().starts_with("need-ocr-pack:chi_sim:tessdata-chi_sim:"));
        let s = OcrSettings { lang_hint: Some("chi_sim".into()), skip_pack_prompt: true, ..Default::default() };
        assert!(matches!(plan_langs(&s, &inst(&["eng"])).unwrap(), LangState::Fixed(l) if l == "eng"));
        // Người dùng đã chọn cụ thể thì giữ nguyên.
        let s = OcrSettings { tesseract_langs: "eng+vie".into(), lang_hint: Some("jpn".into()), ..Default::default() };
        assert!(matches!(plan_langs(&s, &[]).unwrap(), LangState::Fixed(l) if l == "eng+vie"));
        // Chưa có gói nào → cần tải (mặc định tiếng Anh).
        assert!(plan_langs(&base, &[]).err().unwrap().downcast_ref::<NeedsOcrPack>().is_some());
    }
}
