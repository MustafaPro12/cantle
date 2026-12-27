/* Cantle UI live demo — host glue for cantle_ui_web.wasm.
 *
 * The module owns the mounted screen, the layout engine and the software
 * rasteriser. This file only translates DOM input into the exported calls and
 * copies damaged tiles onto the canvas with putImageData.
 */
(() => {
  'use strict';

  const $ = (id) => document.getElementById(id);
  const canvas = $('screen');
  const overlay = $('overlay');
  const ctx = canvas.getContext('2d', { alpha: false });
  const octx = overlay.getContext('2d');

  const KEY_CODES = {
    Tab: 1, Enter: 2, ' ': 3, Escape: 4, Backspace: 5, Delete: 6,
    ArrowUp: 7, ArrowDown: 8, ArrowLeft: 9, ArrowRight: 10, Home: 11, End: 12,
  };

  let wasm = null;      // the wasm instance exports
  let memory = null;    // its linear memory
  let screens = [];     // metadata from cantle_ui_screens
  const state = {
    app: null,          // { handle, meta, width, height, image }
    dark: true,
    raf: 0,
    animating: false,
    frames: 0,
    windowStart: 0,
    frameMsAvg: 0,
    showDamage: false,
    idleFrames: 0,
  };

  // ------------------------------------------------------------------ wasm

  function readString(ptr, len) {
    return new TextDecoder().decode(new Uint8Array(memory.buffer, ptr, len));
  }

  function withBytes(text, fn) {
    const bytes = new TextEncoder().encode(text);
    const ptr = wasm.cantle_ui_alloc(bytes.length);
    new Uint8Array(memory.buffer, ptr, bytes.length).set(bytes);
    try {
      return fn(ptr, bytes.length);
    } finally {
      wasm.cantle_ui_free(ptr, bytes.length);
    }
  }

  // ------------------------------------------------------------------ screens

  function openScreen(id) {
    if (state.app) {
      wasm.cantle_ui_app_free(state.app.handle);
      state.app = null;
    }
    const meta = screens.find((s) => s.id === id) || screens[0];
    if (!meta) return;
    const dpr = window.devicePixelRatio || 1;
    const handle = withBytes(meta.id, (ptr, len) =>
      wasm.cantle_ui_app_new(ptr, len, meta.width, meta.height, dpr, state.dark ? 1 : 0));
    if (!handle) return;
    state.app = { handle, meta, width: meta.width, height: meta.height, image: null };
    state.animating = wasm.cantle_ui_animating(handle) === 1;
    state.frames = 0;
    state.windowStart = performance.now();
    state.frameMsAvg = 0;
    state.idleFrames = 0;

    // Backing store size follows the device pixel ratio.
    const pw = wasm.cantle_ui_width(handle);
    const ph = wasm.cantle_ui_height(handle);
    if (canvas.width !== pw || canvas.height !== ph) {
      canvas.width = pw;
      canvas.height = ph;
      overlay.width = pw;
      overlay.height = ph;
    }
    overlay.classList.toggle('on', state.showDamage);
    $('stage-title').textContent = meta.title;
    $('stage-blurb').textContent = meta.blurb;
    document.title = `${meta.title} — Cantle UI live`;
    for (const tab of $('tabs').children) {
      tab.setAttribute('aria-selected', tab.dataset.id === meta.id ? 'true' : 'false');
    }
    if (location.hash !== '#' + meta.id) {
      history.replaceState(null, '', '#' + meta.id);
    }
    updateStaticStats();
    requestFrame();
  }

  // ------------------------------------------------------------------ blit

  function blit() {
    const app = state.app;
    if (!app) return 0;
    const h = app.handle;
    const pw = wasm.cantle_ui_width(h);
    const ph = wasm.cantle_ui_height(h);
    const ptr = wasm.cantle_ui_pixels(h);
    if (app.image === null || app.image.data.buffer !== memory.buffer ||
        app.image.width !== pw || app.image.height !== ph) {
      app.image = new ImageData(new Uint8ClampedArray(memory.buffer, ptr, pw * ph * 4), pw, ph);
    }
    const dlen = wasm.cantle_ui_dirty_len(h);
    const dptr = wasm.cantle_ui_dirty_ptr(h);
    const rects = new Uint32Array(memory.buffer, dptr, dlen);
    let area = 0;
    for (let i = 0; i < dlen; i += 4) {
      const x = rects[i], y = rects[i + 1], w = rects[i + 2], hh = rects[i + 3];
      if (w === 0 || hh === 0) continue;
      ctx.putImageData(app.image, 0, 0, x, y, w, hh);
      area += w * hh;
    }
    if (state.showDamage) drawDamageOverlay(rects, pw, ph);
    return { rects: dlen / 4, area, total: pw * ph };
  }

  function drawDamageOverlay(rects, pw, ph) {
    octx.clearRect(0, 0, pw, ph);
    octx.lineWidth = Math.max(1, pw / 900);
    octx.strokeStyle = 'rgba(52, 211, 153, 0.95)';
    octx.fillStyle = 'rgba(52, 211, 153, 0.10)';
    for (let i = 0; i < rects.length; i += 4) {
      const x = rects[i], y = rects[i + 1], w = rects[i + 2], h = rects[i + 3];
      if (w === 0 || h === 0) continue;
      octx.fillRect(x, y, w, h);
      octx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
    }
  }

  // ------------------------------------------------------------------ frame loop

  function requestFrame() {
    if (!state.raf) state.raf = requestAnimationFrame(loop);
  }

  function loop(now) {
    state.raf = 0;
    const app = state.app;
    if (!app) return;
    const dt = app.last === undefined ? 16 : Math.min(Math.max(now - app.last, 0), 250);
    app.last = now;

    const t0 = performance.now();
    if (state.animating) wasm.cantle_ui_tick(app.handle, dt);
    const drew = wasm.cantle_ui_frame(app.handle);
    const blitted = drew ? blit() : null;
    const cost = performance.now() - t0;
    state.animating = wasm.cantle_ui_animating(app.handle) === 1;

    if (drew) {
      state.frames += 1;
      state.frameMsAvg = state.frameMsAvg === 0 ? cost : state.frameMsAvg * 0.85 + cost * 0.15;
      if (blitted) {
        $('st-damage').innerHTML =
          `${blitted.rects} rect${blitted.rects === 1 ? '' : 's'} · ` +
          `<small>${(100 * blitted.area / blitted.total).toFixed(1)}%</small>`;
        $('st-pixels').innerHTML = `${(blitted.area / 1000).toFixed(0)}k <small>of ${(blitted.total / 1000).toFixed(0)}k</small>`;
      }
      $('st-ms').innerHTML = `${state.frameMsAvg.toFixed(2)} <small>ms</small>`;
    }

    const elapsed = now - state.windowStart;
    if (elapsed >= 500) {
      const fps = (state.frames * 1000) / elapsed;
      // Only an animating screen runs a frame loop; everything else renders
      // on demand and reports itself as idle between inputs.
      $('st-frame').innerHTML = state.animating
        ? `${fps.toFixed(0)} <small>fps</small>`
        : `idle <small>0 frames</small>`;
      state.frames = 0;
      state.windowStart = now;
    }

    if (state.animating) requestFrame();
  }

  function updateStaticStats() {
    const app = state.app;
    if (!app) return;
    const h = app.handle;
    const pw = wasm.cantle_ui_width(h);
    const ph = wasm.cantle_ui_height(h);
    const dpr = wasm.cantle_ui_dpr(h);
    $('st-nodes').innerHTML = `${wasm.cantle_ui_nodes(h)} <small>nodes</small>`;
    $('st-dpr').innerHTML = `${pw}×${ph} <small>@${dpr.toFixed(dpr % 1 === 0 ? 0 : 2)}x</small>`;
    if (!state.animating) $('st-frame').innerHTML = 'idle <small>waits for input</small>';
  }

  // ------------------------------------------------------------------ input

  function logical(e) {
    const r = canvas.getBoundingClientRect();
    const app = state.app;
    return [
      (e.clientX - r.left) * (app.width / r.width),
      (e.clientY - r.top) * (app.height / r.height),
    ];
  }

  function button(e) {
    return e.button === 1 ? 2 : e.button === 2 ? 1 : 0;
  }

  function bindInput() {
    canvas.addEventListener('pointerdown', (e) => {
      if (!state.app) return;
      canvas.focus({ preventScroll: true });
      canvas.setPointerCapture?.(e.pointerId);
      const [x, y] = logical(e);
      wasm.cantle_ui_pointer_move(state.app.handle, x, y);
      wasm.cantle_ui_pointer_down(state.app.handle, x, y, button(e));
      requestFrame();
      e.preventDefault();
    });
    canvas.addEventListener('pointermove', (e) => {
      if (!state.app) return;
      const [x, y] = logical(e);
      wasm.cantle_ui_pointer_move(state.app.handle, x, y);
      requestFrame();
    });
    canvas.addEventListener('pointerup', (e) => {
      if (!state.app) return;
      const [x, y] = logical(e);
      wasm.cantle_ui_pointer_up(state.app.handle, x, y, button(e));
      canvas.releasePointerCapture?.(e.pointerId);
      requestFrame();
    });
    canvas.addEventListener('pointerleave', () => {
      if (!state.app) return;
      wasm.cantle_ui_pointer_leave(state.app.handle);
      requestFrame();
    });
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    canvas.addEventListener('wheel', (e) => {
      if (!state.app) return;
      e.preventDefault();
      const [x, y] = logical(e);
      let dx = e.deltaX, dy = e.deltaY;
      if (e.deltaMode === 1) { dx *= 16; dy *= 16; }
      else if (e.deltaMode === 2) { dx *= 400; dy *= 400; }
      wasm.cantle_ui_scroll(state.app.handle, x, y, dx, dy);
      requestFrame();
    }, { passive: false });
    canvas.addEventListener('keydown', (e) => {
      if (!state.app) return;
      const code = KEY_CODES[e.key];
      const shift = e.shiftKey ? 1 : 0;
      const ctrl = (e.ctrlKey || e.metaKey) ? 1 : 0;
      if (code) {
        e.preventDefault();
        wasm.cantle_ui_key(state.app.handle, code, 1, shift, ctrl);
        requestFrame();
        return;
      }
      if (e.key.length === 1 && !ctrl && !e.altKey) {
        e.preventDefault();
        withBytes(e.key, (ptr, len) => wasm.cantle_ui_text(state.app.handle, ptr, len));
        requestFrame();
      }
    });
    canvas.addEventListener('keyup', (e) => {
      if (!state.app) return;
      const code = KEY_CODES[e.key];
      if (code) {
        wasm.cantle_ui_key(state.app.handle, code, 0, e.shiftKey ? 1 : 0, (e.ctrlKey || e.metaKey) ? 1 : 0);
        requestFrame();
      }
    });
    // Paste text into the focused input.
    canvas.addEventListener('paste', (e) => {
      if (!state.app) return;
      const text = (e.clipboardData || window.clipboardData)?.getData('text');
      if (text) {
        e.preventDefault();
        withBytes(text, (ptr, len) => wasm.cantle_ui_text(state.app.handle, ptr, len));
        requestFrame();
      }
    });
  }

  // ------------------------------------------------------------------ dpr

  function syncDpr() {
    const app = state.app;
    if (!app) return;
    const dpr = window.devicePixelRatio || 1;
    if (Math.abs(dpr - wasm.cantle_ui_dpr(app.handle)) > 1e-3) {
      wasm.cantle_ui_resize(app.handle, app.width, app.height, dpr);
      const pw = wasm.cantle_ui_width(app.handle);
      const ph = wasm.cantle_ui_height(app.handle);
      canvas.width = pw;
      canvas.height = ph;
      overlay.width = pw;
      overlay.height = ph;
      app.image = null;
      updateStaticStats();
      requestFrame();
    }
  }

  // ------------------------------------------------------------------ boot

  async function boot() {
    try {
      const response = await fetch('cantle_ui_web.wasm');
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const bytes = await response.arrayBuffer();
      const { instance } = await WebAssembly.instantiate(bytes, {
        env: { cantle_ui_now_ms: () => performance.now() },
      });
      wasm = instance.exports;
      memory = wasm.memory;
    } catch (err) {
      $('loading').textContent = `Could not load the WebAssembly module: ${err.message}`;
      return;
    }
    $('pill-wasm').textContent = `WASM · ${(wasm.memory.buffer.byteLength / 1048576).toFixed(0)} MB`;

    screens = JSON.parse(readString(wasm.cantle_ui_screens_ptr(), wasm.cantle_ui_screens_len()));
    const tabs = $('tabs');
    for (const s of screens) {
      const b = document.createElement('button');
      b.className = 'tab';
      b.type = 'button';
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', 'false');
      b.dataset.id = s.id;
      b.textContent = s.title;
      if (s.animated) {
        const dot = document.createElement('span');
        dot.className = 'dot';
        dot.title = 'Animated screen';
        b.appendChild(dot);
      }
      b.addEventListener('click', () => openScreen(s.id));
      tabs.appendChild(b);
    }

    $('theme-toggle').addEventListener('click', () => {
      state.dark = !state.dark;
      document.documentElement.dataset.theme = state.dark ? 'dark' : 'light';
      $('theme-toggle').textContent = state.dark ? 'Light theme' : 'Dark theme';
      if (state.app) {
        wasm.cantle_ui_set_theme(state.app.handle, state.dark ? 1 : 0);
        requestFrame();
      }
    });
    $('show-damage').addEventListener('change', (e) => {
      state.showDamage = e.target.checked;
      overlay.classList.toggle('on', state.showDamage);
      if (!state.showDamage) octx.clearRect(0, 0, overlay.width, overlay.height);
      requestFrame();
    });
    window.addEventListener('hashchange', () => {
      const id = location.hash.replace(/^#/, '');
      if (state.app && state.app.meta.id === id) return;
      openScreen(id);
    });
    window.addEventListener('resize', syncDpr);
    bindInput();

    $('loading').classList.add('hidden');
    const start = location.hash.replace(/^#/, '') || 'counter';
    openScreen(start);
  }

  // Debug hook for the console: `cantleLive.wasm.cantle_ui_nodes(cantleLive.state.app.handle)`.
  window.cantleLive = { state, get wasm() { return wasm; } };

  boot();
})();
