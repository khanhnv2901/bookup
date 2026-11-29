// Trình phát sách nói: phát từng đoạn qua tts_speak, tải trước 2 đoạn kế tiếp, tự sang chương sau.
import { api, makeAudio } from './api.js';
import { state, emit, on, chapterOriginal, ttsItem } from './state.js';
import { h, clear, icon, toast, toastError, errMsg, $ } from './util.js';
import { groupVoices } from './voices.js';
import { installDialog, VOICE_ID, refreshComponents } from './components.js';

let offered = false;      // chỉ gợi ý tải giọng một lần mỗi phiên

let open = false;
let playing = false;
let idx = 0;                 // đoạn hiện tại trong chương đang đọc
let cur = null;              // { audio }
let token = 0;               // tăng mỗi khi huỷ/đổi, để bỏ kết quả bất đồng bộ cũ
let rate = 1;
let voiceOverride = '';
let voices = null;
let engine = { installed: true, running: true, starting: false };  // trạng thái VieNeu cho trình phát
let cache = new Map();       // key -> Promise<audio>
let abJob = null;            // { chapter, total, message }

export const isPlayerOpen = () => open;
export const isPlaying = () => playing;

export function togglePlayer() {
  open = !open;
  if (open) { idx = Math.max(0, state.activePara); rate = rateFromSettings(); loadVoices(); warmUp(); }
  paint();
}

// Tốc độ trong Cài đặt (% -50..100) → hệ số phát gần nhất trong danh sách 0.75×–2×.
const RATES = [0.75, 1, 1.25, 1.5, 1.75, 2];
function rateFromSettings() {
  const want = 1 + (state.settings?.tts_rate || 0) / 100;
  return RATES.reduce((a, b) => (Math.abs(b - want) < Math.abs(a - want) ? b : a), 1);
}

/** Khởi động giọng đọc VieNeu ngay khi mở trình phát để đoạn đầu không phải chờ nạp mô hình. */
async function warmUp() {
  if (state.settings?.tts_engine === 'windows') return;
  try {
    const st = await api.vieneuStatus();
    engine.installed = st.installed; engine.running = st.running;
    if (!st.installed && st.mode !== 'external' && !offered) {
      offered = true;
      const r = await installDialog(VOICE_ID, {
        intro: 'Để đọc sách thành tiếng Việt, BookUp cần tải giọng đọc (gói chạy và mô hình, tổng cộng vài trăm MB). Chỉ tải một lần, sau đó nghe được cả khi không có mạng.',
        altLabel: 'Dùng giọng hệ thống',
      });
      if (r === 'done') { await refreshComponents(); loadVoices(true); return warmUp(); }
      if (r === 'alt') { state.settings.tts_engine = 'windows'; try { await api.saveSettings(state.settings); } catch { /* bỏ qua */ } paint(); return; }
    }
    if (st.installed && !st.running && !engine.starting) {
      engine.starting = true; paint();
      try { await api.vieneuStart(); engine.running = true; loadVoices(true); }
      catch (e) { toastError('Không khởi động được giọng đọc', e); }
      finally { engine.starting = false; paint(); }
    } else paint();
  } catch { /* bỏ qua: tts_speak sẽ tự báo lỗi nếu có */ }
}
export function closePlayer() { open = false; stopPlayback(); paint(); }

async function loadVoices(force = false) {
  if (voices && !force) return;
  try { voices = await api.ttsVoices(); paint(); } catch (e) { toastError('Không tải được danh sách giọng', e); voices = voices || { vieneu: [], system: [] }; }
}

// ---------- phát ----------
function keyFor(ch, i, voice, text) { return `${ch}|${i}|${voice}|${text.length}|${text.slice(0, 24)}`; }

function fetchAudio(ch, i) {
  const it = ttsItem(ch, i);
  if (!it.text) return null;
  const voice = voiceOverride || it.voice;
  const k = keyFor(ch, i, voice, it.text);
  if (!cache.has(k)) {
    const p = api.ttsSpeak(it.text, voice).then(makeAudio);
    p.catch(() => cache.delete(k));
    cache.set(k, p);
    if (cache.size > 8) cache.delete(cache.keys().next().value);
  }
  return cache.get(k);
}

function preload(ch, i) {
  for (let n = 1; n <= 2; n++) {
    let c = ch; let j = i + n;
    const len = chapterOriginal(c).length;
    if (j >= len) { c = ch + 1; j = j - len; if (!state.book?.chapters[c]) return; }
    try { fetchAudio(c, j)?.catch(() => {}); } catch { /* bỏ qua */ }
  }
}

async function playIndex(i) {
  const my = ++token;
  haltAudio();
  const ch = state.chapter;
  const paras = chapterOriginal(ch);
  if (!paras.length) return;
  idx = Math.max(0, Math.min(paras.length - 1, i));
  playing = true;
  state.activePara = idx;
  emit('active-para', { index: idx });
  paint();
  try {
    // Lần đầu có thể phải khởi động sidecar (nạp mô hình ~20–60 giây): báo rõ thay vì im lặng.
    const pending = fetchAudio(ch, idx);
    if (pending && !engine.running && state.settings?.tts_engine !== 'windows') { engine.starting = true; paint(); }
    let audio;
    try { audio = await pending; } finally { if (engine.starting) { engine.starting = false; engine.running = true; paint(); } }
    if (my !== token) return;
    cur = { audio };
    audio.playbackRate = rate;
    audio.onended = () => { if (my === token) next(true); };
    audio.onerror = () => { if (my === token) { playing = false; paint(); toast('Không phát được đoạn này.', { kind: 'error' }); } };
    preload(ch, idx);
    await audio.play();
  } catch (e) {
    if (my !== token) return;
    playing = false; paint();
    toastError('Sách nói gặp lỗi', e);
  }
}

function haltAudio() {
  if (cur?.audio) {
    const a = cur.audio;
    a.onended = null; a.onerror = null;
    try { a.pause(); a.stop?.(); } catch { /* bỏ qua */ }
    if (a._url) URL.revokeObjectURL(a._url);
  }
  cur = null;
}

export function stopPlayback() {
  token++; haltAudio(); playing = false; paint();
}

export function pausePlayback() {
  if (!playing) return;
  playing = false;
  try { cur?.audio?.pause(); } catch { /* bỏ qua */ }
  paint();
}

export function playPause() {
  if (!state.book) return;
  if (playing) { pausePlayback(); return; }
  if (cur?.audio && state.activePara === idx) {
    playing = true; paint();
    Promise.resolve(cur.audio.play()).catch((e) => { playing = false; paint(); toastError('Sách nói gặp lỗi', e); });
  } else {
    playIndex(idx >= 0 ? idx : 0);
  }
}

async function next(auto = false) {
  const len = chapterOriginal(state.chapter).length;
  if (idx + 1 < len) { playIndex(idx + 1); return; }
  const { goChapter } = await import('./reader.js');
  if (state.chapter + 1 < state.book.chapters.length) {
    await goChapter(state.chapter + 1, { fromPlayer: true });
    idx = 0;
    if (auto || playing) playIndex(0);
  } else { stopPlayback(); toast('Đã đọc hết sách.', { kind: 'ok' }); }
}
function prev() {
  if (idx > 0) playIndex(idx - 1);
  else if (state.chapter > 0) {
    import('./reader.js').then(async ({ goChapter }) => {
      await goChapter(state.chapter - 1, { fromPlayer: true });
      playIndex(chapterOriginal(state.chapter).length - 1);
    });
  }
}
export const skipNext = () => next(false);
export const skipPrev = prev;

// Điều hướng chương bằng tay khi đang nghe → dừng, đặt lại đoạn
on('chapter-changed', (d) => {
  if (d.fromPlayer) return;
  token++; haltAudio(); playing = false; idx = d.paragraph || 0; state.activePara = -1; paint();
});
on('mode-changed', () => { cache.clear(); if (playing) playIndex(idx); });
on('translation-updated', () => cache.clear());

// ---------- giao diện ----------
export function paint() {
  const hostEl = $('#player-host');
  if (!hostEl) return;
  if (!open || state.view === 'library') { clear(hostEl); return; }
  const len = chapterOriginal(state.chapter).length;
  const it = state.book ? ttsItem(state.chapter, Math.min(idx, Math.max(0, len - 1))) : { text: '', voice: '' };
  const groups = voices ? groupVoices(voices.vieneu) : [];
  const sel = h('select', { 'aria-label': 'Giọng đọc', onchange: (e) => { voiceOverride = e.target.value; cache.clear(); if (playing) playIndex(idx); } },
    h('option', { value: '' }, 'Giọng theo chế độ xem'),
    ...(voices ? [
      ...groups.map((g) => h('optgroup', { label: `VieNeu · ${g.label}` }, g.voices.map((v) => h('option', { value: v.id, selected: v.id === voiceOverride }, v.label)))),
      ...(voices.system.length ? [h('optgroup', { label: 'Giọng Windows' }, voices.system.map((v) => h('option', { value: v.name, selected: v.name === voiceOverride }, `${v.name} (${v.lang})`)))] : []),
    ] : []));
  const spd = h('select', { 'aria-label': 'Tốc độ', onchange: (e) => { rate = Number(e.target.value); if (cur?.audio) cur.audio.playbackRate = rate; } },
    RATES.map((r) => h('option', { value: r, selected: r === rate }, `${r}×`)));
  const ab = abJob
    ? h('div', { class: 'ab' }, h('span', { class: 'spinner' }), h('span', null, abJob.message),
      h('button', { class: 'btn btn-sm', onclick: () => api.cancelAudiobook().catch((e) => toastError('Không hủy được', e)) }, 'Hủy'))
    : h('button', { class: 'btn btn-sm', title: 'Tạo file âm thanh cho từng chương (MP3; WAV với giọng Windows)', onclick: exportMp3 }, icon('download', 15), 'Xuất sách nói');

  clear(hostEl).append(h('div', { class: 'player', role: 'region', 'aria-label': 'Trình phát sách nói' },
    h('div', { class: 'tool-group' },
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Đoạn trước', 'aria-label': 'Đoạn trước', onclick: prev }, icon('prev')),
      h('button', { class: 'play', title: playing ? 'Tạm dừng (Space)' : 'Phát (Space)', 'aria-label': playing ? 'Tạm dừng' : 'Phát', onclick: playPause }, icon(playing ? 'pause' : 'play', 20)),
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Đoạn sau', 'aria-label': 'Đoạn sau', onclick: skipNext }, icon('skip'))),
    h('div', { class: 'now' }, h('b', null, it.text ? it.text.slice(0, 90) : '—'),
      h('small', null, engine.starting
        ? h('span', null, h('span', { class: 'spinner' }), ' Đang khởi động giọng đọc… (lần đầu có thể mất vài chục giây)')
        : `Chương ${state.chapter + 1} · đoạn ${Math.min(idx + 1, len)}/${len} · ${it.translated ? 'bản dịch' : 'bản gốc'}${!engine.installed && state.settings?.tts_engine !== 'windows' ? ' · chưa cài VieNeu (đang dùng giọng Windows)' : ''}`)),
    sel, spd, ab,
    h('button', { class: 'btn btn-icon btn-ghost', title: 'Đóng trình phát', 'aria-label': 'Đóng trình phát', onclick: closePlayer }, icon('x'))));
}

async function exportMp3() {
  if (!state.book) return;
  const mode = state.mode === 'original' ? 'original' : 'translated';
  try {
    const dir = await api.exportAudiobook(state.book.id, mode, voiceOverride || undefined);
    if (dir) { abJob = { chapter: 0, total: state.book.chapters.length, message: 'Đang bắt đầu…' }; paint(); }
  } catch (e) { toastError('Không xuất được sách nói', e); }
}

export function setupPlayerEvents() {
  api.onAudiobookProgress((p) => { abJob = { chapter: p.chapter, total: p.total, message: p.message }; paint(); });
  api.onAudiobookDone((d) => {
    abJob = null; paint();
    if (d.ok) toast('Đã xuất sách nói xong.', { kind: 'ok', action: d.path ? { label: 'Mở thư mục', run: () => api.revealPath(d.path).catch((e) => toastError('Không mở được thư mục', e)) } : null });
    else toast(d.error || 'Việc xuất sách nói đã dừng.', { kind: 'error' });
  });
}
