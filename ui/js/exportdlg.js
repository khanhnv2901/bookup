// Hộp thoại Xuất: chọn nội dung (gốc/dịch/song ngữ) + định dạng (bản mềm / ngụy trang).
import { api } from './api.js';
import { exportAudiobookFor } from './player.js';
import { state, langNative } from './state.js';
import { h, icon, toastError, errMsg, splitError, $ } from './util.js';

const MODES = [['original', 'Bản gốc'], ['translated', 'Bản dịch'], ['bilingual', 'Song ngữ']];

export async function openExportDialog(bookId, title) {
  let formats = [];
  try { formats = await api.exportFormats(); } catch (e) { toastError('Không tải được danh sách định dạng', e); return; }

  // Bản dịch nào xuất: các ngôn ngữ đã có bản dịch của cuốn này (mặc định: đích hiện hành).
  const meta = await api.getBookMeta(bookId).catch(() => state.books.find((b) => b.id === bookId));
  const opened = state.book?.id === bookId;
  const target = (opened && state.target) || meta?.target_lang || 'vi';
  const have = (meta?.translations || []).filter(([, p]) => p > 0);
  let lang = have.some(([l]) => l === target) || !have.length ? target : have[0][0];
  const langList = [...new Set([...have.map(([l]) => l), lang])];
  let mode = state.mode || 'original';
  let fmt = formats[0]?.id;
  let busy = false;
  const result = h('div');
  const modeSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Nội dung xuất' });
  const lists = h('div');
  const langBox = h('div', { class: 'fmt-group' });
  const exportBtn = h('button', { class: 'btn btn-primary', onclick: run }, icon('download'), 'Xuất');
  const closeBtn = h('button', { class: 'btn', onclick: close }, 'Đóng');

  const back = h('div', { class: 'modal-back', onclick: (e) => { if (e.target === back) close(); } },
    h('div', { class: 'modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Xuất sách' },
      h('h2', null, 'Xuất sách'),
      h('p', null, title || ''),
      h('div', { class: 'fmt-group' }, h('h3', null, 'Nội dung'), modeSeg),
      langBox, lists, result,
      h('div', { class: 'modal-actions' }, closeBtn, exportBtn)));
  back.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } });
  $('#modals').append(back);

  function close() { back.remove(); }

  function paint() {
    // Ô chọn bản dịch: chỉ hiện khi xuất bản dịch / song ngữ.
    langBox.hidden = mode === 'original';
    langBox.replaceChildren(h('h3', null, 'Bản dịch'), h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Bản dịch nào' },
      langList.map((l) => {
        const pct = (meta?.translations || []).find(([k]) => k === l)?.[1];
        return h('button', { class: l === lang ? 'on' : '', role: 'radio', 'aria-checked': String(l === lang), onclick: () => { lang = l; paint(); } },
          langNative(l) + (pct != null ? ` · ${pct}%` : ' · chưa dịch'));
      })));
    modeSeg.replaceChildren(...MODES.map(([k, l]) => h('button', { class: k === mode ? 'on' : '', role: 'radio', 'aria-checked': String(k === mode), onclick: () => { mode = k; paint(); } }, l)));
    lists.replaceChildren(...[['normal', 'Bản mềm'], ['disguise', 'Ngụy trang (trông như tài liệu công việc)']].map(([g, label]) =>
      h('div', { class: 'fmt-group' }, h('h3', null, label),
        h('div', { class: 'fmt-list' }, formats.filter((f) => f.group === g).map((f) =>
          h('button', { class: 'fmt' + (f.id === fmt ? ' on' : ''), onclick: () => { fmt = f.id; paint(); } },
            h('b', null, f.label), h('span', null, f.description)))))),
      h('div', { class: 'fmt-group' }, h('h3', null, 'Sách nói'),
        h('div', { class: 'fmt-list' }, h('button', { class: 'fmt', onclick: () => { close(); exportAudiobookFor(bookId, mode, lang); } },
          h('b', null, 'Sách nói (MP3)'), h('span', null, 'Mỗi chương một file MP3, đọc bằng giọng đã chọn trong Cài đặt')))));
  }
  paint();

  async function run() {
    if (busy) return;
    busy = true;
    exportBtn.disabled = true;
    exportBtn.replaceChildren(h('span', { class: 'spinner' }), 'Đang xuất…');
    result.replaceChildren();
    try {
      const path = await api.exportBook(bookId, fmt, mode, lang);
      if (!path) { result.replaceChildren(h('div', { class: 'result' }, 'Đã hủy lưu file.')); return; }
      result.replaceChildren(h('div', { class: 'done-box' }, h('b', null, 'Đã xuất xong. '), path,
        h('div', { style: { marginTop: '10px' } }, h('button', { class: 'btn btn-sm', onclick: () => api.revealPath(path).catch((e) => toastError('Không mở được thư mục', e)) }, icon('open', 15), 'Mở thư mục'))));
    } catch (e) {
      result.replaceChildren(h('div', { class: 'result err' }, splitError(e).human));
    } finally {
      busy = false;
      exportBtn.disabled = false;
      exportBtn.replaceChildren(icon('download'), 'Xuất');
    }
  }
}
