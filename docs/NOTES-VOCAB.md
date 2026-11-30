# Highlight, ghi chú và sổ từ vựng

Ưu tiên số 1 sau định vị *"BookUp: đọc mọi cuốn sách ngoại văn bằng tiếng Việt, bằng mắt hoặc bằng tai"* (chốt 2026-11-30).
Người dùng chính: người Việt đọc sách tiếng Anh khi chưa đủ trình. Đọc sách thật, gặp từ lạ, bôi đen, lưu nghĩa kèm câu ví dụ, rồi ôn lại. BookUp trở thành công cụ học tiếng Anh bằng sách.

Chia làm hai phần độc lập, giao cho hai session:

- **Phần A (S22): highlight và ghi chú**, mở rộng đánh dấu trang hiện có.
- **Phần B (S23): sổ từ vựng và ôn tập.**

## 0. Nguyên tắc chung

1. **Không tự gửi gì lên mạng.**
   - Bôi đen, tô sáng hay ghi chú đều chạy offline.
   - Chỉ khi người dùng bấm "Lưu từ" và dịch vụ dịch là online thì mới gọi mạng (giống "Dịch" ở bong bóng hiện tại).
   - Không có mạng thì vẫn lưu được từ, nghĩa để trống, người dùng tự gõ.
2. **Dữ liệu là của người dùng.**
   - Lưu bằng JSON đọc được, ghi atomic, nằm trong thư mục thư viện. Đổi chỗ thư viện thì dữ liệu đi theo.
   - Xuất được ra Markdown, CSV và Anki.
3. **Tương thích ngược.**
   - Mọi trường mới dùng `#[serde(default)]`.
   - `bookmarks.json` cũ vẫn đọc được và vẫn hiện.
4. **Không đụng skin ngụy trang**, ngoài việc không làm hỏng chúng. Trong skin không hiện tô sáng và không hiện bong bóng, giữ nguyên hành vi hiện tại.
5. Chuỗi hiển thị bằng tiếng Việt. Phím tắt không chặn khi đang gõ chữ (dùng `isTyping`).

---

## Phần A — Highlight và ghi chú (S22)

### A1. Mô hình dữ liệu (`model.rs`)

```rust
/// Một tô sáng / ghi chú, lưu ở `books/<id>/annotations.json`.
pub struct Annotation {
    pub id: String,            // ngẫu nhiên, [a-z0-9]{12}
    pub chapter: usize,
    pub paragraph: usize,
    pub layer: String,         // "orig" | "trans:<lang>" — tô trên văn bản gốc hay bản dịch
    pub start: usize,          // vị trí trong đoạn, tính theo UTF-16 code unit (khớp JS); lõi không diễn giải
    pub end: usize,
    pub quote: String,         // chính đoạn chữ đã tô (để neo lại khi lệch vị trí, và để xuất)
    pub color: String,         // "yellow" | "green" | "blue" | "pink"
    pub note: String,          // trống = chỉ tô sáng
    pub created_at: String,
    pub updated_at: String,
}
```

- Ghi chú cho **cả đoạn** (không tô chữ nào): `start = end = 0`, `quote = ""`.
- **Neo lại.** Khi vẽ, nếu `text.slice(start, end) !== quote` (ví dụ bản dịch được làm lại), UI tìm `quote` trong đoạn:
  - Thấy đúng một chỗ: dùng vị trí đó.
  - Không thấy: không tô trong văn bản, chỉ hiện trong danh sách với nhãn "không còn khớp".
- **Đánh dấu trang giữ nguyên** `bookmarks.json`. Không di trú.

### A2. Lõi (`library.rs`)

Các hàm mới:

- `load_annotations(id) -> Vec<Annotation>`: sắp theo (chapter, paragraph, start).
- `upsert_annotation(id, Annotation) -> Result<Annotation>`:
  - `id` rỗng thì tạo mới; có `id` thì sửa.
  - Kiểm tra `start <= end`, `color` hợp lệ, `note` tối đa 10 000 ký tự.
- `delete_annotation(id, ann_id)`. Hết annotation thì xóa file (giống bookmarks).
- `notes_markdown(&Book) -> String` thay `bookmarks_markdown`. Xuất gộp, theo chương:
  - `## <tên chương>`
  - Đánh dấu trang: `- 🔖 <snippet>`
  - Tô sáng: `> <quote>` kèm ghi chú bên dưới nếu có.
  - Giữ tên lệnh xuất cũ hoặc thêm lệnh mới, tùy S22. Nút trong UI ghi "Xuất ghi chú (.md)".
- Xóa hoặc di chuyển sách mang theo `annotations.json`. Mở rộng test `delete_and_move_carry_cover_and_bookmarks`.

Tauri: `list_annotations`, `save_annotation`, `delete_annotation`, `export_notes`. Thêm vào `mock.js`.

### A3. Giao diện

**Bong bóng bôi đen** (`reader-select.js`). Hàng nút mới: `Dịch · Nghe · Tô sáng ▾ · Ghi chú`.

- **Tô sáng**: bấm là tô màu gần nhất đã dùng. Mũi tên ▾ mở 4 chấm màu.
- **Ghi chú**: mở ô nhập ngay trong bong bóng (textarea, Ctrl+Enter lưu, Esc hủy). Lưu thì đồng thời tô sáng.
- Giới hạn chọn: bỏ trần 300 ký tự **cho Tô sáng / Ghi chú** (vẫn giữ 300 cho Dịch/Nghe).
  - Vùng chọn phải nằm trong **một đoạn**. Chọn vắt qua nhiều đoạn thì chỉ hiện Tô sáng, cắt thành nhiều annotation, mỗi đoạn một cái.
- Vị trí tính trên `textContent` của phần chữ trong `.para` (bỏ qua nút 🔖, nút tai nghe…). Viết một hàm `offsetsIn(paraTextEl, range)` dùng chung và có test thủ công trong mock.

**Hiển thị trong trình đọc.**

- Bọc `<mark class="hl hl-yellow" data-ann="<id>">` khi render đoạn. Tô sáng chồng nhau thì cái sau thắng.
- Đoạn có ghi chú hiện một chấm nhỏ ở lề (cạnh 🔖). Rê vào `mark` có ghi chú thì hiện tooltip nội dung ghi chú.
- Bấm vào `mark` thì mở bong bóng nhỏ: đổi màu · Sửa ghi chú · Xóa · Sao chép trích dẫn.
- Màu tô phải đọc được ở cả Sáng/Sepia/Tối: thêm token `--hl-yellow`… vào `app.css` và cập nhật bảng tương phản trong DESIGN.md. Chữ trên nền tô đạt AA, chạy script contrast.
- Chế độ song ngữ: tô theo `layer`, nên tô bản gốc chỉ hiện ở cột gốc.
- Tìm trong sách (Ctrl+F) vẫn tô kết quả đè lên highlight mà không phá `mark` của nhau.

**Mục lục ☰.** Tab "Đánh dấu" đổi thành **"Ghi chú"**.

- Liệt kê theo chương: đánh dấu trang, tô sáng, ghi chú. Lọc: Tất cả / Có ghi chú / theo màu.
- Bấm một mục thì cuộn tới đoạn và nháy sáng chỗ đó.

**Menu ⋮ của sách**: thêm "Xuất ghi chú (.md)".

### A4. Hoàn thành khi

- [ ] Tô sáng 4 màu, ghi chú, sửa, xóa; giữ nguyên sau khi đóng/mở app; đúng vị trí sau khi đổi Gốc/Dịch/Song ngữ.
- [ ] Bản dịch làm lại thì tô sáng trên bản dịch được neo lại hoặc báo "không còn khớp", không crash, không tô sai chỗ.
- [ ] Bàn phím: chọn chữ bằng Shift+mũi tên rồi bong bóng dùng được bằng Tab; Esc đóng.
- [ ] Test lõi: upsert/sửa/xóa, file trống thì xóa, xóa/di chuyển sách mang theo, Markdown xuất đúng thứ tự.
- [ ] Clippy `-D warnings`, `cargo test`, `node --check`, contrast script đều qua. Kiểm tra trên mock (port 5179) cả 3 giao diện. Có ảnh chụp trong PR.
- [ ] CHANGELOG mục "Chưa phát hành", DESIGN.md mục lưu trữ và giao diện.

---

## Phần B — Sổ từ vựng và ôn tập (S23)

### B1. Mô hình dữ liệu

Sổ từ là **chung cho cả thư viện** (một từ gặp ở nhiều sách), lưu ở `<root>/vocab.json`.

```rust
pub struct VocabEntry {
    pub id: String,
    pub term: String,          // như người dùng bôi đen, đã trim; so trùng theo (lang, term.to_lowercase())
    pub lang: String,          // ngôn ngữ của từ, "en"
    pub meaning: String,       // nghĩa ngắn bằng ngôn ngữ đích, ví dụ "kiên cường"
    pub detail: String,        // tùy chọn: từ loại, phiên âm, giải thích trong ngữ cảnh (chỉ khi dùng LLM)
    pub examples: Vec<VocabExample>,  // mỗi lần gặp lại trong sách khác thì thêm ví dụ, tối đa 5
    pub created_at: String,
    // ôn tập (SM-2 rút gọn)
    pub due: String,           // RFC 3339; mới lưu = ngay bây giờ
    pub interval_days: f32,    // 0 lúc mới
    pub ease: f32,             // 2.5
    pub reps: u32,
    pub lapses: u32,
    pub suspended: bool,       // "Đã thuộc, không ôn nữa"
}
pub struct VocabExample {
    pub sentence: String,      // câu chứa từ (cắt theo dấu câu quanh vùng chọn, tối đa ~300 ký tự)
    pub translation: String,   // bản dịch câu nếu đã có sẵn trong bản dịch của sách (đoạn tương ứng), không gọi mạng thêm
    pub book_id: String, pub book_title: String, pub chapter: usize, pub paragraph: usize,
}
```

- **Lịch ôn**, nhấn 4 mức: Quên / Khó / Nhớ / Dễ.
  - Quên: `interval = 0`, ôn lại sau 10 phút, `lapses += 1`, `ease -= 0.2`.
  - Khó: `interval = max(1, interval * 1.2)`, `ease -= 0.15`.
  - Nhớ: `interval = interval == 0 ? 1 : interval * ease`.
  - Dễ: `interval = (interval == 0 ? 3 : interval * ease * 1.3)`, `ease += 0.15`.
  - `ease` kẹp trong [1.3, 3.0].
  - Viết thành hàm thuần `schedule(entry, grade, now)` trong lõi, có unit test.

### B2. Lõi

- Module mới `vocab.rs`:
  - `load_vocab`.
  - `add_or_merge(entry)`: trùng từ thì gộp ví dụ, không tạo bản thứ hai, giữ nghĩa cũ nếu nghĩa mới rỗng.
  - `update(entry)`, `delete(id)`.
  - `due(now) -> Vec<VocabEntry>`.
  - `review(id, grade, now)`.
  - `stats()`: tổng, đến hạn hôm nay, đã thuộc (`interval >= 21`).
- **Tra nghĩa**: `lookup(term, sentence, from, to)`.
  - Dịch vụ là **LLM** (Claude, Gemini, OpenAI, CLI):
    - Một lời gọi, prompt yêu cầu JSON `{meaning, detail}`.
    - `meaning` là nghĩa **theo ngữ cảnh câu**, ≤ 8 từ.
    - `detail` gồm từ loại, phiên âm IPA nếu là tiếng Anh, một dòng giải thích.
    - Parse hỏng thì lấy cả chuỗi làm `meaning`.
  - Dịch vụ là **Google**: `meaning = translate(term)`, `detail` trống.
  - Fake provider cho test.
- **Xuất**:
  - `vocab_csv()`: term, meaning, detail, câu ví dụ, sách.
  - `vocab_anki_tsv()`:
    - Mặt trước: từ + câu ví dụ, từ được bôi đậm `<b>`.
    - Mặt sau: nghĩa + detail + bản dịch câu.
    - Dòng đầu `#separator:tab` và `#html:true`.
- **Tauri**: `vocab_list`, `vocab_add`, `vocab_update`, `vocab_delete`, `vocab_due`, `vocab_review`, `vocab_stats`, `vocab_lookup`, `vocab_export(format)`. Thêm vào `mock.js`.
- **CLI** (để test lõi): `bookup vocab list|due|export --format csv|anki`.
- Di chuyển thư viện thì mang theo `vocab.json`.

### B3. Giao diện

**Bong bóng bôi đen.**

- Khi vùng chọn ≤ 6 từ và nằm ở **văn bản gốc** (không phải bản dịch), thêm nút **"Lưu từ"** (icon sổ).
- Bấm thì:
  1. Lưu ngay với nghĩa trống.
  2. Nếu dịch vụ dịch đã cấu hình thì gọi `vocab_lookup` và cập nhật nghĩa vào bong bóng.
  3. Bong bóng hiện: từ, nghĩa (sửa được tại chỗ), detail. Nút: Nghe (TTS từ), Xong.
- Từ đã có trong sổ thì nút thành **"Trong sổ ✓"**. Bấm để xem nghĩa đã lưu, không gọi mạng.
- Câu ví dụ:
  - Lấy từ đoạn chứa vùng chọn, cắt theo dấu câu.
  - Bản dịch câu lấy từ bản dịch đoạn đã có (cả đoạn, chấp nhận không khớp từng câu). Chưa dịch thì để trống.

**Gạch chân từ đã lưu trong khi đọc.**

- Tùy chọn trong Aa ▾: "Gạch chân từ trong sổ", mặc định **bật**.
- Gạch chấm dưới các từ trong sổ ở văn bản gốc, cùng ngôn ngữ, khớp nguyên từ, không phân biệt hoa thường. Rê chuột thì hiện nghĩa.
- Làm sau cùng và phải nhẹ:
  - Dựng regex một lần cho mỗi lần sổ đổi.
  - Chỉ áp cho các đoạn đang render.
  - Không làm chậm cuộn với sổ 2 000 từ (đo trên mock).

**Màn "Từ vựng"** (view mới `vocab`, file `ui/js/vocab.js`).

- **Vào màn**:
  - Nút ở topbar cạnh Cài đặt: "Từ vựng" kèm số từ đến hạn, ví dụ `Từ vựng · 12`.
  - Trên Thư viện có thẻ nhỏ "12 từ cần ôn hôm nay · Ôn ngay", chỉ hiện khi có từ đến hạn.
- **Tab Ôn tập** (thẻ lật):
  - Mặt trước: từ to, nút nghe, câu ví dụ với từ được tô.
  - Lật bằng Space hoặc bấm.
  - Mặt sau: nghĩa, detail, bản dịch câu, tên sách và nút "Mở trong sách" (cuộn tới đoạn).
  - 4 nút Quên / Khó / Nhớ / Dễ, phím 1–4, mỗi nút ghi khoảng thời gian tới lần ôn sau ("10 phút", "1 ngày", "4 ngày"…).
  - Hết thẻ thì hiện "Xong hôm nay" kèm số từ đã ôn.
- **Tab Danh sách**:
  - Tìm (bỏ dấu), lọc theo sách / đến hạn / đã thuộc, sắp theo mới nhất / A–Z.
  - Sửa nghĩa tại chỗ, xóa, "Đã thuộc" (suspend).
  - Nút **Xuất ▾**: CSV / Anki (.txt). Ghi chú nhỏ: "Mở Anki → File → Import".
- Thoát bằng Esc hoặc ← quay lại màn trước. Dùng được hoàn toàn bằng bàn phím. Nghe dùng TTS sẵn có với giọng theo ngôn ngữ của từ.

### B4. Hoàn thành khi

- [ ] Lưu từ khi offline (nghĩa trống, sửa tay); khi online với Google và với một LLM (thử bằng Fake provider và một lần thật nếu có khóa).
- [ ] Lưu lại cùng từ ở sách khác thì gộp ví dụ, không trùng.
- [ ] Ôn tập theo lịch đúng: unit test cho `schedule` đủ 4 mức, kẹp `ease`. Thẻ mới đến hạn ngay.
- [ ] Gạch chân bật/tắt được, không làm chậm cuộn rõ rệt với 2 000 từ giả trên mock.
- [ ] File xuất Anki import được vào Anki (thử thật nếu có Anki, không thì kiểm tra định dạng theo tài liệu Anki "Text files").
- [ ] Clippy, test, `node --check`, contrast đều qua. Ảnh chụp màn Ôn tập và Danh sách ở 3 giao diện. CHANGELOG và DESIGN.md.

---

## Xung đột giữa hai phần

Cả hai đều sửa `reader-select.js` (nút bong bóng), `src-tauri/src/lib.rs` (đăng ký lệnh), `mock.js`, `app.css`, `CHANGELOG.md`.

- Mỗi phần **thêm nút bằng một hàm riêng** (`annotateButtons(info)` / `vocabButton(info)`) và gọi từ chỗ dựng bong bóng, nên xung đột chỉ là vài dòng.
- Phần nào merge sau thì tự `git merge origin/main` và giải quyết xung đột trước khi báo xong.
- Không đổi tên hay di chuyển hàm có sẵn trong `reader-select.js` nếu không cần.

## Ngoài phạm vi (để sau)

- Đồng bộ ghi chú và sổ từ giữa các máy (gắn với bản điện thoại).
- Ôn từ bằng nghe (audio flashcard) và đọc lại câu ví dụ trong trình phát.
- Thống kê thói quen đọc.
- Chế độ dịch văn học: thiết kế riêng, ưu tiên 2.
