# RFC 0001: Memory Model Without a Garbage Collector

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0002 (parameter modes), ADR 0002 (decision on a GC-free memory model), Project Plan Section 6

## Summary

Cantle has no garbage collector (GC), and this is not an option that can be switched off later — it is a foundation of the language. Memory is managed through **value semantics** (the default), **copy-on-write (CoW) collections**, the **`let` / `inout` / `sink` parameter modes**, **compiler-inferred lifetimes**, **`Box<T>`**, **`Shared<T>` / `Weak<T>`**, **`Drop`**, and **`@noalloc` verification**. For cyclic graphs, 0.1 provides `Shared`/`Weak`, and 0.2 adds `region`/`Arena<T>` with generational `Id<T>` handles.

This RFC defines the model as a whole and what each of these tools buys, at what cost; the detailed rules for parameter modes are in RFC 0002.

## Motivation

In a language with a GC, the answers to "how long does this take?" and "how much space does this use?" depend on a decision made by the runtime. In the domains Cantle targets, that turns directly into a product problem:

- **In games**, the frame budget is 16.6 ms (60 fps) or 8.3 ms (120 fps); a single GC pause drops a frame.
- **In audio**, a collector pause is an audible click; **in robotics**, it is a control step that arrives late; **on a server**, it wrecks the p99 latency tail.
- **In embedded, wasm, and GPU kernels**, the runtime and metadata of a GC are a serious burden — and in some environments it does not exist at all.
- **In AI inference**, whether the peak memory footprint is predictable determines whether the model fits on the device.

Rust proved over a decade that memory safety is possible without a GC. Cantle builds on that proof but also accepts Rust's price: writing lifetimes everywhere, fighting the borrow checker, escaping into `Rc<RefCell<T>>`, and borrows that grow complicated once they meet async. Cantle's thesis is: **Rust's speed, without most of Rust's annotation burden.** It tries to do this by keeping everyday code plain — value semantics, parameter modes, and inferred lifetimes instead of borrow checking on every line — and by concentrating the checking at the boundaries (sharing, regions, FFI).

The alternative to this RFC, "we'll add a GC later", was rejected deliberately: a language built on a GC runtime cannot regain GC-freedom afterwards, because its type system, its libraries, and its ABI all take shape around it.

## Guide-level explanation

### Everything is a value

`struct`, `enum`, `List`, `Map`, `Set`, `String`, and tuples are value types: they live on the stack or inline, assignment copies, and they are destroyed deterministically at the end of the scope. For collections, the copy is O(1), because the buffer is shared through copy-on-write and a real copy is made only when one of the owners writes.

```cnt
var a = [1, 2, 3]
var b = a            // O(1): the same buffer is shared (copy-on-write)
b.push(4)            // copied here; a is still [1, 2, 3]
```

### Parameter modes: no copies, no surprises

When we hand a value to a function, we do not want to copy it. There are three modes: the default `let` is a read-only borrow, `inout` is a mutable borrow (written as `&x` at the call site), and `sink` takes ownership.

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }             // borrow: no copy
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) }  // mutates in place
fn tuket(sink b: Tampon) -> List<u8> { b.veri }           // takes ownership

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)
    let n = uzunluk(b)
    let veri = tuket(b)        // b can no longer be used
    print("{n} bayt, {veri.len()} öğe")
}
```

### Lifetimes are never written

Cantle has no lifetime parameters. The compiler infers a "borrow region" for every borrow and checks a single basic rule: **a borrow cannot outlive the value it borrows from.** Returning a value is always safe; returning a borrow is also possible, because the compiler ties the borrow to a parameter. A borrow that escapes is a compile error:

```cnt
fn yerel_referans() -> let Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // ERROR[E0310]: p will be destroyed at the end of this scope
}
```

### `Box<T>` for recursive types

A type cannot contain itself directly (that would be an infinite size); `Box<T>` provides a single heap owner and is destroyed with a single `free`.

```cnt
enum Liste {
    Bos,
    Dugum(deger: Int, sonraki: Box<Liste>),
}
```

### Shared and cyclic graphs: `Shared<T>` / `Weak<T>`

Shared, **immutable** ownership is `Shared<T>`; `clone()` increments an atomic counter. `Weak<T>` breaks the cycle: it grants no ownership, and `upgrade()` returns `Option<Shared<T>>`.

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
```

If you want to mutate shared data, use `Shared<Mutex<T>>` (multi-threaded) or `Shared<Cell<T>>` (single-threaded, 0.3).

### Bulk ownership: `region` (0.2)

Regions are the fastest and most predictable way to handle cyclic graphs. Everything lives in a single region and is deleted in one stroke when the block ends; links between nodes are made with generational `Id<T>` handles.

```cnt
struct Dugum {
    deger: Int,
    komsular: List<Id<Dugum>>,     // index + generation: safe, GC-free, cache-friendly
}

fn grafik_isle() {
    region g {
        let a = g.alloc(Dugum(deger: 1, komsular: []))
        let b = g.alloc(Dugum(deger: 2, komsular: []))
        a.komsular.push(b.id())
        b.komsular.push(a.id())    // a cycle, but it does not matter
        gez(a)
    }   // the whole graph is freed in one stroke
}
```

`region` is not part of the 0.1 scope; it arrives in 0.2. The tree structure of Cantle UI and the game ECS both rely on this model.

### Hot paths: `@noalloc`

The `@noalloc` attribute makes the compiler prove that a function (and everything it calls) cannot allocate on the heap. The game loop, audio, physics, kernel loops, and GPU kernels are subject to this rule.

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {     // borrow iteration: no allocation
        p.x += v.x * dt
        p.y += v.y * dt
    }
}
```

## Detailed design

### 1. Value types and copying

A type must have `Clone` behavior to be usable with value semantics. Details:

- **A copy is not deep, it is CoW.** `List<T>`, `Map<K, V>`, `Set<T>`, `String`, and `StringBuilder` share their buffer through a reference-counted header (non-atomic, single-threaded). A copy duplicates the header and the count; at write time the buffer is checked for "am I the only owner?", and copied if not. This keeps `a = b` cheap while guaranteeing that a later change to `a` does not affect `b`.
- **The CoW counter is not atomic.** These values are therefore single-threaded; sharing them across threads requires `Shared<T>` (immutable) or `Mutex<T>` (mutable). If the counter were atomic, every copy would pay for an atomic operation; Cantle deliberately defers that cost to `Shared<T>`.
- **Small values are inline.** `struct Nokta { x: Float, y: Float }` is 16 bytes with no pointer. The compiler can also lower `Box` values that could stay on the stack into the stack, using the escape analysis in `cantle-opt`.
- **An explicit copy is made with `clone()`**; a CoW value that is already shared triggers a write on copy. `@derive(Clone)` generates an implementation that calls the `Clone` of the member types; a type without `@derive(Clone)` is a compile error wherever a copy is required (`E0330`).
- **A move is cheaper than a copy.** A `sink` parameter, `return`, adding an element to a collection, and placing a value in a `Box` are all moves: ownership of the buffer changes hands and the counter is not touched.

### 2. Ownership, moves, and post-move state

Every value has exactly one owner: a variable, a struct field, a collection element, or a region. Access without ownership happens only through borrowing.

- When a value is passed to a `sink` parameter, returned, or passed to `Box::new`, it is **moved**; the old variable is marked "moved". Reading a moved variable is error `E0301`.
- Assigning a new value to a moved variable brings it back to life (reinitialization); in 0.1 this applies to variables declared with `var`.
- Conditional moves are checked: if a variable is moved only in one `if` branch, using it afterwards is valid only if it has been reassigned on both paths.
- Partial moves (moving only one field of a struct) are not supported in 0.1; field-level moves will be evaluated in 0.3.

### 3. Lifetime inference and borrow rules

Lifetimes are not written by the user; the `cantle-borrow` crate infers borrow regions for every function. The basic rules are:

1. **A borrow cannot outlive its source.** A borrow cannot be used after the source value has been dropped or moved.
2. **`inout` is exclusive.** While an `inout` borrow is active, no other read or write borrow of the same value may be taken; `x` cannot be used anywhere else for the duration of the `&x` call.
3. **`let` is shared.** Several `let` borrows of the same value may be active at once; no mutation happens between them.
4. **Borrows cannot be stored.** `let` and `inout` borrows cannot be stored in a variable, a struct field, a collection, or a return value; they live only for the duration of the call. To move a value out, use `sink`, a copy, or `Shared<T>`. (Exception: accessors that return a borrow of a field of an `inout` parameter will arrive in 0.3 with projection rules.)
5. **A returned borrow is tied to a parameter.** When a function returns a borrow derived from a parameter, the compiler establishes that link automatically; if there are several candidates and the link is ambiguous, the code is steered towards making the link explicit (returning the value, taking it as `sink`, and so on). Lifetime syntax is not suggested.
6. **End of scope is deterministic.** Variables are destroyed (dropped) at the end of the scope in which they are declared, in reverse order of declaration. On `return`, `?`, and `break` paths, too, it is statically known which values will be destroyed.

If the compiler struggles with inference, it **does not print lifetime syntax**; it suggests changing the shape of the code: move the value (`sink`), copy it (`clone()`), use `Shared<T>`, or move it into a `region`. This targets Rust's most complained-about "lifetime gymnastics". It is honestly acknowledged that this is not always possible; the ergonomics study in 0.2 is where this claim will be measured (Project Plan Section 18.3).

### 4. `Box<T>`

- `Box<T>` is the single owner that keeps `T` on the heap. `Box::new(x)` allocates and moves `x`; when the `Box` is destroyed, the `T` inside is destroyed first and then the memory is freed.
- Uses: recursive types (the `Liste` example), sparing large values the cost of being moved, and transferring ownership with `sink`.
- `Box<T>` gives `inout` access to its contents (`*b` or `b.deger = ...`); passing the `Box` to an `inout` parameter does not replace the container, it mutates its contents.
- `Box<T>` is `Send` (if `T: Send`) and its ownership can be transferred; `Shared<T>` is not.
- Escape analysis can lower `Box` values whose address is never taken and whose borrow does not escape onto the stack; this is an optimization and does not change observable semantics.

### 5. `Shared<T>` and `Weak<T>`

- **Immutability:** `Shared<T>` gives only `let` access. To mutate the value inside it, use `Shared<Mutex<T>>` (multi-threaded) or `Shared<Cell<T>>` (single-threaded, 0.3). This rule prevents shared data from entering a data race at the type level.
- **Counters:** The strong and weak counters are atomic; `clone()` is one atomic increment, and the last strong reference going away is one atomic decrement and, if needed, a free. The cost is a few nanoseconds and it is not hidden.
- **`new_cyclic`:** For cycles where a node needs to reach its own weak reference during construction, `Shared::new_cyclic(|zayif| ...)` is provided; the closure receives only a `Weak<T>`, so the cycle can be formed before the strong reference exists.
- **`Weak<T>`:** Grants no ownership. `upgrade()` returns `Some(Shared<T>)` if the strong reference is still alive, and `None` otherwise. A `Weak` itself has no `Drop`; discarding it is free.
- **Leaks:** If a `Weak` is forgotten, the cycle leaks; the compiler cannot catch this. This is the known price of reference counting. `cantle lint` emits a "possible cycle" warning (`L0201`): if a `Shared<T>` field forms a cycle with the same type (directly or indirectly) that is reachable only through strong references, the warning fires.
- **Interaction with `@noalloc`:** `Shared::clone` performs no new heap allocation but does perform an atomic operation. Because `@noalloc` forbids only heap allocation, `Shared::clone` does not violate the rule; the atomic cost in a hot loop should nevertheless be deliberate, and `cantle lint` reports it with the note `L0202`, "atomic counting on a hot path". `Shared::new`, by contrast, allocates and is therefore forbidden inside `@noalloc`.

### 6. `Drop` and resource ownership

- The `Drop` interface defines the method `fn drop(inout self)`. If a type implements `Drop`, this method is called before its fields are destroyed automatically; afterwards the fields are destroyed in order.
- `Drop` is **deterministic**: a value is dropped in whichever scope it dies. Resources such as files, sockets, locks, and FFI handles are closed safely with `Drop` (RAII).
- A type that implements `Drop` cannot be copied (`Clone` cannot be derived); it can be moved. This prevents double free.
- Panicking inside `Drop::drop` is not undefined behavior, but it terminates the program (a second panic during a panic); `cantle lint` warns about it with `L0203`.
- After a move, `drop` is not called on the old variable; responsibility passes to the new owner.
- `Shared<T>` destroys `T` when the last strong reference goes away; `Weak` handles then return `None` from `upgrade()`.

### 7. `@noalloc` verification

`@noalloc` is not an effect but a constraint proved to the compiler. It means: **this function and everything it calls cannot allocate on the heap.**

Forbidden: `Box::new`, `Shared::new`, `Shared::new_cyclic`, growing `List`/`Map`/`String`/`StringBuilder` operations, string concatenation, `region` allocation (`g.alloc`), situations that require a closure box, and calling a function that is not `@noalloc`.

Allowed: `Array<T, N>` (fixed size, on the stack), `StringView`, slices, `let` borrow iteration, arithmetic, atomic operations (`Shared::clone`), panicking (a panic needs no allocation; the process terminates).

```cnt
@noalloc
fn hatali() -> List<Int> {
    let l = [1, 2, 3]        // E0421
    l
}
```

Rules:

- Generic `@noalloc` functions must be allocation-free **in all their instantiations**; if one instantiation allocates, that is a compile error.
- `@noalloc` also forbids `region` allocation (a region is heap memory after all). The function that creates the region cannot be `@noalloc`, but allocation-free code inside the region can be.
- `@noalloc` functions may panic. A no-panic guarantee arrives in 0.5 as a separate attribute (`@no_panic`).
- `cantle run --stats` reports, for every `@noalloc` function, the compile-time proof and the runtime allocation count.

### 8. `unsafe` and raw pointers

Raw pointers (`*T`, `*mut T`), `transmute`, FFI calls, and custom allocators may be used only inside an `unsafe` block. Every `unsafe` block requires a justifying comment, and the lint checks for it. The safe subset contains no undefined behavior (UB): bounds checks, lifetime checking, and the absence of double free hold; overflow checks apply in debug builds. `Cantle Miri` will arrive in 0.3 to catch UB in `unsafe` code at runtime.

### 9. Diagnostic codes (originating in this RFC)

| Code | Meaning | Example message |
|---|---|---|
| `E0301` | Use of a moved value | "`b` was moved; it cannot be used after the `tuket(b)` call" |
| `E0302` | Mutation while borrowed | "`x` is currently borrowed as `inout`; it cannot be read here" |
| `E0310` | Escaping borrow | "`p` cannot be returned as a borrow; it outlives its scope" |
| `E0311` | Borrow outliving its source | "the borrow `s` is used after `nokta` is destroyed" |
| `E0330` | Copying a type that is not `Clone` | "`Veritabani` cannot be copied; it has no `clone()`" |
| `E0421` | `@noalloc` violation | "an `@noalloc` function cannot allocate on the heap" |
| `L0201` | Possible cycle | "`Shared<T>` fields may form a cycle; consider `Weak<T>`" |
| `L0203` | Panic inside `Drop` | "`drop` may panic; the process terminates" |

### 10. Comparison with Rust, Hylo, and Swift

| Topic | Rust | Hylo (formerly Val) | Swift | Cantle |
|---|---|---|---|---|
| GC | None | None | None (ARC) | **None** |
| Default copy | Deep copy (explicit `clone`) or move | Value semantics; mutation through `inout` | Value types (struct/enum) copy; classes are references | Value semantics; O(1) copy in collections via CoW |
| Lifetime annotations | Explicit everywhere (`'a`) | None (inference) | None | **None (inference); no lifetime syntax** |
| Parameter modes | `&T`, `&mut T`, `T` (move) | `let`, `inout`, `sink`, `yielded` | `let` constant, `inout`, copy by default | **`let`, `inout`, `sink`** |
| Shared ownership | `Rc<T>`/`Arc<T>` + `RefCell`/`Mutex`; mutability inside | Weak; no cycle support | ARC; classes are references; `weak` | `Shared<T>` (immutable) + `Weak<T>`; mutation is explicit via `Mutex`/`Cell` |
| Cyclic graphs | `Rc`/`Arc` + `Weak`, or arena + index | Weak | ARC + `weak`; leaks possible | `Shared`/`Weak`; `region`/`Arena` + `Id<T>` in 0.2 |
| Deterministic destruction | Yes (`Drop`) | Yes (`deinit`) | Mostly with ARC, but hidden copies delay it | **Yes, `Drop` at end of scope** |
| Allocation checking | None (manual) | None | None | **`@noalloc` compiler proof** |
| Hidden reference counting | None | None | **Yes** (an atomic or non-atomic counter on every copy) | None; sharing is explicit with `Shared<T>` |

The essence of the difference: Swift's ARC makes reference counting **hidden**, does not solve cycles, and tucks the copy cost into the code. Rust, for its part, spreads safety onto every line. Cantle builds on Hylo's value semantics and parameter modes, adds Rust's `Weak`/arena tools on top, takes Swift's lesson about language–library coherence, and contributes its own `@noalloc` proof. This is not a research claim; it is a productized combination of known ideas.

## Drawbacks

- **Cyclic graphs require design discipline.** Forget a `Weak` and you leak; an arena + `Id` requires managing node lifetimes by hand. In a language with a GC this is invisible.
- **Shared mutable state is a chore.** It requires `Mutex<T>`/`Cell<T>`/actors; the `Rc<RefCell<T>>` habit does not carry over directly.
- **Borrow checking still exists at the boundaries.** Code sometimes has to be rewritten at `inout`, `sink`, borrow-holding containers, and `region` boundaries. The claim of "reducing Rust's annotation burden" must be proved by the 0.2 ergonomics study; if the gain comes in below 30%, the design is simplified.
- **`Shared<T>` carries atomic cost and a memory header.** Every `clone` is an atomic operation; even in single-threaded code that price is paid.
- **The CoW counter is single-threaded.** These values cannot be shared across threads directly; an extra wrapper is needed at the `Send`/`Sync` boundary.
- **The learning curve is lower than Rust's, higher than Java's or Python's.** The value/borrow/move distinction is a conceptual burden for a beginner.
- **`@noalloc` verification increases compile time and compiler complexity.** An allocation summary is computed for every call graph; for generics, every instantiation is checked.
- **Backward compatibility:** in 0.1 the language is not stable anyway; after 1.0, changes to this model can be made only through editions.

## Alternatives

1. **Tracing garbage collector.** The Java/Go/Dart/JS model. It brings pauses, memory overhead (1.5–3x), write barriers, heap scanning, and runtime size, which conflicts with the game frame budget, audio, robotics, and wasm/GPU targets. GC safepoints can also block vectorization in hot loops. Rejected.
2. **Optional GC (hybrid model).** Splits the language's type system and ABI in two, reduces the "GC-free" claim to a marketing line, and forces every library to declare which side it is on. Rejected. (A library-level `Gc<T>` package can be written by the community in 1.x; it is not part of the core.)
3. **ARC (the Swift model).** Hides reference counting, does not solve cycles, makes the copy cost invisible, and leaves atomicity to the language's discretion. It conflicts with Cantle's principle that "cost is visible". Sharing is requested explicitly with `Shared<T>`. Rejected.
4. **Adopting Rust's model as it stands (lifetimes and borrows everywhere).** It is proven and safe, but it refutes up front the "less annotation burden" claim that is Cantle's reason to exist. Rust remains the language of our compiler; not of our users. Rejected.
5. **Region-only memory management.** It is very fast and simple, but unusable for long-lived, shared, and cyclic data structures (everything outside the UI tree). A region sits beside `Shared`/`Weak`, not in place of them. Rejected on its own.
6. **Pony's reference capabilities.** They prove data-race freedom, but the complexity of the capability system killed adoption, and Pony still uses a GC. Cantle teaches three concepts: copy, hand over, share. Rejected.
7. **Vale's generational references.** Safe and interesting, but it stayed at the research stage and never became a product. Cantle uses the idea only in the `Id<T>` handle, at the library level and in a plain form. Rejected as a full system.
8. **The unsafe C/C++ model.** It is fast but has no memory safety, which directly contradicts Cantle's "safe by default" principle. Rejected.

## Migration plan

- **0.1 (Spark):** Value semantics + CoW, `let`/`inout`/`sink`, inferred lifetimes, `Box<T>`, `Shared<T>`/`Weak<T>`, `Drop`, `@noalloc`, `unsafe` blocks. `region` and `Shared<Cell<T>>` are not included.
- **0.2:** `region`/`Arena<T>` + `Id<T>`; an ergonomics study (10 programs, compared with Rust); the `region` syntax may be revised in light of the results.
- **0.3:** `Shared<Cell<T>>`, `inout` field borrows (projections), field-level partial moves, `Cantle Miri`.
- **0.5:** A `no_std`-like embedded mode; `@no_panic`.
- **After 1.0:** Breaking changes to this model only through editions. A library-level `Gc<T>` is possible as a community package; it does not enter the core.

There is no existing code; this RFC is a design decision for a new language. The examples in Plan Section 6 match the guide-level examples of this RFC one for one.
