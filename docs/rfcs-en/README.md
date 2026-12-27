# Cantle RFCs — English Edition

This folder holds the English editions of the Cantle language RFCs. Each RFC describes one design decision about the language itself — its syntax, type system, memory model, error handling, effects, or foreign-library bridges — and follows the process Draft → discussion → FCP (10-day final comment period) → accept/reject → implemented.

All seven RFCs below were accepted on 27 December 2026 as the 0.1 draft design. The Turkish originals are kept in [`rfcs/`](../../rfcs/) and the architecture decision records in [`decisions/`](../../decisions/); the English editions of the ADRs are in [`docs/decisions-en/`](../decisions-en/).

## Index

| No. | Title | Status | Summary |
|---|---|---|---|
| [0001](0001-memory-model.md) | Memory Model Without a Garbage Collector | Accepted (0.1 draft) | Value semantics, copy-on-write collections, `let`/`inout`/`sink` parameters, inferred lifetimes, `Box`/`Shared`/`Weak`, `Drop`, and `@noalloc` verification instead of a GC. |
| [0002](0002-parameter-modes.md) | Parameter Modes — `let`, `inout`, `sink` | Accepted (0.1 draft) | The three parameter modes: read-only borrow by default, exclusive mutable borrow with `&x` at the call site, and ownership transfer — with no copies and no lifetime syntax. |
| [0003](0003-syntax-and-grammar.md) | Syntax and Grammar | Accepted (0.1 draft) | Braced, semicolon-free, expression-oriented syntax: the newline rule, `fn` and `let`/`var`, `match`, string interpolation, keywords, naming conventions, and a short grammar sketch. |
| [0004](0004-type-system-and-generics.md) | Type System and Generics | Accepted (0.1 draft) | A static, nominal, monomorphized type system with no `null` and no exceptions: `Option`/`Result`, interfaces with static dispatch, const generics, and explicit dynamic dispatch in 0.2. |
| [0005](0005-error-handling.md) | Error Handling | Accepted (0.1 draft) | Errors as values: `Result<T, E>` and `Option<T>`, the `?` operator, `@must_use`, `panic` reserved for bugs, error-type design, and library API principles. |
| [0006](0006-effects-and-concurrency.md) | Effects and Concurrency | Accepted (0.1 draft) | Effects in the signature for visible cost and constraint: no effects in 0.1, then `async` with structured concurrency and actors in 0.3, `grad` in 0.4, and an `io` effect evaluated in 0.5. |
| [0007](0007-foreign-libraries-cantle-bridge.md) | Foreign Libraries — Cantle Bridge | Accepted (0.1 draft) | One package manager, one manifest, one lock file across C, C++, Python, JavaScript/TypeScript, Rust, JVM, .NET, and WASM, each foreign package wrapped behind a typed, safe Cantle API. |

## Template

[0000-template.md](0000-template.md) is the RFC template: the headings every proposal uses (Summary, Motivation, Guide-level explanation, Detailed design, Drawbacks, Alternatives, Migration plan) and the allowed status values.

## Related documents

- Project Plan: [`docs/plan/Cantle-Project-Plan.md`](../plan/Cantle-Project-Plan.md)
- Language Reference: [`docs/reference/Cantle-Language-Reference.md`](../reference/Cantle-Language-Reference.md)
- Architecture Decision Records: [`docs/decisions-en/`](../decisions-en/)
- Decisions on the 42 open questions: [`docs/reference/Open-Questions-Decisions.md`](../reference/Open-Questions-Decisions.md)
- Governance and process: `GOVERNANCE.md`, `CONTRIBUTING.md`
