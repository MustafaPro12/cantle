// Cantle web runtime host.
//
// This file is embedded into every page produced by `cantle build --target
// web`. It plays two roles:
//
//   * host — it implements the wasm imports the interpreter calls
//     (cantle_host_web, cantle_host_web_take, cantle_host_write,
//     cantle_host_now_ms): DOM access, events, timers, fetch, storage and the
//     page output areas;
//   * pump — browser events and timer callbacks are queued and delivered to
//     the interpreter one batch per animation frame, so Cantle code always
//     runs in a single, predictable place and never re-enters itself.
//
// Element handles are plain integers shared with Cantle: 0 means "no
// element", -1 is the window and -2 is the document. The host keeps the
// mapping between handles and DOM nodes.
(function () {
  "use strict";

  const DOC_HANDLE = -2;
  const WIN_HANDLE = -1;
  const HOST_ERR = -2147483648;
  const MAX_OUTPUT = 256 * 1024;
  const MAX_LOGS = 200;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder("utf-8");

  const state = {
    exports: null,
    queue: [],
    pumpScheduled: false,
    failed: false,
    output: "",
    logs: [],
    errors: [],
    devtoolsVisible: false
  };

  // ---------------------------------------------------------------------
  // Base64 and byte helpers
  // ---------------------------------------------------------------------

  function b64ToBytes(b64) {
    const clean = b64.replace(/\s+/g, "");
    const bin = window.atob(clean);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes;
  }

  // Small growable little-endian byte writer for wasm calls.
  function ByteWriter() {
    this.buf = new Uint8Array(64);
    this.len = 0;
  }
  ByteWriter.prototype.ensure = function (n) {
    if (this.len + n <= this.buf.length) return;
    let cap = this.buf.length * 2;
    while (cap < this.len + n) cap *= 2;
    const next = new Uint8Array(cap);
    next.set(this.buf.subarray(0, this.len));
    this.buf = next;
  };
  ByteWriter.prototype.u8 = function (v) {
    this.ensure(1);
    this.buf[this.len++] = v & 0xff;
  };
  ByteWriter.prototype.u32 = function (v) {
    this.ensure(4);
    new DataView(this.buf.buffer, this.len, 4).setUint32(0, v >>> 0, true);
    this.len += 4;
  };
  ByteWriter.prototype.i64 = function (v) {
    this.ensure(8);
    new DataView(this.buf.buffer, this.len, 8).setBigInt64(0, BigInt(Math.trunc(v)), true);
    this.len += 8;
  };
  ByteWriter.prototype.int = function (v) {
    this.u8(0);
    this.i64(v);
  };
  ByteWriter.prototype.str = function (s) {
    const bytes = encoder.encode(String(s));
    this.u8(1);
    this.u32(bytes.length);
    this.ensure(bytes.length);
    this.buf.set(bytes, this.len);
    this.len += bytes.length;
  };
  ByteWriter.prototype.bytes = function () {
    return this.buf.subarray(0, this.len);
  };

  // ---------------------------------------------------------------------
  // Output: #cantle-console, the devtools panel and the error overlay
  // ---------------------------------------------------------------------

  let pendingOutput = "";
  const consoleNodes = new WeakMap();

  function writeOutput(text) {
    if (text) {
      state.output += text;
      if (state.output.length > MAX_OUTPUT) {
        state.output = state.output.slice(state.output.length - MAX_OUTPUT);
      }
      appendToDevtools(text);
    }
    const el = document.getElementById("cantle-console");
    if (!el) {
      if (text) {
        pendingOutput += text;
        if (pendingOutput.length > MAX_OUTPUT) {
          pendingOutput = pendingOutput.slice(pendingOutput.length - MAX_OUTPUT);
        }
      }
      return;
    }
    const chunk = pendingOutput + text;
    pendingOutput = "";
    if (!chunk) return;
    let node = consoleNodes.get(el);
    if (!node || node.parentNode !== el) {
      node = document.createTextNode("");
      el.appendChild(node);
      consoleNodes.set(el, node);
    }
    node.appendData(chunk);
  }

  function flushPendingOutput() {
    if (!pendingOutput) return;
    const el = document.getElementById("cantle-console");
    if (el) writeOutput("");
  }

  function appendToDevtools(text) {
    const pre = document.getElementById("cantle-devtools-text");
    if (!pre) return;
    let next = pre.textContent + text;
    if (next.length > MAX_OUTPUT) next = next.slice(next.length - MAX_OUTPUT);
    pre.textContent = next;
    pre.scrollTop = pre.scrollHeight;
  }

  function ensureDevtools() {
    if (document.getElementById("cantle-devtools")) return;
    const panel = document.createElement("div");
    panel.id = "cantle-devtools";
    panel.hidden = !state.devtoolsVisible;
    const bar = document.createElement("div");
    bar.className = "cantle-devtools-bar";
    const label = document.createElement("span");
    label.textContent = "Cantle console";
    const spacer = document.createElement("span");
    spacer.className = "cantle-devtools-spacer";
    const clear = document.createElement("button");
    clear.type = "button";
    clear.textContent = "Clear";
    clear.addEventListener("click", function () {
      state.output = "";
      pendingOutput = "";
      const pre = document.getElementById("cantle-devtools-text");
      if (pre) pre.textContent = "";
      const el = document.getElementById("cantle-console");
      if (el) {
        const node = consoleNodes.get(el);
        if (node && node.parentNode === el) node.data = "";
      }
    });
    const hide = document.createElement("button");
    hide.type = "button";
    hide.textContent = "Hide";
    hide.addEventListener("click", function () {
      setDevtools(false);
    });
    bar.appendChild(label);
    bar.appendChild(spacer);
    bar.appendChild(clear);
    bar.appendChild(hide);
    const pre = document.createElement("pre");
    pre.id = "cantle-devtools-text";
    pre.textContent = state.output;
    panel.appendChild(bar);
    panel.appendChild(pre);
    document.body.appendChild(panel);
    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.id = "cantle-devtools-toggle";
    toggle.textContent = "Cantle console";
    toggle.hidden = state.devtoolsVisible;
    toggle.addEventListener("click", function () {
      setDevtools(true);
    });
    document.body.appendChild(toggle);
  }

  function setDevtools(visible) {
    ensureDevtools();
    state.devtoolsVisible = visible;
    const panel = document.getElementById("cantle-devtools");
    const toggle = document.getElementById("cantle-devtools-toggle");
    if (panel) panel.hidden = !visible;
    if (toggle) toggle.hidden = visible;
  }

  function showError(text, title) {
    const message = String(text == null ? "" : text);
    state.errors.push(message);
    state.failed = true;
    console.error("[cantle] " + message);
    appendToDevtools("\n[error] " + message + "\n");
    let overlay = document.getElementById("cantle-error");
    if (!overlay) {
      overlay = document.createElement("div");
      overlay.id = "cantle-error";
      overlay.setAttribute("role", "alert");
      const bar = document.createElement("div");
      bar.className = "cantle-error-bar";
      const label = document.createElement("span");
      label.id = "cantle-error-title";
      const close = document.createElement("button");
      close.type = "button";
      close.textContent = "Dismiss";
      close.addEventListener("click", function () {
        overlay.remove();
      });
      bar.appendChild(label);
      bar.appendChild(close);
      const pre = document.createElement("pre");
      pre.id = "cantle-error-text";
      overlay.appendChild(bar);
      overlay.appendChild(pre);
      document.body.appendChild(overlay);
    }
    const label = document.getElementById("cantle-error-title");
    if (label) label.textContent = title || "Cantle failed to run";
    const pre = document.getElementById("cantle-error-text");
    if (pre) pre.textContent = message;
  }

  // ---------------------------------------------------------------------
  // Element handles
  // ---------------------------------------------------------------------

  let nextHandle = 1;
  const handleToNode = new Map();
  const nodeToHandle = new WeakMap();

  function nodeOf(handle) {
    if (handle === DOC_HANDLE) return document;
    if (handle === WIN_HANDLE) return window;
    return handleToNode.get(handle) || null;
  }

  function targetOf(handle) {
    const node = nodeOf(handle);
    if (node && typeof node.nodeType === "number") return node;
    return null;
  }

  function handleOf(node) {
    if (!node) return 0;
    if (node === window) return WIN_HANDLE;
    if (node === document) return DOC_HANDLE;
    let h = nodeToHandle.get(node);
    if (!h) {
      h = nextHandle++;
      nodeToHandle.set(node, h);
      handleToNode.set(h, node);
    }
    return h;
  }

  // ---------------------------------------------------------------------
  // Event queue and the animation-frame pump
  // ---------------------------------------------------------------------

  const listeners = new Map();
  const timers = new Map();
  let nextTimerId = 1;
  const fetches = new Map();
  let nextFetchId = 1;

  function enqueue(ev) {
    if (state.failed) return;
    state.queue.push(ev);
    schedulePump();
  }

  function schedulePump() {
    if (state.pumpScheduled) return;
    state.pumpScheduled = true;
    const raf = window.requestAnimationFrame || function (cb) {
      return window.setTimeout(cb, 16);
    };
    raf(pump);
  }

  function pump() {
    state.pumpScheduled = false;
    if (state.failed) {
      state.queue.length = 0;
      return;
    }
    const batch = state.queue.splice(0, state.queue.length);
    for (let i = 0; i < batch.length; i++) {
      if (state.failed) {
        state.queue.length = 0;
        return;
      }
      deliver(batch[i]);
    }
    flushPendingOutput();
  }

  function eventPayload(ev) {
    const w = new ByteWriter();
    w.u32(ev.handler);
    w.u32(4);
    w.str(ev.kind || "");
    w.int(ev.target || 0);
    w.str(ev.key || "");
    w.str(ev.value || "");
    return w.bytes();
  }

  function deliver(ev) {
    const exports = state.exports;
    if (!exports) return;
    const payload = eventPayload(ev);
    const ptr = exports.wb_alloc(payload.length);
    new Uint8Array(exports.memory.buffer, ptr, payload.length).set(payload);
    const rc = exports.wb_dispatch(ptr, payload.length);
    exports.wb_free(ptr, payload.length);
    if (rc !== 0) {
      showError(takePending() || "an event handler failed", "Cantle runtime error");
    }
  }

  function listenerKey(handle, event, handlerId) {
    return handle + "|" + event + "|" + handlerId;
  }

  function listen(node, handle, event, handlerId) {
    const key = listenerKey(handle, event, handlerId);
    if (listeners.has(key)) return;
    const fn = function (ev) {
      let value = "";
      const t = ev && ev.target;
      if (t && typeof t === "object" && "value" in t && t.value != null) {
        value = String(t.value);
      }
      enqueue({
        handler: handlerId,
        kind: (ev && ev.type) || event,
        target: handleOf(t),
        key: (ev && ev.key) || "",
        value: value
      });
    };
    node.addEventListener(event, fn);
    listeners.set(key, { node: node, event: event, fn: fn });
  }

  function unlisten(node, handle, event, handlerId) {
    const key = listenerKey(handle, event, handlerId);
    const rec = listeners.get(key);
    if (!rec) return;
    rec.node.removeEventListener(rec.event, rec.fn);
    listeners.delete(key);
  }

  // ---------------------------------------------------------------------
  // Storage helpers (localStorage can throw in private or sandboxed pages)
  // ---------------------------------------------------------------------

  function storageGet(key) {
    try {
      const value = window.localStorage.getItem(key);
      return value == null ? "" : value;
    } catch (e) {
      return "";
    }
  }
  function storageSet(key, value) {
    try {
      window.localStorage.setItem(key, value);
    } catch (e) {
      console.warn("[cantle] localStorage is not available: " + e);
    }
  }
  function storageRemove(key) {
    try {
      window.localStorage.removeItem(key);
    } catch (e) {
      console.warn("[cantle] localStorage is not available: " + e);
    }
  }
  function storageClear() {
    try {
      window.localStorage.clear();
    } catch (e) {
      console.warn("[cantle] localStorage is not available: " + e);
    }
  }

  // ---------------------------------------------------------------------
  // Host imports called by the interpreter
  // ---------------------------------------------------------------------

  let pendingBytes = null;

  function setPending(text) {
    pendingBytes = encoder.encode(String(text));
    return pendingBytes.length;
  }

  function failHost(e) {
    const message = e && e.message ? e.message : String(e);
    pendingBytes = encoder.encode(message);
    return HOST_ERR;
  }

  function readArgs(ptr, len) {
    if (!len || len < 4) return [];
    const buf = new Uint8Array(state.exports.memory.buffer, ptr, len);
    const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
    const argc = dv.getUint32(0, true);
    let p = 4;
    const args = new Array(argc);
    for (let i = 0; i < argc; i++) {
      const tag = dv.getUint8(p);
      p += 1;
      if (tag === 0) {
        args[i] = Number(dv.getBigInt64(p, true));
        p += 8;
      } else if (tag === 1) {
        const n = dv.getUint32(p, true);
        p += 4;
        args[i] = decoder.decode(new Uint8Array(buf.buffer, buf.byteOffset + p, n));
        p += n;
      } else if (tag === 2) {
        args[i] = dv.getUint8(p) !== 0;
        p += 1;
      } else {
        throw new Error("unknown host argument tag " + tag);
      }
    }
    return args;
  }

  function cantleHostNowMs() {
    return Date.now();
  }

  function cantleHostWrite(ptr, len, stream) {
    if (!ptr || !len) return;
    try {
      const bytes = new Uint8Array(state.exports.memory.buffer, ptr, len);
      writeOutput(decoder.decode(bytes));
    } catch (e) {
      console.error("[cantle] output failed: " + e);
    }
  }

  function cantleHostWeb(op, ptr, len) {
    try {
      const args = readArgs(ptr, len);
      return perform(op, args);
    } catch (e) {
      return failHost(e);
    }
  }

  function cantleHostWebTake(ptr, len) {
    if (!pendingBytes) return 0;
    const n = Math.min(len, pendingBytes.length);
    if (n > 0 && ptr) {
      new Uint8Array(state.exports.memory.buffer, ptr, n).set(pendingBytes.subarray(0, n));
    }
    pendingBytes = null;
    return n;
  }

  // Performs one host operation. `op` numbers match the constants in
  // compiler/crates/cantle-interp/src/web.rs.
  function perform(op, a) {
    switch (op) {
      // ----- DOM -------------------------------------------------------
      case 1: {
        const root = nodeOf(a[0]);
        if (!root || typeof root.querySelector !== "function") return 0;
        const found = root.querySelector(a[1]);
        return found ? handleOf(found) : 0;
      }
      case 2: {
        const el = document.getElementById(a[0]);
        return el ? handleOf(el) : 0;
      }
      case 3:
        return handleOf(document.createElement(a[0]));
      case 4:
        return handleOf(document.createTextNode(a[0]));
      case 5: {
        const parent = targetOf(a[0]);
        const child = targetOf(a[1]);
        if (parent && child) parent.appendChild(child);
        return 0;
      }
      case 6: {
        const el = targetOf(a[0]);
        if (el && el.parentNode) el.parentNode.removeChild(el);
        return 0;
      }
      case 7: {
        const el = targetOf(a[0]);
        if (el) {
          while (el.firstChild) el.removeChild(el.firstChild);
        }
        return 0;
      }
      case 8: {
        const el = targetOf(a[0]);
        if (el) el.textContent = a[1];
        return 0;
      }
      case 9: {
        const el = targetOf(a[0]);
        return setPending(el ? (el.textContent || "") : "");
      }
      case 10: {
        const el = targetOf(a[0]);
        if (el) el.innerHTML = a[1];
        return 0;
      }
      case 11: {
        const el = targetOf(a[0]);
        return setPending(el ? el.innerHTML : "");
      }
      case 12: {
        const el = targetOf(a[0]);
        if (el) el.setAttribute(a[1], a[2]);
        return 0;
      }
      case 13: {
        const el = targetOf(a[0]);
        if (!el) return setPending("");
        const v = el.getAttribute(a[1]);
        return setPending(v == null ? "" : v);
      }
      case 14: {
        const el = targetOf(a[0]);
        if (el) el.removeAttribute(a[1]);
        return 0;
      }
      case 15: {
        const el = targetOf(a[0]);
        if (el) el.classList.add(a[1]);
        return 0;
      }
      case 16: {
        const el = targetOf(a[0]);
        if (el) el.classList.remove(a[1]);
        return 0;
      }
      case 17: {
        const el = targetOf(a[0]);
        if (!el) return 0;
        return el.classList.toggle(a[1]) ? 1 : 0;
      }
      case 18: {
        const el = targetOf(a[0]);
        if (el) el.style.cssText = a[1];
        return 0;
      }
      case 19: {
        const el = targetOf(a[0]);
        if (el) el.style.setProperty(a[1], a[2]);
        return 0;
      }
      case 20: {
        const el = targetOf(a[0]);
        if (el) listen(el, a[0], a[1], a[2]);
        return 0;
      }
      case 21: {
        const el = targetOf(a[0]);
        if (el) unlisten(el, a[0], a[1], a[2]);
        return 0;
      }
      case 22: {
        const el = targetOf(a[0]);
        if (el && "value" in el && el.value != null) return setPending(String(el.value));
        return setPending("");
      }
      case 23: {
        const el = targetOf(a[0]);
        if (el && "value" in el) el.value = a[1];
        return 0;
      }
      case 24: {
        const el = targetOf(a[0]);
        return el && el.checked ? 1 : 0;
      }
      case 25: {
        const el = targetOf(a[0]);
        if (el && "checked" in el) el.checked = !!a[1];
        return 0;
      }
      case 26: {
        const el = targetOf(a[0]);
        if (el && typeof el.focus === "function") el.focus();
        return 0;
      }
      case 27:
        return handleOf(document.body);
      case 28: {
        listen(window, WIN_HANDLE, a[0], a[1]);
        return 0;
      }
      case 29: {
        unlisten(window, WIN_HANDLE, a[0], a[1]);
        return 0;
      }

      // ----- Web platform ---------------------------------------------
      case 50: {
        window.alert(a[0]);
        return 0;
      }
      case 51:
        return window.confirm(a[0]) ? 1 : 0;
      case 52: {
        const level = a[0];
        const text = a[1];
        if (level === 1) console.warn(text);
        else if (level === 2) console.error(text);
        else console.log(text);
        state.logs.push({ level: level, text: text });
        if (state.logs.length > MAX_LOGS) state.logs.shift();
        appendToDevtools(text + "\n");
        return 0;
      }
      case 53: {
        const handlerId = a[0];
        const delay = Math.max(0, Math.trunc(a[1]));
        const repeat = !!a[2];
        const id = nextTimerId++;
        const fire = function () {
          if (!repeat) timers.delete(id);
          enqueue({ handler: handlerId, kind: "timer", target: 0, key: "", value: "" });
        };
        const real = repeat ? window.setInterval(fire, delay) : window.setTimeout(fire, delay);
        timers.set(id, { real: real, repeat: repeat });
        return id;
      }
      case 54: {
        const rec = timers.get(a[0]);
        if (rec) {
          if (rec.repeat) window.clearInterval(rec.real);
          else window.clearTimeout(rec.real);
          timers.delete(a[0]);
        }
        return 0;
      }
      case 55: {
        const url = a[0];
        const method = String(a[1] || "GET").toUpperCase();
        const body = a[2] || "";
        const contentType = a[3] || "";
        const id = nextFetchId++;
        const entry = { state: 0, status: 0, ok: false, body: "", url: url, error: "" };
        fetches.set(id, entry);
        if (typeof window.fetch !== "function") {
          entry.state = -1;
          entry.error = "fetch is not available in this browser";
          return id;
        }
        const init = { method: method };
        if (body !== "" && method !== "GET" && method !== "HEAD") {
          init.body = body;
          if (contentType) init.headers = { "Content-Type": contentType };
        }
        window.fetch(url, init).then(function (res) {
          return res.text().then(function (text) {
            entry.status = res.status;
            entry.ok = !!res.ok;
            entry.body = text;
            entry.url = res.url || url;
            entry.state = 1;
          });
        }).catch(function (e) {
          entry.state = -1;
          entry.error = e && e.message ? String(e.message) : String(e);
        });
        return id;
      }
      case 56: {
        const f = fetches.get(a[0]);
        return f ? f.state : -1;
      }
      case 57: {
        const f = fetches.get(a[0]);
        return f ? f.status : 0;
      }
      case 58: {
        const f = fetches.get(a[0]);
        return setPending(f ? f.body : "");
      }
      case 59: {
        const f = fetches.get(a[0]);
        return setPending(f ? f.url : "");
      }
      case 60: {
        const f = fetches.get(a[0]);
        if (!f) return setPending("unknown fetch handle");
        if (f.state < 0) return setPending(f.error || "request failed");
        return setPending("");
      }
      case 61:
        return setPending(storageGet(a[0]));
      case 62:
        storageSet(a[0], a[1]);
        return 0;
      case 63:
        storageRemove(a[0]);
        return 0;
      case 64:
        storageClear();
        return 0;
      case 65:
        return setPending(window.location.hash || "");
      case 66:
        window.location.hash = a[0];
        return 0;
      case 67:
        window.history.pushState(null, "", a[0]);
        return 0;
      case 68:
        window.history.replaceState(null, "", a[0]);
        return 0;
      case 69:
        document.title = a[0];
        return 0;
      default:
        throw new Error("unknown host operation " + op);
    }
  }

  // ---------------------------------------------------------------------
  // Boot
  // ---------------------------------------------------------------------

  function takePending() {
    const exports = state.exports;
    const len = exports.wb_pending_len();
    if (!len) return "";
    const ptr = exports.wb_alloc(len);
    const got = exports.wb_pending_take(ptr, len);
    const text = decoder.decode(new Uint8Array(exports.memory.buffer, ptr, got));
    exports.wb_free(ptr, len);
    return text;
  }

  function startProgram(bundleBytes) {
    const exports = state.exports;
    const ptr = exports.wb_alloc(bundleBytes.length);
    new Uint8Array(exports.memory.buffer, ptr, bundleBytes.length).set(bundleBytes);
    const rc = exports.wb_start(ptr, bundleBytes.length);
    exports.wb_free(ptr, bundleBytes.length);
    return rc;
  }

  async function boot() {
    try {
      let debug = false;
      try {
        debug = new URLSearchParams(window.location.search).has("debug");
      } catch (e) {
        debug = false;
      }
      if (debug) {
        state.devtoolsVisible = true;
        ensureDevtools();
      }
      const wasmEl = document.getElementById("cantle-wasm");
      const bundleEl = document.getElementById("cantle-bundle");
      if (!wasmEl || !bundleEl) throw new Error("the page is missing its Cantle payload");
      const wasmBytes = b64ToBytes(wasmEl.textContent);
      const bundleBytes = b64ToBytes(bundleEl.textContent);
      const imports = {
        env: {
          cantle_host_now_ms: cantleHostNowMs,
          cantle_host_write: cantleHostWrite,
          cantle_host_web: cantleHostWeb,
          cantle_host_web_take: cantleHostWebTake
        }
      };
      const result = await WebAssembly.instantiate(wasmBytes, imports);
      const instance = result.instance || result;
      state.exports = instance.exports;
      if (typeof state.exports.wb_api_version !== "function" || state.exports.wb_api_version() !== 1) {
        throw new Error("unsupported Cantle web runtime module (expected ABI version 1)");
      }
      const rc = startProgram(bundleBytes);
      flushPendingOutput();
      if (rc !== 0) {
        showError(takePending() || "the program failed to start", "Cantle failed to run");
      }
    } catch (e) {
      const message = e && e.message ? e.message : String(e);
      showError(message, "Cantle failed to run");
    }
  }

  window.cantleWeb = {
    output: function () {
      return state.output;
    },
    logs: function () {
      return state.logs.slice();
    },
    errors: function () {
      return state.errors.slice();
    },
    showDevtools: function () {
      setDevtools(true);
    },
    hideDevtools: function () {
      setDevtools(false);
    },
    reload: function () {
      window.location.reload();
    }
  };

  boot();
})();
