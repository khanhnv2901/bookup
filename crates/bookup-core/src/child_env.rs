//! Môi trường sạch cho tiến trình con khi BookUp chạy từ AppImage (Linux).
//!
//! AppRun của AppImage đặt `PYTHONHOME=$APPDIR/usr/`, chèn `$APPDIR/...` vào đầu `LD_LIBRARY_PATH`,
//! `PYTHONPATH`, `PATH`, `XDG_DATA_DIRS`…, và các hook GTK/GStreamer đặt thêm `GST_*`, `GIO_*`… trỏ vào gói.
//! Tiến trình con thừa hưởng các biến đó: Python của gói giọng đọc tìm thư viện chuẩn trong AppImage
//! (không có) nên tắt ngay ("Sidecar VieNeu đã dừng đột ngột"), còn tesseract, espeak, xdg-open… có thể nạp
//! nhầm thư viện của AppImage. Ở đây bỏ mọi phần tử trỏ vào `$APPDIR` khỏi các biến đó trước khi chạy con.

use std::sync::OnceLock;

/// Thay đổi cần áp: `(tên biến, Some(giá trị mới))` để đặt lại, `(tên biến, None)` để xóa.
pub type EnvFix = (String, Option<String>);

/// Tính các thay đổi cho môi trường `vars` khi app chạy từ thư mục AppImage `appdir` (thuần, để test).
pub fn fixes_for(appdir: &str, vars: impl IntoIterator<Item = (String, String)>) -> Vec<EnvFix> {
    let appdir = appdir.trim_end_matches('/');
    if appdir.is_empty() || appdir == "/" {
        return Vec::new();
    }
    let inside = |p: &str| p == appdir || p.starts_with(&format!("{appdir}/"));
    let mut out = Vec::new();
    for (k, v) in vars {
        // Biến mô tả chính AppImage (APPDIR, APPIMAGE, ARGV0, OWD) giữ nguyên: vô hại và có thể hữu ích.
        if matches!(k.as_str(), "APPDIR" | "APPIMAGE" | "ARGV0" | "OWD") || !v.contains(appdir) {
            continue;
        }
        let kept: Vec<&str> = v.split(':').filter(|p| !p.is_empty() && !inside(p)).collect();
        let new = kept.join(":");
        if new == v {
            continue;
        }
        out.push((k, if kept.is_empty() { None } else { Some(new) }));
    }
    // AppRun đặt cờ này cho Python trong gói; Python của người dùng/gói giọng đọc không cần.
    out.push(("PYTHONDONTWRITEBYTECODE".into(), None));
    out
}

/// Thay đổi cho môi trường hiện tại; rỗng khi không chạy từ AppImage.
pub fn fixes() -> &'static [EnvFix] {
    static FIXES: OnceLock<Vec<EnvFix>> = OnceLock::new();
    FIXES.get_or_init(|| {
        if !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_none() {
            return Vec::new();
        }
        let Some(appdir) = std::env::var("APPDIR").ok() else { return Vec::new() };
        let vars = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
        fixes_for(&appdir, vars)
    })
}

/// Áp môi trường sạch cho một `std::process::Command`.
pub fn clean_std(cmd: &mut std::process::Command) -> &mut std::process::Command {
    for (k, v) in fixes() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    cmd
}

/// Áp môi trường sạch cho một `tokio::process::Command`.
pub fn clean_tokio(cmd: &mut tokio::process::Command) -> &mut tokio::process::Command {
    for (k, v) in fixes() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn strips_appdir_entries_and_python_home() {
        let a = "/tmp/.mount_BookUpX";
        let f = fixes_for(
            a,
            v(&[
                ("PYTHONHOME", "/tmp/.mount_BookUpX/usr/"),
                ("PYTHONPATH", "/tmp/.mount_BookUpX/usr/share/pyshared/:"),
                ("LD_LIBRARY_PATH", "/tmp/.mount_BookUpX/usr/lib/:/tmp/.mount_BookUpX/usr/lib64/:/opt/cuda/lib64"),
                ("PATH", "/tmp/.mount_BookUpX/usr/bin/:/usr/local/bin:/usr/bin"),
                ("GST_PLUGIN_SYSTEM_PATH_1_0", "/tmp/.mount_BookUpX/usr/lib/gstreamer-1.0"),
                ("HOME", "/home/kali"),
                ("APPDIR", "/tmp/.mount_BookUpX"),
                ("OTHER", "/tmp/.mount_BookUpXY/not-inside"),
            ]),
        );
        let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(get("PYTHONHOME"), Some(None));
        assert_eq!(get("PYTHONPATH"), Some(None));
        assert_eq!(get("LD_LIBRARY_PATH"), Some(Some("/opt/cuda/lib64".into())));
        assert_eq!(get("PATH"), Some(Some("/usr/local/bin:/usr/bin".into())));
        assert_eq!(get("GST_PLUGIN_SYSTEM_PATH_1_0"), Some(None));
        assert_eq!(get("HOME"), None);
        assert_eq!(get("APPDIR"), None);
        assert_eq!(get("OTHER"), None, "đường dẫn chỉ trùng tiền tố chữ, không nằm trong APPDIR");
        assert_eq!(get("PYTHONDONTWRITEBYTECODE"), Some(None));
    }

    #[test]
    fn empty_or_root_appdir_changes_nothing() {
        assert!(fixes_for("", v(&[("PATH", "/usr/bin")])).is_empty());
        assert!(fixes_for("/", v(&[("PATH", "/usr/bin")])).is_empty());
    }
}
