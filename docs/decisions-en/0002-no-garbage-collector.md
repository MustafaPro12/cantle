# ADR 0002: No Garbage Collector

- **Status:** Accepted (final)
- **Date:** 27 December 2026
- **Related:** RFC 0001 (memory model), RFC 0002 (parameter modes), Project Plan Sections 4, 6, 25 (decisions 4 and 13)

## Context

The areas Cantle targets — game frame budgets (16.6 ms / 8.3 ms), audio, robotic control, low-latency servers, wasm/edge, embedded systems and GPU kernels, and on-device AI inference — cannot tolerate runtime pauses or unpredictable memory peaks. A garbage collector (GC) incurs several costs: pauses (stop-the-world or a p99 tail), 1.5–3x memory overhead, write-barrier/heap-scanning costs, a large runtime, and GC safepoints in hot loops that block optimizations.

On the other hand, memory safety without a GC is possible, as Rust has demonstrated over a decade; but Rust has a cost: writing lifetimes everywhere, fighting the borrow checker, and workarounds such as `Rc<RefCell<T>>`. Hylo showed that value semantics and parameter modes can reduce this burden, but support for cyclic graphs remained weak.

Cantle's question was: can we build a safe, predictable memory model without a GC that requires less annotation than Rust?

## Decision

**Cantle has no garbage collector.** This is foundational to the language, not a feature that can be disabled later. Memory is managed using:

- **Value semantics by default:** `struct`, `enum`, `List`, `Map`, `Set`, and `String` are value types; assignment copies, with copy-on-write (CoW) making collections O(1); deterministic `Drop` runs at the end of the scope.
- **Parameter modes:** `let` (read-only borrow, default), `inout` (exclusive mutable borrow, `&x` at the call site), `sink` (transfer of ownership). Lifetimes are not written in everyday code; the compiler infers them, and an escaping borrow is a compile error.
- **`Box<T>`:** unique heap ownership for recursive types and large values.
- **`Shared<T>` / `Weak<T>`:** shared, immutable, reference-counted ownership; `Weak` breaks cycles. The atomic counter cost is explicit; if `Weak` is forgotten, leaks are possible and a lint warns about them.
- **`region` / `Arena<T>` + `Id<T>` (0.2):** bulk allocation, one-shot freeing, and support for cycles; generational handles make access to a deleted node safe by returning `Option`. Cantle's UI tree and game ECS rely on this.
- **`@noalloc`:** asks the compiler to prove that a function (and its callees) cannot allocate on the heap; a real-time guarantee for hot paths and GPU kernels.
- **`unsafe`:** raw pointers, `transmute`, FFI, and custom allocators are permitted only in a justified `unsafe` block; the safe subset contains no undefined behavior.

**Scope boundary:** A library-level cycle collector (`Gc<T>`) is not part of the core. It may be written as a community package in 1.x; the language's type system and standard library will not depend on it. “We'll add a GC later” is not a design option.

## Consequences

**Positive:**

- Zero GC pauses, predictable memory, and deterministic resource management (`Drop`, RAII).
- A small runtime: suitable for wasm, embedded systems, and GPU kernels; target of < 1 MB for static binaries and < 2 ms startup.
- Cyclic graphs are handled with two predictable tools: `Shared`/`Weak` or `region`/`Arena` + `Id`.
- Lifetimes and borrows are not written in most code; value semantics make copying cheap and safe.
- `@noalloc` proves the absence of allocation in game loops, audio, physics, and kernel loops.
- With no GC safepoints in hot loops, vectorization and register optimizations are unrestricted.

**Negative and costs:**

- Cyclic graphs require design discipline (`Weak` or arena + `Id`); if `Weak` is forgotten, a leak occurs and the compiler cannot catch it (a lint warns).
- Shared mutable state requires `Mutex<T>`/`Cell<T>`/actors; `Shared<T>` is immutable.
- Borrow checking still applies at boundaries (`inout`, `sink`, `region`, containers that store borrows) and sometimes requires code to be rewritten. In 0.1, disjoint-field borrows, `inout` returns, and capturing `inout` in closures are not supported; these are deferred to 0.3.
- The atomic counter cost of `Shared<T>` and the single-threaded nature of CoW collections are additional limitations.
- The learning curve is lower than Rust's, but higher than Java's or Python's.
- **The claim that this “reduces Rust's annotation burden” must be proven.** The ergonomics study in 0.2 (10 programs in Rust and Cantle; lines of code, borrow/lifetime annotations, first compile error, and time to fix) will measure the claim. If the gain is less than 30%, the `inout`/`region` design will be simplified (mitigation and stop criterion for Risk 3).

**Backward compatibility:** The language is not stable in 0.1; after 1.0, breaking changes to this model can only be made through an edition.

## Alternatives

- **Tracing GC (Java/Go/Dart/JS):** Pauses, memory overhead, barriers, and runtime size conflict with the goals. Rejected.
- **Optional/hybrid GC:** Splits the type system and ABI, weakening the “no GC” claim. Rejected.
- **ARC (Swift):** Hides reference counting, does not resolve cycles, and hides costs in the code. Conflicts with the principle that “costs are visible.” Rejected.
- **Adopting Rust's model unchanged:** Safe and proven; but writing lifetimes everywhere would undermine Cantle's reason for being. Rejected.
- **Region-based memory only:** Fast and simple; but impractical for long-lived shared and cyclic structures. `region` was added alongside `Shared`/`Weak`. Rejected.
- **Pony reference capabilities:** Proves data-race freedom, but complexity harmed adoption, and Pony uses a GC. Three concepts were chosen (copy, transfer, share). Rejected.
- **Vale generational references:** Remained at the research stage; the idea is used only in simplified form in the `Id<T>` handle. Rejected.
- **Unsafe C/C++ model:** Fast but not memory-safe; conflicts with the “safe by default” principle. Rejected.
