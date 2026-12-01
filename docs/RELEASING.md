# Phát hành BookUp (dành cho người bảo trì)

Tài liệu nội bộ; repo public `bookup-release` cố ý không chứa nội dung này.

## Kiến trúc

Mã nguồn ở repo **private** `khanhnv2901/bookup`. Mọi thứ người dùng tải về (bộ cài, `latest.json`, `components.json`, gói thành phần, trang tải) nằm ở repo **public** `khanhnv2901/bookup-release`, nơi các workflow chạy (Actions miễn phí, người dùng tải không cần đăng nhập). Workflow checkout mã nguồn private bằng deploy key chỉ-đọc.

```
 bookup (PRIVATE)                  bookup-release (PUBLIC)
 mã nguồn, site/, scripts  ──SSH deploy key (read-only)──►  workflow_dispatch:
 ci.yml (test nội bộ)                                        release.yml    → Release nháp → Publish → latest.json
                                                             components.yml → Release `components` → components.json + gói
                                                             pages.yml      → GitHub Pages (trang tải)
```

Mọi workflow ở repo public **chỉ** có trigger `workflow_dispatch` (không `push`/`pull_request`) nên fork không chạy được.

## Secret (repo `bookup-release`: Settings → Secrets and variables → Actions)

| Secret | Bắt buộc | Dùng cho |
|---|---|---|
| `SOURCE_DEPLOY_KEY` | có | Khóa SSH **riêng** của deploy key chỉ-đọc; public key ở Settings → Deploy keys của repo `bookup` (KHÔNG tick "Allow write access") |
| `TAURI_SIGNING_PRIVATE_KEY` | có | Khóa riêng ed25519 ký gói cập nhật và `components.json` (khóa công khai nằm trong app) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | nếu khóa có mật khẩu | Mật khẩu của khóa trên |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | tùy chọn | Ký + notarize macOS (đủ bộ thì tự bật) |
| `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID`, `AZURE_TRUSTED_SIGNING_ENDPOINT`, `AZURE_TRUSTED_SIGNING_ACCOUNT`, `AZURE_TRUSTED_SIGNING_PROFILE` | tùy chọn | Ký Windows bằng Azure Trusted Signing |

## Cấu hình một lần

- Settings → Pages → Source = **GitHub Actions**.
- Settings → Actions → General → "Fork pull request workflows" đặt mức nghiêm nhất.

## Workflow (repo `bookup-release`)

| Workflow | Việc làm |
|---|---|
| `release.yml` | Build Windows/macOS/Linux từ `source_ref`, tạo **Release nháp** (tag = version) kèm `latest.json` |
| `components.yml` | Dựng gói giọng/OCR/Tesseract/tessdata, ký `components.json`, đưa lên Release tag `components` (cần publish, không để nháp) |
| `pages.yml` | Xuất bản `site/` của repo nguồn lên GitHub Pages |
| `ci.yml` | (tùy chọn) `cargo test` 3 hệ điều hành cho một ref của repo nguồn |

```powershell
gh workflow run release.yml -R khanhnv2901/bookup-release -f source_ref=v0.1.0
gh workflow run components.yml -R khanhnv2901/bookup-release -f source_ref=main
gh workflow run pages.yml -R khanhnv2901/bookup-release -f source_ref=main
gh workflow run ci.yml -R khanhnv2901/bookup-release -f source_ref=main
```

## Quy trình phát hành

0. Chạy CI đủ 3 hệ điều hành trên `main` và chờ xanh: `gh workflow run ci.yml -R khanhnv2901/bookup --ref main`. Push thường chỉ chạy Linux để tiết kiệm phút Actions (macOS tính x10), nên lỗi chỉ có trên macOS/Windows chỉ lộ ở lần chạy này hoặc lần chạy theo lịch thứ Hai.
1. Sửa `[workspace.package] version` trong `Cargo.toml`, chạy `node scripts/sync-version.mjs`, thêm mục `## [x.y.z]` vào `CHANGELOG.md`.
2. Commit, `git tag vx.y.z`, push nhánh và tag lên repo `bookup`.
3. Chạy `release.yml` với `source_ref=vx.y.z`; kiểm tra Release nháp (bộ cài + `latest.json`) rồi bấm **Publish**, và đảm bảo ô **Set as the latest release** được tick (bản beta/prerelease không thể là Latest). Updater đọc `releases/latest/download/latest.json` nên Latest phải là bản app.
   - Release `components` luôn bị đặt `--latest=false` bởi `components.yml`; nếu thấy nó thành Latest (vd tạo tay), sửa bằng `gh release edit components -R khanhnv2901/bookup-release --latest=false`, rồi đặt bản app làm Latest.
4. Khi đổi gói thành phần: chạy `components.yml`. Khi đổi trang tải: chạy `pages.yml`.

## Quy tắc bảo mật workflow

- Không bao giờ in secret; không `set -x` quanh bước dùng khóa.
- `permissions:` tối thiểu; action ghim SHA đầy đủ (nâng phiên bản thì cập nhật SHA thủ công).
- Không thêm trigger `push`/`pull_request` vào repo public.
- Deploy key chỉ-đọc; nếu nghi lộ, xóa key ở repo `bookup` và tạo lại.
