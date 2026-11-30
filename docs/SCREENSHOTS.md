# Chụp ảnh cho trang tải

Ảnh nằm ở `site/img/` (`shot-reader.png`, `shot-library.png`, `shot-disguise.png`), cỡ 1280×800, chụp từ UI chạy bằng dữ liệu mô phỏng (`ui/js/mock.js`, sách mẫu trong `ui/js/sample-data.js` — không có bản quyền).

## Chụp bằng script

```powershell
npm i --no-save playwright-core
node scripts/screenshots.mjs all        # hoặc: reader | library | disguise
```

Script dùng Chrome cài sẵn; nếu không có thì đặt `CHROME_PATH` tới `chrome.exe` / chromium. Ảnh ghi đè thẳng vào `site/img/`.

## Chụp thủ công (không cần script)

1. `python -m http.server 5188 -d ui`, mở `http://localhost:5188` bằng Chrome.
2. DevTools → chế độ thiết bị, đặt kích thước 1280×800, DPR 1, tắt thanh công cụ.
3. Thư viện: màn hình đầu. Trình đọc: mở "The Lantern Keeper". Ngụy trang: ở trình đọc bấm Ngụy trang ▾ → Bảng tính.
4. Chụp "Capture screenshot" và lưu đè vào `site/img/`.

Chụp lại ảnh trình đọc và thư viện sau khi giao diện đổi (chạy `node scripts/screenshots.mjs reader` và `library`).
