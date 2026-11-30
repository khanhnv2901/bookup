// Cài đặt › Nhận diện chữ (OCR): engine, gói ngôn ngữ tải bằng nút, đường dẫn tùy chỉnh (Nâng cao).
// Mọi thứ cài bằng nút qua hệ thống thành phần (docs/DISTRIBUTION.md §4); không có lệnh nào để người dùng gõ.
import { api } from './api.js';
import { h, clear, icon, toast, toastError, confirmBox } from './util.js';
import { field } from './fields.js';
import {
  comp, find, isInstalled, onChange, refreshComponents, installDialog, installManyDialog, progressView, fmtBytes,
  OCR_ID, TESSERACT_ID,
} from './components.js';

/** Thứ tự và tên hiển thị của ngôn ngữ (khớp `ocr_lang::LANGS` ở backend). */
const LANGS = [
  ['eng', 'Tiếng Anh'], ['vie', 'Tiếng Việt'], ['chi_sim', 'Tiếng Trung giản thể'], ['chi_tra', 'Tiếng Trung phồn thể'],
  ['jpn', 'Tiếng Nhật'], ['kor', 'Tiếng Hàn'], ['fra', 'Tiếng Pháp'], ['deu', 'Tiếng Đức'], ['spa', 'Tiếng Tây Ban Nha'],
  ['rus', 'Tiếng Nga'], ['ita', 'Tiếng Ý'], ['por', 'Tiếng Bồ Đào Nha'], ['ara', 'Tiếng Ả Rập'], ['hin', 'Tiếng Hindi'],
  ['tha', 'Tiếng Thái'], ['ukr', 'Tiếng Ukraina'],
];
const ENGINES = [
  ['auto', 'Tự chọn'], ['tesseract', 'Tesseract'], ['ocrs', 'Nhận diện chữ cơ bản (ocrs)'], ['system', 'OCR của hệ điều hành'], ['off', 'Tắt OCR'],
];

let advancedOpen = false;


/** `s` = cài đặt đang chỉnh (đối tượng dùng chung với màn Cài đặt), `dirty()` = lưu có trễ. */
export function ocrPanel(s, dirty, { goSection } = {}) {
  const o = s.ocr;
  let status = null;
  let wasBusy = false;
  const body = h('div');
  const panel = h('section', { class: 'panel', id: 'ocr-panel' }, h('h2', null, 'Nhận diện chữ (OCR)'),
    h('p', { class: 'desc' }, 'Dùng để đọc chữ trong PDF scan và ảnh chụp trang sách. Chỉ cần tải một lần, sau đó chạy hoàn toàn trên máy bạn.'),
    body);

  const loadStatus = async () => { try { status = await api.ocrStatus(); } catch { status = null; } draw(); };
  const plat = () => (comp.platform || '').split('-')[0];
  const osName = () => ({ windows: 'Windows', macos: 'macOS' }[plat()] || '');

  const setLangs = (v) => { o.tesseract_langs = v; dirty(); draw(); };
  const manualLangs = () => (o.tesseract_langs && o.tesseract_langs !== 'auto' ? o.tesseract_langs.split('+').filter(Boolean) : []);

  const install = async (id, title) => {
    const r = await installDialog(id, { title });
    if (r === 'done') { toast(`Đã cài xong “${title}”.`, { kind: 'ok' }); await loadStatus(); }
  };
  const remove = async (id, title) => {
    const c = find(id);
    if (!await confirmBox('Gỡ thành phần?', `Gỡ “${title}” sẽ giải phóng khoảng ${fmtBytes(c?.installedBytes)}. Bạn có thể tải lại bất cứ lúc nào.`, 'Gỡ', true)) return;
    try {
      await api.componentRemove(id);
      if (id.startsWith('tessdata-')) setLangsWithout(id.slice(9));
      toast('Đã gỡ.', { kind: 'ok' });
    } catch (e) { toastError('Không gỡ được', e); }
    await refreshComponents(); await loadStatus();
  };
  const setLangsWithout = (lang) => {
    const left = manualLangs().filter((l) => l !== lang);
    o.tesseract_langs = left.length ? left.join('+') : 'auto';
    dirty();
  };
  const installTessWithEnglish = async () => {
    const r = await installManyDialog([TESSERACT_ID, 'tessdata-eng'], {
      title: 'Tải Tesseract', message: 'Tesseract cần ít nhất một gói ngôn ngữ để đọc chữ. Tải kèm tiếng Anh; các ngôn ngữ khác tải ở danh sách bên dưới.', skipLabel: 'Để sau',
    });
    if (r === 'done') { toast('Đã cài xong Tesseract và tiếng Anh.', { kind: 'ok' }); await loadStatus(); }
  };

  const actions = (id, title, { primaryLabel } = {}) => {
    const c = find(id);
    const busy = comp.installing === id;
    const other = comp.installing && !busy;
    const row = h('div', { class: 'row-inline', style: { marginTop: '8px' } });
    if (busy) { row.append(h('button', { class: 'btn', onclick: () => api.componentCancel() }, 'Hủy')); return row; }
    if (!c || !c.available) return row;
    if (c.state === 'absent') {
      row.append(h('button', { class: 'btn btn-primary', disabled: other, onclick: () => (primaryLabel ? installTessWithEnglish() : install(id, title)) },
        icon('download'), primaryLabel || `Tải (${fmtBytes(c.size)})`));
    }
    if (c.state === 'update') row.append(h('button', { class: 'btn btn-primary', disabled: other, onclick: () => install(id, title) }, 'Cập nhật'));
    if (c.state !== 'absent') row.append(h('button', { class: 'btn', disabled: other, onclick: () => remove(id, title) }, icon('trash'), 'Gỡ'));
    return row;
  };
  const badge = (text, kind = '') => h('span', { class: 'result ' + kind, style: { margin: 0 } }, text);

  const engineCard = (title, stateBadge, desc, extra) => h('div', { class: 'comp-card' },
    h('div', { class: 'comp-head' }, h('b', null, title), stateBadge), h('div', { class: 'hint' }, desc), extra);

  const draw = () => {
    if (!panel.isConnected && panel.dataset.drawn) { off(); return; }
    panel.dataset.drawn = '1';
    // Giữ focus bàn phím qua lần vẽ lại: nhớ thứ tự của điều khiển đang focus rồi trả lại.
    const FOC = 'input, select, button, summary';
    const idx = body.contains(document.activeElement) ? Array.from(body.querySelectorAll(FOC)).indexOf(document.activeElement) : -1;
    queueMicrotask(() => { if (idx >= 0) body.querySelectorAll(FOC)[idx]?.focus({ preventScroll: true }); });
    clear(body);
    const st = status;
    // Trạng thái thành phần
    const busyId = comp.installing;
    const busyView = (id) => (busyId === id ? progressView(id) : null);

    // 1) ocrs
    const ocrsC = find(OCR_ID);
    const ocrsOk = isInstalled(OCR_ID) || (st && st.ocrs_available);
    const cardOcrs = engineCard('Nhận diện chữ cơ bản (ocrs)',
      busyId === OCR_ID ? null : badge(ocrsOk ? 'Đã cài' : ocrsC && !ocrsC.available ? 'Chưa có bản cho máy này' : 'Chưa tải', ocrsOk ? 'ok' : ''),
      'Nhỏ gọn, chạy được mọi hệ điều hành, chỉ đọc chữ Latin (Anh, Pháp, Đức…).',
      h('div', null, busyView(OCR_ID), actions(OCR_ID, 'Nhận diện chữ cơ bản')));

    // 2) Tesseract
    const tessC = find(TESSERACT_ID);
    const src = st && st.tesseract_source;
    const tessOk = !!(st && st.tesseract_path);
    let tessBadge;
    if (busyId === TESSERACT_ID) tessBadge = null;
    else if (tessOk) tessBadge = badge(src === 'component' ? 'Đã cài' : src === 'custom' ? 'Dùng bản bạn chỉ định' : 'Dùng bản có sẵn trên máy', 'ok');
    else tessBadge = badge(st && !st.tesseract_downloadable ? `Không có bản cho ${osName() || 'máy này'}` : 'Chưa tải');
    const noLangYet = !(st && st.tessdata_installed && st.tessdata_installed.length);
    let tessExtra;
    if (st && !st.tesseract_downloadable && !tessOk) {
      tessExtra = h('div', { class: 'hint' }, plat() === 'macos' ? 'Trên macOS BookUp dùng Vision có sẵn của hệ điều hành (nhiều ngôn ngữ), không cần Tesseract.' : 'Chưa có gói Tesseract cho kiến trúc máy này.');
    } else {
      const showBoth = !isInstalled(TESSERACT_ID) && !tessOk && noLangYet && tessC && tessC.available;
      tessExtra = h('div', null, busyView(TESSERACT_ID),
        tessOk && src !== 'component' ? h('div', { class: 'hint', style: { marginTop: '6px' } }, 'Đường dẫn: ', h('span', { class: 'code' }, st.tesseract_path)) : null,
        actions(TESSERACT_ID, 'Tesseract', showBoth ? { primaryLabel: `Tải Tesseract + tiếng Anh (${fmtBytes((tessC.size || 0) + (find('tessdata-eng')?.size || 0))})` } : {}));
    }
    const cardTess = engineCard('Tesseract', tessBadge,
      'Chính xác nhất, đọc được nhiều ngôn ngữ (Việt, Trung, Nhật, Hàn, Nga…). Cần tải thêm gói ngôn ngữ ở danh sách bên dưới.', tessExtra);

    // 3) OCR hệ điều hành
    const sysOk = !!(st && st.windows_available);
    const sysName = osName() ? `OCR của ${osName()}` : 'OCR của hệ điều hành';
    const cardSys = engineCard(sysName, badge(sysOk ? 'Có sẵn' : 'Không khả dụng', sysOk ? 'ok' : ''),
      plat() === 'macos' ? 'Vision có sẵn trong macOS, không cần tải.' : plat() === 'windows' ? 'Có sẵn trong Windows, không cần tải. Ngôn ngữ phụ thuộc gói ngôn ngữ đã cài trong Windows.' : 'Hệ điều hành này không có OCR tích hợp; hãy dùng Tesseract hoặc ocrs.',
      sysOk && st.windows_langs?.length ? h('div', { class: 'hint' }, `Ngôn ngữ: ${st.windows_langs.join(', ')}`) : null);

    // Chọn engine
    const engSel = h('select', { onchange: (e) => { o.engine = e.target.value; dirty(); draw(); } },
      ENGINES.map(([v, l]) => h('option', { value: v, selected: (o.engine === 'windows' ? 'system' : o.engine) === v }, l)));
    const eng = o.engine === 'windows' ? 'system' : o.engine;
    const explain = {
      auto: 'BookUp tự thử theo thứ tự: Tesseract (nếu đã tải hoặc có trên máy) → nhận diện chữ cơ bản (ocrs) → OCR của hệ điều hành. Ngôn ngữ của sách được đoán từ tên file và trang đầu; nếu cần gói chưa tải, BookUp sẽ hỏi bạn có muốn tải không.',
      tesseract: 'Luôn dùng Tesseract; báo lỗi nếu chưa tải.', ocrs: 'Luôn dùng ocrs (chỉ chữ Latin).',
      system: 'Luôn dùng OCR của hệ điều hành.', off: 'Không OCR: PDF scan và ảnh sẽ không đọc được.',
    }[eng] || '';

    // Danh sách ngôn ngữ
    const langRows = h('div', { class: 'ocr-langs', style: { display: 'grid', gap: '6px', marginTop: '8px' } });
    const auto = !o.tesseract_langs || o.tesseract_langs === 'auto';
    const have = new Set((st && st.tessdata_installed) || []);
    const chosen = new Set(manualLangs());
    const known = LANGS.filter(([code]) => find('tessdata-' + code) || have.has(code) || !comp.list.length);
    if (!known.length) langRows.append(h('div', { class: 'note' }, 'Chưa có danh sách gói ngôn ngữ từ máy chủ. Khi bản phát hành được đăng lên, bạn sẽ tải được ở đây.'));
    for (const [code, name] of known) {
      const id = 'tessdata-' + code;
      const c = find(id);
      const inst = have.has(code) || isInstalled(id);
      const busy = comp.installing === id;
      const other = comp.installing && !busy;
      // Chế độ tự chọn: không có ô tick (không có gì để chọn), chỉ hiện trạng thái. Chế độ thủ công: ô tick chọn ngôn ngữ dùng để đọc.
      const cb = auto ? null : h('input', { type: 'checkbox', checked: chosen.has(code), disabled: !inst, id: 'ocr-l-' + code,
        title: inst ? 'Dùng ngôn ngữ này' : 'Tải gói trước',
        onchange: (e) => { const set = new Set(manualLangs()); if (e.target.checked) set.add(code); else set.delete(code); setLangs(set.size ? [...set].join('+') : 'auto'); } });
      const sizeTxt = inst ? fmtBytes((c && c.installedBytes) || 0) : c ? fmtBytes(c.size) : '';
      const btns = busy ? h('button', { class: 'btn btn-sm', onclick: () => api.componentCancel() }, 'Hủy')
        : inst ? h('button', { class: 'btn btn-sm btn-ghost', disabled: other, onclick: () => remove(id, name), 'aria-label': `Gỡ gói ${name}` }, icon('trash', 14), 'Gỡ')
          : c && c.available ? h('button', { class: 'btn btn-sm', disabled: other, onclick: () => install(id, name), 'aria-label': `Tải gói ${name}` }, icon('download', 14), 'Tải')
            : h('span', { class: 'hint' }, 'Chưa có gói');
      const nameEl = cb ? h('label', { for: 'ocr-l-' + code, class: 'ocr-name' }, `${name} `, h('span', { class: 'hint' }, `(${code})`))
        : h('span', { class: 'ocr-name' }, `${name} `, h('span', { class: 'hint' }, `(${code})`));
      langRows.append(h('div', { class: 'ocr-row' },
        cb, nameEl,
        inst ? h('span', { class: 'result ok ocr-badge' }, `Đã tải · ${sizeTxt}`) : h('span', { class: 'hint ocr-badge' }, sizeTxt),
        btns),
        busy ? progressView(id) : null);
    }
    // Tổng dung lượng các gói OCR đã cài (Tesseract, ocrs và gói ngôn ngữ): khớp với danh sách ở mục này.
    const ocrBytes = comp.list.filter((c) => c.id === OCR_ID || c.id === TESSERACT_ID || c.id.startsWith('tessdata-')).reduce((n, c) => n + (c.installedBytes || 0), 0);
    const ocrTotal = h('div', { class: 'hint', style: { marginTop: '10px' } }, `Các gói nhận diện chữ đã tải chiếm ${fmtBytes(ocrBytes)} trên đĩa.`);
    const autoLang = h('label', { style: { display: 'flex', gap: '8px', alignItems: 'center', margin: '8px 0 2px' } },
      h('input', { type: 'checkbox', checked: auto, onchange: (e) => setLangs(e.target.checked ? 'auto' : (have.size ? [...have][0] : 'auto')) }),
      'Tự chọn ngôn ngữ theo sách (khuyên dùng)');
    const langNote = auto
      ? 'BookUp đoán ngôn ngữ từ tên file và trang đầu trong các gói đã tải. Bỏ tích để tự chọn ngôn ngữ (có thể chọn nhiều, ví dụ Anh + Việt; chậm hơn một chút).'
      : 'Chỉ đọc bằng các ngôn ngữ bạn tích. Chọn nhiều ngôn ngữ sẽ chậm hơn.';

    // Nâng cao (thu gọn)
    const adv = h('details', { style: { marginTop: '14px' }, open: advancedOpen, ontoggle: (e) => { advancedOpen = e.target.open; } },
      h('summary', null, 'Nâng cao'),
      field('Đường dẫn Tesseract tùy chỉnh',
        h('input', { type: 'text', value: o.tesseract_path || '', placeholder: 'Để trống để dùng bản đã tải hoặc tự tìm', autocomplete: 'off', spellcheck: 'false',
          oninput: (e) => { o.tesseract_path = e.target.value; dirty(); } }),
        'Chỉ cần khi bạn đã có Tesseract ở nơi khác. Bản này dùng dữ liệu ngôn ngữ riêng của nó.'),
      plat() === 'windows' || plat() === 'macos' ? field(`Ngôn ngữ của OCR ${osName()}`,
        h('input', { type: 'text', value: o.windows_lang || '', placeholder: 'Để trống = theo hệ thống', autocomplete: 'off', spellcheck: 'false',
          oninput: (e) => { o.windows_lang = e.target.value; dirty(); } })) : null);

    body.append(
      field('Chế độ', engSel, explain),
      h('div', { class: 'status-box' }, h('div', null, h('b', null, 'Đang dùng: '), st ? st.active || '—' : 'Không đọc được trạng thái OCR.')),
      h('div', { class: 'comp-list', style: { margin: '10px 0' } }, cardTess, cardOcrs, cardSys),
      h('h3', { style: { margin: '16px 0 2px', fontSize: '15px' } }, 'Ngôn ngữ cho Tesseract'),
      autoLang, h('div', { class: 'hint' }, langNote), langRows, ocrTotal, adv);
  };

  const off = onChange(() => {
    const busy = !!comp.installing;
    draw();
    if (wasBusy && !busy) loadStatus();
    wasBusy = busy;
  });
  draw();
  refreshComponents().then(loadStatus);
  return panel;
}
