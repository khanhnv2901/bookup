// Skin "Chat nhóm": mỗi đoạn là một tin nhắn của một "đồng nghiệp".
import { esc, highlightBy, bindNav, PEOPLE, initials, pad, hash, short } from './common.js';
import { slug } from '../util.js';

function shell(channels, header, msgs) {
  return `
  <div class="ch-title"><span class="nm">nhóm dự án - trò chuyện</span><span class="srch">⌕ Tìm kiếm</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
  <div class="ch-main">
    <div class="ch-rail"><i class="on">▤</i><i>☰</i><i>▦</i><i>☎</i><span class="sp"></span><i>⚙</i></div>
    <div class="ch-side"><div class="hd">Nhóm dự án</div><div class="sec">▾ Kênh</div><div class="chs" data-keep2>${channels}</div><div class="sec">▾ Tin nhắn trực tiếp</div>
      <div class="dm"><i class="av" style="background:#2e86ab">MQ</i>Minh Quân<b class="on"></b></div><div class="dm"><i class="av" style="background:#d1495b">LA</i>Lan Anh<b></b></div><div class="dm"><i class="av" style="background:#3d9970">ĐT</i>Đức Thịnh<b class="on"></b></div></div>
    <div class="ch-content">
      <div class="ch-head">${header}</div>
      <div class="ch-msgs" data-keep>${msgs}</div>
      <div class="ch-comp"><span>Nhắn tin trong kênh…</span><span class="sp"></span><i>☺</i><i>＠</i><i>➤</i></div>
    </div>
  </div>`;
}

function msg(name, color, time, text, p) {
  return `<div class="msg" ${p != null ? `data-p="${p}"` : ''}><i class="av lg" style="background:${color}">${initials(name)}</i><div class="mb"><div class="mh"><b>${esc(name)}</b><span>${time}</span></div><div class="mt">${esc(text)}</div></div></div>`;
}

export default {
  id: 'chat',
  label: 'Chat nhóm (Teams)',
  windowTitle: () => 'nhóm dự án - trò chuyện',
  render(root, ctx) {
    const channels = ctx.chapters.map((c, i) => `<div class="c${i === ctx.chapterIndex ? ' on' : ''}" data-nav="${i}"><span>#</span> ${esc(short(slug(c.title, '-'), 24))}${i > ctx.chapterIndex ? '<b></b>' : ''}</div>`).join('');
    const ch = ctx.chapters[ctx.chapterIndex];
    const header = `<b># ${esc(slug(ch.title, '-'))}</b><span class="tp">${esc(short(ch.title, 70))}</span><span class="sp"></span><span class="mem">👥 ${5 + (hash(ctx.book.id) % 9)} thành viên</span>`;
    let min = 9 * 60 + 2 + ctx.chapterIndex * 7;
    const base = hash(ctx.book.id) + ctx.chapterIndex;
    const msgs = '<div class="dv"><span>Hôm nay</span></div>' + ctx.paragraphs.map((p, i) => {
      const [name, color] = PEOPLE[(base + i) % PEOPLE.length];
      min += 1 + ((i * 7 + base) % 4);
      return msg(name, color, `${pad(Math.floor(min / 60) % 24)}:${pad(min % 60)}`, p, i);
    }).join('');
    root.innerHTML = shell(channels, header, msgs);
    bindNav(root, ctx);
  },
  renderPanic(root) {
    const channels = ['chung', 'ke-hoach', 'ky-thuat', 'thong-bao', 'ngoai-gio'].map((c, i) => `<div class="c${i === 0 ? ' on' : ''}"><span>#</span> ${c}${i === 1 ? '<b></b>' : ''}</div>`).join('');
    const header = `<b># chung</b><span class="tp">Thông báo và trao đổi chung của nhóm</span><span class="sp"></span><span class="mem">👥 12 thành viên</span>`;
    const talk = [
      ['Lan Anh', 'Mọi người nhớ cập nhật tiến độ vào bảng theo dõi trước 16:00 hôm nay nhé.'],
      ['Minh Quân', 'Mình đã gửi bản báo cáo tuần vào thư mục dùng chung, anh chị xem giúp.'],
      ['Hồng Nhung', 'Cuộc họp chiều nay dời sang 15:30, phòng họp tầng 5.'],
      ['Đức Thịnh', 'Ok, mình sẽ chuẩn bị số liệu chi phí quý 4 trước giờ họp.'],
      ['Thu Hà', 'Nhờ anh Quân kiểm tra giúp phiếu đề nghị thanh toán đợt 3 nhé.'],
    ];
    let min = 9 * 60 + 12;
    const msgs = '<div class="dv"><span>Hôm nay</span></div>' + talk.map(([n, t], i) => {
      const color = PEOPLE.find((p) => p[0] === n)[1]; min += 3 + i;
      return msg(n, color, `${pad(Math.floor(min / 60))}:${pad(min % 60)}`, t);
    }).join('');
    root.innerHTML = shell(channels, header, msgs);
  },
  highlight: highlightBy,
};
