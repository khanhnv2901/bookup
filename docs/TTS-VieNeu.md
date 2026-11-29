# Thiết kế: Sách nói bằng VieNeu-TTS

Phiên bản 1.0 — 2026-11-29. **Thay thế Edge TTS** trong `DESIGN.md` §2 và §6.4 (Edge bị máy chủ chặn 403 từ khi Microsoft thêm token chống lạm dụng mới; dự án không lách cơ chế đó). Khi tích hợp xong, cập nhật `DESIGN.md` §2, §5.1, §6.4, §7.3, §9.2 trỏ về tài liệu này.

Nguồn: [github.com/pnnbao97/VieNeu-TTS](https://github.com/pnnbao97/VieNeu-TTS), [pypi.org/project/vieneu](https://pypi.org/project/vieneu/) (bản 3.8.5, 2026-11-19).

---

## 1. VieNeu-TTS là gì (những điểm ảnh hưởng thiết kế)

- Mô hình TTS tiếng Việt chạy **trên máy** (on-device), song ngữ Việt–Anh, có nhân bản giọng từ 3–8 giây audio mẫu.
- Gói Python `vieneu` (Python ≥ 3.10, ≤ 3.13), mã nguồn Apache-2.0. Cài tối giản **không cần PyTorch**: trên CPU chạy bằng ONNX Runtime. Không cần GPU.
- API Python:
  ```python
  from vieneu import Vieneu
  vieneu = Vieneu()                                  # mặc định v3 Turbo, 48 kHz
  vieneu = Vieneu(mode="v3nano")                     # nhẹ hơn, 24 kHz
  vieneu = Vieneu(backend="onnx", precision="int8")  # int8 cần CPU có VNNI, nếu không có thể ra tiếng rè
  voices = vieneu.list_preset_voices()               # [(label, voice_id), ...]
  audio = vieneu.infer("Xin chào", voice="Hải Đăng") # mảng float32
  for chunk in vieneu.infer_stream(text, voice=...): ...
  audio = vieneu.infer(text, ref_audio="mau.wav", denoise=True)   # nhân bản giọng
  vieneu.add_voice("Giọng của tôi", "mau.wav"); vieneu.save_voices()
  ```
- 25 giọng có sẵn cho v3 Turbo (Bắc / Nam / Trung), giọng mặc định "Hải Đăng".
- Tốc độ CPU (i5 thế hệ 12): Turbo fp32 RTF ~0,6 (10 giây audio mất ~6 giây), nạp mô hình ~19 giây; int8 RTF ~0,36; Nano RTF ~0,1–0,2, nạp ~3 giây, tải ~282 MB. **Nhanh hơn thời gian thực** nên phát liên tục được nếu tải trước.
- Repo có server tương thích OpenAI (`apps/openai_speech.py`, **không nằm trong gói pip**): `POST /v1/audio/speech`, `GET /v1/voices`, `GET /health`, mặc định cổng 8000.
- v4 là dịch vụ trả phí đóng (api.vieneu.io) — **không dùng**.

## 2. Kiến trúc tích hợp

Rust không chạy được mô hình này trực tiếp → dùng **tiến trình phụ Python (sidecar) nói HTTP trên localhost**, cùng giao thức với server chính thức để người dùng có thể trỏ sang server ngoài (máy có GPU, Docker).

```
BookUp (Rust/Tauri) ──HTTP 127.0.0.1:<port>──▶ sidecar Python (vieneu SDK, mô hình nạp sẵn trong RAM)
        │                                         ▲
        └── quản lý: cài đặt venv, khởi động, dừng ┘
```

Hai chế độ (cài đặt `vieneu_mode`):

| Chế độ | Mô tả |
|--------|-------|
| `managed` (mặc định) | BookUp tự cài môi trường Python, tự chạy sidecar `sidecar/vieneu_server.py` của dự án |
| `external` | Người dùng tự chạy server tương thích (server chính thức của VieNeu, Docker, máy khác). BookUp chỉ gọi `vieneu_url` (+ `vieneu_api_key` nếu có) |

### 2.1 Sidecar `sidecar/vieneu_server.py` (file mới trong repo)

- Python thuần, **chỉ dùng thư viện chuẩn** (`http.server` + `ThreadingHTTPServer`, `json`, `wave`) cộng `vieneu` và `numpy` (đi kèm vieneu) — không thêm FastAPI/uvicorn.
- Tham số dòng lệnh: `--host 127.0.0.1 --port <port> --mode v3turbo|v3nano --precision fp32|int8 --voices-dir <dir>`.
- Nạp mô hình **một lần** khi khởi động; trong lúc nạp `/health` trả `{"status":"loading"}`, nạp xong `{"status":"ok", "mode", "sample_rate"}`.
- Endpoint (tập con tương thích server chính thức):
  - `GET /health`
  - `GET /v1/voices` → `{"voices":[{"id": "...", "label": "...", "custom": false}]}` (preset + giọng người dùng đã thêm)
  - `POST /v1/audio/speech` JSON `{ "input": str, "voice": str?, "response_format": "pcm"|"wav", "sample_rate": 24000|48000? }` → `pcm`: s16le mono, header `X-Sample-Rate`; `wav`: WAV đầy đủ có độ dài đúng (không stream).
  - `POST /v1/voices` multipart `name`, `file` → `add_voice` + `save_voices` vào `--voices-dir` (nhân bản giọng).
- Chỉ nghe `127.0.0.1`. Xử lý tuần tự một yêu cầu tổng hợp tại một thời điểm (khóa), các yêu cầu khác chờ.
- Lỗi trả JSON kiểu OpenAI `{"error":{"message":...}}` với mã 400/500/503.
- Tự thoát khi tiến trình cha chết: nhận `--parent-pid`, luồng nền kiểm tra mỗi 2 giây.

### 2.2 Cài đặt môi trường (managed)

Thư mục: `%APPDATA%\BookUp\vieneu\` gồm `venv\`, `voices\`, `setup.log`.

Thứ tự tìm công cụ:
1. `uv` (trong PATH hoặc `%USERPROFILE%\.local\bin\uv.exe`) → `uv venv --python 3.12 <dir>\venv` rồi `uv pip install --python <venv> vieneu` (uv tự tải Python nếu máy chưa có).
2. Không có uv: `py -3.12` / `py -3.11` / `py -3.10` / `python` có phiên bản 3.10–3.13 → `python -m venv` rồi `pip install vieneu`.
3. Không có gì: báo lỗi kèm hướng dẫn cài uv (`winget install astral-sh.uv`) — **không tự cài phần mềm hệ thống** khi chưa được người dùng bấm.

- Chạy nền, stream từng dòng log ra event `vieneu-setup-progress { line, stage }`; xong emit `vieneu-setup-done { ok, error? }`.
- Lần tổng hợp đầu tiên, `vieneu` tự tải trọng số từ Hugging Face (`pnnbao-ump/VieNeu-TTS-v3-Turbo`) — báo trước cho người dùng là sẽ tải vài trăm MB.
- Mọi lệnh con chạy với `CREATE_NO_WINDOW`.

### 2.3 Quản lý vòng đời sidecar (Rust, `bookup-core::tts::vieneu`)

- Chọn cổng trống (bind `127.0.0.1:0` để lấy cổng rồi đóng) khi khởi động.
- Khởi động **lười**: lần đầu cần TTS (hoặc khi mở trình phát) thì spawn sidecar, poll `/health` mỗi 500 ms tới `ok` (timeout 180 giây — lần đầu có tải mô hình); UI hiện "Đang khởi động giọng đọc…".
- Giữ sidecar chạy suốt phiên app; dừng (kill) khi app thoát. Nếu sidecar chết giữa chừng → tự khởi động lại một lần rồi mới báo lỗi.
- Cài đặt đổi `mode`/`precision` → khởi động lại sidecar.

## 3. Thay đổi trong lõi (`bookup-core`)

### 3.1 Settings (`settings.rs`)

Bỏ các trường Edge, thêm:

```rust
tts_engine: String,          // "vieneu" (mặc định) | "windows"
vieneu_mode: String,         // "managed" | "external"
vieneu_model: String,        // "v3turbo" (mặc định) | "v3nano"
vieneu_precision: String,    // "fp32" (mặc định) | "int8"
vieneu_url: String,          // chỉ dùng khi external, vd "http://127.0.0.1:8000"
vieneu_api_key: String,      // external, tùy chọn
tts_voice: String,           // giọng đọc bản dịch, mặc định "Hải Đăng"
tts_voice_original: String,  // giọng đọc bản gốc; VieNeu song ngữ nên mặc định cũng là một giọng VieNeu
tts_rate: i32,               // VieNeu bỏ qua `speed` → tốc độ áp dụng phía UI bằng playbackRate
```

Settings cũ có `tts_engine = "edge"` → đọc vào thành `"vieneu"`.

### 3.2 `tts.rs`

- Xóa module `edge` và `edge_voices()`; bỏ dependency `tokio-tungstenite`, `sha2`, `hex` nếu không còn ai dùng.
- Thêm module `tts::vieneu`:
  ```rust
  pub struct VieneuService { /* tiến trình con, url, http client */ }
  impl VieneuService {
      pub fn new(root: &Path, settings: &Settings) -> Self;
      pub async fn ensure_running(&self) -> Result<String /*base url*/>;
      pub async fn status(&self) -> VieneuStatus;   // { installed, running, loading, url, mode, error }
      pub async fn voices(&self) -> Result<Vec<VoiceInfo>>;
      pub async fn synthesize(&self, text: &str, voice: &str) -> Result<Audio>;  // gửi pcm 24 kHz, Rust tự bọc header WAV
      pub async fn add_voice(&self, name: &str, wav_path: &Path) -> Result<()>;
      pub fn shutdown(&self);
  }
  pub fn setup(root: &Path, on_line: impl Fn(&str)) -> Result<()>;  // blocking, §2.2
  ```
  `VieneuService` dùng `Arc` + `Mutex` bên trong để chia sẻ giữa các command Tauri.
- `tts::synthesize(&Settings, text, voice)` nhận thêm `&VieneuService`; VieNeu lỗi → rơi về giọng Windows (nếu có) và báo cả hai lý do.
- Văn bản dài: cắt bằng `text::chunk_text(_, 400)` trước khi gửi (server chính thức cắt ở 256 ký tự; câu ngắn cho chất lượng ổn định hơn), nối PCM rồi bọc WAV một lần.
- `synthesize_long` (xuất sách nói): một file **WAV 24 kHz mono** cho mỗi chương; nếu crate `mp3lame-encoder` biên dịch được với MSVC thì mã hóa MP3 128 kbps (file nhỏ hơn ~10 lần) — nếu không, giữ WAV và ghi vào tài liệu.

## 4. Thay đổi ở Tauri (`src-tauri`)

- `AppState` thêm `vieneu: VieneuService`; `RunEvent::Exit` gọi `shutdown()`.
- Command mới / đổi:

| Command | Tham số | Trả về |
|---------|---------|--------|
| `vieneu_status` | – | `VieneuStatus` |
| `vieneu_setup` | – | `()` chạy nền; event `vieneu-setup-progress`, `vieneu-setup-done` |
| `vieneu_start` | – | `VieneuStatus` (chờ tới khi sẵn sàng) |
| `vieneu_add_voice` | `name`, `path?` (null → mở hộp thoại chọn file audio) | `VoiceInfo[]` |
| `tts_voices` | – | `{ vieneu: VoiceInfo[], system: SystemVoice[] }` (bỏ `edge`) |
| `tts_speak` | `text`, `voice?` | `{ mime: "audio/wav", base64 }` |

## 5. Thay đổi ở giao diện (`ui`)

- **Cài đặt › Sách nói**: engine VieNeu / Windows; khối trạng thái VieNeu (Chưa cài / Đang cài / Đang khởi động / Sẵn sàng / Lỗi) với nút **"Cài VieNeu"** (hiện log cài đặt trực tiếp, báo trước dung lượng tải), chọn model Turbo (chất lượng) / Nano (nhanh, nhẹ), int8 (kèm cảnh báo cần CPU mới), chế độ external + URL + key, danh sách giọng (nhóm Bắc/Nam/Trung nếu label có), nút "Nghe thử", nút **"Thêm giọng của tôi"** (chọn file WAV 3–8 giây để nhân bản giọng).
- **Trình phát**: tốc độ dùng `audio.playbackRate` (0.75×–2×, giữ cao độ bằng `preservesPitch`). Tải trước 2 đoạn như cũ; lần đầu hiện "Đang khởi động giọng đọc…" thay vì báo lỗi.
- `mock.js`: giả lập trạng thái VieNeu và các command mới.

## 6. Kiểm thử

- Unit: bọc header WAV từ PCM; chia đoạn; parse `/v1/voices`; đọc settings cũ có `"edge"`.
- Sidecar có chế độ `--fake` (sinh sóng sin, không cần `vieneu`) để test tích hợp Rust ↔ HTTP trong CI/máy không có mô hình.
- Test thật (`#[ignore]`): cài venv, khởi động, tổng hợp một câu tiếng Việt và một câu tiếng Anh, kiểm tra WAV hợp lệ và dài > 0,5 giây.
- Đầu-cuối trong app: Cài VieNeu → nghe một chương bản tiếng Việt với giọng "Hải Đăng" → đổi giọng → xuất sách nói một chương.

## 7. Rủi ro

| Rủi ro | Giảm thiểu |
|--------|-----------|
| Cài Python/vieneu thất bại trên máy người dùng | Log chi tiết, hướng dẫn uv; chế độ external |
| Nạp mô hình chậm (~19 giây) | Khởi động lười + giữ ấm suốt phiên; gợi ý Nano |
| int8 ra tiếng rè trên CPU cũ | Mặc định fp32; cảnh báo ở UI |
| API SDK đổi giữa các bản | Ghim phiên bản `vieneu` đã kiểm chứng khi cài (`vieneu==<bản đã test>`) |
| Giấy phép mô hình chưa rõ (README không ghi theo từng mô hình) | Kiểm tra model card trên Hugging Face trước khi phát hành, ghi vào README |
