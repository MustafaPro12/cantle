<div align="center">

# Cantle

**The one language without a garbage collector for AI, web, interfaces, games and native apps.**

Cantle Programming Language · Design documents complete, first compiler skeleton working (pre-0.1)

</div>

---

Cantle is a new programming language that aims to combine Rust's GC-free memory safety and raw speed, C++'s closeness to the hardware, Python's readability and JavaScript's ease on the web in a single language. It comes with **Cantle UI**, a user-interface toolkit written from scratch, with embedded tensors and automatic differentiation for AI, and with **Cantle Bridge**, which lets you use other languages' libraries through one package experience.

> **Status:** Cantle programs run today: the `cantle` tool installs with one `curl` line, lexes, parses and executes Cantle source (`cantle run`, `cantle eval`, `cantle test`, `cantle repl`), loads multi-file modules with `use`, and manages projects and packages (`cantle new`, `add`, `install`, `publish`, ...) against a package registry, with nine standard packages written in Cantle. The static type checker, borrow checker and native code generator for the full language do not exist yet; the first target is **0.1 "Spark"** in the roadmap below. Alongside the language, **Cantle UI** is a working Rust toolkit in `ui/` (47 widgets, paint effects, animation, damage-tracked incremental rendering, 21 demo screenshots).

## Why Cantle?

- **No garbage collector.** No pauses, no GC thread, no heap scanning, no write barriers. Memory is managed through value semantics, ownership and deterministic destruction.
- **Safety without writing lifetimes.** `let` / `inout` / `sink` parameter modes and compiler-inferred lifetimes make everyday code safe without lifetime annotations.
- **First-class for AI.** Tensors, shape checking, automatic differentiation via the `grad` effect, GPU kernels, SIMD and cache-friendly data layout.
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
| 0.1 "Spark" | Language core, GC-free memory model, LLVM, C FFI, `cantle` CLI, narrow standard library, first LSP | In progress — lexer, parser and a tree-walking interpreter (`cantle run`) are ready |
| 0.2–0.3 | `region`, dynamic interfaces, wasm, full package manager and hosted registry, full LSP, debugger, JIT REPL, C++ bridge, async/actors | Planned — a first package manager, registry index and interpreter REPL already exist |
| 0.4 | Tensors, `grad`, `cantle-ml`, GPU, Python bridge, WASM Component | Planned |
| 0.5 | **Cantle UI** desktop release | Prototype in `ui/` — headless Rust toolkit with renderer and demos |
| 0.6 | Game engine support, Cantle UI for web | Planned |
| 0.7–1.0 | Mobile, JVM/.NET bridges, stability, 1.0 | Planned |

For the full plan see the [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md). For what makes Cantle original, see [Distinctive Features](docs/design/Distinctive-Features.md).

## Running Cantle today

Install the `cantle` command (Linux and macOS, POSIX `sh`; a prebuilt release is downloaded when one exists, otherwise the compiler is built from source with Cargo):

```sh
curl -fsSL https://raw.githubusercontent.com/MustafaPro12/cantle/main/install.sh | sh
```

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
```

What works today:

- **Language.** The 0.1 subset — functions and closures, structs, enums and `impl` blocks, pattern matching, `Option`/`Result` with `?`, `let`/`var`, `inout`/`sink` parameters with move tracking, value semantics, `List`/`Map`/`Set`, string interpolation, `test` blocks and a small `std` library — executed by the interpreter.
- **Modules.** Every `.cnt` file is a module. `use helpers`, `use ./util/text`, `use ../shared`, `use sub.mod`, `use json`, `use json.parse`, `use json.*`, `use ... as alias` and `pub use` all work; only `pub` items are visible outside a module, each file loads once, and missing modules, private items and cycles are reported with the file and line. See [`examples/modules/`](examples/modules/).
- **Projects and packages.** `cantle new`, `init`, `add`, `remove`, `install`, `list`, `search`, `update`, `info` and `publish` manage `Cantle.toml`, `Cantle.lock`, a local package cache (`~/.cantle/packages/<name>/<version>/`) and a registry (`packages/index.json`, local or fetched from a static URL).
- **Standard packages.** Nine packages written in Cantle under [`packages/`](packages/): `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli` and `algo`, each with tests (`cantle test` in the package directory) and doc comments.
- **REPL.** `cantle repl` evaluates statements line by line, keeps bindings, definitions and imports, loads project modules and installed packages, and has `:help`, `:load`, `:env`, `:clear` and `:quit`.

Diagnostics, CLI help and documentation are in English.

Status: 208 Rust tests pass, 92 Cantle test blocks pass across the standard packages, all 106 code blocks in the language reference parse without diagnostics, and fuzzing with thousands of damaged inputs produced no panic. The interpreter is a dynamic prototype: the static type checker, borrow checker, effect system and native code generation do not exist yet.

- [Installing Cantle](docs/INSTALL.md) — the `curl` installer, options, building from source, platforms
- [Projects, packages and modules](docs/PACKAGES.md) — manifest, lockfile, registry, publishing, `use` rules, standard packages
- [Standard packages](packages/) — `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`
- [Compiler and interpreter](compiler/README.md) — crate map, CLI, supported language subset and limitations
- [Conformance report](compiler/CONFORMANCE.md) — the 106 reference blocks and deliberate deviations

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

Benchmark on a 10,000-node tree: steady command build 0.55 ms, reactive update 0.72 ms; an empty frame takes 70 µs with no allocations, and a small hover change re-rasterizes 2 of 345 tiles in 0.6 ms. A full 1440×900 software repaint is about 65 ms, which is why interactive frames use the incremental path. See [ui/README.md](ui/README.md) for the screenshot gallery, the component table and the benchmark before/after, and [ui/docs/ARCHITECTURE.md](ui/docs/ARCHITECTURE.md) for the engine internals. The live browser demo is in [ui/web-demo/index.html](ui/web-demo/index.html).

## Documentation

- [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md) — vision, design, architecture, roadmap and risks
- [Cantle Language Reference (draft)](docs/reference/Cantle-Language-Reference.md) — lexical structure, EBNF grammar, type system, memory model and every language rule
- [EBNF grammar](docs/reference/grammar.en.ebnf) — machine-readable grammar
- [Distinctive Features](docs/design/Distinctive-Features.md) — what Cantle does that other languages cannot, what is new and what it costs
- [Decisions on the open questions](docs/reference/Open-Questions-Decisions.md) — how questions S-01…S-42 were closed
- [RFCs](docs/rfcs-en/) — language change proposals; 0001–0007 accepted
- [Architecture Decision Records](docs/decisions-en/) — decisions taken and their rationale (0001–0007)
- [Cantle UI](ui/README.md) — the user-interface toolkit: features, screenshots, benchmark, limitations
- [Cantle UI architecture](ui/docs/ARCHITECTURE.md) — arena, signals, layout, paint effects, animation, damage tracking, virtual lists
- [Installing Cantle](docs/INSTALL.md) — the `curl` installer, options, building from source, platforms
- [Projects, packages and modules](docs/PACKAGES.md) — manifest, lockfile, registry, publishing, `use` rules, standard packages
- [Standard packages](packages/) — `json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`
- [Compiler and interpreter](compiler/README.md) — crate map, CLI, supported language subset and limitations
- [Conformance report](compiler/CONFORMANCE.md) — the 106 reference blocks and deliberate deviations
- Türkçe: [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md), [Cantle Dil Referansı (taslak)](docs/reference/Cantle-Dil-Referansi.md), [EBNF dilbilgisi](docs/reference/grammar.ebnf), [Açık soruların kararları](docs/reference/Acik-Sorular-Kararlari.md), [RFC'ler](rfcs/), [Mimari Karar Kayıtları](decisions/README.md)

## Contributing

Cantle is in active development; the most valuable contributions right now are ideas, criticism, language-design discussions, standard packages and bug reports. For contribution rules, licensing and governance see [CONTRIBUTING.md](CONTRIBUTING.md) and [GOVERNANCE.md](GOVERNANCE.md).

## License

Code is dual-licensed under `MIT OR Apache-2.0`. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE) for details. Documentation is licensed under `CC BY 4.0`. Brand usage is governed by [TRADEMARK.md](TRADEMARK.md).
