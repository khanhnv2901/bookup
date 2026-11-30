# Thiết kế: Giọng đọc tiếng Anh bằng Kokoro

Phiên bản 1.1 — 2026-11-29 (thêm §10: thực hiện S8, chỗ khác thiết kế, số đo thật). Bổ sung cho `TTS-VieNeu.md` và `DISTRIBUTION.md`.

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
- **S8 (đã làm, xem §10)**: toàn bộ phần còn lại — sidecar hai engine, settings/di trú, nhận diện ngôn ngữ, Tauri, UI, giấy phép, kiểm thử §8.

---

## 10. Thực hiện (S8) — chỗ khác thiết kế và kết quả kiểm chứng

Cập nhật 2026-11-29 (S8). Phần trên giữ nguyên làm thiết kế; dưới đây là những gì **khác** khi làm thật.

### 10.1 Khác thiết kế

- **Tên module/kiểu**: giữ `tts::vieneu` và `VieneuService`, thêm `pub type VoiceService = VieneuService` (và `tts::Engine { Vieneu, Kokoro }`). Đổi tên hẳn module sẽ làm phình diff mà không đổi hành vi; việc này để dọn dẹp sau.
- **Nạp lười thật sự**: sidecar khởi động không nạp engine nào. `GET /health?load=<engine>` (và mọi yêu cầu cần engine đó) kích hoạt nạp nền; trạng thái từng engine ở `engines.<tên>.status` = `idle | loading | downloading | ok | error | not_installed`. Các trường gốc của `/health` (`status`, `progress`, `mode`, `sample_rate`) phản chiếu VieNeu để tương thích bản cũ; Rust đọc `engines` và rơi về trường gốc nếu server không có (server `external` cũ). Cờ `--preload vieneu,kokoro` để nạp ngay khi khởi động (CI dùng `--preload vieneu` cho smoke test).
- **`not_installed` tự hồi phục**: Kokoro chưa có file mô hình thì báo `not_installed`; tải xong thành phần, lần gọi `?load=kokoro` kế tiếp tự nạp, **không cần khởi động lại sidecar**. Cài/gỡ/thay `voice-en-kokoro` (và `voice-vieneu`) vẫn dừng sidecar trước vì nó đang giữ file mở.
- **Danh mục giọng Kokoro cố định trong Rust** (`tts::kokoro_catalog()`, 28 giọng tiếng Anh với điểm theo VOICES.md): UI liệt kê và nghe thử được trước khi mô hình được nạp; sidecar vẫn trả `/v1/voices?engine=kokoro` (id, `lang` = `en-us|en-gb`, `gender`, `grade`) và lỗi nếu chọn giọng không có. Chỉ liệt kê giọng tiếng Anh (`a*`/`b*`); các giọng ngoài tiếng Anh chưa dùng ở v1.
- **Không có tùy chọn chất lượng (§4)**: chỉ phát hành `kokoro-v1.0.fp16.onnx`. Số đo ở §10.2 cho thấy bản int8 **chậm hơn fp16 ~6 lần** trên máy đo (không có VNNI) nên không thể là lựa chọn "máy yếu"; sidecar vẫn nhận file `int8`/`fp32` nếu có trong thư mục (ưu tiên fp16) để mở đường sau này.
- **Thiếu thành phần → lỗi có kiểu**: `tts::NeedsComponent { id, message }`; Tauri trả chuỗi lỗi `need-component:<id>:<thông báo>` để UI hiện hộp thoại "Tải giọng tiếng Anh (190 MB)" (kèm nút "Dùng giọng hệ thống") thay vì tự lặng lẽ đọc bằng giọng khác. Lỗi khác của engine neural vẫn rơi về giọng hệ thống **cùng ngôn ngữ** (Kokoro → tiếng Anh).
- **Nhận diện ngôn ngữ**: `whatlang` trả độ tin cậy thấp một cách bất ngờ với câu tiếng Anh ngắn (≈0,32 cho một câu 14 từ), nên ngưỡng là `is_reliable() || confidence > 0,25`, và đoạn < 12 chữ cái không được nhận diện (chọn theo chế độ: gốc → ngôn ngữ sách; dịch → `target_lang`; song ngữ → đoạn chẵn là gốc, lẻ là dịch). Ngôn ngữ cả sách lấy mẫu ~6000 ký tự từ các đoạn dài; `Book.language` lưu vào `book.json`, sách cũ được tính lại và ghi lại ở lần mở đầu tiên (`Library::load_book`).
- **Xuất sách nói song ngữ**: `export_audiobook` nhận cả chế độ `bilingual`; mỗi đoạn dùng giọng theo ngôn ngữ của đoạn, ghép PCM 24 kHz (khoảng lặng 350 ms) rồi mã hóa MP3. Giọng hệ thống trong sách nói dài: WAV từng đoạn được giải ra PCM và nội suy về 24 kHz (`audio::resample_s16`) để nối được với đoạn neural. `speed` = `1 + tts_rate/100` (0,5–2,0) chỉ Kokoro dùng; nghe trực tiếp vẫn dùng `playbackRate` ở UI.
- **Wizard**: ô Kokoro là hộp chọn riêng (mặc định chọn), tải tuần tự sau gói VieNeu; mẫu nghe thử `ui/assets/voice-sample-kokoro.mp3` do chính Kokoro `af_heart` sinh ra.
- **Giấy phép**: command `third_party_licenses` đọc `components/voice-vieneu/LICENSES/` (README, `pip-licenses.md`, từng file LICENSE; espeak-ng GPL-3.0 xếp đầu) và các file `.txt/.md` ở `components/voice-en-kokoro/`; hiển thị ở Cài đặt › Giới thiệu › Giấy phép bên thứ ba.
- **CI**: `build_pack.py` chép `voice_server.py` + `vieneu_server.py` (alias); smoke test dùng `--preload vieneu` và kiểm thêm một câu `kokoro:af_heart` ở chế độ `--fake`. Workflow kích hoạt theo `sidecar/*.py`.
- **Lỗi có sẵn: liệt kê giọng WinRT từ nhiều luồng**: `winrt::system_voices()` gây `STATUS_ACCESS_VIOLATION` khi gọi lần hai từ một luồng khác sau khi luồng đầu đã thoát (tái hiện bằng test tối giản, không liên quan Kokoro). Vì chọn giọng theo ngôn ngữ gọi hàm này cho mỗi đoạn, `tts::system_voices()` nay nhớ tạm kết quả 30 giây (chỉ lần đầu chạm WinRT). Nguyên nhân gốc trong `winrt.rs` chưa tìm ra; `speak_wav` từ nhiều luồng chưa được kiểm.
- **Lỗi có sẵn trên `main` đã sửa kèm**: `ui/js/settings.js` có ký tự xuống dòng thật bên trong chuỗi `split('\n')` (nút "Kiểm tra cập nhật") làm cả module báo `SyntaxError` và UI không khởi động được.

### 10.2 Kết quả kiểm chứng thật (máy: Intel i5-10500T 6 nhân/12 luồng 2,3 GHz, Windows 10, Python 3.12.7, onnxruntime 1.32.0)

Gói: `voice-vieneu-windows-x86_64` từ Release nháp `components-test` (bản cũ chưa có `kokoro-onnx`, nên cài thêm `kokoro-onnx==0.6.1` vào đúng Python của gói — tương đương gói CI mới), mô hình `kokoro-v1.0.fp16.onnx` + `voices-v1.0.bin` tải từ release kokoro-onnx, sha256 khớp giá trị ghim trong `build_pack.py`. Không cài `espeak-ng` hệ thống (máy không có `espeak-ng`/`espeak` trong PATH): Kokoro vẫn phiên âm được nhờ `espeakng-loader` đi kèm wheel.

| Phép đo | Kết quả |
|---|---|
| Khởi động sidecar + nạp Kokoro (fp16) | 3,1 giây |
| Đọc 4 đoạn tiếng Anh (~140 ký tự/đoạn) qua Rust → HTTP, `af_heart` | 30,5 giây âm thanh trong 14,4 giây → **RTF 0,47** |
| Như trên, `bm_george` | 32,9 giây âm thanh trong 13,9 giây → **RTF 0,42** |
| Python trực tiếp, fp16, 3 lần (đã làm nóng) | `af_heart` 0,79 / 0,47 / 0,48; `bm_george` 0,51 / 0,53 / 0,62 |
| Python trực tiếp, **int8**, 3 lần | `af_heart` 4,7 / 3,9 / 3,4; `bm_george` 3,2 / 2,9 / 2,9 (chậm hơn thời gian thực; CPU này không có VNNI và onnxruntime báo thiếu nhiều kernel CPU) |
| Nạp VieNeu v3turbo (lần đầu, gồm tải mô hình ~450 MB từ Hugging Face) | ~62 giây |
| Xuất sách nói **song ngữ** (4 đoạn Anh/Việt xen kẽ, đổi giọng Kokoro ↔ VieNeu theo đoạn) | 102 giây gồm cả lần nạp VieNeu ở trên → MP3 216 KB; ngôn ngữ từng đoạn nhận diện đúng `[en, vi, en, vi]` |

Ghi chú: RTF dưới 1 nghĩa là tổng hợp nhanh hơn thời gian thực; 0,4–0,6 nghĩa là 1 giờ sách nói mất khoảng 25–35 phút tổng hợp trên CPU này. Các tệp kết quả (WAV `af_heart`, `bm_george`, MP3 song ngữ) nằm ngoài repo.

### 10.3 Chưa kiểm chứng

- Chưa chạy gói CI **mới** (có `kokoro-onnx` + `LICENSES/` dựng sẵn) trên macOS/Linux; CI `components.yml` (repo bookup-release) sẽ kiểm khi chạy.
- Chưa thử trên máy Windows "sạch" hoàn toàn (không có Visual C++ runtime…); chỉ xác nhận không có `espeak-ng` hệ thống trên máy đo.
- Màn "Giấy phép bên thứ ba" chỉ kiểm bằng mock; với `LICENSES/` thật cần gói CI mới.
- Giọng hệ thống macOS/Linux trong sách nói song ngữ (phần của S5) chưa chạy thật ở đây.
- Giao diện Tauri thật chưa chạy bằng tay; UI được kiểm bằng `mock.js` trong trình duyệt.
