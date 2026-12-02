// Skin "Trình soạn mã": đoạn văn nằm trong docstring/comment, xen mã giả có tô màu.
import { esc, highlightBy, bindNav, short } from './common.js';
import { wrap, slug } from '../util.js';

const NOUNS = ['ledger', 'invoice', 'batch', 'record', 'payment', 'account', 'report', 'entry'];

function code(seed) {
  const k = ['records', 'rows', 'items'][seed % 3];
  const v = ['row', 'rec', 'item'][seed % 3];
  return [
    `    result = []`,
    `    for ${v} in ${k}:`,
    `        if not ${v}.get("active"):`,
    `            continue`,
    `        ${v}["amount"] = round(${v}.get("amount", 0) * ${(1 + (seed % 7) / 100).toFixed(2)}, 2)`,
    `        result.append(${v})`,
    `    return result`,
  ];
}

const TOKEN = /("[^"]*")|\b(def|for|in|if|not|continue|return|import|from|as|class|None|True|False)\b|\b(round|get|append|len|range)\b(?=\()|\b(\d+(?:\.\d+)?)\b/g;
function colorize(line) {
  let out = ''; let last = 0; let m;
  TOKEN.lastIndex = 0;
  while ((m = TOKEN.exec(line))) {
    out += esc(line.slice(last, m.index));
    const cls = m[1] ? 's' : m[2] ? 'k' : m[3] ? 'f' : 'n';
    out += `<span class="${cls}">${esc(m[0])}</span>`;
    last = m.index + m[0].length;
  }
  return out + esc(line.slice(last));
}

function editor(lines) {
  // lines: [{ html, p?, cls? }]
  const nums = lines.map((_, i) => `<div>${i + 1}</div>`).join('');
  const body = lines.map((l) => `<div class="ln ${l.cls || ''}" ${l.p != null ? `data-p="${l.p}"` : ''}>${l.html || '&nbsp;'}</div>`).join('');
  const mm = lines.slice(0, 120).map((l) => `<i style="width:${Math.min(90, 8 + (l.html ? l.html.length / 3 : 0))}px" class="${l.cls === 'c' ? 'mc' : ''}"></i>`).join('');
  return `<div class="vs-ed" data-keep><div class="vs-gutter">${nums}</div><div class="vs-code">${body}</div></div><div class="vs-mini">${mm}</div>`;
}

function shell(tree, tabs, editorHtml, termLines, fname) {
  return `
  <div class="vs-title"><span class="dots"><i></i><i></i><i></i></span><span class="mn"><u>F</u>ile&nbsp;&nbsp;<u>E</u>dit&nbsp;&nbsp;<u>S</u>election&nbsp;&nbsp;<u>V</u>iew&nbsp;&nbsp;<u>G</u>o&nbsp;&nbsp;<u>R</u>un&nbsp;&nbsp;<u>T</u>erminal&nbsp;&nbsp;<u>H</u>elp</span><span class="ttl">ledger_sync.py - ledger-sync - editor</span><span class="wc"><i>–</i><i>▢</i><i>✕</i></span></div>
  <div class="vs-main">
    <div class="vs-act"><i class="on">▤</i><i>⌕</i><i>⑂</i><i>▷</i><i>▦</i><span class="sp"></span><i>◉</i><i>⚙</i></div>
    <div class="vs-side"><div class="hd">EXPLORER</div><div class="sec">▾ LEDGER-SYNC</div>${tree}</div>
    <div class="vs-center">
      <div class="vs-tabs">${tabs}</div>
      <div class="vs-crumb">src &gt; ${esc(fname)}</div>
      <div class="vs-edwrap">${editorHtml}</div>
      <div class="vs-term"><div class="th"><span>PROBLEMS</span><span>OUTPUT</span><span>DEBUG CONSOLE</span><span class="on">TERMINAL</span></div><pre>${termLines}</pre></div>
    </div>
  </div>
  <div class="vs-status"><span class="b">⑂ main*</span><span>⊗ 0 &nbsp;⚠ 2</span><span class="sp"></span><span>Ln 12, Col 8</span><span>Spaces: 4</span><span>UTF-8</span><span>LF</span><span>Python 3.11</span></div>`;
}

const TERM = `<span class="g">$</span> pytest -q\n..........                                         [100%]\n10 passed in 1.42s\n<span class="g">$</span> <span class="cur"></span>`;

export default {
  id: 'vscode',
  label: 'Trình soạn mã (VS Code)',
  windowTitle: () => 'ledger_sync.py - ledger-sync - editor',
  render(root, ctx) {
    const files = ctx.chapters.map((c, i) => ({ i, name: `ch${pad2(i + 1)}_${slug(short(c.title, 24))}.py` }));
    const cur = files[ctx.chapterIndex];
    const lines = [];
    const add = (html, cls, p) => lines.push({ html, cls, p });
    add(`<span class="k">import</span> logging`);
    add(`<span class="k">from</span> typing <span class="k">import</span> Any`);
    add('');
    add(`log = logging.getLogger(<span class="s">"ledger.sync"</span>)`);
    add('');
    add(`<span class="c"># ---- ${esc(ctx.chapters[ctx.chapterIndex].title)} ----</span>`, 'c');
    add('');
    ctx.paragraphs.forEach((p, pi) => {
      const noun = NOUNS[(pi + ctx.chapterIndex) % NOUNS.length];
      add(`<span class="k">def</span> <span class="f">process_${noun}_${String(pi + 1).padStart(3, '0')}</span>(records: list[dict]) -&gt; list[dict]:`);
      add(`    <span class="s">"""</span>`, 's');
      wrap(p, 76).forEach((w) => add(`    <span class="c">${esc(w)}</span>`, 'c', pi));
      add(`    <span class="s">"""</span>`, 's');
      code(pi + ctx.chapterIndex).slice(0, 4 + (pi % 3)).forEach((l) => add(colorize(l)));
      add(''); add('');
    });
    const tree = `<div class="fold">▾ src</div>` + files.map((f) => `<div class="file${f.i === ctx.chapterIndex ? ' on' : ''}" data-nav="${f.i}"><b>PY</b> ${esc(f.name)}</div>`).join('') +
      `<div class="fold">▸ tests</div><div class="file"><b>{}</b> config.json</div><div class="file"><b>MD</b> README.md</div>`;
    const tabs = [ctx.chapterIndex - 1, ctx.chapterIndex, ctx.chapterIndex + 1].filter((i) => files[i])
      .map((i) => `<div class="tab${i === ctx.chapterIndex ? ' on' : ''}" data-nav="${i}"><b>PY</b> ${esc(files[i].name)} <em>✕</em></div>`).join('');
    root.innerHTML = shell(tree, tabs, editor(lines), TERM, cur.name);
    bindNav(root, ctx);
  },
  renderPanic(root) {
    const src = [
      ['<span class="k">import</span> logging', ''], ['<span class="k">from</span> typing <span class="k">import</span> Any', ''], ['', ''],
      ['<span class="k">class</span> <span class="f">LedgerSyncService</span>:', ''],
      ['    <span class="s">"""</span><span class="c">Đồng bộ sổ cái giữa hai hệ thống.</span><span class="s">"""</span>', 'c'], ['', ''],
      ['    <span class="k">def</span> <span class="f">__init__</span>(self, client, batch_size: int = 200):', ''],
      ['        self.client = client', ''], ['        self.batch_size = batch_size', ''], ['', ''],
      ['    <span class="k">def</span> <span class="f">run</span>(self, records: list[dict]) -&gt; int:', ''],
      ['        synced = 0', ''],
      ['        <span class="k">for</span> i <span class="k">in</span> <span class="f">range</span>(0, <span class="f">len</span>(records), self.batch_size):', ''],
      ['            chunk = records[i : i + self.batch_size]', ''], ['            self.client.push(chunk)', ''], ['            synced += <span class="f">len</span>(chunk)', ''],
      ['        <span class="k">return</span> synced', ''],
    ].map(([html, cls]) => ({ html, cls }));
    const tree = `<div class="fold">▾ src</div><div class="file on"><b>PY</b> ledger_sync.py</div><div class="file"><b>PY</b> client.py</div><div class="file"><b>PY</b> models.py</div><div class="fold">▸ tests</div><div class="file"><b>{}</b> config.json</div><div class="file"><b>MD</b> README.md</div>`;
    const tabs = `<div class="tab on"><b>PY</b> ledger_sync.py <em>✕</em></div><div class="tab"><b>PY</b> client.py <em>✕</em></div>`;
    root.innerHTML = shell(tree, tabs, editor(src), TERM, 'ledger_sync.py');
  },
  highlight: highlightBy,
};

function pad2(n) { return String(n).padStart(2, '0'); }
