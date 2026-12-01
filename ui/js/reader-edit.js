// Sửa chữ trong sách (docs/EDITING.md): nút "Sửa đoạn" trên mỗi đoạn (bản gốc và bản dịch), ô sửa có gạch đỏ chính tả
// của WebView, "Soát lỗi bằng AI" cho đoạn và cho cả chương (duyệt từng chỗ), hoàn tác / khôi phục bản gốc, dịch lại bản dịch cũ.
import { api } from './api.js';
import { state, emit, on, chapterOriginal, chapterTranslated, originalLang, targetLang, langVi } from './state.js';
import { h, icon, toast, toastError, openModal, $ } from './util.js';
import { layerOf, setParaText } from './reader-notes.js';
import { aiWait } from './ai-wait.js';

let editing = null;        // { p, box, ta, layer, ci, pi, start, lang, review, aiToken }
let retransBusy = new Set();

export const isEditing = () => !!editing;

// ---------- dữ liệu ----------
const layerLang = (layer) => (layer === 'orig' ? originalLang() : layer.slice(6));
const layerName = (layer) => (layer === 'orig' ? 'bản gốc' : `bản dịch ${langVi(layerLang(layer))}`);
const editOf = (layer, ci, pi) => state.edits.find((e) => e.layer === layer && e.chapter === ci && e.paragraph === pi) || null;
const textOf = (layer, ci, pi) => (layer === 'orig' ? chapterOriginal(ci)[pi] : chapterTranslated(ci)[pi]) ?? '';
export const isStale = (ci, pi) => !!state.translation?.stale?.some(([c, p]) => c === ci && p === pi);

/** Áp kết quả một lệnh sửa vào trạng thái giao diện (sách, bản dịch, lịch sử, ghi chú, dấu trang). */
function applyOutcome(out) {
  const { layer, chapter: ci } = out;
  const tr = state.translation;
  const trLayer = tr ? `trans:${tr.lang}` : null;
  for (const c of out.changes) {
    if (layer === 'orig') state.book.chapters[ci].paragraphs[c.paragraph] = c.text;
    else if (layer === trLayer) { tr.chapters[ci][c.paragraph] = c.text; tr.stale = (tr.stale || []).filter(([a, b]) => !(a === ci && b === c.paragraph)); }
    state.edits = state.edits.filter((e) => !(e.layer === layer && e.chapter === ci && e.paragraph === c.paragraph));
    if (c.edit) state.edits.push(c.edit);
    if (layer === 'orig' && tr && out.stale_langs.includes(tr.lang) && tr.chapters[ci]?.[c.paragraph] && !isStale(ci, c.paragraph)) (tr.stale ||= []).push([ci, c.paragraph]);
  }
  state.annotations = out.annotations;
  state.bookmarks = out.bookmarks;
  for (const c of out.changes) {
    if (ci !== state.chapter) continue;
    document.querySelectorAll(`#rd-col .para[data-i="${c.paragraph}"]`).forEach((p) => {
      const l = layerOf(p);
      if (l === layer) setParaText(p, c.text, p.lang);
    });
  }
  syncParaMarks();
  emit('annotations-changed');
  emit('edits-changed', out);
}

/** Câu thông báo sau khi lưu: nói rõ hệ quả với ghi chú và bản dịch. */
function summary(out, what) {
  const bits = [what];
  if (out.moved) bits.push(`${out.moved} ghi chú/tô sáng đã dời theo chữ mới`);
  if (out.orphaned) bits.push(`${out.orphaned} ghi chú/tô sáng không còn khớp chữ mới (vẫn được giữ, xem ở tab Ghi chú)`);
  if (out.layer === 'orig' && state.translation && out.stale_langs.includes(state.translation.lang)) bits.push('bản dịch của đoạn này đã cũ, hãy dịch lại');
  return bits.join('; ') + '.';
}

// ---------- nút trên từng đoạn ----------
/** Gắn / cập nhật nút "Sửa đoạn" và dấu "bản dịch cũ" cho mọi đoạn đang hiển thị. */
export function syncParaMarks() {
  const col = $('#rd-col');
  if (!col || !state.book) return;
  const ci = state.chapter;
  for (const p of col.querySelectorAll('.para')) {
    const pi = Number(p.dataset.i);
    const layer = layerOf(p);
    const edited = !!editOf(layer, ci, pi);
    let b = p.querySelector(':scope > .para-edit');
    if (!b) {
      b = h('button', { class: 'para-edit', type: 'button', dataset: { i: pi } }, icon('pencil', 15));
      p.append(b);
    }
    b.dataset.layer = layer;
    b.classList.toggle('on', edited);
    const t = `Sửa đoạn ${pi + 1} (${layerName(layer)})${edited ? ' — đã sửa trước đó' : ''}`;
    b.title = t; b.setAttribute('aria-label', t);
    p.classList.toggle('edited', edited);

    const stale = layer !== 'orig' && isStale(ci, pi);
    p.classList.toggle('stale', stale);
    let r = p.querySelector(':scope > .para-retrans');
    if (stale && !r) {
      r = h('button', { class: 'para-retrans', type: 'button', dataset: { i: pi } }, icon('refresh', 15));
      p.append(r);
    } else if (!stale && r) r.remove();
    if (r) {
      const busy = retransBusy.has(`${ci}|${pi}`);
      const tt = busy ? 'Đang dịch lại…' : 'Bản dịch đã cũ vì bản gốc đã sửa — bấm để dịch lại đoạn này';
      r.title = tt; r.setAttribute('aria-label', tt); r.disabled = busy; r.classList.toggle('busy', busy);
    }
  }
}

async function retranslate(pi) {
  const tr = state.translation; const id = state.book?.id; const ci = state.chapter;
  if (!tr || !id) return;
  const key = `${ci}|${pi}`;
  if (retransBusy.has(key)) return;
  retransBusy.add(key); syncParaMarks();
  try {
    const text = await api.translateParagraph(id, ci, pi, tr.lang);
    if (state.book?.id === id && state.translation === tr) {
      tr.chapters[ci][pi] = text;
      tr.stale = (tr.stale || []).filter(([a, b]) => !(a === ci && b === pi));
      state.edits = state.edits.filter((e) => !(e.layer === `trans:${tr.lang}` && e.chapter === ci && e.paragraph === pi));
      document.querySelectorAll(`#rd-col .para[data-i="${pi}"]`).forEach((p) => { if (layerOf(p) === `trans:${tr.lang}`) setParaText(p, text, p.lang); });
      toast(`Đã dịch lại đoạn ${pi + 1}.`, { kind: 'ok' });
      emit('annotations-changed'); emit('translation-updated', {});
    }
  } catch (e) { toastError('Không dịch lại được', e); }
  finally { retransBusy.delete(key); syncParaMarks(); }
}

// ---------- ô sửa ----------
function autosize(ta) { ta.style.height = 'auto'; ta.style.height = Math.min(ta.scrollHeight + 2, innerHeight * 0.6) + 'px'; }

export function startEdit(p) {
  if (editing) { editing.ta.focus(); return; }
  if (!state.book) return;
  const layer = layerOf(p); const ci = state.chapter; const pi = Number(p.dataset.i);
  if (state.translating && state.translating.bookId === state.book.id) { toast('Đang dịch sách: hãy chờ xong hoặc hủy rồi mới sửa chữ.', { kind: 'info' }); return; }
  const text = textOf(layer, ci, pi);
  const lang = p.lang || layerLang(layer);
  const ta = h('textarea', { class: 'para-ta', id: 'para-ta', rows: 3, spellcheck: 'true', lang, 'aria-describedby': 'para-ta-hint', autocomplete: 'off', autocapitalize: 'off' });
  ta.setAttribute('spellcheck', 'true');
  ta.value = text;
  const label = `Sửa đoạn ${pi + 1} (${layerName(layer)})`;
  const box = h('div', { class: 'para-edit-box', role: 'group', 'aria-label': label },
    h('label', { class: 'sr-only', for: 'para-ta' }, label), ta,
    h('div', { class: 'edit-hint', id: 'para-ta-hint' }, 'Chữ sai được gạch đỏ nếu máy có từ điển cho ngôn ngữ này. Ctrl+Enter: lưu · Esc: hủy.'));
  editing = { p, box, ta, layer, ci, pi, start: text, lang, review: null, aiToken: 0 };
  p.hidden = true;
  p.after(box);
  paintActions();
  autosize(ta);
  ta.addEventListener('input', () => { autosize(ta); paintActions(); });
  ta.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cancelEdit(); }
    else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); saveEdit(); }
  });
  ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length);
  box.scrollIntoView({ block: 'nearest' });
}

const dirty = () => !!editing && editing.ta.value !== editing.start;

function paintActions() {
  if (!editing) return;
  const { box, layer, ci, pi } = editing;
  const old = box.querySelector('.edit-acts');
  const e = editOf(layer, ci, pi);
  const busy = !!editing.ai;
  const acts = h('div', { class: 'edit-acts' },
    h('button', { class: 'btn btn-sm btn-primary', type: 'button', id: 'edit-save', title: 'Ctrl+Enter', onclick: saveEdit }, 'Lưu'),
    h('button', { class: 'btn btn-sm', type: 'button', id: 'edit-cancel', title: 'Esc', onclick: cancelEdit }, 'Hủy'),
    busy
      ? h('button', { class: 'btn btn-sm', type: 'button', id: 'edit-ai-cancel', onclick: cancelAi }, icon('stop', 13), 'Hủy soát lỗi')
      : h('button', { class: 'btn btn-sm', type: 'button', id: 'edit-ai', title: 'Nhờ AI đã cấu hình đề xuất sửa chính tả và lỗi OCR cho đoạn này', onclick: runAi }, icon('highlighter', 15), 'Soát lỗi bằng AI'),
    h('span', { class: 'grow' }),
    e?.previous != null ? h('button', { class: 'btn btn-sm btn-ghost', type: 'button', id: 'edit-undo', title: 'Quay về nội dung ngay trước lần sửa gần nhất', onclick: undoEdit }, 'Hoàn tác lần sửa gần nhất') : null,
    e ? h('button', { class: 'btn btn-sm btn-ghost', type: 'button', id: 'edit-restore', title: 'Quay về nội dung ban đầu của sách', onclick: restoreEdit }, 'Khôi phục bản gốc') : null);
  if (busy) acts.append(h('span', { class: 'edit-ai-wait', role: 'status' }, aiWait('Đang soát lỗi…', editing.aiCall)));
  const hadFocus = old?.contains(document.activeElement);
  if (old) old.replaceWith(acts); else box.querySelector('.edit-hint').after(acts);
  if (hadFocus && !acts.contains(document.activeElement)) (acts.querySelector('#edit-ai-cancel') || acts.querySelector('#edit-ai') || editing.ta).focus();
}

export function closeEdit() {
  if (!editing) return;
  const { p, box } = editing;
  editing.aiToken++;
  box.remove(); p.hidden = false;
  editing = null;
}

function cancelEdit() {
  if (!editing) return;
  const { p, ta } = editing;
  const was = dirty();
  if (editing.ai) { api.cancelProofread().catch(() => {}); }
  closeEdit();
  p.querySelector(':scope > .para-edit')?.focus();
  if (was) toast('Đã bỏ phần vừa sửa.', { ms: 2500 });
  void ta;
}

async function saveEdit() {
  if (!editing) return;
  const { layer, ci, pi, ta, p } = editing;
  const id = state.book.id;
  const text = ta.value;
  if (!dirty()) { cancelEdit(); return; }
  const btn = $('#edit-save'); if (btn) btn.disabled = true;
  try {
    const out = await api.editParagraph(id, layer, ci, pi, text);
    if (state.book?.id !== id) return;
    closeEdit();
    applyOutcome(out);
    p.querySelector(':scope > .para-edit')?.focus();
    if (!out.changes.length) { toast('Không có gì thay đổi.', { ms: 2500 }); return; }
    toast(summary(out, `Đã lưu đoạn ${pi + 1}`), { kind: 'ok', ms: 9000, action: { label: 'Hoàn tác', run: () => undoDirect(layer, ci, pi) } });
  } catch (e) { if (btn) btn.disabled = false; toastError('Không lưu được đoạn', e); ta.focus(); }
}

async function undoDirect(layer, ci, pi) {
  const id = state.book?.id; if (!id) return;
  try {
    const out = await api.undoParagraphEdit(id, layer, ci, pi);
    if (state.book?.id === id) { applyOutcome(out); toast(summary(out, `Đã hoàn tác đoạn ${pi + 1}`), { kind: 'ok' }); }
  } catch (e) { toastError('Không hoàn tác được', e); }
}

async function undoEdit() {
  if (!editing) return;
  const { layer, ci, pi } = editing; const id = state.book.id;
  try {
    const out = await api.undoParagraphEdit(id, layer, ci, pi);
    if (state.book?.id !== id || !editing) return;
    applyOutcome(out);
    const t = textOf(layer, ci, pi);
    editing.ta.value = t; editing.start = t; autosize(editing.ta); paintActions(); editing.ta.focus();
    toast(summary(out, `Đã hoàn tác lần sửa gần nhất của đoạn ${pi + 1}`), { kind: 'ok' });
  } catch (e) { toastError('Không hoàn tác được', e); }
}

async function restoreEdit() {
  if (!editing) return;
  const { layer, ci, pi } = editing; const id = state.book.id;
  try {
    const out = await api.restoreParagraphOriginal(id, layer, ci, pi);
    if (state.book?.id !== id || !editing) return;
    applyOutcome(out);
    const t = textOf(layer, ci, pi);
    editing.ta.value = t; editing.start = t; autosize(editing.ta); paintActions(); editing.ta.focus();
    toast(summary(out, `Đã khôi phục bản gốc của đoạn ${pi + 1}`), { kind: 'ok' });
  } catch (e) { toastError('Không khôi phục được', e); }
}

/** true = đang sửa dở và có thay đổi chưa lưu: chặn việc khác (đổi chương, chế độ xem…). Chưa đổi gì thì tự đóng ô sửa. */
export function editGuard() {
  if (!editing) return false;
  if (!dirty()) { closeEdit(); return false; }
  toast('Bạn đang sửa dở một đoạn. Hãy Lưu hoặc Hủy trước khi chuyển đi.', { kind: 'info' });
  editing.ta.focus();
  return true;
}

// ---------- diff từng chỗ ----------
/** Một chỗ sửa dạng "chữ cũ gạch → chữ mới tô" (không chỉ dựa vào màu: <del> gạch ngang, <ins> gạch chân đậm). */
function fixView(f) {
  return h('span', { class: 'fx' }, h('del', null, f.find), h('span', { class: 'sr-only' }, ' thành '), h('span', { class: 'fx-arrow', 'aria-hidden': 'true' }, ' → '), h('ins', null, f.replace));
}

/** Áp các chỗ sửa vào chuỗi (vị trí UTF-16, trùng quy ước lõi `apply_fixes`); chỗ không còn khớp chữ cũ thì bỏ qua. */
export function applyFixes(text, fixes) {
  let out = ''; let pos = 0;
  for (const f of [...fixes].sort((a, b) => a.start - b.start)) {
    if (f.start < pos || text.slice(f.start, f.end) !== f.find) continue;
    out += text.slice(pos, f.start) + f.replace; pos = f.end;
  }
  return out + text.slice(pos);
}

// ---------- AI cho một đoạn ----------
async function runAi() {
  if (!editing || editing.ai) return;
  const e = editing; const token = ++e.aiToken;
  const text = e.ta.value;
  if (!text.trim()) { toast('Đoạn đang trống, không có gì để soát.', { kind: 'info' }); return; }
  e.aiCall = api.proofreadText(state.book.id, e.layer, text);
  e.ai = true; e.box.querySelector('.ai-review')?.remove(); e.review = null; paintActions();
  try {
    const fixes = await e.aiCall;
    if (editing !== e || e.aiToken !== token) return;
    showReview(fixes, text);
  } catch (err) {
    if (editing !== e || e.aiToken !== token) return;
    toastError('Không soát lỗi được', err);
  } finally {
    if (editing === e && e.aiToken === token) { e.ai = false; paintActions(); }
  }
}

function cancelAi() {
  if (!editing || !editing.ai) return;
  editing.aiToken++; editing.ai = false;
  api.cancelProofread().catch(() => {});
  paintActions();
  toast('Đã hủy soát lỗi.', { ms: 2500 });
  editing.ta.focus();
}

function showReview(fixes, sentText) {
  const e = editing;
  let panel = e.box.querySelector('.ai-review');
  panel?.remove();
  panel = h('div', { class: 'ai-review', role: 'region', 'aria-label': 'Đề xuất của AI', 'aria-live': 'polite' });
  e.box.append(panel);
  if (!fixes.length) { panel.append(h('p', { class: 'ai-none' }, 'AI không thấy lỗi nào trong đoạn này.')); return; }
  const rows = fixes.map((f) => ({ f, state: 'pending', row: null }));
  const head = h('div', { class: 'ai-head' }, h('strong', null, `AI đề xuất ${fixes.length} chỗ sửa`), h('span', { class: 'grow' }));
  const allBtn = h('button', { class: 'btn btn-sm', type: 'button', id: 'ai-accept-all', onclick: () => { rows.forEach((r) => r.state === 'pending' && accept(r)); refresh(); } }, 'Chấp nhận tất cả');
  const closeBtn = h('button', { class: 'btn btn-sm btn-ghost', type: 'button', id: 'ai-close', onclick: () => { panel.remove(); e.ta.focus(); } }, 'Đóng');
  head.append(allBtn, closeBtn);
  const list = h('ul', { class: 'ai-list' });
  panel.append(head, list);
  const accept = (r) => {
    const cur = e.ta.value;
    // Chỗ sửa nhớ vị trí trong bản đã gửi đi; ô đã đổi thì tìm lại chữ cũ trong bản hiện tại.
    const shift = rows.filter((x) => x.state === 'done' && x.f.start < r.f.start).reduce((n, x) => n + (x.f.replace.length - x.f.find.length), 0);
    let at = r.f.start + shift;
    if (cur.slice(at, at + r.f.find.length) !== r.f.find) { at = cur.indexOf(r.f.find); }
    if (at < 0) { r.state = 'gone'; return; }
    e.ta.value = cur.slice(0, at) + r.f.replace + cur.slice(at + r.f.find.length);
    r.state = 'done';
    autosize(e.ta); paintActions();
  };
  const refresh = () => {
    const hadFocus = panel.contains(document.activeElement);
    list.replaceChildren(...rows.map((r) => {
      const done = r.state !== 'pending';
      const label = r.state === 'done' ? 'Đã chấp nhận' : r.state === 'skip' ? 'Đã bỏ qua' : r.state === 'gone' ? 'Chữ này đã đổi, không áp dụng được' : '';
      r.row = h('li', { class: `ai-fix ai-st-${r.state}` },
        fixView(r.f), r.f.reason ? h('span', { class: 'why' }, r.f.reason) : null,
        done ? h('span', { class: 'ai-state' }, r.state === 'done' ? '✓ ' : '', label)
          : h('span', { class: 'ai-btns' },
            h('button', { class: 'btn btn-sm', type: 'button', 'aria-label': `Chấp nhận: ${r.f.find} thành ${r.f.replace}`, onclick: () => { accept(r); refresh(); } }, 'Chấp nhận'),
            h('button', { class: 'btn btn-sm btn-ghost', type: 'button', 'aria-label': `Bỏ qua: ${r.f.find}`, onclick: () => { r.state = 'skip'; refresh(); } }, 'Bỏ qua')));
      return r.row;
    }));
    const left = rows.filter((r) => r.state === 'pending').length;
    allBtn.disabled = !left;
    if (!left && !panel.querySelector('.ai-done')) panel.append(h('p', { class: 'ai-done' }, 'Đã duyệt xong. Bấm Lưu để ghi vào sách.'));
    // Nút vừa bấm bị thay mất: đưa focus tới chỗ cần duyệt kế tiếp, hết thì về ô chữ (để Ctrl+Enter lưu được ngay).
    if (hadFocus && !panel.contains(document.activeElement)) (list.querySelector('button') || e.ta).focus();
  };
  refresh();
  void sentText;
  list.querySelector('button')?.focus();
}

// ---------- AI cho cả chương ----------
export function openProofreadChapter() {
  if (!state.book) return;
  if (editGuard()) return;
  const id = state.book.id; const ci = state.chapter;
  const hasTr = chapterTranslated(ci).some(Boolean);
  let layer = state.mode === 'translated' && hasTr ? `trans:${targetLang()}` : 'orig';
  let report = null;          // kết quả (ProofreadReport) khi đã có
  let picked = new Map();     // `${paragraph}|${n}` → true
  let running = false; let runToken = 0; let prog = { done: 0, total: 0 }; let runCall = null;
  let unsub = null;
  const modal = openModal({
    title: `Soát lỗi chương ${ci + 1} bằng AI`, size: 'lg', cls: 'modal-proof', closable: true,
    content: h('div'), onClose: () => { runToken++; unsub?.(); if (running) api.cancelProofread().catch(() => {}); },
    closeGuard: () => (running ? null : (report && picked.size ? { title: 'Đóng mà chưa áp dụng?', text: `Có ${picked.size} chỗ đã chọn nhưng chưa được áp dụng vào sách.`, okLabel: 'Đóng' } : null)),
  });

  const nFixes = () => report?.paragraphs.reduce((n, p) => n + p.fixes.length, 0) || 0;
  const key = (pi, n) => `${pi}|${n}`;

  async function start() {
    const token = ++runToken;
    running = true; report = null; picked = new Map(); prog = { done: 0, total: 0 };
    unsub?.(); unsub = await api.onProofreadProgress((p) => { if (p.bookId === id && p.chapter === ci && token === runToken) { prog = { done: p.done, total: p.total }; paintProg(); } });
    paint();
    try {
      runCall = api.proofreadChapter(id, layer, ci);
      paintProg();
      const r = await runCall;
      if (token !== runToken) return;
      report = r;
    } catch (e) {
      if (token !== runToken) return;
      running = false; paint();
      toastError('Không soát lỗi được', e);
      return;
    }
    running = false; unsub?.(); unsub = null; paint();
    if (report.error) toastError('Việc soát dừng giữa chừng (kết quả đã có vẫn dùng được)', report.error);
  }

  function cancel() { api.cancelProofread().catch(() => {}); }

  async function apply() {
    const items = [];
    let changedFixes = 0;
    for (const pf of report.paragraphs) {
      const chosen = pf.fixes.filter((_, n) => picked.has(key(pf.paragraph, n)));
      if (!chosen.length) continue;
      if (textOf(layer, ci, pf.paragraph) !== pf.text) { toast(`Đoạn ${pf.paragraph + 1} đã đổi từ lúc soát nên bỏ qua.`, { kind: 'info' }); continue; }
      const next = applyFixes(pf.text, chosen);
      if (next !== pf.text) { items.push([pf.paragraph, next]); changedFixes += chosen.length; }
    }
    if (!items.length) { toast('Chưa chọn chỗ nào để áp dụng.', { kind: 'info' }); return; }
    try {
      const out = await api.editParagraphs(id, layer, ci, items);
      if (state.book?.id === id) applyOutcome(out);
      picked = new Map(); modal.close();
      toast(summary(out, `Đã sửa ${out.changes.length} đoạn (${changedFixes} chỗ)`), { kind: 'ok', ms: 9000 });
    } catch (e) { toastError('Không lưu được các chỗ sửa', e); }
  }

  function paint() {
    const body = h('div', { class: 'proof' });
    const acts = [];
    if (!report && !running) {
      body.append(h('p', null, 'AI đã cấu hình trong Cài đặt sẽ đọc từng đoạn của chương và chỉ đề xuất sửa lỗi chính tả, lỗi OCR — không viết lại văn phong. Không có gì bị đổi cho tới khi bạn chọn từng chỗ và bấm Áp dụng.'),
        h('p', { class: 'hint' }, 'Chữ của chương sẽ được gửi tới dịch vụ AI bạn đã chọn (giống khi dịch).'));
      const sel = h('select', { id: 'proof-layer', class: 'lang-sel', 'aria-label': 'Soát bản nào', onchange: (e) => { layer = e.target.value; } },
        h('option', { value: 'orig', selected: layer === 'orig' }, `Bản gốc (${langVi(originalLang())})`),
        hasTr ? h('option', { value: `trans:${targetLang()}`, selected: layer !== 'orig' }, `Bản dịch (${langVi(targetLang())})`) : null);
      body.append(h('div', { class: 'pop-row' }, h('label', { class: 'pop-lbl', for: 'proof-layer' }, 'Soát'), sel));
      acts.push({ label: 'Đóng', onClick: (m) => m.requestClose() }, { label: 'Bắt đầu soát', kind: 'primary', onClick: start });
    } else if (running) {
      body.append(h('div', { class: 'bar', id: 'proof-bar', role: 'progressbar', 'aria-label': 'Tiến độ soát lỗi', 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': '0' }, h('i')),
        h('p', { role: 'status', id: 'proof-prog' }));
      queueMicrotask(paintProg);
      acts.push({ label: 'Hủy soát', onClick: cancel });
    } else {
      const total = nFixes();
      body.append(h('p', { role: 'status', id: 'proof-status' },
        report.cancelled ? `Đã hủy sau ${report.checked}/${report.total} đoạn. ` : `Đã soát ${report.checked}/${report.total} đoạn. `,
        total ? `AI đề xuất ${total} chỗ sửa ở ${report.paragraphs.length} đoạn.` : 'Không thấy lỗi nào.'));
      for (const pf of report.paragraphs) {
        const grp = h('fieldset', { class: 'proof-para' }, h('legend', null, `Đoạn ${pf.paragraph + 1}`));
        pf.fixes.forEach((f, n) => {
          const k = key(pf.paragraph, n);
          const id2 = `pf-${pf.paragraph}-${n}`;
          grp.append(h('div', { class: 'proof-fix' },
            h('input', { type: 'checkbox', id: id2, checked: picked.has(k), onchange: (e) => { e.target.checked ? picked.set(k, true) : picked.delete(k); paintFoot(); } }),
            h('label', { for: id2 }, fixView(f), f.reason ? h('span', { class: 'why' }, f.reason) : null)));
        });
        body.append(grp);
      }
      acts.push({ label: 'Đóng', onClick: (m) => m.requestClose() });
      if (total) {
        acts.push({ label: 'Chọn tất cả', onClick: () => { report.paragraphs.forEach((pf) => pf.fixes.forEach((_, n) => picked.set(key(pf.paragraph, n), true))); paint(); } });
        acts.push({ label: `Áp dụng ${picked.size} chỗ đã chọn`, kind: 'primary', disabled: !picked.size, onClick: apply });
      } else acts.push({ label: 'Soát lại', onClick: () => { report = null; paint(); } });
    }
    modal.set({ content: body, actions: acts });
    if (!running) modal.focusFirst();
  }
  /** Cập nhật tiến độ tại chỗ (không dựng lại hộp thoại: nút Hủy không bị thay giữa lúc đang bấm). */
  function paintProg() {
    const bar = modal.el.querySelector('#proof-bar'); const txt = modal.el.querySelector('#proof-prog');
    if (!bar || !txt) return;
    const pct = prog.total ? Math.round((prog.done / prog.total) * 100) : 0;
    bar.firstChild.style.width = pct + '%'; bar.setAttribute('aria-valuenow', String(pct));
    if (prog.done || !runCall) { txt.textContent = prog.total ? `Đã soát ${prog.done}/${prog.total} đoạn…` : 'Đang gửi cho AI…'; return; }
    // Chưa xong đoạn nào: hiện số giây đã chờ (AI cài trên máy có thể mất cả phút cho lô đầu).
    if (!txt.querySelector('.ai-wait')) txt.replaceChildren(aiWait(prog.total ? `Đang soát ${prog.total} đoạn…` : 'Đang gửi cho AI…', runCall, { spinner: false }));
  }
  function paintFoot() {
    const btn = [...modal.el.querySelectorAll('.modal-actions .btn-primary')][0];
    if (btn) { btn.textContent = `Áp dụng ${picked.size} chỗ đã chọn`; btn.disabled = !picked.size; }
  }
  paint();
}

// ---------- gắn một lần ----------
let wired = false;
export function setupEdit() {
  if (wired) return;
  wired = true;
  on('chapter-painted', syncParaMarks);
  on('goto', () => closeEdit());
  on('skin-enter', () => closeEdit());
  document.addEventListener('click', (e) => {
    if (state.view !== 'reader' || state.skin || state.panic) return;
    const b = e.target.closest?.('#rd-col .para-edit, #rd-col .para-retrans');
    if (!b) return;
    e.stopPropagation();
    const p = b.closest('.para');
    if (b.classList.contains('para-edit')) startEdit(p); else retranslate(Number(b.dataset.i));
  });
}
