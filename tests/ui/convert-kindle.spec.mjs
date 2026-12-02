// Chuyển định dạng hàng loạt và Gửi tới Kindle (USB / email) — chạy với backend giả (ui/js/mock.js).
import AxeBuilder from '@axe-core/playwright';
import { test, expect, THEMES, openApp } from './fixtures.mjs';

async function scan(page, label) {
  const res = await new AxeBuilder({ page }).include('.modal').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice']).analyze();
  const bad = res.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const report = bad.map((v) => `[${v.impact}] ${v.id}: ${v.help}\n` + v.nodes.slice(0, 5).map((n) => `    ${n.target.join(' ')}\n      ${(n.failureSummary || '').split('\n').slice(0, 3).join(' | ')}`).join('\n'));
  expect(report, `Vi phạm trợ năng ở ${label}`).toEqual([]);
}

const openConvert = async (page) => {
  await page.locator('#lib-convert').click();
  const dlg = page.getByRole('dialog', { name: 'Chuyển định dạng' });
  await expect(dlg).toBeVisible();
  return dlg;
};

const openKindle = async (page, title = 'The Lantern Keeper') => {
  const card = page.locator('.card', { hasText: title });
  await card.getByRole('button', { name: 'Menu sách' }).click();
  await card.getByRole('button', { name: 'Gửi tới Kindle…' }).click();
  const dlg = page.getByRole('dialog', { name: 'Gửi tới Kindle' });
  await expect(dlg).toBeVisible();
  return dlg;
};

test.describe('Chuyển định dạng', () => {
  test('chọn nhiều sách, chọn AZW3 và thư mục, chạy có tiến độ tới khi xong', async ({ page }) => {
    await openApp(page);
    const dlg = await openConvert(page);
    const start = dlg.getByRole('button', { name: 'Bắt đầu chuyển' });
    await expect(dlg.locator('.cv-count')).toHaveText('Đã chọn 0/3 cuốn');
    await expect(start).toBeDisabled();

    // Bàn phím: ô tìm có focus sẵn; Tab tới ô chọn đầu tiên rồi Space để chọn.
    await expect(dlg.locator('#cv-search')).toBeFocused();
    await dlg.locator('#cv-search').fill('lantern');
    await expect(dlg.locator('.cv-book')).toHaveCount(1);
    await dlg.locator('.cv-book input').focus();
    await page.keyboard.press('Space');
    await expect(dlg.locator('.cv-count')).toHaveText('Đã chọn 1/3 cuốn');
    await dlg.locator('#cv-search').fill('');
    await dlg.getByRole('button', { name: 'Chọn tất cả' }).click();
    await expect(dlg.locator('.cv-count')).toHaveText('Đã chọn 3/3 cuốn');

    // Chỉ có định dạng bản mềm; có AZW3 và DOCX, không có định dạng ngụy trang.
    await expect(dlg.locator('[data-fmt="azw3"]')).toBeVisible();
    await expect(dlg.locator('[data-fmt="docx"]')).toBeVisible();
    await expect(dlg.locator('[data-fmt="xlsx"]')).toHaveCount(0);
    await dlg.locator('[data-fmt="azw3"]').click();
    await expect(dlg.locator('[data-fmt="azw3"]')).toHaveAttribute('aria-checked', 'true');

    await expect(start).toBeDisabled();   // chưa chọn thư mục
    await dlg.getByRole('button', { name: 'Chọn thư mục…' }).click();
    await expect(dlg.locator('#cv-dir')).toContainText('C:\\');
    await expect(start).toBeEnabled();

    await start.click();
    await expect(dlg.getByRole('button', { name: 'Dừng' })).toBeVisible();
    await expect(dlg.getByRole('progressbar')).toBeVisible();
    await expect(dlg.locator('.cv-status')).toContainText('Xong: 3 cuốn thành công', { timeout: 10_000 });
    await expect(dlg.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
    await expect(dlg.locator('.cv-results li.ok')).toHaveCount(3);
    await expect(dlg.locator('.cv-results li.ok').first()).toContainText('.azw3');
    await expect(dlg.getByRole('button', { name: 'Mở thư mục' })).toBeVisible();
    await expect(dlg.getByRole('button', { name: 'Dừng' })).toBeHidden();
  });

  test('bản dịch: cuốn chưa dịch báo lỗi riêng, các cuốn khác vẫn xong', async ({ page }) => {
    await openApp(page);
    const dlg = await openConvert(page);
    await dlg.getByRole('button', { name: 'Chọn tất cả' }).click();
    await dlg.locator('[data-fmt="epub"]').click();
    await dlg.getByRole('radio', { name: 'Bản dịch' }).click();
    await dlg.getByRole('button', { name: 'Chọn thư mục…' }).click();
    await dlg.getByRole('button', { name: 'Bắt đầu chuyển' }).click();
    await expect(dlg.locator('.cv-status')).toContainText('lỗi', { timeout: 10_000 });
    await expect(dlg.locator('.cv-results li.err').first()).toContainText('chưa được dịch');
    await expect(dlg.locator('.cv-results li.ok', { hasText: 'The Lantern Keeper' })).toContainText('.epub');
  });

  test('dừng giữa chừng', async ({ page }) => {
    await openApp(page);
    const dlg = await openConvert(page);
    await dlg.getByRole('button', { name: 'Chọn tất cả' }).click();
    await dlg.getByRole('button', { name: 'Chọn thư mục…' }).click();
    await dlg.getByRole('button', { name: 'Bắt đầu chuyển' }).click();
    await dlg.getByRole('button', { name: 'Dừng' }).click();
    await expect(dlg.locator('.cv-status')).toContainText('đã dừng giữa chừng', { timeout: 10_000 });
    expect(await dlg.locator('.cv-results li').count()).toBeLessThan(3);
  });

  test('mở từ menu một cuốn: cuốn đó được chọn sẵn', async ({ page }) => {
    await openApp(page);
    const card = page.locator('.card', { hasText: 'The Lantern Keeper' });
    await card.getByRole('button', { name: 'Menu sách' }).click();
    await card.getByRole('button', { name: 'Chuyển định dạng…' }).click();
    const dlg = page.getByRole('dialog', { name: 'Chuyển định dạng' });
    await expect(dlg.locator('.cv-count')).toHaveText('Đã chọn 1/3 cuốn');
    await page.keyboard.press('Escape');
    await expect(dlg).toBeHidden();
  });
});

test.describe('Gửi tới Kindle', () => {
  test('qua USB: tìm thấy Kindle và chép sách', async ({ page }) => {
    await openApp(page);
    const dlg = await openKindle(page);
    await expect(dlg.getByRole('tab', { name: 'Qua cáp USB' })).toHaveAttribute('aria-selected', 'true');
    const dev = dlg.getByRole('radio', { name: /Kindle \(E:/ });
    await expect(dev).toBeChecked();
    await dlg.getByRole('button', { name: 'Chép vào Kindle' }).click();
    await expect(dlg.locator('.done-box')).toContainText('documents');
    await expect(dlg.locator('.done-box')).toContainText('.azw3');
  });

  test('qua USB: không có Kindle thì hướng dẫn, nút chép tắt', async ({ page }) => {
    await openApp(page, { query: '&kindle=0' });
    const dlg = await openKindle(page);
    await expect(dlg.getByText('Chưa thấy Kindle nào.')).toBeVisible();
    await expect(dlg.getByText(/MTP/)).toBeVisible();
    await expect(dlg.getByRole('button', { name: 'Chép vào Kindle' })).toBeDisabled();
  });

  test('qua email: cấu hình bằng bàn phím, lưu, gửi; mật khẩu không hiện lại', async ({ page }) => {
    await openApp(page);
    const dlg = await openKindle(page);
    // Tab chọn bằng phím mũi tên.
    await dlg.getByRole('tab', { name: 'Qua cáp USB' }).focus();
    await page.keyboard.press('ArrowRight');
    await expect(dlg.getByRole('tab', { name: 'Qua email' })).toHaveAttribute('aria-selected', 'true');
    await expect(dlg.getByRole('tab', { name: 'Qua email' })).toBeFocused();
    await expect(dlg.getByText('Amazon chỉ nhận thư từ địa chỉ nằm trong danh sách')).toBeVisible();
    await expect(dlg.getByRole('button', { name: 'Gửi email' })).toBeHidden();

    // Nhà cung cấp mặc định điền sẵn máy chủ Gmail.
    await expect(dlg.getByLabel('Máy chủ SMTP')).toHaveValue('smtp.gmail.com');
    await dlg.getByLabel('Nhà cung cấp').selectOption('yahoo');
    await expect(dlg.getByLabel('Máy chủ SMTP')).toHaveValue('smtp.mail.yahoo.com');
    await expect(dlg.getByLabel('Cổng')).toHaveValue('465');
    await dlg.getByLabel('Nhà cung cấp').selectOption('gmail');

    await dlg.getByLabel('Địa chỉ Kindle').fill('ban@gmail.com');
    await dlg.getByLabel('Email gửi đi').fill('toi@gmail.com');
    await dlg.getByLabel('Mật khẩu ứng dụng').fill('abcd efgh ijkl mnop');
    await dlg.getByRole('button', { name: 'Lưu cấu hình' }).click();
    await expect(dlg.locator('.kd-form .result.err')).toContainText('kindle.com');
    await dlg.getByLabel('Địa chỉ Kindle').fill('ban_doc@kindle.com');
    await dlg.getByLabel('Mật khẩu ứng dụng').press('Enter');   // gửi form bằng Enter

    await expect(dlg.locator('.kd-summary')).toContainText('ban_doc@kindle.com');
    await expect(dlg.locator('.kd-summary')).toContainText('smtp.gmail.com:587');
    await dlg.getByRole('button', { name: 'Gửi email' }).click();
    await expect(dlg.locator('.done-box')).toContainText('Đã gửi email tới ban_doc@kindle.com');

    // Mở lại form: ô mật khẩu trống, chỉ báo "đã lưu".
    await dlg.getByRole('button', { name: 'Sửa cấu hình email' }).click();
    await expect(dlg.getByLabel('Mật khẩu ứng dụng')).toHaveValue('');
    await expect(dlg.getByLabel('Mật khẩu ứng dụng')).toHaveAttribute('placeholder', /Đã lưu/);
  });

  test('qua email: máy chủ từ chối đăng nhập thì báo lỗi dễ hiểu', async ({ page }) => {
    await openApp(page, { query: '&smtp=fail' });
    const dlg = await openKindle(page);
    await dlg.getByRole('tab', { name: 'Qua email' }).click();
    await dlg.getByLabel('Địa chỉ Kindle').fill('ban_doc@kindle.com');
    await dlg.getByLabel('Email gửi đi').fill('toi@gmail.com');
    await dlg.getByLabel('Mật khẩu ứng dụng').fill('sai');
    await dlg.getByRole('button', { name: 'Lưu cấu hình' }).click();
    await dlg.getByRole('button', { name: 'Gửi email' }).click();
    await expect(dlg.locator('.kd-result .result.err')).toContainText('mật khẩu ứng dụng');
  });
});

for (const theme of THEMES) {
  test(`axe · chuyển định dạng & Kindle · ${theme}`, async ({ page }) => {
    await openApp(page, { theme });
    let dlg = await openConvert(page);
    await dlg.getByRole('button', { name: 'Chọn tất cả' }).click();
    await dlg.getByRole('button', { name: 'Chọn thư mục…' }).click();
    await dlg.getByRole('button', { name: 'Bắt đầu chuyển' }).click();
    await expect(dlg.locator('.cv-status')).toContainText('Xong', { timeout: 10_000 });
    await scan(page, `Chuyển định dạng (${theme})`);
    await page.keyboard.press('Escape');
    dlg = await openKindle(page);
    await expect(dlg.getByRole('radio', { name: /Kindle \(E:/ })).toBeVisible();
    await scan(page, `Kindle USB (${theme})`);
    await dlg.getByRole('tab', { name: 'Qua email' }).click();
    await expect(dlg.getByLabel('Địa chỉ Kindle')).toBeVisible();
    await scan(page, `Kindle email (${theme})`);
  });
}
