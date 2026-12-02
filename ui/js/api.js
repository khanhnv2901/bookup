// Lớp bọc duy nhất giữa UI và backend (hợp đồng: docs/DESIGN.md §7.3–7.4).
// Có window.__TAURI__ → gọi Tauri thật. Không có → dùng js/mock.js (xem UI bằng trình duyệt thường).

const T = typeof window !== 'undefined' ? window.__TAURI__ : undefined;
export const isMock = !(T && T.core && typeof T.core.invoke === 'function');

let mockMod = null;
async function mock() {
  if (!mockMod) mockMod = await import('./mock.js');
  return mockMod;
}

/** Gọi command; tham số camelCase. Lỗi luôn được ném dưới dạng Error có message tiếng Việt. */
async function call(cmd, args = {}) {
  try {
    if (!isMock) return await T.core.invoke(cmd, args);
    return await (await mock()).invoke(cmd, args);
  } catch (e) {
    throw e instanceof Error ? e : new Error(typeof e === 'string' ? e : JSON.stringify(e));
  }
}

/** Đăng ký sự kiện; callback nhận thẳng payload. Trả về hàm hủy đăng ký. */
async function on(event, cb) {
  if (!isMock) return T.event.listen(event, (e) => cb(e.payload));
  return (await mock()).listen(event, cb);
}

const WIN_LIKE = typeof navigator !== 'undefined' && /Windows|Android/i.test(navigator.userAgent);
/** WebView2 (Windows) và Android phục vụ giao thức tùy biến dạng http://<scheme>.localhost/…; macOS/Linux dạng <scheme>://localhost/…. `alt` = dạng còn lại (dự phòng). */
function coverUrl(id, alt = false) {
  const id2 = encodeURIComponent(id);
  if (isMock) return mockMod?.coverUrl(id) || '';
  return (WIN_LIKE !== alt) ? `http://bookup.localhost/cover/${id2}` : `bookup://localhost/cover/${id2}`;
}

export const api = {
  // ---- cài đặt & môi trường ----
  getSettings: () => call('get_settings'),
  saveSettings: (settings) => call('save_settings', { settings }),
  /** Trạng thái khóa API: { claude, openai, gemini: { saved, hint, storage }, file_fallback }. Không bao giờ có khóa đầy đủ. */
  apiKeyStatus: () => call('api_key_status'),
  setApiKey: (name, value) => call('set_api_key', { name, value }),
  clearApiKey: (name) => call('clear_api_key', { name }),
  openUrl: (url) => call('open_url', { url }),
  /** CLI AI cài sẵn: [{ id, name, path, version, status: missing|unchecked|needs-login|ready|error, message }]. */
  cliAiDetect: () => call('cli_ai_detect'),
  /** Gọi thử thật (cần đã bật cho phép CLI đó và đã lưu cài đặt). */
  cliAiCheck: (id) => call('cli_ai_check', { id }),
  ocrStatus: () => call('ocr_status'),
  ttsVoices: () => call('tts_voices'),
  // ---- thư viện ----
  listBooks: () => call('list_books'),
  getBookMeta: (id) => call('get_book_meta', { id }),
  /** Mở sách trong một lần gọi: { book, meta, target, translation, bookmarks, annotations }. */
  openBookBundle: (id) => call('open_book_bundle', { id }),
  pickBookFile: () => call('pick_book_file'),
  pickFolder: () => call('pick_folder'),
  importBook: (path, skipPackPrompt = false) => call('import_book', { path, skipPackPrompt }),
  /** Hủy lần nhập đang chạy; `importBook` khi đó ném lỗi "Đã hủy nhập sách." và không tạo sách. */
  importCancel: () => call('import_cancel'),
  /** Ghi nhận mở/rời sách cho dải "Tiếp tục đọc". mode: 'read' | 'listen' (bỏ trống = giữ nguyên). */
  touchBook: (id, mode) => call('touch_book', mode ? { id, mode } : { id }),
  /** Ảnh bìa đã lưu (data URL JPEG) hoặc null. */
  /** Địa chỉ ảnh bìa để gán thẳng vào <img src>: giao thức bookup:// do backend phục vụ (không qua base64). */
  coverUrl: (id, alt = false) => coverUrl(id, alt),
  getCover: (id) => call('get_cover', { id }),
  /** Sách cũ chưa có bìa: tạo từ file gốc (EPUB/PDF/ảnh) rồi trả data URL, hoặc null nếu không có. */
  ensureCover: (id) => call('ensure_cover', { id }),
  getBook: (id) => call('get_book', { id }),
  deleteBook: (id) => call('delete_book', { id }),
  saveProgress: (id, chapter, paragraph) => call('save_progress', { id, chapter, paragraph }),
  // ---- đánh dấu trang (lưu theo sách: bookmarks.json) ----
  listBookmarks: (id) => call('list_bookmarks', { id }),
  /** Bật/tắt đánh dấu ở đoạn; trả danh sách mới [{ chapter, paragraph, snippet, created_at }]. */
  toggleBookmark: (id, chapter, paragraph, snippet) => call('toggle_bookmark', { id, chapter, paragraph, snippet }),
  exportBookmarks: (id) => call('export_bookmarks', { id }),
  // ---- sổ từ vựng (lưu chung cả thư viện: vocab.json; docs/NOTES-VOCAB.md Phần B) ----
  vocabList: () => call('vocab_list'),
  /** Lưu từ; trùng (cùng ngôn ngữ, không phân biệt hoa thường) thì gộp ví dụ. Chỉ cần { term, lang, examples? }. Trả bản ghi đã lưu. */
  vocabAdd: (entry) => call('vocab_add', { entry }),
  vocabUpdate: (entry) => call('vocab_update', { entry }),
  vocabDelete: (id) => call('vocab_delete', { id }),
  /** Từ đến hạn ôn (không gồm từ đã thuộc). */
  vocabDue: () => call('vocab_due'),
  /** grade: 1 Quên, 2 Khó, 3 Nhớ, 4 Dễ. Trả bản ghi mới. */
  vocabReview: (id, grade) => call('vocab_review', { id, grade }),
  /** Số ngày tới lần ôn sau cho 4 mức [Quên, Khó, Nhớ, Dễ]. */
  vocabPreview: (id) => call('vocab_preview', { id }),
  /** { total, due, learned, suspended } */
  vocabStats: () => call('vocab_stats'),
  /** Tra nghĩa theo ngữ cảnh: { meaning, detail }. CÓ gọi mạng nếu dịch vụ là online: chỉ gọi sau khi người dùng bấm "Lưu từ". */
  vocabLookup: (term, sentence, from, to) => call('vocab_lookup', { term, sentence: sentence || '', from, to }),
  /** format: 'csv' | 'anki'. Trả đường dẫn file, hoặc null nếu người dùng bỏ qua hộp thoại lưu. */
  vocabExport: (format) => call('vocab_export', { format }),
  // ---- tô sáng và ghi chú (annotations.json) ----
  listAnnotations: (id) => call('list_annotations', { id }),
  /** annotation.id rỗng = thêm mới; có id = sửa. Trả bản đã lưu. */
  saveAnnotation: (id, annotation) => call('save_annotation', { id, annotation }),
  /** Trả danh sách còn lại. */
  deleteAnnotation: (id, annId) => call('delete_annotation', { id, annId }),
  /** Xuất đánh dấu + tô sáng + ghi chú ra .md; trả đường dẫn hoặc null nếu bỏ qua. */
  exportNotes: (id) => call('export_notes', { id }),
  // ---- sửa chữ trong sách + soát lỗi bằng AI (docs/EDITING.md) ----
  // layer: 'orig' (bản gốc) | 'trans:<lang>' (bản dịch). Mọi lệnh sửa trả EditOutcome:
  // { layer, chapter, changes: [{ paragraph, text, edit }], annotations, bookmarks, moved, orphaned, stale_langs }.
  listEdits: (id) => call('list_edits', { id }),
  editParagraph: (id, layer, chapter, paragraph, text) => call('edit_paragraph', { id, layer, chapter, paragraph, text }),
  /** items: [[đoạn, văn bản mới], …] — một lần ghi cho cả lô (duyệt đề xuất AI của cả chương). */
  editParagraphs: (id, layer, chapter, items) => call('edit_paragraphs', { id, layer, chapter, items }),
  /** Hoàn tác lần sửa gần nhất của đoạn. */
  undoParagraphEdit: (id, layer, chapter, paragraph) => call('undo_paragraph_edit', { id, layer, chapter, paragraph }),
  /** Khôi phục đoạn về bản gốc ban đầu (trước mọi lần sửa). */
  restoreParagraphOriginal: (id, layer, chapter, paragraph) => call('restore_paragraph_original', { id, layer, chapter, paragraph }),
  /** Dịch lại một đoạn có bản dịch cũ (bản gốc đã sửa). Trả bản dịch mới. */
  translateParagraph: (id, chapter, paragraph, lang) => call('translate_paragraph', { id, chapter, paragraph, lang }),
  /** AI đề xuất sửa cho đoạn đang gõ (không ghi gì): [{ start, end, find, replace, reason }] (vị trí UTF-16 trong `text`). */
  proofreadText: (id, layer, text) => call('proofread_text', { id, layer, text }),
  /** AI soát cả chương (không ghi gì): { paragraphs: [{ paragraph, text, fixes }], checked, total, cancelled, error }. Tiến độ: sự kiện proofread-progress. */
  proofreadChapter: (id, layer, chapter) => call('proofread_chapter', { id, layer, chapter }),
  cancelProofread: () => call('cancel_proofread'),
  onProofreadProgress: (cb) => on('proofread-progress', cb),
  // ---- đọc từ link (docs/WEB-IMPORT.md §5) ----
  /** Xem trước một link: { kind, title, site, author, first_chapter_title, paragraphs_preview, has_next, toc_count, toc_more, is_toc, epub, blocked, can_open_in_app, existing_id, url }. */
  webPreview: (url) => call('web_preview', { url }),
  /** mode: 'single' | 'chain' (max) | 'toc' (from, to). Trả { meta, notice, existing, added }. Tiến độ: sự kiện import-progress (stage 'web'). */
  webImport: (url, mode, opts = {}) => call('web_import', { url, mode, ...(opts.max ? { max: opts.max } : {}), ...(opts.from ? { from: opts.from } : {}), ...(opts.to ? { to: opts.to } : {}) }),
  webUpdate: (id, max) => call('web_update', max ? { id, max } : { id }),
  webCancel: () => call('web_cancel'),
  /** Mở cửa sổ "Mở trang trong app" (dự phòng khi trang chặn). bookId: thêm chương vào cuốn đã có. */
  webOpenWindow: (url, bookId) => call('web_open_window', bookId ? { url, bookId } : { url }),
  /** Ẩn/hiện cửa sổ "Mở trang trong app" (boss key). */
  webWindowHide: (hidden) => call('web_window_hide', { hidden }),
  // ---- dịch ----
  getTranslation: (id, lang) => call('get_translation', lang ? { id, lang } : { id }),
  translateChapter: (id, chapter, lang) => call('translate_chapter', lang ? { id, chapter, lang } : { id, chapter }),
  translateBook: (id, lang) => call('translate_book', lang ? { id, lang } : { id }),
  /** Ngôn ngữ đích hiện hành của một cuốn (riêng hoặc theo quy tắc mặc định trong Cài đặt). */
  getBookTarget: (id) => call('get_book_target', { id }),
  /** Đặt ngôn ngữ đích riêng cho một cuốn (lang rỗng = theo quy tắc mặc định). Trả về đích hiện hành. */
  setBookTarget: (id, lang) => call('set_book_target', lang ? { id, lang } : { id }),
  cancelTranslation: () => call('cancel_translation'),
  // GIẢ ĐỊNH NGOÀI HỢP ĐỒNG §7.3 (cho nút "Thử dịch" ở Cài đặt): translate_text { text } -> string
  translateText: (text, source, lang) => call('translate_text', { text, ...(source ? { source } : {}), ...(lang ? { lang } : {}) }),
  // ---- sách nói ----
  // VieNeu (docs/TTS-VieNeu.md §4)
  vieneuStatus: () => call('vieneu_status'),
  vieneuSetup: () => call('vieneu_setup'),
  vieneuStart: () => call('vieneu_start'),
  /** path trống → app mở hộp thoại chọn file audio mẫu. Trả về danh sách giọng mới. */
  vieneuAddVoice: (name, path) => call('vieneu_add_voice', path ? { name, path } : { name }),
  // ---- thành phần tải thêm (DESIGN §7.3) ----
  // ---- mở file từ hệ điều hành & cập nhật app (S6, DESIGN §7.3–7.4) ----
  takePendingOpenFiles: () => call('take_pending_open_files'),
  checkUpdate: () => call('check_update'),
  installUpdate: () => call('install_update'),
  skipUpdateVersion: (version) => call('skip_update_version', { version }),
  componentsList: () => call('components_list'),
  componentInstall: (id) => call('component_install', { id }),
  componentCancel: () => call('component_cancel'),
  componentRemove: (id) => call('component_remove', { id }),
  firstRun: () => call('first_run'),
  /** voice trống → backend chọn giọng theo `lang` (mã ISO, vd 'en', 'vi') từ cài đặt. */
  ttsSpeak: async (text, voice, lang) => {
    const r = await call('tts_speak', { text, ...(voice ? { voice } : {}), ...(lang ? { lang } : {}) });
    if (r && r.mime) return r; // mock: { mime, bytes }
    // Tauri thật: byte thô (ArrayBuffer) qua IPC nhị phân.
    const bytes = r instanceof Uint8Array ? r : new Uint8Array(r);
    return { mime: sniffAudioMime(bytes), bytes };
  },
  /** Nội dung LICENSES/ trong gói giọng đọc: { installed, sections: [{ title, text }] }. */
  thirdPartyLicenses: () => call('third_party_licenses'),
  // ---- vị trí thư viện (DISTRIBUTION §5) ----
  libraryInfo: () => call('library_info'),
  libraryMove: (path) => call('library_move', { path }),
  libraryMoveCancel: () => call('library_move_cancel'),
  restartApp: () => call('restart_app'),
  exportFormats: () => call('export_formats'),
  exportBook: (id, format, mode, lang) => call('export_book', lang ? { id, format, mode, lang } : { id, format, mode }),
  exportAudiobook: (id, mode, voice, lang) => call('export_audiobook', { id, mode, ...(voice ? { voice } : {}), ...(lang ? { lang } : {}) }),
  cancelAudiobook: () => call('cancel_audiobook'),
  // ---- chuyển định dạng hàng loạt & Kindle ----
  /** Định dạng dùng được khi chuyển hàng loạt (nhóm bản mềm). */
  convertFormats: () => call('convert_formats'),
  /** Chạy nền; tiến độ: onConvertProgress({ index, total, bookId, title, status: start|done|error, path, error }), xong: onConvertDone({ ok, failed, cancelled, dir }). */
  convertBooks: (ids, format, mode, dir) => call('convert_books', { ids, format, mode, dir }),
  convertCancel: () => call('convert_cancel'),
  /** Kindle đang cắm qua USB: [{ root, label, version }]. */
  kindleDevices: () => call('kindle_devices'),
  /** Chuyển sang AZW3 rồi chép vào documents/ của Kindle; trả đường dẫn trên Kindle. */
  kindleSendUsb: (id, mode, root) => call('kindle_send_usb', { id, mode, root }),
  /** { kindle_email, from_email, smtp_host, smtp_port, smtp_security, smtp_user, passwordSaved } — không bao giờ có mật khẩu. */
  kindleMailConfig: () => call('kindle_mail_config'),
  /** Lưu cấu hình; `password` (nếu có) chỉ vào kho mật khẩu hệ điều hành. */
  kindleMailSave: (config, password) => call('kindle_mail_save', password ? { config, password } : { config }),
  kindleMailForgetPassword: () => call('kindle_mail_forget_password'),
  /** Chuyển sang EPUB rồi gửi email tới địa chỉ Kindle; trả địa chỉ đã gửi. */
  kindleSendEmail: (id, mode) => call('kindle_send_email', { id, mode }),
  // ---- hệ thống ----
  revealPath: (path) => call('reveal_path', { path }),
  setWindowTitle: (title) => call('set_window_title', { title }),
  /** Trả về trạng thái toàn màn hình trước khi đổi. */
  setWindowFullscreen: (on) => call('set_window_fullscreen', { on }),
  setWindowDisguiseIcon: (on) => call('set_window_disguise_icon', { on }),

  // ---- sự kiện ----
  onImportProgress: (cb) => on('import-progress', cb),
  onTranslateProgress: (cb) => on('translate-progress', cb),
  onTranslateDone: (cb) => on('translate-done', cb),
  onVieneuSetupProgress: (cb) => on('vieneu-setup-progress', cb),
  onVieneuSetupDone: (cb) => on('vieneu-setup-done', cb),
  onOpenFiles: (cb) => on('open-files', cb),
  onUpdateAvailable: (cb) => on('update-available', cb),
  onUpdateProgress: (cb) => on('update-progress', cb),
  onComponentProgress: (cb) => on('component-progress', cb),
  onComponentDone: (cb) => on('component-done', cb),
  onAudiobookProgress: (cb) => on('audiobook-progress', cb),
  onAudiobookDone: (cb) => on('audiobook-done', cb),
  onConvertProgress: (cb) => on('convert-progress', cb),
  onConvertDone: (cb) => on('convert-done', cb),
  onLibraryMoveProgress: (cb) => on('library-move-progress', cb),
  onLibraryMoveDone: (cb) => on('library-move-done', cb),
  onFileDropped: (cb) => on('file-dropped', cb),
  /** Cửa sổ web đã lấy xong một trang: { meta, added, notice, kind, created }. */
  onWebCaptured: (cb) => on('web-captured', cb),
};

/** Nhận ra định dạng âm thanh từ phần đầu file (WAV = "RIFF", Ogg = "OggS", còn lại MP3). */
function sniffAudioMime(b) {
  const tag = String.fromCharCode(b[0] || 0, b[1] || 0, b[2] || 0, b[3] || 0);
  if (tag === 'RIFF') return 'audio/wav';
  if (tag === 'OggS') return 'audio/ogg';
  return 'audio/mpeg';
}

/**
 * Tạo đối tượng phát tiếng từ kết quả tts_speak { mime, bytes: Uint8Array }.
 * Trả về thứ giống HTMLAudioElement: play() → Promise, pause(), onended, onerror, playbackRate.
 * Mock trả mime 'application/x-mock-speech' → phát bằng speechSynthesis (trong mock.js).
 */
export async function makeAudio(res, keep = false) {
  if (res.mime === 'application/x-mock-speech') return (await mock()).createMockAudio(res.bytes);
  const url = URL.createObjectURL(new Blob([res.bytes], { type: res.mime }));
  const a = new Audio(url);
  a.preload = 'auto';
  a.preservesPitch = true; // đổi tốc độ bằng playbackRate nhưng giữ cao độ (VieNeu bỏ qua tham số speed)
  a.mozPreservesPitch = true; a.webkitPreservesPitch = true;
  if (!keep) a.addEventListener('ended', () => URL.revokeObjectURL(url), { once: true }); // keep: người gọi tự thu hồi (trình phát dùng lại audio trong cache)
  a._url = url;
  return a;
}
