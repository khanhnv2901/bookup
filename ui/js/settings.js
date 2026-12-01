// Màn hình Cài đặt, hai cột: thanh mục bên trái, nội dung mục đang chọn bên phải.
// Dịch · Sách nói · Nhận diện chữ (OCR) · Thư viện & Thành phần · Ngụy trang · Giới thiệu & Bảo mật.
import { api } from './api.js';
import { state, LANGS } from './state.js';
import { h, clear, icon, toastError, toast, splitError, store, $$ } from './util.js';
import { topbar } from './chrome.js';
import { groupVoices, groupKokoro, systemFor } from './voices.js';
import { componentsPanel } from './components.js';
import { ocrPanel } from './ocrpanel.js';
import { libraryPanel } from './libloc.js';
import { checkUpdateManually } from './updates.js';
import { field, uid } from './fields.js';

export const SECTIONS = [
  ['translate', 'Dịch'],
  ['tts', 'Sách nói'],
  ['ocr', 'Nhận diện chữ (OCR)'],
  ['library', 'Thư viện & Thành phần'],
  ['disguise', 'Ngụy trang'],
  ['about', 'Giới thiệu & Bảo mật'],
];
const SECTION_KEY = 'settingsSection';

// Trạng thái giữ ngoài renderSettings để không mất khi vẽ lại.
let vstat = null;
let setupLog = [];
// Trạng thái khóa API (chỉ "đã lưu ••••1234", không bao giờ có khóa đầy đủ).
let keyStat = null;
let cliList = null; // CLI AI cài sẵn: kết quả cli_ai_detect (+ trạng thái sau khi kiểm tra)
const replacing = {};
let unsubs = [];

export async function renderSettings(host) {
  clear(host);
  host.append(topbar({ view: 'settings' }));
  const body = h('div', { class: 'settings-body' }, h('div', { class: 'settings-inner' }, h('div', { class: 'result' }, 'Đang tải cài đặt…')));
  host.append(body);
  let s; let ocr; let voices;
  try {
    [s, ocr, voices, vstat, keyStat] = await Promise.all([
      api.getSettings(), api.ocrStatus().catch(() => null),
      api.ttsVoices().catch(() => ({ vieneu: [], kokoro: [], system: [] })),
      api.vieneuStatus().catch(() => null),
      api.apiKeyStatus().catch(() => null)]);
  } catch (e) { toastError('Không tải được cài đặt', e); return; }
  state.settings = s;
  const inner = body.firstChild;
  const ui = build(body, inner, s, ocr, voices);

  // Sự kiện cài đặt VieNeu: đăng ký lại mỗi lần vào màn Cài đặt (bỏ đăng ký cũ).
  unsubs.forEach((u) => { try { u(); } catch { /* bỏ qua */ } });
  unsubs = [];
  const refresh = async () => {
    if (!inner.isConnected) return;
    await ui.reloadVoices();
  };
  api.onVieneuSetupProgress((p) => {
    setupLog.push(p.line); if (setupLog.length > 400) setupLog.shift();
    const box = document.getElementById('vn-log');
    if (box) { box.style.display = 'block'; box.textContent = setupLog.join('\n'); box.scrollTop = box.scrollHeight; }
  }).then((u) => unsubs.push(u));
  api.onVieneuSetupDone((d) => {
    if (d.ok) toast('Đã cài xong VieNeu. Mô hình sẽ được tải ở lần đọc đầu tiên.', { kind: 'ok' });
    else { setupLog.push(`LỖI: ${d.error || ''}`); toastError('Cài VieNeu thất bại', d.error || ''); }
    refresh();
  }).then((u) => unsubs.push(u));
}

function build(body, inner, s, ocr, voices) {
  let current = store.get(SECTION_KEY, 'translate');
  if (!SECTIONS.some(([k]) => k === current)) current = 'translate';

  // ---- lưu có trễ + badge "Đã lưu" cố định ở đầu trang ----
  let timer; let hideTimer;
  const savedMsg = h('span', { class: 'st-saved', role: 'status', 'aria-live': 'polite' });
  const flashSaved = (txt) => {
    clearTimeout(hideTimer);
    clear(savedMsg).append(icon('check', 14), txt);
    savedMsg.classList.add('on');
    hideTimer = setTimeout(() => { savedMsg.classList.remove('on'); clear(savedMsg); }, 2200);
  };
  const dirty = () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try { await api.saveSettings(s); state.settings = s; flashSaved('Đã lưu'); }
      catch (e) { toastError('Không lưu được cài đặt', e); }
    }, 350);
  };

  // ---- bố cục ----
  const nav = h('nav', { class: 'st-nav', 'aria-label': 'Mục cài đặt' });
  const panelHost = h('div', { class: 'st-panel', id: 'st-panel', tabindex: '-1' });
  const head = h('div', { class: 'st-head' }, h('h1', null, 'Cài đặt'), savedMsg);
  clear(inner);
  inner.className = 'settings-inner';
  inner.append(head, h('div', { class: 'st-layout' }, nav, panelHost));

  const drawNav = () => {
    clear(nav);
    SECTIONS.forEach(([k, label]) => nav.append(h('button', {
      type: 'button', class: 'st-tab' + (k === current ? ' on' : ''), 'aria-current': k === current ? 'page' : null, 'data-sec': k,
      onclick: () => showSection(k),
    }, label)));
  };

  // Vẽ lại MỘT mục (không phải cả màn hình), giữ vị trí cuộn và điều khiển đang focus.
  const redraw = () => {
    const top = body.scrollTop;
    const act = document.activeElement;
    const inPanel = act && panelHost.contains(act);
    const idx = inPanel ? $$('input, select, textarea, button, summary, a[href]', panelHost).indexOf(act) : -1;
    const actId = inPanel && act.id ? act.id : '';
    clear(panelHost).append(...(sections[current] ? sections[current]() : []));
    body.scrollTop = top;
    if (inPanel) {
      const again = (actId && document.getElementById(actId)) || (idx >= 0 ? $$('input, select, textarea, button, summary, a[href]', panelHost)[idx] : null);
      if (again) again.focus({ preventScroll: true });
    }
  };
  const showSection = async (k) => {
    current = k; store.set(SECTION_KEY, k);
    drawNav();
    if (k === 'tts') await reloadVoices(true);
    redraw();
    body.scrollTop = 0;
  };
  const repaint = () => redraw();

  // ---- bộ dựng điều khiển ----
  const text = (obj, key, type = 'text', ph = '') => h('input', { type, value: obj[key] ?? '', placeholder: ph, autocomplete: 'off', spellcheck: 'false', oninput: (e) => { obj[key] = e.target.value; dirty(); } });
  const sel = (obj, key, opts, after) => h('select', { onchange: (e) => { obj[key] = e.target.value; dirty(); after?.(); } },
    opts.map(([v, l]) => h('option', { value: v, selected: v === obj[key] }, l)));

  const reloadVoices = async (quiet = false) => {
    [vstat, voices] = await Promise.all([api.vieneuStatus().catch(() => vstat), api.ttsVoices().catch(() => voices)]);
    if (!quiet && inner.isConnected && current === 'tts') redraw();
  };
  const saveThenReload = () => { api.saveSettings(s).then(() => { state.settings = s; return reloadVoices(); }).catch(() => repaint()); };

  const goSection = (k, label) => h('button', { class: 'link', type: 'button', onclick: () => showSection(k) }, label);

  // =====================================================================
  // Mục: Dịch
  // =====================================================================
  const buildTranslate = () => {
    const providerFields = h('div');
    const warnBox = h('div');
    const keyInputs = {}; // tên khóa → { inp, save } khi ô nhập đang hiện (để "Thử dịch" lưu khóa vừa dán)
    const drawWarn = () => {
      clear(warnBox);
      // Kho mật khẩu của hệ điều hành không dùng được → khóa phải nằm trong file: cảnh báo rõ.
      if (keyStat && keyStat.file_fallback) warnBox.append(h('div', { class: 'note', style: { margin: '8px 0', borderLeftColor: 'var(--danger)' } },
        h('b', null, 'Cảnh báo: '), 'kho mật khẩu của hệ điều hành không dùng được trên máy này, nên khóa API đang được lưu ',
        h('b', null, 'không mã hóa'), ' trong settings.json. Chỉ dùng trên máy cá nhân và đừng chia sẻ thư mục dữ liệu của BookUp.'));
    };
    drawWarn();
    // Ô khóa API: khóa nằm trong kho mật khẩu của hệ điều hành; UI chỉ thấy "đã lưu ••••1234" + Thay/Xóa.
    const keyField = (name, label, ph, hint) => {
      const fid = uid('key');
      const box = h('div', { 'data-fid': fid });
      const draw = () => {
        clear(box);
        delete keyInputs[name];
        const st = (keyStat && keyStat[name]) || { saved: false };
        if (st.saved && !replacing[name]) {
          const where = st.storage === 'env' ? ' (từ biến môi trường)' : st.storage === 'file' ? ' (trong file cài đặt, không mã hóa)' : '';
          const editable = st.storage !== 'env';
          box.append(h('div', { class: 'row-inline', id: fid, tabindex: '-1' },
            h('span', { class: 'result ok', style: { margin: 0 } }, `Đã lưu ${st.hint}${where}`),
            editable ? h('button', { class: 'btn btn-sm', onclick: () => { replacing[name] = true; draw(); box.querySelector('input')?.focus(); } }, 'Thay') : null,
            editable ? h('button', { class: 'btn btn-sm', onclick: async () => {
              try { keyStat = await api.clearApiKey(name); draw(); drawWarn(); } catch (e) { toastError('Không xóa được khóa', e); }
            } }, icon('trash', 14), 'Xóa') : null));
        } else {
          const inp = h('input', { type: 'password', id: fid, placeholder: ph, autocomplete: 'off', spellcheck: 'false' });
          const save = async () => {
            if (!inp.value.trim()) { inp.focus(); return false; }
            try { keyStat = await api.setApiKey(name, inp.value); replacing[name] = false; inp.value = ''; draw(); drawWarn(); return true; }
            catch (e) { toastError('Không lưu được khóa', e); return false; }
          };
          keyInputs[name] = { inp, save };
          inp.addEventListener('keydown', (e) => { if (e.key === 'Enter') save(); });
          box.append(h('div', { class: 'row-inline' }, inp,
            h('button', { class: 'btn btn-primary btn-sm', onclick: save }, 'Lưu khóa'),
            st.saved ? h('button', { class: 'btn btn-sm', onclick: () => { replacing[name] = false; draw(); } }, 'Hủy') : null));
        }
      };
      draw();
      return field(label, box, hint);
    };
    const keyLink = (label, url) => h('a', { href: url, class: 'link', onclick: (e) => { e.preventDefault(); api.openUrl(url).catch((err) => toastError('Không mở được trình duyệt', err)); } }, label);
    const GEMINI_MODELS = ['gemini-3.8-flash', 'gemini-3.6-flash', 'gemini-3.5-flash-lite'];
    const drawProvider = () => {
      clear(providerFields);
      if (s.translator === 'claude') providerFields.append(
        keyField('claude', 'Khóa API Claude', 'sk-ant-…', h('span', null, 'Tạo khóa tại ', keyLink('console.anthropic.com', 'https://console.anthropic.com/settings/keys'), '.')),
        field('Model', text(s, 'claude_model', 'text', 'claude-opus-5-5')));
      else if (s.translator === 'gemini') providerFields.append(
        keyField('gemini', 'Khóa API Gemini', 'AIza…', h('span', null, 'Khóa miễn phí: mở ', keyLink('Google AI Studio › Get API key', 'https://aistudio.google.com/apikey'), ', đăng nhập tài khoản Google, bấm “Create API key” rồi dán vào đây. Gói miễn phí giới hạn số lượt mỗi phút nên sách dài có thể dịch chậm.')),
        field('Model', h('div', null,
          h('input', { type: 'text', list: 'gemini-models', value: s.gemini_model || '', placeholder: GEMINI_MODELS[0], autocomplete: 'off', spellcheck: 'false', oninput: (e) => { s.gemini_model = e.target.value; dirty(); } }),
          h('datalist', { id: 'gemini-models' }, GEMINI_MODELS.map((m) => h('option', { value: m })))),
        'Mặc định là model Flash ổn định, rẻ và nhanh. Có thể gõ tên model khác theo danh sách ở aistudio.google.com/docs/models.'));
      else if (s.translator === 'openai') providerFields.append(
        field('Base URL', text(s, 'openai_base_url', 'text', 'https://api.openai.com/v1'), 'Dùng được cho OpenAI, OpenRouter, Ollama, LM Studio.'),
        keyField('openai', 'Khóa API', 'sk-…', 'Để trống nếu endpoint không cần khóa (vd Ollama, LM Studio).'),
        field('Model', text(s, 'openai_model')));
      else if (s.translator.endsWith('-cli')) providerFields.append(h('div', { class: 'note' }, s.cli_consent?.[s.translator.replace('-cli', '')] ? 'Dịch qua AI đã cài trên máy. Có thể kiểm tra đăng nhập ở mục “Dùng AI đã cài trên máy” bên dưới.' : 'Hãy bật “Cho phép” ở mục “Dùng AI đã cài trên máy” bên dưới để dùng lựa chọn này.'));
      else providerFields.append(h('div', { class: 'note' }, 'Google miễn phí: không cần khóa. Phù hợp để dùng ngay, chất lượng ở mức khá.'));
    };
    const tryOut = h('div', { class: 'result', role: 'status' });
    const tryBtn = h('button', { class: 'btn', onclick: async () => {
      tryBtn.disabled = true; tryOut.className = 'result';
      try {
        // Khóa vừa dán mà chưa bấm "Lưu khóa" → lưu trước, nếu không "Thử dịch" sẽ dùng khóa cũ/không có và lỗi khó hiểu.
        const name = ['claude', 'gemini', 'openai'].includes(s.translator) ? s.translator : null;
        const pending = name && keyInputs[name];
        if (pending && pending.inp.value.trim()) {
          tryOut.textContent = 'Đang lưu khóa vừa nhập…';
          if (!await pending.save()) { tryOut.className = 'result err'; tryOut.textContent = 'Chưa lưu được khóa nên chưa thử dịch.'; return; }
        } else if (name && name !== 'openai' && !(keyStat && keyStat[name] && keyStat[name].saved)) {
          tryOut.className = 'result err'; tryOut.textContent = 'Chưa có khóa API. Hãy dán khóa vào ô phía trên rồi bấm “Thử dịch” (khóa sẽ được lưu cùng lúc).';
          pending?.inp.focus();
          return;
        }
        tryOut.textContent = 'Đang dịch câu mẫu…';
        await api.saveSettings(s); state.settings = s;
        const call = api.translateText('The light is lit at dusk, whatever you think of the sea.');
        const { aiWait } = await import('./ai-wait.js');
        tryOut.replaceChildren(aiWait('Đang dịch câu mẫu…', call));
        const r = await call;
        tryOut.className = 'result ok'; tryOut.textContent = `Kết quả: ${r}`;
      } catch (e) { tryOut.className = 'result err'; tryOut.textContent = splitError(e).human; }
      finally { tryBtn.disabled = false; }
    } }, icon('globe'), 'Thử dịch');
    drawProvider();
    s.cli_consent = s.cli_consent || {};

    // ---- Dùng AI đã cài trên máy (CLI): mặc định TẮT, người dùng phải bật rõ ràng ----
    const CLI_STATUS = { missing: ['Chưa cài', ''], unchecked: ['Đã cài (chưa kiểm tra đăng nhập)', ''], 'needs-login': ['Chưa đăng nhập', 'err'], ready: ['Sẵn sàng', 'ok'], error: ['Lỗi', 'err'] };
    const cliBox = h('div', { class: 'subpanel', style: { marginTop: '16px' } });
    const drawCli = () => {
      clear(cliBox);
      cliBox.append(h('h3', null, 'Dùng AI đã cài trên máy'),
        h('p', { class: 'hint' }, 'Nếu máy bạn đã cài và đăng nhập Claude CLI hoặc Gemini CLI, BookUp có thể dịch qua đó thay cho khóa API. Tính năng này mặc định TẮT.'));
      if (!cliList) { cliBox.append(h('div', { class: 'result' }, 'Đang tìm…')); return; }
      for (const c of cliList) {
        const [label, kind] = CLI_STATUS[c.status] || [c.status, ''];
        const allowed = !!s.cli_consent[c.id];
        const row = h('div', { class: 'status-box', style: { marginBottom: '8px' } },
          h('div', null, h('b', null, c.name), ' ', h('span', { class: kind ? `result ${kind}` : '', style: { margin: 0 } }, label), c.version ? h('span', { class: 'hint', style: { marginLeft: '8px' } }, c.version) : null));
        if (c.status === 'missing') row.append(h('div', { class: 'hint' }, `Không tìm thấy lệnh “${c.id}” trong PATH hay ở nơi cài mặc định.`));
        else {
          if (c.path) row.append(h('div', { class: 'hint', style: { overflowWrap: 'anywhere' } }, c.path));
          if (c.message) row.append(h('div', { class: 'result err', style: { overflowWrap: 'anywhere' } }, splitError(c.message).human));
          const cb = h('input', { type: 'checkbox', checked: allowed, onchange: (e) => { s.cli_consent[c.id] = e.target.checked; if (!e.target.checked && s.translator === `${c.id}-cli`) { s.translator = 'google'; } dirty(); drawCli(); drawProvider(); } });
          row.append(h('label', { style: { display: 'flex', gap: '8px', alignItems: 'flex-start', margin: '8px 0', cursor: 'pointer' } }, cb,
            h('span', null, h('b', null, `Cho phép BookUp dùng ${c.name} để dịch. `), 'Nội dung sách bạn dịch sẽ được gửi tới dịch vụ AI qua tài khoản ', c.name, ' của bạn, tính vào hạn mức hoặc gói của bạn, và điều khoản của dịch vụ đó áp dụng. BookUp chạy lệnh trong một thư mục tạm rỗng, tắt công cụ của CLI (nếu CLI cho phép) và chỉ gửi đoạn cần dịch.',
              c.id === 'gemini' ? ' Lưu ý: Gemini CLI không có cờ tắt hẳn công cụ; BookUp dùng chế độ chỉ đọc (plan) trong thư mục rỗng.' : c.id === 'agy' ? ' Lưu ý: Antigravity CLI chỉ nhận prompt qua tham số dòng lệnh (không qua stdin) nên đoạn đang dịch có thể hiện trong danh sách tiến trình; ở chế độ không tương tác nó tự từ chối mọi công cụ.' : '')));
          const out = h('span', { class: 'result', role: 'status' });
          const chk = h('button', { class: 'btn btn-sm', disabled: !allowed, title: allowed ? '' : 'Hãy bật cho phép trước.', onclick: async () => {
            chk.disabled = true; out.className = 'result'; out.textContent = 'Đang gọi thử… (vài giây, tốn một lượt rất nhỏ trong hạn mức của bạn)';
            try { await api.saveSettings(s); state.settings = s; const r = await api.cliAiCheck(c.id); Object.assign(c, r); drawCli(); }
            catch (e) { out.className = 'result err'; out.textContent = splitError(e).human; chk.disabled = false; }
          } }, 'Kiểm tra đăng nhập');
          const use = h('button', { class: 'btn btn-sm btn-primary', disabled: !allowed, onclick: () => { s.translator = `${c.id}-cli`; dirty(); drawCli(); drawProvider(); translatorSel.value = s.translator; } }, s.translator === `${c.id}-cli` ? 'Đang dùng để dịch' : 'Dùng để dịch');
          row.append(h('div', { class: 'row-inline' }, chk, use, out));
        }
        cliBox.append(row);
      }
    };
    drawCli();
    api.cliAiDetect().then((l) => { cliList = l; if (cliBox.isConnected) drawCli(); }).catch(() => { cliList = []; if (cliBox.isConnected) drawCli(); });
    const LANG_OPTS = LANGS.map(([k, n, vi]) => [k, `${n} (${vi})`]);
    const translatorSel = sel(s, 'translator', [['google', 'Google (miễn phí, không cần khóa)'], ['gemini', 'Gemini (khóa miễn phí từ Google AI Studio)'], ['claude', 'Claude (cần khóa API)'], ['openai', 'OpenAI-compatible'], ['claude-cli', 'Claude CLI (AI đã cài trên máy)'], ['agy-cli', 'Antigravity CLI (AI đã cài trên máy)'], ['gemini-cli', 'Gemini CLI (AI đã cài trên máy)']], drawProvider);
    return [h('section', { class: 'panel' }, h('h2', null, 'Dịch'),
      h('p', { class: 'desc' }, 'Chọn dịch vụ dịch và ngôn ngữ đích mặc định. Mỗi cuốn có thể đổi ngôn ngữ đích riêng ngay trong màn hình đọc, và giữ nhiều bản dịch cùng lúc. Bản dịch được lưu sau từng lô nên không mất công khi tắt app giữa chừng.'),
      field('Sách tiếng Việt dịch sang', sel(s, 'target_for_vi', LANG_OPTS.filter(([k]) => k !== 'vi'))),
      field('Sách ngôn ngữ khác dịch sang', sel(s, 'target_for_other', LANG_OPTS)),
      field('Dịch vụ', translatorSel),
      providerFields, warnBox, cliBox,
      h('div', { class: 'row-inline' }, tryBtn), tryOut)];
  };

  // =====================================================================
  // Mục: Sách nói
  // =====================================================================
  const buildTts = () => {
    const sys = (voices.system || []).map((v) => [v.name, `${v.name} (${v.lang})`]);
    const vn = voices.vieneu || [];
    s.tts_voices = s.tts_voices || {};
    // Ô chọn giọng cho một ngôn ngữ: giọng neural của engine (VieNeu / Kokoro) + giọng hệ thống cùng ngôn ngữ.
    const voiceSel = (lang) => {
      const cur = s.tts_voices[lang] || '';
      const groups = lang === 'vi' ? groupVoices(vn) : lang === 'en' ? groupKokoro(voices.kokoro) : [];
      const sysList = systemFor(voices.system, lang);
      const known = groups.some((g) => g.voices.some((v) => v.id === cur)) || sysList.some((v) => v.name === cur);
      return h('select', { onchange: (e) => { s.tts_voices[lang] = e.target.value; dirty(); } },
        !known && cur ? h('option', { value: cur, selected: true }, cur) : null,
        ...groups.map((g) => h('optgroup', { label: g.label }, g.voices.map((v) => h('option', { value: v.id, selected: v.id === cur }, v.label)))),
        sysList.length ? h('optgroup', { label: 'Giọng hệ thống' }, sysList.map((v) => h('option', { value: v.name, selected: v.name === cur }, `${v.name} (${v.lang})`))) : null);
    };
    // Giọng hệ thống thuần (engine "windows" / dự phòng): mọi giọng, nhóm theo ngôn ngữ đang chọn.
    const winSel = (lang) => h('select', { onchange: (e) => { s.tts_voices[lang] = e.target.value; dirty(); } },
      ...withCurrent(sys, s.tts_voices[lang]).map(([n, l]) => h('option', { value: n, selected: n === s.tts_voices[lang] }, l)));
    const fmtRate = () => `${s.tts_rate > 0 ? '+' : ''}${s.tts_rate}%`;
    const rateOut = h('output', null, fmtRate());
    const rate = h('input', { type: 'range', min: -25, max: 100, step: 5, value: s.tts_rate, oninput: (e) => { s.tts_rate = Number(e.target.value); rateOut.textContent = fmtRate(); dirty(); } });

    const st = vstat || { installed: false, running: false, loading: false, installing: false, error: null };
    const external = s.vieneu_mode === 'external';
    const SAMPLES = { vi: 'Xin chào, đây là giọng đọc thử của BookUp.', en: 'Hello, this is a sample of the BookUp reading voice.' };
    const listenFor = (lang) => {
      const out = h('div', { class: 'result', role: 'status' });
      const kokoroOff = lang === 'en' && s.tts_engine !== 'windows' && String(s.tts_voices.en || '').startsWith('kokoro:') && !(st.kokoro && st.kokoro.installed);
      const btn = h('button', { class: 'btn', disabled: kokoroOff, title: kokoroOff ? 'Hãy tải giọng tiếng Anh trước.' : '', onclick: async () => {
        btn.disabled = true; out.className = 'result';
        const running = lang === 'en' ? st.kokoro && st.kokoro.running : st.running;
        out.textContent = s.tts_engine !== 'windows' && !running ? 'Đang khởi động giọng đọc… (lần đầu có thể mất vài chục giây)' : 'Đang tạo giọng…';
        try {
          await api.saveSettings(s); state.settings = s;
          const { makeAudio } = await import('./api.js');
          const a = await makeAudio(await api.ttsSpeak(SAMPLES[lang] || SAMPLES.en, s.tts_voices[lang], lang));
          a.onended = () => { btn.disabled = false; out.textContent = ''; };
          await a.play(); out.textContent = 'Đang phát…';
        } catch (e) { btn.disabled = false; out.className = 'result err'; out.textContent = splitError(e).human.replace(/^need-component:[\w-]+:/, ''); }
      } }, icon('headphones'), 'Nghe thử');
      return [h('div', { class: 'row-inline' }, btn), out];
    };

    // Khối trạng thái VieNeu
    let label; let kind = '';
    if (st.installing) label = 'Đang cài…';
    else if (st.loading) label = 'Đang khởi động…';
    else if (st.running) { label = 'Sẵn sàng'; kind = 'ok'; }
    else if (st.error) { label = `Lỗi: ${st.error.split('\n')[0]}`; kind = 'err'; }
    else if (!st.installed) label = 'Chưa cài';
    else label = external ? 'Chưa kết nối' : 'Đã cài, sẽ tự khởi động khi cần';
    const startOut = h('div', { class: 'result', role: 'status' });
    const installBtn = h('button', { class: 'btn', disabled: st.installing, onclick: async () => {
      setupLog = ['Bắt đầu cài VieNeu…'];
      try { await api.vieneuSetup(); vstat = { ...st, installing: true }; repaint(); }
      catch (e) { toastError('Không bắt đầu cài được', e); }
    } }, icon('download'), st.installed ? 'Cài lại (nâng cao)' : 'Cài VieNeu (nâng cao)');
    const startBtn = h('button', { class: 'btn', disabled: st.installing || st.running || !st.installed, onclick: async () => {
      startBtn.disabled = true; startOut.className = 'result';
      startOut.textContent = external ? 'Đang kiểm tra kết nối…' : 'Đang khởi động và nạp mô hình…';
      try { await api.saveSettings(s); state.settings = s; await api.vieneuStart(); await reloadVoices(); }
      catch (e) { startOut.className = 'result err'; startOut.textContent = splitError(e).human; startBtn.disabled = false; }
    } }, external ? 'Kiểm tra kết nối' : 'Khởi động ngay');
    const logBox = h('pre', { id: 'vn-log', class: 'code', style: { display: setupLog.length ? 'block' : 'none', maxHeight: '180px', overflow: 'auto', whiteSpace: 'pre-wrap', margin: '8px 0', padding: '8px 10px' } }, setupLog.join('\n'));
    // Gói giọng tiếng Việt: cùng một nút tải như giọng tiếng Anh, dùng chung hệ thống thành phần với mục "Thư viện & Thành phần".
    const vnPackBtn = !st.installed && !external
      ? h('button', { class: 'btn btn-primary', onclick: async () => {
        const { installDialog, VOICE_ID, refreshComponents } = await import('./components.js');
        const r = await installDialog(VOICE_ID, { intro: 'Giọng tiếng Việt VieNeu: chất lượng cao, chạy ngoại tuyến trên máy bạn. Chỉ tải một lần.', okLabel: 'Tải giọng tiếng Việt' });
        if (r === 'done') { await refreshComponents(); await reloadVoices(); }
      } }, icon('download'), 'Tải giọng tiếng Việt')
      : null;
    const vnBox = h('div', { class: 'status-box' },
      h('div', null, h('b', null, 'VieNeu: '), h('span', { class: kind ? `result ${kind}` : '', style: { margin: 0 } }, label)),
      external ? null : h('div', { class: 'hint' }, 'Gói giọng tải bằng một nút bấm (như Kokoro bên dưới) và có thể gỡ ở ', goSection('library', 'Thư viện & Thành phần'), '. Chạy hoàn toàn trên máy bạn, không cần GPU.'));
    const vieneuFields = h('div', null,
      field('Chế độ', sel(s, 'vieneu_mode', [['managed', 'Tự quản lý (BookUp cài và chạy)'], ['external', 'Server ngoài (tự chạy)']], () => { repaint(); saveThenReload(); })),
      external
        ? h('div', null,
          field('URL server', text(s, 'vieneu_url', 'text', 'http://127.0.0.1:8000'), 'Server tương thích VieNeu (POST /v1/audio/speech, GET /v1/voices).'),
          field('Khóa API', text(s, 'vieneu_api_key', 'password', 'Để trống nếu không cần')))
        : h('div', null,
          field('Mô hình', sel(s, 'vieneu_model', [['v3turbo', 'Turbo — chất lượng cao (48 kHz)'], ['v3nano', 'Nano — nhẹ và nhanh (24 kHz)']], saveThenReload),
            'Nano nên dùng khi máy yếu; tiếng Anh và đọc lẫn Việt–Anh kém hơn Turbo.'),
          field('Độ chính xác', sel(s, 'vieneu_precision', [['fp32', 'fp32 (mặc định)'], ['int8', 'int8 (nhanh hơn)']], saveThenReload),
            'int8 chỉ cho Turbo và cần CPU đời mới có VNNI; CPU cũ có thể ra tiếng rè.')),
      h('div', { class: 'row-inline' }, vnPackBtn, startBtn), startOut,
      external ? null : h('details', { class: 'adv' }, h('summary', null, 'Nâng cao: cài VieNeu bằng trình cài riêng'),
        h('p', { class: 'hint' }, 'Chỉ dùng khi gói dựng sẵn không chạy được trên máy này.'),
        h('div', { class: 'row-inline' }, installBtn), logBox));

    // Thêm giọng của tôi (nhân bản giọng)
    const cloneName = h('input', { type: 'text', placeholder: 'Tên giọng, ví dụ: Giọng của tôi', autocomplete: 'off' });
    const cloneOut = h('div', { class: 'result', role: 'status' });
    const cloneBtn = h('button', { class: 'btn', disabled: !st.installed, onclick: async () => {
      const name = cloneName.value.trim();
      if (!name) { cloneOut.className = 'result err'; cloneOut.textContent = 'Hãy đặt tên cho giọng trước.'; return; }
      cloneBtn.disabled = true; cloneOut.className = 'result';
      cloneOut.textContent = 'Chọn file audio mẫu (WAV/MP3, 3–8 giây, một người nói, ít ồn)…';
      try {
        const list = await api.vieneuAddVoice(name);
        voices = { ...voices, vieneu: list };
        cloneOut.className = 'result ok';
        cloneOut.textContent = list.some((v) => v.id === name) ? `Đã thêm giọng “${name}”.` : 'Đã hủy.';
        await reloadVoices();
      } catch (e) { cloneOut.className = 'result err'; cloneOut.textContent = splitError(e).human; cloneBtn.disabled = false; }
    } }, icon('headphones'), 'Thêm giọng của tôi');

    // Khối Kokoro (tiếng Anh): trạng thái thành phần + nút tải
    const ks = st.kokoro || { installed: false, running: false, loading: false, error: null };
    let klabel; let kkind = '';
    if (external) { klabel = 'Dùng server ngoài'; }
    else if (ks.running) { klabel = 'Sẵn sàng'; kkind = 'ok'; }
    else if (ks.loading) klabel = 'Đang nạp mô hình…';
    else if (ks.error) { klabel = `Lỗi: ${ks.error.split('\n')[0]}`; kkind = 'err'; }
    else if (!ks.installed) klabel = 'Chưa tải';
    else klabel = 'Đã tải, sẽ tự nạp khi cần';
    const kokoroBtn = !ks.installed && !external
      ? h('button', { class: 'btn btn-primary', onclick: async () => {
        const { installDialog, KOKORO_ID, refreshComponents } = await import('./components.js');
        const r = await installDialog(KOKORO_ID, { intro: 'Giọng tiếng Anh Kokoro (~190 MB): chất lượng cao, chạy ngoại tuyến. Chỉ tải một lần.', okLabel: 'Tải giọng tiếng Anh (190 MB)' });
        if (r === 'done') { await refreshComponents(); await reloadVoices(); }
      } }, icon('download'), 'Tải giọng tiếng Anh (190 MB)')
      : null;
    const kokoroBox = h('div', { class: 'status-box' },
      h('div', null, h('b', null, 'Kokoro: '), h('span', { class: kkind ? `result ${kkind}` : '', style: { margin: 0 } }, klabel)),
      h('div', { class: 'hint' }, 'Mô hình Kokoro-82M (Apache-2.0), chạy ngoại tuyến trên CPU. Điểm A/B/C trong danh sách là chất lượng theo đánh giá của tác giả mô hình; nên dùng giọng điểm cao.'));

    const isV = s.tts_engine !== 'windows';
    return [h('section', { class: 'panel' }, h('h2', null, 'Sách nói'),
      h('p', { class: 'desc' }, 'Tiếng Việt đọc bằng VieNeu, tiếng Anh đọc bằng Kokoro — cả hai chạy ngoại tuyến ngay trên máy. BookUp tự chọn giọng theo ngôn ngữ của từng đoạn (sách song ngữ đổi giọng theo đoạn). Giọng hệ thống dùng làm dự phòng.'),
      field('Engine', sel(s, 'tts_engine', [['vieneu', 'VieNeu + Kokoro (ngoại tuyến, khuyên dùng)'], ['windows', 'Giọng hệ thống']], repaint)),
      isV ? h('div', { class: 'subpanel' },
        h('h3', null, 'Giọng tiếng Việt — VieNeu'),
        vnBox, vieneuFields,
        field('Giọng đọc tiếng Việt', voiceSel('vi')),
        ...listenFor('vi'),
        h('div', { style: { marginTop: '14px' } },
          field('Nhân bản giọng', h('div', { class: 'row-inline' }, cloneName, cloneBtn),
            'Chọn một đoạn thu 3–8 giây của một người nói, ít tạp âm. Giọng mới xuất hiện trong danh sách giọng. Chỉ nhân bản giọng của chính bạn hoặc giọng bạn được phép dùng.'),
          cloneOut)) : null,
      isV ? h('div', { class: 'subpanel', style: { marginTop: '18px' } },
        h('h3', null, 'Giọng tiếng Anh — Kokoro'),
        kokoroBox,
        kokoroBtn ? h('div', { class: 'row-inline' }, kokoroBtn) : null,
        field('Giọng đọc tiếng Anh', voiceSel('en')),
        ...listenFor('en')) : null,
      !isV ? field('Giọng đọc tiếng Việt', winSel('vi')) : null,
      !isV ? field('Giọng đọc tiếng Anh', winSel('en')) : null,
      field('Tốc độ nghe', h('div', { class: 'row-inline' }, rate, rateOut),
        'Nghe trong app: đổi tốc độ phát, giữ nguyên cao độ. Xuất sách nói: Kokoro đọc đúng tốc độ này (chất lượng tốt hơn kéo giãn), VieNeu giữ tốc độ gốc.'))];
  };

  // =====================================================================
  // Mục: Ngụy trang
  // =====================================================================
  const buildDisguise = () => {
    const skinSel = h('select', { onchange: (e) => store.set('panicSkin', e.target.value) });
    const fsCb = h('input', { type: 'checkbox', checked: false, onchange: (e) => import('./disguise.js').then((m) => m.setDisguiseFullscreen(e.target.checked)) });
    import('./disguise.js').then(({ SKINS, getPanicSkin, getDisguiseFullscreen }) => {
      fsCb.checked = getDisguiseFullscreen();
      skinSel.append(...SKINS.map((k) => h('option', { value: k.id, selected: k.id === getPanicSkin() }, k.label)));
    });
    return [h('section', { class: 'panel' }, h('h2', null, 'Ngụy trang'),
      h('p', { class: 'desc' }, 'Giao diện giả để đọc ở nơi làm việc. Các phím tắt hoạt động ở mọi màn hình. Menu “Ngụy trang ▾” ở thanh trên cùng bật thử một skin ngay cả khi chưa mở sách.'),
      field('Skin của phím sếp', skinSel, 'Phím sếp bấm khi đang ở giao diện thường sẽ bật skin này ở chế độ "màn hình làm việc".'),
      field('Toàn màn hình khi ngụy trang', h('label', { class: 'check' }, fsCb, ' Bật'), 'Mặc định tắt: skin hiện trong cửa sổ thường, ẩn nút giả ở góc và đổi tên cửa sổ thành tên tệp giả. Bật lên: vào skin thì cửa sổ chuyển sang toàn màn hình (giống ứng dụng thật hơn), thoát skin thì trả lại như cũ.'),
      h('div', { class: 'status-box' },
        h('div', null, h('span', { class: 'code' }, 'F12'), ' — phím sếp: ẩn sạch nội dung, bấm lại để quay về đúng chỗ'),
        h('div', null, h('span', { class: 'code' }, '`'), ' — cũng là phím sếp, nhưng chỉ khi bạn không đang gõ chữ trong ô nhập'),
        h('div', null, h('span', { class: 'code' }, 'Ctrl+Shift+D'), ' — chuyển vòng các skin'),
        h('div', null, h('span', { class: 'code' }, 'Esc'), ' — về giao diện đọc thường'),
        h('div', null, h('span', { class: 'code' }, '←'), ' ', h('span', { class: 'code' }, '→'), ' — chuyển chương trong skin; ', h('span', { class: 'code' }, 'Space'), ' — nghe/tạm dừng')))];
  };

  // =====================================================================
  // Mục: Giới thiệu & Bảo mật
  // =====================================================================
  const buildAbout = () => {
    const updOut = h('div', { class: 'result', role: 'status' });
    const updBtn = h('button', { class: 'btn', onclick: async () => {
      updBtn.disabled = true; updOut.className = 'result'; updOut.textContent = 'Đang kiểm tra…';
      try { const has = await checkUpdateManually(); updOut.textContent = has ? '' : 'Bạn đang dùng bản mới nhất.'; }
      catch (e) { updOut.className = 'result err'; updOut.textContent = splitError(e).human.split(String.fromCharCode(10))[0]; }
      finally { updBtn.disabled = false; }
    } }, 'Kiểm tra cập nhật');
    return [
      h('section', { class: 'panel' }, h('h2', null, 'Giới thiệu'),
        h('p', { class: 'desc' }, 'BookUp tự kiểm tra bản mới khi khởi động (tối đa một lần mỗi ngày).'),
        h('div', { class: 'row-inline' }, updBtn), updOut,
        licensesBlock()),
      h('section', { class: 'panel' }, h('h2', null, 'Bảo mật'),
        h('div', { class: 'note' }, 'Khóa API được lưu trong ', h('b', null, 'kho mật khẩu của hệ điều hành'),
          ' (Windows Credential Manager, macOS Keychain, Secret Service trên Linux), không nằm trong file cài đặt và không bao giờ hiện lại đầy đủ trên màn hình. Dòng lệnh cũng đọc khóa từ kho này; biến môi trường ',
          h('span', { class: 'code' }, 'BOOKUP_CLAUDE_API_KEY'), ', ', h('span', { class: 'code' }, 'BOOKUP_GEMINI_API_KEY'), ', ', h('span', { class: 'code' }, 'BOOKUP_OPENAI_API_KEY'), ' được ưu tiên nếu có. Khóa của server giọng đọc ngoài (nếu dùng) vẫn nằm trong file cài đặt.')),
    ];
  };

  const sections = {
    translate: buildTranslate,
    tts: buildTts,
    ocr: () => [ocrPanel(s, dirty, { goSection: showSection })],
    library: () => [libraryPanel(), componentsPanel({ goSection: showSection })],
    disguise: buildDisguise,
    about: buildAbout,
  };

  drawNav();
  redraw();
  return { reloadVoices, showSection };
}

function withCurrent(opts, cur) {
  return opts.some(([v]) => v === cur) || !cur ? opts : [[cur, cur], ...opts];
}

/** "Giới thiệu › Giấy phép bên thứ ba": nội dung LICENSES/ trong gói giọng đọc (docs/TTS-Kokoro.md §7). */
function licensesBlock() {
  const box = h('div', { class: 'licenses' });
  const det = h('details', { class: 'licenses-det', style: { marginTop: '12px' } },
    h('summary', null, 'Giấy phép bên thứ ba'), box);
  let loaded = false;
  det.addEventListener('toggle', async () => {
    if (!det.open || loaded) return;
    loaded = true;
    clear(box).append(h('div', { class: 'result' }, 'Đang tải…'));
    try {
      const r = await api.thirdPartyLicenses();
      clear(box);
      box.append(h('p', { class: 'desc' }, 'BookUp dùng các thành phần mã nguồn mở bên dưới (chạy trong tiến trình riêng, giao tiếp qua HTTP trên máy bạn). Gồm cả espeak-ng (GPL-3.0-or-later, qua gói espeakng-loader) dùng để phát âm tiếng Anh cho Kokoro; mã nguồn: https://github.com/espeak-ng/espeak-ng và https://github.com/thewh1teagle/espeakng-loader.'));
      if (!r.installed) {
        box.append(h('div', { class: 'note' }, 'Chưa cài gói giọng đọc nên chưa có danh sách giấy phép của gói đó. Sau khi tải gói giọng đọc ở “Thư viện & Thành phần”, nội dung đầy đủ sẽ hiện ở đây.'));
      }
      for (const sec of r.sections) {
        box.append(h('details', { style: { margin: '6px 0' } }, h('summary', null, sec.title),
          h('pre', { class: 'code', style: { maxHeight: '260px', overflow: 'auto', whiteSpace: 'pre-wrap', padding: '8px 10px' } }, sec.text)));
      }
    } catch (e) { loaded = false; clear(box).append(h('div', { class: 'result err' }, splitError(e).human)); }
  });
  return det;
}
