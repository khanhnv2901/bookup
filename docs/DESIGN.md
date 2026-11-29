# BookUp — Tài liệu thiết kế chi tiết

> Phần mềm đọc / nghe sách viết bằng Rust: nhập sách (PDF, EPUB, DOCX, TXT, ảnh scan), tự nhận diện chữ (OCR) thành bản mềm, đọc trực tiếp, dịch sang tiếng Việt, nghe dạng sách nói, xuất ra nhiều định dạng — kể cả các định dạng "ngụy trang" (Excel, Google Sheets, VS Code, log, email...) cho dân văn phòng.

Phiên bản tài liệu: 1.0 — 2026-11-29. Tài liệu này là **nguồn sự thật duy nhất** cho các session code. Khi code khác tài liệu, hoặc sửa code cho khớp, hoặc cập nhật tài liệu trong cùng commit và nêu lý do.

---

## 1. Mục tiêu và phạm vi

### 1.1 Tính năng bắt buộc (MVP)

| # | Tính năng | Ghi chú |
|---|-----------|---------|
| F1 | Nhập sách: PDF, EPUB, DOCX, TXT, MD, HTML, ảnh (PNG/JPG/TIFF/BMP/WEBP/GIF), thư mục ảnh | MOBI/AZW3/DOC: báo lỗi có hướng dẫn chuyển đổi (Calibre / Word) |
| F2 | Tự nhận diện chữ (OCR) cho PDF scan và ảnh | Tesseract nếu có, nếu không dùng Windows OCR có sẵn |
| F3 | Dựng lại bản mềm: đoạn văn, chương, mục lục | Ghép dòng PDF, bỏ header/footer, số trang |
| F4 | Đọc trực tiếp trong app | Mục lục, nhớ vị trí đọc, cỡ chữ, theme sáng/sepia/tối |
| F5 | Dịch sang tiếng Việt | Google miễn phí (mặc định) hoặc Claude / API kiểu OpenAI; dịch theo chương hoặc cả sách, lưu lại |
| F6 | Xem bản gốc / bản dịch / song ngữ | Căn theo từng đoạn |

### 1.2 Tính năng nâng cao

| # | Tính năng | Ghi chú |
|---|-----------|---------|
| A1 | Sách nói: đọc to bản gốc hoặc bản dịch | Edge neural TTS online (Hoài My, Nam Minh), dự phòng giọng Windows offline |
| A2 | Xuất sách nói ra file MP3 theo chương | |
| A3 | Xuất bản mềm: TXT, MD, HTML, EPUB | |
| A4 | Xuất "ngụy trang": XLSX, CSV (Google Sheets), .py, .ts, .java, .sql, .log, .json, .eml, biên bản họp | Xem §8 |
| A5 | Chế độ ngụy trang ngay trong app (skin): Excel, VS Code, Word, Outlook, Terminal, Teams-chat | Xem §9 |
| A6 | Phím sếp (boss key) | Một phím ẩn sạch nội dung sách, chỉ còn "màn hình làm việc" |

### 1.3 Ngoài phạm vi v1

- Đồng bộ đám mây, tài khoản người dùng, bản mobile.
- Sách có DRM (Kindle/Adobe) — không gỡ DRM.
- Đẩy trực tiếp lên Google Sheets qua API (v1 xuất CSV/XLSX rồi người dùng import).
- Các ngôn ngữ đích khác tiếng Việt: code hỗ trợ tham số `target_lang`, UI v1 chỉ hiện "Tiếng Việt".

### 1.4 Nền tảng

- Windows 10/11 x64 là mục tiêu chính (OCR Windows, render PDF, giọng Windows dùng WinRT).
- Code lõi biên dịch được trên Linux/macOS (các phần WinRT đặt sau `#[cfg(windows)]`), nhưng không cam kết tính năng OCR PDF scan ngoài Windows.

---

## 2. Quyết định kiến trúc (đã chốt với người dùng)

| Chủ đề | Lựa chọn | Lý do |
|--------|----------|-------|
| Ngôn ngữ | Rust (edition 2021, toolchain stable MSVC) | Yêu cầu |
| Giao diện | **Tauri 2** + HTML/CSS/JS thuần (không bundler, không framework) | Skin ngụy trang cần giống thật → HTML/CSS dễ nhất; build bằng `cargo` thuần, không cần Node |
| Dịch | **Google free mặc định + LLM tùy chọn** (Claude / OpenAI-compatible) | Miễn phí ngay, chất lượng cao khi có key |
| TTS | **Edge TTS online**, dự phòng giọng Windows | Giọng Việt tự nhiên, miễn phí |
| OCR | Tesseract CLI (nếu cài) → Windows.Media.Ocr | Không bắt buộc cài thêm |
| Render PDF scan | Windows.Data.Pdf (WinRT) | Có sẵn trong Windows, render mọi PDF (kể cả CCITT/JBIG2/JPX) |
| Lưu trữ | File JSON trong `%APPDATA%\BookUp` | Đơn giản, dễ debug, không cần DB |

---

## 3. Cấu trúc repo

```
bookup/
├─ Cargo.toml                  # workspace
├─ docs/DESIGN.md              # tài liệu này
├─ crates/
│  ├─ bookup-core/             # thư viện lõi, KHÔNG phụ thuộc Tauri
│  │  └─ src/
│  │     ├─ lib.rs
│  │     ├─ model.rs           # Book, Chapter, Translation, BookMeta, Progress, ContentMode
│  │     ├─ settings.rs        # Settings, OcrSettings
│  │     ├─ library.rs         # lưu/đọc thư viện trên đĩa
│  │     ├─ text.rs            # ghép dòng, tách câu, chia chương, slug, decode
│  │     ├─ ocr.rs             # chọn engine OCR, Tesseract CLI
│  │     ├─ winrt.rs           # (Windows) render PDF, Windows OCR, giọng Windows
│  │     ├─ translate.rs       # Google / Claude / OpenAI-compatible
│  │     ├─ tts.rs             # Edge TTS (WebSocket) + Windows
│  │     ├─ import/{mod,pdf,epub,docx,html,images}.rs
│  │     └─ export/{mod,plain,disguise}.rs
│  └─ bookup-cli/              # CLI để test lõi không cần GUI
├─ src-tauri/                  # app desktop (Tauri 2)
│  ├─ Cargo.toml, build.rs, tauri.conf.json
│  ├─ capabilities/default.json
│  ├─ icons/icon.ico (+ png)
│  └─ src/{main.rs, lib.rs, commands.rs, state.rs}
└─ ui/                         # frontend tĩnh (frontendDist của Tauri)
   ├─ index.html
   ├─ css/{app.css, skins.css}
   └─ js/{api.js, mock.js, app.js, library.js, reader.js, settings.js, player.js, skins/*.js}
```

### 3.1 Trạng thái hiện tại (sau S1, 2026-11-29)

`bookup-core` và `bookup-cli` **biên dịch sạch và chạy được thật** trên Windows (rustc stable MSVC). `cargo test -p bookup-core`: 8 unit test + 12 test tích hợp (`tests/pipeline.rs`) xanh, 2 test mạng `#[ignore]`. `cargo clippy -p bookup-core -p bookup-cli --all-targets` chỉ còn 2 gợi ý nhỏ (`chunks_exact`).

- Đã kiểm tra API thật của các crate (bản nháp đoán đúng gần hết, không phải đổi version): `pdf-extract 0.7`, `lopdf 0.34` (`get_toc`), `windows 0.58` WinRT, `tokio-tungstenite 0.24`, `rust_xlsxwriter 0.79` đều giữ nguyên.
- Workspace: **member `src-tauri` tạm bị bỏ khỏi `Cargo.toml` gốc** (thư mục chưa tồn tại); S3 thêm lại `"src-tauri"` khi tạo.
- Đã thêm so với bản nháp: `export/disguise.rs`, `bookup-cli`, `translate::translate_chapter` (luồng §7.5 dùng chung cho CLI và Tauri), `tts::system_voices()` / `tts::SystemVoice` (đa nền tảng; trả rỗng ngoài Windows — thay cho `winrt::system_voices()` vốn là `pub(crate)`).
- Lỗi đã sửa khi chạy thật: `html::decode_entities` panic khi gặp ký tự đa byte (`»`) ngay sau `&`; `split_sentences` gộp nhầm câu CJK ngắn; docstring Python chứa dấu gạch chéo ngược làm hỏng cú pháp → dùng docstring thô `r"""`.
- **Chưa chạy được: Edge TTS** — endpoint trả `403 Forbidden` (xem §6.4). Giọng Windows hoạt động (WAV) nhưng máy thử chưa có giọng `vi-VN`.
- Chưa kiểm chứng: Claude / OpenAI-compatible (không có key), Tesseract (chưa cài; Windows OCR đã chạy thật với PDF scan), `bookup speak` ra MP3.
- Project Gutenberg đang bảo trì (503) lúc thử, nên dùng sách public domain (1915) từ archive.org: `aliceinwonderlan00gersrich` (EPUB 152 "chương" vì mỗi trang scan là một spine item; PDF 168 trang có text layer + 25 trang OCR bằng Windows OCR).

### 3.2 Trạng thái sau S3 (2026-11-29)

App Tauri 2 (`src-tauri`, package `bookup-app`) **biên dịch sạch và chạy thật**: `cargo run -p bookup-app`. Đã kiểm thử đầu-cuối trong cửa sổ thật (điều khiển WebView2 qua CDP + hộp thoại hệ thống thật): nhập EPUB (kéo-thả giả lập bằng event `file-dropped`) và PDF có OCR Windows (progress hiện đúng), đọc, dịch chương bằng Google (✓ ở mục lục), `translate_book` + hủy (`translate-done` có `error` chứa "hủy"), `translate_text`, nghe bằng giọng Windows en-US (Edge 403 → tự rơi về Windows), skin Excel (`set_window_title` đổi tiêu đề cửa sổ), phím sếp F12/`` ` ``, xuất XLSX và EPUB tiếng Việt qua hộp thoại lưu thật (cả hai file mở/parse lại được; EPUB nhập lại vào app thấy tiếng Việt), xuất sách nói (hộp thoại chọn thư mục thật, WAV theo chương, hủy giữa chừng). `cargo test -p bookup-core` vẫn xanh.

Chưa kiểm chứng: kéo-thả thật từ Explorer (chỉ phát lại event `file-dropped` từ JS; handler Rust `WindowEvent::DragDrop` đã biên dịch nhưng chưa thấy chạy), Edge TTS, Claude/OpenAI-compatible, Tesseract, giọng `vi-VN`, bản `--release`, mở file XLSX bằng Excel thật (chỉ kiểm tra ZIP/XML hợp lệ), phát âm thanh nghe bằng tai (chỉ xác nhận `Audio.play()` được gọi với blob WAV).

Chỗ lệch / quyết định so với thiết kế gốc:

- **`tts_speak` với giọng Windows**: UI truyền `name` giọng (vd `Microsoft Zira`). Core chỉ chọn giọng Windows theo *mã ngôn ngữ*, nên app tra `name` trong `tts::system_voices()` rồi ép `tts_engine = "windows"` với mã ngôn ngữ đó. Hệ quả: các giọng cùng ngôn ngữ (David/Zira/Mark) hiện **nghe giống nhau** (giọng đầu tiên khớp ngôn ngữ). Sửa triệt để cần thêm `winrt::speak_wav` nhận tên giọng (đụng `crates/`, để sau). Không sửa `crates/` trong S3.
- **DevTools**: không thêm feature `devtools` của Tauri, nên bản release không có DevTools. Bản debug thử F12 thật: DevTools không mở (trang đã `preventDefault`).
- **`export_audiobook`**: hộp thoại chọn thư mục và kiểm tra "chưa dịch" chạy trước, trả đường dẫn thư mục ngay; phần tổng hợp chạy nền. Chương không có đoạn thì bỏ qua; tên file `NN - <tên>.<mp3|wav>` (tên được làm sạch ký tự cấm trên Windows).
- **`translate_book`** tính `done/total` theo đoạn của cả phiên (gồm tiêu đề chương), bỏ qua chương đã dịch xong. Cờ hủy được reset ở đầu mỗi lần dịch.
- **`reveal_path`** mở thẳng thư mục nếu `path` là thư mục (dùng cho sách nói), ngược lại `explorer /select,`.
- **Cửa sổ** thêm `minWidth/minHeight` (900×600); `bundle.active = false` (chưa có installer); `csp: null` (frontend tĩnh nội bộ, không tải script ngoài).
- **Crate**: `bookup-app` có `[lib]` (`bookup_app_lib`) + `[[bin]]` để `main.rs` chỉ gọi `run()`. `tauri-plugin-dialog` kéo theo `tauri-plugin-fs` (phụ thuộc bắc cầu, không cấp quyền fs cho frontend).
- Icon tạo bằng `src-tauri/icons/make_icons.py` (Python thuần), có thể thay bằng icon thật.
- Thư viện dùng `Library::default_root()` (`%APPDATA%\BookUp`), không dùng `app_data_dir` của Tauri, để CLI và app chung dữ liệu.

---

## 4. Mô hình dữ liệu (`model.rs`)

```rust
struct Chapter { title: String, paragraphs: Vec<String> }

struct Book {
    id: String,              // "<slug>-<6 hex>", chỉ [a-z0-9-]
    title: String,
    author: Option<String>,
    source_file: String,     // đường dẫn file gốc
    format: String,          // pdf|epub|docx|txt|md|html|image|images
    imported_at: String,     // RFC3339
    ocr_pages: usize,        // số trang đã OCR
    chapters: Vec<Chapter>,
}

// Bản dịch căn 1-1 theo đoạn: chapters[i][j] là bản dịch đoạn j chương i (None = chưa dịch)
struct Translation {
    lang: String,
    chapter_titles: Vec<Option<String>>,
    chapters: Vec<Vec<Option<String>>>,
}

struct Progress { chapter: usize, paragraph: usize, updated_at: String }

struct BookMeta {            // dùng cho màn hình thư viện
    id, title, author, format, imported_at,
    chapters: usize, paragraphs: usize, words: usize, ocr_pages: usize,
    translations: Vec<(String /*lang*/, u8 /*% đã dịch*/)>,
    progress: Option<Progress>,
}

enum ContentMode { Original, Translated, Bilingual }   // serde: "original"|"translated"|"bilingual"
```

Quy tắc:

- Đoạn văn là đơn vị nhỏ nhất cho dịch, TTS, đánh dấu vị trí đọc. Không lưu đoạn rỗng.
- `Translated`: đoạn chưa dịch thì lấy bản gốc. `Bilingual`: gốc rồi dịch xen kẽ.
- Chương > 12.000 từ tự chia nhỏ ~5.000 từ/phần (tiêu đề "<tên chương> 1, 2...").

---

## 5. Lưu trữ (`library.rs`)

```
%APPDATA%\BookUp\
├─ settings.json
└─ books\<id>\
   ├─ book.json
   ├─ translation.<lang>.json
   └─ progress.json
```

- Ghi file theo kiểu atomic: ghi `*.json.tmp` rồi `rename`.
- `id` được kiểm tra `[A-Za-z0-9-]+` trước khi ghép đường dẫn (chống path traversal).
- `list()` sắp xếp theo lần đọc gần nhất (progress.updated_at) rồi ngày nhập.
- API key lưu plaintext trong `settings.json` (v1). Ghi rõ trong màn hình Cài đặt.

### 5.1 Settings

```rust
struct Settings {
    target_lang: String,          // "vi"
    translator: String,           // "google" | "claude" | "openai"
    claude_api_key: String,
    claude_model: String,         // mặc định "claude-opus-5-5"
    openai_base_url: String,      // mặc định "https://api.openai.com/v1"
    openai_api_key: String,
    openai_model: String,
    tts_engine: String,           // "edge" | "windows"
    tts_voice: String,            // giọng đọc bản dịch, mặc định "vi-VN-HoaiMyNeural"
    tts_voice_original: String,   // giọng đọc bản gốc, mặc định "en-US-AriaNeural"
    tts_rate: i32,                // % (-50..100)
    ocr: OcrSettings { engine /*auto|tesseract|windows|off*/, tesseract_path, tesseract_langs /*"eng"*/,
                       windows_lang /*"" = theo hệ thống*/, min_chars_per_page /*30*/ },
}
```

Mọi trường có `#[serde(default)]` để file cũ vẫn đọc được.

---

## 6. Lõi `bookup-core` — đặc tả từng module

### 6.1 Nhập sách (`import`)

Hàm vào duy nhất:

```rust
pub fn import_file(path: &Path, ocr: &OcrSettings, progress: ProgressFn) -> Result<Book>
pub struct ImportProgress { stage: String /*read|extract|ocr|layout*/, current: usize, total: usize, message: String }
pub type ProgressFn<'a> = &'a (dyn Fn(ImportProgress) + Send + Sync);
```

Hàm chạy đồng bộ (blocking) — tầng Tauri gọi trong `spawn_blocking`.

| Định dạng | Cách xử lý |
|-----------|-----------|
| PDF | 1) `pdf-extract` lấy chữ từng trang (bọc `catch_unwind` vì crate có thể panic). 2) Trang có < `min_chars_per_page` ký tự không trắng → render PNG rộng 2000px bằng WinRT → OCR. Nếu > 50% trang cần OCR mà không có engine → lỗi; nếu ít hơn (trang bìa/trắng) → bỏ qua. 3) Bỏ header/footer lặp: dòng đầu/cuối trang (bỏ chữ số) xuất hiện ≥ max(3, n/3) trang. 4) Chia chương theo bookmark cấp cao nhất (`lopdf` TOC); không có thì theo tiêu đề nhận diện được; không có nữa thì mỗi 10 trang ("Trang 1–10"). 5) Title/Author từ Info dict (UTF-16BE hoặc PDFDocEncoding). |
| EPUB | zip → `META-INF/container.xml` → OPF → spine (bỏ `linear="no"`). Tiêu đề chương: nav (EPUB3) → NCX (EPUB2) → heading đầu → `<title>`. XHTML → khối văn bản bằng parser trạng thái riêng (`import/html.rs`), bỏ script/style/head/nav/svg. Bỏ chương rỗng (bìa). |
| DOCX | `word/document.xml`: mỗi `w:p` một đoạn; style Title/Heading1/Heading2 là tiêu đề chương (cần ≥ 2); không thì `detect_chapters`. Title/creator từ `docProps/core.xml`. |
| TXT/MD | Decode (BOM UTF-8/16, fallback UTF-8 → Latin-1). Tách theo dòng trống; file "mỗi dòng một đoạn" thì tách theo dòng. MD: `# ` đầu là tiêu đề sách. `detect_chapters`. |
| HTML | Parser `html.rs`; h1/h2 (≥ 2) là chương. |
| Ảnh / thư mục ảnh | Sắp xếp tên tự nhiên (trang2 < trang10), chuyển xám → PNG → OCR → `lines_to_paragraphs` → `detect_chapters`. |

`text.rs`:

- `lines_to_paragraphs`: ghép dòng; ngắt đoạn khi gặp dòng trống, hoặc dòng trước kết thúc bằng dấu câu và ngắn hơn 70% độ dài dòng "đầy" (phân vị 80%); nối chữ gạch nối cuối dòng (`exam-` + `ple`); không chèn khoảng trắng giữa hai ký tự CJK; bỏ dòng chỉ là số trang.
- `detect_chapters`: regex tiêu đề (Chapter/Chương/Part/Phần/Prologue/Lời mở đầu/第…章/`# `), đoạn ≤ 90 ký tự; cần ≥ 2 tiêu đề, nếu không chia ~3.000 từ/phần ("Phần N").
- `split_sentences`, `chunk_text(max_chars)`, `wrap(width)`, `word_count` (CJK đếm theo ký tự), `slugify` (bỏ dấu tiếng Việt).

### 6.2 OCR (`ocr.rs`, `winrt.rs`)

- `Ocr::from_settings(&OcrSettings) -> Result<Ocr>`; `ocr.recognize_png(&[u8]) -> Result<String>` (văn bản theo dòng); `ocr.name()`.
- `auto`: Tesseract (tìm theo: đường dẫn cấu hình → PATH → `C:\Program Files\Tesseract-OCR` → `%LOCALAPPDATA%\Programs\Tesseract-OCR`) → Windows OCR.
- Tesseract: ghi PNG vào file tạm, chạy `tesseract <file> stdout -l <langs> --psm 3` với cờ `CREATE_NO_WINDOW` (không nháy console trong app GUI).
- Windows OCR: thu nhỏ ảnh nếu vượt `OcrEngine::MaxImageDimension`, decode → `SoftwareBitmap` Bgra8 → `RecognizeAsync`. Ngôn ngữ: `windows_lang` hoặc theo hồ sơ người dùng; báo lỗi rõ ràng nếu chưa cài gói ngôn ngữ.
- `ocr::status(&OcrSettings) -> OcrStatus { tesseract_path, tesseract_langs, windows_available, windows_langs, active }` cho màn hình Cài đặt.
- Gợi ý cài Tesseract trong UI: `winget install UB-Mannheim.TesseractOCR` (+ gói ngôn ngữ).

### 6.3 Dịch (`translate.rs`)

```rust
Translator::from_settings(&Settings) -> Result<Translator>
translator.make_batches(Vec<(usize, String)>) -> Vec<Vec<(usize, String)>>   // theo batch_chars()
translator.translate_batch(&[String]).await -> Result<Vec<String>>           // cùng số phần tử, cùng thứ tự
translator.provider_name()
translate::translate_chapter(&Library, &Book, &mut Translation, chapter, &Translator, &AtomicBool /*hủy*/, &dyn Fn(done, total)).await -> Result<()>   // §7.5, lưu sau mỗi lô
```

| Provider | Chi tiết |
|----------|----------|
| Google | `POST https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=<lang>&dt=t`, body form `q=<các đoạn nối bằng \n>`. Ghép `[0][*][0]`, tách lại theo `\n`. Lô ≤ 4.000 ký tự. Nếu POST bị từ chối khi test, chuyển sang GET với lô nhỏ hơn (URL ≤ ~8 KB sau mã hóa). |
| Claude | Raw HTTP (Rust chưa có SDK chính thức): `POST https://api.anthropic.com/v1/messages`, header `x-api-key`, `anthropic-version: 2026-10-21`, `anthropic-beta: server-side-fallback-2026-07-01`; body `{model, max_tokens: 16000, system, messages:[{role:"user", content:<JSON array các đoạn>}], fallbacks:"default"}`. Model mặc định `claude-opus-5-5` (người dùng đổi được). Kiểm tra `stop_reason == "refusal"` trước khi đọc `content`; chỉ lấy block `type=="text"`. Không gửi `temperature`/`thinking`. Lô ≤ 6.000 ký tự. |
| OpenAI-compatible | `POST {base}/chat/completions` `{model, messages:[system,user]}` → `choices[0].message.content`. Dùng cho OpenAI, OpenRouter, Ollama, LM Studio. |

Quy tắc chung:

- System prompt: dịch văn học tự nhiên, giữ giọng văn, thống nhất tên riêng, không thêm ghi chú; trả về **chỉ** mảng JSON chuỗi cùng số phần tử. Parse mảng giữa `[` đầu và `]` cuối (chịu được ```json fences).
- Lệch số phần tử hoặc lỗi format → dịch lại từng đoạn. Đoạn dài hơn kích thước lô → `chunk_text` rồi nối.
- Retry tối đa 2 lần, backoff 2s/4s, cho 429/5xx/lỗi mạng.
- Tiêu đề chương được dịch cùng lô đầu tiên của chương (phần tử đầu mảng), lưu vào `chapter_titles`.
- Sau **mỗi lô** lưu `translation.<lang>.json` để không mất công khi tắt app giữa chừng.
- Không gửi dữ liệu cá nhân nào ngoài nội dung sách.

### 6.4 Sách nói (`tts.rs`)

```rust
tts::synthesize(&Settings, text, voice).await -> Result<Audio{bytes, mime}>      // một đoạn
tts::synthesize_long(&Settings, &[String], voice).await -> Result<Audio>         // cả chương
tts::edge_voices() -> Vec<VoiceInfo{id,label,lang}>
tts::system_voices() -> Vec<SystemVoice{name,lang}>                              // Windows; nơi khác rỗng
```

- **Edge TTS** (WebSocket `wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1`):
  - Query: `TrustedClientToken=6A5AA1D4EAFF4E9FB37E23D68491D6F4`, `Sec-MS-GEC=<SHA256 hex HOA của "<ticks><token>">` với ticks = (unix + 11644473600) làm tròn xuống bội 300, nhân 10^7; `Sec-MS-GEC-Version=1-130.0.2849.68`; `ConnectionId=<uuid không gạch>`.
  - Header: Origin `chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold`, User-Agent Edge 130, Cookie `muid=<32 hex>`.
  - Gửi `speech.config` (outputFormat `audio-24khz-48kbitrate-mono-mp3`) rồi SSML (`<prosody rate='+N%'>`, escape XML). Nhận binary: 2 byte đầu = độ dài header (big-endian); header chứa `Path:audio` → phần sau là MP3. Dừng khi text chứa `Path:turn.end`. Timeout kết nối 15s, mỗi gói 30s.
  - Chuỗi văn bản mỗi request ≤ ~2.500 ký tự. MP3 của nhiều request nối thẳng byte được.
  - Microsoft có thể đổi giao thức; nếu lỗi 403, cập nhật `CHROMIUM_FULL_VERSION` theo dự án `edge-tts` (Python) mới nhất.
  - **Tình trạng 2026-11-29: vẫn 403.** Đã cập nhật `CHROMIUM_FULL_VERSION` lên `143.0.3650.75` (khớp `edge-tts` 7.3.1) nhưng chưa đủ: bản `edge-tts` mới dùng `Sec-MS-GEC-Version=2-<ver>` và token v2 dạng `<16 hex>-<64 hex>` (SHA-256 + một băm CS64 tùy biến) thay cho SHA-256 thuần `1-<ver>` ở đây. Chưa port v2 (cần quyết định riêng vì là cơ chế chống lạm dụng của dịch vụ). Trong lúc đó `synthesize` rơi về giọng Windows; người dùng cần cài gói giọng `vi-VN` (Settings > Time & Language > Speech).
- **Windows**: `SpeechSynthesizer` chọn giọng theo mã ngôn ngữ (`vi-VN` lấy từ tên giọng Edge), `SpeakingRate = 1 + rate/100`, trả WAV.
- Edge lỗi → tự rơi về Windows; cả hai lỗi → báo cả hai lý do.

### 6.5 Xuất (`export`)

```rust
export::formats() -> Vec<FormatInfo{id,label,ext,group /*normal|disguise*/,description}>
export::export(&Book, Option<&Translation>, ContentMode, format_id, out_path) -> Result<()>
export::suggested_file_name(&Book, format_id) -> String
```

Chưa dịch mà chọn `translated`/`bilingual` → lỗi "Sách chưa được dịch". Định dạng thường xem §8.1, ngụy trang xem §8.2.

---

## 7. Ứng dụng Tauri (`src-tauri`)

### 7.1 Cấu hình

- `tauri = "2"`, `tauri-build = "2"`, `tauri-plugin-dialog = "2"`. Không dùng Tauri CLI/Node: `frontendDist: "../ui"`, `withGlobalTauri: true`, chạy bằng `cargo run -p bookup-app`, đóng gói bằng `cargo build --release` (installer để sau).
- `identifier: "vn.bookup.app"`, cửa sổ 1280×820, tên "BookUp".
- Capabilities `default.json`: `core:default`, `core:window:allow-set-title`, `dialog:default`.
- Icon: `icons/icon.ico` (+ `32x32.png`, `128x128.png`, `icon.png`) — tự tạo bằng script (vd Python thuần) nếu chưa có; thiếu icon thì `tauri-build` báo lỗi.
- Hộp thoại mở/lưu file gọi phía Rust (`tauri_plugin_dialog::DialogExt`, `blocking_pick_file`/`blocking_save_file` trong `spawn_blocking`) để frontend không cần JS binding của plugin.
- Kéo-thả file: bắt `WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. })` phía Rust → emit `file-dropped { paths }`.

### 7.2 State

```rust
struct AppState {
    library: Library,                 // root = app_data_dir hoặc Library::default_root()
    settings: Mutex<Settings>,
    cancel_translate: AtomicBool,
    cancel_audiobook: AtomicBool,
}
```

### 7.3 Hợp đồng command (frontend gọi `window.__TAURI__.core.invoke(name, args)`)

Tất cả trả `Result<T, String>` (thông điệp lỗi tiếng Việt, đọc được). Tham số JS dùng **camelCase** (Tauri tự map sang snake_case).

| Command | Tham số | Trả về | Ghi chú |
|---------|---------|--------|---------|
| `get_settings` | – | `Settings` | |
| `save_settings` | `settings` | `()` | Ghi đĩa ngay |
| `ocr_status` | – | `OcrStatus` | |
| `tts_voices` | – | `{ edge: VoiceInfo[], system: SystemVoice[] }` | |
| `list_books` | – | `BookMeta[]` | |
| `pick_book_file` | – | `string \| null` | Hộp thoại mở, filter theo `SUPPORTED_EXTENSIONS` |
| `pick_folder` | – | `string \| null` | Thư mục ảnh |
| `import_book` | `path` | `BookMeta` | `spawn_blocking`; emit `import-progress` |
| `get_book` | `id` | `Book` | |
| `delete_book` | `id` | `()` | Frontend tự hỏi xác nhận trước |
| `get_translation` | `id`, `lang?` | `Translation` | `lang` mặc định `settings.target_lang` |
| `translate_chapter` | `id`, `chapter` | `Translation` (toàn bộ, đã cập nhật) | Chỉ dịch đoạn còn `None`; emit `translate-progress` |
| `translate_book` | `id` | `()` | Chạy nền (`tauri::async_runtime::spawn`), tuần tự từng chương; emit `translate-progress`, kết thúc emit `translate-done { bookId, ok, error? }` |
| `cancel_translation` | – | `()` | Đặt cờ; dừng sau lô hiện tại |
| `tts_speak` | `text`, `voice?` | `{ mime, base64 }` | |
| `save_progress` | `id`, `chapter`, `paragraph` | `()` | Frontend gọi có debounce ~1s |
| `export_formats` | – | `FormatInfo[]` | |
| `export_book` | `id`, `format`, `mode` | `string \| null` (đường dẫn đã lưu) | Hộp thoại lưu với `suggested_file_name`; null nếu hủy |
| `export_audiobook` | `id`, `mode` (`original`/`translated`), `voice?` | `string \| null` (thư mục) | Chạy nền; mỗi chương một file `NN - <tên>.mp3`; emit `audiobook-progress`; hủy bằng `cancel_audiobook` |
| `cancel_audiobook` | – | `()` | |
| `reveal_path` | `path` | `()` | `explorer /select,<path>` |
| `set_window_title` | `title` | `()` | Dùng cho skin ngụy trang |
| `translate_text` | `text` | `string` | **Bổ sung bởi S2** cho nút "Thử dịch" ở Cài đặt (§9.2.5): dịch một câu bằng translator hiện hành (UI đã `save_settings` ngay trước đó). Hợp đồng gốc không có command nào dịch văn bản tự do. |

### 7.4 Sự kiện (Rust → JS, `window.__TAURI__.event.listen`)

| Event | Payload |
|-------|---------|
| `import-progress` | `{ stage, current, total, message }` |
| `translate-progress` | `{ bookId, chapter, done, total, message }` (done/total tính theo đoạn của toàn phiên dịch) |
| `translate-done` | `{ bookId, ok, error? }` |
| `audiobook-progress` | `{ bookId, chapter, total, message }` |
| `audiobook-done` | `{ bookId, ok, path?, error? }` |
| `file-dropped` | `{ paths: string[] }` |

### 7.5 Luồng dịch một chương (tham chiếu)

1. Lấy `Book`, `Translation` (load + `fit_to`).
2. Gom `(index, text)` các đoạn `None`; nếu `chapter_titles[c]` là None thì chèn tiêu đề làm phần tử đầu (index đặc biệt).
3. `make_batches` → với từng lô: kiểm tra cờ hủy → `translate_batch` → ghi vào Translation → `save_translation` → emit progress.
4. Trả Translation mới.

---

## 8. Định dạng xuất

### 8.1 Định dạng thường

| id | Nội dung |
|----|----------|
| `txt` | UTF-8 có BOM; tiêu đề sách, tác giả, mỗi chương: TIÊU ĐỀ IN HOA + đoạn cách nhau một dòng trống |
| `md` | `# Tên sách`, mục lục đánh số, `## Chương` |
| `html` | Một trang tự chứa, CSS đọc sách, mục lục neo, hỗ trợ dark mode |
| `epub` | EPUB 3 tối giản: `mimetype` (stored, đầu tiên), container.xml, content.opf, nav.xhtml, `chNNNN.xhtml`; `dc:language` = `vi` nếu là bản dịch |

### 8.2 Định dạng ngụy trang (`export/disguise.rs`)

Nguyên tắc chung:

- Dữ liệu giả sinh bằng RNG xác định (xorshift, seed = hash `book.id`) → xuất lại ra cùng kết quả.
- Nội dung sách phải **đọc liền mạch** theo thứ tự, không bị cắt giữa từ; chương đánh dấu rõ nhưng "trông hợp lệ".
- Tên file gợi ý trông như tài liệu công việc (đã có trong `suggested_file_name`).

| id | Hình thức | Chi tiết |
|----|-----------|----------|
| `xlsx` | "Báo cáo chi phí Q4" | Sheet `Data`: cột `STT, Ngày, Mã hạng mục, Bộ phận, Trạng thái, Số tiền (VNĐ), Ghi chú`. Mỗi dòng = một cụm câu ≤ 220 ký tự ở cột Ghi chú; cột khác là dữ liệu giả hợp lý (ngày làm việc tăng dần, mã `CP-2026-0001`, bộ phận Kế toán/Kinh doanh/IT/Hành chính/Marketing, trạng thái Đã duyệt/Chờ duyệt/Đang xử lý, số tiền định dạng `#,##0`). Đầu chương: một dòng in đậm `== <tên chương> ==` ở cột Ghi chú, Trạng thái = "Nhóm". Header màu xanh đậm chữ trắng, freeze dòng 1, autofilter, cột G rộng ~120. Sheet `Tổng hợp`: bảng theo bộ phận dùng công thức `SUMIF` trỏ sang `Data` — mở lên trông như báo cáo thật. Dùng `rust_xlsxwriter`. |
| `csv` | Như `xlsx` sheet Data | UTF-8 có BOM, quote đúng chuẩn RFC 4180. Dùng để import vào Google Sheets. |
| `py` | Module ETL | Docstring module; mỗi chương: comment khung `# ---- <tên chương> ----` rồi các hàm `process_<noun>_<nnn>(records: list[dict]) -> list[dict]` có docstring chứa 1–3 đoạn (wrap 76 cột), thân hàm 4–8 dòng code giả hợp lệ cú pháp. |
| `ts` | Service TypeScript | JSDoc `/** ... */` (mỗi dòng ` * `) trước `export async function handle<Noun><nnn>(req: Request): Promise<Response> { ... }`. |
| `java` | Class `LedgerReconciliationService` | Javadoc trước các method `public List<Record> reconcile<Noun><nnn>(List<Record> input)`. |
| `sql` | Migration | `-- ` comment (wrap 90) trước các `CREATE TABLE IF NOT EXISTS` / `INSERT INTO ... VALUES` / `CREATE INDEX` giả. |
| `log` | Log server | Mỗi câu một dòng: `2026-11-29 09:15:02.341 INFO  [worker-3] c.v.sync.LedgerProcessor - <câu>`; thời gian tăng 0.2–3s; thỉnh thoảng chèn dòng DEBUG/WARN giả ngắn (≤ 5%); đầu chương là dòng `INFO ... === Starting job: <tên chương> ===`. |
| `json` | File cấu hình | `{ "version": "2.4.1", "generatedAt": ..., "modules": [ { "id": "mod-001", "name": <tên chương>, "enabled": true, "retry": 3, "description": [<các đoạn>] } ] }`, pretty-print 2 khoảng trắng. |
| `eml` | Email công việc | Header MIME đầy đủ, `Subject: =?UTF-8?B?...?=` ("RE: [Dự án] Cập nhật tiến độ – <tên sách>"), `Content-Type: text/plain; charset=utf-8`, `Content-Transfer-Encoding: 8bit`; thân: lời chào, nội dung theo chương như các mục "1. <tên chương>", ký tên "Phòng Kế hoạch", kèm khối trích dẫn email trước (`> ...`) cho thật. Địa chỉ dùng miền `company.local`. |
| `minutes` | Biên bản họp (Markdown) | Bảng thông tin (thời gian, địa điểm, thành phần), mỗi chương là "Mục N: <tên chương>" với nội dung là các gạch đầu dòng = đoạn văn, cuối có bảng "Hành động tiếp theo" giả. |

---

## 9. Giao diện (`ui/`)

### 9.1 Nguyên tắc

- HTML/CSS/JS thuần, ES modules (`<script type="module">`), không build step, không CDN (app phải chạy offline).
- Toàn bộ text giao diện bằng tiếng Việt.
- `js/api.js` bọc mọi command/event; nếu không có `window.__TAURI__` thì dùng `js/mock.js` (dữ liệu sách mẫu, giả lập tiến độ, TTS dùng `speechSynthesis` của trình duyệt) — để phát triển/preview UI bằng trình duyệt thường (`python -m http.server` trong `ui/`).
- Hai lớp CSS: `app.css` (giao diện chính, dùng biến CSS, theme sáng/sepia/tối) và `skins.css` (các skin ngụy trang).
- Trạng thái UI nhỏ (theme, cỡ chữ, skin cuối, chế độ xem) lưu `localStorage` có `try/catch`.

### 9.2 Màn hình

1. **Thư viện**
   - Lưới thẻ sách: tên, tác giả, định dạng, số chương/từ, thanh % đã đọc, nhãn "Đã dịch 45%", nhãn "OCR n trang".
   - Nút "Thêm sách" (chọn file), "Thêm thư mục ảnh", vùng kéo-thả toàn màn hình.
   - Hộp tiến độ nhập (stage + thanh % + thông điệp), lỗi hiện rõ kèm gợi ý.
   - Menu thẻ: Đọc, Xuất…, Xóa (hỏi xác nhận).
2. **Đọc**
   - Thanh trái: mục lục (chương đã dịch có dấu ✓), thu gọn được.
   - Vùng đọc: tiêu đề chương, các đoạn; đoạn đang được đọc to được tô sáng và tự cuộn tới.
   - Thanh công cụ: ← Thư viện · chế độ xem **Gốc / Tiếng Việt / Song ngữ** · "Dịch chương này" · "Dịch cả sách" (+ thanh tiến độ, nút Hủy) · cỡ chữ A-/A+ · theme · Xuất… · Ngụy trang ▾.
   - Chuyển chương: nút trước/sau cuối trang, phím ←/→.
   - Lưu vị trí: đoạn đầu tiên đang nhìn thấy (IntersectionObserver), debounce 1s.
   - Chế độ Tiếng Việt khi chương chưa dịch: hiện bản gốc kèm banner "Chương này chưa dịch — [Dịch ngay]".
3. **Trình phát sách nói** (thanh dưới cùng, hiện khi bấm 🎧)
   - Play/Pause, đoạn trước/sau, chọn giọng (theo chế độ đang xem: gốc → `tts_voice_original`, dịch → `tts_voice`), tốc độ 0.75×–2×.
   - Phát lần lượt từng đoạn: gọi `tts_speak`, phát bằng `Audio` từ blob URL; **tải trước 2 đoạn kế tiếp**; hết chương tự sang chương sau.
   - Nút "Xuất MP3 cả sách" → `export_audiobook`.
   - Phím tắt: Space (play/pause khi không gõ chữ).
4. **Xuất** (hộp thoại)
   - Chọn nội dung: Gốc / Bản dịch / Song ngữ.
   - Hai nhóm định dạng (Bản mềm / Ngụy trang) từ `export_formats`, kèm mô tả.
   - Xong: thông báo + nút "Mở thư mục" (`reveal_path`).
5. **Cài đặt**
   - Dịch: chọn Google / Claude / OpenAI-compatible; trường key/model/base URL hiện theo lựa chọn; nút "Thử dịch" (dịch câu mẫu).
   - Sách nói: engine, giọng bản dịch, giọng bản gốc, tốc độ, nút "Nghe thử".
   - OCR: engine, đường dẫn Tesseract, ngôn ngữ; khối trạng thái từ `ocr_status` + hướng dẫn cài Tesseract.
   - Ghi chú bảo mật: key lưu không mã hóa trên máy.

### 9.3 Chế độ ngụy trang trong app (skins)

Mỗi skin là một module `js/skins/<id>.js` export:

```js
export default {
  id, label, windowTitle(book, chapter),   // tiêu đề cửa sổ giả
  render(root, ctx),                         // ctx: { book, chapterIndex, paragraphs, activeParagraph, onNavigate }
  renderPanic(root),                         // màn hình "làm việc thật", KHÔNG có chữ nào của sách
  highlight(index),                          // tô đoạn đang đọc to (nếu có)
}
```

| id | Trông như | Sách hiển thị ở đâu |
|----|-----------|---------------------|
| `excel` | Bảng tính: ribbon giả (Home/Insert/Formulas...), ô tên + thanh công thức, lưới cột A–L có số dòng, tab sheet dưới | Mỗi câu một dòng ở cột "Ghi chú" (cột G, tràn sang phải), cột khác dữ liệu giả; chọn ô → thanh công thức hiện đủ câu; tab sheet = chương |
| `vscode` | Editor tối: activity bar, Explorer (cây file = chương, tên kiểu `ch01_intro.py`), tab, số dòng, minimap giả, status bar xanh, terminal thu nhỏ | Đoạn văn trong docstring/comment màu comment, xen code giả có tô màu cú pháp |
| `word` | Trình soạn thảo văn bản: ribbon, trang giấy A4 trắng giữa nền xám, thước | Văn bản trình bày như "Quy trình nội bộ", tiêu đề chương là Heading |
| `outlook` | Hộp thư: cột thư mục, danh sách email (mỗi chương một email, người gửi giả), khung đọc | Chương là nội dung email đang mở |
| `terminal` | Cửa sổ console đen | Mỗi câu một dòng log có timestamp; tự cuộn theo tốc độ đọc chỉnh được (hoặc cuộn tay) |
| `chat` | Ứng dụng chat nhóm: kênh bên trái, luồng tin nhắn | Mỗi đoạn là tin nhắn của một "đồng nghiệp" (tên/ avatar chữ cái giả) |

Hành vi chung:

- Bật/tắt skin từ menu "Ngụy trang"; `Ctrl+Shift+D` chuyển vòng các skin; `Esc` về giao diện đọc thường.
- **Phím sếp: phím `` ` `` (backtick) hoặc `F12`** → `renderPanic()` ngay lập tức (< 50ms, không animation), tiêu đề cửa sổ đổi theo skin (vd `Bao_cao_Q4.xlsx - Excel`), tạm dừng sách nói; bấm lại để quay về đúng vị trí.
- Nếu đang ở giao diện thường mà bấm phím sếp: chuyển sang skin mặc định (cấu hình được, mặc định `excel`) ở chế độ panic.
- Trong skin vẫn dùng được sách nói (đeo tai nghe), điều hướng chương bằng phím ←/→.
- Triển khai S2: ở màn hình panic phím `Esc`, `←/→`, `Space` **không có tác dụng** (chỉ phím sếp thoát được), để lỡ tay không lộ sách. Tiêu đề cửa sổ giả của skin là hằng số, không bao giờ chứa chữ của sách. Skin `terminal`: `+`/`-` đổi tốc độ cuộn, `A` bật/tắt tự cuộn; cuộn hết chương tự sang chương sau.
- Không dùng logo/thương hiệu thật; chỉ mô phỏng bố cục, màu sắc chung. Tiêu đề cửa sổ giả là chữ thường.

### 9.4 Chất lượng giao diện

- Bố cục không vỡ ở cửa sổ 1024×700 trở lên.
- Font đọc: serif cho vùng đọc (Georgia/"Noto Serif"), sans cho UI (Segoe UI); hỗ trợ đủ dấu tiếng Việt.
- Không chặn UI khi chờ mạng: nút đang chạy hiện spinner, có thể hủy.

---

## 10. Xử lý lỗi

- Lõi dùng `anyhow::Result`, thông điệp tiếng Việt kèm cách khắc phục (vd thiếu Tesseract → lệnh winget; Windows thiếu gói ngôn ngữ → đường dẫn Settings).
- Tầng Tauri chuyển lỗi thành `String` (`format!("{e:#}")` để giữ chuỗi context).
- Frontend hiện lỗi dạng toast + chi tiết mở rộng; không bao giờ nuốt lỗi im lặng.
- Dịch/xuất sách nói chạy dài: lỗi giữa chừng giữ lại phần đã xong, báo đang dừng ở đâu.

---

## 11. CLI (`bookup-cli`) — để test lõi

Dùng `clap` (derive). Thư viện mặc định giống app (`Library::default_root()`), cho phép `--library <dir>`.

```
bookup import <file|folder>                    # in BookMeta
bookup list
bookup show <id> [--chapter N]                 # in chương ra stdout
bookup translate <id> [--chapter N] [--provider google|claude|openai]
bookup export <id> --format <id> --mode original|translated|bilingual -o <path>
bookup speak <id> --chapter N [--voice ...] -o out.mp3
bookup ocr-status
bookup formats
```

---

## 12. Kiểm thử

- **Unit test** (`cargo test -p bookup-core`): `text.rs` (ghép dòng, tách câu, tiêu đề, slug), `html.rs`, đường dẫn EPUB, parse JSON từ LLM, `resolve_content`, mỗi định dạng ngụy trang tạo ra file hợp lệ (xlsx mở lại được bằng zip, json parse được, csv đúng số cột).
- **Fixture** trong `crates/bookup-core/tests/fixtures/`: tạo bằng code trong test (EPUB/DOCX tối giản sinh bằng `zip`), không commit sách có bản quyền. PDF mẫu: sinh bằng `lopdf` hoặc dùng PDF public domain nhỏ (Project Gutenberg).
- **Test mạng** (Google, Edge TTS, Claude) đánh dấu `#[ignore]`, chạy tay: `cargo test -- --ignored`.
- **Thủ công**: kịch bản trong §13 "Định nghĩa hoàn thành".

---

## 13. Chia việc và định nghĩa hoàn thành

Thứ tự: **S1 và S2 chạy song song** (khác thư mục, không đụng nhau) → **S3** sau khi S1 merge.

### S1 — Lõi + CLI (`crates/**`)
- Cài/kiểm tra toolchain; làm `bookup-core` biên dịch sạch (`cargo clippy` không warning nghiêm trọng).
- Viết `export/disguise.rs` theo §8.2; viết `bookup-cli` theo §11.
- Test theo §12; chạy thử thật: nhập một EPUB và một PDF public domain, dịch 1 chương bằng Google, tạo MP3 bằng Edge TTS, xuất tất cả định dạng.
- Hoàn thành khi: `cargo test -p bookup-core` xanh; CLI làm được kịch bản trên; tài liệu §3.1 cập nhật lại trạng thái.
- Không đụng `src-tauri/`, `ui/`.

### S2 — Giao diện (`ui/**`)
- Toàn bộ §9 với `mock.js`; gọi API đúng hợp đồng §7.3–7.4 (tên command, camelCase, payload event).
- Hoàn thành khi: chạy `python -m http.server` trong `ui/` thấy đủ các màn hình, 6 skin + phím sếp hoạt động với dữ liệu mock, không lỗi console.
- Không đụng `crates/`, `src-tauri/`.

### S3 — Tích hợp Tauri (`src-tauri/**`, sửa nhỏ `ui/js/api.js` nếu cần)
- Theo §7: commands, state, events, dialog, drag-drop, icon, capabilities.
- Hoàn thành khi: `cargo run -p bookup-app` mở app; kịch bản đầu-cuối: kéo-thả EPUB → đọc → dịch chương → nghe → bật skin Excel → phím sếp → xuất XLSX và EPUB tiếng Việt → mở được file.

---

## 14. Rủi ro đã biết

| Rủi ro | Giảm thiểu |
|--------|-----------|
| Google endpoint không chính thức bị chặn/giới hạn | Retry + backoff; người dùng chuyển sang Claude/OpenAI |
| Edge TTS đổi giao thức (Sec-MS-GEC) | Hằng số tách riêng, dễ cập nhật; dự phòng giọng Windows |
| `pdf-extract` panic / sai encoding | `catch_unwind`; trang thiếu chữ được OCR |
| PDF 2 cột, chú thích chân trang làm lộn đoạn | Chấp nhận ở v1; ghi nhận để cải thiện |
| Windows OCR thiếu gói ngôn ngữ nguồn | Thông báo rõ + khuyên dùng Tesseract |
| Sách rất lớn (> 5.000 trang) làm JSON nặng | `get_book` trả toàn bộ ở v1; nếu chậm, thêm `get_chapter` |
