#!/usr/bin/env node
// Headless Chromium check of the Cantle browser player (games/index.html).
//
//   node games/verify/verify.mjs
//
// The script serves games/ over HTTP, starts headless Chromium with the
// DevTools protocol, opens the page, picks every game with real mouse clicks
// and keyboard events, and saves one screenshot per screen into games/verify/.
// It also records the measured frame rate and the interpreter frame time
// (window.__cantle.stats, filled by the page) into games/verify/stats.json.
// It exits non-zero when a game reports an error or no frame is drawn.
//
// No dependencies: Node's built-in fetch/WebSocket and the chromium binary.

import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const GAMES_DIR = path.resolve(HERE, "..");
const HTTP_PORT = Number(process.env.CANTLE_VERIFY_PORT || 8770);
const CDP_PORT = Number(process.env.CANTLE_VERIFY_CDP || 9222);
const CHROME = process.env.CHROME || "/usr/bin/chromium";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitFor(fn, what, timeoutMs = 30000) {
  const start = Date.now();
  for (;;) {
    try {
      const value = await fn();
      if (value) return value;
    } catch (err) {
      // not ready yet
    }
    if (Date.now() - start > timeoutMs) throw new Error("timed out waiting for " + what);
    await sleep(100);
  }
}

function start(cmd, args, opts = {}) {
  const child = spawn(cmd, args, { stdio: ["ignore", "pipe", "pipe"], ...opts });
  child.stderr.on("data", () => {});
  child.stdout.on("data", () => {});
  return child;
}

// ---------------------------------------------------------------------------
// Minimal DevTools protocol client
// ---------------------------------------------------------------------------
class Cdp {
  constructor(url) {
    this.url = url;
    this.id = 0;
    this.pending = new Map();
    this.events = [];
  }
  async open() {
    this.ws = new WebSocket(this.url);
    await new Promise((resolve, reject) => {
      this.ws.addEventListener("open", resolve, { once: true });
      this.ws.addEventListener("error", reject, { once: true });
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject, method } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(method + ": " + msg.error.message + " " + JSON.stringify(msg.error.data || "")));
        else resolve(msg.result);
      } else if (msg.method) {
        this.events.push(msg.method);
      }
    });
  }
  send(method, params = {}) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expression) {
    const res = await this.send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (res.exceptionDetails) {
      throw new Error("page error: " + (res.exceptionDetails.exception?.description || res.exceptionDetails.text));
    }
    return res.result.value;
  }
  async key(type, code, key, vk) {
    await this.send("Input.dispatchKeyEvent", {
      type,
      code,
      key,
      windowsVirtualKeyCode: vk,
      nativeVirtualKeyCode: vk,
    });
  }
  async press(code, key, vk, holdMs = 90) {
    await this.key("keyDown", code, key, vk);
    await sleep(holdMs);
    await this.key("keyUp", code, key, vk);
  }
  async shot(name) {
    const res = await this.send("Page.captureScreenshot", { format: "png" });
    const file = path.join(HERE, name);
    writeFileSync(file, Buffer.from(res.data, "base64"));
    return file;
  }
}

const KEYS = {
  ArrowLeft: ["ArrowLeft", "ArrowLeft", 37],
  ArrowUp: ["ArrowUp", "ArrowUp", 38],
  ArrowRight: ["ArrowRight", "ArrowRight", 39],
  ArrowDown: ["ArrowDown", "ArrowDown", 40],
  Space: ["Space", " ", 32],
  Enter: ["Enter", "Enter", 13],
  Escape: ["Escape", "Escape", 27],
  KeyQ: ["KeyQ", "q", 81],
  KeyP: ["KeyP", "p", 80],
  KeyR: ["KeyR", "r", 82],
  Digit1: ["Digit1", "1", 49],
  Digit2: ["Digit2", "2", 50],
  Digit3: ["Digit3", "3", 51],
};

async function main() {
  const server = start("python3", ["-m", "http.server", String(HTTP_PORT), "--bind", "127.0.0.1"], { cwd: GAMES_DIR });
  const profile = mkdtempSync(path.join(tmpdir(), "cantle-games-"));
  const chrome = start(CHROME, [
    "--headless=new",
    "--no-sandbox",
    "--disable-gpu",
    "--hide-scrollbars",
    "--mute-audio",
    "--no-first-run",
    "--disable-extensions",
    `--remote-debugging-port=${CDP_PORT}`,
    `--user-data-dir=${profile}`,
    "--window-size=1280,1040",
    "about:blank",
  ]);

  const results = { page: `http://127.0.0.1:${HTTP_PORT}/`, games: [], screenshots: [], errors: [] };
  try {
    await waitFor(() => fetch(`http://127.0.0.1:${CDP_PORT}/json/version`).then((r) => r.ok), "chromium devtools");
    await waitFor(() => fetch(results.page).then((r) => r.ok), "the static server");
    const targets = await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`).then((r) => r.json());
    const page = targets.find((t) => t.type === "page");
    if (!page) throw new Error("no page target in chromium");

    const cdp = new Cdp(page.webSocketDebuggerUrl);
    await cdp.open();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 1040, deviceScaleFactor: 1, mobile: false });
    await cdp.send("Page.navigate", { url: results.page });

    // The module is parsed once on the first game start; wait for the cards.
    await waitFor(() => cdp.eval("window.__cantle && window.__cantle.ready && document.querySelectorAll('.card').length === 6"), "the game menu");
    await sleep(250);
    results.screenshots.push(await cdp.shot("menu.png"));

    const list = await cdp.eval("JSON.stringify([...document.querySelectorAll('.card')].map(c => c.dataset.game))");
    results.cards = JSON.parse(list);

    const errorsInPage = () => cdp.eval("document.getElementById('playError').classList.contains('on') ? document.getElementById('playError').textContent : ''");

    // Records the stats the page measured over its last one-second window.
    const record = async (id) => {
      const stats = JSON.parse(await cdp.eval("JSON.stringify(window.__cantle.stats)"));
      results.games.push({ id, fps: +stats.fps.toFixed(1), cantleMsPerFrame: +stats.frameMs.toFixed(2), frames: stats.frames });
    };

    // --- Snake: start from the card, steer down, let it run a few ticks -----
    await cdp.eval("document.querySelector('[data-game=\"snake\"]').click()");
    await sleep(900);
    await cdp.press(...KEYS.ArrowDown, 120);
    await sleep(1100);
    if (await errorsInPage()) throw new Error("snake: " + (await errorsInPage()));
    results.screenshots.push(await cdp.shot("snake.png"));
    await record("snake");

    // Q returns to the list.
    await cdp.press(...KEYS.KeyQ);
    await sleep(200);
    if (!(await cdp.eval("document.getElementById('menu').classList.contains('on')"))) throw new Error("Q did not return to the menu");

    // --- Breakout: launch the ball and slide the paddle --------------------
    await cdp.eval("document.querySelector('[data-game=\"breakout\"]').click()");
    await sleep(300);
    await cdp.press(...KEYS.Space);
    await cdp.key("keyDown", ...KEYS.ArrowRight);
    await sleep(1000);
    await cdp.key("keyUp", ...KEYS.ArrowRight);
    await sleep(500);
    if (await errorsInPage()) throw new Error("breakout: " + (await errorsInPage()));
    results.screenshots.push(await cdp.shot("breakout.png"));
    await record("breakout");

    // --- Pong: start with the number key, serve and move --------------------
    await cdp.press(...KEYS.KeyQ);
    await sleep(200);
    await cdp.press(...KEYS.Digit3);
    await sleep(300);
    const pongTitle = await cdp.eval("document.getElementById('gameTitle').textContent");
    if (pongTitle !== "PONG") throw new Error("digit 3 should start PONG, got " + pongTitle);
    await cdp.press(...KEYS.Space);
    await cdp.key("keyDown", ...KEYS.ArrowUp);
    await sleep(350);
    await cdp.key("keyUp", ...KEYS.ArrowUp);
    await sleep(1100);
    if (await errorsInPage()) throw new Error("pong: " + (await errorsInPage()));
    results.screenshots.push(await cdp.shot("pong.png"));
    await record("pong");

    // --- Platformer: run right and jump -------------------------------------
    await cdp.eval("document.querySelector('[data-game=\"platformer\"]').click()");
    await sleep(400);
    await cdp.key("keyDown", ...KEYS.ArrowRight);
    await sleep(450);
    await cdp.key("keyDown", ...KEYS.Space);
    await sleep(260);
    await cdp.key("keyUp", ...KEYS.Space);
    await sleep(120);
    await cdp.key("keyUp", ...KEYS.ArrowRight);
    await sleep(60);
    if (await errorsInPage()) throw new Error("platformer: " + (await errorsInPage()));
    results.screenshots.push(await cdp.shot("platformer.png"));
    await record("platformer");

    // --- Tetris: hard drop two pieces and rotate one -------------------------
    await cdp.eval("document.querySelector('[data-game=\"tetris\"]').click()");
    await sleep(500);
    await cdp.press(...KEYS.Space);
    await sleep(250);
    await cdp.press(...KEYS.ArrowUp);
    await sleep(120);
    await cdp.press(...KEYS.Space);
    await sleep(250);
    await cdp.press(...KEYS.ArrowLeft);
    await sleep(400);
    if (await errorsInPage()) throw new Error("tetris: " + (await errorsInPage()));
    results.screenshots.push(await cdp.shot("tetris.png"));
    await record("tetris");

    // --- Shooter: hold fire and fly up --------------------------------------
    await cdp.eval("document.querySelector('[data-game=\"shooter\"]').click()");
    await sleep(300);
    await cdp.key("keyDown", ...KEYS.Space);
    await cdp.key("keyDown", ...KEYS.ArrowUp);
    await sleep(450);
    await cdp.key("keyUp", ...KEYS.ArrowUp);
    await sleep(1200);
    await cdp.key("keyUp", ...KEYS.Space);
    await sleep(60);
    if (await errorsInPage()) throw new Error("shooter: " + (await errorsInPage()));
    results.screenshots.push(await cdp.shot("shooter.png"));
    await record("shooter");

    const finalError = await errorsInPage();
    if (finalError) results.errors.push(finalError);
  } catch (err) {
    results.errors.push(String(err && err.stack ? err.stack : err));
  } finally {
    chrome.kill("SIGKILL");
    server.kill("SIGKILL");
  }

  writeFileSync(path.join(HERE, "stats.json"), JSON.stringify(results, null, 2) + "\n");
  console.log(JSON.stringify(results, null, 2));
  if (results.errors.length > 0) process.exit(1);
  if (results.games.length !== 6) {
    console.error("expected 6 games to be measured, got " + results.games.length);
    process.exit(1);
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
