# RFC 0004: Type System and Generics

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0001 (memory model), RFC 0005 (error handling), Project Plan Sections 5.5, 7.1–7.2, 9.2

## Summary

Cantle's type system is static, nominal (interfaces are implemented explicitly), uniform (monomorphized), and **free of null and exceptions**. Primitive types have fixed sizes (`Int` = i64, `Float` = f64); errors are carried as values using `Option<T>` and `Result<T, E>`; interfaces use static dispatch (generics), while dynamic dispatch (`any Arayüz`) is explicitly opt-in in 0.2. Const generics make array and tensor dimensions part of the type. Type inference is limited to function bodies; signatures are written explicitly.

## Motivation

- **Eliminate null and exception-class errors.** Null references and hidden exception propagation account for a large share of production bugs. In Cantle, a value may be “absent,” but this is visible in the type as `Option<T>`; an operation may fail, but this appears in the return type as `Result<T, E>` and propagates explicitly with `?`.
- **Static dispatch for speed.** There are no virtual tables; generics are monomorphized. A call to `toplam_alan<T: Alan>(seyler: List<T>)` becomes fully inlineable code for the concrete type.
- **Shape safety for AI.** Multiplying `Tensor<Float32, [128, 784]>` by `Tensor<Float32, [784, 10]>` is checked at compile time; a malformed matrix multiplication fails during compilation, not at runtime (`E0501`).
- **Fast, incremental compilation.** Local inference plus explicit signatures means dependent functions do not need to be rechecked unless a signature changes (Project Plan Sections 7.2, 13.3).

## Guide-level explanation

### Types at a glance

| Category | Types |
|---|---|
| Numbers | `Int` (i64), `Int8/16/32/64`, `UInt8/16/32/64`, `Float` (f64), `Float32` |
| Other primitives | `Bool`, `Char` (Unicode scalar value), `()` (unit), `Never` |
| Text | `String` (UTF-8, immutable value), `StringBuilder` (mutable buffer) |
| Collections | `List<T>`, `Array<T, N>` (fixed-size, const generic), `Map<K, V>`, `Set<T>`, `(A, B)` tuple |
| Option/Result | `Option<T>`, `Result<T, E>` |
| Ownership | `Box<T>`, `Shared<T>`, `Weak<T>`, `Id<T>` (arena handle, 0.2) |
| Numeric | `Tensor<Dtype, [Boyutlar]>`, `Matrix<Dtype, M, N>` (shorthand for tensor) |
| Function | `(A, B) -> C`, `(A) -> B with async` |
| Abstract | `any Arayüz` (0.2), `impl Arayüz` parameters (0.3) |
| Escape hatch | `*T`, `*mut T` (`unsafe` only), `CStr`, `c_int`... (FFI) |

### `Option`, `Result`, and `?`

```cnt
fn ilk_satir(yol: String) -> Result<String, FsError> {
    let icerik = fs.read_to_string(yol)?      // hata olursa erken döner
    let satir = icerik.lines().next().unwrap_or("")
    Ok(satir.to_string())
}

fn ilk_pozitif(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x > 0 { return Some(x) }
    }
    None
}
```

`?` works with both `Result` and `Option`: for `Result`, it returns early on `Err`; for `Option`, on `None`. The detailed rules are in RFC 0005.

### Interfaces and static dispatch

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }        // varsayılan metot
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

### Const generics: shape is part of the type

```cnt
let x: Tensor<Float32, [128, 784]> = Tensor.zeros()
let w: Tensor<Float32, [784, 10]>  = Tensor.randn(seed: 0)
let y = x.matmul(w)                 // Tensor<Float32, [128, 10]>
// let z = x.matmul(x)              // HATA[E0501]: [128, 784] × [128, 784] uyumsuz

let dizi: Array<Int, 3> = [1, 2, 3] // sabit boyut, stack'te

fn kare_boyut<const N: Nat>(x: Float) -> Array<Float, N> { /* ... */ }
```

### Dynamic dispatch (0.2) is explicit

```cnt
fn toplam_alan_dinamik(seyler: List<any Alan>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }   // sanal çağrı: maliyet görünür
    toplam
}
```

## Detailed design

### 1. Primitive types and numeric rules

- **Sizes are fixed:** `Int` is 64 bits on every platform (i64); `Float` is 64 bits on every platform (f64); `Int32`/`Float32` are written explicitly. There are no platform-dependent `int`/`long` types.
- **Overflow checking:** In debug builds (`cantle build`, `cantle run`), integer overflow panics; in `--release`, it wraps (two's complement). This behavior is not part of the type; it is a profile setting. Code that relies on overflow behavior is not portable. Use methods such as `wrapping_add` to request wrapping explicitly.
- **There are no implicit numeric conversions.** If a `Int` is expected where you have an `Float`, write `x.to_float()` or `x as Float`; widen `Int32` to `Int` with `as Int`. Numeric literals get their type from context (`let x: Float = 1` is valid).
- **The `as` conversion** is explicit and truncating between numeric types (overflowing bits are discarded); for checked conversion, `Int.try_from(x)` returns `Option<Int>`. `as` is not used between reference types (there is no downcast; a `any` API for `downcast` will arrive in 0.2).
- **`Char`** is a Unicode scalar value (4 bytes); it is distinct from `String` (`'a'` is a character, `"a"` is text).
- **`Never`** is the type of expressions that never return (`return`, `panic`, `break`); it is compatible with every type. This is the difference between `fn main() -> ()` and `fn dur() -> Never`.
- **The unit type `()`** has one value (`()`); it is omitted for functions with no meaningful return value.

### 2. No null and no exceptions

- **There is no null.** There is no `null` keyword; places where a value may be absent use `Option<T>`. `Option<T>` is an enum defined in `core`: `Some(T)` and `None`. `T` follows ownership rules: `Option<T>` is used through moves, copies, and pattern matching.
- **There are no exceptions.** There is no `throw`/`try`/`catch`; failure is returned as a value with `Result<T, E>`. There is no hidden control flow (stack unwinding); `Drop` is sufficient for deterministic destruction.
- **`panic` is not an error; it is a bug.** `panic("...")` is only for “this should never happen” cases; libraries return `panic` instead of using `Result`. Functions that may panic can be marked with `@no_panic` (0.5).
- **The language's own error types are `core` types:** `Option<T>` and `Result<T, E>` integrate with the language syntax (`?`, `if let`); users use the same pattern matching with their own enums.

### 3. Tuples, arrays, and slices

- **Tuple `(A, B, C)`:** has no field names; access fields with `d.0`, `d.1`; destructure with `let (x, y) = d`. A two-element tuple can also be used as a pair (`(240, 140)`).
- **`Array<T, N>`:** its size is fixed in the type; it is on the stack or inline; `N` is a const generic. The type of the `[1, 2, 3]` literal is inferred from context: `Array<Int, 3>` or `List<Int>` (if both are possible, the default is `List<T>`; `@noalloc` is recommended in an `Array` context).
- **Slice `[]T`:** is a borrowed view; it is obtained from `List<T>` with `xs.dilim(1..<3)` and is subject to borrowing rules (RFC 0001 §3); it cannot be stored in 0.1.
- **`StringView`:** a borrowed view of `String`; enables text processing without copying.
- **`TensorView<Dtype, [Boyutlar]>`:** a zero-copy slice of tensors in 0.4 (Project Plan Section 9.2).

### 4. Interfaces

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }
}
```

- **Definition:** `interface Ad [<generics>] { [associated types] method signatures [with default bodies] }`.
- **Default method:** Methods with bodies can be overridden by implementing types. A default method can use only the interface's other methods and `self`.
- **Implementation:** `impl Arayüz for Tür { ... }`. Interfaces are nominal: there is no structural conformance (Go's implicit interfaces). An `impl` explicitly shows that a type implements an interface.
- **Coherence (orphan) rule:** An `impl` may be written in the package that owns either the type or the interface. In other words, you cannot implement another package's interface for another package's type. Extension methods will arrive in 0.2 under the same rule.
- **Constraints:** `fn f<T: Alan + Show>(x: T)`; multiple constraints are joined with `+`. Constraints preserve static dispatch; `T: Alan` cannot be called without `x.alan()`.
- **Standard constraints:** `Num`, `Ord`, `Eq`, `Hash`, `Show`, `Default`, `Clone`, `Iterable`, `Send`, `Sync`, `Drop`, `Format` are defined as interfaces in `core`/`alloc` (Project Plan Sections 7.2, 15.1).
- **Operators desugar through interfaces:** `a + b` → `Add::add(a, b)`; `a == b` → `Eq::eq(a, b)`; `for x in xs` → the `Iterable` + `Iterator` protocol (the associated `Item` type arrives in 0.3; in 0.1, `Iterator` is handled specially within the standard library, without an associated type and with a concrete `Item`).
- **Associated types (0.3):** `interface Iterator { type Item; fn next(inout self) -> Option<Item> }`.
- **Superinterfaces (to be evaluated in 0.3):** `interface Sıralı: Eq { ... }`. In 0.1, constraints must be written separately (`T: Sıralı + Eq`).
- **The `Self` type:** in 0.1, it is used only in return types and default methods; static methods are written in an `impl` block as `fn new(...) -> Self`.
- **Static methods:** `impl Tür { fn new(...) -> Tür }`; an interface can require a static method (`fn sifir() -> Self`).
- **There is no inheritance:** Interfaces do not form an inheritance hierarchy; behavior is shared through composition (a field that implements an interface).

### 5. Generics and monomorphization

- **Syntax:** `fn ad<T, U: Kısıt>(...)`, `struct Kutu<T> { deger: T }`, `enum Sonuc<T, E> { ... }`, `interface Kap<T> { ... }`, `impl<T> Kutu<T> { ... }`.
- **Monomorphization:** Separate code is generated for each concrete type (`List<Int>` and `List<String>` are separate). This provides static dispatch and zero-cost abstraction: there are no virtual tables, and method calls can be inlined.
- **Code sharing:** Instantiations that compile to the same machine code (for example, for pointer-sized types) are merged by the compiler; this reduces binary bloat.
- **`@noalloc` and generics:** **All** instantiations of a generic `@noalloc` function must be allocation-free; if one instantiation allocates, compilation fails (Project Plan Section 6.6). This ensures that `@noalloc` is visible to callers.
- **`Drop` in generic code:** `T` can be any type; whether `T` implements `Drop` does not change generic code (the `Drop` specialization problem found in Rust does not occur, because monomorphization compiles every instantiation separately).
- **Recursive generic types** that create infinite size produce error `E0506`, and `Box<T>` is recommended (for example, use `enum Liste { Dugum(Int, Liste) }` instead of `Box<Liste>`).
- **There is no Hindley–Milner.** Instead of full inference, local bidirectional checking is used: the expected type flows downward and the expression type flows upward. This keeps error messages understandable and compilation fast.
- **Specialization is not in 0.1;** separate implementations of the same generic function for a specific type may be considered in 1.x.
- **There are no higher-kinded types (HKT);** abstractions such as `Functor`/`Monad` are outside the scope of 0.1.

### 6. Const generics

- **Definition:** A type parameter in the form `const N: Nat`; `Nat` is a non-negative integer. `const M: Nat, const K: Nat, const N: Nat` (Project Plan Section 9.5 GPU example).
- **Usage:** `Array<T, N>`, `Tensor<Float32, [M, K]>`, `Matrix<Float32, 4, 4>`.
- **Evaluation:** Const arguments are evaluated at compile time by `cantle-const-eval`; constant expressions such as addition/multiplication (`Array<T, {N * 2}>`) are supported (curly braces delimit a const argument expression; basic arithmetic is sufficient in 0.1).
- **Shape checking:** Operations such as `matmul` are checked by the rule `[M, K] × [K, N] -> [M, N]`; a mismatch is `E0501` and shows where the two dimensions conflict.
- **Limits:** In 0.1, const generics accept only integer and bool values; general const evaluation at the array/type level is expanded in 0.3. `const fn` (limited in 0.1) can be used to compute constant expressions.
- **Symbolic dimensions:** `B: Nat` is used in tensors as a function generic (`Tensor<Float32, [B, 784]>`); a dynamic dimension `?` requires a runtime check.

### 7. Dynamic dispatch: `any Arayüz` (0.2)

- `any Alan` is a type-erased reference: a data pointer plus a virtual table (vtable). When a concrete type such as `Daire` is converted to `any Alan`, the vtable is attached.
- **Object safety rules:** `any Arayüz` can be used only with interfaces that have no generic methods, do not use `Self` as a return type, and have no associated types (in 0.2). Otherwise, `E0508`.
- **The cost is visible:** `any` is a virtual call; it should not be used in a hot loop. It is not a problem for `@noalloc` (there is no allocation), but `cantle lint` flags the virtual call with `L0204`.
- **Ownership:** `any Arayüz` is borrowed (the default for `let`); use `Box<any Arayüz>` or `Shared<any Arayüz>` for an owned dynamic type. `any` arrives in 0.2; 0.1 has only static dispatch.

### 8. `impl Arayüz` parameters (0.3)

The syntax `fn yazdir(x: impl Show)` is shorthand for `fn yazdir<T: Show>(x: T)`. It will arrive in 0.3; in 0.1, generic parameters are written explicitly.

### 9. `Send` and `Sync`

- **`Send`:** Ownership of the value can be transferred to another thread. Value types (`Int`, `String`, `List<T>` if `T: Send`), `Box<T>` (`T: Send`), and `Shared<T>` (`T: Send + Sync`) are `Send`. Raw pointers are not `Send`.
- **`Sync`:** The value can be borrowed with `let` from multiple threads. `Shared<T>` (`T: Sync`) is `Sync`; `Mutex<T>` (`T: Send`) is `Sync`. CoW collections are single-threaded; they are not `Sync`.
- **Automatic inference:** `Send`/`Sync` are derived automatically from member types; `unsafe impl Send for Tür` can be written only with an `unsafe` rationale.
- The concurrency model in 0.3 relies on these constraints (RFC 0006).

### 10. Limits of type inference

| Topic | Rule |
|---|---|
| Variable types | Inferred within the body (`let x = 1 + 2` → `Int`) |
| Function signatures | **Written explicitly**; return and parameter types are not inferred |
| Generic calls | Type arguments are inferred from context; if they cannot be inferred, write them explicitly (use `Vec::<Int>::new()` + a type annotation instead of `List.new()`) |
| Empty collections | `let l = []` is an error (`E0505`); context or an annotation is required (`let l: List<Int> = []`) |
| Closure parameters | Inferred from context (for example, `map(|x| ...)`); written explicitly if there is no context |
| Numeric literals | Default to `Int` / `Float`; context determines the type |
| Return type inference | None (`fn f() { 1 }` expects `()`; `1` is incompatible) |
| Forward references | None; functions are independent of declaration order, and types are not order-dependent |
| Scope of local inference | Function body; type information flows across blocks but not across module/function boundaries |

There are three reasons for local inference: (1) incremental compilation—dependents are not rechecked unless a signature changes; (2) readability—the API contract is in the signature; and (3) error messages—“expected X, found Y” is clear.

### 11. Diagnostic codes (introduced by this RFC)

| Code | Meaning | Example |
|---|---|---|
| `E0500` | Type mismatch | “expected `Float`, found `Int`; consider `x.to_float()`” |
| `E0501` | Tensor/shape mismatch | “`[128, 784] × [128, 784]` is incompatible: inner dimensions 784 ≠ 128” |
| `E0502` | Missing interface constraint | “`T: Alan` required; `T` is not implemented for `Alan`” |
| `E0503` | Orphan (coherence) violation | “`impl Alan for Daire` cannot be written in this package: neither the type nor the interface is defined here” |
| `E0504` | Missing interface method | “`impl Alan for Daire`: `alan` is not implemented” |
| `E0505` | Cannot infer type | “cannot infer the element type for `[]`; write `List<Int>`” |
| `E0506` | Infinitely sized recursive type | “`Liste` directly contains itself; use `Box<Liste>`” |
| `E0507` | Numeric literal out of range | “`300` is out of range for `u8` (0–255)” |
| `E0508` | Interface is not object-safe | “`Iterator` cannot be used as `any`: it has an associated type” |
| `W0501` | Unused type parameter | “`T` is not used anywhere” |

## Drawbacks

- **Monomorphization increases binary size and compilation time.** Generating separate code for every distinct `List<T>` in `T` can bloat binaries and increase compile times in large projects. Code sharing and limiting use with `any` mitigate this, but it is the cost of zero-cost abstraction.
- **Local inference means less annotation in some places but more required annotations in others.** Types must be written in cases such as `let l = []`; chained closures sometimes need an explicit parameter type.
- **Nominal interfaces are less flexible.** Users accustomed to Go's structural interfaces must write `impl` to make a type conform to an interface; in addition, the orphan rule prevents implementing external interfaces for external types.
- **`any` is not available in 0.1.** Until 0.2, dynamic heterogeneous collections (`List<any Alan>`) are written using enums + `match` or generics.
- **Associated types arrive in 0.3.** The iterator protocol is handled specially within the standard library in 0.1; user-defined iterators are limited until 0.3.
- **Numeric conversions are explicit.** Writing `Int`/`Float` for every conversion between `to_float()` and `as` adds noise; users accustomed to C/Java implicit widening may find this cumbersome.
- **The 0.1 limitation on const generics** (integers/bool only) defers some general-purpose compile-time computations until 0.3.

## Alternatives

1. **Go-style structural interfaces (implicit conformance).** Flexible, but hides intent and makes accidental conformance between two packages fragile. Nominal interfaces + the orphan rule were chosen. Rejected.
2. **Type erasure (Java-style generics).** Reduces binary size but adds boxing, runtime type checks, and a performance cost; it is incompatible with `@noalloc` and tensor shape safety. Rejected.
3. **Full templates (C++ style)—unconstrained, with `SFINAE`/concepts.** Extremely powerful, but error messages are poor and compilation is slow. Constrained generics (interface constraints) were preferred. Rejected.
4. **Full inference (Hindley–Milner, OCaml/Haskell style).** Requires less writing, but reduces readability, incrementality, and error-message quality. Local inference was chosen. Rejected.
5. **Null union types (`T | null`) and exceptions.** Provides some null safety, but loses the exhaustiveness and `Option<T>` convenience provided by `?`; exceptions introduce hidden control flow. Rejected.
6. **Implicit numeric conversions (C/Java style).** Shorter to write, but hides overflow and precision-loss bugs. Explicit conversions were chosen. Rejected.
7. **Gradual typing (TypeScript-style `any`).** Makes prototyping easier, but makes safety and performance uncertain. Rejected; `any Arayüz` is only for explicit type erasure.

## Migration plan

- **0.1:** Primitive types, `String`/`StringBuilder`, `List`/`Array<T,N>`/`Map`/`Set`/tuple, `Option`/`Result`, interfaces + static dispatch, monomorphized generics, basic const generics (`Array<T, N>`), type inference limits, `?`, `@must_use`. No `any`, `impl Arayüz`, or associated types.
- **0.2:** `any Arayüz` (with object safety rules), extension methods, `From`-like conversions.
- **0.3:** Associated types, `impl Arayüz` parameters, superinterfaces, expanded const evaluation.
- **0.4:** `Tensor`, `Matrix`, `TensorView` shape types and `grad` effect types.
- **After 1.0:** Specialization and advanced const generics will be considered only with an edition or a new version.
