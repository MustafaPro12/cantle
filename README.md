<div align="center">

# Cantle

**The one language without a garbage collector for AI, web, interfaces, games and native apps.**

Cantle Programming Language · Design documents complete, first compiler skeleton working (pre-0.1)

</div>

---

Cantle is a new programming language that aims to combine Rust's GC-free memory safety and raw speed, C++'s closeness to the hardware, Python's readability and JavaScript's ease on the web in a single language. It comes with **Cantle UI**, a user-interface toolkit written from scratch, with embedded tensors and automatic differentiation for AI, and with **Cantle Bridge**, which lets you use other languages' libraries through one package experience.

> **Status:** The design documents are complete and the first compiler skeleton works: the `cantle` command-line tool can lex and parse Cantle source code (`cantle check file.cnt`, `cantle parse`, `cantle lex`). There is no type checker, borrow checker, interpreter or code generator yet; the first target is **0.1 "Spark"** in the roadmap below.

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
| 0.1 "Spark" | Language core, GC-free memory model, LLVM, C FFI, `cantle` CLI, narrow standard library, first LSP | In progress — lexer and parser ready |
| 0.2–0.3 | `region`, dynamic interfaces, wasm, package manager and registry alpha, full LSP, debugger, REPL, C++ bridge, async/actors | Planned |
| 0.4 | Tensors, `grad`, `cantle-ml`, GPU, Python bridge, WASM Component | Planned |
| 0.5 | **Cantle UI** desktop release | Planned |
| 0.6 | Game engine support, Cantle UI for web | Planned |
| 0.7–1.0 | Mobile, JVM/.NET bridges, stability, 1.0 | Planned |

For the full plan see the [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md). For what makes Cantle original, see [Distinctive Features](docs/design/Distinctive-Features.md).

## Compiler (first skeleton)

Under `compiler/` there is a Rust workspace with four crates: `cantle-diag` (diagnostics), `cantle-lexer` (lexer), `cantle-parser` (parser) and `cantle-cli` (the `cantle` command).

```sh
cd compiler
cargo build --release
./target/release/cantle check ../examples/tur.cnt
./target/release/cantle parse --json ../examples/merhaba.cnt
./target/release/cantle lex ../examples/merhaba.cnt
```

Status: 86 tests pass, all 106 code blocks in the language reference parse without diagnostics, and fuzzing with 3,120 mutated inputs produced no panic. Semantic analysis, type checking, borrow checking and code generation do not exist yet; see [compiler/README.md](compiler/README.md) and [compiler/CONFORMANCE.md](compiler/CONFORMANCE.md) for details.

## Documentation

- [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md) — vision, design, architecture, roadmap and risks
- [Cantle Language Reference (draft)](docs/reference/Cantle-Language-Reference.md) — lexical structure, EBNF grammar, type system, memory model and every language rule
- [EBNF grammar](docs/reference/grammar.en.ebnf) — machine-readable grammar
- [Distinctive Features](docs/design/Distinctive-Features.md) — what Cantle does that other languages cannot, what is new and what it costs
- [Decisions on the open questions](docs/reference/Open-Questions-Decisions.md) — how questions S-01…S-42 were closed
- [RFCs](docs/rfcs-en/) — language change proposals; 0001–0007 accepted
- [Architecture Decision Records](docs/decisions-en/) — decisions taken and their rationale (0001–0007)
- Türkçe: [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md), [Cantle Dil Referansı (taslak)](docs/reference/Cantle-Dil-Referansi.md), [EBNF dilbilgisi](docs/reference/grammar.ebnf), [Açık soruların kararları](docs/reference/Acik-Sorular-Kararlari.md), [RFC'ler](rfcs/), [Mimari Karar Kayıtları](decisions/README.md)

## Contributing

The project is in its design phase, so the most valuable contributions right now are ideas, criticism and language-design discussions. For contribution rules, licensing and governance see [CONTRIBUTING.md](CONTRIBUTING.md) and [GOVERNANCE.md](GOVERNANCE.md).

## License

Code is dual-licensed under `MIT OR Apache-2.0`. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE) for details. Documentation is licensed under `CC BY 4.0`. Brand usage is governed by [TRADEMARK.md](TRADEMARK.md).
