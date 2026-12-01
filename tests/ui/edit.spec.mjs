// Sửa chữ trong sách + soát lỗi bằng AI (docs/EDITING.md), chạy với dữ liệu giả (mock.js).
import AxeBuilder from '@axe-core/playwright';
import { test, expect, THEMES, openReader, selectText } from './fixtures.mjs';

const para = (page, i = 0) => page.locator('#rd-col p.para:not(.trans)').nth(i);
const ta = (page) => page.locator('#para-ta');

async function openEditor(page, p = para(page, 0)) {
  await p.hover();
  await p.locator('.para-edit').click();
  await expect(ta(page)).toBeFocused();
}
const save = (page) => page.keyboard.press('Control+Enter');

async function toBilingual(page) {
  await page.locator('.toc-item').first().click();
  await page.locator('.reader-tools .seg button', { hasText: 'Song ngữ' }).click();
  await expect(page.locator('#rd-col .para.trans').first()).toBeVisible();
}

async function axe(page, label) {
  const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice']).analyze();
  const bad = res.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const report = bad.map((v) => `[${v.impact}] ${v.id}: ${v.help}\n` + v.nodes.slice(0, 5).map((n) => `    ${n.target.join(' ')}\n      ${(n.failureSummary || '').split('\n').slice(0, 3).join(' | ')}`).join('\n'));
  expect(report, `Vi phạm trợ năng ở ${label}`).toEqual([]);
}

test.describe('Sửa đoạn', () => {
  test('ô sửa bật gạch đỏ chính tả với đúng ngôn ngữ; Lưu bằng Ctrl+Enter', async ({ page }) => {
    await openReader(page);
    const before = (await para(page, 0).innerText()).trim();
    await openEditor(page);
    await expect(ta(page)).toHaveAttribute('spellcheck', 'true');
    await expect(ta(page)).toHaveAttribute('lang', 'en');             // ngôn ngữ của sách
    await expect(ta(page)).toHaveValue(before);
    await ta(page).fill('Đã sửa: ' + before);
    await save(page);
    await expect(ta(page)).toHaveCount(0);
    await expect(para(page, 0)).toContainText('Đã sửa: ' + before.slice(0, 20));
    await expect(para(page, 0).locator('.para-edit')).toHaveClass(/on/);
    await expect(page.locator('.toast', { hasText: 'Đã lưu đoạn 1' })).toBeVisible();
    // Mở lại: nội dung mới, có nút Khôi phục bản gốc và Hoàn tác.
    await openEditor(page);
    await expect(ta(page)).toHaveValue('Đã sửa: ' + before);
    await expect(page.locator('#edit-restore')).toBeVisible();
    await expect(page.locator('#edit-undo')).toBeVisible();
  });

  test('Esc và nút Hủy bỏ phần đã gõ, không lưu gì', async ({ page }) => {
    await openReader(page);
    const before = (await para(page, 0).innerText()).trim();
    await openEditor(page);
    await ta(page).fill('chữ sẽ bị bỏ');
    await page.keyboard.press('Escape');
    await expect(ta(page)).toHaveCount(0);
    await expect(para(page, 0)).toHaveText(before);
    await expect(para(page, 0).locator('.para-edit')).not.toHaveClass(/on/);
    await expect(para(page, 0).locator('.para-edit')).toBeFocused();   // trả focus về nút
    await openEditor(page);
    await ta(page).fill('lại bỏ');
    await page.locator('#edit-cancel').click();
    await expect(ta(page)).toHaveCount(0);
    await expect(para(page, 0)).toHaveText(before);
  });

  test('sửa bằng bàn phím hoàn toàn; không lưu được đoạn trống', async ({ page }) => {
    await openReader(page);
    await para(page, 0).locator('.para-edit').focus();
    await page.keyboard.press('Enter');
    await expect(ta(page)).toBeFocused();
    await ta(page).fill('   ');
    await page.keyboard.press('Control+Enter');
    await expect(page.locator('.toast-error', { hasText: 'không được để trống' })).toBeVisible();
    await expect(ta(page)).toBeVisible();                              // vẫn ở trong ô sửa, không mất gì
    await ta(page).fill('Đoạn mới gõ bằng bàn phím.');
    await page.locator('#edit-save').focus();
    await page.keyboard.press('Enter');
    await expect(para(page, 0)).toContainText('Đoạn mới gõ bằng bàn phím.');
  });

  test('Hoàn tác từ thông báo, Hoàn tác lần sửa gần nhất và Khôi phục bản gốc', async ({ page }) => {
    await openReader(page);
    const orig = (await para(page, 0).innerText()).trim();
    await openEditor(page); await ta(page).fill('Lần một.'); await save(page);
    await openEditor(page); await ta(page).fill('Lần hai.'); await save(page);
    await expect(para(page, 0)).toContainText('Lần hai.');
    // Nút Hoàn tác trên thông báo: về "Lần một."
    await page.locator('.toast', { hasText: 'Đã lưu đoạn 1' }).getByRole('button', { name: 'Hoàn tác' }).click();
    await expect(para(page, 0)).toContainText('Lần một.');
    // Còn lần sửa cũ hơn nhưng chỉ hoàn tác được một bước → nút Hoàn tác biến mất, vẫn Khôi phục được.
    await openEditor(page);
    await expect(page.locator('#edit-undo')).toHaveCount(0);
    await page.locator('#edit-restore').click();
    await expect(ta(page)).toHaveValue(orig);
    await expect(para(page, 0)).toHaveText(orig);
    await expect(page.locator('#edit-restore')).toHaveCount(0);       // đã về bản gốc
    await page.locator('#edit-cancel').click();
    await expect(para(page, 0).locator('.para-edit')).not.toHaveClass(/on/);
    // Hoàn tác lần sửa gần nhất ngay trong ô sửa
    await openEditor(page); await ta(page).fill('Tạm.'); await save(page);
    await openEditor(page);
    await page.locator('#edit-undo').click();
    await expect(ta(page)).toHaveValue(orig);
  });

  test('sửa bản gốc: tô sáng dời theo chữ mới, bản dịch đánh dấu cũ và dịch lại được', async ({ page }) => {
    await openReader(page);
    await toBilingual(page);
    const p0 = para(page, 0);
    await selectText(page, 0, 0, 12);
    const quote = await page.evaluate(() => getSelection().toString());
    await page.locator('.sel-bubble').getByRole('button', { name: /^Tô sáng/ }).click();
    await expect(page.locator('#rd-col mark.hl').first()).toContainText(quote);
    const trans = page.locator('#rd-col .para.trans').first();
    const transBefore = (await trans.innerText()).trim();
    await expect(page.locator('#rd-col .para-retrans')).toHaveCount(0);

    // Thêm chữ trước vùng tô → vẫn tô đúng chữ cũ, ghi chú không mất.
    await openEditor(page, p0);
    const cur = await ta(page).inputValue();
    await ta(page).fill('Mở đầu mới. ' + cur);
    await save(page);
    await expect(page.locator('#rd-col mark.hl').first()).toContainText(quote);
    await expect(page.locator('.toast', { hasText: 'ghi chú/tô sáng đã dời' })).toBeVisible();
    await expect(page.locator('.toast', { hasText: 'bản dịch của đoạn này đã cũ' })).toBeVisible();

    // Bản dịch đoạn đó được đánh dấu cũ, các đoạn khác không.
    await expect(page.locator('#rd-col .para-retrans')).toHaveCount(1);
    await expect(trans).toHaveClass(/stale/);
    await expect(trans).toContainText(transBefore.slice(0, 15));       // chữ dịch cũ vẫn còn, không bị xóa
    await trans.locator('.para-retrans').click();
    await expect(trans).toContainText('(Dịch lại)');
    await expect(page.locator('#rd-col .para-retrans')).toHaveCount(0);
    await expect(trans).not.toHaveClass(/stale/);
  });

  test('sửa bản dịch: ô sửa dùng ngôn ngữ đích và lưu vào lớp dịch', async ({ page }) => {
    await openReader(page);
    await toBilingual(page);
    const trans = page.locator('#rd-col .para.trans').first();
    const origBefore = (await para(page, 0).innerText()).trim();
    await trans.hover();
    await trans.locator('.para-edit').click();
    await expect(ta(page)).toHaveAttribute('lang', 'vi');
    await expect(ta(page)).toHaveAttribute('spellcheck', 'true');
    await ta(page).fill('Bản dịch đã chỉnh tay.');
    await save(page);
    await expect(trans).toContainText('Bản dịch đã chỉnh tay.');
    await expect(para(page, 0)).toHaveText(origBefore);               // bản gốc không đổi
    await expect(page.locator('.toast', { hasText: 'bản dịch của đoạn này đã cũ' })).toHaveCount(0);
  });

  test('đang sửa dở thì không đổi chương / chế độ xem được', async ({ page }) => {
    await openReader(page);
    await openEditor(page);
    await ta(page).fill('Đang gõ dở…');
    await page.locator('.reader-tools .seg button', { hasText: 'Song ngữ' }).click();
    await expect(page.locator('.toast', { hasText: 'Lưu hoặc Hủy' })).toBeVisible();
    await expect(ta(page)).toHaveValue('Đang gõ dở…');                // không mất chữ
    await page.keyboard.press('Escape');
    await page.locator('.reader-tools .seg button', { hasText: 'Song ngữ' }).click();   // giờ chuyển được
    await expect(page.locator('.reader-tools .seg button', { hasText: 'Song ngữ' })).toHaveAttribute('aria-checked', 'true');
  });
});

test.describe('Soát lỗi bằng AI', () => {
  test('chưa cấu hình AI: báo rõ ràng và không sửa gì', async ({ page }) => {
    await openReader(page);
    await openEditor(page);
    await page.locator('#edit-ai').click();
    const t = page.locator('.toast-error');
    await expect(t).toContainText('Soát lỗi bằng AI cần một dịch vụ AI');
    await expect(t).toContainText('Cài đặt › Dịch');
    await expect(page.locator('.ai-review')).toHaveCount(0);
    await expect(page.locator('#edit-ai')).toBeVisible();              // nút trở lại, không kẹt trạng thái chạy
  });

  test('đoạn: diff chữ cũ gạch / chữ mới; chấp nhận, bỏ qua từng chỗ rồi Lưu', async ({ page }) => {
    await openReader(page, { query: '&mock=ai' });
    await openEditor(page);
    await ta(page).fill('I recieve teh wrold now.');
    await page.locator('#edit-ai').click();
    const rows = page.locator('.ai-fix');
    await expect(rows).toHaveCount(3);
    await expect(rows.first().locator('del')).toHaveText('recieve');
    await expect(rows.first().locator('ins')).toHaveText('receive');
    await rows.nth(0).getByRole('button', { name: /^Chấp nhận/ }).click();
    await expect(ta(page)).toHaveValue('I receive teh wrold now.');
    await rows.nth(1).getByRole('button', { name: /^Bỏ qua/ }).click();
    await expect(ta(page)).toHaveValue('I receive teh wrold now.');
    await expect(page.locator('.ai-fix').nth(1)).toContainText('Đã bỏ qua');
    await rows.nth(2).getByRole('button', { name: /^Chấp nhận/ }).click();
    await expect(ta(page)).toHaveValue('I receive teh world now.');   // vị trí vẫn đúng dù chỗ trước đã đổi độ dài
    await expect(page.locator('.ai-done')).toBeVisible();
    await save(page);
    await expect(para(page, 0)).toContainText('I receive teh world now.');
  });

  test('đoạn: Chấp nhận tất cả; không có lỗi thì nói rõ', async ({ page }) => {
    await openReader(page, { query: '&mock=ai' });
    await openEditor(page);
    await ta(page).fill('teh recieve  wrold');
    await page.locator('#edit-ai').click();
    await page.locator('#ai-accept-all').click();
    await expect(ta(page)).toHaveValue('the receive world');
    await page.locator('#edit-ai').click();
    await expect(page.locator('.ai-none')).toContainText('không thấy lỗi nào');
  });

  test('AI cài trên máy: soát lỗi hiện số giây đã chờ; dịch bấm sau báo đang chờ việc trước xong', async ({ page }) => {
    await openReader(page, { query: '&mock=agy&aidelay=4000' });
    await openEditor(page);
    await ta(page).fill('teh recieve');
    await page.locator('#edit-ai').click();
    const wait = page.locator('.edit-ai-wait');
    await expect(wait).toContainText('Đang soát lỗi…');
    await expect(wait).toContainText(/\d+ giây/);
    // Bôi đen đoạn khác rồi Dịch trong lúc soát lỗi còn chạy: phải xếp hàng.
    await selectText(page, 1, 0, 12);
    await page.locator('.sel-bubble').getByRole('button', { name: 'Dịch', exact: true }).click();
    await expect(page.locator('.sel-result')).toContainText('Đang chờ việc trước xong (Antigravity chạy từng việc một)');
    // Soát lỗi xong → lượt dịch thành "đang làm", có gợi ý thời gian của Antigravity.
    await expect(page.locator('.ai-review')).toBeVisible({ timeout: 8000 });
    await expect(page.locator('.sel-result')).toContainText(/Đang dịch… \d+ giây · Antigravity thường mất 30–90 giây/, { timeout: 4000 });
    await expect(page.locator('.sel-out')).toBeVisible({ timeout: 8000 });
  });

  test('đoạn: hủy giữa chừng thì không hiện kết quả', async ({ page }) => {
    await openReader(page, { query: '&mock=ai' });
    await openEditor(page);
    await ta(page).fill('teh recieve');
    await page.locator('#edit-ai').click();
    await page.locator('#edit-ai-cancel').click();
    await expect(page.locator('.toast', { hasText: 'Đã hủy soát lỗi' })).toBeVisible();
    await page.waitForTimeout(700);                                    // quá thời gian giả lập AI trả lời
    await expect(page.locator('.ai-review')).toHaveCount(0);
    await expect(page.locator('#edit-ai')).toBeVisible();
    await expect(ta(page)).toHaveValue('teh recieve');
  });

  test('cả chương: soát, chọn từng chỗ, áp dụng một lần; hủy giữa chừng giữ kết quả đã có', async ({ page }) => {
    await openReader(page, { query: '&mock=ai' });
    // Gài lỗi vào hai đoạn bằng chính chức năng sửa.
    await openEditor(page, para(page, 0)); await ta(page).fill('The teh cat.'); await save(page);
    await openEditor(page, para(page, 1)); await ta(page).fill('A recieve and wrold.'); await save(page);

    await page.getByRole('button', { name: 'Thêm', exact: true }).click();
    await page.getByRole('menuitem', { name: /Soát lỗi chương này bằng AI/ }).click();
    const dlg = page.getByRole('dialog', { name: /Soát lỗi chương/ });
    await expect(dlg).toBeVisible();
    await dlg.getByRole('button', { name: 'Bắt đầu soát' }).click();
    await expect(dlg.locator('#proof-status')).toContainText('AI đề xuất 3 chỗ sửa ở 2 đoạn');
    const boxes = dlg.getByRole('checkbox');
    await expect(boxes).toHaveCount(3);
    await expect(dlg.getByRole('button', { name: /^Áp dụng 0 chỗ/ })).toBeDisabled();
    await boxes.nth(0).check();      // đoạn 1: teh → the
    await boxes.nth(2).check();      // đoạn 2: wrold → world (bỏ recieve)
    await dlg.getByRole('button', { name: 'Áp dụng 2 chỗ đã chọn' }).click();
    await expect(dlg).toHaveCount(0);
    await expect(para(page, 0)).toContainText('The the cat.');
    await expect(para(page, 1)).toContainText('A recieve and world.');
    await expect(page.locator('.toast', { hasText: 'Đã sửa 2 đoạn (2 chỗ)' })).toBeVisible();
  });

  test('cả chương: Hủy soát giữa chừng', async ({ page }) => {
    await openReader(page, { query: '&mock=ai' });
    await page.getByRole('button', { name: 'Thêm', exact: true }).click();
    await page.getByRole('menuitem', { name: /Soát lỗi chương này bằng AI/ }).click();
    const dlg = page.getByRole('dialog', { name: /Soát lỗi chương/ });
    await dlg.getByRole('button', { name: 'Bắt đầu soát' }).click();
    await dlg.getByRole('button', { name: 'Hủy soát' }).click();
    await expect(dlg.locator('#proof-status')).toContainText('Đã hủy');
    await dlg.locator('.modal-actions').getByRole('button', { name: 'Đóng' }).click();
    await expect(dlg).toHaveCount(0);
  });

  test('cả chương: chưa cấu hình AI thì báo lỗi rõ ràng, hộp thoại vẫn dùng được', async ({ page }) => {
    await openReader(page);
    await page.getByRole('button', { name: 'Thêm', exact: true }).click();
    await page.getByRole('menuitem', { name: /Soát lỗi chương này bằng AI/ }).click();
    const dlg = page.getByRole('dialog', { name: /Soát lỗi chương/ });
    await dlg.getByRole('button', { name: 'Bắt đầu soát' }).click();
    await expect(page.locator('.toast-error')).toContainText('Cài đặt › Dịch');
    await expect(dlg.getByRole('button', { name: 'Bắt đầu soát' })).toBeVisible();
  });
});

for (const theme of THEMES) {
  test.describe(`axe · sửa đoạn · giao diện ${theme}`, () => {
    test('ô sửa + đề xuất AI', async ({ page }) => {
      await openReader(page, { theme, query: '&mock=ai' });
      await openEditor(page);
      await ta(page).fill('I recieve teh wrold now.');
      await page.locator('#edit-ai').click();
      await expect(page.locator('.ai-fix')).toHaveCount(3);
      await page.locator('.ai-fix').first().getByRole('button', { name: /^Chấp nhận/ }).click();
      await axe(page, `ô sửa + AI (${theme})`);
    });
    test('hộp thoại soát cả chương + đoạn có bản dịch cũ', async ({ page }) => {
      await openReader(page, { theme, query: '&mock=ai' });
      await toBilingual(page);
      await openEditor(page); await ta(page).fill('Có teh lỗi.'); await save(page);
      await expect(page.locator('#rd-col .para-retrans')).toHaveCount(1);
      await axe(page, `đoạn có bản dịch cũ (${theme})`);
      await page.getByRole('button', { name: 'Thêm', exact: true }).click();
      await page.getByRole('menuitem', { name: /Soát lỗi chương này bằng AI/ }).click();
      const dlg = page.getByRole('dialog', { name: /Soát lỗi chương/ });
      await axe(page, `hộp thoại soát (${theme})`);
      await dlg.getByRole('button', { name: 'Bắt đầu soát' }).click();
      await expect(dlg.getByRole('checkbox').first()).toBeVisible();
      await axe(page, `kết quả soát (${theme})`);
    });
  });
}
