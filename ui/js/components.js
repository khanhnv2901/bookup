// Thành phần tải thêm (docs/DISTRIBUTION.md §4–6): trạng thái dùng chung, hộp thoại "cần tải", thẻ trong Cài đặt.
import { api } from './api.js';
import { h, clear, icon, toast, toastError, errMsg, splitError, copyText, confirmBox, openModal } from './util.js';

export const VOICE_ID = 'voice-vieneu';
export const KOKORO_ID = 'voice-en-kokoro';

/** Lỗi "thiếu thành phần cần tải" từ backend (tiền tố `need-component:<id>:`) → { id, message } | null. */
export function needComponent(e) {
  const m = /^need-component:([\w-]+):([\s\S]*)$/.exec(String((e && e.message) || e || ''));
  return m ? { id: m[1], message: m[2] } : null;
}
export const OCR_ID = 'ocr-latin';
export const TESSERACT_ID = 'ocr-tesseract';
const isOcrId = (id) => id === OCR_ID || id === TESSERACT_ID || id.startsWith('tessdata-');

/** Lỗi "sách cần gói OCR" (tiền tố `need-ocr-pack:<mã>:<id,id>:`) → { lang, ids, message } | null. */
export function needOcrPack(e) {
  const m = /^need-ocr-pack:([\w]+):([\w,-]+):([\s\S]*)$/.exec(String((e && e.message) || e || ''));
  return m ? { lang: m[1], ids: m[2].split(','), message: m[3] } : null;
}

/** Trạng thái dùng chung giữa wizard, hộp thoại và màn hình Thành phần. */
export const comp = { list: [], installing: null, progress: null, error: null, noRelease: false, platform: '', loaded: false };

/** Lỗi "máy chủ chưa phát hành danh sách thành phần" (manifest 404): không phải lỗi đỏ, chỉ là trạng thái. */
export const isNoRelease = (e) => /^no-release:/.test(String((e && e.message) || e || ''));
const subs = new Set();
const waiters = new Map(); // id -> [{ resolve }]
let wired = false;

export function onChange(fn) { subs.add(fn); return () => subs.delete(fn); }
function notify() { subs.forEach((f) => { try { f(comp); } catch (e) { console.error(e); } }); }

export async function initComponents() {
  if (!wired) {
    wired = true;
    api.onComponentProgress((p) => { comp.progress = p; comp.installing = p.id; notify(); });
    api.onComponentDone(async (d) => {
      comp.installing = null; comp.progress = null;
      await refreshComponents();
      (waiters.get(d.id) || []).forEach((w) => w.resolve(d));
      waiters.delete(d.id);
    });
  }
  await refreshComponents();
}

export async function refreshComponents() {
  try {
    const r = await api.componentsList();
    comp.list = r.components; comp.installing = r.installing; comp.platform = r.platform; comp.error = null; comp.noRelease = false;
  } catch (e) { comp.error = errMsg(e); comp.noRelease = isNoRelease(e); }
  comp.loaded = true;
  notify();
}

export const find = (id) => comp.list.find((c) => c.id === id);
export const isInstalled = (id) => !!find(id)?.installedVersion;

/** Bắt đầu cài; Promise settle khi nhận component-done: { id, ok, error?, cancelled }. */
export function install(id) {
  return new Promise((resolve, reject) => {
    if (!waiters.has(id)) waiters.set(id, []);
    waiters.get(id).push({ resolve });
    api.componentInstall(id).then(() => { comp.installing = id; comp.progress = null; notify(); }).catch((e) => {
      waiters.set(id, (waiters.get(id) || []).filter((w) => w.resolve !== resolve));
      reject(e);
    });
  });
}

// ---------- định dạng ----------
const nf = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 });
export function fmtBytes(n) {
  if (!n) return '0 MB';
  if (n >= 1e9) return `${nf.format(n / 1e9)} GB`;
  return `${nf.format(Math.max(0.1, n / 1e6))} MB`;
}
function fmtEta(s) {
  if (s == null) return '';
  if (s < 60) return `còn ${Math.max(1, s)} giây`;
  if (s < 3600) return `còn ${Math.ceil(s / 60)} phút`;
  return `còn ${Math.floor(s / 3600)} giờ ${Math.ceil((s % 3600) / 60)} phút`;
}
/** Dung lượng cần tải cho hiển thị: gói + mô hình tải thêm. */
export function sizeText(c) {
  if (!c) return '';
  const total = (c.size || 0) + (c.extraDownloadMb || 0) * 1e6;
  return total ? `~${fmtBytes(total)}` : '';
}
export function progressText(p) {
  if (!p) return 'Đang chuẩn bị…';
  const pct = Math.floor(p.percent || 0);
  switch (p.phase) {
    case 'manifest': return 'Đang kiểm tra danh sách thành phần…';
    case 'download': {
      const sp = p.speedBps > 0 ? ` · ${nf.format(p.speedBps / 1e6)} MB/s` : '';
      return `Đang tải ${pct}%${sp}${p.etaSecs != null ? ` · ${fmtEta(p.etaSecs)}` : ''}`;
    }
    case 'verify': return 'Đang kiểm tra file…';
    case 'extract': return 'Đang giải nén và cài đặt…';
    case 'model': return pct > 0 ? `Đang tải mô hình giọng đọc ${pct}%…` : 'Đang nạp mô hình giọng đọc… (lần đầu có thể mất vài phút)';
    default: return 'Đang xử lý…';
  }
}
export function progressView(id) {
  const p = comp.progress && comp.progress.id === id ? comp.progress : null;
  const pct = p ? Math.floor(p.percent || 0) : 0;
  const indeterminate = !p || ['manifest', 'verify', 'extract'].includes(p.phase) || (p.phase === 'model' && !pct);
  return h('div', { class: 'comp-prog' },
    h('div', { class: 'bar' + (indeterminate ? ' indet' : '') }, h('i', { style: { width: indeterminate ? '' : pct + '%' } })),
    h('div', { class: 'msg' }, progressText(p)));
}

// ---------- hộp thoại "cần tải" ----------
/** Khung tiến độ chỉ vẽ lại phần tiến độ (không vẽ lại cả hộp thoại) để focus bàn phím không bị mất mỗi nhịp. */
function liveProgress(getId) {
  const host = h('div');
  const draw = () => { const id = getId(); clear(host); if (id) host.append(progressView(id)); };
  draw();
  return { host, draw };
}

/**
 * Hỏi rồi tải một thành phần, hiện tiến độ trong hộp thoại.
 * Trả Promise: 'done' (đã cài xong) | 'alt' (chọn phương án thay thế) | 'cancel'.
 */
export function installDialog(id, { title, intro, okLabel = 'Tải ngay', altLabel = null } = {}) {
  return new Promise((resolve) => {
    const c = find(id);
    const name = title || c?.title || (id === VOICE_ID ? 'giọng đọc tiếng Việt' : id);
    let off = () => {};
    let state = 'ask';
    let errText = '';
    let prog = null;
    const m = openModal({
      title: `Cần tải ${name}`,
      onClose: (v) => { off(); resolve(v || 'cancel'); },
    });
    const close = (v) => m.close(v);

    const start = async () => {
      state = 'run'; errText = ''; paint();
      try {
        const d = await install(id);
        if (d.ok) { close('done'); return; }
        if (d.cancelled) { close('cancel'); return; }
        errText = d.error || 'Không rõ lỗi'; state = 'err';
      } catch (e) { errText = errMsg(e); state = 'err'; }
      paint();
    };
    const paint = () => {
      if (state === 'ask') {
        m.set({
          title: `Cần tải ${name}`, closeGuard: null,
          content: [h('p', null, intro || `Tính năng này cần thành phần “${name}” ${sizeText(c) ? `(${sizeText(c)})` : ''}. Chỉ tải một lần, sau đó dùng được khi không có mạng.`),
            c && !c.available ? h('p', { class: 'result err' }, 'Chưa có bản cho hệ điều hành này.') : null],
          actions: [
            { label: 'Để sau', onClick: () => close('cancel') },
            altLabel ? { label: altLabel, onClick: () => close('alt') } : null,
            { label: okLabel, kind: 'primary', icon: 'download', disabled: !!(c && !c.available), onClick: start },
          ],
        });
      } else if (state === 'run') {
        prog = liveProgress(() => id);
        m.set({
          title: `Đang tải ${name}`,
          closeGuard: () => ({ title: 'Đóng hộp thoại tải?', text: 'Việc tải vẫn chạy nền; theo dõi ở Cài đặt › Thành phần. Bạn muốn đóng hộp thoại này?', okLabel: 'Đóng, tải nền' }),
          content: [prog.host, h('p', { class: 'hint' }, 'Bạn có thể đóng hộp thoại này, việc tải vẫn chạy nền trong Cài đặt › Thành phần.')],
          actions: [
            { label: 'Hủy tải', onClick: () => { api.componentCancel(); } },
            { label: 'Ẩn', onClick: () => close('cancel') },
          ],
        });
      } else {
        const noRel = isNoRelease(errText);
        m.set({
          title: noRel ? 'Chưa có gói phát hành' : 'Chưa tải được', closeGuard: null,
          content: h('p', noRel ? { class: 'note' } : { class: 'result err', style: { whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' } }, friendly(errText)),
          actions: [
            { label: 'Sao chép chi tiết', onClick: () => copyText(errText.replace(/^no-release:/, '')) },
            { label: 'Đóng', onClick: () => close('cancel') },
            { label: 'Thử lại', kind: 'primary', onClick: start },
          ],
        });
      }
      m.focusFirst();
    };
    off = onChange(() => { if (state === 'run') prog?.draw(); });
    paint();
    // Đang có tải dở cho đúng thành phần này → vào thẳng màn tiến độ.
    if (comp.installing === id) { state = 'run'; paint(); waitExisting(id).then((d) => { if (d.ok) close('done'); else if (d.cancelled) close('cancel'); else { errText = d.error || ''; state = 'err'; paint(); } }); }
  });
}
/**
 * Gợi ý tải một nhóm thành phần (vd Tesseract + gói tiếng Trung) trong một hộp thoại: [Tải] [Bỏ qua].
 * Trả Promise: 'done' | 'skip' | 'cancel'.
 */
export async function installManyDialog(ids, { title, message, skipLabel = 'Bỏ qua' } = {}) {
  if (!comp.loaded) await refreshComponents();
  return new Promise((resolve) => {
    const todo = ids.filter((id) => !isInstalled(id));
    const total = () => todo.reduce((n, id) => n + (find(id)?.size || 0), 0);
    const blocked = todo.some((id) => { const c = find(id); return !c || !c.available; });
    let state = 'ask'; let errText = ''; let current = null; let off = () => {}; let prog = null; let dead = false;
    const m = openModal({
      title: title || 'Cần tải thêm để đọc sách này',
      onClose: (v) => {
        dead = true; off();
        if (state === 'run' && v === undefined) api.componentCancel(); // Esc khi đang tải = hủy tải
        resolve(v || (state === 'ask' || state === 'err' ? 'skip' : 'cancel'));
      },
    });
    const close = (v) => m.close(v);
    const start = async () => {
      state = 'run'; errText = ''; paint();
      try {
        for (const id of todo) {
          if (dead) return;
          if (isInstalled(id)) continue;
          current = id; paint();
          const d = await install(id);
          if (d.cancelled) { close('cancel'); return; }
          if (!d.ok) { errText = d.error || 'Không rõ lỗi'; state = 'err'; paint(); return; }
        }
        close('done');
      } catch (e) { errText = errMsg(e); state = 'err'; paint(); }
    };
    const paint = () => {
      if (dead) return;
      if (state === 'ask') {
        m.set({
          title: title || 'Cần tải thêm để đọc sách này', closeGuard: null,
          content: [h('p', null, message || ''),
            h('ul', { class: 'hint', style: { margin: '6px 0 10px 18px' } },
              ...todo.map((id) => h('li', null, `${find(id)?.title || id}${find(id)?.size ? ` (${fmtBytes(find(id).size)})` : ''}`))),
            blocked ? h('p', { class: 'result err' }, 'Chưa có bản cho hệ điều hành này hoặc máy chủ chưa phát hành gói.') : null],
          actions: [
            { label: skipLabel, onClick: () => close('skip') },
            { label: `Tải (${fmtBytes(total())})`, kind: 'primary', icon: 'download', disabled: blocked, onClick: start },
          ],
        });
      } else if (state === 'run') {
        prog = liveProgress(() => current);
        m.set({
          title: `Đang tải ${find(current)?.title || ''}`,
          closeGuard: () => ({ title: 'Hủy việc tải?', text: 'Phần đã tải sẽ được giữ lại để tiếp tục lần sau.', okLabel: 'Hủy tải', danger: true }),
          content: prog.host,
          actions: [{ label: 'Hủy tải', onClick: () => api.componentCancel() }],
        });
      } else {
        m.set({
          title: 'Chưa tải được', closeGuard: null,
          content: h('p', { class: 'result err', style: { whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' } }, friendly(errText)),
          actions: [
            { label: skipLabel, onClick: () => close('skip') },
            { label: 'Thử lại', kind: 'primary', onClick: start },
          ],
        });
      }
      m.focusFirst();
    };
    off = onChange(() => { if (state === 'run') prog?.draw(); });
    paint();
  });
}

function waitExisting(id) {
  return new Promise((resolve) => { if (!waiters.has(id)) waiters.set(id, []); waiters.get(id).push({ resolve }); });
}

/** Lỗi kỹ thuật → câu tiếng người; chi tiết đầy đủ vẫn nằm ở nút "Sao chép chi tiết lỗi". */
function friendly(t) {
  const s = String(t || '');
  if (isNoRelease(s)) return 'Máy chủ chưa có gói phát hành nào để tải. Hãy thử lại sau, hoặc kiểm tra bản BookUp mới trong Cài đặt › Giới thiệu.';
  if (/chữ ký/i.test(s)) return 'Danh sách thành phần không đáng tin cậy nên BookUp từ chối tải. Hãy cập nhật BookUp lên bản mới nhất.';
  const { human } = splitError(s);
  if (/Không kết nối được mạng|Kết nối mạng/.test(human)) return `${human} Phần đã tải sẽ được giữ lại và tiếp tục.`;
  return human;
}

// ---------- màn hình Thành phần (trong Cài đặt) ----------
export function componentsPanel({ goSection } = {}) {
  const list = h('div', { class: 'comp-list' });
  const panel = h('section', { class: 'panel', id: 'comp-panel' }, h('h2', null, 'Thành phần'),
    h('p', { class: 'desc' }, 'Giọng đọc tải thêm (tiếng Việt, tiếng Anh). Chỉ tải một lần, dùng được khi không có mạng. Gói nhận diện chữ (Tesseract, ocrs, gói ngôn ngữ) được quản lý riêng ở mục Nhận diện chữ (OCR).'),
    list);
  const draw = () => {
    if (!panel.isConnected && panel.dataset.drawn) { off(); return; }
    panel.dataset.drawn = '1';
    clear(list);
    if (!comp.loaded) { list.append(h('div', { class: 'result' }, 'Đang tải danh sách…')); return; }
    if (comp.error && !comp.list.length) {
      const { human, detail } = splitError(comp.error);
      list.append(comp.noRelease
        ? h('div', { class: 'note' }, h('b', null, 'Chưa có gói phát hành. '), 'Máy chủ chưa có danh sách thành phần (giọng đọc, nhận diện chữ). Khi bản phát hành được đăng lên, bạn sẽ tải được ở đây.')
        : h('div', { class: 'result err', style: { overflowWrap: 'anywhere' } }, human),
      h('div', { class: 'row-inline', style: { marginTop: '8px' } },
        h('button', { class: 'btn', onclick: refreshComponents }, 'Thử lại'),
        detail ? h('button', { class: 'btn', onclick: () => copyText(detail.replace(/^no-release:/, '')) }, 'Sao chép chi tiết') : null));
      return;
    }
    // Tổng chỉ tính đúng các mục liệt kê ở đây; gói OCR có mục riêng nên được nêu riêng, không gộp vào.
    let used = 0; let ocrUsed = 0;
    comp.list.forEach((c) => {
      if (isOcrId(c.id)) { ocrUsed += c.installedBytes || 0; return; }
      used += c.installedBytes || 0; list.append(card(c));
    });
    list.append(h('div', { class: 'hint', style: { marginTop: '10px' } }, `Các thành phần ở trên đang chiếm ${fmtBytes(used)}.`,
      ocrUsed ? [` Các gói nhận diện chữ đã tải chiếm thêm ${fmtBytes(ocrUsed)} — xem `, goSection ? h('button', { class: 'link', type: 'button', onclick: () => goSection('ocr') }, 'Nhận diện chữ (OCR)') : 'Nhận diện chữ (OCR)', '.'] : null));
  };
  const off = onChange(draw);
  draw();
  refreshComponents();
  return panel;
}

function card(c) {
  const busy = comp.installing === c.id;
  const other = comp.installing && !busy;
  let status; let kind = '';
  if (busy) status = null;
  else if (c.state === 'installed') { status = `Đã cài v${c.installedVersion}`; kind = 'ok'; }
  else if (c.state === 'update') { status = `Có bản mới (v${c.version}), đang dùng v${c.installedVersion}`; }
  else status = c.available ? 'Chưa tải' : 'Chưa có bản cho hệ điều hành này';
  const act = h('div', { class: 'row-inline', style: { marginTop: '8px' } });
  if (busy) act.append(h('button', { class: 'btn', onclick: () => api.componentCancel() }, 'Hủy'));
  else {
    if (c.state === 'absent') act.append(h('button', { class: 'btn btn-primary', disabled: other || !c.available, onclick: () => run(c) }, icon('download'), `Tải${sizeText(c) ? ` (${sizeText(c)})` : ''}`));
    if (c.state === 'update') act.append(h('button', { class: 'btn btn-primary', disabled: other, onclick: () => run(c) }, 'Cập nhật'));
    if (c.state !== 'absent') act.append(h('button', { class: 'btn', disabled: other, onclick: () => remove(c) }, icon('trash'), 'Gỡ'));
  }
  return h('div', { class: 'comp-card' },
    h('div', { class: 'comp-head' }, h('b', null, c.title), status ? h('span', { class: 'result ' + kind, style: { margin: 0 } }, status) : null),
    h('div', { class: 'hint' }, c.description),
    c.state !== 'absent' && c.installedBytes ? h('div', { class: 'hint' }, `Chiếm ${fmtBytes(c.installedBytes)} trên đĩa.`) : null,
    c.license ? h('div', { class: 'hint' }, `Giấy phép: ${c.license}`) : null,
    busy ? progressView(c.id) : null, act);
}

async function run(c) {
  const r = await installDialog(c.id, { title: c.title });
  if (r === 'done') toast(`Đã cài xong “${c.title}”.`, { kind: 'ok' });
}

async function remove(c) {
  const extra = c.id === VOICE_ID ? ' Mô hình giọng đọc đã tải cũng bị xóa; giọng nhân bản của bạn được giữ nguyên.' : '';
  if (!await confirmBox('Gỡ thành phần?', `Gỡ “${c.title}” sẽ giải phóng khoảng ${fmtBytes(c.installedBytes)}.${extra} Bạn có thể tải lại bất cứ lúc nào.`, 'Gỡ', true)) return;
  try { const freed = await api.componentRemove(c.id); toast(`Đã gỡ, giải phóng ${fmtBytes(freed)}.`, { kind: 'ok' }); }
  catch (e) { toastError('Không gỡ được', e); }
  await refreshComponents();
}
