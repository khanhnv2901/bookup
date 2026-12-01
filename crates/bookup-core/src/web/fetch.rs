//! Lấy trang web một cách lịch sự và an toàn (docs/WEB-IMPORT.md §2).
//!
//! - User-Agent trung thực, chỉ http/https, tối đa 10 MB / 20 s / 5 lần chuyển hướng.
//! - Chặn địa chỉ nội bộ (trừ khi đặt `BOOKUP_WEB_ALLOW_LOCAL=1`).
//! - Không vượt CAPTCHA / Cloudflare: gặp thì trả [`WebError::Blocked`] để UI đề nghị "Mở trang trong app".
//! - Giãn cách giữa các request tới cùng host, tôn trọng `Retry-After` và robots.txt.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;
use url::Url;

pub const MAX_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_REDIRECTS: usize = 5;
pub const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RETRIES: u32 = 3;

/// Hàng rào SSRF chỉ được tắt ở bản debug hoặc khi chạy test; bản phát hành bỏ qua.
fn local_allowed_build() -> bool {
    cfg!(debug_assertions) || cfg!(test)
}

fn allow_local_env() -> bool {
    local_allowed_build() && std::env::var("BOOKUP_WEB_ALLOW_LOCAL").map(|v| v == "1").unwrap_or(false)
}

pub fn user_agent() -> String {
    format!("BookUp/{} (+https://github.com/khanhnv2901/bookup-release)", env!("CARGO_PKG_VERSION"))
}

/// Lỗi lấy trang; `Display` là thông báo tiếng Việt cho người dùng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebError {
    InvalidUrl(String),
    /// Trang chặn truy cập tự động (CAPTCHA, Cloudflare, 403…). UI nên đề nghị "Mở trang trong app".
    Blocked(String),
    /// robots.txt không cho phép.
    Robots,
    Timeout,
    Status(u16),
    TooLarge,
    Network(String),
    /// Không trích được nội dung chính.
    NoContent,
    Cancelled,
    /// Lỗi khác (vd nhập EPUB tải về thất bại).
    Other(String),
}

impl WebError {
    /// Lỗi mà "Mở trang trong app" có thể giúp được.
    pub fn can_open_in_app(&self) -> bool {
        matches!(self, WebError::Blocked(_) | WebError::NoContent | WebError::Status(401 | 403 | 429 | 503))
    }
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebError::InvalidUrl(m) => write!(f, "Đường link không hợp lệ: {m}"),
            WebError::Blocked(m) => write!(f, "{m}"),
            WebError::Robots => write!(f, "Trang không cho phép tải tự động (robots.txt)."),
            WebError::Timeout => write!(f, "Hết thời gian chờ."),
            WebError::Status(404 | 410) => write!(f, "Không tìm thấy trang này (404). Kiểm tra lại đường link."),
            WebError::Status(429) => write!(f, "Trang đang giới hạn tốc độ truy cập (429). Hãy thử lại sau ít phút."),
            WebError::Status(503) => write!(f, "Trang đang bảo trì hoặc quá tải (503). Hãy thử lại sau."),
            WebError::Status(c) => write!(f, "Trang trả về lỗi {c}."),
            WebError::TooLarge => write!(f, "Trang quá lớn (hơn 10 MB)."),
            WebError::Network(m) => write!(f, "Không tải được trang: {m}"),
            WebError::NoContent => write!(f, "Không tìm thấy nội dung chính."),
            WebError::Cancelled => write!(f, "Đã dừng."),
            WebError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for WebError {}

pub const CHALLENGE_MSG: &str = "Trang yêu cầu xác minh bạn không phải robot. Bấm 'Mở trang trong app' để tự xem.";

/// Một phản hồi đã tải xong.
#[derive(Debug, Clone)]
pub struct Fetched {
    /// URL cuối cùng sau khi chuyển hướng.
    pub url: Url,
    pub status: u16,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl Fetched {
    /// Giải mã thành chuỗi theo charset (header → `<meta>` → UTF-8 → windows-1252).
    pub fn text(&self) -> String {
        decode_html(&self.bytes, &self.content_type)
    }
}

/// Bộ phân giải DNS của reqwest: phân giải MỘT lần, kiểm IP rồi chỉ trả đúng các IP đã duyệt,
/// nên kết nối thật luôn dùng IP đã kiểm (chặn DNS rebinding giữa lúc kiểm và lúc kết nối;
/// áp dụng cho cả mỗi bước chuyển hướng vì mỗi bước là một kết nối mới).
struct VettingResolver {
    allow_local: Arc<AtomicBool>,
}

impl reqwest::dns::Resolve for VettingResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let allow = self.allow_local.clone();
        Box::pin(async move {
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if !allow.load(Ordering::Relaxed) {
                screen_addrs(addrs.iter().map(|a| a.ip()))?;
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

pub struct Fetcher {
    client: reqwest::Client,
    allow_local: bool,
    allow_local_flag: Arc<AtomicBool>,
    /// Khoảng nghỉ tối thiểu và độ lệch ngẫu nhiên giữa hai request cùng host (khi `polite`).
    pub min_gap: Duration,
    pub jitter: Duration,
    /// Tối đa chờ theo `Retry-After` / lùi dần.
    pub retry_cap: Duration,
    cancel: Arc<AtomicBool>,
    last: Mutex<HashMap<String, Instant>>,
    robots: Mutex<HashMap<String, Arc<Robots>>>,
}

impl Fetcher {
    pub fn new(cancel: Arc<AtomicBool>) -> Self {
        let allow_local = allow_local_env();
        let allow_local_flag = Arc::new(AtomicBool::new(allow_local));
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(VettingResolver { allow_local: allow_local_flag.clone() }))
            .user_agent(user_agent())
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()
            .expect("reqwest client");
        Self {
            client,
            allow_local,
            allow_local_flag,
            min_gap: Duration::from_millis(1500),
            jitter: Duration::from_millis(500),
            retry_cap: Duration::from_secs(30),
            cancel,
            last: Mutex::new(HashMap::new()),
            robots: Mutex::new(HashMap::new()),
        }
    }

    /// Cho phép địa chỉ nội bộ (chỉ để test với server cục bộ).
    /// Chỉ có tác dụng ở bản debug/test; bản phát hành luôn chặn địa chỉ nội bộ.
    pub fn allow_local(mut self, yes: bool) -> Self {
        let yes = yes && local_allowed_build();
        self.allow_local = yes;
        self.allow_local_flag.store(yes, Ordering::Relaxed);
        self
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn check_cancel(&self) -> Result<(), WebError> {
        if self.is_cancelled() {
            Err(WebError::Cancelled)
        } else {
            Ok(())
        }
    }

    async fn sleep(&self, d: Duration) -> Result<(), WebError> {
        let end = Instant::now() + d;
        loop {
            self.check_cancel()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            tokio::time::sleep(left.min(Duration::from_millis(100))).await;
        }
    }

    /// Chờ cho đủ khoảng nghỉ với host rồi đánh dấu thời điểm request.
    async fn throttle(&self, host: &str) -> Result<(), WebError> {
        let gap = {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
            let j = if self.jitter.is_zero() { 0.0 } else { (nanos % 1000) as f64 / 1000.0 * 2.0 - 1.0 };
            let ms = self.min_gap.as_millis() as f64 + j * self.jitter.as_millis() as f64;
            Duration::from_millis(ms.max(0.0) as u64)
        };
        let wait = {
            let last = self.last.lock().await;
            last.get(host).map(|t| gap.saturating_sub(t.elapsed())).unwrap_or_default()
        };
        if !wait.is_zero() {
            self.sleep(wait).await?;
        }
        self.last.lock().await.insert(host.to_string(), Instant::now());
        Ok(())
    }

    /// Tải một URL. `polite = true` khi đang lấy nhiều trang (giãn cách giữa các request).
    pub async fn get(&self, url: &Url, polite: bool) -> Result<Fetched, WebError> {
        self.get_limit(url, polite, MAX_BYTES).await
    }

    /// Như [`Fetcher::get`] nhưng cho phép giới hạn kích thước riêng (vd tải EPUB).
    pub async fn get_limit(&self, url: &Url, polite: bool, max_bytes: usize) -> Result<Fetched, WebError> {
        let mut cur = url.clone();
        for _ in 0..=MAX_REDIRECTS {
            self.check_cancel()?;
            self.check_url(&cur).await?;
            let host = host_key(&cur);
            let mut attempt = 0;
            let resp = loop {
                if polite {
                    self.throttle(&host).await?;
                }
                let resp = self
                    .client
                    .get(cur.clone())
                    .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.5")
                    .send()
                    .await
                    .map_err(map_req_err)?;
                let code = resp.status().as_u16();
                if (code == 429 || code == 503) && attempt < MAX_RETRIES {
                    // 503 kèm dấu hiệu challenge thì không thử lại, báo chặn ngay.
                    if code == 503 && challenge_header(resp.headers()) {
                        return Err(WebError::Blocked(CHALLENGE_MSG.into()));
                    }
                    let ra = retry_after(resp.headers());
                    // Máy chủ bảo chờ quá lâu (bảo trì…): không chờ, báo lỗi ngay.
                    if ra.is_some_and(|d| d > self.retry_cap) {
                        return Err(WebError::Status(code));
                    }
                    let wait = ra.unwrap_or_else(|| Duration::from_secs(2u64 << attempt)).min(self.retry_cap);
                    attempt += 1;
                    self.sleep(wait).await?;
                    continue;
                }
                break resp;
            };
            let status = resp.status();
            if status.is_redirection() {
                let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) else {
                    return Err(WebError::Network("chuyển hướng không có đích".into()));
                };
                cur = cur.join(loc).map_err(|e| WebError::InvalidUrl(e.to_string()))?;
                continue;
            }
            let content_type =
                resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let challenge_hdr = challenge_header(resp.headers());
            let bytes = read_body(resp, self, max_bytes).await?;
            let code = status.as_u16();
            if code >= 400 || challenge_hdr {
                let head = String::from_utf8_lossy(&bytes[..bytes.len().min(64 * 1024)]).to_string();
                if challenge_hdr || looks_like_challenge(&head) || code == 403 || code == 401 {
                    return Err(WebError::Blocked(CHALLENGE_MSG.into()));
                }
                return Err(WebError::Status(code));
            }
            if bytes.len() < 64 * 1024 && content_type.contains("html") && looks_like_challenge(&String::from_utf8_lossy(&bytes))
            {
                return Err(WebError::Blocked(CHALLENGE_MSG.into()));
            }
            return Ok(Fetched { url: cur, status: code, content_type, bytes });
        }
        Err(WebError::Network("quá nhiều lần chuyển hướng".into()))
    }

    /// Kiểm tra scheme và địa chỉ đích (SSRF).
    async fn check_url(&self, url: &Url) -> Result<(), WebError> {
        let Some((h, port)) = screen_url(url, self.allow_local)? else {
            return Ok(());
        };
        let addrs = tokio::net::lookup_host((h.as_str(), port))
            .await
            .map_err(|e| WebError::Network(format!("không phân giải được tên miền ({e})")))?;
        screen_addrs(addrs.map(|a| a.ip()))
    }

    /// Có được tải `url` theo robots.txt của host không (cache theo host). Lỗi mạng → coi như được phép.
    pub async fn robots_allowed(&self, url: &Url) -> bool {
        let key = host_key(url);
        let cached = self.robots.lock().await.get(&key).cloned();
        let robots = match cached {
            Some(r) => r,
            None => {
                let r = Arc::new(self.fetch_robots(url).await);
                self.robots.lock().await.insert(key, r.clone());
                r
            }
        };
        let mut path = url.path().to_string();
        if let Some(q) = url.query() {
            path.push('?');
            path.push_str(q);
        }
        robots.allowed(&path)
    }

    async fn fetch_robots(&self, url: &Url) -> Robots {
        let Ok(robots_url) = url.join("/robots.txt") else { return Robots::default() };
        match self.get(&robots_url, true).await {
            Ok(f) if f.status == 200 => Robots::parse(&String::from_utf8_lossy(&f.bytes)),
            _ => Robots::default(),
        }
    }
}

fn host_key(url: &Url) -> String {
    format!("{}://{}", url.scheme(), url.host_str().unwrap_or("")) + &url.port().map(|p| format!(":{p}")).unwrap_or_default()
}

fn map_req_err(e: reqwest::Error) -> WebError {
    if e.is_timeout() {
        WebError::Timeout
    } else {
        WebError::Network(e.without_url().to_string())
    }
}

async fn read_body(mut resp: reqwest::Response, f: &Fetcher, max_bytes: usize) -> Result<Vec<u8>, WebError> {
    if resp.content_length().is_some_and(|n| n as usize > max_bytes) {
        return Err(WebError::TooLarge);
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(map_req_err)? {
        f.check_cancel()?;
        out.extend_from_slice(&chunk);
        if out.len() > max_bytes {
            return Err(WebError::TooLarge);
        }
    }
    Ok(out)
}

fn retry_after(h: &reqwest::header::HeaderMap) -> Option<Duration> {
    h.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?.trim().parse::<u64>().ok().map(Duration::from_secs)
}

fn challenge_header(h: &reqwest::header::HeaderMap) -> bool {
    h.get("cf-mitigated").and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("challenge"))
}

/// Trang chặn bot / thử thách (Cloudflare, CAPTCHA…). Chỉ nhận diện, không tìm cách vượt.
pub fn looks_like_challenge(html: &str) -> bool {
    let l = html.to_ascii_lowercase();
    [
        "cf-chl",
        "challenge-platform",
        "cf-browser-verification",
        "just a moment...",
        "checking your browser",
        "attention required! | cloudflare",
        "g-recaptcha",
        "h-captcha",
        "hcaptcha.com",
        "are you a robot",
        "verify you are human",
        "px-captcha",
    ]
    .iter()
    .any(|m| l.contains(m))
}

/// Bước kiểm SSRF không cần mạng: scheme http/https, có host, host không phải tên/IP nội bộ.
/// Trả `Some((host, port))` khi host là tên miền còn phải phân giải rồi kiểm từng IP bằng [`screen_addrs`].
fn screen_url(url: &Url, allow_local: bool) -> Result<Option<(String, u16)>, WebError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(WebError::InvalidUrl("chỉ hỗ trợ http và https".into()));
    }
    let Some(host) = url.host_str() else {
        return Err(WebError::InvalidUrl("thiếu tên miền".into()));
    };
    if allow_local {
        return Ok(None);
    }
    let blocked = || WebError::InvalidUrl("không truy cập địa chỉ mạng nội bộ".into());
    let h = host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") || h.ends_with(".internal") || h.ends_with(".lan") {
        return Err(blocked());
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return if is_internal_ip(ip) { Err(blocked()) } else { Ok(None) };
    }
    Ok(Some((h, url.port_or_known_default().unwrap_or(80))))
}

fn screen_addrs(ips: impl Iterator<Item = IpAddr>) -> Result<(), WebError> {
    for ip in ips {
        if is_internal_ip(ip) {
            return Err(WebError::InvalidUrl("không truy cập địa chỉ mạng nội bộ".into()));
        }
    }
    Ok(())
}

/// Phần kiểm SSRF KHÔNG cần DNS (scheme, IP literal, tên `localhost/.local/.internal/.lan`): an toàn để gọi
/// trên luồng giao diện. Tên miền thường vẫn phải kiểm IP bằng [`check_public_url`] ở luồng khác.
pub fn check_public_url_no_dns(url: &Url) -> Result<(), WebError> {
    screen_url(url, false).map(|_| ())
}

/// Kiểm SSRF đồng bộ (phân giải DNS bằng luồng gọi) cho nơi không async được, như `on_navigation` của webview.
/// Cùng quy tắc với bộ tải trang: chặn loopback, LAN, link-local, tên `.local`/`.internal`.
pub fn check_public_url_blocking(url: &Url) -> Result<(), WebError> {
    use std::net::ToSocketAddrs;
    let Some((h, port)) = screen_url(url, false)? else {
        return Ok(());
    };
    let addrs = (h.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| WebError::Network(format!("không phân giải được tên miền ({e})")))?;
    screen_addrs(addrs.map(|a| a.ip()))
}

/// Bản async của [`check_public_url_blocking`] (cho lúc mở URL lần đầu).
pub async fn check_public_url(url: &Url) -> Result<(), WebError> {
    let Some((h, port)) = screen_url(url, false)? else {
        return Ok(());
    };
    let addrs = tokio::net::lookup_host((h.as_str(), port))
        .await
        .map_err(|e| WebError::Network(format!("không phân giải được tên miền ({e})")))?;
    screen_addrs(addrs.map(|a| a.ip()))
}

pub fn is_internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || o[0] == 0
        }
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return is_internal_ip(IpAddr::V4(m));
            }
            let s = v.segments();
            v.is_loopback() || v.is_unspecified() || v.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80
        }
    }
}

// ---------- charset ----------

pub fn decode_html(bytes: &[u8], content_type: &str) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[bom_len..]).0.into_owned();
    }
    let header = charset_in(content_type);
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_string();
    let meta = meta_charset(&head);
    let label = header.or(meta);
    if let Some(enc) = label.as_deref().and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes())) {
        return enc.decode_without_bom_handling(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

fn charset_in(s: &str) -> Option<String> {
    let l = s.to_ascii_lowercase();
    let i = l.find("charset=")?;
    let v: String = l[i + 8..]
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    (!v.is_empty()).then_some(v)
}

fn meta_charset(head: &str) -> Option<String> {
    let l = head.to_ascii_lowercase();
    let i = l.find("charset")?;
    let rest = l[i + 7..].trim_start().strip_prefix('=')?.trim_start().trim_start_matches(['"', '\'']);
    let v: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!v.is_empty()).then_some(v)
}

// ---------- robots.txt ----------

#[derive(Debug, Default)]
pub struct Robots {
    /// (cho phép?, mẫu đường dẫn)
    rules: Vec<(bool, String)>,
}

impl Robots {
    /// Lấy nhóm khớp `bookup`, không có thì nhóm `*`.
    pub fn parse(text: &str) -> Self {
        type Group = (Vec<String>, Vec<(bool, String)>);
        let mut groups: Vec<Group> = Vec::new();
        let mut agents_open = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((k, v)) = line.split_once(':') else { continue };
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
            match k.as_str() {
                "user-agent" => {
                    if !agents_open || groups.is_empty() {
                        groups.push((Vec::new(), Vec::new()));
                    }
                    groups.last_mut().unwrap().0.push(v.to_ascii_lowercase());
                    agents_open = true;
                }
                "allow" | "disallow" => {
                    agents_open = false;
                    if let Some(g) = groups.last_mut() {
                        if !v.is_empty() {
                            g.1.push((k == "allow", v));
                        }
                    }
                }
                _ => {}
            }
        }
        let pick =
            |name: &str| groups.iter().filter(|g| g.0.iter().any(|a| a == name)).flat_map(|g| g.1.clone()).collect::<Vec<_>>();
        let mut rules = pick("bookup");
        if rules.is_empty() && !groups.iter().any(|g| g.0.iter().any(|a| a == "bookup")) {
            rules = pick("*");
        }
        Self { rules }
    }

    /// Quy tắc khớp dài nhất thắng; hoà thì Allow.
    pub fn allowed(&self, path: &str) -> bool {
        let mut best: Option<(usize, bool)> = None;
        for (allow, pat) in &self.rules {
            if pattern_matches(pat, path) {
                let len = pat.len();
                if best.is_none_or(|(l, a)| len > l || (len == l && *allow && !a)) {
                    best = Some((len, *allow));
                }
            }
        }
        best.map(|(_, a)| a).unwrap_or(true)
    }
}

fn pattern_matches(pat: &str, path: &str) -> bool {
    let (pat, anchored) = match pat.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pat, false),
    };
    let parts: Vec<&str> = pat.split('*').collect();
    let mut pos = 0usize;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            if !path.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if let Some(f) = path[pos..].find(part) {
            pos += f + part.len();
        } else {
            return false;
        }
    }
    !anchored || pos == path.len() || parts.last().is_some_and(|p| p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn robots_rules() {
        let r = Robots::parse(
            "User-agent: *\nDisallow: /private\nAllow: /private/ok\nDisallow: /*.pdf$\n\nUser-agent: other\nDisallow: /\n",
        );
        assert!(r.allowed("/story/1"));
        assert!(!r.allowed("/private/x"));
        assert!(r.allowed("/private/ok/1"));
        assert!(!r.allowed("/a/b.pdf"));
    }

    #[test]
    fn robots_specific_group_wins() {
        let r = Robots::parse("User-agent: *\nDisallow: /\n\nUser-agent: BookUp\nDisallow: /admin\n");
        assert!(r.allowed("/chapter/1"));
        assert!(!r.allowed("/admin/x"));
    }

    #[test]
    fn internal_ips() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.5",
            "172.16.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "0.0.0.0",
        ] {
            assert!(is_internal_ip(s.parse().unwrap()), "{s}");
        }
        for s in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(!is_internal_ip(s.parse().unwrap()), "{s}");
        }
    }

    #[test]
    fn charset_decoding() {
        // windows-1258 khai báo trong header
        let (bytes, _, _) = encoding_rs::WINDOWS_1258.encode("<p>Đây là đơn giá, ăn cơm</p>");
        assert!(decode_html(&bytes, "text/html; charset=windows-1258").contains("Đây là đơn giá, ăn cơm"));
        // khai báo trong <meta>
        let (bytes, _, _) = encoding_rs::WINDOWS_1258.encode("<meta charset=\"windows-1258\"><p>Cơ đưa ăn, đơn</p>");
        assert!(decode_html(&bytes, "text/html").contains("Cơ đưa ăn, đơn"));
        // UTF-8 không khai báo
        assert!(decode_html("<p>Tiếng Việt</p>".as_bytes(), "text/html").contains("Tiếng Việt"));
    }

    #[test]
    fn challenge_detection() {
        assert!(looks_like_challenge("<title>Just a moment...</title>"));
        assert!(looks_like_challenge("<div class=\"g-recaptcha\"></div>"));
        assert!(!looks_like_challenge("<p>Chương 1</p>"));
    }

    #[tokio::test]
    async fn rejects_internal_and_bad_scheme() {
        let f = Fetcher::new(Arc::new(AtomicBool::new(false))).allow_local(false);
        for u in [
            "http://127.0.0.1/x",
            "http://localhost:8080/",
            "http://192.168.1.1/",
            "file:///etc/passwd",
            "ftp://example.com/x",
            "http://[::1]/",
        ] {
            let e = f.get(&Url::parse(u).unwrap(), false).await.unwrap_err();
            assert!(matches!(e, WebError::InvalidUrl(_)), "{u}: {e:?}");
        }
    }

    #[tokio::test]
    async fn kiem_ssrf_dung_chung_cho_cua_so_web() {
        for u in [
            "http://127.0.0.1:8765/health",
            "http://localhost/",
            "http://192.168.0.10/",
            "http://10.0.0.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]/",
            "http://[fe80::1]/",
            "http://nas.local/",
            "file:///C:/x",
            "javascript:alert(1)",
        ] {
            let url = Url::parse(u).unwrap();
            assert!(check_public_url(&url).await.is_err(), "async {u}");
            assert!(check_public_url_blocking(&url).is_err(), "sync {u}");
        }
        let ok = Url::parse("http://93.184.216.34/").unwrap();
        assert!(check_public_url(&ok).await.is_ok());
        assert!(check_public_url_blocking(&ok).is_ok());
    }
}
