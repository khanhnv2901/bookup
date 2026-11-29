//! Tự tải `uv` (một file thực thi từ GitHub release của astral-sh/uv) cho luồng cài dự phòng,
//! để người dùng không cần có sẵn Python/uv (docs/DISTRIBUTION.md §4.4). sha256 được ghim sẵn.

use crate::components::{extract_tar_gz_flat, sha256_file, Manager, Source};
use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Bản uv đã kiểm chứng.
pub const UV_VERSION: &str = "0.13.10";

/// (khóa nền tảng, tên file asset, sha256).
const UV_ASSETS: &[(&str, &str, &str)] = &[
    ("windows-x86_64", "uv-x86_64-pc-windows-msvc.zip", "297b3881fe1adfb922becc2c1613202abb41dc83ea5ff43d472aa087ca1f8683"),
    ("windows-aarch64", "uv-aarch64-pc-windows-msvc.zip", "f223bcd3fa010174ffeeb885cc1d5334bb81388640c65baa5b8b42b47017337e"),
    ("macos-aarch64", "uv-aarch64-apple-darwin.tar.gz", "e419bf07533bdbf48795fc793601c834dd79db57a8c49ce8e25cfe3a8639958d"),
    ("macos-x86_64", "uv-x86_64-apple-darwin.tar.gz", "153e03197588204c04fc4c81cc4bafbfa4280222a385e4ee36a87aeec0ae63b4"),
    ("linux-x86_64", "uv-x86_64-unknown-linux-gnu.tar.gz", "bf65ac1a0af10f92c522d91ac096c7c0a39657647b155577e7836c2cbbb4526c"),
    ("linux-aarch64", "uv-aarch64-unknown-linux-gnu.tar.gz", "14590f644805a6234ffe071154340669e38137f38e60aa9629690119704107d2"),
];

fn uv_exe(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

/// Bảo đảm có `uv` trong `<tools_dir>`; tải nếu chưa có. Blocking.
pub fn ensure_uv(tools_dir: &Path, on_line: &(dyn Fn(&str) + Sync)) -> Result<PathBuf> {
    let exe = uv_exe(tools_dir);
    if exe.exists() {
        return Ok(exe);
    }
    let plat = crate::components::platform_key();
    let (_, name, sha) = UV_ASSETS
        .iter()
        .find(|(p, _, _)| *p == plat)
        .ok_or_else(|| anyhow!("chưa có uv cho nền tảng {plat}"))?;
    let url = std::env::var("BOOKUP_UV_BASE_URL")
        .map(|b| format!("{}/{name}", b.trim_end_matches('/')))
        .unwrap_or_else(|_| format!("https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/{name}"));
    std::fs::create_dir_all(tools_dir)?;
    let archive = tools_dir.join(format!("{name}.part"));
    on_line(&format!("Tải uv {UV_VERSION} (công cụ cài đặt, vài MB)…"));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().context("không tạo được runtime")?;
    let mgr = Manager::with(tools_dir, Source::Local(tools_dir.to_path_buf()), "");
    let cancel = AtomicBool::new(false);
    rt.block_on(mgr.download(&[url], &archive, 0, &cancel, &mut |_, _, _, _| {}))?;
    let got = sha256_file(&archive)?;
    if got != *sha {
        let _ = std::fs::remove_file(&archive);
        bail!("uv tải về bị sai mã kiểm tra sha256 — đã hủy cài đặt vì an toàn");
    }
    let tmp = tools_dir.join(".extract");
    let _ = std::fs::remove_dir_all(&tmp);
    if name.ends_with(".zip") {
        let f = std::fs::File::open(&archive)?;
        zip::ZipArchive::new(f)?.extract(&tmp).context("giải nén uv lỗi")?;
    } else {
        extract_tar_gz_flat(&archive, &tmp)?;
    }
    let found = find_file(&tmp, exe.file_name().unwrap()).ok_or_else(|| anyhow!("không thấy {} trong gói uv", exe.display()))?;
    std::fs::rename(&found, &exe).or_else(|_| std::fs::copy(&found, &exe).map(|_| ()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&archive);
    on_line("Đã có uv.");
    Ok(exe)
}

fn find_file(dir: &Path, name: &std::ffi::OsStr) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name() == Some(name) {
            return Some(p);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bang_ghim_day_du() {
        for (_, name, sha) in UV_ASSETS {
            assert_eq!(sha.len(), 64, "{name}");
            assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
        }
        assert!(UV_ASSETS.iter().any(|(p, _, _)| *p == "windows-x86_64"));
    }
}
