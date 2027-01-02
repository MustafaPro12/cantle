<div align="center">

# Cantle

**The one language without a garbage collector for AI, web, interfaces, games and native apps.**

Cantle Programming Language · 0.4.3 released — runs on Linux, macOS, Windows (CMD and PowerShell) and Termux · [ultrastudios-company.github.io/cantle](https://ultrastudios-company.github.io/cantle/)

</div>

---

Cantle is a new programming language that aims to combine Rust's GC-free memory safety and raw speed, C++'s closeness to the hardware, Python's readability and JavaScript's ease on the web in a single language. It comes with **Cantle UI**, a user-interface toolkit written from scratch, with embedded tensors and automatic differentiation for AI, and with **Cantle Bridge**, which lets you use other languages' libraries through one package experience.

> **Status:** Cantle programs run today. The `cantle` tool installs with one `curl` line (or `irm`/CMD on Windows) and provides `run`, `eval`, `test`, `repl`, `fmt`, `lsp`, a gradual static type checker that runs in `check` and, since 0.4.3, before every `run` and `test` (with `--no-check` to opt out), and that also proves `@noalloc` (`E0421`) and `with grad` (`E0503`) contracts and checks the shapes of `std.tensor` values at compile time (`E0501`), multi-file modules, a project and package manager with a registry of fifteen packages written in Cantle (AI: `tensor`, `ml`; server: `http`, `auth`, `db`; games: `game`; plus `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`), a server-side standard library, a native x86 backend (`cantle build`) with the CantleOS kernel, a single-file web target (`cantle build --target web`), and **Cantle UI** in `ui/` — a Rust toolkit with 47 widgets, paint effects, animation, damage-tracked rendering, a native window backend and a WebAssembly runtime, which Cantle programs drive through `use std.ui` and `cantle ui run`. Version 0.4.0 sped up the interpreter 2.4x–2.9x on call and loop benchmarks (54x on growing lists), 0.4.1 added compile-time tensor shape checking (`E0501`): a `matmul` whose inner dimensions do not agree, a broadcast that cannot align, a wrong rank or axis or a `reshape` that does not multiply out is now a compile error instead of a run-time failure, and 0.4.2 adds `std.py`, the Python bridge: a Cantle program imports a Python module, calls its functions and evaluates its expressions in one persistent `python3` session, with values and tensors crossing the boundary as data. The borrow checker, GPU kernels, embedded CPython with zero-copy tensors and an optimizing native backend for the whole language are still ahead; see the roadmap below for what each release delivers.

## Why Cantle?

- **No garbage collector.** No pauses, no GC thread, no heap scanning, no write barriers. Memory is managed through value semantics, ownership and deterministic destruction.
- **Safety without writing lifetimes.** `let` / `inout` / `sink` parameter modes and compiler-inferred lifetimes make everyday code safe without lifetime annotations.
- **First-class for AI.** `std.tensor` provides dense `f64` tensors with broadcasting, matrix multiplication, softmax and losses, and `std.grad` adds reverse-mode automatic differentiation; the `tensor` and `ml` packages build layers, optimizers and small neural networks on top. GPU kernels, SIMD and a static `grad` effect in the type checker are on the roadmap.
- **One language for every surface.** Web pages, native Windows/macOS/Linux apps, 2D/3D games, terminal tools and user interfaces with Cantle UI.
- **Other languages' libraries.** Packages from C/C++, Python, JavaScript/TypeScript, Rust, JVM, .NET and WASM are used behind one typed API via `cantle add`.
- **Tools born with the language.** `cantle new`, `build`, `run`, `test`, `bench`, `fmt`, `lsp`, `dbg`, `publish` are standard from day one.

## Cantle in 60 seconds

Cantle identifiers are Unicode. The samples below are copied verbatim from `examples/` and keep their Turkish identifiers.

```cnt
// merhaba.cnt
use std.io.print

fn main() {
    let ad = "dünya"
    print("Merhaba, {ad}!")
}
```

```cnt
// tur.cnt — the language at a glance
use std.io.print

struct Nokta { x: Float, y: Float }

impl Nokta {
    fn uzaklik(self, diger: Nokta) -> Float {
        let dx = self.x - diger.x
        let dy = self.y - diger.y
        (dx * dx + dy * dy).sqrt()
    }
}

enum Sekil {
    Daire(r: Float),
    Dikdortgen(w: Float, h: Float),
}

fn alan(s: Sekil) -> Float {
    match s {
        Daire(r)         => 3.14159 * r * r,
        Dikdortgen(w, h) => w * h,
    }
}

fn main() {
    let sekiller = [Daire(1.0), Dikdortgen(2.0, 3.0)]
    let toplam = sekiller.iter().map(alan).sum()
    print("Toplam alan: {toplam}")

    let a = Nokta(x: 0.0, y: 0.0)
    let b = Nokta(x: 3.0, y: 4.0)
    print("Uzaklık: {a.uzaklik(b)}")
}
```

Parameter modes: no copies, no surprises.

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }            // borrow: no copy
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) } // mutates
fn tuket(sink b: Tampon) -> List<u8> { b.veri }          // takes ownership

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b can no longer be used
    print("{n} bayt, {veri.len()} öğe")
}
```

## Roadmap

| Version | Target | Status |
|---|---|---|
| 0.1 "Spark" | Language core, GC-free memory model, `cantle` CLI, narrow standard library, first LSP | Delivered — lexer, parser, gradual type checker (`cantle check`), interpreter (`cantle run`), `cantle lsp` and `cantle fmt` |
| 0.2–0.3 | `region`, dynamic interfaces, wasm, package manager and registry, REPL, web target, Windows, Termux | Delivered — package manager and registry, interpreter REPL, single-file web target, Cantle UI from Cantle, Windows and Termux builds; a full debugger, C++ bridge and async/actors are still planned |
| 0.4 | Tensors, `grad`, static effects, interpreter speed, shape checking, Python bridge, type checking on every run | Delivered in 0.4.0–0.4.3 — `std.tensor`, `std.grad`, `tensor`/`ml` packages, compiler-checked `@noalloc` (`E0421`) and `with grad` (`E0503`), 2.4x–2.9x faster interpreter, compile-time tensor shapes (`E0501`), the `std.py` Python bridge, the type checker running before every `cantle run` and `cantle test` (`--no-check` opts out); GPU kernels, embedded CPython/DLPack and the borrow checker are still planned |
| 0.5 | **Cantle UI** desktop release | Prototype in `ui/` — headless Rust toolkit with renderer, 47 widgets, native window and web runtime |
| 0.6 | Game engine support, Cantle UI for web | Planned |
| 0.7–1.0 | Mobile, JVM/.NET bridges, stability, 1.0 | Planned |
For the full plan see the [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md). For what makes Cantle original, see [Distinctive Features](docs/design/Distinctive-Features.md).

## Running Cantle today

Install the `cantle` command. Linux, macOS and Termux (POSIX `sh`; a prebuilt release is downloaded when one exists, otherwise the compiler is built from source with Cargo):

```sh
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh
```

Windows 10/11 (64-bit), PowerShell:

```powershell
irm https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.ps1 | iex
```

Windows CMD:

```bat
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.cmd -o "%TEMP%\cantle-install.cmd" && "%TEMP%\cantle-install.cmd"
```

On Termux install `curl` first (`pkg install curl`); the installer detects Termux, downloads the arm64 Android build and adds `~/.cantle/bin` to `~/.bashrc`. On Termux, `cantle ui run` has no desktop window: render interfaces headlessly with `cantle ui render <file> --screenshot out.png` (or `--svg`, `--html`). See [`docs/INSTALL.md`](docs/INSTALL.md) for the Windows and Termux details.

Then write, run and share Cantle code:

```sh
cantle new hello && cd hello
cantle add json
cantle run
cantle test
cantle repl
```

Or work directly with the files in this repository:

```sh
cd compiler
cargo build --release
./target/release/cantle run ../examples/shapes.cnt
./target/release/cantle run ../examples/calculator.cnt -- "2 * (3 + 4) - 5 / 2"
./target/release/cantle run ../examples/modules/main.cnt     # three-file program
./target/release/cantle test tests/language.cnt
./target/release/cantle check ../examples/tur.cnt
./target/release/cantle ui run ../examples/ui/counter.cnt --screenshot counter.png
```

What works today:

- **Language.** The 0.1 subset — functions and closures, structs, enums and `impl` blocks, pattern matching, `Option`/`Result` with `?`, `let`/`var`, `inout`/`sink` parameters with move tracking, value semantics, `List`/`Map`/`Set`, string interpolation, `test` blocks and a small `std` library — executed by the interpreter.
- **Type checking.** `cantle check <file>` runs a gradual static type checker (`cantle-typeck`) after parsing: a written type annotation is enforced, unannotated bindings are inferred where obvious and are `Any` otherwise, and `Any` suppresses cascading errors. It reports undefined variables/functions/types/fields/methods/variants, wrong argument counts and types, return/assignment/binding mismatches, operator and condition errors, non-exhaustive `match`, `?` outside a `Result`/`Option` function, `break`/`continue`/`return` in the wrong place, duplicate definitions and unknown effect names, as `T0xxx` diagnostics. `--no-types` skips the checker and `--types-only` prints only type diagnostics. `cantle run` and `cantle test` run the checker first, on the entry file and every module it imports: a type error prints the diagnostics, runs nothing and exits 1, and a test file with type errors is reported as `FAILED (type errors)`; `--no-check` opts out. An unannotated `main` may end with a value of any type, because `run` discards it. See [`compiler/README.md`](compiler/README.md).
- **Modules.** Every `.cnt` file is a module. `use helpers`, `use ./util/text`, `use ../shared`, `use sub.mod`, `use json`, `use json.parse`, `use json.*`, `use ... as alias` and `pub use` all work; only `pub` items are visible outside a module, each file loads once, and missing modules, private items and cycles are reported with the file and line. See [`examples/modules/`](examples/modules/).
- **Projects and packages.** `cantle new`, `init`, `add`, `remove`, `install`, `list`, `search`, `update`, `info` and `publish` manage `Cantle.toml`, `Cantle.lock`, a local package cache (`~/.cantle/packages/<name>/<version>/`) and a registry (`packages/index.json`, local or fetched from a static URL).
- **Standard packages.** Fifteen packages written in Cantle under [`packages/`](packages/): `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`, the AI packages `tensor` and `ml`, the server-side `http`, `auth` and `db`, and the 2D game package `game`, each with tests (`cantle test` in the package directory) and doc comments.
- **Web pages.** `cantle build --target web [file.cnt|dir] [-o out.html]` turns a program into one self-contained HTML file that runs in the browser: the interpreter compiled to WebAssembly plus the program's modules, with `std.dom` and `std.web` for the page, timers, `fetch`, `localStorage` and hash routing. See [`docs/WEB.md`](docs/WEB.md) and [`examples/web/`](examples/web/).
- **REPL.** `cantle repl` evaluates statements line by line, keeps bindings, definitions and imports, loads project modules and installed packages, and has `:help`, `:load`, `:env`, `:clear` and `:quit`.

Diagnostics, CLI help and documentation are in English.

Status: 701 Rust tests pass in the compiler workspace and 257 in the UI workspace, 178 Cantle test blocks pass across the fifteen standard packages, 74 across the game examples and 8 across the UI examples; all 106 code blocks in the language reference parse without diagnostics, every parseable `.cnt` file in the repository type-checks with zero diagnostics, and fuzzing with thousands of damaged inputs produced no panic. The interpreter is a dynamic prototype guarded by a gradual type checker that runs before every `cantle run` and `cantle test`; the borrow checker and the full effect system do not exist yet, and native code generation (`cantle build`) covers a statically typed subset.

- [Installing Cantle](docs/INSTALL.md) — the `curl` installer, options, building from source, platforms
- [Projects, packages and modules](docs/PACKAGES.md) — manifest, lockfile, registry, publishing, `use` rules, standard packages
- [Standard packages](packages/) — `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`, `http`, `auth`, `db`
- [Compiler and interpreter](compiler/README.md) — crate map, CLI, supported language subset and limitations
- [Conformance report](compiler/CONFORMANCE.md) — the 106 reference blocks and deliberate deviations

## Server-side

Cantle runs HTTP servers with the interpreter. The standard library covers `std.net` (TCP listeners and streams, UDP sockets, DNS resolution), `std.http` (request and response builders, a routing `Server` with `:params`, middleware hooks and static files, `serve`, and a small client), `std.crypto` (SHA-256, SHA-1, MD5, HMAC-SHA256, PBKDF2-SHA256, Base64 and Base64url, hex, constant-time comparison, secure random bytes and tokens), `std.sys` (raw syscalls, `mmap`, `fork`/`exec`/`waitpid`, signals) and `std.cell` (shared mutable state for closures), on top of file, process, time and environment access in `std.fs`, `std.io`, `std.process`, `std.time` and `std.env`. Three packages build on them: [`http`](packages/http/README.md) (responses, HTML templates, query and form helpers, CORS, logging hooks), [`auth`](packages/auth/README.md) (PBKDF2-SHA256 password hashing, sessions, HS256 JWTs) and [`db`](packages/db/README.md) (JSON collection files with atomic writes).

```sh
./compiler/target/release/cantle serve examples/server/rest_api     # 127.0.0.1:8080
curl -i http://127.0.0.1:8080/tasks
curl -i -X POST http://127.0.0.1:8080/tasks -H 'Content-Type: application/json' -d '{"title":"write docs"}'
curl -i -X PATCH http://127.0.0.1:8080/tasks/1 -d '{"done":true}'
```

`cantle serve` is an alias for `cantle run`: a file, or a project directory (its `Cantle.toml` entry). The three examples under [`examples/server/`](examples/server/) are `rest_api` (8080, CRUD over JSON with validation and error statuses), `static_site` (8081, static files, templates and a custom 404) and `sse` (8082, server-sent events over a raw `std.net` socket).

- [Server-side guide](docs/SERVER.md) — the API of `std.net`, `std.http`, `std.crypto`, `std.sys` and `std.cell`, the packages, a verified curl transcript and the limits
- [packages/http](packages/http/README.md), [packages/auth](packages/auth/README.md), [packages/db](packages/db/README.md)

What works: HTTP/1.1 with keep-alive, routing with parameters, `before`/`after` hooks, static files with path-traversal protection, cookies, multipart and form parsing, JSON bodies, server-sent events. Limits: no TLS (terminate it in a reverse proxy), one request at a time in a single thread, no `std.thread` module, sessions in memory, and a single-process JSON-file database.

## AI

AI is part of the interpreter. `std.tensor` provides dense `f64` tensors with NumPy-style broadcasting, matrix multiplication, reductions, softmax, cross entropy and mean squared error; `std.grad` records every operation on tensors that require a gradient and computes reverse-mode derivatives of any expression. Two packages written in Cantle build on them: [`tensor`](packages/tensor/README.md) (layers `Linear`, `ReLU`, `Sigmoid`, `Tanh`, `GELU`, `Flatten`, `Sequential`; optimizers `SGD` and `Adam`; `Dataset`, `fit_classifier`, `History`) and [`ml`](packages/ml/README.md) (character tokenizer, smoothed bigram baseline and an `MlpLM` language model).

```cantle
use std.tensor.*
use std.io.println

fn main() {
    let xs = from_list([[0.0], [1.0], [2.0], [3.0], [4.0], [5.0]])
    let ys = from_list([[1.1], [2.9], [5.1], [6.8], [9.2], [11.0]])   // y = 2x + 1 + noise
    let w = zeros([1, 1], true)                                       // true: requires_grad
    let b = zeros([1], true)
    for epoch in 0..<401 {
        let loss = mse_loss(xs.matmul(w) + b, ys)
        loss.backward()                                               // accumulates into .grad()
        w.assign(w - w.grad().unwrap() * 0.03)
        b.assign(b - b.grad().unwrap() * 0.03)
        w.zero_grad()
        b.zero_grad()
    }
    println("w = {w.item()}, b = {b.item()}")                          // w = 2.0029..., b = 1.0092...
}
```

```sh
./compiler/target/release/cantle run examples/ai/linear_regression   # std.tensor only, no packages
./compiler/target/release/cantle run examples/ai/xor                 # 2 -> 8 -> 2 MLP, Adam, accuracy 1.0
./compiler/target/release/cantle run examples/ai/mlp_classifier      # three-class spiral, 371 parameters, 0.967 test accuracy
./compiler/target/release/cantle run examples/ai/char_lm             # bigram baseline vs MlpLM, greedy and sampled text
./compiler/target/release/cantle run examples/ai/benchmark           # kernel and training-step timings
```

The five examples under [`examples/ai/`](examples/ai/) are `linear_regression`, `xor`, `mlp_classifier`, `char_lm` and `benchmark`. On an aarch64 Linux VM, single-threaded, a 512×512 `matmul` takes about 60 ms (around 4 GFLOPS) and one Adam step of a 128 → 128 → 10 MLP on a batch of 128 takes about 40 ms; the shared machine is noisy, so `examples/ai/benchmark` reports both typical values and ranges.

- [AI guide](docs/AI.md) — the `std.tensor` and `std.grad` reference, autograd rules, the packages, example outputs, benchmarks and limits
- [packages/tensor](packages/tensor/README.md), [packages/ml](packages/ml/README.md), [examples/ai/](examples/ai/)

What works: tensors of any rank, broadcasting, `+ - * /` operators, `matmul` with batched operands, reductions, softmax, cross entropy and MSE losses, slicing, indexing and in-place parameter updates, reverse-mode autodiff through every differentiable operation (checked against finite differences in the Rust tests), and reproducible training (seeded RNG, seeded shuffling). Limits: CPU only — no GPU kernels, no SIMD intrinsics, no multithreading; `f64` storage only; `grad` is a run-time graph rather than an effect in the type checker; no convolution, attention, embedding or normalization layers; and package dependencies are not transitive, so a project using `ml` lists `tensor` too.

## Python
`std.py` is the Python bridge: a Cantle program reaches Python — the standard library, installed packages such as NumPy or pandas, or its own Python code — from inside a `.cnt` file. The first call starts one `python3` process and every later call talks to the same session, so imports, variables and objects persist; values cross the boundary as data in both directions.
```cantle
use std.io.println
use std.py
fn main() {
    py.import("math")
    println("sqrt(2) = {py.call("math.sqrt", [2.0])}")      // sqrt(2) = 1.4142135623730951
    py.exec("def fib(n):\n    a, b = 0, 1\n    for _ in range(n):\n        a, b = b, a + b\n    return a")
    println("fib(30) = {py.call("fib", [30])}")             // fib(30) = 832040
    let info = py.eval("{{'name': 'cantle', 'versions': [0, 4, 2]}}")
    println("{info["name"]} {info["versions"]}")             // cantle [0, 4, 2]
    py.close()
}
```
`Int`, `Float`, `Bool`, `String`, `List`, `Map` with `String` keys, `null` and tensors (as nested lists) cross in both directions, and Python objects with a `tolist()` method — NumPy arrays and scalars — are converted through it. `cantle check` knows the signatures of the five functions. Limits: values are copied as JSON (no zero-copy tensors yet), Python objects are reached by name rather than through handles, the bridge needs `python3` on `PATH` (or `CANTLE_PYTHON`) and is unavailable in the browser runtime.
```sh
./compiler/target/release/cantle run examples/python_bridge.cnt
```
- [Python guide](docs/PYTHON.md) — the `std.py` API, value conversions, examples with NumPy, error messages, the protocol and the limits
## Operating systems (CantleOS)

`cantle build` compiles a Cantle program ahead of time to x86 machine code with no interpreter, no libc and no runtime: a 64-bit freestanding Linux executable, or a 32-bit Multiboot 1 kernel image that boots under QEMU. The native subset covers strings, fixed-size arrays, structs, enums with `match`, floats, globals, casts, function pointers and the bare-metal intrinsics a kernel needs (port I/O, GDT/IDT/TSS, control registers, interrupt stubs, CPUID, `int 0x80`).

On top of it, [`os/`](os/README.md) is **CantleOS 0.2**, a small operating-system kernel written in Cantle (about 3,000 lines in one source file):

- **Boot and CPU**: Multiboot 1 information and memory map, CPUID vendor/brand/features, SSE enabled
- **Protected mode**: GDT with kernel and user segments plus a TSS, IDT with 256 gates, 32 exception stubs with a panic screen that dumps registers
- **Interrupts**: 8259 PIC remapped to `0x20`/`0x28`, 8253 PIT at 100 Hz, PS/2 keyboard (Shift, Enter, Backspace), polled COM1 serial input
- **Memory**: paging enabled with an identity map of the first 64 MiB (4 KiB pages), a bitmap frame allocator with zeroed frames and `kalloc`/`kfree`
- **Ring 3**: `usermode` drops to ring 3, calls `int 0x80` (write and exit syscalls) and returns to the kernel shell
- **Filesystem**: 16 files of up to 1024 bytes in RAM (`fs ls`, `create`, `write`, `cat`, `rm`)
- **Shell**: `help`, `info`, `uptime`, `ticks`, `echo`, `fib`, `primes`, `mem`, `peek`, `poke`, `fs`, `selftest`, `fault`, `usermode`, `reboot`, `shutdown`, `clear`; 25 self tests run at boot

```sh
cd compiler && cargo build --release && cd ..
./compiler/target/release/cantle build examples/native/hello.cnt && ./hello
os/build.sh         # os/build/cantleos.bin (Multiboot kernel) and os/build/cantleos.s
os/test.sh          # boots it in QEMU: serial, keyboard (sendkey), fault, reboot, power off
```

`os/test.sh` runs the kernel in three QEMU sessions: it sends shell commands over the serial port, types on the PS/2 keyboard through the QEMU monitor, triggers an exception, reboots and powers off, and ends with `kernel test passed` (101 checks) only when every check holds. On a host that is not x86-64, the Linux binary runs under `qemu-x86_64 ./hello`; the kernel always runs under `qemu-system-x86_64`.

- [Native builds](docs/NATIVE.md) — `cantle build`, the targets, the language subset, every intrinsic, calling convention, memory layout and limits
- [CantleOS](os/README.md) — architecture, descriptor tables, interrupts, paging, frame allocator, filesystem, ring 3, shell commands, memory layout, tests and limits
- [examples/native/](examples/native/) — `hello.cnt`, `strings.cnt`, `structs.cnt`, `arrays.cnt`, `match.cnt`

CantleOS is a single-address-space kernel with no scheduler: the shell is the only task, paging is an identity map without protection, and the filesystem lives in RAM. It is a working proof that a real kernel can be written in Cantle, not a multitasking operating system.

## Web apps in one HTML file

`cantle build --target web` compiles a Cantle program — one file, or a whole project with modules and packages — into a single self-contained HTML page. The page carries the interpreter compiled to WebAssembly, a small JavaScript loader and the program's own sources; open it in a browser (double-click, or put it on any static host) and `main()` runs. No server, no `node_modules`, no network needed.

```cantle
use std.dom.*
use std.io.println

fn main() {
    set_html(query_selector("#app"), "<button id='go'>Click me</button><p id='out'>Not clicked.</p>")
    let clicks = std.cell.new(0)
    on_event(query_selector("#go"), "click", |event| {
        let n = clicks.update(|c| c + 1)
        set_text(query_selector("#out"), "Clicked {n} time(s).")
        println("click {n}")
    })
}
```

```sh
./compiler/target/release/cantle build --target web examples/web/hello     # -> examples/web/hello/dist/index.html
./compiler/target/release/cantle build --target web examples/web/todo      # localStorage + the json package
./compiler/target/release/cantle build --target web app.cnt -o app.html --title "My app" --minify
node examples/web/verify/verify.mjs                                        # headless Chromium: 132 checks
```

`std.dom` is the document — `query_selector`, `create_element`, `append_child`, `set_text`, `set_html`, attributes, classes, styles, form values and `on_event` — and `std.web` is the browser around it: `alert`/`confirm`, `set_timeout`/`set_interval`, `fetch` with `poll`, `localStorage`, `location_hash`, `set_title` and window events. A generated page has an `#app` element for the program's markup, prints `println` output into a `#cantle-console` element when the page has one, opens a collapsible developer console with `?debug`, and shows runtime errors — including errors inside event handlers — in an overlay with the file, line and column.

Five examples live under [`examples/web/`](examples/web/): `hello`, `counter` (a multi-module project: click counter and temperature converter), `todo` (`localStorage` and the `json` package), `spa` (hash routing with a 404 view) and `fetch_demo` (a public JSON API, with 404 and network-failure paths). Each has its built page in `dist/index.html`; the gallery [`examples/web/index.html`](examples/web/index.html) shows them with screenshots.

- [Web guide](docs/WEB.md) — the CLI options, page structure, the `std.dom` and `std.web` reference, recipes, limits, the bundle format and wasm ABI, rebuilding the runtime
- [examples/web/](examples/web/) — the five examples, the gallery and the verification script

What works: single-file or multi-module projects with path dependencies, DOM creation and updates, event handlers, timers, `fetch` + `poll`, `localStorage`, hash routing, per-route titles and a developer console. Limits: single-threaded and interpreted, with a 5 s budget for `main` and 2 s per handler so a runaway loop cannot freeze the tab; no threads, sockets or real files (`std.http.serve` returns an error on the web target); `fetch` needs CORS on the server and reports failure as a value; `localStorage` needs an `http(s)` origin in some browsers; and every page carries the same ~1 MB runtime (about 1.45 MB in total, about 6 KB less with `--minify`).

## Games

2D games are written against a renderer-agnostic toolkit, [`packages/game`](packages/game). A game keeps its rules in a plain step function and draws on a `Canvas` in logical cells (80 × 24 in every example); the toolkit runs it in the terminal (full-screen ANSI colours, raw keys), as plain-text frames for tests and CI, or in the browser through a small WebAssembly player. Six complete games live in [`examples/games/`](examples/games/) — Snake, Breakout, Pong, a two-level platformer, Tetris and Star Patrol, plus a launcher menu — and the same sources run in the browser player in [`games/`](games/index.html).

```cantle
use game.*

fn main() {
    let opts = Options::parse(std.env.args())
    var x = 36
    var canvas = Canvas::for_backend(backend_kind_of(opts.backend), 80, 24, Color::hex(0x0a0e1a))
    let update = |input: Input, dt: Int| {
        x = clamp_int(x + input.axis_x() * 2, 0, 76)
        return !input.pressed(KEY_Q)
    }
    let render = || {
        canvas.clear()
        canvas.box(x, 20, 4, 1, Color::gold(), "=")
        canvas.text_centered(1, "CANTLE", Color::white())
        return canvas
    }
    let backend = run_game(opts, 80, 24, Color::hex(0x0a0e1a), update, render)
    report_summary(opts, backend, "game=paddle x={x}")
}
```

```sh
./compiler/target/release/cantle run examples/games/src/menu.cnt            # launcher: pick a game in the terminal
./compiler/target/release/cantle run examples/games/src/snake.cnt -- --help # title, controls and options
./compiler/target/release/cantle run examples/games/src/tetris.cnt -- --backend ascii --keys "space:3,left:10,space:4" --frames 60 --seed 3
cd games && python3 -m http.server 8766                                      # browser player: http://127.0.0.1:8766/
node games/verify/verify.mjs                                                 # headless Chromium: 6 games, 7 screenshots
```

![Star Patrol in the browser player](games/verify/shooter.png)

The toolkit provides the canvas and its three backends (`term`, `ascii`, `web`), key masks with held and pressed edges, a fixed-timestep loop, collision helpers and tile-map physics, sprites and tile maps built from character art, particles, tweens and easing, a scene stack, high-score files and shared command-line options (`--backend`, `--keys`, `--frames`, `--fps`, `--seed`, `--summary`, `--snapshot`, `--scores`). The browser player does not re-implement anything in JavaScript: the interpreter and the bundled Cantle sources are compiled to one 1.26 MB WebAssembly module, which prints a short canvas command list every frame; each game also has a `<p>_web_new` / `<p>_web_frame` entry point for it.

- [Games guide](docs/GAMES.md) — the canvas, backends, input, physics, tile maps, sprites, particles, scores, scenes, options, the browser protocol, measured performance and limits
- [examples/games/](examples/games/) — the six games, the launcher, 74 behaviour tests and the measured terminal timings
- [games/README.md](games/README.md) — the browser player, its module interface, rebuilding the wasm module and the verification script

What works: six playable games and a launcher in the terminal and in the browser, a 58-test toolkit package, a 74-test example suite and a headless-Chromium check of the page (7 screenshots, no errors). In the terminal a frame of update plus render work takes 2.3–3.4 ms for Snake, Breakout, Pong and Tetris, 3.9–4.9 ms for the platformer and 6.4–8.2 ms for the shooter (30 fps steps are 33 ms); in headless Chromium the same games measure 2.4–5.3 ms of Cantle time per frame. Limits: this is a 2D toolkit on the interpreter, not a native GPU engine — there is no hardware renderer, no shaders and no 3D; the browser player has no audio, gamepads, touch input or saved scores, and its canvas is a fixed 80 × 24 cell grid.

## Cantle UI

**Cantle UI** is a UI toolkit built from scratch under [`ui/`](ui/README.md), written in Rust and designed as Cantle's interface layer. Its engine keeps everything on one display list that every backend draws identically: a CPU software rasterizer (PNG, tile-damaged blits), SVG and HTML snapshots.

- **State and structure.** Arena-based element tree with generational IDs (no tracing GC, no reference cycles), fine-grained signals with computed values and effects, flexbox-style layout, hit-testing, focus and keyboard navigation, accessibility metadata.
- **Paint effects.** Linear, radial and conic gradients; layered shadows; backdrop blur and frosted glass; group opacity; rounded clipping; transforms (translate, scale, rotate) with hit-testing that follows the matrix; anti-aliased vector paths with fills, strokes and dashes; images.
- **Motion.** Easing curves including cubic-bezier, spring, bounce and elastic; automatic style transitions; keyframes; staggered lists; a `tick(dt)` clock with reduced-motion support.
- **Performance.** Damage tracking with a persistent tiled surface, so a hover only re-rasterizes the tiles it touches; a paint cache for unchanged subtrees; a text layout cache; virtualized lists where 100,000 rows cost 38 nodes and about 0.02 ms per scroll step.
- **Components.** 47 themed, keyboard-accessible widgets: buttons, inputs, selects, tables, tabs, dialogs, sheets, menus, toasts, charts primitives (sparkline, circular progress), rating, stepper, color picker, date picker, command palette, tree view, virtual list, data table and more. Themes are generated from design tokens, including `Theme::from_seed(color)` for harmonious light and dark palettes.

```sh
cd ui
cargo run --release -p cantle-ui-demo -- --screenshots   # 21 PNGs, light and dark
cargo run --release -p cantle-ui-demo -- --web           # static viewer + animation player
cargo run --release -p cantle-ui-demo -- --bench
```

![Cantle UI paint effects](ui/screenshots/effects-light.png)

Benchmark on a 10,000-node tree: steady command build 0.55 ms, reactive update 0.72 ms; an empty frame takes 70 µs with no allocations, and a small hover change re-rasterizes 2 of 345 tiles in 0.6 ms. A full 1440×900 software repaint is about 65 ms, which is why interactive frames use the incremental path. See [ui/README.md](ui/README.md) for the screenshot gallery, the component table and the benchmark before/after, and [ui/docs/ARCHITECTURE.md](ui/docs/ARCHITECTURE.md) for the engine internals. Live in your browser: [Cantle UI live demo](https://ultrastudios-company.github.io/cantle/ui/web-live/) (the real Rust engine compiled to WebAssembly), [Cantle Playground](https://ultrastudios-company.github.io/cantle/playground/) (write and run Cantle in the browser) and the static gallery in [ui/web-demo/index.html](ui/web-demo/index.html).

### Interfaces written in Cantle

Interfaces can be written in Cantle itself with `std.ui`. A program creates an app, declares signals and builds widgets with ordinary Cantle code; `cantle ui` renders the result to a PNG, SVG or HTML file or opens it in a native window with live clicks, typing and toggles:

```cantle
use std.ui

fn main() {
    let app = ui.app(480.0, 320.0)
    let count = ui.signal(app, 0)
    ui.mount(app, ui.column()
        .fill()
        .padding(24.0)
        .gap(12.0)
        .child(ui.title("Counter"))
        .child(ui.bound(app, count, "Count: \{v\}").font_size(40.0).bold())
        .child(ui.button("+1").id("inc").on_click(app, || { ui.add(app, count, 1) })))
    ui.run(app)
}
```

```sh
cantle ui run counter.cnt --screenshot counter.png            # headless PNG, no display needed
cantle ui run counter.cnt --screenshot dark.png --theme dark  # light, dark or from_seed:#rrggbb
cantle ui run counter.cnt --app                               # a real native window
cantle ui render counter.cnt -o counter.png --svg counter.svg --html counter.html
```

The bridge crate `cantle-ui-lang` turns the interpreter's scene graph into `cantle-ui` elements, so the same renderer, themes, window backend and widgets are used. Five runnable examples with light and dark screenshots live in [`examples/ui/`](examples/ui/), and the full guide — widgets, chain methods, signals, themes, callbacks, the render-closure pattern and headless testing — is in [docs/UI-LANGUAGE.md](docs/UI-LANGUAGE.md).

![Dashboard written in Cantle, rendered to PNG](examples/ui/screenshots/dashboard-light.png)

## Documentation

- [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md) — vision, design, architecture, roadmap and risks
- [Cantle Language Reference (draft)](docs/reference/Cantle-Language-Reference.md) — lexical structure, EBNF grammar, type system, memory model and every language rule
- [EBNF grammar](docs/reference/grammar.en.ebnf) — machine-readable grammar
- [Distinctive Features](docs/design/Distinctive-Features.md) — what Cantle does that other languages cannot, what is new and what it costs
- [Decisions on the open questions](docs/reference/Open-Questions-Decisions.md) — how questions S-01…S-42 were closed
- [RFCs](docs/rfcs-en/) — language change proposals; 0001–0007 accepted
- [Architecture Decision Records](docs/decisions-en/) — decisions taken and their rationale (0001–0007)
- [Cantle UI](ui/README.md) — the user-interface toolkit: features, screenshots, benchmark, limitations
- [Writing UIs in Cantle](docs/UI-LANGUAGE.md) — the `std.ui` API and the `cantle ui` command: widgets, signals, themes, callbacks, examples
- [Cantle UI architecture](ui/docs/ARCHITECTURE.md) — arena, signals, layout, paint effects, animation, damage tracking, virtual lists
- [Installing Cantle](docs/INSTALL.md) — the `curl` installer, options, building from source, platforms
- [Projects, packages and modules](docs/PACKAGES.md) — manifest, lockfile, registry, publishing, `use` rules, standard packages
- [AI guide](docs/AI.md) — `std.tensor`, `std.grad`, the `tensor` and `ml` packages, examples and benchmarks
- [Python guide](docs/PYTHON.md) — `std.py`, the Python bridge: API, value conversions, NumPy examples, the protocol and the limits
- [Web guide](docs/WEB.md) — `cantle build --target web`, `std.dom` and `std.web`, the page runtime, examples and limits
- [Games guide](docs/GAMES.md) — `packages/game`, the six example games, the terminal and browser backends, the wasm player and limits
- [Native builds](docs/NATIVE.md) — `cantle build` for `x86_64-linux` and `i686-unknown-none`: the typed subset, intrinsics, calling convention, memory layout and limits
- [CantleOS](os/README.md) — the kernel written in Cantle: GDT/IDT/TSS, PIC, PIT, PS/2 keyboard, paging, frame allocator, in-RAM filesystem, ring 3 demo, shell and the QEMU test suite
- [Standard packages](packages/) — `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`, `tensor`, `ml`, `http`, `auth`, `db`, `game`
- [Compiler and interpreter](compiler/README.md) — crate map, CLI, supported language subset and limitations
- [Conformance report](compiler/CONFORMANCE.md) — the 106 reference blocks and deliberate deviations
- Türkçe: [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md), [Cantle Dil Referansı (taslak)](docs/reference/Cantle-Dil-Referansi.md), [EBNF dilbilgisi](docs/reference/grammar.ebnf), [Açık soruların kararları](docs/reference/Acik-Sorular-Kararlari.md), [RFC'ler](rfcs/), [Mimari Karar Kayıtları](decisions/README.md)

## Contributing

Cantle is in active development; the most valuable contributions right now are ideas, criticism, language-design discussions, standard packages and bug reports. For contribution rules, licensing and governance see [CONTRIBUTING.md](CONTRIBUTING.md) and [GOVERNANCE.md](GOVERNANCE.md).

## License

Code is dual-licensed under `MIT OR Apache-2.0`. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE) for details. Documentation is licensed under `CC BY 4.0`. Brand usage is governed by [TRADEMARK.md](TRADEMARK.md).
