#!/usr/bin/env node
// Tính tỉ lệ tương phản WCAG 2.2 cho các cặp màu token của 3 theme trong ui/css/app.css.
// Dùng: node scripts/contrast.mjs [--md] [--fail]   (--md: in bảng Markdown, --fail: thoát mã 1 nếu còn cặp < ngưỡng)
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const dir = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui', 'css');
// Token màu nằm ở app.css và reader.css (màn Đọc v2); gộp mọi khối cùng selector, khối sau đè khối trước.
const css = ['app.css', 'reader.css'].map((f) => readFileSync(join(dir, f), 'utf8'));

function block(selector) {
  const out = {};
  for (const src of css) {
    let i = -1;
    while ((i = src.indexOf(selector + ' {', i + 1)) >= 0) {
      const body = src.slice(src.indexOf('{', i) + 1, src.indexOf('}', i));
      for (const m of body.matchAll(/--([\w-]+)\s*:\s*(#[0-9a-fA-F]{3,8})\s*;/g)) out[m[1]] = m[2];
    }
  }
  return out;
}
const root = block(':root');
const THEMES = {
  'Sáng': root,
  'Sepia': { ...root, ...block('html[data-theme="sepia"]') },
  'Tối': { ...root, ...block('html[data-theme="dark"]') },
};

const lin = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
function lum(hex) {
  let h = hex.slice(1);
  if (h.length === 3) h = [...h].map((c) => c + c).join('');
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}
export function ratio(a, b) {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

// [chữ, nền, dùng ở đâu, ngưỡng]
const PAIRS = [
  ['ink', 'bg', 'chữ chính / nền app'], ['ink', 'surface', 'chữ chính / thẻ, panel'], ['ink', 'surface2', 'chữ chính / nền phụ'],
  ['ink2', 'bg', 'chữ phụ / nền app'], ['ink2', 'surface', 'chữ phụ / thẻ, panel (.hint, .card-meta)'], ['ink2', 'surface2', 'chữ phụ / nền phụ (.tag.plain, .status-box)'],
  ['ink2', 'accent-soft', 'chữ phụ / nền nhấn (.note .hint)'],
  ['accent', 'bg', 'liên kết / nền app'], ['accent', 'surface', 'liên kết, .link / thẻ'], ['accent', 'accent-soft', '.tag, .btn.on, .toc a.cur'],
  ['accent-ink', 'accent', '.btn-primary, .seg .on'],
  ['danger', 'surface', '.result.err / panel'], ['danger', 'bg', 'chữ lỗi / nền app'],
  ['danger-ink', 'danger', '.btn-danger'],
  ['info', 'surface', 'viền nút ôn "Dễ" / thẻ'], ['info', 'bg', 'xanh dương / nền app'],
  ['ok', 'surface', '.result.ok / panel'], ['ok', 'bg', 'chữ OK / nền app'], ['ok', 'surface2', 'chữ OK / nền phụ'],
  ['read-ink', 'read-bg', 'chữ sách / nền đọc'], ['ink', 'hl', 'chữ / đoạn đang đọc'],
  ['read-ink', 'hl-yellow', 'chữ / tô sáng vàng'], ['read-ink', 'hl-green', 'chữ / tô sáng xanh lá'], ['read-ink', 'hl-blue', 'chữ / tô sáng xanh dương'], ['read-ink', 'hl-pink', 'chữ / tô sáng hồng'],
  ['ink', 'hl-yellow', 'chữ danh sách ghi chú / tô vàng'], ['ink', 'hl-green', 'chữ danh sách ghi chú / tô xanh lá'], ['ink', 'hl-blue', 'chữ danh sách ghi chú / tô xanh dương'], ['ink', 'hl-pink', 'chữ danh sách ghi chú / tô hồng'],
  ['ink', 'accent-soft', 'chữ / thẻ "cần ôn hôm nay", .vw:hover'],
  ['read-ink', 'hit', 'chữ khớp khi tìm (mark.hit)'], ['read-ink', 'hit-cur', 'chữ khớp đang chọn (mark.hit.cur)'],
  ['ink2', 'read-bg', 'nhãn chương / nền đọc'], ['accent', 'read-bg', 'chữ bản dịch, 🔖 / nền đọc'], ['ink2', 'surface', 'ô tìm, thanh tiến độ / nền thanh'],
];
const MIN = 4.5;
const md = process.argv.includes('--md');
let bad = 0;
const rows = [];
for (const [fg, bg, use] of PAIRS) {
  const cells = Object.entries(THEMES).map(([, t]) => {
    const f = t[fg] || (fg === 'danger-ink' ? '#ffffff' : null); const b = t[bg];
    if (!f || !b) return { r: NaN, ok: true };
    const r = ratio(f, b);
    if (r < MIN) bad++;
    return { r, ok: r >= MIN };
  });
  rows.push([`${fg} / ${bg}`, use, ...cells]);
}
const fmt = (c) => (Number.isNaN(c.r) ? '—' : `${c.r.toFixed(2)}${c.ok ? '' : ' ✗'}`);
if (md) {
  console.log('| Cặp (chữ / nền) | Dùng ở | Sáng | Sepia | Tối |\n|---|---|---|---|---|');
  rows.forEach(([p, u, ...c]) => console.log(`| \`${p}\` | ${u} | ${c.map(fmt).join(' | ')} |`));
} else {
  rows.forEach(([p, u, ...c]) => console.log(p.padEnd(26), c.map((x) => fmt(x).padEnd(9)).join(' '), u));
}
console.log(`\n${bad} cặp dưới ${MIN}:1`);
if (process.argv.includes('--fail') && bad) process.exit(1);
