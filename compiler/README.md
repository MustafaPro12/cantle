# Cantle compiler and interpreter — 0.1 "Kıvılcım"

This directory holds the Cantle toolchain: a lexer, a parser with error recovery, diagnostics,
a gradual type checker, a tree-walking interpreter, a multi-file module loader, a package manager,
a REPL and the `cantle` command line tool. **Cantle programs run today**: `cantle run examples/fizzbuzz.cnt` executes the
parser tree directly with owned, garbage-collection-free values, `cantle eval` / `cantle test`
evaluate expressions and `test "name" { ... }` blocks, `cantle repl` is an interactive session, and
`cantle new` / `add` / `install` / `publish` manage projects and packages from a registry.

The static front end has a first stage: `cantle-typeck` is a *gradual* type checker that `cantle
check` runs after parsing. Annotations are enforced statically (`T0xxx` diagnostics), unannotated
code falls back to dynamic typing (`Any`), and borrow checking, full effect checking and code
generation do not exist yet. `cantle-interp` is still a *dynamic prototype*: it runs programs
without consulting the checker, and every rule it does not check statically (mutability,
`inout`/`sink` passing, types of operands, pattern coverage) is checked at run time with an English
diagnostic that points at the source line and column. `cantle parse` and `cantle lex` only do
syntax and lexical analysis. All diagnostics, CLI messages and help texts are in English.

Written in Rust (workspace version 0.1.0, edition 2021, minimum Rust 1.75). The only external
dependency is `unicode-ident` (Unicode identifier rules); there are no others.

## At a glance

| Component | Status |
|---|---|
| Lexer (`cantle-lexer`) | Done — the whole language reference §2: comments, strings, raw strings, interpolation, numbers, labels, newline rules |
| Parser (`cantle-parser`) | Done — the full item/statement/expression/pattern/type grammar, error recovery, depth and diagnostic limits |
| Diagnostics (`cantle-diag`) | Done — English human-readable and JSON output, `E00xx` codes |
| Type checker (`cantle-typeck`) | Done (gradual, 0.1) — annotation checking, local inference, generics by unification, match exhaustiveness, `?`, effects, duplicates; `T0xxx` codes; run by `cantle check` (skip with `--no-types`) |
| Interpreter (`cantle-interp`) | Done (0.1 dynamic prototype) — the 0.1 language: values, memory-model semantics, stdlib builtins, panics |
| AI (`std.tensor`, `std.grad`) | Done (0.1, CPU) — dense `f64` tensors with broadcasting, `matmul`, softmax and losses, and reverse-mode automatic differentiation; no GPU kernels and no static `grad` effect yet (see [`../docs/AI.md`](../docs/AI.md)) |
| Modules (`cantle-interp::modules`) | Done — multi-file `use`: relative and plain paths, submodules, packages, aliases, globs, `pub` exports, `pub use` re-exports, cycle detection |
| Command line (`cantle-cli`) | Done — `lex`, `parse`, `check`, `run`, `eval`, `test`, `repl`, `new`, `init`, `add`, `remove`, `install`, `list`, `search`, `update`, `info`, `publish`, `--json`, `--registry` |
| Packages | 15 standard packages in [`../packages/`](../packages/): `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`, `tensor`, `ml`, `game`, `http`, `auth`, `db` (158 Cantle test blocks) |
| Installer | [`../install.sh`](../install.sh) — `curl` one-liner, POSIX `sh`; see [`../docs/INSTALL.md`](../docs/INSTALL.md) |
| Conformance suite | 106/106 reference blocks without diagnostics (see [CONFORMANCE.md](CONFORMANCE.md)) |
| Borrow checking, full effect checking, full Hindley–Milner inference | **Not yet** (0.2+) |
| HIR / MIR / optimizations / LLVM code generation / runtime | **Not yet** (0.2+) |
| LSP, formatter, documentation generator, debugger | **Not yet** (0.2–0.3) |

## Quick start

```sh
# install the `cantle` command (Linux/macOS); see ../docs/INSTALL.md
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh

# or build it yourself
cd compiler
cargo build --release

./target/release/cantle run ../examples/fizzbuzz.cnt
./target/release/cantle run ../examples/fibonacci.cnt
echo "the quick brown fox jumps over the lazy dog" | ./target/release/cantle run ../examples/word_count.cnt
./target/release/cantle run ../examples/calculator.cnt -- "2 * (3 + 4) - 5 / 2"
./target/release/cantle run ../examples/modules/main.cnt   # three-file program

./target/release/cantle eval "1 + 2 * 3"          # prints 7
./target/release/cantle test tests/language.cnt   # 17 passed, 0 failed
./target/release/cantle test                      # same, from the compiler directory
./target/release/cantle repl                      # interactive session

cargo test --workspace                            # 208 tests
```

```sh
# a project with a package from the registry
cantle new hello && cd hello
cantle add json          # adds the dependency and installs it
cantle run               # runs src/main.cnt
cantle test              # runs tests/
cantle repl              # use json in the session
```

`examples/merhaba.cnt` and `examples/tur.cnt` are the two snippets from the "Learn Cantle in 60
seconds" section of the repository README (blank lines removed, comments in the house style) and
still check and run unchanged.

## Repository layout

```
compiler/
├─ Cargo.toml                 # workspace manifest
├─ README.md                  # this file
├─ CONFORMANCE.md             # conformance report and deliberate deviations
├─ bench/
│  ├─ fib.cnt                 # benchmark: naive recursive fib(30) (call-heavy)
│  └─ loop.cnt                # benchmark: one million loop iterations
├─ tests/
│  └─ language.cnt            # 17 `test` blocks covering the 0.1 language
└─ crates/
   ├─ cantle-diag/            # spans, line index, diagnostics, rendering
   │  └─ src/lib.rs
   ├─ cantle-lexer/           # tokenizer
   │  └─ src/lib.rs
   ├─ cantle-parser/          # parser + tree
   │  ├─ src/lib.rs           # parse(), parse_fragment()
   │  ├─ src/ast.rs           # NodeKind, Node, Element, Tree, dumps (text + JSON)
   │  ├─ src/parser.rs        # recursive-descent parser
   │  └─ tests/
   │     ├─ conformance.rs    # 106 blocks of the reference document
   │     └─ fuzz.rs           # damaged sources must never crash the parser
   ├─ cantle-interp/          # tree-walking interpreter
   │  ├─ src/lib.rs           # public API and re-exports
   │  ├─ src/error.rs         # RtError, ErrorKind, Signal, RunError, exit codes
   │  ├─ src/value.rs         # Value, Show, equality, ordering
   │  ├─ src/format.rs        # format specifications for interpolation
   │  ├─ src/program.rs       # Program: item index built from the tree
   │  ├─ src/modules.rs       # ModuleHost: multi-file loading, `use` resolution, exports
   │  ├─ src/pattern.rs       # pattern matching and destructuring
   │  ├─ src/interp.rs        # evaluator: statements, expressions, calls, places
   │  ├─ src/builtins.rs      # std.* functions, constants, constructors
   │  ├─ src/methods.rs       # built-in methods of every type
   │  ├─ src/native.rs        # NativeObj: OS handles behind std.net, std.fs, std.http
   │  ├─ src/net.rs           # std.net: TCP listeners/streams, UDP sockets, resolve
   │  ├─ src/http.rs          # std.http: request/response builders, Server, serve(), client
   │  ├─ src/crypto.rs        # std.crypto: SHA-256/SHA-1/MD5, HMAC, PBKDF2, Base64, hex, random
   │  ├─ src/sys.rs           # std.sys: syscalls, mmap/mprotect, fork/exec/waitpid, signals
   │  ├─ src/cell.rs          # std.cell: shared mutable cells for closures
   │  ├─ src/tensor.rs        # std.tensor: dense f64 tensors, broadcasting, kernels, softmax, losses
   │  ├─ src/grad.rs          # std.grad: reverse-mode autodiff graph, backward pass, no_grad scopes
   │  ├─ src/web.rs           # std.dom and std.web: browser builtins, event handlers, wasm host bridge
   │  └─ tests/
   │     ├─ interp.rs         # 40 interpreter tests
   │     ├─ modules.rs        # 19 module tests
   │     ├─ stdlib.rs         # 26 tests of std.crypto, std.net, std.http, std.sys, std.cell
   │     └─ tensor.rs         # 23 tests of std.tensor and std.grad
   ├─ cantle-codegen/         # native backend behind `cantle build`
   │  ├─ src/lib.rs           # compile(src, target) -> assembly, Target, Error
   │  ├─ src/lexer.rs         # tokens for the native subset
   │  ├─ src/parser.rs        # native subset parser (256-level nesting and tree-depth guards)
   │  ├─ src/emit.rs          # x86_64-linux and i686-unknown-none assembly emission, intrinsics
   │  ├─ src/toolchain.rs     # GNU as / ld invocation, linker scripts, output formats
   │  └─ tests/codegen.rs     # 36 tests: asm shape, ops, guards, diagnostics, QEMU runs
   ├─ cantle-typeck/          # gradual static type checker behind `cantle check`
   │  ├─ src/lib.rs           # check_module / check_with_report -> diagnostics + TypeReport
   │  ├─ src/types.rs         # Ty, assignable/compatible/join, generic parameter matching
   │  ├─ src/builtins.rs      # std.* signatures, effects, built-in type arities
   │  ├─ src/collect.rs       # module index: items, imports, type-annotation resolution
   │  ├─ src/check.rs         # body checker: expressions, calls, statements, patterns
   │  ├─ src/codes.rs         # T0xxx diagnostic codes
   │  ├─ examples/check.rs    # development helper: check files from the command line
   │  └─ tests/
   │     ├─ typeck.rs         # 81 per-rule tests (positive and negative)
   │     ├─ corpus.rs         # every parseable `.cnt` file in the repository checks cleanly
   │     └─ fuzz.rs           # truncated, mutated and random inputs never panic
   └─ cantle-cli/             # the `cantle` binary
      ├─ src/main.rs          # command dispatch, run/serve/eval/test/lex/parse/check, project commands
      ├─ src/native.rs        # `cantle build`: options, target resolution, asm/bin output
      ├─ src/web.rs           # `cantle build --target web`: CWEB bundle, embedded runtime, HTML page
      ├─ src/repl.rs          # `cantle repl`
      ├─ src/project.rs       # Cantle.toml, Cantle.lock, project root, package cache, checksums
      ├─ src/pkg.rs           # registry index, fetch/install, search, publish
      ├─ src/toml.rs          # small TOML reader/writer for manifests and lockfiles
      ├─ src/json.rs          # JSON reader/writer for `--json` output and index.json
      ├─ src/sha256.rs        # SHA-256 for package checksums
      └─ tests/
         ├─ cli.rs            # 21 end-to-end tests of lex/parse/check
         ├─ run.rs            # 38 end-to-end tests of run/serve/eval/test + robustness
         ├─ project.rs        # 14 end-to-end tests of projects, packages and the REPL
         ├─ build.rs          # 15 end-to-end tests of `cantle build` and QEMU boot
         └─ web.rs            # 19 end-to-end tests of `cantle build --target web`
```

Outside `compiler/`, in the repository root: `install.sh` (the installer),
`packages/` (the standard packages plus the generated `index.json`; `http`,
`auth` and `db` are the server-side ones, `tensor` and `ml` the AI ones), `scripts/build-index.py`
(regenerates and checks `packages/index.json`), `examples/` (single-file
examples, the multi-file `examples/modules/`, the servers under
`examples/server/`, the AI programs under `examples/ai/` and the native example
`examples/native/`, the browser examples under `examples/web/`), `os/` (the
CantleOS kernel, built with `cantle build --target i686-unknown-none`),
`docs/INSTALL.md`, `docs/PACKAGES.md`, `docs/SERVER.md`, `docs/AI.md`,
`docs/NATIVE.md` and `docs/WEB.md`; `web-runtime/` is the browser runtime crate (its own
Cargo workspace, outside the compiler workspace).

## Architecture

```
source (.cnt) + imported files + installed packages
   │
   ▼
cantle-lexer ──► tokens (including NL) + lexical diagnostics + comments
   │
   ▼
cantle-parser ─► tree (nodes + token leaves, each with a span) + syntax diagnostics
   │
   ├──► cantle-diag ──► human-readable or JSON diagnostics
   │
   └──► cantle-interp
            ModuleHost::load ──► entry module + every `use`d module (one Program per file)
            Program::build   ──► item index (functions, structs, enums, impls, consts, uses, tests)
            Interpreter      ──► runs `main`, evaluates a fragment, runs `test` blocks, REPL lines
   │
   ▼
cantle-cli ─────► lex / parse / check / run / eval / test / repl
                  new / init / add / remove / install / list / search / update / info / publish
```

### Crates

| Crate | Responsibility | Depends on | Tests |
|---|---|---|---:|
| `cantle-diag` | `Span`, `LineIndex` (LF/CRLF/CR, 1-based line/column), `Severity`, `Diagnostic` (code, span, message, label, help, notes), `Renderer` (human + JSON), `json_string`, `sort_diagnostics` | — | 7 unit |
| `cantle-lexer` | `lex(src)` / `lex_at(src, base)`: `TokenKind`, `Token`, string interpolation (`StringPart::Text` / `Interp` + optional `FormatSpec`), comments (`//`, `///`, `//!`, nested `/* */`), newline rules | `cantle-diag`, `unicode-ident` | 27 unit |
| `cantle-parser` | `parse(src, file)` and `parse_fragment(src, file)`; `ast.rs` with `NodeKind`, `Node`, `Element`, `Tree`; recursive-descent parser with precedence climbing, error recovery, `MAX_DEPTH = 128`, `MAX_DIAGNOSTICS = 64` | `cantle-diag`, `cantle-lexer` | 23 unit + 3 conformance + 5 fuzz |
| `cantle-interp` | `Program` (item index), `ModuleHost` (loads the entry file and every `use`d module, resolves paths and packages, checks visibility and cycles), `Interpreter` (`run_main`, `eval_fragment`, `run_tests`, `render_error`, `warnings`), values, builtins, methods, format specs, runtime errors and panics; the server-side standard library: `std.net`, `std.http`, `std.crypto`, `std.sys`, `std.cell` plus the `std.fs`/`std.io`/`std.process`/`std.time`/`std.env` additions; the AI builtins `std.tensor` (dense `f64` tensors, broadcasting, kernels, softmax, losses) and `std.grad` (reverse-mode autodiff); the browser builtins `std.dom` and `std.web` (`web.rs`) | `cantle-diag`, `cantle-lexer`, `cantle-parser` | 40 integration + 19 modules + 26 stdlib + 23 tensor |
| `cantle-typeck` | the gradual static type checker behind `cantle check`: `check_module(tree, src, file)` and `check_with_report` → `(Vec<Diagnostic>, TypeReport)`; annotated bindings, calls, returns, operators, conditions, matches, `?`, loops, duplicates and effects; `T0xxx` codes | `cantle-diag`, `cantle-parser` | 12 unit + 81 `typeck.rs` + 2 `corpus.rs` + 4 `fuzz.rs` |
| `cantle-codegen` | the native backend behind `cantle build`: its own lexer, parser for the native subset, x86_64-linux and i686-unknown-none assembly emission, the `__` intrinsics, and the GNU `as`/`ld` toolchain driver; 256-level nesting and tree-depth guards turn pathological input into ordinary diagnostics | — | 36 integration + 1 doc-test |
| `cantle-cli` | the `cantle` binary: argument parsing, file/stdin input, output formats, exit codes, REPL, `Cantle.toml`/`Cantle.lock` handling, registry index, package cache, `curl` downloads, SHA-256 checksums, `cantle build` (native and web targets) | all of the above | 14 unit + 21 `cli.rs` + 38 `run.rs` + 14 `project.rs` + 15 `build.rs` |
| `web-runtime` (`web-runtime/`, separate workspace) | the browser runtime: `cantle-interp` compiled to `wasm32-unknown-unknown` with the `wb_*` ABI and four host imports, `page.html` and `runtime.js`; `build.sh` produces the committed `cantle_web_runtime.wasm` (1,061,719 bytes) that `cantle-cli` embeds with `include_bytes!` | `cantle-interp` | 18 integration (`tests/runtime.rs`) |

### How the interpreter works

- **No separate AST.** `Program::build(&tree.root, src)` walks the parser tree once and indexes
  functions, structs, enums (plus a variant-name index), `impl` methods and associated functions,
  `const` items, `use` declarations and `test`/`bench` blocks. Inline `mod` blocks are flattened into
  the same namespace. Evaluation walks the same tree; nothing is lowered or compiled.
- **Modules.** `ModuleHost::load(entry, env)` parses the entry file and follows every `use`
  declaration. Each file becomes one module with its own `Program`, its own global state and its own
  import table; a file is loaded at most once and shared by all importers. `use` paths are resolved
  relative to the importing file (`./name`, `../name`), next to the file or in the project's `src/`
  directory (`name`, `sub.name`), through the package entry of the project or a dependency
  (`use json`, `use json.parse`, `use json.*`), or into the built-in standard library
  (`use std.io.println`). Only `pub` items cross a module boundary; `pub use` re-exports names.
  A cycle is reported with the chain of files. Runtime errors carry the file of the module they
  happened in, and `test` blocks of imported modules run with a `module::name` prefix. The rules are
  written down in [`../docs/PACKAGES.md`](../docs/PACKAGES.md#modules-and-use).
- **Values** are a plain Rust enum (`Value`): `Unit`, `Null`, `Bool`, `Int` (i64), `Float` (f64),
  `Char`, `Str` (`Rc<str>`), `StrBuilder` (`StringBuilder`), `List` (`Rc<Vec<Value>>`), `Map`
  (`Rc<Vec<(Value, Value)>>`, insertion order, linear lookup), `Set` (`Rc<Vec<Value>>`), `Tuple`,
  `Range`, `Struct` (`Rc<StructVal>`), `Enum`, `Closure`, `Fn`, `Builtin`, `Iterator`, `Option` and
  `Result` (both `Enum` values), `Boxed` (`Rc<Value>`), `Shared` (`Rc<RefCell<Value>>`), `Weak`
  (`Weak<RefCell<Value>>`), and `Moved` (the tombstone left behind by a `sink` argument). There is no
  garbage collector: memory is freed by `Rc` reference counting.
- **Scopes** are stacks of `(name, Binding)` where a `Binding` is an `Rc<RefCell<Value>>` plus a
  `mutable` flag. Variables are heap cells so that closures can capture them and `inout` can write
  back through a temporary cell. Globals live in a map.
- **Places.** Assignments, `inout` arguments and `&`-taking resolve an expression to a `Place`
  (a variable slot, struct/enum field, list/tuple/box index, map key). Reading a place clones the
  value; writing a place goes through copy-on-write (`Rc::make_mut`), so unrelated copies are never
  mutated.
- **Control flow** uses an internal `Signal` (`Return`, `Break(label, value)`, `Continue(label)`,
  `Exit(code)`, `Throw(RtError)`). `break` with a value gives `loop`/`for`/`while` an expression
  value.
- **Errors** are `RtError { kind, message, span }` with `ErrorKind::{Error, Panic, Expect,
  Unsupported(code)}`. `exit_code()` is 70 for `Panic` and 1 otherwise. `render_error` prints
  `error: ...` / `panic: ...` / `error[E05xx]: ...`, then `  --> file:line:col`, the source line and
  a caret.
- **Stack.** The CLI runs interpreter commands on a worker thread with a 128 MiB stack, and the
  interpreter enforces `MAX_CALL_DEPTH = 1000` nested Cantle calls (a clean "maximum call depth of
  1000 exceeded (possible infinite recursion)" error). Deep recursion therefore never aborts the
  process, and a debug build (which needs tens of kilobytes of host stack per call) behaves the
  same as a release build.

## The `cantle` command line

```
cantle 0.1.0 — Cantle language toolchain

USAGE
    cantle <command> [options] [arguments]

COMMANDS
    Programs
        run [file|dir] [-- args...]   Run a program (default: the package entry from Cantle.toml)
                                      --no-check             skip the type checker
        serve [file|dir]              Alias for `run`: start a server example and keep it running
        eval "<source>"               Evaluate a source fragment or module and print the last value
        test [file.cnt|dir]           Run `test "name" { ... }` blocks (default: tests/ or the package entry)
                                      --no-check             skip the type checker
        repl                          Start the interactive REPL
    Native builds
        build [file.cnt|dir]          Compile a Cantle file to native x86 code (no interpreter, no libc)
                                      --target x86_64-linux (default) or i686-unknown-none (Multiboot kernel)
                                      --emit asm|bin, -o <path>
    Source tools
        lex <file>                    Tokenize a file and list the tokens
        parse <file>                  Parse a file and dump the syntax tree
        check <file>                  Report lexical, syntax and type diagnostics
                                      --no-types             skip the type checker
                                      --types-only           print only type diagnostics
    Projects and packages
        new <name>                    Create a new Cantle project
        init [dir]                    Add Cantle.toml to an existing directory
        add <name>[@<version>]        Add a dependency to Cantle.toml and install it
        remove <name>                 Remove a dependency
        install                       Install the dependencies listed in Cantle.toml
        list                          List the project's dependencies
        search [query]                Search the package registry
        update [name]                 Update dependencies to the newest matching versions
        info <name>                   Show registry information about a package
        publish [dir]                 Validate a package and register it in the registry index
    Other
        help                          Print this help
        version                       Print the version

OPTIONS
    --json                  Print the output as a single JSON document (lex, parse, check, list, search, info)
    --no-types              `check`: skip the type checker (syntax diagnostics only)
    --types-only            `check`: report only type diagnostics
    --no-check              `run`, `serve` and `test`: skip the type checker
    --registry <dir|url>    Use this package registry for the command
    -h, --help              Print help
    -V, --version           Print the version

FILES
    A path, or `-` to read from standard input

EXIT CODES
    0   success, no error diagnostics
    1   error diagnostics in the source / runtime error / failed test
    2   usage error, or a file could not be read
    70  `panic` (runtime panic)

EXAMPLES
    cantle new hello && cd hello && cantle run
    cantle add json && cantle run
    cantle serve examples/server/rest_api
    cantle build examples/hello.cnt
    cantle build --target i686-unknown-none os -o os/build/cantleos.bin
    cantle repl
    cantle check examples/merhaba.cnt
    cantle parse --json examples/tur.cnt
    cantle eval "1 + 2 * 3"
    cantle test examples
```

Every command accepts `-h` / `--help` for its own usage text (`cantle add --help`).
`--json` and `--registry <dir|url>` may appear before or after the command name.
A file of `-` reads the source from standard input (shown as `<stdin>` in diagnostics).
`cantle test` accepts a file or a directory (searched recursively for `.cnt` files) and defaults to
`tests/` in the current directory, or to the package entry when the project has no `tests/`
directory.

The project and package commands (`new`, `init`, `add`, `remove`, `install`, `list`, `search`,
`update`, `info`, `publish`) are described with their manifest, lockfile and registry formats in
[`../docs/PACKAGES.md`](../docs/PACKAGES.md). In short:

| Command | Output |
|---|---|
| `cantle new hello` | Creates `hello/Cantle.toml`, `src/main.cnt`, `tests/main_test.cnt` |
| `cantle init` | Adds `Cantle.toml` to the current directory (and `src/main.cnt` if missing) |
| `cantle add json` | Adds `json = "^1.0.0"` to `Cantle.toml` and installs it into the package cache |
| `cantle install` | Installs every dependency, verifies checksums, writes `Cantle.lock` |
| `cantle list [--json]` | ``dependencies of `hello` 0.1.0:`` followed by one line per dependency |
| `cantle search [query] [--json]` | Table of matching packages (name, version, description) |
| `cantle update [name]` | Re-resolves registry dependencies and rewrites `Cantle.lock` |
| `cantle info <name> [--json]` | Description, tags, versions, registry, checksum, files, lock status |
| `cantle publish [dir]` | Validates the package, prints its checksum and updates `index.json` |

The registry is chosen in this order: `--registry`, the `CANTLE_REGISTRY` environment variable, a
local checkout found by walking up from the current directory or the binary's directory (looking for
`packages/index.json`), and finally the public registry URL
`https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/packages`, which is read with `curl`.
Remote fetches that fail produce a single ``error: cannot fetch `<url>`: ...`` line.

### `cantle check` and the type checker
`cantle check <file>` parses the file and, when it parses cleanly, runs the gradual type checker
(`cantle-typeck`) on the syntax tree. Type diagnostics use the `T0xxx` code range and are printed
like every other diagnostic; the exit code is 1 when any error was found and 0 otherwise.

| Flag | Effect |
|---|---|
| (none) | Syntax diagnostics, then type diagnostics; exit 1 if any error |
| `--no-types` | Skip the type checker: lexical and syntax diagnostics only |
| `--types-only` | Print only the type diagnostics |
| `--json` | One JSON document; adds `"types": {...}` (a `TypeReport`) or `"types": null` when the checker was skipped |

The checker is *gradual*: an annotation that is present is enforced, an unannotated binding gets the
type inferred from its initializer when that is obvious (literals, constructors, calls to annotated
functions, known built-ins) and `Any` (the dynamic top type) otherwise. `Any` is compatible with
every type in both directions and suppresses cascading diagnostics, so existing dynamic code keeps
checking cleanly. Functions without a return type return `()`; the body of such a function must
therefore end in a statement of type `()`. Generic functions and structs are checked by matching
their type parameters against the argument types. `use` statements are not resolved by the checker:
names imported from `std` get their built-in signatures (`std.math.PI`, `std.io.read_to_string`,
`std.test.assert_eq`, ...), and every other imported name or module is dynamic.

| Code | Rule | Example |
|---|---|---|
| `T0101` | Undefined variable | `let x = y` |
| `T0102` | Undefined function | `missing(1)` |
| `T0103` | Unknown type name | `fn f(x: Missing)` |
| `T0104` | Unknown struct field | `p.z` on a struct without `z` |
| `T0105` | Unknown method on a known type | `1.nope()`, `"a".shout()` |
| `T0106` | Unknown enum variant | `Shape::Triangle` |
| `T0201` | Wrong argument count | `f(1, 2)` for a one-parameter function |
| `T0202` | Argument type mismatch | `f("x")` where `f(a: Int)` |
| `T0203` | Return type mismatch | `fn f() -> Int { "x" }` |
| `T0204` | Assignment type mismatch | `var x = 1; x = "s"` |
| `T0205` | Binding annotation mismatch | `let x: Int = "s"` |
| `T0206` | Operator on wrong operands | `"a" + 1`, `-true`, `for x in 5` |
| `T0207` | Condition is not `Bool` | `if 1 { }` |
| `T0208` | Calling a non-function | `let x = 1; x(2)` |
| `T0209` | Indexing a non-indexable value | `let x = 1; x[0]` |
| `T0210` | Struct literal misses a field | `P { x: 1 }` without `y` |
| `T0211` | Struct literal repeats or invents a field | `P { x: 1, z: 2 }` |
| `T0212` | Struct literal field has the wrong type | `P { x: "s" }` where `x: Int` |
| `T0301` | Non-exhaustive `match` | `match e { E::A => 1 }` without `E::B` |
| `T0303` | `?` outside a `Result`/`Option` function | `fn main() { let x = Some(1)? }` |
| `T0304` | `break`/`continue` outside a loop | `fn main() { break }` |
| `T0305` | `return` outside a function | `const X: Int = return 1` |
| `T0306` | `?` on a value that is not `Result`/`Option` | `let x = 1?` in an `Option` function |
| `T0307` | Incompatible `if`/`else` branches or `match` arms | `if b { 1 } else { "s" }` |
| `T0401` | Duplicate definition (function, type, field, variant, parameter) | two `fn dup()` |
| `T0402` | Unknown effect name in a `with` clause | `fn f() -> Int with bogus` |
| `T0403` | Wrong number of type arguments | `List<Int, String>` |
| `T0406` | Invalid assignment target | `x + 1 = 2` |

What the checker deliberately leaves to the interpreter or to a later stage: `use` imports of
non-`std` modules are dynamic; there is no borrow or move checking and no mutability checking
(`let` vs `var`); interfaces are not checked structurally; array/list literals with mixed element
types are joined to `Any` rather than rejected; compiler intrinsics (`__syscall3`, ...) are
dynamic; and `if let` does not check the scrutinee type against the pattern. Since 0.4.3 the
checker also runs before `cantle run` and `cantle test` (see the next section).

### Type checking in `cantle run` and `cantle test`
Since 0.4.3 `cantle run`, its alias `cantle serve` and `cantle test` run the type checker before
anything executes. Every module the program loads is checked — the entry file first, then each
module it imports, once per file — and the diagnostics are printed in the same `error[T0xxx]: ...`
layout as `cantle check`, with the file, line, column and source snippet of the module they belong
to.

| Command | With a type error |
|---|---|
| `cantle run` / `cantle serve` | Prints the diagnostics and `error: type checking found N type errors in M files; nothing was run`, then a note about `--no-check`. The program does not start; the exit code is 1 |
| `cantle test` | Prints the diagnostics and `test file <file> ... FAILED (type errors)` on stderr, does not run the tests of that file, counts it as a failed file and exits 1 |

`--no-check` skips the checker and runs the program or the tests as they are, which is the way to
run deliberately dynamic code. `cantle eval` and `cantle repl` never type check. Warnings from the
checker are printed on stderr before the program starts and do not stop it.

An unannotated `fn main()` is the one exception to the `()` rule: `cantle run` discards the value
`main` produces, so `main` may end with an expression of any type and may `return` a value
(`fn main() { down(100000) }` and `fn main() { return 7 }` are accepted). A written `-> T` on `main`
is enforced like on every other function.

```console
$ cat typed.cnt
use std.io.println
fn main() {
    println("started")
    let n: Int = "oops"
}
$ cantle run typed.cnt
error[T0205]: initializer has type `String`, but the annotation says `Int`
  --> typed.cnt:4:18
   |
 4 |     let n: Int = "oops"
   |                  ^^^^^^ type mismatch
   |
help: change the annotation or the value
error: type checking found 1 type error in 1 file; nothing was run
note: fix the errors, or pass `--no-check` to run without type checking
$ echo $?
1
$ cantle run --no-check typed.cnt
started
oops
```

### `cantle repl`

```console
$ cantle repl
cantle> let x = 21
cantle> x * 2
42
cantle> fn double(n: Int) -> Int { n * 2 }
cantle> double(5)
10
cantle> use json
cantle> json.get_int(json.parse("{{"a": 7}}").unwrap(), "a").unwrap()
7
cantle> :env
cwd: /home/ada/hello
project: /home/ada/hello/Cantle.toml (package `hello`)
imports: json
modules loaded: 2
cantle> :quit
```

- Statements run in order and the value of the last expression is printed; strings and chars are
  printed in their quoted form, as in `cantle eval`.
- `let`/`var` bindings, `fn`, `struct`, `enum`, `impl`, `const` definitions and `use` imports stay
  available for the following lines. Brackets may span several lines (`cantle>` continues with
  `...>`).
- The session runs inside the nearest project: `use` can import project modules and installed
  dependencies. When a dependency is missing the REPL warns on stderr and continues with the
  standard library only.
- Commands: `:help`, `:load <file>` (import a Cantle file), `:env` (working directory, project,
  imports, number of loaded modules), `:clear` (reset bindings and imports), `:quit` / `:exit` / `:q`.
- Errors are printed on stderr with the file name `<repl>` and the line number as typed in the
  session; the session continues after an error. When stdin is not a terminal no prompt is printed,
  so a session can be scripted: `printf '1 + 2\n:quit\n' | cantle repl`.

### `cantle run`

```console
$ cantle run ../examples/calculator.cnt -- "2 * (3 + 4) - 5 / 2"
2 * (3 + 4) - 5 / 2 = 11.5
```

- Runs `fn main()`. A program without `main` does nothing (exit 0); a program whose `main` returns
  a value ignores it.
- Everything after `--` is passed to the program; `std.env.args()` returns it as a `List<String>`.
- Warnings collected while indexing the program (for example an `actor` item) are printed to stderr
  as `warning: ...`.
- The entry file and every module it imports are type checked before `main` starts; a type error
  prints the diagnostics and the program does not run (`--no-check` skips the checker). See
  [Type checking in `cantle run` and `cantle test`](#type-checking-in-cantle-run-and-cantle-test).
- Syntax errors are rendered in the `error[Exxxx]: ...` layout with the file, line, column and a
  caret. A `use` line that cannot be resolved (missing module, private item, circular import) is
  reported the same way, pointing at the `use` line in the importing file.

```console
$ cat oob.cnt
fn main() {
    let xs = [1, 2]
    let y = xs[10]
}
$ cantle run oob.cnt
panic: index out of bounds: the length is 2 but the index is 10
  --> oob.cnt:3:16
  |
3 |     let y = xs[10]
  |                ^^
$ echo $?
70
```

A plain runtime error (exit 1) looks the same but starts with `error:`:

```console
$ cat bad.cnt
fn main() {
    let x = 1 + "a"
}
$ cantle run bad.cnt
error: operator `+` cannot be applied to `Int` and `String`
  --> bad.cnt:2:13
  |
2 |     let x = 1 + "a"
  |             ^^^^^^^
$ echo $?
1
```

### `cantle eval`

Evaluates a source fragment (a sequence of statements, the value of the last expression is printed)
or, when the source is a complete program, runs its `main`. `print`, `println` and `eprintln` are
available without an import. The pseudo file name in diagnostics is `<eval>`.

```console
$ cantle eval "1 + 2 * 3"
7
$ cantle eval '"hello"'
"hello"
$ cantle eval "'a'"
'a'
$ cantle eval "[1, 2, 3]"
[1, 2, 3]
$ cantle eval $'let x = 5\nx * 2'
10
$ cantle eval "let x = 5"      # a statement: nothing is printed
$ cantle eval "1 / 0"
panic: attempt to divide by zero
  --> <eval>:1:1
  |
1 | 1 / 0
  | ^^^^^
$ echo $?
70
```

Strings and chars are printed in their quoted form at the top level of `eval` (so the output shows
the type); inside a container they are quoted too; `println` prints strings and chars raw.

### `cantle test`

```console
$ cantle test tests/language.cnt
test integer arithmetic and precedence ... ok
test integer and float conversions ... ok
...
test assert and assert_eq helpers ... ok

17 passed, 0 failed
$ echo $?
0
```

A failing test prints `... FAILED` followed by the indented failure message (assertion values, the
panic message, or the `expect` message, each with `file:line:column`):

```console
$ cantle test failing.cnt
test passes ... ok
test wrong sum ... FAILED
    assertion failed: left == right
      left:  2
      right: 3 (failing.cnt:6:5)
test boom ... FAILED
    kaboom (failing.cnt:9:5)
test expect fails ... FAILED
    one is not two (failing.cnt:12:5)

1 passed, 3 failed
$ echo $?
1
```

Each test block runs in a fresh interpreter state (globals defined by the program are re-created
for each test). A file with syntax errors is reported as `FAILED (syntax errors)` on stderr and
makes the exit code 1. A file whose type check fails (the file and the modules it imports are
checked first) is reported as `FAILED (type errors)`, its tests do not run, and it also exits 1;
`--no-check` skips the checker. Files that could not be loaded or checked are counted in the stderr
summary `K file(s) failed to load or type check`. `assert` is a prelude builtin; `assert_eq` comes from `use std.test.assert_eq`.

### `cantle build`

`cantle build` compiles a Cantle program ahead of time to x86 machine code with
the `cantle-codegen` crate: no interpreter, no libc, no runtime. It reads a
deliberately narrow, statically typed subset of Cantle (functions, `const` /
`var`, `let` / `var` bindings, `if`, `while`, `loop`, `break`, `continue`,
`return`, 64-bit integers, booleans, strings, `&name`, and the `__` intrinsics)
and rejects everything else with a message that says what to use instead.

```console
$ cantle build examples/native/hello.cnt
built hello for x86_64-linux (9112 bytes)
run it with: ./hello
$ cantle build --emit asm examples/native/hello.cnt
wrote hello.s (345 lines of assembly, target x86_64-linux)
$ cantle build --target i686-unknown-none os -o os/build/cantleos.bin
built os/build/cantleos.bin for i686-unknown-none (15780 bytes)
boot it with: qemu-system-x86_64 -kernel os/build/cantleos.bin -nographic
```

Options: `--target x86_64-linux|i686-unknown-none` (default `x86_64-linux`),
`--emit asm|bin` (default `bin`), `-o/--output <path>` (`-o -` writes assembly
to standard output), `--print-targets`. Without a path the nearest `Cantle.toml`
project is built, and a directory argument builds that project's `entry`. The
assembler and linker come from `CANTLE_AS` / `CANTLE_LD` when set, otherwise
`x86_64-linux-gnu-as` / `x86_64-linux-gnu-ld` (or `as` / `ld`). Compile errors
exit with 1 and are rendered like every other diagnostic
(`error: ...` + `--> file:line:col`); usage errors exit with 2.

The full reference — targets, the native subset, every intrinsic and its arity,
memory layout and limits — is in [docs/NATIVE.md](../docs/NATIVE.md). The
CantleOS kernel under [os/](../os/README.md) is the working example that boots
under QEMU.

### `cantle build --target web`
`cantle build --target web` (alias `--target wasm32-web`) compiles a Cantle program —
a single `.cnt` file or a whole `Cantle.toml` project with modules and path
dependencies — into one self-contained HTML page: the interpreter compiled to
WebAssembly (base64), a small JavaScript loader, and the program's sources packed as a
`CWEB` v1 bundle that the interpreter reads through an in-memory file system. Opening the
file runs `main()`; DOM events and timers keep calling back into the interpreter after it
returns.
```console
$ cantle build --target web examples/web/hello
built examples/web/hello/dist/index.html (1447875 bytes; target web, 1 module(s), runtime 1061719 bytes, program 2988 bytes)
$ cantle build --target web hello.cnt -o hello.html --title "Hello" --minify
```
Options: `--target web|wasm32-web`, `-o/--output <path>` (a directory path is created;
default `dist/index.html` in the project, `<file>.html` in the current directory for a
single file), `--title <text>` (default: the package name, or the file name without
extension), `--minify` (strips comments and indentation; about 6 KB smaller) and
`--runtime <path.wasm>` (use another runtime module instead of the embedded one; its
`wb_api_version` must be 1). `--print-targets` lists `web` next to the native targets,
and `cantle build --help` has a WEB TARGET section. Build errors (no `main`, a syntax or
type error, a missing module, a directory without `Cantle.toml`, a bad runtime file) exit
with 1 and are rendered with `--> file:line:col`; usage errors exit with 2. Output is
deterministic: the same inputs give the same bytes.
The page provides `#app` for the program's markup and `#cantle-console` (when the page
defines one) for `println` output; a collapsible developer console opens with `?debug` or
the "Cantle console" button, and runtime errors — including errors inside event handlers,
which leave the page alive — appear in an overlay with the file, line, column and source
line. The browser APIs (`std.dom` and `std.web`) are documented in
[docs/WEB.md](../docs/WEB.md), together with the bundle format, the wasm ABI, the limits
(time budgets of 5 s for `main` and 2 s per handler, no sockets, CORS rules for `fetch`,
`localStorage` on `file://`) and the examples under [examples/web/](../examples/web/).
### Exit codes

| Code | Meaning |
|---:|---|
| 0 | Success: no diagnostics, the program finished, or all tests passed |
| 1 | A syntax error, a type error (`error[T0xxx]: ...`), a runtime error (`error: ...`), a failing test, an `expect` outside a test, or an unsupported construct (`error[E05xx]: ...`) |
| 2 | Usage error (unknown command/option, missing or extra argument), a file that cannot be read, or a missing dependency (``run `cantle install` ``) |
| 3–255 | The code passed to `std.process.exit(n)` / `std.env.exit(n)`, clamped to 0–255 |
| 70 | A panic: `panic("...")`, a failed `assert` or `assert_eq`, `unwrap()` on `None`/`Err`, index out of bounds, division by zero, integer overflow, an invalid `?`, ... |

In the human-readable mode of `lex`/`parse`/`check`, the **result** goes to stdout and the
**diagnostics** to stderr. `--json` writes one JSON document to stdout that contains both.

### JSON formats (`lex`, `parse`, `check`, `list`, `search`, `info`)

| Command | Document |
|---|---|
| `lex --json` | `{"file": "...", "tokens": [{"kind", "text", "start", "end", "line", "column"}], "diagnostics": [...]}` |
| `parse --json` | `{"file": "...", "tree": {"kind": "program", "start", "end", "children": [...]}, "diagnostics": [...]}` |
| `check --json` | `{"file": "...", "diagnostics": [...], "errors": N, "warnings": M, "types": {"errors", "warnings", "functions", "methods", "structs", "enums", "interfaces", "aliases", "consts", "impls", "tests", "checked_expressions"}}` (or `"types": null` when the checker was skipped) |
| `list --json` | `{"package": "...", "version": "...", "dependencies": [{"name", "requirement", "locked", "source", "installed"}]}` |
| `search --json` | `{"registry": "...", "query": "...", "packages": [{"name", "version", "description", "tags"}]}` |
| `info --json` | `{"name", "description", "tags", "latest", "versions", "registry", "checksum", "files"}` |

Each tree node is `{"kind": "<node kind>", "start": <byte>, "end": <byte>, "children": [...]}` and each
token leaf is `{"kind": "token", "text": "<source text>", "start": <byte>, "end": <byte>}`. A
diagnostic object is:

```json
{"code":"E0012","severity":"error","message":"...","file":"...","line":2,"column":14,"help":null,"notes":[]}
```

`severity` is `error`, `warning` or `lint` (0.1 only produces `error`). `start`/`end` are 0-based byte
offsets; `line` and `column` are 1-based and the column counts characters (Unicode scalars).

## Cantle 0.1 as implemented

The interpreter implements the 0.1 language of the reference. Type annotations are parsed and
ignored at run time (they do not restrict values); everything else below is executed.

### Items and declarations

| Item | Behaviour |
|---|---|
| `fn name(params) -> T { ... }` | Function. A file contains items only (no top-level statements); use `cantle eval` for a statement fragment. |
| `struct Name { field: T, ... }` | Struct with named fields, constructed as `Name { field: value, ... }` or positionally `Name(value, ...)`. Field order is declaration order. |
| `enum Name { A, B(T), C(x: T, y: U), }` | Unit, positional and named variants; constructed as `Name::A`, `Name::B(v)`, `Name::C { x: 1, y: 2 }`. An unqualified variant name works when it is unambiguous. |
| `impl Name { fn m(self) ... fn n(inout self) ... fn make() -> Name ... }` | Methods (first parameter `self`/`inout self`/`sink self`) and associated functions. `impl Trait for Type` registers the methods on `Type`. `Self` inside the block refers to the type. |
| `const NAME: T = expr` | Evaluated on first use in the current interpreter state. |
| `use path [as alias]`, `use path.*`, `pub use path` | Imports a module or an item: relative paths (`./name`, `../name`, `./sub/name`), files next to the importing file or in the project's `src/` (`name`, `sub.name`), the project's own package or a dependency (`use json`, `use json.parse`, `use json.*`), and the standard library (`use std.io.println`, `use std.math.*`). Only `pub` items are visible outside their module; `pub use` re-exports. See [Modules and `use`](../docs/PACKAGES.md#modules-and-use). |
| `mod name { ... }` | Inline module: its items are flattened into the file's single namespace. (File modules are loaded with `use`; a separate `mod` declaration is not required.) |
| `test "name" { ... }`, `bench "name" { ... }` | Collected by `cantle test`; `bench` blocks are parsed and stored but not timed yet. |
| `type Alias = T`, `interface I { ... }`, `extern "c" { ... }` | Accepted and ignored (type aliases are erased, interfaces have no dynamic dispatch yet). |
| `actor Name { ... }` | Not executed; a warning is printed on stderr. |

### Statements

`let` / `var` bindings (with destructuring patterns), assignment (`x = v`, `x += v`, `x -= v`, `x *= v`,
`x /= v`, `x %= v`, field/index/`*ptr` targets, chained targets such as `a.b[0].c = v`), expression
statements, `if`/`if let`, `while`, `while let pattern = expr`, `loop`, `for pattern in iterable`, `match` as a
statement, `return [value]`, `break [label] [value]`, `continue [label]`, `expect cond [, "message"]`
(tests only), and blocks. Statements are separated by newlines, never by `;` (`;` is a syntax
error, E0012). `if`, `match`, `loop` and blocks are expressions too.

### Expressions and operators

- Literals: integers (decimal, `0x`, `0o`, `0b`, `_` separators; a literal that does not fit in
  64-bit signed is an error), floats (`1.5`, `1e-3`, `f32`/`f64` suffixes), strings with escapes and
  `{expr}` interpolation, raw strings `r"..."` / `r###"..."###`, chars `'a'`, booleans, `()`.
- Arithmetic `+ - * / %` with precedence, unary `-` and `!` (and `~` on integers), bitwise
  `& | ^ << >>`, comparisons `== != < <= > >=` (not chainable), short-circuit `&& ||`, ranges
  `a..<b` (exclusive) and `a..=b` (inclusive; open-ended ranges are rejected with E0502).
  `+` is **not** defined for `String` or `List` — use interpolation or `StringBuilder` for text and
  `.extend(...)` for lists; this is a deliberate Cantle rule, not a limitation.
- Integer arithmetic is checked: overflow, `MIN / -1`, division or remainder by zero and a shift
  amount outside `0..64` are panics. Float division by zero yields `inf`/`-inf`/`NaN`.
- Calls `f(a, b)`, named arguments `f(x: 1, y: 2)`, method calls `v.m(a)`, associated calls
  `Type::f(a)`, turbofish `f::<T>(a)` (the type arguments are ignored), indexing `a[i]`, field
  access `a.b`, tuple index `t.0`, `?` on `Option`/`Result`, `&expr`/`*expr` (a `&` is accepted
  where a place is expected; `*` on a `Box`/`Shared` dereferences it), closures
  `|a, b| expr` / `|x| { ... }` (they capture variable *slots*, so they see later updates and can
  modify captured `var`s), and `if`/`match`/block expressions.
- There is no `??` operator; use `match` or `unwrap_or`.

### Pattern matching

`match` checks patterns in order and reports a non-exhaustive match as a runtime error; arms may
have guards (`pat if cond => ...`), or-patterns (`1 | 2`), literals, negative integers, ranges
(`0..=9`), wildcards `_`, bindings, tuples, lists with a rest (`[first, ..rest]`), struct patterns
(`Point { x, y }`, `Point { x, .. }`), enum patterns (`Some(v)`, `Shape::Circle(r)`), and a binding
`name @ pattern`. `let`/`for`/`if let`/`while let`/function parameters use the same pattern
machinery; a non-matching `let`/parameter is a runtime error. `match` arms with a block body may
omit the comma.

### Functions, parameters and methods

Parameters can be read-only (`x: T`), `inout x: T`, or `sink x: T`; the argument may carry the same
mode at the call site (`f(inout a)` is accepted, `f(a)` also works for an `inout` parameter if `a`
is a mutable place). Missing, extra, duplicate or unknown named arguments are runtime errors that
name the function. Recursion, mutual recursion and higher-order functions work; the call depth is
limited to 1000. `fn` values (named functions, associated functions, closures) can be stored in
variables, passed and returned. Method calls look for: a built-in method of the value's type, a
method from an `impl` block of that type, then a field holding a function.

### Strings, chars and format specifications

Strings are immutable UTF-8 `Rc<str>`; `StringBuilder` is the mutable buffer
(`StringBuilder::new()`, `.push_str(s)` / `.push(s)`, `.push_char(c)`, `.build()`; `+` does not
concatenate strings). Indexing a string by position is an error that suggests `.chars()` or
`.slice(start, end)`; `s.char_at(i)` returns `Option<Char>`.

Interpolation format specs follow `[[fill]align][sign][#][0][width][.precision][type]`:

| Part | Values |
|---|---|
| fill + align | `x<`, `x>`, `x^` (any fill char) or `<`, `>`, `^` |
| sign | `+`, `-`, ` ` |
| `#` | alternate form: `0x`, `0X`, `0b`, `0o` prefixes for integers |
| `0` | zero padding |
| width | minimum width in characters (a literal number only; `{x:<{w}}` is not supported) |
| `.precision` | floats: digits after the point; strings/chars: maximum characters; integers: minimum digits |
| type | integers: `x`, `X`, `b`, `o`; floats: `e`, `E`, `%` (default `.2`), otherwise decimal; other values: default `Show` |

`{{` and `}}` are literal braces. Examples: `"{3.14159:.2}"` → `3.14`, `"{255:#X}"` → `0XFF`,
`"{42:>6}"` → `    42`, `"{42:*^6}"` → `**42**`, `"{7:03}"` → `007`, `"{5:+}"` → `+5`,
`"{0.25:%}"` → `25.00%`.

### Show, equality and ordering

`show(v)` is the textual form used by `println`, interpolation and `eval`: strings, chars and
`StringBuilder` are printed raw at the top level, everything else uses its `Show` form: `()`,
`null`, `true`, `1`, `1.0` (floats always keep a `.0`), `'a'` (quoted), `"text"` (quoted and
escaped), `[1, 2, 3]`, `{1: "a"}` for maps, `{1, 2}` for sets, `(1, "x")` for tuples,
`Point { x: 1, y: 2 }`, `Some(5)`, `Ok(1)`, `Err("bad")`, `Circle(r: 1.0)`, `0..<10` (ranges keep their syntax),
`<fn name>`, `<closure>`, `<builtin name>`, `Shared(5)`, `Box(7)`. `==` compares values
structurally (lists, maps, sets, tuples, structs and enums by content); `<` and friends are defined
for numbers, chars, strings and bools; `v.compare(other)` / `v.eq(other)` return an ordering /
`Bool` for other values.

### Iterators and ranges

A range `a..<b` / `a..=b` and every `.iter()` return an `Iterator` value; `for x in iterable`
accepts a range, a list, a map (iterates `(key, value)` pairs), a set, a string (iterates chars),
an iterator, or anything with an `.iter()` method. Iterator adapters (`map`, `filter`, `enumerate`,
`zip`, `chain`, `take`, `skip`, `rev`) return new iterators over an eager snapshot of the current
elements; consumers are `collect`, `to_list`, `sum`, `fold`, `reduce`, `count`, `any`, `all`,
`find`, `position`, `for_each`, `min`, `max`, `last`, `nth`, `collect_string` and `next`. Calling an
adapter on a `List` directly (for example `xs.map(|x| x * 2)`) is the same as `.iter().map(...)`
followed by `collect`, so it returns a `List`. Ranges also have `start`, `end`, `contains`, `len`,
`is_empty`, `to_list`, `rev`, `iter`.

## Memory model in the interpreter

Cantle's memory model is value-based with copy-on-write and explicit ownership transfer. The
interpreter implements the observable rules:

- **Value semantics.** Assigning a struct, list, map, set, tuple or enum copies the value; mutating
  the copy never changes the original. Internally the copy shares an `Rc` until one side is written,
  at which point `Rc::make_mut` clones the data (copy-on-write). `Shared` is the only type with
  reference identity.
- **`let` and `var`.** A `var` binding (or field/index of one) can be assigned; assigning to a `let`
  binding, or calling an `inout` method on a `let` value, is a runtime error ("cannot assign to
  immutable binding"). `inout self` methods on a `var` receiver write the receiver back; on a
  temporary or `let` receiver they fail with the same error.
- **`inout` parameters** must be given a place (variable, field, element, map key, `*box`); the
  callee gets a temporary cell and the value is written back when the call returns, including
  through a chain of `inout` calls. `inout` on a literal or an arbitrary expression is a runtime
  error ("inout argument must be a place").
- **`sink` parameters** take ownership: after `f(sink s)` is called with a variable, that variable
  is *moved*. Reading a moved variable is a runtime error ("use of moved value `x`"); a `var`
  becomes usable again once it is assigned a new value, a `let` stays moved. Moving out of a `let`
  is allowed (the value leaves the binding). `sink self` methods consume the receiver. `drop(x)`
  consumes a variable the same way.
- **`Box<T>`** is an owned heap box (`Box::new(v)`, `.get()` / `.deref()`, `*b` to read, and field
  or index writes through the box); copying a `Box` copies its contents (value semantics), so a
  boxed value is still a value.
- **`Shared<T>` / `Weak<T>`** are the reference-counted shared cells: `Shared::new(v)`,
  `Shared::downgrade(s)` → `Weak<T>`, `w.upgrade()` → `Option<Shared<T>>` (`None` once all strong
  handles are gone), `.get()` / `.deref()` to read, `.clone()` for another handle,
  `.strong_count()`. Fields of a `Shared` cannot be assigned through the handle ("cannot mutate
  field of a `Shared` value"); a `Shared` value has reference identity, so two handles see the same
  cell. Cycles between `Shared` values are not collected (there is no GC; use `Weak` to break
  cycles).
- **No GC, no finalizers.** Every value is freed when its last `Rc` drops. `Rc<str>`, `Rc<Vec<_>>`
  and `Rc<RefCell<_>>` are the only shared allocations; everything else is owned.

## Standard library

### Functions

| Group | Names |
|---|---|
| `std.io` | `print(...)`, `println(...)`, `eprintln(...)` (any number of arguments, concatenated with `show`), `read_line() -> Option<String>`, `read_to_string() -> Result<String, String>`, `read_file(path) -> Result<String, String>`, `write_file(path, text) -> Result<(), String>` |
| `std.fs` | `read_string`, `read_to_string`, `write_string`, `exists` |
| `std.env` | `args() -> List<String>`, `var(name) -> Option<String>`, `cwd() -> String`, `exit(code)` |
| `std.process` | `exit(code)` (unwinds to the CLI, exit code clamped to 0–255) |
| `std.math` | `sqrt`, `abs`, `min`, `max`, `pow`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `floor`, `ceil`, `round`, `trunc`, `ln`, `log10`, `log2`, `exp`, `clamp` |
| `std.time` | `now_ms() -> Int`, `now_ns() -> Int` (since the Unix epoch) |
| `std.core` (prelude) | `panic(message)`, `assert(cond)`, `todo()`, `unreachable()`, `drop(value)` — usable without an import |
| `std.test` | `assert(cond)`, `assert_eq(actual, expected)` (prints left/right on failure) |
| `std.tensor` | Dense `f64` tensors with NumPy-style broadcasting: `zeros`, `ones`, `full`, `arange`, `rand`, `randn`, `randint`, `randperm`, `manual_seed`, `from_list`, `one_hot`, `zeros_like`/`ones_like`, `shape`, `ndim`, `size`, `numel`, `to_list`, `to_int_list`, `to_string`, `item`, `equal`, `allclose`, `neg`, `abs`, `exp`, `log`, `sqrt`, `tanh`, `relu`, `sigmoid`, `gelu`, `clamp`, `pow`, `square`, `add`, `sub`, `mul`, `div`, `maximum`, `minimum`, `eq`, `ne`, `lt`, `le`, `gt`, `ge`, `matmul`, `transpose`, `swap_axes`, `sum`, `mean`, `max`, `min`, `argmax`, `softmax`, `cross_entropy`, `mse_loss`, `reshape`, `ravel`, `flatten`, `slice`, `get`, `set`, `set_at`, `assign`, `index_select`, `cat`, `stack`; `+ - * /` and unary `-` also work on tensors (numbers are promoted to 0-d tensors). See [`../docs/AI.md`](../docs/AI.md) |
| `std.grad` | Reverse-mode automatic differentiation for `std.tensor`: `grad(loss[, params])`, `backward(loss)`, `zero_grad(tensor_or_list)`, `detach(t)`, `no_grad(closure)`, `is_grad_enabled()`; the same functions are also under `std.tensor.*`. See [`../docs/AI.md`](../docs/AI.md) |
| constructors | `List::new()`, `List::filled(value, count)`, `List::from(list_or_iter)`, `Map::new()`, `Set::new()`, `Set::from(list_or_iter)`, `StringBuilder::new()`, `StringBuilder::from(text)`, `String::new()`, `String::from(text)`, `Box::new(v)`, `Shared::new(v)`, `Shared::downgrade(s)`, `Weak::upgrade(w)`, `Array::filled(value, count)`, `Option::Some(v)`, `Option::None`, `Result::Ok(v)`, `Result::Err(e)`, `Char::from_code(code)`, `Int::from(x)`, `Float::from(x)`, `Int::parse(text)`, `Float::parse(text)`, `Iterator::empty()` |
| constants | `std.math.PI`, `TAU`, `E`, `INF`/`INFINITY`, `NAN`, `MAX_INT`, `MIN_INT`; `Int::MAX`, `Int::MIN`; `Float::INFINITY`, `NAN`, `EPSILON`, `MAX`, `MIN` |

`print`/`println`/`eprintln` are also available without an import in `cantle eval`.

### Methods

| Type | Methods |
|---|---|
| `String` | `len`, `byte_len`, `char_count`, `is_empty`, `to_uppercase`/`to_upper`, `to_lowercase`/`to_lower`, `trim`, `trim_start`/`trim_left`, `trim_end`/`trim_right`, `contains`, `starts_with`, `ends_with`, `find`, `rfind`, `split`, `split_whitespace`, `lines`, `replace`, `repeat`, `chars`, `bytes`, `parse_int`, `parse_float`, `slice(start, end)`, `char_at(i)`, `to_string`, `clone`, `to_view` |
| `Char` | `to_string`, `code`, `is_ascii`, `is_alphabetic`/`is_alpha`, `is_numeric`/`is_digit`, `is_alphanumeric`/`is_alnum`, `is_whitespace`, `is_uppercase`, `is_lowercase`, `to_uppercase`/`to_upper`, `to_lowercase`/`to_lower`, `clone` |
| `Int` | `abs`, `pow`, `min`, `max`, `clamp`, `to_string`, `to_float`/`as_float`, `to_int`/`as_int`, `to_char`, `is_even`, `is_odd`, `signum`, `clone` |
| `Float` | `abs`, `sqrt`, `pow`, `floor`, `ceil`, `round`, `trunc`, `min`, `max`, `clamp`, `to_string`, `to_int`/`as_int`, `to_float`/`as_float`, `is_nan`, `is_infinite`/`is_inf`, `is_finite`, `signum`, `sin`, `cos`, `tan`, `ln`, `log10`, `log2`, `exp`, `clone` |
| `Bool` | `to_string`, `clone` |
| `List` | `len`, `is_empty`, `push`/`append_item`, `pop`, `first`, `last`, `get(i)`, `insert(i, v)`, `remove(i)`, `clear`, `contains`, `index_of`, `swap(i, j)`, `reverse`, `sort`, `sort_by(f)`, `slice(start, end)`, `extend(other)`, `join(sep)`, `sum`, `min`, `max`, `to_list`, `clone`, and the iterator adapters `map`, `filter`, `fold`, `reduce`, `any`, `all`, `count`, `find`, `enumerate`, `zip`, `take`, `skip`, `rev`, `flatten`, `iter` |
| `Map` | `len`, `is_empty`, `insert(k, v)`, `get(k) -> Option<V>`, `remove(k) -> Option<V>`, `contains_key`/`has_key`, `keys`, `values`, `entries`/`items`, `clear`, `extend(other)`, `iter`, `clone` |
| `Set` | `len`, `is_empty`, `insert`, `contains`, `remove`, `clear`, `union`, `intersection`, `difference`, `iter`, `clone` |
| `Range` | `start`, `end`, `contains`, `len`, `is_empty`, `to_list`, `rev`, `iter` |
| `Iterator` | `next`, `map`, `filter`, `enumerate`, `zip`, `chain`, `take`, `skip`, `rev`, `collect`/`to_list`, `sum`, `fold`, `reduce`, `count`, `any`, `all`, `find`, `position`, `for_each`, `min`, `max`, `last`, `nth`, `collect_string` |
| `Option` | `is_some`, `is_none`, `unwrap`, `expect(msg)`, `unwrap_or(v)`, `unwrap_or_else(f)`, `unwrap_or_default`, `map`, `and_then`, `or`, `filter`, `ok_or(e)`, `as_ref`, `to_list`, `clone` |
| `Result` | `is_ok`, `is_err`, `unwrap`, `unwrap_err`, `expect(msg)`, `unwrap_or(v)`, `unwrap_or_else(f)`, `map`, `map_err`, `and_then`, `ok`, `err`, `context(msg)`, `clone` |
| `StringBuilder` | `push_str`/`push`/`append`, `push_char`, `len`, `is_empty`, `clear`, `build`/`finish`, `to_string`, `clone` |
| `Box` | `get`/`deref`, `clone` |
| `Shared` | `get`/`deref`, `strong_count`, `clone` |
| `Weak` | `upgrade`, `strong_count`, `clone` |
| `Tensor` | `shape`, `ndim`, `size`, `numel`, `to_list`/`tolist`, `to_int_list`, `to_string`/`str`, `item`, `is_leaf`, `requires_grad([flag])`, `detach`, `clone`/`copy`, `equal`, `allclose`, `add`, `sub`, `mul`, `div`, `matmul`/`mm`, `maximum`, `minimum`, `pow`, `square`, `neg`, `abs`, `exp`, `log`, `sqrt`, `tanh`, `relu`, `sigmoid`, `gelu`, `clamp`/`clip`, `sum`, `mean`, `max`, `min`, `argmax`, `softmax`, `cross_entropy`, `mse_loss`, `t`/`transpose`, `swap_axes`, `reshape`, `ravel`/`flatten`, `slice`, `get`/`at`, `set`, `set_at`, `assign`, `index_select`, `backward`, `zero_grad`, `grad()` (the accumulated gradient as `Option<Tensor>`, for leaves) |
| any | `to_string`, `clone`, `eq`, `compare` |

### Tests and unsupported constructs

`cantle test` runs `test "name" { ... }` blocks. Inside a test body `assert`, `assert_eq` (after
`use std.test.assert_eq`), `expect cond, "message"` and `panic("message")` report failures with
`file:line:column`.

Constructs that are parsed but not implemented in the interpreter stop with an `E05xx` diagnostic
(exit code 1):

| Code | Construct | Message |
|---|---|---|
| E0502 | `region r { ... }` | `` `region` blocks (manual memory regions) `` |
| E0502 | `'label: expr` on a non-loop expression | labels on non-loop expressions |
| E0502 | `par for ...` | `` `par for` parallel loops `` |
| E0502 | open-ended range `a..` | open-ended ranges (write both bounds, e.g. `0..<n`) |
| E0502 | `.Variant` enum shorthand | enum shorthand `.{}` (write the qualified variant `Enum::{}` instead) |
| E0502 | other expression kinds not handled | expression `<node kind>` |
| E0503 | destructuring an `inout` parameter | destructuring an `inout` parameter |

## Tests

```sh
cargo test --workspace                                   # 208 tests
cargo test -p cantle-parser --test conformance -- --nocapture   # conformance: 106/106
cargo test -p cantle-parser --test fuzz -- --nocapture          # parser fuzz: N damaged sources
cargo test -p cantle-cli --test project -- --nocapture          # projects, packages, REPL
cargo test -p cantle-cli --test web                              # 19 tests of `cantle build --target web`
(cd ../web-runtime && cargo test --release)                      # 18 tests of the browser runtime
node ../examples/web/verify/verify.mjs                           # headless Chromium: 132 checks on the built examples
cargo test -p cantle-interp --test tensor                       # 23 tests of std.tensor and std.grad
./target/release/cantle test tests/language.cnt           # 17 Cantle test blocks
for p in ../packages/*/; do (cd "$p" && ../../compiler/target/release/cantle test); done   # 158 package tests
```

| Test suite | What it checks | Count |
|---|---|---:|
| `cantle-diag` unit | span/line/column arithmetic (LF, CRLF, CR, Unicode), diagnostic ordering, human and JSON output, escapes | 7 |
| `cantle-lexer` unit | every token kind, numbers, strings, interpolation, raw strings, comments, newline suppression rules, lexical diagnostics, absolute spans | 27 |
| `cantle-parser` unit | precedence, `>>` splitting, struct literal vs condition, `if let`, trailing closures, `?`, interpolation spans, error recovery, depth limit, forward-looking syntax, dumps/JSON | 23 |
| `cantle-parser` conformance | the 106 ` ```cnt ` blocks of the reference (86 whole programs + 20 body fragments), `examples/*.cnt` | 3 |
| `cantle-parser` fuzz | 3120 seeded damaged sources + 400 token soups + 200 bracket floods + over-deep nesting: no panic, spans in bounds, bounded diagnostics | 5 |
| `cantle-typeck` unit | type assignment and joins, generic parameter matching, built-in tables, module index | 12 |
| `cantle-typeck` `typeck.rs` | every `T0xxx` rule with a negative and a positive test, generics, closures, interfaces, imports, `Any`, `TypeReport`, span ordering | 81 |
| `cantle-typeck` `corpus.rs` | every parseable `.cnt` file in the repository (examples, packages, compiler tests/bench) has zero type diagnostics | 2 |
| `cantle-typeck` `fuzz.rs` | prefixes, random damage and random token soup of real programs: no panic, spans in bounds and sorted | 4 |
| `cantle-interp` integration | arithmetic and precedence, checked overflow, bitwise operators, conversions, strings/chars/interpolation specs, builders, lists/maps/sets, value semantics and copy-on-write, `inout` write-back, `sink` moves and use-after-move, `Shared`/`Weak`/`Box`, closures, recursion and higher-order functions, enums and patterns, `?` and `Option`/`Result`, loops and labels, iterators, panics and exit codes, error rendering with file/line/column, `test` blocks, E05xx codes | 38 |
| `cantle-interp` modules (`tests/modules.rs`) | plain, relative and nested imports; selective imports, aliases and globs; `pub` visibility and private items; missing module, syntax error and runtime error locations; circular imports; modules importing modules; structs and enums across modules; constants; module state isolation; `test` blocks with module prefixes; package self-imports and dependency imports; loading a file once; `eval` and REPL source loading with imports | 19 |
| `cantle-interp` tensor (`tests/tensor.rs`) | construction and printing, broadcasting and shape errors, `+ - * /` and every math function with gradients checked against finite differences, `matmul` shapes (vector, matrix, batched), reductions and `keepdim`, softmax, cross entropy and MSE losses, indexing, slicing, `cat`/`stack`, in-place rules (`assign`, `set`, `set_at`, non-leaf and `requires_grad` guards), `no_grad`, `grad` / `backward` / `zero_grad`, accumulation, and the error messages of invalid shapes and indices | 23 |
| `cantle-cli` unit | TOML manifest and lockfile round trips, version requirements, package names, index JSON, search matching | 14 |
| `cantle-cli` end-to-end (`cli.rs`) | version/help, exit codes, `lex`/`parse`/`check` human and JSON output, stdin, syntax diagnostics, valid JSON | 21 |
| `cantle-cli` end-to-end (`run.rs`) | exact output of all examples (including the multi-file `examples/modules/main.cnt`) plus `merhaba.cnt`/`tur.cnt`, stdin word count, program arguments, `run -`, runtime error and panic diagnostics and exit codes 0/1/2/70, `eval` printing, `test` pass/fail/default directory, unchanged `check`/`parse`/`lex`, and robustness: ~240 damaged variants of the examples, 80 random token soups and garbage input for every command never abort the process (no `panicked at`, no stack overflow, exit code always 0/1/2/70) | 37 |
| `cantle-cli` end-to-end (`project.rs`) | `new`, `init`, the `add`/`install`/`run`/`test`/`list`/`update`/`remove` flow with a scratch `CANTLE_HOME`, missing dependency errors, `publish` to a local registry and consuming the published package, `search`/`info` (text and JSON), commands outside a project, unknown packages, local modules in a project, arguments after `--`, REPL sessions (expressions, bindings, syntax and runtime errors reported on the typed line, `:env`, `:help`, project modules, missing dependencies) and per-command `--help` | 14 |
| `cantle-cli` end-to-end (`web.rs`) | `cantle build --target web`: help and target list, single-file and project builds, the embedded wasm equals `web-runtime/cantle_web_runtime.wasm`, the `CWEB` bundle, project modules and path dependencies, `--title` escaping, `--minify`, determinism, `--runtime`, error cases and exit codes, the committed example pages rebuild byte-identically | 19 |
| `web-runtime` (`../web-runtime/tests/runtime.rs`) | the wasm ABI natively: bundle round trips and rejection, `main` output and errors with positions, handler dispatch (event fields, zero-argument handlers, unknown ids, handler errors), the main and handler time budgets, reset, modules and path dependencies loaded from the bundle | 18 |
| `examples/web/verify/verify.mjs` | headless Chromium (no npm packages): every example boots and mutates the DOM (counter, temperature converter, todo with `localStorage`, SPA routes and titles, fetch success / 404 / network failure), stdout in `#cantle-console`, the developer console with `?debug`, the toggle button, and error overlays for errors in `main` and in a handler; writes the screenshots in `examples/web/verify/` | 132 checks |
| `tests/language.cnt` | 17 Cantle `test` blocks: arithmetic, conversions, float formatting, strings/chars/interpolation, lists, maps/sets, structs/enums/patterns, closures, `inout`/`sink`, `Option`/`Result`/`?`, iterators, panics, `assert`/`assert_eq` | 17 blocks |
| `packages/*/tests/*_test.cnt` | 158 Cantle `test` blocks across the fifteen standard packages: `json` 10, `mathx` 8, `random` 11, `time` 8, `strings` 11, `collections` 11, `term` 11, `cli` 10, `algo` 12, `tensor` 19, `ml` 9, `game` 1, `http` 14, `auth` 14, `db` 9 | 158 blocks |

All fuzz-style tests are deterministic (seeded generators) and need no extra crates. The
`project.rs` tests drive the real `cantle` binary in a scratch directory with its own `CANTLE_HOME`,
so they never touch the user's cache, and they use the repository's `packages/` directory as a
local registry (no network access).

## Performance and benchmarks

Measured on the development container (Linux x86_64, `cargo build --release`, release profile
`opt-level = 3`), wall-clock time of the whole process including startup:

| Benchmark | Output | Release | Debug |
|---|---|---:|---:|
| `bench/fib.cnt` — naive recursive `fib(30)` (2.7 million calls) | `fib(30) = 832040` | **~3.5 s** (3.50–4.00 s across runs) | ~62 s |
| `bench/loop.cnt` — one million `for` iterations with `sum = sum + i % 7` | `sum = 2999998` | **0.6–1.0 s** (0.61 s idle, 0.80–1.05 s under load) | not measured |

```sh
cargo build --release
time ./target/release/cantle run bench/fib.cnt
time ./target/release/cantle run bench/loop.cnt
```

Optimizations that produced these numbers (all in the interpreter, no changes to the language):
blocks are evaluated without allocating a `Vec` of statements; `for` over a range iterates lazily
without materializing a list, and `for` over a list iterates in place without cloning it; a plain
identifier path (`x`) is resolved with a fast path that does not build a `Vec<String>` (also used by
the callee resolver and `place_of`); argument binding does not allocate per-argument token vectors.
`fib(30)` went from 5.05 s to about 3.5 s and a simple one-million-iteration loop from 1.00 s to
about 0.5 s (that loop has since been extended with `% 7` in `bench/loop.cnt`, which is the 0.6–1.0 s
above). The container is shared, so wall-clock numbers move by ±20% between runs.

The interpreter is a tree-walking prototype: it is fast enough for examples, tests and small tools,
and it is not in the same class as compiled code. Performance work for 0.2+ moves execution to the
planned MIR/codegen pipeline; the interpreter will remain for the REPL and `const fn`.

### AI kernels

`std.tensor` runs its kernels as Rust loops over contiguous `f64` slices inside the interpreter
process; `examples/ai/benchmark` times them and one Adam step of a 128 → 128 → 10 MLP on 784-feature
inputs (101,770 parameters). Measured on an aarch64 Linux virtual machine, single-threaded, release
build, across six runs on a shared machine — it is noisy, so both a typical value and the observed
range are given:

| Operation | Typical | Range |
|---|---:|---:|
| `add` [1000, 1000] | 2.7 ms | 2.5 – 6.1 ms |
| `mul` [1000, 1000] | 2.9 ms | 2.5 – 4.3 ms |
| `exp` [1000, 1000] | 7.9 ms | 7.5 – 15.4 ms |
| `sum` [1000, 1000] → scalar | 1.8 ms | 0.8 – 3.8 ms |
| `matmul` 512 × 512 | 62 ms (~4.3 GFLOPS) | 51 – 105 ms (first call 49 – 113 ms) |
| `matmul` 256 × 256 | 7.1 ms | 6.1 – 12.5 ms |
| `matmul` [128, 784] × [784, 128] | 11.4 ms | 10.1 – 17.0 ms |
| `softmax` [256, 10] | 0.033 ms | 0.033 – 0.034 ms |
| `cross_entropy` [256, 10] | 0.029 ms | 0.029 – 0.109 ms |
| `mse_loss` [256, 10] | 0.023 ms | 0.022 – 0.073 ms |
| `matmul` 512 × 512 forward + backward | ~300 ms | 218 – 445 ms |
| MLP training step (batch 128, Adam) | ~43 ms | 28 – 75 ms |
| MLP forward only (batch 128) | ~11 ms | 6.8 – 22 ms |

The matrix product is an `i-k-j` loop over row-major slices, which keeps the inner loop contiguous
and reaches a few GFLOPS without SIMD intrinsics or threads. Each tensor operation is one builtin
call, so interpreter overhead is small next to the kernels for large tensors but visible for tiny
ones (hundreds of elements); layers written in Cantle cost a handful of calls per forward pass.
There are no GPU kernels, no fused kernels and no multithreaded BLAS.

## Known limitations

- **Gradual type checking, dynamic execution.** `cantle check` runs the static type checker, but
  `cantle run` and `cantle test` do not: the interpreter executes the program dynamically and type
  annotations are ignored at run time. There is no borrow or mutability checking, no structural
  interface checking, and the checker's view of imported non-`std` modules is `Any` (see
  "`cantle check` and the type checker" above for the exact rules and limits). Every error the
  checker does not catch is a *runtime* error (exit 1) or panic (exit 70) found while running the
  program. `interface` dispatch, `actor`s, `async`/`await`, `with` effect clauses, attributes and
  `extern` blocks are not executed (they parse, and some produce a warning or an E05xx error).
- **No static borrow checker.** `inout`/`sink`/mutability rules are enforced dynamically at the
  moment of the call or assignment. Moving out of a field or element of a `let` aggregate is not
  tracked as a move (only variables are); use-after-move is reported for variables. A `let` binding
  cannot be mutated, including a list bound with `let` (`push` needs a `var`).
- **`let` move state.** A `let` variable that has been passed to a `sink` parameter stays moved;
  a `var` becomes usable again after it is assigned. There is no flow-sensitive analysis that could
  accept a `let` re-bound in another branch.
- **No GC.** `Shared` cycles leak; `Weak` is the way to break them. `region` blocks and `Weak`
  lifetime checking are future work (E0502).
- **Modules are files loaded on demand.** Each `.cnt` file is a module; there is no `mod`
  declaration to write and no directory-level namespace beyond the file paths. Only `pub` items
  cross a module boundary; there is no `pub(crate)`/`pub(super)`, no inline module with its own
  namespace (`mod name { ... }` is flattened into its file), no conditional compilation and no
  separate compilation or caching of parsed modules. Cyclic imports are rejected (a cycle would be
  needed only for mutually recursive types across files). `use` paths are resolved from the
  importing file, so a file moved to another directory may need its relative imports updated.
- **Package manager scope.** `cantle install` resolves the direct dependencies in `Cantle.toml`;
  it does not install a dependency's own dependencies, and there is no version-conflict solver (one
  version per package name in `Cantle.lock`). Versions are `MAJOR.MINOR.PATCH` with exact, `^` and
  `>=` requirements. There are no features, optional dependencies, workspaces or build scripts.
- **Registries are simple.** A registry is a directory or a base URL with `index.json` and the
  package files. Remote registries are read with `curl` from static URLs (for example
  `raw.githubusercontent.com`); there is no upload endpoint, no accounts, no authentication, no
  private registries and no signature verification beyond the SHA-256 checksum recorded in the
  index. `cantle publish` writes `index.json` only for a local registry directory; for a remote
  registry it prints the index entry to commit.
- **No optimizer.** Constant folding, inlining and dead-code elimination are absent; `const` items
  are evaluated lazily at run time.
- **AI is CPU-only and run-time.** `std.tensor` and `std.grad` are implemented in the interpreter
  with dense `f64` storage, plain single-threaded loops (no SIMD intrinsics, no threads, no GPU
  kernels) and an autograd graph recorded at run time; `grad` is not yet an effect in the type
  checker. There are no convolution, attention, embedding, normalization or dropout builtins, and
  the `tensor` / `ml` packages are ordinary Cantle packages whose dependencies are not transitive.
  See [`../docs/AI.md`](../docs/AI.md).
- **Data structure costs.** `Map` and `Set` are insertion-ordered vectors with linear lookup (good
  for small collections, O(n) for large ones); `Iterator` adapters snapshot the current elements;
  strings are immutable and `+` does not concatenate.
- **Call depth 1000.** Deep recursion beyond that is a clean runtime error rather than a stack
  overflow; there is no tail-call optimization.
- **Language corners.** A `{` or `}` inside a string literal must be doubled (`{{`, `}}`) because
  `{expr}` is interpolation; there is no `??` operator and no ternary. `std.env.var(name)` is a
  keyword-named builtin and has to be called through its full path (`std.env.var("HOME")`); a bare
  `var(...)` cannot start an expression, and `use std.env` (without `.*`) is rejected — use
  `use std.env.*` or the full path.
- **`bench` blocks and `--json` for `run`/`eval`/`test`** are not implemented. `cantle test` prints
  plain text only; `bench` blocks are parsed and stored but not timed. Format specs do not support
  dynamic width/precision (`{x:<{w}}`).
- **No formatter, linter, language server, debugger or doc generator.** The parser tree is lossy
  (comments and newlines are not in it), so `fmt`, `lint`, `lsp`, `dbg` and `doc` do not exist.
  Diagnostics are plain text without colour. `cantle repl` is a line-oriented session on the
  interpreter, not a JIT.
- **REPL details.** Each line is parsed as a fragment on top of the session's accumulated source;
  `:` commands are handled by the REPL and are not part of the session source. Multi-line input is
  collected while brackets are open.
- **Examples use Turkish identifiers.** The files in `../examples/` that predate this work keep
  their Turkish names (`merhaba.cnt`, `tur.cnt`, ...); new code and tests are written in English.
- **Platform.** Developed and tested on Linux (x86_64 and aarch64 containers); the code uses only
  `std` plus `curl` for remote registries and should build on macOS and other desktops, but it has
  not been tested there. There is no Windows build script and no wasm target. The installer
  supports Linux and macOS.

## Roadmap

| Step | Crate | Responsibility | Version |
|---:|---|---|---|
| 1 | `cantle-syntax` | typed AST, lossless CST, tree queries | 0.1–0.2 |
| 2 | `cantle-hir` | name resolution, module/package graph, desugaring | 0.2 |
| 3 | `cantle-types` | bidirectional local inference, generics, interfaces, coherence | 0.2 |
| 4 | `cantle-borrow` | borrow/lifetime inference and checking, region checking, `@noalloc` analysis | 0.2 |
| 5 | `cantle-effects` | effect inference and checking (`async`, `grad`, `io`, `with`); `std.grad` provides run-time autodiff today | 0.2–0.3 |
| 6 | `cantle-mir` | SSA-based mid-level IR, drop elaboration, monomorphization | 0.2 |
| 7 | `cantle-opt` | MIR optimizations, bounds-check elimination, escape analysis | 0.2 |
| 8 | `cantle-const-eval` | `const fn`, array/tensor sizes, compile-time evaluation | 0.2 |
| 9 | `cantle-codegen-llvm` | LLVM IR, debug info, LTO, PGO | 0.1–0.2 |
| 10 | `cantle-codegen-cranelift` | fast debug builds, REPL/JIT | 0.2–0.3 |
| 11 | `cantle-codegen-gpu` | SPIR-V, CUDA/HIP (CPU tensor kernels in `std.tensor` exist) | 0.4+ |
| 12 | `cantle-interp` | interpreter (REPL, `const fn`); the 0.1 prototype exists | 0.2–0.3 |
| 13 | `cantle-db` | query-based incremental compilation (salsa) | 0.2 |
| 14 | `cantle-lsp` | language server | 0.2–0.3 |
| 15 | `cantle-fmt` / `cantle-lint` | formatter, lint | 0.2 |
| 16 | `cantle-doc` / `cantle-test` / `cantle-bench` | `///` docs, `test`/`bench` runner | 0.2–0.3 |
| 17 | `cantle-bindgen` / `cantle-abi` | C/C++/Rust/Python/JS bridges, C ABI, `@repr(c)` | 0.2–0.4 |

Immediate next steps: a `cantle-hir` name-resolution pass that the interpreter can reuse for early
errors, golden diagnostic tests, colour output, a `cantle fmt` based on a lossless tree, and
replacing the interpreter's dynamic checks with the static front end as each crate lands.

## Documentation

- Language reference, grammar and open questions: [`../docs/`](../docs/)
- Installing the toolchain: [`../docs/INSTALL.md`](../docs/INSTALL.md)
- Projects, packages, registries, modules and the standard packages: [`../docs/PACKAGES.md`](../docs/PACKAGES.md)
- AI: `std.tensor`, `std.grad`, the `tensor` and `ml` packages, examples and benchmarks: [`../docs/AI.md`](../docs/AI.md)
- Web pages: `cantle build --target web`, `std.dom`, `std.web`, the page runtime, limits and examples: [`../docs/WEB.md`](../docs/WEB.md)
- Standard packages: [`../packages/`](../packages/)
- Conformance report and deliberate deviations: [CONFORMANCE.md](CONFORMANCE.md)
- Examples: [`../examples/`](../examples/) — `fizzbuzz.cnt`, `fibonacci.cnt`, `word_count.cnt`,
  `shapes.cnt`, `matrix.cnt`, `calculator.cnt`, `merhaba.cnt`, `tur.cnt`, and the multi-file
  `modules/main.cnt` (`greeter.cnt`, `util/text.cnt`); the AI programs under
  [`../examples/ai/`](../examples/ai/) (`linear_regression`, `xor`, `mlp_classifier`, `char_lm`,
  `benchmark`); the browser examples under [`../examples/web/`](../examples/web/) (`hello`,
  `counter`, `todo`, `spa`, `fetch_demo`), their gallery `examples/web/index.html` and the
  verification script `examples/web/verify/verify.mjs`

## Contributing

All code, comments, diagnostics, help texts and documentation are written in English. New runtime
diagnostics should start with a lower-case message, name the value types involved, and carry the
span of the offending expression; syntax diagnostics come from the parser with an `E00xx` code.
`tests/language.cnt` is the place to add a language-level regression test;
`crates/cantle-interp/tests/interp.rs` for interpreter internals;
`crates/cantle-interp/tests/modules.rs` for module loading and `use` resolution;
`crates/cantle-cli/tests/run.rs` for command line behaviour;
`crates/cantle-cli/tests/project.rs` for projects, packages, the registry and the REPL;
`crates/cantle-cli/tests/web.rs` and `../web-runtime/` for the web target (rebuild
`web-runtime/cantle_web_runtime.wasm` with `web-runtime/build.sh` after changing the
interpreter). If you add
a syntax form to the parser, update the grammar in `../docs/` first, and if the behaviour
deliberately differs from the reference, add an entry to [CONFORMANCE.md](CONFORMANCE.md). When a
standard package changes, run `python3 ../scripts/build-index.py` so `packages/index.json` stays
in sync.
