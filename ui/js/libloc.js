// Vị trí thư viện (docs/DISTRIBUTION.md §5 bước 2): hiện đường dẫn, đổi/di chuyển sang thư mục khác.
// Dùng ở wizard (bước "Thư viện") và Cài đặt › Thư viện.
import { api } from './api.js';
import { h, clear, icon, toast, toastError, confirmBox, splitError, openModal } from './util.js';
import { fmtBytes } from './components.js';

/** Khóa localStorage để wizard tiếp tục đúng bước sau khi app khởi động lại. */
export const WIZARD_RESUME_KEY = 'bookup.wizard.resume';

/**
 * Hỏi thư mục mới rồi di chuyển thư viện (có tiến độ). Xong thì mời khởi động lại.
 * `info` = kết quả libraryInfo(). `beforeRestart()` chạy ngay trước khi khởi động lại (vd lưu bước wizard).
 * Trả Promise<boolean>: true nếu đã di chuyển (app sắp khởi động lại).
 */
export async function chooseAndMoveLibrary(info, { beforeRestart } = {}) {
  let dir;
  try { dir = await api.pickFolder(); } catch (e) { toastError('Không mở được hộp thoại chọn thư mục', e); return false; }
  if (!dir) return false;
  const norm = (p) => p.replace(/[\\/]+$/, '').toLowerCase();
  if (norm(dir) === norm(info.root)) { toast('Đó đang là thư mục thư viện hiện tại.'); return false; }
  const hasData = info.files > 0;
  const ok = await confirmBox('Đổi thư mục thư viện',
    `Thư viện sẽ được chuyển sang:\n${dir}\n\n${hasData ? `Sẽ chép ${info.files} file (${fmtBytes(info.bytes)}), kiểm tra lại cho đủ rồi mới xóa bản cũ. ` : ''}Thư mục mới phải còn trống. BookUp sẽ khởi động lại sau khi xong.`,
    'Chuyển thư viện');
  if (!ok) return false;
  return runMove(dir, beforeRestart);
}

/** Hộp thoại tiến độ; resolve true khi di chuyển xong và đã bấm khởi động lại. */
function runMove(dir, beforeRestart) {
  return new Promise((resolve) => {
    let phase = 'copy'; let prog = null; let result = null;
    const offs = [];
    const m = openModal({
      title: 'Đang chuyển thư viện',
      onClose: (v) => {
        offs.forEach((o) => { try { o(); } catch { /* bỏ qua */ } });
        if (!result && v === undefined) Promise.resolve(api.libraryMoveCancel()).catch(() => {}); // Esc khi đang chép = hủy chuyển
        resolve(v === true);
      },
    });
    const paint = () => {
      if (!result) {
        const pct = prog && prog.bytesTotal > 0 ? Math.min(100, Math.floor((prog.bytesDone * 100) / prog.bytesTotal)) : 0;
        const label = { copy: 'Đang chép dữ liệu', verify: 'Đang kiểm tra bản chép', cleanup: 'Đang dọn thư mục cũ' }[phase] || 'Đang xử lý';
        m.set({
          title: 'Đang chuyển thư viện',
          // Chỉ hủy được ở giai đoạn chép; các giai đoạn sau không được ngắt giữa chừng.
          closeGuard: () => (phase === 'copy'
            ? { title: 'Hủy chuyển thư viện?', text: 'Dữ liệu cũ vẫn còn nguyên, phần đã chép sẽ bị bỏ.', okLabel: 'Hủy chuyển', danger: true }
            : { block: true }),
          content: [h('div', { class: 'comp-prog' },
            h('div', { class: 'bar' + (phase === 'copy' && pct ? '' : ' indet') }, h('i', { style: { width: phase === 'copy' ? pct + '%' : '' } })),
            h('div', { class: 'msg' }, `${label}${prog ? ` · ${prog.filesDone}/${prog.filesTotal} file · ${fmtBytes(prog.bytesDone)}/${fmtBytes(prog.bytesTotal)}` : '…'}`)),
          h('p', { class: 'hint' }, 'Đừng tắt BookUp trong lúc chuyển. Nếu có lỗi, dữ liệu cũ vẫn còn nguyên.')],
          actions: phase === 'copy' ? [{ label: 'Hủy', onClick: () => api.libraryMoveCancel() }] : [],
        });
      } else if (result.ok) {
        m.set({
          title: 'Đã chuyển xong',
          closeGuard: () => ({ block: true }), // bắt buộc khởi động lại để dùng thư mục mới
          content: [h('p', null, `Thư viện giờ nằm ở ${result.root}. BookUp cần khởi động lại để dùng thư mục mới.`),
            h('p', { class: 'hint', hidden: !result.leftover }, `Còn ${result.leftover} mục ở thư mục cũ chưa xóa được (đang được chương trình khác dùng); bạn có thể xóa tay sau.`)],
          actions: [{ label: 'Khởi động lại BookUp', kind: 'primary', onClick: async () => { try { beforeRestart?.(); await api.restartApp(); } catch (e) { toastError('Không khởi động lại được', e); } } }],
        });
      } else {
        m.set({
          title: 'Chưa chuyển được', closeGuard: null,
          content: [h('p', { class: 'result err', style: { whiteSpace: 'pre-wrap' } }, result.error || 'Không rõ lỗi'),
            h('p', { class: 'hint' }, 'Thư viện cũ vẫn nguyên vẹn và vẫn đang được dùng.')],
          actions: [{ label: 'Đóng', kind: 'primary', onClick: (mm) => mm.close(false) }],
        });
      }
      m.focusFirst();
    };
    paint();
    Promise.all([
      api.onLibraryMoveProgress((p) => { phase = p.phase; prog = p; paint(); }),
      api.onLibraryMoveDone((d) => { result = d; paint(); }),
    ]).then((u) => offs.push(...u)).then(() => api.libraryMove(dir)).catch((e) => { result = { ok: false, error: splitError(e).human }; paint(); });
  });
}

/** Khối "đường dẫn + nút Đổi" dùng chung. `onChanged(restarting)` gọi sau khi di chuyển. */
export function libraryBox(info, opts = {}) {
  return h('div', null,
    h('div', { class: 'status-box' },
      h('div', null, h('b', null, 'Thư mục hiện tại: '), h('span', { class: 'code', style: { wordBreak: 'break-all' } }, info.root)),
      h('div', { class: 'hint' }, `${info.files} file · ${fmtBytes(info.bytes)}${info.isDefault ? ' · vị trí mặc định' : ''}`)),
    h('div', { class: 'row-inline', style: { marginTop: '10px' } },
      h('button', { class: 'btn', onclick: () => chooseAndMoveLibrary(info, opts) }, icon('folder'), 'Đổi thư mục…'),
      info.isDefault ? null : h('button', { class: 'btn', onclick: () => resetToDefault(info, opts) }, 'Về vị trí mặc định'),
      h('button', { class: 'btn', onclick: () => api.revealPath(info.root).catch((e) => toastError('Không mở được thư mục', e)) }, 'Mở thư mục')));
}

async function resetToDefault(info, opts) {
  const ok = await confirmBox('Về vị trí mặc định', `Thư viện sẽ được chuyển lại về:\n${info.defaultRoot}\n\nBookUp sẽ khởi động lại sau khi xong.`, 'Chuyển về mặc định');
  if (!ok) return;
  await runMove(info.defaultRoot, opts.beforeRestart);
}

/** Panel trong Cài đặt. */
export function libraryPanel() {
  const box = h('div', null, h('div', { class: 'result' }, 'Đang đọc thông tin thư viện…'));
  api.libraryInfo().then((info) => { clear(box); box.append(libraryBox(info)); })
    .catch((e) => { clear(box); box.append(h('div', { class: 'result err' }, splitError(e).human)); });
  return h('section', { class: 'panel' }, h('h2', null, 'Thư viện'),
    h('p', { class: 'desc' }, 'Nơi lưu sách, bản dịch, cài đặt và các thành phần đã tải. Có thể chuyển sang ổ khác (vd ổ D:) nếu ổ C: đầy.'),
    box);
}
