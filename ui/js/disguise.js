// Quản lý skin ngụy trang: bật/tắt, chuyển vòng, phím sếp (panic), tiêu đề cửa sổ giả.
import { api } from './api.js';
import { state, on, emit, skinParagraphs, chapterTitle } from './state.js';
import { clear, store, toast, $ } from './util.js';
import { pausePlayback } from './player.js';
import excel from './skins/excel.js';
import vscode from './skins/vscode.js';
import word from './skins/word.js';
import outlook from './skins/outlook.js';
import terminal from './skins/terminal.js';
import chat from './skins/chat.js';

export const SKINS = [excel, vscode, word, outlook, terminal, chat];
const byId = (id) => SKINS.find((s) => s.id === id);

let current = null;          // skin đang hiển thị
let fromNormal = false;      // panic được bật khi đang ở giao diện thường
const layer = () => $('#skin-layer');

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

function paint() {
  const el = layer();
  if (!current || !el) return;
  const keep = el.querySelector('[data-keep]');
  const top = keep ? keep.scrollTop : 0;
  clear(el);
  el.onkeydown = null;
  el.className = `skin-layer skin-${current.id}`;
  if (state.panic || !state.book) current.renderPanic(el);
  else current.render(el, ctx());
  if (keep) { const k = el.querySelector('[data-keep]'); if (k) k.scrollTop = top; }
  setTitle(current.windowTitle(null, null));   // tiêu đề không bao giờ chứa chữ của sách
  if (!state.panic && state.activePara >= 0) current.highlight?.(state.activePara);
}

function show() {
  const el = layer();
  el.hidden = false;
  el.tabIndex = -1;
  $('#shell').inert = true;
  $('#modals').replaceChildren();
  el.focus({ preventScroll: true });
}

export function isSkinActive() { return !!current; }

export function enterSkin(id) {
  const skin = byId(id);
  if (!skin) return;
  if (!state.book) { toast('Hãy mở một cuốn sách trước, rồi bật chế độ ngụy trang.'); return; }
  current = skin; state.skin = id; state.panic = false; fromNormal = false;
  show(); paint();
}

export function exitSkin() {
  if (!current) return;
  current = null; state.skin = null; state.panic = false; fromNormal = false;
  const el = layer();
  clear(el); el.hidden = true; el.className = '';
  $('#shell').inert = false;
  setTitle('BookUp');
}

export function cycleSkin() {
  if (state.panic) return;
  if (!state.book) { toast('Hãy mở một cuốn sách trước, rồi bật chế độ ngụy trang.'); return; }
  const i = current ? SKINS.indexOf(current) : -1;
  enterSkin(SKINS[(i + 1) % SKINS.length].id);
}

/** Phím sếp: bật/tắt màn hình "làm việc thật" ngay lập tức. */
export function toggleBoss() {
  if (state.panic) {
    state.panic = false;
    api.webWindowHide(false).catch(() => {});   // cửa sổ "Mở trang trong app" hiện lại
    if (fromNormal) { exitSkin(); return; }
    paint();
    return;
  }
  pausePlayback();
  api.webWindowHide(true).catch(() => {});      // boss key cũng ẩn cửa sổ web (nếu đang mở)
  fromNormal = !current;
  if (!current) { current = byId(getPanicSkin()); state.skin = current.id; show(); }
  state.panic = true;
  paint();
}

export function setupDisguise() {
  on('skin-enter', ({ id }) => enterSkin(id));
  const refresh = () => { if (current && !state.panic) paint(); };
  on('chapter-changed', refresh);
  on('mode-changed', refresh);
  on('translation-updated', refresh);
  on('active-para', ({ index }) => { if (current && !state.panic) current.highlight?.(index); });
}
