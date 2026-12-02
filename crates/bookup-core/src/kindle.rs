//! Gửi sách tới Kindle: chép qua cáp USB (Kindle hiện thành ổ đĩa) hoặc email "Send to Kindle".
//!
//! - USB: Kindle chế độ lưu trữ USB có thư mục `documents/` và `system/` (thường kèm `system/version.txt`).
//!   Kindle đời mới (từ khoảng 2024) dùng MTP, không hiện thành ổ đĩa → không phát hiện được; UI gợi ý dùng email.
//! - Email: gửi EPUB đính kèm tới địa chỉ `@kindle.com` qua SMTP của chính người dùng. Mật khẩu (mật khẩu ứng dụng)
//!   chỉ nằm trong kho mật khẩu hệ điều hành (`secrets::smtp_password`), không bao giờ vào settings.json hay log.

use crate::settings::KindleSettings;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

// ───────────────────────── USB ─────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct KindleDevice {
    /// Gốc ổ, vd `E:\` hay `/media/an/Kindle`.
    pub root: String,
    /// Tên hiển thị, vd "Kindle (E:\)".
    pub label: String,
    /// Dòng đầu của `system/version.txt` nếu có (phiên bản phần mềm Kindle).
    pub version: Option<String>,
}

fn child_dir(root: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|n| root.join(n)).find(|p| p.is_dir())
}

/// Ổ này có phải Kindle không: có `documents/` và `system/` (hoặc `system/version.txt`).
pub fn is_kindle(root: &Path) -> bool {
    let docs = child_dir(root, &["documents", "Documents"]).is_some();
    let system = child_dir(root, &["system", "System"]);
    docs && system.is_some_and(|s| s.is_dir() || s.join("version.txt").is_file())
}

/// Các gốc ổ có thể là Kindle trên hệ điều hành hiện tại.
pub fn candidate_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        out.extend(windows_drives());
    }
    #[cfg(target_os = "macos")]
    {
        out.extend(list_dirs(Path::new("/Volumes")));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let user = std::env::var("USER").unwrap_or_default();
        if !user.is_empty() {
            out.extend(list_dirs(&Path::new("/media").join(&user)));
            out.extend(list_dirs(&Path::new("/run/media").join(&user)));
        }
        out.extend(list_dirs(Path::new("/media")));
        out.extend(list_dirs(Path::new("/mnt")));
    }
    out
}

#[cfg(unix)]
fn list_dirs(p: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(p).map(|it| it.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

/// Ổ đĩa rời / ổ cục bộ (bỏ ổ mạng và CD để không treo khi ổ mạng mất kết nối).
#[cfg(windows)]
fn windows_drives() -> Vec<PathBuf> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 2..26u32 {
        // bỏ A:, B:
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let kind = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        if kind == DRIVE_REMOVABLE || kind == DRIVE_FIXED {
            out.push(PathBuf::from(root));
        }
    }
    out
}

fn device_for(root: &Path) -> KindleDevice {
    let version = std::fs::read_to_string(root.join("system").join("version.txt"))
        .ok()
        .and_then(|s| s.lines().next().map(|l| l.trim().chars().take(80).collect::<String>()))
        .filter(|s| !s.is_empty());
    let r = root.to_string_lossy().into_owned();
    KindleDevice { label: format!("Kindle ({r})"), root: r, version }
}

/// Lọc các gốc là Kindle (tách riêng để test bằng thư mục giả).
pub fn detect_in(roots: &[PathBuf]) -> Vec<KindleDevice> {
    roots.iter().filter(|r| is_kindle(r)).map(|r| device_for(r)).collect()
}

/// Kindle đang cắm (chế độ ổ đĩa USB).
pub fn detect() -> Vec<KindleDevice> {
    detect_in(&candidate_roots())
}

/// Tên file an toàn trên FAT32 của Kindle (bỏ ký tự cấm, giữ chữ có dấu).
pub fn device_file_name(stem: &str, ext: &str) -> String {
    let t: String = stem.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(80).collect();
    let t = t.trim().trim_end_matches('.').trim();
    format!("{}.{ext}", if t.is_empty() { "book" } else { t })
}

/// Chép `file` vào `documents/` của Kindle ở `root` với tên `name` (ghi đè bản cũ cùng tên, để gửi lại không
/// sinh sách trùng). Ghi ra file tạm rồi đổi tên để rút cáp giữa chừng không để lại file hỏng mang tên thật.
pub fn copy_to_device(root: &Path, file: &Path, name: &str) -> Result<PathBuf> {
    if !is_kindle(root) {
        bail!("Không thấy Kindle ở {}. Hãy cắm lại cáp và mở khóa Kindle.", root.display());
    }
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "azw3" | "mobi" | "azw" | "pdf" | "txt") {
        bail!("Kindle qua cáp USB không đọc được file .{ext}; cần định dạng AZW3.");
    }
    let docs = child_dir(root, &["documents", "Documents"]).context("Kindle thiếu thư mục documents")?;
    let dest = docs.join(name);
    let tmp = docs.join(format!(".{name}.bookup-tmp"));
    let res = std::fs::copy(file, &tmp).and_then(|_| std::fs::rename(&tmp, &dest));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("Không chép được vào Kindle ({})", dest.display()));
    }
    Ok(dest)
}

// ───────────────────────── Email (Send to Kindle) ─────────────────────────

/// Giới hạn kích thước tài liệu của Send to Kindle qua email (Amazon: 50 MB).
pub const MAX_EMAIL_BYTES: u64 = 50 * 1024 * 1024;

fn valid_email(s: &str) -> bool {
    let s = s.trim();
    let Some((user, domain)) = s.rsplit_once('@') else { return false };
    !user.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !s.chars().any(|c| c.is_whitespace() || c == '<' || c == '>' || c == ',' || c == ';')
}

/// Địa chỉ Send to Kindle: `…@kindle.com` (hoặc `@kindle.cn` cho Kindle Trung Quốc).
pub fn is_kindle_address(s: &str) -> bool {
    let s = s.trim().to_ascii_lowercase();
    valid_email(&s) && (s.ends_with("@kindle.com") || s.ends_with("@kindle.cn"))
}

/// Kiểm cấu hình trước khi gửi; lỗi bằng lời dễ hiểu.
pub fn validate(cfg: &KindleSettings) -> Result<()> {
    if !is_kindle_address(&cfg.kindle_email) {
        bail!("Địa chỉ Kindle phải có dạng ten@kindle.com (xem trong Amazon: Quản lý nội dung và thiết bị → Tùy chọn → Cài đặt tài liệu cá nhân).");
    }
    if !valid_email(&cfg.from_email) {
        bail!("Email gửi đi không hợp lệ.");
    }
    if cfg.smtp_host.trim().is_empty() || cfg.smtp_host.contains(char::is_whitespace) {
        bail!("Chưa nhập máy chủ SMTP.");
    }
    if cfg.smtp_port == 0 {
        bail!("Cổng SMTP không hợp lệ.");
    }
    match cfg.smtp_security.as_str() {
        "starttls" | "tls" => {}
        "none" if is_loopback(&cfg.smtp_host) => {}
        _ => bail!("Kết nối SMTP phải được mã hóa (STARTTLS hoặc SSL/TLS)."),
    }
    Ok(())
}

fn is_loopback(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Gửi `file` (EPUB) tới địa chỉ Kindle. `password` lấy từ kho mật khẩu, không ghi ra đâu.
pub async fn send_email(cfg: &KindleSettings, password: &str, file: &Path, file_name: &str, title: &str) -> Result<()> {
    use lettre::message::{header::ContentType, Attachment, Mailbox, MultiPart, SinglePart};
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::transport::smtp::client::{Tls, TlsParameters};
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

    validate(cfg)?;
    let size = std::fs::metadata(file)?.len();
    if size > MAX_EMAIL_BYTES {
        bail!(
            "File {:.1} MB, vượt giới hạn 50 MB của Send to Kindle qua email. Hãy chép qua cáp USB.",
            size as f64 / 1_048_576.0
        );
    }
    let data = std::fs::read(file)?;
    let from: Mailbox = cfg.from_email.trim().parse().context("Email gửi đi không hợp lệ")?;
    let to: Mailbox = cfg.kindle_email.trim().parse().context("Địa chỉ Kindle không hợp lệ")?;
    let ctype = ContentType::parse("application/epub+zip").expect("hằng hợp lệ");
    let msg = Message::builder()
        .from(from)
        .to(to)
        .subject(title)
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(format!("{title}\n\nGửi từ BookUp.")))
                .singlepart(Attachment::new(file_name.to_string()).body(data, ctype)),
        )
        .context("Không dựng được email")?;

    let host = cfg.smtp_host.trim();
    let tls = || TlsParameters::new(host.to_string()).context("Không khởi tạo được TLS");
    let builder = match cfg.smtp_security.as_str() {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host).tls(Tls::Wrapper(tls()?)),
        "starttls" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host).tls(Tls::Required(tls()?)),
        _ => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host).tls(Tls::None),
    };
    let user = if cfg.smtp_user.trim().is_empty() { cfg.from_email.trim() } else { cfg.smtp_user.trim() };
    let mailer = builder
        .port(cfg.smtp_port)
        .credentials(Credentials::new(user.to_string(), password.to_string()))
        .timeout(Some(std::time::Duration::from_secs(120)))
        .build();
    match mailer.send(msg).await {
        Ok(_) => Ok(()),
        Err(e) => Err(anyhow::anyhow!(smtp_error_message(&e, host, cfg.smtp_port))),
    }
}

/// Lỗi SMTP → lời tiếng Việt. Không chứa mật khẩu (lettre không đưa thông tin đăng nhập vào lỗi).
fn smtp_error_message(e: &lettre::transport::smtp::Error, host: &str, port: u16) -> String {
    let detail = e.to_string();
    let code = e.status().map(|c| c.to_string()).unwrap_or_default();
    if code.starts_with("535") || code.starts_with("534") || code.starts_with("530") {
        return format!(
            "Máy chủ email từ chối đăng nhập ({code}). Với Gmail, Outlook, Yahoo… hãy dùng mật khẩu ứng dụng (App Password), \
             không phải mật khẩu đăng nhập thường.\n{detail}"
        );
    }
    if e.is_permanent() {
        return format!("Máy chủ email từ chối thư ({code}).\n{detail}");
    }
    if e.is_timeout() || e.is_client() || detail.contains("onnect") || detail.contains("network") {
        return format!("Không kết nối được máy chủ SMTP {host}:{port}. Kiểm tra tên máy chủ, cổng và kiểu mã hóa.\n{detail}");
    }
    format!("Gửi email thất bại.\n{detail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_kindle(dir: &Path, version: bool) -> PathBuf {
        let root = dir.join("KINDLE");
        std::fs::create_dir_all(root.join("documents")).unwrap();
        std::fs::create_dir_all(root.join("system")).unwrap();
        if version {
            std::fs::write(root.join("system").join("version.txt"), "Kindle 5.16.21 (4182730003)\n").unwrap();
        }
        root
    }

    #[test]
    fn phat_hien_kindle_bang_thu_muc_gia() {
        let d = tempfile::tempdir().unwrap();
        let k = fake_kindle(d.path(), true);
        let usb = d.path().join("USB");
        std::fs::create_dir_all(usb.join("documents")).unwrap(); // thiếu system/
        let sys_only = d.path().join("SYS");
        std::fs::create_dir_all(sys_only.join("system")).unwrap(); // thiếu documents/
        let found = detect_in(&[usb, k.clone(), sys_only, d.path().join("khong-ton-tai")]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].root, k.to_string_lossy());
        assert_eq!(found[0].version.as_deref(), Some("Kindle 5.16.21 (4182730003)"));
        assert!(found[0].label.starts_with("Kindle ("));
    }

    #[test]
    fn kindle_khong_co_version_van_nhan() {
        let d = tempfile::tempdir().unwrap();
        let k = fake_kindle(d.path(), false);
        let found = detect_in(&[k]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version, None);
    }

    #[test]
    fn chep_vao_documents_ghi_de_va_chan_dinh_dang_sai() {
        let d = tempfile::tempdir().unwrap();
        let k = fake_kindle(d.path(), true);
        let src = d.path().join("a.azw3");
        std::fs::write(&src, b"BOOKMOBI v1").unwrap();
        let name = device_file_name("Sách: thử/1?", "azw3");
        assert_eq!(name, "Sách thử 1.azw3");
        let dest = copy_to_device(&k, &src, &name).unwrap();
        assert_eq!(dest, k.join("documents").join(&name));
        std::fs::write(&src, b"BOOKMOBI v2").unwrap();
        copy_to_device(&k, &src, &name).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"BOOKMOBI v2");
        // Không để lại file tạm.
        let left: Vec<_> = std::fs::read_dir(k.join("documents")).unwrap().flatten().collect();
        assert_eq!(left.len(), 1);
        // EPUB qua USB: báo cần AZW3.
        let err = copy_to_device(&k, &src, "x.epub").unwrap_err().to_string();
        assert!(err.contains("AZW3"), "{err}");
        // Không phải Kindle.
        assert!(copy_to_device(d.path(), &src, "x.azw3").is_err());
    }

    // ───── SMTP giả cục bộ ─────

    #[derive(Default, Debug)]
    struct Captured {
        auth: Vec<String>,
        mail_from: String,
        rcpt: Vec<String>,
        data: String,
    }

    /// Server SMTP tối giản trên 127.0.0.1 (không TLS). `accept_auth = false` → trả 535 khi đăng nhập.
    async fn fake_smtp(accept_auth: bool) -> (u16, tokio::task::JoinHandle<Captured>) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let (r, mut w) = sock.into_split();
            let mut r = BufReader::new(r);
            let mut cap = Captured::default();
            w.write_all(b"220 localhost ESMTP gia\r\n").await.unwrap();
            let mut line = String::new();
            loop {
                line.clear();
                if r.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                let cmd = line.trim_end().to_string();
                let up = cmd.to_ascii_uppercase();
                let reply: &[u8] = if up.starts_with("EHLO") || up.starts_with("HELO") {
                    b"250-localhost\r\n250-AUTH PLAIN LOGIN\r\n250-8BITMIME\r\n250 SIZE 104857600\r\n"
                } else if up.starts_with("AUTH") {
                    cap.auth.push(cmd.clone());
                    if accept_auth {
                        b"235 2.7.0 Accepted\r\n"
                    } else {
                        b"535 5.7.8 Username and Password not accepted\r\n"
                    }
                } else if up.starts_with("MAIL FROM") {
                    cap.mail_from = cmd.clone();
                    b"250 OK\r\n"
                } else if up.starts_with("RCPT TO") {
                    cap.rcpt.push(cmd.clone());
                    b"250 OK\r\n"
                } else if up == "DATA" {
                    w.write_all(b"354 go ahead\r\n").await.unwrap();
                    loop {
                        line.clear();
                        r.read_line(&mut line).await.unwrap();
                        if line == ".\r\n" {
                            break;
                        }
                        cap.data.push_str(&line);
                    }
                    b"250 OK queued\r\n"
                } else if up == "QUIT" {
                    w.write_all(b"221 bye\r\n").await.unwrap();
                    break;
                } else {
                    b"250 OK\r\n"
                };
                w.write_all(reply).await.unwrap();
            }
            cap
        });
        (port, h)
    }

    fn local_cfg(port: u16) -> KindleSettings {
        KindleSettings {
            kindle_email: "ban_doc@kindle.com".into(),
            from_email: "toi@example.com".into(),
            smtp_host: "127.0.0.1".into(),
            smtp_port: port,
            smtp_security: "none".into(),
            smtp_user: String::new(),
        }
    }

    #[tokio::test]
    async fn gui_email_qua_smtp_gia() {
        use base64::Engine as _;
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("sach.epub");
        let payload: Vec<u8> = b"PK\x03\x04 epub gia ".iter().copied().chain((0..3000u32).map(|i| (i % 251) as u8)).collect();
        std::fs::write(&file, &payload).unwrap();
        let (port, server) = fake_smtp(true).await;
        send_email(&local_cfg(port), "mat-khau-ung-dung", &file, "Sách thử.epub", "Sách thử").await.unwrap();
        let cap = server.await.unwrap();
        assert!(cap.mail_from.contains("toi@example.com"), "{cap:?}");
        assert_eq!(cap.rcpt.len(), 1);
        assert!(cap.rcpt[0].contains("ban_doc@kindle.com"));
        // Đăng nhập bằng email gửi (smtp_user trống) + mật khẩu ứng dụng.
        let auth = cap.auth.join(" ");
        let b64 = auth.rsplit(' ').next().unwrap();
        let plain = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        assert_eq!(plain, b"\0toi@example.com\0mat-khau-ung-dung");
        assert!(cap.data.contains("application/epub+zip"), "{}", cap.data);
        // File đính kèm nguyên vẹn (base64 trong thư).
        let part = cap.data.split("application/epub+zip").nth(1).unwrap();
        let body = part.split("\r\n\r\n").nth(1).unwrap().split("\r\n--").next().unwrap();
        let decoded = base64::engine::general_purpose::STANDARD.decode(body.replace("\r\n", "")).unwrap();
        assert_eq!(decoded, payload);
    }

    #[tokio::test]
    async fn smtp_tu_choi_dang_nhap_bao_loi_de_hieu_khong_lo_mat_khau() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("sach.epub");
        std::fs::write(&file, b"PK epub").unwrap();
        let (port, server) = fake_smtp(false).await;
        let mut cfg = local_cfg(port);
        cfg.smtp_user = "dang-nhap-rieng".into();
        let err = send_email(&cfg, "bi-mat-123", &file, "a.epub", "A").await.unwrap_err().to_string();
        assert!(err.contains("mật khẩu ứng dụng"), "{err}");
        assert!(!err.contains("bi-mat-123"));
        server.abort();
    }

    #[tokio::test]
    async fn file_qua_50mb_bi_chan_truoc_khi_gui() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("lon.epub");
        let f = std::fs::File::create(&file).unwrap();
        f.set_len(MAX_EMAIL_BYTES + 1).unwrap();
        // Cổng 9 (discard) không có server: nếu chặn đúng thì không hề kết nối.
        let err = send_email(&local_cfg(9), "x", &file, "a.epub", "A").await.unwrap_err().to_string();
        assert!(err.contains("50 MB"), "{err}");
    }

    #[test]
    fn kiem_dia_chi_va_cau_hinh() {
        assert!(is_kindle_address("ten_abc@kindle.com"));
        assert!(is_kindle_address(" Ten@Kindle.com "));
        assert!(!is_kindle_address("ten@gmail.com"));
        assert!(!is_kindle_address("@kindle.com"));
        assert!(!is_kindle_address("a b@kindle.com"));
        let mut c = KindleSettings {
            kindle_email: "a@kindle.com".into(),
            from_email: "toi@example.com".into(),
            smtp_host: "smtp.example.com".into(),
            smtp_port: 587,
            smtp_security: "starttls".into(),
            smtp_user: String::new(),
        };
        validate(&c).unwrap();
        c.smtp_security = "none".into();
        assert!(validate(&c).is_err(), "không mã hóa chỉ cho máy cục bộ");
        c.smtp_host = "127.0.0.1".into();
        validate(&c).unwrap();
        c.kindle_email = "a@gmail.com".into();
        assert!(validate(&c).unwrap_err().to_string().contains("kindle.com"));
    }
}
