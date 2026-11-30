// Trình phát sách nói: phát từng đoạn qua tts_speak, tải trước 2 đoạn kế tiếp, tự sang chương sau.
import { api, makeAudio } from './api.js';
import { state, emit, on, chapterOriginal, ttsItem, originalLang, targetLang } from './state.js';
import { h, clear, icon, toast, toastError, errMsg, $ } from './util.js';
import { groupVoices, groupKokoro, systemFor } from './voices.js';
import { installDialog, VOICE_ID, KOKORO_ID, refreshComponents, needComponent } from './components.js';

let offered = false;      // chỉ gợi ý tải giọng một lần mỗi phiên
let offeredKokoro = false;

let open = false;
let playing = false;
let idx = 0;                 // đoạn hiện tại trong chương đang đọc
let cur = null;              // { audio }
let token = 0;               // tăng mỗi khi huỷ/đổi, để bỏ kết quả bất đồng bộ cũ
let rate = 1;
let voiceOverrides = {};     // lang -> id giọng người dùng chọn tạm trong trình phát
let voices = null;
let engine = { installed: true, running: true, starting: false, kokoroInstalled: true, kokoroRunning: true };  // trạng thái VieNeu / Kokoro cho trình phát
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

/** Ngôn ngữ đang được đọc theo chế độ xem: gốc → ngôn ngữ sách; dịch → ngôn ngữ đích; song ngữ → cả hai. */
function playerLangs() {
  const o = originalLang(); const t = targetLang();
  if (state.mode === 'original') return [o];
  if (state.mode === 'translated') return [t];
  return o === t ? [o] : [o, t];
}
const isRunning = (lang) => (lang === 'en' ? engine.kokoroRunning : engine.running);

/** Hộp thoại gợi ý tải thành phần giọng đúng lúc; trả true nếu đã tải xong (hoặc đã đổi sang giọng hệ thống). */
async function offerComponent(id, lang) {
  const isK = id === KOKORO_ID;
  const r = await installDialog(id, {
    intro: isK
      ? 'Để đọc sách tiếng Anh, BookUp cần tải giọng Kokoro (~190 MB). Chỉ tải một lần, sau đó nghe được cả khi không có mạng.'
      : 'Để đọc sách thành tiếng Việt, BookUp cần tải giọng đọc (gói chạy và mô hình, tổng cộng vài trăm MB). Chỉ tải một lần, sau đó nghe được cả khi không có mạng.',
    okLabel: isK ? 'Tải giọng tiếng Anh (190 MB)' : 'Tải ngay',
    altLabel: 'Dùng giọng hệ thống',
  });
  if (r === 'done') { await refreshComponents(); await loadVoices(true); return true; }
  if (r === 'alt') {
    const sys = systemFor(voices?.system, lang)[0];
    if (sys && state.settings) {
      state.settings.tts_voices = { ...(state.settings.tts_voices || {}), [lang]: sys.name };
      try { await api.saveSettings(state.settings); } catch { /* bỏ qua */ }
      cache.clear(); paint(); return true;
    }
    toast('Máy chưa có giọng hệ thống cho ngôn ngữ này.', { kind: 'error' });
  }
  return false;
}

/** Khởi động giọng đọc ngay khi mở trình phát để đoạn đầu không phải chờ nạp mô hình; gợi ý tải đúng lúc. */
async function warmUp() {
  if (state.settings?.tts_engine === 'windows') return;
  const langs = playerLangs();
  try {
    const st = await api.vieneuStatus();
    engine.installed = st.installed; engine.running = st.running;
    engine.kokoroInstalled = !!st.kokoro?.installed; engine.kokoroRunning = !!st.kokoro?.running;
    const usesKokoro = String(state.settings?.tts_voices?.en || '').startsWith('kokoro:');
    if (langs.includes('en') && usesKokoro && !engine.kokoroInstalled && st.mode !== 'external' && !offeredKokoro) {
      offeredKokoro = true;
      if (await offerComponent(KOKORO_ID, 'en')) return warmUp();
    }
    if (!langs.includes('vi')) { paint(); return; }
    if (!st.installed && st.mode !== 'external' && !offered) {
      offered = true;
      if (await offerComponent(VOICE_ID, 'vi')) return warmUp();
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
  try { voices = await api.ttsVoices(); paint(); } catch (e) { toastError('Không tải được danh sách giọng', e); voices = voices || { vieneu: [], kokoro: [], system: [] }; }
}

// ---------- phát ----------
function keyFor(ch, i, voice, lang, text) { return `${ch}|${i}|${voice}|${lang}|${text.length}|${text.slice(0, 24)}`; }

function fetchAudio(ch, i) {
  const it = ttsItem(ch, i);
  if (!it.text) return null;
  const voice = voiceOverrides[it.lang] || it.voice;
  const k = keyFor(ch, i, voice, it.lang, it.text);
  if (!cache.has(k)) {
    const p = api.ttsSpeak(it.text, voice, it.lang).then(makeAudio);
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
    const lang = ttsItem(ch, idx).lang;
    if (pending && !isRunning(lang) && state.settings?.tts_engine !== 'windows') { engine.starting = true; paint(); }
    let audio;
    try { audio = await pending; } finally { if (engine.starting) { engine.starting = false; if (lang === 'en') engine.kokoroRunning = true; else engine.running = true; paint(); } }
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
    const need = needComponent(e);
    if (need) {
      engine.starting = false;
      if (await offerComponent(need.id, need.id === KOKORO_ID ? 'en' : 'vi')) return playIndex(i);
      return;
    }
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
  // Ô chọn giọng: chỉ giọng của ngôn ngữ đang đọc; song ngữ hiện hai ô (gốc / dịch).
  const voiceSel = (lang) => {
    const cur = voiceOverrides[lang] || '';
    const sysList = systemFor(voices?.system, lang);
    const groups = !voices ? []
      : lang === 'vi' ? groupVoices(voices.vieneu).map((g) => ({ label: `VieNeu · ${g.label}`, voices: g.voices }))
        : lang === 'en' ? groupKokoro(voices.kokoro).map((g) => ({ label: `Kokoro · ${g.label}`, voices: g.voices }))
          : [];
    return h('select', { 'aria-label': `Giọng đọc (${lang})`, title: `Giọng đọc tiếng ${lang === 'vi' ? 'Việt' : lang === 'en' ? 'Anh' : lang}`,
      onchange: (e) => { voiceOverrides[lang] = e.target.value; cache.clear(); if (playing) playIndex(idx); } },
    h('option', { value: '' }, `Giọng mặc định (${lang})`),
    ...groups.map((g) => h('optgroup', { label: g.label }, g.voices.map((v) => h('option', { value: v.id, selected: v.id === cur }, v.label)))),
    ...(sysList.length ? [h('optgroup', { label: 'Giọng hệ thống' }, sysList.map((v) => h('option', { value: v.name, selected: v.name === cur }, `${v.name} (${v.lang})`)))] : []));
  };
  const sels = playerLangs().map(voiceSel);
  const spd = h('select', { 'aria-label': 'Tốc độ', onchange: (e) => { rate = Number(e.target.value); if (cur?.audio) cur.audio.playbackRate = rate; } },
    RATES.map((r) => h('option', { value: r, selected: r === rate }, `${r}×`)));
  const ab = abJob
    ? h('div', { class: 'ab' }, h('span', { class: 'spinner' }), h('span', null, abJob.message),
      h('button', { class: 'btn btn-sm', onclick: () => api.cancelAudiobook().catch((e) => toastError('Không hủy được', e)) }, 'Hủy'))
    : h('button', { class: 'btn btn-sm', title: 'Tạo file MP3 cho từng chương, đọc bằng giọng đã chọn trong Cài đặt › Sách nói (song ngữ: đoạn nào giọng đó)', onclick: exportMp3 }, icon('download', 15), 'Xuất sách nói');

  clear(hostEl).append(h('div', { class: 'player', role: 'region', 'aria-label': 'Trình phát sách nói' },
    h('div', { class: 'tool-group' },
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Đoạn trước', 'aria-label': 'Đoạn trước', onclick: prev }, icon('prev')),
      h('button', { class: 'play', title: playing ? 'Tạm dừng (Space)' : 'Phát (Space)', 'aria-label': playing ? 'Tạm dừng' : 'Phát', onclick: playPause }, icon(playing ? 'pause' : 'play', 20)),
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Đoạn sau', 'aria-label': 'Đoạn sau', onclick: skipNext }, icon('skip'))),
    h('div', { class: 'now' }, h('b', null, it.text ? it.text.slice(0, 90) : '—'),
      h('small', null, engine.starting
        ? h('span', null, h('span', { class: 'spinner' }), ' Đang khởi động giọng đọc… (lần đầu có thể mất vài chục giây)')
        : `Chương ${state.chapter + 1} · đoạn ${Math.min(idx + 1, len)}/${len} · ${it.translated ? 'bản dịch' : 'bản gốc'}${it.lang === 'vi' && !engine.installed && state.settings?.tts_engine !== 'windows' ? ' · chưa cài VieNeu (đang dùng giọng Windows)' : ''}${it.lang === 'en' && !engine.kokoroInstalled && state.settings?.tts_engine !== 'windows' ? ' · chưa tải giọng tiếng Anh' : ''}`)),
    ...sels, spd, ab,
    h('button', { class: 'btn btn-icon btn-ghost', title: 'Đóng trình phát', 'aria-label': 'Đóng trình phát', onclick: closePlayer }, icon('x'))));
}

async function exportMp3() {
  if (!state.book) return;
  const mode = state.mode; // original | translated | bilingual
  try {
    const dir = await api.exportAudiobook(state.book.id, mode, undefined, targetLang());
    if (dir) { abJob = { chapter: 0, total: state.book.chapters.length, message: 'Đang bắt đầu…' }; paint(); }
  } catch (e) { toastError('Không xuất được sách nói', e); }
}

export function setupPlayerEvents() {
  api.onAudiobookProgress((p) => { abJob = { chapter: p.chapter, total: p.total, message: p.message }; paint(); });
  api.onAudiobookDone((d) => {
    abJob = null; paint();
    if (d.ok) toast('Đã xuất sách nói xong.', { kind: 'ok', action: d.path ? { label: 'Mở thư mục', run: () => api.revealPath(d.path).catch((e) => toastError('Không mở được thư mục', e)) } : null });
    else toastError('Việc xuất sách nói đã dừng', d.error || 'Không rõ lỗi');
  });
}
