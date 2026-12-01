import { test, expect, openApp } from './fixtures.mjs';

test('Cài đặt: mở và đóng không lỗi', async ({ page }) => {
  await openApp(page);
  await page.getByRole('button', { name: /Cài đặt/ }).click();
  await expect(page.locator('h1', { hasText: 'Cài đặt' })).toBeVisible();
  await page.waitForTimeout(500);   // cho các khối tải bất đồng bộ (giọng đọc, thành phần) chạy xong
  await page.getByRole('button', { name: /Quay lại/ }).click();
  await expect(page.locator('.card').first()).toBeVisible();
  // Mở lại lần nữa vẫn ổn.
  await page.getByRole('button', { name: /Cài đặt/ }).click();
  await expect(page.locator('h1', { hasText: 'Cài đặt' })).toBeVisible();
  await page.keyboard.press('Escape');
});
