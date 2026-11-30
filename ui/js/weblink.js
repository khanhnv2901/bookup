// "Đọc từ link": ô dán link, hộp xem trước, tiến độ/Dừng, cập nhật chương mới (docs/WEB-IMPORT.md §7).
import { api } from './api.js';
import { state, emit } from './state.js';
import { h, clear, icon, toast, toastError, errMsg, $ } from './util.js';

let urlText = '';
let busy = false;
let current = null;      // { setProgress(p) } của hộp đang chạy tác vụ
let deps = { refresh: async () => {} };

/** Lỗi từ backend: tiền tố `web-blocked:` = "Mở trang trong app" có thể giúp. */
function parseErr(e) {
  const m = errMsg(e);
  return m.startsWith('web-blocked:') ? { blocked: true, msg: m.slice('web-blocked:'.length) } : { blocked: false, msg: m };
}

// ---------- ô dán link ----------
export function linkBar(d) {
  if (d) deps = d;
  const input = h('input', {
    type: 'text', id: 'link-input', placeholder: 'Dán link bài báo hoặc truyện…', value: urlText, spellcheck: 'false', autocomplete: 'off',
    'aria-label': 'Link bài báo hoặc truyện', oninput: (e) => { urlText = e.target.value; },
  });
  const go = () => { const u = urlText.trim(); if (u) startPreview(u); else input.focus(); };
  return h('form', { class: 'linkbar', onsubmit: (e) => { e.preventDefault(); go(); } },
    icon('globe'), input,
    h('button', { class: 'btn btn-primary', type: 'submit' }, 'Đọc'));
}

/** Gắn một lần: Ctrl+V ở Thư viện mà clipboard là link thì điền vào ô (không tự đọc clipboard khi chưa nhấn Ctrl+V). */
export function setupLinkPaste() {
  document.addEventListener('paste', (e) => {
    if (state.view !== 'library' || document.querySelector('.modal-back')) return;
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
    const txt = (e.clipboardData?.getData('text') || '').trim();
    if (!/^https?:\/\/\S+$/i.test(txt)) return;
    e.preventDefault();
    urlText = txt;
    const input = $('#link-input');
    if (input) { input.value = txt; input.focus(); input.select(); }
  });
  api.onImportProgress((p) => { if (p && p.stage === 'web' && current) current.setProgress(p); });
  api.onWebCaptured((r) => onCaptured(r));
}

// ---------- khung hộp thoại ----------
function makeModal() {
  const body = h('div', { class: 'web-modal-body' });
  const back = h('div', { class: 'modal-back', onclick: (e) => { if (e.target === back && !busy) close(); } },
    h('div', { class: 'modal web-modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Đọc từ link' }, body));
  const close = () => { back.remove(); if (current && current.m === api_) current = null; };
  const api_ = { body, close, back };
  back.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !busy) { e.stopPropagation(); close(); } });
  $('#modals').append(back);
  return api_;
}

function show(m, ...kids) { clear(m.body); m.body.append(...kids); const f = m.body.querySelector('input, .btn-primary'); if (f) f.focus(); }

function showWorking(m, text, { stoppable = true } = {}) {
  const bar = h('i', { style: { width: '0%' } });
  const msg = h('div', { class: 'msg' }, text);
  const head = h('div', { class: 'head' }, h('span', { class: 'spinner' }), h('span', { class: 'ttl' }, text));
  const stop = h('button', { class: 'btn', onclick: () => { stop.disabled = true; stop.textContent = 'Đang dừng…'; api.webCancel().catch(() => {}); } }, 'Dừng');
  show(m, head, h('div', { class: 'bar' }, bar), msg, stoppable ? h('div', { class: 'modal-actions' }, stop) : null);
  current = {
    m,
    setProgress: (p) => {
      const pct = p.total ? Math.min(100, Math.round((p.current / p.total) * 100)) : 0;
      bar.style.width = pct + '%';
      msg.textContent = p.message || '';
    },
  };
}

function showError(m, text, extra = []) {
  show(m, h('h2', null, 'Không đọc được trang'), h('p', { class: 'errtxt' }, text),
    h('div', { class: 'modal-actions' }, ...extra, h('button', { class: 'btn btn-primary', onclick: m.close }, 'Đóng')));
}

function showBlocked(m, reason, url, bookId = null) {
  show(m, h('h2', null, 'Trang này không cho tải tự động'), h('p', { class: 'errtxt' }, reason),
    h('p', { class: 'hint' }, 'Bạn có thể tự mở trang trong BookUp, qua bước kiểm tra nếu có, rồi bấm "Lấy nội dung trang này". BookUp không tự vượt bước kiểm tra.'),
    h('div', { class: 'modal-actions' },
      h('button', { class: 'btn', onclick: m.close }, 'Đóng'),
      h('button', { class: 'btn btn-primary', onclick: async () => {
        try { await api.webOpenWindow(url, bookId); m.close(); } catch (e) { toastError('Không mở được cửa sổ', e); }
      } }, icon('globe'), 'Mở trang trong app')));
}

// ---------- xem trước ----------
async function startPreview(url) {
  if (busy) { toast('Đang lấy một trang khác, vui lòng đợi.'); return; }
  busy = true;
  const m = makeModal();
  showWorking(m, 'Đang đọc trang…');
  try {
    const pv = await api.webPreview(url);
    busy = false;
    if (pv.blocked) showBlocked(m, pv.blocked, pv.url || url, pv.existing_id);
    else showPreview(m, pv, url);
  } catch (e) {
    busy = false;
    const { blocked, msg } = parseErr(e);
    if (blocked) showBlocked(m, msg, url); else showError(m, msg);
  }
}

function numInput(value, min, max, id) {
  return h('input', { type: 'number', id, value: String(value), min: String(min), max: String(max), class: 'wp-num', 'aria-label': id });
}

function showPreview(m, pv, pastedUrl) {
  const isSerial = pv.kind === 'serial';
  const meta = [pv.site, pv.author, isSerial && pv.first_chapter_title ? pv.first_chapter_title : null].filter(Boolean).join(' · ');
  const children = [
    h('div', { class: 'wp-site' }, icon('globe', 15), pv.site || 'Trang web', pv.kind === 'serial' ? h('span', { class: 'tag' }, 'Truyện nhiều chương') : pv.kind === 'book' ? h('span', { class: 'tag' }, 'Sách (EPUB)') : h('span', { class: 'tag plain' }, 'Bài đơn')),
    h('h2', { class: 'wp-title' }, pv.title || 'Không có tiêu đề'),
    meta ? h('div', { class: 'wp-meta' }, meta) : null,
  ];
  if (pv.existing_id) {
    children.push(h('div', { class: 'wp-existing' }, 'Link này đã có trong thư viện của bạn.',
      h('button', { class: 'btn btn-sm', onclick: () => { m.close(); emit('open-book', { id: pv.existing_id }); } }, 'Mở sách')));
  }
  if (pv.paragraphs_preview?.length) children.push(h('div', { class: 'wp-paras' }, pv.paragraphs_preview.map((p) => h('p', null, p))));
  else if (pv.epub) children.push(h('p', { class: 'hint' }, 'Trang này có EPUB chính thức; BookUp sẽ tải EPUB về và nhập như một cuốn sách.'));

  const run = (mode, opts) => runImport(m, pastedUrl, mode, opts);
  const actions = h('div', { class: 'wp-actions' });
  if (pv.kind === 'book') {
    actions.append(h('button', { class: 'btn btn-primary', onclick: () => run('single') }, 'Tải sách về thư viện'));
  } else if (!isSerial) {
    actions.append(h('button', { class: 'btn btn-primary', onclick: () => run('single') }, 'Đọc ngay'));
  } else {
    const n = numInput(50, 1, 2000, 'wp-n');
    actions.append(
      h('button', { class: 'btn btn-primary', onclick: () => run('single') }, pv.is_toc ? 'Đọc chương đầu' : 'Đọc chương này'),
      h('div', { class: 'wp-row' }, h('button', { class: 'btn', onclick: () => run('chain', { max: Math.max(1, +n.value || 50) }) }, 'Lấy', ' ', n, ' ', 'chương tiếp'),
        h('span', { class: 'hint' }, 'tính từ chương này')));
    if (pv.toc_count) {
      const from = numInput(1, 1, pv.toc_count, 'wp-from');
      const to = numInput(Math.min(pv.toc_count, 300), 1, pv.toc_count, 'wp-to');
      const total = pv.toc_more ? `${pv.toc_count}+` : String(pv.toc_count);
      actions.append(h('div', { class: 'wp-row' },
        h('button', { class: 'btn', onclick: () => run('toc', { from: Math.max(1, +from.value || 1), to: Math.max(1, +to.value || pv.toc_count) }) }, `Lấy cả truyện (${total} chương)`),
        h('span', { class: 'hint' }, 'hoặc chương ', from, ' đến ', to),
      ));
    }
  }
  actions.append(h('button', { class: 'btn btn-ghost', onclick: m.close }, 'Đóng'));
  children.push(actions);
  show(m, ...children);
}

async function runImport(m, url, mode, opts = {}) {
  if (busy) return;
  busy = true;
  showWorking(m, mode === 'single' ? 'Đang lấy trang…' : 'Đang lấy các chương…');
  try {
    const r = await api.webImport(url, mode, opts);
    busy = false; current = null;
    m.close();
    await deps.refresh();
    announce(r);
  } catch (e) {
    busy = false; current = null;
    const { blocked, msg } = parseErr(e);
    if (blocked) showBlocked(m, msg, url); else showError(m, msg);
  }
}

function announce(r) {
  const meta = r.meta;
  if (r.existing) {
    toast(`"${meta.title}" đã có trong thư viện.`, { kind: 'ok', action: { label: 'Mở sách', run: () => emit('open-book', { id: meta.id }) } });
    return;
  }
  toast(`Đã nhập "${meta.title}" (${meta.chapters} chương).`, { kind: 'ok', ms: 7000, action: { label: 'Đọc ngay', run: () => emit('open-book', { id: meta.id }) } });
  if (r.notice) toast(r.notice, { kind: 'info', ms: 9000 });
}

// ---------- cập nhật chương mới ----------
export async function updateWebBook(b, d) {
  if (d) deps = d;
  if (busy) { toast('Đang lấy một trang khác, vui lòng đợi.'); return; }
  busy = true;
  const m = makeModal();
  showWorking(m, `Đang tìm chương mới của "${b.title}"…`);
  try {
    const r = await api.webUpdate(b.id);
    busy = false; current = null;
    m.close();
    await deps.refresh();
    toast(r.added > 0 ? `Đã thêm ${r.added} chương mới vào "${b.title}".` : `"${b.title}" chưa có chương mới.`, { kind: r.added > 0 ? 'ok' : 'info', ms: 6000 });
    if (r.notice) toast(r.notice, { kind: 'info', ms: 9000 });
  } catch (e) {
    busy = false; current = null;
    const { blocked, msg } = parseErr(e);
    if (blocked) showBlocked(m, msg, b.web?.url || '', b.id); else showError(m, msg);
  }
}

// ---------- cửa sổ "Mở trang trong app" đã lấy xong một trang ----------
async function onCaptured(r) {
  await deps.refresh();
  const meta = r.meta;
  toast(r.created ? `Đã lấy "${meta.title}".` : `Đã thêm chương vào "${meta.title}" (${meta.chapters} chương).`, {
    kind: 'ok', ms: 8000, action: { label: 'Đọc ngay', run: () => emit('open-book', { id: meta.id }) },
  });
  if (r.created && r.kind === 'serial' && meta.web?.can_update) {
    toast('Đây là truyện nhiều chương. Thử tải tự động các chương sau?', {
      kind: 'info', ms: 12000, action: { label: 'Thử tải tiếp', run: () => updateWebBook(meta) },
    });
  }
}
