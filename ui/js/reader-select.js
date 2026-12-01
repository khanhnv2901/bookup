// Bôi đen để dịch nhanh: chọn từ/cụm ngắn (≤ 300 ký tự) trong vùng đọc → bong bóng "Dịch" / "Nghe", cùng "Tô sáng" / "Ghi chú" (không giới hạn độ dài).
// Chỉ gọi mạng khi người dùng bấm "Dịch" hoặc "Nghe" — bôi đen, tô sáng và ghi chú đều chạy offline.
import { api, makeAudio } from './api.js';
import { state, on, emit, originalLang, targetLang } from './state.js';
import { h, icon, toastError, splitError, isTyping, debounce, copyText, $ } from './util.js';
import { pausePlayback } from './player.js';
import { aiWait } from './ai-wait.js';
import { findEntry, applyEntry, sentenceAround, speak, stopSpeak } from './vocab-store.js';
import { selectionParts, addHighlights, lastColor, swatchRow, noteEditor } from './reader-notes.js';

const MAX_CHARS = 2000;   // Dịch/Nghe: đủ cho vài đoạn liền nhau
let bubble = null;       // { root, rect, text, lang, el }
let wired = false;
let dismissed = '';      // nội dung vừa đóng bằng tay: không bật lại cho tới khi chọn cái khác
let audio = null;        // đang đọc thử
let seq = 0;             // chống kết quả dịch cũ chen vào bong bóng mới

export const isBubbleOpen = () => !!bubble;

function currentSelection() {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || !sel.rangeCount) return null;
  const col = $('#rd-col');
  if (!col) return null;
  const range = sel.getRangeAt(0);
  if (!col.contains(range.startContainer) || !col.contains(range.endContainer)) return null;
  const parts = selectionParts(range);   // mỗi đoạn một phần; rỗng nếu vùng chọn không nằm trong đoạn nào
  if (!parts.length) return null;
  // Giữ ranh giới đoạn (xuống dòng) để bản dịch/giọng đọc không dính các đoạn vào nhau.
  const text = parts.map((p) => p.quote.replace(/\s+/g, ' ').trim()).filter(Boolean).join('\n\n');
  if (!text) return null;
  const lang = parts[0].el.lang || originalLang();
  // Dịch/Nghe: ≤ MAX_CHARS và cùng một lớp (không trộn bản gốc với bản dịch khi xem song ngữ).
  // Lưu từ vựng: chỉ cụm ngắn trong một đoạn. Tô sáng/Ghi chú: mọi vùng chọn.
  const oneLayer = parts.every((p) => p.layer === parts[0].layer && (p.el.lang || originalLang()) === lang);
  return { text, lang, rect: range.getBoundingClientRect(), parts, canTr: text.length <= MAX_CHARS && oneLayer, canVocab: parts.length === 1 && text.length <= 300 };
}

function place() {
  if (!bubble) return;
  const sc = $('#rd-scroll');
  const r = bubble.rect = (() => { const s = window.getSelection(); return s && s.rangeCount && !s.isCollapsed ? s.getRangeAt(0).getBoundingClientRect() : bubble.rect; })();
  const view = sc ? sc.getBoundingClientRect() : { top: 0, bottom: innerHeight };
  if (r.bottom < view.top || r.top > view.bottom) { bubble.root.style.visibility = 'hidden'; return; }
  bubble.root.style.visibility = '';
  const w = bubble.root.offsetWidth; const hh = bubble.root.offsetHeight;
  let top = r.top - hh - 8;
  if (top < view.top + 4) top = r.bottom + 8;
  top = Math.min(Math.max(top, 4), innerHeight - hh - 4);
  const left = Math.min(Math.max(r.left + r.width / 2 - w / 2, 8), innerWidth - w - 8);
  bubble.root.style.top = top + 'px'; bubble.root.style.left = left + 'px';
}

export function hideBubble() {
  seq++;
  stopAudio();
  if (bubble) {
    const had = bubble.root.contains(document.activeElement);
    bubble.root.remove(); bubble = null;
    emit('bubble-hidden');
    if (had) $('#rd-scroll')?.focus({ preventScroll: true });
  }
}

function stopAudio() {
  stopSpeak(); if (audio) { try { audio.pause(); } catch { /* bỏ qua */ } audio = null; } }

function show(info) {
  if (bubble && bubble.text === info.text) { bubble.rect = info.rect; bubble.info = info; place(); return; }
  hideBubble();
  const tBtn = h('button', { class: 'btn btn-sm', type: 'button', title: 'Dịch đoạn đã chọn (T)', onclick: () => doTranslate() }, icon('globe', 15), 'Dịch');
  const lBtn = h('button', { class: 'btn btn-sm', type: 'button', title: 'Nghe đoạn đã chọn (N)', onclick: () => doListen(lBtn) }, icon('headphones', 15), 'Nghe');
  const body = h('div', { class: 'sel-body' });
  const root = h('div', { class: 'sel-bubble', role: 'toolbar', 'aria-label': 'Dịch, tô sáng và ghi chú phần đã chọn', onmousedown: (e) => { if (!e.target.closest('input, textarea')) e.preventDefault(); } }, body);
  document.body.append(root);
  bubble = { root, body, text: info.text, lang: info.lang, rect: info.rect, info, tBtn: info.canTr ? tBtn : null, lBtn: info.canTr ? lBtn : null, vBtn: info.canTr && info.canVocab ? vocabButton(info) : null };
  fillButtons(bubble);
  place();
}

function fillButtons(b) {
  b.body.replaceChildren(...(b.info.canTr ? [b.tBtn, b.lBtn, b.vBtn].filter(Boolean) : []), ...annotateButtons(b.info));
}

/** Nút Tô sáng ▾ (bấm = màu gần nhất, ▾ mở 4 chấm màu) và Ghi chú (nhiều đoạn: ghi chú gắn vào đoạn đầu, các đoạn sau chỉ tô sáng). */
function annotateButtons(info) {
  const color = lastColor();
  const hl = h('button', { class: 'btn btn-sm', type: 'button', title: 'Tô sáng phần đã chọn', onclick: () => doHighlight(lastColor()) }, h('i', { class: `sw sw-${color}`, 'aria-hidden': 'true' }), 'Tô sáng');
  const more = h('button', { class: 'btn btn-sm btn-icon', type: 'button', title: 'Chọn màu tô sáng', 'aria-label': 'Chọn màu tô sáng', 'aria-expanded': 'false', onclick: () => toggleColors(more) }, '▾');
  const out = [h('span', { class: 'btn-split' }, hl, more)];
  out.push(h('button', { class: 'btn btn-sm', type: 'button', title: 'Ghi chú cho phần đã chọn (cũng tô sáng)', onclick: () => doNote() }, icon('note', 15), 'Ghi chú'));
  return out;
}

function toggleColors(btn) {
  const b = bubble; if (!b) return;
  if (b.colors) { b.colors.remove(); b.colors = null; btn.setAttribute('aria-expanded', 'false'); }
  else { b.colors = h('div', { class: 'sel-colors' }, swatchRow(lastColor(), (k) => doHighlight(k))); b.body.append(b.colors); btn.setAttribute('aria-expanded', 'true'); b.colors.querySelector('.sw.on')?.focus(); }
  place();
}

async function finishAnnotate(b) {
  dismissed = b.text;
  window.getSelection()?.removeAllRanges();
  if (bubble === b) hideBubble();
}

async function doHighlight(color) {
  const b = bubble; if (!b) return;
  if (await addHighlights(b.info.parts, color)) await finishAnnotate(b);
}

function doNote() {
  const b = bubble; if (!b) return;
  seq++; stopAudio();
  b.colors = null;
  b.body.replaceChildren(noteEditor({
    quote: b.text, color: lastColor(),
    onSave: async ({ color, note }) => { if (await addHighlights(b.info.parts, color, note)) await finishAnnotate(b); },
    onCancel: () => { if (bubble !== b) return; fillButtons(b); place(); b.body.querySelector('button')?.focus(); },
  }));
  place();
}

/** Tab vào bong bóng khi đang chọn chữ bằng bàn phím; Tab/Shift+Tab xoay vòng trong bong bóng. */
function bubbleTab(e) {
  if (e.key !== 'Tab' || !bubble || e.ctrlKey || e.metaKey || e.altKey) return false;
  const items = [...bubble.root.querySelectorAll('button:not([disabled]), textarea')];
  if (!items.length) return false;
  const inside = bubble.root.contains(document.activeElement);
  if (!inside) {
    if (isTyping(e)) return false;
    e.preventDefault(); (e.shiftKey ? items[items.length - 1] : items[0]).focus(); return true;
  }
  const i = items.indexOf(document.activeElement);
  if (!e.shiftKey && i === items.length - 1) { e.preventDefault(); items[0].focus(); return true; }
  if (e.shiftKey && i <= 0) { e.preventDefault(); items[items.length - 1].focus(); return true; }
  return false;
}

async function doTranslate() {
  if (!bubble) return;
  const b = bubble; const my = ++seq;
  const from = b.lang; const to = from === targetLang() ? originalLang() : targetLang();
  const call = api.translateText(b.text, from, to);
  const out = h('div', { class: 'sel-result', role: 'status', 'aria-live': 'polite' }, aiWait('Đang dịch…', call));
  b.colors = null;
  b.body.replaceChildren(out);
  place();
  try {
    const res = await call;
    if (my !== seq || bubble !== b) return;
    b.result = String(res || '').trim();
    out.replaceChildren(h('div', { class: 'sel-src' }, b.text), h('div', { class: 'sel-out', lang: to }, b.result || '(trống)'),
      h('div', { class: 'sel-acts' },
        b.lBtn, ...(b.vBtn ? [b.vBtn] : []), ...annotateButtons(b.info),
        h('button', { class: 'btn btn-sm', type: 'button', onclick: () => copyText(b.result, 'Đã sao chép bản dịch.') }, 'Sao chép'),
        h('button', { class: 'btn btn-sm btn-ghost', type: 'button', onclick: () => { dismissed = b.text; hideBubble(); } }, 'Đóng')));
  } catch (e) {
    if (my !== seq || bubble !== b) return;
    out.replaceChildren(h('div', { class: 'sel-err' }, splitError(e).human),
      h('div', { class: 'sel-acts' }, b.lBtn, h('button', { class: 'btn btn-sm', type: 'button', onclick: () => doTranslate() }, 'Thử lại'),
        h('button', { class: 'btn btn-sm btn-ghost', type: 'button', onclick: () => { dismissed = b.text; hideBubble(); } }, 'Đóng')));
  }
  place();
}

async function doListen(btn) {
  if (!bubble) return;
  if (audio) { stopAudio(); btn.replaceChildren(icon('headphones', 15), 'Nghe'); return; }
  const b = bubble; const my = ++seq;
  pausePlayback();
  btn.disabled = true; btn.replaceChildren(h('span', { class: 'spinner' }), 'Nghe');
  try {
    const res = await api.ttsSpeak(b.text, state.settings?.tts_voices?.[b.lang] || '', b.lang);
    if (my !== seq || bubble !== b) return;
    const a = await makeAudio(res);
    audio = a;
    a.onended = () => { if (audio === a) audio = null; if (bubble === b) btn.replaceChildren(icon('headphones', 15), 'Nghe'); };
    a.onerror = a.onended;
    btn.replaceChildren(icon('stop', 15), 'Dừng');
    await a.play();
  } catch (e) { audio = null; if (bubble === b) btn.replaceChildren(icon('headphones', 15), 'Nghe'); toastError('Không đọc được', e); }
  finally { btn.disabled = false; }
}

const evaluate = debounce(() => {
  if (state.view !== 'reader' || state.skin || state.panic) { hideBubble(); return; }
  if (bubble && bubble.root.contains(document.activeElement)) return;   // đang thao tác trong bong bóng
  const info = currentSelection();
  if (!info) { dismissed = ''; hideBubble(); return; }
  if (info.text === dismissed) return;
  show(info);
}, 180);

/** Gắn một lần (listener dùng chung, không tăng theo số lần vẽ lại màn Đọc). */
export function setupSelection() {
  if (wired) return;
  wired = true;
  document.addEventListener('selectionchange', evaluate);
  document.addEventListener('keydown', (e) => {
    if (bubbleTab(e)) return;
    if (!bubble || isTyping(e) || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'Escape') { dismissed = bubble.text; e.preventDefault(); e.stopPropagation(); hideBubble(); return; }
    if (e.key === 't' || e.key === 'T') { if (bubble.tBtn && !bubble.result) { e.preventDefault(); doTranslate(); } }
    else if ((e.key === 'n' || e.key === 'N') && bubble.lBtn) { e.preventDefault(); doListen(bubble.lBtn); }
    else if ((e.key === 'v' || e.key === 'V') && bubble.vBtn?.isConnected) { e.preventDefault(); bubble.vBtn.click(); }
  }, true);
  // Dồn scroll/resize về tối đa một lần đặt vị trí mỗi khung hình (không tính layout theo từng sự kiện).
  let placeRaf = 0;
  const placeSoon = () => {
    if (!bubble || placeRaf) return;
    placeRaf = requestAnimationFrame(() => { placeRaf = 0; if (bubble) place(); });
  };
  document.addEventListener('scroll', placeSoon, { capture: true, passive: true });
  window.addEventListener('resize', placeSoon);
  on('chapter-painted', hideBubble);
  on('goto', hideBubble);
  on('skin-enter', hideBubble);
}

// ---------- Lưu từ vào sổ từ vựng (docs/NOTES-VOCAB.md B3) ----------
// Chỉ gọi mạng (tra nghĩa) sau khi người dùng bấm "Lưu từ"; "Trong sổ ✓" chỉ xem nghĩa đã lưu.

const MAX_VOCAB_WORDS = 6;
const trimPunct = (s) => s.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '');

/** Ngữ cảnh của vùng chọn để lưu từ: từ, ngôn ngữ, câu chứa từ, vị trí trong sách. null nếu không đủ điều kiện
 *  (quá 6 từ, không nằm trong văn bản gốc của một đoạn). */
function vocabContext(info) {
  if (!state.book) return null;
  const sel = window.getSelection();
  if (!sel || !sel.rangeCount) return null;
  const range = sel.getRangeAt(0);
  const el = (n) => (n.nodeType === 1 ? n : n.parentElement);
  const para = el(range.startContainer)?.closest('.para');
  if (!para || para.classList.contains('trans') || para !== el(range.endContainer)?.closest('.para')) return null;
  const lang = (para.lang || originalLang()).toLowerCase().split(/[-_]/)[0];
  if (lang !== originalLang().toLowerCase().split(/[-_]/)[0]) return null;   // chỉ văn bản gốc, không phải bản dịch
  const term = trimPunct(info.text);
  if (!term || term.split(' ').length > MAX_VOCAB_WORDS) return null;
  const text = para.textContent;
  const pre = document.createRange();
  pre.selectNodeContents(para); pre.setEnd(range.startContainer, range.startOffset);
  const start = pre.toString().length;
  const end = start + range.toString().length;
  const chapter = state.chapter; const paragraph = Number(para.dataset.i);
  const translation = state.translation?.chapters?.[chapter]?.[paragraph] || '';
  return {
    term, lang,
    example: { sentence: sentenceAround(text, start, end), translation, book_id: state.book.id, book_title: state.book.title, chapter, paragraph },
  };
}

/** Nút "Lưu từ" / "Trong sổ ✓" cho bong bóng bôi đen; null khi vùng chọn không hợp lệ. */
function vocabButton(info) {
  const ctx = vocabContext(info);
  if (!ctx) return null;
  const old = findEntry(ctx.lang, ctx.term);
  return h('button', { class: 'btn btn-sm', type: 'button', title: old ? 'Xem từ đã lưu trong sổ (V)' : 'Lưu từ vào sổ từ vựng (V)',
    onclick: () => (old ? showVocabCard(ctx, old, {}) : saveVocab(ctx)) }, icon('book', 15), old ? 'Trong sổ ✓' : 'Lưu từ');
}

async function saveVocab(ctx) {
  const b = bubble; if (!b) return;
  b.vBtn.disabled = true;
  let saved;
  try { saved = await api.vocabAdd({ term: ctx.term, lang: ctx.lang, meaning: '', detail: '', examples: [ctx.example] }); }
  catch (e) { b.vBtn.disabled = false; toastError('Không lưu được từ', e); return; }
  applyEntry(saved);
  if (bubble === b) showVocabCard(ctx, saved, { lookup: !saved.meaning.trim() });
}

function showVocabCard(ctx, entry, { lookup = false }) {
  const b = bubble; if (!b) return;
  seq++; const my = seq;
  let cur = entry; let typed = false;
  const to = ctx.lang === targetLang() ? originalLang() : targetLang();
  const meaning = h('input', { class: 'vc-meaning', type: 'text', lang: to, placeholder: 'Nghĩa (tự gõ nếu chưa có)', 'aria-label': `Nghĩa của "${cur.term}"`, value: cur.meaning || '' });
  const detail = h('div', { class: 'vc-detail', lang: to }, cur.detail || '');
  const status = h('div', { class: 'sel-note', role: 'status', 'aria-live': 'polite' });
  const save = async () => {
    const v = meaning.value.trim();
    if (v === (cur.meaning || '').trim()) return;
    try { cur = await api.vocabUpdate({ ...cur, meaning: v }); applyEntry(cur); status.textContent = 'Đã lưu nghĩa.'; }
    catch (e) { toastError('Không lưu được nghĩa', e); }
  };
  meaning.addEventListener('input', () => { typed = true; });
  meaning.addEventListener('change', save);
  meaning.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); save().then(() => { dismissed = b.text; hideBubble(); }); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); dismissed = b.text; hideBubble(); }
  });
  const listen = h('button', { class: 'btn btn-sm', type: 'button', title: 'Nghe từ', onclick: () => speak(listen, cur.term, cur.lang) }, icon('headphones', 15), 'Nghe');
  const acts = h('div', { class: 'sel-acts' }, listen);
  if (cur.examples.length < 5 && ctx.example.sentence && !cur.examples.some((x) => x.sentence === ctx.example.sentence)) {
    acts.append(h('button', { class: 'btn btn-sm', type: 'button', title: 'Thêm câu này làm ví dụ cho từ đã lưu', onclick: async (e) => {
      const btn = e.currentTarget; btn.disabled = true;
      try { cur = await api.vocabAdd({ term: cur.term, lang: cur.lang, examples: [ctx.example] }); applyEntry(cur); btn.remove(); status.textContent = 'Đã thêm câu ví dụ.'; place(); }
      catch (err) { btn.disabled = false; toastError('Không thêm được', err); }
    } }, 'Thêm câu này'));
  }
  acts.append(h('button', { class: 'btn btn-sm btn-primary', type: 'button', onclick: async () => { await save(); dismissed = b.text; hideBubble(); } }, 'Xong'));
  const card = h('div', { class: 'sel-result vocab-card' },
    h('div', { class: 'vc-head' }, h('b', { class: 'vc-term', lang: cur.lang }, cur.term), h('span', { class: 'vc-tag' }, 'Trong sổ ✓')),
    meaning, detail, status, acts);
  b.body.replaceChildren(card);
  place();
  if (!lookup) return;
  const run = async () => {
    status.replaceChildren(h('span', { class: 'spinner' }), ' Đang tra nghĩa…');
    place();
    try {
      const r = await api.vocabLookup(cur.term, ctx.example.sentence, cur.lang, to);
      const now = findEntry(cur.lang, cur.term) || cur;
      if (!(now.meaning || '').trim() && !typed) {
        cur = await api.vocabUpdate({ ...now, meaning: r.meaning || '', detail: r.detail || '' });
        applyEntry(cur);
        if (bubble === b) { meaning.value = cur.meaning; detail.textContent = cur.detail; }
      }
      if (bubble === b) status.textContent = '';
    } catch (e) {
      if (bubble !== b || my !== seq) return;
      status.replaceChildren(h('span', { class: 'sel-err' }, `${splitError(e).human} Bạn có thể tự gõ nghĩa.`), ' ',
        h('button', { class: 'btn btn-sm', type: 'button', onclick: run }, 'Thử lại'));
    }
    if (bubble === b) place();
  };
  run();
}
