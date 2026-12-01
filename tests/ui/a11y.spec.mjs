// Quét trợ năng bằng axe-core: màn Thư viện, Đọc, Từ vựng, Cài đặt × 3 giao diện sáng / sepia / tối.
// Fail khi có vi phạm mức serious hoặc critical.
import AxeBuilder from '@axe-core/playwright';
import { test, expect, THEMES, openApp, openReader } from './fixtures.mjs';

async function scan(page, label) {
  const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice']).analyze();
  const bad = res.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const report = bad.map((v) => `[${v.impact}] ${v.id}: ${v.help}\n` + v.nodes.slice(0, 5).map((n) => `    ${n.target.join(' ')}\n      ${(n.failureSummary || '').split('\n').slice(0, 3).join(' | ')}`).join('\n'));
  expect(report, `Vi phạm trợ năng ở ${label}`).toEqual([]);
}

const toVocab = async (page) => {
  await page.getByRole('button', { name: 'Thêm', exact: true }).click();
  await page.getByRole('menuitem', { name: /^Từ vựng/ }).click();
  await expect(page.locator('h1', { hasText: 'Từ vựng' })).toBeVisible();
};

for (const theme of THEMES) {
  test.describe(`axe · giao diện ${theme}`, () => {
    test('Thư viện', async ({ page }) => {
      await openApp(page, { theme });
      await scan(page, `Thư viện (${theme})`);
    });
    test('Đọc', async ({ page }) => {
      await openReader(page, { theme });
      await scan(page, `Đọc (${theme})`);
    });
    test('Đọc · bong bóng chọn chữ', async ({ page }) => {
      await openReader(page, { theme });
      const { selectText } = await import('./fixtures.mjs');
      await selectText(page, 0, 0, 12);
      await expect(page.locator('.sel-bubble')).toBeVisible();
      await scan(page, `Đọc + bong bóng (${theme})`);
    });
    test('Từ vựng · ôn tập và danh sách', async ({ page }) => {
      await openReader(page, { theme });
      await toVocab(page);
      await expect(page.locator('.vc-card')).toBeVisible();
      await scan(page, `Từ vựng/Ôn tập (${theme})`);
      await page.keyboard.press('Space');
      await scan(page, `Từ vựng/Ôn tập, thẻ đã lật (${theme})`);
      await page.locator('#vtab-list').click();
      await expect(page.locator('.vl-row').first()).toBeVisible();
      await scan(page, `Từ vựng/Danh sách (${theme})`);
    });
    test('Cài đặt', async ({ page }) => {
      await openApp(page, { theme });
      await page.getByRole('button', { name: /Cài đặt/ }).click();
      await expect(page.locator('h1', { hasText: 'Cài đặt' })).toBeVisible();
      await page.waitForTimeout(600);
      await scan(page, `Cài đặt (${theme})`);
    });
  });
}
