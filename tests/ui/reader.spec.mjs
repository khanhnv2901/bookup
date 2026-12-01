import { test, expect, openReader, selectText, listenPara } from './fixtures.mjs';

const seg = (page, label) => page.locator('.reader-tools .seg button', { hasText: label });

test.describe('Đọc', () => {
  test('mở sách và chuyển Gốc / Dịch / Song ngữ', async ({ page }) => {
    await openReader(page);
    await expect(page.locator('.reader-tools .title')).toHaveText('The Lantern Keeper');
    // Chỉ chương 1 có bản dịch trong dữ liệu giả (sách mở ở chương đang đọc dở).
    await page.locator('.toc-item').first().click();
    await expect(page.locator('.toc-item').first()).toHaveClass(/cur/);
    // Mock mở sách ở chương đang đọc dở; lấy đoạn đầu làm mốc thay vì đoán chữ.
    const first = (await page.locator('#rd-col p.para').first().innerText()).trim().slice(0, 25);
    await expect(page.locator('#rd-col .para.trans')).toHaveCount(0);

    await seg(page, 'Song ngữ').click();
    await expect(page.locator('#rd-col .bi').first()).toBeVisible();
    await expect(page.locator('#rd-col .para.trans').first()).toBeVisible();

    await seg(page, 'Tiếng Việt').click();
    await expect(page.locator('#rd-col .bi')).toHaveCount(0);
    await expect(page.locator('#rd-col p.para').first()).not.toContainText(first);

    await seg(page, 'Gốc').click();
    await expect(page.locator('#rd-col p.para').first()).toContainText(first);
    await expect(seg(page, 'Gốc')).toHaveAttribute('aria-checked', 'true');
  });

  test('chọn chữ: bong bóng có Dịch / Nghe / Lưu từ / Tô sáng / Ghi chú; tô sáng tạo mark.hl', async ({ page }) => {
    await openReader(page);
    await selectText(page, 0, 0, 12);
    const bubble = page.locator('.sel-bubble');
    await expect(bubble).toBeVisible();
    await expect(bubble.getByRole('button', { name: 'Dịch', exact: true })).toBeVisible();
    await expect(bubble.getByRole('button', { name: 'Nghe', exact: true })).toBeVisible();
    await expect(bubble.getByRole('button', { name: /Lưu từ/ })).toBeVisible();
    await expect(bubble.getByRole('button', { name: /Tô sáng/ })).toBeVisible();
    await expect(bubble.getByRole('button', { name: /Ghi chú/ })).toBeVisible();

    await expect(page.locator('#rd-col mark.hl')).toHaveCount(0);
    await bubble.getByRole('button', { name: /^Tô sáng/ }).click();
    await expect(page.locator('#rd-col mark.hl').first()).toContainText('By November');
  });

  test('chọn nhiều đoạn: vẫn có Dịch / Nghe / Ghi chú (không có Lưu từ); ghi chú chỉ gắn vào đoạn đầu', async ({ page }) => {
    await openReader(page);
    await page.evaluate(() => {
      const ps = document.querySelectorAll('#rd-col p.para');
      ps[1].scrollIntoView({ block: 'center' });
      const t = (p) => [...p.childNodes].find((n) => n.nodeType === 3);
      const r = document.createRange(); r.setStart(t(ps[0]), 0); r.setEnd(t(ps[1]), 10);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      document.dispatchEvent(new Event('selectionchange'));
    });
    const bubble = page.locator('.sel-bubble');
    await expect(bubble).toBeVisible();
    await expect(bubble.getByRole('button', { name: 'Dịch', exact: true })).toBeVisible();
    await expect(bubble.getByRole('button', { name: 'Nghe', exact: true })).toBeVisible();
    await expect(bubble.getByRole('button', { name: /Lưu từ/ })).toHaveCount(0);
    await bubble.getByRole('button', { name: /Ghi chú/ }).click();
    await bubble.locator('textarea').fill('ghi chú nhiều đoạn');
    await bubble.getByRole('button', { name: /^Lưu/ }).click();
    await expect(page.locator('#rd-col mark.hl')).toHaveCount(2);
    const notes = await page.evaluate(async () => (await import('/js/state.js')).state.annotations.map((a) => a.note));
    expect(notes.filter((n) => n === 'ghi chú nhiều đoạn')).toHaveLength(1);
  });

  test('Zen: phím Z bật/tắt; Esc khi đang chọn chữ chỉ đóng bong bóng, không thoát Zen', async ({ page }) => {
    await openReader(page);
    const host = page.locator('#app > *').first();
    await page.locator('#rd-scroll').focus();
    await page.keyboard.press('z');
    await expect(page.locator('.rd-zen')).toHaveCount(1);

    await selectText(page, 0, 0, 12);
    await expect(page.locator('.sel-bubble')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('.sel-bubble')).toHaveCount(0);
    await expect(page.locator('.rd-zen')).toHaveCount(1);   // vẫn đang ở Zen

    await page.keyboard.press('Escape');                     // không còn chọn gì: Esc thoát Zen
    await expect(page.locator('.rd-zen')).toHaveCount(0);

    await page.keyboard.press('z');
    await expect(page.locator('.rd-zen')).toHaveCount(1);
    await page.keyboard.press('z');
    await expect(page.locator('.rd-zen')).toHaveCount(0);
    void host;
  });

  test('Trình phát: bấm nghe một đoạn → trình phát mở, đoạn đó active', async ({ page }) => {
    await openReader(page);
    await expect(page.locator('#player-host > *')).toHaveCount(0);
    await listenPara(page, 1);
    await expect(page.locator('#player-host .pm, #player-host > *').first()).toBeVisible();
    await expect(page.locator('#rd-col p.para').nth(1)).toHaveClass(/active/);
    await expect(page.locator('#rd-col p.para.active')).toHaveCount(1);
  });

  test('Nghe lần đầu chỉ hỏi tải giọng đọc một lần (không xếp chồng hai hộp)', async ({ page }) => {
    await openReader(page);
    const para = page.locator('#rd-col p.para').nth(1);
    await para.hover();
    await para.locator('.para-listen').click();
    await expect(page.locator('#modals .modal')).toHaveCount(1);
    await page.waitForTimeout(800);   // cho các lời gọi đến muộn (khởi động giọng) có thời gian mở hộp thứ hai nếu lỗi
    await expect(page.locator('#modals .modal')).toHaveCount(1);
  });
});
