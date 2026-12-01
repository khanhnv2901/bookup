// Trạng thái chờ AI: đếm số giây đã chờ, và khi dùng AI cài trên máy (CLI) thì báo "đang chờ lượt"
// vì backend chỉ chạy một lệnh CLI mỗi lúc (cli_ai::RUN_LOCK) — việc bấm sau phải đợi việc trước xong.
import { state } from './state.js';
import { h } from './util.js';

const CLI_NAMES = { 'claude-cli': 'Claude CLI', 'agy-cli': 'Antigravity', 'gemini-cli': 'Gemini CLI' };
/** Tên AI cài trên máy đang dùng để dịch/soát lỗi; null nếu đang dùng dịch vụ qua mạng. */
export const cliName = () => CLI_NAMES[state.settings?.translator] || null;

const active = [];   // các lời gọi AI đang chạy (dịch nhanh, soát lỗi…), theo thứ tự bắt đầu
const tickets = new WeakMap();   // promise → vé (vẽ lại giao diện không tính là lời gọi mới, không đếm lại từ 0)
let seq = 0;

/** Ghi nhận một lời gọi AI (để các lời gọi bắt đầu sau biết mình đang xếp hàng). */
export function trackAi(promise) {
  if (tickets.has(promise)) return tickets.get(promise);
  const t = { id: ++seq, start: Date.now() };
  tickets.set(promise, t);
  active.push(t);
  const done = () => { const i = active.indexOf(t); if (i >= 0) active.splice(i, 1); };
  Promise.resolve(promise).then(done, done);
  return t;
}

/** Có việc AI khác bắt đầu trước và còn đang chạy (dịch chương/cả sách, hoặc lời gọi được bắt đầu trước)? */
function queued(t) {
  if (!cliName()) return false;
  if (state.translating) return true;
  return active.some((o) => o.id < t.id);
}

/** Câu mô tả thời gian chờ (thuần, để test và dùng lại). */
export function waitLine(label, secs, { queued: q = false, name = cliName() } = {}) {
  const s = secs >= 1 ? ` ${secs} giây` : '';
  if (q && name) return `Đang chờ việc trước xong (${name} chạy từng việc một)…${s}`;
  const hint = name && secs >= 5 ? ` · ${name} thường mất 30–90 giây` : '';
  return `${label}${s}${hint}`;
}

/**
 * Phần tử trạng thái tự cập nhật mỗi giây cho tới khi `promise` xong hoặc phần tử bị gỡ khỏi trang.
 * Số giây nằm trong phần aria-hidden để trình đọc màn hình không đọc lại mỗi giây.
 */
export function aiWait(label, promise, { spinner = true } = {}) {
  const t = trackAi(promise);
  const start = t.start;
  const txt = h('span', { class: 'ai-wait-txt', 'aria-hidden': 'true' });
  const sr = h('span', { class: 'sr-only' });   // chỉ đổi khi chuyển giữa "chờ lượt" và "đang làm"
  const el = h('span', { class: 'ai-wait' }, spinner ? h('span', { class: 'spinner' }) : null, txt, sr);
  let seen = false; let lastQ = null; let settled = false;
  const tick = () => {
    if (el.isConnected) seen = true;
    if (settled || (seen && !el.isConnected)) { clearInterval(timer); return; }
    const q = queued(t);
    const secs = Math.floor((Date.now() - start) / 1000);
    const line = waitLine(label, secs, { queued: q });
    if (q !== lastQ) { lastQ = q; sr.textContent = q ? 'Đang chờ việc trước xong' : label; }
    txt.textContent = line;
  };
  const timer = setInterval(tick, 1000);
  Promise.resolve(promise).then(() => { settled = true; }, () => { settled = true; });
  tick();
  return el;
}

/** Bộ đếm giây cho việc chạy dài ở backend (dịch chương/cả sách) chưa báo tiến độ nào. */
export function elapsedSince(start, label) {
  const txt = h('span', { 'aria-hidden': 'true' });
  const tick = () => {
    if (!txt.isConnected && txt.dataset.seen) { clearInterval(timer); return; }
    if (txt.isConnected) txt.dataset.seen = '1';
    txt.textContent = waitLine(label, Math.floor((Date.now() - start) / 1000), { queued: false });
  };
  const timer = setInterval(tick, 1000);
  tick();
  return txt;
}
