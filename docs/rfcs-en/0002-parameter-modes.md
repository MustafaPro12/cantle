# RFC 0002: Parameter Modes — `let`, `inout`, `sink`

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0001 (memory model), Project Plan Sections 5.3 and 6.3

## Summary

In Cantle, a function parameter has one of three modes: **`let`** (the default; read-only borrow, no copy), **`inout`** (exclusive, mutable borrow; written as `&x` at the call site), and **`sink`** (transfer of ownership; the caller can no longer use the value). Modes are visible both in the function signature and at the call site; lifetimes are not written. This RFC defines the call-site syntax for the modes, borrow and exclusivity rules, loop and scope behavior, and error examples.

## Motivation

The key to value semantics is avoiding copies when passing a large value to a function. Rust solves this with `&T`, `&mut T`, and moves, but lifetime parameters must also be written for the same task. Swift handles `inout` parameters with copy-in/copy-out semantics and marks `inout` arguments with `&` at the call site; C++ references, by contrast, are completely invisible at the call site and hide intent.

Cantle adopts a simplified version of the model demonstrated by Hylo: three modes, a marker at the call site only for `inout` (`&x`), and no lifetime syntax. The goals are:

- **No copies:** `let` and `inout` do not create copies; `sink` moves ownership without incrementing a counter.
- **Visible intent:** The function signature clearly states whether the function will "change this value" or "take ownership of it."
- **No surprises:** A reader who sees `&x` at the call site knows that `x` may change during this call. `sink` has no extra marker because the compiler makes the move visible with an error message saying "`x` cannot be used after this point."
- **No data races:** `inout` exclusivity prevents two simultaneous mutable accesses to the same value at the type level; this is also the basis for the `Send`/`Sync` checks in 0.3.

## Guide-level explanation

### Three modes, three intentions

```cnt
struct Tampon { veri: List<u8> }

fn uzunluk(b: Tampon) -> Int { b.veri.len() }             // let (default): borrow
fn ekle(inout b: Tampon, bayt: u8) { b.veri.push(bayt) }  // inout: mutates
fn tuket(sink b: Tampon) -> List<u8> { b.veri }           // sink: takes ownership

fn main() {
    var b = Tampon(veri: [])
    ekle(&b, 1)                // &b: inout call marker
    let n = uzunluk(b)         // no marker: borrow
    let veri = tuket(b)        // ownership moved from b to veri
    print("{n} bayt, {veri.len()} öğe")
}
```

- **The default mode is `let`.** Writing `let` on a parameter is optional; it can be written when clarity is needed (e.g. `fn ilk_nokta(n: let List<Nokta>)`). A `let` parameter cannot be changed, stored, or allowed to escape from within the function.
- **`inout` requires `&x` at the call site.** `&x` does not mean "take the address"; it means "I am borrowing `x` exclusively for the duration of this call." `&` is used only with `inout` parameters; writing `&x` for a `let` parameter is a compile error (`E0308`).
- **`sink` requires no marker at the call site.** Writing `tuket(b)` moves `b`. The compiler marks the moved variable as "moved"; subsequent use is an `E0301` error.

### Mutating and consuming methods

The receiver (`self`) uses the same three modes: unmodified `self` is a read-only borrow by default; `inout self` mutates; `sink self` consumes.

```cnt
impl Tampon {
    fn bos_mu(self) -> Bool { self.veri.len() == 0 }          // let self
    fn temizle(inout self) { self.veri.clear() }              // requires var b: b.temizle()
    fn icine_al(sink self) -> List<u8> { self.veri }          // b.icine_al(): b is moved
}

fn main() {
    var b = Tampon(veri: [1, 2])
    b.temizle()                 // inout self: b must be var
    let v = b.icine_al()        // sink self: b can no longer be used
}
```

Note: The interface example in Project Plan Section 12.3 uses `fn gorunum(borrow self)`; this is an old spelling for `let self`, and the canonical form is **unmodified `self`**. The example will be corrected when the language reference is written (see "Open points").

### Modes in iteration

```cnt
@noalloc
fn hareket(dunya: inout World, dt: Float) {
    for (p, v) in dunya.query(inout Position, let Velocity) {
        p.x += v.x * dt        // p: inout item; v: let item
    }
}
```

`for x in xs` borrows the collection as `let` (read-only). To modify elements, write `for x in &xs`; the collection is borrowed as `inout` for the duration of the loop and cannot be structurally modified (no additions or removals).

## Detailed design

### 1. Semantics of parameter modes

| Mode | Call site | Copy | Caller’s value | Inside the function | Lifetime |
|---|---|---|---|---|---|
| `let` (default) | `f(x)` | None | Unchanged, remains usable | Read-only; its fields are borrowed too | Duration of call |
| `inout` | `f(&x)` | None | Locked for duration of call; usable afterward | Read + write | Duration of call |
| `sink` | `f(x)` | None | **Moved**; can no longer be used | Owner; can return, store, or destroy it | At the function’s discretion |

- `let` and `inout` are **borrows**: the value remains with the caller. `inout` is a real borrow (not copy-in/copy-out as in Swift): changes inside the function are made to the same memory, with no second copy written back when the call returns. For this reason, taking the address of an `inout` parameter (converting it to a raw pointer) is possible only inside `unsafe` and with a rationale.
- `sink` **transfers ownership**: the function can put the value wherever it wants (in a collection, `Box`, `Shared`, or a `region`), return it, or destroy it. The caller’s old variable is considered moved.
- **Return values:** Functions return values (`-> T`) by moving them. In 0.1, a "borrowed return" (`-> let T`) is inferred only for borrows tied to a parameter (RFC 0001 §3); `inout` returns will arrive in 0.3 with projection rules.
- **Default arguments** are not available in 0.1; `sink` and `inout` parameters are already explicit at the call site.

### 2. Call-site rules

For a call `f(a1, a2, ...)`:

1. **Arguments are evaluated left to right.** Temporaries (e.g. `f(&Nokta(x: 1.0, y: 2.0))`) live until the end of the expression; a temporary value can be passed with `&` and is safe because it lives for the duration of the call.
2. **All borrows are active for the duration of the call.** Both `f(&x, x)` and `f(x, &x)` are `E0304` errors: `x` cannot be used with both `inout` and another mode in the same call. Likewise, `f(&x, &x)` is rejected; `inout` is exclusive.
3. **`&` is only used with an `inout` parameter.** Passing `&x` to a `let` parameter (`E0308`) or passing `x` without `&` to an `inout` parameter (`E0307`) is an error.
4. **`x` must be mutable for `&x`.** A variable defined with `let x = ...` cannot be passed as `&x` (`E0303`); `var x` is required. The same rule applies to fields: `&s.field` is valid only if `s` is `var`.
5. **Method calls:** `b.temizle()` (`inout self`) requires `b` to be `var`; `b.icine_al()` (`sink self`) moves `b`. In a chained call, the intermediate value in `a.f().g()` is temporary and can be used as an `inout`/`sink` receiver.
6. **A moved value cannot be an argument.** Writing `uzunluk(b)` after `tuket(b)` is `E0301`. The same variable cannot be passed to two `sink` parameters in the same call.
7. **Operators** are ordinary function calls: `a + b` takes `let`; `a += b` takes `inout a` through compiler desugaring; `x += 1` is a compile error if `x` is `let`.

### 3. Borrow rules and exclusivity

- **There is no other access to the source while an `inout` borrow is active.** During the call, `x` cannot be read or written, passed to another function, or accessed through a field. This is the same as Rust’s "exclusive borrow" rule and prevents data races at the source.
- **Multiple `let` borrows can be valid at the same time.** `uzunluk(b) + uzunluk(b)` is fine; both are read-only.
- **Borrow forwarding in nested calls:**
  - Passing an `inout` parameter to another `inout` parameter with `&b` is a **reborrow**. As soon as the inner call returns, the outer borrow resumes; `b` is usable again.
  - Passing a `sink` parameter to a `let` parameter borrows it; passing a `sink` parameter to another `sink` parameter moves it (the old parameter can no longer be used).
  - A `let` parameter can only be passed as `let`; it cannot be passed as `&b` (`inout`) or as `sink` (`E0302`).
- **Field-based borrows (0.1 limitation):** In 0.1, borrowing disjoint fields of a struct simultaneously as `&s.x` and `&s.y` is not supported; all of `s` is considered borrowed. Disjoint field borrows will be evaluated in 0.3. This may require some 0.1 code to copy two fields into separate local variables; the cost is explicit.
- **Slices and views:** `StringView`, `TensorView`, and slices are types that contain borrows; they can be taken as `let` parameters, but cannot be stored (0.1). Returning a value that contains a `let` borrow with `sink` is `E0310` (an escaping borrow).

### 4. Loop and scope rules

- **`for x in xs`:** `xs` is borrowed as `let` for the duration of the loop. Changing `xs` in the loop body (push, remove, field assignment) is an `E0305` error. Borrowing it as `&xs` at the same time is also forbidden.
- **`for x in &xs`:** `xs` is borrowed as `inout` for the duration of the loop; `x` is an `inout` access to the item. **Structural** changes such as `xs.push(...)` are forbidden in the loop body (they would invalidate iteration); changing fields of the items is allowed.
- **`while` and `loop`:** The condition expression is reevaluated on each iteration; borrows in the condition end at the end of the condition. Conditions such as `while x < xs.len()` are fine. Using an `inout` borrow in the condition (e.g. `while xs.pop() != None`) is not supported in 0.1; `loop` + `break` is recommended.
- **A borrow cannot escape a loop:** `&x` taken in the loop body lives only for the duration of that iteration’s expression; it cannot be assigned to a variable (`let r = &x` is a compile error, `E0309`).
- **End of scope:** An `inout` borrow ends when the call returns; the moved value in `sink` is destroyed in its new owner’s scope. A variable moved with `sink` inside a loop cannot be used in the next iteration (`E0301`); it must be reassigned on each iteration.
- **`return`, `?`, `break`:** Active borrows are released on exit paths; the order in which local values are destroyed is deterministic. Changes made through an `inout` parameter are not rolled back on exit (the borrow operates on real memory).

### 5. Closures

- A closure captures surrounding variables either by `let` borrow or by `sink` (move). `inout` capture is not available in 0.1; if a closure needs to change an outer variable, move the value into the closure with `sink` or use cells such as `Cell`/`Signal` from 0.3.
- A closure capturing with `let` cannot outlive the variable it captures (`E0306`). To return the closure or store it in a collection, move the captured values with `sink`.
- In immediately called closures (e.g. `xs.map(|x| x + 1)`), the borrow lasts only for the duration of the call; this allows iterator adapters to be zero-cost.

### 6. Error examples

```cnt
fn main() {
    let x = 1
    artir(&x)                  // E0303: `x` is immutable; must be `var x`
}
fn artir(inout n: Int) { n += 1 }
```

```cnt
fn iki(inout a: Int, inout b: Int) { a += b }

fn main() {
    var x = 1
    iki(&x, &x)                // E0304: `x` cannot be passed as `inout` twice in the same call
}
```

```cnt
fn main() {
    var xs = [1, 2, 3]
    for x in xs {
        xs.push(x)             // E0305: `xs` cannot be modified during the loop
    }
}
```

```cnt
fn uzunluk(b: Tampon) -> Int { b.veri.len() }

fn main() {
    var b = Tampon(veri: [1])
    ekle(&b, 2)
    let n = uzunluk(b)
    let veri = tuket(b)
    print("{n} {veri.len()}")
    print("{b.veri.len()}")    // E0301: `b` was moved
}
```

```cnt
fn al(inout b: Tampon) {
    let r = &b               // E0309: a borrow cannot be stored in a variable
}
```

Typical diagnostic format:

```
hata[E0301]: `b` taşındı; burada kullanılamaz
  --> src/main.cnt:9:13
   |
 6 |     let veri = tuket(b)
   |                      - `b` burada `tuket`'e taşındı (sink)
   |
 9 |     print("{b.veri.len()}")
   |             ^ `b` artık geçersiz
   |
yardım: değeri kullanmaya devam etmek için `tuket(&b)` ile ödünç ver ya da `b.clone()` kullan
```

### 7. Diagnostic codes

| Code | Meaning |
|---|---|
| `E0301` | Use of a moved value |
| `E0302` | Conflicting access (read/write) while a borrow is active |
| `E0303` | `inout` argument passed to an immutable (`let`) variable |
| `E0304` | The same value borrowed twice in the same call |
| `E0305` | Collection structurally modified during a loop |
| `E0306` | Closure capturing with `let` outlives its source |
| `E0307` | Argument passed to an `inout` parameter without `&` |
| `E0308` | `&x` passed to a `let` parameter |
| `E0309` | A borrow stored in a variable |
| `E0310` | A borrow returned / escaped |

### 8. Comparison with Hylo, Swift, Rust, and C++

| Topic | Rust | Swift | C++ | Hylo | Cantle |
|---|---|---|---|---|---|
| Read-only borrow | `&T` | Default (copy) | `const T&` | `let` | `let` (default, no marker) |
| Mutable borrow | `&mut T` | `inout T`, `&x` at call site | `T&` (hidden) | `inout T`, `&x` at call site | `inout T`, `&x` at call site |
| Transfer of ownership | Move (no marker) | None (copy/ARC) | `std::move` (no marker) | `sink` | `sink` (no marker) |
| Lifetime notation | Required | None | None | None | None |
| `inout` semantics | Real borrow | Copy-in/copy-out | Real reference | Real borrow | Real borrow |
| Exclusivity | Checked by compiler | Runtime check (Swift 5) | None | Checked by compiler | Checked by compiler |
| Mutation in closures | `FnMut` | Reference capture | Reference capture | Limited | Unavailable in 0.1; `sink` or `Cell` (0.3) |

## Drawbacks

- **`&x` adds noise at the call site.** It is initially too visible for developers accustomed to C++’s hidden references, but it makes intent readable and is shorter than Rust’s `&mut` marker.
- **`sink` has no marker at the call site.** When reading `consume(b)`, it is not immediately apparent that `b` is moved; the error message on subsequent use makes up for this. The alternative (writing `move b` at the call) would be clearer but would add syntax.
- **Disjoint field borrows are unavailable in 0.1.** Code that wants to pass `&s.x` and `&s.y` together has to copy first or restructure.
- **There is no `inout` capture in closures.** Scenarios like "change external state" in UI event handlers are handled in 0.1 by moving with `sink` or in 0.3 with `Cell`/`Signal`; this can make some code more indirect.
- **The interaction between reborrowing and moving takes some learning.** Passing a `sink` parameter to another `sink` consumes it; tracking which values are still usable in chained calls takes experience.
- **The 0.1 limitations create temporary complexity.** Because projections and field borrows are deferred to 0.3, 0.1 code is sometimes more verbose; this is a deliberate "safety first, ergonomics later" ordering.

## Alternatives

1. **Write `inout x` at the call site.** Evaluated in Project Plan Section 25; `&x` was recommended because it is shorter and familiar to Rust/C/C++ users. Rejected (for now).
2. **C++-style hidden reference parameters.** Changes at the call site would be invisible; readers would have to jump between two files. Rejected.
3. **Rust-style explicit `&T` / `&mut T` + lifetime parameters.** Proven, but lifetime notation and marker noise weaken Cantle’s thesis. Rejected.
4. **Swift-style copy-in/copy-out `inout`.** Hides the cost of copying and requires runtime exclusivity checks in nested calls. Rejected.
5. **Values + moves only (no modes).** Simple, but every large value would need to be copied or returned. Rejected.
6. **Spread borrowing throughout the language (references on every assignment).** This is the source of Rust’s writing burden. Rejected.

## Migration plan

- **0.1:** Three modes, `&x` marker, receiver modes, loop/scope rules, `let`/`sink` capture in closures. No `inout` returns, disjoint field borrows, or `inout` capture in closures.
- **0.2:** Ergonomics study: write 10 programs in Rust and Cantle; measure the number of `&x` markers, initial compiler errors, and time to fix them. If the gains are insufficient, simplify the mode syntax (e.g. reevaluate the `inout` call marker).
- **0.3:** `inout` field borrows (projections), `inout` returns, shared mutation with `Cell`/`Signal` in closures.
- **After 1.0:** Breaking changes to mode syntax only with an edition.

### Open points

- **Closed (27 December 2026):** The example in Project Plan §12.3 was changed to the canonical `self` spelling. `borrow self` is accepted as an alias equivalent to `self` in 0.1 (see Language Reference T-31, S-02); it is not a separate mode.
- **Closed:** The `for x in &xs` syntax was added to Language Reference §8; it is valid alongside the ECS `query(inout ..., let ...)` form.
