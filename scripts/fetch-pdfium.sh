#!/usr/bin/env bash
# Tải thư viện động pdfium (bblanchon/pdfium-binaries) cho nền tảng hiện tại.
# Dùng khi dev và khi đóng gói (S6 chép thư mục kết quả vào `bundle.resources`).
#
#   scripts/fetch-pdfium.sh [thư_mục_đích] [phiên_bản]
#
# Mặc định: src-tauri/resources/pdfium (thư mục Tauri bundle.resources), bản chromium/8125 (khớp `pdfium_latest` của crate pdfium-render 0.9).
# Biến môi trường: PDFIUM_TARGET=linux-x64|linux-arm64|mac-x64|mac-arm64|mac-univ|win-x64|win-arm64 để ép nền tảng
# (vd đóng gói macOS universal: PDFIUM_TARGET=mac-univ).
# Sau khi tải: export BOOKUP_PDFIUM_DIR=<thư_mục_đích> để chạy test/app.
set -euo pipefail

DEST="${1:-src-tauri/resources/pdfium}"
VERSION="${2:-8125}"

if [ -n "${PDFIUM_TARGET:-}" ]; then
  TARGET="$PDFIUM_TARGET"
else
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) TARGET=linux-x64 ;;
    Linux-aarch64|Linux-arm64) TARGET=linux-arm64 ;;
    Darwin-arm64) TARGET=mac-arm64 ;;
    Darwin-x86_64) TARGET=mac-x64 ;;
    MINGW*-x86_64|MSYS*-x86_64|CYGWIN*-x86_64) TARGET=win-x64 ;;
    MINGW*-aarch64|MSYS*-aarch64|MINGW*-arm64|MSYS*-arm64) TARGET=win-arm64 ;;
    *) echo "Nền tảng không hỗ trợ: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
fi

case "$TARGET" in
  win-*) LIB="bin/pdfium.dll" ;;
  mac-*) LIB="lib/libpdfium.dylib" ;;
  *) LIB="lib/libpdfium.so" ;;
esac

URL="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F${VERSION}/pdfium-${TARGET}.tgz"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Tải $URL"
curl -fsSL --retry 3 -o "$TMP/pdfium.tgz" "$URL"
tar -xzf "$TMP/pdfium.tgz" -C "$TMP"

mkdir -p "$DEST"
cp "$TMP/$LIB" "$DEST/"
[ -f "$TMP/LICENSE" ] && cp "$TMP/LICENSE" "$DEST/LICENSE.pdfium"
[ -d "$TMP/licenses" ] && cp -r "$TMP/licenses" "$DEST/"
echo "Đã chép $(basename "$LIB") vào $DEST"
echo "Dùng: export BOOKUP_PDFIUM_DIR=\"$(cd "$DEST" && pwd)\""
