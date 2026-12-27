#!/usr/bin/env node
// Headless-Chromium verification of the web target.
//
//   node examples/web/verify/verify.mjs [--cantle path/to/cantle] [--port 8770]
//                                       [--no-screenshots] [--keep-server]
//
// The script serves the repository over a local HTTP server, drives every page
// in examples/web/<name>/dist/index.html with the DevTools protocol (see
// cdp.mjs, no npm packages needed) and checks what the Cantle programs do:
//
//   hello        click counter, stdout in #cantle-console
//   counter      +1 / -1 / reset, negative styling, temperature conversion
//   todo         add, toggle, filters, localStorage round trip, reload, delete,
//                and that task text is escaped
//   spa          hash routing, titles, active nav, 404 route, back button,
//                direct load of a deep link
//   fetch_demo   GET 200 with pretty-printed JSON, 404, unreachable host,
//                empty input (needs network access to jsonplaceholder.typicode.com)
//   debug        ?debug opens the devtools panel, plain pages have none
//   fixtures     runtime error in main() and in a click handler show the
//                overlay with file:line:column (built with the cantle binary)
//
// Screenshots go to examples/web/verify/*.png and are used by the gallery.
// Exit code is 1 when any check fails.
import { createServer } from "node:http";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { dirname, extname, join, normalize, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { launchChromium, openTab, stopChromium } from "./cdp.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../..");
const FIXTURES = join(HERE, "fixtures");

// ---------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------
const argv = process.argv.slice(2);
function flag(name, fallback = null) {
  const i = argv.indexOf(name);
  if (i === -1) return fallback;
  const value = argv[i + 1];
  if (value === undefined || value.startsWith("--")) return fallback;
  return value;
}
const CANTLE = resolve(
  flag("--cantle") || process.env.CANTLE_BIN || join(ROOT, "compiler/target/release/cantle"),
);
const PORT = Number(flag("--port") || 8770);
const SCREENSHOTS = !argv.includes("--no-screenshots");
const CHROMIUM_PORT = PORT + 100;

// ---------------------------------------------------------------------------
// Static file server (repository root + the temporary fixture directory)
// ---------------------------------------------------------------------------
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".wasm": "application/wasm",
  ".cnt": "text/plain; charset=utf-8",
  ".toml": "text/plain; charset=utf-8",
  ".md": "text/plain; charset=utf-8",
};

function startServer(extraDirs = {}) {
  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url, "http://127.0.0.1");
      let pathname = decodeURIComponent(url.pathname);
      let base = ROOT;
      for (const [prefix, dir] of Object.entries(extraDirs)) {
        if (pathname === prefix || pathname.startsWith(`${prefix}/`)) {
          base = dir;
          pathname = pathname.slice(prefix.length) || "/";
        }
      }
      if (pathname.endsWith("/")) pathname += "index.html";
      const file = normalize(join(base, pathname));
      if (file !== base && !file.startsWith(base + sep)) {
        res.writeHead(403).end("forbidden");
        return;
      }
      const info = await stat(file);
      if (!info.isFile()) throw new Error("not a file");
      const body = await readFile(file);
      res.writeHead(200, {
        "content-type": TYPES[extname(file)] || "application/octet-stream",
        "cache-control": "no-store",
      });
      res.end(body);
    } catch {
      res.writeHead(404, { "content-type": "text/plain" }).end("not found");
    }
  });
  return new Promise((resolveStart, reject) => {
    server.once("error", reject);
    server.listen(PORT, "127.0.0.1", () => resolveStart(server));
  });
}

// ---------------------------------------------------------------------------
// Tiny assertion helpers
// ---------------------------------------------------------------------------
const results = [];
let section = "";

function startSection(name) {
  section = name;
  console.log(`\n${name}`);
}

function check(name, ok, detail = "") {
  results.push({ section, name, ok: Boolean(ok) });
  if (ok) {
    console.log(`  ok    ${name}`);
  } else {
    console.log(`  FAIL  ${name}${detail ? `\n        ${detail}` : ""}`);
  }
  return Boolean(ok);
}

function skip(name, why) {
  results.push({ section, name, ok: true, skipped: true });
  console.log(`  skip  ${name} (${why})`);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Waits until the page reports no runtime error and no overlay is shown. */
async function expectCleanRun(tab, label) {
  const errors = await tab.eval("window.cantleWeb ? window.cantleWeb.errors() : ['runtime missing']");
  check(`${label}: no runtime errors`, Array.isArray(errors) && errors.length === 0, JSON.stringify(errors));
  const overlay = await tab.eval("document.getElementById('cantle-error') === null");
  check(`${label}: no error overlay`, overlay === true);
}

async function shot(tab, name) {
  if (!SCREENSHOTS) return;
  await tab.screenshot(join(HERE, `${name}.png`));
}

// ---------------------------------------------------------------------------
// Scenarios
// ---------------------------------------------------------------------------
async function verifyHello(browser, base) {
  startSection("hello");
  const tab = await openTab(browser.base, `${base}/examples/web/hello/dist/index.html`);
  await tab.waitFor("document.querySelector('#hello-button') !== null", { label: "#hello-button" });
  check("page boots and renders the app", (await tab.text("#app h1")) === "Hello from Cantle");
  check("initial output text", (await tab.text("#hello-output")) === "Nothing clicked yet.");
  check("console area is visible", await tab.eval("!!document.getElementById('cantle-console') && getComputedStyle(document.getElementById('cantle-console')).display !== 'none'"));
  const consoleText = await tab.text("#cantle-console");
  check("stdout from main() lands in #cantle-console", consoleText.includes("hello: main() finished, waiting for a click"), JSON.stringify(consoleText));

  await tab.click("#hello-button");
  check("first click updates the output", (await tab.text("#hello-output")) === "Hello, Cantle! That was click number 1.");
  await tab.click("#hello-button");
  check("second click updates the output", (await tab.text("#hello-output")) === "Hello, Cantle! That was click number 2.");
  await sleep(150);
  const after = await tab.text("#cantle-console");
  check("click handlers print to the console area", after.includes("click 1") && after.includes("click 2"), JSON.stringify(after));
  await expectCleanRun(tab, "hello");
  await shot(tab, "hello");
  await tab.close();
}

async function verifyCounter(browser, base) {
  startSection("counter");
  const tab = await openTab(browser.base, `${base}/examples/web/counter/dist/index.html`);
  await tab.waitFor("document.querySelector('#counter-inc') !== null", { label: "#counter-inc" });
  check("counter starts at 0", (await tab.text("#counter-value")) === "0");
  await tab.click("#counter-inc");
  await tab.click("#counter-inc");
  await tab.click("#counter-inc");
  check("+1 three times gives 3", (await tab.text("#counter-value")) === "3");
  await tab.click("#counter-dec");
  check("-1 gives 2", (await tab.text("#counter-value")) === "2");
  await tab.click("#counter-dec");
  await tab.click("#counter-dec");
  await tab.click("#counter-dec");
  check("-1 three more times gives -1", (await tab.text("#counter-value")) === "-1");
  check("negative value gets the negative class", await tab.eval("document.querySelector('#counter-value').classList.contains('negative')"));
  check("click count note is updated", (await tab.text("#counter-note")).startsWith("7 clicks so far."), await tab.text("#counter-note"));
  await tab.click("#counter-reset");
  check("reset returns to 0", (await tab.text("#counter-value")) === "0");
  check("reset clears the negative class", !(await tab.eval("document.querySelector('#counter-value').classList.contains('negative')")));

  await tab.fill("#temp-c", "100");
  check("100 C converts to 212.0 F", (await tab.eval("document.querySelector('#temp-f').value")) === "212.0");
  check("conversion hint names both values", (await tab.text("#temp-hint")) === "100.0 °C is 212.0 °F.", await tab.text("#temp-hint"));
  await tab.fill("#temp-f", "32");
  check("32 F converts to 0.0 C", (await tab.eval("document.querySelector('#temp-c').value")) === "0.0");
  await tab.fill("#temp-c", "-40");
  check("-40 C converts to -40.0 F", (await tab.eval("document.querySelector('#temp-f').value")) === "-40.0");
  // A number input drops non-numeric text, which arrives as an empty value.
  await tab.fill("#temp-c", "abc");
  check("non-numeric text is dropped by the number input", (await tab.eval("document.querySelector('#temp-c').value")) === "");
  check("empty input asks for a temperature", (await tab.text("#temp-hint")) === "Enter a temperature in either field.", await tab.text("#temp-hint"));
  check("empty input clears the other field", (await tab.eval("document.querySelector('#temp-f').value")) === "");
  await tab.fill("#temp-c", "100");
  await expectCleanRun(tab, "counter");
  await shot(tab, "counter");
  await tab.close();
}

async function verifyTodo(browser, base) {
  startSection("todo");
  const url = `${base}/examples/web/todo/dist/index.html`;
  const tab = await openTab(browser.base, url);
  await tab.waitFor("document.querySelector('#todo-input') !== null", { label: "#todo-input" });
  await tab.eval("localStorage.removeItem('cantle.todo.v1')");
  await tab.goto(url);
  await tab.waitFor("document.querySelector('#todo-input') !== null", { label: "#todo-input after reload" });
  check("starts empty", (await tab.text("#todo-count")) === "0 tasks left");
  check("empty message is shown", (await tab.text("#todo-empty")).startsWith("Nothing here yet."));

  await tab.fill("#todo-input", "Buy milk");
  await tab.click("#todo-add");
  await tab.fill("#todo-input", "Write the docs");
  await tab.click("#todo-add");
  check("two tasks are listed", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 2);
  check("input is cleared after adding", (await tab.eval("document.querySelector('#todo-input').value")) === "");
  check("count shows two open tasks", (await tab.text("#todo-count")) === "2 tasks left");

  await tab.click("#todo-list li.todo:nth-child(1) .todo-check");
  check("toggling a task marks it done", (await tab.eval("document.querySelectorAll('#todo-list li.todo.is-done').length")) === 1);
  check("count shows one open task", (await tab.text("#todo-count")) === "1 task left");
  const stored = JSON.parse(await tab.eval("localStorage.getItem('cantle.todo.v1')"));
  check("localStorage holds both tasks as JSON", Array.isArray(stored) && stored.length === 2 && stored[0].done === true && stored[1].done === false, JSON.stringify(stored));
  check("task text is stored verbatim", stored[0].text === "Buy milk" && stored[1].text === "Write the docs");

  await tab.click("#filter-done");
  check("done filter shows one task", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 1);
  check("done filter shows the right task", (await tab.text("#todo-list li.todo .todo-text")) === "Buy milk");
  check("done filter button is highlighted", await tab.eval("document.querySelector('#filter-done').classList.contains('is-active')"));
  await tab.click("#filter-active");
  check("active filter shows one task", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 1);
  check("active filter shows the right task", (await tab.text("#todo-list li.todo .todo-text")) === "Write the docs");
  await tab.click("#filter-all");
  check("all filter shows both tasks", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 2);
  await shot(tab, "todo");

  await tab.goto(url);
  await tab.waitFor("document.querySelectorAll('#todo-list li.todo').length === 2", { label: "tasks restored after reload" });
  check("tasks survive a reload", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 2);
  check("done state survives a reload", (await tab.eval("document.querySelectorAll('#todo-list li.todo.is-done').length")) === 1);
  check("count is restored", (await tab.text("#todo-count")) === "1 task left");
  const log = await tab.text("#cantle-console");
  check("console reports the restore", log.includes("restored 2 task(s) from localStorage"), JSON.stringify(log));

  // Text that looks like markup must stay text.
  await tab.fill("#todo-input", "<img src=x onerror=window.__xss=1> & <b>bold</b>");
  await tab.click("#todo-add");
  check("markup in a task is escaped, not rendered", (await tab.eval("document.querySelectorAll('#todo-list img, #todo-list b').length")) === 0);
  check("markup in a task is shown literally", (await tab.eval("[...document.querySelectorAll('#todo-list .todo-text')].some(el => el.textContent === '<img src=x onerror=window.__xss=1> & <b>bold</b>')")) === true);
  check("no script ran from task text", (await tab.eval("window.__xss === undefined")) === true);
  check("three tasks are listed", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 3);

  await tab.click("#todo-clear");
  check("clear completed removes only done tasks", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 2);
  await tab.click("#todo-list li.todo:nth-child(1) .todo-delete");
  await tab.click("#todo-list li.todo:nth-child(1) .todo-delete");
  check("delete removes rows", (await tab.eval("document.querySelectorAll('#todo-list li.todo').length")) === 0);
  check("empty message returns", (await tab.text("#todo-empty")).startsWith("Nothing here yet."));
  check("storage is an empty list", (await tab.eval("localStorage.getItem('cantle.todo.v1')")) === "[]");
  await expectCleanRun(tab, "todo");
  await tab.close();
}

async function verifySpa(browser, base) {
  startSection("spa");
  const url = `${base}/examples/web/spa/dist/index.html`;
  const tab = await openTab(browser.base, url);
  await tab.waitFor("document.querySelector('#view h1') !== null", { label: "#view h1" });
  check("home route renders", (await tab.text("#view h1")) === "A single-page app in one HTML file");
  check("home title is set", (await tab.eval("document.title")) === "Home - Cantle SPA");
  check("home nav link is active", await tab.eval("document.querySelector('#nav-home').classList.contains('is-active')"));

  await tab.click("#nav-features");
  await tab.waitFor("location.hash === '#/features' && document.querySelector('#view h1').textContent === 'What is in the box'", { label: "features route" });
  check("nav link changes the route", (await tab.eval("location.hash")) === "#/features");
  check("features title is set", (await tab.eval("document.title")) === "Features - Cantle SPA");
  check("features nav link is active", await tab.eval("document.querySelector('#nav-features').classList.contains('is-active') && !document.querySelector('#nav-home').classList.contains('is-active')"));

  await tab.click("#view .cta[data-go='#/about']");
  await tab.waitFor("location.hash === '#/about' && document.querySelector('#view h1').textContent === 'How the router works'", { label: "about route" });
  check("button with data-go navigates", (await tab.eval("location.hash")) === "#/about");
  check("about title is set", (await tab.eval("document.title")) === "About - Cantle SPA");
  check("route counter increments", (await tab.text("#route-count")) === "3 route changes", await tab.text("#route-count"));
  check("route info shows the path", (await tab.text("#route-info")) === "Route: /about");

  await tab.eval("location.hash = '#/nope'");
  await tab.waitFor("document.querySelector('#view h1').textContent === 'There is no view at this address'", { label: "not found route" });
  check("unknown route shows the 404 view", (await tab.eval("document.title")) === "Not found - Cantle SPA");
  check("404 view echoes the unknown path", (await tab.text("#view .lead")).includes("#/nope"), await tab.text("#view .lead"));
  check("no nav link is active on 404", (await tab.eval("document.querySelectorAll('nav a.is-active').length")) === 0);

  await tab.eval("history.back()");
  await tab.waitFor("location.hash === '#/about' && document.querySelector('#view h1').textContent === 'How the router works'", { label: "back to about" });
  check("browser back button restores the previous route", (await tab.eval("document.title")) === "About - Cantle SPA");

  await tab.eval("history.back()");
  await tab.waitFor("location.hash === '#/features'", { label: "back to features" });
  await tab.eval("history.back()");
  await tab.waitFor("document.querySelector('#view h1').textContent === 'A single-page app in one HTML file'", { label: "back to home" });
  check("back to home restores the home title", (await tab.eval("document.title")) === "Home - Cantle SPA");
  await shot(tab, "spa");

  // A deep link must render the right view straight from the URL.
  const deep = await openTab(browser.base, `${url}#/about`);
  await deep.waitFor("document.querySelector('#view h1') !== null", { label: "deep link h1" });
  check("deep link #/about opens the about view", (await deep.text("#view h1")) === "How the router works");
  check("deep link sets the title", (await deep.eval("document.title")) === "About - Cantle SPA");
  check("deep link highlights the nav", await deep.eval("document.querySelector('#nav-about').classList.contains('is-active')"));
  await expectCleanRun(deep, "spa deep link");
  await deep.close();
  await expectCleanRun(tab, "spa");
  await tab.close();
}

async function verifyFetch(browser, base) {
  startSection("fetch_demo");
  const tab = await openTab(browser.base, `${base}/examples/web/fetch_demo/dist/index.html`);
  await tab.waitFor("document.querySelector('#go') !== null", { label: "#go" });
  check("starts idle", (await tab.text("#badge")) === "Idle");
  check("meta row is hidden while idle", await tab.eval("document.querySelector('#meta').classList.contains('hidden')"));

  // Empty input is rejected before any request is made.
  await tab.fill("#url", "   ");
  await tab.click("#go");
  check("empty input shows a hint instead of sending", (await tab.text("#badge")) === "No URL");
  check("buttons stay enabled after the empty input", !(await tab.eval("document.querySelector('#go').disabled")));

  await tab.fill("#url", "https://jsonplaceholder.typicode.com/todos/1");
  // Click, then poll every few milliseconds until the handler has run and the
  // buttons are disabled. (Event handlers are dispatched from the browser event
  // loop, so the state is not visible in the same tick as click().)
  const loading = await tab.eval(`new Promise((resolve) => {
    const go = document.querySelector('#go');
    const badge = document.querySelector('#badge');
    go.click();
    let tries = 0;
    const timer = setInterval(() => {
      if (go.disabled || ++tries > 400) {
        clearInterval(timer);
        resolve({ disabled: go.disabled, badge: badge.textContent });
      }
    }, 5);
  })`);
  check("buttons are disabled while a request is in flight", loading.disabled === true, JSON.stringify(loading));
  check("badge switches to Loading", loading.badge === "Loading", JSON.stringify(loading));
  await tab.waitFor(
    "document.querySelector('#badge').classList.contains('ok') || document.querySelector('#badge').classList.contains('error')",
    { timeout: 30000, label: "first fetch settles" },
  );
  const firstBadge = await tab.text("#badge");
  if (firstBadge !== "Success") {
    check("GET a public JSON API (needs network access to jsonplaceholder.typicode.com)", false, `badge: ${firstBadge}, body: ${await tab.text("#body")}`);
    await tab.close();
    return;
  }
  check("GET a public JSON API succeeds", firstBadge === "Success");
  check("status 200 is shown", (await tab.text("#meta-status")) === "200");
  check("ok is true", (await tab.text("#meta-ok")) === "true");
  check("final URL is shown", (await tab.text("#meta-url")) === "https://jsonplaceholder.typicode.com/todos/1");
  check("elapsed time is shown", /^~\d+\.\d s$/.test(await tab.text("#meta-time")), await tab.text("#meta-time"));
  const body = await tab.text("#body");
  check("JSON body is pretty-printed", body.includes('"id": 1') && body.includes('"completed": false') && body.includes("\n  "), JSON.stringify(body.slice(0, 120)));
  check("meta row is visible", !(await tab.eval("document.querySelector('#meta').classList.contains('hidden')")));
  check("buttons are enabled again", !(await tab.eval("document.querySelector('#go').disabled")));
  const log = await tab.eval("window.cantleWeb.output()");
  check("console records the request", log.includes("fetch: GET https://jsonplaceholder.typicode.com/todos/1") && log.includes("fetch: 200 https://jsonplaceholder.typicode.com/todos/1"), JSON.stringify(log));
  await shot(tab, "fetch_demo");

  await tab.click("#try-404");
  await tab.waitFor("document.querySelector('#meta-status').textContent === '404'", { timeout: 30000, label: "404 settles" });
  check("a 404 is reported as an answer, not a crash", (await tab.text("#badge")) === "Success");
  check("404 status is shown", (await tab.text("#meta-status")) === "404");
  check("ok is false for 404", (await tab.text("#meta-ok")) === "false");
  check("404 URL is shown", (await tab.text("#meta-url")) === "https://jsonplaceholder.typicode.com/todos/999999");
  check("404 body is shown", (await tab.text("#body")).trim() === "{}", await tab.text("#body"));
  check("input is updated to the 404 URL", (await tab.eval("document.querySelector('#url').value")) === "https://jsonplaceholder.typicode.com/todos/999999");

  await tab.click("#try-bad");
  await tab.waitFor("document.querySelector('#badge').classList.contains('error')", { timeout: 30000, label: "bad host settles" });
  check("an unreachable host shows an error card", (await tab.text("#badge")) === "Failed");
  check("error summary explains the failure", (await tab.text("#summary")) === "The request did not complete.");
  check("error body carries the browser message", (await tab.text("#body")).startsWith("Failed to fetch"), await tab.text("#body"));
  check("error card hides the meta row", await tab.eval("document.querySelector('#meta').classList.contains('hidden')"));
  check("input is updated to the bad URL", (await tab.eval("document.querySelector('#url').value")) === "https://nonexistent.invalid/data.json");
  check("buttons are enabled after a failure", !(await tab.eval("document.querySelector('#go').disabled")));
  check("the page is still responsive after a failure", await tab.eval("(() => { const el = document.querySelector('#go'); return !!el && !el.disabled; })()"));
  await shot(tab, "fetch_error");
  await expectCleanRun(tab, "fetch_demo");

  // Enter in the URL field sends the request too.
  await tab.fill("#url", "https://jsonplaceholder.typicode.com/todos/1");
  await tab.eval("document.querySelector('#url').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))");
  await tab.waitFor("document.querySelector('#badge').classList.contains('ok')", { timeout: 30000, label: "enter key fetch" });
  check("pressing Enter in the URL field sends the request", (await tab.text("#meta-status")) === "200");
  await expectCleanRun(tab, "fetch_demo after Enter");
  await tab.close();
}

async function verifyDebug(browser, base) {
  startSection("debug");
  const plain = await openTab(browser.base, `${base}/examples/web/hello/dist/index.html`);
  await plain.waitFor("document.querySelector('#hello-button') !== null", { label: "plain hello" });
  check("a plain page has no devtools panel", (await plain.eval("document.getElementById('cantle-devtools') === null")) === true);
  check("window.cantleWeb exposes output/logs/errors", await plain.eval("(() => { const w = window.cantleWeb; return !!w && typeof w.output === 'function' && typeof w.logs === 'function' && typeof w.errors === 'function'; })()"));
  check("cantleWeb.output() returns the captured stdout", (await plain.eval("window.cantleWeb.output()")).includes("hello: main() finished"));
  await plain.close();

  const tab = await openTab(browser.base, `${base}/examples/web/hello/dist/index.html?debug`);
  await tab.waitFor("document.getElementById('cantle-devtools') !== null", { label: "devtools panel" });
  check("?debug opens the devtools panel", (await tab.eval("document.getElementById('cantle-devtools').hidden")) === false);
  check("devtools shows the captured stdout", (await tab.text("#cantle-devtools-text")).includes("hello: main() finished, waiting for a click"));
  await tab.click("#hello-button");
  await sleep(150);
  check("devtools follows new output", (await tab.text("#cantle-devtools-text")).includes("click 1"), await tab.text("#cantle-devtools-text"));
  await tab.screenshot(join(HERE, "debug.png"));
  await expectCleanRun(tab, "debug");
  await tab.close();
}

async function verifyFixtures(browser, base, fixtureDir) {
  startSection("error overlay");
  if (!existsSync(CANTLE)) {
    skip("runtime error in main()", `cantle binary not found at ${CANTLE}`);
    skip("runtime error in a click handler", `cantle binary not found at ${CANTLE}`);
    return;
  }
  for (const [fixture, label] of [
    ["runtime_error", "runtime error in main()"],
    ["handler_error", "runtime error in a click handler"],
  ]) {
    const out = join(fixtureDir, `${fixture}.html`);
    const build = spawnSync(CANTLE, ["build", "--target", "web", join(FIXTURES, `${fixture}.cnt`), "-o", out, "--title", `Fixture: ${fixture}`], {
      encoding: "utf8",
    });
    if (build.status !== 0) {
      check(`${label}: fixture builds`, false, `${build.stdout}\n${build.stderr}`);
      continue;
    }
    const tab = await openTab(browser.base, `${base}/__verify__/${fixture}.html`);
    if (fixture === "handler_error") {
      await tab.waitFor("document.querySelector('#boom') !== null", { label: "#boom" });
      check("handler fixture starts clean", (await tab.eval("document.getElementById('cantle-error') === null")) === true);
      await tab.click("#boom");
    }
    await tab.waitFor("document.getElementById('cantle-error') !== null", { timeout: 10000, label: `${fixture} overlay` });
    const text = await tab.text("#cantle-error-text");
    check(`${label}: overlay appears`, text.includes("panic: attempt to divide by zero"), JSON.stringify(text.slice(0, 120)));
    check(`${label}: overlay names file and position`, new RegExp(`${fixture}\\.cnt:\\d+:\\d+`).test(text), JSON.stringify(text.slice(0, 200)));
    const expectedSource = fixture === "runtime_error" ? "total / (count - 3)" : "10 / zero";
    check(`${label}: overlay includes the source line`, text.includes(expectedSource), JSON.stringify(text.slice(0, 200)));
    const expectedTitle = fixture === "runtime_error" ? "Cantle failed to run" : "Cantle runtime error";
    check(`${label}: overlay title names the failure`, (await tab.text("#cantle-error-title")) === expectedTitle, await tab.text("#cantle-error-title"));
    check(`${label}: error is listed in cantleWeb.errors()`, (await tab.eval("window.cantleWeb.errors()")).length === 1);
    if (fixture === "runtime_error") {
      check("stdout printed before the error is kept", (await tab.eval("window.cantleWeb.output()")).includes("3 items, computing an average of zero items"));
      await shot(tab, "error_overlay");
    } else {
      await shot(tab, "error_overlay_handler");
    }
    // Dismissing the overlay clears it.
    await tab.click("#cantle-error button");
    check(`${label}: overlay can be dismissed`, (await tab.eval("document.getElementById('cantle-error') === null")) === true);
    await tab.close();
  }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------
const fixtureDir = await mkdtemp(join(tmpdir(), "cantle-verify-"));
let server = null;
let browser = null;
let failed = false;
try {
  await mkdir(HERE, { recursive: true });
  server = await startServer({ "/__verify__": fixtureDir });
  const base = `http://127.0.0.1:${PORT}`;
  console.log(`serving ${ROOT} at ${base}`);
  console.log(`cantle binary: ${CANTLE}${existsSync(CANTLE) ? "" : " (missing)"}`);
  browser = await launchChromium(CHROMIUM_PORT);

  await verifyHello(browser, base);
  await verifyCounter(browser, base);
  await verifyTodo(browser, base);
  await verifySpa(browser, base);
  await verifyFetch(browser, base);
  await verifyDebug(browser, base);
  await verifyFixtures(browser, base, fixtureDir);
} catch (err) {
  failed = true;
  console.error(`\nverification aborted: ${err && err.stack ? err.stack : err}`);
} finally {
  if (browser) stopChromium(browser);
  if (server) server.close();
  await rm(fixtureDir, { recursive: true, force: true });
}

const passed = results.filter((r) => r.ok && !r.skipped).length;
const skipped = results.filter((r) => r.skipped).length;
const failures = results.filter((r) => !r.ok);
console.log(`\n${passed} checks passed, ${failures.length} failed, ${skipped} skipped`);
if (failures.length > 0) {
  for (const f of failures) console.log(`  FAIL [${f.section}] ${f.name}`);
}
process.exit(failed || failures.length > 0 ? 1 : 0);
