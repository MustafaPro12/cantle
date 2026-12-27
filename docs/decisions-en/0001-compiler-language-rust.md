# ADR 0001: Writing the Compiler in Rust

- **Status:** Accepted
- **Date:** 27 December 2026
- **Related:** Project Plan Sections 13.1, 25 (decisions 1 and 10), Risk 15

## Context

An implementation language had to be chosen for Cantle's compiler, runtime, toolchain (CLI, LSP, formatter, linter, documentation), and standard library. The language itself does not yet exist, so writing the compiler in Cantle (self-hosting) is not initially possible. Rust, C++, Zig, Swift, OCaml, and Go were evaluated as candidates.

The decisive constraints were mature components that could save months of compiler development (an incremental query engine, lossless syntax tree, LSP framework, LLVM bindings, JIT), the compiler's own memory safety (a memory error in the compiler appears to users as a “miscompiled program”), the contributor pool, and toolchain maturity. Roc's rewrite from Rust to Zig (~300,000 lines, 487 days) was also a cautionary lesson: the problem was not the language but the architecture (monolithic, slow incrementality).

## Decision

1. **The compiler, runtime, and toolchain will be written in Rust.** The Rust workspace is divided into small, independent crates under `compiler/` (`cantle-lexer`, `cantle-parser`, `cantle-syntax`, `cantle-hir`, `cantle-types`, `cantle-borrow`, `cantle-effects`, `cantle-mir`, `cantle-opt`, `cantle-const-eval`, `cantle-diagnostics`, `cantle-db`, code-generation crates, `cantle-cli`, `cantle-lsp`, `cantle-fmt`, `cantle-lint`, `cantle-doc`, `cantle-test`, `cantle-bench`, `cantle-bindgen`, `cantle-abi`). The runtime, `cantle-rt`, is a separate Rust crate that exposes a C ABI.
2. **Backends are adopted rather than built:** LLVM (release builds and all native targets, wasm) via `inkwell`/`llvm-sys`; Cranelift (debug builds, JIT/REPL) via the `cranelift` crates directly; and a GPU backend (0.4 SPIR-V, 0.5 CUDA/HIP) as a separate crate. We will not write our own backend before 1.0.
3. **Incrementality uses `salsa`, syntax uses a `rowan`-style lossless CST, and LSP uses `tower-lsp`.** Each analysis is a query (`parse(file)`, `type_of(fn)`, `mir_of(fn)`); if the input has not changed, the result comes from the cache. IRs use **arena + index** (`la_arena` style) rather than sprinkling lifetimes throughout, avoiding a struggle with Rust's borrow checker.
4. **Parallelism is implemented at the function level with `rayon`**; output (diagnostic order, code generation, binaries) is deterministic.
5. **Self-hosting is not a 1.0 goal.** The path: from 0.1 onward, the standard library and tools are written in Cantle (dogfooding); in 1.x, “a Cantle compiler written in Cantle” (stage 1) is added experimentally; the Rust compiler (stage 0) remains the reference.

## Consequences

**Positive:**

- Mature components such as `salsa`, `rowan`, `tower-lsp`, `inkwell`, `cranelift`, `wasmtime`, `unicode-*`, and `rustc_apfloat` save months of work.
- Rust's memory safety eliminates the compiler's own classes of errors (use-after-free, data races); `cargo test`, `cargo fuzz`, `cargo bench`, `rustfmt`, and `clippy` are ready to use.
- There is a large pool of contributors capable of systems programming and familiar with Rust; this is the lowest barrier to contributing to a compiler for a new language.
- LLVM's Apache-2.0 with LLVM exception license is compatible with the project's `MIT OR Apache-2.0` license.

**Negative and costs:**

- Rust compile times are long. Mitigations: small crates, incrementality via `salsa`, a `cargo check` loop, and a time limit in CI.
- Contributors need to know Rust; someone who wants to be a “Cantle developer” must learn two languages (Cantle and compiler Rust). This continues until experimental self-hosting in 1.x.
- Maintaining dependencies and toolchains for two languages (pinning the Rust toolchain with `rust-toolchain.toml`) is a separate burden.
- As Roc's rewrite demonstrated, architectural mistakes are more costly than language choice. The compiler will therefore be query-based and modular from the start, avoiding a monolithic structure.

**Monitoring:** Early warning for Risk 15: if compiler throughput is < 500 lines/week in 0.1, the technology choice will be reviewed. If upgrading LLVM takes > 1 month, a thin wrapper and version pinning will be introduced; Cranelift is the fallback backend.

## Alternatives

- **C++:** Fast, with a strong ecosystem (LLVM is native); but it lacks memory safety, has long compile times, and has a fragmented toolchain and package management. Memory errors in the compiler directly cause miscompilation. Rejected.
- **Zig:** Simple and fast to compile; but its compiler infrastructure (equivalents of salsa, rowan, tower-lsp, inkwell) is immature, the language is still pre-1.0 (0.16), and the contributor pool is small. Rejected.
- **Swift:** Hylo's compiler is written in Swift; however, its cross-platform toolchain and server ecosystem are not as mature as Rust's. Rejected.
- **OCaml:** Excellent for writing compilers (the Haskell/OCaml tradition); but its contributor pool and systems programming ecosystem are narrower than Rust's. Rejected.
- **Go:** Simple and fast to compile; but it lacks sum types, pattern matching, powerful generics, and zero-cost abstractions, making it inadequate for compiler development. Rejected.
- **Writing it in Cantle from the start (self-hosting):** Attractive as a way to “eat our own dog food”; but the compiler cannot be written before the language exists, and bootstrapping requires a stage 0 first. Deferred to 1.x.
- **Building directly on an existing compiler framework (GCC, an LLVM front end, MLIR):** Using LLVM as a backend is already the decision; embedding the front end in another framework would constrain Cantle's control over diagnostics and syntax. Rejected.
