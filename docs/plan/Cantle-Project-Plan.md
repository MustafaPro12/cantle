# Cantle — Project Plan for the Language, Toolchain, Cantle UI and AI Stack

**Version:** Plan draft 0.2 · **Date:** 27 December 2026 · **Status:** Design documents accepted — RFCs 0001–0007 and ADRs 0001–0007 accepted

> This document is a roadmap and design contract, not a promise. The Cantle code samples in it are design sketches; they have not yet been verified by a compiler. The goal is to turn the dream of "a language that does everything" step by step into a shippable, measurable and honest engineering plan. **Cantle has no garbage collector (GC);** this is the foundational decision reflected in every section of the plan.

> **Project language and positioning.** Cantle is positioned as a global language, and English is the project language: all project-facing documentation — this plan, the language reference, the RFCs and the ADRs — is written in English. The design decisions described in this plan are accepted: **RFCs 0001–0007** ([rfcs-en/](../rfcs-en/)) — 0001 Memory Model Without a Garbage Collector, 0002 Parameter Modes — `let`, `inout`, `sink`, 0003 Syntax and Grammar, 0004 Type System and Generics, 0005 Error Handling, 0006 Effects and Concurrency, 0007 Foreign Libraries — Cantle Bridge — and **ADRs 0001–0007** ([decisions-en/](../decisions-en/)) — 0001 Writing the Compiler in Rust, 0002 No Garbage Collector, 0003 Dual Licensing (MIT OR Apache-2.0), 0004 Monorepo and Repository Layout, 0005 Name and Brand Identity: "Cantle", 0006 First Milestone — Cantle 0.1 "Spark", 0007 Open Questions and Decisions — Closing Section 25 of the Plan. Where the text below still speaks of decisions "to be made" (the six decisions in Section 1 and the open questions in Section 25), those decisions have since been taken; the text is kept as written for the record.

> This is the English translation of the Turkish original, [Cantle Proje Planı](Cantle-Proje-Plani.md). The English text is the primary version; the Turkish original is kept for reference.

---

## Table of Contents

1. [In one minute](#1-in-one-minute)
2. [Vision, thesis, and positioning](#2-vision-thesis-and-positioning)
3. [Prior art: what we learned, where Cantle is different](#3-prior-art-what-we-learned-where-cantle-is-different)
4. [Design principles](#4-design-principles)
5. [Language design](#5-language-design)
6. [Memory model: GC-free safety](#6-memory-model-gc-free-safety)
7. [Type system and effects](#7-type-system-and-effects)
8. [Concurrency and parallelism](#8-concurrency-and-parallelism)
9. [AI and GPU support](#9-ai-and-gpu-support)
10. [Game engine support](#10-game-engine-support)
11. [Web, applications, and native platforms: Windows, macOS, Linux, and terminal CLI](#11-web-applications-and-native-platforms-windows-macos-linux-and-terminal-cli)
12. [Cantle UI: a UI toolkit from scratch](#12-cantle-ui-a-ui-toolkit-from-scratch)
13. [Compiler architecture](#13-compiler-architecture)
14. [Toolchain: CLI, package manager, LSP, formatter, debugger, playground](#14-toolchain-cli-package-manager-lsp-formatter-debugger-playground)
15. [Standard library](#15-standard-library)
16. [Foreign libraries: one ecosystem, many sources (Cantle Bridge)](#16-foreign-libraries-one-ecosystem-many-sources-cantle-bridge)
17. [Security](#17-security)
18. [Testing and measurement](#18-testing-and-measurement)
19. [Roadmap, realistic MVP, effort, and team](#19-roadmap-realistic-mvp-effort-and-team)
20. [Repository structure](#20-repository-structure)
21. [GitHub, license, governance, and release process](#21-github-license-governance-and-release-process)
22. [Adoption: strategy to reach millions](#22-adoption-strategy-to-reach-millions)
23. [Naming note](#23-naming-note)
24. [Risks and mitigation plan](#24-risks-and-mitigation-plan)
25. [Open questions you need to decide](#25-open-questions-you-need-to-decide)
26. [Sources](#26-sources)

---

## 1. In one minute

**What:** Cantle is a new programming language and surrounding stack that attempts to bring together three major goals in a single codebase:

1. **System-level speed, GC-free:** Rust/C++-class runtime performance. There is no garbage collector; there are no pauses, GC threads, heap scanning, or write barriers. Memory safety is provided by ownership/borrow rules, deterministic destruction (`drop`), and region (arena) allocation.
2. **First-class support for AI:** Tensors, automatic differentiation (`grad`), shape checking, GPU kernels, SIMD, and cache-friendly data layout built into the language; a bridge to the Python ecosystem.
3. **Web, applications, games, and UI:** A web page, native applications on Windows/macOS/Linux, and 2D/3D games in one language; a first-class CLI tool for the terminal; and the **Cantle UI** UI toolkit, written from scratch and at the heart of this effort.

**Thesis (in one sentence):** Cantle is not trying to be “the language that does everything best”; it is trying to be a single language that provides **GC-free, safe memory management without Rust’s writing overhead** and considers **AI, web, UI, games, and native applications first-class members of the standard library**.

**Memory model (the most critical design decision):** Cantle has **no GC**, and this is not a feature that can be turned off later; it is fundamental to the language. GC-freedom, the source of Rust’s speed and predictability, is also the source of Cantle’s. Cantle’s difference from Rust is that it offers GC-free safety with **less writing overhead**:

- **Value semantics by default:** structs, enums, lists, strings, maps... they are all value types; assignment copies, and in collections it is O(1) with copy-on-write; destruction is deterministic at the end of scope.
- **Parameter modes:** `let` (read-only borrow), `inout` (mutable borrow), `sink` (ownership transfer). You do not write lifetimes in everyday code; lifetimes are inferred by the compiler.
- **Cyclic and shared graphs:** `Shared<T>` / `Weak<T>` (reference counting; `Weak` breaks cycles) or `region` / `Arena<T>` (bulk allocation, released all at once, allows cycles). Neither is GC; their costs are explicit.
- **Hot paths:** With the `@noalloc` attribute, the compiler proves that the function cannot perform heap allocation. The game loop, audio, physics, inner loops, and GPU kernels are subject to this rule.

The cost is stated honestly: cyclic data structures require a little more design (as in Rust: `Weak` or arena + index); shared mutable state is handled with `Mutex<T>`/actors; borrow checking still applies at boundaries (inout/sink/region). In return: **zero GC pauses, predictable memory, a small runtime, and comfortable use in wasm/embedded/GPU.**

**Foreign libraries:** Cantle aims to use libraries from other languages as “one ecosystem”: packages sourced from C/C++, Python, JavaScript/TypeScript, Rust, JVM, .NET, and WASM are added with `cantle add`; each is turned into a safe, typed Cantle API through a bridge layer called **Cantle Bridge**. This is not magic: every bridge has costs, a safety boundary, and limitations (Section 16), and the plan does not hide them.

**Honest scale:** A new language + toolchain + UI toolkit + AI stack is **a 4–5-year effort for a team of 3–5 people** and **an 8–12-year effort for one person full-time**. This is not pessimism, but calibration: Roc reached 0.1.0 in eight years (and rewrote its 300,000-line compiler from Rust to Zig), Mojo went from 2022 to 1.0 in four years with Qualcomm/Modular funding, Carbon is still experimental four years later, and Vale was archived. For this reason, the plan **keeps the first releasable target small**:

> **First milestone — Cantle 0.1 “Spark”:** The core of the language (functions, structs, enums, pattern matching, generics, interfaces, `Option`/`Result`, modules), the first version of the GC-free memory model (value semantics, `let`/`inout`/`sink`, `Box`, `Shared`/`Weak`, `@noalloc`), AOT compilation with LLVM, C FFI, the `cantle` CLI that runs on Windows/macOS/Linux (new/build/run/test/fmt), a narrow standard library, and the first release of the LSP. **No AI, UI, games, async, wasm, or package registry server.** ~8–11 months solo full-time, ~5–6 months with two people.

**The six decisions to make now** (details in Section 25):

| # | Decision | Recommendation |
|---|---|---|
| 1 | What language should the compiler be written in? | **Rust** (LLVM + Cranelift backends, incremental compilation with salsa). Self-hosting is a post-1.x goal. |
| 2 | Memory model | **No GC.** Value semantics by default + `let`/`inout`/`sink` + inferred lifetimes + `Box`/`Shared`/`Weak` + `region` (0.2) + `@noalloc` verification. |
| 3 | Effect system (async, io, gpu, grad) | Not in 0.1; begins with `async` in 0.3 and `grad` in 0.4. |
| 4 | License | **MIT OR Apache-2.0** dual license (Rust model), no CLA, DCO in place. |
| 5 | Name and corporate identity | GitHub org `cantle-lang`, site `cantle.dev`; trademark/registration research before 0.1. |
| 6 | First release scope | The “Spark” list in Section 19; no new features are added to the list. |

---

## 2. Vision, thesis, and positioning

### 2.1 The problem: one application, five languages, and a GC tax

Today, serious software is generally split up like this:

- Models and data processing in **Python** (PyTorch, JAX, pandas),
- Hot kernels in **C++/CUDA**,
- Server in **Rust/C++/Go**,
- UI in **TypeScript** (React/Svelte),
- Game or graphics in **C++/C#** (Unreal, Unity).

Every boundary is an **FFI** (foreign function interface), a language, a toolchain, a build script, and a source of errors. Python is easy but slow; Rust is fast and safe but has a steep learning curve and low development speed; C++ is fast but has no memory safety; JavaScript is king on the web but weak for systems and AI work; languages such as Java/Go/Dart/JS pay a GC tax (pauses, memory bloat, unpredictable latency); Mojo is focused on AI but has no web, UI, or game concerns. None says, “**a fast, GC-free core, an easy-to-write upper layer, with the same language and tools, and one gateway to the libraries of all languages**.”

### 2.2 Thesis

> **Cantle is a single language that provides GC-free, safe memory management without Rust’s writing overhead and considers AI, web, UI, games, and native applications first-class members of the standard library.**

Each of the three parts of this sentence is a claim:

1. **There is no GC; safety comes from ownership and value semantics.** As Rust has proven, memory safety is possible without a GC. Cantle takes this one step further: rather than spreading borrow checking across every line, value semantics, parameter modes, and inferred lifetimes let you write everyday code without writing borrows; checking is concentrated at boundaries (sharing, regions, FFI).
2. **Cost is visible.** The atomic counter cost of `Shared<T>`, the bulk deallocation of `region`, the zero allocation of `@noalloc`, the copy at the FFI boundary: all are visible in a type, attribute, or tool.
3. **AI, web, UI, games, and native applications are the language’s libraries.** Tensors and differentiation are not a package, but part of the language. The UI DSL is written in the language’s own syntax, not a separate framework. `cantle build --target wasm` and `cantle build --target windows` are first-class targets.

### 2.3 Why now?

- **Hardware has become heterogeneous:** CPU + GPU + NPU on the same machine; writing code for them in one language is more valuable than before.
- **Compiler infrastructure has matured:** LLVM, MLIR, Cranelift, WebGPU/wgpu, WASI, and the Component Model; writing a backend from scratch is now an unnecessary risk.
- **The Rust ecosystem has sped up compiler development:** There are mature components such as a parser, salsa (incremental query engine), tower-lsp, and inkwell.
- **The value of being GC-free has increased:** Real-time AI inference (edge, mobile, robotics, games), low-latency servers, and energy efficiency cannot tolerate GC pauses.
- **Pressure to move beyond Python in AI has grown:** Deployment, latency, cost, and safety; the friction of “research in Python, another language in production” has increased.
- **The space is still open:** Mojo became open source in August 2026; but there is still no mature language targeting the combination of web, UI, games, native applications, and “one gateway to the libraries of all languages.”

### 2.4 An honest note on the “best language” claim

“Fastest,” “highest-performance,” and “most efficient” do not form a single-axis ranking; language design consists of trade-offs: speed ↔ development speed, safety ↔ flexibility, simplicity ↔ power, compile time ↔ optimization. Therefore, Cantle’s claim should not be “first in every metric,” but **measurable targets on specific metrics**:

| Claim | Measurement | Target (for 1.0) |
|---|---|---|
| Core speed | Known systems benchmarks (n-body, spectral-norm, mandelbrot, JSON parsing, sorting) | Within 10–20% of Rust (same algorithm, same optimization level) |
| GC pause | Entire runtime | **0 ms** — no GC |
| Allocation checking | `@noalloc` functions | 100% at compile time; zero heap allocation |
| Memory safety | Code outside `unsafe` | No undefined behavior (UB); no data races; no leaks (deterministic `drop`) |
| Cyclic graph cost | Tree with `Shared`+`Weak`; scene graph with arena | At Rust `Rc`/`Weak` level |
| Compile time | 100,000-line project, incremental | Below Rust (target: 2x faster) |
| Startup time / binary size | Hello world | < 2 ms, < 1 MB (static) |
| AI | Small MLP training, transformer inference, running an ONNX model | Same accuracy as PyTorch, 0.8x–1.2x speed |
| UI | 10,000-node tree, 60/120 fps | Frame budget < 16 ms / < 8 ms, zero GC within the frame (there is no GC anyway) |

These targets are **claims, not guarantees**; measurements are published with every release in the `benchmarks/` folder, and areas where we fall short are also documented (Section 18).

### 2.5 What Cantle is not

- **It is not a GC-based language.** Like Java, Go, Dart, JavaScript, and C#, its runtime does not garbage-collect. Being GC-free is not an “option” but a foundation, because the goal is fast software that runs without unpredictable pauses.
- **It is not a superset of JavaScript or Python.** “Combining the functions of all languages” is not a syntactic merger, but a **semantic synthesis**: it takes ergonomics from JS (closures, async, single-threaded event loop), readability and the “batteries included” philosophy from Python, safety and tools from Rust, zero-cost abstraction from C++, and simple concurrency from Go; but places them all within a single memory and type model.
- **It is not a project that will replace C++ in a day.** It works alongside C++ (C ABI) and calls its libraries.
- **It is not a rival to PyTorch/CUDA.** It calls PyTorch, runs ONNX models, and writes its own kernels; the goal is not “to replace Python,” but “to shorten the bridge between Python and production.”
- **It does not promise “using all libraries by magic.”** Every foreign library needs a bridge; bridges can be generated automatically, but they are not free (Section 16).
- **It does not promise stability before 1.0.** The language may change in 0.x releases (through the edition mechanism, Section 21).

### 2.6 First audience

Cantle’s first user is the developer who “has to prototype in Python and rewrite in Rust/C++.” The second audience: small teams that want web + desktop + mobile UI from a single codebase. The third audience: game/graphics enthusiasts and language enthusiasts (Rust/Zig/Odin communities). The fourth audience: latency-sensitive server/edge/robotics developers. The community strategy is designed around these four audiences (Section 22).

---

## 3. Prior art: what we learned, where Cantle is different

The table below summarizes the influence on Cantle’s design of languages whose status has been verified as of late 2026. The goal is not “they did it this way, so we should too,” but to see **which ideas worked, which took years, and where we will differentiate**.

| Language | Core idea | Lesson for Cantle | How Cantle differs |
|---|---|---|---|
| **Rust** | Ownership + borrow checking, no GC, traits, Cargo | GC-free safety is possible and fast; the toolchain (Cargo, clippy, rustfmt) determines a language’s fate; the cost is a learning curve and compile time | Rather than spreading borrow checking everywhere: value semantics + `let`/`inout`/`sink` + inferred lifetimes; checking is concentrated at boundaries. Rust is also **the language of our compiler**. |
| **C++** | Zero-cost abstraction, RAII, templates, raw speed | Still the reference for micro-operations (inner loops, SIMD, memory layout); UB and compile time are the biggest pain points | Full compatibility through the C ABI, safe by default, `unsafe` is visible, `@noalloc` verification |
| **Zig** | comptime, passing the allocator as a parameter, C interop | If C interop is not well designed, everything is slow; comptime is powerful but complicates the compiler and error messages; still pre-1.0 (0.16) | Const generics + limited `const fn` instead of comptime; C interop is first-class |
| **Odin** | Data-oriented design, game/graphics niche, C interop | A clear niche + small community can endure | Games are not a niche, but one of the vertical targets |
| **Mojo** | Python syntax + ownership + MLIR; CPU/GPU/AI accelerators; 1.0 (Aug 2026) and open source (Apache-2.0, with LLVM exceptions); Modular is now part of Qualcomm | Being an AI language without the Python ecosystem is nearly impossible; hardware support and funding take years | Focuses on **bridging** Python, not **replacing** it; targets web/UI/games/native in addition to AI |
| **Hylo** (formerly Val) | Mutable value semantics (MVS), `let`/`inout`/`sink` parameters, generic programming, LLVM; compiler written in Swift | Value semantics + parameter modes are a powerful, simple foundation; safety without writing lifetimes; but weak support for cyclic graphs, no ecosystem, research language | Builds on MVS; solves cyclic graphs with `Shared`/`Weak` and `region`/arena on top; targets productization |
| **Vale** (archived) → **Valen** | Generational references, regions, “Fearless FFI” | Memory safety research takes years; solo projects run out of steam; ideas survive, but a product is needed | Keeps regions simple, does not make them a research subject, and proceeds with a product focus |
| **Pony** | Actors + reference capabilities, ORCA GC | It is possible to prove freedom from data races with the type system; but capability complexity prevented adoption; GC is still present | No GC; simplified `send` model: only `send`-safe values go to actors |
| **Swift** | ARC, value semantics, protocols, language and UI together through SwiftUI | A UI toolkit gives momentum to a language; ARC (reference counting) does not solve cycles and brings atomicity and hidden costs | No ARC: value semantics + inferred lifetimes; sharing is explicitly requested with `Shared<T>`/`Weak<T>` |
| **Julia** | Multiple dispatch, JIT, scientific computing, GC | JIT + REPL are great for research; AOT deployment, small binaries, and GC latency are hard | AOT by default, JIT optional (REPL, `@hot`); no GC |
| **Dart** | GC-based, born for UI, JIT→AOT, Flutter’s language, wasm | **Being a UI language is a 10-year commitment** (Dart 2011 → Flutter 2018); UI trees are highly prone to GC | Cantle UI has to design a GC-free UI tree (arena + generational handles); this is hard but differentiating |
| **Gleam** | Type-safe on BEAM, small, excellent error messages | Small language + clear goal + good tools = community | Makes an error-message culture standard starting with 0.1 |
| **Roc** | Functional, “platform” concept; 0.1.0 in December 2026, **after eight years**; compiler rewritten from Rust to Zig (~300,000 lines, 487 days) | Writing a compiler is expensive; rewriting is more expensive; using a ready-made backend is essential | LLVM/Cranelift from the start; no backend from scratch |
| **Carbon** | C++ migration path, Google support; experimental since 2022, 0.1 target late 2026 | Even corporate support slows things down; “replacing C++” is a decade-long effort | Does not compete with C++; works alongside it |
| **V** | Simplicity, very fast compilation, translating to C, GC-free (autofree experimental) | Simplicity and compile speed are attractive; maturity and ecosystem are separate efforts | Does not give up safety for speed; targets Rust-level reliability |
| **Crystal** | Ruby-like syntax, GC, LLVM | Nice syntax alone is not enough; GC latency is a limit in systems work; a niche + community are needed | The difference is not syntax, but the GC-free memory model and ecosystem |

**Six things the table tells us:**

1. **Language maturity takes 8–10 years.** Roc took 8 years, Mojo 4 years (with millions of dollars in funding), and Carbon is still experimental 4 years later. The Cantle plan is divided into phases to reflect this reality; “1.0” is at least 4–5 years away (with a team).
2. **GC-free safety is still an open research question.** Hylo (value semantics), Vale (generational references), and Pony (capabilities) offer different answers; none has achieved mass adoption. Cantle’s answer (value semantics + inferred lifetimes + `Shared`/`Weak` + regions) **is not a new research claim**, but a productized combination of known ideas; the innovation is bringing them together in one language and toolchain.
3. **Being an AI language = ecosystem + hardware + deployment.** Mojo’s Python compatibility is no accident. Cantle bridges to the Python ecosystem; it does not try to rewrite it.
4. **Being a UI language is a decade-long commitment.** Dart is proof of this. Cantle UI grows not after the language, but alongside it as a **separate team/phase**. A GC-free UI tree is the opposite of what Dart/Flutter does and is technically our hardest component.
5. **Combining syntax creates no value; combining semantics does.** Cantle’s value is melting the ideas it takes from all these languages into a single memory/type model.
6. **Every successful new language won in a niche** (Swift: Apple ecosystem, Julia: science, Gleam: BEAM, Odin: games/graphics, Crystal: Ruby ergonomics). Cantle’s niche: **“a fast, GC-free core, less writing overhead than Rust, AI + web + UI + games in the same language, one gateway to the libraries of all languages.”**

**Cantle’s difference, in three sentences:** (1) There is no GC; memory safety is provided by value semantics, inferred lifetimes, `Shared`/`Weak`, and regions — Rust’s speed, without Rust’s writing overhead. (2) Tensors, differentiation, and shape are built into the language’s type and effect systems. (3) The UI DSL, web target, game ECS, native CLI, and foreign-library bridges are official parts of the same language.

---

## 4. Design principles

These principles are the arbiter for every subsequent decision. If a feature conflicts with one of these principles, it is rejected or redesigned.

1. **There is no GC.** The runtime does not garbage-collect. Memory is managed either as a value (stack/inline, deterministic `drop`), through ownership (`Box`, `sink`), through reference counting (`Shared`/`Weak`, with explicit cost), or through a region (`region`, bulk deallocation). “We’ll add GC later” is not a design option.
2. **Safe by default, `unsafe` is visible.** Undefined behavior is possible only in an `unsafe` block and in an auditable manner. `unsafe` is an escape hatch, not a way of life.
3. **Value semantics by default, not imitation.** Assignment copies (copy-on-write in collections); reference sharing must be explicitly requested (`Shared<T>`).
4. **Cost is visible.** Allocation, reference counting, copying, FFI boundary, async waiting, region lifetime: all are visible either in a type, an attribute, or a tool. There is no “hidden cost.”
5. **Little syntax, lots of consistency.** There is one clear way to do the same thing. The goal is consistency, not syntax novelty.
6. **Error messages are part of the product.** Every diagnostic has a code, explanation, example, and, where possible, a suggested fix. An “unintelligible compiler error” is reported as a bug.
7. **Tools are born with the language.** The formatter, LSP, testing, benchmarks, documentation, package manager, and debugger are the language’s standard, not add-on plugins introduced later.
8. **Library-friendly.** Direct access to the C ABI, frictionless bridges to Python/JS, not making existing C/C++/Rust libraries “second-class citizens”; one package manager, one lockfile.
9. **Do not make claims you cannot measure.** Performance, size, compile time: all are measured with reproducible benchmarks, and areas where we fall short are also published.
10. **Start small, release, expand.** Every release is a vertical slice usable on its own. The principle is not “everything will be ready one day,” but “something usable every six months.”

---

## 5. Language design

The code in this section is a **design sketch**: it shows what the syntax and semantics will be, not compiled output. The goal is to see the features as **consistent together**, not one at a time.

### 5.1 Cantle in 60 seconds

```cnt
// merhaba.cnt
use std.io.print

fn main() {
    let ad = "dünya"
    print("Merhaba, {ad}!")
}
```

```cnt
// tur.cnt — an outline of the language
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

The character of the language is visible in these 30 lines: block syntax, expression-oriented bodies (`match` returns a value), sum types (enum), pattern matching, methods, closures, string interpolation, immutability with `let`.

### 5.2 Syntax decisions

| Topic | Decision | Rationale |
|---|---|---|
| Blocks | `{ }`, no semicolons (line breaks separate) | Familiarity with C/JS/Rust; no indentation errors caused by copy-pasting |
| Expression-oriented | Blocks, `if`, and `match` return a value; `return` is for early exit | Less `let result = ...` boilerplate |
| Immutability | `let` is immutable, `var` is mutable; `var` is written explicitly | Safe by default |
| Type inference | Local inference; **function signatures are explicit** | Fast compilation, clear API, good error messages |
| Null | None; `Option<T>` | Eliminates the class of null errors |
| Exceptions | None; `Result<T, E>` + `?`; `panic` only for errors (bugs) | No hidden control flow; cost is visible |
| Closure | `|x| x + 1` | Short, close to JS/Python |
| Text | UTF-8; interpolation `"{x}"`; `String` is an immutable value type | Safe, copyable |
| Range | `0..<n` (exclusive), `0..=n` (inclusive) | Clear |
| Naming | Types `CamelCase`, functions/variables `snake_case`, constants `UPPER_SNAKE` | One style, enforced by the formatter |
| Attribute | `@noalloc`, `@gpu`, `@hot`, `@derive(...)`, `@deprecated("...")` | Metadata without going outside the language |
| `self` | Receiver; `inout self` for a mutating method; `sink self` for a consuming method | Consistent with value semantics |

### 5.3 Parameter modes: no copies, no surprises

The trick to value semantics is not copying a large value when passing it to a function. Cantle has three parameter modes (a simplified version of the model proven by Hylo):

- **Default (`let`):** read-only borrow. There is no copy; the function cannot change the value.
- **`inout`:** exclusive, mutable borrow. Write `&x` at the call site; `x` cannot be used elsewhere for the duration of the call.
- **`sink`:** takes ownership (move). The caller cannot use the value again.

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }            // borrow: no copy
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) } // mutates
fn tuket(sink b: Tampon) -> List<u8> { b.veri }          // takes ownership

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b can no longer be used; using it is a compile error
    print("{n} bayt, {veri.len()} öğe")
}
```

These three modes provide **90% of what Rust’s borrow checking is needed for** in everyday use **without writing lifetimes**. Lifetimes are inferred by the compiler; an escaping borrow is a compile error (Section 6.4).

### 5.4 Structs, enums, pattern matching

```cnt
@derive(Eq, Show, Clone)
struct Kullanici {
    ad: String,
    yas: Int,
}

enum Komut {
    Ekle(Kullanici),
    Sil(id: Int),
    Listele { limit: Int, sadece_aktif: Bool },
    Cikis,
}

fn uygula(k: Komut) -> String {
    match k {
        Ekle(u) if u.yas < 0   => "geçersiz yaş".to_string(),
        Ekle(u)                => "eklendi: {u.ad}",
        Sil(id)                => "silindi: {id}",
        Listele { limit, .. }  => "listeleniyor: {limit}",
        Cikis                  => "görüşürüz",
    }
}
```

`match` is exhaustive: if you forget a variant, the compiler tells you. `if` guards and ignoring the remaining fields with `..` are supported.
### 5.5 Interfaces and generics

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }        // default method
}

struct Daire { r: Float }
struct Dikdortgen { w: Float, h: Float }

impl Alan for Daire {
    fn alan(self) -> Float { 3.14159 * self.r * self.r }
    fn ad(self) -> String { "daire" }
}

impl Alan for Dikdortgen {
    fn alan(self) -> Float { self.w * self.h }
}

fn toplam_alan<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}
```

- **Static dispatch (0.1):** generics are monomorphized; zero-cost, no virtual table.
- **Dynamic dispatch (0.2):** type erasure with `any Alan`; written explicitly when needed.
- **Coherence rule:** `impl` can be written in the package that owns either the type or the interface (Rust’s orphan rule). Extension methods in 0.2, under the same rule.

### 5.6 Error handling

```cnt
use std.fs
use std.io.print

fn ilk_satir(yol: String) -> Result<String, FsError> {
    let icerik = fs.read_to_string(yol)?      // returns early on error
    let satir = icerik.lines().next().unwrap_or("")
    Ok(satir.to_string())
}

fn main() {
    match ilk_satir("notlar.txt") {
        Ok(s)  => print("İlk satır: {s}"),
        Err(e) => print("Okunamadı: {e}"),
    }
}
```

`?` works on both `Result` and `Option`. Ignoring a `Result` produces a warning under the `@must_use` rule. `panic("...")` is only for cases where “this should never be reached”; libraries return `Result` instead of `panic`.

### 5.7 Modules, packages, tests

```cnt
// src/geo.cnt
pub struct Nokta { pub x: Float, pub y: Float }

// src/main.cnt
mod geo
use geo.Nokta

fn main() {
    let p = Nokta(x: 1.0, y: 2.0)
    print("{p.x}")
}

test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

bench "nokta oluşturma" {
    Nokta(x: 1.0, y: 2.0)
}
```

File = module; folder = module tree; package = the smallest compilation unit defined by `Cantle.toml`. Tests and benchmarks are built into the language (`test`, `bench`, `expect`) and are not included in production builds.

### 5.8 `unsafe` and low-level programming

```cnt
@repr(c)
struct Baslik { uzunluk: u32, tur: u16 }

unsafe fn tamponu_kopyala(kaynak: *u8, hedef: *mut u8, n: Int) {
    var i = 0
    while i < n {
        *hedef.add(i) = *kaynak.add(i)
        i += 1
    }
}
```

There are no raw pointers outside an `unsafe` block or `unsafe fn`. Every dangerous operation inside `unsafe` must be commented with its rationale (`cantle lint` issues an “unsafe justification missing” warning). Functions that expose the C ABI are written with `extern "c"` (Section 16).

---

## 6. Memory model: GC-free safety

### 6.1 Why no GC?

A garbage collector (GC) is a runtime component that automatically finds and frees memory the program no longer uses. It provides convenience; in return, it demands the following:

- **Pauses:** If the world is stopped (stop-the-world), the application freezes; even with concurrent collectors, the tail of the latency distribution (p99) degrades. In games, missed frames; in audio, crackling; in robotics, late control; on servers, latency spikes.
- **Memory overhead:** Typically 1.5–3x; the peak is unpredictable.
- **CPU and energy:** GC threads, write barriers, heap scanning; they are not free in a hot loop.
- **Runtime size:** GC + scheduler + metadata; a serious burden in wasm, embedded systems, and GPU kernels.
- **Unpredictability:** The answer to “How long will this code take?” depends on the GC.

Rust has shown over 10 years that **memory safety is possible without a GC** and can be used in the industry's most demanding areas (operating system components, browser engines, servers, game engines). Cantle builds on this proof: **there is no GC.**

But Rust has a cost: a learning curve, writing lifetimes everywhere, fighting the borrow checker, escape hatches like `Rc<RefCell<T>>`, and complexity when async and borrows come together. Cantle's bet is: **Rust's speed, without most of Rust's writing burden.**

### 6.2 Building blocks

| Tool | What it provides | Cost | When to use it |
|---|---|---|---|
| **Value types** (`struct`, `enum`, `List`, `Map`, `String`...) | Inline/stack lifetime, copy on assignment (copy-on-write for collections), deterministic `drop` at end of scope | Zero runtime overhead; O(1) copy (CoW) | **Default: everything** |
| **Parameter modes** (`let`, `inout`, `sink`) + inferred lifetimes | Passing without copying, safe borrowing, moving | Compile-time checking | Every function call |
| **`Box<T>`** | Unique heap ownership; recursive types, moving large objects | One pointer; one `free` | Recursive data, large values |
| **`Shared<T>` / `Weak<T>`** | Shared ownership (DAGs, graphs); `Weak` breaks cycles | Atomic counter (a few nanoseconds or so); risk of leaks if `Weak` is forgotten | Shared read-only data, graphs |
| **`region` / `Arena<T>` + `Id<T>`** | Bulk allocation, release in one operation, allows cycles | Block/arena lifetime; borrows cannot escape | Per frame, per request, parsing, UI tree, ECS |
| **`Mutex<T>`, `RwLock<T>`, `Atomic<T>`** | Shared mutable state | Lock/atomic cost; lock ordering requires care | Multithreaded sharing |
| **`unsafe` raw pointers** | FFI, custom data structures, allocators | Unchecked; risk of UB | Last resort; rationale required |

There is **no GC** in this table. The need for “cyclic graphs” is met by two tools: `Shared`+`Weak` (ownership node by node) or `region`/`Arena` (bulk ownership). Both have predictable costs.

### 6.3 Value semantics and parameter modes

```cnt
var a = [1, 2, 3]
var b = a            // O(1): the same buffer is shared (copy-on-write)
b.push(4)            // copied here; a is still [1, 2, 3]
```

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }             // borrow: no copy
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) }  // modifies in place
fn tuket(sink b: Tampon) -> List<u8> { b.veri }           // takes ownership

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b can no longer be used
    print("{n} bayt, {veri.len()} öğe")
}
```

Rules:

- **Assignment copies** (inexpensively, thanks to CoW). If you want to keep a mutable value in two places, you must either copy it or use `Shared<T>`/`Mutex<T>`.
- **`drop` is deterministic:** Memory is freed when the scope ends, when the scope owning moved values ends. Resources such as files and sockets are safely closed by types that implement the `Drop` interface (RAII).
- **A `let` parameter is a borrow:** There is no copy; it cannot be modified or stored (escape) inside the function.
- **`inout` is exclusive:** No other access to the value is allowed for the duration of the call; data races follow from this rule.
- **`sink` moves:** Ownership is transferred; the old variable is marked as “moved” by the compiler.

### 6.4 Lifetimes: safety without writing them

In Cantle, **lifetime parameters are not written.** The compiler infers the “region” of each borrow and checks the following rule: *a borrow cannot outlive the value it borrows.*

```cnt
fn nokta_uret() -> Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // the value is returned: copy/move, no problem
}

fn ilk_nokta(n: let List<Nokta>) -> Nokta {
    n[0]         // n[i] is a copy; does not return a borrow
}
```

Returning a borrow is also possible; the compiler ties the borrow to the parameter and checks its lifetime on the caller's side. A real escape error looks like this:

```cnt
fn yerel_referans() -> let Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // ERROR: p will no longer exist when this function's scope ends
}
```

```
error[E0310]: `p` cannot be returned as a borrow; it lives longer than its scope
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` will be destroyed at the end of this scope
   |
help: return a copy of the value (`p.clone()`) or define `p` outside the scope
```

Containers such as lists also own their values through the `region` in 0.2; an element can be put in a container only by `sink` (move) or by copy, not by borrow. In 0.3, accessors that return a field of an `inout` parameter as a borrow (with projection rules) will be added; in 0.1, accessors return values or `inout` is used directly.

If the compiler struggles with lifetime inference, it **does not make you write lifetime syntax**; it suggests changing the structure of the code: move the value (`sink`), copy it, use `Shared<T>`, or move it into a `region`. This aims to eliminate Rust's most complained-about “lifetime gymnastics.” (It is honestly acknowledged that this is not possible in every case; see 6.8.)

### 6.5 Cyclic and shared graphs

**Path A: `Shared<T>` + `Weak<T>` (reference counting).** `Shared<T>` is shared, **immutable** ownership; `clone()` increments the atomic counter. `Weak<T>` breaks the cycle (does not confer ownership; `upgrade()` returns `Option<Shared<T>>`).

```cnt
use std.shared

struct Ebeveyn {
    ad: String,
    cocuklar: List<Shared<Cocuk>>,
}

struct Cocuk {
    ad: String,
    ebeveyn: Weak<Ebeveyn>,        // breaks the cycle: no ownership
}

fn agac_kur() -> Shared<Ebeveyn> {
    Shared.new_cyclic(|kok_zayif| Ebeveyn {
        ad: "kök",
        cocuklar: [Shared.new(Cocuk(ad: "yaprak", ebeveyn: kok_zayif))],
    })
}

fn main() {
    let kok = agac_kur()
    for c in kok.cocuklar {
        if let Some(e) = c.ebeveyn.upgrade() {
            print("{c.ad} → {e.ad}")
        }
    }
}
```

- `Shared<T>` is immutable: if you want to modify shared data, use `Shared<Mutex<T>>` (multithreaded) or `Shared<Cell<T>>` (single-threaded, 0.3).
- If `Weak` is forgotten, the cycle leaks; the compiler cannot catch this. This is a known cost of reference counting, mitigated by `cantle lint` with a “possible cycle” warning.
- There is an atomic counter cost (a few ns); calling `Shared::clone` in a hot loop also violates `@noalloc` (there is no allocation, but there is an atomic operation; `@noalloc` prohibits only heap allocation, not atomic operations).

**Path B: `region` / `Arena<T>` (bulk ownership).** The fastest and most predictable way to handle cyclic graphs: they all live in a single region and are deleted in one operation when the block ends. Links between nodes are made either with `inout`/`let` borrows or with **generational handles** (`Id<T>`).

```cnt
struct Dugum {
    deger: Int,
    komsular: List<Id<Dugum>>,     // index + generation: safe, GC-free, cache-friendly
}

fn grafik_isle() {
    region g {
        let a = g.alloc(Dugum(deger: 1, komsular: []))
        let b = g.alloc(Dugum(deger: 2, komsular: []))
        a.komsular.push(b.id())    // a → b
        b.komsular.push(a.id())    // b → a: a cycle, but no problem
        gez(a)
    }   // the entire graph is freed in one operation
}
```

`Id<T>` (generational handle) safely makes access to a deleted node return `Option` at runtime (a simple, library-level implementation of Vale's generational references idea). This is **also the foundational tool for Cantle UI's tree structure and the game's ECS**: GC-free, cache-friendly, deterministic.

**Path C: `Box<T>` (recursive types).**

```cnt
enum Liste {
    Bos,
    Dugum(deger: Int, sonraki: Box<Liste>),
}
```

### 6.6 `@noalloc`: hot-path guarantee

The `@noalloc` attribute has the compiler prove that a function (and what it calls) **cannot perform heap allocation**. It cannot contain `Box::new`, `Shared::new`, a growing `List`, `String` concatenation, `region.alloc`, or a call to an allocating function. This means a “real-time” guarantee for the game loop, audio, physics, inner loops, and GPU kernels.

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {     // borrowed iteration: no allocation
        p.x += v.x * dt
        p.y += v.y * dt
    }
}

@noalloc
fn hatali() -> List<Int> {
    let l = [1, 2, 3]        // E0421
    l
}
```

```
error[E0421]: an `@noalloc` function cannot perform heap allocation
  --> oyun/kare.cnt:8:13
   |
 8 |     let l = [1, 2, 3]
   |             ^^^^^^^^^ allocates a `List<Int>` buffer on the heap
   |
help: use `Array<Int, 3>` (fixed-size, on the stack) or remove `@noalloc`
```

- `@noalloc` functions may panic (panicking does not require allocation; the process terminates). `@no_panic` will arrive in 0.5 as a separate attribute.
- Generic `@noalloc` functions must be allocation-free in all their instantiations; otherwise, compilation fails.
- `@noalloc` also prohibits `region` allocation (a region is ultimately heap-allocated); a function that calls a region cannot be `@noalloc`, but code inside the region can be if it is allocation-free (read/compute only).

### 6.7 `unsafe`

- Raw pointers (`*T`, `*mut T`), `transmute`, FFI calls, and custom allocators are allowed only in an `unsafe` block.
- Every `unsafe` block requires a rationale comment; lint checks this.
- **Cantle Miri** (0.3): an interpreter that catches undefined behavior in `unsafe` code at runtime (the equivalent of Rust Miri); every library containing `unsafe` must pass Miri in CI.
- The standard library uses `unsafe` internally and provides a safe API externally; the target is for the proportion of packages using `unsafe` in the ecosystem to be below 5%.

### 6.8 What this model solves and does not solve

**Solves:** (1) Zero GC pauses; real-time frame budget. (2) Deterministic memory and resource management (`drop`). (3) Small runtime; convenience in wasm, embedded systems, and GPU kernels. (4) Cyclic graphs (Shared/Weak or arena). (5) Not writing lifetimes/borrows in most code. (6) Hot paths proven with `@noalloc`.

**Does not solve / costs:** (1) Cyclic graphs require design discipline (`Weak` or arena + `Id`). (2) Shared mutable state requires `Mutex`/`Cell`/actor. (3) Borrow checking still exists at boundaries (`inout`, `sink`, `region`, containers that store borrows) and sometimes makes you rewrite code. (4) The atomic cost of `Shared<T>` and the leak risk of `Weak`. (5) The learning curve is lower than Rust's, higher than Java/Python's. (6) The claim “reduce Rust's writing burden” **must be proven**: the plan anticipates an “ergonomics study” in 0.2 — write the same 10 programs in Rust and Cantle, then measure line count, number of borrow/lifetime annotations, number of first compilation errors, and time to fix them. If the results are poor, the design (e.g. `region` syntax) will be revised.

**Honest claim:** “Rust's speed, without most of Rust's writing burden; no GC at all.” Not “Rust is effortless to write.”

---

## 7. Type system and effects

### 7.1 Types

| Category | Types |
|---|---|
| Numbers | `Int` (i64), `Int8/16/32/64`, `UInt8/16/32/64`, `Float` (f64), `Float32` |
| Other primitives | `Bool`, `Char` (Unicode scalar value), `()` (unit), `Never` |
| Text | `String` (UTF-8, immutable value), `StringBuilder` (mutable buffer) |
| Collections | `List<T>`, `Array<T, N>` (fixed-size, const generic), `Map<K, V>`, `Set<T>`, `(A, B)` tuple |
| Option/Result | `Option<T>`, `Result<T, E>` |
| Ownership | `Box<T>`, `Shared<T>`, `Weak<T>`, `Id<T>` (arena handle) |
| Numeric | `Tensor<Dtype, [Boyutlar]>`, `Matrix<Dtype, M, N>` (shorthand for tensor) |
| Function | `(A, B) -> C`, `(A) -> B with async` |
| Abstract | `any Arayüz` (0.2), `impl Arayüz` parameters (0.3) |
| Escape hatch | `*T`, `*mut T` (`unsafe` only), `CStr`, `c_int`... (FFI) |

### 7.2 Inference, generics, constraints

- **Inference is local:** Variable types are inferred inside a function body; signatures are written explicitly. This provides fast compilation, incremental compilation (dependents are not recompiled unless the signature changes), and readability.
- **Generics are monomorphized:** `List<Int>` and `List<String>` generate separate code; speed is zero-cost, while binary size grows a little (the compiler shares code where possible).
- **Constraints:** `T: Alan + Show`; numeric constraints (`Num`, `Ord`, `Eq`, `Hash`, `Show`, `Default`, `Iterable`, `Send`, `Sync`) are defined as interfaces in the standard library.
- **Const generics:** `Array<T, N>`, `Tensor<Float32, [M, K]>`; dimensions are compile-time constants, and letters like `M` are generic parameters.
- **Associated types (0.3):** `interface Iterator { type Item; fn next(inout self) -> Option<Item> }`.
- **Exhaustiveness checking:** `match` is exhaustive; `@must_use` results are checked; overflow checking is enabled in debug mode.

### 7.3 Effects: showing cost in the signature

In Cantle, some capabilities appear in the signature as **effects**. The goal is not “purism,” but **visibility of cost and constraint**:

- `async` — the function can be suspended (contains `await`).
- `grad` — the function consists of differentiable operations; its derivative can be taken with `grad(f)` (Section 9).
- `io` — (to be evaluated in 0.5) access to the outside world, such as files/network; for testability.

```cnt
fn kaydet(yol: String, veri: List<u8>) -> Result<(), FsError> with io {
    ...
}

fn egitim_kaybi<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    ...
}
```

Rules:

- Effects are **inferred and written**: a function that calls an `async` function also becomes `async`; you do not have to write this by hand, the tool shows it in the signature. In public APIs, writing them explicitly is mandatory (for contract readability).
- **There are no effects in 0.1.** `async` arrives in 0.3, `grad` in 0.4 (with the AI phase), and `io` is evaluated in 0.5. This ordering is deliberate: the effect system is the most expensive and most debated part of the type system; it will not be added before the core of the language is settled.
- `@noalloc` is not an effect, but an **attribute**; because it is not a “capability,” but a constraint proven to the compiler. This distinction is deliberate: effects mean “what you can do,” attributes mean “what you are proving you cannot do.”

### 7.4 `unsafe` and undefined behavior

- The safe subset contains no undefined behavior: overflow checking, bounds checking (in debug; removed in release if proven), no data races, no lifetime violations, no double frees.
- `unsafe` blocks: raw pointers, `transmute`, FFI calls, allocator APIs.
- **Cantle Miri:** an interpreter that catches undefined behavior in `unsafe` code at runtime; arrives in 0.3, and is a mandatory testing tool for the `unsafe` ecosystem.
- Contracts: `requires` / `ensures` (0.5+) and `invariant`; checked in debugging and disabled with `--release`.

---

## 8. Concurrency and parallelism

### 8.1 Model: message passing instead of sharing, structured tasks

Cantle's concurrency model consists of three parts, all arriving in 0.3 (0.1 is single-threaded):

1. **Lightweight tasks + `async`/`await`:** An M:N scheduler like Go's goroutines; an `async fn` call starts a task, and `await` waits for the result.
2. **Actors:** There is no shared mutable state; state lives inside an actor and is accessed only through messages. There is a FIFO message order per actor.
3. **Structured concurrency:** Tasks cannot escape a scope; all tasks finish or are canceled before the scope ends. `Task.all`, `Task.race`, `Task.any` helpers.

```cnt
actor Sayac {
    var deger: Int = 0

    fn artir() { deger += 1 }          // message: returns immediately
    fn oku() -> Int { deger }          // requests a response
}

async fn main() {
    let s = Sayac()
    s.artir()                          // send a message
    s.artir()
    let sonuc = await s.oku()          // wait for the response
    print("sayaç: {sonuc}")
}
```

### 8.2 Why can a data race not occur?

- Every value passed between actors must be **`Send`**: either a deep copy consisting of value types (moved), a `Box<T>` (ownership is transferred), or a `Shared<T>` (immutable, with an atomic counter). Raw pointers and types such as `Mutex` are not `Send`; `Mutex<T>` is `Sync` and is shared with `Shared<Mutex<T>>`.
- An actor's internal state cannot be accessed from outside; actor methods are messages. Thus, the situation where “two threads mutate the same data at the same time” cannot occur.
- The compiler checks these rules with `Send`/`Sync` constraints: `fn gonder<T: Send>(x: T)`.

The entire reference capabilities system from Pony is not adopted; instead, **three concepts** are taught: copy (value), transfer (`Box`/`sink`), share (`Shared`, immutable). Pony's lesson is that provable data-race freedom is possible, but the complexity of its capability system kills adoption. Cantle is also **GC-free**: there is no separate garbage collector heap per actor; values owned by an actor are destroyed with the scope, and shared values are `Shared`.

### 8.3 Structured concurrency and cancellation

```cnt
async fn uc_kaynak() -> (String, String, String) {
    let gonder = [istek("a"), istek("b"), istek("c")]
    await Task.all(gonder)             // returns when all three finish; if one fails, the others are canceled
}

fn toplam(xs: List<Float>) -> Float {
    var s = 0.0
    par for x in xs reduce s += x      // independent iterations, parallel reduction
    s
}
```

- **Cancellation:** Since no task escapes the scope, cancellation propagates automatically; cancellation is checked at `await` points.
- **Blocking calls:** Synchronous I/O calls inside a `block { ... }` block are moved to a separate thread; the scheduler is not blocked.
- **Determinism testing:** The `@deterministic` test scheduler (0.5) determines message orders using a seed and makes failures reproducible (a modest version of Vale's “perfect replayability” goal).

### 8.4 The async coloring problem

In classic async/await languages, a function is either “sync” or “async,” and this is contagious (function coloring). In Cantle, `async` is an **effect**: it is inferred, automatically makes the caller `async`, and sync functions remain callable from anywhere. In other words, coloring exists but is **not done by hand**; the tool shows it. This is a practical approach to Hylo's “no function coloring” goal; the cost is that async is visible in the call graph and some optimizations (e.g., interaction with regions) must be designed more carefully.

---

## 9. AI and GPU support

### 9.1 Cantle's place in AI (honest positioning)

AI research today is in the hands of Python (PyTorch, JAX, Hugging Face) and CUDA; this is an ecosystem built over decades, and Cantle does not try to “beat” it. Cantle's value proposition in AI has four parts:

1. **Shape safety:** Tensor dimensions are part of the type; `[128, 784] × [784, 10]` is checked at compile time; a matrix multiplication with incompatible dimensions fails at compile time, not at runtime.
2. **A derivative effect:** `with grad` functions contain only differentiable operations; `grad(f)` produces backpropagation; a non-differentiable operation (`print`, randomness, global mutation) is rejected by the compiler.
3. **Zero-cost kernels:** No GC, `@noalloc`, SIMD, cache-friendly layout, GPU kernels; “speed in inner operations” (an area where C++ excels) is built into the language's design.
4. **Deployment:** A single binary with AOT: server, edge, wasm, desktop, mobile; running models without the Python runtime; training with a bridge to PyTorch.

**Goal:** Not “the language of AI research,” but **“the language AI runs in production”** and **“a zero-friction bridge to the Python ecosystem.”**

### 9.2 Tensors and shape types

```cnt
let x: Tensor<Float32, [128, 784]> = Tensor.zeros()
let w: Tensor<Float32, [784, 10]>  = Tensor.randn(seed: 0)
let y = x.matmul(w)                 // Tensor<Float32, [128, 10]> — shape checked at compile time

// let z = x.matmul(x)              // ERROR: [128, 784] × [128, 784] incompatible (E0501)
```

- **Data types (dtype):** `Float32`, `Float16`, `BFloat16`, `Float8` (0.5), `Int8`, `Int32`, `Int64`, `Bool`.
- **Shapes:** fixed dimensions `[128, 784]`; symbolic dimensions `B` (generic `B: Nat`); dynamic dimensions `?` (runtime check). Tensors distinguish **views** and **owned**: `TensorView<Float32, [M, N]>` is a zero-copy slice.
- **Device:** `Tensor<Float32, [M, N], Gpu>` (0.4) or `x.to(Gpu(0))` at runtime. The device is carried in the type; CPU↔GPU copies are written explicitly.
- **Memory layout:** row-major by default; with the `Layout` parameter (strided, NHWC) in 0.5.

### 9.3 Automatic differentiation: the `grad` effect

```cnt
fn kayip<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    let logits = model.forward(x)          // [B, 10]
    cross_entropy(logits, y)
}

fn egit() {
    var model = Net.init(seed: 42)
    let opt = Adam.new(&model, lr: 1e-3)

    for adim in 0..<2000 {
        let (xb, yb) = mnist.next_batch(64)
        let (k, grads) = grad(kayip)(model, xb, yb)   // forward + backpropagation
        opt.step(&model, grads)
        if adim % 100 == 0 { print("adım {adim}: kayıp {k}") }
    }
}
```

- The `with grad` effect check: only differentiable operations (tensor arithmetic, `matmul`, `relu`, `softmax`, `cross_entropy`...) and pure control flow may appear inside the function. No `print`, files, randomness, or `unsafe`.
- `grad(f)` produces the derivative in reverse mode; `grad(grad(f))` (Hessian) in 0.5.
- **Custom derivative:** A function's derivative can be written by hand with `@derivative(of: fn)` (for a new activation or numerical stability).
- **Inference mode:** The `@no_grad` block turns off gradient recording; saves memory and increases speed.

### 9.4 Speed in inner operations: putting what C++ does into the language

What you mean by “speed in inner operations when doing AI” is largely the combination of the following five techniques; Cantle makes all of them first-class:

| Technique | How it is done in C++ | How in Cantle |
|---|---|---|
| No hidden allocations | `std::vector` reservation, allocator selection, careful code | `@noalloc` compiler verification; zero-copy `TensorView` slice; `with_capacity` |
| SIMD / vectorization | intrinsics, compiler auto-vectorization | `@simd` attribute, portable vector types `Vec4<f32>`, `std.simd` intrinsics, LLVM auto-vectorization |
| Cache-friendly layout | AoS→SoA, tiling, blocking | `Layout` parameter, structure-of-arrays in ECS, `@tile` loop hints (0.5) |
| Loop control | `#pragma unroll`, `[[likely]]`, manual unrolling | `@unroll`, `@inline(always)`, `@prefetch`, `@likely` |
| No runtime overhead | no GC, no virtual calls, no exceptions | no GC (by design), static dispatch, `Result` (zero-cost), no safepoint → loop optimizations are unrestricted |

The last point is little known but critical: in GC languages, the compiler may have to put a GC safepoint inside a loop; this prevents some vectorization and register optimizations. Since Cantle has no GC, a hot loop is compiled as **pure machine code**.

```cnt
@noalloc
@simd
fn saxpy(a: Float32, x: TensorView<Float32, [N]>, y: inout TensorView<Float32, [N]>) {
    for i in 0..<N {
        y[i] = a * x[i] + y[i]
    }
}
```

### 9.5 GPU kernels

```cnt
@gpu
fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(
    a: Tensor<Float32, [M, K]>,
    b: Tensor<Float32, [K, N]>,
    c: Tensor<Float32, [M, N]>,
) -> Tensor<Float32, [M, N]> {
    par for i in 0..<M, j in 0..<N {
        var acc = 0.0
        for k in 0..<K { acc += a[i, k] * b[k, j] }
        c[i, j] + acc
    }
}
```

- **First GPU target (0.4):** SPIR-V compute (Vulkan, WebGPU; Metal via MoltenVK/translation). A single kernel code runs on Vulkan + WebGPU + (indirectly) Metal.
- **CUDA/HIP (0.5):** A separate backend for the NVIDIA/AMD ecosystem; CUDA's library ecosystem (cuBLAS, cuDNN, NCCL) is bridged via FFI (Section 16).
- **Strategy:** First **bridge vendor libraries** (cuBLAS, Metal Performance Shaders, oneDNN), then write your own kernels. Not “writing BLAS from scratch,” but “writing your own kernel in the right place.”
- **Memory model:** `Tensor` has a known owner/device; `x.to(Gpu(0))` is an explicit copy; there are no raw pointers inside `@gpu` functions, only tensor views.
- **Verification:** `@gpu` functions can also be compiled and run on the CPU (interpreter/CPU backend); this allows GPU kernels to be unit tested.

### 9.6 AI library (`cantle-ml`)

The official package starts in 0.4:

- **Core:** `Tensor`, shape operations (reshape, broadcast, transpose), `matmul`, `conv2d`, `softmax`, `layer_norm`, `attention`.
- **Neural networks:** `Linear`, `Conv2d`, `LayerNorm`, `Embedding`, `MultiHeadAttention`, `TransformerBlock`.
- **Optimization:** `SGD`, `Adam`, `AdamW`, learning-rate schedulers, gradient clipping, gradient accumulation.
- **Data:** `Dataset`, `DataLoader` (multithreaded prefetching), image/audio/text transforms.
- **Formats and bridges:** **ONNX** import, **safetensors**, **GGUF** (`llama.cpp` format) inference, tensor sharing with PyTorch/JAX via **DLPack** (zero-copy).
- **Inference:** quantization (int8, int4), KV cache, sampling (top-k, top-p, temperature), continuous batching (0.5).
- **Examples:** an MLP from scratch (MNIST), a small transformer language model, LoRA fine-tuning, an RL loop in a game, model deployment without Python.

### 9.7 Limits (honest)

- **Distributed training** (NCCL, FSDP, tensor parallel) is a huge undertaking; it is not in scope for 1.0, but for 1.x.
- **Research ecosystem:** When a new paper is published, its reference implementation is in PyTorch; Cantle can call that code (bridge), but it will not be “implemented first in Cantle.”
- **CUDA's lock-in:** CUDA C++ libraries and the driver model have been established for years; Cantle calls CUDA via FFI, and its own CUDA backend comes in 0.5.
- **Benchmark:** The target is the same accuracy as PyTorch and 0.8–1.2x speed, not “faster than PyTorch on every workload.”

---

## 10. Game engine support

### 10.1 Goal

Games are where Cantle's claim of “running without struggling” is put to the best test: frame budget (16.6 ms / 8.3 ms), no GC pauses, compile time (a game developer compiles once per second), hot reload, and low-level memory control. Cantle's game story is not an engine (a Unity/Unreal/Godot competitor), but **a complete language and library layer for making games**: ECS, rendering, audio, input, asset processing, editor (with Cantle UI). Those who need an engine write their own on top of Cantle.

### 10.2 ECS and frame loop

```cnt
use game.*

struct Position { x: Float, y: Float }
struct Velocity { x: Float, y: Float }

@noalloc
fn hareket(dunya: inout World, dt: Float) {
    for (p, v) in dunya.query(inout Position, let Velocity) {
        p.x += v.x * dt
        p.y += v.y * dt
    }
}

fn main() {
    var dunya = World.new()
    dunya.spawn(Position(x: 0.0, y: 0.0), Velocity(x: 1.0, y: 0.5))

    var pencere = Window.new("Cantle Oyun", 1280, 720)
    while !pencere.kapali() {
        let dt = pencere.kare_suresi()
        hareket(&dunya, dt)          // @noalloc: no allocation, predictable frame time
        pencere.ciz(&dunya)
    }
}
```

- **Storage:** ECS is archetype-based; components are stored in structure-of-arrays (SoA), `query` returns cache-friendly slices; `@noalloc`.
- **IDs:** `Entity` is a generational handle (safe access to a deleted entity); with `region`/arena, scene data can be bulk-deallocated at the end of a frame or scene.
- **Scheduler:** systems run with an explicit schedule; fixed-timestep physics + variable-timestep rendering.

### 10.3 Hot reload

```cnt
@hot
fn oyuncu_guncelle(dunya: inout World, dt: Float) {
    for (p, v, g) in dunya.query(inout Position, inout Velocity, let Oyuncu) {
        if g.sag { v.x = 200.0 }
        if g.sol { v.x = -200.0 }
    }
}
```

`@hot` functions are compiled into a separate dynamic library; when a file is saved, the compiler recompiles incrementally and replaces the code while preserving in-game state (data lives in `World`). The boundary ABI is narrow: the signatures of `@hot` functions can use only primitive types, `@repr(c)` structs, and handles such as `World`. This embeds in the language a technique proven in the Rust game community (dynamic libraries for hot reload).

### 10.4 Rendering, audio, physics, assets

- **2D rendering (0.6):** sprite batching on top of Cantle UI's GPU layer, texture atlas, camera, particle system, tilemap, text.
- **3D rendering (0.7):** PBR pipeline, shadows, model loading (glTF), animation (skeleton) on top of `cantle-gfx` (WebGPU/wgpu-native); small at first, “simple but correct.”
- **Audio:** `miniaudio` (single-header C library) via FFI at first; then its own mixer.
- **Physics:** `Box2D` C ABI bridge in 2D; `Jolt` (C++ → C ABI) bridge in 3D; its own simple collision layer in 0.6.
- **Assets:** the `cantle asset` command: texture compression (BCn/ETC2), font atlas, audio encoding, packaging; the asset pipeline runs at compile time, keeping runtime lightweight.
- **Editor (0.7):** a scene editor with Cantle UI; part of the “eat your own dog food” (dogfooding) strategy.

### 10.5 Honest limits

Unity, Unreal, and Godot are ecosystems with millions of lines of code and decades of history. Cantle's game niche: **code-first, fast-compiling, hot-reloadable, 2D and indie/AA tool development**. “Beating Unreal” is not a 1.0 goal; “a 2D engine as good as Godot, in a single language and GC-free” is the 0.7 goal.

---

## 11. Web, applications, and native platforms: Windows, macOS, Linux, and terminal CLI

### 11.1 Native targets: one binary, zero runtime dependencies

Cantle **runs natively**: a compiled program is a native executable that runs directly on the processor, not in a virtual machine. The “Cantle runtime” is a small support library (panic, backtrace, allocator, thread startup, scheduler); it is statically linked into the binary. An interpreter like Python, a machine like the JVM, or an event loop like Node is **not required**.

| Target | Status | Note |
|---|---|---|
| `x86_64-pc-windows-msvc` | **Tier 1 (0.1)** | FFI compatible with the MSVC ABI; installation: MSI/MSIX, winget, Scoop |
| `x86_64-apple-darwin` | **Tier 1 (0.1)** | Universal binary (x86_64 + arm64), signing/notarization guide |
| `aarch64-apple-darwin` | **Tier 1 (0.1)** | Apple Silicon |
| `x86_64-unknown-linux-gnu` | **Tier 1 (0.1)** | glibc baseline; .deb/.rpm/AppImage/tarball |
| `x86_64-unknown-linux-musl` | **Tier 1 (0.1)** | Fully static binary (container, embedded) |
| `aarch64-unknown-linux-gnu` | Tier 2 (0.2) | ARM server, Raspberry Pi |
| `wasm32-wasi` | Tier 2 (0.2) | Edge/serverless (Cloudflare Workers, Deno, Fastly) |
| `wasm32-web` | Tier 2 (0.2) | Browser (WebAssembly + JS glue) |
| `aarch64-linux-android`, `aarch64-apple-ios` | Tier 3 (0.7+) | Alongside Cantle UI mobile backends |

- **Cross-compilation is built in:** `cantle build --target x86_64-pc-windows-msvc` also works on Linux; the linker and target libraries are installed with `cantleup target add`.
- **Startup and size:** Hello world < 2 ms startup, < 1 MB static binary (target); the “fast-starting CLI tool” is Cantle’s showcase.
- **Windows details:** PE/COFF, `extern "system"` calling convention, UTF-16 ↔ UTF-8 conversion in the standard library, long-path support, console UTF-8 setting, COM bridge 0.6+.
- **macOS details:** universal binary; `codesign`/`notarytool` steps are automated with `cantle bundle`; App Sandbox guide.
- **Linux details:** glibc 2.28 baseline, static musl option, no dependency on systemd.

### 11.2 Terminal CLI: a first-class citizen

`cantle` is a single binary and includes the compiler, package manager, formatter, linter, test/benchmark runner, LSP server, REPL, documentation generator, profiler, and debugger frontend. The target audience is the “developer who lives in the terminal.”

| Command | What it does |
|---|---|
| `cantle new <ad>` | New project scaffold (binary, library, web, CLI, game templates) |
| `cantle init` | Converts an existing directory into a Cantle package |
| `cantle add <paket>` | Adds a dependency (`--from pypi/npm/crates/...` foreign source, Section 16) |
| `cantle build [--release] [--target ...]` | Compiles; incremental, parallel, cached |
| `cantle run [--watch] [--stats]` | Compiles and runs; `--watch` reruns when a file changes; `--stats` reports allocations/GC(zero)/duration |
| `cantle test [--filter] [--coverage] [--fuzz]` | Tests; coverage; fuzz target |
| `cantle bench [--compare baseline]` | Benchmark; statistics (median, p95, confidence interval) |
| `cantle fmt [--check]` | Formats (one correct format) |
| `cantle lint` | Lints (unsafe rationale, unused result, suspected cycle...) |
| `cantle doc [--open]` | Generates documentation (including doc tests) |
| `cantle repl` | Interactive REPL (Cranelift JIT) |
| `cantle lsp` | Language server (for editors) |
| `cantle dbg` | Debugger (DAP; LLDB/GDB backends) |
| `cantle profile` | Sampling profiler, flame graph |
| `cantle publish` / `cantle audit` / `cantle update` | Registry operations; security audit; update |
| `cantle target add <hedef>` | Installs a cross-compilation target |
| `cantle tree` / `cantle why <paket>` | Dependency tree; why a dependency was included |
| `cantle install <araç>` | Installs a CLI tool from the registry (`~/.cantle/bin`) |

- **Script execution:** `.cnt` files can be run directly with `#!/usr/bin/env cantle`; `cantle eval "1 + 2"` evaluates a one-line expression; `cantle run` compiles and runs a single file (like `go run`).
- **Terminal-friendly output:** Colorized, aligned diagnostics; `--json` output (for editors and CI); `--quiet`; progress bars; `cantle help <konu>`; man pages; shell completion (bash, zsh, fish, PowerShell).
- **Offline mode:** `--offline`; all dependencies are reproducible with `Cantle.lock` and the content-addressed cache (`~/.cantle/cache`).
- **TUI tools:** Terminal-interface applications (Git clients, system monitors) are written in Cantle with the `cantle-tui` package; this is the second pillar of the “terminal-first-class” goal.
- **Speed:** CLI startup < 30 ms; incremental compilation target < 1 s (for small changes).

### 11.3 Web target

- **Client:** `cantle build --target wasm32-web` → WebAssembly + small, generated JS glue. No runtime; output is minimized with `wasm-opt` (hello world target < 100 KB). DOM access via `web.dom` (typed bindings generated from WebIDL), events, `fetch` (async), WebGL/WebGPU, WebAudio.
- **Server:** Edge/serverless environments with `wasm32-wasi` (Cloudflare Workers, Deno Deploy, Fastly); also a native server binary (the `cantle-web` framework supports HTTP/1.1+HTTP/2, routing, forms, streaming).
- **Full stack:** Official `cantle-web` framework (0.5): file-based routing, server functions (RPC), forms, SSR (`cantle build --ssr`), islands architecture, asset optimization. The core of the language does not depend on this framework.
- **Why can it compete?** The same language for frontend + backend; end-to-end type safety; GC-free runtime → low memory usage, predictable latency; small wasm size. **Honest risk:** the JavaScript ecosystem and the browser DOM being “in the same language” as JS; Cantle’s bridge to JS (Section 16) is critical for this reason.

### 11.4 Application targets

- **Desktop applications:** Cantle UI + native binary; single file, small size, fast startup. (Section 12)
- **Mobile (0.7+):** Cantle UI backends on iOS (UIKit/Swift bridge) and Android (NDK/JNI bridge); initially “Cantle business logic + native interface” (shared core), then a full interface with Cantle UI.
- **CLI/TUI applications:** `std` + `cantle-tui`; distributed as a single binary.

---

## 12. Cantle UI: a UI toolkit from scratch

### 12.1 Goal and an honest definition of “from scratch”

Cantle UI is a GPU-powered, GC-free UI toolkit targeting 60/120 fps, with **its own API, its own layout engine, its own styling system, its own widget set, and its own rendering layer**. “From scratch” means that everything the user sees and writes is our design. It does not mean writing the operating system’s windowing system, text shaping (HarfBuzz), or GPU drivers from scratch. In the first release, **SDL3** is used for the platform layer (window, input, IME, clipboard), **wgpu-native** for the GPU (WebGPU’s C ABI; Vulkan/Metal/DX12/WebGPU), and the **HarfBuzz** C libraries for text shaping; our own thin wrappers (`cantle-ui-platform`, `cantle-gfx`, `cantle-ui-text`) convert these C ABIs into safe Cantle APIs. Our own platform layer (Win32/Cocoa/X11/Wayland) is a 0.2+ target.

**Closest peers:** Slint (Rust, declarative, GC-free, embeddable), Dioxus and Xilem (Rust, declarative), egui (Rust, immediate mode), Flutter (Dart, GC-based, its own rendering), and SwiftUI. Cantle UI aims for Flutter’s scale, inherits Slint/Dioxus’s GC-freedom and Cantle’s language integrity (the UI DSL is the language’s syntax).

### 12.2 GC-free UI tree: the hardest technical part

UI trees are data structures “highly prone” to GC: parent → child pointers, child → parent back-pointers, event callbacks (closures), dynamic lists. Dart/Flutter solves this with GC. Cantle cannot use GC; so the tree is built as follows:

- **Arena + generational handles:** Nodes live in an `Arena<Node>`; `Id<Node>` is exposed externally. `Id` carries an index + generation; accessing a deleted node returns `Option` (safe, no UB, no GC).
- **The parent pointer is an `Id`, not a reference:** The arena owns the nodes, even if there is a cycle; nodes are cleaned up in bulk at the end of a frame or when a component is removed (recycled via a free list).
- **Signals are value types:** `Signal<Int>` points to an `Id` in a `SignalStore`; `view` runs once, bindings subscribe to signals; when a signal changes, only the relevant node is repainted/relayouted. There is no virtual DOM diffing.
- **Per-frame temporary memory:** Temporary vectors needed for layout and rendering are allocated inside `region frame { ... }`; they are deleted in one operation at the end of the frame. In steady state, rendering and layout paths are `@noalloc`.
- **Closures:** Event handlers (`|| self.adet.update(|n| n + 1)`) capture the component’s `Id` and signal handles; their lifetime is tied to the tree’s lifetime (arena).

This design bears the cost of a GC-free UI: creating/deleting nodes is more “manual,” generation checking has a small cost (one comparison), and library authors must follow `Id` discipline. In return: **zero GC pauses within a frame, predictable memory, cache-friendly layout.**

### 12.3 Declarative model and code

```cnt
use ui.*

struct Sayac {
    adet: Signal<Int> = signal(0)
}

impl Sayac {
    fn gorunum(self) -> Node {
        Column(gap: 12, padding: 16, style: .kart) {
            Text("Sayaç: {self.adet.value}", style: .baslik)
            Row(gap: 8) {
                Button("−", on_click: || self.adet.update(|n| n - 1))
                Button("+", on_click: || self.adet.update(|n| n + 1))
            }
        }
    }
}

fn main() {
    App.new("Sayaç").mount(Sayac()).run()
}
```

- `Column(gap: 12) { ... }` syntax is not a special macro: it is a function call whose last parameter is a closure (trailing lambda). The language does not add special syntax for the UI.
- Dot shorthand such as `style: .kart` infers the type from context (enum value).
- Interpolation in `Text("... {self.adet.value}")` reads the signal and automatically subscribes to it (fine-grained reactivity, as in SolidJS).

**Styling system (typed, no CSS strings):**

```cnt
let kart = Style {
    background: theme.surface,
    radius: 12,
    shadow: Shadow(blur: 16, y: 4, alpha: 0.12),
    padding: EdgeInsets.all(16),
}
```

Theme tokens (`theme.surface`, `theme.accent`, `theme.baslik`), dark/light themes, high contrast, reduced-motion preferences.

**Custom drawing (immediate-mode canvas, inside the retained tree):**

```cnt
Canvas(size: (240, 140), on_draw: |g| {
    g.clear(theme.background)
    g.line((12.0, 12.0), (228.0, 128.0), stroke: Stroke(width: 2, color: theme.accent))
})
```

### 12.4 Layers and responsibilities

| Layer | Responsibility | Dependency |
|---|---|---|
| `cantle-ui-core` | Tree, nodes, `Id`, signals, event routing, component lifecycle | `std` |
| `cantle-ui-layout` | Constraint-based layout: `Row`, `Column`, `Stack`, `Grid`, intrinsic measurement, text measurement | core |
| `cantle-ui-text` | Text shaping (HarfBuzz bridge), font loading, glyph atlas, line breaking, BiDi, emoji | C ABI |
| `cantle-ui-render` | Display list, SDF rounded rectangles, shadow, gradient, blur, clipping, layers, color management | `cantle-gfx` |
| `cantle-gfx` | GPU abstraction: buffer, texture, pipeline, command encoder; first release based on wgpu-native | wgpu-native C ABI |
| `cantle-ui-platform` | Window, input, IME, clipboard, drag-and-drop, menu, dialogs; first release based on SDL3 | SDL3 C ABI |
| `cantle-ui-widgets` | 25+ widgets (below) | core, layout, render |
| `cantle-ui-a11y` | Semantic tree, screen reader bridges (UIA, NSAccessibility, AT-SPI), keyboard navigation | platform |
| `cantle-ui-devtools` | Live tree inspector, signal monitor, layout boxes, frame profile, hot reload | core |
| `cantle-ui-web` | Web target: WebGPU canvas + hidden DOM layer for accessibility/IME | render, web |
| `cantle-ui-test` | Headless testing: golden image comparison, layout unit tests, accessibility checks | core |

### 12.5 Widget set (0.1 target: 25 widgets)

`Text`, `RichText`, `Button`, `IconButton`, `TextInput`, `TextArea`, `Checkbox`, `Radio`, `Switch`, `Slider`, `Dropdown`, `List` (virtual scrolling), `Table`, `Tabs`, `Dialog`, `Sheet`, `Menu`, `Tooltip`, `Toast`, `ProgressBar`, `Spinner`, `Image`, `Icon`, `Scroll`, `Canvas`, `Window`. 0.2: `SplitPane`, `Tree`, `DatePicker`, `ColorPicker`, `CommandPalette`, `DataGrid` (sorting/filtering), `Chart`.

### 12.6 Platforms, accessibility, developer tools

- **Desktop (0.1):** Windows, macOS, Linux; multiple windows, native menus, system tray, notifications, file dialogs, high DPI, drag-and-drop.
- **Web (0.2):** WebGPU canvas; hidden DOM for screen readers and IME; later (0.4), a full DOM renderer (for SSR/SEO).
- **Mobile (0.7+):** iOS/Android backends.
- **Accessibility:** Semantic tree (role, name, value, state), full keyboard navigation, focus rings, screen reader bridges, high contrast, reduced motion. Accessibility is part of the node model, not a layer added later (every widget reports its meaning).
- **Developer tools:** `cantle ui inspect` — live view of the running application’s tree, signals, layout boxes, style, and frame profile; hot reload while preserving state with `@hot` components; golden image tests in CI.
- **Performance targets:** 10k-node tree at 60 fps (16.6 ms), 8.3 ms on 120 Hz displays; zero heap allocations per frame in steady state (`@noalloc` layout/render paths); first frame < 100 ms.

### 12.7 Why is Cantle UI an integral part of the language?

Cantle UI is Cantle’s first major “dogfooding” project and shapes the language: the `region`/`Arena`/`Id` design, `@noalloc`, trailing lambda, `@hot`, closure lifetimes, library types like `Signal<T>`... all arise from UI needs. This gives the language “real-world” feedback; the language in turn gives the UI syntax, speed, and single-binary distribution. **Honest caveat:** a UI toolkit is as large a project as the language itself (Dart→Flutter took 7 years); that is why it has a separate phase, a separate team, and a separate release schedule (Section 19).

---

## 13. Compiler architecture

### 13.1 What language should the compiler be written in? — The Rust decision

**Recommendation: write the compiler in Rust.** Reasons:

- **Ecosystem:** Mature components such as `cargo`, `salsa` (incremental query engine), `rowan` (lossless syntax tree), `tower-lsp`, `inkwell`/`llvm-sys` (LLVM bindings), `cranelift`, `wasmtime`, `unicode-*`, and `rustc_apfloat` can save months of compiler development.
- **Safety and speed:** The compiler is a program too; if memory bugs occur in the compiler, users experience them as “incorrectly compiled programs.” Rust eliminates this class of bugs.
- **Contributor pool:** There is a large pool of developers who know Rust and can do systems programming; this is the lowest entry barrier for contributing to a new language’s compiler.
- **Tools:** `rustfmt`, `clippy`, `cargo test`, `cargo fuzz`, `cargo bench`; the compiler’s own testing infrastructure is ready as well.

**Costs and countermeasures:** (1) Rust’s compile times are long → split the compiler into small, independent crates; incrementality with `salsa`; `cargo check` loop. (2) To avoid fighting the borrow checker, IRs are designed around **arenas + indices** (`la_arena`-style; do not sprinkle `&'a` lifetimes throughout). (3) Roc’s Rust→Zig rewrite is a warning: the problem was not the language, but the **architecture** (monolithic, slow incrementality). Cantle is designed from the outset to be query-based and modular.

**Self-hosting:** It is not a 1.0 target. The path: starting with 0.1, the standard library and tools are written in Cantle (dogfooding); in 1.x, a “Cantle compiler written in Cantle” (stage 1) is added experimentally; the Rust compiler (stage 0) remains as the reference. Self-hosting is not a goal, but a sign of maturity; forcing it early slows things down.

### 13.2 Pipeline

```
source (.cnt)
   │
   ▼
lexer ──► parser (lossless CST, error recovery) ──► HIR (name resolution, desugaring, module graph)
   │
   ▼
type checking + effect checking + borrow/region checking   (query-based, incremental, parallel)
   │
   ▼
MIR (SSA, explicit drop, region markers, monomorphization)
   │
   ▼
optimizations (inline, devirtualize, vectorization, dead code, overflow/bounds check elimination, const eval)
   │
   ├──► LLVM backend (release; all native targets, wasm)
   ├──► Cranelift backend (debug; JIT/REPL; fast compilation)
   └──► GPU backend (0.4: SPIR-V; 0.5: CUDA/HIP)
   │
   ▼
linking ──► native binary / static library / cdylib / wasm / Python extension / Node extension
```

| Crate | Responsibility |
|---|---|
| `cantle-lexer` | Tokenization, comments, and doc comments (`///`) |
| `cantle-parser` | Lossless CST (rowan-style), error recovery, `cantle-syntax` (typed AST) |
| `cantle-hir` | Name resolution, module/package graph, desugaring, definition map (def map) |
| `cantle-types` | Bidirectional local inference, generics, interfaces, coherence, const generics |
| `cantle-borrow` | Borrow/lifetime inference and checking, region checking, `@noalloc` analysis |
| `cantle-effects` | Effect inference and checking (`async`, `grad`, `io`) |
| `cantle-mir` | SSA-based mid-level IR, drop elaboration, monomorphization |
| `cantle-opt` | MIR optimizations, bounds check elimination, escape analysis (`Box` on the stack) |
| `cantle-const-eval` | `const fn`, array/tensor dimensions, compile-time evaluation |
| `cantle-codegen-llvm` | LLVM IR generation, debug information (DWARF/PDB), LTO, PGO |
| `cantle-codegen-cranelift` | Fast debug compilation, REPL/JIT |
| `cantle-codegen-gpu` | SPIR-V (0.4), CUDA/HIP (0.5) |
| `cantle-rt` | Runtime (Rust, C ABI): allocator, panic/backtrace, threads, scheduler (0.3), profiler hooks |
| `cantle-diagnostics` | Diagnostic codes, explanations, suggestions, colorized/JSON output |
| `cantle-db` | `salsa` query database: incremental, cached, cancellable |
| `cantle-cli` | `cantle` binary (commands, configuration, output) |
| `cantle-lsp` | Language server |
| `cantle-fmt`, `cantle-lint`, `cantle-doc` | Formatter, linter, documentation |
| `cantle-test`, `cantle-bench` | Test and benchmark runners |
| `cantle-bindgen` | C/C++/Rust/Python/JS bridge generators (Section 16) |
| `cantle-abi` | C ABI, `@repr(c)`, symbol visibility |

### 13.3 Incrementality, parallelism, determinism

- **Query-based (salsa):** Each analysis is a query (`parse(file)`, `type_of(fn)`, `mir_of(fn)`); if the input has not changed, the result comes from the cache. Dependent functions are not rechecked if the signature has not changed.
- **Function-level parallelism:** Type checking, borrow checking, and code generation are parallelized across independent functions with `rayon`.
- **Deterministic output:** Even in parallel compilation, diagnostic order, code generation, and binary output are deterministic (reproducible builds).
- **Error recovery:** The parser produces a meaningful CST even for erroneous code; the editor experience (LSP) is not disrupted; after one error, focus on that error rather than dozens of spurious errors.

### 13.4 Error messages and diagnostic codes

Each diagnostic is derived from a code (`E0xxx` error, `W0xxx` warning, `L0xxx` lint); `cantle --explain E0421` shows the explanation, example, and incorrect/correct code. Diagnostics have three parts: **what happened**, **why it happened**, **what you can do**. The target is Rust’s diagnostic quality; this is locked in from 0.1 onward with “diagnostic tests” (golden tests).

### 13.5 Why not write our own backend?

LLVM means fifteen years of optimization, all architectures, debug information, LTO/PGO, and a mature team. Writing a backend from scratch takes longer than the language itself. Cantle uses **LLVM** (release), **Cranelift** (debug/JIT), and **SPIR-V/MLIR** (GPU) backends; we do not have our own backend and will not have one by 1.0.

---

## 14. Toolchain: CLI, package manager, LSP, formatter, debugger, playground

CLI commands were tabulated in Section 11.2. This section describes the tools themselves.

### 14.1 Package manager and registry

**Manifest (`Cantle.toml`):**

```toml
[package]
name = "web-sunucu"
version = "0.1.0"
edition = "2026"
license = "MIT OR Apache-2.0"
description = "Örnek Cantle web sunucusu"

[dependencies]
cantle-web = "0.5"
json = "1.2"

# Packages from foreign sources (Section 16)
numpy  = { source = "pypi", version = "2.1", bridge = "auto" }
sqlite = { source = "c", version = "3.45", headers = "vendor/sqlite3.h" }

[dev-dependencies]
fuzz = "0.2"

[profile.release]
lto = true
panic = "abort"
```

- **Single lockfile (`Cantle.lock`):** Exact versions of all packages (Cantle and foreign), source URLs, sha256 digests, bridge type, and platform information are recorded here. `cantle build --locked` and `--frozen` are for reproducibility.
- **Registry (`pkg.cantle.dev`):** Sparse index + CDN; immutable tarballs; publishing via API token or OIDC “trusted publishing” in CI; version withdrawal (yank); name ownership verification; scoped names (`@user/package`) for unverified publishers.
- **Private registries:** Internal mirrors (`[registries]`), offline vendoring (`cantle vendor`).
- **Build scripts (`build.cnt`):** **No network access** by default; required capabilities are declared in the manifest (`[build.capabilities] network = ["..."], env = [...]`), and the script runs in a sandbox. This is the most important defense against supply-chain attacks.
- **Security:** Publisher signatures (sigstore/cosign keyless), provenance attestations (SLSA), malware scanning, `cantle audit` (OSV database), typosquatting warnings, mandatory 2FA.
- **Documentation:** Documentation for every published version is automatically built at `docs.cantle.dev`; publication is not accepted until doc tests have run.

### 14.2 Formatter (`cantle fmt`)

A Wadler-Lindig/Prettier-style pretty-printer: deterministic, idempotent, preserves comments. No configuration (one true format; line width 100); exceptions with `@fmt(ignore)`. `cantle fmt --check` is required in CI; formatting on save in editors.

### 14.3 Language server (`cantle lsp`)

- **Features:** incremental diagnostics, go to definition, references, hover (type, documentation, effect, memory class, `@noalloc` marker), completion, inlay hints (inferred types, parameter names), rename, quick fixes (code actions generated from diagnostics), semantic highlighting, call hierarchy, document symbols, formatting, test/benchmark running (code lens), signature help.
- **Architecture:** `cantle-lsp` Rust binary; incremental via `salsa`; background indexing; memory budget.
- **Editors:** VS Code (official extension; 0.1), Neovim (built-in LSP), Helix, Zed, Emacs (eglot); JetBrains plugin 0.4.
- **Also:** Tree-sitter grammar (`tree-sitter-cantle`) for GitHub Linguist, highlighting, and code search.

### 14.4 Debugger (`cantle dbg`)

- **DAP server** (Debug Adapter Protocol); backend: LLDB (default), GDB/MI on Linux; pretty-printers for Cantle types: `String`, `List`, `Map`, `Tensor`, `Id<T>`, `Shared<T>`.
- **Features:** breakpoints, watch, stepping, conditional breakpoints, `dbg(x)` helper (prints the value and location), async task view (0.3), arena/memory viewer, backtrace with Cantle symbols.
- **Crash reports:** `CANTLE_BACKTRACE=1`; symbolized, readable backtrace; line information is optional even in `--release` (`debug = 1`).
- **Sanitizer integration:** `cantle test --sanitizer=address|thread|undefined` (0.2) — for `unsafe` code and FFI boundaries.
- **Cantle Miri** (0.3): interpreter that catches UB in `unsafe` code; `cantle miri test`.

### 14.5 Playground and documentation

- **Playground (`play.cantle.dev`):** The compiler’s `wasm32-wasi` version runs in the browser (WASI shim); no server required, shareable links, examples, benchmarks, error message experiments.
- **Documentation:** `docs.cantle.dev` (static site, search), “The Cantle Book” (Turkish and English), language reference, error index, release notes, RFC archive. `cantle doc` generates API documentation; examples run as doc tests.
- **Example gallery:** `cantle-lang/examples` repository: examples for CLI, web server, webpage, game, ML, UI app, FFI bridge.

### 14.6 `cantleup` and release channels

A `rustup`-like toolchain manager: `stable`, `beta`, `nightly` channels; `cantleup default stable`; `cantleup target add`; components (LSP, Miri, profiler); self-update; signed binary verification. Project-based pinning: `cantle-toolchain.toml` (`channel = "0.3"`). Installation: Windows MSI/winget/Scoop, macOS Homebrew/pkg, Linux deb/rpm/static tarball, `curl … | sh` script (signature-verified).

---

## 15. Standard library

### 15.1 Layers

| Layer | Contents | Allocation | Platform |
|---|---|---|---|
| `core` | Primitives, `Option`, `Result`, iterators, slices, `StringView`, arithmetic, SIMD types, `Format`/`Show`, `Drop`, `Clone`, `Eq`, `Ord`, `Hash` | No | No (for embedded/kernel) |
| `alloc` | `Box`, `Shared`, `Weak`, `List`, `String`, `Map`, `Set`, `Arena`, `Id` | Yes | No |
| `std` | `io`, `fs`, `net`, `thread`, `sync`, `time`, `env`, `process`, `path`, `collections`, `json`, `regex`, `rand`, `hash`, `unicode`, `fmt`, `num`, `iter` | Yes | Yes (Windows/macOS/Linux) |
| `test` | `test`, `bench`, `expect`, `assert`, property testing (0.4), fuzz target | Yes | Yes |
| `cantle-ml` | Tensors, `grad`, nn, optim, data, ONNX/safetensors/GGUF, DLPack | Yes | CPU/GPU |
| `cantle-ui` | Section 12 | Yes | Desktop/web |
| `cantle-game` | ECS, rendering, audio, input, assets | Yes (`@noalloc` paths) | Desktop |
| `cantle-web` | DOM, fetch, routing, SSR, server | Yes | wasm/native |
| `cantle-tui` | Terminal UI (widgets, events, drawing) | Yes | Terminal |
| `cantle-bridge` | C/C++/Python/JS/Rust/JVM/.NET bridge helpers | Varies | Varies |

### 15.2 Principles

- **Small core, strong foundation:** `core` + `alloc` are the foundation on which everything is built; embedded and kernel code can be written with a `no_std`-like mode (0.5).
- **No surprises:** no hidden global state, hidden allocation, or hidden threads in `std`; every cost is documented.
- **Safe API, `unsafe` inside:** modules that use `unsafe` (allocator, string, io) pass Miri.
- **“Batteries included” but controlled:** JSON, regex, HTTP client, and time/date are in `std`; TLS and cryptography are **not written in-house** — vetted C libraries (mbedTLS/OpenSSL/libsodium) are provided through bridges; `std.crypto` contains only hashing (SHA-2, BLAKE3) and secure randomness.
- **Collections:** `List` (Vec), `Map` (hash), `Set`, `Deque`, `BinaryHeap`; `BTreeMap` in 0.3. Iterators are zero-cost adapters (`map`, `filter`, `fold`, `zip`, `enumerate`), and `for` is built on top of them.
- **Text:** UTF-8; `String` (owned) / `StringView` (borrowed); grapheme clusters with Unicode data; formatting (`"{x:>8.2}"`), parsing.
- **Error interface:** `Error` interface + `?` conversions (`From`), adding context (`.context("dosya okunamadı")`).
- **Concurrency (0.3):** `thread`, `sync` (`Mutex`, `RwLock`, `Condvar`, `Atomic`, channels), `Task`, `Channel`.
- **Versioning:** `std` is tied to the language by edition; after 1.0, breaking changes only in a new edition; deprecations are announced at least one release in advance.

### 15.3 Out of scope (by design)

**Not included** in the standard library: web framework (separate `cantle-web`), ORM/database drivers (separate packages + bridges), image/audio codecs (bridges), cryptography (bridges), GUI (separate `cantle-ui`), tools outside package manager logic. “Official” packages (`cantle-ml`, `cantle-ui`, `cantle-game`, `cantle-web`) are versioned separately, live in separate repositories, and are published in the registry with an “official” badge.

---

## 16. Foreign libraries: one ecosystem, many sources (Cantle Bridge)

### 16.1 Goal and principle

Goal: **“Cantle can use the libraries of almost every language as if they were one shared library.”** This means that the developer uses a single package manager (`cantle add`), a single manifest (`Cantle.toml`), a single lockfile (`Cantle.lock`), and a single documentation view; underneath the package, there may be C, C++, Python, JavaScript/TypeScript, Rust, JVM, .NET, or WASM code. Every foreign package becomes a typed, safe Cantle API through a bridge layer called **Cantle Bridge**.

Principles:

1. **One entry point, many sources.** `cantle add numpy --from pypi`, `cantle add sqlite --from c`, and `cantle add lodash --from npm` are all the same command; the difference is `--from` and the bridge type.
2. **Bridge = wrapper + contract.** Foreign code does not become Cantle “by magic”; a typed, safe, tested wrapper is written around it (manually or with a generator).
3. **The boundary is visible and `unsafe`.** Every foreign call is `unsafe` underneath; the bridge performs validation (null checks, length, error code, ownership) and provides a safe API. The trust boundary is documented for each bridge.
4. **Costs are not hidden.** Copies, GIL, ABI conversion, runtime startup: all are documented and made visible in the type/tool wherever possible.
5. **Prefer sandboxing.** WASM components (Component Model) are the safest bridge wherever possible; native bridges (C, Python) are faster but less safe.

### 16.2 Unified package model

Every package in the registry carries a `kind`: `cantle`, `c`, `cpp`, `py`, `js`, `rust`, `jvm`, `dotnet`, `wasm`. `cantle add` selects the right bridge and build steps based on this type; the result is written to `Cantle.lock`.

```toml
[dependencies]
cantle-ml = "0.4"                                         # pure Cantle
sqlite    = { source = "c", version = "3.45", headers = "vendor/sqlite3.h" }
numpy     = { source = "pypi", version = "2.1", bridge = "auto" }
torch     = { source = "pypi", version = "2.9", bridge = "dlpack" }   # zero-copy tensor
lodash    = { source = "npm", version = "4.17", bridge = "napi" }
serde_json = { source = "crates.io", version = "1.0", bridge = "cbindgen" }
kafka     = { source = "jvm", version = "3.7", bridge = "jni" }
newtonsoft = { source = "nuget", version = "13.0", bridge = "nativeaot" }
bzip2     = { source = "wasm", version = "1.0", bridge = "wit" }        # sandboxed
```

| Source | Mechanism | Automation | Difficulty | Version |
|---|---|---|---|---|
| **C** | C ABI; `cantle bind c --header x.h` → `extern "c"` declarations + safe wrapper skeleton | High (header → signature) | Low | **0.1** |
| **C++** | C ABI + thin `extern "C"` shim (manual or semi-automatic); build with the system C++ compiler | Medium (no templates/ABI) | Medium | 0.2 |
| **JS (browser)** | `extern "js"` + wasm-bindgen-style glue; `web.dom` pre-generated bridge | High | Low–Medium | 0.2 |
| **WASM** | WASI + Component Model (WIT) — a wasm component in any language; embed with wasmtime C API | High (typed WIT) | Medium | 0.4 |
| **Python** | Embedded CPython (`libpython`) + PyO3-style API; zero-copy via buffer protocol / DLPack; GIL management; generate Python extensions in the reverse direction | Medium | Medium | 0.4 |
| **Rust** | No stable ABI → `extern "C"` + `cbindgen`; `staticlib` with `cargo build --release` | Medium | Medium | 0.5 |
| **JS (Node.js)** | `.node` extension with N-API (stable ABI) | Medium | Medium | 0.5 |
| **JVM** | Embed JVM with JNI Invocation API or shared library with GraalVM native-image; wrapper generation via reflection | Low–Medium | High | 0.6 |
| **.NET** | `UnmanagedCallersOnly` exports with NativeAOT or host CoreCLR with `hostfxr` | Low–Medium | High | 0.6 |
| **Other** (Lua, Ruby, PHP...) | Lua: embedded (small); Ruby: C API; PHP: C ABI | Varies | Varies | 0.6+ (community) |

### 16.3 C bridge (0.1) — foundation of the ecosystem

The C ABI is the world’s only universal stable binary interface; nearly every language can expose a C ABI. This is Cantle’s first bridge.

```cnt
// cantle bind c --header sqlite3.h --library sqlite3
// generated declarations (simplified)
extern "c" {
    fn sqlite3_open(filename: CStr, db: *mut *mut sqlite3) -> c_int
    fn sqlite3_close(db: *mut sqlite3) -> c_int
    fn sqlite3_exec(db: *mut sqlite3, sql: CStr, cb: c_void, arg: c_void, err: *mut CStr) -> c_int
}

// safe wrapper (skeleton from generator, body written manually)
pub struct Veritabani { ham: *mut sqlite3 }

impl Veritabani {
    pub fn ac(yol: String) -> Result<Veritabani, SqliteHata> {
        var ham: *mut sqlite3 = unsafe { null }
        let kod = unsafe { sqlite3_open(yol.to_cstr(), &mut ham) }
        if kod != 0 { return Err(SqliteHata(kod)) }
        Ok(Veritabani { ham })
    }
}

impl Drop for Veritabani {
    fn drop(inout self) { unsafe { sqlite3_close(self.ham) } }
}
```

- **Generated:** `extern "c"` signatures, `@repr(c)` structs, constants, enum values; **written manually:** ownership decisions, error mapping, `Drop`.
- **Limitations:** C macros cannot be called (constants are parsed); variadic functions (`printf`-style) are limited; `setjmp/longjmp` across Cantle stack frames is forbidden; bitfields require wrappers.
- **Build:** The system C compiler (MSVC, clang, gcc) or vendored sources (a `cc`-like driver) are used; MSVC Build Tools are required on Windows (the installation wizard checks).
- **Ownership:** C pointers are `unsafe`; the wrapper determines and documents who frees them (`Drop`, `close()`).

### 16.4 C++ bridge (0.2)

C++ has no stable ABI (name mangling, templates, exceptions, stdlib ABI). Approach:

- **Thin `extern "C"` shim:** A small C wrapper is written for each C++ library (`extern "C"` functions + opaque handles), compiled with the system C++ compiler, and called by Cantle over the C ABI. Templates are instantiated inside the shim.
- **Semi-automatic (0.4):** `libclang`-based `cantle bind cpp` generates shim skeletons for simple classes; template metaprogramming and exceptions are handled manually.
- **Honest:** “Most C++ libraries do not offer a C ABI; a wrapper must be written.” This is a small part of Carbon’s decade-long goal; Cantle **calls** C++, it does not replace C++. `Drop` ↔ RAII, `Result` ↔ C++ exceptions (caught with `try/catch` in the shim).

### 16.5 Python bridge (0.4) — critical link for AI

There are two directions:

**A) Calling Python from Cantle (embedded CPython):**

```cnt
use py.*

fn numpy_ortalamasi(x: List<Float>) -> Result<Float, PyError> with py {
    let np = py.import("numpy")?
    let dizi = np.call("array", [x])?
    let ortalama = dizi.attr("mean")?.call([])?
    ortalama.as_f64()
}

fn torch_egit(torch: Py<Module>, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Result<(), PyError> with py {
    // DLPack: the Cantle tensor passes to PyTorch without copying
    let tx = torch.call("tensor", [x.to_dlpack()])?
    let ty = torch.call("tensor", [y.to_dlpack()])?
    let kayip = torch.call("cross_entropy", [tx, ty])?
    kayip.attr("backward")?.call([])?
    Ok(())
}
```

- **GIL (Global Interpreter Lock):** Python calls acquire the GIL; `cantle-py` manages the GIL with a safe handle (`with gil { ... }`), and the GIL is released during long-running native computations. Free-threaded builds of Python 3.13+ are also supported (0.5).
- **Zero-copy:** NumPy arrays are shared without copying via the **buffer protocol**, PyTorch/JAX tensors via **DLPack**; `TensorView` and `DLPack` types are first-class in `cantle-ml`.
- **Error mapping:** Python exceptions are converted to `PyError` (type, message, backtrace); propagated with `?`.
- **Reference counting:** The `Py<T>` wrapper manages CPython reference counting with RAII; leaks are checked in tests.

**B) Calling Cantle from Python (generating a Python extension):**

```cnt
@export(py)
fn hizli_toplam(x: TensorView<Float32, [N]>) -> Float32 {
    var s = 0.0
    for i in 0..<N { s += x[i] }
    s
}
```

`cantle build --python` generates a Python extension (`.so`/`.pyd`) and `pyproject.toml`; an installable `pip` wheel is created with `cantle py build` (similar to maturin). This lets a fast core written in Cantle plug directly into the Python ecosystem.

**Honest costs:** The GIL limits thread scaling (until free-threaded Python becomes widespread); ~0.1–1 µs overhead per call; conversion costs (if buffer/DLPack are not used); requiring or embedding the CPython runtime (10–30 MB) complicates distribution; debugging two runtimes; Python packages use their own resolver (`pip`) — Cantle does not unify the two package managers; it uses Python packages as they are and locks their versions.

### 16.6 JavaScript/TypeScript bridge (browser 0.2, Node 0.5)

- **Browser:** `extern "js"` declarations; `cantle bind js` generates wasm-bindgen-style glue: strings and arrays pass through linear memory, `Promise` ↔ Cantle `async`, `JsValue` is an opaque handle. The `web.dom`, `web.fetch`, `web.canvas` bridges are generated from WebIDL.
- **Node.js:** `.node` extension with N-API (stable ABI); `cantle build --node`; async work via `napi_async_work` and threadsafe function.
- **Honest costs:** JavaScript has a GC; JS objects are not in our memory model → `JsValue` handles are released manually/with a finalizer. ~50–200 ns per call; the event loop is single-threaded (blocking calls are forbidden). TypeScript types do not exist at runtime; `cantle bind js` generates Cantle signatures from `.d.ts` files, but the types are “best effort.” In the browser, every access to the DOM crosses the boundary; batch updates are needed instead of writing to the DOM one item at a time in a hot loop.
- **Alternative:** Embed QuickJS (0.5) — for small script extensions that do not require Node.

### 16.7 WASM Component Model: “one bridge for every language” (0.4)

If any language can be compiled to a WASM component (Rust, C/C++, Go/TinyGo, Python `componentize-py`, JS `jco`, C#, Kotlin...), its exported **WIT** interfaces are typed, and Cantle imports them with `cantle add wasm:...`. The component runs **sandboxed** in-process (or in the browser) via the wasmtime C API.

- **Advantages:** Capability-based sandboxing (file/network access is explicitly granted), typed interface, no ABI drift, language-independent, dozens of languages through a single bridge.
- **Costs:** Copying at the boundary; runtime overhead; not every library can be compiled to WASM (threads, GIL, system calls, GPU); WASI preview 2 is maturing.
- **Strategic value:** This is the closest path to the goal of “libraries of all languages as if they were one library”; but it covers only the subset that compiles to WASM. Native bridges (C, Python) remain necessary for speed and breadth.

### 16.8 Rust, JVM, .NET

- **Rust (0.5):** No stable ABI; `#[no_mangle] pub extern "C"` + `cbindgen` headers; `cantle bind rust --crate path` produces a `staticlib` with `cargo build --release` and writes bindings. Generics, traits, `Result`/`Option` do not cross the boundary (they are lowered to C); panics are caught at the boundary with `catch_unwind`. Rust’s own type system is not carried over to Cantle.
- **JVM (0.6):** `libjvm` is loaded with the JNI Invocation API, a JVM is created, classes are loaded, methods are called; or a shared library is generated with GraalVM `native-image` and C entry points are called (faster startup). Wrapper generation is semi-automatic via class scanning/reflection. **Honest:** Using a JVM library means embedding the JVM: ~100 ms+ startup, tens of MB of memory, and garbage collection (the JVM’s own GC) return. For this reason, the JVM bridge is positioned as a “last resort.”
- **.NET (0.6):** Preference: compile the C# library with **NativeAOT** to produce a native shared library with `UnmanagedCallersOnly` entry points (no GC, fast startup). Alternative: host CoreCLR with `hostfxr`/`nethost` (heavy; GC and runtime included). Wrapper generation from build metadata (0.6).

### 16.9 Common problems and honest limits

| Problem | Why it is hard | Cantle’s approach |
|---|---|---|
| **ABI** | No stable ABI outside C; C++/Rust/JVM/.NET each have their own rules | C ABI is the one universal boundary; others use adapters (shim, cbindgen, JNI, NativeAOT, WIT) |
| **Safety** | Foreign code is not safe; a bad pointer can crash the entire process | Bridge = `unsafe` boundary + validation + `Drop`; WASM sandbox; `cantle audit`; Miri and sanitizers |
| **Performance** | Boundary-crossing and copy costs; GIL; event loop | Zero-copy (buffer, DLPack, `StringView`, mmap), batched calls, show boundary crossing in the type (`with py`, `extern "js"`) |
| **Threads** | GIL, JVM threads, Node event loop, .NET sync context | Each bridge documents its own concurrency model; blocking across the `async` boundary is forbidden; GIL handle |
| **Error models** | Exceptions ↔ `Result` ↔ error codes ↔ `errno` | Mapping table per bridge; propagation with `?`; backtrace preserved |
| **Memory ownership** | Who allocates, who frees? | `Drop` wrappers; ownership is documented; leak tests |
| **Distribution** | Foreign runtimes (Python, JVM, .NET) increase binary size | “Native dependency” and “embedded runtime” options; WASM preferred |
| **Tools** | Two compilers, two debuggers, two package managers | `cantle bind` generators, `cantle bridge test` conformance tests, CI matrix per bridge |
| **Licensing** | Foreign licenses (GPL, etc.) may be inherited | Registry displays licenses; `cantle audit --licenses`; compatibility warnings |

**An example — three languages in one project:** `cantle new analiz` → data is read with `sqlite` (C bridge), a small model is trained with `cantle-ml`, statistics are obtained with `numpy` (Python bridge), and the result is served as a single page with `cantle-web`. The user writes in one language; underneath, C, Python, and Cantle run; `cantle build --release` produces a single binary (~25 MB with embedded Python, ~2 MB + system Python without embedding).

### 16.10 Bridge roadmap

| Version | Bridge | Why then |
|---|---|---|
| 0.1 | **C** | Foundation of the ecosystem; `cantle bind c`; proves 0.1’s claim of “being able to use existing libraries” |
| 0.2 | C++ shim, browser JS (`extern "js"` + `web.dom`) | Web target and C++ libraries |
| 0.3 | WASI, `cbindgen` infrastructure | Server/edge; foundation for the Rust bridge (0.5) |
| 0.4 | **Python** (embedding + DLPack) and **WASM Component Model** | AI phase; “one bridge for every language” |
| 0.5 | Node N-API, QuickJS | JS ecosystem |
| 0.6 | JVM, .NET | Enterprise ecosystem (last resort, heavy) |

---

## 17. Security

### 17.1 At the language level

- **Memory safety:** The safe subset contains no UB; bounds checking, overflow checking (debug), lifetime checking, no double-free.
- **No data races:** `Send`/`Sync` constraints, actor isolation, `inout` exclusivity.
- **`unsafe` auditing:** A rationale is required; `cantle miri test`; ASan/TSan/UBSan integration; target for the proportion of packages using `unsafe` is <5%.
- **Determinism:** `@noalloc`, overflow/bounds checks, `Result` required; `panic` only for bugs.
- **Sandboxing:** WASM components run in a capability-based sandbox; `@noalloc` kernels.

### 17.2 Toolchain and supply chain

- **Reproducible builds:** `--remap-path-prefix`, no timestamps, ordered output; each release binary produces the same digest from the same inputs.
- **Signed releases:** cosign/sigstore signatures, sha256 digests, `cantleup` verification; SLSA provenance on GitHub Releases.
- **SBOM:** `cantle sbom --format cyclonedx`; software bill of materials for each binary.
- **Dependency auditing:** `cantle audit` (OSV database), `Cantle.lock` integrity, yank warnings, license compatibility.
- **Registry defenses:** Publisher 2FA, OIDC trusted publishing (no token leaks), name ownership verification, typosquatting heuristics, malware scanning, name-use policy.
- **Build scripts:** No network by default; capabilities are declarative; sandboxing (similar to seccomp/AppContainer); `cantle build --sandbox`.
- **Disclosure process:** `SECURITY.md`, 90-day coordinated disclosure, CVE, `CantleSec` advisory database, bounty program (after 1.0).

### 17.3 AI and data security

- **Model files are untrusted input:** ONNX/GGUF/safetensors parsers are written in safe Cantle code, with bounds checks and resource limits; fuzz tests are required.
- **`pickle` prohibited:** The Python bridge does not recommend loading models with `pickle`; `safetensors` is preferred.
- **Model signing and provenance:** `cantle ml sign` / `verify` (0.5); model card metadata.
- **Data egress:** Network/file access is visible in the signature via the `io` effect (0.5); sandboxed inference (WASM) is possible.

### 17.4 Threat model (summary)

| Threat | Mitigation |
|---|---|
| Memory corruption (C/C++ libraries) | Bridge wrappers, `unsafe` boundary, Miri/sanitizer, prefer WASM |
| Malicious package | Signature, provenance, scanning, `cantle audit`, name policy, reviewed "official" packages |
| Supply-chain build script | No network by default, capability declaration, sandboxing |
| Data race | `Send`/`Sync`, actors, `inout` exclusivity |
| Resource exhaustion (DoS) | `@noalloc`, memory limits, WASM sandbox resource limits |
| Foreign runtime vulnerability (Python/JVM/.NET) | Require current versions, `cantle audit`, sandboxing |
| Model/data poisoning | Model signing, provenance, `pickle` prohibition |

---

## 18. Testing and measurement

### 18.1 Test pyramid

| Layer | What it tests | Where | Version |
|---|---|---|---|
| **Diagnostic tests (golden)** | Every error/warning code, message format, suggestion | `tests/ui/` | 0.1 |
| **Conformance** | Every language feature, edge cases; expected output | `tests/conformance/*.cnt` | 0.1 (150+) |
| **Reference interpreter** | Executable definition of the language's semantics (spec oracle); comparison with compiler output | `compiler/crates/cantle-interp/` | 0.2 |
| **Differential testing** | O0 vs O3, JIT vs AOT, CPU vs GPU kernel must produce the same result | `tests/diff/` | 0.2 |
| **Unit tests** | Compiler crates (Rust), stdlib (Cantle `test` blocks) | each crate / `stdlib/` | 0.1 |
| **Property testing** | Collections, parsers, formatting, numeric operations | `tests/property/` | 0.3 |
| **Fuzz** | Parser, type checker, JSON/ONNX/GGUF parsers, `unsafe` | `tests/fuzz/`, `cantle test --fuzz` | 0.1 (smoke), 0.3 (full) |
| **Miri** | Undefined behavior in `unsafe` code | `cantle miri test` | 0.3 |
| **Sanitizer** | ASan/TSan/UBSan, FFI boundaries | CI | 0.2 |
| **Integration** | Sample projects (CLI, web, game, UI) compile and run | `tests/integration/`, `examples/` | 0.1 |
| **Bridge conformance tests** | Contract tests for each bridge (C, Python, JS...) | `bridges/*/tests/` | with bridge release |
| **UI tests** | Golden image, layout unit tests, accessibility tree | `cantle-ui` | 0.5 |
| **Benchmark regression** | PRs with regressions greater than 3% are blocked (with noise margin) | nightly CI | 0.1 |

**Rules:** (1) Write a test first for every bug ("no fix without a test"). (2) A compiler panic (ICE) is a bug; open an issue for every ICE. (3) Conformance tests are linked to every item in the language reference. (4) CI matrix: Ubuntu, macOS (arm64), Windows × stable/beta/nightly; cache with `sccache`; fuzz smoke and benchmarks nightly.

### 18.2 Benchmark methodology

**Programs (`benchmarks/`):** n-body, spectral-norm, mandelbrot, fannkuch-redux, binary-trees (weighted toward `Shared`/`Weak`), regex-redux, JSON parsing, HTTP request/response (wrk), matrix multiplication (CPU and GPU), MLP training step, transformer inference, 10k-entity game loop, 10k-node UI frame time.

**Fair measurement rules:** Same algorithm, same optimization level (`-O3`/`--release`), same LLVM version, source code public, hardware and operating system specified, at least 5 repetitions, median + p95 + confidence interval, warm-up round, CPU governor noted, "well-intentioned tuning" in other languages (flags recommended by that language's community). Results are published in `benchmarks/RESULTS.md` — **including the losses.**

**Comparison set:** Rust, C++ (clang -O3), C, Go, Java, CPython, Node.js, Julia, Zig; Mojo (if it can be installed).

**Tools:** `cantle bench` (statistics: median, p95, confidence interval, warm-up), `hyperfine`, `perf`, flame graph (`cantle profile`).

**"Don't lie" policy:** Bad results are also published; `benchmarks/RESULTS.md` has a "Where Cantle is slow" section. The target table (Section 2.4) is updated with measurements in every release; a target that is not met is either revised or explained with a rationale.

### 18.3 Ergonomics and reliability measurements

- **Ergonomics study (0.2):** 10 small programs (JSON parser, HTTP client, matrix, linked list, tree, server, CLI...) are written in both Rust and Cantle; line count, number of borrow/lifetime annotations, number of errors on the first compile, and time from error to working code are measured. This is evidence for (or refutes) the claim of "reducing Rust's writing burden."
- **Error message survey:** Show the first 20 diagnostics to external users; rate clarity from 1–5; target average ≥ 4.
- **Compiler reliability:** Zero panics in 24-hour fuzzing; the `cantle` binary itself is tested under a sanitizer.

---

## 19. Roadmap, realistic MVP, effort, and team

### 19.1 Phases

Durations are for two scenarios: **Team** = 3–5 experienced full-time engineers (1 language/compiler, 1 runtime/backend/tooling, 1 stdlib/library + community; temporary specialists during the UI and ML phases). **Solo** = one full-time person (if part-time, multiply durations by 2–2.5).

| Phase | Version | Team | Solo | Main deliverable | Exit criterion |
|---|---|---|---|---|---|
| 0. Foundation | — | 2 months | 3 months | Language reference draft, grammar, RFC-0001…0010, decision log, name/license decision, repository skeleton (private) | Grammar + type/borrow rules written; 5 external reviews; 10 RFCs decided |
| 1. **Spark** | **0.1** | 5–6 months | 8–11 months | Core of the language, GC-free memory model, LLVM, C FFI, CLI, LSP-min, std-core, 3 OSes | 150+ conformance tests; 6 benchmarks; n-body within 20% of Rust; 0.1.0 release; 0 panics in 24h fuzzing |
| 2. Tooling | 0.2–0.3 | 7–9 months | 12–18 months | `region`, `any` (dynamic interface), wasm (WASI+web), package manager + registry alpha, full LSP, debugger, REPL, C++ shim, async/actors (0.3), playground | 0.3.0; 20 external packages; `region` ergonomics study in 0.3; incremental build of 10k LOC < 1 s |
| 3. AI | 0.4 | 9–12 months | 2–3 years | Tensors, `grad`, `cantle-ml`, GPU (SPIR-V), Python bridge, ONNX/DLPack, WASM Component | MNIST MLP training; small transformer inference; PyTorch bridge works; shape error caught at compile time |
| 4. **Cantle UI** | 0.5 | 9–12 months (parallel) | 2–3 years | UI 0.1: desktop on 3 OSes, 25 widgets, hot reload, inspector, accessibility foundation | 2 demo apps; 10k nodes at 60 fps; 0 allocations per frame (steady state) |
| 5. Game | 0.6 | 6–9 months | 1–1.5 years | ECS, 2D rendering, audio, asset pipeline, hot reload, sample game; UI 0.2 web | 2D game demo at 60 fps; `@noalloc` frame loop validation |
| 6. Maturity | 0.7–1.0 | 12–18 months | 2–3 years | Mobile (0.7), JVM/.NET bridges, language reference 1.0, edition, stability, security audit, foundation/governance | 1.0.0; no breaking changes after 1.0; external audit report |

**Total:** Team scenario ~4.5–5 years (with 3–4 FTE starting in early 2027, 1.0 → 2031); solo full-time ~9–12 years. This table is a realistic timeline for a language that "will reach millions"; going faster requires more people, while doing it with fewer requires reducing scope.

### 19.2 Effort (person-months)

| Phase | Person-months (low–high) |
|---|---|
| 0. Foundation | 4–6 |
| 1. Spark (0.1) | 14–18 |
| 2. Tooling (0.2–0.3) | 24–32 |
| 3. AI (0.4) | 24–32 |
| 4. Cantle UI (0.5) | 30–42 |
| 5. Game (0.6) | 15–22 |
| 6. Maturity (1.0) | 30–45 |
| **Total** | **~141–197 person-months (≈ 12–16 person-years)** |

This is for the **core product**; it excludes community contributions, bridges, documentation, and marketing (those bring the figure down).

### 19.3 MVP: Cantle 0.1 "Spark" — exact scope

**IN SCOPE:**

- **Syntax:** `fn`, `let`/`var`, `struct`, `enum`, `match` (exhaustive, with guards), `if`/`while`/`for`, ranges, closures, string interpolation, modules, `use`, `pub`, attributes (`@derive`, `@noalloc`, `@deprecated`), `test`/`bench`/`expect`.
- **Types:** primitives, `String`, `List`, `Map`, `Set`, `Option`, `Result`, tuples, `Array<T, N>`, function types; generics (monomorphized), interfaces (static dispatch), basic const generics (`Array<T, N>`); `?`; `@must_use`.
- **Memory:** value semantics + CoW; `let`/`inout`/`sink`; inferred lifetimes; `Box<T>`; `Shared<T>`/`Weak<T>`; `Drop`; `@noalloc` verification; `unsafe` blocks and raw pointers.
- **Backend:** LLVM; x86_64 Windows, x86_64/aarch64 macOS, x86_64 Linux (glibc + musl); debug information; `--release`.
- **Runtime:** allocator, panic + backtrace, startup; single-threaded.
- **C FFI:** `extern "c"`, `cantle bind c --header`, system library linking, `Drop` wrappers.
- **CLI:** `new`, `init`, `add` (path/git dependency), `build`, `run`, `test`, `bench`, `fmt`, `lint`, `clean`, `--target`, `--json` diagnostics, shell completion; `cantleup`.
- **Standard library:** `core` + `alloc` + `std`-min: `io` (print/read), `fs` basics, `env`/`args`, `path`, `math`, `time`, `collections` (`List`, `Map`, `Set`), iterators, string formatting/parsing, `rand` (PCG), `json` (in 0.1.x).
- **LSP:** diagnostics, hover, go to definition, completion (basic), formatting.
- **Documentation:** "The Cantle Book" (EN + TR), language reference, 25 examples, error index, release notes.
- **Quality:** 150+ conformance tests, 6 benchmarks, 50+ diagnostic tests, 3 OSes CI, parser fuzz smoke, 0 panics in 24-hour fuzzing.

**OUT OF SCOPE (intentionally):** async/actors/effects, macros, `region` (0.2), `any` dynamic interfaces (0.2), wasm (0.2), package registry (only path/git dependencies in 0.1), debugger integration, Python/JS bridges, GPU/AI, UI, game, self-hosting, stability promise, `no_std`/embedded.

**0.1 showcase demos:** (1) `cantle new merhaba && cantle run`. (2) `cantle new arac --template cli`: a CLI that reads files, parses JSON, and prints a table. (3) `cantle bind c --header sqlite3.h`: a small program that uses SQLite from Cantle (proof of the C bridge). (4) `benchmarks/`: n-body, spectral-norm, binary-trees (`Shared`/`Weak`), JSON. (5) "Same task, three memory models": write the same linked list using `Box`, `Shared`/`Weak`, and `region` (0.2), then measure the costs. (6) `cantle run --stats`: zero GC, allocation count, duration.

### 19.4 Team, roles, funding

- **Core team (3–4 people):** (1) Language/compiler frontend (lexer, parser, types, borrow/lifetime), (2) Runtime/backend/code generation + tooling (LLVM, Cranelift, MIR, CLI), (3) Standard library + bridges + community/documentation. In Phase 4, a graphics/UI engineer + designer; in Phase 3, an ML engineer.
- **Solo scenario:** Compiler first; consultant/contributor for UI and ML; community contributions with a "good first issue" label; documentation so that at least two people are competent in each critical area (bus factor ≥ 2).
- **Funding:** GitHub Sponsors / Open Collective; research grants (European programs such as NLnet and Sovereign Tech Fund; eligibility should be researched), corporate sponsorship; support/training contracts after 1.0. No license revenue model (MIT/Apache).
- **Realistic solo timeline:** full-time 0.1 ≈ 9–11 months; part-time 0.1 ≈ 2 years; solo 1.0 ≈ 9–12 years.

---

## 20. Repository structure

**Monorepo: `cantle-lang/cantle`** (compiler, runtime, standard library, tools, tests, and docs in one place; atomic changes and a single release).

```
cantle/
├─ compiler/                  # Rust workspace
│  ├─ Cargo.toml
│  └─ crates/
│     ├─ cantle-lexer/        cantle-parser/       cantle-syntax/
│     ├─ cantle-hir/          cantle-types/        cantle-borrow/
│     ├─ cantle-effects/      cantle-mir/          cantle-opt/
│     ├─ cantle-const-eval/   cantle-diagnostics/  cantle-db/
│     ├─ cantle-codegen-llvm/ cantle-codegen-cranelift/ cantle-codegen-gpu/
│     ├─ cantle-interp/       cantle-cli/          cantle-lsp/
│     ├─ cantle-fmt/          cantle-lint/         cantle-doc/
│     ├─ cantle-test/         cantle-bench/        cantle-bindgen/
│     └─ cantle-abi/
├─ runtime/                   # cantle-rt (Rust, C ABI): allocator, panic, threads
├─ stdlib/                    # Cantle source code
│  ├─ core/  alloc/  std/  test/
├─ bridges/                   # bridge crates: c, cpp, py, js, rust, jvm, dotnet, wasm
├─ tools/
│  ├─ cantleup/               # toolchain manager
│  ├─ vscode-cantle/          # VS Code extension
│  ├─ tree-sitter-cantle/     # grammar (highlighting)
│  ├─ playground/             # play.cantle.dev (wasm)
│  └─ xtask/                  # build/release automation
├─ tests/
│  ├─ conformance/            # .cnt conformance tests
│  ├─ ui/                     # diagnostic (golden) tests
│  ├─ integration/            # sample projects
│  ├─ fuzz/                   # fuzz targets
│  └─ diff/                   # differential tests
├─ benchmarks/                # programs + harness + RESULTS.md
├─ examples/                  # merhaba, cli, json, sqlite-bridge, web, ...
├─ docs/
│  ├─ book/                   # The Cantle Book (en/, tr/)
│  ├─ reference/              # language reference
│  ├─ error-index/            # E0xxx explanations
│  └─ internals/              # compiler internals
├─ rfcs/                      # 0000-template.md, accepted/, rejected/
├─ decisions/                 # ADRs (architectural decision records)
├─ .github/                   # workflows/, ISSUE_TEMPLATE/, CODEOWNERS, FUNDING.yml
├─ Cargo.toml  rust-toolchain.toml  rustfmt.toml  clippy.toml
├─ README.md  ROADMAP.md  CHANGELOG.md
├─ CONTRIBUTING.md  CODE_OF_CONDUCT.md  SECURITY.md  GOVERNANCE.md  SUPPORT.md
└─ LICENSE-MIT  LICENSE-APACHE  TRADEMARK.md
```

**Separate repositories (when the time comes, under the `cantle-lang` organization):** `cantle-ui`, `cantle-ml`, `cantle-game`, `cantle-web`, `cantle-tui`, `cantle-registry` (registry server), `website` (cantle.dev), `awesome-cantle`, `examples` (large examples). They are separated because they require separate release schedules and separate maintainer teams; their compiler dependencies come from the registry as versioned packages.

**Branch and tag conventions:** `main` protected; `release/0.1`, `release/0.2` branches; tags `v0.1.0`; nightly tag `nightly`; release notes with `git-cliff`.

---

## 21. GitHub, license, governance, and release process

> This section plans what will be done **in the future**; no repository will be created or published in this round.

### 21.1 Repository setup (before 0.1, end of Phase 0)

- **Organization:** `github.com/cantle-lang`; repository: `cantle` (private before becoming public).
- **Required files:** `README.md` (vision, example in 60 seconds, installation, roadmap link, invitation to contribute), `LICENSE-MIT`, `LICENSE-APACHE`, `CONTRIBUTING.md` (build from source, tests, RFC process, commit format: Conventional Commits + DCO sign-off), `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1), `SECURITY.md` (private reporting, 90 days), `GOVERNANCE.md`, `SUPPORT.md`, `ROADMAP.md`, `CHANGELOG.md`, `TRADEMARK.md`.
- **Issue/PR templates:** bug (version, target, minimal reproduction), feature (RFC first), docs; PR checklist (tests, docs, benchmark impact, `cantle fmt --check`, DCO).
- **Labels:** `A-compiler`, `A-types`, `A-borrow`, `A-std`, `A-docs`, `A-tooling`, `A-bridge`, `A-ui`, `A-ml`; `C-bug`, `C-enhancement`, `C-perf`, `C-security`; `E-easy`, `E-medium`, `E-hard`; `T-rfc`; `P-high`; `good first issue`.
- **Discussions:** GitHub Discussions (Announcements, Ideas, Q&A, Show and Tell); Discord/Matrix in 0.2.
- **Code ownership and protections:** `CODEOWNERS`; required review on `main`, required CI, linear history, merge queue; Dependabot; release draft.
- **CI (GitHub Actions):** `fmt`, `clippy`, `test` (Linux/macOS/Windows), `ui` (diagnostic tests), `conformance`, `docs`, nightly `fuzz` (short), nightly `bench` (fixed-hardware runner), weekly `cantleup` test in a virtual machine. Cache: `sccache` + Cargo cache.
- **Release automation:** binaries with `cargo-dist` (or `release-plz`); signed (cosign), sha256, SLSA provenance; installation script; Homebrew tap, Scoop/winget, Docker image; VS Code Marketplace + Open VSX; playground and documentation deployment.
- **Security settings:** 2FA required, signed commits (optional), secret scanning, code scanning (CodeQL), private reporting via `SECURITY.md`.

### 21.2 License

**Recommendation: `MIT OR Apache-2.0` dual license** (Rust model) — for all official code, including the compiler, runtime, standard library, tools, and Cantle UI. Documentation is `CC BY 4.0`.

- **Why:** The model most familiar to the systems programming community, company-friendly, with patent protection (Apache-2.0), and compatible with C/C++/Rust/BSD libraries. GPL/AGPL are not chosen: they make adoption and bridging more difficult. MPL is not chosen: file-level copyleft creates friction in the systems community.
- **Contributions:** No CLA; **DCO** (Developer Certificate of Origin) sign-off is required; copyright assignment is not requested. This lets contributors retain their copyright and makes it difficult to change the project's license (providing confidence).
- **Trademark:** The code license does not cover the trademark; `TRADEMARK.md` governs use of the name and logo "Cantle" (compatible use is free; permission is required for use as a product name).

### 21.3 Governance

- **0.x period:** Project owner (BDFL) + maintainer team. Decisions are recorded in ADRs in the `decisions/` folder and in the `rfcs/` archive. Participation ladder: contributor → reviewer → maintainer.
- **RFC process:** Template (`rfcs/0000-template.md`), statuses (draft → FCP (10-day final comment period) → accepted/rejected → implemented), required for language changes; small changes via issue. If there is no consensus, a vote (2/3 of maintainers).
- **After 1.0:** An independent foundation (e.g. the nonprofit "Cantle Foundation") or an existing umbrella foundation; the license does not change; governance is documented in `GOVERNANCE.md`.
- **Disputes:** Code of Conduct (CoC) and enforcement steps; private channel for security vulnerabilities.

### 21.4 Release and stability policy

- **Versioning:** SemVer. In 0.x, minor releases may contain breaking changes (announcement 6 weeks in advance, `@deprecated` for at least one release). After 1.0, breaking changes only via an **edition** (every 3 years; `edition = "2026"`, `"2029"`...).
- **Release train:** stable every 6 weeks; beta at the same cadence; nightly daily; security releases out-of-band.
- **Support:** The last two minor releases after 1.0; LTS edition for 18 months.
- **Toolchain pinning:** `cantle-toolchain.toml`; `cantleup` channels; minimum supported toolchain (similar to MSRV) policy.

---

## 22. Adoption: strategy to reach millions

The goal "the language will reach millions" is about **distribution, learning, and trust**, not just technology. However good the technical plan is, the language will not be used if nobody can get it running in the first 10 minutes. The strategy has six links:

**1. The first 10 minutes must be flawless.** `curl … | sh` → `cantle new` → `cantle run` → a working program, in < 3 minutes total. The installer checks for and explains missing prerequisites (C compiler, linker). `cantle doctor` diagnoses the environment. Target: "time to first program" < 5 minutes; measure this with external users starting with 0.1.

**2. Showcase demos (each proves one claim):**
- **Speed:** within 20% of Rust on n-body/spectral-norm; zero GC, zero unnecessary allocations with `--stats`.
- **AI:** MLP training from scratch in 50 lines; transformer inference in 100 lines; call a PyTorch model without copying through DLPack using `cantle add torch --from pypi`.
- **UI:** desktop app in 100 lines; hot reload; 10k nodes at 60 fps.
- **Web:** `cantle deploy` in a single command (or static output) — the same language on the frontend + backend.
- **Libraries:** the existing ecosystem in three lines with `cantle add numpy --from pypi` and `cantle add sqlite --from c`.
- **Game:** 2D game demo, frame budget, live code changes with `@hot`.

**3. Learning path:** "The Cantle Book" (Turkish + English), "Cantle by Example" (100 examples), interactive playground (`play.cantle.dev`), 10-minute video tour, error index. **Turkish-first content** is an advantage at the start: Turkey's developer community and universities (capstone projects, clubs, hackathons) will be the first audience; English content runs in parallel.

**4. Community:** GitHub Discussions + Discord/Matrix; monthly community meeting; "Cantle Champions" (recognition for regular contributors); `good first issue` pool; bounty program for writing bridges/templates (0.3+); annual virtual conference (CantleConf, 0.5+).

**5. Ecosystem:** Official packages (`cantle-web`, `cantle-ml`, `cantle-ui`, `cantle-game`, `cantle-tui`); "bridge of the month" (ready-made bridges for C/Python/JS libraries); template gallery (`cantle new --template ...`); "official" and "verified" badges in the registry.

**6. Enterprise:** Support contracts, training, migration consulting (0.6+); features are never locked behind a paid edition. For companies to trust it: stability policy, security audit, SBOM, long-term support (LTS).

**Measurement (health, not vanity):** weekly active users, number of `cantle new` invocations, number of external packages in the registry, monthly active contributors, time from first contribution to merge, proportion of users returning in 0.1→0.2, error message clarity score. GitHub stars are not a metric, but a showcase indicator.

**What not to do:** Market it as "the language that will kill all languages in the AI era" (it creates disappointment); cherry-pick and hide benchmarks (the community will catch it immediately); promise "everything in 1.0"; provoke JavaScript/Python communities. Honesty is this project's most important marketing tool: posts on "Where Cantle is slow and where it is incomplete" build trust.

---

## 23. Naming note

- **December 2026 check:** No programming language named "Cantle" was found. "Cantle" is an English word (the rear part of a saddle) and is also used as a surname.
- **Potential source of confusion:** **Cantle Technology Corporation** (Parrish, Florida) — a small software company doing API, AWS, SAP, web development, and consulting. It is a different business (a services company, not a language product), but both are in "software"; the risk of brand confusion is not zero.
- **Recommendations:** (1) Use the descriptor "Cantle Programming Language" in promotions; (2) make the GitHub organization `cantle-lang` (not just `cantle`); (3) use `cantle.dev` or `cantle-lang.org` as the domain (availability should be checked; if taken, `cantle-language.org`); (4) use an original logo that does not resemble their brand; (5) **before making 0.1 public**, conduct a trademark search for "Cantle" in classes 9 (software) and 42 (software services) at USPTO, EUIPO, and TÜRKPATENT; (6) if a conflict emerges, options are coexistence (low risk at hobby scale), a distinctive addition ("Cantle Language"), or **renaming** — the cheapest time to rename is before 0.1.
- **Reserve:** Get the names `cantle`/`cantle-lang` early on `crates.io`, PyPI, npm, Docker Hub, YouTube, X/Twitter, Bluesky, Mastodon; file extension `.cnt`, MIME `text/x-cantle`; language registration with GitHub Linguist in 0.2.
- **Note:** This is not legal advice; consulting a trademark attorney is recommended before commercial use.

---

## 24. Risks and mitigation plan

| # | Risk | Probability | Impact | Mitigation | Early warning |
|---|---|---|---|---|---|
| 1 | **Scope explosion** (language + UI + AI + game + bridges) | High | High | Phase gates; 0.1 scope frozen; put every new idea in the "next release" bucket; phase exit criteria | 3+ new feature requests per week for the MVP |
| 2 | **Solo/team burnout, lack of funding** | High | High | Small scope that can finish 0.1 in 8–11 months; sponsorship/grants; attract contributors; bus factor ≥ 2; "progress that can be released every week" | No visible progress for 3 consecutive months |
| 3 | **GC-free ergonomics claim does not hold** (borrow checking is still frustrating) | Medium | High | Value semantics + inferred lifetimes + `region`; 0.2 ergonomics study; if necessary, defer `inout` returns and simplify syntax | Gain over Rust < 30% in the ergonomics study |
| 4 | **Performance targets are not met** | Medium | Medium | LLVM + MIR optimizations; benchmark-driven development; update targets honestly; "where we lose" section | n-body > 1.5x Rust in 0.1 |
| 5 | **Build times grow** | Medium | Medium | `salsa` incremental, function-level parallelism, Cranelift debug; time gate in CI | Incremental build > 1 s |
| 6 | **Ecosystem cold start** | High | High | C bridge in 0.1; Python in 0.4; `cantle add --from`; official packages; templates; "don't replace Python, bridge to it" | < 20 external packages in 0.3 |
| 7 | **Competition with PyTorch/Mojo in AI** | High | Medium | Niche: deployment + DLPack bridge + shape/derivative safety; no claim of "beating PyTorch" | Python bridge delayed 3+ months in 0.4 |
| 8 | **Scale of Cantle UI and difficulty of GC-free UI** | High | High | Arena + `Id` model; 25 widgets; SDL3 + wgpu-native; separate phase/team; lessons from Slint/Dioxus; option to reduce scope | 10k nodes at 60 fps not achieved in 0.5 |
| 9 | **JS/DOM dominance on the web** | High | Medium | wasm + JS bridge; full-stack value in the same language; SSR; honest comparisons | wasm hello world > 300 KB |
| 10 | **LLVM/Cranelift dependency** | Medium | Medium | Pin versions; thin wrapper; Cranelift fallback; LLVM license Apache-2.0 with LLVM exception (compatible) | LLVM upgrade takes > 1 month |
| 11 | **Name/trademark conflict** | Low–Medium | Medium | `cantle-lang` org, original logo, trademark search, rename before 0.1 if necessary | Trademark objection |
| 12 | **Security incident** (registry, bridge, unsafe) | Medium | High | Signature, SLSA, `cantle audit`, sandboxing, Miri/sanitizer, incident response plan | Dependency CVE remains open > 7 days |
| 13 | **Community conflict / governance crisis** | Medium | Medium | CoC, clear RFC process, transparent ADRs, maintainer ladder | 2+ serious conflicts in the first 6 months |
| 14 | **Gap between "millions" expectations and reality** | High | Medium | Honest communication; health metrics; if weekly active users are < 100 six months after 0.1, a feedback round | < 100 users in the first 6 months |
| 15 | **Wrong technology choice** (Rust compiler, LLVM, Cranelift) | Low | High | Abstract backend interface; modular crates; early prototype; measure speed in 0.1 | Compiler speed < 500 lines/week in 0.1 |
| 16 | **GPU/CUDA ecosystem** | High | Medium | Vendor libraries via FFI; SPIR-V; CUDA in 0.5; no claim of "everything on every GPU" | — |
| 17 | **Bridge maintenance burden** (Python/JS/JVM versions) | High | Medium | CI matrix per bridge; community ownership; keep the number of "official" bridges limited (C, Python, JS, WASM first) | Bridge tests are red for 2 weeks |

**Stop/pivot criteria (kill criteria):** If 0.1 is not released within 15 months solo full-time (9 months for a team), cut scope (first const generics, then `@derive`, then remove `Map` from std). If the ergonomics study shows no meaningful gain over Rust, simplify the `inout`/`region` design. If UI does not achieve 60 fps in 0.5, reduce the number of widgets and activate the CPU rasterizer fallback instead of GPU. These criteria are not failures, but **brakes that keep the project alive**.

---

## 25. Open questions you need to decide

| # | Decision | Options | Recommendation | When |
|---|---|---|---|---|
| 1 | Compiler language | Rust / C++ / Zig / Swift | **Rust** | Phase 0 |
| 2 | Syntax style | Braced `{}` / indentation-based | **Braced** | Phase 0 |
| 3 | `inout` call marker | `&x` / `inout x` | **`&x`** | Phase 0 |
| 4 | Memory model | GC-free (recommended) / GC / hybrid | **GC-free** (decided) | — |
| 5 | License | MIT+Apache / MPL / GPL | **MIT OR Apache-2.0** | Phase 0, before going public |
| 6 | Name | Cantle / alternative | **Cantle** (after trademark search) | Phase 0 |
| 7 | Initial platforms | 3 OSes / Linux first | **3 OSes** (development on Linux) | Phase 0 |
| 8 | Package registry | Own server / git only | **0.1: git+path; 0.2: own registry** | 0.2 |
| 9 | Effect names and scope | `async`, `grad`, `io` | **`async` (0.3), `grad` (0.4), `io` (evaluate in 0.5)** | 0.2 |
| 10 | Self-hosting | Early / 1.x | **Experimental in 1.x** | 1.0 |
| 11 | UI repository | Monorepo / separate | **Separate repository (0.5)** | 0.4 |
| 12 | Community language | EN only / EN+TR | **EN primary, TR parallel** | Phase 0 |
| 13 | Library-level cycle collector (`Gc<T>`) | Never / community package in 1.x | **Not in core; could be a community package in 1.x** | 1.0 |
| 14 | "Cantle UI" name | Cantle UI / separate brand | **Cantle UI** | 0.5 |
| 15 | Funding model | Sponsorship+grants / venture capital | **Sponsorship + grants + support** (license remains open) | Phase 0 |

---

## 26. Sources

Sources accessed in December 2026 for prior art and name checking:

- Mojo 1.0 and open-source announcement: heise, "Mojo becomes open source – Python-like language for CPUs and GPUs", 20 August 2026 — https://www.heise.de/en/news/Mojo-becomes-open-source-Python-like-language-for-CPUs-and-GPUs-11419784.html
- Modular, "The path to Mojo 1.0" — https://www.modular.com/blog/the-path-to-mojo-1-0
- The Register, "Modular's Mojo programming language hits 1.0 milestone", 11 August 2026 — https://www.theregister.com/ai-and-ml/2026/08/12/modulars_mojo_programming_language_hits_10_milestone/5286545
- Hylo (formerly Val) official site — https://hylo-lang.org/
- Vale official site (archive and Valen announcement) — https://vale.dev/
- Carbon Language roadmap — https://docs.carbon-lang.dev/docs/project/roadmap.html
- Carbon Language GitHub repository — https://github.com/carbon-language/carbon-lang
- Zig 0.16.0 release notes — https://ziglang.org/download/0.16.0/release-notes.html
- Roc's rewrite from Rust to Zig — https://www.developersdigest.tech/blog/roc-rust-to-zig-rewrite-feldman
- Roc 0.1.0 release — https://www.remio.ai/post/roc-0-1-0-release-arrives-after-eight-years
- Cantle Technology Corporation — https://www.cantletech.com/ and https://www.linkedin.com/company/cantletech

---

*This document is a draft: as decisions are made, they will be moved to ADRs in the `decisions/` folder, and language changes to the `rfcs/` folder. The first step is to make decisions 1–7 in Section 25 and write the "Cantle Language Reference Draft," the first RFC of Phase 0.*
