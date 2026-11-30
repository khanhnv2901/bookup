// Thanh trên cùng dùng chung (thư viện/cài đặt) + menu Ngụy trang + đổi theme.
import { state, emit } from './state.js';
import { h, icon, store } from './util.js';
import { vocabNavButton } from './vocab-store.js';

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

const THEME_ICON = { light: 'sun', sepia: 'page', dark: 'moon' };

/** Nút đổi giao diện: biểu tượng và tooltip phản ánh theme hiện tại (sáng = mặt trời, sepia = trang giấy, tối = mặt trăng). */
export function themeButton() {
  const btn = h('button', { class: 'btn btn-icon' });
  const draw = () => {
    const i = THEMES.findIndex(([k]) => k === state.theme);
    const cur = THEMES[i][1];
    const next = THEMES[(i + 1) % THEMES.length][1];
    btn.title = `Giao diện: ${cur}. Bấm để đổi sang ${next}`;
    btn.setAttribute('aria-label', `Đổi giao diện (đang là ${cur})`);
    btn.replaceChildren(icon(THEME_ICON[state.theme] || 'sun'));
  };
  btn.addEventListener('click', () => { cycleTheme(); draw(); });
  draw();
  return btn;
}

// Một listener dùng chung để đóng mọi menu thả xuống khi bấm ra ngoài / bấm Esc (gắn một lần, không tăng theo số lần vẽ lại).
const openMenus = new Set();
let menuWired = false;
function wireMenus() {
  if (menuWired) return;
  menuWired = true;
  document.addEventListener('click', (e) => {
    for (const m of openMenus) { if (!m.menu.isConnected) openMenus.delete(m); else if (!m.menu.hidden && !m.wrap.contains(e.target)) m.close(); }
  });
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    for (const m of openMenus) if (m.menu.isConnected && !m.menu.hidden) { e.stopPropagation(); m.close(true); }
  }, true);
}

/**
 * Gắn hành vi menu/popover thả xuống: aria-haspopup/expanded, đóng khi bấm ngoài hoặc Esc (trả focus về nút).
 * opts.kind: 'menu' (mặc định; ↑/↓ chọn mục role=menuitem) | 'dialog' (popover có điều khiển bên trong).
 * opts.onToggle(open): gọi mỗi khi mở/đóng. Trả { toggle, close, open, isOpen }.
 */
export function dropdown(btn, menu, wrap, opts = {}) {
  wireMenus();
  const kind = opts.kind || 'menu';
  btn.setAttribute('aria-haspopup', kind);
  btn.setAttribute('aria-expanded', 'false');
  const items = () => [...menu.querySelectorAll('[role=menuitem]:not([disabled])')].filter((el) => !el.closest('[hidden]'));
  const entry = {
    menu, wrap,
    isOpen: () => !menu.hidden,
    close: (focusBtn) => {
      const was = !menu.hidden;
      menu.hidden = true; btn.setAttribute('aria-expanded', 'false');
      if (focusBtn) btn.focus();
      if (was) opts.onToggle?.(false);
    },
    open: (focusFirst = false) => {
      for (const m of openMenus) if (m !== entry && !m.menu.hidden) m.close();
      menu.hidden = false; btn.setAttribute('aria-expanded', 'true');
      opts.onToggle?.(true);
      if (focusFirst) (kind === 'menu' ? items()[0] : menu.querySelector('button, select, input'))?.focus();
    },
    toggle: () => (menu.hidden ? entry.open() : entry.close()),
  };
  openMenus.add(entry);
  btn.addEventListener('click', (e) => { e.stopPropagation(); entry.toggle(); });
  if (kind === 'menu') {
    btn.addEventListener('keydown', (e) => { if (e.key === 'ArrowDown') { e.preventDefault(); entry.open(true); } });
    menu.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      const l = items(); if (!l.length) return;
      e.preventDefault();
      const i = l.indexOf(document.activeElement);
      l[(i + (e.key === 'ArrowDown' ? 1 : -1) + l.length) % l.length].focus();
    });
  }
  return entry;
}

/** Menu "Ngụy trang ▾" — danh sách skin do disguise.js cung cấp qua sự kiện. */
export function disguiseMenu(skins) {
  const menu = h('div', { class: 'menu', hidden: true });
  menu.append(h('div', { class: 'menu-label' }, 'Chọn giao diện ngụy trang'));
  let dd = null;
  skins.forEach((s) => menu.append(h('button', { role: 'menuitem', onclick: () => { dd.close(); emit('skin-enter', { id: s.id }); } }, s.label)));
  menu.append(h('hr'), h('div', { class: 'menu-label' }, 'Phím sếp: F12, hoặc ` khi không đang gõ chữ · Chuyển skin: Ctrl+Shift+D · Thoát: Esc'));
  const btn = h('button', { class: 'btn' }, icon('mask'), 'Ngụy trang ▾');
  const wrap = h('div', { class: 'menu-wrap' }, btn, menu);
  dd = dropdown(btn, menu, wrap);
  return wrap;
}

export async function skinList() {
  const { SKINS } = await import('./disguise.js');
  return SKINS.map((s) => ({ id: s.id, label: s.label }));
}

/** Thanh trên cùng cho thư viện/cài đặt. */
export function topbar({ view }) {
  const bar = h('header', { class: 'topbar' },
    h('div', { class: 'brand' }, h('span', { class: 'brand-mark' }, icon('book', 17)), 'BookUp'),
    view === 'settings' ? h('button', { class: 'btn', onclick: () => emit('goto', { view: state.prevView === 'settings' ? 'library' : state.prevView }) }, icon('back'), 'Quay lại') : null,
    view === 'vocab' ? h('button', { class: 'btn', onclick: () => emit('goto', { view: state.vocabFrom === 'vocab' ? 'library' : state.vocabFrom }) }, icon('back'), 'Quay lại') : null);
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
  if (view === 'library') bar.append(vocabNavButton());
  if (view !== 'settings') bar.append(h('button', { class: 'btn', onclick: () => emit('goto', { view: 'settings' }) }, icon('gear'), 'Cài đặt'));
  return bar;
}
