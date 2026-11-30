// Cập nhật app (docs/DISTRIBUTION.md §7): hộp thoại khi có bản mới + nút "Kiểm tra cập nhật" trong Cài đặt.
import { api } from './api.js';
import { h, toast, splitError, openModal } from './util.js';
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
  const m = openModal({
    title: `Có bản mới ${info.version}`,
    onClose: () => { off(); open = false; },
  });
  const close = () => m.close();

  const ask = () => {
    m.set({
      title: `Có bản mới ${info.version}`, closeGuard: null,
      content: [h('p', null, `Bạn đang dùng ${info.currentVersion}.`),
        info.notes ? h('pre', { class: 'code', style: { whiteSpace: 'pre-wrap', maxHeight: '200px', overflow: 'auto', padding: '8px 10px' } }, info.notes) : null],
      actions: [
        { label: 'Để sau', onClick: close },
        { label: 'Bỏ qua bản này', onClick: async () => { try { await api.skipUpdateVersion(info.version); } catch { /* bỏ qua */ } close(); } },
        { label: 'Cập nhật & khởi động lại', kind: 'primary', onClick: start },
      ],
    });
    m.focusFirst();
  };
  const progress = (p) => {
    const pct = p?.total ? Math.floor((p.downloaded / p.total) * 100) : null;
    const txt = !p ? 'Đang chuẩn bị…' : p.phase === 'installing' ? 'Đang cài đặt…' : p.phase === 'done' ? 'Xong, đang khởi động lại…'
      : `Đang tải ${pct != null ? pct + '%' : fmtBytes(p.downloaded)}`;
    m.set({
      title: `Đang cập nhật lên ${info.version}`,
      closeGuard: () => ({ block: true }), // đang cài đặt: không ngắt giữa chừng
      content: [h('div', { class: 'comp-prog' }, h('div', { class: 'bar' + (pct == null ? ' indet' : '') }, h('i', { style: { width: pct == null ? '' : pct + '%' } })), h('div', { class: 'msg', role: 'status' }, txt)),
        h('p', { class: 'hint' }, 'BookUp sẽ tự khởi động lại khi cài xong.')],
      actions: [],
    });
  };
  const start = async () => {
    progress(null);
    api.onUpdateProgress(progress).then((u) => { off = u; });
    try { await api.installUpdate(); }
    catch (e) {
      m.set({
        title: 'Không cập nhật được', closeGuard: null,
        content: h('p', { class: 'result err', style: { whiteSpace: 'pre-wrap' } }, splitError(e).human),
        actions: [{ label: 'Đóng', onClick: close }, { label: 'Thử lại', kind: 'primary', onClick: start }],
      });
      m.focusFirst();
    }
  };
  ask();
}
