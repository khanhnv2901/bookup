import { test, expect, openApp } from './fixtures.mjs';

test.describe('Thư viện', () => {
  test('hiện thẻ sách, tìm kiếm, lọc, đổi lưới/danh sách', async ({ page }) => {
    await openApp(page);
    const cards = page.locator('.card');
    await expect(cards).toHaveCount(3);
    await expect(cards.first()).toContainText(/\S/);

    // Tìm không cần gõ dấu.
    await page.locator('#lib-search').fill('lantern');
    await expect(cards).toHaveCount(1);
    await expect(cards.first()).toContainText('The Lantern Keeper');
    await page.locator('#lib-search').fill('khong-co-sach-nay');
    await expect(cards).toHaveCount(0);
    await expect(page.locator('#lib-results .empty')).toBeVisible();
    await page.locator('#lib-search').fill('');
    await expect(cards).toHaveCount(3);

    // Lọc: bấm một chip khác "Tất cả" thì aria-pressed đổi và danh sách không vỡ.
    const chips = page.locator('.chips .chip');
    expect(await chips.count()).toBeGreaterThan(1);
    await chips.nth(1).click();
    await expect(chips.nth(1)).toHaveAttribute('aria-pressed', 'true');
    await page.locator('.chips .chip[data-filter="all"]').click();
    await expect(cards).toHaveCount(3);

    // Lưới ↔ danh sách.
    await expect(page.locator('#lib-results .grid')).not.toHaveClass(/is-list/);
    await page.locator('[data-view="list"]').click();
    await expect(page.locator('#lib-results .grid')).toHaveClass(/is-list/);
    await page.locator('[data-view="grid"]').click();
    await expect(page.locator('#lib-results .grid')).not.toHaveClass(/is-list/);
  });

  test('menu ⋮ của thẻ sách không bị cắt', async ({ page }) => {
    await openApp(page);
    for (const view of ['grid', 'list']) {
      await page.locator(`[data-view="${view}"]`).click();
      for (const i of [0, 2]) {   // thẻ đầu và thẻ cuối: dễ bị cắt nhất
        const card = page.locator('.card').nth(i);
        await card.locator('.card-menu button[aria-haspopup="menu"]').click();
        const menu = card.locator('.card-menu .menu');
        await expect(menu).toBeVisible();
        const box = await menu.boundingBox();
        const vp = page.viewportSize();
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.y).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(vp.width);
        expect(box.y + box.height).toBeLessThanOrEqual(vp.height);
        // Không có tổ tiên nào cắt (overflow) phần menu: mọi mục đều là phần tử trên cùng tại tâm của nó.
        const items = menu.locator('button');
        const n = await items.count();
        for (let k = 0; k < n; k++) {
          const clipped = await items.nth(k).evaluate((el) => {
            const r = el.getBoundingClientRect();
            const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            return !(top === el || el.contains(top));
          });
          expect(clipped, `mục ${k} của menu bị che/cắt (${view}, thẻ ${i})`).toBe(false);
        }
        await page.keyboard.press('Escape');
        await expect(menu).toBeHidden();
      }
    }
  });

  test('nhập sách Kindle (AZW3) và báo rõ sách có DRM', async ({ page }) => {
    await openApp(page);
    const add = page.getByRole('button', { name: 'Thêm sách' }).first();

    await page.evaluate(() => { window.__MOCK_PICK_FILE__ = 'C:\\Sach\\Truyen_Kindle.azw3'; });
    await add.click();
    await expect(page.locator('.card')).toHaveCount(4, { timeout: 15000 });
    await expect(page.locator('.card', { hasText: 'Truyen Kindle' }).locator('.cfmt')).toHaveText('Kindle');

    await page.evaluate(() => { window.__MOCK_PICK_FILE__ = 'C:\\Sach\\sach-drm.azw3'; });
    await add.click();
    const box = page.locator('#imp-host .import-box.err');
    await expect(box).toContainText('Sách có DRM, BookUp không mở được');
    await expect(box.locator('.hint')).toContainText('khóa bản quyền');
    await expect(box).not.toContainText('Calibre');
    await expect(page.locator('.card')).toHaveCount(4);
  });
});
