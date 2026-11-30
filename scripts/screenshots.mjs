// Chụp ảnh cho trang tải (site/img) từ giao diện chạy bằng dữ liệu mô phỏng (ui/js/mock.js + sample-data.js).
// Dùng:  npm i --no-save playwright-core   (một lần, ở thư mục bất kỳ có node_modules)
//        node scripts/screenshots.mjs [disguise|reader|library|all]   (mặc định: all)
// Trình duyệt: Chrome/Edge cài sẵn (channel), hoặc đặt CHROME_PATH tới file chrome.exe / chromium.
// Ảnh 1280×800, chỉ dùng sách mẫu trong sample-data.js (không có bản quyền).
import { chromium } from 'playwright-core';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const ui = join(root, 'ui');
const out = join(root, 'site', 'img');
const which = process.argv[2] || 'all';
const W = 1280, H = 800;
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' };

const server = createServer(async (req, res) => {
  try {
    const p = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^[/\\]+/, '') || 'index.html';
    const file = join(ui, p.endsWith('/') ? p + 'index.html' : p);
    if (!file.startsWith(ui)) throw new Error('out');
    res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream' });
    res.end(await readFile(file));
  } catch { res.writeHead(404); res.end(); }
}).listen(0);
const url = `http://localhost:${server.address().port}/`;

const launchOpts = process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : { channel: 'chrome' };
const browser = await chromium.launch(launchOpts);
const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1 });
page.on('pageerror', (e) => console.error('Lỗi trang:', e.message));
const wait = (ms) => page.waitForTimeout(ms);
const BOOK = 'the-lantern-keeper-a1b2c3';   // sách mẫu có bản dịch trong mock

async function fresh() {
  await page.goto(url);
  await page.evaluate(() => { localStorage.clear(); localStorage.setItem('theme', JSON.stringify('light')); });
  await page.reload(); await wait(900);
  await page.keyboard.press('Escape'); await wait(300);   // đóng hộp chào lần đầu (wizard)
}
const shot = (name) => page.screenshot({ path: join(out, name) }).then(() => console.log('Đã chụp', name));

if (which === 'all' || which === 'library') {
  await fresh();
  await shot('shot-library.png');
}
if (which === 'all' || which === 'reader') {
  await fresh();
  await page.evaluate(async (id) => { const r = await import('/js/reader.js'); await r.openBook(id, 0, 0); }, BOOK);
  await wait(900);
  await shot('shot-reader.png');
}
if (which === 'all' || which === 'bilingual') {
  await fresh();
  await page.evaluate(async (id) => { const st = await import('/js/state.js'); st.state.mode = 'bilingual'; const r = await import('/js/reader.js'); await r.openBook(id, 0, 0); }, BOOK);
  await wait(900);
  await shot('shot-bilingual.png');
}
if (which === 'all' || which === 'disguise') {
  await fresh();
  await page.evaluate(async (id) => { const r = await import('/js/reader.js'); await r.openBook(id, 0, 0); }, BOOK);
  await wait(700);
  await page.evaluate(async () => { (await import('/js/disguise.js')).enterSkin('excel'); });
  await wait(600);
  await shot('shot-disguise.png');
}
await browser.close(); server.close();
