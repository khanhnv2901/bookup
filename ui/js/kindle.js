// Gửi sách tới Kindle: qua cáp USB (chép AZW3 vào documents/) hoặc email Send to Kindle (EPUB đính kèm qua SMTP của người dùng).
// Mật khẩu email chỉ đi một chiều UI → kho mật khẩu hệ điều hành; UI không bao giờ đọc lại được.
import { api } from './api.js';
import { h, icon, toastError, splitError, openModal } from './util.js';

const MODES = [['original', 'Bản gốc'], ['translated', 'Bản dịch'], ['bilingual', 'Song ngữ']];
const PROVIDERS = [
  ['gmail', 'Gmail', 'smtp.gmail.com', 587, 'starttls'],
  ['outlook', 'Outlook / Hotmail', 'smtp-mail.outlook.com', 587, 'starttls'],
  ['yahoo', 'Yahoo Mail', 'smtp.mail.yahoo.com', 465, 'tls'],
  ['icloud', 'iCloud Mail', 'smtp.mail.me.com', 587, 'starttls'],
  ['other', 'Khác (tự nhập)', '', 587, 'starttls'],
];
const AMAZON_PDOC = 'https://www.amazon.com/hz/mycd/myx#/home/settings/pdoc';

let tabSeq = 0;

export async function openKindleDialog(bookId, title) {
  let mode = 'original';
  let tab = 'usb';
  let busy = false;
  let devices = null;      // null = đang tìm
  let device = null;
  let cfg = null;          // { kindle_email, from_email, smtp_host, smtp_port, smtp_security, smtp_user, passwordSaved }
  let editing = false;
  const uid = `kd${++tabSeq}`;

  const modeSeg = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': 'Nội dung gửi' });
  const tabUsb = h('button', { type: 'button', role: 'tab', id: `${uid}-t-usb`, 'aria-controls': `${uid}-p-usb`, onclick: () => setTab('usb'), onkeydown: tabKeys }, icon('download', 16), 'Qua cáp USB');
  const tabMail = h('button', { type: 'button', role: 'tab', id: `${uid}-t-mail`, 'aria-controls': `${uid}-p-mail`, onclick: () => setTab('mail'), onkeydown: tabKeys }, icon('send', 16), 'Qua email');
  const tabs = h('div', { class: 'seg kd-tabs', role: 'tablist', 'aria-label': 'Cách gửi' }, tabUsb, tabMail);
  const panelUsb = h('div', { role: 'tabpanel', id: `${uid}-p-usb`, 'aria-labelledby': `${uid}-t-usb`, class: 'kd-panel' });
  const panelMail = h('div', { role: 'tabpanel', id: `${uid}-p-mail`, 'aria-labelledby': `${uid}-t-mail`, class: 'kd-panel' });
  const result = h('div', { class: 'kd-result', role: 'status', 'aria-live': 'polite' });
  const sendBtn = h('button', { class: 'btn btn-primary', type: 'button', onclick: send });
  const closeBtn = h('button', { class: 'btn', type: 'button', onclick: () => m.close() }, 'Đóng');
  const m = openModal({
    title: 'Gửi tới Kindle', size: 'md', cls: 'kindle-modal', closable: true,
    content: [h('p', { class: 'kd-book' }, title || ''), h('div', { class: 'fmt-group' }, h('h3', null, 'Nội dung'), modeSeg), h('div', { class: 'fmt-group' }, tabs), panelUsb, panelMail, result],
    actions: [closeBtn, sendBtn],
  });

  function tabKeys(e) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    setTab(tab === 'usb' ? 'mail' : 'usb');
    (tab === 'usb' ? tabUsb : tabMail).focus();
  }
  function setTab(t) {
    tab = t;
    result.replaceChildren();
    paint();
  }
  function paintMode() {
    modeSeg.replaceChildren(...MODES.map(([k, l]) => h('button', { type: 'button', class: k === mode ? 'on' : '', role: 'radio', 'aria-checked': String(k === mode), disabled: busy, onclick: () => { mode = k; paintMode(); } }, l)));
  }
  function paint() {
    for (const [b, p, k] of [[tabUsb, panelUsb, 'usb'], [tabMail, panelMail, 'mail']]) {
      const on = tab === k;
      b.setAttribute('aria-selected', String(on));
      b.tabIndex = on ? 0 : -1;
      b.classList.toggle('on', on);
      p.hidden = !on;
    }
    paintMode();
    if (tab === 'usb') paintUsb(); else paintMail();
    syncSend();
  }
  function syncSend() {
    if (tab === 'usb') {
      sendBtn.replaceChildren(icon('download'), busy ? 'Đang chép…' : 'Chép vào Kindle');
      sendBtn.disabled = busy || !device;
      sendBtn.hidden = false;
    } else {
      const ready = cfg && cfg.kindle_email && cfg.passwordSaved && !editing;
      sendBtn.replaceChildren(icon('send'), busy ? 'Đang gửi…' : 'Gửi email');
      sendBtn.hidden = !ready;
      sendBtn.disabled = busy;
    }
  }

  // ───── USB ─────
  async function scan() {
    devices = null;
    paintUsb();
    try { devices = await api.kindleDevices(); } catch (e) { devices = []; toastError('Không dò được thiết bị', e); }
    if (!devices.some((d) => d.root === device)) device = devices[0]?.root || null;
    paintUsb();
    syncSend();
  }
  function paintUsb() {
    const rescan = h('button', { class: 'btn btn-sm', type: 'button', disabled: busy || devices === null, onclick: scan }, icon('refresh', 15), 'Tìm lại');
    let body;
    if (devices === null) body = h('p', { class: 'hint' }, h('span', { class: 'spinner' }), ' Đang tìm Kindle…');
    else if (!devices.length) {
      body = h('div', { class: 'kd-note' },
        h('p', null, h('b', null, 'Chưa thấy Kindle nào.'), ' Cắm Kindle bằng cáp USB, mở khóa màn hình rồi bấm Tìm lại.'),
        h('p', { class: 'hint' }, 'Kindle đời 2024 trở đi kết nối kiểu MTP nên không hiện thành ổ đĩa: hãy dùng thẻ "Qua email", hoặc Xuất sách ra Kindle (.azw3) rồi kéo file vào thư mục documents của Kindle.'));
    } else {
      body = h('div', { class: 'kd-devices', role: 'radiogroup', 'aria-label': 'Chọn Kindle' }, devices.map((d) => {
        const id = `${uid}-d-${d.root.replace(/[^a-z0-9]/gi, '')}`;
        return h('label', { class: 'kd-device', for: id },
          h('input', { type: 'radio', name: `${uid}-dev`, id, value: d.root, checked: d.root === device, disabled: busy, onchange: () => { device = d.root; syncSend(); } }),
          h('span', null, h('b', null, d.label), d.version ? h('span', { class: 'hint' }, ` · ${d.version}`) : null));
      }));
    }
    panelUsb.replaceChildren(
      h('p', { class: 'hint' }, 'BookUp chuyển sách sang Kindle (.azw3) rồi chép vào thư mục documents. Gửi lại cùng sách sẽ thay bản cũ.'),
      h('div', { class: 'row-inline' }, rescan), body);
  }

  // ───── Email ─────
  async function loadCfg() {
    try { cfg = await api.kindleMailConfig(); } catch (e) { toastError('Không đọc được cấu hình email', e); cfg = null; }
    editing = !(cfg && cfg.kindle_email && cfg.passwordSaved);
    if (tab === 'mail') paint();
  }
  function allowNote() {
    return h('div', { class: 'kd-note', role: 'note' },
      h('p', null, h('b', null, 'Quan trọng: '), 'Amazon chỉ nhận thư từ địa chỉ nằm trong danh sách "Email được phép gửi tài liệu cá nhân". Hãy thêm ',
        h('b', null, cfg?.from_email || 'email gửi đi của bạn'), ' vào danh sách đó trước khi gửi.'),
      h('p', null, h('button', { class: 'btn btn-sm', type: 'button', onclick: () => api.openUrl(AMAZON_PDOC).catch((e) => toastError('Không mở được trang Amazon', e)) }, icon('globe', 15), 'Mở cài đặt tài liệu cá nhân của Amazon')),
      h('p', { class: 'hint' }, 'Sách gửi dạng EPUB, tối đa 50 MB. Amazon có thể gửi thư xác nhận trước khi đưa sách lên Kindle.'));
  }
  function paintMail() {
    if (cfg === null) { panelMail.replaceChildren(h('p', { class: 'hint' }, 'Đang tải cấu hình…')); return; }
    if (!editing) {
      panelMail.replaceChildren(
        h('dl', { class: 'kd-summary' },
          h('dt', null, 'Gửi tới'), h('dd', null, cfg.kindle_email),
          h('dt', null, 'Gửi từ'), h('dd', null, cfg.from_email),
          h('dt', null, 'Máy chủ'), h('dd', null, `${cfg.smtp_host}:${cfg.smtp_port} (${cfg.smtp_security === 'tls' ? 'SSL/TLS' : 'STARTTLS'})`)),
        h('div', { class: 'row-inline' }, h('button', { class: 'btn btn-sm', type: 'button', disabled: busy, onclick: () => { editing = true; paint(); } }, icon('pencil', 15), 'Sửa cấu hình email')),
        allowNote());
      return;
    }
    const f = (id, label, input, hint) => h('div', { class: 'field' }, h('label', { for: `${uid}-${id}` }, label), input, hint ? h('div', { class: 'hint', id: `${uid}-${id}-h` }, hint) : null);
    const inp = (id, type, value, extra = {}) => h('input', { type, id: `${uid}-${id}`, value: value ?? '', autocomplete: 'off', spellcheck: 'false', ...extra });
    const kEmail = inp('kindle', 'email', cfg.kindle_email, { placeholder: 'ten_cua_ban@kindle.com', 'aria-describedby': `${uid}-kindle-h` });
    const from = inp('from', 'email', cfg.from_email, { placeholder: 'ban@gmail.com' });
    const host = inp('host', 'text', cfg.smtp_host, { placeholder: 'smtp.gmail.com' });
    const port = inp('port', 'number', cfg.smtp_port || 587, { min: '1', max: '65535' });
    const sec = h('select', { id: `${uid}-sec` }, h('option', { value: 'starttls', selected: cfg.smtp_security !== 'tls' }, 'STARTTLS (thường là cổng 587)'), h('option', { value: 'tls', selected: cfg.smtp_security === 'tls' }, 'SSL/TLS (thường là cổng 465)'));
    const user = inp('user', 'text', cfg.smtp_user, { placeholder: 'Để trống = dùng email gửi đi' });
    const pass = inp('pass', 'password', '', { placeholder: cfg.passwordSaved ? 'Đã lưu — để trống nếu không đổi' : 'Mật khẩu ứng dụng', 'aria-describedby': `${uid}-pass-h` });
    const guess = PROVIDERS.find((p) => p[2] && p[2] === cfg.smtp_host)?.[0] || (cfg.smtp_host ? 'other' : 'gmail');
    const prov = h('select', { id: `${uid}-prov`, onchange: (e) => {
      const p = PROVIDERS.find((x) => x[0] === e.target.value);
      if (p && p[2]) { host.value = p[2]; port.value = String(p[3]); sec.value = p[4]; }
    } }, PROVIDERS.map(([k, l]) => h('option', { value: k, selected: k === guess }, l)));
    if (!cfg.smtp_host) { const p = PROVIDERS[0]; host.value = p[2]; port.value = String(p[3]); sec.value = p[4]; }
    const msg = h('div', { class: 'result', role: 'status', 'aria-live': 'polite' });
    const save = async () => {
      msg.className = 'result'; msg.textContent = 'Đang lưu…';
      const config = { kindle_email: kEmail.value.trim(), from_email: from.value.trim(), smtp_host: host.value.trim(), smtp_port: Number(port.value) || 0, smtp_security: sec.value, smtp_user: user.value.trim() };
      if (!/^[^\s@]+@kindle\.(com|cn)$/i.test(config.kindle_email)) { msg.className = 'result err'; msg.textContent = 'Địa chỉ Kindle phải có dạng ten@kindle.com.'; kEmail.focus(); return; }
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(config.from_email)) { msg.className = 'result err'; msg.textContent = 'Email gửi đi không hợp lệ.'; from.focus(); return; }
      if (!config.smtp_host || !(config.smtp_port > 0 && config.smtp_port < 65536)) { msg.className = 'result err'; msg.textContent = 'Kiểm tra máy chủ và cổng SMTP.'; host.focus(); return; }
      if (!cfg.passwordSaved && !pass.value) { msg.className = 'result err'; msg.textContent = 'Nhập mật khẩu ứng dụng của email gửi đi.'; pass.focus(); return; }
      try {
        cfg = await api.kindleMailSave(config, pass.value || null);
        pass.value = '';
        editing = false;
        paint();
        result.replaceChildren(h('div', { class: 'result ok' }, 'Đã lưu cấu hình. Mật khẩu nằm trong kho mật khẩu của hệ điều hành.'));
      } catch (e) { msg.className = 'result err'; msg.textContent = splitError(e).human; }
    };
    const forget = async () => {
      try { cfg = await api.kindleMailForgetPassword(); paint(); msg.className = 'result ok'; msg.textContent = 'Đã xóa mật khẩu đã lưu.'; } catch (e) { msg.className = 'result err'; msg.textContent = splitError(e).human; }
    };
    panelMail.replaceChildren(
      allowNote(),
      h('form', { class: 'kd-form', onsubmit: (e) => { e.preventDefault(); save(); } },
        f('kindle', 'Địa chỉ Kindle', kEmail, 'Xem trong Amazon: Quản lý nội dung và thiết bị → Tùy chọn → Cài đặt tài liệu cá nhân.'),
        f('from', 'Email gửi đi', from),
        f('prov', 'Nhà cung cấp', prov),
        f('host', 'Máy chủ SMTP', host),
        f('port', 'Cổng', port),
        f('sec', 'Mã hóa', sec),
        f('user', 'Tên đăng nhập', user),
        f('pass', 'Mật khẩu ứng dụng', pass, 'Gmail, Outlook, Yahoo, iCloud cần "mật khẩu ứng dụng" (App Password) tạo trong phần bảo mật tài khoản, không phải mật khẩu đăng nhập. BookUp chỉ lưu nó trong kho mật khẩu của hệ điều hành.'),
        h('div', { class: 'row-inline' },
          h('button', { class: 'btn btn-primary btn-sm', type: 'submit' }, 'Lưu cấu hình'),
          cfg.kindle_email && cfg.passwordSaved ? h('button', { class: 'btn btn-sm', type: 'button', onclick: () => { editing = false; paint(); } }, 'Hủy') : null,
          cfg.passwordSaved ? h('button', { class: 'btn btn-sm', type: 'button', onclick: forget }, 'Xóa mật khẩu đã lưu') : null),
        msg));
  }

  async function send() {
    if (busy) return;
    busy = true;
    result.replaceChildren();
    paint();
    try {
      if (tab === 'usb') {
        const path = await api.kindleSendUsb(bookId, mode, device);
        result.replaceChildren(h('div', { class: 'done-box' }, h('b', null, 'Đã chép vào Kindle. '), path, h('div', { class: 'hint' }, 'Hãy "Đẩy ra" (Eject) ổ Kindle trước khi rút cáp; sách hiện trong thư viện Kindle sau vài giây.')));
      } else {
        const to = await api.kindleSendEmail(bookId, mode);
        result.replaceChildren(h('div', { class: 'done-box' }, h('b', null, 'Đã gửi email tới '), to, '. ', h('div', { class: 'hint' }, 'Amazon thường đưa sách lên Kindle trong vài phút. Nếu không thấy, kiểm tra email gửi đi đã nằm trong danh sách được phép.')));
      }
    } catch (e) {
      result.replaceChildren(h('div', { class: 'result err' }, splitError(e).human));
    } finally {
      busy = false;
      paint();
    }
  }

  paint();
  scan();
  loadCfg();
  tabUsb.focus();
}
