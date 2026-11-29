# BookUp

Ứng dụng desktop (Windows) viết bằng Rust + Tauri 2 để **đọc, dịch và nghe sách**:

- Nhập PDF, EPUB, DOCX, TXT/MD, HTML, ảnh (một ảnh hoặc cả thư mục); trang scan được OCR.
- Đọc trong app (bản gốc, bản dịch hoặc song ngữ), nhớ vị trí đọc.
- Dịch sang tiếng Việt: Google (miễn phí, mặc định), Claude, hoặc API kiểu OpenAI (OpenAI, OpenRouter, Ollama, LM Studio).
- Sách nói: **VieNeu-TTS** (giọng tiếng Việt tự nhiên, chạy offline trên máy, đọc được cả tiếng Anh, nhân bản được giọng) hoặc giọng Windows; xuất MP3/WAV theo chương.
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
| `sidecar` | `vieneu_server.py`: server HTTP nhỏ bọc gói Python `vieneu` (được nhúng vào app và ghi ra khi cài) |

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

## Giọng đọc (sách nói)

Mặc định dùng **VieNeu-TTS**, mô hình đọc tiếng Việt (và Anh) chạy trên CPU, không cần mạng sau khi cài. Cài một lần trong app:

1. **Một nút bấm, không gõ lệnh:** trong wizard lần đầu, hoặc khi bấm 🎧 lần đầu, hoặc **Cài đặt → Thành phần → Giọng đọc tiếng Việt VieNeu → Tải**. App tải gói dựng sẵn (Python + `vieneu`, đã kiểm thử trên CI) cho Windows/macOS/Linux, rồi tải mô hình, có thanh tiến độ và tiếp tục được khi mất mạng. Gói và mô hình nằm trong thư mục dữ liệu của BookUp, gỡ được ở cùng màn hình. (Cách nâng cao: **Cài đặt → Sách nói → Cài VieNeu (nâng cao)** tạo môi trường Python riêng, tự tải `uv`.)
2. Mô hình được tải từ Hugging Face ngay sau khi cài gói (vài trăm MB) và nạp vào RAM (vài chục giây); sau đó giữ sẵn suốt phiên và tự tắt khi thoát app. Mở trình phát 🎧 sẽ khởi động sẵn.
3. Chọn giọng (gom theo Bắc/Nam/Trung; mặc định "Hải Đăng") và model: **Turbo** (chất lượng, 48 kHz) hoặc **Nano** (nhẹ, nhanh, hợp máy yếu). `int8` nhanh hơn nhưng cần CPU có VNNI, CPU cũ có thể ra tiếng rè.
4. **Thêm giọng của tôi**: chọn một file WAV/MP3 3–8 giây, một người nói, ít tạp âm, để nhân bản giọng.

Chế độ **Server ngoài** trỏ tới một server tương thích (`POST /v1/audio/speech`, `GET /v1/voices`), ví dụ server của VieNeu trên máy có GPU hoặc Docker. Thiết kế và số đo: [`docs/TTS-VieNeu.md`](docs/TTS-VieNeu.md).

**Giấy phép mô hình.** Các model card trên Hugging Face ([VieNeu-TTS-v3-Turbo](https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Turbo), [v3-Nano](https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Nano)) ghi **Apache-2.0** cho toàn bộ mô hình và các giọng có sẵn, kể cả dùng thương mại (người đọc mẫu đã đồng ý cho dùng giọng để huấn luyện và tổng hợp). Bộ mã hóa âm thanh MOSS-Audio-Tokenizer-Nano cũng Apache-2.0. Riêng **nhân bản giọng là trách nhiệm của bạn**: chỉ nhân bản giọng của chính bạn hoặc giọng bạn được phép dùng, không dùng để mạo danh hay lừa đảo. Nano hiện được model card ghi là bản xem trước. Kiểm tra lại model card trước khi phát hành lại.

Dự phòng: **giọng Windows** (chọn "Giọng Windows" ở Cài đặt, hoặc tự dùng khi VieNeu lỗi); để nghe tiếng Việt cần gói giọng `vi-VN` (Settings → Time & Language → Speech). Giọng Windows được chọn theo **ngôn ngữ** của giọng đó (các giọng cùng ngôn ngữ nghe giống nhau).

## OCR

- Mặc định `auto`: dùng **Tesseract** nếu tìm thấy, nếu không thì dùng **Windows OCR** có sẵn (cần gói ngôn ngữ OCR tương ứng, ví dụ `en-US`).
- Cài Tesseract (tùy chọn, chính xác hơn và hỗ trợ nhiều ngôn ngữ): cài bản Windows từ <https://github.com/UB-Mannheim/tesseract/wiki>, chọn thêm gói ngôn ngữ cần dùng. App tự tìm `tesseract.exe` trong PATH và `C:\Program Files\Tesseract-OCR`; nếu để chỗ khác, nhập đường dẫn ở **Cài đặt → OCR**. Mã ngôn ngữ ở ô "Tesseract langs", ví dụ `eng`, `eng+fra`, `vie`.

## Giới hạn hiện tại

- Sách nói VieNeu: lần đầu cần cài (vài phút) và tải mô hình; tốc độ tổng hợp phụ thuộc CPU (xem số đo ở `docs/TTS-VieNeu.md`). Giọng Windows chọn theo ngôn ngữ, không phân biệt từng giọng cùng ngôn ngữ. Edge TTS đã bỏ vì máy chủ trả 403.
- Dịch bằng Claude / OpenAI-compatible chưa được thử với key thật.
- Chỉ Windows được hỗ trợ đầy đủ (OCR Windows, giọng Windows, `explorer`); nơi khác biên dịch được nhưng thiếu các tính năng đó.
- Chưa có installer (`bundle.active = false`); chạy trực tiếp file exe.
- PDF scan lớn OCR khá chậm; EPUB dựng từ ảnh scan có thể thành rất nhiều "chương" (mỗi trang một mục).

## Giấy phép

MIT.

## Thành phần tải thêm và gói dựng sẵn

Giọng đọc VieNeu và gói nhận diện chữ `ocr-latin` là *thành phần tải thêm* (`crates/bookup-core/src/components.rs`): manifest `components.json` có chữ ký minisign (khóa updater), tải có tiếp tục (Range, `.part`), kiểm sha256, giải nén `tar.zst` atomic vào `<dữ liệu>/components/<id>/`. Thiết kế: [`docs/DISTRIBUTION.md`](docs/DISTRIBUTION.md) §4. Workflow [`voice-pack.yml`](.github/workflows/voice-pack.yml) dựng 4 gói giọng (Windows x64, macOS Apple Silicon/Intel, Linux x64) và gói OCR rồi đẩy lên Release; ký manifest cần secret `TAURI_SIGNING_PRIVATE_KEY` (và `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Test cục bộ không cần GitHub: `BOOKUP_COMPONENTS_DIR=<thư mục có components.json và gói>`.
