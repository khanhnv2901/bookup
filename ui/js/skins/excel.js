// Skin "Bảng tính": mỗi câu một dòng ở cột G (Ghi chú), các cột khác là dữ liệu giả.
import { esc, hash, rng, highlightBy, sentenceLines, pad, fmtMoney, short, bindNav } from './common.js';

const DEPTS = ['Kế toán', 'Kinh doanh', 'IT', 'Hành chính', 'Marketing'];
const STATUS = ['Đã duyệt', 'Chờ duyệt', 'Đang xử lý'];
const COLS = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L'];
const GENERIC = [
  'Thanh toán tiền thuê văn phòng tháng 10', 'Mua văn phòng phẩm quý 4', 'Chi phí công tác phí đợt 3', 'Gia hạn bản quyền phần mềm quản lý',
  'Tiền điện nước kỳ thanh toán tháng 10', 'Chi phí quảng cáo chiến dịch cuối năm', 'Bảo trì máy chủ định kỳ', 'Tạm ứng hội nghị khách hàng',
  'Thanh toán nhà cung cấp thiết bị mạng', 'Chi phí đào tạo nhân sự mới', 'Phí vận chuyển hàng mẫu', 'Sửa chữa điều hòa khu vực tầng 3',
  'Chi phí tiếp khách đối tác', 'Gia hạn tên miền và hosting', 'Mua bản quyền phông chữ', 'Phí dịch vụ kiểm toán nội bộ',
  'Chi phí in ấn tài liệu hội thảo', 'Thanh toán cước internet quý 4', 'Mua thiết bị lưu trữ dự phòng', 'Quà tặng cuối năm cho nhân viên',
  'Phụ cấp làm thêm giờ tháng 10', 'Chi phí bảo hiểm tài sản', 'Thanh toán vé tàu xe đợt công tác', 'Chi phí họp tổng kết quý',
];

function dataRow(r, seedKey, n, note, opts = {}) {
  const dept = DEPTS[Math.floor(r() * DEPTS.length)];
  const st = opts.status || STATUS[Math.floor(r() * 3)];
  const d = new Date(2026, 9, 1 + Math.floor(n * 0.7) + Math.floor(n / 5) * 2);
  const date = `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()}`;
  const raw = opts.group ? 0 : Math.round((120000 + r() * 47880000) / 1000) * 1000;
  const amount = opts.group ? '' : fmtMoney(raw);
  return { stt: opts.group ? '' : String(n), date: opts.group ? '' : date, code: opts.group ? '' : `CP-2026-${pad(n, 4)}`, dept: opts.group ? '' : dept, st, amount, raw, note };
}

function gridHtml(rows, selected, minRows = 40) {
  let h = '<table class="xl-grid"><colgroup><col class="rn">' + COLS.map((c) => `<col class="c${c}">`).join('') + '</colgroup><thead><tr><th class="corner"></th>' +
    COLS.map((c) => `<th data-col="${c}">${c}</th>`).join('') + '</tr></thead><tbody>';
  const head = ['STT', 'Ngày', 'Mã hạng mục', 'Bộ phận', 'Trạng thái', 'Số tiền (VNĐ)', 'Ghi chú'];
  h += '<tr><th class="rh">1</th>' + head.map((t, i) => `<td class="hdr c${COLS[i]}">${t}</td>`).join('') + COLS.slice(7).map(() => '<td></td>').join('') + '</tr>';
  const total = Math.max(minRows, rows.length + 2);
  for (let i = 0; i < total - 1; i++) {
    const rn = i + 2;
    const row = rows[i];
    if (!row) { h += `<tr><th class="rh">${rn}</th>${COLS.map(() => '<td></td>').join('')}</tr>`; continue; }
    const g = row.st === 'Nhóm';
    h += `<tr ${row.p != null ? `data-p="${row.p}"` : ''} class="${g ? 'grp' : ''}"><th class="rh">${rn}</th>` +
      `<td class="num">${esc(row.stt)}</td><td>${esc(row.date)}</td><td>${esc(row.code)}</td><td>${esc(row.dept)}</td>` +
      `<td class="st st-${g ? 'g' : row.st === 'Đã duyệt' ? 'ok' : row.st === 'Chờ duyệt' ? 'wait' : 'proc'}">${esc(row.st)}</td>` +
      `<td class="num">${esc(row.amount)}</td><td class="nt" data-cell="G${rn}">${esc(row.note)}</td>${COLS.slice(7).map(() => '<td></td>').join('')}</tr>`;
  }
  return h + '</tbody></table>';
}

function chrome(innerGrid, tabs, activeTab, status) {
  return `
  <div class="xl-title"><span class="xl-qa"><i></i><i></i><i></i></span><span class="xl-name">bao_cao_chi_phi_q4.xlsx - excel</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
  <div class="xl-tabs"><span class="file">Tệp</span><span class="on">Trang chủ</span><span>Chèn</span><span>Bố cục trang</span><span>Công thức</span><span>Dữ liệu</span><span>Xem lại</span><span>Dạng xem</span></div>
  <div class="xl-ribbon">
    <div class="grp"><div class="big"><b>⎘</b>Dán</div><div class="sm"><span>✂ Cắt</span><span>⧉ Sao chép</span></div><label>Bảng nháp</label></div>
    <div class="grp"><div class="row"><span class="sel">Arial</span><span class="sel w">11</span></div><div class="row"><b>B</b><i>I</i><u>U</u><span class="clr a"></span><span class="clr b"></span></div><label>Phông chữ</label></div>
    <div class="grp"><div class="row"><span>≡</span><span>≡</span><span>≡</span></div><div class="row"><span>⇤</span><span>⇥</span><span class="wide">Gộp &amp; căn giữa</span></div><label>Căn lề</label></div>
    <div class="grp"><div class="row"><span class="sel">Chung</span></div><div class="row"><span>₫</span><span>%</span><span>,</span><span>.0</span></div><label>Số</label></div>
    <div class="grp"><div class="sm"><span>▦ Định dạng có điều kiện</span><span>▤ Định dạng bảng</span><span>▥ Kiểu ô</span></div><label>Kiểu</label></div>
    <div class="grp"><div class="sm"><span>＋ Chèn</span><span>－ Xóa</span><span>▭ Định dạng</span></div><label>Ô</label></div>
    <div class="grp"><div class="sm"><span>Σ Tự động tính tổng</span><span>⇅ Sắp xếp &amp; lọc</span><span>⌕ Tìm &amp; chọn</span></div><label>Chỉnh sửa</label></div>
  </div>
  <div class="xl-fx"><div class="nameb" id="xl-name">G3</div><span class="fxl">fx</span><div class="fxin" id="xl-fx"></div></div>
  <div class="xl-body" data-keep>${innerGrid}</div>
  <div class="xl-sheets"><span class="nav">◂ ▸</span><div class="tabs">${tabs}</div><span class="plus">＋</span></div>
  <div class="xl-status"><span>${status}</span><span class="sp"></span><span>▦ ▤ ▥</span><span>―――○―――</span><span>100%</span></div>`;
}

function wireSelect(root) {
  const nameb = root.querySelector('#xl-name'); const fx = root.querySelector('#xl-fx');
  root.querySelectorAll('.xl-grid td').forEach((td) => td.addEventListener('click', () => {
    root.querySelectorAll('.xl-grid .sel').forEach((e) => e.classList.remove('sel'));
    root.querySelectorAll('.xl-grid th.act').forEach((e) => e.classList.remove('act'));
    td.classList.add('sel');
    const tr = td.parentElement;
    const col = COLS[td.cellIndex - 1] || 'A';
    const rn = tr.querySelector('th.rh').textContent;
    tr.querySelector('th.rh').classList.add('act');
    root.querySelector(`th[data-col="${col}"]`)?.classList.add('act');
    nameb.textContent = col + rn;
    fx.textContent = td.textContent;
  }));
  const first = root.querySelector('td.nt');
  first?.click();
}

export default {
  id: 'excel',
  label: 'Bảng tính (Excel)',
  windowTitle: () => 'bao_cao_chi_phi_q4.xlsx - excel',
  render(root, ctx) {
    const r = rng(hash(ctx.book.id) + ctx.chapterIndex * 7919);
    const rows = [];
    let n = 0;
    rows.push({ ...dataRow(r, '', 0, `— ${ctx.chapters[ctx.chapterIndex].title} —`, { group: true, status: 'Nhóm' }), p: null });
    sentenceLines(ctx.paragraphs).forEach((l) => { n++; rows.push({ ...dataRow(r, '', n, l.text), p: l.p }); });
    const sum = rows.reduce((acc, row) => acc + (row.raw || 0), 0);
    const tabs = ctx.chapters.map((c, i) => `<span class="tab${i === ctx.chapterIndex ? ' on' : ''}" data-nav="${i}">${esc(short(c.title, 22))}</span>`).join('') + '<span class="tab">Tổng hợp</span>';
    root.innerHTML = chrome(gridHtml(rows), tabs, 'Sẵn sàng', `Số dòng: ${n} &nbsp; Tổng: ${fmtMoney(sum)}`);
    bindNav(root, ctx); wireSelect(root);
  },
  renderPanic(root) {
    const r = rng(20261129);
    const rows = GENERIC.map((t, i) => dataRow(r, '', i + 1, t));
    const sum = rows.reduce((acc, row) => acc + (row.raw || 0), 0);
    const tabs = '<span class="tab on">Data</span><span class="tab">Tổng hợp</span><span class="tab">Biểu đồ</span><span class="tab">Ghi chú</span>';
    root.innerHTML = chrome(gridHtml(rows), tabs, 'Sẵn sàng', `Số dòng: ${rows.length} &nbsp; Tổng: ${fmtMoney(sum)}`);
    wireSelect(root);
  },
  highlight: highlightBy,
};
