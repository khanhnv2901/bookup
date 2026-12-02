# BookUp

Ứng dụng desktop (Windows) viết bằng Rust + Tauri 2 để **đọc, dịch và nghe sách**:

- Nhập PDF, EPUB, Kindle MOBI/AZW/AZW3 (không DRM), DOCX, TXT/MD, HTML, ảnh (một ảnh hoặc cả thư mục); trang scan được OCR.
- Đọc trong app (bản gốc, bản dịch hoặc song ngữ), nhớ vị trí đọc.
- Dịch **hai chiều**: ngoại ngữ → tiếng Việt và tiếng Việt → tiếng Anh (để đọc/nghe song ngữ Việt–Anh và học tiếng Anh); ngôn ngữ đích đặt riêng cho từng cuốn, giữ nhiều bản dịch cùng lúc. Dịch vụ: Google (miễn phí, mặc định), Gemini (khóa miễn phí từ Google AI Studio), Claude, API kiểu OpenAI, hoặc AI dòng lệnh đã cài và đăng nhập sẵn trên máy (Claude CLI, Antigravity CLI `agy`, Gemini CLI; mặc định tắt, phải bật cho phép trong Cài đặt) (OpenAI, OpenRouter, Ollama, LM Studio).
- Sách nói chạy offline trên máy, **chọn giọng theo ngôn ngữ**: tiếng Việt bằng **VieNeu-TTS** (nhân bản được giọng), tiếng Anh bằng **Kokoro** (54 giọng, nhóm Mỹ/Anh); sách song ngữ đổi giọng theo đoạn. Giọng hệ thống làm dự phòng; xuất MP3 theo chương.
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
| `sidecar` | `voice_server.py`: server HTTP nhỏ bọc hai engine giọng đọc (`vieneu` tiếng Việt, `kokoro-onnx` tiếng Anh), nạp lười từng engine (được nhúng vào app và ghi ra khi cài); `vieneu_server.py` là alias tên cũ |

## Cài đặt (người dùng)

Vào trang tải <https://khanhnv2901.github.io/bookup-release/>, bấm nút tải đúng hệ điều hành rồi chạy file vừa tải:

| Hệ điều hành | File | Cài |
|---|---|---|
| Windows 10/11 | `BookUp_<ver>_x64-setup.exe` (hoặc `.msi`) | Bấm đúp → Tiếp → Cài. Cài cho người dùng hiện tại, không cần quyền quản trị |
| macOS 12+ | `BookUp_<ver>_universal.dmg` | Kéo vào Applications |
| Linux x86-64 | `.AppImage`, `.deb`, `.rpm` | AppImage: cho phép chạy rồi bấm đúp; deb/rpm: mở bằng trình cài phần mềm |

Bản hiện tại **chưa ký số** nên lần mở đầu Windows SmartScreen ("More info → Run anyway") và macOS Gatekeeper (chuột phải → Open) sẽ cảnh báo; hướng dẫn có hình ở trang tải. App tự kiểm tra bản mới (tối đa mỗi ngày một lần) và tự cập nhật.

## Phát hành (người bảo trì)

Mã nguồn ở repo riêng `bookup`; mọi thứ người dùng tải về nằm ở repo công khai [`khanhnv2901/bookup-release`](https://github.com/khanhnv2901/bookup-release), nơi các workflow build/phát hành chạy (Actions miễn phí, người dùng tải không cần đăng nhập). Chi tiết: [`docs/DISTRIBUTION.md`](docs/DISTRIBUTION.md) §8.

1. Sửa `[workspace.package] version` trong `Cargo.toml`, chạy `node scripts/sync-version.mjs` (đồng bộ sang `src-tauri/tauri.conf.json`) và thêm mục `## [x.y.z]` vào `CHANGELOG.md`.
2. Commit, `git tag vx.y.z`, push nhánh và tag lên repo `bookup`.
3. Chạy workflow `release` của repo công khai: `gh workflow run release.yml -R khanhnv2901/bookup-release -f source_ref=vx.y.z`. Nó build Windows, macOS (universal), Linux và tạo **Release nháp** kèm `latest.json`.
4. Kiểm tra Release nháp rồi bấm **Publish**. Trang tải và updater lấy bản "latest" đã publish. Cập nhật trang tải: workflow `pages`; gói thành phần: workflow `components`.

Secret (đặt ở repo công khai), cấu hình và lệnh chạy: [`docs/RELEASING.md`](docs/RELEASING.md).

Build trình cài ở máy dev (cần Node): `npx @tauri-apps/cli@2 build --bundles nsis` (đặt `TAURI_SIGNING_PRIVATE_KEY` trỏ tới file khóa riêng nếu `createUpdaterArtifacts` bật).

## Build và chạy

Yêu cầu: Windows 10/11 (có WebView2 — sẵn trong Windows 11 và hầu hết Windows 10), Rust stable (toolchain MSVC).

```powershell
cargo run -p bookup-app            # chạy bản debug
cargo build -p bookup-app --release  # bản release: target\release\bookup-app.exe
cargo test -p bookup-core          # test lõi
```

Không cần Tauri CLI hay Node. Frontend là thư mục `ui/` được nhúng thẳng vào file exe. Bản release tắt DevTools để `F12` dùng làm phím sếp.

Thư viện và cài đặt mặc định nằm ở `%APPDATA%\BookUp\` (`settings.json`, `books\<id>\...`); đổi sang ổ khác ở **Cài đặt → Thư viện** (hoặc bước "Thư viện" của wizard): BookUp chép, kiểm tra rồi mới xóa bản cũ và ghi vị trí mới vào `location.json` trong thư mục mặc định. Biến `BOOKUP_DEFAULT_ROOT` đổi thư mục mặc định (chạy thử cô lập). API key lưu trong kho mật khẩu của hệ điều hành (Windows Credential Manager / macOS Keychain / Secret Service), không nằm trong `settings.json`; settings cũ có key được tự chuyển vào kho khi mở app. Biến môi trường `BOOKUP_CLAUDE_API_KEY` / `BOOKUP_GEMINI_API_KEY` / `BOOKUP_OPENAI_API_KEY` được ưu tiên; CLI: `bookup key status|set <tên>|clear <tên>`. Nếu kho không khả dụng (vd Linux không có Secret Service), key rơi về file kèm cảnh báo trong Cài đặt.

Xem UI bằng trình duyệt thường (dữ liệu giả, không cần Rust): mở `ui/index.html` qua một static server bất kỳ, ví dụ `python -m http.server -d ui`.

## Giọng đọc (sách nói)

Tiếng Việt đọc bằng **VieNeu-TTS**, tiếng Anh đọc bằng **Kokoro-82M** (ONNX, mô hình ~190 MB, giấy phép Apache-2.0); cả hai chạy trên CPU, không cần mạng sau khi cài. Cài một lần trong app:

1. **Một nút bấm, không gõ lệnh:** trong wizard lần đầu, hoặc khi bấm 🎧 lần đầu, hoặc **Cài đặt → Thành phần → Giọng đọc tiếng Việt VieNeu → Tải**. App tải gói dựng sẵn (Python + `vieneu`, đã kiểm thử trên CI) cho Windows/macOS/Linux, rồi tải mô hình, có thanh tiến độ và tiếp tục được khi mất mạng. Gói và mô hình nằm trong thư mục dữ liệu của BookUp, gỡ được ở cùng màn hình. (Cách nâng cao: **Cài đặt → Sách nói → Cài VieNeu (nâng cao)** tạo môi trường Python riêng, tự tải `uv`.)
2. Mô hình được tải từ Hugging Face ngay sau khi cài gói (vài trăm MB) và nạp vào RAM (vài chục giây); sau đó giữ sẵn suốt phiên và tự tắt khi thoát app. Mở trình phát 🎧 sẽ khởi động sẵn.
3. Chọn giọng (gom theo Bắc/Nam/Trung; mặc định "Hải Đăng") và model: **Turbo** (chất lượng, 48 kHz) hoặc **Nano** (nhẹ, nhanh, hợp máy yếu). `int8` nhanh hơn nhưng cần CPU có VNNI, CPU cũ có thể ra tiếng rè.
4. **Thêm giọng của tôi**: chọn một file WAV/MP3 3–8 giây, một người nói, ít tạp âm, để nhân bản giọng.
5. **Giọng tiếng Anh (Kokoro):** thành phần riêng `voice-en-kokoro` (~190 MB), có ô chọn trong wizard; nếu bỏ qua, bấm 🎧 ở sách tiếng Anh sẽ hiện gợi ý "Tải giọng tiếng Anh (190 MB)". Chọn giọng ở **Cài đặt → Sách nói** (nhóm Mỹ/Anh, Nữ/Nam, kèm điểm chất lượng A/B/C; mặc định `af_heart`).
6. **Theo ngôn ngữ:** BookUp nhận diện ngôn ngữ của sách (và từng đoạn ở chế độ song ngữ) để chọn giọng; khi xuất sách nói song ngữ, đoạn tiếng Anh đọc bằng Kokoro, đoạn tiếng Việt bằng VieNeu. Thiết kế và số đo: [`docs/TTS-Kokoro.md`](docs/TTS-Kokoro.md). Giấy phép các thành phần đi kèm (gồm espeak-ng GPL-3.0 dùng để phát âm tiếng Anh) xem ở **Cài đặt → Giới thiệu → Giấy phép bên thứ ba**.

Chế độ **Server ngoài** trỏ tới một server tương thích (`POST /v1/audio/speech`, `GET /v1/voices`), ví dụ server của VieNeu trên máy có GPU hoặc Docker. Thiết kế và số đo: [`docs/TTS-VieNeu.md`](docs/TTS-VieNeu.md).

**Giấy phép mô hình.** Các model card trên Hugging Face ([VieNeu-TTS-v3-Turbo](https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Turbo), [v3-Nano](https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Nano)) ghi **Apache-2.0** cho toàn bộ mô hình và các giọng có sẵn, kể cả dùng thương mại (người đọc mẫu đã đồng ý cho dùng giọng để huấn luyện và tổng hợp). Bộ mã hóa âm thanh MOSS-Audio-Tokenizer-Nano cũng Apache-2.0. Riêng **nhân bản giọng là trách nhiệm của bạn**: chỉ nhân bản giọng của chính bạn hoặc giọng bạn được phép dùng, không dùng để mạo danh hay lừa đảo. Nano hiện được model card ghi là bản xem trước. Kiểm tra lại model card trước khi phát hành lại.

Dự phòng: **giọng hệ thống** (chọn "Giọng hệ thống" ở Cài đặt, hoặc tự dùng khi VieNeu/Kokoro lỗi — theo đúng ngôn ngữ của đoạn); để nghe tiếng Việt cần gói giọng `vi-VN` (Settings → Time & Language → Speech). Giọng Windows được chọn theo **ngôn ngữ** của giọng đó (các giọng cùng ngôn ngữ nghe giống nhau).

## OCR

- Mặc định `auto`: thử **Tesseract** (bản tải trong app hoặc bản bạn tự cài) → nhận diện chữ cơ bản `ocrs` → OCR có sẵn của hệ điều hành (Windows OCR / macOS Vision).
- **Không cần gõ lệnh.** Vào **Cài đặt → Nhận diện chữ (OCR)**, bấm *Tải Tesseract + tiếng Anh* (Windows ~44 MB, Linux tương tự; macOS dùng Vision có sẵn) rồi bấm *Tải* ở từng ngôn ngữ cần đọc (Việt, Trung, Nhật, Hàn, Nga… mỗi gói 0,4–2,5 MB). Ở chế độ *Tự chọn*, BookUp đoán ngôn ngữ từ tên file và trang đầu; nếu sách cần gói chưa có, nó hỏi bạn có muốn tải không rồi nhập tiếp.
- Đã có Tesseract ở nơi khác? Nhập đường dẫn ở mục **Nâng cao** (thu gọn) của cùng màn hình.

## Giới hạn hiện tại

- Sách nói VieNeu: lần đầu cần cài (vài phút) và tải mô hình; tốc độ tổng hợp phụ thuộc CPU (xem số đo ở `docs/TTS-VieNeu.md`). Giọng Windows chọn đúng theo tên (David/Zira/Mark...). Edge TTS đã bỏ vì máy chủ trả 403.
- Dịch bằng Claude / Gemini / OpenAI-compatible chưa được thử với key thật (Gemini mới chỉ test với server HTTP giả).
- Chỉ Windows được hỗ trợ đầy đủ (OCR Windows, giọng Windows, `explorer`); nơi khác biên dịch được nhưng thiếu các tính năng đó.
- Trình cài đặt chưa ký số (xem "Cài đặt"): Windows/macOS cảnh báo ở lần mở đầu.
- PDF scan lớn OCR khá chậm; EPUB dựng từ ảnh scan có thể thành rất nhiều "chương" (mỗi trang một mục).

## Giấy phép

MIT (xem `LICENSE`). Xuất sách nói ra MP3 dùng LAME (LGPL-2.0-or-later), liên kết tĩnh; thông báo và toàn văn giấy phép ở `licenses/` và trong app (Cài đặt › Giấy phép bên thứ ba).

## Thành phần tải thêm và gói dựng sẵn

Giọng đọc VieNeu và gói nhận diện chữ `ocr-latin` là *thành phần tải thêm* (`crates/bookup-core/src/components.rs`): manifest `components.json` có chữ ký minisign (khóa updater), tải có tiếp tục (Range, `.part`), kiểm sha256, giải nén `tar.zst` atomic vào `<dữ liệu>/components/<id>/`. Thiết kế: [`docs/DISTRIBUTION.md`](docs/DISTRIBUTION.md) §4. Workflow `components.yml` (ở repo công khai `bookup-release`, dùng `.github/scripts/build_pack.py` của repo này) dựng 4 gói giọng (Windows x64, macOS Apple Silicon/Intel, Linux x64) và gói OCR rồi đẩy lên Release `components` của `bookup-release`; ký manifest cần secret `TAURI_SIGNING_PRIVATE_KEY` (và `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Test cục bộ không cần GitHub: `BOOKUP_COMPONENTS_DIR=<thư mục có components.json và gói>`.
