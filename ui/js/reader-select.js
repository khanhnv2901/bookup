// Bôi đen để dịch nhanh: chọn từ/cụm ngắn (≤ 300 ký tự) trong vùng đọc → bong bóng "Dịch" / "Nghe".
// Chỉ gọi mạng khi người dùng bấm "Dịch" hoặc "Nghe" — bôi đen thôi thì không gửi gì đi.
import { api, makeAudio } from './api.js';
import { state, on, originalLang, targetLang } from './state.js';
import { h, icon, toastError, splitError, isTyping, debounce, copyText, $ } from './util.js';
import { pausePlayback } from './player.js';

const MAX_CHARS = 300;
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
  const text = sel.toString().replace(/\s+/g, ' ').trim();
  if (!text || text.length > MAX_CHARS) return null;
  const startEl = range.startContainer.nodeType === 1 ? range.startContainer : range.startContainer.parentElement;
  const para = startEl?.closest('.para');
  if (!para) return null;
  return { text, lang: para.lang || originalLang(), rect: range.getBoundingClientRect() };
}

function place() {
  if (!bubble) return;
  const sc = $('#rd-scroll');
  const r = bubble.rect = (() => { const s = window.getSelection(); return s && s.rangeCount ? s.getRangeAt(0).getBoundingClientRect() : bubble.rect; })();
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
  if (bubble) { bubble.root.remove(); bubble = null; }
}

function stopAudio() { if (audio) { try { audio.pause(); } catch { /* bỏ qua */ } audio = null; } }

function show(info) {
  if (bubble && bubble.text === info.text) { bubble.rect = info.rect; place(); return; }
  hideBubble();
  const tBtn = h('button', { class: 'btn btn-sm', type: 'button', title: 'Dịch đoạn đã chọn (T)', onclick: () => doTranslate() }, icon('globe', 15), 'Dịch');
  const lBtn = h('button', { class: 'btn btn-sm', type: 'button', title: 'Nghe đoạn đã chọn (N)', onclick: () => doListen(lBtn) }, icon('headphones', 15), 'Nghe');
  const body = h('div', { class: 'sel-body' }, tBtn, lBtn);
  const root = h('div', { class: 'sel-bubble', role: 'toolbar', 'aria-label': 'Dịch nhanh phần đã chọn', onmousedown: (e) => { if (!e.target.closest('input, textarea')) e.preventDefault(); } }, body);
  document.body.append(root);
  bubble = { root, body, text: info.text, lang: info.lang, rect: info.rect, tBtn, lBtn };
  place();
}

async function doTranslate() {
  if (!bubble) return;
  const b = bubble; const my = ++seq;
  const from = b.lang; const to = from === targetLang() ? originalLang() : targetLang();
  const out = h('div', { class: 'sel-result', role: 'status', 'aria-live': 'polite' }, h('span', { class: 'spinner' }), ' Đang dịch…');
  b.body.replaceChildren(out);
  place();
  try {
    const res = await api.translateText(b.text, from, to);
    if (my !== seq || bubble !== b) return;
    b.result = String(res || '').trim();
    out.replaceChildren(h('div', { class: 'sel-src' }, b.text), h('div', { class: 'sel-out', lang: to }, b.result || '(trống)'),
      h('div', { class: 'sel-acts' },
        h('button', { class: 'btn btn-sm', type: 'button', onclick: () => copyText(b.result, 'Đã sao chép bản dịch.') }, 'Sao chép'),
        h('button', { class: 'btn btn-sm btn-ghost', type: 'button', onclick: () => { dismissed = b.text; hideBubble(); } }, 'Đóng')));
  } catch (e) {
    if (my !== seq || bubble !== b) return;
    out.replaceChildren(h('div', { class: 'sel-err' }, splitError(e).human),
      h('div', { class: 'sel-acts' }, h('button', { class: 'btn btn-sm', type: 'button', onclick: () => doTranslate() }, 'Thử lại'),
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
    if (!bubble || isTyping(e) || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'Escape') { dismissed = bubble.text; e.preventDefault(); hideBubble(); return; }
    if (e.key === 't' || e.key === 'T') { if (!bubble.result) { e.preventDefault(); doTranslate(); } }
    else if (e.key === 'n' || e.key === 'N') { e.preventDefault(); doListen(bubble.lBtn); }
  }, true);
  document.addEventListener('scroll', () => { if (bubble) place(); }, true);
  window.addEventListener('resize', () => { if (bubble) place(); });
  on('chapter-painted', hideBubble);
  on('goto', hideBubble);
  on('skin-enter', hideBubble);
}
