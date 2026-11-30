// Backend giả cho sổ từ vựng (lệnh vocab_*), cùng hợp đồng với src-tauri/src/vocab_cmds.rs.
// Có sẵn ~12 từ mẫu lấy từ truyện "The Lantern Keeper". Thêm ?vocab=2000 vào địa chỉ để nạp 2 000 từ (đo hiệu năng gạch chân).
import { SAMPLE_BOOKS } from './sample-data.js';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const DAY = 864e5;
const clone = (x) => JSON.parse(JSON.stringify(x));
const norm = (t) => String(t || '').trim().replace(/\s+/g, ' ').toLowerCase();
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const nid = () => Math.random().toString(36).slice(2, 14).padEnd(12, '0');

let store = null;

/** Mô phỏng `schedule()` của lõi (crates/bookup-core/src/vocab.rs) — giữ khớp công thức khi sửa một bên. */
export function schedule(e, g, at = Date.now()) {
  const n = { ...e };
  const ease0 = clamp(e.ease, 1.3, 3.0);
  const i = Math.max(0, e.interval_days);
  if (g === 1) { n.interval_days = 0; n.lapses = e.lapses + 1; n.reps = 0; n.ease = ease0 - 0.2; n.due = new Date(at + 10 * 60000).toISOString(); }
  else if (g === 2) { n.interval_days = Math.max(1, i * 1.2); n.reps = e.reps + 1; n.ease = ease0 - 0.15; }
  else if (g === 3) { n.interval_days = i === 0 ? 1 : i * ease0; n.reps = e.reps + 1; n.ease = ease0; }
  else { n.interval_days = i === 0 ? 3 : i * ease0 * 1.3; n.reps = e.reps + 1; n.ease = ease0 + 0.15; }
  n.ease = clamp(n.ease, 1.3, 3.0);
  if (g !== 1) n.due = new Date(at + n.interval_days * DAY).toISOString();
  return n;
}

function findExample(word) {
  const re = new RegExp(`\\b${word}\\b`, 'i');
  for (const b of SAMPLE_BOOKS) {
    for (let c = 0; c < b.chapters.length; c++) {
      const ps = b.chapters[c].p;
      for (let p = 0; p < ps.length; p++) {
        const m = re.exec(ps[p]);
        if (!m) continue;
        const sents = ps[p].match(/[^.!?]+[.!?]+["”’)]*/g) || [ps[p]];
        const sentence = (sents.find((s) => re.test(s)) || ps[p]).trim();
        const vi = b.vi?.[c]?.p?.[p] || '';
        return { sentence, translation: b.translatedChapters?.includes(c) ? vi : '', book_id: b.id, book_title: b.title, chapter: c, paragraph: p };
      }
    }
  }
  return null;
}

const SEED = [
  ['winch', 'tời', 'n. /wɪntʃ/ — máy tời quay tay để kéo vật nặng'],
  ['whitewashed', 'quét vôi trắng', 'adj. /ˈwaɪtwɒʃt/ — được phủ lớp vôi trắng'],
  ['lantern', 'đèn lồng, đèn bão', 'n. /ˈlæntən/ — đèn có khung bảo vệ ngọn lửa'],
  ['gossip', 'chuyện phiếm', 'n. /ˈɡɒsɪp/ — chuyện tầm phào về người khác'],
  ['spiral', 'xoắn ốc', 'adj. /ˈspaɪrəl/ — cuộn tròn dần ra hoặc vào'],
  ['horizon', 'chân trời', 'n. /həˈraɪzn/ — đường nơi trời và biển gặp nhau'],
  ['telescope', 'kính viễn vọng', 'n. /ˈtelɪskəʊp/'],
  ['deliberate', 'thong thả, có chủ ý', 'adj. /dɪˈlɪbərət/ — chậm rãi và cân nhắc'],
  ['rhythm', 'nhịp điệu', 'n. /ˈrɪðəm/'],
  ['harbour', '', ''],
  ['glittered', 'lấp lánh', 'v. (quá khứ) /ˈɡlɪtəd/ — của glitter'],
  ['cliffs', 'vách đá', 'n. số nhiều /klɪfs/'],
];

function seed() {
  const now = Date.now();
  const list = SEED.map(([term, meaning, detail], k) => {
    const ex = findExample(term) || { sentence: `This is a sample sentence with ${term} in it.`, translation: '', book_id: SAMPLE_BOOKS[0].id, book_title: SAMPLE_BOOKS[0].title, chapter: 0, paragraph: 0 };
    const e = { id: nid(), term, lang: 'en', meaning, detail, examples: [ex], created_at: new Date(now - k * 3600e3 * 5).toISOString(), due: new Date(now - 60e3).toISOString(), interval_days: 0, ease: 2.5, reps: 0, lapses: 0, suspended: false };
    if (k === 9) Object.assign(e, { due: new Date(now + 2 * DAY).toISOString(), interval_days: 2, reps: 2 });
    if (k === 10) Object.assign(e, { due: new Date(now + 20 * DAY).toISOString(), interval_days: 25, reps: 5, ease: 2.7 });
    if (k === 11) e.suspended = true;
    return e;
  });
  const n = Number(new URLSearchParams(location.search).get('vocab')) || 0;
  if (n > list.length) {
    // Mọi từ khác nhau trong các sách tiếng Anh mẫu (để có thật nhiều chỗ khớp khi đọc) rồi độn thêm từ giả cho đủ số lượng.
    const words = new Set(list.map((e) => e.term));
    for (const b of SAMPLE_BOOKS) {
      if (!b.vi) continue;
      for (const c of b.chapters) for (const p of c.p) for (const w of p.toLowerCase().match(/[a-z]{4,}/g) || []) { if (words.size < n) words.add(w); }
    }
    for (let k = 0; words.size < n; k++) words.add(`vocabword${k}`);
    for (const w of words) {
      if (list.some((e) => e.term === w)) continue;
      const ex = findExample(w) || { sentence: `Sample sentence for ${w}.`, translation: '', book_id: SAMPLE_BOOKS[0].id, book_title: SAMPLE_BOOKS[0].title, chapter: 0, paragraph: 0 };
      list.push({ id: nid(), term: w, lang: 'en', meaning: `nghĩa của ${w}`, detail: '', examples: [ex], created_at: new Date(now - list.length * 60e3).toISOString(), due: new Date(now + 3 * DAY).toISOString(), interval_days: 3, ease: 2.5, reps: 1, lapses: 0, suspended: false });
    }
    // Vài cụm nhiều từ để thử khớp cụm.
    list.push({ id: nid(), term: 'the edge of the map', lang: 'en', meaning: 'rìa bản đồ', detail: '', examples: [], created_at: new Date(now).toISOString(), due: new Date(now + DAY).toISOString(), interval_days: 1, ease: 2.5, reps: 1, lapses: 0, suspended: false });
  }
  return list;
}

const db = () => (store ||= seed());
const isDue = (e, at = Date.now()) => !e.suspended && new Date(e.due).getTime() <= at;
const stats = () => ({ total: db().length, due: db().filter((e) => isDue(e)).length, learned: db().filter((e) => e.interval_days >= 21).length, suspended: db().filter((e) => e.suspended).length });
const full = (p) => ({ id: '', term: '', lang: 'en', meaning: '', detail: '', examples: [], created_at: new Date().toISOString(), due: new Date().toISOString(), interval_days: 0, ease: 2.5, reps: 0, lapses: 0, suspended: false, ...p });
const MEANINGS = { resilient: 'kiên cường', lantern: 'đèn lồng', keeper: 'người giữ', harbour: 'bến cảng', gossip: 'chuyện phiếm' };

/** Trả `undefined` nếu `cmd` không phải lệnh vocab_*. `settings` là cài đặt hiện hành của mock (để biết dịch vụ dịch). */
export async function vocabInvoke(cmd, args, settings) {
  switch (cmd) {
    case 'vocab_list': await sleep(30); return clone([...db()].sort((a, b) => b.created_at.localeCompare(a.created_at)));
    case 'vocab_stats': return stats();
    case 'vocab_due': return clone(db().filter((e) => isDue(e)).sort((a, b) => a.due.localeCompare(b.due)));
    case 'vocab_add': {
      const e = full(args.entry); e.term = e.term.trim().replace(/\s+/g, ' ');
      if (!e.term) throw new Error('Từ trống.');
      const old = db().find((x) => x.lang === e.lang && norm(x.term) === norm(e.term));
      if (old) {
        for (const x of e.examples) if (old.examples.length < 5 && !old.examples.some((o) => o.sentence === x.sentence)) old.examples.push(x);
        if (!old.meaning.trim()) old.meaning = e.meaning;
        if (!old.detail.trim()) old.detail = e.detail;
        return clone(old);
      }
      e.id = nid(); e.examples = e.examples.slice(0, 5); db().push(e);
      return clone(e);
    }
    case 'vocab_update': {
      const i = db().findIndex((x) => x.id === args.entry.id);
      if (i < 0) throw new Error('Không tìm thấy từ này trong sổ.');
      db()[i] = { ...full(args.entry), created_at: db()[i].created_at, meaning: String(args.entry.meaning || '').trim() };
      return clone(db()[i]);
    }
    case 'vocab_delete': store = db().filter((x) => x.id !== args.id); return null;
    case 'vocab_review': {
      const i = db().findIndex((x) => x.id === args.id);
      if (i < 0) throw new Error('Không tìm thấy từ này trong sổ.');
      if (![1, 2, 3, 4].includes(args.grade)) throw new Error('Mức ôn tập phải từ 1 đến 4.');
      db()[i] = schedule(db()[i], args.grade);
      return clone(db()[i]);
    }
    case 'vocab_preview': {
      const e = db().find((x) => x.id === args.id);
      if (!e) throw new Error('Không tìm thấy từ này trong sổ.');
      const at = Date.now();
      return [1, 2, 3, 4].map((g) => (new Date(schedule(e, g, at).due).getTime() - at) / DAY);
    }
    case 'vocab_lookup': {
      await sleep(700);
      if (/lỗi|error/i.test(args.term)) throw new Error('Không kết nối được tới Google Dịch. Hãy kiểm tra Internet rồi thử lại.\nchi tiết: mock');
      const m = MEANINGS[norm(args.term)] || `(nghĩa thử) ${args.term}`;
      const llm = settings && !['google', undefined].includes(settings.translator);
      return { meaning: m, detail: llm ? `n. /ˈsæmpl/ — giải thích mẫu theo ngữ cảnh: “${String(args.sentence || '').slice(0, 60)}…”` : '' };
    }
    case 'vocab_export': {
      if (!db().length) throw new Error('Sổ từ vựng đang trống.');
      await sleep(300);
      if (!['csv', 'anki'].includes(args.format)) throw new Error('Định dạng xuất phải là csv hoặc anki.');
      return args.format === 'csv' ? 'C:\\Users\\Ban\\Documents\\tu-vung.csv' : 'C:\\Users\\Ban\\Documents\\tu-vung-anki.txt';
    }
    default: return undefined;
  }
}
