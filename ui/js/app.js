// Điểm vào: khởi động, điều hướng giữa các màn hình, phím tắt toàn cục.
import { api, isMock } from './api.js';
import { state, on } from './state.js';
import { applyTheme } from './chrome.js';
import { renderLibrary, setupDrop, addFile, importPaths } from './library.js';
import { setupUpdates } from './updates.js';
import { renderReader, openBook, leaveReader, setupTranslateEvents, stepChapter } from './reader.js';
import { renderSettings } from './settings.js';
import { renderVocab, setupVocabView } from './vocab.js';
import { setupVocab } from './vocab-store.js';
import { setupPlayerEvents, paint as paintPlayer, playPause, isPlayerOpen, isPlaying, seekBy, skipNext, skipPrev } from './player.js';
import { setupDisguise, toggleBoss, cycleSkin, exitSkin, isSkinActive } from './disguise.js';
import { toastError, isTyping, $ } from './util.js';
import { initComponents } from './components.js';
import { runWizard } from './wizard.js';

async function show(view, opts = {}) {
  const leaving = state.view;
  if (leaving === 'reader' && view !== 'reader') {
    // Ghi lại lần mở gần nhất (và đang nghe hay đọc) cho dải "Tiếp tục đọc" ở Thư viện.
    if (state.book) api.touchBook(state.book.id, isPlayerOpen() && isPlaying() ? 'listen' : 'read').catch(() => {});
    leaveReader();
  }
  if (view === 'settings' && leaving !== 'settings') state.prevView = leaving;
  if (view === 'vocab' && leaving !== 'vocab' && leaving !== 'settings') state.vocabFrom = leaving;
  state.view = view;
  const host = $('#app');
  if (view === 'library') await renderLibrary(host);   // đang nghe thì phát tiếp, thanh phát thu gọn (player.js)
  else if (view === 'reader') renderReader(host, opts);
  else if (view === 'settings') await renderSettings(host);
  else if (view === 'vocab') await renderVocab(host, opts);
  paintPlayer();
}

async function boot() {
  applyTheme(state.theme);
  try { state.settings = await api.getSettings(); } catch (e) { toastError('Không đọc được cài đặt', e); }
  setupDrop();
  setupTranslateEvents();
  setupPlayerEvents();
  setupDisguise();
  setupVocab();
  setupVocabView();
  on('goto', ({ view, ...opts }) => show(view, opts));
  on('open-book', ({ id }) => { api.touchBook(id).catch(() => {}); openBook(id); });
  document.addEventListener('keydown', onKey, true);
  window.addEventListener('beforeunload', leaveReader);
  setupUpdates();   // chỉ đăng ký nghe event, không chờ mạng
  // File mở từ hệ điều hành: lấy file đến trước khi UI sẵn sàng, rồi nghe event cho các file sau.
  api.onOpenFiles(({ paths }) => { if (paths?.length) importPaths(paths, { openAfter: true }); });
  // Vẽ thư viện ngay; danh sách thành phần tải thêm khởi tạo song song, không chặn lần vẽ đầu.
  const comps = initComponents().catch((e) => console.error(e));
  await show('library');
  await comps;
  try { const first = await api.takePendingOpenFiles(); if (first?.length) importPaths(first, { openAfter: true }); } catch (e) { console.error(e); }
  try { if (await api.firstRun()) await runWizard(() => addFile()); } catch (e) { console.error(e); }
  if (isMock) console.info('[BookUp] Chạy với dữ liệu mô phỏng (không có window.__TAURI__).');
}

function modalOpen() { return !!$('#modals').firstChild; }

function onKey(e) {
  // Phím sếp: F12 luôn hoạt động; ` chỉ khi không đang gõ chữ (để gõ được dấu ` vào ô khóa API, URL…).
  const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
  if (plain && (e.key === 'F12' || ((e.key === '`' || e.code === 'Backquote') && !isTyping(e)))) {
    e.preventDefault(); e.stopPropagation();
    if (!e.repeat) toggleBoss();
    return;
  }
  if (e.ctrlKey && e.shiftKey && (e.key === 'D' || e.key === 'd')) { e.preventDefault(); cycleSkin(); return; }
  const skin = isSkinActive();
  if (state.panic) return;               // màn hình panic: chỉ phím sếp có tác dụng
  if (e.key === 'Escape' && skin) { e.preventDefault(); exitSkin(); return; }
  if (isTyping(e) || modalOpen() || e.ctrlKey || e.metaKey || e.altKey) return;
  if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && (skin || state.view === 'reader') && state.book) {
    const dir = e.key === 'ArrowRight' ? 1 : -1;
    // Trình phát đang mở: ←/→ lùi/tới 10 giây, Shift+←/→ đoạn trước/sau; ngoài ra giữ nguyên: chuyển chương.
    if (!skin && isPlayerOpen()) { e.preventDefault(); if (e.shiftKey) (dir > 0 ? skipNext : skipPrev)(); else seekBy(dir * 10); return; }
    e.preventDefault(); stepChapter(dir); return;
  }
  if (e.key === ' ' && (skin || (state.view === 'reader' && isPlayerOpen()))) {
    const tag = e.target.tagName;
    if (!skin && (tag === 'BUTTON' || tag === 'A')) return;
    e.preventDefault(); playPause();
  }
}

boot().catch((e) => { console.error(e); toastError('Khởi động thất bại', e); });
