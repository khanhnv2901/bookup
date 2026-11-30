// Wizard lần chạy đầu (docs/DISTRIBUTION.md §5, docs/TTS-Kokoro.md §4): Chào mừng · Giọng đọc (Việt + Anh) · Dịch · Xong. Mọi bước có "Để sau".
import { api } from './api.js';
import { state } from './state.js';
import { h, clear, icon, toast, toastError, errMsg, splitError, $ } from './util.js';
import { libraryBox, WIZARD_RESUME_KEY } from './libloc.js';
import { comp, isNoRelease, VOICE_ID, KOKORO_ID, find, install, onChange, progressView, sizeText, isInstalled } from './components.js';

const MODELS = [
  { id: 'v3turbo', label: 'Chất lượng cao (Turbo)', desc: 'Giọng tự nhiên nhất, phù hợp máy từ trung bình trở lên.', sample: 'assets/voice-sample-turbo.mp3', mb: 450 },
  { id: 'v3nano', label: 'Nhẹ & nhanh (Nano)', desc: 'Nhanh hơn, tải ít hơn, hợp máy yếu. Tiếng Anh kém hơn Turbo.', sample: 'assets/voice-sample-nano.mp3', mb: 282 },
];

/** Chạy wizard; Promise resolve khi người dùng đóng. */
export function runWizard(onImportFile) {
  return new Promise((resolve) => {
    const s = state.settings || {};
    let step = 0;
    let libInfo = null;
    try { const r = Number(localStorage.getItem(WIZARD_RESUME_KEY)); localStorage.removeItem(WIZARD_RESUME_KEY); if (r > 0 && r < 5) step = r; } catch { /* bỏ qua */ }
    let choice = s.vieneu_model === 'v3nano' ? 'v3nano' : 'v3turbo';
    let wantVoice = true;
    let wantKokoro = true;
    let playing = null;
    let installing = false;
    const steps = ['Chào mừng', 'Thư viện', 'Giọng đọc', 'Dịch', 'Bắt đầu'];
    const body = h('div');
    const back = h('div', { class: 'modal-back wiz-back' }, h('div', { class: 'modal wiz', role: 'dialog', 'aria-modal': 'true' }, body));
    const stopSample = () => { if (playing) { playing.pause(); playing = null; } };

    const finish = async () => {
      stopSample();
      try { await api.saveSettings(state.settings); } catch (e) { toastError('Không lưu được cài đặt', e); }
      off(); back.remove(); resolve();
    };
    // Tải lần lượt: giọng Việt (VieNeu) rồi giọng Anh (Kokoro), chạy nền.
    const report = (d, what) => {
      if (d.ok) toast(`${what} đã sẵn sàng — bấm 🎧 khi đọc sách để nghe.`, { kind: 'ok' });
      else if (!d.cancelled) {
        // Lỗi cấp máy chủ (chưa phát hành, mất mạng) chỉ báo MỘT lần rồi dừng chuỗi tải, không mỗi gói một toast.
        const retry = { action: { label: 'Thử lại', run: () => { installing = false; startVoice(); } } };
        if (isNoRelease(d.error)) toastError('', `Chưa tải được giọng đọc: máy chủ chưa có gói phát hành nào. Bạn vẫn dùng BookUp bình thường, hãy thử lại sau trong Cài đặt › Thành phần.\nchi tiết: ${d.error}`, retry);
        else toastError(`Chưa tải được ${what.toLowerCase()}`, d.error || 'Không rõ lỗi', retry);
        return false;
      }
      return !d.cancelled;
    };
    const startVoice = () => {
      if (installing) return;
      installing = true;
      state.settings.vieneu_model = choice;
      api.saveSettings(state.settings)
        .then(() => (wantVoice && !isInstalled(VOICE_ID) ? install(VOICE_ID).then((d) => report(d, 'Giọng tiếng Việt')) : true))
        .then((cont) => (cont && wantKokoro && !isInstalled(KOKORO_ID) ? install(KOKORO_ID).then((d) => report(d, 'Giọng tiếng Anh')) : null))
        .then(() => { installing = false; })
        .catch((e) => { installing = false; toastError('Không bắt đầu tải được giọng đọc', e); });
    };
    const dots = () => h('div', { class: 'wiz-steps' }, steps.map((n, i) => h('span', { class: 'wiz-dot' + (i === step ? ' on' : i < step ? ' done' : '') }, n)));
    const nav = (next, nextLabel = 'Tiếp tục', skipLabel = null) => h('div', { class: 'modal-actions' },
      step > 0 ? h('button', { class: 'btn', onclick: () => { step--; paint(); } }, 'Quay lại') : null,
      skipLabel ? h('button', { class: 'btn', onclick: () => { wantVoice = false; wantKokoro = false; next(true); } }, skipLabel) : null,
      h('button', { class: 'btn btn-primary', onclick: () => next(false) }, nextLabel));

    const paint = () => {
      clear(body);
      body.append(dots());
      if (step === 0) {
        body.append(h('h2', null, 'Chào mừng đến với BookUp'),
          h('ul', { class: 'wiz-list' },
            h('li', null, h('b', null, 'Đọc'), ' sách PDF, EPUB, DOCX, TXT và cả sách scan (nhận diện chữ tự động).'),
            h('li', null, h('b', null, 'Dịch'), ' sang tiếng Việt từng đoạn, lưu lại để đọc song ngữ.'),
            h('li', null, h('b', null, 'Nghe'), ' thành tiếng — Việt (VieNeu) và Anh (Kokoro) — tự nhiên ngay trên máy bạn, không cần mạng.')),
          h('p', { class: 'hint' }, 'Chỉ mất một phút để thiết lập. Bạn có thể bỏ qua mọi bước và đổi lại sau trong Cài đặt.'),
          nav(() => { step = 1; paint(); }, 'Bắt đầu'));
      } else if (step === 1) {
        // Bước "Thư viện": hiện nơi lưu; đổi thư mục sẽ khởi động lại app và quay lại đúng bước kế tiếp.
        const box = h('div');
        const draw = () => { clear(box); if (!libInfo) box.append(h('div', { class: 'result' }, 'Đang đọc thông tin thư viện…')); else box.append(libraryBox(libInfo, { beforeRestart: () => { try { localStorage.setItem(WIZARD_RESUME_KEY, '2'); } catch { /* bỏ qua */ } } })); };
        draw();
        if (!libInfo) api.libraryInfo().then((i) => { libInfo = i; if (step === 1) draw(); }).catch((e) => { clear(box); box.append(h('div', { class: 'result err' }, splitError(e).human)); });
        body.append(h('h2', null, 'Thư viện của bạn'),
          h('p', null, 'Sách, bản dịch và các thành phần tải thêm sẽ được lưu ở thư mục dưới đây. Nếu ổ C: ít chỗ trống, bạn có thể chọn ổ khác (vd D:) ngay bây giờ; đổi sau cũng được ở Cài đặt › Thư viện.'),
          box,
          nav(() => { step = 2; paint(); }, 'Giữ thư mục này'));
      } else if (step === 2) {
        const have = isInstalled(VOICE_ID);
        const haveK = isInstalled(KOKORO_ID);
        const cards = MODELS.map((m) => {
          const on = wantVoice && choice === m.id;
          return h('div', { class: 'fmt wiz-opt' + (on ? ' on' : ''), tabindex: '0', role: 'radio', 'aria-checked': String(on),
            onclick: () => { wantVoice = true; choice = m.id; paint(); }, onkeydown: (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); wantVoice = true; choice = m.id; paint(); } } },
            h('div', null, h('b', null, m.label), h('span', { class: 'hint', style: { marginLeft: '8px' } }, `~${m.mb} MB mô hình`)),
            h('div', { class: 'hint' }, m.desc),
            h('button', { class: 'btn btn-sm', onclick: (e) => { e.stopPropagation(); stopSample(); const a = new Audio(m.sample); playing = a; a.play().catch(() => toast('Không phát được mẫu giọng.', { kind: 'error' })); } }, icon('headphones'), 'Nghe thử'));
        });
        const pack = find(VOICE_ID);
        const kpack = find(KOKORO_ID);
        const kmb = kpack ? Math.round(kpack.size / 1e6) : 190;
        const kokoroCard = haveK ? h('div', { class: 'note' }, 'Giọng tiếng Anh (Kokoro) đã được cài trên máy này.')
          : h('div', { class: 'fmt wiz-opt' + (wantKokoro ? ' on' : ''), tabindex: '0', role: 'checkbox', 'aria-checked': String(wantKokoro),
            onclick: () => { wantKokoro = !wantKokoro; paint(); }, onkeydown: (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); wantKokoro = !wantKokoro; paint(); } } },
          h('div', null, h('b', null, `${wantKokoro ? '☑' : '☐'} Giọng tiếng Anh (Kokoro)`), h('span', { class: 'hint', style: { marginLeft: '8px' } }, `~${kmb} MB`)),
          h('div', { class: 'hint' }, 'Đọc sách tiếng Anh tự nhiên, chạy ngoại tuyến. Bỏ chọn nếu bạn chỉ đọc tiếng Việt — có thể tải sau khi cần.'),
          h('button', { class: 'btn btn-sm', onclick: (e) => { e.stopPropagation(); stopSample(); const a = new Audio('assets/voice-sample-kokoro.mp3'); playing = a; a.play().catch(() => toast('Không phát được mẫu giọng.', { kind: 'error' })); } }, icon('headphones'), 'Nghe thử'));
        wantKokoro = wantKokoro && !haveK;
        body.append(h('h2', null, 'Giọng đọc'),
          h('p', null, 'Nghe thử các giọng mẫu bên dưới rồi chọn thứ bạn muốn tải. Giọng đọc chạy hoàn toàn trên máy bạn.'),
          h('h3', { style: { margin: '10px 0 4px' } }, 'Giọng tiếng Việt (VieNeu)'),
          have ? h('div', { class: 'note' }, 'Giọng đọc đã được cài trên máy này.') : h('div', { class: 'wiz-opts' }, cards,
            pack ? h('div', { class: 'hint' }, `Gói chạy ${(pack.size / 1e6).toFixed(0)} MB và mô hình ${MODELS.find((m) => m.id === choice).mb} MB sẽ được tải nền — bạn dùng tiếp được trong lúc chờ.`) : null),
          kokoroCard,
          nav((skip) => { stopSample(); step = 3; paint(); }, have && haveK ? 'Tiếp tục' : 'Tải và tiếp tục', have && haveK ? null : 'Để sau'));
        if (have) wantVoice = false;
      } else if (step === 3) {
        const cliHint = h('div');
        api.cliAiDetect().then((l) => { const found = (l || []).filter((c) => c.status !== 'missing').map((c) => c.name); if (found.length && step === 3) cliHint.append(h('div', { class: 'note', style: { margin: '8px 0' } }, `BookUp thấy ${found.join(' và ')} đã cài trên máy. Nếu muốn, bạn có thể cho phép dịch qua đó (dùng tài khoản và hạn mức của bạn) ở Cài đặt › Dịch › Dùng AI đã cài trên máy. Mặc định tắt.`)); }).catch(() => {});
        body.append(h('h2', null, 'Dịch'),
          h('p', null, 'BookUp dùng Google Dịch miễn phí, không cần cấu hình gì thêm.'),
          cliHint,
          h('div', { class: 'hint' }, 'Muốn bản dịch văn hơn? Bạn có thể dùng Gemini (khóa miễn phí từ Google AI Studio), Claude hoặc OpenAI: thêm khóa sau trong Cài đặt › Dịch. Khóa được cất trong kho mật khẩu của hệ điều hành.'),
          nav(() => { step = 4; paint(); if ((wantVoice && !isInstalled(VOICE_ID)) || (wantKokoro && !isInstalled(KOKORO_ID))) startVoice(); }, 'Tiếp tục'));
      } else {
        const prog = h('div');
        const drawProg = () => {
          clear(prog);
          const cur = [VOICE_ID, KOKORO_ID].find((id) => comp.installing === id);
          if (cur) prog.append(h('div', { class: 'status-box' }, h('b', null, cur === KOKORO_ID ? 'Đang tải giọng tiếng Anh (chạy nền)' : 'Đang tải giọng tiếng Việt (chạy nền)'), progressView(cur)));
        };
        drawProg();
        body.append(h('h2', null, 'Xong rồi!'),
          prog,
          h('div', { class: 'dz-box wiz-drop', onclick: async () => { await finish(); onImportFile?.(); } }, 'Chọn sách đầu tiên của bạn', h('small', null, 'hoặc thả file vào cửa sổ BookUp bất cứ lúc nào')),
          h('div', { class: 'modal-actions' },
            h('button', { class: 'btn', onclick: () => { step = 3; paint(); } }, 'Quay lại'),
            h('button', { class: 'btn btn-primary', onclick: finish }, 'Vào thư viện')));
        paint.draw = drawProg;
      }
    };
    const off = onChange(() => paint.draw && step === 4 && paint.draw());
    $('#modals').append(back);
    paint();
  });
}
