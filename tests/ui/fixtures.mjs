// Fixture dùng chung: server tĩnh theo worker, và mọi test đều FAIL nếu trang có lỗi console / pageerror.
import { test as base, expect } from '@playwright/test';
import { startServer } from './static-server.mjs';

export const BOOK = 'the-lantern-keeper-a1b2c3';   // sách mẫu có bản dịch trong mock
export const THEMES = ['light', 'sepia', 'dark'];

export const test = base.extend({
  siteUrl: [async ({}, use) => {
    const { server, url } = await startServer();
    await use(url);
    server.closeAllConnections?.();
    await new Promise((r) => server.close(r));
  }, { scope: 'worker' }],
  baseURL: async ({ siteUrl }, use) => { await use(siteUrl); },

  // Ghi lại lỗi trang; kiểm ở cuối mỗi test.
  errors: [async ({ page }, use) => {
    const errs = [];
    page.on('pageerror', (e) => errs.push(`pageerror: ${e.message}`));
    page.on('console', (m) => { if (m.type() === 'error') errs.push(`console.error: ${m.text()}`); });
    page.on('requestfailed', (r) => errs.push(`requestfailed: ${r.url()}`));
    await use(errs);
    expect(errs, 'trang không được có lỗi console / pageerror').toEqual([]);
  }, { auto: true }],
});
export { expect };

/** Mở app ở chế độ dữ liệu giả, bỏ hộp chào lần đầu, đặt theme. */
export async function openApp(page, { theme = 'light', query = '' } = {}) {
  await page.addInitScript((t) => { try { localStorage.setItem('bookup.theme', JSON.stringify(t)); } catch {} }, theme);
  await page.goto(`/?wizard=0${query}`);
  await page.locator('.card').first().waitFor();
}

/** Mở sách mẫu thẳng vào màn Đọc. */
export async function openReader(page, opts = {}) {
  await openApp(page, opts);
  await page.locator('.card', { hasText: 'The Lantern Keeper' }).click();
  await page.locator('#rd-col p.para').first().waitFor();
}

/** Bôi đen toàn bộ chữ của một đoạn (thật bằng Range, rồi bắn mouseup để bong bóng hiện). */
export async function selectText(page, paraIndex = 0, from = 0, to = 20) {
  await page.evaluate(([i, a, b]) => {
    const p = document.querySelectorAll('#rd-col p.para')[i];
    p.scrollIntoView({ block: 'center' });   // đoạn ngoài màn hình có thể không được vẽ → selection rỗng
    const t = [...p.childNodes].find((n) => n.nodeType === 3);
    const r = document.createRange(); r.setStart(t, a); r.setEnd(t, Math.min(b, t.length));
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
    p.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
    document.dispatchEvent(new Event('selectionchange'));
  }, [paraIndex, from, to]);
}

/** Bấm nút nghe của đoạn i; nếu app hỏi tải giọng đọc (dữ liệu giả luôn hỏi) thì chọn "Để sau". */
export async function listenPara(page, i) {
  const para = page.locator('#rd-col p.para').nth(i);
  await para.hover();
  await para.locator('.para-listen').click();
  const later = page.locator('#modals').getByRole('button', { name: 'Để sau' }).first();
  try { await later.waitFor({ timeout: 4000 }); } catch { return; }
  // Có thể xếp chồng nhiều hộp hỏi; đóng cho tới khi hết.
  for (let n = 0; n < 5 && await page.locator('#modals .modal').count(); n++) {
    await later.click({ timeout: 1500 }).catch(() => {});
    await page.waitForTimeout(150);
  }
  await expect(page.locator('#modals .modal')).toHaveCount(0);
}
