# Đọc từ link (Web import)

Trạng thái: đã cài đặt (xem mục 10 "Khác thiết kế ban đầu"), 2026-11-30. Liên quan: `docs/DESIGN.md` (mô hình sách, lệnh Tauri, UI thư viện).

## 1. Mục tiêu

Người dùng dán một đường link (bài báo, chương truyện chữ, bài blog), BookUp lấy phần nội dung chính và cho đọc ngay trong app, với đầy đủ tính năng sẵn có: dịch, nghe, song ngữ, ngụy trang, xuất file.

Có hai loại:

- **Bài đơn** (tin tức, blog): một trang thành một cuốn có một chương.
- **Truyện nhiều chương** (web novel): từ link một chương (hoặc trang mục lục), app tìm chuỗi chương và gom thành một cuốn, mỗi chương web là một chương sách. Sau này có thể "Cập nhật chương mới".

Không làm trong v1:

- Ảnh trong bài.
- Đăng nhập.
- Nội dung sau tường phí.
- Theo dõi RSS.
- Truyện tranh.

## 2. Nguyên tắc (bắt buộc)

- **Như chế độ đọc của trình duyệt.** App chỉ lấy trang mà người dùng tự đưa link, để đọc cá nhân. UI không có danh sách trang truyện dựng sẵn, không có chức năng chia sẻ hay đăng lại nội dung.
- **Không vượt rào:**
  - Không giải hay lách CAPTCHA, Cloudflare challenge hay cơ chế chống bot.
  - Không lách tường phí.
  - Không đọc cookie từ trình duyệt của người dùng.
  - Gặp trang chặn thì chuyển sang chế độ "mở trang trong app" (mục 6): chính người dùng xem trang và tự qua bước kiểm tra nếu có.
- **Lịch sự với máy chủ:**
  - User-Agent trung thực: `BookUp/<version> (+https://github.com/khanhnv2901/bookup-release)`.
  - Mỗi lần chỉ một request tới cùng một host.
  - Khi lấy nhiều chương: nghỉ 1,5 s ± 0,5 s giữa các request; tôn trọng `Retry-After` và mã 429/503 (lùi dần, tối đa 3 lần).
  - Khi lấy chuỗi chương: đọc `robots.txt`; đường dẫn bị cấm thì dừng và báo người dùng. Trang đơn người dùng tự dán thì không cần.
  - Giới hạn mỗi lần lấy: mặc định 300 chương, tối đa 2000; luôn có nút Dừng.
- **An toàn mạng:**
  - Chỉ chấp nhận `http`/`https`.
  - Phản hồi tối đa 10 MB, timeout 20 s, tối đa 5 lần chuyển hướng.
  - Chặn địa chỉ loopback/mạng nội bộ, trừ khi bật biến dev `BOOKUP_WEB_ALLOW_LOCAL=1`, dùng cho test với server cục bộ.
- Nội dung lấy về là dữ liệu không tin cậy: chỉ giữ chữ, không lưu hay chạy HTML/JS của trang.

## 3. Kiến trúc (Rust, `crates/bookup-core/src/web/`)

| File | Việc |
|---|---|
| `fetch.rs` | HTTP (dùng `reqwest` sẵn có), UA, giới hạn, giải mã charset (header → `<meta charset>` → đoán; dùng `encoding_rs`), robots.txt (cache theo host), rate limit theo host |
| `extract.rs` | Trích nội dung chính: bộ chuyển riêng của trang nếu có (mục 4), không thì bộ trích chung bằng crate `dom_smoothie` (bản Readability.js, MIT), cuối cùng chuyển thành danh sách đoạn sạch |
| `clean.rs` | Làm sạch đoạn: bỏ dòng quảng cáo/watermark hay gặp ("Bạn đang đọc truyện tại…", "Nguồn: …", "Chương trước/Chương sau", "Báo lỗi chương", "Theo dõi … trên Facebook"), bỏ đoạn trùng lặp, chuẩn hoá khoảng trắng; tái dùng `crate::text` khi được |
| `chain.rs` | Tìm link chương sau, mục lục, tên chương; lấy chuỗi chương có tiến độ, hủy, chạy tiếp |
| `sites/*.toml` + `sites.rs` | Bộ chuyển cho từng trang, nhúng bằng `include_str!` |
| `mod.rs` | API công khai (mục 5) |

### 3.1 Bộ trích chung

1. Lấy metadata:
   - Tiêu đề: `og:title` → `<h1>` → `<title>`, bỏ đuôi " - Tên trang".
   - Tác giả: `meta[name=author]` hoặc `article:author` hoặc JSON-LD `author.name`.
   - Ngày: `article:published_time` hoặc JSON-LD `datePublished`.
   - Tên trang: `og:site_name`.
   - Ngôn ngữ: `<html lang>`, nếu không có thì dùng `text::detect_book_lang`.
2. Gọi `dom_smoothie` lấy phần thân bài.
3. Chuyển phần thân thành đoạn:
   - Mỗi `<p>`, `<li>`, `<blockquote>`, `<h2-h4>` là một đoạn; tiêu đề phụ để dạng đoạn ngắn riêng.
   - `<br><br>` cũng tách đoạn, vì nhiều trang truyện viết cả chương trong một `<div>` ngăn bằng `<br>`.
4. Dưới 3 đoạn hoặc dưới 300 ký tự thì coi như **trích thất bại** và đề nghị mở trang trong app (mục 6).

### 3.2 Tìm chương sau và mục lục

Thứ tự ưu tiên tìm link chương sau:

1. Bộ chuyển riêng của trang.
2. `<link rel="next">` hoặc `<a rel="next">`.
3. Thẻ `<a>` có chữ hoặc `title`/`aria-label` khớp (không phân biệt hoa thường, bỏ dấu cách thừa): `chương sau`, `chương tiếp`, `tiếp theo`, `next chapter`, `next`, `→`, `»`, hoặc `id`/`class` chứa `next`.

Link chương sau chỉ được chấp nhận khi:

- Cùng host với chương hiện tại.
- Chưa lấy trước đó (tránh vòng lặp).
- Không phải trang mục lục hay trang chủ.

Tên chương: `<h1>`/`<h2>` gần thân bài. Nếu không có, dùng `Chương N`.

Mục lục: nếu link người dùng dán là trang truyện hoặc mục lục (bộ chuyển nhận ra, hoặc trang có ≥ 10 link cùng mẫu đường dẫn `chuong-\d+` / `chapter-\d+`), lấy danh sách link chương theo thứ tự. Mục lục chia trang thì đi theo phân trang của mục lục.

### 3.3 Bộ chuyển riêng (sites/*.toml)

```toml
name = "truyenfull"
hosts = ["truyenfull.vn", "truyenfull.io", "truyenfull.com"]   # khớp cả tên miền con
content = "#chapter-c"            # bộ chọn CSS thân chương
chapter_title = ".chapter-title"
book_title = ".truyen-title"
author = "a[itemprop=author]"
next = "#next_chap"
toc_links = "#list-chapter .list-chapter a"
toc_next_page = ".pagination li.active + li a"
remove = [".ads-responsive", "div[style*='font-size: 0']"]
```

Bộ chuyển v1:

- **Truyện chữ:**
  - truyenfull
  - Royal Road
  - ScribbleHub
  - AO3: chương nằm trong `#chapters .userstuff`. Nếu trang có link tải EPUB chính thức (`/downloads/…epub`), ưu tiên tải EPUB rồi nhập bằng bộ đọc EPUB sẵn có.
  - Project Gutenberg: link EPUB `…/ebooks/N.epub3.images`, nhập bằng EPUB.
- **Báo:**
  - VnExpress (`.fck_detail`, `h1.title-detail`)
  - Dân trí
  - Tuổi Trẻ
  - Thanh Niên
  - VietNamNet
  - Báo Mới: trang tổng hợp, đi theo link tới báo gốc.

Bộ trích chung đã đủ cho báo, nên bộ chuyển của báo chỉ để có tiêu đề và sapo chuẩn hơn. Mỗi bộ chuyển phải có file HTML mẫu thu gọn trong test (mục 8).

Selector sai (trang đổi giao diện) → tự quay về bộ trích chung, không báo lỗi.

## 4. Mô hình dữ liệu

`Book` thêm trường tùy chọn, tương thích ngược (`#[serde(default)]`, sách cũ không có):

```rust
pub struct WebSource {
    pub url: String,              // link người dùng dán (đã chuẩn hoá)
    pub kind: String,             // "article" | "serial"
    pub site: Option<String>,     // og:site_name hoặc host
    pub chapter_urls: Vec<String>,// URL của từng chương, cùng thứ tự `chapters`
    pub next_url: Option<String>, // link chương sau chưa lấy (để "Cập nhật chương mới")
    pub toc_url: Option<String>,
    pub fetched_at: String,
}
// Book: #[serde(default)] pub web: Option<WebSource>
```

Các trường còn lại của sách:

- `format = "web"`, `source_file = url`.
- `id` theo slug tiêu đề như hiện tại.
- Dán lại cùng một URL đã có trong thư viện → mở cuốn đó, không tạo bản trùng.

Thêm chương mới vào cuối `chapters`. Bản dịch tự khớp nhờ `Translation::fit_to`.

## 5. API

Core (`web::`), chạy trong `spawn_blocking` hoặc async giống `translate.rs`:

- `preview(url) -> WebPreview { kind, title, site, author, lang, first_chapter_title, paragraphs_preview (5 đoạn đầu), has_next, toc_count: Option<usize>, blocked: Option<String> }`
- `import(url, opts: { mode: Single | Chain { max } | Toc { from, to } }, progress, cancel) -> Book`
- `update(book, max, progress, cancel) -> Book` lấy tiếp từ `next_url`, hoặc mục lục nếu có chương mới.

Tauri (`src-tauri/src/commands.rs`):

- `web_preview(url)`
- `web_import(url, mode, max?)`: sự kiện tiến độ dùng chung `import-progress`, `stage: "web"`, message dạng "Đang lấy chương 12/300: …".
- `web_update(id, max?)`
- `web_cancel()`

Lưu sách và trả `BookMeta` như `import_book`.

CLI: `bookup import-url <url> [--chain N | --toc]`, có thêm `--library` như các lệnh khác.

Lỗi trả về tiếng Việt, dễ hiểu:

- "Trang yêu cầu xác minh bạn không phải robot. Bấm 'Mở trang trong app' để tự xem."
- "Trang không cho phép tải tự động (robots.txt)."
- "Không tìm thấy nội dung chính."
- "Hết thời gian chờ."

## 6. Mở trang trong app (dự phòng)

Dùng khi:

- Trích thất bại.
- Bị chặn (403/503 kèm dấu hiệu challenge).
- Nội dung nạp bằng JavaScript.

Cách làm:

- Mở một cửa sổ `WebviewWindow` riêng tới URL đó. Cửa sổ có thanh trên cùng của BookUp gồm nút **"Lấy nội dung trang này"** và **"Đóng"**.
- Người dùng tự cuộn, tự qua bước kiểm tra nếu có. App không tự động bấm hay giải gì.
- Khi người dùng bấm "Lấy nội dung trang này", app đọc `document.documentElement.outerHTML` của trang đang hiển thị rồi đưa vào cùng bộ trích ở mục 3.
- Với truyện nhiều chương, sau khi lấy xong chương đầu, app đề nghị thử lại đường tải thường cho các chương sau. Nếu vẫn bị chặn, người dùng bấm "Chương sau" trong cửa sổ rồi "Lấy tiếp" từng chương. Không tự điều khiển cửa sổ để lấy hàng loạt.
- **An toàn (đã chọn phương án `eval` có callback, không mở lệnh nào cho trang từ xa):**
  - Trang từ xa **không có capability nào**; Tauri từ chối mọi lệnh của app từ nguồn từ xa. Đã kiểm trên bản chạy thật: trang thử gọi `list_books`, `web_capture`, `get_settings`… đều bị từ chối (`not allowed. Plugin not found`).
  - Phía Rust đọc DOM bằng `Webview::eval_with_callback("document.documentElement.outerHTML")`; kết quả trả thẳng về Rust, không đi qua IPC của trang, nên trang không có đường nào để tự gọi lệnh nhập sách.
  - Lệnh `web_capture` và `web_window_close` chỉ nhận từ webview `web-bar` (thanh của BookUp); `web_open_window`, `web_window_hide` chỉ nhận từ cửa sổ chính. Cả ba có kiểm tra nhãn webview trong code, ngoài ACL.
  - Trang chỉ được điều hướng http/https (`on_navigation`).
  - Cửa sổ gồm hai webview (`web-bar` cục bộ + `web-page` từ xa) nên cần feature `unstable` của Tauri (đa webview).
  - HTML nhận về giới hạn 10 MB và coi là dữ liệu không tin cậy: chỉ giữ chữ.
  - `withGlobalTauri` vẫn bật toàn app (UI chính cần); đối tượng `__TAURI__` có mặt trong trang từ xa nhưng không có quyền gì, như đã kiểm ở trên.
  - Trang web trong cửa sổ này dùng chung thư mục dữ liệu WebView với app (cookie của trang nằm trong hồ sơ của BookUp, không phải của trình duyệt người dùng).

## 7. UI (`ui/js/library.js`, `ui/css/app.css`)

### Ô dán link

Ở màn Thư viện, cạnh nút nhập file: một ô "Dán link bài báo hoặc truyện…" và nút **Đọc**. Ngoài ra, khi đang ở Thư viện và người dùng nhấn Ctrl+V mà clipboard là URL, tự điền vào ô đó. Không tự đọc clipboard khi chưa nhấn Ctrl+V.

### Hộp xem trước

Hiện sau khi gọi `web_preview`:

- Tên trang, tiêu đề, tác giả, 5 đoạn đầu.
- **Bài đơn:** nút **Đọc ngay**, lưu vào thư viện rồi mở.
- **Truyện:**
  - Nút **Đọc chương này**.
  - Nút **Lấy N chương tiếp**, N mặc định 50, có ô số.
  - Nếu có mục lục, nút **Lấy cả truyện (M chương)**, kèm chọn khoảng từ–đến.
- Thanh tiến độ, nút **Dừng**. Dừng giữa chừng thì giữ các chương đã lấy.
- Bị chặn hoặc trích thất bại: hiện lý do và nút **Mở trang trong app**.

### Thẻ sách web trong thư viện

- Biểu tượng 🌐 và tên trang.
- Truyện có thêm nút **Cập nhật chương mới** (gọi `web_update`).
- Trong trình đọc, cuối chương cuối có nút "Lấy chương tiếp" nếu `next_url` còn.

### Ngụy trang

Khi đang ngụy trang, hộp xem trước và cửa sổ web vẫn theo quy tắc boss key hiện có: boss key ẩn cửa sổ web.

## 8. Kiểm thử

- **Unit test không cần mạng:**
  - HTML mẫu thu gọn trong `crates/bookup-core/src/web/fixtures/`. Mỗi bộ chuyển một file; thêm một bài báo dạng chung và một trang truyện chỉ ngăn bằng `<br>`.
  - Kiểm: tiêu đề, số đoạn, không còn watermark, link chương sau, mục lục.
  - Fixture chỉ chứa đoạn văn ngắn tự viết hoặc văn bản đã hết bản quyền, không chép nguyên chương truyện có bản quyền.
- **Test chuỗi chương** chạy một server HTTP cục bộ trong test (bật `BOOKUP_WEB_ALLOW_LOCAL`). Kiểm:
  - Rate limit.
  - robots.txt.
  - Không lặp vòng.
  - Hủy giữa chừng.
  - Phản hồi 429 kèm Retry-After.
- **Test charset:** trang `windows-1258`/`utf-8` không khai báo.
- **Test mạng thật** đánh dấu `#[ignore]`: mỗi bộ chuyển một URL công khai, để chạy tay.
- Chạy tay trong app: một bài VnExpress, một chương Royal Road (lấy 5 chương), một trang Gutenberg. Chụp màn hình hộp xem trước.

## 9. Ngoài phạm vi / sau này

- Theo dõi RSS, thông báo chương mới.
- Ảnh minh hoạ trong bài.
- Tiện ích trình duyệt "Gửi tới BookUp".
- Đồng bộ tiến độ với trang gốc.

## 10. Khác thiết kế ban đầu (khi cài đặt, 2026-11-30)

- **Mở trang trong app**: không dùng lệnh `web_capture` gọi từ trang; dùng `eval_with_callback` (mục 6). Lệnh mới: `web_open_window`, `web_capture` (từ thanh), `web_window_close`, `web_window_hide` (boss key).
- **Bất đồng bộ**: lõi `web::` chạy `async` (reqwest) thay vì `spawn_blocking`; hủy bằng `Arc<AtomicBool>` đặt trong `Fetcher`, kiểm cả khi đang chờ giãn cách / `Retry-After`.
- **Retry-After**: nếu máy chủ bảo chờ lâu hơn 30 s (vd bảo trì 6 giờ) thì không chờ mà báo lỗi ngay; ngắn hơn thì chờ rồi thử lại, tối đa 3 lần.
- **Loại sách**: ngoài `article` / `serial` có thêm `book` (nhập qua EPUB, không cập nhật được). Gutenberg ưu tiên EPUB `noimages` (nhỏ hơn nhiều, BookUp chỉ giữ chữ); giới hạn tải EPUB 60 MB.
- **Hộp xem trước**: "Lấy N chương tiếp" nghĩa là N chương tính từ chương này (gồm chương này). Link đã có trong thư viện thì hộp xem trước báo "đã có" kèm nút Mở sách; `web_import` trả cuốn cũ thay vì nhập lại.
- **Mục lục khi xem trước**: chỉ đọc tối đa 3 trang mục lục để đếm (hiện "120+ chương" nếu còn); lúc nhập mới đọc hết.
- **Chỉ một tác vụ web mỗi lúc** (`web_busy`); xem trước cũng tính.
- **Chương sau chung (không có bộ chuyển)**: ngoài điều kiện ở mục 3.2, link phải có đường dẫn "cùng hình dáng" (số được che, đoạn cuối được khác) để tránh nhầm "Next" của trang báo.
- **Cập nhật chương mới**: có `toc_url` thì so mục lục với `chapter_urls`; không thì đi tiếp từ `next_url`, hết thì mở lại chương cuối để xem có "chương sau" mới không. Thẻ sách chỉ hiện nút cho truyện nhiều chương.
- **Chưa làm**: nút "Lấy chương tiếp" ở cuối chương cuối trong trình đọc (`ui/js/reader.js` đang do phiên khác sửa) — hiện dùng nút "Cập nhật chương mới" trên thẻ sách. Bộ chuyển cho Royal Road, Scribble Hub, truyenfull, AO3, các báo chỉ kiểm bằng HTML mẫu tự viết (xem dưới); một số trang chặn tải tự động (Royal Road, Scribble Hub trả challenge/403) nên selector chưa kiểm với trang thật — nếu sai, bộ trích chung tự thay thế.
