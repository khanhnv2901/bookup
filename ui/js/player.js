// Trình phát sách nói kiểu trình phát nhạc: phát từng đoạn qua tts_speak, tải trước 2 đoạn kế tiếp, tự sang chương sau.
// Thanh tiến độ tính trên cả chương (mỗi đoạn là một khúc); đoạn nào đã sinh audio thì dùng thời lượng thật.
import { api, makeAudio } from './api.js';
import { state, emit, on, chapterOriginal, chapterTitle, ttsItem, originalLang, targetLang } from './state.js';
import { h, clear, icon, toast, toastError, store, hash, $ } from './util.js';
import { groupVoices, groupKokoro, systemFor } from './voices.js';
import { installDialog, VOICE_ID, KOKORO_ID, refreshComponents, needComponent } from './components.js';

let offered = false;      // chỉ gợi ý tải giọng một lần mỗi phiên
let offeredKokoro = false;

function clamp01(v) { return Math.max(0, Math.min(1, Number(v) || 0)); }

let open = false;
let playing = false;
let idx = 0;                 // đoạn hiện tại trong chương đang đọc
let cur = null;              // { audio }
let token = 0;               // tăng mỗi khi huỷ/đổi, để bỏ kết quả bất đồng bộ cũ
let rate = 1;
let side = null;             // 'orig' | 'trans' | null: song ngữ, bấm tai nghe ở khối nào thì đọc tiếp các đoạn sau theo khối đó
let voiceOverrides = {};     // lang -> id giọng người dùng chọn tạm trong trình phát
let voices = null;
let engine = { installed: true, running: true, starting: false, kokoroInstalled: true, kokoroRunning: true };  // trạng thái VieNeu / Kokoro cho trình phát
let cache = new Map();       // key -> Promise<audio>
let durs = new Map();        // key -> thời lượng thật (giây, theo thời gian của audio ở tốc độ 1×)
let abJob = null;            // { chapter, total, message }
let volume = clamp01(store.get('volume', 1));
let muted = !!store.get('muted', false);
let sleep = null;            // { mode: 'min'|'chapter', endAt?: ms, timer?: id }
let pop = null;              // popover đang mở: 'list' | 'sleep' | 'more' | null
let dragging = false;        // đang kéo thanh tiến độ
let tl = null;               // timeline của chương (xoá khi dữ liệu đổi)
let ticker = null;

const CPS = 15;              // ước tính: ~15 ký tự/giây ở tốc độ 1×
const SEEK_STEP = 10;        // giây

export const isPlayerOpen = () => open;
export const isPlaying = () => playing;

/** Trạng thái cho nút tai nghe trên từng đoạn: đoạn nào đang là "bài hiện tại", đang phát hay tạm dừng. */
export function listenState() {
  if (!open) return { active: false, playing: false, chapter: -1, index: -1, side: null };
  const it = state.book ? ttsItem(state.chapter, idx, side) : null;
  return { active: !!(cur || playing), playing, chapter: state.chapter, index: idx, side: it?.translated ? 'trans' : 'orig' };
}
const announce = () => emit('player-state', listenState());

export function openPlayer() {
  if (open) return;
  open = true;
  idx = Math.max(0, state.activePara >= 0 ? state.activePara : state.visiblePara || 0); rate = store.get('rate', null) || rateFromSettings(); tl = null; loadVoices(); warmUp();
  paint();
}
export function togglePlayer() {
  if (open) closePlayer(); else openPlayer();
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
// Cùng lúc có thể có hai nơi cần cùng một thành phần (khởi động giọng + phát đoạn): dùng chung một hộp hỏi, tránh hiện hai hộp xếp chồng.
const offers = new Map();
function offerComponent(id, lang) {
  if (!offers.has(id)) offers.set(id, offerComponentOnce(id, lang).finally(() => offers.delete(id)));
  return offers.get(id);
}
async function offerComponentOnce(id, lang) {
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
      clearCache(); paint(); return true;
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
export function closePlayer() { open = false; pop = null; cancelSleep(); stopTicker(); stopPlayback(); paint(); announce(); }

async function loadVoices(force = false) {
  if (voices && !force) return;
  try { voices = await api.ttsVoices(); paint(); } catch (e) { toastError('Không tải được danh sách giọng', e); voices = voices || { vieneu: [], kokoro: [], system: [] }; }
}

// ---------- cache audio + thời lượng ----------
function keyFor(ch, i, voice, lang, text) { return `${ch}|${i}|${voice}|${lang}|${text.length}|${hash(text)}`; }   // hash cả đoạn: sửa chữ (cùng độ dài) không được dùng nhầm audio cũ
const voiceOf = (it) => voiceOverrides[it.lang] || it.voice;

function disposeAudio(p) {
  p.then((a) => { if (a !== cur?.audio && a._url) { URL.revokeObjectURL(a._url); a._url = null; } }).catch(() => {});
}
function clearCache() { cache.forEach(disposeAudio); cache.clear(); tl = null; }

function fetchAudio(ch, i) {
  const it = ttsItem(ch, i, side);
  if (!it.text) return null;
  const voice = voiceOf(it);
  const k = keyFor(ch, i, voice, it.lang, it.text);
  if (!cache.has(k)) {
    const p = api.ttsSpeak(it.text, voice, it.lang).then((r) => makeAudio(r, true)).then((a) => {
      a._k = k;
      const rec = () => { if (Number.isFinite(a.duration) && a.duration > 0 && durs.get(k) !== a.duration) { durs.set(k, a.duration); tl = null; } };
      rec(); a.addEventListener?.('loadedmetadata', rec); a.addEventListener?.('durationchange', rec);
      return a;
    });
    p.catch(() => cache.delete(k));
    cache.set(k, p);
    if (cache.size > 8) { const old = cache.keys().next().value; disposeAudio(cache.get(old)); cache.delete(old); }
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

// ---------- timeline của chương ----------
/** Thời lượng từng đoạn (giây, theo thời gian thực ở tốc độ hiện tại) + vị trí bắt đầu; known[i] = đã có thời lượng thật. */
function timeline() {
  if (tl && tl.rate === rate && tl.ch === state.chapter) return tl;
  const ch = state.chapter; const n = chapterOriginal(ch).length;
  const starts = []; const lens = []; const known = [];
  let t = 0; let exact = true;
  for (let i = 0; i < n; i++) {
    const it = ttsItem(ch, i, side);
    let d = 0; let kn = true;
    if (it.text) {
      const real = durs.get(keyFor(ch, i, voiceOf(it), it.lang, it.text));
      if (real) d = real; else { d = Math.max(1.5, it.text.length / CPS); kn = false; }
    }
    d /= rate;
    starts.push(t); lens.push(d); known.push(kn); t += d; if (!kn) exact = false;
  }
  tl = { ch, rate, starts, lens, known, total: t, exact, sig: `${n}|${rate}|${Math.round(t)}` };
  return tl;
}
const audioTime = () => { try { const t = cur?.audio?.currentTime; return Number.isFinite(t) ? t : 0; } catch { return 0; } };
/** Vị trí hiện tại trên cả chương (giây). */
function elapsed() { const T = timeline(); return (T.starts[idx] || 0) + audioTime() / rate; }

function fmt(sec) {
  sec = Math.max(0, Math.round(sec));
  const m = Math.floor(sec / 60); const s = sec % 60;
  return m >= 60 ? `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`;
}

function invalidate() { tl = null; }

// ---------- phát ----------
async function playIndex(i, opts = {}) {
  const my = ++token;
  haltAudio();
  const ch = state.chapter;
  const paras = chapterOriginal(ch);
  if (!paras.length) return;
  idx = Math.max(0, Math.min(paras.length - 1, i));
  playing = true;
  state.activePara = idx;
  emit('active-para', { index: idx, user: !opts.auto });
  paint();
  try {
    // Lần đầu có thể phải khởi động sidecar (nạp mô hình ~20–60 giây): báo rõ thay vì im lặng.
    const pending = fetchAudio(ch, idx);
    const lang = ttsItem(ch, idx, side).lang;
    if (pending && !isRunning(lang) && state.settings?.tts_engine !== 'windows') { engine.starting = true; paint(); }
    let audio;
    try { audio = await pending; } finally { if (engine.starting) { engine.starting = false; if (lang === 'en') engine.kokoroRunning = true; else engine.running = true; paint(); } }
    if (my !== token) return;
    if (!audio) { // đoạn rỗng: bỏ qua
      if (opts.auto || playing) { cur = null; return next(true); }
      return;
    }
    cur = { audio };
    audio.playbackRate = rate;
    audio.volume = muted ? 0 : volume;
    try { audio.currentTime = opts.offset > 0 ? opts.offset : 0; } catch { /* chưa nạp metadata: bỏ qua */ }
    audio.onended = () => { if (my === token) next(true); };
    audio.onerror = () => { if (my === token) { playing = false; paint(); toast('Không phát được đoạn này.', { kind: 'error' }); } };
    preload(ch, idx);
    await audio.play();
    if (my === token) { announce(); syncMedia(); }
  } catch (e) {
    if (my !== token) return;
    playing = false; paint();
    const need = needComponent(e);
    if (need) {
      engine.starting = false;
      if (await offerComponent(need.id, need.id === KOKORO_ID ? 'en' : 'vi')) return playIndex(i, opts);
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
    if (a._url && !cache.has(a._k)) { URL.revokeObjectURL(a._url); a._url = null; }
  }
  cur = null;
}

export function stopPlayback() {
  token++; haltAudio(); playing = false; paint(); announce();
}

export function pausePlayback() {
  if (!playing) return;
  playing = false;
  try { cur?.audio?.pause(); } catch { /* bỏ qua */ }
  paint(); announce(); syncMedia();
}

export function playPause() {
  if (!state.book) return;
  if (playing) { pausePlayback(); return; }
  if (cur?.audio && state.activePara === idx) {
    playing = true; paint(); announce();
    Promise.resolve(cur.audio.play()).catch((e) => { playing = false; paint(); announce(); toastError('Sách nói gặp lỗi', e); });
    syncMedia();
  } else {
    playIndex(idx >= 0 ? idx : 0);
  }
}

/** Bấm biểu tượng tai nghe ở một đoạn trong trang: mở trình phát, phát từ đoạn đó (hoặc tạm dừng/tiếp tục nếu đang là đoạn này). */
export function listenParagraph(i, wantSide = null) {
  if (!state.book) return;
  const sd = state.mode === 'bilingual' ? wantSide : null;
  const ls = listenState();
  if (ls.active && ls.chapter === state.chapter && ls.index === i && (state.mode !== 'bilingual' || ls.side === sd)) { playPause(); return; }
  if (!open) openPlayer();
  if (sd !== side) { side = sd; invalidate(); }
  playIndex(i);
}

async function next(auto = false) {
  const len = chapterOriginal(state.chapter).length;
  if (idx + 1 < len) { playIndex(idx + 1, { auto }); return; }
  if (auto && sleep?.mode === 'chapter') { stopPlayback(); cancelSleep(); toast('Hết chương — đã dừng theo hẹn giờ.', { kind: 'ok' }); paint(); return; }
  const { goChapter } = await import('./reader.js');
  if (state.chapter + 1 < state.book.chapters.length) {
    await goChapter(state.chapter + 1, { fromPlayer: true });
    idx = 0; tl = null;
    if (auto || playing) playIndex(0, { auto });
  } else { stopPlayback(); toast('Đã đọc hết sách.', { kind: 'ok' }); }
}
function prev() {
  // Như trình phát nhạc: đã nghe quá vài giây thì về đầu đoạn, bấm lần nữa mới lùi đoạn trước.
  if (audioTime() > 3 && cur?.audio) { try { cur.audio.currentTime = 0; } catch { /* bỏ qua */ } tick(); return; }
  if (idx > 0) playIndex(idx - 1);
  else if (state.chapter > 0) {
    import('./reader.js').then(async ({ goChapter }) => {
      await goChapter(state.chapter - 1, { fromPlayer: true });
      tl = null;
      playIndex(chapterOriginal(state.chapter).length - 1);
    });
  }
}
export const skipNext = () => next(false);
export const skipPrev = prev;

/** Nhảy tới vị trí `t` giây trên cả chương; tới đúng chỗ trong đoạn nếu đã có thời lượng thật của đoạn đó. */
export function seekTo(t) {
  if (!state.book) return;
  const T = timeline();
  if (!T.starts.length) return;
  t = Math.max(0, Math.min(T.total - 0.01, t));
  let i = 0;
  while (i + 1 < T.starts.length && T.starts[i + 1] <= t) i++;
  const off = T.known[i] ? (t - T.starts[i]) * rate : 0;   // giây theo thời gian của audio
  if (cur?.audio && i === idx) {
    if (T.known[i] || off === 0) { try { cur.audio.currentTime = off; } catch { /* bỏ qua */ } tick(); return; }
  }
  playIndex(i, { offset: off });
}

/** Lùi/tới `sec` giây trên cả chương (qua mép chương thì sang chương kế/trước). */
export function seekBy(sec) {
  if (!state.book) return;
  const T = timeline();
  const t = elapsed() + sec;
  if (t < 0) { if (state.chapter > 0 && elapsed() < 1) prev(); else seekTo(0); return; }
  if (t >= T.total) { next(false); return; }
  seekTo(t);
}

// Điều hướng chương bằng tay khi đang nghe → dừng, đặt lại đoạn
on('chapter-changed', (d) => {
  tl = null;
  if (d.fromPlayer) return;
  token++; haltAudio(); playing = false; idx = d.paragraph || 0; state.activePara = -1; side = null; paint(); announce();
});
on('mode-changed', () => { clearCache(); side = null; if (playing) playIndex(idx); else paint(); });
on('translation-updated', () => { invalidate(); tick(); });   // khoá cache có cả nội dung đoạn nên không cần xoá (dịch cả sách bắn sự kiện này liên tục)

// ---------- hẹn giờ tắt ----------
function cancelSleep() { if (sleep?.timer) clearTimeout(sleep.timer); sleep = null; }
function setSleep(mode, minutes) {
  cancelSleep();
  if (mode === 'min') {
    sleep = { mode, endAt: Date.now() + minutes * 60000 };
    sleep.timer = setTimeout(() => { sleep = null; pausePlayback(); toast('Đã dừng theo hẹn giờ.', { kind: 'ok' }); paint(); }, minutes * 60000);
  } else if (mode === 'chapter') sleep = { mode };
  pop = null; paint();
}
function sleepLabel() {
  if (!sleep) return '';
  return sleep.mode === 'chapter' ? 'hết chương' : `${Math.max(1, Math.ceil((sleep.endAt - Date.now()) / 60000))}′`;
}

// ---------- Media Session (phím media của hệ điều hành) ----------
const MS = typeof navigator !== 'undefined' && 'mediaSession' in navigator ? navigator.mediaSession : null;
function setupMedia() {
  if (!MS) return;
  const set = (a, fn) => { try { MS.setActionHandler(a, fn); } catch { /* WebView không hỗ trợ hành động này */ } };
  set('play', () => { if (!playing) playPause(); });
  set('pause', () => pausePlayback());
  set('previoustrack', () => prev());
  set('nexttrack', () => skipNext());
  set('seekbackward', () => seekBy(-SEEK_STEP));
  set('seekforward', () => seekBy(SEEK_STEP));
  set('seekto', (d) => { if (d && Number.isFinite(d.seekTime)) seekTo(d.seekTime); });
}
let lastMeta = '';
function syncMedia() {
  if (!MS || !open || !state.book) return;
  try {
    // Ngụy trang đang bật: lớp phủ của hệ điều hành chỉ được thấy tiêu đề cửa sổ giả, không lộ tên sách.
    const disguised = !!state.skin;
    const title = disguised ? document.title : chapterTitle(state.chapter, state.mode === 'original' ? 'original' : 'translated');
    const meta = disguised ? `${title}||` : `${title}|${state.book.author || ''}|${state.book.title}`;
    if (meta !== lastMeta && typeof MediaMetadata !== 'undefined') {
      lastMeta = meta;
      MS.metadata = new MediaMetadata(disguised ? { title } : { title, artist: state.book.author || '', album: state.book.title });
    }
    MS.playbackState = playing ? 'playing' : (cur ? 'paused' : 'none');
    const T = timeline();
    const pos = Math.min(T.total, elapsed());
    if (T.total > 0 && MS.setPositionState) MS.setPositionState({ duration: T.total, playbackRate: 1, position: pos });
  } catch { /* bỏ qua */ }
}

// ---------- giao diện ----------
const mkVoiceSel = (lang, labelled = false) => {
  const curV = voiceOverrides[lang] || '';
  const sysList = systemFor(voices?.system, lang);
  const groups = !voices ? []
    : lang === 'vi' ? groupVoices(voices.vieneu).map((g) => ({ label: `VieNeu · ${g.label}`, voices: g.voices }))
      : lang === 'en' ? groupKokoro(voices.kokoro).map((g) => ({ label: `Kokoro · ${g.label}`, voices: g.voices }))
        : [];
  const sel = h('select', { 'aria-label': `Giọng đọc (${lang})`, title: `Giọng đọc tiếng ${lang === 'vi' ? 'Việt' : lang === 'en' ? 'Anh' : lang}`,
    onchange: (e) => { voiceOverrides[lang] = e.target.value; clearCache(); e.target.blur(); if (playing) playIndex(idx); else paint(); } },
  h('option', { value: '' }, `Giọng mặc định (${lang})`),
  ...groups.map((g) => h('optgroup', { label: g.label }, g.voices.map((v) => h('option', { value: v.id, selected: v.id === curV }, v.label)))),
  ...(sysList.length ? [h('optgroup', { label: 'Giọng hệ thống' }, sysList.map((v) => h('option', { value: v.name, selected: v.name === curV }, `${v.name} (${v.lang})`)))] : []));
  return labelled ? h('label', { class: 'pm-vsel' }, h('span', null, `${lang.toUpperCase()}:`), sel) : sel;
};

function applyVolume() { if (cur?.audio) cur.audio.volume = muted ? 0 : volume; }
const mkVolume = () => h('div', { class: 'pm-vol' },
  h('button', { class: 'btn btn-icon btn-ghost', title: muted ? 'Bật tiếng' : 'Tắt tiếng', 'aria-label': muted ? 'Bật tiếng' : 'Tắt tiếng', onclick: () => { muted = !muted; store.set('muted', muted); applyVolume(); paint(); } },
    icon(muted || volume === 0 ? 'mute' : 'volume')),
  h('input', { type: 'range', min: 0, max: 1, step: 0.05, value: muted ? 0 : volume, 'aria-label': 'Âm lượng', title: 'Âm lượng',
    style: { '--pct': `${(muted ? 0 : volume) * 100}%` },
    oninput: (e) => { volume = clamp01(e.target.value); muted = volume === 0; store.set('volume', volume); store.set('muted', muted); e.target.style.setProperty('--pct', `${volume * 100}%`); applyVolume(); },
    onchange: (e) => { e.target.blur(); paint(); } }));
const mkSpeed = () => h('select', { class: 'pm-speed', 'aria-label': 'Tốc độ', title: 'Tốc độ đọc', onchange: (e) => { rate = Number(e.target.value); store.set('rate', rate); if (cur?.audio) cur.audio.playbackRate = rate; invalidate(); e.target.blur(); tick(); } },
  RATES.map((r) => h('option', { value: r, selected: r === rate }, `${r}×`)));
const mkSleepBtn = () => h('button', { class: 'btn btn-ghost pm-ibtn' + (sleep ? ' on' : ''), title: 'Hẹn giờ tắt', 'aria-label': 'Hẹn giờ tắt', 'aria-haspopup': 'menu', onclick: () => togglePop('sleep') },
  icon('timer'), sleep ? h('span', { class: 'pm-badge' }, sleepLabel()) : null);
const mkListBtn = () => h('button', { class: 'btn btn-icon btn-ghost' + (pop === 'list' ? ' on' : ''), title: 'Danh sách đoạn', 'aria-label': 'Danh sách đoạn', 'aria-haspopup': 'dialog', onclick: () => togglePop('list') }, icon('queue'));
const mkExport = (compact) => (abJob
  ? h('div', { class: 'ab' }, h('span', { class: 'spinner' }), h('span', null, abJob.message),
    h('button', { class: 'btn btn-sm', onclick: () => api.cancelAudiobook().catch((e) => toastError('Không hủy được', e)) }, 'Hủy'))
  : h('button', { class: 'btn btn-ghost' + (compact ? '' : ' btn-icon'), title: 'Tạo file MP3 cho từng chương, đọc bằng giọng đã chọn trong Cài đặt › Sách nói (song ngữ: đoạn nào giọng đó)', 'aria-label': 'Xuất sách nói', onclick: exportMp3 },
    icon('download', 17), compact ? 'Xuất sách nói' : null));

function togglePop(name) { pop = pop === name ? null : name; paint(); if (pop === 'list') $('.pm-list .cur')?.scrollIntoView({ block: 'center' }); }

function popover(len, chTitle) {
  if (pop === 'sleep') {
    const item = (label, fn, on) => h('button', { role: 'menuitem', class: on ? 'on' : '', onclick: fn }, on ? icon('check', 15) : h('span', { class: 'sp' }), label);
    return h('div', { class: 'pm-pop pm-pop-sleep', role: 'menu', 'aria-label': 'Hẹn giờ tắt' },
      h('div', { class: 'pm-pop-h' }, 'Hẹn giờ tắt'),
      [15, 30, 60].map((m) => item(`${m} phút`, () => setSleep('min', m), sleep?.mode === 'min' && Math.abs((sleep.endAt - Date.now()) / 60000 - m) < 0.1)),
      item('Hết chương', () => setSleep('chapter'), sleep?.mode === 'chapter'),
      sleep ? item('Tắt hẹn giờ', () => setSleep(null), false) : null);
  }
  if (pop === 'list') {
    const ch = state.chapter;
    return h('div', { class: 'pm-pop pm-pop-list', role: 'dialog', 'aria-label': 'Danh sách đoạn' },
      h('div', { class: 'pm-pop-h' }, `Danh sách đoạn · ${chTitle}`, h('small', null, `${len} đoạn`)),
      h('div', { class: 'pm-list' }, Array.from({ length: len }, (_, i) => {
        const t = ttsItem(ch, i, side).text || '';
        return h('button', { class: i === idx ? 'cur' : '', onclick: () => { playIndex(i); } },
          h('span', { class: 'n' }, i === idx && playing ? icon('play', 11) : String(i + 1)), h('span', { class: 't' }, t.slice(0, 110) || '—'));
      })));
  }
  if (pop === 'more') {
    return h('div', { class: 'pm-pop pm-pop-more', role: 'menu', 'aria-label': 'Thêm tuỳ chọn' },
      h('label', null, 'Tốc độ', mkSpeed()),
      ...playerLangs().map((l) => h('label', null, `Giọng ${l.toUpperCase()}`, mkVoiceSel(l))),
      h('label', null, 'Âm lượng', mkVolume()),
      h('div', { class: 'pm-more-row' }, mkSleepBtn(), h('button', { class: 'btn btn-ghost btn-sm', onclick: () => togglePop('sleep') }, 'Hẹn giờ tắt'), mkListBtn(), h('button', { class: 'btn btn-ghost btn-sm', onclick: () => togglePop('list') }, 'Danh sách đoạn')),
      h('div', { class: 'pm-more-row' }, mkExport(true)));
  }
  return null;
}

export function paint() {
  syncTicker();
  const hostEl = $('#player-host');
  if (!hostEl) return;
  if (!open || !state.book) { clear(hostEl); return; }
  if (state.view !== 'reader') { paintMini(hostEl); return; }
  const len = chapterOriginal(state.chapter).length;
  const ci = Math.min(idx, Math.max(0, len - 1));
  const it = state.book ? ttsItem(state.chapter, ci, side) : { text: '', voice: '' };
  const chTitle = chapterTitle(state.chapter, state.mode === 'original' ? 'original' : 'translated');
  const T = timeline();
  const note = engine.starting
    ? h('span', null, h('span', { class: 'spinner' }), ' Đang khởi động giọng đọc… (lần đầu có thể mất vài chục giây)')
    : `${state.mode === 'translated' && !it.translated ? 'Chưa dịch — đang đọc bản gốc · ' : ''}${it.lang === 'vi' && !engine.installed && state.settings?.tts_engine !== 'windows' ? 'Chưa cài VieNeu (đang dùng giọng Windows) · ' : ''}${it.lang === 'en' && !engine.kokoroInstalled && state.settings?.tts_engine !== 'windows' ? 'Chưa tải giọng tiếng Anh · ' : ''}`;

  const left = h('div', { class: 'pm-now' },
    h('div', { class: 'pm-cover', 'aria-hidden': 'true' }, icon('book', 22)),
    h('div', { class: 'pm-meta' },
      h('b', { title: state.book.title }, state.book.title),
      h('span', { class: 'pm-sub' }, `Chương ${state.chapter + 1}${chTitle ? ` · ${chTitle}` : ''} · đoạn ${Math.min(ci + 1, len)}/${len}${state.mode === 'bilingual' ? ` · ${it.translated ? 'bản dịch' : 'bản gốc'}` : ''}`),
      h('em', { class: 'pm-text' }, note, it.text || '—')));

  const bar = h('div', { id: 'pr-seek', class: 'pm-bar', role: 'slider', tabindex: 0, 'aria-label': 'Tiến độ chương', 'aria-valuemin': 0, 'aria-valuemax': Math.round(T.total), 'aria-valuenow': 0,
    onkeydown: barKey, onpointerdown: barDown, onpointermove: barMove, onpointerup: barUp, onpointercancel: barUp },
  h('div', { id: 'pr-ticks', class: 'ticks' }), h('i', { id: 'pr-fill' }), h('b', { id: 'pr-thumb' }));
  const mid = h('div', { class: 'pm-mid' },
    h('div', { class: 'pm-btns' },
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Đoạn trước (Shift+←)', 'aria-label': 'Đoạn trước', onclick: prev }, icon('prev', 20)),
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Lùi 10 giây (←)', 'aria-label': 'Lùi 10 giây', onclick: () => seekBy(-SEEK_STEP) }, icon('back10', 24)),
      h('button', { class: 'play', title: playing ? 'Tạm dừng (Space)' : 'Phát (Space)', 'aria-label': playing ? 'Tạm dừng' : 'Phát', onclick: playPause }, icon(playing ? 'pause' : 'play', 22)),
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Tới 10 giây (→)', 'aria-label': 'Tới 10 giây', onclick: () => seekBy(SEEK_STEP) }, icon('fwd10', 24)),
      h('button', { class: 'btn btn-icon btn-ghost', title: 'Đoạn sau (Shift+→)', 'aria-label': 'Đoạn sau', onclick: skipNext }, icon('skip', 20))),
    h('div', { class: 'pm-seek' }, h('span', { id: 'pr-cur', class: 't' }, '0:00'), bar, h('span', { id: 'pr-tot', class: 't' }, '0:00')));

  const right = h('div', { class: 'pm-right' },
    h('div', { class: 'pm-opts' },
      mkSpeed(), ...playerLangs().map((l, _, a) => mkVoiceSel(l, a.length > 1)), mkVolume(), mkSleepBtn(), mkListBtn(), mkExport(false)),
    h('button', { class: 'btn btn-icon btn-ghost pm-morebtn' + (pop === 'more' ? ' on' : ''), title: 'Thêm', 'aria-label': 'Thêm tuỳ chọn', 'aria-haspopup': 'menu', onclick: () => togglePop('more') }, icon('more')),
    h('button', { class: 'btn btn-icon btn-ghost', title: 'Đóng trình phát', 'aria-label': 'Đóng trình phát', onclick: closePlayer }, icon('x')));

  clear(hostEl).append(h('div', { class: 'player pm', role: 'region', 'aria-label': 'Trình phát sách nói' }, popover(len, chTitle), left, mid, right));
  barSig = ''; tick(true); syncMedia(); placeSleepPop();
}

/** Neo popover hẹn giờ theo nút của nó (không đặt cứng). */
function placeSleepPop() {
  const pp = $('.pm-pop-sleep');
  const host = pp?.offsetParent;
  if (!host) return;
  const cands = [...document.querySelectorAll('.player.pm .pm-ibtn, .player.pm .pm-morebtn')].filter((b) => b.offsetParent);
  const btn = cands[0];
  if (!btn) return;
  const hb = host.getBoundingClientRect(), bb = btn.getBoundingClientRect();
  pp.style.right = `${Math.round(Math.max(8, Math.min(hb.right - bb.right, hb.width - pp.offsetWidth - 8)))}px`;
}

/** Thanh thu gọn ở Thư viện/Cài đặt: nghe tiếp khi chuyển màn; bấm vào tên để quay lại đúng sách. */
function paintMini(hostEl) {
  const len = chapterOriginal(state.chapter).length;
  clear(hostEl).append(h('div', { class: 'player pm-mini', role: 'region', 'aria-label': 'Trình phát sách nói (thu gọn)' },
    h('button', { class: 'pm-mini-info', title: 'Quay lại sách đang nghe', onclick: () => emit('goto', { view: 'reader', scrollTo: state.activePara >= 0 ? state.activePara : undefined }) },
      h('span', { class: 'pm-cover' }, icon('book', 18)),
      h('span', { class: 'pm-meta' }, h('b', null, state.book.title), h('span', { class: 'pm-sub' }, `Chương ${state.chapter + 1} · đoạn ${Math.min(idx + 1, len)}/${len}`))),
    h('button', { class: 'play', title: playing ? 'Tạm dừng' : 'Phát', 'aria-label': playing ? 'Tạm dừng' : 'Phát', onclick: playPause }, icon(playing ? 'pause' : 'play', 18)),
    h('button', { class: 'btn btn-icon btn-ghost', title: 'Đóng trình phát', 'aria-label': 'Đóng trình phát', onclick: closePlayer }, icon('x'))));
  syncMedia();
}

// ---------- thanh tiến độ ----------
let barSig = '';
function barKey(e) {
  const T = timeline();
  const t = e.key === 'Home' ? 0 : e.key === 'End' ? T.total : e.key === 'ArrowUp' ? elapsed() + SEEK_STEP : e.key === 'ArrowDown' ? elapsed() - SEEK_STEP : null;
  if (t === null) return;
  e.preventDefault();
  seekTo(Math.max(0, Math.min(T.total, t)));
  tick();
}
function barFrac(e) { const r = $('#pr-seek')?.getBoundingClientRect(); return r && r.width ? Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) : 0; }
function showFrac(f) {
  const T = timeline();
  $('#pr-fill') && ($('#pr-fill').style.width = `${f * 100}%`);
  $('#pr-thumb') && ($('#pr-thumb').style.left = `${f * 100}%`);
  const c = $('#pr-cur'); if (c) c.textContent = fmt(f * T.total);
}
function barDown(e) { dragging = true; e.currentTarget.setPointerCapture?.(e.pointerId); showFrac(barFrac(e)); }
function barMove(e) { if (dragging) showFrac(barFrac(e)); }
function barUp(e) {
  if (!dragging) return;
  dragging = false;
  if (e.type === 'pointerup') seekTo(barFrac(e) * timeline().total);
  tick();
}

function tick(force = false) {
  const bar = $('#pr-seek');
  if (!bar || !open) return;
  const T = timeline();
  if (force || barSig !== T.sig) {            // vạch chia đoạn: dựng lại khi tổng thời lượng đổi
    barSig = T.sig;
    const ticks = $('#pr-ticks');
    if (ticks) {
      ticks.replaceChildren();
      if (T.total > 0 && T.starts.length <= 160) T.starts.slice(1).forEach((s) => ticks.append(h('u', { style: { left: `${(s / T.total) * 100}%` } })));
    }
    const tot = $('#pr-tot'); if (tot) tot.textContent = `${T.exact ? '' : '~'}${fmt(T.total)}`;
    bar.setAttribute('aria-valuemax', String(Math.round(T.total)));
  }
  if (dragging) return;
  const e = Math.min(T.total, elapsed());
  const f = T.total ? e / T.total : 0;
  showFrac(f);
  bar.setAttribute('aria-valuenow', String(Math.round(e)));
  bar.setAttribute('aria-valuetext', `${fmt(e)} trên ${T.exact ? '' : 'khoảng '}${fmt(T.total)}`);
}

/** Timer chỉ chạy khi đang phát (hoặc đang hẹn giờ ngủ theo phút); tạm dừng thì không còn tick ngầm. */
function syncTicker() {
  const want = open && (playing || sleep?.mode === 'min');
  if (want && !ticker) startTicker();
  else if (!want && ticker) stopTicker();
}
function startTicker() {
  stopTicker();
  let n = 0;
  ticker = setInterval(() => {
    if (!open) return;
    tick();
    n++;
    if (sleep?.mode === 'min' && n % 20 === 0) paintBadge();
    if (playing && n % 4 === 0) syncMedia();
  }, 250);
}
function stopTicker() { if (ticker) clearInterval(ticker); ticker = null; }
function paintBadge() { const b = $('.pm-badge'); if (b && sleep) b.textContent = sleepLabel(); }

// ---------- xuất sách nói ----------
const exportMp3 = () => state.book && exportAudiobookFor(state.book.id, state.mode, targetLang());
/** Xuất sách nói MP3: mode = original | translated | bilingual (dùng chung cho trình phát và hộp thoại Xuất). */
export async function exportAudiobookFor(bookId, mode, lang) {
  try {
    const dir = await api.exportAudiobook(bookId, mode, undefined, lang);
    if (dir) { abJob = { chapter: 0, total: state.book?.chapters.length || 0, message: 'Đang bắt đầu…' }; paint(); toast('Đang xuất sách nói; sẽ báo khi xong.'); }
  } catch (e) { toastError('Không xuất được sách nói', e); }
}

export function setupPlayerEvents() {
  setupMedia();
  // Toast và hộp nhập sách nổi lên trên thanh phát (đo chiều cao thật, gồm cả bản thu gọn).
  const ph = $('#player-host');
  if (ph && window.ResizeObserver) new ResizeObserver(() => document.documentElement.style.setProperty('--player-h', `${ph.offsetHeight}px`)).observe(ph);
  // Đóng popover khi bấm ra ngoài hoặc nhấn Esc.
  document.addEventListener('pointerdown', (e) => { if (pop && !e.target.closest?.('.pm-pop, .pm-ibtn, .pm-morebtn, .pm-btn-list, [aria-haspopup]')) { pop = null; paint(); } });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && pop) { pop = null; paint(); } });
  api.onAudiobookProgress((p) => { abJob = { chapter: p.chapter, total: p.total, message: p.message }; paint(); });
  api.onAudiobookDone((d) => {
    abJob = null; paint();
    if (d.ok) toast('Đã xuất sách nói xong.', { kind: 'ok', action: d.path ? { label: 'Mở thư mục', run: () => api.revealPath(d.path).catch((e) => toastError('Không mở được thư mục', e)) } : null });
    else toastError('Việc xuất sách nói đã dừng', d.error || 'Không rõ lỗi');
  });
}
