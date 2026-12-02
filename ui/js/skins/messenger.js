// Skin kiểu "app nhắn tin" (Zalo, WhatsApp, Telegram): mỗi chương là một cuộc trò chuyện, mỗi đoạn là một tin nhắn.
// Chỉ mô phỏng bố cục và màu sắc chung; mọi biểu tượng là SVG nét mảnh đơn giản, không dùng logo hay tài sản thương hiệu thật.
import { esc, highlightBy, bindNav, PEOPLE, initials, pad, hash, short } from './common.js';

const PANIC_CHATS = ['Nhóm dự án Q4', 'Phòng Kế toán', 'Lan Anh', 'Minh Quân', 'Họp giao ban'];
const PANIC_TALK = [
  ['Lan Anh', 'Mọi người nhớ cập nhật tiến độ vào bảng theo dõi trước 16:00 hôm nay nhé.'],
  [null, 'Dạ em gửi bản báo cáo tuần vào thư mục chung rồi ạ.'],
  ['Hồng Nhung', 'Cuộc họp chiều nay dời sang 15:30, phòng họp tầng 5.'],
  ['Đức Thịnh', 'Ok, mình sẽ chuẩn bị số liệu chi phí quý 4 trước giờ họp.'],
  [null, 'Em kiểm tra phiếu đề nghị thanh toán đợt 3 xong sẽ báo lại.'],
  ['Thu Hà', 'Cảm ơn em, có gì cần ký thì gửi chị trước 17:00 nhé.'],
];
const PREVIEWS = [
  'Đã cập nhật tài liệu mới nhất…',
  'Ok, mình đã xem qua phần này rồi',
  'Gửi anh/chị bản tổng hợp để rà lại',
  'Đã nhận, để mình kiểm tra thêm nhé',
  'Mọi người xem trước giúp mình mục này',
];

const hm = (min) => `${pad(Math.floor(min / 60) % 24)}:${pad(min % 60)}`;
const color = (name) => (PEOPLE.find((p) => p[0] === name) || PEOPLE[hash(name) % PEOPLE.length])[1];

// Biểu tượng SVG đơn sắc mảnh (tránh emoji màu hệ thống gây lệch tông).
const ic = (d, s = 18) =>
  `<svg class="ms-ic" viewBox="0 0 24 24" width="${s}" height="${s}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
const IC = {
  chat: ic('<path d="M21 11.5a8.5 8.5 0 0 1-12.4 7.5L3 20.5l1.5-5.1A8.5 8.5 0 1 1 21 11.5Z"/>', 20),
  contacts: ic('<circle cx="9" cy="8" r="3.2"/><path d="M3.5 19a5.5 5.5 0 0 1 11 0"/><circle cx="17" cy="9" r="2.4"/><path d="M16.5 14.5a4.2 4.2 0 0 1 4 4.5"/>', 20),
  todo: ic('<rect x="4" y="4" width="16" height="16" rx="3"/><path d="m8.5 12 2.3 2.3 4.7-4.8"/>', 20),
  cloud: ic('<path d="M6.5 18h11a4 4 0 0 0 .8-7.9A5.5 5.5 0 0 0 7.6 8.3 4.2 4.2 0 0 0 6.5 18Z"/>', 20),
  status: ic('<circle cx="12" cy="12" r="8" stroke-dasharray="14 4"/><circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none"/>', 20),
  channels: ic('<path d="M4 6h16M4 12h16M4 18h10"/>', 20),
  gear: ic('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.2a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.2a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3h.1a1.6 1.6 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.2a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8v.1a1.6 1.6 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.2a1.6 1.6 0 0 0-1.5 1Z"/>', 20),
  menu: ic('<path d="M4 7h16M4 12h16M4 17h16"/>', 18),
  search: ic('<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.2 4.2"/>', 16),
  phone: ic('<path d="M5.5 4h3.2l1.4 3.6-2 1.5a11 11 0 0 0 6.8 6.8l1.5-2L20 15.3v3.2a1.5 1.5 0 0 1-1.6 1.5A15.5 15.5 0 0 1 4 5.6 1.5 1.5 0 0 1 5.5 4Z"/>', 17),
  video: ic('<rect x="3" y="6.5" width="13" height="11" rx="2"/><path d="m16 10.5 5-3v9l-5-3Z"/>', 18),
  more: ic('<circle cx="12" cy="5.5" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="18.5" r="1.4" fill="currentColor" stroke="none"/>', 18),
  smile: ic('<circle cx="12" cy="12" r="9"/><path d="M8.5 14.5a4.2 4.2 0 0 0 7 0"/><circle cx="9.2" cy="10" r="1" fill="currentColor" stroke="none"/><circle cx="14.8" cy="10" r="1" fill="currentColor" stroke="none"/>', 19),
  clip: ic('<path d="m20.5 11.2-8.4 8.4a5 5 0 0 1-7.1-7.1l9.2-9.2a3.3 3.3 0 0 1 4.7 4.7l-9.2 9.2a1.7 1.7 0 0 1-2.4-2.4l8.1-8.1"/>', 18),
  image: ic('<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><circle cx="9" cy="9.5" r="1.5"/><path d="m20.5 16-4.8-4.8a1.5 1.5 0 0 0-2.1 0L6.5 18.5"/>', 18),
  plus: ic('<path d="M12 5v14M5 12h14"/>', 19),
  send: ic('<path d="M4 12 20 4.5 15.5 20l-3.6-5.7L4 12Z"/><path d="M20 4.5 11.9 14.3"/>', 18),
};

/** Mục danh sách trò chuyện: dùng được bằng chuột và bàn phím (Tab, Enter/Space). */
function item(name, preview, time, { on = false, nav = null, unread = 0 } = {}) {
  const attrs = nav != null ? ` data-nav="${nav}" role="button" tabindex="0"` : '';
  return `<div class="ms-it${on ? ' on' : ''}"${attrs}${on ? ' aria-current="true"' : ''}><i class="av" style="background:${color(name)}">${esc(initials(name))}</i>`
    + `<div class="ms-itb"><div class="ms-itr"><b>${esc(short(name, 30))}</b><span>${time}</span></div>`
    + `<div class="ms-itr"><span class="pv">${esc(short(preview, 44))}</span>${unread ? `<em>${unread}</em>` : ''}</div></div></div>`;
}

function bubble(name, time, text, p, showName, colorSender) {
  const out = name == null;
  const av = out ? '' : showName
    ? `<i class="av" style="background:${color(name)}">${esc(initials(name))}</i>`
    : `<i class="av ghost" aria-hidden="true"></i>`;
  const nmStyle = !out && colorSender ? ` style="color:${color(name)}"` : '';
  return `<div class="ms-row${out ? ' out' : ''}${showName ? ' first' : ' cont'}">${av}`
    + `<div class="ms-b"${p != null ? ` data-p="${p}"` : ''}>${!out && showName ? `<div class="nm"${nmStyle}>${esc(name)}</div>` : ''}`
    + `<div class="tx">${esc(text)}</div><div class="tm">${time}${out ? ' <span class="ck" aria-hidden="true">✓✓</span>' : ''}</div></div></div>`;
}

let refocus = false;   // vừa mở cuộc trò chuyện bằng bàn phím: giữ tiêu điểm ở mục đang mở sau khi vẽ lại

function keyNav(root) {
  root.querySelectorAll('[data-nav]').forEach((el) => el.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); refocus = true; el.click(); }
  }));
  if (refocus) { refocus = false; root.querySelector('.ms-it.on')?.focus({ preventScroll: true }); }
}

/**
 * Tạo skin từ một "giao diện" (theme): khác nhau ở bố cục thanh bên, bộ lọc, khung nhập và bảng màu.
 */
export function messengerSkin(theme) {
  function sideTop() {
    const hdr = theme.sideHeader ? `<div class="ms-shdr"><b>${theme.sideHeader}</b><span class="sp"></span><i>${IC.more}</i></div>` : '';
    const srch = theme.menuBtn
      ? `<div class="ms-srch-row"><i class="ms-menu" aria-hidden="true">${IC.menu}</i><div class="ms-srch">${IC.search}<span>${theme.search}</span></div></div>`
      : `<div class="ms-srch">${IC.search}<span>${theme.search}</span></div>`;
    const filters = theme.filters
      ? `<div class="ms-flt">${theme.filters.map((f, i) => `<span${i === 0 ? ' class="on"' : ''}>${f}</span>`).join('')}</div>`
      : '';
    return hdr + srch + filters;
  }

  function composer() {
    if (theme.composeStyle === 'zalo') {
      return `<div class="ms-comp-wrap">
        <div class="ms-ctool"><i>${IC.smile}</i><i>${IC.image}</i><i>${IC.clip}</i></div>
        <div class="ms-comp"><span>${theme.compose}</span><span class="sp"></span><i class="snd">${IC.send}</i></div>
      </div>`;
    }
    if (theme.composeStyle === 'whatsapp') {
      return `<div class="ms-comp wa-comp"><i>${IC.plus}</i><i>${IC.smile}</i><div class="ms-inp">${theme.compose}</div><i class="snd">${IC.send}</i></div>`;
    }
    // telegram
    return `<div class="ms-comp tg-comp"><i>${IC.clip}</i><span>${theme.compose}</span><span class="sp"></span><i>${IC.smile}</i><i class="snd">${IC.send}</i></div>`;
  }

  function frame(list, headHtml, msgs) {
    const rail = theme.rail.map((k, i) => `<i${i === 0 ? ' class="on"' : ''} aria-hidden="true">${IC[k]}</i>`).join('');
    return `
    <div class="ms-title"><span class="nm">${theme.title}</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
    <div class="ms-main">
      ${rail ? `<div class="ms-rail"><span class="me" aria-hidden="true">NV<b></b></span>${rail}<span class="sp"></span><i aria-hidden="true">${IC.gear}</i></div>` : ''}
      <div class="ms-side">${sideTop()}<div class="ms-list">${list}</div></div>
      <div class="ms-chat">
        <div class="ms-head">${headHtml}</div>
        <div class="ms-msgs" data-keep tabindex="0" aria-label="Tin nhắn">${msgs}</div>
        ${composer()}
      </div>
    </div>`;
  }

  function head(name, sub) {
    return `<i class="av" style="background:${color(name)}">${esc(initials(name))}</i>`
      + `<div class="ms-hn"><b>${esc(short(name, 60))}</b><span>${esc(sub)}</span></div><span class="sp"></span>`
      + `<i aria-hidden="true">${IC.search}</i><i aria-hidden="true">${theme.videoIcon ? IC.video : IC.phone}</i><i aria-hidden="true">${IC.more}</i>`;
  }

  return {
    id: theme.id,
    label: theme.label,
    windowTitle: () => theme.title,
    render(root, ctx) {
      const base = hash(ctx.book.id) + ctx.chapterIndex;
      const members = 4 + (hash(ctx.book.id) % 9);
      const curPreview = short(ctx.paragraphs[0] || 'Đã xem', 42);
      const list = ctx.chapters.map((c, i) => {
        const pv = i === ctx.chapterIndex
          ? curPreview
          : i < ctx.chapterIndex
            ? 'Đã xem'
            : PREVIEWS[(base + i) % PREVIEWS.length];
        return item(c.title, pv, i === ctx.chapterIndex ? 'Vừa xong' : `${1 + ((i * 3) % 6)} giờ`,
          { on: i === ctx.chapterIndex, nav: i, unread: i > ctx.chapterIndex ? 1 + ((i + base) % 5) : 0 });
      }).join('');
      let min = 8 * 60 + 41 + ctx.chapterIndex * 7;
      let prev;
      const msgs = '<div class="ms-dv"><span>Hôm nay</span></div>' + ctx.paragraphs.map((p, i) => {
        const r = (base + i * 7) % 10;
        const name = r < 3 ? null : PEOPLE[(base + i) % PEOPLE.length][0];   // ~30% là tin "của mình"
        min += 1 + ((i * 7 + base) % 4);
        const html = bubble(name, hm(min), p, i, name !== prev, theme.colorSender);
        prev = name;
        return html;
      }).join('');
      root.innerHTML = frame(list, head(ctx.chapters[ctx.chapterIndex].title, `${members} thành viên`), msgs);
      bindNav(root, ctx);
      keyNav(root);
    },
    renderPanic(root) {
      const list = PANIC_CHATS.map((n, i) => item(n, i === 0 ? 'Thu Hà: Cảm ơn em, có gì cần ký…' : 'Đã nhận file báo cáo', i === 0 ? '09:31' : `${i + 1} giờ`, { on: i === 0, unread: i === 1 ? 2 : 0 })).join('');
      let min = 9 * 60 + 12;
      let prev;
      const msgs = '<div class="ms-dv"><span>Hôm nay</span></div>' + PANIC_TALK.map(([n, t]) => {
        min += 3; const html = bubble(n, hm(min), t, null, n !== prev, theme.colorSender); prev = n; return html;
      }).join('');
      root.innerHTML = frame(list, head(PANIC_CHATS[0], '12 thành viên'), msgs);
    },
    highlight: highlightBy,
  };
}

export const zalo = messengerSkin({
  id: 'zalo', label: 'Zalo', title: 'Zalo',
  rail: ['chat', 'contacts', 'todo', 'cloud'],
  filters: ['Tất cả', 'Chưa đọc'],
  search: 'Tìm kiếm', compose: 'Nhập @, tin nhắn…',
  composeStyle: 'zalo', videoIcon: true, colorSender: false,
});

export const whatsapp = messengerSkin({
  id: 'whatsapp', label: 'WhatsApp', title: 'WhatsApp',
  rail: ['chat', 'status', 'channels'],
  sideHeader: 'Đoạn chat',
  filters: ['Tất cả', 'Chưa đọc', 'Nhóm'],
  search: 'Tìm kiếm hoặc bắt đầu đoạn chat mới', compose: 'Nhập tin nhắn',
  composeStyle: 'whatsapp', videoIcon: false, colorSender: true,
});

export const telegram = messengerSkin({
  id: 'telegram', label: 'Telegram', title: 'Telegram',
  rail: [], menuBtn: true,
  search: 'Tìm kiếm', compose: 'Viết tin nhắn…',
  composeStyle: 'telegram', videoIcon: false, colorSender: true,
});
