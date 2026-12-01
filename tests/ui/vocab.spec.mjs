import { test, expect, openReader, selectText } from './fixtures.mjs';

async function openVocabFromReader(page) {
  await page.getByRole('button', { name: 'Thêm', exact: true }).click();
  await page.getByRole('menuitem', { name: /^Từ vựng/ }).click();
  await expect(page.locator('h1', { hasText: 'Từ vựng' })).toBeVisible();
}

test.describe('Từ vựng', () => {
  test('lưu từ khi đọc, mở màn Từ vựng, ôn thẻ bằng bàn phím, tab Danh sách tìm được', async ({ page }) => {
    await openReader(page);

    // Lưu một từ từ bong bóng chọn chữ.
    const para = (await page.locator('#rd-col p.para').first().innerText());
    const word = para.match(/[A-Za-z]{6,}/)[0];
    const start = para.indexOf(word);
    await selectText(page, 0, start, start + word.length);
    await page.locator('.sel-bubble').getByRole('button', { name: /Lưu từ/ }).click();
    await expect(page.locator('.sel-bubble .vocab-card')).toBeVisible();
    await page.locator('.sel-bubble').getByRole('button', { name: 'Xong' }).click();
    await expect(page.locator('.sel-bubble')).toHaveCount(0);

    await openVocabFromReader(page);
    await expect(page.locator('#vtab-review')).toHaveAttribute('aria-selected', 'true');
    const card = page.locator('.vc-card');
    await expect(card).toBeVisible();
    const left = page.locator('.vc-meta');
    const before = await left.innerText();

    // ArrowLeft khi đang ôn KHÔNG được thoát khỏi màn Từ vựng.
    await page.locator('body').click({ position: { x: 5, y: 300 } });
    await page.keyboard.press('ArrowLeft');
    await expect(page.locator('h1', { hasText: 'Từ vựng' })).toBeVisible();
    await expect(card).toBeVisible();

    // 1–4 khi chưa lật chỉ nhắc, không chấm.
    await page.keyboard.press('1');
    await expect(card).not.toHaveClass(/flipped/);
    await expect(left).toHaveText(before);

    // Space lật thẻ, rồi phím 3 chấm điểm → sang thẻ khác (còn ít thẻ hơn).
    await page.keyboard.press('Space');
    await expect(card).toHaveClass(/flipped/);
    await page.keyboard.press('3');
    await expect(left).not.toHaveText(before);
    await expect(page.locator('.vc-card')).not.toHaveClass(/flipped/);

    // Tab Danh sách: tìm được từ vừa lưu.
    await page.locator('#vtab-list').click();
    await expect(page.locator('.vl-row').first()).toBeVisible();
    const total = await page.locator('.vl-row').count();
    await page.locator('.vl-search').fill(word.toLowerCase());
    await expect(page.locator('.vl-row')).not.toHaveCount(0);
    await expect(page.locator('.vl-row').first()).toContainText(word, { ignoreCase: true });
    await page.locator('.vl-search').fill('zzzkhongcoztu');
    await expect(page.locator('.vl-row')).toHaveCount(0);
    expect(total).toBeGreaterThan(0);
  });

  test('ArrowLeft ở tab Danh sách quay lại màn trước', async ({ page }) => {
    await openReader(page);
    await openVocabFromReader(page);
    await page.locator('#vtab-list').click();
    await page.locator('body').click({ position: { x: 5, y: 300 } });
    await page.keyboard.press('ArrowLeft');
    await expect(page.locator('.reader-tools')).toBeVisible();
  });
});
