// Tiện ích dùng chung: DOM, lưu trữ cục bộ, toast, biểu tượng, xử lý chữ.

export const $ = (sel, root = document) => root.querySelector(sel);
export const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

/** Tạo phần tử DOM: h('div', {class:'a', onclick}, 'text', child) */
// `el.append(cond ? node : null)` mặc định in chữ "null" ra màn hình; bỏ qua null/undefined/false như h() vẫn làm.
const nativeAppend = Element.prototype.append;
Element.prototype.append = function append(...nodes) {
  return nativeAppend.apply(this, nodes.filter((n) => n != null && n !== false));
};

export function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v == null || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k === 'html') el.innerHTML = v;
      else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
      else if (k === 'dataset') Object.assign(el.dataset, v);
      else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
      else if (v === true) el.setAttribute(k, '');
      else el.setAttribute(k, v);
    }
  }
  append(el, kids);
  return el;
}

function append(el, kids) {
  for (const k of kids.flat(Infinity)) {
    if (k == null || k === false) continue;
    el.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
}

export function clear(el) {
  while (el.firstChild) el.removeChild(el.firstChild);
  return el;
}

export function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

// ---------- lưu trữ cục bộ (luôn bọc try/catch) ----------
export const store = {
  get(key, def) {
    try {
      const v = localStorage.getItem('bookup.' + key);
      return v == null ? def : JSON.parse(v);
    } catch { return def; }
  },
  set(key, val) {
    try { localStorage.setItem('bookup.' + key, JSON.stringify(val)); } catch { /* bỏ qua */ }
  },
};

// ---------- biểu tượng SVG ----------
const ICONS = {
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3.2 3.4 3.2 14.6 0 18M12 3c-3.2 3.4-3.2 14.6 0 18"/>',
  refresh: '<path d="M20 11a8 8 0 0 0-14.6-3.5M4 4v4h4M4 13a8 8 0 0 0 14.6 3.5M20 20v-4h-4"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  gear: '<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>',
  back: '<path d="M15 18l-6-6 6-6"/>',
  next: '<path d="M9 18l6-6-6-6"/>',
  play: '<path d="M7 4.5l12 7.5-12 7.5z" fill="currentColor"/>',
  pause: '<rect x="6" y="5" width="4" height="14" rx="1" fill="currentColor"/><rect x="14" y="5" width="4" height="14" rx="1" fill="currentColor"/>',
  prev: '<path d="M6 5v14"/><path d="M19 5L9 12l10 7z" fill="currentColor"/>',
  skip: '<path d="M18 5v14"/><path d="M5 5l10 7-10 7z" fill="currentColor"/>',
  headphones: '<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><path d="M4 15a2 2 0 0 1 2-2h1v7H6a2 2 0 0 1-2-2zM20 15a2 2 0 0 0-2-2h-1v7h1a2 2 0 0 0 2-2z"/>',
  download: '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
  more: '<circle cx="5" cy="12" r="1.6" fill="currentColor"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/><circle cx="19" cy="12" r="1.6" fill="currentColor"/>',
  list: '<path d="M4 6h16M4 12h16M4 18h10"/>',
  grid: '<rect x="4" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.2"/>',
  check: '<path d="M5 12l5 5 9-10"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  book: '<path d="M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z"/><path d="M5 17a3 3 0 0 1 3-3h11"/>',
  mask: '<path d="M3 3l18 18"/><path d="M10.6 6.1A9 9 0 0 1 12 6c5 0 8.5 4 9.5 6a14 14 0 0 1-3 3.8M6.5 7.5A14 14 0 0 0 2.5 12c1 2 4.5 6 9.5 6a9 9 0 0 0 3-.5"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M5 19l1.5-1.5M17.5 6.5L19 5"/>',
  page: '<path d="M6 3h9l4 4v14H6z"/><path d="M15 3v4h4M9 12h7M9 16h7"/>',
  moon: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>',
  bookmark: '<path d="M7 4h10v16l-5-4-5 4z"/>',
  note: '<path d="M5 5h14v10H10l-4 4v-4H5z"/><path d="M9 9h6M9 12h4"/>',
  pencil: '<path d="M4 20l1-4L16 5l3 3L8 19zM14 7l3 3"/>',
  copy: '<rect x="8" y="8" width="11" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H7a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h1"/>',
  highlighter: '<path d="M14 5l5 5-8 8H6v-5zM4 21h8"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>',
  open: '<path d="M14 4h6v6M20 4l-9 9M18 14v5H5V6h5"/>',
  volume: '<path d="M4 9v6h4l5 4V5L8 9z" fill="currentColor"/><path d="M16.5 8.5a5 5 0 0 1 0 7M19 6a8.5 8.5 0 0 1 0 12"/>',
  mute: '<path d="M4 9v6h4l5 4V5L8 9z" fill="currentColor"/><path d="M17 9l5 6M22 9l-5 6"/>',
  back10: '<path d="M4 12a8 8 0 1 0 2.6-5.9"/><path d="M4 4v4h4"/><text x="12" y="15.5" font-size="7.5" text-anchor="middle" fill="currentColor" stroke="none" font-weight="700">10</text>',
  fwd10: '<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20 4v4h-4"/><text x="12" y="15.5" font-size="7.5" text-anchor="middle" fill="currentColor" stroke="none" font-weight="700">10</text>',
  queue: '<path d="M4 6h12M4 11h12M4 16h6"/><path d="M15 14l6 3.5-6 3.5z" fill="currentColor"/>',
  timer: '<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2.5 2M9.5 3h5"/>',
  convert: '<path d="M4 7h13l-3-3M20 17H7l3 3"/>',
  send: '<path d="M21 3 10 14"/><path d="m21 3-7 18-4-7-7-4 18-7Z"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="1.5" fill="currentColor"/>',
};

export function icon(name, size = 18) {
  const span = document.createElement('span');
  span.className = 'ico';
  span.innerHTML = `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ''}</svg>`;
  return span;
}

// ---------- toast & hộp thoại ----------
export function errMsg(e) {
  if (e == null) return 'Lỗi không xác định';
  if (typeof e === 'string') return e;
  return e.message || String(e);
}

/**
 * Lỗi kỹ thuật → { human, detail }. Quy ước: backend trả "câu tiếng người
chi tiết: ..."; dòng đầu hiện cho người dùng,
 * phần còn lại (và lỗi thô không theo quy ước: URL, mã HTTP, lỗi hệ điều hành) chỉ có trong nút "Sao chép chi tiết".
 */
export function splitError(e) {
  let raw = errMsg(e).trim();
  raw = raw.replace(/^need-component:[\w-]+:/, '').replace(/^no-release:/, '');
  const [first, ...rest] = raw.split('\n');
  let human = first;
  const technical = /https?:\/\/|\bHTTP \d{3}\b|os error|error sending request|dns error|tcp connect|connection (refused|reset|closed)|\b(404|403|401|429|50\d)\b.*(not found|forbidden|unauthorized|error)|(not found|forbidden).*\b(404|403)\b/i.test(first);
  if (technical) {
    if (/https?:\/\/|os error|error sending request|dns|tcp connect|connection|timed out|kết nối|mạng/i.test(first) && !/\b(40\d|50\d)\b/.test(first)) human = 'Không kết nối được mạng. Hãy kiểm tra Internet rồi thử lại.';
    else if (/\b404\b|not found/i.test(first)) human = 'Máy chủ chưa có dữ liệu này.';
    else if (/\b(401|403)\b|forbidden|unauthorized/i.test(first)) human = 'Bị từ chối truy cập. Hãy kiểm tra khóa API hoặc quyền truy cập.';
    else if (/\b429\b/.test(first)) human = 'Dịch vụ đang giới hạn số lượt. Hãy chờ một lúc rồi thử lại.';
    else if (/\b50\d\b/.test(first)) human = 'Máy chủ đang gặp sự cố. Hãy thử lại sau ít phút.';
    else human = 'Có lỗi xảy ra khi kết nối. Hãy thử lại.';
  }
  const detail = technical || rest.length ? raw : '';
  return { human: human || 'Có lỗi xảy ra.', detail };
}

export function copyText(text, msg = 'Đã sao chép chi tiết lỗi.') {
  const done = () => toast(msg, { kind: 'ok', ms: 2500 });
  try { navigator.clipboard.writeText(text).then(done, () => toast('Không sao chép được.', { kind: 'error' })); } catch { toast('Không sao chép được.', { kind: 'error' }); }
}

export function toast(message, opts = {}) {
  const host = $('#toasts');
  if (!host) return;
  const kind = opts.kind || 'info';
  // Cùng một nội dung đang hiện → không xếp thêm toast trùng.
  if ([...host.children].some((t) => t.dataset.msg === message)) return;
  const el = h('div', { class: `toast toast-${kind}`, role: kind === 'error' ? 'alert' : 'status', dataset: { msg: message } });
  el.append(h('div', { class: 'toast-msg' }, message));
  const acts = h('div', { class: 'toast-acts' });
  if (opts.detail) acts.append(h('button', { class: 'link', onclick: () => copyText(opts.detail) }, 'Sao chép chi tiết'));
  if (acts.firstChild) el.append(acts);
  // action: một nút; actions: nhiều nút (vd "Xem bản dịch" / "Xem song ngữ").
  const list = [].concat(opts.actions || [], opts.action || []);
  for (const a of list.slice().reverse()) acts.prepend(h('button', { class: 'link', onclick: () => { a.run(); el.remove(); } }, a.label));
  if (acts.firstChild && !acts.isConnected) el.append(acts);
  const close = h('button', { class: 'toast-x', 'aria-label': 'Đóng', onclick: () => el.remove() }, icon('x', 14));
  el.append(close);
  host.append(el);
  if (kind !== 'error') setTimeout(() => el.remove(), opts.ms || 5000);
}

/** Toast lỗi "nói tiếng người": chỉ câu dễ hiểu; chi tiết kỹ thuật nằm sau nút "Sao chép chi tiết". */
export function toastError(prefix, e, opts = {}) {
  const { human, detail } = splitError(e);
  toast(prefix ? `${prefix}: ${human}` : human, { kind: 'error', ...opts, detail: detail || null });
}

// ---------- hộp thoại dùng chung ----------
let modalSeq = 0;
const modalStack = []; // các hộp thoại đang mở, cái cuối cùng là trên cùng
let modalWired = false;
const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

const topModal = () => {
  // Bỏ các hộp thoại đã bị gỡ khỏi DOM từ bên ngoài (vd bật skin ngụy trang).
  while (modalStack.length && !modalStack[modalStack.length - 1].back.isConnected) modalStack.pop();
  return modalStack[modalStack.length - 1] || null;
};
function focusables(root) {
  return $$(FOCUSABLE, root).filter((el) => !el.closest('[hidden], [inert]') && el.getClientRects().length > 0);
}
function syncInert() {
  const shell = $('#shell');
  const live = modalStack.filter((m) => m.back.isConnected);
  if (shell && !document.querySelector('#skin-layer:not([hidden])')) shell.inert = live.length > 0;
  live.forEach((m, i) => { m.back.inert = i < live.length - 1; }); // chỉ hộp thoại trên cùng nhận tương tác
}
function wireModals() {
  if (modalWired) return;
  modalWired = true;
  document.addEventListener('keydown', (e) => {
    const m = topModal();
    if (!m) return;
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); m.requestClose(); return; }
    if (e.key !== 'Tab') return;
    const list = focusables(m.dialog);
    if (!list.length) { e.preventDefault(); m.dialog.focus(); return; }
    const first = list[0];
    const last = list[list.length - 1];
    if (!m.dialog.contains(document.activeElement)) { e.preventDefault(); first.focus(); }
    else if (e.shiftKey && (document.activeElement === first || document.activeElement === m.dialog)) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }, true);
}

/**
 * Hộp thoại dùng chung: giữ focus bên trong, đặt `inert` cho phần nền, aria-labelledby, Esc để đóng,
 * trả focus về nút đã mở. Nội dung vẽ lại được bằng `modal.set({ title, content, actions })`.
 *
 *   actions: [{ label, kind: 'primary'|'danger', icon, disabled, onClick(modal) }]  (hoặc node có sẵn)
 *   closeGuard(): null → đóng thẳng; { block: true } → bỏ qua Esc; { title, text, okLabel } → hỏi trước khi đóng
 *   onClose(value): gọi đúng một lần khi đóng (value = đối số của modal.close(value); Esc/× cho undefined)
 *   dismissible=false: Esc/× không đóng (chỉ nút trong hộp thoại)   closable: hiện nút × ở góc
 */
export function openModal({ title, content, actions, onClose, size = 'sm', cls = '', backdropClose = false, closable = false, dismissible = true, closeGuard = null } = {}) {
  wireModals();
  const id = `modal-${++modalSeq}`;
  const opener = document.activeElement && document.activeElement !== document.body ? document.activeElement : null;
  const titleEl = h('h2', { id: `${id}-t` });
  const bodyEl = h('div', { class: 'modal-body' });
  const actsEl = h('div', { class: 'modal-actions' });
  const dialog = h('div', { class: `modal ${size === 'sm' ? 'modal-sm ' : ''}${cls}`.trim(), role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': `${id}-t`, tabindex: '-1' });
  const xBtn = closable ? h('button', { class: 'btn btn-ghost btn-icon modal-x', 'aria-label': 'Đóng', title: 'Đóng (Esc)', onclick: () => m.requestClose() }, icon('x')) : null;
  dialog.append(xBtn, titleEl, bodyEl, actsEl);
  const back = h('div', { class: 'modal-back', onmousedown: (e) => { if (e.target === back && backdropClose) m.requestClose(); } }, dialog);
  let closed = false;
  let asking = false;
  const entry = { back, dialog, requestClose: () => m.requestClose() };
  const m = {
    el: dialog,
    set({ title: t, content: c, actions: a, closeGuard: g } = {}) {
      if (g !== undefined) closeGuard = g;
      if (t !== undefined) titleEl.textContent = t;
      if (c !== undefined) { clear(bodyEl); append(bodyEl, [c]); }
      if (a !== undefined) {
        clear(actsEl);
        for (const act of [].concat(a || [])) {
          if (!act) continue;
          if (act instanceof Node) { actsEl.append(act); continue; }
          actsEl.append(h('button', { class: `btn${act.kind ? ' btn-' + act.kind : ''}`, disabled: !!act.disabled, onclick: () => act.onClick?.(m) }, act.icon ? icon(act.icon) : null, act.label));
        }
        actsEl.hidden = !actsEl.firstChild;
      }
    },
    /** Đóng ngay (không hỏi). */
    close(value) {
      if (closed) return;
      closed = true;
      const i = modalStack.indexOf(entry);
      if (i >= 0) modalStack.splice(i, 1);
      back.remove();
      syncInert();
      if (opener && opener.isConnected && !opener.closest('[inert]')) { try { opener.focus({ preventScroll: true }); } catch { /* bỏ qua */ } }
      try { onClose?.(value); } catch (e) { console.error(e); }
    },
    /** Esc / × / bấm nền: tôn trọng dismissible và closeGuard. */
    async requestClose() {
      if (closed || asking || !dismissible) return;
      const g = closeGuard ? closeGuard() : null;
      if (g && g.block) return;
      if (g) {
        asking = true;
        const ok = await confirmBox(g.title, g.text, g.okLabel || 'Đóng', !!g.danger);
        asking = false;
        if (!ok) return;
      }
      m.close(undefined);
    },
    focusFirst() {
      const pick = dialog.querySelector('[data-autofocus]') || dialog.querySelector('.modal-actions .btn-primary, .modal-actions .btn-danger') || focusables(bodyEl)[0] || focusables(actsEl)[0];
      (pick || dialog).focus({ preventScroll: true });
    },
  };
  m.set({ title: title ?? '', content, actions });
  modalStack.push(entry);
  $('#modals').append(back);
  syncInert();
  m.focusFirst();
  return m;
}

/** Hộp thoại xác nhận. Trả Promise<boolean>. */
export function confirmBox(title, text, okLabel = 'Đồng ý', danger = false) {
  return new Promise((resolve) => {
    openModal({
      title, content: h('p', null, text), backdropClose: true,
      actions: [
        { label: 'Hủy', onClick: (m) => m.close(false) },
        { label: okLabel, kind: danger ? 'danger' : 'primary', onClick: (m) => m.close(true) },
      ],
      onClose: (v) => resolve(v === true),
    });
  });
}

// ---------- chữ ----------
export function fmtNum(n) {
  return new Intl.NumberFormat('vi-VN').format(n || 0);
}

/** Tách câu đơn giản (đủ dùng cho skin hiển thị mỗi câu một dòng). */
export function sentences(text) {
  const out = [];
  const re = /[^.!?…。！？]+[.!?…。！？]+["”’')\]]*\s*|[^.!?…。！？]+$/g;
  let m;
  while ((m = re.exec(text))) {
    const s = m[0].trim();
    if (s) out.push(s);
  }
  return out.length ? out : [text];
}

/** Xóa dấu tiếng Việt, đổi thành slug an toàn cho tên file/biến. */
export function slug(s, sep = '_') {
  return String(s || '')
    .normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/đ/g, 'd').replace(/Đ/g, 'D')
    .toLowerCase().replace(/[^a-z0-9]+/g, sep).replace(new RegExp(`^${sep}|${sep}$`, 'g'), '') || 'item';
}

/** Ngắt dòng mềm theo độ rộng cột. */
export function wrap(text, width) {
  const words = text.split(/\s+/);
  const lines = [];
  let cur = '';
  for (const w of words) {
    if ((cur + ' ' + w).trim().length > width) { lines.push(cur); cur = w; } else cur = (cur + ' ' + w).trim();
  }
  if (cur) lines.push(cur);
  return lines;
}

/** RNG xác định (mulberry32) để dữ liệu giả ổn định giữa các lần vẽ. */
export function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a |= 0; a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function hash(str) {
  let x = 2166136261;
  for (let i = 0; i < str.length; i++) { x ^= str.charCodeAt(i); x = Math.imul(x, 16777619); }
  return x >>> 0;
}

export function debounce(fn, ms) {
  let t;
  const f = (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
  f.flush = (...a) => { clearTimeout(t); fn(...a); };
  f.cancel = () => clearTimeout(t);
  return f;
}

export function isTyping(e) {
  const t = e.target;
  return !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable);
}
