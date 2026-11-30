// Màn hình Đọc: mục lục, vùng đọc, chế độ Gốc/<ngôn ngữ đích>/Song ngữ, ô chọn ngôn ngữ đích, dịch, lưu vị trí.
import { api } from './api.js';
import {
  state, emit, on, chapterOriginal, chapterTranslated, chapterTitle, isChapterTranslated, hasAnyTranslation,
  targetLang, originalLang, LANGS, langNative, langVi,
} from './state.js';
import { h, clear, icon, toast, toastError, errMsg, splitError, debounce, store, $ } from './util.js';
import { themeButton, disguiseMenu, skinList } from './chrome.js';
import { openExportDialog } from './exportdlg.js';
import { togglePlayer, isPlayerOpen, closePlayer, listenParagraph, listenState } from './player.js';

let host = null;
let observer = null;
let visible = new Map();
let visiblePara = 0;
let chapterBusy = false;       // đang "Dịch chương này"
let lastRefetch = 0;
let renderedTr = [];           // đoạn nào của chương đang vẽ ra bản dịch (để cập nhật tại chỗ khi dịch cả sách)
let renderedAny = false;       // lúc vẽ chương đã có ít nhất một đoạn dịch (bố cục song ngữ / không banner)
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
    const [book, meta] = await Promise.all([api.getBook(id), api.listBooks().catch(() => [])]);
    state.book = book;
    try { state.target = await api.getBookTarget(id); } catch { state.target = book.language === 'vi' ? 'en' : 'vi'; }
    try { state.translation = await api.getTranslation(id, state.target); } catch { state.translation = null; }
    const prog = meta.find((m) => m.id === id)?.progress;
    state.chapter = clamp(chapter ?? prog?.chapter ?? 0);
    visiblePara = paragraph ?? (chapter == null ? prog?.paragraph : 0) ?? 0;
    state.visiblePara = visiblePara;
    state.activePara = -1;
    state.translating = null;
    emit('goto', { view: 'reader', scrollTo: visiblePara });
  } catch (e) { toastError('Không mở được sách', e); }
}

function clamp(c) { return Math.max(0, Math.min((state.book?.chapters.length || 1) - 1, c | 0)); }

export async function goChapter(ci, opts = {}) {
  if (!state.book) return;
  ci = clamp(ci);
  if (ci === state.chapter && !opts.force) return;
  state.chapter = ci;
  visiblePara = 0; state.visiblePara = 0;
  state.activePara = -1;
  saveProgress();
  emit('chapter-changed', { chapter: ci, paragraph: opts.paragraph || 0, fromPlayer: !!opts.fromPlayer });
  if (state.view === 'reader') { paintToc(); paintChapter(opts.paragraph || 0, true); }
}

export function stepChapter(d) { return goChapter(state.chapter + d); }

/** Đổi ngôn ngữ đích của cuốn đang đọc (lưu riêng theo sách) và nạp bản dịch tương ứng (có thể chưa có). */
export async function changeTarget(lang) {
  if (!state.book || lang === state.target || busyTranslating()) return;
  const id = state.book.id;
  try {
    state.target = await api.setBookTarget(id, lang);
    try { state.translation = await api.getTranslation(id, state.target); } catch { state.translation = null; }
  } catch (e) { toastError('Không đổi được ngôn ngữ đích', e); }
  if (state.view === 'reader' && state.book?.id === id) { paintTools(); paintToc(); paintChapter(visiblePara); }
  emit('translation-updated', {});
}

export function setMode(m) {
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
  el.append(h('div', { id: 'rd-tools' }), h('div', { id: 'rd-prog' }),
    h('div', { class: 'reader-main' },
      h('nav', { class: 'toc' + (state.tocOpen ? '' : ' collapsed'), id: 'rd-toc', 'aria-label': 'Mục lục' }),
      h('div', { class: 'read-scroll', id: 'rd-scroll' }, h('div', { class: 'read-col', id: 'rd-col' }),
        h('div', { class: 'follow-wrap' }, h('button', { id: 'rd-follow', class: 'follow-btn', type: 'button', hidden: true, onclick: () => { detached = false; markActive(state.activePara, true); } }, icon('headphones', 15), 'Về đoạn đang đọc')))));
  paintTools(); paintToc(); paintProgress();
  detached = false;
  bindUserScroll($('#rd-scroll'));
  paintChapter(opts.scrollTo ?? visiblePara, false, true);
}

/** Nút tai nghe ở góc trên bên phải của một đoạn: bấm để nghe từ đoạn này. */
function listenBtn(i, sd) {
  const b = h('button', { class: 'para-listen', type: 'button', title: 'Nghe đoạn này', 'aria-label': 'Nghe đoạn này', dataset: { i, side: sd },
    onclick: (e) => { e.stopPropagation(); detached = false; listenParagraph(i, sd); } });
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
on('player-state', (ls) => {
  document.querySelectorAll('.para-listen').forEach((b) => paintListen(b, ls));
  $('#btn-listen')?.classList.toggle('on', isPlayerOpen());
});

function busyTranslating() { return chapterBusy || (state.translating && state.translating.bookId === state.book?.id); }

function paintTools() {
  const t = $('#rd-tools');
  if (!t) return;
  const b = state.book;
  const modeSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Chế độ xem' },
    [['original', 'Gốc'], ['translated', langNative(targetLang())], ['bilingual', 'Song ngữ']].map(([k, l]) =>
      h('button', { class: state.mode === k ? 'on' : '', role: 'radio', 'aria-checked': String(state.mode === k), onclick: () => setMode(k) }, l)));
  const busy = busyTranslating();
  const tl = langVi(targetLang());
  const langSel = h('select', { class: 'lang-sel', 'aria-label': 'Ngôn ngữ đích', title: 'Dịch sang ngôn ngữ nào (nhớ riêng cho cuốn này)', disabled: busy, onchange: (e) => changeTarget(e.target.value) },
    LANGS.filter(([k]) => k !== originalLang()).map(([k, , vi]) => h('option', { value: k, selected: k === targetLang() }, `Đích: ${vi}`)));
  const trChap = h('button', { class: 'btn', disabled: busy, title: `Dịch các đoạn còn thiếu của chương đang đọc sang ${tl}`, onclick: translateCurrent },
    chapterBusy ? h('span', { class: 'spinner' }) : icon('globe'), `Dịch chương này sang ${tl}`);
  const trBook = h('button', { class: 'btn', disabled: busy, onclick: translateAll },
    state.translating ? h('span', { class: 'spinner' }) : icon('globe'), `Dịch cả sách sang ${tl}`);
  const dm = h('span');
  skinList().then((l) => dm.replaceWith(disguiseMenu(l)));
  t.replaceChildren(h('div', { class: 'reader-tools' },
    h('button', { class: 'btn', onclick: () => { flushProgress(); emit('goto', { view: 'library' }); } }, icon('back'), 'Thư viện'),
    h('button', { class: 'btn btn-icon' + (state.tocOpen ? ' on' : ''), title: 'Mục lục', 'aria-label': 'Bật/tắt mục lục', onclick: toggleToc }, icon('list')),
    h('div', { class: 'title', title: b.title }, b.title),
    modeSeg, langSel, trChap, trBook,
    h('div', { class: 'spacer' }),
    h('div', { class: 'tool-group' },
      h('button', { class: 'btn btn-icon', title: 'Giảm cỡ chữ', 'aria-label': 'Giảm cỡ chữ', onclick: () => fontStep(-1) }, h('span', { style: { fontSize: '13px', fontWeight: 600 } }, 'A-')),
      h('button', { class: 'btn btn-icon', title: 'Tăng cỡ chữ', 'aria-label': 'Tăng cỡ chữ', onclick: () => fontStep(1) }, h('span', { style: { fontSize: '17px', fontWeight: 600 } }, 'A+')),
      themeButton()),
    h('button', { id: 'btn-listen', class: 'btn' + (isPlayerOpen() ? ' on' : ''), title: 'Sách nói', onclick: () => { togglePlayer(); paintTools(); } }, icon('headphones'), 'Nghe'),
    h('button', { class: 'btn', onclick: () => openExportDialog(b.id, b.title) }, icon('download'), 'Xuất…'),
    dm,
    h('button', { class: 'btn btn-icon', title: 'Cài đặt', 'aria-label': 'Cài đặt', onclick: () => emit('goto', { view: 'settings' }) }, icon('gear'))));
}

function paintProgress() {
  const el = $('#rd-prog');
  if (!el) return;
  const tr = state.translating;
  if (!tr || tr.bookId !== state.book?.id) { el.replaceChildren(); return; }
  const pct = tr.total ? Math.round((tr.done / tr.total) * 100) : 0;
  el.replaceChildren(h('div', { class: 'progress-line' },
    h('span', { class: 'spinner' }), h('b', null, `Đang dịch cả sách ${pct}%`),
    h('div', { class: 'bar' }, h('i', { style: { width: pct + '%' } })),
    h('span', { class: 'msg' }, tr.message || ''),
    h('button', { class: 'btn btn-sm', onclick: () => api.cancelTranslation().catch((e) => toastError('Không hủy được', e)) }, icon('stop', 13), 'Hủy')));
}

function paintToc() {
  const el = $('#rd-toc');
  if (!el) return;
  el.replaceChildren(h('h3', null, 'Mục lục'), ...state.book.chapters.map((c, i) =>
    h('a', { class: i === state.chapter ? 'cur' : '', role: 'button', tabindex: '0', onclick: () => goChapter(i), onkeydown: (e) => { if (e.key === 'Enter') goChapter(i); } },
      h('span', { class: 'num' }, String(i + 1)), h('span', null, chapterTitle(i, state.mode === 'original' ? 'original' : 'translated')),
      isChapterTranslated(i) ? h('span', { class: 'chk', title: 'Đã dịch' }, icon('check', 15)) : null)));
  el.querySelector('a.cur')?.scrollIntoView({ block: 'nearest' });
}

function toggleToc() {
  state.tocOpen = !state.tocOpen;
  store.set('tocOpen', state.tocOpen);
  $('#rd-toc')?.classList.toggle('collapsed', !state.tocOpen);
  paintTools();
}

function fontStep(d) {
  state.fontSize = Math.max(13, Math.min(32, state.fontSize + d));
  store.set('fontSize', state.fontSize);
  const col = $('#rd-col');
  if (col) col.style.fontSize = state.fontSize + 'px';
}

function paintChapter(scrollTo = 0, toTop = false, instant = false) {
  const col = $('#rd-col');
  if (!col) return;
  col.style.fontSize = state.fontSize + 'px';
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
      h('button', { class: 'btn btn-sm btn-primary', disabled: busyTranslating(), onclick: translateCurrent }, `Dịch sang ${langVi(targetLang())}`)));
  }
  orig.forEach((p, i) => {
    if (state.mode === 'bilingual' && anyTr) {
      kids.push(h('div', { class: 'bi' },
        h('p', { class: 'para', dataset: { i }, lang: originalLang() }, p, listenBtn(i, 'orig')),
        tr[i] ? h('p', { class: 'para trans', dataset: { i }, lang: targetLang() }, tr[i], listenBtn(i, 'trans')) : null));
    } else {
      const text = wantTr && tr[i] ? tr[i] : p;
      kids.push(h('p', { class: 'para', dataset: { i }, lang: wantTr && tr[i] ? targetLang() : originalLang() }, text, listenBtn(i, wantTr && tr[i] ? 'trans' : 'orig')));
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
}

/** Dịch cả sách báo tiến độ liên tục: chỉ cập nhật những đoạn vừa có bản dịch, không vẽ lại cả chương (giữ vùng bôi đen và vị trí cuộn). */
function patchChapter() {
  const col = $('#rd-col');
  if (!col || state.mode === 'original') return;
  const ci = state.chapter; const tr = chapterTranslated(ci);
  const changed = [];
  chapterOriginal(ci).forEach((_, i) => { if (tr[i] && !renderedTr[i]) changed.push(i); });
  if (!changed.length) return;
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
      const node = [...p.childNodes].find((n) => n.nodeType === 3);
      if (node) node.nodeValue = tr[i]; else p.prepend(tr[i]);
      p.lang = targetLang();
      const b = p.querySelector('.para-listen'); if (b) { b.dataset.side = 'trans'; paintListen(b, listenState()); }
    }
    renderedTr[i] = true;
  }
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
export async function translateCurrent() {
  if (!state.book || busyTranslating()) return;
  const id = state.book.id; const ci = state.chapter;
  chapterBusy = true; paintTools();
  state.translating = null;
  const unsub = await api.onTranslateProgress((p) => {
    if (p.bookId !== id) return;
    state.translating = { bookId: id, done: p.done, total: p.total, message: p.message, single: true };
    paintProgress();
  });
  try {
    const lang = targetLang();
    const t = await api.translateChapter(id, ci, lang);
    if (state.book?.id === id && state.target === lang) {
      state.translation = t;
      toast(`Đã dịch xong chương ${ci + 1}.`, { kind: 'ok' });
      if (state.mode === 'original') toast(`Chuyển sang "${langNative(targetLang())}" hoặc "Song ngữ" để xem bản dịch.`);
    }
  } catch (e) { toastError('Dịch thất bại', e); }
  finally {
    unsub();
    chapterBusy = false; state.translating = null;
    if (state.view === 'reader' && state.book?.id === id) { paintTools(); paintProgress(); paintToc(); paintChapter(visiblePara); }
    emit('translation-updated', {});
  }
}

export async function translateAll() {
  if (!state.book || busyTranslating()) return;
  const id = state.book.id;
  state.translating = { bookId: id, done: 0, total: 0, message: 'Đang bắt đầu…' };
  paintTools(); paintProgress();
  try { await api.translateBook(id, targetLang()); } catch (e) { state.translating = null; paintTools(); paintProgress(); toastError('Không bắt đầu dịch được', e); }
}

async function refetchTranslation() {
  if (!state.book) return;
  try {
    state.translation = await api.getTranslation(state.book.id, state.target);
    lastRefetch = Date.now();
    if (state.view === 'reader') { paintToc(); patchChapter(); }
    emit('translation-updated', {});
  } catch { /* bỏ qua; lần sau thử lại */ }
}

export function setupTranslateEvents() {
  api.onTranslateProgress((p) => {
    if (!state.translating || state.translating.single || p.bookId !== state.translating.bookId) return;
    state.translating = { bookId: p.bookId, done: p.done, total: p.total, message: p.message };
    paintProgress();
    if (Date.now() - lastRefetch > 2500 && state.book?.id === p.bookId) refetchTranslation();
  });
  api.onTranslateDone(async (d) => {
    state.translating = null;
    if (state.book?.id === d.bookId) await refetchTranslation();
    if (state.view === 'reader') { paintTools(); paintProgress(); }
    if (d.ok) toast('Đã dịch xong cả sách.', { kind: 'ok' });
    else if (/hủy/i.test(d.error || '')) toast(splitError(d.error).human, { kind: 'info' });
    else toastError('Việc dịch đã dừng', d.error || 'Không rõ lỗi');
  });
}

export function leaveReader() {
  flushProgress();
  observer?.disconnect();
}
