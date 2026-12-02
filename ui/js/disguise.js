// Quản lý skin ngụy trang: bật/tắt, chuyển vòng, phím sếp (panic), tiêu đề cửa sổ giả.
import { api } from './api.js';
import { state, on, emit, skinParagraphs, chapterTitle } from './state.js';
import { clear, store, debounce, $ } from './util.js';
import { pausePlayback } from './player.js';
import excel from './skins/excel.js';
import vscode from './skins/vscode.js';
import word from './skins/word.js';
import outlook from './skins/outlook.js';
import terminal from './skins/terminal.js';
import chat from './skins/chat.js';
import { zalo, whatsapp, telegram } from './skins/messenger.js';

export const SKINS = [excel, vscode, word, outlook, terminal, chat, zalo, whatsapp, telegram];
const byId = (id) => SKINS.find((s) => s.id === id);

let current = null;          // skin đang hiển thị
let fromNormal = false;      // panic được bật khi đang ở giao diện thường
const layer = () => $('#skin-layer');
let wasFullscreen = null;    // trạng thái toàn màn hình trước khi vào skin (null = chưa áp dụng)
let pendingScroll = null;    // đoạn cần cuộn tới sau lần vẽ kế tiếp

/** Tùy chọn "Toàn màn hình khi ngụy trang" (mặc định tắt: tự chiếm cả màn hình gây bất ngờ). */
export const getDisguiseFullscreen = () => store.get('disguiseFullscreen', false) === true;
export const setDisguiseFullscreen = (v) => store.set('disguiseFullscreen', !!v);

export function getPanicSkin() {
  const id = store.get('panicSkin', 'excel');
  return byId(id) ? id : 'excel';
}

function ctx() {
  const n = state.book.chapters.length;
  return {
    book: state.book,
    chapterIndex: state.chapter,
    chapters: state.book.chapters.map((_, i) => ({ title: chapterTitle(i) })),
    chapterCount: n,
    paragraphs: skinParagraphs(),
    activeParagraph: state.activePara,
    onNavigate: async (i) => { const { goChapter } = await import('./reader.js'); goChapter(i); },
  };
}

function setTitle(t) {
  document.title = t;
  api.setWindowTitle(t).catch(() => {});
}

/** Vào skin: toàn màn hình (nếu bật) + icon trung tính. Idempotent. */
function applyWindowMode() {
  const fs = getDisguiseFullscreen();
  api.setWindowDisguiseIcon(true).catch(() => {});
  if (fs && wasFullscreen === null) api.setWindowFullscreen(true).then((was) => { wasFullscreen = was; }).catch(() => { wasFullscreen = false; });
  if (!fs && wasFullscreen !== null) restoreWindowMode(true);
}

function restoreWindowMode(keepIcon = false) {
  if (!keepIcon) api.setWindowDisguiseIcon(false).catch(() => {});
  if (wasFullscreen === null) return;
  const was = wasFullscreen; wasFullscreen = null;
  api.setWindowFullscreen(was).catch(() => {});
}

// ---------- đồng bộ vị trí đọc ----------
const curPara = () => (state.activePara >= 0 ? state.activePara : state.visiblePara || 0);
const scroller = () => layer()?.querySelector('[data-keep]');
const stickyOffset = (box) => box.querySelector('thead')?.offsetHeight || 0;

function scrollToPara(i) {
  const box = scroller();
  const el = box?.querySelector(`[data-p="${i}"]`);
  if (!el) return;
  if (!i) { box.scrollTop = 0; return; }   // đầu chương: giữ nguyên phần đầu trang (tiêu đề, hàng nhóm…)
  box.scrollTop += el.getBoundingClientRect().top - box.getBoundingClientRect().top - stickyOffset(box);
}

function firstVisiblePara(box) {
  const top = box.getBoundingClientRect().top + stickyOffset(box) + 2;
  for (const el of box.querySelectorAll('[data-p]')) {
    if (el.getBoundingClientRect().bottom > top) return Number(el.dataset.p);
  }
  return null;
}

const persist = debounce(() => {
  if (state.book) api.saveProgress(state.book.id, state.chapter, state.visiblePara || 0).catch(() => {});
}, 1000);

const onSkinScroll = debounce(() => {
  if (!current || state.panic || !state.book) return;
  const box = scroller();
  const p = box ? firstVisiblePara(box) : null;
  if (p == null || p === state.visiblePara) return;
  state.visiblePara = p;
  persist();
}, 150);

function paint() {
  const el = layer();
  if (!current || !el) return;
  const keep = el.querySelector('[data-keep]');
  const top = keep ? keep.scrollTop : 0;
  clear(el);
  el.onkeydown = null;
  el.className = `skin-layer skin-${current.id}${getDisguiseFullscreen() ? '' : ' no-wc'}`;   // không toàn màn hình: ẩn nút – ▢ ✕ giả
  if (state.panic || !state.book) current.renderPanic(el);
  else current.render(el, ctx());
  if (keep) { const k = el.querySelector('[data-keep]'); if (k) k.scrollTop = top; }
  const box = scroller();
  if (box && !state.panic) {
    box.addEventListener('scroll', onSkinScroll, { passive: true });
    if (pendingScroll != null) { scrollToPara(pendingScroll); pendingScroll = null; }
  }
  setTitle(current.windowTitle(null, null));   // tiêu đề không bao giờ chứa chữ của sách
  if (!state.panic && state.activePara >= 0) current.highlight?.(state.activePara);
}

function show() {
  const el = layer();
  el.hidden = false;
  document.body.classList.add('disguised');
  el.tabIndex = -1;
  $('#shell').inert = true;
  $('#modals').replaceChildren();
  el.focus({ preventScroll: true });
}

export function isSkinActive() { return !!current; }

export function enterSkin(id) {
  const skin = byId(id);
  if (!skin) return;
  // Chưa mở sách thì skin hiện màn hình "làm việc" giả (paint() đã tự dùng renderPanic khi không có sách).
  current = skin; state.skin = id; state.panic = false; fromNormal = false;
  pendingScroll = state.book ? curPara() : null;
  show(); applyWindowMode(); paint();
}

export function exitSkin() {
  if (!current) return;
  if (!state.panic) onSkinScroll.flush();
  persist.flush();
  const back = state.book && !state.panic && !fromNormal ? state.visiblePara || 0 : null;
  current = null; state.skin = null; state.panic = false; fromNormal = false;
  const el = layer();
  clear(el); el.hidden = true; el.className = '';
  document.body.classList.remove('disguised');
  $('#shell').inert = false;
  setTitle('BookUp');
  restoreWindowMode();
  // Reader quay về đúng đoạn đã đọc trong skin.
  if (back != null && state.view === 'reader') emit('goto', { view: 'reader', scrollTo: back });
}

export function cycleSkin() {
  if (state.panic) return;
  const i = current ? SKINS.indexOf(current) : -1;
  enterSkin(SKINS[(i + 1) % SKINS.length].id);
}

/** Phím sếp: bật/tắt màn hình "làm việc thật" ngay lập tức. */
export function toggleBoss() {
  if (state.panic) {
    state.panic = false;
    pendingScroll = state.book ? curPara() : null;
    api.webWindowHide(false).catch(() => {});   // cửa sổ "Mở trang trong app" hiện lại
    if (fromNormal) { exitSkin(); return; }
    paint();
    return;
  }
  pausePlayback();
  api.webWindowHide(true).catch(() => {});      // boss key cũng ẩn cửa sổ web (nếu đang mở)
  fromNormal = !current;
  if (!current) { current = byId(getPanicSkin()); state.skin = current.id; show(); applyWindowMode(); }
  state.panic = true;
  paint();
}

export function setupDisguise() {
  on('skin-enter', ({ id }) => enterSkin(id));
  const refresh = () => { if (current && !state.panic) paint(); };
  on('chapter-changed', () => { pendingScroll = curPara(); refresh(); });
  on('mode-changed', refresh);
  on('translation-updated', refresh);
  on('active-para', ({ index }) => { if (current && !state.panic) current.highlight?.(index); });
}
