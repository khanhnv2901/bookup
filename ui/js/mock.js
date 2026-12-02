// Backend giả để chạy UI trong trình duyệt thường. Bắt chước hợp đồng §7.3–7.4:
// cùng tên command, cùng tham số camelCase, cùng payload event, cùng dạng dữ liệu (snake_case như serde).

import { SAMPLE_BOOKS } from './sample-data.js';
import { vocabInvoke } from './mock-vocab.js';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const now = () => new Date().toISOString();

// ---------------- sự kiện ----------------
const listeners = new Map();
export function listen(event, cb) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event).add(cb);
  return () => listeners.get(event)?.delete(cb);
}
function emit(event, payload) {
  (listeners.get(event) || []).forEach((cb) => { try { cb(payload); } catch (e) { console.error(e); } });
}

// Kéo-thả trong trình duyệt thường: biến sự kiện DOM thành file-dropped (Tauri thật phát từ Rust).
if (typeof document !== 'undefined') {
  document.addEventListener('dragover', (e) => e.preventDefault());
  document.addEventListener('drop', (e) => {
    e.preventDefault();
    const paths = Array.from(e.dataTransfer?.files || []).map((f) => f.name);
    if (paths.length) emit('file-dropped', { paths });
  });
}

// ---------------- dữ liệu ----------------
const books = new Map();       // id -> Book
const translations = new Map(); // `${id}|${lang}` -> Translation
const bookTarget = new Map();   // id -> ngôn ngữ đích riêng của sách
const tkey = (id, l) => `${id}|${l}`;
const sampleVi = new Map();     // id -> bản dịch "chuẩn" dùng khi giả lập dịch
const progress = new Map();     // id -> Progress
const bookmarks = new Map();    // id -> [{ chapter, paragraph, snippet, created_at }]
const annotations = new Map();  // id -> [Annotation] (xem model.rs)

for (const s of SAMPLE_BOOKS) {
  books.set(s.id, {
    id: s.id, title: s.title, author: s.author, source_file: `C:\\Sach\\${s.title}.${s.format}`,
    format: s.format, imported_at: '2026-11-20T08:30:00+07:00', ocr_pages: s.ocr_pages, language: s.vi ? 'en' : 'vi',
    chapters: s.chapters.map((c) => ({ title: c.title, paragraphs: [...c.p] })),
  });
  const tr = { lang: 'vi', chapter_titles: s.chapters.map(() => null), chapters: s.chapters.map((c) => c.p.map(() => null)) };
  if (s.vi) {
    sampleVi.set(s.id, s.vi);
    for (const ci of s.translatedChapters) {
      tr.chapter_titles[ci] = s.vi[ci].t;
      tr.chapters[ci] = [...s.vi[ci].p];
    }
  }
  translations.set(tkey(s.id, 'vi'), tr);
}
progress.set(SAMPLE_BOOKS[0].id, { chapter: 1, paragraph: 1, updated_at: '2026-11-28T21:10:00+07:00', opened_at: '2026-11-28T21:10:00+07:00', mode: 'listen' });

// Thêm nhiều sách giả để thử tìm/lọc/sắp xếp/hiệu năng: mở ui/index.html?books=30 (hoặc 200).
function seedMany(n) {
  const T1 = ['Sông', 'Núi', 'Biển', 'Thành phố', 'Vườn', 'Mùa', 'Đêm', 'Con đường', 'Ngôi nhà', 'Bầu trời', 'Cánh đồng', 'Hành trình'];
  const T2 = ['Cũ', 'Xanh', 'Lặng Lẽ', 'Mất Tích', 'Của Mẹ', 'Phương Nam', 'Không Tên', 'Ngày Ấy', 'Đầu Tiên', 'Bất Tận', 'Quên Lãng', 'Sương Mù'];
  const EN = ['The Silent River', 'A Brief History of Rain', 'Notes on Slow Travel', 'The Cartographer', 'Winter Garden', 'Letters to a Young Poet', 'Ocean at the End', 'The Clockmaker'];
  const AU = ['Nguyễn Nhật Ánh', 'Tô Hoài', 'Nam Cao', 'Dương Thu Hương', 'Bảo Ninh', 'Haruki Murakami', 'Ursula K. Le Guin', null, 'Ernest Hemingway', null];
  const FM = ['pdf', 'epub', 'txt', 'docx', 'md', 'html', 'pdf', 'epub', 'images'];
  const P = ['Đoạn văn mẫu dùng để thử thư viện nhiều sách.', 'Một đoạn khác, ngắn hơn một chút.', 'Gió thổi qua cánh đồng và mọi thứ lặng đi.', 'Cô bé nhìn ra cửa sổ, chờ chuyến tàu cuối ngày.'];
  for (let i = 0; i < n; i++) {
    const en = i % 5 === 4;
    const title = en ? `${EN[i % EN.length]}${i >= EN.length ? ` ${Math.floor(i / EN.length) + 1}` : ''}` : `${T1[i % T1.length]} ${T2[(i * 7 + 3) % T2.length]}${i >= 12 ? ` ${i}` : ''}`;
    const id = `mau-${i}-${Math.random().toString(16).slice(2, 6)}`;
    const web = i % 7 === 3;
    const nCh = 3 + (i % 6);
    const day = String(1 + (i % 27)).padStart(2, '0');
    books.set(id, {
      id, title, author: AU[i % AU.length], source_file: `C:\Sach\${title}`, format: web ? 'web' : FM[i % FM.length],
      imported_at: `2026-10-${day}T09:00:00+07:00`, ocr_pages: i % 9 === 0 ? 40 + i : 0, language: en ? 'en' : 'vi',
      web: web ? { url: `https://truyen.example/${i}`, kind: i % 2 ? 'serial' : 'article', site: 'truyen.example' } : undefined,
      chapters: Array.from({ length: nCh }, (_, c) => ({ title: `Chương ${c + 1}`, paragraphs: Array.from({ length: 6 + ((i + c * 5) % 20) }, (_, k) => P[(i + c + k) % P.length]) })),
    });
    const b = books.get(id);
    const tr = { lang: 'vi', chapter_titles: b.chapters.map(() => null), chapters: b.chapters.map((c) => c.paragraphs.map(() => null)) };
    if (en && i % 2 === 0) { const upto = i % 3 === 0 ? b.chapters.length : 1; for (let c = 0; c < upto; c++) tr.chapters[c] = tr.chapters[c].map(() => 'Bản dịch'); }
    translations.set(tkey(id, 'vi'), tr);
    const st = i % 4; // 0 chưa đọc, 1 đang đọc, 2 đã xong, 3 mới mở chưa đọc
    const last = b.chapters.length - 1;
    const at = `2026-11-${String(1 + ((i * 3) % 28)).padStart(2, '0')}T${String(8 + (i % 12)).padStart(2, '0')}:30:00+07:00`;
    if (st === 1) progress.set(id, { chapter: i % (last + 1), paragraph: i % 5, updated_at: at, opened_at: at, mode: i % 3 ? 'read' : 'listen' });
    if (st === 2) progress.set(id, { chapter: last, paragraph: b.chapters[last].paragraphs.length - 1, updated_at: at, opened_at: at, mode: 'read' });
    if (st === 3 && i % 8 === 3) progress.set(id, { chapter: 0, paragraph: 0, updated_at: '', opened_at: at, mode: 'read' });
  }
}
// ?aidelay=ms: dịch nhanh / soát lỗi chậm như AI cài trên máy (test đồng hồ chờ).
let AI_DELAY = 0;
// AI cài trên máy chạy từng việc một (như cli_ai::RUN_LOCK): việc sau đợi việc trước xong.
let cliChain = Promise.resolve();
function aiWaitMock(ms) {
  if (!String(settings.translator || '').endsWith('-cli')) return sleep(ms);
  const p = cliChain.then(() => sleep(ms));
  cliChain = p.catch(() => {});
  return p;
}
try { AI_DELAY = Math.min(60000, Number(new URLSearchParams(globalThis.location?.search || '').get('aidelay') || 0)); } catch { /* bỏ qua */ }
try { const n = Number(new URLSearchParams(globalThis.location?.search || '').get('books') || 0); if (n > 0) seedMany(Math.min(n, 1000)); } catch { /* bỏ qua */ }

// Khóa API giả lập (backend thật giữ trong kho mật khẩu hệ điều hành; UI chỉ thấy trạng thái).
const mockKeys = {};
function keyStatus() {
  const st = (n) => (mockKeys[n] ? { saved: true, hint: '••••' + mockKeys[n].slice(-4), storage: 'keyring' } : { saved: false, hint: '', storage: null });
  return { claude: st('claude'), openai: st('openai'), gemini: st('gemini'), file_fallback: false };
}

let settings = {
  target_for_vi: 'en', target_for_other: 'vi', translator: 'google', claude_model: 'claude-opus-5-5', gemini_model: 'gemini-3.8-flash', cli_consent: {},
  openai_base_url: 'https://api.openai.com/v1', openai_model: 'gpt-4o-mini',
  tts_engine: 'vieneu', vieneu_mode: 'managed', vieneu_model: 'v3turbo', vieneu_precision: 'fp32',
  vieneu_url: 'http://127.0.0.1:8000', vieneu_api_key: '',
  tts_voices: { vi: 'vieneu:Hải Đăng', en: 'kokoro:af_heart' }, tts_rate: 0,
  ocr: { engine: 'auto', tesseract_path: '', tesseract_langs: 'eng', windows_lang: '', min_chars_per_page: 30 },
};

if (/mock=ai/.test(globalThis.location?.search || '')) settings.translator = 'claude';   // ?mock=ai: đã cấu hình AI (soát lỗi chạy được)
if (/mock=agy/.test(globalThis.location?.search || '')) settings.translator = 'agy-cli';   // ?mock=agy: AI cài trên máy (chạy từng việc một)

// Giả lập VieNeu: bắt đầu ở trạng thái "chưa cài" để xem được luồng cài đặt.
const vi = (id, label, custom = false) => ({ id: `vieneu:${id}`, label, custom, engine: 'vieneu', lang: 'vi', gender: '', grade: '' });
const VIENEU_VOICES = [
  vi('Hải Đăng', '⭐ Hải Đăng — Nam · Bắc · Phong cách tự nhiên'),
  vi('Trúc Ly', '⭐ Trúc Ly — Nữ · Bắc · Phong cách tự nhiên'),
  vi('Thiện Minh', '⭐ Thiện Minh — Nam · Bắc · Phong cách kể chuyện'),
  vi('Quang Sơn', 'Quang Sơn — Nam · Trung · Phong cách tự nhiên'),
  vi('Ngọc Trân', 'Ngọc Trân — Nữ · Trung · Phong cách tự nhiên'),
  vi('Thái Sơn', 'Thái Sơn — Nam · Nam · Phong cách kể chuyện'),
  vi('Kim Thanh', 'Kim Thanh — Nữ · Nam · Phong cách đọc truyện'),
];
// Danh mục giọng Kokoro (cố định, như backend thật): [tên, điểm]
const KOKORO_VOICES = [
  ['af_heart', 'A'], ['af_bella', 'A-'], ['af_nicole', 'B-'], ['af_aoede', 'C+'], ['af_kore', 'C+'], ['af_sarah', 'C+'], ['af_alloy', 'C'], ['af_nova', 'C'],
  ['am_fenrir', 'C+'], ['am_michael', 'C+'], ['am_puck', 'C+'], ['am_echo', 'D'], ['am_adam', 'F+'],
  ['bf_emma', 'B-'], ['bf_isabella', 'C'], ['bf_alice', 'D'], ['bm_fable', 'C'], ['bm_george', 'C'], ['bm_lewis', 'D+'],
].map(([n, g]) => ({
  id: `kokoro:${n}`, label: n.slice(3).replace(/^./, (c) => c.toUpperCase()), custom: false, engine: 'kokoro',
  lang: n[0] === 'a' ? 'en-us' : 'en-gb', gender: n[1] === 'f' ? 'female' : 'male', grade: g,
}));
const kokoro = { installed: false, running: false };
const vieneu = { installed: false, installing: false, running: false, loading: false, customVoices: [] };
const vieneuStatus = () => ({
  installed: settings.vieneu_mode === 'external' || vieneu.installed,
  running: vieneu.running, loading: vieneu.loading, installing: vieneu.installing,
  url: vieneu.running ? 'http://127.0.0.1:51234' : null, mode: settings.vieneu_mode, error: null,
  kokoro: { installed: kokoro.installed, running: kokoro.running, loading: false, error: null },
});
async function vieneuEnsure() {
  if (!vieneuStatus().installed) throw new Error('VieNeu chưa được cài. Hãy bấm «Cài VieNeu» trong Cài đặt › Sách nói.');
  if (!vieneu.running) { vieneu.loading = true; await sleep(1800); vieneu.loading = false; vieneu.running = true; }
}
async function vieneuSetupMock() {
  const steps = [
    ['venv', 'Tạo môi trường Python…'], ['venv', 'Using CPython 3.12.7'], ['install', 'Cài vieneu==3.8.5 (tải vài trăm MB, vài phút)…'],
    ['install', 'Downloading onnxruntime-1.32.0 (11.4 MiB)'], ['install', 'Downloading scipy-1.18.1 (36.8 MiB)'],
    ['install', 'Installed 52 packages'], ['verify', 'Kiểm tra gói vieneu…'], ['verify', 'vieneu import OK'],
  ];
  for (const [stage, line] of steps) { await sleep(500); emit('vieneu-setup-progress', { line, stage }); }
  vieneu.installed = true; vieneu.installing = false;
  emit('vieneu-setup-done', { ok: true });
}

// ---- Thành phần tải thêm (mô phỏng components_list / component_install…) ----
const comps = [
  { id: 'voice-vieneu', title: 'Giọng đọc tiếng Việt VieNeu', description: 'Đọc sách thành tiếng Việt tự nhiên, chạy hoàn toàn trên máy bạn, không cần mạng sau khi tải.',
    license: 'Apache-2.0 (mã nguồn VieNeu-TTS); xem model card của mô hình', version: '3.8.5-1', installedVersion: null, state: 'absent', available: true,
    size: 183500000, extraDownloadMb: 450, installedBytes: 0 },
  { id: 'voice-en-kokoro', title: 'Giọng đọc tiếng Anh Kokoro', description: 'Đọc sách tiếng Anh tự nhiên (54 giọng, chủ yếu Mỹ và Anh), chạy ngoại tuyến trên CPU.',
    license: 'Apache-2.0 (Kokoro-82M); espeak-ng GPL-3.0 đi kèm gói giọng đọc', version: '1.0-fp16', installedVersion: null, state: 'absent', available: true,
    size: 192000000, extraDownloadMb: 0, installedBytes: 0 },
  { id: 'ocr-latin', title: 'Nhận diện chữ (Anh, Pháp, Đức…)', description: 'Đọc chữ trong sách scan và ảnh (chữ Latin), chạy ngoại tuyến.',
    license: 'MIT/Apache-2.0 (ocrs)', version: '1', installedVersion: null, state: 'absent', available: true, size: 12300000, extraDownloadMb: 0, installedBytes: 0 },
  { id: 'ocr-tesseract', title: 'Tesseract (nhận diện chữ nhiều ngôn ngữ)', description: 'Chương trình Tesseract chạy ngoại tuyến, đọc sách scan và ảnh. Cần thêm gói ngôn ngữ bên dưới.',
    license: 'Apache-2.0 (Tesseract); thư viện đi kèm có giấy phép riêng', version: '5.4.0-1', installedVersion: null, state: 'absent', available: true, size: 42500000, extraDownloadMb: 0, installedBytes: 0 },
  ...[['eng', 'tiếng Anh', 1.8], ['vie', 'tiếng Việt', 0.4], ['chi_sim', 'tiếng Trung giản thể', 1.7], ['chi_tra', 'tiếng Trung phồn thể', 1.6], ['jpn', 'tiếng Nhật', 1.5],
    ['kor', 'tiếng Hàn', 1.1], ['fra', 'tiếng Pháp', 0.6], ['deu', 'tiếng Đức', 0.8], ['spa', 'tiếng Tây Ban Nha', 1.1], ['rus', 'tiếng Nga', 1.4]].map(([c, n, mb]) => ({
    id: 'tessdata-' + c, title: 'Nhận diện ' + n, description: `Dữ liệu ngôn ngữ cho Tesseract (${c}, bản fast).`, license: 'Apache-2.0 (tessdata_fast)',
    version: 'fast-20240801', installedVersion: null, state: 'absent', available: true, size: Math.round(mb * 1e6), extraDownloadMb: 0, installedBytes: 0 })),
];
const MOCK_DEFAULT_ROOT = String.raw`C:\Users\Ban\AppData\Roaming\BookUp`;
let libRoot = MOCK_DEFAULT_ROOT; let libCancel = false;
async function libraryMoveMock(path) {
  libCancel = false;
  for (let i = 1; i <= 10; i++) {
    await sleep(300);
    if (libCancel) { emit('library-move-done', { ok: false, error: 'Đã hủy di chuyển thư viện; dữ liệu cũ vẫn nguyên vẹn.', root: libRoot, leftover: 0 }); return; }
    emit('library-move-progress', { phase: 'copy', filesDone: i * 4, filesTotal: 40, bytesDone: i * 2_340_000, bytesTotal: 23_400_000 });
  }
  emit('library-move-progress', { phase: 'verify', filesDone: 40, filesTotal: 40, bytesDone: 23_400_000, bytesTotal: 23_400_000 });
  await sleep(500);
  libRoot = path;
  emit('library-move-done', { ok: true, root: path, leftover: 0 });
}
let compBusy = null; let compCancel = false; let firstRunPending = !/[?&]wizard=0/.test(globalThis.location?.search || '');
async function compInstallMock(id) {
  const c = comps.find((x) => x.id === id);
  const prog = (phase, percent, extra = {}) => emit('component-progress', { id, phase, downloaded: 0, total: c.size, percent, speedBps: 0, etaSecs: null, ...extra });
  const finish = (d) => { compBusy = null; emit('component-done', { id, cancelled: false, ...d }); };
  prog('manifest', 0); await sleep(500);
  for (let p = 0; p <= 100; p += 4) {
    if (compCancel) return finish({ ok: false, cancelled: true, error: 'Đã hủy tải.' });
    prog('download', p, { downloaded: c.size * p / 100, speedBps: 3.1e6, etaSecs: Math.round((100 - p) / 6) }); await sleep(120);
  }
  prog('verify', 100); await sleep(500); prog('extract', 0); await sleep(700);
  if (id === 'voice-vieneu') {
    for (let p = 0; p <= 100; p += 10) {
      if (compCancel) return finish({ ok: false, cancelled: true, error: 'Đã hủy tải.' });
      prog('model', p); await sleep(250);
    }
    vieneu.installed = true;
  }
  if (id === 'voice-en-kokoro') kokoro.installed = true;
  Object.assign(c, { installedVersion: c.version, state: 'installed', installedBytes: c.size * 2 });
  finish({ ok: true });
}

const SYSTEM_VOICES = [
  { name: 'Microsoft An', lang: 'vi-VN' },
  { name: 'Microsoft David', lang: 'en-US' },
  { name: 'Microsoft Zira', lang: 'en-US' },
];

const FORMATS = [
  { id: 'txt', label: 'Văn bản (.txt)', ext: 'txt', group: 'normal', description: 'Bản mềm thuần chữ, UTF-8' },
  { id: 'md', label: 'Markdown (.md)', ext: 'md', group: 'normal', description: 'Có mục lục đánh số' },
  { id: 'html', label: 'Trang web (.html)', ext: 'html', group: 'normal', description: 'Một file tự chứa, hỗ trợ chế độ tối' },
  { id: 'epub', label: 'Sách điện tử (.epub)', ext: 'epub', group: 'normal', description: 'EPUB 3, đọc được trên mọi ứng dụng' },
  { id: 'azw3', label: 'Kindle (.azw3)', ext: 'azw3', group: 'normal', description: 'Chép thẳng vào Kindle qua cáp USB (thư mục documents)' },
  { id: 'docx', label: 'Word (.docx)', ext: 'docx', group: 'normal', description: 'Mở và sửa bằng Word, LibreOffice, Google Docs' },
  { id: 'xlsx', label: 'Bảng tính Excel (.xlsx)', ext: 'xlsx', group: 'disguise', description: 'Báo cáo chi phí Q4: nội dung nằm ở cột Ghi chú' },
  { id: 'csv', label: 'CSV cho Google Sheets (.csv)', ext: 'csv', group: 'disguise', description: 'Như sheet Data, import thẳng vào Sheets' },
  { id: 'py', label: 'Mã Python (.py)', ext: 'py', group: 'disguise', description: 'Module ETL, nội dung trong docstring' },
  { id: 'ts', label: 'Mã TypeScript (.ts)', ext: 'ts', group: 'disguise', description: 'Service với chú thích JSDoc' },
  { id: 'java', label: 'Mã Java (.java)', ext: 'java', group: 'disguise', description: 'Class với Javadoc' },
  { id: 'sql', label: 'Migration SQL (.sql)', ext: 'sql', group: 'disguise', description: 'Chú thích xen CREATE TABLE giả' },
  { id: 'log', label: 'Log máy chủ (.log)', ext: 'log', group: 'disguise', description: 'Mỗi câu một dòng log có thời gian' },
  { id: 'json', label: 'Cấu hình JSON (.json)', ext: 'json', group: 'disguise', description: 'Danh sách module cấu hình' },
  { id: 'eml', label: 'Email công việc (.eml)', ext: 'eml', group: 'disguise', description: 'Thư cập nhật tiến độ dự án' },
  { id: 'minutes', label: 'Biên bản họp (.md)', ext: 'md', group: 'disguise', description: 'Mỗi chương là một mục trong biên bản' },
];

// ---------------- hàm phụ ----------------
const words = (t) => (t.match(/\S+/g) || []).length;
function targetOf(id) {
  const b = books.get(id); const bl = b.language || 'en';
  const t = bookTarget.get(id) || (bl === 'vi' ? settings.target_for_vi : settings.target_for_other);
  return t === bl ? (bl === 'vi' ? 'en' : 'vi') : t;
}

// ---------------- sửa chữ + soát lỗi AI (giả lập edit.rs / proofread.rs) ----------------
const edits = new Map();       // id -> [ParaEdit]
const NEEDS_AI = 'Soát lỗi bằng AI cần một dịch vụ AI, mà hiện đang chọn Google Dịch (chỉ dịch được). Hãy chọn Claude, Gemini, OpenAI/Ollama hoặc AI cài sẵn trên máy trong Cài đặt › Dịch.';
const normPara = (s) => String(s).replace(/[ \t]*[\r\n]+[ \t]*/g, ' ').trim();
const snippetOf = (t) => t.split(/\s+/).filter(Boolean).join(' ').slice(0, 160);
/** Dời vị trí tô sáng theo chữ mới (giả lập đơn giản: cắt đầu/cuối chung; bản thật dùng LCS, xem edit.rs). */
function reanchor(a, oldT, newT) {
  if (!a.quote) return 'same';
  const uniq = () => { const i = newT.indexOf(a.quote); return i >= 0 && newT.indexOf(a.quote, i + 1) < 0 ? i : -1; };
  if (oldT.slice(a.start, a.end) !== a.quote) {
    const i = uniq(); if (i < 0) return 'orphan';
    if (i === a.start) return 'same';
    a.start = i; a.end = i + a.quote.length; return 'moved';
  }
  const min = Math.min(oldT.length, newT.length);
  let p = 0; while (p < min && oldT[p] === newT[p]) p++;
  let s = 0; while (s < min - p && oldT[oldT.length - 1 - s] === newT[newT.length - 1 - s]) s++;
  const oe = oldT.length - s; const shift = newT.length - oldT.length;
  if (a.end <= p) return 'same';
  if (a.start >= oe) { a.start += shift; a.end += shift; return 'moved'; }
  if (a.start <= p && a.end >= oe) { a.end += shift; a.quote = newT.slice(a.start, a.end); return 'moved'; }
  const i = uniq(); if (i < 0) return 'orphan';
  a.start = i; a.end = i + a.quote.length; return 'moved';
}
function parseLayer(layer) {
  if (!layer || layer === 'orig') return { orig: true, name: 'orig' };
  const m = /^trans:([A-Za-z0-9-]{1,16})$/.exec(layer);
  if (!m) throw new Error(`lớp văn bản không hợp lệ: ${layer} (orig | trans:<ngôn ngữ>)`);
  return { orig: false, lang: m[1], name: layer };
}
function applyEdits(id, layerS, chapter, ops) {
  const b = books.get(id); if (!b) throw new Error('không tìm thấy sách ' + id);
  const L = parseLayer(layerS);
  const ch = b.chapters[chapter];
  if (!ch) throw new Error(`không có chương ${chapter + 1} trong sách này`);
  for (const [p] of ops) if (!(p >= 0 && p < ch.paragraphs.length)) throw new Error(`không có đoạn ${p + 1} trong chương ${chapter + 1} (chương có ${ch.paragraphs.length} đoạn)`);
  const list = edits.get(id) || []; const anns = annotations.get(id) || []; const marks = bookmarks.get(id) || [];
  const tr = L.orig ? null : trOf(id, L.lang);
  const out = { layer: L.name, chapter, changes: [], annotations: [], bookmarks: [], moved: 0, orphaned: 0, stale_langs: [] };
  const staged = []; // ghi sau khi mọi đoạn hợp lệ (cả lô hoặc không gì cả)
  for (const [pi, op] of ops) {
    const old = L.orig ? ch.paragraphs[pi] : tr.chapters[chapter][pi];
    if (old == null) throw new Error(`đoạn ${pi + 1} của chương ${chapter + 1} chưa có bản dịch để sửa`);
    const ix = list.findIndex((e) => e.layer === L.name && e.chapter === chapter && e.paragraph === pi);
    let neu;
    if (op.kind === 'set') {
      neu = normPara(op.text);
      if (!neu) throw new Error('đoạn không được để trống (muốn bỏ đoạn thì hãy xóa chữ trong file gốc rồi nhập lại)');
    } else if (op.kind === 'undo') {
      if (ix < 0 || list[ix].previous == null) throw new Error(`đoạn ${pi + 1} chưa có lần sửa nào để hoàn tác`);
      neu = list[ix].previous;
    } else {
      if (ix < 0) throw new Error(`đoạn ${pi + 1} chưa được sửa nên không có bản gốc để khôi phục`);
      neu = list[ix].original;
    }
    if (neu === old) continue;
    const original = ix >= 0 ? list[ix].original : old;
    const entry = neu !== original ? { layer: L.name, chapter, paragraph: pi, original, previous: op.kind === 'set' ? old : null, updated_at: now() } : null;
    staged.push({ pi, old, neu, entry });
  }
  for (const s of staged) {
    const i = list.findIndex((e) => e.layer === L.name && e.chapter === chapter && e.paragraph === s.pi);
    if (i >= 0) list.splice(i, 1);
    if (s.entry) list.push(s.entry);
    for (const a of anns) {
      if (a.chapter !== chapter || a.paragraph !== s.pi || (a.layer || 'orig') !== L.name) continue;
      const r = reanchor(a, s.old, s.neu);
      if (r === 'moved') out.moved++; else if (r === 'orphan') out.orphaned++;
    }
    if (L.orig) {
      ch.paragraphs[s.pi] = s.neu;
      for (const m of marks) if (m.chapter === chapter && m.paragraph === s.pi && m.snippet === snippetOf(s.old)) m.snippet = snippetOf(s.neu);
      for (const k of translations.keys()) {
        if (!k.startsWith(id + '|')) continue;
        const t = translations.get(k);
        if (t.chapters[chapter]?.[s.pi] && !(t.stale || []).some(([c, p]) => c === chapter && p === s.pi)) { (t.stale ||= []).push([chapter, s.pi]); if (!out.stale_langs.includes(t.lang)) out.stale_langs.push(t.lang); }
      }
    } else {
      tr.chapters[chapter][s.pi] = s.neu;
      tr.stale = (tr.stale || []).filter(([c, p]) => !(c === chapter && p === s.pi));
    }
    out.changes.push({ paragraph: s.pi, text: s.neu, edit: s.entry });
  }
  if (list.length) edits.set(id, list); else edits.delete(id);
  out.stale_langs.sort();
  out.annotations = clone(anns); out.bookmarks = clone(marks);
  return out;
}
const PROOF_DICT = [['teh', 'the', 'Gõ nhầm chữ'], ['recieve', 'receive', 'Sai chính tả'], ['wrold', 'world', 'Sai chính tả'], ['  ', ' ', 'Thừa dấu cách'], ['khong', 'không', 'Thiếu dấu']];
function mockFixes(text) {
  const found = [];
  for (const [bad, good, why] of PROOF_DICT) {
    const re = bad.trim() ? new RegExp(`(?<![\\p{L}\\p{N}])${bad}(?![\\p{L}\\p{N}])`, 'gu') : new RegExp(bad, 'g');
    for (const m of text.matchAll(re)) found.push({ start: m.index, end: m.index + bad.length, find: bad, replace: good, reason: why });
  }
  found.sort((a, b) => a.start - b.start);
  const out = []; let last = 0;
  for (const f of found) if (f.start >= last) { out.push(f); last = f.end; }
  return out;
}
function needAi() { if (settings.translator === 'google' || !settings.translator) throw new Error(NEEDS_AI); }
let proofCancel = false;

function trOf(id, lang) {
  const k = tkey(id, lang);
  if (!translations.has(k)) {
    const b = books.get(id);
    translations.set(k, { lang, chapter_titles: b.chapters.map(() => null), chapters: b.chapters.map((c) => c.paragraphs.map(() => null)) });
  }
  return translations.get(k);
}
function pct(id, lang = targetOf(id)) {
  const tr = trOf(id, lang); const b = books.get(id);
  let total = 0, done = 0;
  b.chapters.forEach((c, i) => c.paragraphs.forEach((_, j) => { total++; if (tr.chapters[i]?.[j]) done++; }));
  return total ? Math.round((done * 100) / total) : 0;
}
function meta(id) {
  const b = books.get(id);
  return {
    id, title: b.title, author: b.author, format: b.format, imported_at: b.imported_at,
    chapters: b.chapters.length,
    paragraphs: b.chapters.reduce((n, c) => n + c.paragraphs.length, 0),
    words: b.chapters.reduce((n, c) => n + c.paragraphs.reduce((m, t) => m + words(t), 0), 0),
    ocr_pages: b.ocr_pages,
    web: b.web ? { url: b.web.url, kind: b.web.kind, site: b.web.site, can_update: b.web.kind === 'serial' } : null,
    target_lang: targetOf(id),
    translations: [...translations.keys()].filter((k) => k.startsWith(id + '|')).map((k) => [k.split('|')[1], pct(id, k.split('|')[1])]).filter(([, p]) => p > 0),
    progress: progress.get(id) || null,
    chapter_paragraphs: b.chapters.map((c) => c.paragraphs.length),
    cover: b.cover ?? (['pdf', 'epub', 'kindle', 'image', 'images'].includes(b.format) ? null : false),
    language: b.language || null,
  };
}
function fakeTranslate(id, ci, pj, lang) {
  const vi = sampleVi.get(id);
  if (vi && lang === 'vi') return vi[ci].p[pj];
  return `(Bản dịch thử ${lang}) ` + books.get(id).chapters[ci].paragraphs[pj];
}
function fakeTitle(id, ci, lang) {
  const vi = sampleVi.get(id);
  return vi && lang === 'vi' ? vi[ci].t : `(Bản dịch thử ${lang}) ` + books.get(id).chapters[ci].title;
}
const clone = (o) => JSON.parse(JSON.stringify(o));

let cancelTr = false;
let cancelAb = false;
// Chuyển định dạng & Kindle (giả). ?kindle=0 → không có Kindle nào cắm; ?smtp=fail → máy chủ email từ chối đăng nhập.
let cancelConvert = false;
let convertBusy = false;
const kindleMail = { kindle_email: '', from_email: '', smtp_host: '', smtp_port: 587, smtp_security: 'starttls', smtp_user: '' };
let smtpPassword = null;   // chỉ để biết "đã lưu"; không bao giờ trả về UI
const mailCfg = () => ({ ...clone(kindleMail), passwordSaved: !!smtpPassword });
const qs = () => (typeof location !== 'undefined' ? location.search : '');

async function translateOne(id, ci, totalTodo, doneBefore, lang) {
  const tr = trOf(id, lang);
  const b = books.get(id);
  let done = doneBefore;
  if (!tr.chapter_titles[ci]) {
    await sleep(150); tr.chapter_titles[ci] = fakeTitle(id, ci, lang);
    emit('translate-progress', { bookId: id, chapter: ci, done, total: totalTodo, message: `Đang dịch chương ${ci + 1}`, items: [[-1, tr.chapter_titles[ci]]] });
  }
  for (let j = 0; j < b.chapters[ci].paragraphs.length; j++) {
    if (tr.chapters[ci][j]) continue;
    if (cancelTr) return { done, cancelled: true };
    await sleep(450);
    tr.chapters[ci][j] = fakeTranslate(id, ci, j, lang);
    done++;
    emit('translate-progress', { bookId: id, chapter: ci, done, total: totalTodo, message: `Đang dịch chương ${ci + 1}, đoạn ${j + 1}/${b.chapters[ci].paragraphs.length}`, items: [[j, tr.chapters[ci][j]]] });
  }
  return { done, cancelled: false };
}
function todoCount(id, chapters, lang) {
  const tr = trOf(id, lang);
  let n = 0;
  for (const ci of chapters) tr.chapters[ci].forEach((x) => { if (!x) n++; });
  return n;
}

// Sách "nhập mới" giả: nội dung tiếng Việt tự viết.
const IMPORT_TEXT = [
  ['Mở đầu', ['Đây là cuốn sách được nhập thử để xem tiến độ nhập và thẻ sách mới trong thư viện. Nội dung chỉ là văn bản mẫu do ứng dụng tạo ra.', 'Khi dùng thật, phần này sẽ là nội dung được tách ra từ file của bạn, đã ghép dòng và chia đoạn gọn gàng.']],
  ['Chương tiếp theo', ['Mỗi chương gồm nhiều đoạn văn. Đoạn văn là đơn vị nhỏ nhất để dịch, để nghe và để ghi nhớ vị trí đang đọc.', 'Bạn có thể bấm vào bất kỳ chương nào ở mục lục bên trái để chuyển tới đó.']],
];

// ---------------- invoke ----------------
export async function invoke(cmd, args = {}) {
  await sleep(40);
  if (cmd.startsWith('vocab_')) return vocabInvoke(cmd, args, settings);
  switch (cmd) {
    case 'get_settings': return clone(settings);
    case 'api_key_status': return keyStatus();
    case 'set_api_key': {
      if (!args.value || !args.value.trim()) throw new Error('Khóa trống. Hãy dán khóa API vào ô nhập.');
      mockKeys[args.name] = args.value.trim(); return keyStatus();
    }
    case 'clear_api_key': delete mockKeys[args.name]; return keyStatus();
    case 'cli_ai_detect': return [
      { id: 'claude', name: 'Claude CLI', path: String.raw`C:\Users\Ban\.local\bin\claude.exe`, version: '2.1.332 (Claude Code)', status: 'unchecked', message: null },
      { id: 'agy', name: 'Antigravity CLI', path: String.raw`C:\Users\Ban\AppData\Local\agy\bin\agy.exe`, version: '1.5.18', status: 'unchecked', message: null },
      { id: 'gemini', name: 'Gemini CLI', path: null, version: null, status: 'missing', message: null }];
    case 'cli_ai_check': {
      if (!settings.cli_consent?.[args.id]) throw new Error('Bạn chưa bật cho phép dùng CLI này để dịch.');
      await sleep(700); return { id: args.id, name: 'Claude CLI', path: String.raw`C:\Users\Ban\.local\bin\claude.exe`, version: '2.1.332 (Claude Code)', status: 'ready', message: null };
    }
    case 'open_url': window.open(args.url, '_blank', 'noopener'); return null;
    case 'save_settings': settings = clone(args.settings); return null;
    case 'ocr_status': {
      const tess = comps.find((c) => c.id === 'ocr-tesseract').installedVersion;
      const langs = comps.filter((c) => c.id.startsWith('tessdata-') && c.installedVersion).map((c) => c.id.slice(9));
      return { tesseract_path: tess ? 'C:/Users/Ban/AppData/Roaming/BookUp/components/ocr-tesseract/tesseract.exe' : null, tesseract_source: tess ? 'component' : null,
        tesseract_langs: tess ? langs : [], tessdata_installed: langs, tesseract_downloadable: true, ocrs_available: !!comps.find((c) => c.id === 'ocr-latin').installedVersion,
        windows_available: true, windows_langs: ['vi-VN', 'en-US'], needs_component: null,
        active: tess ? (langs.length ? `Tesseract (${langs.join('+')})` : 'Tesseract (chưa có gói ngôn ngữ)') : 'Windows OCR (mặc định)' };
    }
    case 'tts_voices': return {
      vieneu: vieneu.installed ? clone([...VIENEU_VOICES, ...vieneu.customVoices]) : [],
      kokoro: clone(KOKORO_VOICES),
      system: clone(SYSTEM_VOICES),
    };
    case 'third_party_licenses': return {
      installed: vieneu.installed,
      sections: vieneu.installed ? [
        { title: 'Tổng quan', text: 'Giấy phép của các thành phần trong gói giọng đọc BookUp.\n- espeak-ng (GPL-3.0-or-later): https://github.com/espeak-ng/espeak-ng\n- Python: giấy phép PSF.' },
        { title: 'espeak-ng.COPYING', text: 'GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n(… nội dung mô phỏng …)' },
        { title: 'kokoro-onnx-0.6.1', text: 'MIT License\n(… nội dung mô phỏng …)' },
      ] : [],
    };
    case 'components_list':
      // ?mock=norelease: giả lập máy chủ chưa phát hành manifest (404).
      if (/mock=norelease/.test(location.search)) throw new Error('no-release:Chưa có gói phát hành: máy chủ chưa có danh sách thành phần.\nchi tiết: máy chủ trả lỗi 404 Not Found cho https://github.com/khanhnv2901/bookup-release/releases/download/components/components.json');
      return { components: clone(comps), installing: compBusy, platform: 'windows-x86_64' };
    case 'component_install':
      if (/mock=norelease/.test(location.search)) { const id = args.id; compBusy = id; setTimeout(() => { compBusy = null; emit('component-done', { id, ok: false, error: 'no-release:Chưa có gói phát hành: máy chủ chưa có danh sách thành phần.\nchi tiết: máy chủ trả lỗi 404 Not Found cho https://github.com/khanhnv2901/bookup-release/releases/download/components/components.json', cancelled: false }); }, 400); return null; }
      if (compBusy) throw new Error(`Đang tải "${compBusy}", vui lòng chờ xong hoặc hủy trước.`);
      compBusy = args.id; compCancel = false; compInstallMock(args.id); return null;
    case 'component_cancel': compCancel = true; return null;
    case 'component_remove': {
      const c = comps.find((x) => x.id === args.id); const freed = c.installedBytes;
      Object.assign(c, { installedVersion: null, state: 'absent', installedBytes: 0 });
      if (c.id === 'voice-vieneu') { vieneu.installed = false; vieneu.running = false; }
      if (c.id === 'voice-en-kokoro') { kokoro.installed = false; kokoro.running = false; }
      return freed;
    }
    case 'take_pending_open_files': return [];
    case 'check_update': return null;
    case 'install_update': return null;
    case 'skip_update_version': return null;
    case 'library_info': return { root: libRoot, defaultRoot: MOCK_DEFAULT_ROOT, isDefault: libRoot === MOCK_DEFAULT_ROOT, files: 42, bytes: 23_400_000 };
    case 'library_move': libraryMoveMock(args.path); return null;
    case 'library_move_cancel': libCancel = true; return null;
    case 'restart_app': console.info('[mock] restart_app'); location.reload(); return null;
    case 'first_run': { const v = firstRunPending; firstRunPending = false; return v; }
    case 'vieneu_status': return vieneuStatus();
    case 'vieneu_setup':
      if (vieneu.installing) throw new Error('VieNeu đang được cài, vui lòng chờ.');
      vieneu.installing = true; vieneu.running = false; vieneuSetupMock(); return null;
    case 'vieneu_start': await vieneuEnsure(); return vieneuStatus();
    case 'vieneu_add_voice': {
      await vieneuEnsure(); await sleep(800);
      const nm = String(args.name || '').trim();
      if (!nm) throw new Error('Hãy đặt tên cho giọng.');
      if (!vieneu.customVoices.some((v) => v.id === nm)) vieneu.customVoices.push({ id: nm, label: nm, custom: true });
      return clone([...VIENEU_VOICES, ...vieneu.customVoices]);
    }
    case 'list_books': {
      const used = (m) => [m.progress?.opened_at, m.progress?.updated_at, m.imported_at].filter(Boolean).sort().pop() || '';
      return [...books.keys()].map(meta).sort((a, b) => used(b).localeCompare(used(a)));
    }
    case 'touch_book': {
      if (!books.has(args.id)) throw new Error('không tìm thấy sách ' + args.id);
      const p = progress.get(args.id) || { chapter: 0, paragraph: 0, updated_at: '' };
      progress.set(args.id, { ...p, opened_at: now(), ...(args.mode ? { mode: args.mode } : {}) });
      return null;
    }
    case 'get_cover': return mockCovers.get(args.id) || null;
    case 'ensure_cover': {
      const b = books.get(args.id);
      if (!b) throw new Error('không tìm thấy sách ' + args.id);
      if (mockCovers.has(args.id)) return true;
      await sleep(250);
      if (b.cover === false || !['pdf', 'epub', 'kindle', 'image', 'images'].includes(b.format)) { b.cover = false; return false; }
      mockCovers.set(args.id, mockCoverImage(b)); b.cover = true; return true;
    }
    case 'import_cancel': importCancelFlag = true; return null;
    // Test giao diện có thể chọn file khác bằng window.__MOCK_PICK_FILE__.
    case 'pick_book_file': return (typeof window !== 'undefined' && window.__MOCK_PICK_FILE__) || 'C:\\Users\\Ban\\Documents\\Tai_lieu_mau.txt';
    case 'pick_folder': return 'C:\\Users\\Ban\\Pictures\\Anh_scan_sach';
    case 'import_book': return importBook(args.path, args.skipPackPrompt);
    case 'web_preview': return webPreview(args.url);
    case 'web_import': return webImport(args);
    case 'web_update': return webUpdate(args.id);
    case 'web_window_hide': return null;
    case 'web_cancel': webCancelFlag = true; return null;
    case 'web_open_window': return webOpenWindow(args);
    case 'get_book': {
      const b = books.get(args.id);
      if (!b) throw new Error('Không tìm thấy sách.');
      return clone(b);
    }
    case 'get_book_meta': {
      if (!books.has(args.id)) throw new Error('không tìm thấy sách ' + args.id);
      return meta(args.id);
    }
    case 'list_edits': return clone(edits.get(args.id) || []);
    case 'edit_paragraph': return applyEdits(args.id, args.layer, args.chapter, [[args.paragraph, { kind: 'set', text: args.text }]]);
    case 'edit_paragraphs': return applyEdits(args.id, args.layer, args.chapter, args.items.map(([p, t]) => [p, { kind: 'set', text: t }]));
    case 'undo_paragraph_edit': return applyEdits(args.id, args.layer, args.chapter, [[args.paragraph, { kind: 'undo' }]]);
    case 'restore_paragraph_original': return applyEdits(args.id, args.layer, args.chapter, [[args.paragraph, { kind: 'restore' }]]);
    case 'translate_paragraph': {
      if (!books.get(args.id)?.chapters[args.chapter]?.paragraphs[args.paragraph]) throw new Error('Không có đoạn này.');
      await sleep(300);
      const t = trOf(args.id, args.lang);
      t.chapters[args.chapter][args.paragraph] = `(Dịch lại) ${books.get(args.id).chapters[args.chapter].paragraphs[args.paragraph]}`;
      t.stale = (t.stale || []).filter(([c, p]) => !(c === args.chapter && p === args.paragraph));
      return t.chapters[args.chapter][args.paragraph];
    }
    case 'proofread_text': { needAi(); proofCancel = false; await aiWaitMock(AI_DELAY || 400); return mockFixes(String(args.text || '')); }
    case 'proofread_chapter': {
      needAi();
      const L = parseLayer(args.layer); const b = books.get(args.id);
      const ch = b?.chapters[args.chapter]; if (!ch) throw new Error(`Không có chương ${args.chapter + 1} trong sách này.`);
      const src = L.orig ? ch.paragraphs : trOf(args.id, L.lang).chapters[args.chapter];
      const items = src.map((t, i) => [i, t]).filter(([, t]) => t && t.trim());
      if (!items.length) throw new Error('Chương này chưa có chữ nào để soát (bản dịch chưa có?).');
      proofCancel = false;
      const report = { paragraphs: [], checked: 0, total: items.length, cancelled: false, error: null };
      emit('proofread-progress', { bookId: args.id, chapter: args.chapter, done: 0, total: items.length });
      for (const [i, t] of items) {
        await sleep(150);
        if (proofCancel) { report.cancelled = true; break; }
        report.checked++;
        const fixes = mockFixes(t);
        if (fixes.length) report.paragraphs.push({ paragraph: i, text: t, fixes });
        emit('proofread-progress', { bookId: args.id, chapter: args.chapter, done: report.checked, total: items.length });
      }
      return report;
    }
    case 'cancel_proofread': proofCancel = true; return null;
    case 'open_book_bundle': {
      const b = books.get(args.id);
      if (!b) throw new Error('Không tìm thấy sách.');
      const target = targetOf(args.id);
      return clone({ book: b, meta: meta(args.id), target, translation: trOf(args.id, target), bookmarks: bookmarks.get(args.id) || [], annotations: annotations.get(args.id) || [], edits: edits.get(args.id) || [] });
    }
    case 'delete_book': edits.delete(args.id); for (const k of [...translations.keys()]) if (k.startsWith(args.id + '|')) translations.delete(k); books.delete(args.id); bookTarget.delete(args.id); progress.delete(args.id); bookmarks.delete(args.id); annotations.delete(args.id); return null;
    case 'get_translation': {
      if (!books.has(args.id)) throw new Error('Không tìm thấy sách.');
      return clone(trOf(args.id, args.lang || targetOf(args.id)));
    }
    case 'get_book_target': return targetOf(args.id);
    case 'set_book_target': {
      const b = books.get(args.id);
      if (args.lang && args.lang === (b.language || 'en')) throw new Error('Sách này đã là ngôn ngữ đó; hãy chọn ngôn ngữ đích khác.');
      if (args.lang) bookTarget.set(args.id, args.lang); else bookTarget.delete(args.id);
      return targetOf(args.id);
    }
    case 'translate_chapter': {
      cancelTr = false;
      const lang = args.lang || targetOf(args.id);
      const total = todoCount(args.id, [args.chapter], lang);
      await translateOne(args.id, args.chapter, total, 0, lang);
      return clone(trOf(args.id, lang));
    }
    case 'translate_book': {
      cancelTr = false;
      const id = args.id;
      const lang = args.lang || targetOf(id);
      const all = books.get(id).chapters.map((_, i) => i);
      const total = todoCount(id, all, lang);
      (async () => {
        let done = 0;
        try {
          for (const ci of all) {
            const r = await translateOne(id, ci, total, done, lang);
            done = r.done;
            if (r.cancelled) { emit('translate-done', { bookId: id, ok: false, error: 'Đã hủy. Phần đã dịch được giữ lại.' }); return; }
          }
          emit('translate-done', { bookId: id, ok: true });
        } catch (e) { emit('translate-done', { bookId: id, ok: false, error: String(e.message || e) }); }
      })();
      return null;
    }
    case 'cancel_translation': cancelTr = true; return null;
    case 'translate_text': await aiWaitMock(AI_DELAY || 500); return String(args.text || '').length > 40 || !args.text ? '(Bản dịch thử) Xin chào, đây là câu dịch mẫu.' : `(Bản dịch thử) ${args.text}`;
    case 'tts_speak': {
      // Chưa cài VieNeu: bản thật rơi về giọng Windows; mock bắt chước bằng speechSynthesis.
      const lang = args.lang || 'vi';
      const voice = args.voice || settings.tts_voices[lang] || '';
      if (voice.startsWith('kokoro:')) {
        if (!kokoro.installed) throw new Error('need-component:voice-en-kokoro:Chưa có giọng tiếng Anh (Kokoro). Hãy tải thành phần «Giọng tiếng Anh» (~190 MB).');
        if (!kokoro.running) { await sleep(1200); kokoro.running = true; }
      } else if (vieneuStatus().installed && !voice.startsWith('Microsoft')) await vieneuEnsure();
      const json = JSON.stringify({ text: args.text, voice, lang });
      const bytes = new TextEncoder().encode(json);
      return { mime: 'application/x-mock-speech', bytes };
    }
    case 'list_bookmarks': return clone(bookmarks.get(args.id) || []);
    case 'toggle_bookmark': {
      if (!books.has(args.id)) throw new Error('Không tìm thấy sách.');
      const v = bookmarks.get(args.id) || [];
      const i = v.findIndex((b) => b.chapter === args.chapter && b.paragraph === args.paragraph);
      if (i >= 0) v.splice(i, 1);
      else v.push({ chapter: args.chapter, paragraph: args.paragraph, snippet: String(args.snippet || '').replace(/\s+/g, ' ').slice(0, 160), created_at: now() });
      v.sort((a, b) => a.chapter - b.chapter || a.paragraph - b.paragraph);
      if (v.length) bookmarks.set(args.id, v); else bookmarks.delete(args.id);
      return clone(v);
    }
    case 'list_annotations': return clone(annotations.get(args.id) || []);
    case 'save_annotation': {
      if (!books.has(args.id)) throw new Error('Không tìm thấy sách.');
      const a = { ...args.annotation };
      if (a.start > a.end) throw new Error('Vùng tô không hợp lệ.');
      if (!['yellow', 'green', 'blue', 'pink'].includes(a.color)) throw new Error('Màu tô không hợp lệ: ' + a.color);
      if ([...(a.note || '')].length > 10000) throw new Error('Ghi chú quá dài (tối đa 10 000 ký tự).');
      const v = annotations.get(args.id) || [];
      if (!a.layer) a.layer = 'orig';
      if (!a.id) { a.id = Math.random().toString(36).slice(2, 14).padEnd(12, '0'); a.created_at = a.updated_at = now(); v.push(a); }
      else {
        const i = v.findIndex((x) => x.id === a.id);
        if (i < 0) throw new Error('Không tìm thấy ghi chú ' + a.id);
        a.created_at = v[i].created_at; a.updated_at = now(); v[i] = a;
      }
      v.sort((x, y) => x.chapter - y.chapter || x.paragraph - y.paragraph || x.start - y.start);
      annotations.set(args.id, v);
      return clone(a);
    }
    case 'delete_annotation': {
      const v = (annotations.get(args.id) || []).filter((x) => x.id !== args.annId);
      if (v.length) annotations.set(args.id, v); else annotations.delete(args.id);
      return clone(v);
    }
    case 'export_notes': {
      if (!(bookmarks.get(args.id) || []).length && !(annotations.get(args.id) || []).length) throw new Error('Sách này chưa có đánh dấu hay ghi chú nào.');
      await sleep(300);
      return `C:\\Users\\Ban\\Documents\\${books.get(args.id).title.replace(/\s+/g, '_')}_ghi_chu.md`;
    }
    case 'save_progress': progress.set(args.id, { ...(progress.get(args.id) || {}), chapter: args.chapter, paragraph: args.paragraph, updated_at: now() }); return null;
    case 'export_formats': return clone(FORMATS);
    case 'export_book': {
      if (args.mode !== 'original' && pct(args.id, args.lang || targetOf(args.id)) === 0) throw new Error('Sách chưa được dịch. Hãy dịch ít nhất một chương hoặc chọn nội dung "Bản gốc".');
      const f = FORMATS.find((x) => x.id === args.format);
      if (!f) throw new Error('Định dạng không được hỗ trợ.');
      await sleep(600);
      return `C:\\Users\\Ban\\Documents\\${f.group === 'disguise' ? 'Bao_cao_Q4_' : ''}${books.get(args.id).title.replace(/\s+/g, '_')}.${f.ext}`;
    }
    case 'export_audiobook': {
      if (args.mode === 'translated' && pct(args.id, args.lang || targetOf(args.id)) === 0) throw new Error('Sách chưa được dịch nên chưa thể tạo sách nói bản dịch.');
      cancelAb = false;
      const id = args.id; const b = books.get(id);
      const dir = `C:\\Users\\Ban\\Music\\${b.title.replace(/\s+/g, '_')}`;
      (async () => {
        for (let i = 0; i < b.chapters.length; i++) {
          if (cancelAb) { emit('audiobook-done', { bookId: id, ok: false, error: `Đã hủy sau chương ${i}. Các chương đã xong được giữ lại.` }); return; }
          emit('audiobook-progress', { bookId: id, chapter: i, total: b.chapters.length, message: `Đang tạo MP3 chương ${i + 1}/${b.chapters.length}` });
          await sleep(1100);
        }
        emit('audiobook-done', { bookId: id, ok: true, path: dir });
      })();
      return dir;
    }
    case 'cancel_audiobook': cancelAb = true; return null;
    case 'convert_formats': return clone(FORMATS.filter((f) => f.group === 'normal'));
    case 'convert_books': {
      const f = FORMATS.find((x) => x.id === args.format && x.group === 'normal');
      if (!f) throw new Error(`định dạng không dùng được khi chuyển hàng loạt: ${args.format}`);
      if (!args.ids?.length) throw new Error('Chưa chọn cuốn nào.');
      if (convertBusy) throw new Error('Đang chuyển định dạng một đợt khác.');
      convertBusy = true; cancelConvert = false;
      const ids = [...args.ids]; const total = ids.length;
      (async () => {
        let ok = 0, failed = 0, cancelled = false;
        for (let index = 0; index < total; index++) {
          if (cancelConvert) { cancelled = true; break; }
          const b = books.get(ids[index]); const title = b?.title || ids[index];
          emit('convert-progress', { index, total, bookId: ids[index], title, status: 'start', path: null, error: null });
          await sleep(350);
          if (args.mode !== 'original' && pct(ids[index]) === 0) {
            failed++;
            emit('convert-progress', { index, total, bookId: ids[index], title, status: 'error', path: null, error: `Sách chưa được dịch sang ${targetOf(ids[index])}. Hãy dịch trước hoặc chọn bản gốc.` });
          } else {
            ok++;
            const suffix = args.mode === 'translated' ? `-${targetOf(ids[index])}` : args.mode === 'bilingual' ? '-song-ngu' : '';
            emit('convert-progress', { index, total, bookId: ids[index], title, status: 'done', path: `${args.dir}\\${title.replace(/\s+/g, '-').toLowerCase()}${suffix}.${f.ext}`, error: null });
          }
        }
        convertBusy = false;
        emit('convert-done', { ok, failed, cancelled, dir: args.dir });
      })();
      return null;
    }
    case 'convert_cancel': cancelConvert = true; return null;
    case 'kindle_devices': await sleep(150); return /kindle=0/.test(qs()) ? [] : [{ root: 'E:\\', label: 'Kindle (E:\\)', version: 'Kindle 5.16.21 (4182730003)' }];
    case 'kindle_send_usb': {
      if (args.mode !== 'original' && pct(args.id) === 0) throw new Error('Sách chưa được dịch. Hãy dịch trước hoặc chọn bản gốc.');
      await sleep(400);
      return `${args.root}documents\\${books.get(args.id).title}.azw3`;
    }
    case 'kindle_mail_config': return mailCfg();
    case 'kindle_mail_save': {
      Object.assign(kindleMail, args.config);
      if (args.password) smtpPassword = '•';
      return mailCfg();
    }
    case 'kindle_mail_forget_password': smtpPassword = null; return mailCfg();
    case 'kindle_send_email': {
      if (!/@kindle\.(com|cn)$/i.test(kindleMail.kindle_email)) throw new Error('Địa chỉ Kindle phải có dạng ten@kindle.com.');
      if (!smtpPassword) throw new Error('Chưa lưu mật khẩu ứng dụng của email gửi đi.');
      await sleep(500);
      if (/smtp=fail/.test(qs())) throw new Error('Máy chủ email từ chối đăng nhập (535). Với Gmail, Outlook, Yahoo… hãy dùng mật khẩu ứng dụng (App Password), không phải mật khẩu đăng nhập thường.\n535 5.7.8 Username and Password not accepted');
      return kindleMail.kindle_email;
    }
    case 'reveal_path': console.info('[mock] reveal_path', args.path); return null;
    case 'set_window_fullscreen': console.info('[mock] set_window_fullscreen', args.on); return false;
    case 'set_window_disguise_icon': console.info('[mock] set_window_disguise_icon', args.on); return null;
    case 'set_window_title': console.info('[mock] set_window_title', args.title); return null;
    default: throw new Error(`Lệnh chưa được hỗ trợ trong chế độ mô phỏng: ${cmd}`);
  }
}

async function importBook(path, skipPackPrompt) {
  const lower = String(path).toLowerCase();
  // Tên file có chữ Hán / "tiếng trung" → mô phỏng gợi ý tải Tesseract + gói tiếng Trung.
  if (!skipPackPrompt && /[\u4e00-\u9fff]|tieng[ _-]?trung|chinese/.test(lower)) {
    const need = ['ocr-tesseract', 'tessdata-chi_sim'].filter((id) => !comps.find((c) => c.id === id).installedVersion);
    if (need.length) throw new Error(`need-ocr-pack:chi_sim:${need.join(',')}:Sách này có vẻ là sách scan tiếng Trung giản thể, nên cần tải thêm gói nhận diện chữ tương ứng để đọc.`);
  }
  // Kindle: tên có "drm" → mô phỏng sách khóa DRM; .kfx → định dạng riêng của Amazon.
  if (/\.(mobi|azw3?)$/.test(lower) && /drm/.test(lower)) {
    throw new Error('Sách có DRM, BookUp không mở được. BookUp chỉ đọc được sách Kindle không khóa DRM.');
  }
  if (/\.kfx$/.test(lower)) {
    throw new Error('Sách KFX là định dạng riêng của Amazon, BookUp không mở được. Nếu có bản MOBI, AZW3 hoặc EPUB không khóa DRM của sách, hãy nhập bản đó.');
  }
  if (/\.doc$/.test(lower)) {
    throw new Error('File .doc (Word 97-2003) chưa được hỗ trợ.\nHãy mở bằng Word và lưu thành .docx.');
  }
  const ocr = /\.(png|jpe?g|tiff?|bmp|webp|gif)$/.test(lower) || !/\.[a-z0-9]+$/.test(lower);
  if (ocr && !comps.find((c) => c.id === 'ocr-latin').installedVersion && !comps.find((c) => c.id === 'ocr-tesseract').installedVersion) {
    throw new Error('Chưa có mô hình nhận diện chữ. Hãy tải gói "Nhận diện chữ" (ocr-latin) trong Cài đặt > Nhận diện chữ (OCR), hoặc tải Tesseract ở đó.');
  }
  importCancelFlag = false;
  const steps = ocr ? ['read', 'ocr', 'layout'] : ['read', 'extract', 'layout'];
  const labels = { read: 'Đang đọc file', extract: 'Đang trích xuất văn bản', ocr: 'Đang nhận diện chữ (OCR)', layout: 'Đang dựng chương và đoạn' };
  const pages = ocr ? 6 : 4;
  for (const st of steps) {
    for (let i = 1; i <= pages; i++) {
      await sleep(180);
      if (importCancelFlag) { importCancelFlag = false; throw new Error('Đã hủy nhập sách.'); }
      emit('import-progress', { stage: st, current: i, total: pages, message: `${labels[st]} (${i}/${pages})` });
    }
  }
  const name = String(path).split(/[\\/]/).pop().replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ') || 'Sách mới';
  const id = `${name.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'sach'}-${Math.random().toString(16).slice(2, 8)}`;
  books.set(id, {
    id, title: name, author: null, source_file: path, format: ocr ? 'images' : (/\.(mobi|azw3?)$/.test(lower) ? 'kindle' : (lower.split('.').pop() || 'txt')),
    imported_at: now(), ocr_pages: ocr ? pages : 0,
    chapters: IMPORT_TEXT.map(([title, ps]) => ({ title, paragraphs: [...ps] })),
  });
  return meta(id);
}

// ---------------- đọc từ link (giả lập) ----------------
let webCancelFlag = false;
let importCancelFlag = false;
const mockCovers = new Map();   // id -> data URL
/** Địa chỉ ảnh bìa (data URL SVG) cho <img>; rỗng nếu chưa có. */
export function coverUrl(id) { return mockCovers.get(id) || ''; }
/** Ảnh bìa giả (SVG) cho sách mock có định dạng EPUB/PDF/ảnh. */
function mockCoverImage(b) {
  const hue = [...b.id].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 360, 7);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="360" height="540"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue},45%,38%)"/><stop offset="1" stop-color="hsl(${(hue + 40) % 360},50%,22%)"/></linearGradient></defs><rect width="360" height="540" fill="url(#g)"/><circle cx="260" cy="130" r="90" fill="hsla(${hue},60%,80%,.25)"/><rect x="40" y="380" width="220" height="10" fill="hsla(0,0%,100%,.7)"/><rect x="40" y="410" width="160" height="10" fill="hsla(0,0%,100%,.5)"/></svg>`;
  return 'data:image/svg+xml;base64,' + btoa(svg);
}
const WEB_PARAS = [
  'Buổi sáng hôm ấy, con phố nhỏ vẫn yên ắng như mọi ngày, chỉ có tiếng chổi tre quét lá xào xạc trước hiên nhà ông Tư.',
  'Cô bé đứng nép sau cánh cổng gỗ, hai tay ôm chặt chiếc cặp cũ, mắt dõi theo bóng người lạ đang đi dọc con ngõ hẹp.',
  'Người lạ dừng lại trước nhà, ngẩng nhìn tấm biển đã bạc màu, rồi khẽ gật đầu như vừa tìm ra điều mình đã tìm kiếm bấy lâu.',
  'Gió từ phía sông thổi lên mang theo mùi bùn non và tiếng chuông xa, khiến cả con ngõ bỗng trở nên lặng đi một nhịp.',
  'Ông Tư đặt chổi xuống, chậm rãi lau tay vào vạt áo, rồi hỏi bằng giọng khàn khàn quen thuộc: anh tìm ai ở đây?',
];
async function webPreview(url) {
  await sleep(700);
  // Dùng khi chụp màn hình / thử bằng dữ liệu thật: gán window.__MOCK_WEB_PREVIEW__ = <JSON từ `bookup import-url --preview`>.
  if (typeof window !== 'undefined' && window.__MOCK_WEB_PREVIEW__) return { existing_id: null, ...window.__MOCK_WEB_PREVIEW__ };
  const u = String(url);
  const base = { url: u, kind: 'article', title: '', site: null, author: null, lang: 'vi', first_chapter_title: null, paragraphs_preview: [], has_next: false, toc_count: null, toc_more: false, is_toc: false, epub: false, blocked: null, can_open_in_app: false, existing_id: null };
  for (const [id, b] of books) if (b.web && b.web.url === u) base.existing_id = id;
  if (/royalroad|cloudflare|blocked/i.test(u)) {
    return { ...base, kind: 'serial', site: 'royalroad.com', blocked: "Trang yêu cầu xác minh bạn không phải robot. Bấm 'Mở trang trong app' để tự xem.", can_open_in_app: true };
  }
  if (/gutenberg/i.test(u)) return { ...base, kind: 'book', lang: 'en', title: 'Pride and Prejudice', site: 'Project Gutenberg', author: 'Jane Austen', epub: true };
  if (/vnexpress|dantri|tuoitre|thanhnien|vietnamnet|bao/i.test(u)) {
    return { ...base, title: 'Con ngõ nhỏ và người lạ', site: 'VnExpress', author: 'Nguyễn Văn Thử', paragraphs_preview: WEB_PARAS };
  }
  return { ...base, kind: 'serial', title: 'Thử Nghiệm Truyện', site: 'truyenfull.vn', author: 'Tác Giả A', first_chapter_title: 'Chương 3: Người lạ', paragraphs_preview: WEB_PARAS, has_next: true, toc_count: 120 };
}
function mockWebBook(args, pv) {
  const n = args.mode === 'toc' ? Math.max(1, (args.to || 5) - (args.from || 1) + 1) : args.mode === 'chain' ? (args.max || 5) : 1;
  const name = pv.title || 'Bài web';
  const id = `${name.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'web'}-${Math.random().toString(16).slice(2, 8)}`;
  return { id, n, name };
}
async function webImport(args) {
  webCancelFlag = false;
  for (const [id, b] of books) if (b.web && b.web.url === args.url) return { meta: meta(id), notice: null, existing: true, added: 0 };
  const pv = await webPreview(args.url);
  if (pv.blocked) throw new Error('web-blocked:' + pv.blocked);
  const { id, n, name } = mockWebBook(args, pv);
  const take = Math.min(n, 12);
  const chapters = [];
  let notice = null;
  for (let i = 1; i <= take; i++) {
    if (webCancelFlag) { notice = `Đã dừng sau ${chapters.length} chương.`; break; }
    await sleep(350);
    emit('import-progress', { stage: 'web', current: i, total: take, message: `Đang lấy chương ${i}/${take}: Chương ${i}: Tên ${i}` });
    chapters.push({ title: pv.kind === 'article' ? name : `Chương ${i}: Tên ${i}`, paragraphs: [...WEB_PARAS] });
  }
  if (!chapters.length) throw new Error('Đã dừng.');
  books.set(id, {
    id, title: name, author: pv.author, source_file: args.url, format: 'web', imported_at: now(), ocr_pages: 0, language: 'vi', chapters,
    web: { url: args.url, kind: pv.kind === 'article' ? 'article' : 'serial', site: pv.site },
  });
  return { meta: meta(id), notice, existing: false, added: chapters.length };
}
async function webUpdate(id) {
  webCancelFlag = false;
  const b = books.get(id);
  if (!b || !b.web) throw new Error('Sách này không nhập từ link.');
  const have = b.chapters.length;
  const add = have >= 20 ? 0 : 2;
  for (let i = 1; i <= add; i++) {
    await sleep(500);
    emit('import-progress', { stage: 'web', current: i, total: add, message: `Đang lấy chương ${have + i}/${have + add}: Chương ${have + i}: Tên ${have + i}` });
    b.chapters.push({ title: `Chương ${have + i}: Tên ${have + i}`, paragraphs: [...WEB_PARAS] });
  }
  return { meta: meta(id), notice: null, existing: false, added: add };
}
async function webOpenWindow(args) {
  console.info('[mock] web_open_window', args.url);
  // Giả lập người dùng bấm "Lấy nội dung trang này" sau vài giây.
  setTimeout(async () => {
    const pv = await webPreview('https://truyen.example/chuong-1');
    const { id, name } = mockWebBook({ mode: 'single' }, pv);
    books.set(id, { id, title: name, author: pv.author, source_file: args.url, format: 'web', imported_at: now(), ocr_pages: 0, language: 'vi', chapters: [{ title: pv.first_chapter_title, paragraphs: [...WEB_PARAS] }], web: { url: args.url, kind: 'serial', site: 'truyen.example' } });
    emit('web-captured', { meta: meta(id), added: 1, notice: null, kind: 'serial', created: true });
  }, 2500);
  return null;
}

// ---------------- TTS giả bằng speechSynthesis ----------------
/** Đối tượng giống HTMLAudioElement. Nếu trình duyệt không có giọng thì giả lập thời lượng bằng bộ đếm giờ. */
class MockAudio {
  constructor(payload) {
    this.text = payload.text; this.voice = payload.voice || ''; this.langCode = payload.lang || '';
    this.playbackRate = 1; this.onended = null; this.onerror = null;
    this._timer = null; this._utt = null; this._paused = false; this._done = false; this._remain = 0;
    this.volume = 1; this._base = 0; this._t0 = 0; this._run = false;
  }
  /** Giả lập thời lượng/vị trí để thanh tiến độ trình phát có số liệu (~15 ký tự/giây). */
  get duration() { return Math.max(0.8, this.text.length / 15); }
  get currentTime() { return Math.min(this.duration, this._base + (this._run ? ((Date.now() - this._t0) / 1000) * this.playbackRate : 0)); }
  set currentTime(v) {
    this._base = Math.max(0, v); this._t0 = Date.now();
    if (!this._utt && !this._done) { clearTimeout(this._timer); this._remain = Math.max(100, ((this.duration - this._base) * 1000) / this.playbackRate); if (this._run) this._timer = setTimeout(() => this._finish(), this._remain); }
  }
  _finish() {
    if (this._done) return;
    this._done = true; this._run = false; this._base = this.duration; clearTimeout(this._timer);
    this.onended && this.onended();
  }
  async play() {
    if (this._done) { this._done = false; this._paused = false; this._utt = null; if (this._base >= this.duration) this._base = 0; }
    this._run = true; this._t0 = Date.now();
    const ss = typeof speechSynthesis !== 'undefined' ? speechSynthesis : null;
    if (this._paused && this._utt && ss) { this._paused = false; ss.resume(); return; }
    if (this._paused && !this._utt) { this._paused = false; this._timer = setTimeout(() => this._finish(), this._remain); return; }
    const lang = (this.voice.match(/^[a-z]{2}-[A-Z]{2}/) || [this.langCode === 'en' ? 'en-US' : 'vi-VN'])[0];
    const estimate = Math.max(800, (this.text.length / 15) * 1000 / this.playbackRate);
    const voices = ss ? ss.getVoices() : [];
    if (ss && voices.length) {
      const u = new SpeechSynthesisUtterance(this.text);
      u.lang = lang; u.rate = this.playbackRate; u.volume = this.volume;
      u.voice = voices.find((v) => v.lang === lang) || voices.find((v) => v.lang.startsWith(lang.slice(0, 2))) || null;
      u.onend = () => this._finish();
      u.onerror = (e) => { if (e.error === 'canceled' || e.error === 'interrupted') return; this._finish(); };
      this._utt = u; ss.cancel(); ss.speak(u);
      // phòng trường hợp onend không bao giờ bắn
      this._timer = setTimeout(() => { if (!ss.speaking) this._finish(); }, estimate + 4000);
    } else {
      this._remain = Math.max(100, ((this.duration - this._base) * 1000) / this.playbackRate); this._started = Date.now();
      this._timer = setTimeout(() => this._finish(), this._remain);
    }
  }
  pause() {
    this._base = this.currentTime; this._run = false;
    this._paused = true;
    if (this._utt && typeof speechSynthesis !== 'undefined') { speechSynthesis.pause(); clearTimeout(this._timer); }
    else { clearTimeout(this._timer); this._remain = Math.max(100, this._remain - (Date.now() - this._started)); this._started = Date.now(); }
  }
  stop() {
    this._base = this.currentTime; this._run = false; this._done = true; clearTimeout(this._timer);
    if (this._utt && typeof speechSynthesis !== 'undefined') speechSynthesis.cancel();
  }
}

export function createMockAudio(bytes) {
  return new MockAudio(JSON.parse(new TextDecoder().decode(bytes)));
}
