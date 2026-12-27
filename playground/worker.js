// Cantle playground worker.
//
// Loads `cantle_playground.wasm` and runs one source string per `run`
// message. The page keeps a single worker for normal runs and terminates it
// to implement Stop, so nothing here has to interrupt a running program.
//
// Messages in:  { type: 'run', id, source }
// Messages out: { type: 'ready', examples }
//               { type: 'result', id, result, dead }
//               { type: 'fatal', message }
//
// `result` is the JSON object `cantle_playground::to_json` produces:
//   { ok, mode, stdout, stderr, value, valueType, error, warnings, durationMs }
'use strict';

let wasm = null;
let loading = null;

// The interpreter calls these imports: a clock for `std.time.now_ms`, the
// capture hook for `print`/`println`/`eprintln`, and the two DOM bridge hooks
// used by `std.dom`/`std.web` (not available in the playground, so they report
// that no host is attached). `cantle_host_write` is the module's own export,
// so the instance is stored before any run.
const imports = {
  env: {
    cantle_host_now_ms: () => Date.now(),
    cantle_host_write: (ptr, len, stream) => wasm.exports.cantle_host_write(ptr, len, stream),
    cantle_host_web: () => 0,
    cantle_host_web_take: () => 0,
  },
};

function load() {
  if (!loading) loading = instantiate();
  return loading;
}

async function instantiate() {
  const url = new URL('cantle_playground.wasm', self.location.href);
  let instance;
  try {
    const result = await WebAssembly.instantiateStreaming(fetch(url), imports);
    instance = result.instance;
  } catch (err) {
    // Some static servers do not label `.wasm` as `application/wasm`; fall
    // back to compiling the bytes directly.
    const response = await fetch(url);
    if (!response.ok) throw new Error(`cannot load ${url.pathname}: HTTP ${response.status}`);
    const bytes = await response.arrayBuffer();
    const result = await WebAssembly.instantiate(bytes, imports);
    instance = result.instance;
  }
  wasm = instance;
  return readExamples();
}

function readExamples() {
  const ex = wasm.exports;
  const len = ex.pg_examples();
  const ptr = ex.pg_result_ptr();
  const text = new TextDecoder().decode(new Uint8Array(ex.memory.buffer, ptr, len));
  return JSON.parse(text);
}

function trapOutcome(limitHit, limitBytes) {
  const mb = Math.max(1, Math.round(limitBytes / 1048576));
  const message = limitHit
    ? `The program printed more than ${mb} MB and was stopped.`
    : 'The interpreter trapped: the program ran out of memory or of browser stack.';
  return {
    ok: false,
    mode: 'runtime',
    stdout: '',
    stderr: '',
    value: null,
    valueType: null,
    error: { kind: limitHit ? 'limit' : 'trap', message, line: null, col: null, rendered: `error: ${message}\n` },
    warnings: [],
    durationMs: 0,
  };
}

function runSource(source) {
  const ex = wasm.exports;
  const bytes = new TextEncoder().encode(source);
  const len = bytes.length;
  const ptr = ex.pg_alloc(Math.max(len, 1));
  // `pg_alloc` may grow memory, so the view is created after the call.
  new Uint8Array(ex.memory.buffer, ptr, len).set(bytes);
  let jsonLen;
  try {
    jsonLen = ex.pg_run(ptr, len);
  } catch (err) {
    // A trap leaves the instance unusable: report it and let the page
    // replace the worker. `pg_limit_hit` is a plain read of a flag, so it
    // still answers after the trap.
    let limitHit = false;
    let limitBytes = 0;
    try {
      limitHit = ex.pg_limit_hit() === 1;
      limitBytes = Number(ex.pg_output_limit());
    } catch (_) {
      /* the instance is gone; keep the generic message */
    }
    return { dead: true, result: trapOutcome(limitHit, limitBytes) };
  }
  const outPtr = ex.pg_result_ptr();
  const json = new TextDecoder().decode(new Uint8Array(ex.memory.buffer, outPtr, jsonLen));
  try {
    ex.pg_free(ptr, Math.max(len, 1));
  } catch (_) {
    /* freeing is best-effort: a new worker follows anyway */
  }
  return { dead: false, result: JSON.parse(json) };
}

self.onmessage = async (event) => {
  const msg = event.data;
  if (!msg || typeof msg !== 'object' || msg.type !== 'run') return;
  try {
    await load();
  } catch (err) {
    self.postMessage({ type: 'fatal', message: String((err && err.message) || err) });
    return;
  }
  let out;
  try {
    out = runSource(String(msg.source == null ? '' : msg.source));
  } catch (err) {
    // Should not happen, but a malformed result must not hang the page.
    self.postMessage({ type: 'fatal', message: String((err && err.message) || err) });
    return;
  }
  self.postMessage({ type: 'result', id: msg.id, result: out.result, dead: out.dead });
};

load().then(
  (examples) => self.postMessage({ type: 'ready', examples }),
  (err) => self.postMessage({ type: 'fatal', message: String((err && err.message) || err) }),
);
