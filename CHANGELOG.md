# Nhật ký thay đổi

Định dạng theo [Keep a Changelog](https://keepachangelog.com/vi/1.1.0/), đánh phiên bản theo [SemVer](https://semver.org/lang/vi/).
Ghi chú của mục khớp với phiên bản được dùng làm nội dung Release trên GitHub và hộp thoại "Có bản mới" trong app.

## [Chưa phát hành]

## [0.1.7]

### Thêm
- **Chuyển định dạng hàng loạt**: nút "Chuyển định dạng" trên Thư viện (hoặc menu ⋮ của một cuốn) cho chọn nhiều sách, chọn định dạng đích, nội dung (bản gốc, bản dịch hay song ngữ) và thư mục lưu; chạy nền, có thanh tiến độ, nút Dừng và kết quả từng cuốn (cuốn chưa dịch được báo riêng, các cuốn khác vẫn chuyển). File trùng tên không bị ghi đè.
- **Xuất Word (.docx)**: mỗi chương là một tiêu đề (hiện trong ngăn Điều hướng của Word), mở được bằng Word, LibreOffice, Google Docs.
- **Xuất Kindle (.azw3)**: định dạng KF8 mà Kindle đọc trực tiếp, có mục lục chương. Chưa kèm hình minh họa (BookUp hiện chỉ lưu chữ). Đã kiểm bằng Calibre; chưa thử trên máy Kindle thật.
- **Gửi tới Kindle** (menu ⋮ của sách):
  - *Qua cáp USB*: BookUp tự tìm Kindle đang cắm (Windows, macOS, Linux), chuyển sách sang AZW3 rồi chép vào thư mục `documents`; gửi lại cùng sách sẽ thay bản cũ. Kindle đời 2024 trở đi kết nối kiểu MTP nên không hiện thành ổ đĩa: hãy gửi qua email.
  - *Qua email (Send to Kindle)*: nhập địa chỉ `@kindle.com`, email gửi đi và máy chủ SMTP (có sẵn Gmail, Outlook, Yahoo, iCloud); BookUp gửi EPUB đính kèm (tối đa 50 MB). Mật khẩu ứng dụng chỉ lưu trong kho mật khẩu của hệ điều hành, không bao giờ ghi vào file cài đặt. Nhớ thêm email gửi đi vào danh sách được phép của Amazon.

## [0.1.6]

### Thêm
- **Nhập trực tiếp sách Kindle MOBI, AZW và AZW3 (KF8)** không có DRM, như EPUB: hộp chọn tệp, kéo thả và "Mở bằng BookUp" đều nhận các đuôi này. BookUp lấy tên sách, tác giả, ảnh bìa và chia chương theo mục lục của sách (không có mục lục thì theo ngắt trang và tiêu đề chương); đọc được file nén PalmDOC lẫn HUFF/CDIC và file kết hợp MOBI + KF8. Ảnh minh họa trong sách chưa hiển thị (giống EPUB). Sách có DRM báo rõ "Sách có DRM, BookUp không mở được"; sách KFX (định dạng riêng của Amazon) cũng báo không mở được. File hỏng hoặc độc hại bị chặn bằng giới hạn kích thước, số bản ghi và dung lượng giải nén.
- **3 skin ngụy trang kiểu app nhắn tin: Zalo, WhatsApp, Telegram** (trong menu Ngụy trang và vòng Ctrl+Shift+D). Mỗi chương là một cuộc trò chuyện ở cột trái, mỗi đoạn văn là một tin nhắn; chuyển chương bằng chuột hoặc Tab + Enter. Chỉ mô phỏng bố cục và màu sắc gần giống, không dùng logo hay biểu tượng thật; tên cửa sổ là tên app, không chứa tên sách.

### Thay đổi
- **Ngụy trang kín hơn và giống thật hơn**: khi đang ngụy trang không còn hiện thông báo nổi của BookUp (trước đây có thể lộ ra góc màn hình). Skin nhắn tin dùng biểu tượng nét mảnh, có bộ lọc, khung nhập và tin nhắn liên tiếp gộp nhóm như app thật; Excel đếm số dòng và tổng tiền khớp với bảng; Outlook ghi ngày giờ thư nhất quán; màu ảnh đại diện đậm hơn cho chữ trắng dễ đọc.

### Sửa
- **Linux (AppImage): giọng đọc VieNeu báo "Sidecar VieNeu đã dừng đột ngột"** dù đã cài gói giọng đọc. AppImage tự đặt `PYTHONHOME`, `LD_LIBRARY_PATH`… trỏ vào bên trong gói, nên Python của gói giọng đọc không tìm thấy thư viện chuẩn và tắt ngay. BookUp giờ bỏ các giá trị đó trước khi chạy giọng đọc, OCR (Tesseract), espeak, AI cài trên máy và trình duyệt. Bản `.deb`/`.rpm` không bị lỗi này.

## [0.1.5]

### Thay đổi
- **Chờ AI không còn "xoay mãi" không rõ lý do**: dịch nhanh đoạn bôi đen, soát lỗi bằng AI (một đoạn và cả chương), nút "Thử dịch" và bảng dịch chương giờ hiện số giây đã chờ. Khi dùng AI cài trên máy (Antigravity, Claude CLI, Gemini CLI) có thêm gợi ý thời gian thường mất, và nếu việc vừa bấm phải đợi việc trước (AI cài trên máy chạy từng việc một) thì báo "Đang chờ việc trước xong".
- **Ngụy trang mặc định không còn tự chuyển toàn màn hình**: skin hiện trong cửa sổ thường (ẩn nút giả ở góc, tên cửa sổ là tên tệp giả). Muốn như cũ thì bật "Toàn màn hình khi ngụy trang" trong Cài đặt › Ngụy trang; ai đã tự bật/tắt tùy chọn này thì giữ nguyên lựa chọn.

### Sửa
- **Linux (AppImage): app sập khi phát giọng đọc mẫu lần đầu** (lỗi `WebKitWebProcess has encountered a fatal error`, gặp trên Kali và các bản phân phối mới). AppImage giờ đóng gói kèm GStreamer thay vì dùng bản của máy (khác phiên bản), và bước phát hành kiểm tra có GStreamer trong gói.

## [0.1.4]

### Giấy phép
- **Mã nguồn BookUp công khai** tại https://github.com/khanhnv2901/bookup (MIT). LAME (mã hóa MP3 khi xuất sách nói, LGPL-2.0-or-later, liên kết tĩnh) nay có thông báo và toàn văn giấy phép trong `licenses/` và trong Cài đặt › Giấy phép bên thứ ba (hiện cả khi chưa tải gói giọng đọc).
### Thêm
- **Sửa chữ trong sách**: nút bút chì ở mỗi đoạn (bản gốc, bản dịch và song ngữ) mở ô sửa có `spellcheck="true"` và `lang` đúng ngôn ngữ của đoạn để WebView gạch đỏ chữ sai; Lưu (Ctrl+Enter), Hủy (Esc), dùng được hoàn toàn bằng bàn phím. Lưu bản gốc ban đầu của đoạn để **Khôi phục bản gốc** và **Hoàn tác lần sửa gần nhất** (cũng có nút Hoàn tác ngay trên thông báo). Lệnh Tauri mới: `edit_paragraph`, `edit_paragraphs`, `undo_paragraph_edit`, `restore_paragraph_original`, `list_edits`, `translate_paragraph`; có kiểm tra chỉ số chương/đoạn.
- **Sửa văn bản gốc không làm mất ghi chú**: tô sáng/ghi chú được dời theo chữ mới (so sánh bản cũ và mới theo ký tự, vị trí UTF-16); sửa lỗi ngay trong vùng tô thì vùng tô vẫn đúng; nếu chữ được tô bị viết lại gần hết thì ghi chú vẫn được giữ và hiện "không còn khớp" (hoàn tác thì khớp lại). Dấu trang giữ nguyên chỗ; bản dịch của đoạn bị sửa được đánh dấu **cũ** (viền đứt + nút "Dịch lại đoạn này", và "Dịch chương này/Dịch cả sách" cũng dịch lại). Chi tiết ở `docs/EDITING.md`.
- **Soát lỗi bằng AI** cho một đoạn (trong ô sửa) và cho cả chương (menu ⋮): dùng AI đã cấu hình ở Cài đặt › Dịch, chỉ đề xuất sửa chính tả/lỗi OCR (không viết lại văn phong); hiện từng chỗ chữ cũ gạch / chữ mới tô để chấp nhận hay bỏ qua, hoặc chấp nhận tất cả; hủy được giữa chừng; chưa cấu hình AI (hoặc đang dùng Google Dịch) thì báo rõ. Lệnh mới: `proofread_text`, `proofread_chapter`, `cancel_proofread`.

### Sửa
- **Linux: bản AppImage 0.1.3 không mở được** (lỗi `AppRun.wrapped: syntax error`) vì lúc đóng gói nhận nhầm trang lỗi tải về. Đã đóng gói lại và thêm bước kiểm tra AppImage khi phát hành. Ai đang dùng AppImage 0.1.3 cần tải lại bản mới từ trang tải (app không mở được nên không tự cập nhật được).
- Bộ nhớ đệm âm thanh của trình phát giờ khóa theo băm cả đoạn (trước chỉ theo độ dài và 24 ký tự đầu) nên không phát nhầm bản cũ sau khi sửa chữ.

### Bảo mật
- **Sidecar giọng đọc có xác thực**: app sinh token ngẫu nhiên 256 bit mỗi lần khởi động sidecar, truyền qua biến môi trường `BOOKUP_SIDECAR_TOKEN` (không nằm trong tham số dòng lệnh). Mọi yêu cầu phải có `Authorization: Bearer <token>` (so sánh hằng thời gian), sai hoặc thiếu trả 401; yêu cầu có header `Origin` (từ trang web trong trình duyệt) hoặc `Host` lạ (DNS rebinding) bị từ chối 403. Trước đây trang web bất kỳ có thể POST lên `127.0.0.1:<cổng>` để ép tải mô hình hoặc ghi file vào `voices/custom/`. Chế độ `--fake` cũng kiểm token; chạy `voice_server.py` bằng tay giờ phải đặt `BOOKUP_SIDECAR_TOKEN` (≥ 32 ký tự).
- **Bật CSP** cho giao diện (trước đây tắt): chỉ nạp script/ảnh/âm thanh từ chính app, `bookup://` (bìa) và `blob:` (giọng đọc); chặn mọi kết nối mạng từ trang giao diện ngoài IPC. Đã kiểm trong app thật: thư viện và bìa, mở sách, nghe, cài đặt, sổ từ vựng, 6 giao diện ngụy trang và cửa sổ trang web đều không có vi phạm CSP.
- **Cửa sổ "Mở trang trong app" kiểm SSRF** như bộ tải trang: chặn localhost, mạng LAN, link-local và tên `.local`/`.internal`, cả ở link mở đầu lẫn khi trang tự chuyển hướng.
- **CSV không còn bị chèn công thức**: ô bắt đầu bằng `=`, `+`, `-`, `@`, tab hoặc xuống dòng được thêm `'` phía trước (xuất ngụy trang Excel/CSV và xuất sổ từ vựng). Tiêu đề chương ở bản ngụy trang CSV đổi từ `== … ==` (Excel báo `#NAME?`) thành `— … —`. Xuất Anki không đổi.
- **Khóa `vieneu_api_key`** (server VieNeu bên ngoài) chuyển vào kho mật khẩu hệ điều hành như các khóa khác, tự di trú khỏi `settings.json`; cũng đọc được từ biến môi trường `BOOKUP_VIENEU_API_KEY`.
- `bookup://` xử lý trên pool luồng chặn của Tauri thay vì tạo luồng mới cho mỗi bìa, và bỏ header CORS `*` không cần.
- **Chặn bom giải nén và ảnh khổng lồ (DoS)**: mỗi mục trong EPUB giải nén tối đa 64 MB, cả file tối đa 512 MB; vượt thì dừng nhập với thông báo rõ thay vì cạn RAM (trước đây sách độc có thể ngốn hàng GB). Mọi chỗ giải mã ảnh (nhập ảnh/thư mục ảnh, bìa, OCR) đặt giới hạn cạnh 20.000 px và 768 MB bộ nhớ, ảnh khai báo kích thước vô lý bị từ chối; render PDF có trần 8.192 px mỗi cạnh.
- **Chống DNS rebinding khi tải trang web**: tên miền được phân giải một lần, kiểm IP, rồi kết nối đúng các IP đã kiểm (bộ phân giải DNS riêng của reqwest, áp dụng cả mỗi bước chuyển hướng). Trước đây tên miền có thể trả IP công khai lúc kiểm rồi IP nội bộ lúc kết nối.
- **Cửa sổ "Mở trang trong app" không còn có thể đứng app khi DNS chậm**: khi trang điều hướng, luồng giao diện chỉ kiểm không cần DNS (scheme, IP, tên `.local`/`.internal`…); phần phân giải tên miền chạy nền, nếu trỏ vào mạng nội bộ thì đưa trang về `about:blank`.
- **`reveal_path` (nút "Mở thư mục") chỉ mở được thư mục thư viện hoặc file/thư mục BookUp vừa xuất** (đã chuẩn hóa đường dẫn, từ chối `"` và ký tự điều khiển, chặn thoát bằng `..`); trước đây nhận đường dẫn tùy ý.
- **Antigravity (`agy`) không chạy qua wrapper `.cmd/.bat`**: nội dung sách đi qua tham số `-p`, nên nếu `agy` chỉ có dạng `.cmd/.bat` thì dùng `agy.exe` cùng thư mục, không có thì từ chối với hướng dẫn (tránh cmd.exe diễn giải `%`, `^`, `&` trong nội dung sách).
- **Biến môi trường tắt hàng rào chỉ có hiệu lực ở bản debug/test**: `BOOKUP_WEB_ALLOW_LOCAL`, `BOOKUP_COMPONENTS_DIR` (bỏ kiểm chữ ký) và `BOOKUP_COMPONENTS_URL`; bản phát hành bỏ qua.
- **Nhập DOCX chống zip bomb**: `word/document.xml` và `docProps/core.xml` đọc có trần 64 MB như EPUB (trước đây đọc không giới hạn), `core.xml` chỉ đọc một lần; DOCX độc bị từ chối gọn thay vì cạn RAM. Các đường mở zip khác trong `crates/` đã dùng `safe` hoặc chỉ giải nén gói uv đã kiểm sha256.
- **Cửa sổ "Mở trang trong app" kiểm lại URL ngay trước khi đọc nội dung** (`capture`): trang đã chuyển sang địa chỉ nội bộ/loopback thì bị từ chối, không đọc DOM.

- Nâng `zip` 2 → 9 (sửa 6 lỗ hổng RUSTSEC liên quan `extract`, symlink, AES), `lopdf` và `pdf-extract` (RUSTSEC-2026-0187: tràn stack khi PDF lồng sâu), `rust_xlsxwriter`, và `sha2` (bản 0.11.2 đã bị yanked).

### Sửa
- **Thêm giọng (sidecar)**: chờ VieNeu nạp xong như khi đọc (sau 20 phút rảnh engine bị gỡ khỏi bộ nhớ nên trước đây báo "loading"), và trả lỗi rõ ràng, dọn file mẫu, nếu engine bị gỡ đúng lúc đang thêm thay vì văng `AttributeError`. CI kiểm thêm cú pháp `site/app.js`.

### Kiểm thử
- **Test giao diện E2E** (`tests/ui/`, Playwright + dữ liệu giả, server tĩnh cổng ngẫu nhiên): thư viện (tìm, lọc, lưới/danh sách, menu ⋮), đọc (Gốc/Dịch/Song ngữ, bong bóng chọn chữ, tô sáng, Zen/Esc, trình phát), từ vựng (lưu từ, lật thẻ, phím 1–4, ← không thoát khi ôn), 6 giao diện ngụy trang không lộ giao diện thường, cài đặt. Mọi test fail nếu có lỗi console/`pageerror`.
- **Quét trợ năng axe-core** cho Thư viện, Đọc, Từ vựng, Cài đặt ở cả 3 giao diện sáng/sepia/tối; fail khi có vi phạm serious/critical.
- **`cargo deny`** (`deny.toml`: lỗ hổng RustSec, crate yanked, giấy phép, nguồn) và **`pip-audit`** cho phụ thuộc sidecar (`sidecar/requirements.txt`, có test giữ khớp với bản ghim trong mã); chạy trong CI.
- **Test ngẫu nhiên bộ đọc file** (`proptest`, seed cố định, chạy trên stable): EPUB, DOCX, HTML, TXT/MD và ảnh hỏng không được làm panic hoặc treo. Thêm `fuzz/` (cargo-fuzz, nightly, chạy tay) cho EPUB và HTML.
- CI: job `ui-e2e` mới; `cargo deny` và `pip-audit` chạy trong job Rust (Linux). Cách chạy từng lớp: `docs/TESTING.md`.

### Sửa
- **Cập nhật chương mới**: dòng tiến độ ghi số chương thật (vd. "Đang lấy chương 66 (chương mới thứ 16)") thay cho "16/300" dễ hiểu nhầm là tải lại từ đầu; app vẫn chỉ lấy chương sau chương cuối đã có.
- **Bôi đen nhiều đoạn** giờ vẫn hiện Dịch / Nghe / Ghi chú (trước đây chỉ còn Tô sáng). Bản dịch giữ ranh giới đoạn; ghi chú gắn vào đoạn đầu, các đoạn sau chỉ tô sáng. Lưu từ vẫn chỉ cho cụm ngắn trong một đoạn.
- Menu ⋮ của thẻ sách ở cột đầu không còn tràn ra ngoài mép trái cửa sổ.
- Nghe lần đầu khi chưa có giọng đọc chỉ hiện một hộp "Cần tải giọng đọc" (trước đây hai hộp xếp chồng, phải bấm "Để sau" hai lần).
- Chữ phím tắt (`Space`) trên nút chính ở màn ôn từ vựng đạt tương phản WCAG AA ở giao diện sáng.
- Tiến độ đọc, đánh dấu trang, tô sáng và `meta.json` không còn ghi đè lẫn nhau khi lưu tiến độ và ghi nhận mở sách chạy cùng lúc (khóa theo sách trong thư viện, có test đa luồng).
- Ôn thẻ: phím ← không còn thoát khỏi màn Từ vựng khi đang ôn (Esc vẫn thoát).
- Tô sáng không bị lệch khi có chữ thêm vào nút trong đoạn (đếm vị trí cùng cách với `paraText()`).
- Tab Ghi chú: thanh lọc 4 màu vừa trên một dòng.
- Nút chấm điểm "Dễ" dùng viền xanh dương, không còn cùng tông đỏ/cam với "Quên".

### Cải thiện
- Tìm trong danh sách từ vựng có debounce 120 ms; hạn ôn và chuỗi tìm không dấu được tính một lần cho mỗi từ.
- Icon đủ cỡ: `icon.icns` cho macOS, `128x128@2x.png`, PNG 512 px và `.ico` nhiều cỡ tới 256.
- CI: job kiểm tra nhẹ `node --check` giao diện, tương phản màu (`scripts/contrast.mjs --fail`) và biên dịch thử sidecar Python.
- Thêm giấy phép MIT (`LICENSE`).

## [0.1.3]

### Mới
- **Sổ từ vựng và ôn tập** (chung cho cả thư viện, lưu ở `vocab.json` cạnh sách nên đổi chỗ thư viện là mang theo):
  - Bôi đen một từ hoặc cụm ≤ 6 từ ở văn bản gốc, bấm **Lưu từ** (hoặc phím V). Sổ lưu từ kèm câu ví dụ, bản dịch đoạn nếu đã có và tên sách; lưu lại cùng từ ở sách khác thì gộp thêm ví dụ (tối đa 5), không tạo bản thứ hai. Không có mạng vẫn lưu được, nghĩa để trống và gõ tay.
  - Nghĩa được tra **chỉ sau khi bấm Lưu từ**: Google chỉ dịch từ, còn Claude/Gemini/OpenAI/AI cài trên máy trả nghĩa theo ngữ cảnh câu cùng từ loại, phiên âm và một dòng giải thích. Bôi đen thôi vẫn không gửi gì đi.
  - **Gạch chấm các từ trong sổ** khi đọc (bật/tắt ở Aa ▾), rê chuột để xem nghĩa.
  - Màn **Từ vựng**: Ôn tập thẻ lật (Space lật, phím 1–4 chấm Quên/Khó/Nhớ/Dễ, mỗi nút ghi khoảng thời gian tới lần ôn sau, "Mở trong sách" nhảy tới đúng đoạn) và Danh sách (tìm không dấu, lọc, sửa nghĩa tại chỗ, "Đã thuộc", xóa). Nút "Từ vựng · N" ở thanh trên và thẻ "N từ cần ôn hôm nay" ở Thư viện.
  - Xuất **CSV** (mở bằng Excel) hoặc **Anki** (.txt: Anki → File → Import).
  - CLI: `bookup vocab list | due | add | export --format csv|anki`.
- **Tô sáng và ghi chú**: bôi đen chữ rồi bấm "Tô sáng" (4 màu: vàng, xanh lá, xanh dương, hồng) hoặc "Ghi chú" (Ctrl+Enter để lưu). Bấm vào chữ đã tô để đổi màu, sửa ghi chú, sao chép trích dẫn hoặc xóa; rê chuột vào chữ có ghi chú để xem. Tô được cả trên bản gốc lẫn bản dịch, không giới hạn độ dài, và vẫn đúng chỗ khi đổi Gốc/Dịch/Song ngữ. Mọi thứ lưu trong thư mục thư viện (`annotations.json`), không gửi gì lên mạng.
- Tab "Đánh dấu" ở mục lục thành **"Ghi chú"**: gộp đánh dấu trang, tô sáng và ghi chú theo chương, lọc theo "Có ghi chú" hoặc màu, bấm để nhảy tới đoạn. Nút "Xuất ghi chú (.md)" (cũng có ở menu ⋮) xuất cả ba loại.
- Ghi chú cho cả đoạn: nút 💬 ở lề trái, dưới nút đánh dấu trang.

### Nhanh hơn
- Dịch: dùng chung một kết nối HTTP cho mọi lần dịch; Claude và endpoint kiểu OpenAI (Ollama, LM Studio...) dịch 3 lô cùng lúc (thứ tự, nút Hủy và tiến độ giữ nguyên; lỗi một lô không làm mất các lô khác). Google, Gemini và AI cài trên máy vẫn 1 lô một lúc.
- PDF: mở thẳng từ file thay vì chép cả file vào RAM; OCR Tesseract chạy song song 2–3 trang.
- Sách nói: âm thanh qua IPC nhị phân (không base64), xuất MP3 mã hóa từng đoạn một nên không giữ cả chương trong RAM; sidecar giọng đọc tách khóa VieNeu/Kokoro, giới hạn luồng ONNX và tự giải phóng engine không dùng sau 20 phút.
- Bản phát hành biên dịch với `codegen-units = 1`.
- **Mở thư viện nhanh hơn nhiều khi có nhiều sách hoặc truyện dài.** Đo trên thư viện giả 100 sách (262 MB: 12 truyện web 800 chương, 8 sách lớn có bản dịch 4–7 MB), bản release: mở thư viện từ **1.724 ms → 41 ms** (trong app thật: 38 ms), dán lại link truyện đã nhập từ **478 ms → 24 ms**. Cách làm: mỗi cuốn có `meta.json` nhỏ (số chương/đoạn/từ, % bản dịch, khóa link web), tự tạo ở lần mở đầu cho sách cũ và luôn dựng lại được từ sách; các thao tác đọc/ghi sách chạy ngoài luồng giao diện, nên cửa sổ không đứng khi đọc file lớn.
- **Mở sách gọn hơn**: một lần gọi thay cho liệt kê cả thư viện + 3 lần đọc sách, và 3 cuốn gần nhất được giữ trong bộ nhớ. Phần chuyển nội dung sách lớn sang giao diện (sách 7 MB + bản dịch 4 MB ≈ 0,45 s ở bản release) vẫn còn, chưa đổi.
- **Dịch cả sách không còn tải lại toàn bộ bản dịch** mỗi 2,5 giây: app gửi riêng các đoạn vừa dịch và giao diện tự thêm vào. File bản dịch được ghi gộp (tối đa 3 giây một lần, và luôn ghi nốt khi hết chương, khi bấm Hủy hoặc khi lỗi), nên dịch truyện dài không còn ghi lại cả file sau mỗi lô. Nếu tắt máy giữa chừng chỉ mất vài giây dịch cuối.
- **Bìa sách nạp lười qua giao thức riêng** `bookup://` thay cho chuỗi base64 giữ trong bộ nhớ: thư viện nhiều sách nhẹ hơn và cuộn mượt hơn.
- **Giao diện nhẹ hơn**: thư viện hiện ngay không chờ khởi tạo phần còn lại; trình phát không còn timer chạy ngầm khi tạm dừng; thanh chọn chữ chỉ định vị một lần mỗi khung hình khi cuộn; chương dài dùng `content-visibility` và nút nghe/đánh dấu xử lý qua một listener chung; CSS ngụy trang dùng class `body.disguised` thay `:has()`; icon ngụy trang được cache.

### Đổi
- Bản dịch được làm lại mà chữ tô sáng không còn khớp thì không tô sai chỗ: mục đó ghi "không còn khớp" trong danh sách (dữ liệu vẫn còn).

### Đã sửa
- **Chọn "Antigravity CLI" để dịch không còn gửi chữ của sách lên Google Dịch.** Trước đây giá trị `agy-cli` không được nhận ra nên rơi về Google dù bạn đã chọn AI trên máy. Giờ mọi AI cài trên máy đều được nhận đúng, còn giá trị cài đặt lạ sẽ báo lỗi rõ ràng thay vì lặng lẽ dùng Google.
- **Thư viện**: menu ⋮ của sách không còn bị cắt (nhất là ở dạng danh sách) và tự mở lên trên khi sát mép dưới; chip lọc rỗng được ẩn để thanh lọc gọn một hàng; số cuốn chỉ hiện khi đang lọc/tìm; nút "Đọc" của ô link chỉ nổi bật khi có link; ký hiệu bìa bỏ qua từ nối (on, of, và, của…).
- **Đọc từ link**: ô số không còn nằm trong nút (bấm vào ô số không chạy nữa), nhãn "Lấy … chương" khớp khoảng thực sự sẽ lấy, nhãn tiếng Việt cho trợ năng, thanh tiến độ "đang xử lý" khi chưa biết tổng, xóa ô link sau khi nhập.
- **Trình phát**: điều khiển bên phải chỉ gom vào ⋮ dưới 1080px; nhãn "Hẹn giờ tắt"/"Danh sách đoạn" bấm được; popover hẹn giờ neo theo nút; thanh tua thêm Home/End/↑/↓; chữ đoạn đang đọc đạt tương phản AA; sửa nhịp hẹn giờ phút bị tăng đôi; toast và hộp nhập sách nổi lên trên thanh phát.
- **Hộp thoại Xuất**: bẫy focus, Esc, focus ban đầu; thẻ "Sách nói (MP3)" chỉ chọn, bấm "Xuất" mới chạy.
- **Chế độ tập trung**: chữ tiến độ đạt AA; ô tìm không bị thanh công cụ che; đóng menu không còn làm thanh công cụ kẹt mở.
- **Tìm trong sách**: không còn cắt dấu tổ hợp (NFD) khi tô sáng.
- **Cửa sổ "Mở trang trong app"**: nút chính ở giao diện Tối đạt tương phản AA, có viền focus.

## [0.1.2]

### Mới
- **Màn Đọc gọn hơn**: thanh công cụ một hàng (← Thư viện, ☰, tên sách, Gốc/Dịch/Song ngữ, Dịch ▾, Aa ▾, Nghe, ⋮), vẫn vừa một hàng ở cửa sổ 900px. Dịch ▾ gom ngôn ngữ đích, dịch chương/cả sách, % đã dịch và nút Hủy; Aa ▾ gom cỡ chữ, màu nền, giãn dòng, độ rộng cột.
- **Song ngữ hai cột** (cửa sổ từ 1150px): gốc bên trái, bản dịch bên phải, từng cặp đoạn thẳng hàng.
- **Tìm trong sách** (Ctrl+F): tìm cả sách, gõ không dấu vẫn ra có dấu, tô sáng chữ khớp, Enter/Shift+Enter để tới/lùi.
- **Thanh tiến độ** "Chương 3/12 · 45%", **chế độ tập trung** (phím Z), toast "Xem bản dịch / Xem song ngữ" khi dịch xong.
- **Bôi đen để dịch nhanh** (Dịch / Nghe ngay trên bong bóng) và **đánh dấu trang** (🔖 ở mỗi đoạn, danh sách ở tab "Đánh dấu", xuất .md).
- **Thư viện mới**: dải "Tiếp tục đọc" ở đầu, ô tìm (gõ không dấu, phím / hoặc Ctrl+F), lọc theo loại/ngôn ngữ/đã dịch, sắp xếp, xem lưới hoặc danh sách; thẻ sách có bìa (ảnh bìa thật nếu có) và % đã đọc chính xác.
- **Hủy nhập sách** giữa chừng (kể cả khi đang OCR); thả file khi đang đọc thì nhập chạy nền, xong có toast "Đã thêm · Mở".
- **Ngụy trang toàn màn hình**: vào skin là phóng toàn màn hình, đổi tiêu đề và icon cửa sổ cho trung tính (tắt được trong Cài đặt); vị trí đọc trong skin và ngoài trình đọc luôn đồng bộ hai chiều.

## [0.1.1]

### Mới
- **Trình phát sách nói kiểu nghe nhạc**: thanh tiến độ cả chương kéo được (thời lượng ước tính rồi chính xác dần), lùi/tới 10 giây, lùi/tới đoạn, âm lượng, hẹn giờ tắt (15/30/60 phút hoặc hết chương), danh sách đoạn kiểu playlist, phím tắt (Space, ←/→, Shift+←/→) và phím media của hệ điều hành. Vẫn phát tiếp khi sang Thư viện/Cài đặt với thanh thu gọn; nhớ tốc độ và âm lượng.
- **Nghe từng đoạn**: rê chuột vào đoạn văn hiện nút tai nghe ở góc phải, bấm là phát từ đoạn đó. Mở trình phát sẽ bắt đầu từ đoạn đang xem.
- **Đọc từ link**: dán link bài báo hoặc truyện chữ để đọc trong app (dịch, nghe, ngụy trang như sách thường). Truyện nhiều chương: lấy N chương tiếp theo hoặc cả mục lục, có Dừng và "Cập nhật chương mới". Trang chặn tải tự động thì mở trang trong app để bạn tự xem rồi lấy nội dung.
- Xuất **sách nói (MP3)** ngay trong hộp thoại "Xuất…".
- Cài đặt chia **hai cột** theo mục (Dịch, Sách nói, OCR, Thư viện & Thành phần, Ngụy trang, Giới thiệu), chữ "Đã lưu" luôn thấy.

### Đổi
- Bản dịch ở chế độ song ngữ dùng màu chữ thường (phân biệt bằng viền trái), đọc lâu đỡ mỏi mắt; hai ô chọn giọng có nhãn VI/EN.
- Màu chữ đạt chuẩn tương phản WCAG AA ở cả ba giao diện Sáng/Sepia/Tối.
- Hộp thoại dùng được hoàn toàn bằng bàn phím (Tab, Esc); phím ` không còn chặn khi đang gõ chữ (F12 vẫn luôn là phím sếp).

### Sửa
- **PDF chữ thường xuống dòng sai**: gạch đầu dòng không còn bị cắt mỗi dòng một đoạn (dòng tiếp thụt đúng chỗ chữ của mục thì nối vào mục); tiêu đề đánh số ("1. Mục tiêu", "2.1. Phạm vi") và dòng ngắn cỡ lớn là đoạn riêng; hàng của bảng giữ thứ tự trái → phải và không dính vào dòng sau; trang mục lục có chấm dẫn bị bỏ; hộp ghi chú thụt cả lề thành một đoạn; đoạn cuối trang chưa hết câu nối với đầu trang sau; trang nhiều khối mã nhỏ không còn cắt thân bài thành từng dòng.
- **PDF scan có lớp chữ OCR sẵn (Internet Archive…)**: không còn tách thành hàng trăm chương rác. Bỏ header/footer chạy (tên chương, tên sách, số trang, kể cả số La Mã và lỗi OCR vài ký tự); ghép các từ rời cùng hàng trước khi dò cột; bỏ khối chữ vô nghĩa ở bìa/tay gấp bìa; nhận mẫu "CHAPTER/PRINCIPLE/PART/CHƯƠNG/PHẦN + số" làm tiêu đề chương (gộp tên chương, sửa số La Mã sai, bỏ trang mục lục); OCR lại trang có lớp chữ quá tệ nếu có engine; hết lặp chữ cái đầu từ ("I h have", "of a all").
- Dịch cả sách không còn làm giật trang hay mất vùng chữ đang chọn.
- Skin Excel: nút thu nhỏ/phóng to/đóng giả nằm đúng góc phải.
- Hộp thoại nhiều nút không còn bị tràn/cắt nút; thẻ sách trong thư viện thẳng hàng.
- Wizard lần đầu: nút "Nghe thử" có trạng thái dừng, bỏ qua được bằng Esc, quay lại bước giọng đọc giữ đúng lựa chọn.

## [0.1.0]

Bản đầu tiên.

### Mới
- Nhập sách PDF, EPUB, DOCX, TXT/MD, HTML và ảnh; trang scan được nhận diện chữ (OCR).
- Đọc trong app (bản gốc, bản dịch hoặc song ngữ), nhớ vị trí đọc.
- Dịch sang tiếng Việt bằng Google (miễn phí), Claude hoặc API kiểu OpenAI.
- Sách nói với giọng tiếng Việt VieNeu-TTS chạy offline; xuất MP3/WAV theo chương.
- Xuất TXT, MD, HTML, EPUB và các định dạng ngụy trang; skin ngụy trang và phím sếp.
- Trình cài đặt cho Windows (cài cho người dùng hiện tại, không cần quyền quản trị), macOS và Linux.
- Tự kiểm tra và cập nhật phiên bản mới; mở file `.epub`, `.pdf`, `.docx` bằng "Mở bằng BookUp".

### Mới (bổ sung trước khi phát hành)
- **Tesseract tải bằng nút** (Windows, Linux) cùng 16 gói ngôn ngữ nhỏ (Việt, Trung, Nhật, Hàn, Nga…): không còn phải tự cài hay gõ lệnh `winget`. Chế độ "Tự chọn" đoán ngôn ngữ sách từ tên file/trang đầu và hỏi "Tải / Bỏ qua" khi thiếu gói; mục OCR trong Cài đặt làm lại (engine, ô tích ngôn ngữ, Nâng cao). macOS dùng Vision có sẵn.
- Dịch bằng **Gemini** (khóa miễn phí từ Google AI Studio), chọn model trong Cài đặt › Dịch.
- Dịch qua **Claude CLI / Antigravity CLI (agy) / Gemini CLI** đã cài sẵn trên máy (mặc định tắt, phải bật cho phép; chạy trong thư mục tạm rỗng, tắt công cụ, prompt qua stdin).
- Khóa API lưu trong **kho mật khẩu của hệ điều hành**, không còn nằm trong `settings.json`; settings cũ tự di trú. Ô khóa chỉ hiện "Đã lưu ••••1234" + Thay/Xóa; CLI có `bookup key status|set|clear` và đọc biến môi trường `BOOKUP_*_API_KEY`.
- Thông báo lỗi "nói tiếng người" (dòng chi tiết kỹ thuật chỉ có trong nút "Sao chép chi tiết"); toast không còn tràn chữ; chưa có gói phát hành hiện thành trạng thái thay vì lỗi đỏ và chỉ báo một lần.
- Giọng tiếng Anh **Kokoro** (offline, 54 giọng, nhóm Mỹ/Anh kèm điểm chất lượng); tiếng Việt vẫn dùng VieNeu.
- Giọng đọc chọn **theo ngôn ngữ** của sách/đoạn; sách song ngữ khi xuất sách nói đổi giọng theo đoạn.
- Thành phần tải thêm `voice-en-kokoro` (~190 MB), ô chọn trong wizard lần đầu, gợi ý tải đúng lúc khi bấm 🎧 ở sách tiếng Anh.
- Cài đặt › Giới thiệu › Giấy phép bên thứ ba.
- Đổi/di chuyển thư mục thư viện sang ổ khác (Cài đặt → Thư viện và bước "Thư viện" của wizard), có tiến độ; lỗi giữa chừng không mất dữ liệu.

### Đổi
- Cài đặt giọng: `tts_voice` / `tts_voice_original` thành `tts_voices` theo ngôn ngữ (tự di trú).

### Sửa
- Giọng Windows được chọn đúng theo tên (David, Zira, Mark… nghe khác nhau).
- Sửa chữ "null" hiện trong một số hộp thoại và tiêu đề "Cần tải voice-vieneu".

### Lưu ý
- Bản này chưa ký số: Windows SmartScreen và macOS Gatekeeper sẽ cảnh báo lần mở đầu. Xem hướng dẫn trên trang tải.
