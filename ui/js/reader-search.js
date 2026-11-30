// Tìm trong sách (Ctrl+F): ô tìm nổi, tìm cả sách theo bản đang hiển thị, bỏ dấu khi so, tô sáng chữ khớp.
// Sách lớn: chỉ mục (chữ đã "gấp" dấu/hoa thường) dựng từng phần theo ngân sách thời gian rồi nhường luồng, tìm cũng vậy — UI không bị treo.
import { state, on, chapterOriginal, chapterTranslated } from './state.js';
import { h, icon, $, debounce } from './util.js';
import { goChapter } from './reader.js';

const MAX_HITS = 5000;      // quá số này thì dừng đếm, hiện "5000+"
const SLICE_MS = 12;        // mỗi lát làm việc tối đa ~12ms rồi nhường luồng

// ---------- bỏ dấu ----------
const COMBINING = /[̀-ͯ]/g;
const ASCII = /^[\x00-\x7f]*$/;

/** Gấp một đoạn chữ: bỏ dấu (kể cả đ→d), hạ chữ thường, NBSP→cách. wantMap: trả thêm map vị trí gấp → vị trí gốc. */
export function fold(text, wantMap = false) {
  if (!wantMap && ASCII.test(text)) return { s: text.toLowerCase(), map: null };
  let s = '';
  const map = wantMap ? [] : null;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    let n;
    if (c.charCodeAt(0) < 128) n = c.toLowerCase();
    else if (c === 'đ' || c === 'Đ') n = 'd';
    else if (c === ' ') n = ' ';
    else { n = c.normalize('NFD').replace(COMBINING, '').toLowerCase(); if (n.length > 1) n = n[0]; }
    if (!n) continue;          // dấu rời đứng một mình: bỏ
    s += n;
    if (map) map.push(i);
  }
  if (map) map.push(text.length);
  return { s, map };
}
const foldQuery = (q) => fold(q.trim().replace(/\s+/g, ' ')).s;

const tick = () => new Promise((r) => setTimeout(r, 0));

// ---------- nội dung có thể tìm theo chế độ xem ----------
/** Các khối chữ đang hiển thị của một chương: [{ pi, side: 'orig'|'trans', text }]. */
function entriesOf(ci) {
  const orig = chapterOriginal(ci); const tr = chapterTranslated(ci); const out = [];
  orig.forEach((p, i) => {
    if (state.mode === 'original') out.push({ pi: i, side: 'orig', text: p });
    else if (state.mode === 'translated') { if (tr[i]) out.push({ pi: i, side: 'trans', text: tr[i] }); else out.push({ pi: i, side: 'orig', text: p }); }
    else { out.push({ pi: i, side: 'orig', text: p }); if (tr[i]) out.push({ pi: i, side: 'trans', text: tr[i] }); }
  });
  return out;
}

// ---------- trạng thái ----------
let box = null;            // { root, input, count, prev, next }
let index = null;          // { book, tr, mode, chapters: [[{pi, side, f}]], ready: Promise }
let hits = [];             // { ci, pi, side, s, len }
let byChapter = new Map(); // ci -> [chỉ số trong hits]
let cur = -1;
let capped = false;
let lastQuery = '';
let seq = 0;               // chống chạy chồng: lượt tìm cũ bị bỏ khi có lượt mới
let status = '';           // 'indexing' | 'searching' | ''

export const isSearchOpen = () => !!box && box.root.isConnected;

function stale() { return !index || index.book !== state.book || index.tr !== state.translation || index.mode !== state.mode; }

function buildIndex() {
  const idx = { book: state.book, tr: state.translation, mode: state.mode, chapters: [] };
  idx.ready = (async () => {
    let t0 = performance.now();
    const n = state.book.chapters.length;
    for (let ci = 0; ci < n; ci++) {
      idx.chapters.push(entriesOf(ci).map((e) => ({ pi: e.pi, side: e.side, f: fold(e.text).s })));
      if (performance.now() - t0 > SLICE_MS) { await tick(); t0 = performance.now(); if (idx.dead) return idx; }
    }
    return idx;
  })();
  return idx;
}

async function ensureIndex() {
  if (stale()) { if (index) index.dead = true; index = buildIndex(); }
  return index.ready;
}

// ---------- tìm ----------
async function runSearch(q, { keepPos = false, noScroll = false } = {}) {
  const my = ++seq;
  lastQuery = q;
  const needle = foldQuery(q);
  clearMarks();
  hits = []; byChapter = new Map(); cur = -1; capped = false;
  if (!needle) { status = ''; paintCount(); return; }
  status = stale() ? 'indexing' : 'searching'; paintCount();
  const idx = await ensureIndex();
  if (my !== seq) return;
  status = 'searching'; paintCount();
  let t0 = performance.now();
  outer: for (let ci = 0; ci < idx.chapters.length; ci++) {
    for (const e of idx.chapters[ci]) {
      let from = 0; let k;
      while ((k = e.f.indexOf(needle, from)) >= 0) {
        hits.push({ ci, pi: e.pi, side: e.side, s: k, len: needle.length });
        from = k + needle.length;
        if (hits.length >= MAX_HITS) { capped = true; break outer; }
      }
    }
    if (performance.now() - t0 > SLICE_MS) { await tick(); t0 = performance.now(); if (my !== seq) return; }
  }
  if (my !== seq) return;
  hits.forEach((x, i) => { if (!byChapter.has(x.ci)) byChapter.set(x.ci, []); byChapter.get(x.ci).push(i); });
  status = '';
  // Bắt đầu từ kết quả đầu tiên tính từ chỗ đang đọc.
  const prevCur = cur;
  const from = keepPos && prevCur >= 0 ? Math.min(prevCur, hits.length - 1) : hits.findIndex((x) => x.ci > state.chapter || (x.ci === state.chapter && x.pi >= state.visiblePara));
  cur = hits.length ? (from >= 0 ? from : 0) : -1;
  paintCount();
  if (cur >= 0 && !noScroll) show(cur); else applyHighlights();
}
const runDebounced = debounce((q) => runSearch(q), 160);

// ---------- hiển thị kết quả ----------
function show(k) {
  if (!hits.length) return;
  cur = ((k % hits.length) + hits.length) % hits.length;
  const x = hits[cur];
  if (x.ci !== state.chapter) goChapter(x.ci, { force: true });
  applyHighlights();
  paintCount();
  const el = $('#rd-col mark.hit.cur');
  if (el) el.scrollIntoView({ block: 'center', behavior: 'auto' });
}
export function searchStep(d) { if (isSearchOpen() && hits.length) show(cur + d); }

function paintCount() {
  if (!box) return;
  let t;
  if (!foldQuery(lastQuery)) t = '';
  else if (status === 'indexing') t = 'Đang lập chỉ mục…';
  else if (status === 'searching') t = 'Đang tìm…';
  else if (!hits.length) t = 'Không có kết quả';
  else t = `${cur + 1}/${hits.length}${capped ? '+' : ''} kết quả`;
  box.count.textContent = t;
  box.count.classList.toggle('none', t === 'Không có kết quả');
  box.prev.disabled = box.next.disabled = hits.length < 2;
}

function clearMarks() {
  const col = $('#rd-col');
  if (!col) return;
  const marks = col.querySelectorAll('mark.hit');
  if (!marks.length) return;
  const parents = new Set();
  marks.forEach((m) => { parents.add(m.parentNode); m.replaceWith(document.createTextNode(m.textContent)); });
  parents.forEach((p) => p.normalize());
}
export const clearSearchMarks = clearMarks;

function paraEl(col, pi, side) {
  if (state.mode === 'bilingual') return col.querySelector(side === 'trans' ? `.para.trans[data-i="${pi}"]` : `.bi > .para:not(.trans)[data-i="${pi}"], .para:not(.trans)[data-i="${pi}"]`);
  return col.querySelector(`.para[data-i="${pi}"]`);
}

/** Tô sáng mọi kết quả của chương đang vẽ (gọi lại sau mỗi lần vẽ chương). Không đụng vào nút tai nghe/đánh dấu trong đoạn. */
export function applyHighlights() {
  const col = $('#rd-col');
  clearMarks();
  if (!col || !isSearchOpen() || !hits.length) return;
  const list = byChapter.get(state.chapter);
  if (!list) return;
  const groups = new Map();
  for (const i of list) { const x = hits[i]; const key = `${x.pi}|${x.side}`; if (!groups.has(key)) groups.set(key, []); groups.get(key).push(i); }
  const texts = new Map(entriesOf(state.chapter).map((e) => [`${e.pi}|${e.side}`, e.text]));
  for (const [key, idxs] of groups) {
    const text = texts.get(key);
    const [pi, side] = [Number(key.split('|')[0]), key.split('|')[1]];
    const el = text != null ? paraEl(col, pi, side) : null;
    const node = el && [...el.childNodes].find((n) => n.nodeType === 3);
    if (!node || node.nodeValue !== text) continue;
    const { map } = fold(text, true);
    const frag = document.createDocumentFragment();
    let pos = 0;
    for (const i of idxs) {
      const x = hits[i];
      const a = map[x.s]; const b = map[x.s + x.len - 1] + 1;
      if (a < pos) continue;
      if (a > pos) frag.append(text.slice(pos, a));
      frag.append(h('mark', { class: 'hit' + (i === cur ? ' cur' : '') }, text.slice(a, b)));
      pos = b;
    }
    if (pos < text.length) frag.append(text.slice(pos));
    node.replaceWith(frag);
  }
}

// ---------- ô tìm ----------
export function openSearch() {
  if (!state.book || state.view !== 'reader') return;
  if (isSearchOpen()) { box.input.focus(); box.input.select(); return; }
  const host = $('.reader-main');
  if (!host) return;
  const input = h('input', { type: 'text', class: 'find-input', placeholder: 'Tìm trong sách…', 'aria-label': 'Tìm trong sách', autocomplete: 'off', spellcheck: 'false', value: lastQuery });
  const count = h('span', { class: 'find-count', role: 'status', 'aria-live': 'polite' });
  const prev = h('button', { class: 'btn btn-icon btn-sm find-nav up', type: 'button', title: 'Kết quả trước (Shift+Enter)', 'aria-label': 'Kết quả trước', onclick: () => searchStep(-1) }, icon('back', 16));
  const next = h('button', { class: 'btn btn-icon btn-sm find-nav down', type: 'button', title: 'Kết quả sau (Enter)', 'aria-label': 'Kết quả sau', onclick: () => searchStep(1) }, icon('back', 16));
  const close = h('button', { class: 'btn btn-icon btn-sm', type: 'button', title: 'Đóng (Esc)', 'aria-label': 'Đóng ô tìm', onclick: () => closeSearch(true) }, icon('x', 16));
  const root = h('div', { class: 'rd-find', role: 'search', 'aria-label': 'Tìm trong sách' }, icon('search', 16), input, count, prev, next, close);
  box = { root, input, count, prev, next };
  host.append(root);
  input.addEventListener('input', () => runDebounced(input.value));
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); runDebounced.cancel(); if (input.value !== lastQuery || status) { runSearch(input.value); } else searchStep(e.shiftKey ? -1 : 1); }
  });
  input.focus(); input.select();
  paintCount();
  ensureIndex();                       // dựng chỉ mục ngay khi mở ô tìm để lúc gõ đã sẵn sàng
  if (lastQuery) runSearch(lastQuery);
}

export function closeSearch(focusBack = false) {
  if (!box) return false;
  seq++; runDebounced.cancel();
  clearMarks();
  box.root.remove(); box = null; hits = []; byChapter = new Map(); cur = -1; status = '';
  if (focusBack) $('#rd-scroll')?.focus({ preventScroll: true });
  return true;
}

/** Đổi sách / rời màn Đọc: bỏ sạch trạng thái. */
export function resetSearch() {
  closeSearch(); index = null; lastQuery = '';
}

// Chương vẽ lại / bản dịch đổi / chế độ xem đổi: giữ ô tìm mở và làm mới kết quả.
on('chapter-painted', () => { if (isSearchOpen()) applyHighlights(); });
on('mode-changed', () => { if (isSearchOpen() && lastQuery) runSearch(lastQuery, { keepPos: false }); });
on('translation-updated', () => { if (isSearchOpen() && lastQuery) refresh(); });
const refresh = debounce(() => { if (isSearchOpen() && lastQuery) runSearch(lastQuery, { keepPos: true, noScroll: true }); }, 600);
