// Màn "Từ vựng": Ôn tập (thẻ lật, phím 1–4), Danh sách (tìm, lọc, sửa, xóa, xuất). Dữ liệu: vocab-store.js.
import { api } from './api.js';
import { state, emit } from './state.js';
import { h, clear, icon, toast, toastError, confirmBox, isTyping, debounce, $ } from './util.js';
import { topbar, dropdown } from './chrome.js';
import { openBook, jumpTo } from './reader.js';
import { vocab, refreshVocab, applyEntry, dropEntry, fold, fmtInterval, highlightTerm, speak, stopSpeak } from './vocab-store.js';

let tab = 'review';                 // review | list
let rv = null;                      // phiên ôn: { queue, reviewed, cur, flipped, preview, busy }
const lf = { q: '', filter: 'all', sort: 'new', shown: 200 };   // bộ lọc của Danh sách

const panel = () => $('#vocab-panel');
const langName = (e) => e.lang?.toUpperCase() || '';

export async function renderVocab(host, opts = {}) {
  stopSpeak();
  clear(host);
  host.append(topbar({ view: 'vocab' }));
  host.append(h('div', { class: 'vocab-body', id: 'vocab-body' }));
  await refreshVocab();
  tab = opts.tab || (state.vocabStats.due > 0 ? 'review' : 'list');
  if (tab === 'review') await startReview();
  paint();
}

function paint() {
  const body = $('#vocab-body');
  if (!body || state.view !== 'vocab') return;
  const st = state.vocabStats;
  clear(body);
  body.append(h('div', { class: 'lib-head' }, h('h1', null, 'Từ vựng'),
    h('span', { class: 'sub' }, st.total ? `${st.total} từ · ${st.due} cần ôn · ${st.learned} đã thuộc` : '')));
  if (!st.total) {
    body.append(h('div', { class: 'empty' },
      h('h2', null, 'Sổ từ vựng còn trống'),
      h('div', null, 'Khi đọc, bôi đen một từ rồi bấm "Lưu từ". Sổ lưu cả câu ví dụ và tên sách, để bạn ôn lại sau.'),
      h('div', { class: 'row' }, h('button', { class: 'btn btn-primary', type: 'button', onclick: () => emit('goto', { view: state.vocabFrom === 'vocab' ? 'library' : state.vocabFrom }) }, icon('back'), 'Quay lại'))));
    return;
  }
  const tabBtn = (id, label, n) => h('button', { role: 'tab', type: 'button', id: `vtab-${id}`, 'aria-selected': String(tab === id), 'aria-controls': 'vocab-panel', tabindex: tab === id ? '0' : '-1',
    class: 'vtab' + (tab === id ? ' on' : ''), onclick: () => setTab(id) }, label, n ? h('span', { class: 'n' }, n) : null);
  const tabs = h('div', { class: 'vtabs', role: 'tablist', 'aria-label': 'Từ vựng' }, tabBtn('review', 'Ôn tập', st.due || ''), tabBtn('list', 'Danh sách'));
  tabs.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') { e.preventDefault(); e.stopPropagation(); setTab(tab === 'review' ? 'list' : 'review', true); }
  });
  body.append(tabs, h('div', { id: 'vocab-panel', role: 'tabpanel', 'aria-labelledby': `vtab-${tab}` }));
  if (tab === 'review') paintReview(); else paintList();
}

async function setTab(t, focus = false) {
  if (t === tab) return;
  tab = t; stopSpeak();
  if (t === 'review') await startReview();
  paint();
  if (focus) $(`#vtab-${t}`)?.focus();
}

function goBack() {
  stopSpeak();
  emit('goto', { view: state.vocabFrom === 'vocab' ? 'library' : state.vocabFrom });
}

// ---------- Ôn tập ----------
async function startReview() {
  try { rv = { queue: await api.vocabDue(), reviewed: 0, cur: null, flipped: false, preview: null, busy: false }; }
  catch (e) { toastError('Không tải được từ cần ôn', e); rv = { queue: [], reviewed: 0, cur: null, flipped: false, preview: null, busy: false }; }
  await nextCard();
}

async function nextCard() {
  rv.cur = rv.queue.shift() || null;
  rv.flipped = false; rv.preview = null;
  if (rv.cur) { try { rv.preview = await api.vocabPreview(rv.cur.id); } catch { rv.preview = null; } }
}

function flip() {
  if (!rv?.cur || rv.flipped) return;
  rv.flipped = true;
  paintReview();
  $('#vc-g3')?.focus({ preventScroll: true });
}

async function gradeCard(g) {
  if (!rv?.cur || !rv.flipped || rv.busy) return;
  rv.busy = true;
  try {
    const upd = await api.vocabReview(rv.cur.id, g);
    rv.reviewed++;
    applyEntry(upd);
    if (g === 1) rv.queue.push(upd);   // Quên: gặp lại ngay trong phiên này (lịch lưu vẫn là 10 phút)
    stopSpeak();
    await nextCard();
  } catch (e) { toastError('Không ghi được kết quả ôn', e); }
  finally { rv.busy = false; }
  paintReview();
  if (state.view === 'vocab' && tab === 'review') {
    const st = $('.vocab-body .sub');
    if (st) st.textContent = `${state.vocabStats.total} từ · ${state.vocabStats.due} cần ôn · ${state.vocabStats.learned} đã thuộc`;
    const n = $('#vtab-review .n'); if (n) n.textContent = state.vocabStats.due || '';
  }
}

async function openInBook(ex) {
  stopSpeak();
  try {
    api.touchBook(ex.book_id).catch(() => {});
    await openBook(ex.book_id, ex.chapter, ex.paragraph);
    setTimeout(() => jumpTo(ex.chapter, ex.paragraph), 80);
  } catch (e) { toastError('Không mở được sách', e); }
}

function exampleOf(e) {
  if (!e.examples.length) return null;
  return e.examples[(e.reps || 0) % e.examples.length];
}

function paintReview() {
  const p = panel(); if (!p || tab !== 'review') return;
  clear(p);
  const e = rv?.cur;
  if (!e) {
    const n = rv?.reviewed || 0;
    p.append(h('div', { class: 'vc-done', role: 'status' },
      h('h2', null, n ? 'Xong hôm nay' : 'Hôm nay chưa có từ cần ôn'),
      h('p', null, n ? `Bạn đã ôn ${n} lượt.` : 'Các từ mới lưu sẽ đến hạn ôn ngay; từ đã nhớ sẽ quay lại sau vài ngày.'),
      h('div', { class: 'row' },
        h('button', { class: 'btn btn-primary', type: 'button', onclick: () => setTab('list') }, 'Xem danh sách'),
        h('button', { class: 'btn', type: 'button', onclick: goBack }, 'Quay lại'))));
    return;
  }
  const ex = exampleOf(e);
  const left = rv.queue.length + 1;
  const listen = h('button', { class: 'btn btn-icon', type: 'button', title: 'Nghe từ', 'aria-label': 'Nghe từ', onclick: (ev) => { ev.stopPropagation(); speak(listen, e.term, e.lang, ''); } }, icon('headphones', 18));
  const front = h('div', { class: 'vc-front' },
    h('div', { class: 'vc-big' }, h('span', { lang: e.lang }, e.term), listen),
    ex ? h('p', { class: 'vc-sent', lang: e.lang }, ...highlightTerm(ex.sentence, e.term)) : h('p', { class: 'vc-sent vc-none' }, '(chưa có câu ví dụ)'));
  const card = h('div', { class: 'vc-card' + (rv.flipped ? ' flipped' : ''), onclick: (ev) => { if (!rv.flipped && !ev.target.closest('button')) flip(); } }, front);
  if (rv.flipped) {
    const meaning = h('input', { class: 'vc-meaning', type: 'text', placeholder: 'Chưa có nghĩa. Gõ nghĩa rồi Enter', 'aria-label': `Nghĩa của "${e.term}"`, value: e.meaning || '' });
    const saveMeaning = async () => {
      const v = meaning.value.trim();
      if (v === (e.meaning || '').trim()) return;
      try { rv.cur = await api.vocabUpdate({ ...e, meaning: v }); applyEntry(rv.cur); } catch (err) { toastError('Không lưu được nghĩa', err); }
    };
    meaning.addEventListener('change', saveMeaning);
    meaning.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); saveMeaning(); meaning.blur(); } });
    card.append(h('div', { class: 'vc-back' },
      meaning,
      e.detail ? h('div', { class: 'vc-detail' }, e.detail) : null,
      ex?.translation ? h('div', { class: 'vc-trans' }, ex.translation) : null,
      ex ? h('div', { class: 'vc-src' }, h('span', null, `${ex.book_title || 'Sách'} · chương ${ex.chapter + 1}`),
        ex.book_id ? h('button', { class: 'btn btn-sm', type: 'button', onclick: () => openInBook(ex) }, icon('open', 15), 'Mở trong sách') : null) : null));
  }
  p.append(h('div', { class: 'vc-meta', 'aria-live': 'polite' }, `Còn ${left} thẻ`), card);
  if (!rv.flipped) {
    p.append(h('div', { class: 'vc-acts' }, h('button', { class: 'btn btn-primary btn-lg', type: 'button', onclick: flip }, 'Lật thẻ ', h('kbd', null, 'Space'))));
  } else {
    const prev = rv.preview || [10 / 1440, 1, 1, 3];
    const gb = (g, label) => h('button', { class: `btn vc-g vc-g${g}`, id: `vc-g${g}`, type: 'button', onclick: () => gradeCard(g) },
      h('span', null, h('kbd', null, String(g)), ` ${label}`), h('small', null, fmtInterval(prev[g - 1])));
    p.append(h('div', { class: 'vc-acts vc-grades', role: 'group', 'aria-label': 'Bạn nhớ từ này thế nào?' }, gb(1, 'Quên'), gb(2, 'Khó'), gb(3, 'Nhớ'), gb(4, 'Dễ')));
  }
}

// ---------- Danh sách ----------
function dueLabel(e) {
  if (e.suspended) return 'Đã thuộc';
  const d = (dv(e).due - Date.now()) / 864e5;
  return d <= 0 ? 'Đến hạn' : `Ôn sau ${fmtInterval(d)}`;
}

// Hạn ôn dạng số + chuỗi tìm không dấu: tính một lần cho mỗi bản ghi (applyEntry thay object mới nên tự làm mới).
const derived = new WeakMap();
function dv(e) {
  let d = derived.get(e);
  if (!d || d.sig !== `${e.term}|${e.meaning}|${e.detail}|${e.due}`) {
    d = { sig: `${e.term}|${e.meaning}|${e.detail}|${e.due}`, due: new Date(e.due).getTime(), hay: fold(`${e.term} ${e.meaning} ${e.detail}`) };
    derived.set(e, d);
  }
  return d;
}

function filtered() {
  const q = fold(lf.q.trim());
  const now = Date.now();
  let l = vocab.list.filter((e) => {
    if (q && !dv(e).hay.includes(q)) return false;
    if (lf.filter === 'due') return !e.suspended && dv(e).due <= now;
    if (lf.filter === 'done') return e.suspended || e.interval_days >= 21;
    if (lf.filter.startsWith('book:')) return e.examples.some((x) => x.book_id === lf.filter.slice(5));
    return true;
  });
  if (lf.sort === 'az') l = [...l].sort((a, b) => a.term.localeCompare(b.term, 'en', { sensitivity: 'base' }));
  return l;
}

function paintList() {
  const p = panel(); if (!p || tab !== 'list') return;
  clear(p);
  const books = new Map();
  for (const e of vocab.list) for (const x of e.examples) if (x.book_id && !books.has(x.book_id)) books.set(x.book_id, x.book_title || x.book_id);
  const sel = (label, value, opts, on) => {
    const s = h('select', { 'aria-label': label, onchange: (ev) => on(ev.target.value) }, ...opts.map(([v, t]) => h('option', { value: v, selected: v === value }, t)));
    return s;
  };
  const search = h('input', { type: 'search', class: 'vl-search', placeholder: 'Tìm từ hoặc nghĩa (không cần gõ dấu)', 'aria-label': 'Tìm trong sổ từ vựng', value: lf.q,
    oninput: (ev) => { lf.q = ev.target.value; lf.shown = 200; searchRows(); } });
  const menu = h('div', { class: 'menu', hidden: true, role: 'menu' },
    h('button', { role: 'menuitem', type: 'button', onclick: () => doExport('csv') }, 'CSV (mở bằng Excel)'),
    h('button', { role: 'menuitem', type: 'button', onclick: () => doExport('anki') }, 'Anki (.txt)'),
    h('hr'), h('div', { class: 'menu-label' }, 'Anki: mở Anki → File → Import, chọn file .txt'));
  const exBtn = h('button', { class: 'btn', type: 'button' }, icon('download'), 'Xuất ▾');
  const wrap = h('div', { class: 'menu-wrap' }, exBtn, menu);
  const dd = dropdown(exBtn, menu, wrap);
  menu.addEventListener('click', () => dd.close());
  p.append(h('div', { class: 'vl-tools' }, search,
    sel('Lọc', lf.filter, [['all', 'Tất cả'], ['due', 'Đến hạn'], ['done', 'Đã thuộc'], ...[...books].map(([id, t]) => [`book:${id}`, `Sách: ${t}`])], (v) => { lf.filter = v; lf.shown = 200; paintRows(); }),
    sel('Sắp xếp', lf.sort, [['new', 'Mới nhất'], ['az', 'A–Z']], (v) => { lf.sort = v; paintRows(); }),
    wrap),
  h('div', { id: 'vl-rows', class: 'vl-rows' }));
  paintRows();
}

async function doExport(format) {
  try {
    const path = await api.vocabExport(format);
    if (path) toast('Đã lưu file từ vựng.', { kind: 'ok', ms: 8000, action: { label: 'Mở thư mục', run: () => api.revealPath(path).catch(() => {}) } });
  } catch (e) { toastError('Không xuất được từ vựng', e); }
}

const searchRows = debounce(() => paintRows(), 120);

function paintRows() {
  const box = $('#vl-rows'); if (!box) return;
  clear(box);
  const all = filtered();
  if (!all.length) { box.append(h('div', { class: 'empty small' }, 'Không có từ nào khớp.')); return; }
  const shown = all.slice(0, lf.shown);
  box.append(...shown.map(row));
  if (all.length > shown.length) box.append(h('button', { class: 'btn', type: 'button', onclick: () => { lf.shown += 200; paintRows(); } }, `Hiện thêm (${all.length - shown.length} từ nữa)`));
}

function row(e) {
  const ex = e.examples[0];
  const meaning = h('input', { class: 'vl-meaning', type: 'text', placeholder: 'Chưa có nghĩa', 'aria-label': `Nghĩa của "${e.term}"`, value: e.meaning || '' });
  const save = async () => {
    const v = meaning.value.trim();
    if (v === (e.meaning || '').trim()) return;
    try { e = await api.vocabUpdate({ ...e, meaning: v }); applyEntry(e); } catch (err) { toastError('Không lưu được nghĩa', err); meaning.value = e.meaning || ''; }
  };
  meaning.addEventListener('change', save);
  meaning.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); meaning.blur(); } });
  const listen = h('button', { class: 'btn btn-icon btn-ghost', type: 'button', title: 'Nghe từ', 'aria-label': `Nghe "${e.term}"`, onclick: () => speak(listen, e.term, e.lang, '') }, icon('headphones', 16));
  const status = h('span', { class: 'vl-due' + (!e.suspended && dv(e).due <= Date.now() ? ' now' : '') }, dueLabel(e));
  const toggle = h('button', { class: 'btn btn-sm', type: 'button', title: e.suspended ? 'Cho vào lịch ôn lại' : 'Đã thuộc, không ôn nữa', onclick: async () => {
    try { e = await api.vocabUpdate({ ...e, suspended: !e.suspended }); applyEntry(e); paintRows(); } catch (err) { toastError('Không cập nhật được', err); }
  } }, e.suspended ? 'Ôn lại' : 'Đã thuộc');
  const del = h('button', { class: 'btn btn-icon btn-ghost', type: 'button', title: 'Xóa khỏi sổ', 'aria-label': `Xóa "${e.term}"`, onclick: async () => {
    if (!(await confirmBox('Xóa từ này?', `Xóa "${e.term}" khỏi sổ từ vựng? Không hoàn tác được.`, 'Xóa', true))) return;
    try { await api.vocabDelete(e.id); dropEntry(e.id); paintRows(); } catch (err) { toastError('Không xóa được', err); }
  } }, icon('trash', 16));
  return h('article', { class: 'vl-row' + (e.suspended ? ' done' : '') },
    h('div', { class: 'vl-main' },
      h('div', { class: 'vl-term' }, h('b', { lang: e.lang }, e.term), h('span', { class: 'vl-lang' }, langName(e)), status),
      meaning,
      e.detail ? h('div', { class: 'vl-detail' }, e.detail) : null,
      ex ? h('div', { class: 'vl-ex', lang: e.lang }, ...highlightTerm(ex.sentence, e.term), ex.book_title ? h('span', { class: 'vl-book' }, ` — ${ex.book_title}`) : null) : null),
    h('div', { class: 'vl-acts' }, listen, toggle, del));
}

// ---------- phím tắt của màn Từ vựng ----------
let wired = false;
export function setupVocabView() {
  if (wired) return;
  wired = true;
  document.addEventListener('keydown', (e) => {
    if (state.view !== 'vocab' || state.skin || state.panic || e.ctrlKey || e.metaKey || e.altKey) return;
    if (document.querySelector('#modals .modal')) return;
    if (e.key === 'Escape') {
      if (document.querySelector('.menu:not([hidden])')) return;   // Esc đóng menu trước
      if (isTyping(e) && e.target.tagName === 'INPUT' && e.target.type !== 'search') { e.target.blur(); e.preventDefault(); return; }
      e.preventDefault(); goBack(); return;
    }
    if (isTyping(e)) return;
    if (e.key === 'ArrowLeft' && tab !== 'review' && !e.target.closest?.('[role=tablist]')) { e.preventDefault(); goBack(); return; }
    if (tab !== 'review' || !rv?.cur) return;
    if (e.key === ' ' || e.key === 'Enter') {
      if (!rv.flipped && !e.target.closest?.('button:not(.btn-primary)')) { e.preventDefault(); flip(); }
      return;
    }
    if (/^[1-4]$/.test(e.key)) { e.preventDefault(); if (rv.flipped) gradeCard(Number(e.key)); else toast('Hãy lật thẻ trước (Space).', { kind: 'info', ms: 1800 }); }
  }, true);
}
