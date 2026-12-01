// Trạng thái dùng chung + bus sự kiện nội bộ của UI.
import { store } from './util.js';

export const state = {
  view: 'library',        // library | reader | settings | vocab
  prevView: 'library',
  vocabFrom: 'library',   // màn hình trước khi vào Từ vựng (nút Quay lại)
  settings: null,
  books: [],              // BookMeta[]
  book: null,             // Book đang đọc
  translation: null,      // Translation (lang đích) của sách đang đọc
  target: null,           // ngôn ngữ đích hiện hành của sách đang đọc (riêng từng cuốn)
  chapter: 0,
  visiblePara: 0,         // đoạn đầu tiên đang thấy trong vùng đọc (trình phát mở từ đây khi chưa phát gì)
  activePara: -1,         // đoạn đang được đọc to (chỉ số trong chương)
  mode: store.get('mode', 'original'),     // original | translated | bilingual
  theme: store.get('theme', 'light'),      // light | sepia | dark
  fontSize: store.get('fontSize', 19),
  tocOpen: store.get('tocOpen', true),
  lineHeight: store.get('lineHeight', 1.8),      // giãn dòng vùng đọc
  colWidth: store.get('colWidth', 'medium'),     // narrow | medium | wide
  biLayout: store.get('biLayout', 'cols'),       // song ngữ: stack (chồng) | cols (hai cột, khi cửa sổ đủ rộng)
  annotations: [],        // tô sáng / ghi chú của sách đang đọc (xem model.rs `Annotation`)
  edits: [],              // lịch sử sửa đoạn của sách đang đọc (xem edit.rs `ParaEdit`)
  bookmarks: [],          // đánh dấu trang của sách đang đọc [{chapter, paragraph, snippet, created_at}]
  zen: false,             // chế độ tập trung: ẩn thanh công cụ + mục lục
  skin: null,             // id skin đang bật
  panic: false,
  translating: null,      // { bookId, done, total, message } khi "Dịch cả sách" đang chạy
};

const handlers = new Map();
export function on(evt, fn) {
  if (!handlers.has(evt)) handlers.set(evt, new Set());
  handlers.get(evt).add(fn);
  return () => handlers.get(evt).delete(fn);
}
export function emit(evt, data) {
  (handlers.get(evt) || []).forEach((fn) => { try { fn(data); } catch (e) { console.error(e); } });
}

// ---------- nội dung chương theo chế độ xem ----------
export function chapterOriginal(ci = state.chapter) {
  return state.book?.chapters[ci]?.paragraphs || [];
}
export function chapterTranslated(ci = state.chapter) {
  return state.translation?.chapters?.[ci] || [];
}
export function chapterTitle(ci = state.chapter, mode = state.mode) {
  const orig = state.book?.chapters[ci]?.title || '';
  if (mode === 'original') return orig;
  return state.translation?.chapter_titles?.[ci] || orig;
}
export function isChapterTranslated(ci) {
  const t = chapterTranslated(ci);
  return t.length > 0 && t.every(Boolean);
}
export function hasAnyTranslation(ci = state.chapter) {
  return chapterTranslated(ci).some(Boolean);
}

/** Danh sách đoạn "phẳng" cho skin: 1-1 với đoạn gốc; chế độ dịch/song ngữ dùng bản dịch (thiếu thì lấy gốc). */
export function skinParagraphs(ci = state.chapter) {
  const o = chapterOriginal(ci);
  if (state.mode === 'original') return o.slice();
  const t = chapterTranslated(ci);
  return o.map((p, i) => t[i] || p);
}

/** Ngôn ngữ của bản gốc (Book.language, mặc định 'en' khi chưa nhận diện được) và của bản dịch. */
export const originalLang = () => state.book?.language || 'en';
export const targetLang = () => state.target || 'vi';

/** Ngôn ngữ đích chọn được: [mã, tên gốc (nhãn nút xem), cách gọi trong câu tiếng Việt]. */
export const LANGS = [
  ['vi', 'Tiếng Việt', 'tiếng Việt'], ['en', 'English', 'tiếng Anh'], ['fr', 'Français', 'tiếng Pháp'], ['de', 'Deutsch', 'tiếng Đức'],
  ['es', 'Español', 'tiếng Tây Ban Nha'], ['it', 'Italiano', 'tiếng Ý'], ['pt', 'Português', 'tiếng Bồ Đào Nha'], ['ru', 'Русский', 'tiếng Nga'],
  ['zh', '中文', 'tiếng Trung'], ['ja', '日本語', 'tiếng Nhật'], ['ko', '한국어', 'tiếng Hàn'], ['th', 'ไทย', 'tiếng Thái'],
];
/** Tên gốc của ngôn ngữ ("English"), dùng cho nhãn nút chế độ xem. */
export const langNative = (c) => LANGS.find(([k]) => k === c)?.[1] || String(c || '').toUpperCase();
/** Cách gọi trong câu: "tiếng Anh". */
export const langVi = (c) => LANGS.find(([k]) => k === c)?.[2] || `ngôn ngữ ${String(c || '').toUpperCase()}`;

/** Văn bản + ngôn ngữ + giọng cho TTS của đoạn i, theo chế độ đang xem. `voice` rỗng = backend chọn theo `lang`. */
export function ttsItem(ci, i, side) {
  const o = chapterOriginal(ci)[i];
  const t = chapterTranslated(ci)[i];
  const translated = state.mode !== 'original' && !!t && side !== 'orig';  // side 'orig': ép đọc bản gốc (khối gốc ở chế độ song ngữ)
  const lang = translated ? targetLang() : originalLang();
  return {
    text: translated ? t : o,
    translated,
    lang,
    voice: state.settings?.tts_voices?.[lang] || '',
  };
}
