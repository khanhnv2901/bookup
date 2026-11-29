// Thanh trên cùng dùng chung (thư viện/cài đặt) + menu Ngụy trang + đổi theme.
import { state, emit } from './state.js';
import { h, icon, store } from './util.js';

export const THEMES = [['light', 'Sáng'], ['sepia', 'Sepia'], ['dark', 'Tối']];

export function applyTheme(t) {
  state.theme = t;
  document.documentElement.dataset.theme = t;
  store.set('theme', t);
}

export function cycleTheme() {
  const i = THEMES.findIndex(([k]) => k === state.theme);
  applyTheme(THEMES[(i + 1) % THEMES.length][0]);
}

export function themeButton() {
  const btn = h('button', { class: 'btn btn-icon', title: 'Đổi giao diện sáng/sepia/tối', 'aria-label': 'Đổi theme' }, icon(state.theme === 'dark' ? 'moon' : 'sun'));
  btn.addEventListener('click', () => { cycleTheme(); btn.replaceChildren(icon(state.theme === 'dark' ? 'moon' : 'sun')); });
  return btn;
}

/** Menu "Ngụy trang ▾" — danh sách skin do disguise.js cung cấp qua sự kiện. */
export function disguiseMenu(skins) {
  const menu = h('div', { class: 'menu', hidden: true });
  menu.append(h('div', { class: 'menu-label' }, 'Chọn giao diện ngụy trang'));
  skins.forEach((s) => menu.append(h('button', { onclick: () => { menu.hidden = true; emit('skin-enter', { id: s.id }); } }, s.label)));
  menu.append(h('hr'), h('div', { class: 'menu-label' }, 'Phím sếp: ` hoặc F12 · Chuyển skin: Ctrl+Shift+D · Thoát: Esc'));
  const btn = h('button', { class: 'btn', onclick: (e) => { e.stopPropagation(); menu.hidden = !menu.hidden; } }, icon('mask'), 'Ngụy trang ▾');
  document.addEventListener('click', () => { menu.hidden = true; });
  return h('div', { class: 'menu-wrap' }, btn, menu);
}

export async function skinList() {
  const { SKINS } = await import('./disguise.js');
  return SKINS.map((s) => ({ id: s.id, label: s.label }));
}

/** Thanh trên cùng cho thư viện/cài đặt. */
export function topbar({ view }) {
  const bar = h('header', { class: 'topbar' },
    h('div', { class: 'brand' }, h('span', { class: 'brand-mark' }, icon('book', 17)), 'BookUp'),
    view === 'settings' ? h('button', { class: 'btn', onclick: () => emit('goto', { view: state.prevView === 'settings' ? 'library' : state.prevView }) }, icon('back'), 'Quay lại') : null);
  bar.append(h('div', { class: 'spacer' }));
  if (view === 'library') {
    import('./library.js').then(({ addFile, addFolder }) => {
      add.replaceWith(h('div', { class: 'tool-group' },
        h('button', { class: 'btn btn-primary', onclick: addFile }, icon('plus'), 'Thêm sách'),
        h('button', { class: 'btn', onclick: addFolder }, icon('folder'), 'Thêm thư mục ảnh')));
    });
  }
  const add = h('span');
  bar.append(add);
  const dm = h('span');
  skinList().then((l) => dm.replaceWith(disguiseMenu(l)));
  bar.append(dm, themeButton());
  if (view !== 'settings') bar.append(h('button', { class: 'btn', onclick: () => emit('goto', { view: 'settings' }) }, icon('gear'), 'Cài đặt'));
  return bar;
}
