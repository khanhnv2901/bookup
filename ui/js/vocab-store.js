// Sổ từ vựng phía giao diện: bộ nhớ đệm, tìm từ trùng, gạch chân từ trong sổ khi đọc, nghe từ, nút "Từ vựng · N".
// Không gọi mạng ở đây ngoài việc đọc/ghi sổ cục bộ; tra nghĩa chỉ chạy khi người dùng bấm "Lưu từ" (reader-select.js).
import { api, makeAudio } from './api.js';
import { state, emit, on } from './state.js';
import { h, icon, store, toastError, $ } from './util.js';
import { pausePlayback } from './player.js';

/** Bộ nhớ đệm của sổ (mới nhất trước). */
export const vocab = { list: [], loaded: false };
let index = new Map();     // `${lang}|${từ thường}` -> entry
let matchers = new Map();  // lang -> { words:Set, phrases:RegExp|null, byKey:Map }
let dirty = false;         // sổ đổi lúc bong bóng đang mở: gạch chân lại sau khi bong bóng đóng

const langBase = (l) => String(l || '').toLowerCase().split(/[-_]/)[0];
const norm = (t) => String(t || '').trim().replace(/\s+/g, ' ').toLowerCase();
export const vkey = (lang, term) => `${langBase(lang)}|${norm(term)}`;
export const findEntry = (lang, term) => index.get(vkey(lang, term)) || null;
export const emptyStats = () => ({ total: 0, due: 0, learned: 0, suspended: 0 });
state.vocabStats = state.vocabStats || emptyStats();
state.vocabUnderline = store.get('vocabUnderline', true);

/** Bỏ dấu + hoa thường, để tìm "kien cuong" ra "kiên cường". */
export const fold = (s) => String(s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/đ/g, 'd').replace(/Đ/g, 'D').toLowerCase();

function rebuild() {
  index = new Map();
  const per = new Map();
  for (const e of vocab.list) {
    index.set(vkey(e.lang, e.term), e);
    const l = langBase(e.lang);
    if (!per.has(l)) per.set(l, { words: new Set(), phrases: [], byKey: new Map() });
    const m = per.get(l);
    const t = norm(e.term);
    m.byKey.set(t, e);
    if (/[\s]/.test(t)) m.phrases.push(t); else m.words.add(t);
  }
  matchers = new Map();
  for (const [l, m] of per) {
    const ph = m.phrases.sort((a, b) => b.length - a.length)
      .map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+'));
    matchers.set(l, { words: m.words, byKey: m.byKey, phrases: ph.length ? new RegExp(`(?<![\\p{L}\\p{N}])(?:${ph.join('|')})(?![\\p{L}\\p{N}])`, 'giu') : null });
  }
}

export async function refreshStats() {
  try { state.vocabStats = await api.vocabStats(); } catch { /* giữ số cũ */ }
  emit('vocab-changed', { stats: true });
}

/** Tải lại cả sổ + thống kê (lúc mở màn Từ vựng, mở Thư viện). Lỗi không chặn app. */
export async function refreshVocab() {
  try {
    vocab.list = await api.vocabList();
    vocab.loaded = true;
    rebuild();
    state.vocabStats = await api.vocabStats();
  } catch (e) { console.error(e); }
  emit('vocab-changed', {});
}

/** Cập nhật một bản ghi vừa lưu/sửa vào bộ nhớ đệm (không tải lại cả sổ). */
export function applyEntry(e) {
  const i = vocab.list.findIndex((x) => x.id === e.id);
  if (i >= 0) vocab.list[i] = e; else vocab.list.unshift(e);
  rebuild();
  refreshStats();
  emit('vocab-changed', { entry: e });
}
export function dropEntry(id) {
  vocab.list = vocab.list.filter((x) => x.id !== id);
  rebuild();
  refreshStats();
  emit('vocab-changed', { removed: id });
}

// ---------- câu ví dụ ----------
const SENT_END = /[.!?…。！？]/;
const CLOSERS = /["'”’)\]»]/;
/** Câu chứa vùng [start, end) của `text`, cắt theo dấu câu; tối đa ~300 ký tự quanh vùng chọn. */
export function sentenceAround(text, start, end) {
  let a = 0;
  for (let i = start - 1; i >= 0; i--) {
    if (SENT_END.test(text[i]) && (i + 1 >= text.length || /\s/.test(text[i + 1]) || CLOSERS.test(text[i + 1]))) { a = i + 1; break; }
  }
  let b = text.length;
  for (let j = Math.max(end - 1, 0); j < text.length; j++) {
    if (SENT_END.test(text[j]) && (j + 1 >= text.length || /\s/.test(text[j + 1]) || CLOSERS.test(text[j + 1]))) {
      b = j + 1; while (b < text.length && CLOSERS.test(text[b])) b++; break;
    }
  }
  while (a < start && (/\s/.test(text[a]) || CLOSERS.test(text[a]))) a++;   // bỏ khoảng trắng / dấu đóng ngoặc của câu trước
  if (b - a > 300) { a = Math.max(a, start - 130); b = Math.min(b, Math.max(end + 130, a + 300)); }
  return text.slice(a, b).replace(/\s+/g, ' ').trim();
}

/** Tách câu thành các đoạn để tô từ cần học (không dùng innerHTML). */
export function highlightTerm(sentence, term, cls = 'vc-hit') {
  const out = [];
  const re = new RegExp(String(term).trim().replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+'), 'i');
  const m = re.exec(sentence);
  if (!m || !term.trim()) return [sentence];
  if (m.index) out.push(sentence.slice(0, m.index));
  out.push(h('mark', { class: cls }, m[0]));
  out.push(sentence.slice(m.index + m[0].length));
  return out;
}

// ---------- gạch chân từ trong sổ ----------
const WORD = /[\p{L}\p{N}]+(?:['’\-][\p{L}\p{N}]+)*/gu;

function matchesIn(text, m) {
  const hits = [];
  if (m.phrases) { m.phrases.lastIndex = 0; for (const x of text.matchAll(m.phrases)) hits.push([x.index, x.index + x[0].length, m.byKey.get(norm(x[0]))]); }
  for (const x of text.matchAll(WORD)) {
    const e = m.words.has(x[0].toLowerCase()) ? m.byKey.get(x[0].toLowerCase()) : null;
    if (e) hits.push([x.index, x.index + x[0].length, e]);
  }
  hits.sort((p, q) => p[0] - q[0] || q[1] - p[1]);
  const out = []; let last = 0;
  for (const x of hits) { if (x[2] && x[0] >= last) { out.push(x); last = x[1]; } }
  return out;
}

function underlinePara(p, m) {
  const walker = document.createTreeWalker(p, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) => (n.parentElement.closest('button, .vw') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const nodes = []; for (let n = walker.nextNode(); n; n = walker.nextNode()) nodes.push(n);
  for (const node of nodes) {
    const text = node.nodeValue;
    if (text.length < 2) continue;
    const hits = matchesIn(text, m);
    if (!hits.length) continue;
    const frag = document.createDocumentFragment();
    let pos = 0;
    for (const [s, e, ent] of hits) {
      if (s > pos) frag.append(text.slice(pos, s));
      const sp = document.createElement('span');
      sp.className = 'vw'; sp.dataset.v = ent.id; sp.textContent = text.slice(s, e);
      sp.title = ent.meaning ? `${ent.meaning} · trong sổ từ vựng` : 'Trong sổ từ vựng (chưa có nghĩa)';
      frag.append(sp); pos = e;
    }
    if (pos < text.length) frag.append(text.slice(pos));
    node.replaceWith(frag);
  }
}

export function clearUnderline(col = $('#rd-col')) {
  if (!col) return;
  const parents = new Set();
  col.querySelectorAll('.vw').forEach((sp) => { parents.add(sp.parentNode); sp.replaceWith(document.createTextNode(sp.textContent)); });
  parents.forEach((p) => p.normalize());
}

/** Gạch chấm các từ trong sổ ở văn bản gốc của các đoạn đang vẽ. Trả số mili giây đã dùng (để đo hiệu năng). */
export function underlineAll() {
  const col = $('#rd-col');
  if (!col) return 0;
  const t0 = performance.now();
  clearUnderline(col);
  if (!state.vocabUnderline || state.skin || state.panic || state.mode === 'translated' || !vocab.list.length) return performance.now() - t0;
  for (const p of col.querySelectorAll('.para:not(.trans)')) {
    const m = matchers.get(langBase(p.lang));
    if (m) underlinePara(p, m);
  }
  return performance.now() - t0;
}

export function setVocabUnderline(on_) {
  state.vocabUnderline = !!on_;
  store.set('vocabUnderline', state.vocabUnderline);
  underlineAll();
}

// ---------- nghe từ ----------
let audio = null; let audioBtn = null; let audioLabel = '';
function idleBtn(btn, label) { btn.replaceChildren(icon('headphones', 15), ...(label ? [label] : [])); }
export function stopSpeak() {
  if (audio) { try { audio.pause(); } catch { /* bỏ qua */ } audio = null; }
  if (audioBtn?.isConnected) idleBtn(audioBtn, audioLabel);
  audioBtn = null;
}
/** Đọc `text` bằng TTS theo ngôn ngữ của từ. Bấm lần nữa để dừng. */
export async function speak(btn, text, lang, label = 'Nghe') {
  if (audio && audioBtn === btn) { stopSpeak(); return; }
  stopSpeak();
  pausePlayback();
  audioBtn = btn; audioLabel = label;
  btn.disabled = true; btn.replaceChildren(h('span', { class: 'spinner' }), ...(label ? [label] : []));
  try {
    const res = await api.ttsSpeak(text, state.settings?.tts_voices?.[lang] || '', lang);
    if (audioBtn !== btn) return;
    const a = await makeAudio(res);
    audio = a;
    a.onended = () => { if (audio === a) stopSpeak(); };
    a.onerror = a.onended;
    btn.replaceChildren(icon('stop', 15), ...(label ? ['Dừng'] : []));
    await a.play();
  } catch (e) { stopSpeak(); toastError('Không đọc được', e); }
  finally { btn.disabled = false; }
}

// ---------- khoảng thời gian ôn ----------
export function fmtInterval(days) {
  const mins = days * 1440;
  if (mins < 1) return 'ngay';
  if (mins < 60) return `${Math.max(1, Math.round(mins))} phút`;
  if (mins < 1440) return `${Math.round(mins / 60)} giờ`;
  if (days < 30) return `${Math.max(1, Math.round(days))} ngày`;
  if (days < 365) return `${Math.round(days / 30)} tháng`;
  return `${(days / 365).toFixed(1).replace('.0', '')} năm`;
}

// ---------- nút "Từ vựng · N" và thẻ "cần ôn hôm nay" ----------
const navLabel = () => { const d = state.vocabStats?.due || 0; return d > 0 ? `Từ vựng · ${d}` : 'Từ vựng'; };

export function vocabNavButton() {
  const d = state.vocabStats?.due || 0;
  return h('button', { class: 'btn vocab-nav', type: 'button', title: d ? `${d} từ cần ôn hôm nay` : 'Sổ từ vựng và ôn tập', onclick: () => emit('goto', { view: 'vocab' }) },
    icon('book'), h('span', { class: 'lbl' }, navLabel()));
}

/** Thẻ nhỏ ở Thư viện, chỉ có khi có từ đến hạn. */
export function vocabDueCard() {
  const d = state.vocabStats?.due || 0;
  if (!d) return null;
  return h('section', { class: 'vocab-due', 'aria-label': 'Từ vựng cần ôn' },
    h('span', { class: 'vd-ico', 'aria-hidden': 'true' }, icon('book', 18)),
    h('div', { class: 'vd-txt' }, h('b', null, `${d} từ cần ôn hôm nay`), h('span', null, ' · ôn vài phút để nhớ lâu hơn')),
    h('button', { class: 'btn btn-primary', type: 'button', onclick: () => emit('goto', { view: 'vocab', tab: 'review' }) }, 'Ôn ngay'));
}

export function setupVocab() {
  on('chapter-painted', () => { if (!$('.sel-bubble')) underlineAll(); else dirty = true; });
  on('bubble-hidden', () => { if (dirty) { dirty = false; underlineAll(); } });
  on('vocab-changed', (d) => {
    document.querySelectorAll('.vocab-nav').forEach((b) => {
      const n = state.vocabStats?.due || 0;
      b.querySelector('.lbl').textContent = navLabel(); b.title = n ? `${n} từ cần ôn hôm nay` : 'Sổ từ vựng và ôn tập';
    });
    if (d?.stats) return;
    if (state.view === 'reader') { if ($('.sel-bubble')) dirty = true; else underlineAll(); }
  });
  refreshVocab();
}
