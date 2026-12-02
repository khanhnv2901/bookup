// Skin "Dòng lệnh": mỗi câu là một dòng log có timestamp, tự cuộn với tốc độ chỉnh được.
import { esc, highlightBy, sentenceLines, pad, hash, rng } from './common.js';

let timer = null;
let auto = true;
let speed = 30;          // px mỗi giây
let dwell = 0;

const LEVELS = ['INFO ', 'INFO ', 'INFO ', 'INFO ', 'DEBUG', 'INFO '];
const CLASSES = ['c.v.sync.LedgerProcessor', 'c.v.sync.BatchScheduler', 'c.v.io.RecordReader', 'c.v.core.Reconciler'];
const GENERIC = [
  'Starting job: nightly-reconcile (batch=200)', 'Connected to datasource ledger-main (pool=10)', 'Loaded 1,284 records from queue',
  'Reconciling account group 14 of 32', 'Cache warmed in 412 ms', 'Flushing 200 records to downstream',
  'Retry 1/3 for upstream request /v2/accounts', 'Checkpoint saved: offset=48210', 'Batch 7 completed in 1.83 s',
  'Scheduler tick: 0 pending tasks', 'Health check OK (db=ok, queue=ok)', 'Released 3 idle connections',
];

function header(title) {
  return `<div class="tm-title"><span class="nm">${title}</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>`;
}

function stamp(r, t) {
  const ms = Math.floor(r() * 900) + 50;
  t += 200 + Math.floor(r() * 2800) + ms % 5;
  const d = new Date(2026, 10, 29, 9, 15, 0, 0);
  d.setMilliseconds(t);
  return [`2026-11-29 ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`, t];
}

function stop() { if (timer) { clearInterval(timer); timer = null; } }

function bar() {
  return `<div class="tm-bar"><span>logs\\ledger-app.log (streaming)</span><span class="sp"></span><span id="tm-state">auto-scroll: ${auto ? 'ON' : 'OFF'} · ${speed} px/s</span><span class="dim">[+/-] tốc độ · [A] bật/tắt</span></div>`;
}

export default {
  id: 'terminal',
  label: 'Dòng lệnh (Terminal)',
  windowTitle: () => 'c:\\windows\\system32\\cmd.exe',
  render(root, ctx) {
    stop();
    const r = rng(hash(ctx.book.id) + ctx.chapterIndex);
    let t = ctx.chapterIndex * 600000;
    const lines = [];
    const add = (lvl, cls, msg, p) => { const [ts, nt] = stamp(r, t); t = nt; lines.push(`<div class="tl" ${p != null ? `data-p="${p}"` : ''}><span class="ts">${ts}</span> <span class="lv ${lvl.trim().toLowerCase()}">${lvl}</span> <span class="th">[worker-${1 + Math.floor(r() * 4)}]</span> <span class="cl">${cls}</span> - ${esc(msg)}</div>`); };
    add('INFO ', CLASSES[0], `=== Starting job: ${ctx.chapters[ctx.chapterIndex].title} ===`);
    sentenceLines(ctx.paragraphs).forEach((l, i) => {
      add(LEVELS[Math.floor(r() * LEVELS.length)], CLASSES[(l.p + i) % CLASSES.length], l.text, l.p);
      if (r() < 0.04) add('WARN ', CLASSES[3], 'Slow response from upstream (812 ms)');
    });
    add('INFO ', CLASSES[0], '=== Job finished: status=SUCCESS ===');
    root.innerHTML = `${header('c:\\windows\\system32\\cmd.exe')}<div class="tm-body" data-keep tabindex="0">${lines.join('')}<div class="tm-prompt">C:\\ledger&gt; <span class="cur"></span></div></div>${bar()}`;
    const body = root.querySelector('.tm-body');
    const label = () => { const s = root.querySelector('#tm-state'); if (s) s.textContent = `auto-scroll: ${auto ? 'ON' : 'OFF'} · ${speed} px/s`; };
    root.onkeydown = (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.key === '+' || e.key === '=') { speed = Math.min(300, speed + 10); label(); }
      else if (e.key === '-' || e.key === '_') { speed = Math.max(5, speed - 10); label(); }
      else if (e.key === 'a' || e.key === 'A') { auto = !auto; label(); }
    };
    dwell = 0;
    timer = setInterval(() => {
      if (!document.body.contains(body)) { stop(); return; }
      if (!auto) return;
      if (body.scrollTop + body.clientHeight >= body.scrollHeight - 2) {
        dwell += 50;
        if (dwell > 2500 && ctx.chapterIndex + 1 < ctx.chapterCount) { stop(); ctx.onNavigate(ctx.chapterIndex + 1); }
        return;
      }
      dwell = 0;
      body.scrollTop += (speed * 50) / 1000;
    }, 50);
  },
  renderPanic(root) {
    stop();
    const r = rng(1129);
    let t = 0;
    const lines = [];
    for (let i = 0; i < 60; i++) {
      const [ts, nt] = stamp(r, t); t = nt;
      lines.push(`<div class="tl"><span class="ts">${ts}</span> <span class="lv info">INFO </span> <span class="th">[worker-${1 + (i % 4)}]</span> <span class="cl">${CLASSES[i % 4]}</span> - ${GENERIC[i % GENERIC.length]}</div>`);
    }
    root.innerHTML = `${header('c:\\windows\\system32\\cmd.exe')}<div class="tm-body" data-keep>${lines.join('')}<div class="tm-prompt">C:\\ledger&gt; <span class="cur"></span></div></div>${bar()}`;
    root.onkeydown = null;
    const body = root.querySelector('.tm-body'); body.scrollTop = body.scrollHeight;
  },
  highlight: highlightBy,
};
