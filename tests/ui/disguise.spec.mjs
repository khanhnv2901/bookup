import { test, expect, openReader, selectText, listenPara } from './fixtures.mjs';

const SKINS = ['excel', 'vscode', 'word', 'outlook', 'terminal', 'chat', 'zalo', 'whatsapp', 'telegram'];

async function enterSkinFromMenu(page, index) {
  await page.getByRole('button', { name: 'Thêm', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Ngụy trang' }).click();
  await page.locator('.submenu button[role="menuitem"]').nth(index).click();
}

/** Không phần tử nào của giao diện thường được nhìn thấy / chiếm chỗ khi đang ngụy trang. */
async function expectNothingLeaks(page) {
  await expect(page.locator('body')).toHaveClass(/disguised/);
  const leaks = await page.evaluate(() => ['.para-listen', '#player-host', '.sel-bubble'].flatMap((sel) =>
    [...document.querySelectorAll(sel)].filter((el) => {
      const r = el.getBoundingClientRect();
      const cs = getComputedStyle(el);
      const hidden = cs.display === 'none' || cs.visibility === 'hidden' || (r.width === 0 && r.height === 0) || !!el.closest('[hidden]');
      return !hidden && !(el.closest('#shell') && getComputedStyle(document.querySelector('#shell')).display === 'none');
    }).map(() => sel)));
  expect(leaks, 'phần tử lộ ra khi ngụy trang').toEqual([]);
}

test.describe('Ngụy trang', () => {
  test('có đủ skin trong menu', async ({ page }) => {
    await openReader(page);
    await page.getByRole('button', { name: 'Thêm', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Ngụy trang' }).click();
    await expect(page.locator('.submenu button[role="menuitem"]')).toHaveCount(SKINS.length);
  });

  for (const [i, id] of SKINS.entries()) {
    test(`skin ${id}: vào, không lộ giao diện thường, Esc để ra`, async ({ page }) => {
      await openReader(page);
      // Chuẩn bị mọi thứ "dễ lộ": bong bóng chọn chữ + trình phát đang mở.
      await listenPara(page, 1);
      await expect(page.locator('#player-host > *').first()).toBeVisible();
      await expect(async () => {
        await selectText(page, 1, 0, 12);
        await expect(page.locator('.sel-bubble')).toBeVisible({ timeout: 1500 });
      }).toPass({ timeout: 10_000 });

      await enterSkinFromMenu(page, i);
      await expect(page.locator('#skin-layer')).toBeVisible();
      await expect(page.locator('#skin-layer')).toHaveClass(new RegExp(`skin-${id}`));
      await expectNothingLeaks(page);
      expect(await page.title()).not.toContain('Lantern');   // tiêu đề cửa sổ không chứa chữ của sách

      await page.keyboard.press('Escape');
      await expect(page.locator('body')).not.toHaveClass(/disguised/);
      await expect(page.locator('#skin-layer')).toBeHidden();
      await expect(page.locator('.reader-tools')).toBeVisible();
    });
  }

  test('skin nhắn tin: chuyển cuộc trò chuyện (chương) bằng bàn phím, tiêu điểm giữ ở mục đang mở', async ({ page }) => {
    await openReader(page);
    await enterSkinFromMenu(page, SKINS.indexOf('telegram'));
    const items = page.locator('#skin-layer .ms-it[data-nav]');
    const n = await items.count();
    expect(n).toBeGreaterThan(1);
    const target = (await page.locator('#skin-layer .ms-it.on').getAttribute('data-nav')) === '0' ? 1 : 0;
    await items.nth(target).focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('#skin-layer .ms-it.on')).toHaveAttribute('data-nav', String(target));
    await expect(page.locator('#skin-layer .ms-it.on')).toBeFocused();
    await expect(page.locator('#skin-layer .ms-msgs [data-p]').first()).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('body')).not.toHaveClass(/disguised/);
  });

  test('mặc định KHÔNG toàn màn hình (cửa sổ thường, ẩn nút giả); bật trong cài đặt thì toàn màn hình', async ({ page }) => {
    const fsCalls = [];
    page.on('console', (m) => { const t = m.text(); if (t.includes('[mock] set_window_fullscreen')) fsCalls.push(t.trim().split(/\s+/).pop()); });
    await openReader(page);
    await enterSkinFromMenu(page, 0);
    await expect(page.locator('#skin-layer')).toHaveClass(/no-wc/);
    await page.keyboard.press('Escape');
    await expect(page.locator('body')).not.toHaveClass(/disguised/);
    expect(fsCalls, 'không được gọi set_window_fullscreen khi tùy chọn đang tắt').toEqual([]);

    await page.evaluate(() => localStorage.setItem('bookup.disguiseFullscreen', 'true'));
    await enterSkinFromMenu(page, 0);
    await expect(page.locator('#skin-layer')).not.toHaveClass(/no-wc/);
    await expect.poll(() => fsCalls).toEqual(['true']);
    await page.keyboard.press('Escape');
    await expect.poll(() => fsCalls).toEqual(['true', 'false']);
  });

  test('Ctrl+Shift+D chuyển vòng qua mọi skin; F12 (phím sếp) bật/tắt', async ({ page }) => {
    await openReader(page);
    for (const id of SKINS) {
      await page.keyboard.press('Control+Shift+D');
      await expect(page.locator('#skin-layer')).toHaveClass(new RegExp(`skin-${id}`));
      await expectNothingLeaks(page);
    }
    await page.keyboard.press('Escape');
    await expect(page.locator('body')).not.toHaveClass(/disguised/);

    await page.keyboard.press('F12');
    await expectNothingLeaks(page);
    await page.keyboard.press('F12');
    await expect(page.locator('body')).not.toHaveClass(/disguised/);
  });
});
