# S2 → S3: những chỗ UI giả định về backend

Tất cả gọi qua `ui/js/api.js` (một nơi duy nhất). Không có `window.__TAURI__` thì dùng `ui/js/mock.js`.

1. **Command ngoài hợp đồng**: `translate_text { text } -> string` (nút "Thử dịch" ở Cài đặt). Đã thêm vào DESIGN.md §7.3. Thiếu thì UI chỉ hiện lỗi ở dòng kết quả, không hỏng gì khác.
2. **`export_audiobook`**: UI giả định command hiện hộp thoại chọn thư mục, trả ngay đường dẫn thư mục (hoặc `null` nếu hủy), rồi chạy nền và emit `audiobook-progress` / `audiobook-done { bookId, ok, path?, error? }`. Lỗi đồng bộ (vd chưa dịch) ném Err.
3. **`translate_chapter`** trả toàn bộ `Translation`; UI cũng nghe `translate-progress` của chính sách đó để vẽ thanh tiến độ.
4. **`translate_book`** trả ngay; UI nghe `translate-progress` + `translate-done`, và cứ ~2,5 s gọi `get_translation` để cập nhật nội dung/dấu ✓ trong lúc dịch. Hủy: `cancel_translation`, UI chỉ hiện `translate-done.error` (nếu chứa chữ "hủy" thì là thông báo thường).
5. **Kiểu dữ liệu** dùng snake_case y như serde (`Settings`, `Book`, `BookMeta`, `Progress`, `OcrStatus`, `VoiceInfo`, `SystemVoice`, `FormatInfo`); tham số command camelCase; payload event camelCase (`bookId`). `BookMeta.translations` là mảng cặp `[lang, pct]`.
6. **`tts_speak`** trả `{ mime, base64 }`; UI phát bằng `new Audio(blobURL)`. Giọng truyền vào = `tts_voice` (bản dịch) / `tts_voice_original` (bản gốc) hoặc giọng người dùng chọn trong trình phát (có thể là id Edge hoặc `name` giọng Windows).
7. **`file-dropped { paths }`**: UI import tuần tự từng path qua `import_book`. `import-progress` chỉ hiển thị khi UI đang trong phiên nhập.
8. **`set_window_title`** được gọi mỗi lần vẽ skin và khi thoát skin (`"BookUp"`). Cần capability `core:window:allow-set-title`.
9. `pick_book_file`/`pick_folder` trả `null` khi hủy; UI coi là bỏ qua im lặng.
10. `save_progress` gọi debounce 1 s và khi rời màn hình đọc (`beforeunload` cũng flush).
11. Phím sếp bắt ở `document` (capture) cho `` ` ``/`Backquote` và `F12` (đã `preventDefault`). Nếu WebView2 vẫn mở DevTools bằng F12 thì tắt `devtools` trong tauri.conf.json bản release.
12. Font đọc: `"Noto Serif", Cambria, "Times New Roman", Georgia` — Georgia xếp cuối vì thiếu một số dấu tiếng Việt trong lúc test.
