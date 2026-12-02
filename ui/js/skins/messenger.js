// Skin kiểu "app nhắn tin" (Zalo, WhatsApp, Telegram): mỗi chương là một cuộc trò chuyện, mỗi đoạn là một tin nhắn.
// Chỉ mô phỏng bố cục và màu sắc chung; mọi biểu tượng là ký tự/CSS đơn giản, không dùng logo hay tài sản thương hiệu thật.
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

const hm = (min) => `${pad(Math.floor(min / 60) % 24)}:${pad(min % 60)}`;
const color = (name) => (PEOPLE.find((p) => p[0] === name) || PEOPLE[hash(name) % PEOPLE.length])[1];

/** Mục danh sách trò chuyện: dùng được bằng chuột và bàn phím (Tab, Enter/Space). */
function item(name, preview, time, { on = false, nav = null, unread = 0 } = {}) {
  const attrs = nav != null ? ` data-nav="${nav}" role="button" tabindex="0"` : '';
  return `<div class="ms-it${on ? ' on' : ''}"${attrs}${on ? ' aria-current="true"' : ''}><i class="av" style="background:${color(name)}">${esc(initials(name))}</i>`
    + `<div class="ms-itb"><div class="ms-itr"><b>${esc(short(name, 30))}</b><span>${time}</span></div>`
    + `<div class="ms-itr"><span class="pv">${esc(short(preview, 44))}</span>${unread ? `<em>${unread}</em>` : ''}</div></div></div>`;
}

function bubble(name, time, text, p, showName) {
  const out = name == null;
  return `<div class="ms-row${out ? ' out' : ''}">${out ? '' : `<i class="av" style="background:${color(name)}">${esc(initials(name))}</i>`}`
    + `<div class="ms-b"${p != null ? ` data-p="${p}"` : ''}>${!out && showName ? `<div class="nm">${esc(name)}</div>` : ''}`
    + `<div class="tx">${esc(text)}</div><div class="tm">${time}${out ? ' <span aria-hidden="true">✓✓</span>' : ''}</div></div></div>`;
}

let refocus = false;   // vừa mở cuộc trò chuyện bằng bàn phím: giữ tiêu điểm ở mục đang mở sau khi vẽ lại

function keyNav(root) {
  root.querySelectorAll('[data-nav]').forEach((el) => el.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); refocus = true; el.click(); }
  }));
  if (refocus) { refocus = false; root.querySelector('.ms-it.on')?.focus({ preventScroll: true }); }
}

/**
 * Tạo skin từ một "giao diện" (theme): khác nhau ở bố cục khung, chữ và màu; phần vẽ tin nhắn dùng chung.
 * theme: { id, label, title, rail: [ký tự], search, compose, layout(parts) }
 */
export function messengerSkin(theme) {
  function frame(list, head, msgs) {
    const rail = theme.rail.map((c, i) => `<i${i === 0 ? ' class="on"' : ''} aria-hidden="true">${c}</i>`).join('');
    return `
    <div class="ms-title"><span class="nm">${theme.title}</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
    <div class="ms-main">
      ${rail ? `<div class="ms-rail"><span class="me">TÔI</span>${rail}<span class="sp"></span><i aria-hidden="true">⚙</i></div>` : ''}
      <div class="ms-side"><div class="ms-srch"><span aria-hidden="true">⌕</span> ${theme.search}</div><div class="ms-list">${list}</div></div>
      <div class="ms-chat">
        <div class="ms-head">${head}</div>
        <div class="ms-msgs" data-keep tabindex="0" aria-label="Tin nhắn">${msgs}</div>
        <div class="ms-comp"><i aria-hidden="true">☺</i><span>${theme.compose}</span><span class="sp"></span><i aria-hidden="true">📎</i><i class="snd" aria-hidden="true">➤</i></div>
      </div>
    </div>`;
  }

  function head(name, sub) {
    return `<i class="av" style="background:${color(name)}">${esc(initials(name))}</i>`
      + `<div class="ms-hn"><b>${esc(short(name, 60))}</b><span>${esc(sub)}</span></div><span class="sp"></span><i aria-hidden="true">⌕</i><i aria-hidden="true">☎</i><i aria-hidden="true">⋮</i>`;
  }

  return {
    id: theme.id,
    label: theme.label,
    windowTitle: () => theme.title,
    render(root, ctx) {
      const base = hash(ctx.book.id) + ctx.chapterIndex;
      const members = 4 + (hash(ctx.book.id) % 9);
      const list = ctx.chapters.map((c, i) => item(c.title, i < ctx.chapterIndex ? 'Đã xem' : 'Tin nhắn mới', i === ctx.chapterIndex ? 'Vừa xong' : `${1 + ((i * 3) % 6)} giờ`,
        { on: i === ctx.chapterIndex, nav: i, unread: i > ctx.chapterIndex ? 1 + ((i + base) % 5) : 0 })).join('');
      let min = 8 * 60 + 41 + ctx.chapterIndex * 7;
      let prev;
      const msgs = '<div class="ms-dv"><span>Hôm nay</span></div>' + ctx.paragraphs.map((p, i) => {
        const r = (base + i * 7) % 10;
        const name = r < 3 ? null : PEOPLE[(base + i) % PEOPLE.length][0];   // ~30% là tin "của mình"
        min += 1 + ((i * 7 + base) % 4);
        const html = bubble(name, hm(min), p, i, name !== prev);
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
        min += 3; const html = bubble(n, hm(min), t, null, n !== prev); prev = n; return html;
      }).join('');
      root.innerHTML = frame(list, head(PANIC_CHATS[0], '12 thành viên'), msgs);
    },
    highlight: highlightBy,
  };
}

export const zalo = messengerSkin({
  id: 'zalo', label: 'Zalo', title: 'Zalo',
  rail: ['✉', '☰', '☑', '☁'], search: 'Tìm kiếm', compose: 'Nhập tin nhắn…',
});

export const whatsapp = messengerSkin({
  id: 'whatsapp', label: 'WhatsApp', title: 'WhatsApp',
  rail: ['✉', '◌', '☷'], search: 'Tìm kiếm hoặc bắt đầu cuộc trò chuyện mới', compose: 'Nhập tin nhắn',
});

export const telegram = messengerSkin({
  id: 'telegram', label: 'Telegram', title: 'Telegram',
  rail: [], search: 'Tìm kiếm', compose: 'Viết tin nhắn…',
});
