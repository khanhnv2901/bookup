// Màn hình Cài đặt: Dịch · Sách nói · OCR · Ngụy trang · ghi chú bảo mật.
import { api } from './api.js';
import { state } from './state.js';
import { h, clear, icon, toastError, toast, errMsg, store } from './util.js';
import { topbar } from './chrome.js';

export async function renderSettings(host) {
  clear(host);
  host.append(topbar({ view: 'settings' }));
  const body = h('div', { class: 'settings-body' }, h('div', { class: 'settings-inner', id: 'st-inner' }, h('div', { class: 'result' }, 'Đang tải cài đặt…')));
  host.append(body);
  let s, ocr, voices;
  try {
    [s, ocr, voices] = await Promise.all([api.getSettings(), api.ocrStatus().catch(() => null), api.ttsVoices().catch(() => ({ edge: [], system: [] }))]);
  } catch (e) { toastError('Không tải được cài đặt', e); return; }
  state.settings = s;
  const inner = body.firstChild;
  paint(inner, s, ocr, voices);
}

function paint(inner, s, ocr, voices) {
  clear(inner);
  const dirty = () => save();
  let timer;
  const save = () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try { await api.saveSettings(s); state.settings = s; savedMsg.textContent = 'Đã lưu'; setTimeout(() => { savedMsg.textContent = ''; }, 1500); }
      catch (e) { toastError('Không lưu được cài đặt', e); }
    }, 350);
  };
  const savedMsg = h('span', { class: 'result ok', style: { marginLeft: 'auto' } });

  const text = (obj, key, type = 'text', ph = '') => h('input', { type, value: obj[key] ?? '', placeholder: ph, autocomplete: 'off', spellcheck: 'false', oninput: (e) => { obj[key] = e.target.value; dirty(); } });
  const sel = (obj, key, opts, after) => h('select', { onchange: (e) => { obj[key] = e.target.value; dirty(); after?.(); } },
    opts.map(([v, l]) => h('option', { value: v, selected: v === obj[key] }, l)));
  const field = (label, ctl, hint) => h('div', { class: 'field' }, h('label', null, label), ctl, hint ? h('div', { class: 'hint' }, hint) : null);

  // ---- Dịch ----
  const providerFields = h('div');
  const drawProvider = () => {
    clear(providerFields);
    if (s.translator === 'claude') providerFields.append(
      field('Khóa API Claude', text(s, 'claude_api_key', 'password', 'sk-ant-…')),
      field('Model', text(s, 'claude_model', 'text', 'claude-opus-5-5')));
    else if (s.translator === 'openai') providerFields.append(
      field('Base URL', text(s, 'openai_base_url', 'text', 'https://api.openai.com/v1'), 'Dùng được cho OpenAI, OpenRouter, Ollama, LM Studio.'),
      field('Khóa API', text(s, 'openai_api_key', 'password', 'sk-…')),
      field('Model', text(s, 'openai_model')));
    else providerFields.append(h('div', { class: 'note' }, 'Google miễn phí: không cần khóa. Phù hợp để dùng ngay, chất lượng ở mức khá.'));
  };
  const tryOut = h('div', { class: 'result' });
  const tryBtn = h('button', { class: 'btn', onclick: async () => {
    tryBtn.disabled = true; tryOut.className = 'result'; tryOut.textContent = 'Đang dịch câu mẫu…';
    try { await api.saveSettings(s); state.settings = s; const r = await api.translateText('The light is lit at dusk, whatever you think of the sea.'); tryOut.className = 'result ok'; tryOut.textContent = `Kết quả: ${r}`; }
    catch (e) { tryOut.className = 'result err'; tryOut.textContent = errMsg(e); }
    finally { tryBtn.disabled = false; }
  } }, icon('globe'), 'Thử dịch');
  drawProvider();
  const pTrans = h('section', { class: 'panel' }, h('h2', null, 'Dịch'),
    h('p', { class: 'desc' }, 'Chọn dịch vụ dịch sang Tiếng Việt. Bản dịch được lưu sau từng lô nên không mất công khi tắt app giữa chừng.'),
    field('Dịch vụ', sel(s, 'translator', [['google', 'Google (miễn phí)'], ['claude', 'Claude (cần khóa API)'], ['openai', 'OpenAI-compatible']], drawProvider)),
    providerFields,
    h('div', { class: 'row-inline' }, tryBtn), tryOut);

  // ---- Sách nói ----
  const edge = voices.edge || [];
  const sys = (voices.system || []).map((v) => [v.name, `${v.name} (${v.lang})`]);
  const voiceOpts = s.tts_engine === 'windows' ? sys : edge.map((v) => [v.id, v.label]);
  const rateOut = h('span', null, `${s.tts_rate > 0 ? '+' : ''}${s.tts_rate}%`);
  const rate = h('input', { type: 'range', min: -50, max: 100, step: 5, value: s.tts_rate, oninput: (e) => { s.tts_rate = Number(e.target.value); rateOut.textContent = `${s.tts_rate > 0 ? '+' : ''}${s.tts_rate}%`; dirty(); } });
  const listenOut = h('div', { class: 'result' });
  const listen = h('button', { class: 'btn', onclick: async () => {
    listen.disabled = true; listenOut.className = 'result'; listenOut.textContent = 'Đang tạo giọng…';
    try {
      await api.saveSettings(s); state.settings = s;
      const { makeAudio } = await import('./api.js');
      const a = await makeAudio(await api.ttsSpeak('Xin chào, đây là giọng đọc thử của BookUp.', s.tts_voice));
      a.onended = () => { listen.disabled = false; listenOut.textContent = ''; };
      await a.play(); listenOut.textContent = 'Đang phát…';
    } catch (e) { listen.disabled = false; listenOut.className = 'result err'; listenOut.textContent = errMsg(e); }
  } }, icon('headphones'), 'Nghe thử');
  const pTts = h('section', { class: 'panel' }, h('h2', null, 'Sách nói'),
    h('p', { class: 'desc' }, 'Edge cho giọng tự nhiên (cần mạng); giọng Windows dùng được khi ngoại tuyến.'),
    field('Engine', sel(s, 'tts_engine', [['edge', 'Edge (online)'], ['windows', 'Giọng Windows']], () => paint(inner, s, ocr, voices))),
    field('Giọng đọc bản dịch', sel(s, 'tts_voice', withCurrent(voiceOpts, s.tts_voice))),
    field('Giọng đọc bản gốc', sel(s, 'tts_voice_original', withCurrent(voiceOpts, s.tts_voice_original))),
    field('Tốc độ', h('div', { class: 'row-inline' }, rate, rateOut)),
    h('div', { class: 'row-inline' }, listen), listenOut);

  // ---- OCR ----
  const o = s.ocr;
  const statusBox = h('div', { class: 'status-box' });
  if (ocr) statusBox.append(
    h('div', null, h('b', null, 'Engine đang dùng: '), ocr.active || '—'),
    h('div', null, h('b', null, 'Tesseract: '), ocr.tesseract_path ? `${ocr.tesseract_path} (${(ocr.tesseract_langs || []).join(', ') || 'chưa có gói ngôn ngữ'})` : 'chưa cài'),
    h('div', null, h('b', null, 'Windows OCR: '), ocr.windows_available ? `có sẵn (${(ocr.windows_langs || []).join(', ') || 'chưa có gói ngôn ngữ'})` : 'không khả dụng'));
  else statusBox.append('Không đọc được trạng thái OCR.');
  const pOcr = h('section', { class: 'panel' }, h('h2', null, 'Nhận diện chữ (OCR)'),
    h('p', { class: 'desc' }, 'Dùng cho PDF scan và ảnh. Mặc định thử Tesseract trước, nếu không có thì dùng Windows OCR.'),
    field('Engine', sel(o, 'engine', [['auto', 'Tự chọn'], ['tesseract', 'Tesseract'], ['windows', 'Windows OCR'], ['off', 'Tắt OCR']])),
    field('Đường dẫn Tesseract', text(o, 'tesseract_path', 'text', 'Để trống để tự tìm'), 'Ví dụ: C:\\Program Files\\Tesseract-OCR\\tesseract.exe'),
    field('Ngôn ngữ Tesseract', text(o, 'tesseract_langs', 'text', 'eng+vie'), 'Nối bằng dấu +, ví dụ eng+vie.'),
    field('Ngôn ngữ Windows OCR', text(o, 'windows_lang', 'text', 'Để trống = theo hệ thống')),
    statusBox,
    h('div', { class: 'note' }, 'Cài Tesseract: ', h('span', { class: 'code' }, 'winget install UB-Mannheim.TesseractOCR'), ' (nhớ chọn thêm gói ngôn ngữ Vietnamese khi cài).'));

  // ---- Ngụy trang ----
  const skinSel = h('select', { onchange: (e) => store.set('panicSkin', e.target.value) });
  import('./disguise.js').then(({ SKINS, getPanicSkin }) => {
    skinSel.append(...SKINS.map((k) => h('option', { value: k.id, selected: k.id === getPanicSkin() }, k.label)));
  });
  const pDis = h('section', { class: 'panel' }, h('h2', null, 'Ngụy trang'),
    h('p', { class: 'desc' }, 'Giao diện giả để đọc ở nơi làm việc. Các phím tắt hoạt động ở mọi màn hình.'),
    field('Skin của phím sếp', skinSel, 'Phím sếp bấm khi đang ở giao diện thường sẽ bật skin này ở chế độ "màn hình làm việc".'),
    h('div', { class: 'status-box' },
      h('div', null, h('span', { class: 'code' }, '`'), ' hoặc ', h('span', { class: 'code' }, 'F12'), ' — phím sếp: ẩn sạch nội dung, bấm lại để quay về đúng chỗ'),
      h('div', null, h('span', { class: 'code' }, 'Ctrl+Shift+D'), ' — chuyển vòng các skin'),
      h('div', null, h('span', { class: 'code' }, 'Esc'), ' — về giao diện đọc thường'),
      h('div', null, h('span', { class: 'code' }, '←'), ' ', h('span', { class: 'code' }, '→'), ' — chuyển chương trong skin; ', h('span', { class: 'code' }, 'Space'), ' — nghe/tạm dừng')));

  const pSec = h('section', { class: 'panel' }, h('h2', null, 'Bảo mật'),
    h('div', { class: 'note' }, 'Khóa API được lưu ',
      h('b', null, 'không mã hóa'), ' trong file cài đặt trên máy bạn (settings.json). Chỉ dùng trên máy cá nhân, và không chia sẻ thư mục dữ liệu của BookUp.'),
    h('div', { class: 'row-inline', style: { marginTop: '10px' } }, savedMsg));

  inner.append(h('h1', { style: { fontFamily: 'var(--font-read)', fontSize: '24px' } }, 'Cài đặt'), pTrans, pTts, pOcr, pDis, pSec);
}

function withCurrent(opts, cur) {
  return opts.some(([v]) => v === cur) || !cur ? opts : [[cur, cur], ...opts];
}
