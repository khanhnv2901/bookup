// Trang tải BookUp: nhận diện OS, lấy link từ GitHub Releases API (có dự phòng), đổi ngôn ngữ, tab hướng dẫn.
(() => {
  "use strict";

  const REPO = "khanhnv2901/bookup-release";
  const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
  const LATEST_PAGE = `${RELEASES_PAGE}/latest`;
  const API = `https://api.github.com/repos/${REPO}/releases/latest`;

  const T = {
    vi: {
      download: "Tải BookUp",
      forOs: { windows: "Tải cho Windows", mac: "Tải cho macOS", linux: "Tải cho Linux" },
      macArch: { arm: "Apple Silicon", intel: "Intel" },
      metaVersion: (v, size, note) => `Phiên bản ${v}${size ? ` · ${size}` : ""}${note ? ` · ${note}` : ""}`,
      noteMac: "một bản chạy cho cả Apple Silicon và Intel",
      noteWinArm: "Windows ARM chạy bản x64 qua giả lập",
      noteMobile: "BookUp là ứng dụng cho máy tính. Hãy mở trang này trên Windows, macOS hoặc Linux để tải.",
      noteLinuxArm: "Chưa có bản Linux ARM64; bản x86-64 dưới đây chỉ chạy trên CPU x86-64.",
      noRelease: "Chưa có bản phát hành công khai. Bấm nút để xem trang phát hành trên GitHub.",
      apiFail: "Không lấy được danh sách bản tải tự động, nút sẽ mở trang phát hành trên GitHub.",
      releaseLine: (v, d) => `Bản mới nhất: ${v}${d ? `, phát hành ${d}` : ""}.`,
      none: "Chưa có file cho hệ điều hành này.",
      kinds: { nsis: "Trình cài đặt (.exe)", msi: "MSI (cho quản trị viên)", dmg: "Ảnh đĩa (.dmg)", appimage: "AppImage (chạy ngay)", deb: "Gói .deb (Ubuntu/Debian)", rpm: "Gói .rpm (Fedora/openSUSE)" },
      locale: "vi-VN",
    },
    en: {
      download: "Download BookUp",
      forOs: { windows: "Download for Windows", mac: "Download for macOS", linux: "Download for Linux" },
      macArch: { arm: "Apple Silicon", intel: "Intel" },
      metaVersion: (v, size, note) => `Version ${v}${size ? ` · ${size}` : ""}${note ? ` · ${note}` : ""}`,
      noteMac: "one build runs on both Apple Silicon and Intel",
      noteWinArm: "Windows on ARM runs the x64 build via emulation",
      noteMobile: "BookUp is a desktop app. Open this page on Windows, macOS or Linux to download.",
      noteLinuxArm: "There is no Linux ARM64 build yet; the x86-64 files below only run on x86-64 CPUs.",
      noRelease: "No public release yet. The button opens the GitHub releases page.",
      apiFail: "Couldn't fetch the download list automatically; the button opens the GitHub releases page.",
      releaseLine: (v, d) => `Latest version: ${v}${d ? `, released ${d}` : ""}.`,
      none: "No file for this operating system yet.",
      kinds: { nsis: "Installer (.exe)", msi: "MSI (for administrators)", dmg: "Disk image (.dmg)", appimage: "AppImage (runs directly)", deb: ".deb package (Ubuntu/Debian)", rpm: ".rpm package (Fedora/openSUSE)" },
      locale: "en-US",
    },
  };

  // Loại file → hệ điều hành + thứ tự ưu tiên khi chọn nút chính.
  const KINDS = [
    { kind: "nsis", os: "windows", test: /(setup)\.exe$/i, main: true },
    { kind: "msi", os: "windows", test: /\.msi$/i },
    { kind: "dmg", os: "mac", test: /\.dmg$/i, main: true },
    { kind: "appimage", os: "linux", test: /\.AppImage$/i, main: true },
    { kind: "deb", os: "linux", test: /\.deb$/i },
    { kind: "rpm", os: "linux", test: /\.rpm$/i },
  ];

  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch { /* bỏ qua */ } },
  };

  let lang = store.get("bookup-lang") === "en" ? "en" : "vi";
  let release = null; // { version, date, assets: [{kind, os, url, size, name}] }
  let release_state = "loading"; // loading | ok | none | error
  let platform = { os: "other", arch: "x64" };

  // ---------- Nhận diện hệ điều hành / kiến trúc ----------
  async function detectPlatform() {
    const ua = navigator.userAgent || "";
    let os = "other";
    if (/android/i.test(ua)) os = "android";
    else if (/iphone|ipad|ipod/i.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) os = "ios";
    else if (/windows/i.test(ua)) os = "windows";
    else if (/mac/i.test(ua)) os = "mac";
    else if (/linux|x11|cros/i.test(ua)) os = "linux";

    let arch = /arm|aarch64/i.test(ua) ? "arm" : "x64";
    const uad = navigator.userAgentData;
    if (uad) {
      try {
        const hi = await uad.getHighEntropyValues(["architecture", "platform"]);
        const p = (hi.platform || uad.platform || "").toLowerCase();
        if (p.includes("windows")) os = "windows";
        else if (p.includes("mac")) os = "mac";
        else if (p.includes("linux") || p.includes("chrome")) os = "linux";
        if (hi.architecture) arch = /arm/i.test(hi.architecture) ? "arm" : "x64";
      } catch { /* dùng kết quả từ userAgent */ }
    }
    return { os, arch };
  }

  // ---------- Bản phát hành ----------
  function parseRelease(data) {
    const assets = [];
    for (const a of data.assets || []) {
      const k = KINDS.find((x) => x.test.test(a.name));
      if (k) assets.push({ ...k, url: a.browser_download_url, size: a.size, name: a.name });
    }
    return { version: String(data.tag_name || "").replace(/^v/, ""), date: data.published_at, assets };
  }

  async function loadRelease() {
    try {
      const ctl = new AbortController();
      const timer = setTimeout(() => ctl.abort(), 8000);
      const res = await fetch(API, { headers: { Accept: "application/vnd.github+json" }, signal: ctl.signal });
      clearTimeout(timer);
      if (res.status === 404) { release_state = "none"; return; }
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      release = parseRelease(await res.json());
      release_state = release.assets.length ? "ok" : "none";
    } catch {
      release_state = "error";
    }
  }

  const fmtSize = (n) => (n ? `${(n / 1048576).toFixed(n > 1e8 ? 0 : 1).replace(".", lang === "vi" ? "," : ".")} MB` : "");
  const fmtDate = (iso) => (iso ? new Date(iso).toLocaleDateString(T[lang].locale, { year: "numeric", month: "long", day: "numeric" }) : "");

  // ---------- Hiển thị ----------
  function render() {
    const t = T[lang];
    document.documentElement.lang = lang;
    document.documentElement.dataset.lang = lang;
    $$("img[data-alt-vi]").forEach((img) => (img.alt = img.dataset[`alt${lang === "vi" ? "Vi" : "En"}`]));
    document.title = lang === "vi" ? "BookUp — Đọc, dịch và nghe sách" : "BookUp — Read, translate and listen to books";

    const main = $("#dl-main"), label = $("#dl-label"), meta = $("#dl-meta"), note = $("#dl-note");
    const desktop = ["windows", "mac", "linux"].includes(platform.os);
    const assets = (release && release.assets) || [];
    const pick = desktop && assets.find((a) => a.os === platform.os && a.main);

    note.hidden = true;
    if (pick) {
      main.href = pick.url;
      label.textContent = platform.os === "mac" ? `${t.forOs.mac} (${t.macArch[platform.arch]})` : t.forOs[platform.os];
      const extra = platform.os === "mac" ? t.noteMac : platform.os === "windows" && platform.arch === "arm" ? t.noteWinArm : "";
      meta.textContent = t.metaVersion(release.version, fmtSize(pick.size), extra);
      if (platform.os === "linux" && platform.arch === "arm") { note.textContent = t.noteLinuxArm; note.hidden = false; }
    } else {
      main.href = LATEST_PAGE;
      label.textContent = desktop ? t.forOs[platform.os] : t.download;
      meta.textContent = release_state === "loading" ? "" : release_state === "none" ? t.noRelease : release_state === "error" ? t.apiFail : "";
    }
    if (!desktop && platform.os !== "other") { note.textContent = t.noteMobile; note.hidden = false; }

    // Danh sách tất cả file
    $$("[data-files]").forEach((ul) => {
      const os = ul.dataset.files;
      ul.replaceChildren();
      const list = assets.filter((a) => a.os === os);
      if (!list.length) {
        const li = document.createElement("li");
        li.className = "empty";
        li.textContent = release_state === "loading" ? "…" : t.none;
        if (release_state !== "loading") {
          const a = document.createElement("a");
          a.href = RELEASES_PAGE; a.rel = "noopener"; a.className = "";
          a.style.cssText = "display:inline;border:0;padding:0;min-height:0";
          a.textContent = " GitHub →";
          li.append(a);
        }
        ul.append(li);
        return;
      }
      for (const a of list) {
        const li = document.createElement("li");
        const link = document.createElement("a");
        link.href = a.url; link.rel = "noopener";
        const k = document.createElement("span"); k.className = "kind"; k.textContent = t.kinds[a.kind];
        const s = document.createElement("span"); s.className = "size"; s.textContent = fmtSize(a.size);
        link.append(k, s);
        li.append(link);
        ul.append(li);
      }
    });
    $$(".dl").forEach((el) => el.classList.toggle("current", desktop && el.dataset.os === platform.os));

    const line = $("#release-line");
    if (release_state === "ok") line.textContent = t.releaseLine(release.version, fmtDate(release.date));
    else if (release_state === "loading") line.textContent = lang === "vi" ? "Đang lấy thông tin bản phát hành…" : "Fetching release info…";
    else line.textContent = release_state === "none" ? t.noRelease : t.apiFail;
  }

  // ---------- Tab hướng dẫn ----------
  function selectTab(name, focus) {
    $$('[role="tab"]').forEach((b) => {
      const on = b.dataset.tab === name;
      b.setAttribute("aria-selected", String(on));
      b.tabIndex = on ? 0 : -1;
      $(`#panel-${b.dataset.tab}`).hidden = !on;
      if (on && focus) b.focus();
    });
  }
  function initTabs() {
    const tabs = $$('[role="tab"]');
    tabs.forEach((b, i) => {
      b.addEventListener("click", () => selectTab(b.dataset.tab));
      b.addEventListener("keydown", (e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (d) { e.preventDefault(); selectTab(tabs[(i + d + tabs.length) % tabs.length].dataset.tab, true); }
      });
    });
  }

  // Cho kiểm thử/gỡ lỗi: window.__bookup.setRelease(jsonCủaGitHub)
  window.__bookup = {
    setRelease(data) { release = parseRelease(data); release_state = release.assets.length ? "ok" : "none"; render(); },
    setPlatform(p) { platform = p; selectTab(p.os === "mac" ? "mac" : p.os === "linux" ? "linux" : "windows"); render(); },
  };

  async function init() {
    $("#lang-toggle").addEventListener("click", () => {
      lang = lang === "vi" ? "en" : "vi";
      store.set("bookup-lang", lang);
      render();
    });
    initTabs();
    render();
    platform = await detectPlatform();
    if (["mac", "linux"].includes(platform.os)) selectTab(platform.os);
    render();
    await loadRelease();
    render();
  }
  init();
})();
