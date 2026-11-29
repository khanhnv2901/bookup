# Thiết kế: Giọng đọc tiếng Anh bằng Kokoro

Phiên bản 1.0 — 2026-11-29. Bổ sung cho `TTS-VieNeu.md` và `DISTRIBUTION.md`.

**Quyết định của người dùng:** đọc tiếng Anh bằng **Kokoro**; tiếng Việt vẫn là **VieNeu**. Giọng hệ thống chỉ còn là dự phòng.

Nguồn: [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx) (PyPI `kokoro-onnx` 0.6.1, 2026-08-19), [hexgrad/Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M).

---

## 1. Kokoro — điểm ảnh hưởng thiết kế

- Mô hình TTS 82M tham số, chạy ONNX trên CPU. Gói `kokoro-onnx` (Python 3.10–3.13, MIT), phụ thuộc `onnxruntime`, `phonemizer`, `espeakng-loader` (espeak-ng đi kèm qua pip — **phải kiểm chứng** không cần cài hệ thống), `numpy`.
- API:
  ```python
  from kokoro_onnx import Kokoro
  kokoro = Kokoro("kokoro-v1.0.fp16.onnx", "voices-v1.0.bin")
  samples, sample_rate = kokoro.create(text, voice="af_heart", speed=1.0, lang="en-us")  # float32, 24 kHz
  kokoro.get_voices()
  ```
  `speed` 0,5–2,0 (ngoài khoảng → `ValueError`); tự chia câu dài; chất lượng tốt nhất với đoạn 100–200 token.
- File mô hình (release `model-files-v1.1` của kokoro-onnx):

  | File | Kích thước | Ghi chú |
  |---|---|---|
  | `kokoro-v1.0.onnx` | 326 MB | fp32 |
  | `kokoro-v1.0.fp16.onnx` | 164 MB | **mặc định** — tương quan phổ 0,999 so với fp32 |
  | `kokoro-v1.0.int8.onnx` | 114 MB | 0,916 — chỉ dùng khi máy rất yếu |
  | `voices-v1.0.bin` | 28 MB | 54 giọng |

- Giọng tiếng Anh (điểm chất lượng theo VOICES.md): Mỹ — `af_heart` (A), `af_bella` (A-), `af_nicole` (B-), `am_fenrir`/`am_michael`/`am_puck` (C+)…; Anh — `bf_emma` (B-), `bm_fable`/`bm_george` (C)…
- Giấy phép: mã MIT, trọng số Apache-2.0. **espeak-ng là GPL-3.0** (cần xác nhận) → xem §7.

## 2. Kiến trúc

**Một sidecar, hai engine.** `sidecar/vieneu_server.py` đổi tên thành `sidecar/voice_server.py` (giữ tên cũ làm alias nếu S7 đã dùng ở gói), nạp **lười từng engine**: VieNeu chỉ nạp khi cần giọng Việt, Kokoro chỉ nạp khi cần giọng Anh. Chung một tiến trình Python, một cổng, một `onnxruntime`.

- Id giọng có tiền tố engine: `vieneu:Hải Đăng`, `kokoro:af_heart`. Id không có tiền tố được hiểu là VieNeu (tương thích settings cũ).
- `GET /v1/voices` trả cả hai engine: `{"id","label","engine","lang","gender","grade","custom"}`.
- `POST /v1/audio/speech`: định tuyến theo tiền tố; `speed` **được Kokoro dùng** (VieNeu bỏ qua).
- `GET /health`: trạng thái từng engine `{"engines":{"vieneu":{"status":"ok|loading|not_installed"},"kokoro":{...}}}`.
- Cả hai trả **PCM 24 kHz mono** để nối được khi xuất sách nói song ngữ.
- `--fake` sinh sóng sin cho cả hai engine (tần số khác nhau để test phân biệt được).

## 3. Chọn giọng theo ngôn ngữ

Thay cặp `tts_voice` / `tts_voice_original` bằng bản đồ theo ngôn ngữ:

```rust
tts_voices: BTreeMap<String /*lang*/, String /*voice id*/>,
// mặc định: {"vi": "vieneu:Hải Đăng", "en": "kokoro:af_heart"}
tts_rate: i32,
```

Di trú: `tts_voice` cũ → `tts_voices["vi"]`; `tts_voice_original` cũ → `tts_voices["en"]` nếu là giọng tiếng Anh, không thì bỏ.

**Nhận diện ngôn ngữ** (crate `whatlang`, thuần Rust):
- Lúc nhập sách: đoán `Book.language` từ mẫu văn bản (trường mới, `Option<String>`, mã ISO 639-1); sách cũ tính lại khi mở.
- Lúc đọc: chế độ Gốc → ngôn ngữ sách; Tiếng Việt → `vi`; **Song ngữ → nhận diện từng đoạn** (đoạn gốc đọc giọng Anh, đoạn dịch đọc giọng Việt).
- Ngôn ngữ chưa có giọng neural (vd sách tiếng Trung) → giọng hệ thống của ngôn ngữ đó; không có thì báo "Chưa có giọng đọc cho <ngôn ngữ>".

## 4. Thành phần tải thêm

Khớp với `DISTRIBUTION.md` §4:

- **Gói runtime giọng đọc** (S7 đang dựng, id `voice-vieneu`): thêm `pip install kokoro-onnx==0.6.1` vào cùng Python → không tăng thêm runtime riêng (~vài MB + espeak-ng).
- **Thành phần mới `voice-en-kokoro`**: `kokoro-v1.0.fp16.onnx` + `voices-v1.0.bin` (~192 MB), CI tải từ release kokoro-onnx, kiểm sha256, **mirror** lên release của BookUp, ghi vào `components.json`. Cài vào `components/voice-en-kokoro/`; sidecar nhận đường dẫn qua `--kokoro-dir`.
- Tùy chọn chất lượng trong Cài đặt: Chuẩn (fp16, mặc định) / Nhẹ (int8, 114 MB) / Cao nhất (fp32, 326 MB) — mỗi lựa chọn là một biến thể tải riêng.
- Wizard lần đầu (§5 của DISTRIBUTION): bước giọng đọc có 2 ô: ☑ Giọng tiếng Việt (VieNeu) · ☑ Giọng tiếng Anh (Kokoro, ~190 MB) — mỗi ô có nút nghe thử mẫu nhúng sẵn.
- Gợi ý đúng lúc: bấm 🎧 ở sách tiếng Anh khi chưa có Kokoro → "Tải giọng tiếng Anh (190 MB)".

## 5. Giao diện

- **Cài đặt › Sách nói**: hai khối "Giọng tiếng Việt — VieNeu" và "Giọng tiếng Anh — Kokoro"; mỗi khối: trạng thái thành phần, chọn giọng (Kokoro nhóm theo Mỹ/Anh và Nữ/Nam, hiện điểm A/B/C, sắp xếp điểm cao trước), Nghe thử. Bỏ khối "giọng bản gốc".
- **Trình phát**: ô chọn giọng chỉ hiện giọng của ngôn ngữ đang đọc; chế độ song ngữ hiện hai ô.
- Tốc độ: giữ `playbackRate` khi nghe trực tiếp (đồng nhất cho cả hai engine); khi **xuất sách nói**, Kokoro dùng `speed` gốc (chất lượng tốt hơn kéo giãn), VieNeu giữ nguyên.

## 6. Lõi & Tauri

- `tts::vieneu` → đổi tên khái niệm thành `tts::voice_server` (service quản lý sidecar chung); `VieneuService` giữ alias tạm.
- `tts::synthesize(&Settings, &VoiceService, text, lang_or_voice)`: chọn giọng theo §3, rơi về giọng hệ thống.
- Command: `tts_voices` trả `{ vieneu: [...], kokoro: [...], system: [...] }`; `tts_speak { text, voice?, lang? }`; xuất sách nói song ngữ nhận diện ngôn ngữ từng đoạn.
- Cập nhật `docs/DESIGN.md` §5.1, §6.4, §7.3, §9.2.

## 7. Giấy phép — việc phải làm trước khi phát hành

- espeak-ng (qua `espeakng-loader`) dự kiến **GPL-3.0**: BookUp (MIT) chỉ giao tiếp với sidecar qua HTTP, là tiến trình riêng → coi như phân phối kèm (aggregation). Gói runtime phải kèm: file LICENSE của espeak-ng, phonemizer, espeakng-loader, onnxruntime, và đường dẫn tới mã nguồn đúng phiên bản. Ghi rõ trong màn hình "Giới thiệu › Giấy phép bên thứ ba".
- Xác minh lại giấy phép thực tế của từng gói trong CI (`pip-licenses`) và lưu báo cáo vào gói.
- Giọng tiếng Anh không có yêu cầu ghi công CC BY theo VOICES.md; giọng ngoài tiếng Anh (không dùng ở v1) có.

## 8. Kiểm thử

- Unit: di trú settings; định tuyến id giọng; nhận diện ngôn ngữ đoạn (Anh/Việt/Trung).
- Tích hợp với sidecar `--fake`: song ngữ ra hai tần số xen kẽ đúng thứ tự.
- Thật: đọc một chương tiếng Anh bằng `af_heart` và `bm_george`, đo RTF fp16/int8 trên máy này; xuất sách nói song ngữ một chương; xác nhận espeak-ng không cần cài hệ thống (thử trên máy sạch / CI 3 OS).

## 9. Chia việc

- **S7 (đang chạy)**: chỉ thêm `kokoro-onnx==0.6.1` vào gói runtime và mục `voice-en-kokoro` vào `components.json` + workflow mirror mô hình (§4). Không làm engine.
- **S8 (sau khi S7 merge)**: toàn bộ phần còn lại — sidecar hai engine, settings/di trú, nhận diện ngôn ngữ, Tauri, UI, giấy phép, kiểm thử §8.
