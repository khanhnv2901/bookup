// Skin "Hộp thư": mỗi chương là một email, nội dung chương nằm ở khung đọc.
import { esc, highlightBy, bindNav, PEOPLE, initials, pad, short, hash, rng } from './common.js';

const FOLDERS = [['Hộp thư đến', 12, true], ['Thư rác', 0], ['Bản nháp', 2], ['Đã gửi', 0], ['Đã xóa', 0], ['Lưu trữ', 0]];

function shell(list, reading) {
  return `
  <div class="ol-title"><span class="nm">hộp thư đến - thư điện tử</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
  <div class="ol-tabs"><span class="file">Tệp</span><span class="on">Trang chủ</span><span>Gửi / Nhận</span><span>Thư mục</span><span>Dạng xem</span></div>
  <div class="ol-ribbon"><button class="nb">✉ Thư mới</button><span>🗑 Xóa</span><span>▣ Lưu trữ</span><span>↩ Trả lời</span><span>↩↩ Trả lời tất cả</span><span>↪ Chuyển tiếp</span><span class="sp"></span><span class="srch">⌕ Tìm kiếm thư</span></div>
  <div class="ol-main">
    <div class="ol-folders"><div class="hd">▾ nhanvien@company.local</div>${FOLDERS.map(([n, c, on]) => `<div class="f${on ? ' on' : ''}"><span>${n}</span>${c ? `<b>${c}</b>` : ''}</div>`).join('')}</div>
    <div class="ol-list" data-keep2><div class="lh">Hộp thư đến <span>Tất cả ▾</span></div>${list}</div>
    <div class="ol-read" data-keep>${reading}</div>
  </div>
  <div class="ol-status"><span>Tất cả thư mục đã được cập nhật.</span><span class="sp"></span><span>Đã kết nối</span></div>`;
}

function mail(i, cur, subject, unread, personSeed, bodyPreview, time) {
  const [name, color] = PEOPLE[personSeed % PEOPLE.length];
  return `<div class="m${i === cur ? ' on' : ''}${unread ? ' unread' : ''}" ${i != null ? `data-nav="${i}"` : ''}><i class="av" style="background:${color}">${initials(name)}</i><div class="mm"><div class="r1"><b>${esc(name)}</b><span>${time}</span></div><div class="r2">${esc(short(subject, 46))}</div><div class="r3">${esc(short(bodyPreview, 60))}</div></div></div>`;
}

export default {
  id: 'outlook',
  label: 'Hộp thư (Outlook)',
  windowTitle: () => 'hộp thư đến - thư điện tử',
  render(root, ctx) {
    const days = ['Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Hôm qua', 'Hôm nay'];
    const dayAt = (i) => {
      const idx = days.length - 1 - (ctx.chapters.length - 1 - i);
      return days[((idx % days.length) + days.length) % days.length];
    };
    const list = ctx.chapters.map((c, i) => mail(i, ctx.chapterIndex, 'RE: ' + c.title, i !== ctx.chapterIndex && i > ctx.chapterIndex, hash(ctx.book.id) + i,
      i === ctx.chapterIndex ? ctx.paragraphs[0] || '' : 'Gửi anh/chị, em cập nhật nội dung mục này như đính kèm…', dayAt(i))).join('');
    const [name, color] = PEOPLE[(hash(ctx.book.id) + ctx.chapterIndex) % PEOPLE.length];
    const r = rng(hash(ctx.book.id) + ctx.chapterIndex);
    const reading = `<div class="rh"><h2>RE: ${esc(ctx.chapters[ctx.chapterIndex].title)}</h2>
      <div class="from"><i class="av lg" style="background:${color}">${initials(name)}</i><div><b>${esc(name)}</b> &lt;${esc(name.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/đ/g, 'd').replace(/\s+/g, '.'))}@company.local&gt;<br><span>Đến: Phòng Kế hoạch; Cc: Ban dự án</span></div><em>${dayAt(ctx.chapterIndex)}, ${pad(8 + Math.floor(r() * 10))}:${pad(Math.floor(r() * 60))}</em></div></div>
      <div class="rb"><p class="greet">Kính gửi anh/chị,</p>${ctx.paragraphs.map((p, i) => `<p data-p="${i}">${esc(p)}</p>`).join('')}<p class="sig">Trân trọng,<br><b>${esc(name)}</b><br>Phòng Kế hoạch</p></div>`;
    root.innerHTML = shell(list, reading);
    bindNav(root, ctx);
  },
  renderPanic(root) {
    const items = [
      ['Họp giao ban tuần 48', 'Nhắc lịch họp giao ban lúc 14:00 tại phòng họp tầng 5.'],
      ['Báo cáo chi phí tháng 10', 'Đính kèm bảng tổng hợp chi phí, đề nghị phòng Kế toán xác nhận.'],
      ['Yêu cầu cấp quyền truy cập', 'Đề nghị bổ sung quyền truy cập thư mục dùng chung cho nhóm dự án.'],
      ['Lịch bảo trì hệ thống cuối tuần', 'Hệ thống sẽ tạm ngừng từ 22:00 thứ Bảy đến 02:00 Chủ nhật.'],
      ['Phiếu đề nghị thanh toán', 'Vui lòng ký duyệt phiếu đề nghị thanh toán đợt 3.'],
    ];
    const list = items.map(([s, b], i) => mail(i, 0, s, i < 2, i + 1, b, ['09:41', '08:15', 'Hôm qua', 'Thứ Hai', 'Thứ Hai'][i])).join('');
    const [name, color] = PEOPLE[1];
    const reading = `<div class="rh"><h2>${esc(items[0][0])}</h2><div class="from"><i class="av lg" style="background:${color}">${initials(name)}</i><div><b>${esc(name)}</b> &lt;minh.quan@company.local&gt;<br><span>Đến: Toàn bộ phòng ban</span></div><em>09:41</em></div></div>
      <div class="rb"><p class="greet">Kính gửi các anh/chị,</p><p>Nhắc lịch họp giao ban tuần lúc 14:00 chiều nay tại phòng họp tầng 5. Đề nghị các trưởng bộ phận chuẩn bị báo cáo ngắn về tiến độ công việc.</p><p>Nội dung chính: tiến độ dự án quý 4, ngân sách còn lại, các vướng mắc cần hỗ trợ.</p><p class="sig">Trân trọng,<br><b>${esc(name)}</b></p></div>`;
    root.innerHTML = shell(list, reading);
  },
  highlight: highlightBy,
};
