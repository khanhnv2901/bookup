// Wizard lần chạy đầu (docs/DISTRIBUTION.md §5, docs/TTS-Kokoro.md §4): Chào mừng · Giọng đọc (Việt + Anh) · Dịch · Xong. Mọi bước có "Để sau".
import { api } from './api.js';
import { state } from './state.js';
import { h, clear, icon, toast, toastError, splitError, openModal } from './util.js';
import { libraryBox, WIZARD_RESUME_KEY } from './libloc.js';
import { comp, isNoRelease, VOICE_ID, KOKORO_ID, find, install, onChange, progressView, isInstalled } from './components.js';

const MODELS = [
  { id: 'v3turbo', label: 'Chất lượng cao (Turbo)', desc: 'Giọng tự nhiên nhất, phù hợp máy từ trung bình trở lên.', sample: 'assets/voice-sample-turbo.mp3', mb: 450 },
  { id: 'v3nano', label: 'Nhẹ & nhanh (Nano)', desc: 'Nhanh hơn, tải ít hơn, hợp máy yếu. Tiếng Anh kém hơn Turbo.', sample: 'assets/voice-sample-nano.mp3', mb: 282 },
];
const KOKORO_SAMPLE = 'assets/voice-sample-kokoro.mp3';

/** Chạy wizard; Promise resolve khi người dùng đóng (Esc hoặc nút × = bỏ qua phần còn lại). */
export function runWizard(onImportFile) {
  return new Promise((resolve) => {
    const s = state.settings || {};
    let step = 0;
    let libInfo = null;
    try { const r = Number(localStorage.getItem(WIZARD_RESUME_KEY)); localStorage.removeItem(WIZARD_RESUME_KEY); if (r > 0 && r < 5) step = r; } catch { /* bỏ qua */ }
    let choice = s.vieneu_model === 'v3nano' ? 'v3nano' : 'v3turbo';
    let wantVoice = true;
    let wantKokoro = true;
    let playing = null;      // { audio, key }
    let installing = false;
    const steps = ['Chào mừng', 'Thư viện', 'Giọng đọc', 'Dịch', 'Bắt đầu'];
    let progDraw = null;

    const stopSample = () => {
      if (!playing) return;
      const p = playing; playing = null;
      p.audio.onended = null; p.audio.onerror = null;
      try { p.audio.pause(); } catch { /* bỏ qua */ }
    };
    const m = openModal({
      title: 'Chào mừng đến với BookUp', size: 'md', cls: 'wiz', closable: true,
      onClose: () => {
        stopSample(); off();
        api.saveSettings(state.settings).catch((e) => toastError('Không lưu được cài đặt', e));
        resolve();
      },
    });
    const finish = () => m.close();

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
    const dots = () => h('div', { class: 'wiz-steps', role: 'list', 'aria-label': 'Các bước' }, steps.map((n, i) => h('span', { class: 'wiz-dot' + (i === step ? ' on' : i < step ? ' done' : ''), role: 'listitem', 'aria-current': i === step ? 'step' : null }, n)));
    const nav = (next, nextLabel = 'Tiếp tục', skipLabel = null) => [
      step > 0 ? { label: 'Quay lại', onClick: () => { step--; paint(); } } : null,
      skipLabel ? { label: skipLabel, onClick: () => { wantVoice = false; wantKokoro = false; next(true); } } : null,
      { label: nextLabel, kind: 'primary', onClick: () => next(false) },
    ];
    // Vẽ lại nhưng giữ focus bàn phím ở đúng điều khiển (nhận diện bằng data-k).
    const paintKeep = () => {
      const k = document.activeElement && document.activeElement.dataset && document.activeElement.dataset.k;
      paint({ keepFocus: true });
      if (k) m.el.querySelector(`[data-k="${k}"]`)?.focus();
    };
    // Nút "Nghe thử": đang phát thì đổi thành "Dừng", bấm lại để dừng.
    const sampleBtn = (key, src) => {
      const on = playing && playing.key === key;
      return h('button', {
        class: 'btn btn-sm', type: 'button', 'data-k': 'play-' + key, 'aria-pressed': String(!!on),
        onclick: (e) => {
          e.stopPropagation();
          if (on) { stopSample(); paintKeep(); return; }
          stopSample();
          const a = new Audio(src);
          const p = { audio: a, key };
          playing = p;
          const done = () => { if (playing === p) { playing = null; paintKeep(); } };
          a.onended = done;
          a.onerror = () => { done(); toast('Không phát được mẫu giọng.', { kind: 'error' }); };
          a.play().then(() => paintKeep()).catch(() => { done(); toast('Không phát được mẫu giọng.', { kind: 'error' }); });
        },
      }, icon(on ? 'stop' : 'headphones'), on ? 'Dừng' : 'Nghe thử');
    };

    const paint = ({ keepFocus = false } = {}) => {
      progDraw = null;
      let title; let content; let actions;
      if (step === 0) {
        title = 'Chào mừng đến với BookUp';
        content = [dots(),
          h('ul', { class: 'wiz-list' },
            h('li', null, h('b', null, 'Đọc'), ' sách PDF, EPUB, Kindle (MOBI/AZW3), DOCX, TXT và cả sách scan (nhận diện chữ tự động).'),
            h('li', null, h('b', null, 'Dịch'), ' sang tiếng Việt từng đoạn, lưu lại để đọc song ngữ.'),
            h('li', null, h('b', null, 'Nghe'), ' thành tiếng — Việt (VieNeu) và Anh (Kokoro) — tự nhiên ngay trên máy bạn, không cần mạng.')),
          h('p', { class: 'hint' }, 'Chỉ mất một phút để thiết lập. Bạn có thể bỏ qua mọi bước (nút × hoặc phím Esc) và đổi lại sau trong Cài đặt.')];
        actions = nav(() => { step = 1; paint(); }, 'Bắt đầu');
      } else if (step === 1) {
        // Bước "Thư viện": hiện nơi lưu; đổi thư mục sẽ khởi động lại app và quay lại đúng bước kế tiếp.
        const box = h('div');
        const draw = () => { clear(box); if (!libInfo) box.append(h('div', { class: 'result' }, 'Đang đọc thông tin thư viện…')); else box.append(libraryBox(libInfo, { beforeRestart: () => { try { localStorage.setItem(WIZARD_RESUME_KEY, '2'); } catch { /* bỏ qua */ } } })); };
        draw();
        if (!libInfo) api.libraryInfo().then((i) => { libInfo = i; if (step === 1) draw(); }).catch((e) => { clear(box); box.append(h('div', { class: 'result err' }, splitError(e).human)); });
        title = 'Thư viện của bạn';
        content = [dots(),
          h('p', null, 'Sách, bản dịch và các thành phần tải thêm sẽ được lưu ở thư mục dưới đây. Nếu ổ C: ít chỗ trống, bạn có thể chọn ổ khác (vd D:) ngay bây giờ; đổi sau cũng được ở Cài đặt › Thư viện.'),
          box];
        actions = nav(() => { step = 2; paint(); }, 'Giữ thư mục này');
      } else if (step === 2) {
        const have = isInstalled(VOICE_ID);
        const haveK = isInstalled(KOKORO_ID);
        if (have) wantVoice = false;
        if (haveK) wantKokoro = false;
        const pick = (id) => { wantVoice = true; choice = id; paintKeep(); };
        const cards = MODELS.map((mo) => {
          const on = wantVoice && choice === mo.id;
          return h('div', { class: 'fmt wiz-opt' + (on ? ' on' : ''), onclick: (e) => { if (!e.target.closest('button, input, label')) pick(mo.id); } },
            h('label', { class: 'wiz-lbl' },
              h('input', { type: 'radio', name: 'wiz-voice', 'data-k': 'voice-' + mo.id, checked: on, onchange: () => pick(mo.id) }),
              h('b', null, mo.label), h('span', { class: 'hint' }, `~${mo.mb} MB mô hình`)),
            h('div', { class: 'hint' }, mo.desc),
            sampleBtn('v-' + mo.id, mo.sample));
        });
        const pack = find(VOICE_ID);
        const kpack = find(KOKORO_ID);
        const kmb = kpack ? Math.round(kpack.size / 1e6) : 190;
        const kokoroCard = haveK ? h('div', { class: 'note' }, 'Giọng tiếng Anh (Kokoro) đã được cài trên máy này.')
          : h('div', { class: 'fmt wiz-opt' + (wantKokoro ? ' on' : ''), onclick: (e) => { if (!e.target.closest('button, input, label')) { wantKokoro = !wantKokoro; paintKeep(); } } },
            h('label', { class: 'wiz-lbl' },
              h('input', { type: 'checkbox', 'data-k': 'kokoro', checked: wantKokoro, onchange: (e) => { wantKokoro = e.target.checked; paintKeep(); } }),
              h('b', null, 'Giọng tiếng Anh (Kokoro)'), h('span', { class: 'hint' }, `~${kmb} MB`)),
            h('div', { class: 'hint' }, 'Đọc sách tiếng Anh tự nhiên, chạy ngoại tuyến. Bỏ chọn nếu bạn chỉ đọc tiếng Việt — có thể tải sau khi cần.'),
            sampleBtn('kokoro', KOKORO_SAMPLE));
        const willDownload = (!have && wantVoice) || (!haveK && wantKokoro);
        title = 'Giọng đọc';
        content = [dots(),
          h('p', null, 'Nghe thử các giọng mẫu bên dưới rồi chọn thứ bạn muốn tải. Giọng đọc chạy hoàn toàn trên máy bạn.'),
          h('h3', { style: { margin: '10px 0 4px' } }, 'Giọng tiếng Việt (VieNeu)'),
          have ? h('div', { class: 'note' }, 'Giọng đọc đã được cài trên máy này.') : h('div', { class: 'wiz-opts', role: 'radiogroup', 'aria-label': 'Mô hình giọng tiếng Việt' }, cards,
            pack ? h('div', { class: 'hint' }, `Gói chạy ${(pack.size / 1e6).toFixed(0)} MB và mô hình ${MODELS.find((mo) => mo.id === choice).mb} MB sẽ được tải nền — bạn dùng tiếp được trong lúc chờ.`) : null),
          kokoroCard];
        // Nhãn nút luôn khớp với thứ đang được chọn: không chọn gì thì chỉ là "Tiếp tục".
        actions = nav(() => { stopSample(); step = 3; paint(); }, willDownload ? 'Tải và tiếp tục' : 'Tiếp tục', willDownload ? 'Để sau' : null);
      } else if (step === 3) {
        const cliHint = h('div');
        api.cliAiDetect().then((l) => { const found = (l || []).filter((c) => c.status !== 'missing').map((c) => c.name); if (found.length && step === 3) cliHint.append(h('div', { class: 'note', style: { margin: '8px 0' } }, `BookUp thấy ${found.join(' và ')} đã cài trên máy. Nếu muốn, bạn có thể cho phép dịch qua đó (dùng tài khoản và hạn mức của bạn) ở Cài đặt › Dịch › Dùng AI đã cài trên máy. Mặc định tắt.`)); }).catch(() => {});
        title = 'Dịch';
        content = [dots(),
          h('p', null, 'BookUp dùng Google Dịch miễn phí, không cần cấu hình gì thêm.'),
          cliHint,
          h('div', { class: 'hint' }, 'Muốn bản dịch văn hơn? Bạn có thể dùng Gemini (khóa miễn phí từ Google AI Studio), Claude hoặc OpenAI: thêm khóa sau trong Cài đặt › Dịch. Khóa được cất trong kho mật khẩu của hệ điều hành.')];
        actions = nav(() => { step = 4; paint(); if ((wantVoice && !isInstalled(VOICE_ID)) || (wantKokoro && !isInstalled(KOKORO_ID))) startVoice(); }, 'Tiếp tục');
      } else {
        const prog = h('div');
        const drawProg = () => {
          clear(prog);
          const cur = [VOICE_ID, KOKORO_ID].find((id) => comp.installing === id);
          if (cur) prog.append(h('div', { class: 'status-box' }, h('b', null, cur === KOKORO_ID ? 'Đang tải giọng tiếng Anh (chạy nền)' : 'Đang tải giọng tiếng Việt (chạy nền)'), progressView(cur)));
        };
        drawProg();
        progDraw = drawProg;
        title = 'Xong rồi!';
        content = [dots(), prog,
          h('button', { class: 'dz-box wiz-drop', type: 'button', onclick: () => { finish(); onImportFile?.(); } }, 'Chọn sách đầu tiên của bạn', h('small', null, 'hoặc thả file vào cửa sổ BookUp bất cứ lúc nào'))];
        actions = [
          { label: 'Quay lại', onClick: () => { step = 3; paint(); } },
          { label: 'Vào thư viện', kind: 'primary', onClick: finish },
        ];
      }
      m.set({ title, content, actions });
      if (!keepFocus) m.focusFirst();
    };
    const off = onChange(() => progDraw && step === 4 && progDraw());
    paint();
  });
}
