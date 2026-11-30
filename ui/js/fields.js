// Hàng "nhãn + điều khiển" dùng chung cho Cài đặt: gắn <label for> với id tự sinh để trình đọc màn hình và bấm vào nhãn đều hoạt động.
import { h } from './util.js';

let seq = 0;
/** Id duy nhất cho điều khiển form. */
export const uid = (prefix = 'fld') => `${prefix}-${++seq}`;

/**
 * field(label, ctl, hint): `ctl` là điều khiển (input/select/textarea) hoặc phần tử chứa điều khiển.
 * Nếu `ctl.dataset.fid` có sẵn (điều khiển được vẽ lại sau này) thì nhãn trỏ vào id đó; điều khiển tự mang id ấy.
 */
export function field(label, ctl, hint) {
  const isCtl = (el) => el && el.matches && el.matches('input:not([type=hidden]), select, textarea');
  let target = null;
  let forId = ctl && ctl.dataset ? ctl.dataset.fid : '';
  if (!forId) {
    target = isCtl(ctl) ? ctl : ctl && ctl.querySelector ? ctl.querySelector('input:not([type=hidden]), select, textarea') : null;
    if (target) { if (!target.id) target.id = uid(); forId = target.id; }
  }
  const hintEl = hint ? h('div', { class: 'hint', id: forId ? `${forId}-h` : null }, hint) : null;
  if (target && hintEl) target.setAttribute('aria-describedby', hintEl.id);
  return h('div', { class: 'field' }, h('label', { for: forId || null }, label), ctl, hintEl);
}
