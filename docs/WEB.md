# Cantle for the web

`cantle build --target web` compiles a Cantle program into **one self-contained HTML file**.
Open that file in a browser and the program runs: no server, no build tool, no
`node_modules`, no network. The page carries everything it needs — a small JavaScript
loader, the Cantle interpreter compiled to WebAssembly (about 1 MB), and your program's
source code.

```sh
cantle build --target web examples/web/hello
# built examples/web/hello/dist/index.html (1447875 bytes; target web, 1 module(s), runtime 1061719 bytes, program 2988 bytes)
```

```cantle
use std.dom.*
use std.io.println

fn main() {
    set_html(query_selector("#app"), "<button id='go'>Click me</button><p id='out'>Not clicked.</p>")
    let clicks = std.cell.new(0)
    on_event(query_selector("#go"), "click", |event| {
        let n = clicks.update(|c| c + 1)
        set_text(query_selector("#out"), "Clicked {n} time(s).")
        println("click {n} ({event.kind})")
    })
}
```

Save that as `hello.cnt`, run `cantle build --target web hello.cnt`, open `hello.html`.

## Quick start

```
cantle build [--target web] [file.cnt | project-dir] [options]
```

| Option | Meaning |
| --- | --- |
| `--target web` or `--target wasm32-web` | Build a browser page. `web` is the short name, `wasm32-web` the explicit one; they are the same target. |
| `-o PATH`, `--output PATH`, `--output=PATH` | Write the HTML to `PATH` (a directory path is created if needed). |
| `--title TEXT` | Set the page's `<title>`. Default: the package name for a project, or the file name without extension for a single file. HTML-special characters are escaped. |
| `--minify` | Shrink the output: strips HTML comments and blank lines, and JavaScript comments and indentation. Your Cantle source is never altered, so error line numbers stay correct. Saves roughly 6 KB. |
| `--runtime PATH` | Use a different runtime `.wasm` file instead of the built-in one (see [Rebuilding the runtime](#rebuilding-the-runtime)). |

`cantle build --help` shows the native options and a **WEB TARGET** section with these
options. `cantle build --print-targets` lists `web` next to the native targets.

**What input can I give it?**

- A **project directory** (or nothing — the current directory is used): the directory
  must contain `Cantle.toml`. The entry file is the one named in `[package].entry`
  (default `src/main.cnt`). The output goes to `dist/index.html` inside the project.
- A **single `.cnt` file**: the output goes next to where you run the command, named after
  the file (`hello.cnt` → `hello.html`), unless you pass `-o`.

**What gets bundled?** Everything your program imports: local modules (`use app.counter`),
path dependencies from `Cantle.toml` (`packages/json` in the todo example), and the entry
file itself. They travel inside the HTML as a small in-memory file system, so `use`
statements work in the browser exactly as they do on the desktop. Imports are resolved
at build time; a missing module is a build error, not a blank page.

**Running the result.** Double-click the HTML file, or serve the folder with any static
server (`python3 -m http.server`). Use `http://localhost:...` rather than `file://` when
your program needs `fetch` or `localStorage`: browsers restrict both on `file://` origins
(see [Limits](#limits-and-things-to-know)).

## What the page contains

The generated page is a normal HTML document with three payloads at the end of `<body>`:

```html
<div id="app"></div>
<script id="cantle-wasm" type="application/octet-stream">…base64 WebAssembly…</script>
<script id="cantle-bundle" type="application/octet-stream">…base64 program bundle…</script>
<script>…loader…</script>
```

- `#app` is an empty container waiting for your `main()`. Your program fills it (with
  `set_html(query_selector("#app"), ...)`, or by building nodes with `create_element`).
  You may also put static markup in `#app` — it is there from the first paint, before the
  runtime has even started, which is a good place for a loading message.
- `#cantle-wasm` and `#cantle-bundle` are the two base64 payloads. Keeping them as
  `application/octet-stream` scripts means the page works from `file://` without CORS
  complaints and needs no extra files.
- The loader decodes both, instantiates the module and calls the interpreter's entry
  point. When `main()` returns, the page stays alive: DOM events and timers keep calling
  back into the interpreter.

### stdout: `#cantle-console`

`println`, `print` and `std.io` output go to the element with `id="cantle-console"` if
your page has one. It is plain text (the runtime appends text, not HTML), so give it
`white-space: pre-wrap` if you want the line breaks kept — the built-in stylesheet already
does that for `#cantle-console`. The `hello` example ends its markup with:

```html
<pre id="cantle-console" aria-live="polite"></pre>
```

If your page has no `#cantle-console`, output is kept in memory and shown in the developer
console described next.

### The developer console

A collapsible panel with your program's stdout. It is hidden by default and can be opened
in two ways:

- **Add `?debug` to the page URL** (`index.html?debug`, or `index.html?debug#/about` for a
  hash-routed page). The panel opens on load. This is the switch to use while developing.
- **The "Cantle console" button** — a small floating button in the bottom-right corner.
  It appears when the page has no `#cantle-console` element (or always, with `?debug`),
  so end users of a page that shows its own output never see it.

The panel has **Clear** and **Hide** buttons, and keeps the last 256 KiB of output.

From JavaScript (or the browser's own DevTools) you can drive it directly:

| `window.cantleWeb` member | What it does |
| --- | --- |
| `output()` | Everything written to stdout so far (string). |
| `logs()` | `std.web.console_log/warn/error` entries as `{level, text}` (`level` 0, 1, 2). Keeps the last 200. |
| `errors()` | Runtime errors as `{title, text}`. Normally empty. |
| `showDevtools()` / `hideDevtools()` | Open or close the developer console panel. |
| `reload()` | Reload the page. |

### Errors

**Build-time errors** (syntax, unknown names, type errors) are reported by the CLI before
any HTML is written, with the file, line and column, exactly like a native build:

```
error: expected expression
 --> examples/web/hello/src/main.cnt:12:9
```

**Runtime errors** (for example division by zero, an out-of-range index, or exceeding the
time budget) appear in a red overlay pinned to the top of the page. The overlay shows the
message, `file:line:column` and the offending source line:

```
Cantle failed to run                                        [Dismiss]
runtime error: division by zero
  --> examples/web/verify/fixtures/runtime_error.cnt:10:19
   |
10 |     let average = total / (count - 3)
   |                              ^
```

The overlay can be dismissed and the rest of the page keeps working. An error inside an
**event handler** is shown the same way, titled "Cantle runtime error", and does not take
the page down: the next click or timer still runs. `window.cantleWeb.errors()` lists what
was shown.

## Writing browser code in Cantle

Everything in the [language reference](reference/Cantle-Language-Reference.md) applies; a few habits make browser code
easier:

- **Shared state lives in a cell.** Closures capture variables by value, so a handler that
  increments a plain `let` would see a stale copy each time. `std.cell.new(value)` gives
  you a box that closures share: `cell.get()`, `cell.set(v)`, `cell.update(|v| v + 1)`
  (which returns the new value). The examples use one cell per piece of state.
- **A handler takes zero or one parameter.** With one, it receives an `Event` value
  (`event.kind`, `event.target`, `event.key`, `event.value`). With zero, it is simply
  called with no arguments: `on_event(btn, "click", || println("hi"))`.
- **Text is never interpreted.** `set_text`, `set_value`, `set_attribute` and
  `create_text_node` are safe for any string. `set_html` parses its argument as HTML: use
  it for markup you wrote yourself, and escape untrusted text (user input, fetched data)
  before putting it in a template — or insert it with `set_text`.
- **Strings are literal.** Normal Cantle strings have no backslash escapes; raw strings
  `r###"..."###` are the convenient way to embed CSS or HTML. Use single quotes for HTML
  attributes inside double-quoted Cantle strings, as in the example above.

## `std.dom` — the document

`use std.dom.*` gives you the DOM. Elements are passed around as integer handles (`Int`);
`0` means "nothing found" and every function tolerates it, so a missing element turns
into a no-op instead of a crash. Handles stay valid as long as the element is in the
document; after `remove` or `clear` the old handle simply stops matching anything.

### Finding and creating

| Function | Returns | Notes |
| --- | --- | --- |
| `body()` | `Int` | The `<body>` element. |
| `query_selector(selector)` | `Int` | First element in the document matching a CSS selector, or `0`. |
| `query_selector_in(root, selector)` | `Int` | First match inside `root`. |
| `get_element_by_id(id)` | `Int` | Element with that `id`, or `0`. |
| `create_element(tag)` | `Int` | A new, detached element (`"div"`, `"li"`, `"button"`, …). |
| `create_text_node(text)` | `Int` | A new, detached text node. |

### Building and changing the tree

| Function | Notes |
| --- | --- |
| `append_child(parent, child)` | Adds `child` as the last child of `parent` (moves it if it was elsewhere). |
| `remove(el)` | Detaches `el` from its parent. |
| `clear(el)` | Removes all children of `el`. |
| `set_text(el, text)` | Replaces the element's text (safe for any string). |
| `get_text(el)` | The element's text content. |
| `set_html(el, html)` | Replaces the element's children with parsed HTML. |
| `get_html(el)` | The element's inner HTML. |

### Attributes, classes and styles

| Function | Notes |
| --- | --- |
| `set_attribute(el, name, value)` | |
| `get_attribute(el, name)` | `""` when the attribute is absent. |
| `remove_attribute(el, name)` | |
| `add_class(el, class)` / `remove_class(el, class)` | |
| `toggle_class(el, class)` | Returns `Bool`: `true` if the class is now present. |
| `set_style(el, css)` | Replace the inline style with a whole declaration list, e.g. `"color: red; display: none"`. |
| `set_style(el, property, value)` | Set one property, e.g. `set_style(el, "display", "none")`; an empty value removes it. |

### Forms

| Function | Returns | Notes |
| --- | --- | --- |
| `get_value(el)` | `String` | The current value of an `<input>`, `<select>` or `<textarea>`. |
| `set_value(el, value)` | | |
| `get_checked(el)` | `Bool` | For checkboxes and radio buttons. |
| `set_checked(el, checked)` | | |
| `focus(el)` | | Moves keyboard focus to the element. |

### Events

| Function | Notes |
| --- | --- |
| `on_event(el, event, handler)` | Calls `handler` when `event` fires on `el` (`"click"`, `"input"`, `"change"`, `"submit"`, `"keydown"`, …). |
| `off_event(el, event, handler)` | Removes a handler. Pass the same function or closure you registered. |

Handlers may be a named function (`fn on_click(event: Event) { … }`) or a closure. A
handler that takes one parameter receives an `Event`:

| `Event` field | Type | Value |
| --- | --- | --- |
| `kind` | `String` | The event type, e.g. `"click"`. |
| `target` | `Int` | Handle of the element the event was dispatched on. |
| `key` | `String` | For keyboard events, the key (`"Enter"`, `"a"`, …); otherwise `""`. |
| `value` | `String` | The target's `value` at the time of the event (useful for `"input"`). |

**One handler per function, not per element.** Handlers are registered by *value*: the
same function or closure registered twice gets the same id, and handler registrations live
for the whole life of the page. That makes **event delegation** the natural style for
lists: put one listener on the list container, and read the clicked row from
`event.target`:

```cantle
// Rows are added and removed later; one listener on the container handles them all.
on_event(query_selector("#todo-list"), "click", |event| {
    if get_attribute(event.target, "data-action") == "delete" {
        match get_attribute(event.target, "data-id").parse_int() {
            Some(id) => {
                remove_todo(todos, id)
                refresh()
            }
            None => {}
        }
    }
})
```

(This is exactly what the todo example does: every row's buttons carry `data-action` and
`data-id` attributes, and one listener on `#todo-list` reads them. See
[`examples/web/todo/src/main.cnt`](../examples/web/todo/src/main.cnt).)

Registering a fresh closure per row inside a loop would pile up listeners that can never
be removed — avoid it.

## `std.web` — the browser

`use std.web.*` gives you the platform outside the document.

| Function | Returns | Notes |
| --- | --- | --- |
| `alert(message)` | | Blocking message box. |
| `confirm(message)` | `Bool` | Blocking yes/no box; `true` for OK. |
| `console_log(a, b, …)` | | Writes to the browser console; values are converted to text and joined like `print`. Also kept in `window.cantleWeb.logs()`. |
| `console_warn(…)`, `console_error(…)` | | Same, at warning and error level. |
| `set_timeout(fn, ms)` | `Int` | Calls `fn()` once after `ms` milliseconds. Returns a timer id. |
| `set_interval(fn, ms)` | `Int` | Calls `fn()` every `ms` milliseconds. Returns a timer id. |
| `clear_timer(id)` | | Cancels a timeout or interval. |
| `fetch(url [, method, body, content_type])` | `Int` | Starts an HTTP request and returns a handle immediately. See below. |
| `poll(handle)` | `Option<Result<Response, String>>` | `None` while the request is in flight; then the answer or an error message. |
| `local_storage_get(key)` | `String` | `""` when the key is missing. |
| `local_storage_set(key, value)` | | |
| `local_storage_remove(key)` | | |
| `local_storage_clear()` | | Empties this origin's storage. |
| `location_hash()` | `String` | The part of the URL after `#`, including the `#` (`""` if none). |
| `set_location_hash(hash)` | | Navigates to a hash route; fires `hashchange`. |
| `push_state(path)` / `replace_state(path)` | | Change the URL path without reloading (for history-API routing on a server that rewrites to `index.html`). |
| `set_title(title)` | | Sets `document.title`. |
| `window_on_event(event, handler)` | | Listens on `window` (`"hashchange"`, `"resize"`, `"keydown"`, …). |
| `window_off_event(event, handler)` | | Removes a window listener. |

### Timers

```cantle
let countdown = std.cell.new(5)
let timer = std.cell.new(-1)
timer.set(set_interval(|| {
    let left = countdown.update(|n| n - 1)
    set_text(query_selector("#status"), "{left} seconds left")
    if left <= 0 {
        clear_timer(timer.get())
    }
}, 1000))
```

`set_timeout` and `set_interval` take the callback first and the delay in milliseconds
second. `clear_timer` accepts either kind of id. Callbacks run on the page's normal
event loop; they can read and write the DOM freely.

### `fetch` and `poll`

Browser requests are asynchronous, and Cantle has no threads to block on. So `fetch`
starts a request and returns a handle at once; your program checks the handle with
`poll`, usually from a timer:

```cantle
use std.web.*
use std.io.println

let handle = std.cell.new(0)
let ticks = std.cell.new(0)
let timer = std.cell.new(-1)

let tick = || {
    let n = ticks.update(|c| c + 1)
    match poll(handle.get()) {
        Some(result) => {
            match result {
                Ok(resp) => {
                    set_text(query_selector("#out"), "HTTP {resp.status} from {resp.url}")
                    println("fetched {resp.url} -> {resp.status}")
                }
                Err(message) => set_text(query_selector("#out"), "Request failed: {message}")
            }
            clear_timer(timer.get())
        }
        None => {
            if n >= 150 {            // 15 s at 100 ms per tick
                set_text(query_selector("#out"), "Timed out")
                clear_timer(timer.get())
            }
        }
    }
}

fn main() {
    handle.set(fetch("https://jsonplaceholder.typicode.com/todos/1"))
    timer.set(set_interval(tick, 100))
}
```

- `fetch(url)` is a `GET`. `fetch(url, "POST", body, "application/json")` sends a body
  with a content type; the method is upper-cased for you.
- `poll` returns `None` until the browser reports back, so keep polling (100 ms is
  plenty) and stop when you get `Some`. Put a deadline on it, as above: a request to an
  unreachable host can hang for a long time before the browser gives up.
- `Ok(resp)` means the server answered — **any** HTTP status, including 404 or 500.
  `resp.ok` is `true` only for 2xx. `Err(message)` means no answer at all: offline, DNS
  failure, connection refused, or **blocked by CORS**.
- `Response` fields:

  | Field | Type | Meaning |
  | --- | --- | --- |
  | `status` | `Int` | HTTP status code. |
  | `ok` | `Bool` | `true` when `200 <= status < 300`. |
  | `body` | `String` | The response body as text. |
  | `url` | `String` | The final URL after redirects. |

- **CORS:** the browser only lets a page read a cross-origin response if the server sends
  `Access-Control-Allow-Origin`. Public APIs such as `jsonplaceholder.typicode.com` do;
  many others do not, and for those `poll` reports `Err("Failed to fetch")` (the browser
  deliberately hides the reason). That is a browser rule, not a Cantle error. The
  `fetch_demo` example shows the failure path: a 404 URL, an unreachable host, and a
  clear message in the page for each, with the program still running afterwards.
- A response is read as **text**. Use the `json` package (`packages/json`) to parse it —
  see the todo and fetch examples. There is no binary/streamed response access.

## Recipes

### Event delegation

```cantle
on_event(query_selector("#list"), "click", |event| {
    let action = get_attribute(event.target, "data-action")
    if action == "delete" {
        let id = get_attribute(event.target, "data-id")
        delete_item(id)
    }
})
```

### A shared counter

```cantle
let count = std.cell.new(0)
let label = query_selector("#value")
on_event(query_selector("#inc"), "click", || {
    let n = count.update(|c| c + 1)
    set_text(label, "{n}")
    if n < 0 { add_class(label, "negative") } else { remove_class(label, "negative") }
})
```

### Saving to `localStorage`

```cantle
fn load_items() -> List<String> {
    let raw = local_storage_get("myapp.items")
    if raw == "" { return [] }
    // parse `raw` (the todo example stores JSON from the json package)
}

local_storage_set("myapp.items", json.stringify(value))
```

Storage is per origin (scheme + host + port) and survives reloads. It is unavailable on
`file://` pages in some browsers — wrap reads so an empty result is treated as "no saved
data" (as above) and the page still works.

### Hash routing (single-page app)

```cantle
fn route() {
    let path = location_hash()
    if path == "" or path == "#/" {
        set_html(query_selector("#view"), "<h1>Home</h1>")
        set_title("Home - My App")
    } else if path == "#/about" {
        set_html(query_selector("#view"), "<h1>About</h1>")
        set_title("About - My App")
    } else {
        set_html(query_selector("#view"), "<h1>Not found</h1>")
        set_title("Not found - My App")
    }
}

fn main() {
    window_on_event("hashchange", || route())
    route()
}
```

Hash routes work from `file://` and from any static host without server configuration;
links are ordinary `<a href="#/about">` anchors, and Back/Forward work. The `spa` example
builds on this with navigation buttons that call `set_location_hash`, an active-link
style, and a 404 view that echoes the unknown path as escaped text.

### A click counter with no HTML strings at all

```cantle
fn main() {
    let app = query_selector("#app")
    let button = create_element("button")
    set_text(button, "Add one")
    let out = create_element("p")
    set_text(out, "0")
    append_child(app, button)
    append_child(app, out)
    let n = std.cell.new(0)
    on_event(button, "click", || set_text(out, "{n.update(|c| c + 1)}"))
}
```

## Limits and things to know

- **Single-threaded, interpreted.** Programs run on a tree-walking interpreter inside
  WebAssembly: plenty fast for UI logic and small data crunching, not for heavy numeric
  work. There are no threads.
- **Time budgets.** To keep a runaway loop from freezing the tab, the runtime enforces a
  wall-clock budget: 5 seconds for `main()` and 2 seconds for each event handler or timer
  callback. Exceeding it raises `execution time limit exceeded (…): possible infinite loop`
  as a normal runtime error (overlay with the position; a handler error leaves the page
  alive). Long work should be split across timers.
- **No native-only facilities.** No TCP sockets, no real files, no processes, no clock
  beyond what the browser gives you. `std.http.serve` returns an error on the web target
  ("web builds have no TCP sockets"); `fetch` is the way to talk to servers. A library
  that only uses pure computation, strings, lists, maps, `std.cell` and `std.dom` /
  `std.web` ports to the browser unchanged.
- **`std.dom` and `std.web` are web-only.** Building for a native target still compiles
  such a program, but calling one of these functions there fails at run time with
  `` `std.dom` is only available in web builds; build the page with `cantle build --target web` ``.
  Keep browser code in its own module (like `counter.cnt` in the counter example) if you
  share a project between native and web entry points.
- **Events are delivered in batches.** DOM and timer callbacks are queued and run together
  once per animation frame, before the browser paints. A click updates the page in the
  same frame — but a script that calls `element.click()` and immediately reads the DOM
  will see the old state until the next frame. `alert` and `confirm` block inside the
  handler that calls them, as usual.
- **Handlers live forever.** There is no automatic removal when elements disappear;
  registering inside a loop leaks listeners. Use delegation, and `off_event` when you
  really need to detach.
- **Number inputs.** `<input type="number">` reports `""` for anything that is not a
  number, so treat empty as "invalid" rather than as zero. (The temperature converter in
  the counter example does this.)
- **`set_html` does not sanitise.** Never pass user input or remote data to it without
  escaping `&`, `<`, `>` and quotes first; prefer `set_text`.
- **Output limits.** The `#cantle-console` text and the developer panel keep the last
  256 KiB; console logs keep the last 200 entries. `println` in a tight loop will not
  grow memory without bound, but old lines scroll away.
- **Page size.** Every page carries the same runtime: about 1.04 MB of WebAssembly, which
  is about 1.35 MB once base64-encoded inside the HTML. Your program adds a few
  kilobytes. See the size table below.
- **Strict Content-Security-Policy.** The page instantiates WebAssembly from bytes, which
  a CSP without `'wasm-unsafe-eval'` forbids. Normal static hosting needs no CSP at all.
- **No source maps, no dev server.** The page is the artifact. For debugging, `?debug`
  opens the console panel and the error overlay shows `file:line:column` pointing into
  your original `.cnt` files.

## Sizes

Measured on this repository (bytes; 1 MB = 1,048,576 bytes):

| Artifact | Bytes | Notes |
| --- | ---: | --- |
| `web-runtime/cantle_web_runtime.wasm` | 1,061,719 | The whole interpreter, DOM bridge included, after `wasm-opt -Oz`. |
| `examples/web/hello/dist/index.html` | 1,447,875 | 1 module, 2,988 bytes of program. |
| `examples/web/counter/dist/index.html` | 1,457,865 | 3 modules, 10,478 bytes. |
| `examples/web/spa/dist/index.html` | 1,457,389 | 1 module, 10,125 bytes. |
| `examples/web/fetch_demo/dist/index.html` | 1,491,400 | 2 modules, 35,628 bytes. |
| `examples/web/todo/dist/index.html` | 1,494,382 | 2 modules, 37,869 bytes. |

`--minify` trims about 6 KB from each page. Almost all of the size is the runtime, and it
compresses well over the wire (a gzip/brotli-enabled static host serves it far smaller
than the raw file size).

## Examples

All under [`examples/web/`](../examples/web/), each with a `Cantle.toml`, source in `src/`
and a committed build in `dist/index.html`:

| Example | What it shows |
| --- | --- |
| [`hello`](../examples/web/hello) | The smallest page: `set_html`, one button, one click handler, stdout in `#cantle-console`. |
| [`counter`](../examples/web/counter) | A multi-module project (`main.cnt` + `counter.cnt` + `temperature.cnt`): click counter with a negative style, and a Celsius ↔ Fahrenheit converter with validation. |
| [`todo`](../examples/web/todo) | A todo list saved in `localStorage`, using the `json` package as a path dependency, filters (all/active/done), and event delegation. |
| [`spa`](../examples/web/spa) | Hash routing with `hashchange`, three views plus a 404, active navigation state, `set_title` per route. |
| [`fetch_demo`](../examples/web/fetch_demo) | `fetch` + `poll` with a timeout against a public JSON API; graceful handling of 404 and network failure; pretty-printed JSON. |

Open [`examples/web/index.html`](../examples/web/index.html) for a gallery of all five with
screenshots and build commands.

The `examples/web/verify/` folder holds the headless-Chromium verification script
(`verify.mjs`) and the screenshots it produces (`hello.png`, `counter.png`, `todo.png`,
`spa.png`, `fetch_demo.png`, `fetch_error.png`, `debug.png`, `error_overlay.png`,
`error_overlay_handler.png`).

## How it works

```
your .cnt files ──cantle build──▶ bundle (CWEB) ─┐
web-runtime/cantle_web_runtime.wasm ─────────────┼─▶ one HTML file
web-runtime/page.html + runtime.js ──────────────┘
```

**The bundle.** `cantle build --target web` reads the entry file and every module and
dependency it imports, and packs them into one binary blob, format **CWEB v1**:

```
"CWEB"  u32 version(1)
str     build working directory     (so diagnostics show the same relative paths)
str     entry file path
opt-str project root, source dir, package name, package entry
u32     dependency count, then (name, directory) pairs
u32     file count, then (absolute path, source text) pairs
```

(`str` = `u32` byte length + UTF-8; `opt-str` = one presence byte + `str`.) The
interpreter reads modules out of this in-memory map instead of the disk — the same
interpreter, the same resolver, the same diagnostics as native builds. The bundle is
embedded as base64 in `#cantle-bundle`.

**The runtime.** [`web-runtime/`](../web-runtime) is a small Rust crate built for
`wasm32-unknown-unknown`. It links `cantle-interp` with a thin bridge: the exported
`wb_*` functions are the only way in and out.

| Export | Purpose |
| --- | --- |
| `wb_alloc(len)` / `wb_free(ptr, len)` | Reserve a buffer in wasm memory for the host to fill. |
| `wb_start(ptr, len) -> i32` | Load a bundle and run `main()`. `0` on success; on failure the diagnostic is pending. |
| `wb_dispatch(ptr, len) -> i32` | Deliver one event to one handler. `0` on success; `1` on a runtime error (pending diagnostic). |
| `wb_pending_len()` / `wb_pending_take(ptr, len)` | Read and clear the pending diagnostic text. |
| `wb_reset()` | Clear the program state (used by the tests). |
| `wb_api_version() -> i32` | `1`. The loader refuses a module with a different version. |
| `memory` | The module's linear memory (8 MB shadow stack configured in `.cargo/config.toml`). |

Four host imports, all under `env`:

| Import | Purpose |
| --- | --- |
| `cantle_host_now_ms() -> f64` | Monotonic clock, for the time budgets. |
| `cantle_host_write(ptr, len)` | stdout/stderr bytes. |
| `cantle_host_web(ptr, len, out_ptr, out_cap) -> i32` | One DOM or web operation: a request byte string in, a response byte string out (an integer or a string). |
| `cantle_host_web_take(ptr, len) -> i32` | Fetch the response bytes when they did not fit the first buffer. |

**The host.** `runtime.js` (about 840 lines, no dependencies) implements the other side:
it decodes the payloads, instantiates the module, and serves `cantle_host_web` with a
`switch` over the DOM and web operations. Elements cross the boundary as integer handles
(`0` none, `-1` window, `-2` document); the host keeps the handle → node table. Event
listeners on the page do not call into wasm directly: they push `{handler, kind, target,
key, value}` onto a queue, and a `requestAnimationFrame` pump delivers the batch, so many
DOM mutations in one handler cost one boundary crossing.

**Errors with positions.** Every interpreter error carries a `Span`; the bridge formats it
against the bundle's file map as `path:line:column` plus the source line, which is what
the overlay shows. Because the bundle keeps the original source, the positions are the
positions in your `.cnt` files.

### Rebuilding the runtime

The built module is committed at `web-runtime/cantle_web_runtime.wasm` and embedded into
the CLI at compile time (`include_bytes!`), so a normal `cargo build` of `cantle-cli`
needs no wasm toolchain. Rebuild it after changing `cantle-interp` (including the DOM
builtins in `compiler/crates/cantle-interp/src/web.rs`) or anything under `web-runtime/`:

```sh
cd web-runtime
./build.sh                 # cargo build --release --target wasm32-unknown-unknown
                           # + wasm-opt -Oz if wasm-opt is on PATH
cd ..
cargo build --release -p cantle-cli
cargo test -p cantle-cli --test web     # the CLI tests check the embedded wasm matches this file
```

`build.sh` copies `target/wasm32-unknown-unknown/release/cantle_web_runtime.wasm` to
`web-runtime/cantle_web_runtime.wasm`. Without `wasm-opt` the module is about 1.2 MB
instead of 1.04 MB; the page still works. `--runtime path/to/other.wasm` builds a page
against a different runtime without replacing the committed one (the runtime's
`wb_api_version` must be `1`).

`web-runtime/` is its own Cargo workspace (its own `Cargo.lock` and `target/`), so the
compiler workspace is unaffected. Its `cargo test` runs the runtime's tests natively (the
bridge functions are plain Rust and are exercised without a browser).

## Tests and verification

| What | Command | Result |
| --- | --- | --- |
| Runtime unit/integration tests | `cd web-runtime && cargo test --release` | 18 tests |
| CLI build tests | `cargo test -p cantle-cli --test web` | 19 tests |
| Interpreter tests (DOM builtins, budgets, bundle parsing) | `cargo test -p cantle-interp` | included in the crate's 127 tests |
| Headless Chromium | `node examples/web/verify/verify.mjs` | 132 checks |

**CLI tests** (`compiler/crates/cantle-cli/tests/web.rs`) build real pages with the
compiled `cantle` binary and inspect them: the embedded wasm equals the committed
`web-runtime/cantle_web_runtime.wasm`, the payload is a valid CWEB bundle, project modules
and path dependencies are included, `--title` escaping, `--minify` shrinks the file
without changing the payload, output is deterministic, `-o` creates directories, `--runtime`
is honoured, and the error cases (no `main`, syntax error with position, unknown options,
missing inputs, bad runtime files) exit with the right status. Two tests rebuild the
committed example pages and require them to be byte-identical to what is checked in, so
the examples cannot silently drift from the compiler.

**Headless Chromium** (`examples/web/verify/verify.mjs`, no npm dependencies — it talks
Chrome DevTools Protocol over Node's built-in WebSocket) starts a local static server for
the repository, opens every built example and checks the page as a user would:

- the page boots and `main()` has run (no overlay, no errors);
- clicking, typing and filtering produce the expected DOM text, classes, attributes and
  `localStorage` contents (counter arithmetic including negatives and invalid input,
  temperature conversion both ways, todo add/toggle/delete/filter/persistence across a
  reload, SPA routes and titles and Back/Forward, fetch success / 404 / network failure);
- stdout appears in `#cantle-console`; `?debug` opens the developer panel; the "Cantle
  console" toggle appears when a page has no console area;
- a deliberate runtime error in `main()` and one in a click handler each show the overlay
  with the right title, file, line and column; the page stays usable after Dismiss.

It writes the screenshots listed above into `examples/web/verify/` and prints
`N checks passed, M failed, K skipped`. Options: `--cantle path/to/cantle` (or
`CANTLE_BIN`) for the binary used to build the two error fixtures, `--port` for the
static server (default 8770), `--no-screenshots`. It expects Chromium at
`/usr/bin/chromium` (or `CHROMIUM`).

```sh
cargo build --release -p cantle-cli
node examples/web/verify/verify.mjs
```

## Troubleshooting

| Symptom | Cause and fix |
| --- | --- |
| Build error `unknown target ...` | Use `--target web` or `--target wasm32-web`. `--print-targets` lists the targets this compiler supports. |
| Build error: directory has no `Cantle.toml` | The project directory needs a manifest; or pass a single `.cnt` file instead. |
| Page is blank, overlay says "Cantle failed to run" | A runtime error in `main()`. The overlay shows the file, line and column. |
| Overlay "Cantle runtime error" after a click | An error inside an event handler; same detail. Dismiss it and the page keeps working. |
| `execution time limit exceeded` | A loop or call chain ran past 5 s (in `main`) or 2 s (in a handler). Break the work into timer callbacks or reduce it. |
| `std.dom is only available in web builds` | The program was run natively. Build it with `--target web` and open the HTML. |
| `fetch` gives `Err("Failed to fetch")` | Network down, unreachable host, or the server does not allow cross-origin requests (CORS). A 404 or 500 is reported as `Ok(resp)` with `resp.ok == false`, not as an error. |
| `localStorage` is empty after reload on `file://` | Some browsers give every `file://` page its own storage or block it. Serve the page over `http://localhost` instead. |
| Page shows "Nothing here yet" forever | `main()` finished without touching `#app`, or your script failed silently — check the console panel (`?debug`) for stdout and `window.cantleWeb.errors()`. |
| Output does not appear in my `#cantle-console` | The element must exist when output is written. Text written before it exists is held back and flushed to it when the next batch of events runs. |
