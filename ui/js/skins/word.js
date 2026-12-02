// Skin "Soạn thảo văn bản": trang A4 giữa nền xám, trình bày như quy trình nội bộ.
import { esc, highlightBy, bindNav } from './common.js';

function ribbon() {
  return `
  <div class="wd-title"><span class="qa"><i></i><i></i><i></i></span><span class="nm">quy_trinh_noi_bo.docx - soạn thảo văn bản</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
  <div class="wd-tabs"><span class="file">Tệp</span><span class="on">Trang chủ</span><span>Chèn</span><span>Thiết kế</span><span>Bố cục</span><span>Tham chiếu</span><span>Thư</span><span>Xem lại</span><span>Dạng xem</span></div>
  <div class="wd-ribbon">
    <div class="grp"><div class="big"><b>⎘</b>Dán</div><div class="sm"><span>✂ Cắt</span><span>⧉ Sao chép</span><span>🖌 Định dạng</span></div><label>Bảng nháp</label></div>
    <div class="grp"><div class="row"><span class="sel w1">Times New Roman</span><span class="sel w2">12</span></div><div class="row"><b>B</b><i>I</i><u>U</u><s>ab</s><span class="clr a"></span><span class="clr b"></span></div><label>Phông chữ</label></div>
    <div class="grp"><div class="row"><span>☰</span><span>☰</span><span>☰</span><span>☰</span></div><div class="row"><span>⇤</span><span>⇥</span><span>¶</span></div><label>Đoạn văn</label></div>
    <div class="grp styles"><div class="st on"><b>AaBb</b>Bình thường</div><div class="st"><b>AaBb</b>Tiêu đề 1</div><div class="st"><b>AaBb</b>Tiêu đề 2</div><label>Kiểu</label></div>
    <div class="grp"><div class="sm"><span>⌕ Tìm</span><span>↔ Thay thế</span><span>▣ Chọn</span></div><label>Chỉnh sửa</label></div>
  </div>
  <div class="wd-ruler"><div class="rl"></div></div>`;
}

function page(inner, n, total) {
  return `<div class="wd-page"><div class="hdr">QT-07/2026 · Quy trình xử lý hồ sơ nội bộ</div>${inner}<div class="ftr">Trang ${n} / ${total}</div></div>`;
}

function shell(pagesHtml, words, pages, nav = '') {
  return `${ribbon()}<div class="wd-body">${nav}<div class="wd-desk" data-keep>${pagesHtml}</div></div>
  <div class="wd-status"><span>Trang 1 / ${pages}</span><span>${words} từ</span><span>Tiếng Việt</span><span class="sp"></span><span>▤ ▥ ▦</span><span>―――○―――</span><span>100%</span></div>`;
}

export default {
  id: 'word',
  label: 'Soạn thảo văn bản (Word)',
  windowTitle: () => 'quy_trinh_noi_bo.docx - soạn thảo văn bản',
  render(root, ctx) {
    // chia đoạn thành các trang theo số chữ
    const pages = []; let cur = []; let w = 0;
    ctx.paragraphs.forEach((p, i) => {
      const n = p.split(/\s+/).length;
      if (w + n > 260 && cur.length) { pages.push(cur); cur = []; w = 0; }
      cur.push([p, i]); w += n;
    });
    if (cur.length) pages.push(cur);
    const total = pages.length;
    const chapTitle = ctx.chapters[ctx.chapterIndex].title;
    const html = pages.map((pg, pi) => {
      let inner = '';
      if (pi === 0) {
        inner += `<div class="doc-title">QUY TRÌNH XỬ LÝ HỒ SƠ NỘI BỘ</div><div class="doc-sub">Mã số: QT-07/2026 &nbsp;|&nbsp; Ban hành: 01/10/2026 &nbsp;|&nbsp; Phiên bản 2.1</div>`;
        inner += `<h1>${ctx.chapterIndex + 1}. ${esc(chapTitle)}</h1>`;
      }
      inner += pg.map(([p, i]) => `<p data-p="${i}">${esc(p)}</p>`).join('');
      return page(inner, pi + 1, total);
    }).join('');
    // điều hướng chương: danh sách nhỏ cuối trang (giống mục lục điều hướng)
    const nav = `<div class="wd-navpane"><b>Điều hướng</b>${ctx.chapters.map((c, i) => `<a href="#" data-nav="${i}" class="${i === ctx.chapterIndex ? 'on' : ''}">${i + 1}. ${esc(c.title)}</a>`).join('')}</div>`;
    const joined = ctx.paragraphs.join(' ').trim();
    const words = joined ? joined.split(/\s+/).length : 0;
    root.innerHTML = shell(html, words, total, nav);
    bindNav(root, ctx);
  },
  renderPanic(root) {
    const inner = `<div class="doc-title">QUY TRÌNH XỬ LÝ HỒ SƠ NỘI BỘ</div><div class="doc-sub">Mã số: QT-07/2026 &nbsp;|&nbsp; Ban hành: 01/10/2026 &nbsp;|&nbsp; Phiên bản 2.1</div>
      <h1>1. Mục đích và phạm vi áp dụng</h1>
      <p>Quy trình này quy định các bước tiếp nhận, kiểm tra và lưu trữ hồ sơ tại các phòng ban trong công ty.</p>
      <p>Phạm vi áp dụng gồm toàn bộ nhân viên thuộc khối văn phòng và các đơn vị phối hợp có liên quan.</p>
      <h1>2. Trách nhiệm</h1>
      <p>Trưởng bộ phận chịu trách nhiệm phê duyệt hồ sơ. Nhân viên phụ trách lưu trữ bảo đảm hồ sơ được sắp xếp theo đúng danh mục.</p>`;
    root.innerHTML = shell(page(inner, 1, 1), 96, 1);
  },
  highlight: highlightBy,
};
