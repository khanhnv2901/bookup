// Màn hình Thư viện + hộp tiến độ nhập + hộp thoại Xuất.
import { api } from './api.js';
import { state, emit, langVi } from './state.js';
import { h, clear, icon, toast, toastError, errMsg, splitError, copyText, confirmBox, fmtNum, hash, $ } from './util.js';
import { topbar } from './chrome.js';
import { openExportDialog } from './exportdlg.js';
import { installDialog, installManyDialog, needOcrPack, OCR_ID } from './components.js';
import { linkBar, setupLinkPaste, updateWebBook } from './weblink.js';

const FMT_LABEL = { pdf: 'PDF', epub: 'EPUB', docx: 'DOCX', txt: 'TXT', md: 'MD', html: 'HTML', image: 'Ảnh', images: 'Thư mục ảnh', web: 'Web' };
const STAGE_LABEL = { read: 'Đọc file', extract: 'Trích xuất', ocr: 'Nhận diện chữ (OCR)', layout: 'Dựng chương' };
const COVERS = ['#8a3b22', '#2f5d62', '#4b4a7a', '#6b5b2a', '#3d6b45', '#7a3a58', '#35546e', '#5c4033'];

let imp = null;        // { stage, current, total, message } | { error, hint } | null
let importing = false;
let root = null;

export async function refreshBooks() {
  try { state.books = await api.listBooks(); } catch (e) { toastError('Không tải được thư viện', e); }
}

export async function renderLibrary(host) {
  root = host;
  clear(host);
  host.append(topbar({ view: 'library' }));
  const body = h('div', { class: 'lib-body', id: 'lib-body' });
  host.append(body);
  await refreshBooks();
  paint();
}

function paint() {
  const body = $('#lib-body');
  if (!body || state.view !== 'library') return;
  clear(body);
  const n = state.books.length;
  body.append(h('div', { class: 'lib-head' }, h('h1', null, 'Thư viện'),
    h('span', { class: 'sub' }, n ? `${n} cuốn sách` : '')));
  body.append(importBox());
  body.append(linkBar({ refresh: async () => { await refreshBooks(); if (state.view === 'library') paint(); } }));
  if (!n) {
    body.append(h('div', { class: 'empty' },
      h('h2', null, 'Thư viện còn trống'),
      h('div', null, 'Kéo file sách vào cửa sổ này, hoặc bấm nút bên dưới.'),
      h('div', { class: 'row' },
        h('button', { class: 'btn btn-primary', onclick: addFile }, icon('plus'), 'Thêm sách'),
        h('button', { class: 'btn', onclick: addFolder }, icon('folder'), 'Thêm thư mục ảnh'))));
    return;
  }
  const grid = h('div', { class: 'grid' });
  state.books.forEach((b) => grid.append(card(b)));
  body.append(grid);
}

function importBox() {
  if (!imp) return h('span');
  if (imp.error) {
    return h('div', { class: 'import-box err' },
      h('div', { class: 'head' }, 'Không nhập được sách',
        h('button', { class: 'btn btn-sm btn-ghost', style: { marginLeft: 'auto' }, onclick: () => { imp = null; paint(); } }, 'Đóng')),
      h('div', { class: 'errtxt', style: { whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' } }, splitError(imp.error).human),
      imp.hint ? h('div', { class: 'hint' }, imp.hint) : null,
      splitError(imp.error).detail ? h('button', { class: 'btn btn-sm', style: { marginTop: '8px' }, onclick: () => copyText(imp.error) }, 'Sao chép chi tiết') : null);
  }
  const pct = imp.total ? Math.round((imp.current / imp.total) * 100) : 0;
  return h('div', { class: 'import-box' },
    h('div', { class: 'head' }, h('span', { class: 'spinner' }), `Đang nhập: ${STAGE_LABEL[imp.stage] || imp.stage || '…'}`),
    h('div', { class: 'bar' }, h('i', { style: { width: pct + '%' } })),
    h('div', { class: 'msg' }, imp.message || ''));
}

function hintFor(msg) {
  if (/tesseract|ocr/i.test(msg)) return 'Gợi ý: mở Cài đặt › Nhận diện chữ (OCR) và bấm Tải Tesseract cùng gói ngôn ngữ của sách.';
  if (/mobi|azw|\.doc\b|chưa được hỗ trợ/i.test(msg)) return 'Gợi ý: chuyển sách sang EPUB (Calibre) hoặc DOCX (Word) rồi nhập lại.';
  return 'Kiểm tra file còn nguyên vẹn, không bị khóa mật khẩu, rồi thử lại.';
}

function cover(b) {
  return h('div', { class: 'cover', style: { background: COVERS[hash(b.id) % COVERS.length] } },
    h('span', { class: 'cfmt' }, b.web ? `🌐 ${b.web.site || 'Web'}` : (FMT_LABEL[b.format] || b.format)),
    h('span', { class: 'ct' }, b.title));
}

function card(b) {
  const readPct = readInfo(b).pct;
  const tags = h('div', { class: 'tags' });
  // % đã dịch theo từng ngôn ngữ (đích hiện hành đứng đầu).
  const trs = b.translations.filter(([, p]) => p > 0).sort((a, c) => (c[0] === b.target_lang) - (a[0] === b.target_lang) || a[0].localeCompare(c[0]));
  for (const [l, p] of trs) tags.append(h('span', { class: 'tag', title: `Bản dịch ${langVi(l)}` }, p >= 100 ? `${l.toUpperCase()}: đã dịch xong` : `${l.toUpperCase()}: ${p}%`));
  if (b.ocr_pages > 0) tags.append(h('span', { class: 'tag plain' }, `OCR ${b.ocr_pages} trang`));
  const canUpdate = !!(b.web && b.web.kind === 'serial' && b.web.can_update);
  const refreshBooksUi = { refresh: async () => { await refreshBooks(); if (state.view === 'library') paint(); } };
  const doUpdate = (e) => { e.stopPropagation(); closeMenus(); updateWebBook(b, refreshBooksUi); };

  const menu = h('div', { class: 'menu', hidden: true });
  const wrap = h('div', { class: 'card-menu menu-wrap' },
    h('button', { class: 'btn btn-icon', 'aria-label': 'Menu sách', 'aria-haspopup': 'menu', 'aria-expanded': 'false', onclick: (e) => {
      e.stopPropagation();
      const wasOpen = !menu.hidden;
      closeMenus();
      if (!wasOpen) { menu.hidden = false; e.currentTarget.setAttribute('aria-expanded', 'true'); }
    } }, icon('more')), menu);
  menu.append(...[
    h('button', { onclick: (e) => { e.stopPropagation(); open(b); } }, icon('book'), 'Đọc'),
    canUpdate ? h('button', { onclick: doUpdate }, icon('refresh'), 'Cập nhật chương mới') : null,
    b.web ? h('button', { onclick: (e) => { e.stopPropagation(); closeMenus(); api.openUrl(b.web.url).catch((er) => toastError('Không mở được link', er)); } }, icon('globe'), 'Mở trang gốc') : null,
    h('button', { onclick: (e) => { e.stopPropagation(); closeMenus(); openExportDialog(b.id, b.title); } }, icon('download'), 'Xuất…'),
    h('hr'),
    h('button', { class: 'danger', onclick: (e) => { e.stopPropagation(); closeMenus(); del(b); } }, icon('trash'), 'Xóa'),
  ].filter(Boolean));

  const el = h('article', { class: 'card', tabindex: '0', onclick: () => open(b), onkeydown: (e) => { if (e.target === el && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); open(b); } } },
    cover(b), wrap,
    h('div', { class: 'card-body' },
      h('div', { class: 'card-title' }, b.title),
      h('div', { class: 'card-meta' }, b.author || 'Không rõ tác giả'),
      h('div', { class: 'card-meta' }, `${b.chapters} chương · ${fmtNum(b.words)} từ`),
      tags,
      h('div', { class: 'bar', title: `Đã đọc ${readPct}%` }, h('i', { style: { width: readPct + '%' } })),
      h('div', { class: 'card-meta' }, readPct ? `Đã đọc ${readPct}%` : 'Chưa đọc'),
      canUpdate ? h('button', { class: 'btn btn-sm card-upd', onclick: doUpdate }, icon('refresh', 14), 'Cập nhật chương mới') : null));
  return el;
}

/** Tiến độ đọc theo số đoạn thật của từng chương (`chapter_paragraphs`); sách/bản ghi cũ thiếu thì ước lượng chia đều. */
export function readInfo(b) {
  const total = Math.max(1, b.paragraphs);
  const p = b.progress;
  if (!p) return { read: 0, total, pct: 0, done: false };
  const cp = Array.isArray(b.chapter_paragraphs) && b.chapter_paragraphs.length ? b.chapter_paragraphs : null;
  let read;
  let done;
  if (cp) {
    const ch = Math.min(p.chapter, cp.length - 1);
    read = cp.slice(0, ch).reduce((n, x) => n + x, 0) + Math.min(p.paragraph, cp[ch] || 0);
    // "Xong" = đã ở đoạn cuối của chương cuối (và đã thật sự đọc: có lưu vị trí).
    done = !!p.updated_at && ch === cp.length - 1 && p.paragraph >= (cp[ch] || 1) - 1;
  } else {
    read = Math.round(p.chapter * (b.paragraphs / Math.max(1, b.chapters)) + p.paragraph);
    done = !!p.updated_at && read >= total - 1 && total > 1;
  }
  read = Math.max(0, Math.min(total, read));
  const pct = done ? 100 : read > 0 ? Math.max(1, Math.min(99, Math.round((read / total) * 100))) : 0;
  return { read, total, pct, done };
}

function closeMenus() {
  document.querySelectorAll('.card-menu .menu').forEach((m) => { m.hidden = true; });
  document.querySelectorAll('.card-menu > .btn').forEach((b) => b.setAttribute('aria-expanded', 'false'));
}
document.addEventListener('click', closeMenus);
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  const openBtn = document.querySelector('.card-menu > .btn[aria-expanded="true"]');
  if (openBtn) { e.stopPropagation(); closeMenus(); openBtn.focus(); }
}, true);

function open(b) { closeMenus(); emit('open-book', { id: b.id }); }

async function del(b) {
  if (!await confirmBox('Xóa sách?', `Xóa "${b.title}" cùng bản dịch và vị trí đọc khỏi thư viện? Không thể hoàn tác (file gốc của bạn không bị xóa).`, 'Xóa', true)) return;
  try { await api.deleteBook(b.id); toast('Đã xóa sách.', { kind: 'ok' }); await refreshBooks(); paint(); } catch (e) { toastError('Không xóa được', e); }
}

// ---------- nhập sách ----------
export async function addFile() {
  try { const p = await api.pickBookFile(); if (p) await importPaths([p]); } catch (e) { toastError('Không mở được hộp thoại', e); }
}
export async function addFolder() {
  try { const p = await api.pickFolder(); if (p) await importPaths([p]); } catch (e) { toastError('Không mở được hộp thoại', e); }
}

export async function importPaths(paths, { openAfter = false } = {}) {
  if (importing) { toast('Đang nhập một sách khác, vui lòng đợi.'); return; }
  importing = true;
  if (state.view !== 'library') emit('goto', { view: 'library' });
  for (const p of paths) {
    imp = { stage: 'read', current: 0, total: 1, message: 'Đang bắt đầu…' };
    paint();
    try {
      let m;
      try { m = await api.importBook(p); }
      catch (e) {
        const need = needOcrPack(e);
        if (need) {
          // Sách scan mà thiếu Tesseract / gói ngôn ngữ → gợi ý tải đúng lúc, tải xong nhập lại ngay.
          imp = null; paint();
          const r = await installManyDialog(need.ids, { message: need.message });
          if (r === 'cancel') throw new Error('Đã hủy tải. Sách chưa được nhập.');
          imp = { stage: 'ocr', current: 0, total: 1, message: r === 'done' ? 'Đang nhập lại…' : 'Đang nhập bằng engine có sẵn…' }; paint();
          m = await api.importBook(p, r !== 'done');
        } else if (/ocr-latin|mô hình nhận diện chữ/i.test(errMsg(e))) {
          // Sách scan mà chưa có gói nhận diện chữ → gợi ý tải rồi nhập lại ngay.
          imp = null; paint();
          const r = await installDialog(OCR_ID, { intro: 'Sách này là bản scan nên BookUp cần gói nhận diện chữ (khoảng vài chục MB) để đọc được chữ. Tải xong BookUp sẽ nhập sách luôn.' });
          if (r !== 'done') throw e;
          imp = { stage: 'ocr', current: 0, total: 1, message: 'Đang nhập lại…' }; paint();
          m = await api.importBook(p);
        } else throw e;
      }
      imp = null;
      await refreshBooks();
      if (openAfter && p === paths[paths.length - 1]) { emit('open-book', { id: m.id }); continue; }
      toast(`Đã nhập "${m.title}".`, { kind: 'ok', action: { label: 'Đọc ngay', run: () => emit('open-book', { id: m.id }) } });
    } catch (e) {
      const msg = errMsg(e);
      imp = { error: msg, hint: hintFor(msg) };
    }
    paint();
  }
  importing = false;
}

export function onImportProgress(p) {
  if (!importing || !imp || imp.error) return;
  imp = { ...p };
  if (state.view === 'library') {
    // cập nhật nhẹ, không vẽ lại cả lưới
    const box = document.querySelector('.import-box');
    if (box) box.replaceWith(importBox()); else paint();
  }
}

/** Gắn một lần: vùng kéo-thả toàn màn hình (hiệu ứng DOM) + sự kiện file-dropped. */
export function setupDrop() {
  const dz = $('#dropzone');
  let depth = 0;
  window.addEventListener('dragenter', (e) => { if (e.dataTransfer?.types?.includes('Files')) { depth++; dz.hidden = false; } });
  window.addEventListener('dragleave', () => { depth = Math.max(0, depth - 1); if (!depth) dz.hidden = true; });
  window.addEventListener('drop', () => { depth = 0; dz.hidden = true; });
  api.onFileDropped(({ paths }) => { dz.hidden = true; if (paths?.length) importPaths(paths); });
  api.onImportProgress(onImportProgress);
  setupLinkPaste();
}
