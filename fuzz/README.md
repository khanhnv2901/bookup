# Fuzz bộ đọc file (cargo-fuzz)

Fuzz theo độ phủ mã (coverage-guided) cho bộ đọc EPUB và HTML của `bookup-core`. **Cần Rust nightly** nên không chạy
trong CI; chạy tay khi sửa `crates/bookup-core/src/import/`. Lớp kiểm ngẫu nhiên chạy được trên stable (có trong
`cargo test --workspace`) nằm ở `crates/bookup-core/tests/fuzz_import.rs`.

## Chuẩn bị (một lần)

```powershell
rustup toolchain install nightly
cargo install cargo-fuzz
```

Trên Windows cần thêm thành phần ASan của MSVC (Visual Studio Installer › "C++ AddressSanitizer"); nếu không có, dùng WSL/Linux.

## Chạy

Từ thư mục gốc repo (không cần `cd fuzz`):

```powershell
cargo +nightly fuzz run epub -- -max_total_time=300
cargo +nightly fuzz run html -- -max_total_time=300
```

- `-max_total_time=300`: dừng sau 5 phút (bỏ đi để chạy mãi). Thêm `-timeout=10` để coi ca chạy quá 10 giây là treo.
- Hạt giống: bỏ vài file `.epub` / `.html` nhỏ, không bản quyền vào `fuzz/corpus/epub/` hoặc `fuzz/corpus/html/` (đã bị `.gitignore`).
- Khi tìm ra lỗi, cargo-fuzz in đường dẫn file tái hiện trong `fuzz/artifacts/<target>/`. Tái hiện:
  `cargo +nightly fuzz run epub fuzz/artifacts/epub/crash-...`
- Thu nhỏ ca lỗi: `cargo +nightly fuzz tmin epub fuzz/artifacts/epub/crash-...`

## Khi tìm ra panic

1. Sửa lỗi trong `import/`.
2. Thêm ca hồi quy (nội dung file lỗi, nếu nhỏ thì nhúng thẳng vào test) vào `crates/bookup-core/tests/fuzz_import.rs`.
3. Ghi vào `CHANGELOG.md`.
