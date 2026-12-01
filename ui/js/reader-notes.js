// Tô sáng và ghi chú trong màn Đọc (docs/NOTES-VOCAB.md, phần A): vẽ <mark>, bong bóng sửa/xóa, danh sách ở tab "Ghi chú".
// Vị trí tính bằng UTF-16 code unit trên phần chữ của `.para` (bỏ qua các nút trong đoạn), khớp với JS.
import { api } from './api.js';
import { state, emit, on, originalLang, targetLang, chapterOriginal, chapterTranslated, chapterTitle } from './state.js';
import { h, icon, toastError, copyText, store, $ } from './util.js';
import { jumpTo } from './reader.js';

export const COLORS = [['yellow', 'Vàng'], ['green', 'Xanh lá'], ['blue', 'Xanh dương'], ['pink', 'Hồng']];
export const lastColor = () => { const c = store.get('hlColor', 'yellow'); return COLORS.some(([k]) => k === c) ? c : 'yellow'; };
const setLastColor = (c) => store.set('hlColor', c);

// ---------- chữ của đoạn ----------
/** Các text node của đoạn, bỏ chữ trong nút (🔖, tai nghe, ghi chú đoạn). */
function textNodes(el) {
  const out = [];
  const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT, { acceptNode: (n) => (n.parentElement && n.parentElement.closest('button') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT) });
  for (let n = w.nextNode(); n; n = w.nextNode()) out.push(n);
  return out;
}
export const paraText = (el) => textNodes(el).map((n) => n.nodeValue).join('');

/** Bọc chữ [a, b) của đoạn bằng phần tử do make() tạo (mỗi text node một phần tử; cho phép lồng nhau). */
export function wrapRange(el, a, b, make) {
  let pos = 0;
  for (const n of textNodes(el)) {
    const len = n.nodeValue.length; const s = pos; pos += len;
    if (pos <= a) continue;
    if (s >= b) break;
    const from = Math.max(a - s, 0); const to = Math.min(b - s, len);
    if (to <= from) continue;
    let mid = n;
    if (from > 0) mid = n.splitText(from);
    if (to - from < mid.nodeValue.length) mid.splitText(to - from);
    const m = make(); mid.replaceWith(m); m.append(mid);
  }
}

/** Vị trí (UTF-16) của điểm (node, off) trong chữ của đoạn. */
function boundary(el, node, off) {
  // Cùng bộ duyệt text node với paraText(): chữ trong <button> không tính.
  let pos = 0;
  for (const n of textNodes(el)) {
    if (n === node) return pos + off;
    pos += n.nodeValue.length;
  }
  // Điểm nằm ở phần tử (không phải text node): đếm chữ nằm trước điểm đó.
  const r = document.createRange();
  r.setStart(el, 0); r.setEnd(node, off);
  let len = 0;
  for (const n of textNodes(el)) {
    if (r.comparePoint(n, 0) > 0) break;
    len += n.nodeValue.length;
  }
  return len;
}

export const layerOf = (el) => (el.lang === originalLang() ? 'orig' : `trans:${el.lang}`);

/** Vùng chọn → danh sách [{ el, ci, pi, layer, start, end, quote }], mỗi đoạn một phần (đoạn nằm giữa thì lấy cả đoạn). Rỗng nếu không có. */
export function selectionParts(range, limit = 12) {
  const col = $('#rd-col');
  if (!col) return [];
  const out = [];
  for (const el of col.querySelectorAll('.para')) {
    if (!range.intersectsNode(el)) continue;
    const text = paraText(el);
    const start = el.contains(range.startContainer) ? boundary(el, range.startContainer, range.startOffset) : 0;
    const end = el.contains(range.endContainer) ? boundary(el, range.endContainer, range.endOffset) : text.length;
    const quote = text.slice(start, end);
    if (end <= start || !quote.trim()) continue;
    out.push({ el, ci: state.chapter, pi: Number(el.dataset.i), layer: layerOf(el), start, end, quote });
    if (out.length > limit) return [];     // chọn quá nhiều đoạn (vd. Ctrl+A): không đề nghị tô
  }
  return out;
}

/** Neo lại vị trí: đúng chỗ cũ → dùng; lệch → tìm `quote` nếu chỉ có một chỗ; không được → null. */
function resolve(a, text) {
  if (text.slice(a.start, a.end) === a.quote) return { start: a.start, end: a.end };
  const i = text.indexOf(a.quote);
  if (i >= 0 && text.indexOf(a.quote, i + 1) < 0) return { start: i, end: i + a.quote.length };
  return null;
}

/** Chữ của một lớp (gốc/bản dịch) của đoạn; undefined nếu không biết (bản dịch ngôn ngữ khác đang không nạp). */
function layerText(a) {
  if (a.layer === 'orig') return chapterOriginal(a.chapter)[a.paragraph] ?? '';
  if (a.layer === `trans:${targetLang()}`) return chapterTranslated(a.chapter)[a.paragraph] ?? '';
  return undefined;
}
const isUnmatched = (a) => { if (!a.quote) return false; const t = layerText(a); return t !== undefined && !resolve(a, t); };

// ---------- dữ liệu ----------
const sortAnns = () => state.annotations.sort((x, y) => x.chapter - y.chapter || x.paragraph - y.paragraph || x.start - y.start || (x.created_at < y.created_at ? -1 : 1));

async function saveOne(a) {
  const id = state.book.id;
  const saved = await api.saveAnnotation(id, a);
  if (state.book?.id === id) {
    const i = state.annotations.findIndex((x) => x.id === saved.id);
    if (i >= 0) state.annotations[i] = saved; else state.annotations.push(saved);
    sortAnns();
  }
  return saved;
}

/** Tô sáng (kèm ghi chú nếu có) cho các phần vùng chọn. Lỗi thì báo và dừng. */
export async function addHighlights(parts, color, note = '') {
  try {
    // Nhiều đoạn: ghi chú chỉ gắn vào phần đầu để bảng Ghi chú không lặp lại cùng một ghi chú.
    for (const [i, p] of parts.entries()) await saveOne({ id: '', chapter: p.ci, paragraph: p.pi, layer: p.layer, start: p.start, end: p.end, quote: p.quote, color, note: i === 0 ? note : '', created_at: '', updated_at: '' });
    setLastColor(color);
    emit('annotations-changed');
    return true;
  } catch (e) { toastError('Không lưu được tô sáng', e); emit('annotations-changed'); return false; }
}

async function updateAnn(a, patch) {
  try { await saveOne({ ...a, ...patch }); emit('annotations-changed'); return true; } catch (e) { toastError('Không lưu được ghi chú', e); return false; }
}

async function removeAnn(a) {
  const id = state.book.id;
  try {
    const rest = await api.deleteAnnotation(id, a.id);
    if (state.book?.id === id) state.annotations = rest;
    emit('annotations-changed');
  } catch (e) { toastError('Không xóa được', e); }
}

// ---------- vẽ trong chương ----------
const unwrap = (m) => m.replaceWith(...m.childNodes);

/** Vẽ lại tô sáng của chương đang hiển thị. Đoạn nào không đổi thì không đụng tới (giữ vùng bôi đen và kết quả tìm). */
export function paintAnnotations() {
  const col = $('#rd-col');
  if (!col || !state.book) return;
  const ci = state.chapter;
  const byPara = new Map();
  const whole = new Set();
  for (const a of state.annotations) {
    if (a.chapter !== ci) continue;
    if (!a.quote) { whole.add(a.paragraph); continue; }
    const k = `${a.paragraph}|${a.layer}`;
    if (!byPara.has(k)) byPara.set(k, []);
    byPara.get(k).push(a);
  }
  for (const el of col.querySelectorAll('.para')) {
    const pi = Number(el.dataset.i);
    ensureNoteBtn(el, whole.has(pi));
    const list = byPara.get(`${pi}|${layerOf(el)}`);
    if (!list && !el.dataset.annSig) continue;
    const text = paraText(el);
    const placed = (list || []).slice().sort((x, y) => (x.created_at < y.created_at ? -1 : 1))   // cái sau thắng: bọc sau cùng = lớp trong cùng
      .map((a) => [a, resolve(a, text)]).filter(([, r]) => r);
    const sig = placed.map(([a, r]) => `${a.id}:${r.start}-${r.end}:${a.color}:${a.note}`).join(';');
    if ((el.dataset.annSig || '') === sig) continue;
    el.querySelectorAll('mark.hl').forEach(unwrap);
    el.normalize();
    for (const [a, r] of placed) {
      wrapRange(el, r.start, r.end, () => h('mark', { class: `hl hl-${a.color}${a.note ? ' has-note' : ''}`, dataset: { ann: a.id }, title: a.note || null }));
    }
    if (sig) el.dataset.annSig = sig; else delete el.dataset.annSig;
  }
}

/** Đặt lại chữ của một đoạn (khi bản dịch vừa về): bỏ các <mark> cũ, giữ các nút. */
export function setParaText(el, text, lang) {
  for (const n of [...el.childNodes]) if (!(n.nodeType === 1 && n.tagName === 'BUTTON')) n.remove();
  el.prepend(text);
  el.lang = lang;
  delete el.dataset.annSig;
}

function ensureNoteBtn(el, has) {
  if (el.classList.contains('trans')) return;
  let b = el.querySelector(':scope > .para-note');
  if (!b) {
    b = h('button', { class: 'para-note', type: 'button', onclick: (e) => { e.stopPropagation(); openParaNote(el, b); } }, icon('note', 15));
    el.append(b);
  }
  b.classList.toggle('on', has);
  const t = has ? 'Xem ghi chú của đoạn này' : 'Thêm ghi chú cho cả đoạn';
  b.title = t; b.setAttribute('aria-label', t);
}

// ---------- ô màu, ô sửa ghi chú ----------
/** Hàng 4 chấm màu (role radio). onPick(color). */
export function swatchRow(current, onPick) {
  const row = h('div', { class: 'sw-row', role: 'radiogroup', 'aria-label': 'Màu tô sáng' });
  let cur = current;
  const paint = () => row.querySelectorAll('button').forEach((b) => { const on = b.dataset.c === cur; b.setAttribute('aria-checked', String(on)); b.classList.toggle('on', on); });
  for (const [k, name] of COLORS) {
    row.append(h('button', { class: `sw sw-${k}`, type: 'button', role: 'radio', dataset: { c: k }, title: name, 'aria-label': name, onclick: () => { cur = k; paint(); onPick(k); } }));
  }
  paint();
  return row;
}

/** Ô nhập ghi chú: Ctrl+Enter lưu, Esc hủy. onSave({ color, note }). */
export function noteEditor({ quote = '', color, note = '', onSave, onCancel, onDelete }) {
  let c = color;
  const ta = h('textarea', { class: 'note-ta', rows: 4, maxlength: 10000, placeholder: 'Ghi chú của bạn…', 'aria-label': 'Ghi chú' });
  ta.value = note;
  const save = () => onSave({ color: c, note: ta.value.trim() });
  ta.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); save(); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onCancel(); }
  });
  const root = h('div', { class: 'note-ed' },
    quote ? h('div', { class: 'sel-src' }, quote) : null, ta,
    swatchRow(c, (k) => { c = k; }),
    h('div', { class: 'sel-acts' },
      onDelete ? h('button', { class: 'btn btn-sm btn-ghost', type: 'button', onclick: onDelete }, 'Xóa') : null,
      h('button', { class: 'btn btn-sm btn-ghost', type: 'button', onclick: onCancel }, 'Hủy'),
      h('button', { class: 'btn btn-sm btn-primary', type: 'button', title: 'Ctrl+Enter', onclick: save }, 'Lưu')));
  setTimeout(() => { ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); }, 0);
  return root;
}

// ---------- bong bóng khi bấm vào chữ đã tô ----------
let pop = null;   // { root, anchor }
export const isNotePopOpen = () => !!pop;

export function closePop() {
  if (pop) { pop.root.remove(); pop = null; }
}

function openPop(rect, content, label) {
  closePop();
  const root = h('div', { class: 'hl-pop', role: 'dialog', 'aria-label': label }, content);
  document.body.append(root);
  pop = { root, rect };
  placePop();
}
function placePop() {
  if (!pop) return;
  const { root, rect } = pop;
  const w = root.offsetWidth; const hh = root.offsetHeight;
  let top = rect.bottom + 6;
  if (top + hh > innerHeight - 4) top = Math.max(4, rect.top - hh - 6);
  root.style.top = top + 'px';
  root.style.left = Math.min(Math.max(rect.left + rect.width / 2 - w / 2, 8), innerWidth - w - 8) + 'px';
}

function openMarkPop(a, rect) {
  const done = () => closePop();
  const menu = () => {
    const edit = () => {
      pop.root.replaceChildren(noteEditor({ quote: a.quote, color: a.color, note: a.note,
        onSave: async ({ color, note }) => { done(); await updateAnn(a, { color, note }); },
        onCancel: () => { pop.root.replaceChildren(menu()); placePop(); } }));
      placePop();
    };
    return h('div', { class: 'hl-menu' },
      swatchRow(a.color, async (k) => { done(); setLastColor(k); await updateAnn(a, { color: k }); }),
      a.note ? h('div', { class: 'hl-note' }, a.note) : null,
      h('div', { class: 'sel-acts' },
        h('button', { class: 'btn btn-sm', type: 'button', onclick: edit }, icon('pencil', 14), a.note ? 'Sửa ghi chú' : 'Thêm ghi chú'),
        h('button', { class: 'btn btn-sm', type: 'button', onclick: () => { done(); copyText(a.quote, 'Đã sao chép trích dẫn.'); } }, icon('copy', 14), 'Sao chép'),
        h('button', { class: 'btn btn-sm btn-ghost', type: 'button', onclick: () => { done(); removeAnn(a); } }, icon('trash', 14), 'Xóa')));
  };
  openPop(rect, menu(), 'Tô sáng');
  pop.root.querySelector('.sw.on, button')?.focus();
}

function openParaNote(el, btn) {
  const pi = Number(el.dataset.i); const ci = state.chapter;
  const cur = state.annotations.find((a) => a.chapter === ci && a.paragraph === pi && !a.quote);
  const done = () => { closePop(); btn.focus(); };
  openPop(btn.getBoundingClientRect(), noteEditor({
    color: cur?.color || lastColor(), note: cur?.note || '',
    onSave: async ({ color, note }) => {
      done();
      if (cur) { if (note) await updateAnn(cur, { color, note }); else await removeAnn(cur); }
      else if (note) { try { await saveOne({ id: '', chapter: ci, paragraph: pi, layer: layerOf(el), start: 0, end: 0, quote: '', color, note, created_at: '', updated_at: '' }); emit('annotations-changed'); } catch (e) { toastError('Không lưu được ghi chú', e); } }
    },
    onCancel: done,
    onDelete: cur ? () => { done(); removeAnn(cur); } : null,
  }), 'Ghi chú cho đoạn');
}

// ---------- danh sách ở tab "Ghi chú" ----------
let filter = 'all';   // all | note | yellow | green | blue | pink
export const noteCount = () => state.bookmarks.length + state.annotations.length;

/** Dựng nội dung tab "Ghi chú" vào `panel`. io: { toggleMark(i, ci), exportNotes() }. */
export function notesPanel(panel, io) {
  if (!noteCount()) {
    panel.append(h('p', { class: 'toc-empty' }, 'Chưa có đánh dấu hay ghi chú nào. Bôi đen chữ để tô sáng hoặc ghi chú; rê chuột vào một đoạn để đánh dấu trang ở lề trái (hoặc Tab tới nó).'));
    return;
  }
  const chip = (k, label, extra = {}) => h('button', { class: 'chip' + (filter === k ? ' on' : ''), type: 'button', 'aria-pressed': String(filter === k), onclick: () => { filter = k; emit('annotations-changed'); }, ...extra }, label);
  panel.append(h('div', { class: 'note-filter', role: 'group', 'aria-label': 'Lọc ghi chú' },
    chip('all', 'Tất cả'), chip('note', 'Có ghi chú'),
    ...COLORS.map(([k, n]) => chip(k, h('i', { class: `sw sw-${k}` }), { title: n, 'aria-label': `Màu ${n}` }))));
  const items = [];
  if (filter === 'all') for (const m of state.bookmarks) items.push({ ci: m.chapter, pi: m.paragraph, pos: -1, m });
  for (const a of state.annotations) {
    if (filter === 'note' ? !a.note : (filter !== 'all' && a.color !== filter)) continue;
    items.push({ ci: a.chapter, pi: a.paragraph, pos: a.start, a });
  }
  items.sort((x, y) => x.ci - y.ci || x.pi - y.pi || x.pos - y.pos);
  if (!items.length) panel.append(h('p', { class: 'toc-empty' }, 'Không có mục nào khớp bộ lọc.'));
  let lastCh = -1;
  for (const it of items) {
    if (it.ci !== lastCh) { lastCh = it.ci; panel.append(h('div', { class: 'note-ch' }, `Chương ${it.ci + 1} · ${chapterTitle(it.ci, 'original')}`)); }
    panel.append(it.m ? bookmarkItem(it.m, io) : annItem(it.a));
  }
  panel.append(h('button', { class: 'btn btn-sm mark-export', type: 'button', onclick: io.exportNotes }, icon('download', 15), 'Xuất ghi chú (.md)'));
}

function bookmarkItem(m, io) {
  return h('div', { class: 'mark-item' },
    h('button', { class: 'mark-go', type: 'button', onclick: () => jumpTo(m.chapter, m.paragraph) },
      h('span', { class: 'mark-pos' }, h('span', { 'aria-hidden': 'true' }, '🔖 '), `Đoạn ${m.paragraph + 1}`), h('span', { class: 'mark-snip' }, m.snippet || '(đoạn trống)')),
    h('button', { class: 'btn btn-icon btn-sm btn-ghost', type: 'button', title: 'Xóa đánh dấu', 'aria-label': `Xóa đánh dấu chương ${m.chapter + 1}, đoạn ${m.paragraph + 1}`, onclick: () => io.toggleMark(m.paragraph, m.chapter) }, icon('x', 15)));
}

function annItem(a) {
  const root = h('div', { class: 'mark-item ann-item' });
  const view = () => {
    const bad = isUnmatched(a);
    root.replaceChildren(
      h('button', { class: 'mark-go', type: 'button', onclick: () => jumpTo(a.chapter, a.paragraph) },
        h('span', { class: 'mark-pos' }, `Đoạn ${a.paragraph + 1}`, a.layer !== 'orig' ? ' · bản dịch' : '', bad ? h('span', { class: 'ann-bad' }, ' · không còn khớp') : null),
        a.quote ? h('span', { class: 'mark-snip' }, h('span', { class: `hl hl-${a.color}` }, a.quote)) : h('span', { class: 'mark-snip ink2' }, '(ghi chú cho cả đoạn)'),
        a.note ? h('span', { class: 'mark-note' }, a.note) : null),
      h('button', { class: 'btn btn-icon btn-sm btn-ghost', type: 'button', title: 'Sửa ghi chú', 'aria-label': `Sửa ghi chú đoạn ${a.paragraph + 1}`, onclick: edit }, icon('pencil', 15)),
      h('button', { class: 'btn btn-icon btn-sm btn-ghost', type: 'button', title: 'Xóa', 'aria-label': `Xóa ghi chú đoạn ${a.paragraph + 1}`, onclick: () => removeAnn(a) }, icon('x', 15)));
  };
  const edit = () => root.replaceChildren(noteEditor({ quote: a.quote, color: a.color, note: a.note, onSave: ({ color, note }) => updateAnn(a, { color, note }), onCancel: view }));
  view();
  return root;
}

// ---------- gắn một lần ----------
let wired = false;
export function setupNotes() {
  if (wired) return;
  wired = true;
  on('chapter-painted', paintAnnotations);
  on('annotations-changed', paintAnnotations);
  on('goto', closePop);
  on('skin-enter', closePop);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && pop) { e.preventDefault(); e.stopImmediatePropagation(); closePop(); }
  }, true);
  document.addEventListener('mousedown', (e) => { if (pop && !pop.root.contains(e.target)) closePop(); }, true);
  document.addEventListener('click', (e) => {
    if (state.view !== 'reader' || state.skin || state.panic) return;
    const m = e.target.closest?.('#rd-col mark.hl');
    const sel = window.getSelection();
    if (!m || (sel && !sel.isCollapsed)) return;
    const a = state.annotations.find((x) => x.id === m.dataset.ann);
    if (a) openMarkPop(a, m.getBoundingClientRect());
  });
  window.addEventListener('resize', placePop);
  document.addEventListener('scroll', (e) => { if (pop && !pop.root.contains(e.target)) closePop(); }, true);
}
