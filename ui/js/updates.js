// Cập nhật app (docs/DISTRIBUTION.md §7): hộp thoại khi có bản mới + nút "Kiểm tra cập nhật" trong Cài đặt.
import { api } from './api.js';
import { h, clear, toast, errMsg, splitError, $ } from './util.js';
import { fmtBytes } from './components.js';

let open = false;

/** Gắn một lần lúc khởi động: nghe event `update-available` do app tự phát. */
export function setupUpdates() {
  api.onUpdateAvailable((info) => showUpdateDialog(info));
}

/** Hỏi máy chủ cập nhật ngay (nút trong Cài đặt). Trả về true nếu có bản mới. */
export async function checkUpdateManually() {
  const info = await api.checkUpdate();
  if (info) showUpdateDialog(info); else toast('BookUp đã là bản mới nhất.', { kind: 'ok' });
  return !!info;
}

export function showUpdateDialog(info) {
  if (open) return;
  open = true;
  let off = () => {};
  const body = h('div');
  const back = h('div', { class: 'modal-back' }, h('div', { class: 'modal modal-sm', role: 'dialog', 'aria-modal': 'true' }, body));
  const close = () => { off(); open = false; back.remove(); };

  const ask = () => {
    clear(body);
    body.append(h('h2', null, `Có bản mới ${info.version}`),
      h('p', null, `Bạn đang dùng ${info.currentVersion}.`),
      info.notes ? h('pre', { class: 'code', style: { whiteSpace: 'pre-wrap', maxHeight: '200px', overflow: 'auto', padding: '8px 10px' } }, info.notes) : null,
      h('div', { class: 'modal-actions' },
        h('button', { class: 'btn', onclick: close }, 'Để sau'),
        h('button', { class: 'btn', onclick: async () => { try { await api.skipUpdateVersion(info.version); } catch { /* bỏ qua */ } close(); } }, 'Bỏ qua bản này'),
        h('button', { class: 'btn btn-primary', onclick: start }, 'Cập nhật & khởi động lại')));
  };
  const progress = (p) => {
    const pct = p?.total ? Math.floor((p.downloaded / p.total) * 100) : null;
    const txt = !p ? 'Đang chuẩn bị…' : p.phase === 'installing' ? 'Đang cài đặt…' : p.phase === 'done' ? 'Xong, đang khởi động lại…'
      : `Đang tải ${pct != null ? pct + '%' : fmtBytes(p.downloaded)}`;
    clear(body);
    body.append(h('h2', null, `Đang cập nhật lên ${info.version}`),
      h('div', { class: 'comp-prog' }, h('div', { class: 'bar' + (pct == null ? ' indet' : '') }, h('i', { style: { width: pct == null ? '' : pct + '%' } })), h('div', { class: 'msg' }, txt)),
      h('p', { class: 'hint' }, 'BookUp sẽ tự khởi động lại khi cài xong.'));
  };
  const start = async () => {
    progress(null);
    api.onUpdateProgress(progress).then((u) => { off = u; });
    try { await api.installUpdate(); }
    catch (e) {
      clear(body);
      body.append(h('h2', null, 'Không cập nhật được'), h('p', { class: 'result err', style: { whiteSpace: 'pre-wrap' } }, splitError(e).human),
        h('div', { class: 'modal-actions' }, h('button', { class: 'btn', onclick: close }, 'Đóng'), h('button', { class: 'btn btn-primary', onclick: start }, 'Thử lại')));
    }
  };
  $('#modals').append(back);
  ask();
}
