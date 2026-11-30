<#
Tải thư viện động pdfium (bblanchon/pdfium-binaries) cho Windows.
Dùng khi dev và khi đóng gói (S6 chép thư mục kết quả vào `bundle.resources`).

  scripts\fetch-pdfium.ps1 [-Dest src-tauriesources\pdfium] [-Version 8125] [-Target win-x64]

Mặc định: src-tauriesources\pdfium (thư mục Tauri bundle.resources), bản chromium/8125 (khớp `pdfium_latest` của crate pdfium-render 0.9).
Sau khi tải: $env:BOOKUP_PDFIUM_DIR = "<thư mục đích>" để chạy test/app.
#>
param(
    [string]$Dest = "src-tauri/resources/pdfium",
    [string]$Version = "8125",
    [string]$Target = ""
)
$ErrorActionPreference = "Stop"

if (-not $Target) {
    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
    $Target = "win-$arch"
}
$url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$Version/pdfium-$Target.tgz"
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("pdfium-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    Write-Host "Tải $url"
    $tgz = Join-Path $tmp "pdfium.tgz"
    Invoke-WebRequest -Uri $url -OutFile $tgz -UseBasicParsing
    # Gọi bsdtar của Windows: trên runner CI, `tar` trong PATH có thể là GNU tar của Git, hiểu "C:\..." là máy từ xa.
    $tarExe = Join-Path $env:SystemRoot "System32\tar.exe"
    if (-not (Test-Path $tarExe)) { $tarExe = "tar" }
    & $tarExe -xzf $tgz -C $tmp
    if ($LASTEXITCODE -ne 0) { throw "tar giải nén thất bại" }
    New-Item -ItemType Directory -Force $Dest | Out-Null
    Copy-Item (Join-Path $tmp "bin/pdfium.dll") $Dest -Force
    if (Test-Path (Join-Path $tmp "LICENSE")) { Copy-Item (Join-Path $tmp "LICENSE") (Join-Path $Dest "LICENSE.pdfium") -Force }
    if (Test-Path (Join-Path $tmp "licenses")) { Copy-Item (Join-Path $tmp "licenses") $Dest -Recurse -Force }
    $full = (Resolve-Path $Dest).Path
    Write-Host "Đã chép pdfium.dll vào $full"
    Write-Host "Dùng: `$env:BOOKUP_PDFIUM_DIR = `"$full`""
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
