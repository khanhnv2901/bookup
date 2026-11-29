// Phần dùng chung cho các skin.
import { esc, hash, rng, sentences } from '../util.js';

export { esc, hash, rng, sentences };

/** Tô sáng mọi phần tử có data-p = index trong lớp skin và cuộn tới đó. */
export function highlightBy(index) {
  const root = document.getElementById('skin-layer');
  if (!root) return;
  root.querySelectorAll('.hl').forEach((e) => e.classList.remove('hl'));
  const els = root.querySelectorAll(`[data-p="${index}"]`);
  els.forEach((e) => e.classList.add('hl'));
  if (els[0]) els[0].scrollIntoView({ block: 'center', behavior: 'smooth' });
}

/** Chia danh sách đoạn thành các câu, giữ chỉ số đoạn gốc. */
export function sentenceLines(paragraphs) {
  const out = [];
  paragraphs.forEach((p, pi) => sentences(p).forEach((s, si) => out.push({ text: s, p: pi, first: si === 0 })));
  return out;
}

export function pad(n, w = 2) { return String(n).padStart(w, '0'); }

export function fmtMoney(n) { return new Intl.NumberFormat('en-US').format(n); }

export function short(s, n) { return s.length > n ? s.slice(0, n - 1) + '…' : s; }

/** Gắn sự kiện click cho phần tử có data-nav="<chỉ số chương>". */
export function bindNav(root, ctx) {
  root.querySelectorAll('[data-nav]').forEach((el) => el.addEventListener('click', (e) => {
    e.preventDefault();
    ctx.onNavigate(Number(el.dataset.nav));
  }));
}

export const PEOPLE = [
  ['Lan Anh', '#d1495b'], ['Minh Quân', '#2e86ab'], ['Hồng Nhung', '#8f5fe8'], ['Đức Thịnh', '#3d9970'],
  ['Thu Hà', '#e08e0b'], ['Quốc Bảo', '#5c6bc0'], ['Mai Phương', '#c2185b'],
];
export const initials = (name) => name.split(' ').map((w) => w[0]).slice(-2).join('').toUpperCase();
