# Thiết kế: Phân phối, cài đặt và thành phần tải thêm

Phiên bản 1.0 — 2026-11-29. Bổ sung cho `DESIGN.md` và `TTS-VieNeu.md`.

**Mục tiêu một câu:** người dùng Windows, macOS hay Linux chỉ cần vào trang tải, bấm một nút, chạy trình cài đặt, mở app — mọi thứ khác (giọng đọc, OCR, cập nhật) app tự tải và tự cài bằng nút bấm có thanh tiến độ. **Không bao giờ bắt người dùng gõ lệnh.**

---

## 1. Nguyên tắc trải nghiệm

1. **Một nút tải:** trang tải tự nhận hệ điều hành và kiến trúc CPU, hiện đúng nút ("Tải cho Windows", "Tải cho macOS (Apple Silicon)"...).
2. **Cài như app bình thường:** không cần quyền admin nếu tránh được, không hỏi câu kỹ thuật.
3. **Nhẹ lúc đầu, tải thêm khi cần:** trình cài đặt chỉ chứa app (~20–40 MB). Giọng đọc VieNeu (vài trăm MB) và gói OCR là **thành phần tải thêm**, tải bằng một nút khi người dùng cần lần đầu.
4. **Mọi thao tác có tiến độ và có thể hủy/tiếp tục:** thanh %, tốc độ, thời gian còn lại; mất mạng thì tải tiếp từ chỗ dừng.
5. **Lỗi nói tiếng người:** "Không tải được giọng đọc vì mất kết nối — [Thử lại]", kèm nút "Sao chép chi tiết lỗi" để gửi hỗ trợ. Không hiện stack trace.
6. **Tự cập nhật:** app tự kiểm tra bản mới, hỏi "Có bản 1.2.0 — [Cập nhật & khởi động lại]".
7. **Không cần mạng sau khi đã tải xong:** đọc, OCR, giọng đọc đều chạy offline (trừ dịch Google/LLM).

## 2. Trải nghiệm theo từng hệ điều hành

| | Windows 10/11 (x64, ARM64) | macOS 12+ (Apple Silicon + Intel) | Linux (x64; ARM64 sau) |
|---|---|---|---|
| File tải chính | `BookUp_<ver>_x64-setup.exe` (NSIS) | `BookUp_<ver>_universal.dmg` | `BookUp_<ver>_amd64.AppImage` |
| File phụ | `.msi` (cho doanh nghiệp/GPO) | – | `.deb` (Ubuntu/Debian), `.rpm` (Fedora/openSUSE) |
| Cách cài | Bấm đúp → Tiếp → Cài → "Mở BookUp" | Mở dmg → kéo vào Applications | AppImage: bấm đúp là chạy (app tự tích hợp menu ở lần đầu, hỏi một lần). deb/rpm: mở bằng trình cài phần mềm của distro |
| Quyền | Cài cho người dùng hiện tại (`%LOCALAPPDATA%\Programs\BookUp`), **không cần admin** | Không | Không (AppImage); deb/rpm do trình cài phần mềm hỏi mật khẩu |
| Webview | WebView2: trình cài nhúng bootstrapper, tự cài nếu máy thiếu (Win10 cũ) | WKWebView có sẵn | AppImage gói sẵn WebKitGTK; deb/rpm khai báo phụ thuộc để trình cài tự kéo về |
| Ngôn ngữ trình cài | Tiếng Việt (mặc định) + English | – | – |
| Tùy chọn trong trình cài | ☑ Tạo lối tắt Desktop · ☑ Mở file .epub/.pdf/.docx bằng BookUp ("Mở bằng") · ☑ Khởi động BookUp khi xong | – | – |
| Gỡ cài đặt | Settings › Apps (hỏi "Xóa luôn thư viện sách và giọng đọc đã tải?" — mặc định **không** xóa) | Kéo app vào Thùng rác; nút "Xóa dữ liệu" trong Cài đặt | Xóa file AppImage / gỡ gói; nút "Xóa dữ liệu" trong Cài đặt |
| Cập nhật | Tự động (tauri updater, tải gói cài mới, chạy im lặng) | Tự động (thay bundle .app) | AppImage: tự động; deb/rpm: thông báo có bản mới + nút mở trang tải |

### 2.1 Ký số (code signing) — cần quyết định chi phí

Không ký thì hệ điều hành cảnh báo khi mở lần đầu, phá trải nghiệm "bấm là chạy":

| Nền tảng | Nếu không ký | Cách ký | Chi phí tham khảo |
|---|---|---|---|
| Windows | SmartScreen: "Windows protected your PC" → phải bấm "More info › Run anyway" | Azure Trusted Signing (khuyên dùng) hoặc chứng chỉ OV/EV | ~10 USD/tháng (Trusted Signing) |
| macOS | Gatekeeper chặn: phải chuột phải › Open, hoặc vào System Settings cho phép | Apple Developer ID + notarize (CI tự làm) | 99 USD/năm |
| Linux | Không cảnh báo | Ký gói bằng GPG (tùy chọn) | 0 |

Thiết kế CI hỗ trợ cả hai trường hợp: nếu secret ký số có mặt thì ký, không có thì vẫn build và trang tải hiện hướng dẫn vượt cảnh báo kèm ảnh minh họa.

**Quyết định (2026-11-29): chưa ký số, để sau.** v1 phát hành không ký. Bắt buộc có: hướng dẫn mở lần đầu theo từng OS trên trang tải (ảnh minh họa), và CI viết sẵn các bước ký chỉ chạy khi có secret để bật sau mà không sửa workflow. Vẫn ký gói cập nhật bằng khóa updater (miễn phí, không liên quan chứng chỉ OS).

## 3. Trang tải (download page)

- Trang tĩnh trong `site/` của repo nguồn (private), xuất bản bằng GitHub Pages của repo công khai `bookup-release` (miễn phí, `https://khanhnv2901.github.io/bookup-release/`) qua workflow `pages.yml` (§8.0).
- JS nhận diện OS + kiến trúc (`navigator.userAgentData.getHighEntropyValues(["architecture","platform"])`, rơi về `navigator.userAgent`) → một nút lớn đúng bản; bên dưới "Bản khác" liệt kê tất cả file.
- Link file lấy từ GitHub Releases API (`/repos/khanhnv2901/bookup-release/releases/latest`) lúc tải trang, có dự phòng link tĩnh `releases/latest`.
- Có: ảnh chụp màn hình, tính năng chính, "Cần gì để chạy", hướng dẫn mở lần đầu khi chưa ký số (theo OS), câu hỏi thường gặp.
- Tiếng Việt mặc định, có English.

## 4. Thành phần tải thêm (Component Manager)

### 4.1 Danh sách thành phần

| id | Tên hiển thị | Dùng cho | Kích thước ước lượng | Khi nào gợi ý tải |
|----|--------------|----------|----------------------|-------------------|
| `voice-vieneu` | Giọng đọc tiếng Việt VieNeu | Sách nói (§ `TTS-VieNeu.md`) | runtime ~150–250 MB + mô hình (Turbo ~vài trăm MB, Nano ~282 MB) | Lần đầu bấm 🎧, hoặc trong wizard |
| `voice-en-kokoro` | Giọng đọc tiếng Anh Kokoro | Sách nói tiếng Anh (docs/TTS-Kokoro.md) | ~192 MB (`kokoro-v1.0.fp16.onnx` + `voices-v1.0.bin`) | Lần đầu bấm 🎧 ở sách tiếng Anh (S8) |
| `ocr-latin` | Nhận diện chữ (Anh, Pháp, Đức...) | Sách scan chữ Latin | ~10–15 MB | Lần đầu nhập sách scan |
| `ocr-tesseract` | Tesseract (nhận diện chữ nhiều ngôn ngữ) | Sách scan mọi ngôn ngữ, kể cả CJK | Windows ~42 MB, Linux ~15–25 MB (gói theo nền tảng; **không có cho macOS**, xem §4.5) | Nút trong Cài đặt › OCR; hoặc khi nhập sách scan mà tên sách gợi ý một ngôn ngữ chưa có gói |
| `tessdata-<mã>` | Dữ liệu ngôn ngữ Tesseract (`eng`, `vie`, `chi_sim`, `chi_tra`, `jpn`, `kor`, `fra`, `deu`, `spa`, `rus`, `ita`, `por`, `ara`, `hin`, `tha`, `ukr`) | Đi kèm `ocr-tesseract` | 0,4–2,5 MB mỗi ngôn ngữ (bản `tessdata_fast`) | Cùng lúc với `ocr-tesseract` (kèm `eng`), hoặc khi sách cần ngôn ngữ đó |

(PDF renderer pdfium **gói sẵn** trong trình cài vì nhỏ ~5 MB, cần cho mọi sách scan.)

### 4.2 Manifest

`components.json` + `components.json.sig` được CI (`components.yml` ở repo `bookup-release`) xuất bản như asset của Release có tag cố định `components` (URL mặc định: `https://github.com/khanhnv2901/bookup-release/releases/download/components/components.json`). App tải về và **xác minh chữ ký**: định dạng **minisign** (ed25519, cùng loại với khóa updater của Tauri — `tauri signer sign` tạo ra `.sig` là base64 của file chữ ký minisign; hỗ trợ cả `Ed` lẫn `ED` băm trước BLAKE2b). Khóa công khai nhúng trong app (`crates/bookup-core/src/components.pub`) **chính là khóa công khai updater** trong `tauri.conf.json`; khóa riêng là secret `TAURI_SIGNING_PRIVATE_KEY` (+ `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Chưa kiểm tra "trusted comment" (chữ ký toàn cục) — chỉ chữ ký trên nội dung manifest. Thiếu hoặc sai chữ ký → app từ chối manifest (dùng bản cache đã xác minh nếu có).

```json
{
  "schema": 1,
  "components": [{
    "id": "voice-vieneu",
    "version": "3.8.5-1",
    "title": "Giọng đọc tiếng Việt VieNeu",
    "license": "Apache-2.0 (mã nguồn); xem model card",
    "platforms": {
      "windows-x86_64": { "url": "https://github.com/.../voice-vieneu-windows-x86_64.tar.zst", "size": 183500000, "sha256": "..." },
      "macos-aarch64": { "url": "...", "size": 0, "sha256": "..." },
      "macos-x86_64":  { "url": "...", "size": 0, "sha256": "..." },
      "linux-x86_64":  { "url": "...", "size": 0, "sha256": "..." }
    },
    "extra_download_mb": 450
  }]
}
```

### 4.3 Trình tải (`bookup-core::components`)

- Tải HTTP có **Range resume** (file `.part`), song song tối đa 1 thành phần, hiển thị %/tốc độ/ETA.
- Kiểm tra `sha256` trước khi giải nén; sai → xóa và báo lỗi.
- Giải nén `tar.zst` vào `<data>/components/.staging/<id>.new/` rồi đổi tên thành `<data>/components/<id>/` (atomic, bản cũ được dời sang `.old` rồi xóa); ghi `<data>/components/installed.json` (`{components:{id:{version,installed_at,size_bytes}}}`). **Không có thư mục theo phiên bản** để các engine (vd `ocrs` đọc `components/ocr-latin/`) có đường dẫn cố định.
- Gỡ thành phần: xóa thư mục; hiện dung lượng sẽ giải phóng.
- Mirror: mỗi platform có thể có `urls: [...]` (GitHub trước, mirror sau); mỗi URL thử tối đa 4 lần (lùi dần) trước khi sang mirror kế.
- Gói không phụ thuộc nền tảng (vd `ocr-latin`) dùng khóa `any`.
- **Chế độ dev:** `BOOKUP_COMPONENTS_DIR=<thư mục>` đọc `components.json` và gói (đường dẫn tương đối) từ thư mục cục bộ, **bỏ qua chữ ký** nhưng vẫn kiểm sha256; `BOOKUP_COMPONENTS_URL` đổi URL manifest.
- Hủy: `component_cancel` giữ `.part` (`<data>/components/.staging/<id>-<version>.part`) để lần sau tiếp tục.
- Proxy hệ thống được tôn trọng (reqwest đọc biến môi trường; Windows đọc cấu hình proxy hệ thống nếu khả thi).
- Thư mục dữ liệu theo OS (crate `dirs`): Windows `%APPDATA%\BookUp`, macOS `~/Library/Application Support/BookUp`, Linux `~/.local/share/BookUp`. Cho phép đổi vị trí thư viện (ổ khác) trong Cài đặt.

### 4.4 Gói giọng đọc VieNeu dựng sẵn (thay cho cài pip trên máy người dùng)

Cài `pip install vieneu` trên máy người dùng dễ hỏng (thiếu Python, xung đột phiên bản, mạng chập chờn). Thay vào đó **CI dựng sẵn gói chạy ngay** cho từng nền tảng:

1. Lấy Python độc lập (python-build-standalone 3.12, bản `install_only`) cho từng nền tảng.
2. `pip install vieneu==<bản đã kiểm chứng>` **thẳng vào Python đó** (không dùng venv để thư mục di chuyển được).
3. Chép `sidecar/voice_server.py` và `sidecar/vieneu_server.py` (alias tên cũ).
4. Chạy kiểm thử khói: khởi động sidecar `--fake` và một lần tổng hợp thật ngắn (nếu runner đủ RAM).
5. Nén `tar.zst`, tính sha256, đính kèm vào release, cập nhật `components.json`.

Trên máy người dùng: app tải gói → giải nén vào `<data>/components/voice-vieneu/` → chạy `<pack>/python/bin/python3 voice_server.py` (Windows: `python\python.exe`; app luôn chạy bản `voice_server.py` nhúng trong app, không phải bản trong gói, để cập nhật sidecar không cần dựng lại gói). Mô hình tải từ Hugging Face ngay sau khi cài gói (pha `model` của `component-progress`), vào `<data>/vieneu/hf` (`HF_HOME`). Sidecar báo tiến độ qua `/health` → `{"status":"downloading","progress":0.42}`: nó theo dõi dung lượng cache HF so với `--size-hint-mb` (Turbo 450, Nano 282), không phụ thuộc cách `vieneu` tải.

**Triển khai (`components.yml` ở `bookup-release` + `.github/scripts/build_pack.py`, `make_manifest.py`):**
- Python: python-build-standalone 3.12 `install_only` (bản mới nhất của release `astral-sh/python-build-standalone`); pip cài `vieneu==3.8.5`. macOS Intel ghim thêm `numba==0.62.1 llvmlite==0.45.1` vì numba mới nhất không còn wheel x86_64.
- Gói runtime còn có `kokoro-onnx==0.6.1` (cùng Python với `vieneu`; engine Kokoro: S8, `TTS-Kokoro.md`). Smoke test `import kokoro_onnx` và phiên âm bằng espeak-ng đi kèm wheel `espeakng-loader` (không cần cài gì vào hệ thống) trên cả 4 nền tảng. Thư mục `LICENSES/` trong gói: báo cáo `pip-licenses` (md + json), file LICENSE từng gói, và `espeak-ng.COPYING.txt` (GPL-3.0-or-later; wheel không kèm giấy phép nên CI tải từ nguồn chính thức).
- Thành phần `voice-en-kokoro` (`build_pack.py kokoro`): tải 2 file mô hình từ release `model-files-v1.1` của kokoro-onnx, kiểm sha256 ghim sẵn trong script (lệch → CI lỗi), đóng `tar.zst` mirror trên Release của BookUp, cài vào `components/voice-en-kokoro/`; khóa nền tảng `any`.
- Kiểm thử khói: `--fake` (bắt buộc) và tổng hợp thật mô hình Nano (tải ~280 MB; chỉ cảnh báo nếu hỏng vì lỗi mạng Hugging Face).
- Job `publish` sinh `components.json`, ký bằng `tauri signer sign` nếu có secret `TAURI_SIGNING_PRIVATE_KEY` (không có → cảnh báo, manifest không ký, app sẽ từ chối), rồi tạo/cập nhật Release `release_tag`. Push lên `main` (đổi sidecar/script) chỉ kiểm tra dựng; phát hành thật chỉ khi chạy thủ công (`workflow_dispatch`, tùy chọn `draft`).
- Gói `ocr-latin`: tải `text-detection.onnx` / `text-recognition.onnx` từ bucket của dự án `ocrs`, chuyển sang `.rten` bằng `rten-convert` và đóng gói **cả hai định dạng** (host cũ của `.rten` đã trả 403). `rten` 0.28 mặc định chỉ nạp `.onnx`; nạp `.rten` cần bật feature `rten_format` (đã kiểm chứng cả hai).

**Dự phòng** (gói chưa có cho nền tảng đó, hoặc người dùng chọn "Cài nâng cao"): luồng cài venv của S4, nhưng **app tự tải `uv`** (`tts::vieneu_uv`, uv 0.13.10 từ GitHub release của astral-sh/uv, sha256 ghim sẵn cho 6 nền tảng; thứ tự: `uv` có sẵn trên máy → uv tự tải → Python hệ thống). Vẫn không gõ lệnh.

### 4.5 OCR đa nền tảng

Windows OCR (WinRT) chỉ có trên Windows. Thứ tự engine mới:

| Ưu tiên | Engine | Nền tảng | Ghi chú |
|---|---|---|---|
| 1 | **Tesseract tải trong app** (`ocr-tesseract` + `tessdata-<mã>`), rồi Tesseract người dùng tự cài | Windows, Linux x86_64 (tải được); mọi OS (nếu tự cài) | Thứ tự tìm: đường dẫn người dùng nhập (Nâng cao) → bản trong `components/ocr-tesseract/` → PATH/thư mục cài thông dụng. **Đã làm (S13)**, xem bên dưới |
| 2 | **`ocrs`** (thuần Rust, mô hình tải qua thành phần `ocr-latin`) | Mọi OS | Chữ Latin; mặc định cho sách tiếng Anh. **Đã làm (S5)**. Khác thiết kế: ocrs hiện phát hành mô hình dạng **`.onnx`** (`https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx` ~2,5 MB và `text-recognition.onnx` ~9,7 MB; URL `.rten` cũ trả 403); core nhận cả `.rten` lẫn `.onnx`, đặt ở `<dữ liệu app>/components/ocr-latin/` (đổi được bằng `OcrSettings.ocrs_model_dir`). S7: thành phần `ocr-latin` tải hai file đó vào thư mục này; `ocr::status().needs_component == Some("ocr-latin")` là tín hiệu mời tải. URL do bên thứ ba duy trì → ghim sha256 trong manifest, cân nhắc tự lưu bản sao. |
| 3 | OCR của hệ điều hành | Windows (Windows.Media.Ocr), macOS (Vision `VNRecognizeTextRequest`, qua crate `objc2-vision`) | Đa ngôn ngữ kể cả CJK, không cần tải. **Đã làm (S5)** cho cả hai (`macos.rs`; macOS chỉ được kiểm chứng bằng CI trên runner, chưa thử trên máy thật) |
| 4 | `ocr-cjk`: PaddleOCR ONNX chạy bằng ONNX Runtime trong gói Python của VieNeu, hoặc crate `ort` | Mọi OS | Chỉ làm nếu cần CJK trên Linux; có thể để v1.1 |

#### Đóng gói Tesseract chạy-ngay (S13)

Người dùng không bao giờ gõ lệnh (`winget`, `brew`, `apt`): Tesseract và dữ liệu ngôn ngữ là thành phần tải bằng nút. Giấy phép: Tesseract và `tessdata_fast` đều Apache-2.0.

| Nền tảng | Phương án đã chọn | Vì sao | Trạng thái |
|---|---|---|---|
| **Windows x64** | CI bung bộ cài NSIS của UB-Mannheim **v5.4.0.20240606** bằng 7-Zip (sha256 bộ cài ghim `c885fff6…60c9`), giữ `tesseract.exe` + toàn bộ `*.dll` + `tessdata/configs` (cấu hình `tsv`); bỏ công cụ huấn luyện. Gói `ocr-tesseract-windows-x86_64.tar.zst` ~42,5 MB (~110 MB khi bung). | Bản dựng UB-Mannheim là bản Windows được dùng rộng rãi nhất, có sẵn DLL MSYS2 đầy đủ; tự build bằng vcpkg tốn CI hàng giờ và phải tự lo DLL/ICU. Bộ cài NSIS bung được bằng 7-Zip, không cần quyền admin. | **Đã dựng và kiểm chứng thật** trên máy này: chạy được với `PATH` chỉ có `System32`, từ thư mục bất kỳ (`tess_smoke` trong `build_pack.py`), rồi nhập sách scan trong app. |
| **Linux x64** | CI (Ubuntu 22.04): `apt install tesseract-ocr patchelf`, chép `tesseract` + mọi `.so` mà `ldd` liệt kê (trừ glibc), `patchelf --set-rpath '$ORIGIN/lib'` (và `$ORIGIN` cho từng `.so`). Gói `ocr-tesseract-linux-x86_64` (~21 MB). Cần glibc ≥ 2.35 (CI dùng 22.04 → Tesseract 4.1.1; bản 24.04 là 5.3.4, cùng định dạng TSV). | Không cần wrapper script, chạy được khi người dùng đặt thư mục dữ liệu ở bất kỳ đâu. Baseline 22.04 giống job dựng gói giọng đọc. | Script dựng được và `tesseract --version`/`--list-langs` chạy với `PATH=/usr/bin:/bin` — đã thử trên WSL Ubuntu 24.04 (Tesseract 5.3.4), chưa thử trên 22.04 và chưa chạy trong CI do GitHub Actions bị chặn billing; chưa thử OCR thật trên Linux. |
| **macOS** | **Không đóng gói Tesseract.** Dùng Vision có sẵn (đa ngôn ngữ, kể cả Việt/Trung/Nhật/Hàn) và `ocrs` cho chữ Latin. Ai đã `brew install tesseract` thì vẫn được tìm thấy (`/opt/homebrew/bin`, `/usr/local/bin`). | Tesseract trên macOS phụ thuộc leptonica/libpng/… dạng dylib, phải sửa `install_name` + ký số (notarize) từng thư viện cho cả Intel và Apple Silicon; Vision đã đáp ứng và không tốn dung lượng. | UI hiện "Dùng Vision có sẵn", không có nút tải Tesseract. Vision chưa được kiểm chứng trên máy thật. |

- **Một thư mục tessdata duy nhất.** Tesseract chỉ nhận một `--tessdata-dir`, còn mỗi ngôn ngữ là một thành phần riêng (`components/tessdata-<mã>/<mã>.traineddata`). `ocr::tessdata_view` gộp `configs/` của `ocr-tesseract` và mọi gói ngôn ngữ đã tải vào `components/.tessdata/` (hard link, sao chép nếu khác ổ đĩa), dọn file của gói đã gỡ; `ocr.rs` truyền `--tessdata-dir` và đặt `TESSDATA_PREFIX` theo thư mục đó. Tesseract người dùng tự cài giữ nguyên tessdata riêng của nó.
- **Ghim phiên bản.** Bộ cài Windows: URL + sha256 trong `build_pack.py` (`TESS_WIN_*`). Dữ liệu ngôn ngữ: ghim theo **commit** `87416418657359cb625c412a48b6e1d6d41c29bd` của `tesseract-ocr/tessdata_fast` (2024-08-01) và sha256 từng file (`TESSDATA`); lệch hash thì build thất bại. Manifest cũng ghi sha256 của từng gói `tar.zst`; app kiểm lại khi tải.
- **Giấy phép đi kèm.** Gói chứa `LICENSES/` (Apache-2.0 của Tesseract, ghi chú về các DLL/`.so` đi kèm: leptonica BSD-2, ICU, glib/cairo/pango LGPL… liên kết động nên thay được). Màn hình Giấy phép bên thứ ba của app liệt kê Tesseract và `tessdata_fast`.
- **Tự chọn ngôn ngữ** (`ocr_lang.rs`): (1) đoán từ tên file — chữ Hán/Kana/Hangul/Cyrillic/Ả Rập/Thái/Devanagari, dấu tiếng Việt, hoặc từ khóa ("tiếng Trung", "chinese"…); (2) nếu có nhiều gói đã tải và không có gợi ý, OCR trang đầu với các gói đó rồi đoán lại từ chữ nhận được (chữ viết + từ phổ biến), khóa ngôn ngữ cho các trang sau. Gợi ý có nhưng thiếu gói → lỗi `need-ocr-pack:<mã>:<id,id>:<thông báo>` (chỉ khi thật sự cần OCR); UI hỏi "Tải / Bỏ qua", tải xong tự nhập lại ngay. Giới hạn: chưa tự phát hiện được sách CJK nếu tên file toàn chữ Latin và chưa có gói CJK (khi đó dùng ngôn ngữ đã có; người dùng chọn tay ở Cài đặt).

### 4.6 Render PDF đa nền tảng

**Đã làm (S5)** — `pdf_render.rs`; thư mục tìm theo thứ tự `BOOKUP_PDFIUM_DIR` → `pdfium/` cạnh file thực thi, `resources/pdfium/`, `../Resources/pdfium/` (macOS .app), `../lib/<BookUp|bookup|bookup-app>/pdfium/` (Linux deb/rpm) → `<dữ liệu app>/pdfium/` → thư viện hệ thống. S6: chạy `scripts/fetch-pdfium.{sh,ps1} <thư_mục>` (đặt `PDFIUM_TARGET=mac-univ` cho bản macOS universal) rồi đưa thư mục đó vào `bundle.resources` thành `pdfium/`. Ghim `chromium/8125` vì khớp bản API của `pdfium-render 0.9` (`pdfium_latest`).

Thay `winrt::PdfRenderer` bằng **pdfium** (crate `pdfium-render`, thư viện động lấy từ bblanchon/pdfium-binaries), gói kèm trình cài cho cả 3 OS (Tauri `bundle.resources`). Giữ WinRT làm dự phòng trên Windows nếu pdfium lỗi.

### 4.7 Giọng hệ thống dự phòng (khi chưa tải VieNeu)

| OS | Cách | Ghi chú |
|---|---|---|
| Windows | WinRT SpeechSynthesizer (đã có) | |
| macOS | `say -v <giọng> -o out.wav --data-format=LEI16@22050` | macOS có sẵn giọng tiếng Việt "Linh". **Đã làm (S5)** (`tts/system.rs`) |
| Linux | `espeak-ng -v vi -w out.wav` hoặc `spd-say` nếu có | Chất lượng thấp; UI khuyến nghị tải VieNeu. **Đã làm (S5)** với `espeak-ng`/`espeak`; **không dùng `spd-say`** vì nó chỉ phát ra loa, không ghi được WAV |

## 5. Lần chạy đầu tiên (First-run wizard)

Hiện khi chưa có `settings.json`. Mọi bước có "Để sau"; có thể mở lại từ Cài đặt.

1. **Chào mừng** — 3 dòng giới thiệu BookUp làm được gì.
2. **Thư viện** — "Sách của bạn sẽ lưu ở: …" [Đổi thư mục]. **Đã làm (S9)**: xem `DESIGN.md` §3.4 (`location.json`, `library::move_library`).
3. **Giọng đọc tiếng Việt** — nghe thử mẫu có sẵn (file mp3 nhỏ nhúng trong app, không cần tải) → chọn "Chất lượng cao (Turbo, ~X MB)" / "Nhẹ & nhanh (Nano, ~Y MB)" / "Để sau". Tải chạy **nền**, người dùng đi tiếp được.
4. **Dịch** — mặc định Google miễn phí; dòng nhỏ "Có API key Claude/OpenAI? Thêm sau trong Cài đặt".
5. **Xong** — vùng kéo-thả lớn "Thả sách đầu tiên vào đây" + nút chọn file.

Ngoài wizard, app **gợi ý đúng lúc**: bấm 🎧 khi chưa có giọng → hộp thoại "Cần tải giọng đọc (X MB) — [Tải ngay] [Dùng giọng hệ thống]"; nhập sách scan khi chưa có OCR → "[Tải gói nhận diện chữ (12 MB)]" và tiếp tục nhập ngay khi tải xong.

## 6. Màn hình "Thành phần" (trong Cài đặt)

Danh sách thẻ: tên, mô tả một dòng, trạng thái (Chưa tải / Đang tải 42% · 3,1 MB/s · còn 1 phút / Đã cài v3.8.5 / Có bản mới), dung lượng, nút [Tải] [Hủy] [Cập nhật] [Gỡ]. Tổng dung lượng đang dùng ở cuối.

## 7. Tự cập nhật app

- `tauri-plugin-updater`, endpoint `https://github.com/khanhnv2901/bookup-release/releases/latest/download/latest.json` (repo công khai, §8.0) (do CI sinh).
- Kiểm tra lúc khởi động (tối đa 1 lần/ngày) và nút "Kiểm tra cập nhật" trong Cài đặt › Giới thiệu.
- Hộp thoại: phiên bản mới + ghi chú phát hành (tiếng Việt) + [Cập nhật & khởi động lại] [Để sau] [Bỏ qua bản này].
- Gói cập nhật ký bằng khóa updater (khóa riêng chỉ nằm trong GitHub Secret `TAURI_SIGNING_PRIVATE_KEY` của repo `bookup-release`).
- Thành phần tải thêm cập nhật độc lập theo `components.json`.

## 8. Build & phát hành (CI/CD)

### 8.0 Kiến trúc hai repo

Mã nguồn ở repo **private** `khanhnv2901/bookup`; mọi thứ người dùng tải về ở repo **public** `khanhnv2901/bookup-release`. Lý do: (1) người dùng tải bộ cài, `latest.json`, `components.json`, gói thành phần không cần đăng nhập (repo private trả 404 cho app); (2) GitHub Actions ở repo public miễn phí, repo private bị giới hạn hạn mức thanh toán.

```
 bookup (PRIVATE)                    bookup-release (PUBLIC)                       Người dùng
 ┌──────────────────┐  deploy key    ┌───────────────────────────────┐
 │ mã nguồn, site/, │  chỉ-đọc (SSH) │ workflow_dispatch (thủ công): │
 │ scripts, ci.yml  │ ─────────────► │  release.yml    ─► Release nháp ──► (Publish) ─► releases/latest/download/latest.json (updater)
 │ (CI test nội bộ) │  checkout      │  components.yml ─► Release `components` ───────► components.json + gói (app tải)
 └──────────────────┘                │  pages.yml      ─► GitHub Pages ───────────────► trang tải (site/)
                                     └───────────────────────────────┘
```

- Workflow ở repo public **chỉ** có trigger `workflow_dispatch` (không `push`/`pull_request`) nên fork/PR từ ngoài không chạy được; `permissions:` tối thiểu, action ghim SHA đầy đủ, không in secret.
- Checkout mã nguồn private: `actions/checkout` với `repository: khanhnv2901/bookup`, `ssh-key: ${{ secrets.SOURCE_DEPLOY_KEY }}` (deploy key **chỉ-đọc**), đường dẫn `source/`.
- Secret đặt ở repo public: `SOURCE_DEPLOY_KEY`, `TAURI_SIGNING_PRIVATE_KEY` (+ `_PASSWORD`), tùy chọn Apple/Azure. Bảng secret, cấu hình một lần, lệnh chạy và quy trình: [`docs/RELEASING.md`](RELEASING.md) (cố ý không đặt ở repo public).
- Repo private chỉ còn `ci.yml` (fmt/clippy/test). Quy trình phát hành: tag trong repo private → `gh workflow run release.yml -R khanhnv2901/bookup-release -f source_ref=vX.Y.Z` → kiểm tra Release nháp → Publish.

### 8.1 `ci.yml` — mỗi push/PR

Ma trận `windows-latest`, `macos-latest`, `ubuntu-22.04`: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo build -p bookup-app`. Linux cài `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev` (+ `espeak-ng`). **Đã làm (S5)**: workflow tải pdfium bằng `scripts/fetch-pdfium.sh` và đặt `BOOKUP_PDFIUM_DIR`; thêm bước `cargo test -p bookup-core --test scan_pdf -- --ignored` (PDF scan qua pdfium + ocrs, tải mô hình ~12 MB). Repo có `rustfmt.toml` (`max_width = 130`).

### 8.2 `release.yml` (repo `bookup-release`) — chạy tay, input `source_ref`

- Checkout `source_ref` của repo private bằng deploy key; tag Release = version trong `tauri.conf.json` (script `sync-version.mjs` kiểm khớp); Release nằm ở repo public.
- Dùng `tauri-apps/tauri-action` (CI được phép dùng Tauri CLI/Node; máy dev vẫn chỉ cần cargo).
- Ma trận: Windows x64 (+ ARM64), macOS universal (`--target universal-apple-darwin`), Linux x64.
- Ký số nếu có secret (`WINDOWS_*`/Azure Trusted Signing, `APPLE_CERTIFICATE`, `APPLE_ID`, `APPLE_TEAM_ID`...), notarize macOS.
- Sinh `latest.json` cho updater; tạo GitHub Release **dạng nháp** với ghi chú từ `CHANGELOG.md`; người điều phối kiểm tra rồi mới publish.

### 8.3 `components.yml` (repo `bookup-release`) — chạy tay

Ma trận 4 nền tảng (`windows-x86_64`, `macos-aarch64`, `macos-x86_64`, `linux-x86_64`), dựng gói theo §4.4, upload asset, cập nhật và ký `components.json`. Thêm (S13): job `tesseract` (Windows + Linux, `build_pack.py tesseract --platform …`) và job `tessdata` (16 gói ngôn ngữ, `build_pack.py tessdata`); `make_manifest.py` tự đưa `ocr-tesseract` và mọi `tessdata-*.json` trong `dist/` vào manifest.

### 8.4 Phiên bản

SemVer, nguồn duy nhất là `[workspace.package] version`; script/CI đồng bộ sang `tauri.conf.json`. `CHANGELOG.md` tiếng Việt.

## 9. Cấu hình Tauri bundle (tham chiếu)

```jsonc
"bundle": {
  "active": true,
  "targets": ["nsis", "msi", "dmg", "app", "appimage", "deb", "rpm"],
  "createUpdaterArtifacts": true,
  "resources": { "resources/pdfium/*": "pdfium/" },
  "fileAssociations": [
    { "ext": ["epub"], "name": "EPUB", "role": "Viewer" },
    { "ext": ["pdf"], "name": "PDF", "role": "Viewer" },
    { "ext": ["docx"], "name": "Word", "role": "Viewer" }
  ],
  "windows": {
    "webviewInstallMode": { "type": "embedBootstrapper" },
    "nsis": { "installMode": "currentUser", "languages": ["Vietnamese", "English"], "displayLanguageSelector": false }
  },
  "macOS": { "minimumSystemVersion": "12.0" },
  "linux": { "deb": { "depends": [] }, "appimage": { "bundleMediaFramework": false } }
}
```

Mở file bằng "Mở bằng BookUp" → app nhận đường dẫn qua tham số dòng lệnh / sự kiện mở file (macOS `RunEvent::Opened`) → nhập sách và mở luôn màn hình đọc. Chỉ cho phép một tiến trình (`tauri-plugin-single-instance`): mở file khi app đang chạy thì chuyển file vào cửa sổ hiện có.

**Đã kiểm theo Tauri 2.12 và triển khai ở `src-tauri/tauri.conf.json`** — khác bản tham chiếu trên:

- `resources` là `{ "resources/pdfium/*": "pdfium/" }` tính từ `src-tauri/`; thư mục chỉ chứa `README.md` trong git, `scripts/fetch-pdfium.*` (S5) tải thư viện vào đó trước khi build (`release.yml` gọi script nếu có).
- `deb.depends` = `libwebkit2gtk-4.1-0`, `libgtk-3-0`; `rpm.depends` = `webkit2gtk4.1`, `gtk3` (thêm vào so với `[]`).
- Thêm `plugins.updater` (`pubkey`, `endpoints`, `windows.installMode: "passive"`) và `publisher`, `category`, `license`.
- Updater: `tauri-plugin-updater` + `tauri-plugin-single-instance` (đăng ký đầu tiên). Hợp đồng UI ở `DESIGN.md` §7.3–7.4 (`open-files`, `take_pending_open_files`, `check_update`, `install_update`, `update-available`, `update-progress`). Chưa nối UI: S7/UI cần gọi `take_pending_open_files` lúc khởi động, nghe `open-files`, và dựng hộp thoại cập nhật.
- Khóa updater: khóa công khai trong config; khóa riêng chỉ ở GitHub Secret. Mất khóa thì mọi bản đã cài không cập nhật được nữa, phải cài lại tay.
- Phiên bản: `scripts/sync-version.mjs` (`--check` / `--tag`), ghi chú từ `scripts/changelog-notes.mjs`.
- Chưa có bản Windows ARM64 trong `release.yml` của `bookup-release` (thêm một dòng ma trận khi cần); trang tải ghi x64 chạy giả lập trên Windows ARM.
- Trang tải: `site/`, workflow `pages.yml` của `bookup-release` (cần bật Pages nguồn "GitHub Actions"). Ảnh trong §2.1 hướng dẫn mở lần đầu là hình minh họa vẽ SVG, không phải ảnh chụp thật.

## 10. Chia việc (sau khi PR VieNeu của S4 được merge)

| Session | Phạm vi file | Nội dung |
|---|---|---|
| **S5 — Lõi đa nền tảng** | `crates/bookup-core/src/{import/pdf.rs, ocr.rs, winrt.rs, tts.rs (phần giọng hệ thống)}`, `.github/workflows/ci.yml` | pdfium thay WinRT render (§4.6), engine `ocrs` + Vision macOS (§4.5), giọng hệ thống macOS/Linux (§4.7), CI 3 OS xanh (§8.1) |
| **S6 — Đóng gói & phát hành** | `src-tauri/tauri.conf.json`, `src-tauri/src/main.rs`/`lib.rs` (plugin updater, single-instance, mở file), `.github/workflows/release.yml`, `site/**`, `CHANGELOG.md` | §2, §3, §7, §8.2, §8.4, §9; trang tải; phát hành thử tag `v0.1.0-beta.1` dạng nháp |
| **S7 — Thành phần tải thêm & wizard** | `crates/bookup-core/src/components.rs`, `tts/vieneu*` (phần cài), `src-tauri/src/commands.rs` (command thành phần), `ui/**` (wizard, màn hình Thành phần, gợi ý đúng lúc), `.github/workflows/voice-pack.yml` | §4.1–4.4, §5, §6, §8.3 |

S5, S6, S7 chạy song song; chỗ chạm chung (`Cargo.toml` của core, `src-tauri/src/lib.rs`) người điều phối tự gộp khi merge.

## 11. Tiêu chí hoàn thành chung

Trên một máy sạch mỗi OS (VM Windows 11, macOS, Ubuntu 24.04):
1. Vào trang tải → nút đúng OS → cài không cần lệnh nào.
2. Mở app → wizard → tải giọng VieNeu bằng một nút → nghe được một đoạn tiếng Việt.
3. Nhập một PDF scan tiếng Anh → app gợi ý tải OCR → bấm → nhập xong và đọc được.
4. Nhấp đúp một file .epub trong trình quản lý file → mở thẳng trong BookUp.
5. Phát hành bản vá → app cũ tự báo cập nhật và cập nhật thành công.
