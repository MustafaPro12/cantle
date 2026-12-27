// Minimal Chrome DevTools Protocol client used by verify.mjs.
//
// No npm dependencies: Chromium is launched with --remote-debugging-port and
// driven over the built-in WebSocket of Node 22+.

import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const CHROMIUM = process.env.CHROMIUM || "/usr/bin/chromium";

export async function launchChromium(port = 9333) {
  const profile = mkdtempSync(join(tmpdir(), "cantle-web-verify-"));
  const proc = spawn(
    CHROMIUM,
    [
      "--headless=new",
      `--remote-debugging-port=${port}`,
      "--no-sandbox",
      "--disable-gpu",
      "--hide-scrollbars",
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-dev-shm-usage",
      `--user-data-dir=${profile}`,
      "--window-size=1180,900",
      "about:blank",
    ],
    { stdio: ["ignore", "ignore", "pipe"] },
  );
  let stderr = "";
  proc.stderr.on("data", (d) => {
    stderr += d.toString();
  });
  const base = `http://127.0.0.1:${port}`;
  const deadline = Date.now() + 20000;
  for (;;) {
    try {
      const res = await fetch(`${base}/json/version`);
      if (res.ok) break;
    } catch {
      // not up yet
    }
    if (Date.now() > deadline) {
      proc.kill("SIGKILL");
      throw new Error(`Chromium did not start on port ${port}\n${stderr}`);
    }
    await new Promise((r) => setTimeout(r, 150));
  }
  return { proc, base, port };
}

/** One browser tab driven through CDP. */
export class Tab {
  constructor(ws, id) {
    this.ws = ws;
    this.id = id;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(`${msg.error.message} (${msg.error.code})`));
        else resolve(msg.result);
        return;
      }
      if (msg.method) {
        for (const fn of this.listeners.get(msg.method) || []) fn(msg.params);
      }
    });
  }

  on(method, fn) {
    const list = this.listeners.get(method) || [];
    list.push(fn);
    this.listeners.set(method, list);
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async init() {
    await this.send("Page.enable");
    await this.send("Runtime.enable");
    await this.send("Emulation.setDeviceMetricsOverride", {
      width: 1180,
      height: 900,
      deviceScaleFactor: 1,
      mobile: false,
    });
    return this;
  }

  /** Navigates and waits until the load event fired. */
  async goto(url) {
    const loaded = new Promise((resolve) => {
      const off = (params) => {
        if (params.frameId === this.mainFrameId || !this.mainFrameId) {
          resolve();
        }
      };
      this.on("Page.loadEventFired", off);
    });
    const { frameTree } = await this.send("Page.getFrameTree");
    this.mainFrameId = frameTree.frame.id;
    await this.send("Page.navigate", { url });
    await Promise.race([loaded, new Promise((r) => setTimeout(r, 15000))]);
    // Give the wasm runtime a moment to boot and run main().
    await new Promise((r) => setTimeout(r, 250));
  }

  /** Evaluates an expression in the page and returns its JSON value. */
  async eval(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (res.exceptionDetails) {
      const d = res.exceptionDetails;
      throw new Error(
        `page threw: ${d.exception?.description || d.text || JSON.stringify(d)}`,
      );
    }
    return res.result?.value;
  }

  /** Polls an expression until it is truthy; returns its value. */
  async waitFor(expression, { timeout = 15000, label = expression } = {}) {
    const deadline = Date.now() + timeout;
    let last;
    for (;;) {
      try {
        last = await this.eval(expression);
        if (last) return last;
      } catch (e) {
        last = String(e);
      }
      if (Date.now() > deadline) {
        throw new Error(`timed out waiting for ${label} (last: ${JSON.stringify(last)})`);
      }
      await new Promise((r) => setTimeout(r, 100));
    }
  }

  /** Clicks the first element matching a CSS selector through real DOM events. */
  async click(selector) {
    const ok = await this.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return false;
      el.focus && el.focus();
      el.click();
      return true;
    })()`);
    if (!ok) throw new Error(`click: no element matches ${selector}`);
    await new Promise((r) => setTimeout(r, 120));
  }

  /** Replaces the value of an input/textarea and fires `input` + `change`. */
  async fill(selector, value) {
    const ok = await this.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return false;
      el.focus && el.focus();
      el.value = ${JSON.stringify(value)};
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return true;
    })()`);
    if (!ok) throw new Error(`fill: no element matches ${selector}`);
    await new Promise((r) => setTimeout(r, 120));
  }

  async text(selector) {
    return this.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      return el ? el.textContent : null;
    })()`);
  }

  async screenshot(path) {
    const { data } = await this.send("Page.captureScreenshot", { format: "png" });
    writeFileSync(path, Buffer.from(data, "base64"));
  }

  async close() {
    try {
      await this.send("Page.close");
    } catch {
      // already gone
    }
    this.ws.close();
  }
}

/** Opens a new tab for `url` in a Chromium started by launchChromium. */
export async function openTab(base, url = "about:blank") {
  const res = await fetch(`${base}/json/new?${encodeURIComponent(url)}`, {
    method: "PUT",
  });
  if (!res.ok) throw new Error(`cannot open tab: ${res.status}`);
  const info = await res.json();
  const ws = new WebSocket(info.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve, { once: true });
    ws.addEventListener("error", () => reject(new Error("CDP socket failed")), {
      once: true,
    });
  });
  const tab = new Tab(ws, info.id);
  await tab.init();
  if (url !== "about:blank") await tab.goto(url);
  return tab;
}

/** Kills Chromium and removes its profile directory. */
export function stopChromium(browser) {
  try {
    browser.proc.kill("SIGKILL");
  } catch {
    // already dead
  }
}
