// Hộp thoại Xuất: chọn nội dung (gốc/dịch/song ngữ) + định dạng (bản mềm / ngụy trang).
import { api } from './api.js';
import { state } from './state.js';
import { h, icon, toastError, errMsg, splitError, $ } from './util.js';

const MODES = [['original', 'Bản gốc'], ['translated', 'Bản dịch'], ['bilingual', 'Song ngữ']];

export async function openExportDialog(bookId, title) {
  let formats = [];
  try { formats = await api.exportFormats(); } catch (e) { toastError('Không tải được danh sách định dạng', e); return; }

  let mode = state.mode || 'original';
  let fmt = formats[0]?.id;
  let busy = false;
  const result = h('div');
  const modeSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Nội dung xuất' });
  const lists = h('div');
  const exportBtn = h('button', { class: 'btn btn-primary', onclick: run }, icon('download'), 'Xuất');
  const closeBtn = h('button', { class: 'btn', onclick: close }, 'Đóng');

  const back = h('div', { class: 'modal-back', onclick: (e) => { if (e.target === back) close(); } },
    h('div', { class: 'modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Xuất sách' },
      h('h2', null, 'Xuất sách'),
      h('p', null, title || ''),
      h('div', { class: 'fmt-group' }, h('h3', null, 'Nội dung'), modeSeg),
      lists, result,
      h('div', { class: 'modal-actions' }, closeBtn, exportBtn)));
  back.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } });
  $('#modals').append(back);

  function close() { back.remove(); }

  function paint() {
    modeSeg.replaceChildren(...MODES.map(([k, l]) => h('button', { class: k === mode ? 'on' : '', role: 'radio', 'aria-checked': String(k === mode), onclick: () => { mode = k; paint(); } }, l)));
    lists.replaceChildren(...[['normal', 'Bản mềm'], ['disguise', 'Ngụy trang (trông như tài liệu công việc)']].map(([g, label]) =>
      h('div', { class: 'fmt-group' }, h('h3', null, label),
        h('div', { class: 'fmt-list' }, formats.filter((f) => f.group === g).map((f) =>
          h('button', { class: 'fmt' + (f.id === fmt ? ' on' : ''), onclick: () => { fmt = f.id; paint(); } },
            h('b', null, f.label), h('span', null, f.description)))))));
  }
  paint();

  async function run() {
    if (busy) return;
    busy = true;
    exportBtn.disabled = true;
    exportBtn.replaceChildren(h('span', { class: 'spinner' }), 'Đang xuất…');
    result.replaceChildren();
    try {
      const path = await api.exportBook(bookId, fmt, mode);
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
