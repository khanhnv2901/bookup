# BookUp — Tài liệu thiết kế chi tiết

> Phần mềm đọc / nghe sách viết bằng Rust: nhập sách (PDF, EPUB, DOCX, TXT, ảnh scan), tự nhận diện chữ (OCR) thành bản mềm, đọc trực tiếp, dịch sang tiếng Việt, nghe dạng sách nói, xuất ra nhiều định dạng — kể cả các định dạng "ngụy trang" (Excel, Google Sheets, VS Code, log, email...) cho dân văn phòng.

Phiên bản tài liệu: 1.0 — 2026-11-29. Tài liệu này là **nguồn sự thật duy nhất** cho các session code. Khi code khác tài liệu, hoặc sửa code cho khớp, hoặc cập nhật tài liệu trong cùng commit và nêu lý do.

---

## 1. Mục tiêu và phạm vi

### 1.1 Tính năng bắt buộc (MVP)

| # | Tính năng | Ghi chú |
|---|-----------|---------|
| F1 | Nhập sách: PDF, EPUB, MOBI/AZW/AZW3 (KF8, không DRM), DOCX, TXT, MD, HTML, ảnh (PNG/JPG/TIFF/BMP/WEBP/GIF), thư mục ảnh | DOC: báo lỗi có hướng dẫn chuyển đổi (Word); Kindle có DRM, KFX: báo không mở được |
| F2 | Tự nhận diện chữ (OCR) cho PDF scan và ảnh | Tesseract nếu có, nếu không dùng Windows OCR có sẵn |
| F3 | Dựng lại bản mềm: đoạn văn, chương, mục lục | Ghép dòng PDF, bỏ header/footer, số trang |
| F4 | Đọc trực tiếp trong app | Mục lục, nhớ vị trí đọc, cỡ chữ, theme sáng/sepia/tối |
| F5 | Dịch sang tiếng Việt | Google miễn phí (mặc định) hoặc Claude / API kiểu OpenAI; dịch theo chương hoặc cả sách, lưu lại |
| F6 | Xem bản gốc / bản dịch / song ngữ | Căn theo từng đoạn |

### 1.2 Tính năng nâng cao

| # | Tính năng | Ghi chú |
|---|-----------|---------|
| A1 | Sách nói: đọc to bản gốc hoặc bản dịch | VieNeu-TTS chạy offline trên máy (sidecar Python), dự phòng giọng Windows; xem `docs/TTS-VieNeu.md` |
| A2 | Xuất sách nói ra file theo chương | MP3 64 kbps (VieNeu) hoặc WAV (giọng Windows) |
| A3 | Xuất bản mềm: TXT, MD, HTML, EPUB | |
| A4 | Xuất "ngụy trang": XLSX, CSV (Google Sheets), .py, .ts, .java, .sql, .log, .json, .eml, biên bản họp | Xem §8 |
| A5 | Chế độ ngụy trang ngay trong app (skin): Excel, VS Code, Word, Outlook, Terminal, Teams-chat | Xem §9 |
| A6 | Phím sếp (boss key) | Một phím ẩn sạch nội dung sách, chỉ còn "màn hình làm việc" |

### 1.3 Ngoài phạm vi v1

- Đồng bộ đám mây, tài khoản người dùng, bản mobile.
- Sách có DRM (Kindle/Adobe) — không gỡ DRM.
- Đẩy trực tiếp lên Google Sheets qua API (v1 xuất CSV/XLSX rồi người dùng import).
- Dịch hai chiều (S12): ngôn ngữ đích chọn **theo từng cuốn** (sách Việt → `en`, sách khác → `vi`, đổi được); nhiều bản dịch song song. Xem §4, §5.1, §6.3.

### 1.4 Nền tảng

- Windows 10/11, macOS và Linux đều là mục tiêu (xem `docs/DISTRIBUTION.md`). Từ S5, lõi chạy đủ tính năng trên cả ba: render PDF bằng pdfium, OCR bằng Tesseract / `ocrs` / OCR hệ điều hành (Windows OCR, macOS Vision), giọng hệ thống dự phòng (Windows WinRT, macOS `say`, Linux `espeak-ng`). CI chạy ma trận 3 OS (`.github/workflows/ci.yml`).

---

## 2. Quyết định kiến trúc (đã chốt với người dùng)

| Chủ đề | Lựa chọn | Lý do |
|--------|----------|-------|
| Ngôn ngữ | Rust (edition 2021, toolchain stable MSVC) | Yêu cầu |
| Giao diện | **Tauri 2** + HTML/CSS/JS thuần (không bundler, không framework) | Skin ngụy trang cần giống thật → HTML/CSS dễ nhất; build bằng `cargo` thuần, không cần Node |
| Dịch | **Google free mặc định + LLM tùy chọn** (Claude / OpenAI-compatible) | Miễn phí ngay, chất lượng cao khi có key |
| TTS | **VieNeu-TTS** (offline, sidecar Python, cài trong app), dự phòng giọng Windows | Giọng Việt tự nhiên, miễn phí, không cần mạng sau khi cài. Edge TTS đã bỏ vì máy chủ trả 403. Chi tiết: `docs/TTS-VieNeu.md` |
| OCR | Tesseract CLI (nếu cài) → `ocrs` (mô hình tải thêm) → OCR hệ điều hành (Windows.Media.Ocr / macOS Vision) | Không bắt buộc cài thêm trên Windows/macOS |
| Render PDF scan | pdfium (`pdfium-render`, thư viện động gói kèm trình cài); Windows dự phòng Windows.Data.Pdf (WinRT) | Đa nền tảng; xem `docs/DISTRIBUTION.md` §4.6 |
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
│  │     ├─ ocr.rs             # chọn engine OCR: Tesseract CLI, ocrs, OCR hệ điều hành
│  │     ├─ pdf_render.rs      # render trang PDF (pdfium; Windows dự phòng WinRT)
│  │     ├─ macos.rs           # (macOS) OCR Vision
│  │     ├─ winrt.rs           # (Windows) render PDF, Windows OCR, giọng Windows
│  │     ├─ translate.rs       # Google / Claude / OpenAI-compatible
│  │     ├─ tts.rs, tts/{vieneu,audio}.rs   # VieNeu (sidecar HTTP); WAV/MP3
│  │     ├─ tts/system.rs      # (Unix) giọng hệ thống: macOS `say`, Linux `espeak-ng`
│  │     ├─ import/{mod,pdf,epub,docx,html,images}.rs
│  │     └─ export/{mod,plain,disguise}.rs
│  └─ bookup-cli/              # CLI để test lõi không cần GUI
├─ sidecar/voice_server.py     # server HTTP nhỏ bọc hai engine: `vieneu` (Việt) + `kokoro-onnx` (Anh), nhúng vào bookup-core bằng include_str!; vieneu_server.py = alias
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

- Đã kiểm tra API thật của các crate (bản nháp đoán đúng gần hết, không phải đổi version): `pdf-extract 0.7`, `lopdf 0.34` (`get_toc`), `windows 0.58` WinRT, `rust_xlsxwriter 0.79` đều giữ nguyên.
- Workspace: member `src-tauri` đã được S3 thêm lại vào `Cargo.toml` gốc (xem §3.2).
- Đã thêm so với bản nháp: `export/disguise.rs`, `bookup-cli`, `translate::translate_chapter` (luồng §7.5 dùng chung cho CLI và Tauri), `tts::system_voices()` / `tts::SystemVoice` (đa nền tảng; trả rỗng ngoài Windows — thay cho `winrt::system_voices()` vốn là `pub(crate)`).
- Lỗi đã sửa khi chạy thật: `html::decode_entities` panic khi gặp ký tự đa byte (`»`) ngay sau `&`; `split_sentences` gộp nhầm câu CJK ngắn; docstring Python chứa dấu gạch chéo ngược làm hỏng cú pháp → dùng docstring thô `r"""`.
- ~~Edge TTS~~ — đã bỏ (máy chủ trả `403`); thay bằng VieNeu-TTS, xem §3.3 và `docs/TTS-VieNeu.md`.
- Chưa kiểm chứng: Claude / OpenAI-compatible (không có key), Tesseract (chưa cài; Windows OCR đã chạy thật với PDF scan), `bookup speak` ra MP3.
- Project Gutenberg đang bảo trì (503) lúc thử, nên dùng sách public domain (1915) từ archive.org: `aliceinwonderlan00gersrich` (EPUB 152 "chương" vì mỗi trang scan là một spine item; PDF 168 trang có text layer + 25 trang OCR bằng Windows OCR).

### 3.2 Trạng thái sau S3 (2026-11-29)

App Tauri 2 (`src-tauri`, package `bookup-app`) **biên dịch sạch và chạy thật**: `cargo run -p bookup-app`. Đã kiểm thử đầu-cuối trong cửa sổ thật (điều khiển WebView2 qua CDP + hộp thoại hệ thống thật): nhập EPUB (kéo-thả giả lập bằng event `file-dropped`) và PDF có OCR Windows (progress hiện đúng), đọc, dịch chương bằng Google (✓ ở mục lục), `translate_book` + hủy (`translate-done` có `error` chứa "hủy"), `translate_text`, nghe bằng giọng Windows en-US (Edge 403 → tự rơi về Windows), skin Excel (`set_window_title` đổi tiêu đề cửa sổ), phím sếp F12/`` ` ``, xuất XLSX và EPUB tiếng Việt qua hộp thoại lưu thật (cả hai file mở/parse lại được; EPUB nhập lại vào app thấy tiếng Việt), xuất sách nói (hộp thoại chọn thư mục thật, WAV theo chương, hủy giữa chừng). `cargo test -p bookup-core` vẫn xanh.

Chưa kiểm chứng (tính đến S3): kéo-thả thật từ Explorer (chỉ phát lại event `file-dropped` từ JS; handler Rust `WindowEvent::DragDrop` đã biên dịch nhưng chưa thấy chạy), Edge TTS, Claude/OpenAI-compatible, Tesseract, giọng `vi-VN`, bản `--release`, mở file XLSX bằng Excel thật (chỉ kiểm tra ZIP/XML hợp lệ), phát âm thanh nghe bằng tai (chỉ xác nhận `Audio.play()` được gọi với blob WAV).

Chỗ lệch / quyết định so với thiết kế gốc:

- **`tts_speak` với giọng Windows**: UI truyền `name` giọng (vd `Microsoft Zira`). Core chỉ chọn giọng Windows theo *mã ngôn ngữ*, nên app tra `name` trong `tts::system_voices()` rồi ép `tts_engine = "windows"` với mã ngôn ngữ đó. Hệ quả: các giọng cùng ngôn ngữ (David/Zira/Mark) hiện **nghe giống nhau** (giọng đầu tiên khớp ngôn ngữ). Sửa triệt để cần thêm `winrt::speak_wav` nhận tên giọng (đụng `crates/`, để sau). Không sửa `crates/` trong S3.
- **DevTools**: không thêm feature `devtools` của Tauri, nên bản release không có DevTools. Bản debug thử F12 thật: DevTools không mở (trang đã `preventDefault`).
- **`export_audiobook`**: hộp thoại chọn thư mục và kiểm tra "chưa dịch" chạy trước, trả đường dẫn thư mục ngay; phần tổng hợp chạy nền. Chương không có đoạn thì bỏ qua; tên file `NN - <tên>.<mp3|wav>` (tên được làm sạch ký tự cấm trên Windows).
- **`translate_book`** tính `done/total` theo đoạn của cả phiên (gồm tiêu đề chương), bỏ qua chương đã dịch xong. Cờ hủy được reset ở đầu mỗi lần dịch.
- **`reveal_path`** mở thẳng thư mục nếu `path` là thư mục (dùng cho sách nói), ngược lại `explorer /select,`.
- **Cửa sổ** thêm `minWidth/minHeight` (900×600); `bundle.active = false` (chưa có installer); `csp: null` (frontend tĩnh nội bộ, không tải script ngoài).
- **Crate**: `bookup-app` có `[lib]` (`bookup_app_lib`) + `[[bin]]` để `main.rs` chỉ gọi `run()`. `tauri-plugin-dialog` kéo theo `tauri-plugin-fs` (phụ thuộc bắc cầu, không cấp quyền fs cho frontend).
- Icon tạo bằng `src-tauri/icons/make_icons.py` (Python thuần), có thể thay bằng icon thật.
- Thư viện dùng `Library::configured_root()` (mặc định `%APPDATA%\BookUp`, đổi được — xem §3.4), không dùng `app_data_dir` của Tauri, để CLI và app chung dữ liệu.


### 3.3 Trạng thái sau thay Edge bằng VieNeu (2026-11-29)

Edge TTS đã bị xóa (cùng `tokio-tungstenite`, `hex`); sách nói dùng VieNeu-TTS (Việt) và Kokoro (Anh) qua sidecar Python (`sidecar/voice_server.py`) hoặc giọng hệ thống. Cài đặt, vòng đời sidecar, command/event mới, UI: xem `docs/TTS-VieNeu.md`; kết quả kiểm thử thật và số đo tốc độ ở mục "Kết quả kiểm chứng" trong tài liệu đó. Việc chọn engine theo tên giọng nay nằm ở core (`resolve_voice` trong `src-tauri` chỉ còn chọn giọng mặc định). Giọng Windows vẫn được chọn theo *mã ngôn ngữ* nên các giọng cùng ngôn ngữ vẫn nghe giống nhau (hạn chế S3 ghi ở trên còn nguyên).

### 3.4 Trạng thái sau S5 — lõi đa nền tảng (2026-11-29)

- **Render PDF**: `pdf_render::PdfRenderer` dùng pdfium (crate `pdfium-render 0.9`, API bản `pdfium_8125`); tìm thư viện động theo thứ tự `BOOKUP_PDFIUM_DIR` → `pdfium/` cạnh file thực thi / thư mục resource Tauri → `<dữ liệu app>/pdfium/` → thư viện hệ thống. Không tìm được/nạp lỗi thì Windows rơi về `winrt::PdfRenderer`. `scripts/fetch-pdfium.{ps1,sh}` tải mặc định vào `src-tauri/resources/pdfium/` bản dựng sẵn (bblanchon/pdfium-binaries, ghim `chromium/8125`); không commit nhị phân (`src-tauri/resources/pdfium/*` nằm trong `.gitignore`; đây cũng là thư mục `bundle.resources` của S6).
- **OCR**: thêm engine `ocrs` (thuần Rust, `ocrs 0.14` + `rten 0.28`). Mô hình ở `OcrSettings.ocrs_model_dir` (mặc định `<dữ liệu app>/components/ocr-latin/`), tên `text-detection` / `text-recognition` đuôi `.rten` **hoặc `.onnx`** (bản ocrs hiện phát hành là `.onnx`, ~2,5 + ~9,7 MB; rten 0.28 nạp được cả hai). Thứ tự `auto`: Tesseract → ocrs (nếu đã có mô hình) → OCR hệ điều hành. `OcrSettings.engine` thêm `"ocrs"` và `"system"` (`"windows"` giữ làm tên cũ). `OcrStatus` thêm `ocrs_available`, `ocrs_model_dir`, `needs_component` (= `"ocr-latin"` khi không có engine nào dùng được → UI mời tải gói "Nhận diện chữ"). macOS Vision: `macos.rs` (`objc2-vision`).
- **Giọng hệ thống**: `tts::system_voices()` và tổng hợp WAV chạy trên cả 3 OS (`tts/system.rs` cho macOS/Linux). Giọng được chọn **theo tên** (sửa hạn chế "các giọng cùng ngôn ngữ nghe giống nhau" của S3 — `winrt::speak_wav` nhận tên giọng).
- **CI**: `.github/workflows/ci.yml` (fmt, clippy `-D warnings`, test, build app) trên windows-latest / macos-latest / ubuntu-22.04. Repo nay có `rustfmt.toml` (`max_width = 130`) và toàn bộ code đã được `cargo fmt`.

---

### 3.4 Trạng thái sau S9 (dọn việc còn thiếu + test đầu-cuối, 2026-11-29)

- **Đổi thư mục thư viện** (DISTRIBUTION §5 bước 2): `Library::configured_root()` đọc `<dữ liệu mặc định>/location.json` (`{"root": "..."}`; biến `BOOKUP_DEFAULT_ROOT` đổi thư mục mặc định, dùng cho chạy thử cô lập/portable). `library::move_library` sao chép → kiểm kích thước từng file → ghi `location.json` → rồi mới xóa bản cũ; lỗi/hủy trước bước ghi vị trí thì bản cũ còn nguyên và phần đã chép được dọn. Chép **cả** thư mục dữ liệu (sách, bản dịch, `settings.json`, thành phần đã tải, venv VieNeu). Command `library_info`, `library_move` (nền; sự kiện `library-move-progress` / `library-move-done`), `library_move_cancel`, `restart_app`; app khởi động lại sau khi chuyển. UI: bước "Thư viện" trong wizard (sau Chào mừng; đổi xong app khởi động lại rồi quay đúng bước Giọng đọc nhờ khóa localStorage) và Cài đặt › Thư viện. **Lưu ý:** venv Python do "Cài VieNeu (nâng cao)" tạo có đường dẫn tuyệt đối nên có thể phải cài lại sau khi chuyển; gói dựng sẵn (`components/`) thì không.
- **Giọng Windows**: `winrt::speak_wav` khớp giọng theo id → tên đúng → tên không phân biệt hoa/thường (bỏ tiền tố "Microsoft ") → tên chứa chuỗi; chỉ khi không có tên mới chọn theo ngôn ngữ. `SystemVoice` có thêm `id`. Test `tests/windows_voices.rs` (Windows, cần ≥ 2 giọng cùng ngôn ngữ) xác nhận hai giọng cho âm thanh khác nhau; đã kiểm lại trong app thật qua `tts_speak` (David/Zira/Mark ra ba âm thanh khác nhau).
- **Kéo-thả và "Mở bằng"** kiểm chứng trên bản build thật: kéo file `.txt` từ Explorer thật (chuột thật, OLE drop) vào cửa sổ → nhập đúng; chạy `bookup-app.exe <file.epub>` khi app đang chạy (single-instance) và khi chưa chạy (khởi động lạnh) đều mở đúng sách. **Chưa** thử qua bộ cài NSIS (môi trường tự động chặn việc cài lên máy).
- **Test đầu-cuối** `crates/bookup-core/tests/e2e.rs` (không cần mạng, cần Python cho sidecar `--fake`): tạo EPUB + PDF → nhập → dịch bằng provider `fake` → sidecar `--fake` ra MP3 → xuất 14 định dạng × 3 chế độ, kiểm cấu trúc (zip/epub nhập lại được/xlsx/json/eml…) → di chuyển thư viện và mở lại. Provider `fake` chỉ bật khi đặt `BOOKUP_TEST_FAKE_TRANSLATOR`; thiếu biến này thì bị từ chối.
- **Lỗi UX đã sửa khi rà bản build**: (1) `ui/js/settings.js` có chuỗi JS bị xuống dòng giữa chừng (`split('⏎')`) nên không nạp được như ES module; (2) chữ "null" hiện trong hộp thoại (`el.append(cond ? node : null)`) — `Element.append` được bao để bỏ null/false; (3) hộp thoại "Cần tải voice-vieneu" khi chưa lấy được manifest — nay ghi "giọng đọc tiếng Việt"; (4) hộp thoại xác nhận không xuống dòng (`white-space: pre-line`).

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
    web: Option<WebSource>,  // sách nhập từ link (format = "web"); sách cũ không có trường này (#[serde(default)])
    language: Option<String>, // ISO 639-1, đoán lúc nhập bằng `whatlang`; sách cũ được tính lại khi mở (docs/TTS-Kokoro.md §3)
    chapters: Vec<Chapter>,
}

// Bản dịch căn 1-1 theo đoạn: chapters[i][j] là bản dịch đoạn j chương i (None = chưa dịch)
struct Translation {
    lang: String,
    chapter_titles: Vec<Option<String>>,
    chapters: Vec<Vec<Option<String>>>,
}

struct Progress {            // progress.json; trường thêm ở v0.2 đều #[serde(default)] nên file 0.1.x vẫn đọc được
    chapter: usize, paragraph: usize, updated_at: String,   // updated_at: lần lưu vị trí đọc
    opened_at: String,       // lần cuối mở/rời sách (trống = dùng updated_at)
    mode: Option<String>,    // "read" | "listen": lần cuối đọc hay nghe (cho nút "Nghe tiếp")
}

struct BookMeta {            // dùng cho màn hình thư viện
    id, title, author, format, imported_at,
    chapters: usize, paragraphs: usize, words: usize, ocr_pages: usize,
    target_lang: String,     // ngôn ngữ đích hiện hành của sách (riêng hoặc theo quy tắc mặc định)
    translations: Vec<(String /*lang*/, u8 /*% đã dịch*/)>,   // mỗi bản dịch một phần trăm
    progress: Option<Progress>,
    chapter_paragraphs: Vec<usize>,   // số đoạn từng chương, để tính % đã đọc đúng (thiếu → UI ước lượng chia đều)
    cover: Option<bool>,              // Some(true) có cover.jpg · Some(false) không có/không lấy được · None chưa thử
}

// Tùy chọn riêng từng cuốn, lưu ở books/<id>/prefs.json
struct BookPrefs { target_lang: Option<String> }   // None = theo quy tắc mặc định trong Settings

enum ContentMode { Original, Translated, Bilingual }   // serde: "original"|"translated"|"bilingual"
```

Quy tắc:

- Đoạn văn là đơn vị nhỏ nhất cho dịch, TTS, đánh dấu vị trí đọc. Không lưu đoạn rỗng.
- **Ngôn ngữ đích theo sách** (`Settings::target_for(book_lang, book_pref)`): lựa chọn riêng của sách (`prefs.json`) thắng; không có thì sách tiếng Việt → `Settings.target_for_vi` (mặc định `en`), sách khác hoặc chưa nhận diện → `Settings.target_for_other` (mặc định `vi`). Không bao giờ dịch sang chính ngôn ngữ của sách (trùng thì lùi về `vi`, hoặc `en` nếu sách là tiếng Việt). Một cuốn có nhiều bản dịch cùng lúc (`translation.vi.json`, `translation.en.json`, …), chuyển qua lại bằng ô chọn ngôn ngữ đích; mỗi bản có % riêng trong `BookMeta.translations`.
- `Translated`: đoạn chưa dịch thì lấy bản gốc. `Bilingual`: gốc rồi dịch xen kẽ.
- Chương > 12.000 từ tự chia nhỏ ~5.000 từ/phần (tiêu đề "<tên chương> 1, 2...").

---

## 5. Lưu trữ (`library.rs`)

```
%APPDATA%\BookUp\
├─ settings.json
└─ books\<id>\
   ├─ book.json
   ├─ meta.json                   (chỉ mục nhỏ suy ra từ book.json + translation.*.json, xem bên dưới)
   ├─ translation.<lang>.json     (nhiều file: một bản dịch mỗi ngôn ngữ đích)
   ├─ prefs.json                  (ngôn ngữ đích riêng của sách; không có = theo quy tắc mặc định)
   ├─ progress.json
   ├─ cover.jpg | cover.none      (ảnh bìa ≤360×540; cover.none = đã thử, không có bìa)
   └─ bookmarks.json              (đánh dấu trang: [{chapter, paragraph, snippet, created_at}]; hết đánh dấu thì xóa file)
%APPDATA%\BookUp\vocab.json            (sổ từ vựng chung cả thư viện, xem §5.2)
   └─ annotations.json            (tô sáng + ghi chú: [Annotation]; hết thì xóa file; xem §5.x bên dưới)
```

- Ghi file theo kiểu atomic: ghi `*.json.tmp` rồi `rename`.
- `id` được kiểm tra `[A-Za-z0-9-]+` trước khi ghép đường dẫn (chống path traversal).
- `list()` sắp xếp theo lần đọc gần nhất (progress.updated_at) rồi ngày nhập.
- **Chỉ mục `meta.json`** (`MetaFile`): `{ v, stamp, lang, web_keys, meta: BookMeta }`. Chứa phần *nặng* của `BookMeta` (tiêu đề, số chương/đoạn/từ, `chapter_paragraphs`, % từng bản dịch, thông tin web) và khóa URL đã chuẩn hóa của sách web (`web_keys`: link gốc + link từng chương) để `list()` và `find_web_book()` không phải parse `book.json` / `translation.*.json` (hàng MB mỗi cuốn).
  - Là **bản sao suy ra được**, không bao giờ là nguồn sự thật: mất, hỏng, sai `v` hoặc `stamp` (kích thước + mtime của `book.json`) không khớp thì `index()` dựng lại từ sách rồi ghi lại (**tạo lười** cho sách của bản cũ, và tự lành nếu `book.json` bị sửa ngoài app). Ghi lỗi chỉ in cảnh báo, không làm hỏng việc lưu.
  - Các đường ghi: `save_book` (dựng lại toàn bộ, tính lại % bản dịch vì số đoạn có thể đổi — truyện web thêm chương), `save_translation` (cập nhật % của đúng ngôn ngữ đó, tính như `fit_to`), `delete_book` (xóa cả thư mục), `move_library` (chép cả `meta.json`; thiếu thì tạo lười ở thư viện mới). Test: `library::index_tests`.
  - Phần *sống* — `progress` (từ `progress.json`), `target_lang` (từ `prefs.json` + Settings), `cover` (stat `cover.jpg`/`cover.none`) — **không** lưu trong chỉ mục mà đọc/tính lúc cần từ file rất nhỏ, nên đổi tiến độ/ngôn ngữ đích/bìa không cần cập nhật chỉ mục và không thể lệch. `Library::meta_of(id)` trả `BookMeta` của một cuốn; `languages_of(id, settings)` trả ngôn ngữ sách + ngôn ngữ đích mà không đọc sách.
  - `Library::book_stamp(id)` là dấu vân tay của `book.json`, cũng dùng cho bộ nhớ đệm sách ở `AppState` (§7.2).
- API key lưu plaintext trong `settings.json` (v1). Ghi rõ trong màn hình Cài đặt.

### 5.2 Sổ từ vựng (`vocab.rs`, `<root>/vocab.json`)

Một file chung cho cả thư viện (một từ có thể gặp ở nhiều sách), nằm trong thư mục thư viện nên `move_library` chép theo. JSON đọc được, ghi atomic, mọi trường có `#[serde(default)]`. File hỏng thì mọi lệnh ghi báo lỗi và **không ghi đè** (khỏi mất dữ liệu); sổ rỗng thì xóa file. Mọi lần đọc-sửa-ghi qua một khóa chung trong tiến trình.

`VocabEntry { id, term, lang, meaning, detail, examples: [VocabExample], created_at, due, interval_days, ease, reps, lapses, suspended }`; `VocabExample { sentence, translation, book_id, book_title, chapter, paragraph }`.

- Trùng khi cùng `(lang, term.to_lowercase())`: `vocab_add_or_merge` gộp ví dụ (bỏ câu trùng, tối đa 5, câu mới vượt quá thì bỏ), giữ `meaning`/`detail` cũ, chỉ điền nghĩa mới khi nghĩa cũ trống. Câu ví dụ cắt ≤ 300 ký tự.
- **Lịch ôn** (SM-2 rút gọn), hàm thuần `schedule(entry, grade, now)`; khoảng ôn mới luôn tính theo `ease` trước khi đổi, `ease` kẹp [1.3, 3.0]:

  | Mức | Khoảng ôn | `ease` | Khác |
  |---|---|---|---|
  | Quên | 0, ôn lại sau 10 phút | −0.20 | `lapses` +1, `reps` về 0 |
  | Khó | `max(1, i × 1.2)` ngày | −0.15 | |
  | Nhớ | 1 ngày nếu mới, ngược lại `i × ease` | giữ | |
  | Dễ | 3 ngày nếu mới, ngược lại `i × ease × 1.3` | +0.15 | |

  Từ mới lưu có `due = now` nên đến hạn ngay. `suspended` ("Đã thuộc") không bao giờ đến hạn. Thống kê "đã thuộc" = `interval_days ≥ 21`. `preview_days` cho UI nhãn thời gian trên bốn nút.
- **Tra nghĩa** `vocab::lookup` → `Translator::lookup_term` (translate.rs): LLM (Claude, Gemini, OpenAI, CLI) một lời gọi, system prompt thay thế (`system_override`) yêu cầu JSON `{meaning, detail}` (nghĩa theo ngữ cảnh câu ≤ 8 từ; detail: từ loại, IPA nếu tiếng Anh, một dòng giải thích), đi qua cùng đường gọi/thử lại/lỗi như dịch; parse hỏng thì cả chuỗi là `meaning`. Google: `meaning = dịch(từ)`, `detail` trống. Fake: không cần mạng (test). Từ và câu được dặn là dữ liệu chưa tin cậy, không phải lệnh.
- **Xuất**: `vocab_csv` (UTF-8 có BOM để Excel đọc đúng tiếng Việt; cột term, meaning, detail, example, translation, book); `vocab_anki_tsv` theo định dạng "Text files" của Anki (`#separator:tab`, `#html:true`, `#deck:BookUp`; mặt trước: từ + câu ví dụ có từ in đậm `<b>`, mặt sau: nghĩa + detail + bản dịch câu; nội dung được thoát HTML, tab/xuống dòng đổi thành khoảng trắng/`<br>`).

### 5.1 Settings

```rust
struct Settings {
    target_for_vi: String,        // sách tiếng Việt → dịch sang (mặc định "en")
    target_for_other: String,     // sách ngôn ngữ khác → dịch sang (mặc định "vi")
    // `target_lang` (cũ, một đích cố định) chỉ còn đọc để di trú: "vi" → bỏ; ngôn ngữ khác → thành `target_for_other`; không ghi lại
    translator: String,           // "google" | "claude" | "gemini" | "openai"
    claude_model: String,         // mặc định "claude-opus-5-5"
    gemini_model: String,         // mặc định "gemini-3.8-flash" (Flash ổn định, rẻ/nhanh; kiểm tra aistudio.google.com/docs/models 2026-11-30)
    openai_base_url: String,      // mặc định "https://api.openai.com/v1"
    // claude_api_key / gemini_api_key / openai_api_key: KHÔNG còn nằm trong file (xem "Khóa API" bên dưới);
    // các trường này chỉ có giá trị khi kho mật khẩu không khả dụng (dự phòng) hoặc ở file cũ chờ di trú,
    // và bị bỏ khỏi JSON khi rỗng (skip_serializing_if).
    openai_model: String,
    tts_engine: String,           // "vieneu" (mặc định) | "windows"
    vieneu_mode: String,          // "managed" | "external"
    vieneu_model: String,         // "v3turbo" | "v3nano"
    vieneu_precision: String,     // "fp32" | "int8"
    vieneu_url: String,           // external
    vieneu_api_key: String,       // external, tùy chọn
    tts_voices: BTreeMap<String, String>, // ngôn ngữ (ISO 639-1) → id giọng: "vieneu:<tên>" | "kokoro:<tên>" | tên giọng hệ thống;
                                          // mặc định {"vi": "vieneu:Hải Đăng", "en": "kokoro:af_heart"}
    tts_rate: i32,                // % (-50..100); nghe trực tiếp: UI dùng playbackRate; xuất sách nói: Kokoro dùng `speed`, VieNeu bỏ qua
    // settings cũ có "edge" tự được đọc thành "vieneu"; `tts_voice` → tts_voices["vi"], `tts_voice_original` → tts_voices["en"]
    // nếu là giọng hệ thống tiếng Anh, không thì bỏ (Settings::normalize; hai trường cũ chỉ đọc, không ghi lại)
    ocr: OcrSettings { engine /*auto|tesseract|ocrs|system|off ("windows" = tên cũ của system)*/, tesseract_path, tesseract_langs /*"eng"*/,
                       windows_lang /*"" = theo hệ thống*/, ocrs_model_dir /*"" = mặc định*/, min_chars_per_page /*30*/ },
}
```

Mọi trường có `#[serde(default)]` để file cũ vẫn đọc được.

**Khóa API (`secrets.rs`).** Khóa Claude / Gemini / OpenAI-compatible nằm trong kho mật khẩu của hệ điều hành qua crate `keyring` (Windows Credential Manager, macOS Keychain, Secret Service trên Linux), service `BookUp`, mỗi khóa một mục: `claude_api_key`, `gemini_api_key`, `openai_api_key`. (Khóa `vieneu_api_key` của server giọng đọc ngoài vẫn nằm trong file.)

- Thứ tự tra khóa khi gọi API: biến môi trường `BOOKUP_CLAUDE_API_KEY` / `BOOKUP_GEMINI_API_KEY` / `BOOKUP_OPENAI_API_KEY` → kho hệ điều hành → giá trị dự phòng trong file. CLI và app dùng chung đường này (`bookup key status|set <tên>|clear <tên>`; `set` đọc khóa từ stdin).
- **Di trú tự động** (`Library::load_settings`): thấy khóa trong `settings.json` → ghi vào kho, đọc lại kiểm tra khớp, *rồi mới* xóa khỏi file (ghi atomic qua file tạm). Kho lỗi → khóa giữ nguyên trong file, không mất khóa. Nếu kho đã có khóa khác thì không ghi đè.
- **Dự phòng**: kho không khả dụng (vd Linux không có Secret Service) → `secrets::save` đặt khóa vào file, `api_key_status` báo `file_fallback: true` và UI hiện cảnh báo "lưu không mã hóa". Không bao giờ crash.
- **Không gửi khóa lên UI**: `get_settings` trả bản đã xóa khóa (`Settings::redacted`); `save_settings` bỏ qua mọi trường khóa UI gửi lên; UI chỉ có `api_key_status` → `{claude,openai,gemini:{saved,hint:"••••1234",storage:"keyring"|"file"|"env"}, file_fallback}`, `set_api_key(name,value)`, `clear_api_key(name)`.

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
| PDF | 1) `pdf-extract` lấy chữ từng trang (bọc `catch_unwind` vì crate có thể panic). 2) Trang có < `min_chars_per_page` ký tự không trắng → render PNG rộng 2000px bằng pdfium (Windows dự phòng WinRT) → OCR. Nếu > 50% trang cần OCR mà không có engine → lỗi; nếu ít hơn (trang bìa/trắng) → bỏ qua. 3) Trang OCR và trang có lớp chữ (khi pdfium cho vị trí chữ, `PdfRenderer::text_layout`) đều quy về `layout::PageLayout` rồi dựng đoạn/tiêu đề từ bố cục (§6.2); trang có vị trí chữ mà chất lượng quá tệ (`layout::needs_reocr`: ≥ 15 từ, < 60% là từ thật) được OCR lại nếu có engine và chỉ thay khi OCR tốt hơn rõ rệt; khi dựng bố cục, các từ rời cùng hàng được ghép trước khi dò cột, header/footer chạy bị bỏ bằng cách so khớp mờ hàng ở mép trang với ±8 trang lân cận, khối chữ rác ở trang có lớp chữ kém bị bỏ, và nếu có ≥ 3 dấu hiệu "CHAPTER/PRINCIPLE/PART/CHƯƠNG/PHẦN + số" thì chỉ chúng (cùng Foreword/Conclusion/Appendix…) mở chương, các tiêu đề khác thành đoạn thường; trang không có vị trí chữ dùng cách cũ: bỏ header/footer lặp (dòng đầu/cuối trang bỏ chữ số xuất hiện ≥ max(3, n/3) trang) + `lines_to_paragraphs`. 4) Chia chương theo bookmark cấp cao nhất (`lopdf` TOC); không có thì theo tiêu đề dò được từ bố cục (hoặc regex); không có nữa thì mỗi 10 trang ("Trang 1–10"). 5) Title/Author từ Info dict (UTF-16BE hoặc PDFDocEncoding). |
| EPUB | zip → `META-INF/container.xml` → OPF → spine (bỏ `linear="no"`). Tiêu đề chương: nav (EPUB3) → NCX (EPUB2) → heading đầu → `<title>`. XHTML → khối văn bản bằng parser trạng thái riêng (`import/html.rs`), bỏ script/style/head/nav/svg. Bỏ chương rỗng (bìa). |
| DOCX | `word/document.xml`: mỗi `w:p` một đoạn; style Title/Heading1/Heading2 là tiêu đề chương (cần ≥ 2); không thì `detect_chapters`. Title/creator từ `docProps/core.xml`. |
| TXT/MD | Decode (BOM UTF-8/16, fallback UTF-8 → Latin-1). Tách theo dòng trống; file "mỗi dòng một đoạn" thì tách theo dòng. MD: `# ` đầu là tiêu đề sách. `detect_chapters`. |
| HTML | Parser `html.rs`; h1/h2 (≥ 2) là chương. |
| Ảnh / thư mục ảnh | Sắp xếp tên tự nhiên (trang2 < trang10), chuyển xám → PNG → OCR có bố cục (mỗi ảnh một trang) → `layout::build_blocks` → `layout::chapters_from_blocks`; không có tiêu đề thì `detect_chapters` trên các đoạn đã dựng. |

`text.rs`:

- `lines_to_paragraphs` (văn bản thuần, không có vị trí — dùng cho PDF/TXT không có bố cục): ghép dòng; ngắt đoạn khi gặp dòng trống, hoặc dòng trước kết thúc bằng dấu câu và ngắn hơn 70% độ dài dòng "đầy" (phân vị 80%); nối chữ gạch nối cuối dòng (`exam-` + `ple`); không chèn khoảng trắng giữa hai ký tự CJK; bỏ dòng chỉ là số trang.
- `detect_chapters`: regex tiêu đề (Chapter/Chương/Part/Phần/Prologue/Lời mở đầu/第…章/`# `), đoạn ≤ 90 ký tự; cần ≥ 2 tiêu đề, nếu không chia ~3.000 từ/phần ("Phần N").
- `split_sentences`, `chunk_text(max_chars)`, `wrap(width)`, `word_count` (CJK đếm theo ký tự), `slugify` (bỏ dấu tiếng Việt).

### 6.2 OCR (`ocr.rs`, `winrt.rs`)

- `Ocr::from_settings(&OcrSettings) -> Result<Ocr>`; `ocr.recognize_layout_png(&[u8]) -> Result<PageLayout>` (từng dòng kèm vị trí, xem dưới); `ocr.recognize_png(&[u8]) -> Result<String>` (API cũ: chỉ chữ theo dòng, = `PageLayout::plain_text`); `ocr.name()`.
- `auto`: Tesseract (tìm theo: đường dẫn cấu hình → **bản tải trong app `components/ocr-tesseract/`** → PATH → `C:\Program Files\Tesseract-OCR` → `%LOCALAPPDATA%\Programs\Tesseract-OCR`; macOS thêm `/opt/homebrew/bin`, `/usr/local/bin`) → `ocrs` (nếu đã có mô hình) → OCR hệ điều hành (Windows OCR / macOS Vision). Linux không có OCR hệ điều hành: thiếu cả Tesseract lẫn mô hình thì báo cần tải gói "Nhận diện chữ".
- Tesseract: ghi PNG vào file tạm, chạy `tesseract <file> stdout -l <langs> --psm 3 tsv` với cờ `CREATE_NO_WINDOW` (không nháy console trong app GUI); `parse_tesseract_tsv` gom các từ (level 5) theo (block, par, line) thành dòng, hộp dòng = hợp hộp các từ, level 1 cho kích thước trang.
- Windows OCR: thu nhỏ ảnh nếu vượt `OcrEngine::MaxImageDimension`, decode → `SoftwareBitmap` Bgra8 → `RecognizeAsync`; mỗi `OcrLine` lấy hộp = hợp `OcrWord.BoundingRect` (toạ độ theo ảnh đã thu nhỏ). Ngôn ngữ: `windows_lang` hoặc theo hồ sơ người dùng; báo lỗi rõ ràng nếu chưa cài gói ngôn ngữ.
- `ocrs`: nạp mô hình một lần (cache theo thư mục), `detect_words` → `find_text_lines` → `recognize_text`, hộp dòng = `TextLine::bounding_rect`; chỉ chữ Latin. macOS Vision: `boundingBox` chuẩn hoá (gốc dưới trái) đổi sang điểm ảnh gốc trên trái (chưa kiểm chứng trên máy Mac). Debug build rất chậm → `Cargo.toml` gốc tối ưu `opt-level = 3` riêng cho `rten*`/`ocrs` ở profile dev.
- `ocr::status(&OcrSettings) -> OcrStatus { tesseract_path, tesseract_langs, windows_available /*OCR hệ điều hành*/, windows_langs, ocrs_available, ocrs_model_dir, active, needs_component }` cho màn hình Cài đặt.
- **Bố cục (`layout.rs`)**: mọi engine quy về `PageLayout { width, height, lines: Vec<LayoutLine { text, x, y, w, h, conf }> }` (điểm ảnh, gốc trên trái). `layout::build_blocks(pages, first_page) -> Vec<Block { kind: Paragraph|Heading, text, page }>` dựng khối cho các trang liền nhau:
  1. Bỏ dòng rỗng; **số trang/header/footer** theo vị trí (dải 8% đầu/cuối trang: dòng chỉ là số/số La Mã, hoặc dòng lặp ≥ max(3, n/3) trang khi có ≥ 4 trang); bỏ dòng chỉ có số ở 15% đầu trang (số chương trang trí).
  2. **Hai cột**: tìm khe trống giữa trang (≥ 2% bề rộng, mỗi cột ≥ 25% số dòng và ≥ 4 dòng); sắp cột trái rồi cột phải, dòng vắt ngang cả hai cột chia trang thành các đoạn đọc riêng.
  3. Ghép các mảnh cùng hàng bị OCR tách rời (cùng cột, chồng nhau theo chiều dọc, sát nhau theo chiều ngang).
  4. **Đoạn mới** khi: dòng thụt đầu so với lề trái điển hình của cột (phân vị 15% của x; thụt hợp lệ trong khoảng 0,7×cỡ chữ … max(3×cỡ chữ, 7% bề rộng) — lệch xa hơn là OCR bỏ sót chữ đầu dòng nên không tính); khoảng trắng dọc lớn hơn bình thường (> trung vị + 0,6×cỡ chữ); hoặc dòng trước ngắn hẳn (< 75% bề rộng khung chữ) và kết thúc bằng dấu câu. Đoạn đang dựng được nối tiếp qua trang (và qua cột) nếu không gặp tín hiệu nào ở trên; nối chữ gạch ngang cuối dòng. Mảnh rác ≤ 2 ký tự không dấu câu bị bỏ.
  5. **Tiêu đề chương** (hình thức, kết hợp regex `text::looks_like_heading`): dòng ngắn (≤ 14 từ, ≤ 90 ký tự, hẹp hơn 90% khung) có điểm ≥ 3 với: chữ cao ≥ 1,28× thân bài (+2), ký tự rộng ≥ 1,12× thân bài (+1,5), căn giữa (+1), trống phía trên/đầu trang (+1), trống phía dưới (+1), đứng riêng giữa hai chỗ bắt đầu đoạn (+1), kết thúc bằng dấu câu (−1,5); hoặc *tiêu đề cấu trúc* khi OCR đo cỡ chữ không đáng tin (ngắn ≤ 8 từ, hẹp < 50% khung, không dấu câu cuối, ở 35% đầu trang, trống phía dưới rồi tới đoạn thụt đầu dòng); hoặc khớp regex "Chương/Chapter…" mà căn giữa/đứng riêng. Dòng tiêu đề liền nhau được gộp. Tiêu đề không bao giờ dính vào đoạn đầu. Quá nhiều "tiêu đề" (> 1/3 số khối) thì chỉ giữ tiêu đề khớp regex.
  6. `layout::chapters_from_blocks(blocks, fallback_title)`: ≥ 2 tiêu đề → chia chương (phần trước tiêu đề đầu là chương `fallback_title`); đúng 1 tiêu đề ở đầu sách → một chương mang tên đó; ngược lại `None` (người gọi chia theo mục lục/10 trang/số từ). Có bookmark thì dùng `layout::paragraphs_in_pages` theo khoảng trang.
  - Giới hạn đã biết: số chương trang trí ("1", "II") bị bỏ chứ chưa ghép vào tên chương; OCR bỏ sót chữ đầu dòng có thể làm hụt/thừa đoạn; chưa xử lý bảng, chú thích cuối trang, chữ dọc.
- **Tesseract tải bằng nút (S13).** Không còn lệnh nào trong UI. Bản trong app dùng thư mục tessdata gộp `components/.tessdata/` (`--tessdata-dir` + `TESSDATA_PREFIX`); xem `docs/DISTRIBUTION.md` §4.5. `OcrSettings.tesseract_langs` = `"auto"` (mặc định) hoặc mã cụ thể (`eng+vie`); `lang_hint`/`skip_pack_prompt` (không lưu) do `import_book` đặt từ tên file. `auto`: gợi ý có gói → dùng; gợi ý thiếu gói → `NeedsOcrPack` (chuỗi `need-ocr-pack:<mã>:<id,id>:<thông báo>`); không gợi ý → một gói dùng luôn, nhiều gói thì OCR trang đầu rồi `ocr_lang::detect_text` chọn và khóa ngôn ngữ. `ocr_lang.rs`: `guess_from_name`, `detect_text`, bảng `LANGS`.
- `OcrStatus` thêm `tesseract_source` (`component`/`custom`/`system`), `tessdata_installed`, `tesseract_downloadable` (macOS = false: dùng Vision).

### 6.3 Dịch (`translate.rs`)

```rust
Translator::from_settings(&Settings) -> Result<Translator>
translator.with_langs(source: Option<&str> /*None = tự nhận diện*/, target: &str) -> Translator   // chiều dịch; mọi provider dùng chung
translator.make_batches(Vec<(usize, String)>) -> Vec<Vec<(usize, String)>>   // theo batch_chars()
translator.translate_batch(&[String]).await -> Result<Vec<String>>           // cùng số phần tử, cùng thứ tự
translator.provider_name()
translate::translate_chapter(&Library, &Book, &mut Translation, chapter, &Translator, &AtomicBool /*hủy*/, &dyn Fn(done, total)).await -> Result<()>   // §7.5, lưu sau mỗi lô
```

| Provider | Chi tiết |
|----------|----------|
| Google | `POST https://translate.googleapis.com/translate_a/single?client=gtx&sl=<nguồn|auto>&tl=<đích>&dt=t` (`sl` = ngôn ngữ sách nếu biết, không thì `auto`; `zh` → `zh-CN`), body form `q=<các đoạn nối bằng \n>`. Ghép `[0][*][0]`, tách lại theo `\n`. Lô ≤ 4.000 ký tự. Nếu POST bị từ chối khi test, chuyển sang GET với lô nhỏ hơn (URL ≤ ~8 KB sau mã hóa). |
| Claude | Raw HTTP (Rust chưa có SDK chính thức): `POST https://api.anthropic.com/v1/messages`, header `x-api-key`, `anthropic-version: 2026-10-21`, `anthropic-beta: server-side-fallback-2026-07-01`; body `{model, max_tokens: 16000, system, messages:[{role:"user", content:<JSON array các đoạn>}], fallbacks:"default"}`. Model mặc định `claude-opus-5-5` (người dùng đổi được). Kiểm tra `stop_reason == "refusal"` trước khi đọc `content`; chỉ lấy block `type=="text"`. Không gửi `temperature`/`thinking`. Lô ≤ 6.000 ký tự. |
| Gemini | Raw HTTP: `POST https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent`, khóa ở header `x-goog-api-key` (không để trong URL); body `{systemInstruction:{parts:[{text}]}, contents:[{role:"user",parts:[{text:<JSON array các đoạn>}]}], generationConfig:{responseMimeType:"application/json"}, safetySettings:[4 nhóm HARM_CATEGORY_* ở BLOCK_ONLY_HIGH]}` → `candidates[0].content.parts[*].text` (bỏ phần `thought`). Model mặc định `gemini-3.8-flash`, người dùng đổi được. Bị chặn (`promptFeedback.blockReason` hoặc `finishReason` ∈ SAFETY/PROHIBITED_CONTENT/BLOCKLIST/SPII/RECITATION) → lỗi "Gemini từ chối dịch đoạn này vì bộ lọc an toàn"; lô nhiều đoạn tự rơi về dịch từng đoạn, đoạn lẻ báo lỗi rõ. `MAX_TOKENS` → coi là kết quả cắt cụt (dịch lại từng đoạn). Khóa miễn phí tạo ở Google AI Studio (aistudio.google.com/apikey). Lô ≤ 6.000 ký tự. Địa chỉ gốc đổi được bằng `BOOKUP_GEMINI_BASE_URL` (chỉ để test với server giả). |
| Claude CLI / Antigravity CLI / Gemini CLI (`cli_ai.rs`) | Dịch qua CLI AI đã cài và đăng nhập sẵn, provider `claude-cli` / `agy-cli` / `gemini-cli`, **mặc định TẮT**: chỉ chạy khi `Settings::cli_consent[<id>] == true` (người dùng bật công tắc kèm lời giải thích: nội dung sách gửi qua tài khoản CLI của họ, tính vào hạn mức/gói của họ, điều khoản dịch vụ đó áp dụng). Tìm CLI: biến môi trường `BOOKUP_CLAUDE_CLI`/`BOOKUP_GEMINI_CLI` → PATH → vị trí cài mặc định từng hệ điều hành; phát hiện (`cli_ai_detect`) chỉ lấy đường dẫn + `--version`, trạng thái đăng nhập chỉ biết khi bấm "Kiểm tra đăng nhập" (`cli_ai_check`, gọi thử thật dịch một từ). Cờ lấy từ `--help` thật: **Claude** `claude -p --output-format json --tools "" --strict-mcp-config --no-session-persistence --disable-slash-commands --permission-mode dontAsk --system-prompt <prompt dịch>` → đọc trường `result`/`is_error`; **Gemini** `gemini -p "<câu dẫn>" -o json --approval-mode plan --skip-trust` (stdin được nối vào prompt) → trường `response`; **Antigravity CLI (`agy`, người kế nhiệm Gemini CLI)** `agy --output-format json --print-timeout 280s --disable-slash-commands -p <prompt>` → trường `response`; agy KHÔNG đọc stdin làm prompt (đã thử), nên với agy prompt bắt buộc đi qua `-p` (lô ≤ 6.000 ký tự; đánh đổi được ghi rõ ở UI); ở chế độ không tương tác agy tự từ chối mọi công cụ cần quyền (`denied_actions`). Gemini CLI không có cờ tắt hẳn công cụ nên chỉ chặn bằng plan mode (chỉ đọc) + thư mục rỗng; bản Gemini CLI cũ có thể báo "no longer supported" (Google chuyển sang Antigravity). An toàn: chạy trong thư mục tạm RỖNG (xóa sau khi xong), prompt qua stdin (không qua tham số; ngoại lệ agy, xem trên), timeout 300 s, một tiến trình mỗi lúc (mutex), `CREATE_NO_WINDOW` trên Windows, hủy được (`cancel_translation` → `cli_ai::cancel`, kill tiến trình), system prompt dặn nội dung sách là dữ liệu cần dịch, không phải lệnh. Lỗi phân loại: chưa đăng nhập ("Claude CLI chưa đăng nhập. Hãy mở Terminal và chạy `claude` để đăng nhập"), hết hạn mức, quá thời gian, CLI không còn được hỗ trợ. Codex CLI chưa làm (máy phát triển không có để đọc `--help`). |
| OpenAI-compatible | `POST {base}/chat/completions` `{model, messages:[system,user]}` → `choices[0].message.content`. Dùng cho OpenAI, OpenRouter, Ollama, LM Studio. |

Quy tắc chung:

- System prompt (`system_prompt(source, target)`): nêu rõ chiều dịch ("from Vietnamese into natural, fluent English"; nguồn chưa biết thì để mô hình tự nhận diện). Việt → Anh có thêm chỉ dẫn văn phong: tiếng Anh tự nhiên (không dịch từng chữ), xử lý đại từ/xưng hô tiếng Việt theo ngữ cảnh, giữ tên riêng tiếng Việt có dấu (Nguyễn Du, Hà Nội) hoặc theo quy ước chuẩn (Hanoi, Saigon), không phiên âm lung tung. Dịch văn học tự nhiên, giữ giọng văn, thống nhất tên riêng, không thêm ghi chú; trả về **chỉ** mảng JSON chuỗi cùng số phần tử. Parse mảng giữa `[` đầu và `]` cuối (chịu được ```json fences).
- Lệch số phần tử hoặc lỗi format → dịch lại từng đoạn. Đoạn dài hơn kích thước lô → `chunk_text` rồi nối.
- Retry tối đa 2 lần, backoff 2s/4s, cho 429/5xx/lỗi mạng.
- **Quy ước lỗi "nói tiếng người"** (cả `translate.rs` và `components.rs`): thông điệp lỗi có dạng `câu tiếng người\nchi tiết: <kỹ thuật: URL, mã HTTP, lỗi hệ điều hành>`. UI chỉ hiện dòng đầu; phần chi tiết chỉ có trong nút "Sao chép chi tiết". 401/403 → "không chấp nhận khóa API", 429 → "đang giới hạn số lượt", 5xx → "máy chủ đang gặp sự cố", lỗi mạng → "không kết nối được".
- Tiêu đề chương được dịch cùng lô đầu tiên của chương (phần tử đầu mảng), lưu vào `chapter_titles`.
- Sau **mỗi lô** lưu `translation.<lang>.json` để không mất công khi tắt app giữa chừng.
- Không gửi dữ liệu cá nhân nào ngoài nội dung sách.

### 6.4 Sách nói (`tts.rs`)

> Thiết kế đầy đủ, quyết định và số đo: **`docs/TTS-VieNeu.md`**. Edge TTS (WebSocket) đã bị xóa: máy chủ Microsoft trả 403 từ khi thêm token chống lạm dụng mới và dự án không lách cơ chế đó.

```rust
tts::synthesize(&Settings, &VoiceService, text, voice, lang: Option<&str>).await -> Result<Audio{bytes, mime}>   // một đoạn → WAV; voice rỗng → theo lang
tts::synthesize_long(&Settings, &VoiceService, &[String], voice).await -> Result<Audio>                           // cả chương → MP3
tts::synthesize_long_with(.., voice, langs: &[Option<String>], on_chunk: &dyn Fn(done, total) -> bool)            // đổi giọng theo đoạn + tiến độ + hủy
tts::chapter_langs(book_lang, target, ContentMode, &[String]) -> Vec<Option<String>>                              // ngôn ngữ từng đoạn
tts::system_voices() -> Vec<SystemVoice{name,lang}>                                                               // Windows (WinRT) / macOS (`say`) / Linux (`espeak-ng`); rỗng nếu không có
tts::kokoro_catalog() -> Vec<VoiceInfo>                                                                           // danh mục giọng Kokoro cố định (id, nhóm, giới tính, điểm)
tts::vieneu::{setup(root, on_line), VoiceService (= VieneuService)::{new, update_settings, ensure_engine(Engine), status, voices, fetch_voices, cached_voices, synthesize_pcm(text, voice, speed), add_voice, shutdown}}
```

- **Sidecar hai engine** (`sidecar/voice_server.py`, chi tiết `docs/TTS-Kokoro.md`): HTTP trên `127.0.0.1`, cổng ngẫu nhiên; **VieNeu** (tiếng Việt) và **Kokoro** (tiếng Anh) nạp lười từng engine (`GET /health?load=<engine>`, trạng thái từng engine trong `engines`). Id giọng có tiền tố `vieneu:` / `kokoro:` (không tiền tố = VieNeu). Rust khởi động lười, chờ engine cần dùng `ok`, gửi từng đoạn ≤ 400 ký tự (`POST /v1/audio/speech`, PCM 24 kHz cả hai engine, `speed` chỉ Kokoro dùng), nối PCM rồi bọc WAV/MP3. Môi trường Python là gói dựng sẵn `voice-vieneu` (hoặc venv dự phòng `%APPDATA%\BookUp\vieneu\`); mô hình Kokoro ở `components/voice-en-kokoro/` (`--kokoro-dir`). Chế độ `external` trỏ tới server tương thích do người dùng tự chạy.
- **Chọn giọng theo ngôn ngữ** (`tts::pick_voice`): `voice` truyền vào khác rỗng → ép; không thì `Settings.tts_voices[lang]` → giọng hệ thống cùng ngôn ngữ → lỗi "Chưa có giọng đọc cho ngôn ngữ …". Ngôn ngữ đoạn: chế độ gốc = `Book.language`; dịch = nhận diện từng đoạn (không chắc → `target_lang`); song ngữ = nhận diện từng đoạn (không chắc → đoạn chẵn gốc, lẻ dịch). Sách song ngữ khi xuất sách nói đổi giọng theo đoạn.
- **Giọng hệ thống** (Windows `SpeechSynthesizer` theo mã ngôn ngữ, `SpeakingRate = 1 + rate/100`, trả WAV). Dùng khi giọng được chọn trùng tên một giọng hệ thống, hoặc `tts_engine = "windows"` (tên cũ, nay nghĩa là giọng hệ thống). Trong sách nói dài, WAV của từng đoạn được giải ra PCM và đổi về 24 kHz để nối với đoạn neural.
- **macOS**: `say -v <tên> -r <wpm> --file-format=WAVE --data-format=LEI16@22050 -o out.wav -f -` (văn bản qua stdin). **Linux**: `espeak-ng -v <mã> -s <wpm> --stdin -w out.wav` (hoặc `espeak`); `spd-say` không ghi ra file được nên không dùng. Cả hai chọn giọng theo tên rồi theo ngôn ngữ (`tts/system.rs`).
- Engine neural lỗi → rơi về giọng hệ thống **cùng ngôn ngữ** (Kokoro → tiếng Anh, VieNeu → tiếng Việt); cả hai lỗi → báo cả hai lý do. Riêng thiếu thành phần cần tải (`NeedsComponent`, vd `voice-en-kokoro`) thì trả lỗi `need-component:<id>:<thông báo>` để UI gợi ý tải đúng lúc thay vì lặng lẽ đọc bằng giọng khác.

### 6.5 Xuất (`export`)

```rust
export::formats() -> Vec<FormatInfo{id,label,ext,group /*normal|disguise*/,description}>
export::export(&Book, Option<&Translation>, ContentMode, format_id, out_path) -> Result<()>
export::suggested_file_name(&Book, format_id) -> String
```

Chưa dịch mà chọn `translated`/`bilingual` → lỗi "Sách chưa được dịch". Định dạng thường xem §8.1, ngụy trang xem §8.2.

### 6.6 Đọc từ link (`web/`)

Thiết kế và quyết định đầy đủ: [WEB-IMPORT.md](WEB-IMPORT.md). Tóm tắt:

- `web::fetch` (HTTP lịch sự: UA trung thực, giãn cách, robots.txt, chặn mạng nội bộ), `web::extract` (bộ chuyển `sites/*.toml` → `dom_smoothie`), `web::clean`, `web::chain` (chương sau, mục lục, cập nhật).
- API: `web::preview`, `web::import` (`Mode::Single | Chain | Toc`), `web::update`, `web::import_html` / `append_html` (HTML do người dùng tự mở trong cửa sổ web).
- `Book.web: Option<WebSource>` lưu link gốc, URL từng chương, `next_url`, `toc_url`; `Library::find_web_book` để dán lại cùng link thì mở lại cuốn cũ.
- Không vượt CAPTCHA/Cloudflare/tường phí: gặp chặn thì báo và đề nghị "Mở trang trong app", nơi người dùng tự xem trang.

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
    books: Arc<BookCache>,            // 3 cuốn gần nhất dạng Arc<Book>
    settings: Mutex<Settings>,
    cancel_translate: AtomicBool,
    cancel_audiobook: AtomicBool,
}
```

- `BookCache` giữ tối đa 3 cuốn `Arc<Book>` mở gần nhất để mở lại / dịch / xuất khỏi đọc và parse lại JSON nhiều MB. Mỗi mục kèm `Library::book_stamp` (kích thước + mtime của `book.json`) lúc đọc: sách bị lưu lại (nhập lại, thêm chương web…) thì dấu vân tay lệch và mục tự bị bỏ; `delete_book` còn gọi `invalidate`. Vì thế không có đường ghi nào phải nhớ vô hiệu.
- Các command chạm đĩa với sách (`list_books`, `get_book`, `get_translation`, `save_progress`, `delete_book`, `ensure_cover`, `get_cover`, `open_book_bundle`, `get_book_meta`) là `async` và chạy việc nặng trong `spawn_blocking` — command đồng bộ của Tauri chạy trên luồng chính nên đọc JSON hàng MB ở đó làm đứng cửa sổ.
- **Giao thức `bookup://`** (`register_asynchronous_uri_scheme_protocol`): phục vụ ảnh bìa tại đường dẫn `/cover/<id>` (200 `image/jpeg`, 404 nếu không có). Địa chỉ theo nền tảng: Windows/Android (WebView2) `http://bookup.localhost/cover/<id>`, macOS/Linux `bookup://localhost/cover/<id>`; `api.coverUrl()` chọn theo `navigator.userAgent` và `<img>` tự thử dạng còn lại một lần nếu lỗi. Đã kiểm trên Windows/WebView2 (200, `<img>` nạp được); macOS/Linux chưa kiểm trực tiếp. UI không còn giữ data URL base64 của bìa.

### 7.3 Hợp đồng command (frontend gọi `window.__TAURI__.core.invoke(name, args)`)

Tất cả trả `Result<T, String>` (thông điệp lỗi tiếng Việt, đọc được). Tham số JS dùng **camelCase** (Tauri tự map sang snake_case).

| Command | Tham số | Trả về | Ghi chú |
|---------|---------|--------|---------|
| `get_settings` | – | `Settings` | Đã xóa các trường khóa API (`Settings::redacted`) |
| `save_settings` | `settings` | `()` | Ghi đĩa ngay. Bỏ qua các trường `*_api_key` UI gửi lên (khóa chỉ đổi qua `set_api_key`/`clear_api_key`) |
| `api_key_status` | – | `{claude,openai,gemini:{saved,hint,storage}, file_fallback}` | S10. Không bao giờ chứa khóa đầy đủ (§5.1 "Khóa API") |
| `set_api_key` | `name` (`claude`\|`openai`\|`gemini`), `value` | `api_key_status` | S10. Ghi vào kho mật khẩu hệ điều hành; kho lỗi → rơi về file (`file_fallback: true`) |
| `clear_api_key` | `name` | `api_key_status` | S10. Xóa ở kho và file |
| `cli_ai_detect` | – | `[{id,name,path,version,status,message}]` | S10. Chỉ đường dẫn + phiên bản, không gọi dịch vụ |
| `cli_ai_check` | `id` (`claude`|`gemini`) | `CliInfo` | S10. Gọi thử thật; từ chối nếu chưa bật cho phép |
| `open_url` | `url` | `()` | S10. Mở trình duyệt mặc định; chỉ cho phép vài địa chỉ https đã biết (hướng dẫn lấy khóa API) |
| `ocr_status` | – | `OcrStatus` | |
| `tts_voices` | – | `{ vieneu: VoiceInfo[], kokoro: VoiceInfo[], system: SystemVoice[] }` | `VoiceInfo { id /*có tiền tố engine*/, label, custom, engine, lang, gender, grade }`. VieNeu lấy từ cache nếu sidecar chưa chạy; Kokoro là danh mục cố định |
| `third_party_licenses` | – | `{ installed, sections: [{title, text}] }` | Nội dung `LICENSES/` của gói giọng đọc + ghi chú giấy phép Kokoro (Giới thiệu › Giấy phép bên thứ ba) |
| `vieneu_status` | – | `{ installed, running, loading, installing, url?, mode, error?, download_progress?, source ("pack"\|"venv"\|"external"\|"none") }` | `download_progress` 0–1 khi sidecar đang tải mô hình |
| `vieneu_setup` | – | `()` | Chạy nền; emit `vieneu-setup-progress { line, stage }`, `vieneu-setup-done { ok, error? }` |
| `vieneu_start` | – | trạng thái như `vieneu_status` | Khởi động sidecar, chờ tới khi sẵn sàng |
| `vieneu_add_voice` | `name`, `path?` | `VoiceInfo[]` | `path` rỗng → hộp thoại chọn file audio mẫu (nhân bản giọng) |
| `components_list` | – | `{ components: ComponentInfo[], installing: string \| null, platform }` | Manifest đã xác minh chữ ký (hoặc cache khi offline). `ComponentInfo` (camelCase): `id, title, description, license, version, installedVersion?, state ("absent"\|"installed"\|"update"), available, size, extraDownloadMb, installedBytes` |
| `component_install` | `id` | `()` | Chạy nền, một thành phần tại một thời điểm. Emit `component-progress`; kết thúc `component-done`. Với `voice-vieneu`: sau khi cài gói còn pha `model` (tải mô hình qua sidecar) |
| `component_cancel` | – | `()` | Hủy tải đang chạy (giữ file `.part` để tiếp tục) |
| `component_remove` | `id` | `number` (byte giải phóng) | `voice-vieneu` xóa cả cache mô hình; giữ giọng nhân bản |
| `first_run` | – | `boolean` | `true` khi chưa có `settings.json` → UI hiện wizard (DISTRIBUTION §5) |
| `list_books` | – | `BookMeta[]` | Đọc từ chỉ mục `meta.json` (§5), không parse sách |
| `get_book_meta` | `id` | `BookMeta` | Một cuốn (hộp Xuất dùng, thay cho `list_books` + lọc) |
| `open_book_bundle` | `id` | `{ book, meta, target, translation, bookmarks, annotations }` | Mở sách trong một lần gọi (thay cho `list_books` + `get_book` + `get_book_target` + `get_translation` + `list_bookmarks` + `list_annotations`); sách lấy từ `BookCache` |
| `pick_book_file` | – | `string \| null` | Hộp thoại mở, filter theo `SUPPORTED_EXTENSIONS` |
| `pick_folder` | – | `string \| null` | Thư mục ảnh |
| `import_book` | `path`, `skipPackPrompt?` | `BookMeta` | `spawn_blocking`; emit `import-progress`. Lưu bìa (`cover.jpg`) sau khi lưu sách. Bị `import_cancel` thì trả lỗi `Đã hủy nhập sách.` và không lưu gì |
| `import_cancel` | – | `()` | Đặt cờ hủy; `import_file_cancellable` kiểm tra giữa các trang OCR (PDF scan, thư mục ảnh) |
| `touch_book` | `id`, `mode?` (`read`\|`listen`) | `()` | Ghi `opened_at` (+ `mode`) vào `progress.json`; UI gọi khi mở sách và khi rời trình đọc |
| `get_cover` | `id` | `string \| null` | Ảnh bìa dạng data URL JPEG (còn giữ cho tương thích; UI dùng `bookup://`) |
| `ensure_cover` | `id` | `boolean` | Sách cũ chưa có bìa: tạo từ file gốc (EPUB: ảnh bìa trong OPF; PDF: render trang 1; ảnh); `true` = có bìa (UI nạp qua `bookup://`); không lấy được thì ghi `cover.none` |
| `get_book` | `id` | `Book` | |
| `delete_book` | `id` | `()` | Frontend tự hỏi xác nhận trước |
| `get_translation` | `id`, `lang?` | `Translation` | `lang` mặc định = ngôn ngữ đích hiện hành của sách; chưa dịch → bản rỗng |
| `get_book_target` | `id` | `string` | Ngôn ngữ đích hiện hành (riêng hoặc theo quy tắc mặc định) |
| `set_book_target` | `id`, `lang?` | `string` | Đặt đích riêng cho sách (`lang` rỗng = theo quy tắc mặc định); từ chối đích trùng ngôn ngữ sách; trả đích hiện hành |
| `translate_chapter` | `id`, `chapter`, `lang?` | `Translation` (toàn bộ, đã cập nhật) | Chỉ dịch đoạn còn `None`; emit `translate-progress` (kèm delta, §7.4) |
| `translate_book` | `id`, `lang?` | `()` | Chạy nền (`tauri::async_runtime::spawn`), tuần tự từng chương; emit `translate-progress`, kết thúc emit `translate-done { bookId, ok, error? }` |
| `cancel_translation` | – | `()` | Đặt cờ; dừng sau lô hiện tại |
| `tts_speak` | `text`, `voice?`, `lang?` | `{ mime: "audio/wav", base64 }` | `voice` rỗng → giọng của `lang` trong `tts_voices`. Thiếu thành phần → lỗi `need-component:<id>:<msg>` |
| `save_progress` | `id`, `chapter`, `paragraph` | `()` | Frontend gọi có debounce ~1s |
| `list_bookmarks` | `id` | `Bookmark[]` | `Bookmark { chapter, paragraph, snippet, created_at }`, sắp theo chương rồi đoạn. Chưa có/hỏng file → mảng rỗng |
| `toggle_bookmark` | `id`, `chapter`, `paragraph`, `snippet` | `Bookmark[]` (danh sách mới) | Chưa có thì thêm, có rồi thì bỏ. `snippet` (chữ đang xem của đoạn) được gom khoảng trắng và cắt 160 ký tự. Lưu `bookmarks.json`; xóa sách (`delete_book`) xóa luôn file này; thư viện chuyển chỗ chép cả thư mục sách nên file đi theo |
| `export_bookmarks` | `id` | `string \| null` | Hộp thoại lưu `.md` (danh sách "Chương n (tên), đoạn m: trích đoạn"); `null` nếu hủy; lỗi nếu sách chưa có đánh dấu |
| `vocab_list` | – | `VocabEntry[]` | Cả sổ, mới nhất trước. File hỏng → lỗi |
| `vocab_add` | `entry` (chỉ cần `term`, `lang`; `examples?`, `meaning?`) | `VocabEntry` | Lưu hoặc gộp với từ trùng (§5.2) |
| `vocab_update` | `entry` | `VocabEntry` | Ghi đè theo `id` (sửa nghĩa, `suspended`); giữ `created_at` |
| `vocab_delete` | `id` | `()` | |
| `vocab_due` | – | `VocabEntry[]` | Từ đến hạn ôn (không gồm đã thuộc), đến hạn sớm nhất trước |
| `vocab_review` | `id`, `grade` (1 Quên, 2 Khó, 3 Nhớ, 4 Dễ) | `VocabEntry` | Áp `schedule` rồi lưu |
| `vocab_preview` | `id` | `[f32; 4]` | Số ngày tới lần ôn sau cho bốn mức |
| `vocab_stats` | – | `{ total, due, learned, suspended }` | |
| `vocab_lookup` | `term`, `sentence?`, `from`, `to` | `{ meaning, detail }` | **Gọi mạng nếu dịch vụ là online**; UI chỉ gọi sau khi người dùng bấm "Lưu từ" |
| `vocab_export` | `format` (`csv`\|`anki`) | `string \| null` | Hộp thoại lưu; `null` nếu hủy; lỗi nếu sổ trống |
| `list_annotations` | `id` | `Annotation[]` | Sắp theo (chương, đoạn, vị trí). Chưa có/hỏng file → mảng rỗng |
| `save_annotation` | `id`, `annotation` | `Annotation` (đã lưu) | `annotation.id` rỗng → thêm (lõi tạo id `[a-z0-9]{12}` và `created_at`), có id → sửa (giữ `created_at`). Kiểm tra `start <= end`, `color` ∈ yellow/green/blue/pink, `note` ≤ 10 000 ký tự |
| `delete_annotation` | `id`, `annId` | `Annotation[]` (còn lại) | Hết thì xóa file |
| `export_notes` | `id` | `string \| null` | Hộp thoại lưu `.md`: gộp theo chương, `- 🔖 Đoạn m: …` (đánh dấu trang) rồi `> trích dẫn` kèm ghi chú (tô sáng); `null` nếu hủy; lỗi nếu chưa có gì. Thay `export_bookmarks` |
| `export_formats` | – | `FormatInfo[]` | |
| `export_book` | `id`, `format`, `mode`, `lang?` | `string \| null` (đường dẫn đã lưu) | Hộp thoại lưu với `suggested_file_name`; null nếu hủy |
| `export_audiobook` | `id`, `mode` (`original`/`translated`/`bilingual`), `voice?`, `lang?` | `string \| null` (thư mục) | Chạy nền; mỗi chương một file `NN - <tên>.mp3` (`.wav` với giọng Windows); emit `audiobook-progress` (theo từng đoạn); hủy bằng `cancel_audiobook` |
| `cancel_audiobook` | – | `()` | |
| `reveal_path` | `path` | `()` | `explorer /select,<path>` |
| `set_window_title` | `title` | `()` | Dùng cho skin ngụy trang |
| `take_pending_open_files` | – | `string[]` | Lấy (và xóa) file hệ điều hành yêu cầu mở trước khi UI sẵn sàng; **UI phải gọi một lần lúc khởi động**, sau đó file mới đến qua event `open-files` |
| `check_update` | – | `UpdateInfo \| null` | Hỏi máy chủ cập nhật; `UpdateInfo = { currentVersion, version, notes?, date? }` |
| `install_update` | – | `()` | Tải + cài bản mới + khởi động lại; tiến độ qua event `update-progress` |
| `skip_update_version` | `version` | `()` | "Bỏ qua bản này": không tự báo lại đúng bản đó |
| `translate_text` | `text`, `source?`, `lang?` | `string` | **Bổ sung bởi S2** cho nút "Thử dịch" ở Cài đặt (§9.2.5): dịch một câu bằng translator hiện hành (UI đã `save_settings` ngay trước đó). Hợp đồng gốc không có command nào dịch văn bản tự do. |
| `web_preview` | `url` | `WebPreview` + `existing_id?` | "Đọc từ link" (docs/WEB-IMPORT.md). Bị chặn / không trích được: `blocked` có chữ và `can_open_in_app = true` |
| `web_import` | `url`, `mode` (`single`\|`chain`\|`toc`), `max?`, `from?`, `to?` | `{ meta: BookMeta, notice?, existing, added }` | Tiến độ qua `import-progress` (`stage: "web"`). Link đã có trong thư viện → trả cuốn đó (`existing = true`). Dừng/lỗi giữa chừng vẫn giữ chương đã lấy (`notice`). Lỗi mà "Mở trang trong app" giúp được mang tiền tố `web-blocked:` |
| `web_update` | `id`, `max?` | như `web_import` | Lấy chương mới của truyện nhiều chương |
| `web_cancel` | – | `()` | Dừng tác vụ web đang chạy |
| `web_open_window` | `url`, `bookId?` | `()` | Mở cửa sổ "Mở trang trong app" (WEB-IMPORT §6) |
| `web_window_hide` | `hidden` | `()` | Boss key ẩn/hiện cửa sổ web |

### 7.4 Sự kiện (Rust → JS, `window.__TAURI__.event.listen`)

| Event | Payload |
|-------|---------|
| `import-progress` | `{ stage, current, total, message }` |
| `translate-progress` | `{ bookId, chapter, done, total, message, items? }` (done/total tính theo đoạn của toàn phiên dịch). `items` = các đoạn vừa dịch ở lô đó: `[[chỉ số đoạn, bản dịch], …]`, tiêu đề chương là chỉ số `-1`; UI vá thẳng vào bản dịch đang mở nên không còn tải lại cả bản dịch mỗi 2,5 giây (chỉ tải một lần khi `translate-done`, phòng khi mở sách giữa chừng) |
| `translate-done` | `{ bookId, ok, error? }` |
| `audiobook-progress` | `{ bookId, chapter, total, message }` |
| `audiobook-done` | `{ bookId, ok, path?, error? }` |
| `file-dropped` | `{ paths: string[] }` |
| `web-captured` | `{ meta, added, notice?, kind, created }` — cửa sổ "Mở trang trong app" vừa lấy xong một trang (gửi tới cửa sổ chính) |
| `component-progress` | `{ id, phase ("manifest"\|"download"\|"verify"\|"extract"\|"model"), downloaded, total, percent (0–100), speedBps, etaSecs? }` |
| `component-done` | `{ id, ok, error?, cancelled }` |
| `open-files` | `{ paths: string[] }` — file được mở từ ngoài ("Mở bằng BookUp", tham số dòng lệnh, macOS Finder, bản thứ hai của app). UI xử lý như `file-dropped` (nhập rồi mở sách). File đến trước khi UI sẵn sàng được giữ lại; lấy bằng `take_pending_open_files` |
| `update-available` | `{ currentVersion, version, notes?, date? }` — tự kiểm tra lúc khởi động (tối đa 1 lần/ngày) thấy bản mới và người dùng chưa chọn "Bỏ qua" |
| `update-progress` | `{ phase: "downloading" \| "installing" \| "done", downloaded, total? }` (byte) |

### 7.5 Luồng dịch một chương (tham chiếu)

1. Lấy `Book`, `Translation` (load + `fit_to`).
2. Gom `(index, text)` các đoạn `None`; nếu `chapter_titles[c]` là None thì chèn tiêu đề làm phần tử đầu (index đặc biệt).
3. `make_batches` → với từng lô: kiểm tra cờ hủy → `translate_batch` → ghi vào Translation → emit delta + progress → **ghi file gộp**.
4. Trả Translation mới.

Ghi file (`translate_chapter_stream`): mỗi lô ghi lại cả `translation.<lang>.json` thì dịch truyện dài tốn O(số lô × kích thước bản dịch). Nên app ghi tối đa mỗi 3 giây một lần, cộng một lần ghi cuối khi hết chương, bị hủy hoặc lỗi (lỗi của chính việc dịch được ưu tiên báo). Việc ghi chạy trong `spawn_blocking` trên bản sao của `Translation`. Tắt app/mất điện giữa chừng chỉ mất tối đa các lô trong khoảng 3 giây cuối. `translate_chapter` (CLI, test) giữ hành vi cũ: ghi sau mỗi lô.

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

1. **Thư viện** (v0.2, `ui/js/library.js`; ảnh thử ở `docs/images/library-v2/`)
   - **Dải "Tiếp tục đọc"** đầu trang: sách mở gần nhất mà chưa đọc xong (theo `opened_at`/`updated_at`), có tên chương đang đọc, thanh %, nút **Đọc tiếp** và **Nghe tiếp** (chỉ khi lần cuối đang nghe: `mode = "listen"`). `app.js` gọi `touch_book` khi mở sách và khi rời trình đọc.
   - **Thanh công cụ:** ô tìm theo tên sách/tác giả (bỏ dấu, `đ`→`d`, mọi từ phải khớp; phím `/` hoặc Ctrl+F đưa con trỏ vào ô, Esc xóa rồi rời ô) · chip lọc **Tất cả · Đang đọc · Chưa đọc · Đã xong · Có bản dịch · Sách web · Có OCR** (kèm số lượng; `aria-pressed`) · sắp xếp **Mở gần đây · Thêm gần đây · Tên A–Z · Tiến độ** · chuyển **lưới / danh sách gọn**. Bộ lọc, sắp xếp, kiểu xem nhớ trong `localStorage` (`bookup.lib.filter|sort|view`); chữ tìm thì không. Không có kết quả → trạng thái rỗng "Không có sách nào phù hợp" + nút xóa tìm kiếm/bộ lọc. Dữ liệu dẫn xuất (đã bỏ dấu, %, thời điểm) tính một lần mỗi lần tải danh sách; gõ chữ chỉ vẽ lại vùng kết quả (debounce 120 ms) và thẻ dùng `content-visibility: auto` → 200 cuốn vẫn mượt (thử với mock: lọc/sắp xếp/tìm vài ms).
   - **Thẻ sách:** bìa dáng đứng 2:3, **không lặp tên sách**: chỉ monogram (1–2 chữ cái đầu, tiếng Trung/Nhật/Hàn lấy 1 chữ), nhãn định dạng nhỏ, màu và hoa văn (4 kiểu) theo hash của id. Có ảnh bìa thật thì phủ lên: EPUB (ảnh bìa khai báo trong OPF), PDF (trang 1 render nhỏ), file ảnh/thư mục ảnh. Ảnh lưu lúc nhập (`cover.jpg`); sách cũ chưa có thì **tạo dần** khi thẻ lọt vào màn hình, **từng cuốn một**, nghỉ 150 ms giữa các cuốn, bỏ hàng đợi khi rời Thư viện; thất bại ghi `cover.none` để khỏi thử lại (file gốc mất thì không ghi, thử lại được sau). Còn lại như cũ: tên, tác giả, số chương/từ, nhãn dịch/OCR, thanh %, "Cập nhật chương mới" của sách web.
   - **% đã đọc chính xác** (`readInfo`): số đoạn của các chương trước vị trí + đoạn hiện tại, tính trên `BookMeta.chapter_paragraphs`; "Đã xong" khi ở đoạn cuối của chương cuối. Dữ liệu cũ thiếu trường này thì ước lượng chia đều như trước.
   - Nút "Thêm sách" (chọn file), "Thêm thư mục ảnh", vùng kéo-thả toàn màn hình.
   - **Nhập sách:** hộp tiến độ (stage + thanh % + thông điệp) có nút **Hủy nhập** — hủy xong không có sách dở (backend không ghi gì trước khi nhập xong; cờ kiểm tra giữa các trang OCR nên dừng sau trang đang xử lý) và hủy luôn các file còn chờ trong đợt. Lỗi hiện rõ kèm gợi ý.
   - **Thả file/mở file khi đang đọc:** không còn đẩy về Thư viện. Nhập chạy nền, hiện thanh tiến độ nhỏ (góc dưới trái, có nút Hủy); xong thì toast "Đã thêm "…"" kèm nút **Mở**, người dùng vẫn ở trang đang đọc (trừ file mở từ hệ điều hành thì mở sách ngay).
   - Menu thẻ: Đọc, Xuất…, Xóa (hỏi xác nhận).
2. **Đọc** (mã: `ui/js/reader.js`, `reader-search.js`, `reader-select.js`; CSS: `ui/css/reader.css`; ảnh: `docs/images/reader-v2/`)
   - **Thanh công cụ một hàng** (không xuống dòng ở 900px, tên sách cắt bằng "…" và luôn thấy): `[← Thư viện] [☰] Tên sách | [Gốc | <ngôn ngữ đích> | Song ngữ] [🌐 Dịch ▾] | [Aa ▾] [🎧 Nghe] [⋮]`. Thanh được dựng một lần (`buildTools`) rồi cập nhật tại chỗ (`syncTools`) nên popover đang mở không bị đóng khi dịch/đổi cỡ chữ. Nút 🎧 chỉ còn biểu tượng khi cửa sổ ≤ 1060px.
     - **Dịch ▾** (popover): chọn ngôn ngữ đích (nhớ riêng từng cuốn; vô hiệu khi đang dịch), "Dịch chương này", "Dịch cả sách", thanh và chữ "Đã dịch x% (a/b đoạn)", khi đang dịch hiện trạng thái + % + nút **Hủy**; nút trên thanh hiện "Dịch 45%" kèm spinner.
     - **Aa ▾** (popover): cỡ chữ (A− / `19 px` / A+), màu nền Sáng/Sepia/Tối (mục đang chọn có nền nhấn và dấu ✓, `aria-checked`), giãn dòng (Gọn 1.6 / Vừa 1.8 / Thoáng 2.1), độ rộng cột (Hẹp 620 / Vừa 740 / Rộng 920 px), "Song ngữ: Chồng / Hai cột". Mọi lựa chọn lưu `localStorage` (`fontSize`, `theme`, `lineHeight`, `colWidth`, `biLayout`) và áp bằng biến CSS `--rd-lh`, `--rd-w` trên `#rd-col`.
     - **⋮** (menu): Tìm trong sách (Ctrl+F) · Chế độ tập trung (Z) · Xuất… · Ngụy trang ▸ (danh sách skin + nhắc phím sếp) · Cài đặt. ↑/↓ chọn mục.
     - Popover/menu dùng chung `dropdown()` ở `chrome.js`: `aria-haspopup` (`menu` hoặc `dialog`), `aria-expanded`, đóng bằng Esc (trả focus về nút) hoặc bấm ra ngoài; chỉ **một** cặp listener `document` cho toàn app, không gắn thêm mỗi lần vẽ lại.
   - **Mục lục / Đánh dấu** (thanh trái, thu gọn được bằng ☰): hai tab `Mục lục` (chương đã dịch có ✓) và `Ghi chú (n)` (←/→ đổi tab). Tab Ghi chú gộp đánh dấu trang, tô sáng và ghi chú theo chương, có bộ lọc Tất cả / Có ghi chú / 4 màu; bấm một mục để nhảy tới đoạn (đổi chương nếu cần, nháy nhẹ), ✎ sửa ghi chú tại chỗ, × xóa; mục tô sáng không còn khớp chữ (bản dịch đã làm lại) ghi "không còn khớp"; nút "Xuất ghi chú (.md)" (cũng có ở menu ⋮).
   - **Vùng đọc:** tiêu đề chương, các đoạn; đoạn đang được đọc to được tô sáng và tự cuộn tới. Lề rộng 48px hai bên chứa nút 🔖 (trái) và 🎧 (phải) của từng đoạn — rê chuột/Tab/focus thì hiện; đoạn đã đánh dấu thì 🔖 luôn hiện.
   - **Song ngữ:** cửa sổ ≥ 1150px và chọn "Hai cột" → gốc bên trái, dịch bên phải, mỗi cặp đoạn là một hàng lưới (`.bi` = CSS grid 2 cột) nên luôn thẳng hàng; hẹp hơn hoặc chọn "Chồng" thì xếp chồng như cũ. Mỗi khối có nút 🎧 riêng; 🔖 gắn ở khối gốc.
   - **Tìm trong sách (Ctrl+F / F3):** ô tìm nổi góc trên phải vùng đọc, tìm **cả sách** trong bản đang hiển thị (Gốc → gốc; dịch → bản dịch, đoạn chưa dịch thì bản gốc; song ngữ → cả hai). So khớp **bỏ dấu và hoa/thường** ("tieng" ra "Tiếng", đ=d). Hiện "x/y kết quả" (`aria-live`), Enter / Shift+Enter tới/lùi (vòng tròn, tự đổi chương), mọi chữ khớp trong chương được tô (`mark.hit`, kết quả đang chọn đậm hơn); Esc đóng. Sách lớn: lập chỉ mục khi mở ô tìm — chữ đã "gấp" dấu của từng đoạn — và cả bước lập chỉ mục lẫn bước tìm chạy theo **lát ~12ms rồi nhường luồng** (`setTimeout 0`), lượt tìm cũ bị bỏ khi gõ tiếp; dừng đếm ở 5000 kết quả ("5000+"). Đo thử trên sách giả 24.000 đoạn: ra kết quả đầu < 1,5 giây, UI không treo. Chỉ mục dựng lại khi đổi chế độ xem hoặc bản dịch thay đổi (kết quả giữ vị trí, không tự cuộn).
   - **Tiến độ khi đọc:** thanh mảnh 3px dưới vùng đọc + "Chương 3/12 · 45%" (% cả sách = số đoạn các chương trước + phần chương đã lướt qua; `role=progressbar`).
   - **Chế độ tập trung:** phím `Z` hoặc ⋮ › Chế độ tập trung ẩn thanh công cụ và mục lục; rê chuột lên mép trên (10px) thì thanh trượt xuống, rời ra thì ẩn; Tab vào thanh cũng làm nó hiện; `Z` hoặc `Esc` để thoát. Esc chỉ thoát tập trung khi không có menu/ô tìm/bong bóng đang mở và **không đang ngụy trang**; mọi phím tắt của màn Đọc (Ctrl+F, Z, Esc…) bị bỏ qua khi có skin/panic/hộp thoại nên không đè phím sếp (`` ` ``, F12, Ctrl+Shift+D, Esc của skin).
   - **Dịch xong:** đang xem "Gốc" mà dịch xong chương/cả sách → toast có nút "Xem bản dịch" / "Xem song ngữ". Bấm "Dịch sang …" ở banner "chương chưa dịch" thì dịch xong tự chuyển sang Song ngữ.
   - **Bôi đen để dịch nhanh:** chọn một từ/cụm ≤ 300 ký tự trong vùng đọc → bong bóng nhỏ "Dịch" / "Nghe" gần vùng chọn (phím tắt `T` / `N` khi bong bóng đang hiện, `Esc` đóng). Bôi đen **không gọi mạng**; chỉ khi bấm "Dịch" mới gọi `translate_text` (đoạn đó, từ ngôn ngữ của đoạn sang đích — chọn trong bản dịch thì dịch ngược về ngôn ngữ gốc) và hiện kết quả ngay trong bong bóng (Sao chép / Đóng); "Nghe" gọi `tts_speak` rồi phát tại chỗ (tạm dừng sách nói đang chạy). Ẩn khi cuộn khỏi vùng chọn, đổi chương, vào ngụy trang.
   - **Lưu từ vào sổ từ vựng** (`vocabButton(info)` trong `reader-select.js`, logic dùng chung ở `vocab-store.js`): vùng chọn ≤ 6 từ nằm trọn trong **một đoạn gốc** (không phải bản dịch) thì bong bóng có thêm "Lưu từ" (phím `V`). Bấm: (1) lưu ngay với nghĩa trống (ví dụ = câu chứa vùng chọn cắt theo dấu câu, kèm bản dịch cả đoạn nếu đã có); (2) rồi mới gọi `vocab_lookup` và điền nghĩa vào ô nghĩa của bong bóng, nhưng không đè nếu người dùng đã gõ; lỗi mạng chỉ báo nhẹ "Bạn có thể tự gõ nghĩa" + Thử lại. Bong bóng hiện từ, nghĩa (sửa tại chỗ, Enter lưu), detail, Nghe, Xong. Từ đã có trong sổ thì nút thành "Trong sổ ✓": chỉ xem, không gọi mạng, kèm "Thêm câu này" nếu câu hiện tại chưa là ví dụ.
   - **Gạch chân từ trong sổ** (Aa ▾ › "Gạch chân từ trong sổ", mặc định Bật): gạch chấm (`span.vw`, màu `--accent`) các từ trong sổ ở văn bản gốc, cùng ngôn ngữ, khớp nguyên từ không phân biệt hoa thường; cụm nhiều từ khớp trọn cụm; `title` là nghĩa. Bộ khớp dựng một lần mỗi khi sổ đổi (Set cho từ đơn, một regex chỉ cho các cụm); chỉ chạy trên đoạn đang vẽ, sau `chapter-painted`, không chạy lúc cuộn; hoãn tới khi bong bóng đóng để không phá vùng chọn. Không áp ở chế độ "Dịch" (đoạn đang hiện bản dịch). Đo trên mock (`?vocab=2000`, 2 001 từ): ≈ 1 ms cho chương 3 đoạn, ≈ 50 ms cho chương giả 303 đoạn / 7 777 chỗ khớp, một lần mỗi lần vẽ.
   - **Màn Từ vựng** (view `vocab`, `js/vocab.js`; vào từ nút "Từ vựng · N" ở thanh trên Thư viện — N là số từ đến hạn — từ thẻ "N từ cần ôn hôm nay · Ôn ngay" ở Thư viện, hoặc menu ⋮ của màn Đọc; thoát bằng Esc / ← / "Quay lại" về màn trước). **Ôn tập**: thẻ lật; mặt trước từ to, nghe, câu ví dụ có từ được tô; Space/Enter/bấm để lật; mặt sau nghĩa (ô nhập nếu còn trống), detail, bản dịch câu, tên sách + "Mở trong sách" (nhảy tới đoạn); bốn nút Quên/Khó/Nhớ/Dễ (phím 1–4) ghi khoảng ôn kế tiếp ("10 phút", "1 ngày"…); Quên thì thẻ quay lại cuối hàng đợi trong phiên; hết thẻ hiện "Xong hôm nay". **Danh sách**: tìm bỏ dấu, lọc tất cả/đến hạn/đã thuộc/theo sách, sắp mới nhất hoặc A–Z, sửa nghĩa tại chỗ, Đã thuộc/Ôn lại, xóa (có xác nhận), Xuất ▾ CSV/Anki (ghi chú "Anki → File → Import"). Danh sách hiện 200 dòng một lần ("Hiện thêm").
   - **Đánh dấu trang:** 🔖 ở lề trái của đoạn (bật/tắt, `aria-pressed`); lưu theo sách ở `bookmarks.json` (§5, lệnh `list_bookmarks`/`toggle_bookmark`/`export_bookmarks` ở §7.3). Xóa sách xóa luôn file. Các định dạng sách không có chỗ chứa đánh dấu/ghi chú: dùng "Xuất ghi chú (.md)".
   - **Tô sáng và ghi chú** (`ui/js/reader-notes.js`, lưu ở `annotations.json`): bôi đen → bong bóng `Dịch · Nghe · Tô sáng ▾ · Ghi chú` (hàng nút Tô sáng/Ghi chú do `annotateButtons(info)` ở `reader-select.js` dựng). Tô sáng: bấm = màu dùng gần nhất, ▾ mở 4 chấm màu (vàng/xanh lá/xanh dương/hồng). Ghi chú: ô nhập trong bong bóng, Ctrl+Enter lưu, Esc hủy, lưu thì đồng thời tô sáng. Dịch/Nghe vẫn chỉ cho vùng chọn ≤ 300 ký tự nằm trong một đoạn; Tô sáng/Ghi chú không giới hạn độ dài, vùng chọn vắt nhiều đoạn thì cắt thành một tô sáng mỗi đoạn (chỉ có Tô sáng, không có Ghi chú). Bàn phím: chọn chữ bằng Shift+mũi tên, Tab vào bong bóng (xoay vòng), Esc đóng.
   - **Vị trí:** `start`/`end` là UTF-16 code unit trên chữ của `.para` (bỏ chữ trong các nút), `layer` là `orig` hoặc `trans:<lang>` nên tô bản gốc chỉ hiện ở bản gốc. Khi vẽ, nếu `text.slice(start, end) !== quote` (bản dịch làm lại) thì tìm `quote` trong đoạn: đúng một chỗ → dùng, không thì không tô trong văn bản và danh sách ghi "không còn khớp" (không xóa dữ liệu). Tô sáng chồng nhau: cái tạo sau nằm trong cùng và thắng. Ghi chú cho cả đoạn (`start = end = 0`, `quote` rỗng) dùng nút 💬 ở lề trái dưới 🔖.
   - **Vẽ:** `<mark class="hl hl-<màu>" data-ann="id">` (có `has-note` + `title` = nội dung ghi chú, tooltip khi rê); bấm vào mark mở bong bóng nhỏ: đổi màu · sửa/thêm ghi chú · sao chép trích dẫn · xóa. Đoạn không đổi chữ/tô sáng thì không bị vẽ lại (giữ vùng bôi đen). Tìm trong sách (Ctrl+F) bọc kết quả bằng `wrapRange` nên chạy xuyên qua mark tô sáng mà không phá chúng. Trong skin ngụy trang: không hiện tô sáng/💬/bong bóng.
   - Chuyển chương: nút trước/sau cuối trang, phím ←/→.
   - Lưu vị trí: đoạn đầu tiên đang nhìn thấy (IntersectionObserver), debounce 1s.
   - Chế độ bản dịch khi chương chưa dịch: hiện bản gốc kèm banner "Chương này chưa dịch sang tiếng Anh — [Dịch sang tiếng Anh]" (nhãn theo ngôn ngữ đích). Skin ngụy trang hiển thị đúng bản đang xem (bản dịch đích khi ở chế độ dịch/song ngữ).
3. **Trình phát sách nói kiểu trình phát nhạc** (thanh ghim dưới cùng, hiện khi bấm 🎧 hoặc bấm tai nghe ở một đoạn; mã: `ui/js/player.js`, `ui/css/player.css`)
   - **Trái:** tên sách, "Chương n · tên chương · đoạn x/y", chữ đoạn đang đọc một dòng cắt bằng "…" (kèm ghi chú: đang khởi động giọng, chưa dịch → đọc bản gốc, chưa cài giọng).
   - **Giữa:** đoạn trước · lùi 10 giây · Phát/Tạm dừng (nút tròn lớn) · tới 10 giây · đoạn sau; bên dưới thanh tiến độ kéo/bấm được kèm "đã nghe / tổng". Thanh tính trên **cả chương**, mỗi đoạn một khúc (vạch mờ chia đoạn): thời lượng ước tính ~15 ký tự/giây chia tốc độ, thay bằng thời lượng thật khi audio của đoạn đã sinh; còn ước tính thì tổng có "~". Kéo/bấm nhảy tới đoạn tương ứng, và tới đúng vị trí trong đoạn nếu đoạn đó đã có audio (không thì vào đầu đoạn). "Đoạn trước" khi đã nghe >3 giây sẽ về đầu đoạn như trình phát nhạc.
   - **Phải:** tốc độ 0.75×–2× (`playbackRate`, giữ cao độ); chọn giọng **theo ngôn ngữ đang đọc** (gốc → ngôn ngữ sách, dịch → ngôn ngữ đích, song ngữ → hai ô; VieNeu gom Bắc/Nam/Trung, Kokoro gom Mỹ/Anh × Nữ/Nam kèm điểm A/B/C); âm lượng + tắt tiếng (nhớ trong `localStorage`: `bookup.volume`, `bookup.muted`); **hẹn giờ tắt** 15/30/60 phút hoặc hết chương; **Danh sách đoạn** (panel playlist, bấm để nhảy); Xuất sách nói; đóng. Cửa sổ ≤1280px: gom phần này vào menu "…".
   - Mở trình phát sẽ khởi động sẵn giọng Việt và gợi ý tải đúng lúc (sách tiếng Anh mà chưa có Kokoro → "Tải giọng tiếng Anh (190 MB)"); lần đầu hiện "Đang khởi động giọng đọc…".
   - **Phát:** từng đoạn qua `tts_speak`, tải trước 2 đoạn kế (cache 8 audio, giữ cả thời lượng thật để vẽ thanh tiến độ), tự sang chương sau; mọi lần nhảy tăng `token` nên không phát chồng tiếng; audio trong cache không bị thu hồi khi dừng để nhảy lùi vẫn dùng lại được.
   - **Theo dõi trong trang:** đoạn đang đọc được tô nhẹ và tự cuộn theo. Người dùng tự cuộn (lăn chuột, chạm, kéo thanh cuộn, PageUp/Down…) thì không giật về; hiện nút nổi "Về đoạn đang đọc" khi đoạn đó ra khỏi khung nhìn. Thao tác chủ động (bấm tai nghe, danh sách, thanh tiến độ) thì cuộn theo lại.
   - **Tai nghe trên từng đoạn** (`reader.js`): rê chuột vào đoạn (cả chế độ Gốc / dịch / Song ngữ) hiện nút 🎧 ở góc trên phải, nằm trong lề, Tab tới được. Bấm = mở trình phát nếu đang đóng và phát từ đoạn đó rồi đọc tiếp; đang phát đoạn khác thì chuyển sang; đoạn đang phát thì nút thành ⏸ (bấm để tạm dừng/tiếp tục). Song ngữ: mỗi khối có nút riêng, đọc đúng ngôn ngữ/giọng của khối, các đoạn sau cứ đọc theo khối đã chọn (`ttsItem(ci, i, side)`). Đoạn chưa dịch ở chế độ dịch: đọc bản gốc (có ghi chú), không tự dịch. Màn hình cảm ứng (`hover: none`): nút hiện mờ thường trực.
   - **Phím tắt** (không gõ trong ô nhập; không đè phím ngụy trang): Space phát/dừng, ←/→ lùi/tới 10 giây, Shift+←/→ đoạn trước/sau (khi trình phát đóng, ←/→ vẫn chuyển chương).
   - **Media Session API** (`navigator.mediaSession`): metadata (chương/tác giả/sách), play/pause/previous/next/seek*, vị trí trên cả chương → phím media của bàn phím/hệ điều hành hoạt động; WebView không hỗ trợ thì bỏ qua âm thầm. Khi đang ngụy trang, metadata chỉ gồm tiêu đề cửa sổ giả (không lộ tên sách).
   - **Mở trình phát** bắt đầu từ đoạn đang xem (`state.visiblePara`) khi chưa phát gì. Tốc độ chọn trong trình phát được nhớ (`localStorage` `bookup.rate`, mặc định lấy từ `tts_rate` của Cài đặt). Song ngữ có nhãn "EN:"/"VI:" (mã ngôn ngữ thật) trên từng ô chọn giọng.
   - **Chuyển màn hình:** rời trình đọc sang Thư viện/Cài đặt thì **phát tiếp**, thanh phát thu gọn (tên sách, chương·đoạn, phát/dừng, đóng); bấm vào tên để quay lại đúng sách. Chỉ nút đóng (hoặc mở một cuốn khác) mới dừng. Lý do: nhất quán với trình phát nhạc, và logic phát chỉ phụ thuộc `state.book` nên không cần thay đổi gì khác.
   - Hộp thoại "Xuất…" có mục **Sách nói (MP3)** (cùng luồng `exportAudiobookFor` với nút trong trình phát). Dịch cả sách chỉ cập nhật tại chỗ các đoạn vừa có bản dịch (`patchChapter` ở `reader.js`) nên không mất vùng bôi đen/vị trí cuộn.
   - **Ngụy trang:** lớp skin phủ kín nên thanh phát và nút tai nghe không hiện (có thêm chốt CSS `body:has(#skin-layer:not([hidden]))`); phím sếp vẫn tạm dừng như cũ.
4. **Xuất** (hộp thoại)
   - Chọn nội dung: Gốc / Bản dịch / Song ngữ; khi xuất bản dịch/song ngữ chọn thêm **bản dịch nào** (các ngôn ngữ đã dịch, kèm %). `lang` của EPUB/HTML ghi theo bản xuất (bản dịch → ngôn ngữ bản dịch; gốc/song ngữ → ngôn ngữ sách); mục lục "Mục lục" hoặc "Contents" theo ngôn ngữ đó. Nút "Xuất sách nói" ở trình phát dùng bản dịch đang xem.
   - Hai nhóm định dạng (Bản mềm / Ngụy trang) từ `export_formats`, kèm mô tả.
   - Xong: thông báo + nút "Mở thư mục" (`reveal_path`).
5. **Cài đặt**
   - Dịch: quy tắc ngôn ngữ đích mặc định ("Sách tiếng Việt dịch sang" mặc định English; "Sách ngôn ngữ khác dịch sang" mặc định Tiếng Việt); chọn Google / Gemini / Claude / OpenAI-compatible / Claude CLI / Antigravity CLI / Gemini CLI (nhóm "Dùng AI đã cài trên máy": trạng thái từng CLI, công tắc cho phép kèm giải thích, "Kiểm tra đăng nhập", "Dùng để dịch"; wizard bước Dịch nhắc nếu phát hiện CLI); trường key/model/base URL hiện theo lựa chọn; ô khóa chỉ hiện "Đã lưu ••••1234" + nút Thay / Xóa (không bao giờ có khóa đầy đủ); Gemini có link hướng dẫn lấy khóa miễn phí (Google AI Studio), ô model có gợi ý; cảnh báo khi kho mật khẩu không dùng được; nút "Thử dịch" (dịch câu mẫu).
   - Sách nói: engine VieNeu/Windows; khối trạng thái VieNeu + nút "Cài VieNeu" (log trực tiếp), chế độ managed/external, model Turbo/Nano, fp32/int8; giọng bản dịch/bản gốc, tốc độ nghe, "Nghe thử", "Thêm giọng của tôi" (nhân bản giọng). Xem `docs/TTS-VieNeu.md` §5.
   - OCR (`ui/js/ocrpanel.js`): chế độ (Tự chọn / Tesseract / ocrs / OCR hệ điều hành / Tắt) kèm giải thích ngắn; ba thẻ engine (Tesseract, "Nhận diện chữ cơ bản (ocrs)", OCR của Windows/macOS) có trạng thái và nút Tải/Gỡ; danh sách ngôn ngữ dạng ô tích, mỗi dòng có dung lượng và nút Tải/Gỡ; ô tích "Tự chọn ngôn ngữ theo sách"; mục "Nâng cao" (thu gọn) giữ đường dẫn Tesseract tùy chỉnh và ngôn ngữ OCR hệ điều hành. Thư viện: khi nhập sách scan thiếu gói, hộp thoại "Tải / Bỏ qua" rồi tự nhập lại.
   - Ghi chú bảo mật: khóa API nằm trong kho mật khẩu của hệ điều hành, không nằm trong `settings.json`.
   - Thành phần: manifest `components.json` chưa phát hành (404) → hiện trạng thái "Chưa có gói phát hành" thay vì lỗi đỏ; báo MỘT lần (không mỗi thành phần một toast).
   - Thông báo lỗi: toast ngắt dòng (`overflow-wrap`), tối đa 40% chiều cao màn hình, không xếp toast trùng; nội dung "nói tiếng người", chi tiết kỹ thuật ở nút "Sao chép chi tiết" (`splitError`/`toastError` trong `ui/js/util.js`).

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

- **Tương phản màn Đọc v2** (WCAG AA ≥ 4,5:1, đo bằng `node scripts/contrast.mjs --md`; script đọc token ở cả `ui/css/app.css` lẫn `ui/css/reader.css`, `--fail` thoát mã 1 nếu còn cặp thấp hơn). Token mới: `--hl-yellow/green/blue/pink` (nền tô sáng), `--hit` (chữ khớp khi tìm) và `--hit-cur` (kết quả đang chọn), định nghĩa ở cuối `reader.css`. Các cặp còn lại là màu cũ dùng ở chỗ mới (nhãn chương, chữ bản dịch/🔖 trên nền đọc, chữ trên ô tìm và thanh tiến độ):

| Cặp (chữ / nền) | Dùng ở | Sáng | Sepia | Tối |
|---|---|---|---|---|
| `read-ink / hl-yellow` | chữ / tô sáng vàng | 12.00 | 7.66 | 5.67 |
| `read-ink / hl-green` | chữ / tô sáng xanh lá | 10.97 | 7.03 | 6.55 |
| `read-ink / hl-blue` | chữ / tô sáng xanh dương | 10.39 | 6.71 | 6.92 |
| `read-ink / hl-pink` | chữ / tô sáng hồng | 9.87 | 6.46 | 7.53 |
| `ink / hl-*` | chữ trong danh sách ghi chú (bốn màu) | ≥ 9.87 | ≥ 6.46 | ≥ 6.01 |
| `read-ink / hit` | chữ khớp khi tìm (mark.hit) | 11.58 | 7.19 | 5.75 |
| `read-ink / hit-cur` | chữ khớp đang chọn (mark.hit.cur) | 8.62 | 5.03 | 5.33 |
| `ink2 / read-bg` | nhãn chương / nền đọc | 6.16 | 5.95 | 6.53 |
| `accent / read-bg` | chữ bản dịch, 🔖 / nền đọc | 5.69 | 6.03 | 7.43 |
| `ink2 / surface` | ô tìm, thanh tiến độ / nền thanh | 6.26 | 6.11 | 6.19 |
| `ink / accent-soft` | thẻ "cần ôn hôm nay", `.vw:hover` (sổ từ vựng) | 11.94 | 7.52 | 9.65 |

Sổ từ vựng (`ui/css/vocab.css`) không thêm token màu: gạch chân `.vw` dùng `--accent` trên nền đọc (đã có ở cặp `accent / read-bg`), chữ tô từ cần học dùng `ink / hl`, nhãn "Đến hạn" dùng `danger / surface`.

- Bố cục không vỡ ở cửa sổ 1024×700 trở lên.
- Font đọc: serif cho vùng đọc (Georgia/"Noto Serif"), sans cho UI (Segoe UI); hỗ trợ đủ dấu tiếng Việt.
- Không chặn UI khi chờ mạng: nút đang chạy hiện spinner, có thể hủy.

---

## 10. Xử lý lỗi

- Lõi dùng `anyhow::Result`, thông điệp tiếng Việt kèm cách khắc phục (vd thiếu Tesseract → nút Tải trong Cài đặt; Windows thiếu gói ngôn ngữ → đường dẫn Settings).
- Tầng Tauri chuyển lỗi thành `String` (`format!("{e:#}")` để giữ chuỗi context).
- Frontend hiện lỗi dạng toast + chi tiết mở rộng; không bao giờ nuốt lỗi im lặng.
- Dịch/xuất sách nói chạy dài: lỗi giữa chừng giữ lại phần đã xong, báo đang dừng ở đâu.

---

## 11. CLI (`bookup-cli`) — để test lõi

Dùng `clap` (derive). Thư viện mặc định giống app (`Library::default_root()`), cho phép `--library <dir>`.

```
bookup import <file|folder>                    # in BookMeta
bookup import-url <url> [--chain N | --toc | --from A --to B | --preview]   # Đọc từ link
bookup update-url <id> [--max N]               # lấy chương mới của sách web
bookup list
bookup show <id> [--chapter N]                 # in chương ra stdout
bookup translate <id> [--chapter N] [--provider google|claude|openai] [--to en|vi|...]   # mặc định: đích của sách
bookup export <id> --format <id> --mode original|translated|bilingual [--lang en|vi|...] -o <path>
bookup speak <id> --chapter N [--voice ...] [--mode ...] [--lang en|vi|...] -o out.mp3
bookup ocr-status
bookup formats
bookup vocab list | due                        # sổ từ vựng (JSON); <thư viện>/vocab.json
bookup vocab add <từ> [--sentence ...] [--meaning ...] [--lang en] [--lookup]   # --lookup mới gọi mạng
bookup vocab export --format csv|anki [-o file]
```

---

## 12. Kiểm thử

- **Unit test** (`cargo test -p bookup-core`): `text.rs` (ghép dòng, tách câu, tiêu đề, slug), `html.rs`, đường dẫn EPUB, parse JSON từ LLM, `resolve_content`, mỗi định dạng ngụy trang tạo ra file hợp lệ (xlsx mở lại được bằng zip, json parse được, csv đúng số cột).
- **Fixture** trong `crates/bookup-core/tests/fixtures/`: tạo bằng code trong test (EPUB/DOCX tối giản sinh bằng `zip`), không commit sách có bản quyền. PDF mẫu: sinh bằng `lopdf` hoặc dùng PDF public domain nhỏ (Project Gutenberg).
- **Test mạng / nặng** (Google, Claude, cài + chạy VieNeu thật) đánh dấu `#[ignore]`, chạy tay: `cargo test -- --ignored`. Tích hợp Rust ↔ sidecar chạy trong CI bằng `--fake` (xem `docs/TTS-VieNeu.md` §6).
- **Thủ công**: kịch bản trong §13 "Định nghĩa hoàn thành".

---

## 13. Chia việc và định nghĩa hoàn thành

Thứ tự: **S1 và S2 chạy song song** (khác thư mục, không đụng nhau) → **S3** sau khi S1 merge.

### S1 — Lõi + CLI (`crates/**`)
- Cài/kiểm tra toolchain; làm `bookup-core` biên dịch sạch (`cargo clippy` không warning nghiêm trọng).
- Viết `export/disguise.rs` theo §8.2; viết `bookup-cli` theo §11.
- Test theo §12; chạy thử thật: nhập một EPUB và một PDF public domain, dịch 1 chương bằng Google, tạo sách nói (đã chuyển sang VieNeu), xuất tất cả định dạng.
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
| Cài Python/`vieneu` hỏng, API `vieneu` đổi | Ghim phiên bản đã kiểm chứng; log cài đặt; chế độ external; dự phòng giọng Windows (rủi ro đầy đủ: `docs/TTS-VieNeu.md` §7) |
| `pdf-extract` panic / sai encoding | `catch_unwind`; trang thiếu chữ được OCR |
| PDF 2 cột, chú thích chân trang làm lộn đoạn | Chấp nhận ở v1; ghi nhận để cải thiện |
| Windows OCR thiếu gói ngôn ngữ nguồn | Thông báo rõ + khuyên dùng Tesseract |
| Sách rất lớn (> 5.000 trang) làm JSON nặng | `get_book` trả toàn bộ ở v1; nếu chậm, thêm `get_chapter` |
