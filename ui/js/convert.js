// Chuyển định dạng hàng loạt (kiểu Calibre): chọn nhiều sách → định dạng đích → thư mục → chạy nền, có tiến độ và nút dừng.
import { api } from './api.js';
import { state } from './state.js';
import { h, icon, toast, toastError, splitError, openModal } from './util.js';
import { fold } from './library.js';

const MODES = [['original', 'Bản gốc'], ['translated', 'Bản dịch'], ['bilingual', 'Song ngữ']];

export async function openConvertDialog(preselect = []) {
  let formats = [];
  try { formats = await api.convertFormats(); } catch (e) { toastError('Không tải được danh sách định dạng', e); return; }
  const books = [...state.books].sort((a, b) => a.title.localeCompare(b.title, 'vi'));
  const picked = new Set(preselect.filter((id) => books.some((b) => b.id === id)));
  let fmt = formats.find((f) => f.id === 'epub')?.id || formats[0]?.id;
  let mode = 'original';
  let dir = '';
  let query = '';
  let running = false;
  let unsub = [];

  const search = h('input', { type: 'search', id: 'cv-search', class: 'cv-search', placeholder: 'Lọc theo tên sách hoặc tác giả', autocomplete: 'off', spellcheck: 'false',
    'aria-label': 'Lọc danh sách sách', oninput: (e) => { query = e.target.value; paintBooks(); } });
  const list = h('div', { class: 'cv-books', role: 'group', 'aria-label': 'Sách cần chuyển' });
  const count = h('span', { class: 'cv-count', role: 'status', 'aria-live': 'polite' });
  const allBtn = h('button', { class: 'btn btn-sm', type: 'button', onclick: () => { visible().forEach((b) => picked.add(b.id)); paintBooks(); } }, 'Chọn tất cả');
  const noneBtn = h('button', { class: 'btn btn-sm', type: 'button', onclick: () => { visible().forEach((b) => picked.delete(b.id)); paintBooks(); } }, 'Bỏ chọn');
  const fmtList = h('div', { class: 'fmt-list', role: 'radiogroup', 'aria-label': 'Định dạng đích' });
  const modeSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Nội dung' });
  const dirText = h('span', { class: 'cv-dir', id: 'cv-dir' }, 'Chưa chọn thư mục');
  const dirBtn = h('button', { class: 'btn btn-sm', type: 'button', onclick: chooseDir }, icon('folder', 15), 'Chọn thư mục…');
  const bar = h('i', { style: { width: '0%' } });
  const barWrap = h('div', { class: 'bar', role: 'progressbar', 'aria-label': 'Tiến độ chuyển', 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': '0' }, bar);
  const status = h('div', { class: 'cv-status', role: 'status', 'aria-live': 'polite' });
  const results = h('ul', { class: 'cv-results', 'aria-label': 'Kết quả từng cuốn' });
  const runBox = h('div', { class: 'cv-run', hidden: true }, barWrap, status, results);
  const setup = h('div', { class: 'cv-setup' },
    h('div', { class: 'fmt-group' }, h('h3', null, 'Sách'),
      h('div', { class: 'row-inline cv-tools' }, search, allBtn, noneBtn, count), list),
    h('div', { class: 'fmt-group' }, h('h3', null, 'Định dạng đích'), fmtList),
    h('div', { class: 'fmt-group' }, h('h3', null, 'Nội dung'), modeSeg,
      h('p', { class: 'hint cv-hint' }, 'Bản dịch theo ngôn ngữ đích của từng cuốn; cuốn chưa dịch sẽ được báo riêng, các cuốn khác vẫn chuyển.')),
    h('div', { class: 'fmt-group' }, h('h3', null, 'Lưu vào'), h('div', { class: 'row-inline' }, dirBtn, dirText)));

  const startBtn = h('button', { class: 'btn btn-primary', type: 'button', onclick: start }, icon('convert'), 'Bắt đầu chuyển');
  const stopBtn = h('button', { class: 'btn', type: 'button', hidden: true, onclick: stop }, icon('stop', 15), 'Dừng');
  const closeBtn = h('button', { class: 'btn', type: 'button', onclick: () => m.requestClose() }, 'Đóng');
  const m = openModal({
    title: 'Chuyển định dạng', size: 'md', cls: 'convert-modal', closable: true,
    content: [setup, runBox], actions: [closeBtn, stopBtn, startBtn],
    // Đóng khi đang chạy: giữ đăng ký sự kiện để báo khi xong; không chạy thì hủy ngay.
    onClose: () => { if (running) toast('Việc chuyển định dạng vẫn chạy nền; BookUp sẽ báo khi xong.'); else unlisten(); },
  });

  function unlisten() {
    for (const u of unsub) Promise.resolve(u).then((f) => f?.());
    unsub = [];
  }
  function visible() {
    const q = fold(query.trim());
    return q ? books.filter((b) => fold(`${b.title} ${b.author || ''}`).includes(q)) : books;
  }
  function paintBooks() {
    const vis = visible();
    list.replaceChildren(...(vis.length ? vis.map((b) => {
      const id = `cv-b-${b.id}`;
      return h('label', { class: 'cv-book', for: id },
        h('input', { type: 'checkbox', id, checked: picked.has(b.id), disabled: running, onchange: (e) => { if (e.target.checked) picked.add(b.id); else picked.delete(b.id); syncCount(); } }),
        h('span', { class: 'cv-title' }, b.title), b.author ? h('span', { class: 'cv-author' }, b.author) : null);
    }) : [h('p', { class: 'hint' }, 'Không có sách khớp bộ lọc.')]));
    syncCount();
  }
  function syncCount() {
    count.textContent = `Đã chọn ${picked.size}/${books.length} cuốn`;
    startBtn.disabled = running || picked.size === 0 || !dir || !fmt;
  }
  function paintOptions() {
    fmtList.replaceChildren(...formats.map((f) => h('button', { type: 'button', class: 'fmt' + (f.id === fmt ? ' on' : ''), role: 'radio', 'aria-checked': String(f.id === fmt), 'data-fmt': f.id, disabled: running,
      onclick: () => { fmt = f.id; paintOptions(); syncCount(); } }, h('b', null, f.label), h('span', null, f.description))));
    modeSeg.replaceChildren(...MODES.map(([k, l]) => h('button', { type: 'button', class: k === mode ? 'on' : '', role: 'radio', 'aria-checked': String(k === mode), disabled: running,
      onclick: () => { mode = k; paintOptions(); } }, l)));
  }
  async function chooseDir() {
    try {
      const d = await api.pickFolder();
      if (d) { dir = d; dirText.textContent = d; syncCount(); }
    } catch (e) { toastError('Không chọn được thư mục', e); }
  }
  function setRunning(on) {
    running = on;
    stopBtn.hidden = !on;
    stopBtn.disabled = false;
    startBtn.hidden = on;
    search.disabled = on; allBtn.disabled = on; noneBtn.disabled = on; dirBtn.disabled = on;
    paintBooks(); paintOptions();
  }

  async function start() {
    if (running || !picked.size || !dir) return;
    const ids = books.filter((b) => picked.has(b.id)).map((b) => b.id);   // theo thứ tự hiển thị
    const total = ids.length;
    results.replaceChildren();
    status.textContent = `Đang chuẩn bị ${total} cuốn…`;
    bar.style.width = '0%'; barWrap.setAttribute('aria-valuenow', '0');
    runBox.hidden = false;
    setRunning(true);
    unlisten();
    unsub = [
      api.onConvertProgress((p) => {
        if (p.status === 'start') { status.textContent = `Đang chuyển ${p.index + 1}/${p.total}: ${p.title}`; return; }
        const pct = Math.round(((p.index + 1) / p.total) * 100);
        bar.style.width = `${pct}%`; barWrap.setAttribute('aria-valuenow', String(pct));
        results.append(p.status === 'done'
          ? h('li', { class: 'ok' }, icon('check', 15), h('span', null, p.title), h('span', { class: 'cv-path' }, p.path || ''))
          : h('li', { class: 'err' }, icon('x', 15), h('span', null, p.title), h('span', { class: 'cv-path' }, splitError(p.error).human)));
      }),
      api.onConvertDone((d) => {
        setRunning(false);
        startBtn.replaceChildren(icon('convert'), 'Chuyển lại');
        const parts = [`Xong: ${d.ok} cuốn thành công`];
        if (d.failed) parts.push(`${d.failed} cuốn lỗi`);
        if (d.cancelled) parts.push('đã dừng giữa chừng');
        status.replaceChildren(h('b', null, parts.join(', ') + '.'), ' ',
          d.ok ? h('button', { class: 'btn btn-sm', type: 'button', onclick: () => api.revealPath(d.dir).catch((e) => toastError('Không mở được thư mục', e)) }, icon('open', 15), 'Mở thư mục') : null);
        if (!m.el.isConnected) { toast(parts.join(', ') + '.'); unlisten(); }
      }),
    ];
    try {
      await api.convertBooks(ids, fmt, mode, dir);
    } catch (e) {
      setRunning(false);
      status.replaceChildren(h('span', { class: 'result err' }, splitError(e).human));
    }
  }
  async function stop() {
    stopBtn.disabled = true;
    status.textContent = 'Đang dừng sau cuốn hiện tại…';
    try { await api.convertCancel(); } catch (e) { toastError('Không dừng được', e); }
  }

  paintOptions();
  paintBooks();
  search.focus();
}
