// Cantle playground page.
//
// The editor is a plain <textarea> with a line-number gutter next to it; the
// interpreter lives in `worker.js` (WebAssembly). This file wires the two
// together: Run / Stop, the example picker, the console, the theme toggle and
// shareable `#code=` links.
'use strict';

const $ = (id) => document.getElementById(id);

const els = {
  code: $('code'),
  gutter: $('gutter'),
  editor: $('editor'),
  console: $('console'),
  run: $('run-btn'),
  stop: $('stop-btn'),
  example: $('example'),
  engine: $('engine-pill'),
  state: $('run-state'),
  pos: $('pos'),
  theme: $('theme-btn'),
  share: $('share-btn'),
  clear: $('clear-btn'),
};

const state = {
  examples: [],
  worker: null,
  pendingId: 0,
  running: false,
  startedAt: 0,
  timer: 0,
  errorLine: 0,
  lastRun: null,
};

// ---------------------------------------------------------------------------
// theme
// ---------------------------------------------------------------------------

function applyTheme(theme) {
  const light = theme === 'light';
  document.documentElement.dataset.theme = light ? 'light' : 'dark';
  els.theme.textContent = light ? 'Dark theme' : 'Light theme';
  els.theme.setAttribute('aria-pressed', String(light));
}

function initTheme() {
  let saved = null;
  try {
    saved = localStorage.getItem('cantle.playground.theme');
  } catch (_) {
    /* storage can be disabled; the default follows the system */
  }
  const preferred = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  applyTheme(saved || preferred);
  els.theme.addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    applyTheme(next);
    try {
      localStorage.setItem('cantle.playground.theme', next);
    } catch (_) {
      /* ignore */
    }
  });
}

// ---------------------------------------------------------------------------
// editor: gutter, Tab, auto-indent, position
// ---------------------------------------------------------------------------

function lineCount() {
  return els.code.value.split('\n').length;
}

function renderGutter() {
  const lines = lineCount();
  let html = '';
  for (let i = 1; i <= lines; i += 1) {
    html += i === state.errorLine ? `<span class="err-line">${i}</span>\n` : `${i}\n`;
  }
  els.gutter.innerHTML = html;
  els.gutter.scrollTop = els.code.scrollTop;
}

function setErrorLine(line) {
  state.errorLine = line || 0;
  renderGutter();
}

function updatePosition() {
  const before = els.code.value.slice(0, els.code.selectionStart);
  const lines = before.split('\n');
  els.pos.textContent = `Ln ${lines.length}, Col ${lines[lines.length - 1].length + 1}`;
}

function replaceSelection(text) {
  const ta = els.code;
  // `insertText` keeps the browser's undo stack; setRangeText is the fallback.
  let done = false;
  try {
    done = document.execCommand('insertText', false, text);
  } catch (_) {
    done = false;
  }
  if (!done) {
    ta.setRangeText(text, ta.selectionStart, ta.selectionEnd, 'end');
    ta.dispatchEvent(new Event('input', { bubbles: true }));
  }
}

function indentUnit() {
  return '    ';
}

function lineStart(text, pos) {
  const i = text.lastIndexOf('\n', pos - 1);
  return i + 1;
}

function currentIndent(text, pos) {
  const start = lineStart(text, pos);
  const m = /^[ \t]*/.exec(text.slice(start));
  return m ? m[0] : '';
}

function dedentSelection() {
  const ta = els.code;
  const value = ta.value;
  const selStart = ta.selectionStart;
  const selEnd = ta.selectionEnd;
  const from = lineStart(value, selStart);
  let to;
  if (selEnd > selStart) {
    const endLine = lineStart(value, selEnd);
    if (endLine === selEnd) {
      to = selEnd; // the selection stops at the start of a line: leave it out
    } else {
      const nl = value.indexOf('\n', selEnd);
      to = nl === -1 ? value.length : nl;
    }
  } else {
    const nl = value.indexOf('\n', selStart);
    to = nl === -1 ? value.length : nl;
  }
  const lines = value.slice(from, to).split('\n');
  const unit = indentUnit();
  let removedFirst = 0;
  let removedTotal = 0;
  const next = lines
    .map((line, i) => {
      let cut = 0;
      if (line.startsWith(unit)) cut = unit.length;
      else {
        const m = /^[ \t]{1,4}/.exec(line);
        cut = m ? m[0].length : 0;
      }
      if (i === 0) removedFirst = cut;
      removedTotal += cut;
      return line.slice(cut);
    })
    .join('\n');
  if (removedTotal === 0) return;
  ta.setSelectionRange(from, to);
  let done = false;
  try {
    done = document.execCommand('insertText', false, next);
  } catch (_) {
    done = false;
  }
  if (!done) {
    ta.setRangeText(next, from, to, 'preserve');
  }
  if (selEnd > selStart) {
    const a = Math.max(from, selStart - removedFirst);
    const b = Math.max(a, selEnd - removedTotal);
    ta.setSelectionRange(a, b);
  } else {
    const caret = Math.max(from, selStart - removedFirst);
    ta.setSelectionRange(caret, caret);
  }
  updatePosition();
}

function onKeyDown(event) {
  const ta = els.code;
  const mod = event.ctrlKey || event.metaKey;

  if (mod && event.key === 'Enter') {
    event.preventDefault();
    run();
    return;
  }

  if (event.key === 'Tab') {
    event.preventDefault();
    if (event.shiftKey) {
      dedentSelection();
    } else {
      replaceSelection(indentUnit());
    }
    return;
  }

  // Closing brackets get two small conveniences: a bracket that is already
  // there (left by the auto-closing Enter below) is stepped over instead of
  // doubled, and a bracket typed on an indented line first lines up with the
  // block it closes.
  if (event.key === '}' || event.key === ')' || event.key === ']') {
    const value = ta.value;
    const start = ta.selectionStart;
    if (start !== ta.selectionEnd) return;
    if (value[start] === event.key) {
      event.preventDefault();
      ta.setSelectionRange(start + 1, start + 1);
      updatePosition();
      return;
    }
    // The same bracket on one of the next lines, with nothing but blanks in
    // between: drop the blank lines and step over the bracket that is there.
    let next = start;
    while (next < value.length && (value[next] === ' ' || value[next] === '\t' || value[next] === '\n')) next += 1;
    const closerLine = lineStart(value, next);
    const closerIndent = value[next] === event.key ? (/^[ \t]*/.exec(value.slice(closerLine, next)) || [''])[0] : null;
    const here = (/^[ \t]*/.exec(value.slice(lineStart(value, start), start)) || [''])[0];
    const ownBlock = closerIndent !== null && closerIndent.length >= Math.max(0, here.length - indentUnit().length);
    if (ownBlock && value.slice(start, next).includes('\n')) {
      event.preventDefault();
      const from = lineStart(value, start);
      ta.setSelectionRange(from, next);
      replaceSelection(closerIndent);
      const caret = from + closerIndent.length + 1;
      ta.setSelectionRange(caret, caret);
      updatePosition();
      return;
    }
    const before = value.slice(lineStart(value, start), start);
    if (/^[ \t]+$/.test(before)) {
      event.preventDefault();
      const unit = indentUnit();
      const cut = before.startsWith(unit) ? unit.length : Math.min(before.length, unit.length);
      ta.setSelectionRange(start - cut, start);
      replaceSelection(event.key);
      updatePosition();
    }
    return;
  }

  if (event.key === 'Enter' && !event.shiftKey && !mod && !event.altKey) {
    const value = ta.value;
    const start = ta.selectionStart;
    const end = ta.selectionEnd;
    if (start !== end) return;
    const lineFrom = lineStart(value, start);
    const before = value.slice(lineFrom, start);
    const rest = value.slice(end);
    const unit = indentUnit();
    const indent = (/^[ \t]*/.exec(before) || [''])[0];
    const open = /[{([]\s*$/.exec(before);
    const closer = !open ? '' : open[0].trim() === '(' ? ')' : open[0].trim() === '[' ? ']' : '}';
    const nextSignificant = (/^[ \t]*\n?[ \t]*([)\]}]?)/.exec(rest) || ['', ''])[1];

    // A closing bracket right after the caret (or on the next line at the
    // same or a deeper indent) is the one this block would get; one that sits
    // further left belongs to an enclosing block.
    let closesNext = false;
    let closerAt = -1;
    let closerIndent = '';
    if (nextSignificant !== '' && (closer === '' || nextSignificant === closer)) {
      closerAt = end + rest.search(/[)\]}]/);
      const between = rest.slice(0, closerAt - end);
      if (!between.includes('\n')) {
        closesNext = true;
      } else {
        closerIndent = (/^[ \t]*/.exec(value.slice(lineStart(value, closerAt), closerAt)) || [''])[0];
        closesNext = closerIndent.length >= indent.length;
      }
    }

    if (before.trim() === '' && closerAt >= 0) {
      event.preventDefault();
      if (closesNext) {
        // Enter on an empty indented line right before its closing bracket:
        // drop the empty line and line up with the bracket.
        ta.setSelectionRange(lineFrom, closerAt);
        replaceSelection(`\n${closerIndent}`);
        const caret = lineFrom + 1 + closerIndent.length;
        ta.setSelectionRange(caret, caret);
      } else {
        // The bracket belongs to an enclosing block: close this one first.
        const out = indent.slice(0, Math.max(0, indent.length - unit.length));
        replaceSelection(`\n${out}\n${out}${closer}`);
        const caret = start + 1 + out.length;
        ta.setSelectionRange(caret, caret);
      }
      updatePosition();
      return;
    }

    if (open) {
      event.preventDefault();
      const inner = indent + unit;
      if (closesNext) {
        // The matching closer is already there: put the new line in between
        // and line the existing closer up with this block.
        ta.setSelectionRange(start, closerAt);
        replaceSelection(`\n${inner}\n${indent}`);
      } else if (rest.trim() === '') {
        // Nothing follows: add the matching closing line too.
        replaceSelection(`\n${inner}\n${indent}${closer}`);
      } else {
        replaceSelection(`\n${inner}`);
      }
      const caret = start + 1 + inner.length;
      ta.setSelectionRange(caret, caret);
      updatePosition();
      return;
    }

    if (indent) {
      event.preventDefault();
      replaceSelection(`\n${indent}`);
      updatePosition();
    }
  }
}

function syncScroll() {
  els.gutter.scrollTop = els.code.scrollTop;
}

// ---------------------------------------------------------------------------
// share links: #code=<base64url(utf8)> or #example=<id>
// ---------------------------------------------------------------------------

function encodeSource(text) {
  const bytes = new TextEncoder().encode(text);
  let bin = '';
  for (let i = 0; i < bytes.length; i += 1) bin += String.fromCharCode(bytes[i]);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function decodeSource(b64) {
  const norm = b64.replace(/-/g, '+').replace(/_/g, '/');
  const padded = norm + '='.repeat((4 - (norm.length % 4)) % 4);
  const bin = atob(padded);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
  return new TextDecoder().decode(bytes);
}

function readHash() {
  const hash = location.hash.replace(/^#/, '');
  if (!hash) return null;
  const params = new URLSearchParams(hash);
  if (params.has('code')) {
    try {
      return { code: decodeSource(params.get('code')) };
    } catch (_) {
      return null;
    }
  }
  if (params.has('example')) return { example: params.get('example') };
  return null;
}

function writeHash() {
  const code = encodeSource(els.code.value);
  const hash = `#code=${code}`;
  if (location.hash === hash) return;
  try {
    history.replaceState(null, '', hash);
  } catch (_) {
    location.hash = hash;
  }
}

// ---------------------------------------------------------------------------
// examples
// ---------------------------------------------------------------------------

function setSource(text, select) {
  els.code.value = text;
  setErrorLine(0);
  renderGutter();
  updatePosition();
  if (select) {
    els.code.focus();
    els.code.setSelectionRange(0, 0);
    els.code.scrollTop = 0;
  }
}

function loadExample(id, select) {
  const ex = state.examples.find((e) => e.id === id) || state.examples[0];
  if (!ex) return;
  els.example.value = ex.id;
  setSource(ex.source, select);
  $('example-blurb').textContent = ex.blurb;
  $('example-kind').textContent = ex.kind;
  writeHash();
}

function markCustom() {
  els.example.value = '';
  $('example-kind').textContent = 'custom';
  $('example-blurb').textContent = 'Your own code. A fragment, a `fn main` program and a file of test blocks all run the same way.';
}

function populateExamples() {
  els.example.innerHTML = '';
  // Hidden placeholder shown while the editor holds code that matches no example.
  const custom = document.createElement('option');
  custom.value = '';
  custom.textContent = 'Custom';
  custom.hidden = true;
  els.example.append(custom);
  for (const ex of state.examples) {
    const opt = document.createElement('option');
    opt.value = ex.id;
    opt.textContent = ex.title;
    els.example.append(opt);
  }
}

// ---------------------------------------------------------------------------
// worker and runs
// ---------------------------------------------------------------------------

function enginePill(text, cls) {
  els.engine.textContent = text;
  els.engine.className = `pill ${cls || ''}`.trim();
}

function setRunning(running) {
  state.running = running;
  els.run.disabled = running;
  els.stop.disabled = !running;
  els.run.classList.toggle('busy', running);
  clearInterval(state.timer);
  if (running) {
    state.startedAt = performance.now();
    els.state.textContent = 'running · 0.0 s';
    els.state.className = 'pill accent';
    state.timer = setInterval(() => {
      const s = (performance.now() - state.startedAt) / 1000;
      els.state.textContent = `running · ${s.toFixed(1)} s`;
    }, 100);
  } else {
    clearInterval(state.timer);
  }
}

function ensureWorker() {
  if (state.worker) return state.worker;
  const worker = new Worker('worker.js');
  worker.onmessage = onWorkerMessage;
  worker.onerror = (event) => {
    event.preventDefault();
    dropWorker();
    if (state.running) {
      setRunning(false);
      els.state.textContent = 'worker failed';
      els.state.className = 'pill bad';
      showNotice('The interpreter worker failed to start.', String(event.message || ''));
    }
  };
  state.worker = worker;
  enginePill('wasm loading…', '');
  return worker;
}

function dropWorker() {
  if (state.worker) {
    state.worker.terminate();
    state.worker = null;
  }
}

function onWorkerMessage(event) {
  const msg = event.data;
  if (!msg || typeof msg !== 'object') return;
  if (msg.type === 'ready') {
    if (!state.examples.length) {
      state.examples = msg.examples;
      populateExamples();
      const wanted = readHash();
      if (wanted && wanted.code != null) {
        setSource(wanted.code, false);
        markCustom();
        $('example-blurb').textContent = 'Loaded from the link you opened. The code is in the URL fragment and never leaves your browser.';
      } else {
        const id = wanted && wanted.example && state.examples.some((e) => e.id === wanted.example) ? wanted.example : state.examples[0].id;
        loadExample(id, false);
      }
    }
    enginePill('wasm ready', 'ok');
    return;
  }
  if (msg.type === 'result') {
    if (msg.id !== state.pendingId || !state.running) return;
    const seconds = (performance.now() - state.startedAt) / 1000;
    setRunning(false);
    if (msg.dead) dropWorker();
    showResult(msg.result, seconds);
    return;
  }
  if (msg.type === 'fatal') {
    setRunning(false);
    dropWorker();
    enginePill('wasm failed', 'bad');
    els.state.textContent = 'failed';
    els.state.className = 'pill bad';
    showNotice('The playground could not start the interpreter.', msg.message);
  }
}

function run() {
  if (state.running) return;
  writeHash();
  setRunning(true);
  els.state.textContent = 'running · 0.0 s';
  state.pendingId += 1;
  try {
    ensureWorker().postMessage({ type: 'run', id: state.pendingId, source: els.code.value });
  } catch (err) {
    setRunning(false);
    showNotice('The interpreter worker could not be created.', String((err && err.message) || err));
  }
}

function stop() {
  if (!state.running) return;
  const seconds = (performance.now() - state.startedAt) / 1000;
  setRunning(false);
  dropWorker();
  state.pendingId += 1;
  els.state.textContent = 'stopped';
  els.state.className = 'pill warn';
  els.console.replaceChildren();
  const box = document.createElement('div');
  box.className = 'notice warn';
  const title = document.createElement('strong');
  title.textContent = `Stopped after ${seconds.toFixed(1)} s`;
  const body = document.createElement('p');
  body.textContent = 'The worker running the program was terminated. Press Run to start again.';
  box.append(title, body);
  els.console.append(box);
  setErrorLine(0);
}

// ---------------------------------------------------------------------------
// console rendering
// ---------------------------------------------------------------------------

function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
}

function formatMs(ms) {
  if (!(ms >= 0)) return '';
  if (ms < 1) return `${ms.toFixed(2)} ms`;
  if (ms < 100) return `${ms.toFixed(1)} ms`;
  return `${Math.round(ms)} ms`;
}

function modeLabel(mode) {
  if (mode === 'fragment') return 'fragment · value of the last expression';
  if (mode === 'tests') return 'test file';
  return 'program · fn main';
}

function showNotice(title, detail) {
  els.console.replaceChildren();
  const box = el('div', 'notice bad');
  box.append(el('strong', null, title));
  if (detail) box.append(el('p', null, detail));
  els.console.append(box);
  els.state.textContent = 'failed';
  els.state.className = 'pill bad';
}

function showResult(r, seconds) {
  state.lastRun = r;
  els.console.replaceChildren();
  els.state.textContent = r.ok ? 'ok' : 'failed';
  els.state.className = `pill ${r.ok ? 'ok' : 'bad'}`;

  const head = el('div', 'run-head');
  head.append(el('span', `badge ${r.ok ? 'ok' : 'bad'}`, r.ok ? 'ok' : 'failed'));
  head.append(el('span', 'meta', `${modeLabel(r.mode)} · ${formatMs(r.durationMs)}`));
  if (!r.ok && r.error && r.error.line) {
    head.append(el('span', 'loc', `line ${r.error.line}, column ${r.error.col || 1}`));
  }
  els.console.append(head);

  if (r.stdout) {
    const block = el('div', 'block');
    block.append(el('div', 'block-title', 'stdout'));
    block.append(el('pre', 'stream', r.stdout));
    els.console.append(block);
  }
  if (r.value != null) {
    const block = el('div', 'block value-block');
    block.append(el('div', 'block-title', 'result'));
    const line = el('div', 'value');
    line.append(el('span', 'arrow', '⇒'));
    line.append(el('span', 'val', r.value));
    if (r.valueType) line.append(el('span', 'type', `: ${r.valueType}`));
    block.append(line);
    els.console.append(block);
  }
  if (r.stderr) {
    const block = el('div', 'block');
    block.append(el('div', 'block-title', 'stderr'));
    block.append(el('pre', 'stream stderr', r.stderr));
    els.console.append(block);
  }
  if (r.error) {
    const block = el('div', 'block error-block');
    block.append(el('div', 'block-title', r.error.kind === 'panic' ? 'panic' : r.error.kind === 'syntax' ? 'syntax error' : 'error'));
    block.append(el('pre', 'diag', r.error.rendered || r.error.message));
    els.console.append(block);
  }
  if (r.warnings && r.warnings.length) {
    const block = el('div', 'block warn-block');
    block.append(el('div', 'block-title', 'warnings'));
    for (const w of r.warnings) block.append(el('pre', 'diag warn', w));
    els.console.append(block);
  }
  if (!r.stdout && r.value == null && !r.stderr && !r.error && !(r.warnings && r.warnings.length)) {
    els.console.append(el('div', 'empty', r.mode === 'tests' ? 'No tests ran.' : 'The program finished without printing anything.'));
  }
  els.console.append(el('div', 'wall', `${seconds.toFixed(2)} s round trip · ${formatMs(r.durationMs)} inside the interpreter`));

  setErrorLine(r.error && r.error.line ? r.error.line : 0);
}

// ---------------------------------------------------------------------------
// share
// ---------------------------------------------------------------------------

async function copyLink() {
  writeHash();
  const url = location.href;
  let copied = false;
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(url);
      copied = true;
    }
  } catch (_) {
    copied = false;
  }
  if (!copied) {
    const helper = document.createElement('textarea');
    helper.value = url;
    helper.setAttribute('readonly', '');
    helper.style.position = 'fixed';
    helper.style.opacity = '0';
    document.body.append(helper);
    helper.select();
    try {
      copied = document.execCommand('copy');
    } catch (_) {
      copied = false;
    }
    helper.remove();
  }
  const label = els.share.textContent;
  els.share.textContent = copied ? 'Link copied' : 'Copy failed';
  els.share.classList.toggle('done', copied);
  setTimeout(() => {
    els.share.textContent = label === 'Link copied' || label === 'Copy failed' ? 'Copy link' : label;
    els.share.classList.remove('done');
  }, 1600);
}

// ---------------------------------------------------------------------------
// wiring
// ---------------------------------------------------------------------------

function init() {
  initTheme();
  els.code.addEventListener('input', () => {
    // Once the buffer no longer matches the picked example, the picker shows
    // the placeholder again instead of naming a program that is not there.
    if (els.example.value) {
      const ex = state.examples.find((e) => e.id === els.example.value);
      if (!ex || ex.source !== els.code.value) markCustom();
    }
    renderGutter();
    updatePosition();
  });
  els.code.addEventListener('scroll', syncScroll);
  els.code.addEventListener('keydown', onKeyDown);
  els.code.addEventListener('keyup', updatePosition);
  els.code.addEventListener('click', updatePosition);
  document.addEventListener('selectionchange', () => {
    if (document.activeElement === els.code) updatePosition();
  });
  els.run.addEventListener('click', run);
  els.stop.addEventListener('click', stop);
  els.share.addEventListener('click', copyLink);
  els.clear.addEventListener('click', () => {
    setSource('', true);
    markCustom();
    $('example-blurb').textContent = 'A fresh buffer. Type a fragment such as `1 + 2`, or a `fn main` program.';
    writeHash();
  });
  els.example.addEventListener('change', () => loadExample(els.example.value, false));

  renderGutter();
  updatePosition();
  setSource('// Loading the interpreter…', false);
  ensureWorker();
  window.addEventListener('hashchange', () => {
    const wanted = readHash();
    if (wanted && wanted.code != null) {
      setSource(wanted.code, false);
      markCustom();
    } else if (wanted && wanted.example) loadExample(wanted.example, false);
  });
}

// Small hook for automated checks (the live UI page exposes a similar one).
window.cantlePlayground = {
  get state() {
    return {
      running: state.running,
      examples: state.examples.map((e) => e.id),
      source: els.code.value,
      lastRun: state.lastRun,
      errorLine: state.errorLine,
      theme: document.documentElement.dataset.theme,
      workerAlive: !!state.worker,
    };
  },
  run,
  stop,
  setSource: (text) => setSource(text, false),
};

init();
