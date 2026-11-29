# BookUp

Ứng dụng desktop (Windows) viết bằng Rust + Tauri 2 để **đọc, dịch và nghe sách**:

- Nhập PDF, EPUB, DOCX, TXT/MD, HTML, ảnh (một ảnh hoặc cả thư mục); trang scan được OCR.
- Đọc trong app (bản gốc, bản dịch hoặc song ngữ), nhớ vị trí đọc.
- Dịch sang tiếng Việt: Google (miễn phí, mặc định), Claude, hoặc API kiểu OpenAI (OpenAI, OpenRouter, Ollama, LM Studio).
- Sách nói: giọng neural Edge (online) hoặc giọng Windows (offline); xuất MP3/WAV theo chương.
- Xuất sách thường (TXT, MD, HTML, EPUB) và **file ngụy trang** (XLSX, CSV, mã nguồn Python/TS/Java/SQL, log, JSON, EML, biên bản họp).
- **Skin ngụy trang** (Excel, VS Code, …) và **phím sếp**: `` ` `` hoặc `F12` đổi nhanh sang giao diện "làm việc".

Thiết kế chi tiết: [`docs/DESIGN.md`](docs/DESIGN.md).

## Cấu trúc

| Thư mục | Nội dung |
|---------|----------|
| `crates/bookup-core` | Lõi: nhập, OCR, dịch, TTS, xuất, thư viện (không phụ thuộc giao diện) |
| `crates/bookup-cli` | CLI `bookup` để thử lõi không cần GUI |
| `src-tauri` | App Tauri 2 (`bookup-app`): command/event nối lõi với giao diện |
| `ui` | Giao diện HTML/CSS/JS thuần (không cần Node, không bundler) |

## Build và chạy

Yêu cầu: Windows 10/11 (có WebView2 — sẵn trong Windows 11 và hầu hết Windows 10), Rust stable (toolchain MSVC).

```powershell
cargo run -p bookup-app            # chạy bản debug
cargo build -p bookup-app --release  # bản release: target\release\bookup-app.exe
cargo test -p bookup-core          # test lõi
```

Không cần Tauri CLI hay Node. Frontend là thư mục `ui/` được nhúng thẳng vào file exe. Bản release tắt DevTools để `F12` dùng làm phím sếp.

Thư viện và cài đặt nằm ở `%APPDATA%\BookUp\` (`settings.json`, `books\<id>\...`). API key lưu dạng văn bản thường trong `settings.json`.

Xem UI bằng trình duyệt thường (dữ liệu giả, không cần Rust): mở `ui/index.html` qua một static server bất kỳ, ví dụ `python -m http.server -d ui`.

## OCR

- Mặc định `auto`: dùng **Tesseract** nếu tìm thấy, nếu không thì dùng **Windows OCR** có sẵn (cần gói ngôn ngữ OCR tương ứng, ví dụ `en-US`).
- Cài Tesseract (tùy chọn, chính xác hơn và hỗ trợ nhiều ngôn ngữ): cài bản Windows từ <https://github.com/UB-Mannheim/tesseract/wiki>, chọn thêm gói ngôn ngữ cần dùng. App tự tìm `tesseract.exe` trong PATH và `C:\Program Files\Tesseract-OCR`; nếu để chỗ khác, nhập đường dẫn ở **Cài đặt → OCR**. Mã ngôn ngữ ở ô "Tesseract langs", ví dụ `eng`, `eng+fra`, `vie`.

## Giới hạn hiện tại

- **Edge TTS đang bị 403** (Microsoft đổi cơ chế chống lạm dụng; chưa port). Khi đó app tự rơi về giọng Windows; để nghe tiếng Việt cần cài gói giọng `vi-VN` (Settings → Time & Language → Speech). Chọn giọng Windows theo **ngôn ngữ** của giọng đó (không phân biệt từng giọng cùng ngôn ngữ).
- Dịch bằng Claude / OpenAI-compatible chưa được thử với key thật.
- Chỉ Windows được hỗ trợ đầy đủ (OCR Windows, giọng Windows, `explorer`); nơi khác biên dịch được nhưng thiếu các tính năng đó.
- Chưa có installer (`bundle.active = false`); chạy trực tiếp file exe.
- PDF scan lớn OCR khá chậm; EPUB dựng từ ảnh scan có thể thành rất nhiều "chương" (mỗi trang một mục).

## Giấy phép

MIT.
