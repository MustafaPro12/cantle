# Cantle Playground

A static web page that runs Cantle in the browser. The tree-walking interpreter (`cantle-interp`) is compiled to WebAssembly and runs in a Web Worker, so you can write a fragment, a whole program or a file of `test` blocks, press **Run**, and see standard output, the value of the last expression, the result of every test and diagnostics with line and column numbers — without a server, an account or a build step. Nothing you type leaves the browser.

![Fibonacci example](verify/verify-fibonacci.png)

## Try it

```sh
cd playground
python3 -m http.server 8766
# open http://localhost:8766/
```

A static server is required: browsers refuse to fetch a `.wasm` file and refuse to start a Worker from a `file://` page. Any static host works; the folder is self-contained and uses only relative paths, so it can be served as-is from GitHub Pages (or any sub-path) without extra configuration.

## What is on the page

| Part | What it does |
|---|---|
| Editor | Line-number gutter, syntax-neutral monospace textarea, Tab / Shift+Tab indent and dedent (4 spaces), auto-indent and bracket pairing for `{ ( [`, Enter between a matching pair opens an indented body, `}` on its own line dedents, `Ctrl+Enter` / `Cmd+Enter` runs. The gutter marks the first error line in red. |
| Output | A status badge (`ok` / `failed` / `stopped`), mode and timing, standard output, the fragment value with its type (`⇒ "…" : String`), standard error, the full diagnostic block for syntax, module, runtime, panic and exit failures, and warnings. |
| Examples | Nine embedded programs (Fibonacci, FizzBuzz, enums and `Result`, matrix multiply, an expression calculator, a Turkish tour of structs/enums/impl, "Merhaba, dünya", a fragment with no `main`, and the compiler's own language test suite). Choosing one loads it and runs nothing. |
| Share link | The editor's content is mirrored into the URL as `#code=<base64url>` (also `#example=<id>` is accepted as a short link that opens one of the examples). **Copy link** copies it; opening the link restores the source. The link is computed in the page and never sent anywhere. |
| Stop | Each run happens in a worker. **Stop** terminates the worker; the next **Run** starts a fresh one. An endless loop is stopped this way, and a running program cannot freeze the page. |
| Theme | Light and dark, remembered in `localStorage`, defaulting to the OS preference. |

The source kinds are the same three the CLI understands:

- **fragment** — statements and a final expression, like `cantle eval`; the value of the last expression is reported.
- **module** — items and a `fn main`, which is called.
- **test file** — `test "name" { ... }` blocks with no `main`; every test runs and the report (`N passed, M failed`) is printed.

## Files

```text
playground/
  index.html               the page (markup and CSS, no framework)
  app.js                   editor, gutter, share links, console rendering, worker lifecycle
  worker.js                loads cantle_playground.wasm and runs one source string per message
  cantle_playground.wasm   the interpreter, prebuilt (1,094,623 bytes, wasm-opt -Oz)
  verify/                  headless Chromium screenshots taken from the running page
  crate/                   the Rust crate that builds the wasm module (and a native CLI)
```

## The engine: `playground/crate`

`playground/crate` is its own Cargo workspace with one package, `cantle-playground`. It depends on the compiler by path (`../../compiler/crates/cantle-{diag,parser,interp}`) and does not use the compiler's CLI. The same crate builds three things:

```text
src/lib.rs        run_source() -> Outcome, to_json(), and (wasm only) the C ABI
src/examples.rs   the nine embedded examples and their JSON metadata
src/bin/cantle-play.rs   a native CLI: cantle-play file.cnt  (or - for stdin)
tests/playground.rs      21 integration tests
```

`run_source` classifies the source (fragment, module or test file), runs it, and returns an `Outcome`: `ok`, `mode`, `stdout`, `stderr`, `value`, `value_type`, `error` (`kind`, `message`, `line`, `col`, `rendered`), `warnings` and `duration_ms`. Failure kinds are `syntax`, `module`, `runtime`, `panic`, `exit`, `tests` and `no-main`. `to_json` serialises it for the page:

```json
{ "ok": true, "mode": "fragment", "stdout": "", "stderr": "", "value": "42",
  "valueType": "Int", "error": null, "warnings": [], "durationMs": 0.31 }
```

### Tests and native CLI

```sh
cd playground/crate
cargo test --release                  # 21 tests
cargo run --release --bin cantle-play -- path/to/program.cnt   # or `-` for stdin
```

The tests cover fragments, modules, test files, every failure kind with line/column, panics, `std.env.exit`, the output limit, JSON shape and escaping, and that every embedded example runs. On native targets `stdout`/`stderr` in the `Outcome` are empty because the program writes to the process's own streams; the wasm build captures them.

### Building the wasm module

```sh
rustup target add wasm32-unknown-unknown
cd playground/crate
CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=symbols \
  cargo build --release --target wasm32-unknown-unknown --lib
```

The module is copied next to `index.html` as `cantle_playground.wasm`. `.cargo/config.toml` sets `-C link-arg=-zstack-size=8388608` for `wasm32-unknown-unknown`: the interpreter is recursive, and the default 1 MB WebAssembly shadow stack runs out long before the browser's native stack does. The stack is zero-initialised memory, not data in the file, so the extra size costs nothing on disk. `panic = "abort"` and `strip` are passed through the environment rather than the manifest because `cargo test --release` needs unwinding.

Optionally shrink the file with Binaryen's `wasm-opt` (an external tool; the build does not require it):

```sh
wasm-opt -Oz --enable-bulk-memory --enable-bulk-memory-opt \
  --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
  --enable-reference-types --enable-multivalue --strip-debug --strip-producers \
  target/wasm32-unknown-unknown/release/cantle_playground.wasm \
  -o ../../cantle_playground.wasm
```

The checked-in module is 1,094,623 bytes after `wasm-opt -Oz` (the interpreter gained tensors, DOM support and UI builtins since the first build).

### The C ABI the page uses

Exports (wasm32 only):

| Export | Meaning |
|---|---|
| `pg_alloc(len) -> ptr` / `pg_free(ptr, len)` | allocate/free a buffer for passing a source string in |
| `pg_run(ptr, len) -> json_len` | run UTF-8 source; returns the byte length of the JSON result |
| `pg_result_ptr() -> ptr` | pointer to that JSON (or to the example list after `pg_examples`) |
| `pg_examples() -> json_len` | serialise the embedded example list (`id`, `title`, `kind`, `blurb`, `source`) |
| `pg_limit_hit() -> 0/1` | 1 when the last run stopped because output exceeded the cap |
| `pg_output_limit() -> bytes` | the cap, 1 MiB |
| `cantle_host_write(ptr, len, stream)` | the capture sink the interpreter calls; `stream` 0 = stdout, 1 = stderr |

Imports (module `env`):

| Import | Meaning |
|---|---|
| `cantle_host_now_ms() -> f64` | the clock for `std.time.now_ms` / `now_ns`; the worker returns `Date.now()` |
| `cantle_host_write(ptr, len, stream)` | called by the interpreter's `print`/`println`/`eprintln`; forwarded to the module's own export |

### Worker protocol

`worker.js` posts `{ type: 'ready', examples }` after the module loads and then answers each `{ type: 'run', id, source }` with `{ type: 'result', id, result, dead }`, where `result` is the JSON above and `dead` is true when the instance trapped and must not be reused. A load failure produces `{ type: 'fatal', message }`. `instantiateStreaming` is tried first and the worker falls back to `arrayBuffer()` + `instantiate` when the server does not label `.wasm` as `application/wasm`.

The page keeps one worker for normal runs. A trap marks it dead and the next run creates a new one; **Stop** terminates it outright. `window.cantlePlayground` exposes `{ state, run, stop, setSource }` for the console.

## Limits

These are honest boundaries of the browser build, not bugs:

- **No operating system.** Files, sockets, HTTP servers, environment variables, processes, standard input and `std.time.sleep_ms` are not available. Calls such as `std.env.set_var`, `std.env.getpid` or `std.time.sleep_ms` report a clean runtime error (`... is not supported on this platform`); reading standard input returns an empty result. Pure standard-library modules (`std.math`, `std.string`, `std.cell`, `std.crypto`, …) work.
- **Output is capped at 1 MiB per run** (stdout and stderr together). Printing past the cap stops the program with a clear message instead of exhausting the tab's memory.
- **Recursion depth is 350** on wasm (1,000 on desktop). The limit is a compile-time constant in `cantle-interp`; beyond the browser's native stack the engine would trap instead of reporting `maximum call depth exceeded`, so the wasm build stops earlier.
- **Speed.** The interpreter is a tree-walking evaluator running in WebAssembly; expect roughly 3–6× the native run time. `List.push` is O(n) per call, so building a list with 8,000 pushes is O(n²) and takes hundreds of milliseconds; loops that print or push hundreds of thousands of times should use **Stop**.
- **A trap loses the worker.** Stack exhaustion inside a single native frame (not a Cantle call) or an out-of-memory abort traps the wasm instance; the page reports "interpreter trapped" and starts a fresh worker for the next run. An endless loop does not trap — it runs until **Stop** or the tab is closed.
- **Warnings are always empty.** The interpreter has a warnings channel, but it does not fill it yet.
- **Language edges worth knowing** (they are the language, not the playground): `"a" + "b"` is an error, string interpolation is `"{expr}"`; `assert_eq` needs `use std.test.assert_eq`; indexing past the end, dividing by zero and unwrapping `None` are panics, reported with the source line; `var` is required for a reassigned binding.
- **No persistence beyond the URL.** The editor remembers the theme in `localStorage`; the source lives in the URL fragment, which is not sent to the server.
- **`wasm-opt` is optional and external.** The checked-in module was shrunk with it; a plain `cargo build` produces a working module about 100 KB larger.

## Compiler changes for wasm32

`cantle-interp` is compiled for `wasm32-unknown-unknown` with small `cfg(target_arch = "wasm32")` additions only; native behaviour is unchanged.

| File | Change |
|---|---|
| `native.rs` | `NativeObj::Cell(RefCell<Value>)` variant (type name `Cell`, method → `crate::cell::method`) so `std.cell` works without a native handle |
| `builtins.rs` | `print`/`println`/`eprintln` go through `write_stream(bytes, to_stderr)`; on wasm that calls the imported `cantle_host_write`. `std.time.now_ms`/`now_ns` call `now_ms`/`now_ns`, which on wasm call the imported `cantle_host_now_ms` |
| `sys.rs` | `std.io.eprint` uses `write_stream(.., true)` (it used to write directly to the process stderr, which does not exist on wasm). `std.sys.getpid`, `std.time.sleep_ms`, `std.env.set_var`, `std.env.remove_var` return a clean "not supported on this platform" error on wasm |
| `interp.rs` | `MAX_CALL_DEPTH` is 1,000 natively and 350 on wasm32 |

The compiler crates still emit a handful of pre-existing dead-code/unused warnings when compiled for wasm (HTTP and network modules compiled out); the playground crate itself builds without warnings.

## Verification

Screenshots in `verify/` were taken with headless Chromium against the running page (`python3 -m http.server`), driving real clicks and typing:

| File | Shows |
|---|---|
| `verify-fibonacci.png` | the Fibonacci example after Run: stdout, timing, `ok` badge, dark theme |
| `verify-error.png` | a hand-edited program indexing past the end: panic with line 3, column 22, the gutter marking line 3, the example selector showing **Custom** |
| `verify-stop.png` | an endless `while true` loop stopped with **Stop**: `stopped` badge, "The worker running the program was terminated", the auto-indented program |
| `verify-tests-light.png` | the language test suite in light theme: `tests` mode, 17 passed / 0 failed |

Also checked by hand in the same session: the nine examples load and run, Share link restores the source after a reload (selector shows **Custom**, source is the shared text), Stop kills the worker and the next Run starts a new one, and the editor's indent / auto-close / dedent flow produces balanced code.
