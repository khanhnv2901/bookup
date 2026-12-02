# Kiểm thử

Các lớp kiểm thử của BookUp, cách chạy từng lớp ở máy và việc nó làm trong CI (`.github/workflows/ci.yml`).

| Lớp | Lệnh | CI |
|---|---|---|
| Rust: unit + tích hợp + ngẫu nhiên bộ đọc file | `cargo test --workspace` | job `check` (3 hệ điều hành) |
| Rust: clippy, định dạng | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check` | job `check` |
| Giao diện E2E (Playwright, dữ liệu giả) | `cd tests/ui && npx playwright test` | job `ui-e2e` (ubuntu) |
| Trợ năng (axe-core) | cùng lệnh trên (`a11y.spec.mjs`) | job `ui-e2e` |
| Lỗ hổng + giấy phép phụ thuộc Rust | `cargo deny check` | job `check` (Linux) |
| Lỗ hổng phụ thuộc Python của sidecar | `pip-audit -r sidecar/requirements.txt` | job `check` (Linux) |
| Fuzz coverage-guided EPUB/HTML (nightly) | xem `fuzz/README.md` | không chạy trong CI |
| Nhẹ: `node --check`, tương phản màu, `py_compile` sidecar | xem job `ui-checks` | job `ui-checks` |

## Giao diện E2E (`tests/ui/`)

Dùng **`@playwright/test` (Node)** thay vì `pytest-playwright`: CI và `scripts/` đã có Node, giao diện là JS nên test, selector và
`@axe-core/playwright` cùng một ngôn ngữ, và không thêm môi trường Python nặng.

Giao diện chạy được trong trình duyệt thường với dữ liệu giả (`ui/js/mock*.js`, `sample-data.js`) khi không có `window.__TAURI__`.
Mỗi worker khởi động một server tĩnh phục vụ `ui/` trên **cổng do hệ điều hành chọn** (không cố định) và mở `/?wizard=0`
(bỏ hộp chào lần đầu). Mọi test đều **fail nếu trang có `pageerror`, `console.error` hoặc request lỗi** (fixture `errors` trong `fixtures.mjs`).

Chạy lần đầu:

```powershell
cd tests/ui
npm ci
npx playwright install chromium          # hoặc dùng trình duyệt cài sẵn, xem dưới
npx playwright test                       # tất cả
npx playwright test reader                # một file
npx playwright test --headed --workers=1 # xem bằng mắt
```

Windows không muốn tải Chromium: dùng Edge/Chrome cài sẵn bằng biến môi trường `PW_CHANNEL`:

```powershell
$env:PW_CHANNEL = "msedge"; npx playwright test
```

Kịch bản: `library.spec.mjs` (thẻ, tìm, lọc, lưới/danh sách, menu ⋮ không bị cắt), `reader.spec.mjs` (Gốc/Dịch/Song ngữ, bong bóng
chọn chữ, tô sáng, Zen và Esc, trình phát), `vocab.spec.mjs` (lưu từ, lật thẻ bằng Space, ← không thoát khi ôn, phím 1–4, tìm trong
Danh sách), `disguise.spec.mjs` (6 skin: không lộ `.para-listen`, `#player-host`, `.sel-bubble`), `settings.spec.mjs`.

Khi test hỏng, báo cáo và trace nằm ở `tests/ui/playwright-report` và `tests/ui/test-results`
(`npx playwright show-trace <file>/trace.zip`).

## Trợ năng (axe-core)

`a11y.spec.mjs` quét Thư viện, Đọc (kể cả bong bóng chọn chữ), Từ vựng (ôn, thẻ đã lật, danh sách) và Cài đặt ở cả ba giao diện
sáng / sepia / tối, theo tag WCAG 2.0/2.1/2.2 A–AA và best-practice. **Fail khi có vi phạm mức `serious` hoặc `critical`**; mức
`moderate`/`minor` không chặn. Lỗi in ra selector và lý do (vd. tương phản). Màn không nằm trong danh sách này (hộp thoại tải,
trình phát đang chạy, skin ngụy trang…) chưa được quét.

## Lỗ hổng và giấy phép phụ thuộc

- **Rust**: `cargo install cargo-deny --locked`, rồi `cargo deny check` ở thư mục gốc. Cấu hình ở `deny.toml`: cơ sở dữ liệu RustSec,
  crate bị yanked, giấy phép cho phép (MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, Unicode, CC0) và nguồn chỉ crates.io. Mọi **ngoại lệ** (`ignore`,
  `exceptions`) đều ghi lý do ngay trong `deny.toml`; thêm ngoại lệ mới phải kèm lý do và điều kiện gỡ.
- **Python (sidecar)**: sidecar không có file khai báo riêng vì gói runtime do CI dựng (`docs/DISTRIBUTION.md` §5). `sidecar/requirements.txt` liệt kê
  đúng bộ phụ thuộc đó (bản ghim `vieneu`, `kokoro-onnx` phải khớp `crates/bookup-core/src/tts/vieneu.rs` — có test `sidecar_requirements.rs`). Chạy:
  `pipx run pip-audit -r sidecar/requirements.txt` (hoặc `pip install pip-audit` trong venv riêng).

## Kiểm thử ngẫu nhiên bộ đọc file

`crates/bookup-core/tests/fuzz_import.rs` (crate `proptest`, **seed cố định**, chạy trên stable trong `cargo test`) đưa dữ liệu hỏng vào bộ đọc EPUB, DOCX,
HTML, TXT/MD, Kindle (MOBI/AZW3, mẫu ở `tests/fixtures/kindle/`) và giải mã ảnh: byte ngẫu nhiên, file hợp lệ bị lật/chèn/cắt byte, XML sai cấu trúc,
lồng thẻ rất sâu, PNG khai kích thước khổng lồ, tiêu đề MOBI/bảng bản ghi bị sửa thành giá trị cực đoan.
Yêu cầu: không panic, không treo quá 20 giây (mỗi ca chạy trong thread riêng với stack mặc định), chỉ trả `Ok`/`Err`.

```powershell
cargo test -p bookup-core --test fuzz_import
$env:BOOKUP_FUZZ_CASES = "5000"; $env:BOOKUP_FUZZ_SEED = "7"; cargo test -p bookup-core --test fuzz_import --release   # chạy sâu hơn / seed khác
```

Fuzz theo độ phủ mã (cần nightly, chạy tay): [`fuzz/README.md`](../fuzz/README.md). Khi fuzz tìm được lỗi, thêm ca hồi quy vào `fuzz_import.rs`.
