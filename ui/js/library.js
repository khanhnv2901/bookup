// Màn hình Thư viện + hộp tiến độ nhập + hộp thoại Xuất.
import { api, isMock } from './api.js';
import { state, emit, on, langVi } from './state.js';
import { h, clear, icon, toast, toastError, errMsg, splitError, copyText, confirmBox, fmtNum, hash, store, debounce, isTyping, $ } from './util.js';
import { topbar } from './chrome.js';
import { openExportDialog } from './exportdlg.js';
import { openConvertDialog } from './convert.js';
import { openKindleDialog } from './kindle.js';
import { installDialog, installManyDialog, needOcrPack, OCR_ID } from './components.js';
import { linkBar, setupLinkPaste, updateWebBook } from './weblink.js';
import { listenParagraph } from './player.js';
import { refreshVocab, vocabDueCard } from './vocab-store.js';

const FMT_LABEL = { pdf: 'PDF', epub: 'EPUB', kindle: 'Kindle', docx: 'DOCX', txt: 'TXT', md: 'MD', html: 'HTML', image: 'Ảnh', images: 'Thư mục ảnh', web: 'Web' };
const STAGE_LABEL = { read: 'Đọc file', extract: 'Trích xuất', ocr: 'Nhận diện chữ (OCR)', layout: 'Dựng chương' };
const COVERS = ['#8a3b22', '#2f5d62', '#4b4a7a', '#6b5b2a', '#3d6b45', '#7a3a58', '#35546e', '#5c4033'];

let imp = null;        // { stage, current, total, message } | { error, hint } | null
let importing = false;
let cancelled = false;  // người dùng bấm Hủy trong đợt nhập này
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
  await Promise.all([refreshBooks(), refreshVocab()]);
  paint();
}

function paint() {
  const body = $('#lib-body');
  if (!body || state.view !== 'library') return;
  clear(body);
  const n = state.books.length;
  body.append(h('div', { class: 'lib-head' }, h('h1', null, 'Thư viện'),
    h('span', { class: 'sub' }, n ? `${n} cuốn sách` : '')));
  body.append(h('div', { id: 'imp-host' }, importBox()));
  body.append(linkBar({ refresh: async () => { await refreshBooks(); if (state.view === 'library') paint(); } }));
  const resume = continueStrip();
  if (resume) body.append(resume);
  body.append(vocabDueCard());
  if (!n) {
    body.append(h('div', { class: 'empty' },
      h('h2', null, 'Thư viện còn trống'),
      h('div', null, 'Kéo file sách vào cửa sổ này, hoặc bấm nút bên dưới.'),
      h('div', { class: 'row' },
        h('button', { class: 'btn btn-primary', onclick: addFile }, icon('plus'), 'Thêm sách'),
        h('button', { class: 'btn', onclick: addFolder }, icon('folder'), 'Thêm thư mục ảnh'))));
    return;
  }
  body.append(toolbar());
  body.append(h('div', { id: 'lib-results' }));
  paintResults();
}

// ---------- tìm / lọc / sắp xếp ----------
const FILTERS = [
  ['all', 'Tất cả', () => true],
  ['reading', 'Đang đọc', (b) => b.status === 'reading'],
  ['new', 'Chưa đọc', (b) => b.status === 'new'],
  ['done', 'Đã xong', (b) => b.status === 'done'],
  ['translated', 'Có bản dịch', (b) => b.m.translations.some(([, p]) => p > 0)],
  ['web', 'Sách web', (b) => !!b.m.web],
  ['ocr', 'Có OCR', (b) => b.m.ocr_pages > 0],
];
const SORTS = [
  ['recent', 'Mở gần đây', (a, c) => c.used - a.used || c.added - a.added],
  ['added', 'Thêm gần đây', (a, c) => c.added - a.added],
  ['title', 'Tên A–Z', (a, c) => a.m.title.localeCompare(c.m.title, 'vi', { sensitivity: 'base' })],
  ['progress', 'Tiến độ', (a, c) => c.pct - a.pct || c.used - a.used],
];
const pick = (key, list, def) => { const v = store.get(key, def); return list.some(([k]) => k === v) ? v : def; };
let query = '';
let fFilter = pick('lib.filter', FILTERS, 'all');
let fSort = pick('lib.sort', SORTS, 'recent');
let fView = store.get('lib.view', 'grid') === 'list' ? 'list' : 'grid';

/** Bỏ dấu + hạ chữ thường để so khớp tiếng Việt ("Nguyen" khớp "Nguyễn", "dem" khớp "Đêm"). */
export function fold(s) {
  return String(s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/đ/gi, 'd').toLowerCase();
}

// Dữ liệu dẫn xuất tính một lần mỗi lần tải danh sách (không tính lại mỗi lần gõ phím).
let vms = [];
let vmsFor = null;
function viewModels() {
  if (vmsFor === state.books) return vms;
  vmsFor = state.books;
  vms = state.books.map((m) => {
    const r = readInfo(m);
    return {
      m, pct: r.pct, status: r.done ? 'done' : r.pct > 0 ? 'reading' : 'new',
      hay: fold(`${m.title} ${m.author || ''}`),
      used: Date.parse(m.progress?.opened_at || m.progress?.updated_at || '') || Date.parse(m.imported_at) || 0,
      added: Date.parse(m.imported_at) || 0,
    };
  });
  return vms;
}

function toolbar() {
  const all = viewModels();
  const input = h('input', { type: 'search', id: 'lib-search', class: 'lib-search-input', placeholder: 'Tìm theo tên sách hoặc tác giả', 'aria-label': 'Tìm sách theo tên hoặc tác giả', autocomplete: 'off', spellcheck: 'false', value: query });
  const apply = debounce(() => { query = input.value; paintResults(); }, 120);
  input.addEventListener('input', apply);
  input.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    if (input.value) { input.value = ''; apply.flush(); } else input.blur();
  });
  const chips = h('div', { class: 'chips', role: 'group', 'aria-label': 'Lọc sách' });
  for (const [key, label, fn] of FILTERS) {
    const n = all.filter(fn).length;
    if (n === 0 && key !== fFilter && ['translated', 'web', 'ocr'].includes(key)) continue;   // chip tùy chọn rỗng: ẩn cho gọn một hàng
    chips.append(h('button', { class: 'chip', type: 'button', 'aria-pressed': String(key === fFilter), 'data-filter': key, onclick: () => {
      fFilter = key; store.set('lib.filter', key);
      chips.querySelectorAll('.chip').forEach((c) => c.setAttribute('aria-pressed', String(c.dataset.filter === key)));
      paintResults();
    } }, label, h('span', { class: 'n' }, String(n))));
  }
  const sel = h('select', { class: 'lib-sort', 'aria-label': 'Sắp xếp sách', onchange: (e) => { fSort = e.target.value; store.set('lib.sort', fSort); paintResults(); } },
    SORTS.map(([k, label]) => h('option', { value: k, selected: k === fSort }, label)));
  const viewBtn = (key, ic, label) => h('button', { class: 'btn btn-icon', type: 'button', title: label, 'aria-label': label, 'aria-pressed': String(fView === key), 'data-view': key, onclick: () => {
    fView = key; store.set('lib.view', key);
    viewSeg.querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.view === key)));
    paintResults();
  } }, icon(ic));
  const viewSeg = h('div', { class: 'seg lib-view', role: 'group', 'aria-label': 'Kiểu hiển thị' }, viewBtn('grid', 'grid', 'Xem dạng lưới'), viewBtn('list', 'list', 'Xem dạng danh sách gọn'));
  return h('div', { class: 'lib-toolbar' },
    h('div', { class: 'lib-search' }, icon('search', 16), input),
    chips,
    h('div', { class: 'lib-tools' },
      h('button', { class: 'btn btn-sm', type: 'button', id: 'lib-convert', title: 'Chuyển nhiều sách sang EPUB, Kindle (.azw3), Word…', onclick: () => openConvertDialog() }, icon('convert', 16), 'Chuyển định dạng'),
      sel, viewSeg),
    h('div', { class: 'lib-count', id: 'lib-count', role: 'status', 'aria-live': 'polite' }));
}

function filtered() {
  const f = FILTERS.find(([k]) => k === fFilter)[2];
  const sorter = SORTS.find(([k]) => k === fSort)[2];
  const terms = fold(query).split(/\s+/).filter(Boolean);
  return viewModels().filter((b) => f(b) && terms.every((t) => b.hay.includes(t))).sort(sorter);
}

function paintResults() {
  const host = $('#lib-results');
  if (!host || state.view !== 'library') return;
  const list = filtered();
  const total = state.books.length;
  const count = $('#lib-count');
  if (count) {
    const filtering = !!query.trim() || fFilter !== 'all';
    count.hidden = !filtering;
    count.textContent = filtering ? `${list.length}/${total} cuốn` : '';
  }
  clear(host);
  if (!list.length) {
    const searching = query.trim() || fFilter !== 'all';
    host.append(h('div', { class: 'empty small' },
      h('h2', null, 'Không có sách nào phù hợp'),
      h('div', null, query.trim() ? `Không tìm thấy "${query.trim()}"${fFilter !== 'all' ? ' trong mục đang lọc' : ''}. Thử bỏ dấu, gõ ít chữ hơn, hoặc đổi bộ lọc.` : 'Chưa có sách nào trong mục này.'),
      searching ? h('div', { class: 'row' }, h('button', { class: 'btn', onclick: clearFilters }, 'Xóa tìm kiếm và bộ lọc')) : null));
    return;
  }
  const grid = h('div', { class: `grid${fView === 'list' ? ' is-list' : ''}` });
  list.forEach((v) => grid.append(card(v.m)));
  host.append(grid);
}

function clearFilters() {
  query = ''; fFilter = 'all'; store.set('lib.filter', 'all');
  paint();
  $('#lib-search')?.focus();
}

// `/` hoặc Ctrl+F: nhảy tới ô tìm khi đang ở Thư viện.
document.addEventListener('keydown', (e) => {
  if (state.view !== 'library' || e.altKey || e.defaultPrevented) return;
  const slash = e.key === '/' && !e.ctrlKey && !e.metaKey && !isTyping(e);
  const find = (e.ctrlKey || e.metaKey) && !e.shiftKey && (e.key === 'f' || e.key === 'F');
  if (!slash && !find) return;
  const input = $('#lib-search');
  if (!input || input.offsetParent === null || document.querySelector('#modals')?.firstChild) return;
  e.preventDefault();
  input.focus(); input.select();
});

/** Sách mở gần nhất mà chưa đọc xong (cần có lịch sử mở/đọc). */
function lastOpened() {
  const when = (b) => Date.parse(b.progress?.opened_at || b.progress?.updated_at || '') || 0;
  let best = null;
  for (const b of state.books) {
    if (!b.progress || !when(b) || readInfo(b).done) continue;
    if (!best || when(b) > when(best)) best = b;
  }
  return best;
}

/** Dải "Tiếp tục đọc": sách mở gần nhất, chương đang đọc, %, nút Đọc tiếp / Nghe tiếp. */
function continueStrip() {
  const b = lastOpened();
  if (!b) return null;
  const { pct } = readInfo(b);
  const ch = Math.min(b.progress.chapter, Math.max(0, b.chapters - 1));
  const where = h('div', { class: 'card-meta' }, `Chương ${ch + 1}/${b.chapters}`);
  // Tên chương không nằm trong danh sách sách (để nhẹ) → lấy riêng cho đúng một cuốn này.
  api.getBook(b.id).then((full) => {
    const t = full.chapters[ch]?.title;
    if (t && where.isConnected) where.textContent = `Chương ${ch + 1}/${b.chapters} · ${t}`;
  }).catch(() => {});
  const resumeListen = async () => {
    emit('open-book', { id: b.id });
    // Đợi sách mở xong rồi phát từ đoạn đang đọc.
    for (let i = 0; i < 40 && !(state.view === 'reader' && state.book?.id === b.id); i++) await new Promise((r) => setTimeout(r, 50));
    if (state.book?.id === b.id) listenParagraph(state.visiblePara || b.progress.paragraph || 0);
  };
  return h('section', { class: 'resume', 'aria-label': 'Tiếp tục đọc' },
    cover(b, { eager: true }),
    h('div', { class: 'resume-info' },
      h('div', { class: 'resume-kicker' }, 'Tiếp tục đọc'),
      h('h2', { class: 'resume-title' }, b.title),
      where,
      h('div', { class: 'resume-prog' },
        h('div', { class: 'bar', role: 'progressbar', 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': String(pct), 'aria-label': `Đã đọc ${pct}%` }, h('i', { style: { width: pct + '%' } })),
        h('span', { class: 'card-meta' }, pct ? `${pct}%` : 'Mới mở'))),
    h('div', { class: 'resume-acts' },
      h('button', { class: 'btn btn-primary', onclick: () => open(b) }, icon('book'), 'Đọc tiếp'),
      b.progress.mode === 'listen' ? h('button', { class: 'btn', onclick: resumeListen }, icon('headphones'), 'Nghe tiếp') : null));
}

function importBox() {
  if (!imp) return h('span');
  if (imp.error) {
    return h('div', { class: 'import-box err' },
      h('div', { class: 'head' }, 'Không nhập được sách',
        h('button', { class: 'btn btn-sm btn-ghost', style: { marginLeft: 'auto' }, onclick: () => { imp = null; syncImport(); } }, 'Đóng')),
      h('div', { class: 'errtxt', style: { whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' } }, splitError(imp.error).human),
      imp.hint ? h('div', { class: 'hint' }, imp.hint) : null,
      splitError(imp.error).detail ? h('button', { class: 'btn btn-sm', style: { marginTop: '8px' }, onclick: () => copyText(imp.error) }, 'Sao chép chi tiết') : null);
  }
  const pct = imp.total ? Math.round((imp.current / imp.total) * 100) : 0;
  return h('div', { class: 'import-box', role: 'status' },
    h('div', { class: 'head' }, h('span', { class: 'spinner' }), `Đang nhập: ${STAGE_LABEL[imp.stage] || imp.stage || '…'}`, cancelButton()),
    h('div', { class: 'bar' }, h('i', { style: { width: pct + '%' } })),
    h('div', { class: 'msg' }, imp.cancelling ? 'Đang hủy… (dừng sau trang đang xử lý)' : (imp.message || '')));
}

function cancelButton() {
  return h('button', { class: 'btn btn-sm', style: { marginLeft: 'auto' }, disabled: !!imp?.cancelling, onclick: cancelImport }, imp?.cancelling ? 'Đang hủy…' : 'Hủy nhập');
}

/** Dừng lần nhập đang chạy (và các file còn chờ trong cùng đợt). Backend kiểm tra cờ giữa các trang OCR, không tạo sách dở. */
function cancelImport() {
  if (!importing || !imp || imp.error || imp.cancelling) return;
  cancelled = true;
  imp = { ...imp, cancelling: true };
  syncImport();
  api.importCancel().catch(() => {});
}

const isCancelled = (e) => /Đã hủy nhập sách/.test(errMsg(e));

/** Thanh tiến độ nhỏ góc dưới-trái khi đang ở màn hình khác (đang đọc, Cài đặt…). */
function miniBox() {
  if (!imp || imp.error || state.view === 'library') return null;
  const pct = imp.total ? Math.round((imp.current / imp.total) * 100) : 0;
  return h('div', { class: 'import-mini', id: 'import-mini', role: 'status' },
    h('div', { class: 'row' }, h('span', { class: 'spinner' }),
      h('span', { class: 'txt' }, `Đang nhập sách: ${STAGE_LABEL[imp.stage] || imp.stage || '…'}`),
      cancelButton()),
    h('div', { class: 'bar' }, h('i', { style: { width: pct + '%' } })),
    h('div', { class: 'msg' }, imp.cancelling ? 'Đang hủy…' : (imp.message || '')));
}

/** Vẽ lại phần tiến độ: hộp lớn trong Thư viện, thanh nhỏ ở màn hình khác. Không vẽ lại cả lưới. */
function syncImport() {
  const host = $('#imp-host');
  if (host && state.view === 'library') host.replaceChildren(importBox());
  const mini = miniBox();
  const cur = document.getElementById('import-mini');
  if (mini) { if (cur) cur.replaceWith(mini); else document.body.append(mini); } else if (cur) cur.remove();
}
// Đổi màn hình giữa chừng (vd mở Thư viện khi đang nhập): chuyển giữa hộp lớn và thanh nhỏ.
for (const evt of ['goto', 'open-book']) on(evt, () => setTimeout(syncImport, 60));

function hintFor(msg) {
  if (/tesseract|ocr/i.test(msg)) return 'Gợi ý: mở Cài đặt › Nhận diện chữ (OCR) và bấm Tải Tesseract cùng gói ngôn ngữ của sách.';
  if (/\bDRM\b/.test(msg)) return 'Sách bị khóa bản quyền (DRM) nên không đọc được. Nếu có bản EPUB, PDF hoặc Kindle không khóa của sách, hãy nhập bản đó.';
  if (/\bKFX\b|Topaz/.test(msg)) return 'Nếu có bản MOBI, AZW3 hoặc EPUB không khóa DRM của sách, hãy nhập bản đó.';
  if (/\.doc\b|chưa được hỗ trợ/i.test(msg)) return 'Gợi ý: mở file bằng Word và lưu thành DOCX rồi nhập lại.';
  return 'Kiểm tra file còn nguyên vẹn, không bị khóa mật khẩu, rồi thử lại.';
}

const MONO_STOP = new Set(['on', 'of', 'in', 'to', 'at', 'a', 'an', 'the', 'and', 'or', 'for', 'by', 'with', 'from', 'và', 'của', 'ở', 'về', 'là', 'cho', 'với', 'trong', 'những', 'các', 'một']);
const CJK_RE = /[㐀-鿿぀-ヿ가-힯]/;
/** Chữ cái đầu của tên sách: 2 chữ (từ đầu + từ thứ hai), hoặc 1 chữ với tiếng Trung/Nhật/Hàn và tên một từ. */
export function monogram(title) {
  const all = String(title || '').replace(/[^\p{L}\p{N}\s]/gu, ' ').trim().split(/\s+/).filter(Boolean);
  if (!all.length) return '?';
  // chữ thứ hai bỏ qua từ ngắn / stop-word ("Notes on Quiet Mornings" → NQ)
  const rest = all.slice(1).filter((w) => w.length > 1 && !MONO_STOP.has(w.toLocaleLowerCase('vi')));
  const first = [...all[0]][0];
  if (!rest.length || CJK_RE.test(first)) return first.toLocaleUpperCase('vi');
  return (first + [...rest[0]][0]).toLocaleUpperCase('vi');
}

// Bìa ảnh thật: nạp khi thẻ lọt vào màn hình; sách cũ chưa có bìa thì tạo dần, từng cuốn một.
const coverCache = new Map();   // id -> có bìa không (ảnh nạp qua bookup://, không giữ dữ liệu ảnh)
const ensureQ = [];
let ensuring = false;
const io = typeof IntersectionObserver === 'function'
  ? new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      io.unobserve(e.target);
      loadCover(e.target);
    }
  }, { rootMargin: '300px' })
  : null;

function setCoverImg(el, id) {
  if (el.querySelector('img')) return;
  el.classList.add('has-img');
  let alt = false;
  const img = h('img', { class: 'cover-img', src: api.coverUrl(id), alt: '', loading: 'lazy', decoding: 'async', draggable: 'false' });
  img.addEventListener('error', () => {
    // Thử dạng địa chỉ của nền tảng khác một lần rồi mới bỏ (giữ monogram).
    if (!alt && !isMock) { alt = true; img.src = api.coverUrl(id, true); return; }
    img.remove(); el.classList.remove('has-img');
  });
  el.prepend(img);
}

function loadCover(el) {
  const b = el._book;
  if (!b) return;
  const hit = coverCache.get(b.id);
  if (hit !== undefined) { if (hit) setCoverImg(el, b.id); return; }
  if (b.cover === false) { coverCache.set(b.id, false); return; }
  if (b.cover === true) { coverCache.set(b.id, true); setCoverImg(el, b.id); return; }
  ensureQ.push(el);
  pumpEnsure();
}

async function pumpEnsure() {
  if (ensuring) return;
  ensuring = true;
  while (ensureQ.length) {
    const el = ensureQ.shift();
    const b = el._book;
    if (state.view !== 'library') { ensureQ.length = 0; break; }   // rời thư viện: bỏ hàng đợi, vào lại sẽ tự nạp
    if (!el.isConnected || coverCache.has(b.id)) { if (el.isConnected && coverCache.get(b.id)) setCoverImg(el, b.id); continue; }
    try {
      const ok = !!(await api.ensureCover(b.id));
      coverCache.set(b.id, ok);
      b.cover = ok;
      if (ok) setCoverImg(el, b.id);
    } catch { coverCache.set(b.id, false); }
    await new Promise((r) => setTimeout(r, 150));   // nghỉ giữa các cuốn để máy không bị treo
  }
  ensuring = false;
}

function cover(b, { eager = false } = {}) {
  const hv = hash(b.id);
  const el = h('div', { class: `cover pat-${hv % 4}`, style: { background: COVERS[hv % COVERS.length] }, 'aria-hidden': 'true' },
    h('span', { class: 'cfmt' }, b.web ? `🌐 ${b.web.site || 'Web'}` : (FMT_LABEL[b.format] || b.format)),
    h('span', { class: 'mono' }, monogram(b.title)));
  el._book = b;
  if (eager || !io) setTimeout(() => loadCover(el), 0); else io.observe(el);   // trễ 1 nhịp để phần tử kịp gắn vào trang
  return el;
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
      if (!wasOpen) {
        menu.hidden = false; menu.classList.remove('up', 'left'); e.currentTarget.setAttribute('aria-expanded', 'true');
        // sát mép dưới cửa sổ / khung cuộn: mở lên trên
        const r = menu.getBoundingClientRect(), body = document.querySelector('.lib-body'), lim = Math.min(window.innerHeight, body ? body.getBoundingClientRect().bottom : window.innerHeight);
        if (r.bottom > lim - 8) menu.classList.add('up');
        if (r.left < 8) menu.classList.add('left');   // thẻ ở cột đầu: menu rộng hơn thẻ, canh theo mép trái để không tràn ra ngoài cửa sổ
      }
    } }, icon('more')), menu);
  menu.append(...[
    h('button', { onclick: (e) => { e.stopPropagation(); open(b); } }, icon('book'), 'Đọc'),
    canUpdate ? h('button', { onclick: doUpdate }, icon('refresh'), 'Cập nhật chương mới') : null,
    b.web ? h('button', { onclick: (e) => { e.stopPropagation(); closeMenus(); api.openUrl(b.web.url).catch((er) => toastError('Không mở được link', er)); } }, icon('globe'), 'Mở trang gốc') : null,
    h('button', { onclick: (e) => { e.stopPropagation(); closeMenus(); openExportDialog(b.id, b.title); } }, icon('download'), 'Xuất…'),
    h('button', { onclick: (e) => { e.stopPropagation(); closeMenus(); openConvertDialog([b.id]); } }, icon('convert'), 'Chuyển định dạng…'),
    h('button', { onclick: (e) => { e.stopPropagation(); closeMenus(); openKindleDialog(b.id, b.title); } }, icon('send'), 'Gửi tới Kindle…'),
    h('hr'),
    h('button', { class: 'danger', onclick: (e) => { e.stopPropagation(); closeMenus(); del(b); } }, icon('trash'), 'Xóa'),
  ].filter(Boolean));

  const el = h('article', { class: 'card', tabindex: '0', onclick: () => open(b), onkeydown: (e) => { if (e.target === el && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); open(b); } } },
    cover(b), wrap,
    h('div', { class: 'card-body' },
      h('div', { class: 'card-main' },
        h('div', { class: 'card-title' }, b.title),
        h('div', { class: 'card-meta' }, b.author || 'Không rõ tác giả'),
        h('div', { class: 'card-meta' }, `${b.chapters} chương · ${fmtNum(b.words)} từ`)),
      h('div', { class: 'card-side' },
        tags,
        h('div', { class: 'bar', title: `Đã đọc ${readPct}%` }, h('i', { style: { width: readPct + '%' } })),
        h('div', { class: 'card-meta' }, readPct >= 100 ? 'Đã đọc xong' : readPct ? `Đã đọc ${readPct}%` : 'Chưa đọc')),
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
  cancelled = false;
  // Không chuyển màn hình: nhập chạy nền, người dùng ở nguyên trang đang đọc (có thanh tiến độ nhỏ + toast khi xong).
  for (const p of paths) {
    if (cancelled) break;
    imp = { stage: 'read', current: 0, total: 1, message: 'Đang bắt đầu…' };
    syncImport();
    try {
      let m;
      try { m = await api.importBook(p); }
      catch (e) {
        const need = needOcrPack(e);
        if (need) {
          // Sách scan mà thiếu Tesseract / gói ngôn ngữ → gợi ý tải đúng lúc, tải xong nhập lại ngay.
          imp = null; syncImport();
          const r = await installManyDialog(need.ids, { message: need.message });
          if (r === 'cancel') throw new Error('Đã hủy tải. Sách chưa được nhập.');
          imp = { stage: 'ocr', current: 0, total: 1, message: r === 'done' ? 'Đang nhập lại…' : 'Đang nhập bằng engine có sẵn…' }; syncImport();
          m = await api.importBook(p, r !== 'done');
        } else if (/ocr-latin|mô hình nhận diện chữ/i.test(errMsg(e))) {
          // Sách scan mà chưa có gói nhận diện chữ → gợi ý tải rồi nhập lại ngay.
          imp = null; syncImport();
          const r = await installDialog(OCR_ID, { intro: 'Sách này là bản scan nên BookUp cần gói nhận diện chữ (khoảng vài chục MB) để đọc được chữ. Tải xong BookUp sẽ nhập sách luôn.' });
          if (r !== 'done') throw e;
          imp = { stage: 'ocr', current: 0, total: 1, message: 'Đang nhập lại…' }; syncImport();
          m = await api.importBook(p);
        } else throw e;
      }
      imp = null;
      await refreshBooks();
      if (state.view === 'library') paint();
      if (openAfter && p === paths[paths.length - 1]) { emit('open-book', { id: m.id }); continue; }
      toast(`Đã thêm "${m.title}"`, { kind: 'ok', ms: 8000, action: { label: 'Mở', run: () => emit('open-book', { id: m.id }) } });
    } catch (e) {
      if (isCancelled(e)) {
        cancelled = true;
        imp = null;
        toast('Đã hủy nhập sách. Không có sách nào được thêm.');
      } else {
        const msg = errMsg(e);
        if (state.view === 'library') imp = { error: msg, hint: hintFor(msg) };
        else { imp = null; toastError('Không nhập được sách', e); }
      }
    }
    syncImport();
  }
  importing = false;
}

export function onImportProgress(p) {
  if (!importing || !imp || imp.error) return;
  imp = { ...p, cancelling: imp.cancelling };
  syncImport();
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
