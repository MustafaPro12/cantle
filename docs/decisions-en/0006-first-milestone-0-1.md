# ADR 0006: First Milestone — Cantle 0.1 “Spark”

- **Status:** Accepted
- **Date:** 27 December 2026
- **Related:** Project Plan Sections 1, 19, 24, 25 (decision 6); RFCs 0001–0007

## Context

Cantle's vision is broad: a memory model without a GC, an effect system, async/actors, macros, regions, its own UI toolkit, a game engine, an AI package, a package registry, and stability in 1.0. If all of this vision is crammed into the first release, the project will remain a design “where nothing works” for years. On the other hand, a first release that is too small will not prove the language's core claims (GC-free memory, safe C bridging).

The job of 0.1 is to release the language core with a usable toolchain running on three operating systems and to test the design's riskiest assumptions with real programs. Scope is fixed by the rule “no new features”; if time runs out, scope is cut rather than extending the schedule.

## Decision

1. **The scope of 0.1 “Spark” is limited to the following list:**
   - **Syntax:** `fn`, `let`/`var`, `struct`, `enum`, exhaustive and guarded `match`, `if`/`while`/`for`, ranges, closures, string interpolation, modules, `use`, `pub`, attributes (`@derive`, `@noalloc`, `@deprecated`), `test`/`bench`/`expect`.
   - **Types:** primitives, `String`, `List`, `Map`, `Set`, `Option`, `Result`, tuples, `Array<T, N>`, function types; monomorphized generics, statically dispatched interfaces, basic const generics; `?` and `@must_use`.
   - **Memory:** value semantics + CoW; `let`/`inout`/`sink`; inferred lifetimes; `Box<T>`, `Shared<T>`/`Weak<T>`; `Drop`; `@noalloc` verification; `unsafe` blocks and raw pointers.
   - **Backend and runtime:** LLVM; x86_64 Windows, x86_64/aarch64 macOS, x86_64 Linux (glibc + musl); debug information and `--release`; allocator, panic + backtrace, startup; single-threaded.
   - **C FFI:** `extern "c"`, `cantle bind c --header`, system library linking, `Drop` wrappers.
   - **Tools:** `cantle new`, `init`, `add` (path/git dependency), `build`, `run`, `test`, `bench`, `fmt`, `lint`, `clean`, `--target`, `--json` diagnostics, shell completion; `cantleup`; diagnostics, hover, go-to-definition, basic completion, and formatting in the LSP.
   - **Standard library:** `core` + `alloc` + `std`-min: `io`, `fs` basics, `env`/`args`, `path`, `math`, `time`, `collections`, iterators, text formatting/parsing, `rand` (PCG), `json` (in 0.1.x).
   - **Documentation and quality:** Cantle Book (EN + TR), language reference, 25 examples, error index, release notes; 150+ conformance tests, 6 benchmarks, 50+ diagnostic tests, CI on three operating systems, parser fuzz smoke test, and 0 panics in a 24-hour fuzz run.
2. **Intentionally excluded from 0.1:** async/actors/effects, macros, `region` (0.2), `any` dynamic interfaces (0.2), wasm (0.2), package registry (path/git dependencies only in 0.1), debugger integration, Python/JS bridges, GPU/AI, UI, games, self-hosting, stability promise, and `no_std`/embedded.
3. **Exit criteria:** 150+ conformance tests; 6 benchmarks; n-body within 20% of Rust; `0.1.0` release; 0 panics in a 24-hour fuzz run. Showcase demos: `cantle new merhaba && cantle run`, CLI template, SQLite via `cantle bind c --header sqlite3.h`, benchmarks, “same task, three memories,” and `cantle run --stats`.
4. **Duration and effort:** Phase 0 (foundation), team 2 months / solo 3 months; Phase 1 (Spark), team 5–6 months / solo 8–11 months; effort 14–18 person-months. A solo full-time 0.1 takes about 9–11 months; part-time, about 2 years.
5. **Stop criterion:** If 0.1 is not released within 15 months solo full-time (9 months for a team), cut scope in this order: const generics first, then `@derive`, then remove `Map` from the standard library. No new features are added to the list; a scope change requires a new ADR.

## Consequences

**Positive:**

- The goal is singular and measurable: a language that runs on three operating systems, can use C libraries, and proves its memory model.
- The “no new features” rule prevents scope creep; when time runs out, scope gives way, not the schedule.
- Risky assumptions (GC-free memory ergonomics, C bridging, LLVM code generation, compiler speed) are tested with real programs in 0.1.
- Clear exit criteria make the question “when is it done?” objective.

**Negative and costs:**

- 0.1 has no async, effects, macros, package registry, or Python bridge; criticism that “you can't write anything serious in Cantle” will continue until 0.2–0.4.
- The 8–11 month schedule for a solo developer is optimistic; if it exceeds 15 months, scope cuts may reduce the language's appeal (const generics and `@derive` directly affect user experience).
- 150+ conformance tests, 24-hour fuzzing, and CI on three operating systems are significant engineering investments at an early stage.
- A small standard library (`json` is deferred to 0.1.x) forces early users to write small utilities.
- As an early release, there is no stability promise; users of 0.1 in production should be prepared for breaking changes.

## Alternatives

- **A larger first release (with async, package registry, and Python bridge):** Would show the vision sooner; but would at least double the schedule and delay testing the risky assumptions. Rejected.
- **A smaller first release (only a “hello world” compiler):** Would ship quickly; but because it would not prove the GC-free memory model and C bridge, it would defer testing the riskiest part of the design. Rejected.
- **Keep the schedule fixed and never flex the scope:** If it is not done in 15 months, the project stalls; this risk was reduced by defining the scope-cut order (const generics → `@derive` → `Map`) in advance. Rejected.
- **Complete the entire design (RFCs, 0.2+ features) before releasing 0.1:** Would lead to analysis paralysis; RFCs are written, but the design must mature with implementation feedback. Rejected.
- **Use version 0.0.1 instead of 0.1:** Would be a more explicit “early” signal; but 0.1 already carries no stability promise, and the 0.1 label fits the sequential roadmap of 0.2, 0.3, and so on. Rejected.
