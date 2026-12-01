// Trang tải BookUp: nhận diện OS, GitHub Releases API, xem trước tương tác + phím sếp, sáng/tối, đổi ngôn ngữ.
(() => {
  "use strict";

  const REPO = "khanhnv2901/bookup-release";
  const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
  const LATEST_PAGE = `${RELEASES_PAGE}/latest`;
  const API = `https://api.github.com/repos/${REPO}/releases/latest`;

  const T = {
    vi: {
      title: "BookUp — Đọc, dịch, nghe và học từ vựng ngay trong sách",
      download: "Tải BookUp",
      forOs: { windows: "Tải cho Windows", mac: "Tải cho macOS", linux: "Tải cho Linux" },
      macArch: { arm: "Apple Silicon", intel: "Intel" },
      metaVersion: (v, size, note) => `Phiên bản ${v}${size ? ` · ${size}` : ""}${note ? ` · ${note}` : ""}`,
      noteMac: "chạy cả Apple Silicon & Intel",
      noteWinArm: "Windows ARM chạy bản x64 qua giả lập",
      noteMobile: "BookUp là ứng dụng cho máy tính. Hãy mở trang này trên Windows, macOS hoặc Linux để tải.",
      noteLinuxArm: "Chưa có bản Linux ARM64; bản x86-64 dưới đây chỉ chạy trên CPU x86-64.",
      noRelease: "Chưa có bản phát hành công khai. Bấm nút để xem trang phát hành trên GitHub.",
      apiFail: "Không lấy được danh sách bản tải tự động, nút sẽ mở trang phát hành trên GitHub.",
      releaseLine: (v, d) => `Bản mới nhất: v${v}${d ? ` · phát hành ${d}` : ""}.`,
      none: "Chưa có file cho hệ điều hành này.",
      kinds: {
        nsis: "Trình cài đặt (.exe)",
        msi: "MSI (cho quản trị viên)",
        dmg: "Ảnh đĩa (.dmg)",
        appimage: "AppImage (chạy ngay)",
        deb: "Gói .deb (Ubuntu/Debian)",
        rpm: "Gói .rpm (Fedora/openSUSE)",
      },
      locale: "vi-VN",
    },
    en: {
      title: "BookUp — Read, translate, listen and master vocabulary",
      download: "Download BookUp",
      forOs: { windows: "Download for Windows", mac: "Download for macOS", linux: "Download for Linux" },
      macArch: { arm: "Apple Silicon", intel: "Intel" },
      metaVersion: (v, size, note) => `Version ${v}${size ? ` · ${size}` : ""}${note ? ` · ${note}` : ""}`,
      noteMac: "universal Apple Silicon & Intel",
      noteWinArm: "Windows on ARM runs the x64 build via emulation",
      noteMobile: "BookUp is a desktop app. Open this page on Windows, macOS or Linux to download.",
      noteLinuxArm: "There is no Linux ARM64 build yet; the x86-64 files below only run on x86-64 CPUs.",
      noRelease: "No public release yet. The button opens the GitHub releases page.",
      apiFail: "Couldn't fetch the download list automatically; the button opens the GitHub releases page.",
      releaseLine: (v, d) => `Latest release: v${v}${d ? ` · published ${d}` : ""}.`,
      none: "No file for this operating system yet.",
      kinds: {
        nsis: "Installer (.exe)",
        msi: "MSI (for administrators)",
        dmg: "Disk image (.dmg)",
        appimage: "AppImage (runs directly)",
        deb: ".deb package (Ubuntu/Debian)",
        rpm: ".rpm package (Fedora/openSUSE)",
      },
      locale: "en-US",
    },
  };

  // Dữ liệu cho sân khấu xem trước tương tác ở Hero.
  const SHOTS = {
    bilingual: {
      src: "img/shot-bilingual.png",
      dark: false,
      title: { vi: "BookUp — Song ngữ · The Lantern Keeper", en: "BookUp — Bilingual · The Lantern Keeper" },
      alt: {
        vi: "Chế độ đọc song ngữ hai cột của BookUp: bản gốc tiếng Anh bên trái, bản dịch tiếng Việt bên phải",
        en: "BookUp bilingual reading mode: English original on the left, Vietnamese translation on the right",
      },
      caption: {
        vi: "Đọc song ngữ hai cột: bản gốc và bản dịch đối chiếu từng đoạn, đổi chiều Việt ↔ Anh linh hoạt cho từng cuốn sách.",
        en: "Side-by-side bilingual view: original and translation aligned paragraph by paragraph, supporting both EN → VI and VI → EN.",
      },
    },
    notes: {
      src: "img/shot-notes.png",
      dark: false,
      title: { vi: "BookUp — Tô sáng & Ghi chú", en: "BookUp — Highlights & Notes" },
      alt: {
        vi: "Bôi đen đoạn văn để dịch nhanh, nghe đoạn, tô sáng 4 màu và viết ghi chú lề trong BookUp",
        en: "Select text to translate, listen, highlight in 4 colors and write margin notes in BookUp",
      },
      caption: {
        vi: "Bôi đen bất kỳ cụm từ nào để dịch nhanh, nghe đọc, tô sáng 4 màu hoặc ghi chú — lọc theo màu và xuất ra Markdown.",
        en: "Highlight in 4 colors, translate or listen to any selection, filter notes in the sidebar, and export cleanly to Markdown.",
      },
    },
    vocab: {
      src: "img/shot-vocab.jpg",
      dark: false,
      title: { vi: "BookUp — Ôn từ vựng (SM-2)", en: "BookUp — Vocabulary Review (SM-2)" },
      alt: {
        vi: "Thẻ ôn từ vựng lặp lại ngắt quãng SM-2 trong BookUp kèm câu ví dụ trích trực tiếp từ sách",
        en: "SM-2 spaced repetition flashcard review in BookUp with original book example sentences",
      },
      caption: {
        vi: "Lưu từ mới kèm nguyên câu ví dụ trong sách, ôn mỗi ngày với lịch SM-2 (Quên / Khó / Nhớ / Dễ) hoặc xuất thẳng sang Anki.",
        en: "Save words with their real book sentence, review daily with SM-2 spaced repetition, or export directly to Anki TSV and CSV.",
      },
    },
    player: {
      src: "img/shot-player.png",
      dark: true,
      title: { vi: "BookUp — Sách nói offline & Chế độ tối", en: "BookUp — Offline Audiobook & Dark Mode" },
      alt: {
        vi: "Trình phát sách nói kiểu nhạc trong BookUp ở giao diện tối, kèm hẹn giờ tắt và gạch chân từ vựng đã lưu",
        en: "Music-style offline audiobook player in BookUp dark mode with sleep timer and saved vocabulary underlines",
      },
      caption: {
        vi: "Nghe offline bằng VieNeu (tiếng Việt) và Kokoro (tiếng Anh) ngay trên máy: tua 10 giây, tốc độ đọc, hẹn giờ tắt, xuất MP3.",
        en: "Listen offline with VieNeu (Vietnamese) and Kokoro (English): 10s seek, playback speed, sleep timer and chapter MP3 export.",
      },
    },
    library: {
      src: "img/shot-library.png",
      dark: false,
      title: { vi: "BookUp — Thư viện sách", en: "BookUp — Library" },
      alt: {
        vi: "Thư viện BookUp với thanh dán link web, mục Tiếp tục đọc, thẻ nhắc từ vựng cần ôn và bộ lọc",
        en: "BookUp library with web link bar, Continue reading banner, daily vocabulary due reminder and filters",
      },
      caption: {
        vi: "Dán link bài báo/truyện web, tiếp tục đọc hoặc nghe trong 1 cú bấm, thấy ngay số từ cần ôn hôm nay và lọc theo OCR/bản dịch.",
        en: "Paste web links, jump back into reading or listening in one click, see daily vocabulary due, and filter by translation or OCR.",
      },
    },
    disguise: {
      src: "img/shot-disguise.png",
      dark: false,
      title: { vi: "bao_cao_chi_phi_q4.xlsx — Excel", en: "bao_cao_chi_phi_q4.xlsx — Excel" },
      alt: {
        vi: "Giao diện ngụy trang bảng tính Excel của BookUp khi bật phím sếp",
        en: "BookUp spreadsheet disguise skin activated via Boss Key",
      },
      caption: {
        vi: "Chế độ ngụy trang đang bật! Trong app thật, bấm ` hoặc F12 bất kỳ lúc nào để chuyển qua lại tức thì mà vẫn giữ nguyên đoạn đang đọc.",
        en: "Disguise active! In the real app, press ` or F12 anytime to switch instantly between your book and Excel, VS Code, Email, or Chat.",
      },
    },
  };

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
    set(k, v) { try { localStorage.setItem(k, v); } catch { /* ignore */ } },
  };

  let lang = store.get("bookup-lang") === "en" ? "en" : "vi";
  let release = null;
  let release_state = "loading";
  let platform = { os: "other", arch: "x64" };
  let activeShot = "bilingual";
  let disguised = false;

  // ---------- Theme ----------
  function systemDark() {
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
  }
  function applyTheme(theme) {
    if (theme === "light" || theme === "dark") {
      document.documentElement.dataset.theme = theme;
    } else {
      delete document.documentElement.dataset.theme;
    }
    const isDark = theme ? theme === "dark" : systemDark();
    const btn = $("#theme-toggle");
    if (btn) btn.setAttribute("aria-pressed", String(isDark));
  }
  function initTheme() {
    applyTheme(store.get("bookup-theme"));
    const btn = $("#theme-toggle");
    if (!btn) return;
    btn.addEventListener("click", () => {
      const cur = document.documentElement.dataset.theme;
      const isDark = cur ? cur === "dark" : systemDark();
      const next = isDark ? "light" : "dark";
      store.set("bookup-theme", next);
      applyTheme(next);
    });
  }

  // ---------- Platform detection ----------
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
      } catch { /* fallback to UA */ }
    }
    return { os, arch };
  }

  // ---------- Releases ----------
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

  // ---------- Interactive Showcase + Boss Key ----------
  function renderStage() {
    const key = disguised ? "disguise" : activeShot;
    const item = SHOTS[key] || SHOTS.bilingual;
    const stage = $("#stage-frame");
    const vp = $("#stage-viewport");
    const img = $("#stage-img");
    const title = $("#stage-title");
    const cap = $("#stage-caption");
    const badge = $("#stage-badge");
    const bossBtn = $("#boss-toggle");

    if (stage) {
      stage.classList.toggle("is-disguised", disguised);
      stage.setAttribute("aria-labelledby", `sc-tab-${activeShot}`);
    }
    if (vp) vp.classList.toggle("is-dark-shot", Boolean(item.dark));
    if (badge) badge.hidden = !disguised;
    if (title) title.textContent = item.title[lang];
    if (cap) cap.textContent = item.caption[lang];

    if (img) {
      img.alt = item.alt[lang];
      if (!img.getAttribute("src").endsWith(item.src)) {
        img.classList.add("is-swapping");
        img.src = item.src;
        img.onload = () => img.classList.remove("is-swapping");
        setTimeout(() => img.classList.remove("is-swapping"), 220);
      }
    }

    if (bossBtn) {
      bossBtn.setAttribute("aria-pressed", String(disguised));
      const off = $(".boss-label-off", bossBtn);
      const on = $(".boss-label-on", bossBtn);
      if (off) off.hidden = disguised;
      if (on) on.hidden = !disguised;
    }

    $$(".stage-tabs [role='tab']").forEach((b) => {
      const on = !disguised && b.dataset.shot === activeShot;
      b.setAttribute("aria-selected", String(on));
      b.tabIndex = b.dataset.shot === activeShot ? 0 : -1;
    });
  }

  function initShowcase() {
    const tabs = $$(".stage-tabs [role='tab']");
    tabs.forEach((b, i) => {
      b.addEventListener("click", () => {
        activeShot = b.dataset.shot;
        disguised = false;
        renderStage();
      });
      b.addEventListener("keydown", (e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!d) return;
        e.preventDefault();
        const next = tabs[(i + d + tabs.length) % tabs.length];
        activeShot = next.dataset.shot;
        disguised = false;
        renderStage();
        next.focus();
      });
    });

    const bossBtn = $("#boss-toggle");
    if (bossBtn) {
      bossBtn.addEventListener("click", () => {
        disguised = !disguised;
        renderStage();
      });
    }

    const scrollBtn = $("#try-boss-scroll");
    if (scrollBtn) {
      scrollBtn.addEventListener("click", () => {
        disguised = true;
        renderStage();
        const target = $("#preview");
        if (target) target.scrollIntoView({ behavior: "smooth", block: "center" });
      });
    }

    // Phím nóng ` giống hệt BookUp thật để người xem thử cảm giác phím sếp ngay trên trang.
    document.addEventListener("keydown", (e) => {
      if (e.key !== "`" || e.ctrlKey || e.metaKey || e.altKey) return;
      const tag = (e.target && e.target.tagName) || "";
      if (["INPUT", "TEXTAREA", "SELECT"].includes(tag)) return;
      e.preventDefault();
      disguised = !disguised;
      renderStage();
    });
  }

  // ---------- Main Render ----------
  function render() {
    const t = T[lang];
    document.documentElement.lang = lang;
    document.documentElement.dataset.lang = lang;
    document.title = t.title;
    renderStage();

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
          a.href = RELEASES_PAGE; a.rel = "noopener";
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

  // ---------- First-launch OS tabs ----------
  function selectTab(name, focus) {
    $$('#first-run [role="tab"]').forEach((b) => {
      const on = b.dataset.tab === name;
      b.setAttribute("aria-selected", String(on));
      b.tabIndex = on ? 0 : -1;
      $(`#panel-${b.dataset.tab}`).hidden = !on;
      if (on && focus) b.focus();
    });
  }
  function initTabs() {
    const tabs = $$('#first-run [role="tab"]');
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
    setShot(key) { if (SHOTS[key]) { activeShot = key; disguised = false; renderStage(); } },
    setDisguise(on) { disguised = Boolean(on); renderStage(); },
  };

  async function init() {
    initTheme();
    initShowcase();
    initTabs();
    $("#lang-toggle").addEventListener("click", () => {
      lang = lang === "vi" ? "en" : "vi";
      store.set("bookup-lang", lang);
      render();
    });
    render();
    platform = await detectPlatform();
    if (["mac", "linux"].includes(platform.os)) selectTab(platform.os);
    render();
    await loadRelease();
    render();
  }
  init();
})();
