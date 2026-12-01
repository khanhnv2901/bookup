// Màn hình Đọc: mục lục, vùng đọc, chế độ Gốc/<ngôn ngữ đích>/Song ngữ, ô chọn ngôn ngữ đích, dịch, lưu vị trí.
import { api } from './api.js';
import {
  state, emit, on, chapterOriginal, chapterTranslated, chapterTitle, isChapterTranslated, hasAnyTranslation,
  targetLang, originalLang, LANGS, langNative, langVi,
} from './state.js';
import { h, clear, icon, toast, toastError, errMsg, splitError, debounce, store, isTyping, $ } from './util.js';
import { THEMES, applyTheme, dropdown, skinList } from './chrome.js';
import { openExportDialog } from './exportdlg.js';
import { togglePlayer, isPlayerOpen, closePlayer, listenParagraph, listenState } from './player.js';
import { setupSelection, hideBubble, isBubbleOpen } from './reader-select.js';
import { setVocabUnderline } from './vocab-store.js';
import { setupNotes, notesPanel, noteCount, setParaText } from './reader-notes.js';
import { setupEdit, isEditing, editGuard, closeEdit, openProofreadChapter } from './reader-edit.js';
import { cliName, elapsedSince, trackAi } from './ai-wait.js';
import { openSearch, closeSearch, isSearchOpen, resetSearch, searchStep, clearSearchMarks } from './reader-search.js';

let host = null;
let observer = null;
let visible = new Map();
let visiblePara = 0;
let chapterBusy = false;       // đang "Dịch chương này"
let renderedTr = [];           // đoạn nào của chương đang vẽ ra bản dịch (để cập nhật tại chỗ khi dịch cả sách)
let renderedAny = false;       // lúc vẽ chương đã có ít nhất một đoạn dịch (bố cục song ngữ / không banner)
let bookStarts = [];             // số đoạn trước mỗi chương (để tính % cả sách)
let bookTotal = 1;
let meterRaf = 0;
let detached = false;          // người dùng đang tự cuộn: không kéo về đoạn đang đọc, hiện nút "Về đoạn đang đọc"

const saveProgress = debounce(() => {
  if (!state.book) return;
  api.saveProgress(state.book.id, state.chapter, visiblePara).catch(() => {});
}, 1000);

export function flushProgress() { saveProgress.flush(); }

// ---------- mở sách ----------
export async function openBook(id, chapter, paragraph) {
  if (state.book && state.book.id !== id && isPlayerOpen()) closePlayer();   // đang nghe sách khác: dừng, không đọc nhầm sách mới
  try {
    const bundle = await api.openBookBundle(id);   // một lần gọi: sách + thông tin/tiến độ + bản dịch + đánh dấu + ghi chú
    const book = bundle.book;
    state.book = book;
    state.target = bundle.target || (book.language === 'vi' ? 'en' : 'vi');
    state.translation = bundle.translation || null;
    const prog = bundle.meta?.progress;
    state.chapter = clamp(chapter ?? prog?.chapter ?? 0);
    visiblePara = paragraph ?? (chapter == null ? prog?.paragraph : 0) ?? 0;
    state.visiblePara = visiblePara;
    state.activePara = -1;
    state.translating = null;
    state.bookmarks = bundle.bookmarks || [];
    state.annotations = bundle.annotations || [];
    state.edits = bundle.edits || [];
    emit('goto', { view: 'reader', scrollTo: visiblePara });
  } catch (e) { toastError('Không mở được sách', e); }
}

function clamp(c) { return Math.max(0, Math.min((state.book?.chapters.length || 1) - 1, c | 0)); }

export async function goChapter(ci, opts = {}) {
  if (!state.book) return;
  ci = clamp(ci);
  if (ci === state.chapter && !opts.force) return;
  if (editGuard()) return;
  state.chapter = ci;
  visiblePara = 0; state.visiblePara = 0;
  state.activePara = -1;
  saveProgress();
  emit('chapter-changed', { chapter: ci, paragraph: opts.paragraph || 0, fromPlayer: !!opts.fromPlayer });
  if (state.view === 'reader') { paintToc(); paintChapter(opts.paragraph || 0, !opts.paragraph); }
}

export function stepChapter(d) { return goChapter(state.chapter + d); }

/** Đổi ngôn ngữ đích của cuốn đang đọc (lưu riêng theo sách) và nạp bản dịch tương ứng (có thể chưa có). */
export async function changeTarget(lang) {
  if (!state.book || lang === state.target || busyTranslating() || editGuard()) return;
  const id = state.book.id;
  try {
    state.target = await api.setBookTarget(id, lang);
    try { state.translation = await api.getTranslation(id, state.target); } catch { state.translation = null; }
  } catch (e) { toastError('Không đổi được ngôn ngữ đích', e); }
  if (state.view === 'reader' && state.book?.id === id) { paintTools(); paintToc(); paintChapter(visiblePara); }
  emit('translation-updated', {});
}

export function setMode(m) {
  if (editGuard()) return;
  state.mode = m;
  store.set('mode', m);
  emit('mode-changed', { mode: m });
  if (state.view === 'reader') { paintTools(); paintChapter(visiblePara); }
}

// ---------- vẽ ----------
export function renderReader(el, opts = {}) {
  host = el;
  clear(el);
  if (!state.book) { el.append(h('div', { class: 'empty' }, 'Chưa mở sách nào.')); return; }
  resetSearch();
  for (const k of Object.keys(T)) delete T[k];
  buildTools();
  T.bar.id = 'rd-tools';
  el.append(T.bar,
    h('div', { class: 'reader-main' },
      h('nav', { class: 'toc' + (state.tocOpen ? '' : ' collapsed'), id: 'rd-toc', 'aria-label': 'Mục lục' }),
      h('div', { class: 'read-scroll', id: 'rd-scroll' }, h('div', { class: 'read-col', id: 'rd-col' }),
        h('div', { class: 'follow-wrap' }, h('button', { id: 'rd-follow', class: 'follow-btn', type: 'button', hidden: true, onclick: () => { detached = false; markActive(state.activePara, true); } }, icon('headphones', 15), 'Về đoạn đang đọc')))),
    h('div', { class: 'rd-meter', id: 'rd-meter' },
      h('div', { class: 'rd-meter-bar', role: 'progressbar', 'aria-label': 'Tiến độ đọc cả sách', 'aria-valuemin': '0', 'aria-valuemax': '100' }, h('i')),
      h('span', { class: 'rd-meter-txt' })),
    h('div', { class: 'zen-hot', 'aria-hidden': 'true', onpointerenter: () => setPeek(true) }));
  el.classList.remove('rd-zen', 'rd-peek'); state.zen = false;
  const quiet = () => !T.bar.contains(document.activeElement) && !document.querySelector('.reader-tools .menu:not([hidden])');
  T.bar.addEventListener('pointerleave', () => { if (quiet()) setPeek(false); });
  el.addEventListener('pointermove', (e) => { if (state.zen && el.classList.contains('rd-peek') && e.clientY > T.bar.getBoundingClientRect().bottom + 6 && quiet()) setPeek(false); });
  // popover/menu đóng khi con trỏ đứng yên ngoài thanh: nhả peek (không thì kẹt mở)
  new MutationObserver(() => { if (state.zen && el.classList.contains('rd-peek') && quiet() && !T.bar.matches(':hover')) setPeek(false); })
    .observe(T.bar, { attributes: true, attributeFilter: ['hidden'], subtree: true });
  T.bar.addEventListener('focusin', () => setPeek(true));
  T.bar.addEventListener('focusout', (e) => { if (!T.bar.contains(e.relatedTarget)) setPeek(false); });
  $('#rd-col').addEventListener('click', onColClick);
  bookStarts = []; let acc = 0; for (const c of state.book.chapters) { bookStarts.push(acc); acc += c.paragraphs.length; } bookTotal = Math.max(1, acc);
  $('#rd-scroll').addEventListener('scroll', updateMeter, { passive: true });
  paintToc();
  detached = false;
  bindUserScroll($('#rd-scroll'));
  paintChapter(opts.scrollTo ?? visiblePara, false, true);
}

/** Event delegation cho nút nghe / đánh dấu của từng đoạn (thay cho listener riêng từng nút). */
function onColClick(e) {
  const t = e.target.closest?.('.para-listen, .para-mark');
  if (!t) return;
  e.stopPropagation();
  const i = Number(t.dataset.i);
  if (t.classList.contains('para-listen')) { detached = false; listenParagraph(i, t.dataset.side); }
  else toggleMark(i);
}

/** Nút tai nghe ở góc trên bên phải của một đoạn: bấm để nghe từ đoạn này. */
function listenBtn(i, sd) {
  // Không gắn listener từng nút: bấm được xử lý một chỗ trên khung đọc (onColClick).
  const b = h('button', { class: 'para-listen', type: 'button', title: 'Nghe đoạn này', 'aria-label': 'Nghe đoạn này', dataset: { i, side: sd } });
  paintListen(b, listenState());
  return b;
}
function paintListen(b, ls) {
  const i = Number(b.dataset.i);
  const here = ls.active && ls.chapter === state.chapter && ls.index === i && (state.mode !== 'bilingual' || ls.side === b.dataset.side);
  const now = here && ls.playing;
  b.classList.toggle('on', here);
  b.setAttribute('aria-pressed', String(here));
  const label = now ? 'Tạm dừng' : here ? 'Tiếp tục nghe' : 'Nghe đoạn này';
  b.title = label; b.setAttribute('aria-label', label);
  const want = now ? 'pause' : 'headphones';
  if (b.dataset.ico !== want) { b.replaceChildren(icon(want, now ? 14 : 16)); b.dataset.ico = want; }
}
on('annotations-changed', () => { if (state.view === 'reader' && state.book) paintToc(); });
on('player-state', (ls) => {
  document.querySelectorAll('.para-listen').forEach((b) => paintListen(b, ls));
  $('#btn-listen')?.classList.toggle('on', isPlayerOpen());
});

function busyTranslating() { return chapterBusy || (state.translating && state.translating.bookId === state.book?.id); }

// ---------- thanh công cụ (một hàng, dựng một lần; syncTools() cập nhật tại chỗ để popover đang mở không bị đóng) ----------
const T = {};   // tham chiếu phần tử của thanh công cụ
const COL_WIDTHS = { narrow: ['Hẹp', 620], medium: ['Vừa', 740], wide: ['Rộng', 920] };
const LINE_HEIGHTS = [['Gọn', 1.6], ['Vừa', 1.8], ['Thoáng', 2.1]];

function segBtn(label, on, fn, extra = {}) {
  return h('button', { type: 'button', class: on ? 'on' : '', role: 'radio', 'aria-checked': String(on), onclick: fn, ...extra }, label);
}

function buildTools() {
  const b = state.book;
  T.seg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Chế độ xem' });

  // --- Dịch ▾ ---
  T.trBtn = h('button', { class: 'btn', type: 'button', title: 'Dịch sách' });
  T.trPop = h('div', { class: 'menu pop pop-tr', hidden: true, role: 'group', 'aria-label': 'Dịch' });
  const trWrap = h('div', { class: 'menu-wrap' }, T.trBtn, T.trPop);
  T.trDd = dropdown(T.trBtn, T.trPop, trWrap, { kind: 'dialog' });

  // --- Aa ▾ ---
  T.aaBtn = h('button', { class: 'btn', type: 'button', title: 'Giao diện đọc: cỡ chữ, màu nền, giãn dòng, độ rộng cột' }, h('b', { class: 'aa' }, 'Aa'), ' ▾');
  T.aaPop = h('div', { class: 'menu pop pop-aa', hidden: true, role: 'group', 'aria-label': 'Giao diện đọc' });
  const aaWrap = h('div', { class: 'menu-wrap' }, T.aaBtn, T.aaPop);
  T.aaDd = dropdown(T.aaBtn, T.aaPop, aaWrap, { kind: 'dialog' });
  buildAaPop();

  T.listen = h('button', { id: 'btn-listen', class: 'btn', type: 'button', title: 'Sách nói', onclick: () => { togglePlayer(); syncTools(); } }, icon('headphones'), h('span', { class: 'lbl' }, 'Nghe'));

  // --- ⋮ ---
  T.moreBtn = h('button', { class: 'btn btn-icon', type: 'button', title: 'Thêm', 'aria-label': 'Thêm' }, icon('more'));
  T.moreMenu = h('div', { class: 'menu', hidden: true, role: 'menu', 'aria-label': 'Thêm' });
  const moreWrap = h('div', { class: 'menu-wrap' }, T.moreBtn, T.moreMenu);
  T.moreDd = dropdown(T.moreBtn, T.moreMenu, moreWrap);
  const item = (ico, label, fn, hint) => h('button', { role: 'menuitem', type: 'button', onclick: () => { T.moreDd.close(); fn(); } }, icon(ico, 16), h('span', { class: 'grow' }, label), hint ? h('kbd', null, hint) : null);
  T.skinSub = h('div', { class: 'submenu', hidden: true });
  T.skinBtn = h('button', { role: 'menuitem', type: 'button', 'aria-expanded': 'false', onclick: () => {
    T.skinSub.hidden = !T.skinSub.hidden; T.skinBtn.setAttribute('aria-expanded', String(!T.skinSub.hidden));
  } }, icon('mask', 16), h('span', { class: 'grow' }, 'Ngụy trang'), h('span', { class: 'chev', 'aria-hidden': 'true' }, '▸'));
  skinList().then((l) => {
    l.forEach((s) => T.skinSub.append(h('button', { role: 'menuitem', type: 'button', onclick: () => { T.moreDd.close(); emit('skin-enter', { id: s.id }); } }, s.label)));
    T.skinSub.append(h('div', { class: 'menu-label' }, 'Phím sếp: F12, hoặc ` khi không đang gõ chữ · Chuyển skin: Ctrl+Shift+D · Thoát: Esc'));
  });
  T.moreMenu.append(
    item('search', 'Tìm trong sách', openSearch, 'Ctrl+F'),
    item('highlighter', 'Soát lỗi chương này bằng AI…', openProofreadChapter),
    item('eye', 'Chế độ tập trung', () => toggleZen(true), 'Z'),
    item('book', 'Từ vựng', () => emit('goto', { view: 'vocab' })),
    item('download', 'Xuất…', () => openExportDialog(b.id, b.title)),
    item('note', 'Xuất ghi chú (.md)', () => exportMarks()),
    T.skinBtn, T.skinSub,
    h('hr'),
    item('gear', 'Cài đặt', () => emit('goto', { view: 'settings' })));

  T.title = h('div', { class: 'title', title: b.title }, b.title);
  T.tocBtn = h('button', { class: 'btn btn-icon', type: 'button', title: 'Mục lục', 'aria-label': 'Bật/tắt mục lục', 'aria-pressed': String(state.tocOpen), onclick: toggleToc }, icon('list'));
  T.bar = h('div', { class: 'reader-tools' },
    h('button', { class: 'btn', type: 'button', title: 'Về thư viện', onclick: () => { flushProgress(); emit('goto', { view: 'library' }); } }, icon('back'), h('span', { class: 'lbl' }, 'Thư viện')),
    T.tocBtn, T.title,
    h('span', { class: 'sep', 'aria-hidden': 'true' }), T.seg, trWrap,
    h('span', { class: 'sep', 'aria-hidden': 'true' }), aaWrap, T.listen, moreWrap);
  syncTools();
}

/** Nội dung popover Aa: dựng một lần, đánh dấu lựa chọn hiện hành bằng syncAa(). */
function buildAaPop() {
  const row = (label, ...kids) => h('div', { class: 'pop-row' }, h('div', { class: 'pop-lbl' }, label), ...kids);
  T.fontVal = h('span', { class: 'font-val', 'aria-live': 'polite' });
  T.themeSeg = h('div', { class: 'seg seg-theme', role: 'radiogroup', 'aria-label': 'Màu nền' });
  T.lhSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Giãn dòng' });
  T.wSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Độ rộng cột' });
  T.biSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Song ngữ' });
  T.vocSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Gạch chân từ trong sổ' });
  T.aaPop.append(
    row('Cỡ chữ', h('div', { class: 'stepper' },
      h('button', { class: 'btn btn-icon', type: 'button', title: 'Giảm cỡ chữ', 'aria-label': 'Giảm cỡ chữ', onclick: () => fontStep(-1) }, h('b', { style: { fontSize: '13px' } }, 'A−')),
      T.fontVal,
      h('button', { class: 'btn btn-icon', type: 'button', title: 'Tăng cỡ chữ', 'aria-label': 'Tăng cỡ chữ', onclick: () => fontStep(1) }, h('b', { style: { fontSize: '17px' } }, 'A+')))),
    row('Màu nền', T.themeSeg), row('Giãn dòng', T.lhSeg), row('Độ rộng cột', T.wSeg), row('Song ngữ', T.biSeg), row('Gạch chân từ trong sổ', T.vocSeg));
  syncAa();
}

const THEME_ICON = { light: 'sun', sepia: 'page', dark: 'moon' };
function syncAa() {
  if (!T.fontVal) return;
  T.fontVal.textContent = `${state.fontSize} px`;
  T.themeSeg.replaceChildren(...THEMES.map(([k, l]) => segBtn([icon(THEME_ICON[k], 15), l, state.theme === k ? h('span', { class: 'tick', 'aria-hidden': 'true' }, '✓') : null], state.theme === k, () => { applyTheme(k); syncAa(); })));
  T.lhSeg.replaceChildren(...LINE_HEIGHTS.map(([l, v]) => segBtn(l, state.lineHeight === v, () => setLineHeight(v))));
  T.wSeg.replaceChildren(...Object.entries(COL_WIDTHS).map(([k, [l]]) => segBtn(l, state.colWidth === k, () => setColWidth(k))));
  T.biSeg.replaceChildren(segBtn('Chồng', state.biLayout === 'stack', () => setBiLayout('stack'), { title: 'Gốc ở trên, bản dịch ngay bên dưới' }),
    segBtn('Hai cột', state.biLayout === 'cols', () => setBiLayout('cols'), { title: 'Gốc bên trái, bản dịch bên phải (cửa sổ từ 1150px)' }));
  T.vocSeg.replaceChildren(segBtn('Bật', state.vocabUnderline, () => { setVocabUnderline(true); syncAa(); }, { title: 'Gạch chấm các từ đã lưu trong sổ từ vựng; rê chuột để xem nghĩa' }),
    segBtn('Tắt', !state.vocabUnderline, () => { setVocabUnderline(false); syncAa(); }));
}

function applyReadPrefs() {
  const col = $('#rd-col');
  if (!col) return;
  col.style.fontSize = state.fontSize + 'px';
  col.style.setProperty('--rd-lh', String(state.lineHeight));
  col.style.setProperty('--rd-w', (COL_WIDTHS[state.colWidth] || COL_WIDTHS.medium)[1] + 'px');
  col.classList.toggle('bi-cols', state.biLayout === 'cols');
}
function setLineHeight(v) { state.lineHeight = v; store.set('lineHeight', v); applyReadPrefs(); syncAa(); }
function setColWidth(k) { state.colWidth = k; store.set('colWidth', k); applyReadPrefs(); syncAa(); }
function setBiLayout(k) { state.biLayout = k; store.set('biLayout', k); applyReadPrefs(); syncAa(); }

/** Phần trăm đã dịch của cả sách (theo đoạn) cho ngôn ngữ đích hiện hành. */
function transStats() {
  let done = 0; let total = 0;
  state.book.chapters.forEach((c, ci) => { const t = chapterTranslated(ci); c.paragraphs.forEach((_, i) => { total++; if (t[i]) done++; }); });
  return { done, total, pct: total ? Math.round((done / total) * 100) : 0 };
}

let trStart = 0;
const trSince = () => trStart || (trStart = Date.now());

function syncTrans() {
  if (!T.trPop || !state.book) return;
  const busy = busyTranslating();
  if (!busy) trStart = 0;
  const tl = langVi(targetLang());
  const { done, total, pct } = transStats();
  const tr = state.translating && state.translating.bookId === state.book.id ? state.translating : null;
  const sel = h('select', { class: 'lang-sel', id: 'rd-lang', 'aria-label': 'Dịch sang ngôn ngữ nào', title: 'Nhớ riêng cho cuốn này', disabled: busy, onchange: (e) => changeTarget(e.target.value) },
    LANGS.filter(([k]) => k !== originalLang()).map(([k, , vi]) => h('option', { value: k, selected: k === targetLang() }, vi[0].toUpperCase() + vi.slice(1))));
  const bpct = tr && tr.total ? Math.round((tr.done / tr.total) * 100) : 0;
  const what = tr?.single || (chapterBusy && !tr) ? 'Đang dịch chương này' : 'Đang dịch cả sách';
  // Giữ focus nếu người dùng đang ở trong popover (vd vừa bấm "Dịch chương này" rồi nút bị vô hiệu).
  const hadFocus = T.trPop.contains(document.activeElement);
  T.trPop.replaceChildren(...[
    h('div', { class: 'pop-row' }, h('label', { class: 'pop-lbl', for: 'rd-lang' }, 'Dịch sang'), sel),
    h('div', { class: 'pop-btns' },
      h('button', { class: 'btn', type: 'button', disabled: busy, onclick: () => translateCurrent() }, chapterBusy ? h('span', { class: 'spinner' }) : icon('globe', 16), 'Dịch chương này'),
      h('button', { class: 'btn', type: 'button', disabled: busy, onclick: translateAll }, state.translating && !state.translating.single ? h('span', { class: 'spinner' }) : icon('globe', 16), 'Dịch cả sách')),
    h('div', { class: 'pop-stat' },
      h('div', { class: 'bar', role: 'progressbar', 'aria-label': `Đã dịch sang ${tl}`, 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': String(pct) }, h('i', { style: { width: pct + '%' } })),
      h('span', null, `Đã dịch ${pct}% (${done}/${total} đoạn) sang ${tl}`)),
    busy ? h('div', { class: 'pop-busy', role: 'status' },
      h('span', { class: 'spinner' }),
      h('span', { class: 'grow' }, `${what}${tr?.total ? ` ${bpct}%` : '…'}${tr?.message ? ' · ' + tr.message : ''}`,
        // AI cài trên máy: lô đầu có thể mất cả phút mà chưa có đoạn nào xong → hiện số giây đã chờ.
        cliName() && !tr?.done ? h('span', { class: 'tr-wait' }, ' · ', elapsedSince(trSince(), 'đã chờ')) : null),
      h('button', { class: 'btn btn-sm', type: 'button', id: 'rd-cancel-tr', onclick: () => api.cancelTranslation().catch((e) => toastError('Không hủy được', e)) }, icon('stop', 13), 'Hủy')) : null].filter(Boolean));
  if (hadFocus && !T.trPop.contains(document.activeElement)) (T.trPop.querySelector('#rd-cancel-tr') || T.trBtn).focus();
  const label = busy ? (tr?.total ? `Dịch ${bpct}%` : 'Đang dịch') : 'Dịch';
  T.trBtn.replaceChildren(busy ? h('span', { class: 'spinner' }) : icon('globe'), h('span', { class: 'lbl' }, `${label} ▾`));
  T.trBtn.classList.toggle('on', busy);
  T.trBtn.setAttribute('aria-label', `${label}. Mở bảng dịch`);
}

function syncTools() {
  if (!T.bar) return;
  T.seg.replaceChildren(...[['original', 'Gốc'], ['translated', langNative(targetLang())], ['bilingual', 'Song ngữ']].map(([k, l]) => segBtn(l, state.mode === k, () => setMode(k))));
  T.listen.classList.toggle('on', isPlayerOpen());
  T.tocBtn.classList.toggle('on', state.tocOpen);
  T.tocBtn.setAttribute('aria-pressed', String(state.tocOpen));
  syncTrans();
}
const paintTools = syncTools;
const paintProgress = syncTrans;

let tocTab = 'toc';   // 'toc' | 'marks'

const isMarked = (ci, i) => state.bookmarks.some((b) => b.chapter === ci && b.paragraph === i);

function paintToc() {
  const el = $('#rd-toc');
  if (!el) return;
  const nMarks = noteCount();
  const tab = (k, label) => h('button', { class: 'toc-tab' + (tocTab === k ? ' on' : ''), type: 'button', role: 'tab', id: `rd-tab-${k}`, 'aria-selected': String(tocTab === k), 'aria-controls': 'rd-toc-panel', tabindex: tocTab === k ? '0' : '-1',
    onclick: () => { tocTab = k; paintToc(); $(`#rd-tab-${k}`)?.focus(); },
    onkeydown: (e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); tocTab = tocTab === 'toc' ? 'marks' : 'toc'; paintToc(); $(`#rd-tab-${tocTab}`)?.focus(); } } }, label);
  const tabs = h('div', { class: 'toc-tabs', role: 'tablist', 'aria-label': 'Mục lục và ghi chú' }, tab('toc', 'Mục lục'), tab('marks', nMarks ? `Ghi chú (${nMarks})` : 'Ghi chú'));
  const panel = h('div', { class: 'toc-panel', id: 'rd-toc-panel', role: 'tabpanel', 'aria-labelledby': `rd-tab-${tocTab}` });
  if (tocTab === 'toc') {
    panel.append(...state.book.chapters.map((c, i) =>
      h('button', { class: 'toc-item' + (i === state.chapter ? ' cur' : ''), type: 'button', onclick: () => goChapter(i) },
        h('span', { class: 'num' }, String(i + 1)), h('span', null, chapterTitle(i, state.mode === 'original' ? 'original' : 'translated')),
        isChapterTranslated(i) ? h('span', { class: 'chk', title: 'Đã dịch' }, icon('check', 15)) : null)));
  } else {
    notesPanel(panel, { toggleMark, exportNotes: exportMarks });
  }
  el.replaceChildren(tabs, panel);
  el.querySelector('.toc-item.cur')?.scrollIntoView({ block: 'nearest' });
}

/** Bấm 🔖 ở đoạn (hoặc xóa trong danh sách): bật/tắt đánh dấu, lưu theo sách. */
async function toggleMark(i, ci = state.chapter) {
  if (!state.book) return;
  const id = state.book.id;
  const orig = chapterOriginal(ci)[i] || '';
  const text = state.mode !== 'original' ? (chapterTranslated(ci)[i] || orig) : orig;
  try {
    const list = await api.toggleBookmark(id, ci, i, text);
    if (state.book?.id !== id) return;
    state.bookmarks = list;
    const marked = isMarked(ci, i);
    if (ci === state.chapter) {
      document.querySelectorAll(`#rd-col .para-mark[data-i="${i}"]`).forEach((b) => paintMark(b, marked));
    }
    paintToc();
  } catch (e) { toastError('Không lưu được đánh dấu', e); }
}
function paintMark(b, on) {
  b.classList.toggle('on', on);
  b.setAttribute('aria-pressed', String(on));
  const t = on ? 'Bỏ đánh dấu đoạn này' : 'Đánh dấu đoạn này';
  b.title = t; b.setAttribute('aria-label', t);
}
function markBtn(i) {
  const b = h('button', { class: 'para-mark', type: 'button', dataset: { i } }, icon('bookmark', 16));
  paintMark(b, isMarked(state.chapter, i));
  return b;
}

/** Nhảy tới một đoạn của một chương (từ danh sách đánh dấu): đổi chương nếu cần rồi cuộn tới và nháy nhẹ. */
export function jumpTo(ci, pi) {
  const go = () => {
    const el = $(`#rd-col .para[data-i="${pi}"]`);
    if (!el) return;
    detached = true;
    el.scrollIntoView({ block: 'center' });
    el.classList.add('flash'); setTimeout(() => el.classList.remove('flash'), 1600);
  };
  if (ci !== state.chapter) goChapter(ci, { paragraph: pi });
  requestAnimationFrame(go);
}

// ---------- tiến độ đang đọc (cả sách) ----------
function updateMeter() {
  if (meterRaf) return;
  meterRaf = requestAnimationFrame(() => {
    meterRaf = 0;
    const sc = $('#rd-scroll'); const m = $('#rd-meter');
    if (!sc || !m || !state.book) return;
    const ci = state.chapter; const n = state.book.chapters.length;
    const frac = sc.scrollHeight > 0 ? Math.min(1, (sc.scrollTop + sc.clientHeight) / sc.scrollHeight) : 1;   // phần chương đã lướt qua (tới đáy = 1)
    const cnt = state.book.chapters[ci]?.paragraphs.length || 0;
    const pct = Math.max(0, Math.min(100, Math.round(((bookStarts[ci] + frac * cnt) / bookTotal) * 100)));
    const text = `Chương ${ci + 1}/${n} · ${pct}%`;
    const bar = m.querySelector('.rd-meter-bar');
    bar.firstChild.style.width = pct + '%';
    bar.setAttribute('aria-valuenow', String(pct)); bar.setAttribute('aria-valuetext', text);
    m.querySelector('.rd-meter-txt').textContent = text;
  });
}

// ---------- chế độ tập trung (Zen) ----------
function setPeek(on) {
  if (!state.zen) return;
  if (on) host?.style.setProperty('--rd-tools-h', `${host.querySelector('#rd-tools')?.offsetHeight || 48}px`);
  host?.classList.toggle('rd-peek', on);
}
export function toggleZen(force) {
  if (!host || state.view !== 'reader') return;
  state.zen = typeof force === 'boolean' ? force : !state.zen;
  host.classList.toggle('rd-zen', state.zen);
  host.classList.remove('rd-peek');
  if (state.zen) toast('Chế độ tập trung: rê chuột lên mép trên để hiện thanh công cụ. Bấm Z hoặc Esc để thoát.', { ms: 4500 });
  else $('#rd-scroll')?.focus({ preventScroll: true });
  updateMeter();
}

function toggleToc() {
  state.tocOpen = !state.tocOpen;
  store.set('tocOpen', state.tocOpen);
  $('#rd-toc')?.classList.toggle('collapsed', !state.tocOpen);
  syncTools();
}

function fontStep(d) {
  state.fontSize = Math.max(13, Math.min(32, state.fontSize + d));
  store.set('fontSize', state.fontSize);
  applyReadPrefs(); syncAa();
}

function paintChapter(scrollTo = 0, toTop = false, instant = false) {
  const col = $('#rd-col');
  if (!col) return;
  applyReadPrefs();
  const ci = state.chapter;
  const orig = chapterOriginal(ci);
  const tr = chapterTranslated(ci);
  const total = state.book.chapters.length;
  const wantTr = state.mode !== 'original';
  const anyTr = hasAnyTranslation(ci);

  const kids = [h('h1', null, h('small', null, `Chương ${ci + 1} / ${total}`), chapterTitle(ci))];
  if (wantTr && !anyTr) {
    kids.push(h('div', { class: 'banner', role: 'status' },
      h('span', null, `Chương này chưa dịch sang ${langVi(targetLang())} — đang hiển thị bản gốc.`),
      h('button', { class: 'btn btn-sm btn-primary', disabled: busyTranslating(), onclick: () => translateCurrent({ thenMode: 'bilingual' }) }, `Dịch sang ${langVi(targetLang())}`)));
  }
  orig.forEach((p, i) => {
    if (state.mode === 'bilingual' && anyTr) {
      kids.push(h('div', { class: 'bi' },
        h('p', { class: 'para', dataset: { i }, lang: originalLang() }, p, listenBtn(i, 'orig'), markBtn(i)),
        tr[i] ? h('p', { class: 'para trans', dataset: { i }, lang: targetLang() }, tr[i], listenBtn(i, 'trans')) : null));
    } else {
      const text = wantTr && tr[i] ? tr[i] : p;
      kids.push(h('p', { class: 'para', dataset: { i }, lang: wantTr && tr[i] ? targetLang() : originalLang() }, text, listenBtn(i, wantTr && tr[i] ? 'trans' : 'orig'), markBtn(i)));
    }
  });
  kids.push(h('div', { class: 'chapter-nav' },
    h('button', { class: 'btn', disabled: ci === 0, onclick: () => stepChapter(-1) }, icon('back'), 'Chương trước'),
    h('button', { class: 'btn', disabled: ci >= total - 1, onclick: () => stepChapter(1) }, 'Chương sau', icon('next'))));
  col.replaceChildren(...kids);
  renderedTr = orig.map((_, i) => !!tr[i]); renderedAny = anyTr;

  const sc = $('#rd-scroll');
  if (sc) {
    sc.style.scrollBehavior = 'auto';
    if (toTop || !scrollTo) sc.scrollTop = 0;
    else col.querySelector(`.para[data-i="${scrollTo}"]`)?.scrollIntoView({ block: 'start' });
    if (!instant) requestAnimationFrame(() => { sc.style.scrollBehavior = ''; }); else sc.style.scrollBehavior = '';
  }
  setupObserver();
  if (state.activePara >= 0) markActive(state.activePara, false);
  updateMeter();
  emit('chapter-painted', { chapter: ci });
}

/** Dịch cả sách báo tiến độ liên tục: chỉ cập nhật những đoạn vừa có bản dịch, không vẽ lại cả chương (giữ vùng bôi đen và vị trí cuộn). */
function patchChapter() {
  const col = $('#rd-col');
  if (!col || state.mode === 'original') return;
  const ci = state.chapter; const tr = chapterTranslated(ci);
  const changed = [];
  chapterOriginal(ci).forEach((_, i) => { if (tr[i] && !renderedTr[i]) changed.push(i); });
  if (!changed.length) return;
  clearSearchMarks();
  if (!renderedAny) { paintChapter(visiblePara); return; }   // đoạn dịch đầu tiên: bố cục đổi (bỏ banner), vẽ lại một lần
  for (const i of changed) {
    if (state.mode === 'bilingual') {
      const bi = col.querySelectorAll('.bi')[i];
      if (!bi || bi.querySelector('.trans')) continue;
      const p = h('p', { class: 'para trans' + (state.activePara === i ? ' active' : ''), dataset: { i }, lang: targetLang() }, tr[i], listenBtn(i, 'trans'));
      bi.append(p);
    } else {
      const p = col.querySelector(`.para[data-i="${i}"]`);
      if (!p) continue;
      setParaText(p, tr[i], targetLang());   // bỏ <mark> tô sáng của lớp cũ; tô sáng của bản dịch vẽ lại khi 'chapter-painted'
      const b = p.querySelector('.para-listen'); if (b) { b.dataset.side = 'trans'; paintListen(b, listenState()); }
    }
    renderedTr[i] = true;
  }
  emit('chapter-painted', { chapter: ci });
}

function setupObserver() {
  observer?.disconnect();
  visible = new Map();
  const sc = $('#rd-scroll');
  if (!sc) return;
  observer = new IntersectionObserver((entries) => {
    for (const e of entries) visible.set(Number(e.target.dataset.i), e.isIntersecting);
    const first = [...visible.entries()].filter(([, v]) => v).map(([i]) => i).sort((a, b) => a - b)[0];
    if (first != null && first !== visiblePara) { visiblePara = first; state.visiblePara = first; saveProgress(); }
  }, { root: sc, threshold: 0.01 });
  sc.querySelectorAll('.para:not(.trans)').forEach((p) => observer.observe(p));
}

// ---------- tô sáng đoạn đang đọc to ----------
function markActive(i, scroll = true) {
  const col = $('#rd-col');
  if (!col) return;
  col.querySelectorAll('.para.active').forEach((p) => p.classList.remove('active'));
  const els = col.querySelectorAll(`.para[data-i="${i}"]`);
  els.forEach((p) => p.classList.add('active'));
  if (scroll && els[0]) {
    if (detached) updateFollow();
    else els[0].scrollIntoView({ block: 'center', behavior: 'smooth' });
  }
  updateFollow();
}
/** Nút "Về đoạn đang đọc": chỉ hiện khi đang nghe, người dùng tự cuộn đi và đoạn đang đọc nằm ngoài khung nhìn. */
function updateFollow() {
  const btn = $('#rd-follow'); const sc = $('#rd-scroll');
  if (!btn || !sc) return;
  const el = state.activePara >= 0 ? $(`#rd-col .para.active`) : null;
  let off = false;
  if (el && detached) { const r = el.getBoundingClientRect(); const s = sc.getBoundingClientRect(); off = r.bottom < s.top || r.top > s.bottom; if (!off) detached = false; }
  btn.hidden = !(el && detached && off);
}
function bindUserScroll(sc) {
  const mark = () => { if (isPlayerOpen() && state.activePara >= 0) { detached = true; updateFollow(); } };
  ['wheel', 'touchmove'].forEach((ev) => sc.addEventListener(ev, mark, { passive: true }));
  sc.addEventListener('pointerdown', (e) => { if (e.target === sc) mark(); });   // kéo thanh cuộn
  sc.addEventListener('keydown', (e) => { if (['PageUp', 'PageDown', 'Home', 'End', 'ArrowUp', 'ArrowDown'].includes(e.key)) mark(); });
  sc.addEventListener('scroll', () => { if (detached) updateFollow(); }, { passive: true });
}
on('active-para', ({ index, user }) => {
  if (state.view !== 'reader') return;
  if (user) detached = false;
  markActive(index);
});

// ---------- dịch ----------
/** opts.thenMode: sau khi dịch xong tự chuyển sang chế độ xem này (nút "Dịch sang …" ở banner chương chưa dịch dùng 'bilingual'). */
export async function translateCurrent(opts = {}) {
  const thenMode = typeof opts?.thenMode === 'string' ? opts.thenMode : null;   // onclick truyền MouseEvent: bỏ qua
  if (!state.book || busyTranslating()) return;
  const id = state.book.id; const ci = state.chapter;
  chapterBusy = true; paintTools();
  state.translating = null;
  const unsub = await api.onTranslateProgress((p) => {   // đoạn mới dịch (p.items) do bộ nghe chung ở setupTranslateEvents vá vào
    if (p.bookId !== id) return;
    state.translating = { bookId: id, done: p.done, total: p.total, message: p.message, single: true };
    paintProgress();
  });
  try {
    const lang = targetLang();
    const call = api.translateChapter(id, ci, lang);
    trackAi(call);   // dịch nhanh / soát lỗi bấm sau sẽ hiện "đang chờ việc trước xong" (CLI chạy từng việc một)
    const t = await call;
    if (state.book?.id === id && state.target === lang) {
      state.translation = t;
      if (thenMode) { toast(`Đã dịch xong chương ${ci + 1}.`, { kind: 'ok' }); setMode(thenMode); }
      else if (state.mode === 'original') offerView(`Đã dịch xong chương ${ci + 1}.`, id);
      else toast(`Đã dịch xong chương ${ci + 1}.`, { kind: 'ok' });
    }
  } catch (e) { toastError('Dịch thất bại', e); }
  finally {
    unsub();
    chapterBusy = false; state.translating = null;
    if (state.view === 'reader' && state.book?.id === id) { paintTools(); paintProgress(); paintToc(); paintChapter(visiblePara); }
    emit('translation-updated', {});
  }
}

/** Dịch xong khi đang xem bản "Gốc": toast có nút chuyển thẳng sang bản dịch / song ngữ. */
function offerView(msg, bookId) {
  const go = (m) => () => { if (state.book?.id === bookId) setMode(m); };
  toast(msg, { kind: 'ok', ms: 12000, actions: [{ label: 'Xem bản dịch', run: go('translated') }, { label: 'Xem song ngữ', run: go('bilingual') }] });
}

export async function translateAll() {
  if (!state.book || busyTranslating()) return;
  const id = state.book.id;
  state.translating = { bookId: id, done: 0, total: 0, message: 'Đang bắt đầu…' };
  paintTools(); paintProgress();
  try { await api.translateBook(id, targetLang()); } catch (e) { state.translating = null; paintTools(); paintProgress(); toastError('Không bắt đầu dịch được', e); }
}

/** Vá các đoạn vừa dịch (`items: [[chỉ số đoạn, bản dịch], …]`, tiêu đề chương là -1) vào bản dịch đang mở rồi vẽ lại gộp, không tải lại cả bản dịch. */
function applyDelta(p) {
  const tr = state.translation;
  if (!p.items?.length || !tr || state.book?.id !== p.bookId || !tr.chapters[p.chapter]) return;
  for (const [i, text] of p.items) {
    if (i < 0) tr.chapter_titles[p.chapter] = text;
    else if (i < tr.chapters[p.chapter].length) tr.chapters[p.chapter][i] = text;
  }
  if (patchTimer) return;
  patchTimer = setTimeout(() => {
    patchTimer = 0;
    if (state.view === 'reader') { paintToc(); patchChapter(); }
    emit('translation-updated', {});
  }, 600);
}
let patchTimer = 0;

/** Tải lại cả bản dịch từ đĩa — chỉ dùng một lần khi việc dịch cả sách kết thúc (phòng khi mở sách giữa chừng nên lỡ vài lô). */
async function refetchTranslation() {
  if (!state.book) return;
  try {
    state.translation = await api.getTranslation(state.book.id, state.target);
    if (state.view === 'reader') { paintToc(); patchChapter(); }
    emit('translation-updated', {});
  } catch { /* bỏ qua; lần sau thử lại */ }
}

/** Phím tắt riêng của màn Đọc. Không đè phím sếp/Esc ngụy trang: bỏ qua hết khi đang ngụy trang hoặc có hộp thoại. */
function onReaderKey(e) {
  if (state.view !== 'reader' || !state.book || state.skin || state.panic || document.querySelector('#modals .modal')) return;
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && (e.key === 'f' || e.key === 'F')) { e.preventDefault(); openSearch(); return; }
  if (isSearchOpen() && e.key === 'F3') { e.preventDefault(); searchStep(e.shiftKey ? -1 : 1); return; }
  if (e.key === 'Escape' && isEditing()) return;   // ô sửa tự xử lý Esc (hủy sửa)
  if (e.key === 'Escape' && !(isBubbleOpen() && !isTyping(e)) && !document.querySelector('.menu:not([hidden])')) {   // bong bóng bôi đen tự xử lý Esc
    if (isSearchOpen()) { e.preventDefault(); closeSearch(true); } else if (state.zen) { e.preventDefault(); toggleZen(false); }
    return;
  }
  if ((e.key === 'z' || e.key === 'Z') && !e.ctrlKey && !e.metaKey && !e.altKey && !isTyping(e)) { e.preventDefault(); toggleZen(); }
}

export function setupTranslateEvents() {
  setupNotes();
  setupEdit();
  document.addEventListener('keydown', onReaderKey, true);
  setupSelection();
  api.onTranslateProgress((p) => {
    applyDelta(p);
    if (!state.translating || state.translating.single || p.bookId !== state.translating.bookId) return;
    state.translating = { bookId: p.bookId, done: p.done, total: p.total, message: p.message };
    paintProgress();
  });
  api.onTranslateDone(async (d) => {
    state.translating = null;
    if (state.book?.id === d.bookId) await refetchTranslation();
    if (state.view === 'reader') { paintTools(); paintProgress(); }
    if (d.ok) { if (state.mode === 'original' && state.book?.id === d.bookId) offerView('Đã dịch xong cả sách.', d.bookId); else toast('Đã dịch xong cả sách.', { kind: 'ok' }); }
    else if (/hủy/i.test(d.error || '')) toast(splitError(d.error).human, { kind: 'info' });
    else toastError('Việc dịch đã dừng', d.error || 'Không rõ lỗi');
  });
}

async function exportMarks() {
  if (!state.book) return;
  try {
    const path = await api.exportNotes(state.book.id);
    if (path) toast('Đã lưu ghi chú.', { kind: 'ok', ms: 8000, action: { label: 'Mở thư mục', run: () => api.revealPath(path).catch(() => {}) } });
  } catch (e) { toastError('Không xuất được ghi chú', e); }
}

export function leaveReader() {
  closeEdit();
  resetSearch(); hideBubble();
  state.zen = false; host?.classList.remove('rd-zen', 'rd-peek');
  flushProgress();
  observer?.disconnect();
}
