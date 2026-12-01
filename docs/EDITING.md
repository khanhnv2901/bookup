# Sửa chữ trong sách và soát lỗi bằng AI

Người dùng sửa được cả **bản gốc** (lỗi OCR, lỗi khi nhập) lẫn **bản dịch**, ngay trong trình đọc.
Code: `crates/bookup-core/src/edit.rs` (tính neo), `library/edit.rs` (lưu + hệ quả), `proofread.rs` (AI),
`src-tauri/src/edit_cmds.rs` (lệnh Tauri), `ui/js/reader-edit.js` (giao diện).

## Dùng

- Rê chuột vào một đoạn (hoặc Tab tới nó): nút bút chì ở lề phải = **Sửa đoạn**. Có trên bản gốc, trên bản dịch và trong chế độ song ngữ.
- Đoạn chuyển thành ô sửa (`<textarea spellcheck="true" lang="…">`, `lang` = ngôn ngữ sách cho bản gốc, ngôn ngữ đích cho bản dịch).
  **Ctrl+Enter** hoặc nút Lưu để lưu, **Esc** hoặc nút Hủy để bỏ.
- Đang sửa dở (có thay đổi chưa lưu) thì không đổi chương / chế độ xem được (có thông báo), để không mất chữ.
- Sau khi lưu: thông báo có nút **Hoàn tác**. Trong ô sửa của đoạn đã sửa có **Hoàn tác lần sửa gần nhất** và **Khôi phục bản gốc**.
- **Soát lỗi bằng AI** (trong ô sửa): soát chữ đang gõ trong ô. **Soát lỗi chương này bằng AI…** (menu ⋮): soát cả chương, chọn từng chỗ rồi **Áp dụng**.

## Lưu trữ

`books/<id>/edits.json` — mỗi đoạn đã sửa một mục `{ layer, chapter, paragraph, original, previous, updated_at }`:

- `original`: chữ **trước lần sửa đầu tiên** (không đổi qua các lần sau) → "Khôi phục bản gốc".
- `previous`: chữ ngay trước lần sửa gần nhất → "Hoàn tác" (một bước; sau khi hoàn tác `previous = null`).
- Sửa ngược về đúng `original` thì mục bị xóa. `layer` là `orig` hoặc `trans:<lang>`.

Sửa văn bản gốc ghi vào `book.json`, sửa bản dịch ghi vào `translation.<lang>.json`; chỉ mục `meta.json` (số từ, % dịch) dựng lại.
`book.json` gốc người dùng đưa vào (`source_file`) không bị đụng tới.

## Hệ quả khi sửa văn bản gốc

| Dữ liệu | Neo thế nào | Xử lý |
|---|---|---|
| Tô sáng / ghi chú có `start`, `end`, `quote` (UTF-16, theo `layer`) | theo vị trí chữ | So bản cũ với bản mới (cắt đầu/cuối chung + LCS theo ký tự) rồi dời `start`/`end`, cập nhật `quote` theo chữ mới. Sửa lỗi ngay trong vùng tô thì vùng tô vẫn bao đúng đoạn đó. Nếu quá nửa chữ được tô bị xóa/viết lại: **mồ côi** — giữ nguyên cả ghi chú, vị trí, `quote`; tab Ghi chú hiện "không còn khớp"; hoàn tác thì khớp lại. Không bao giờ xóa. |
| Ghi chú cả đoạn (`quote` rỗng) | (chương, đoạn) | Không đổi. |
| Dấu trang | (chương, đoạn) | Không đổi vị trí. Chỉ cập nhật trích đoạn nếu nó đúng là trích đoạn của bản cũ. |
| Sổ từ vựng | câu chụp sẵn + (sách, chương, đoạn) | Không đổi (không có offset; câu ví dụ là bản chụp lúc lưu từ). |
| Bản dịch của đoạn (mọi ngôn ngữ) | (chương, đoạn) | Giữ nguyên chữ nhưng đánh dấu **cũ** (`Translation.stale`). UI viền đứt + nút "Dịch lại đoạn này"; "Dịch chương này" / "Dịch cả sách" cũng dịch lại các đoạn cũ. Đoạn chưa có bản dịch thì không cần đánh dấu. Tự sửa bản dịch tay thì bỏ dấu cũ. |
| Sách nói | đọc thẳng từ sách | Theo chữ mới. Bộ nhớ đệm audio của trình phát khóa theo băm cả đoạn nên không phát nhầm bản cũ; thời lượng ước tính tính lại khi nghe. |
| Xuất sách / xuất sách nói | đọc thẳng từ sách | Theo chữ mới. |

Sửa **bản dịch** chỉ đổi ghi chú neo ở lớp `trans:<lang>` đó; lớp gốc không bị động tới.
Mỗi đoạn một lô được kiểm tra chỉ số chương/đoạn trước khi ghi: một đoạn sai thì cả lô bị từ chối, không ghi gì.
Văn bản được chuẩn hóa thành một dòng (ngắt dòng → dấu cách, cắt hai đầu); đoạn trống bị từ chối.

## Soát lỗi bằng AI

- Dùng đúng dịch vụ đã chọn ở Cài đặt › Dịch (Claude, Gemini, OpenAI/Ollama, AI cài sẵn), cùng khóa API và đường gọi như dịch.
  **Google Dịch không soát được** (chỉ dịch): báo lỗi rõ ràng, hướng dẫn chọn dịch vụ AI. Chưa có khóa thì báo như khi dịch.
- Prompt chỉ cho sửa lỗi khách quan: chính tả, gõ nhầm, thiếu/sai dấu, lỗi OCR (rn↔m, l↔1…), khoảng trắng; **cấm viết lại văn phong**, đổi tên riêng, số, trích dẫn. Chữ sách được khai báo là dữ liệu, không phải lệnh.
- Kết quả có cấu trúc: mỗi chỗ `{ start, end, find, replace, reason }` (UTF-16). Bộ phân tích (`proofread::parse_fixes`) chấp nhận mảng/chuỗi JSON/rào ```; **bỏ** đề xuất không có `find` trong đoạn, không đổi gì, dài như viết lại cả câu, chèn xuống dòng, hoặc chồng nhau; chữ lặp được gắn theo thứ tự và ưu tiên từ nguyên vẹn.
- AI chỉ **đề xuất**. Các lệnh `proofread_text` / `proofread_chapter` không ghi gì; UI hiện diff (chữ cũ gạch, chữ mới gạch chân đậm — không chỉ dựa vào màu), người dùng chấp nhận/bỏ từng chỗ hoặc "Chấp nhận tất cả", rồi mới gọi `edit_paragraph(s)`.
- Hủy được (`cancel_proofread`, dùng chung cờ hủy với CLI AI): soát cả chương trả phần đã soát với `cancelled = true`; lỗi giữa chừng cũng không vứt phần đã có.
- Chữ của sách được gửi tới dịch vụ AI người dùng đã chọn — chỉ khi người dùng bấm nút, giống khi dịch.

## Kiểm tra chính tả (gạch đỏ)

Do WebView của hệ điều hành làm, không phải BookUp: ô sửa đặt `spellcheck="true"` và `lang` đúng ngôn ngữ của đoạn.

- **Windows (WebView2)** dùng từ điển của Windows/Edge. Máy **chưa có từ điển tiếng Việt** (Cài đặt Windows › Thời gian và ngôn ngữ › Ngôn ngữ › thêm Tiếng Việt, gói "nhập liệu") thì **không gạch đỏ gì** cho đoạn tiếng Việt — ô sửa vẫn dùng bình thường, không báo lỗi. Tiếng Anh thường có sẵn.
- macOS (WKWebView) / Linux (WebKitGTK) dùng bộ kiểm chính tả của hệ thống (Linux cần cài hunspell/enchant cho ngôn ngữ đó).
- Muốn soát chắc chắn cho mọi ngôn ngữ (kể cả khi máy không có từ điển) thì dùng nút **Soát lỗi bằng AI**.

## Giới hạn đã biết

- Dịch vụ AI trả `find` sai chỗ (vd cụm xuất hiện nhiều lần) có thể gắn nhầm lần xuất hiện; người dùng thấy diff trước khi chấp nhận.
- Hoàn tác chỉ một bước; muốn về xa hơn dùng "Khôi phục bản gốc". Hoàn tác / khôi phục bản gốc của văn bản gốc lại đánh dấu bản dịch là cũ.
- Đoạn rất dài (hàng nghìn ký tự bị sửa gần hết) không chạy LCS (quá 4 triệu ô) nên tô sáng trong đoạn đó có thể thành "mồ côi".
- Không thêm / xóa / tách / gộp đoạn (chỉ sửa chữ trong đoạn có sẵn), nên chỉ số đoạn của dấu trang, tiến độ đọc, bản dịch không bao giờ lệch.
