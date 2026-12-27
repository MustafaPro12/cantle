# RFC 0005: Error Handling

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0004 (type system), RFC 0001 (memory model), Plan Section 5.6, 7.1, 15.2

## Summary

Cantle has no exceptions. Expected failures are returned **as values** with `Result<T, E>`; absence of a value is represented by `Option<T>`. The `?` operator shortens early returns on `Result` and `Option`; `@must_use` turns unused results into warnings; `panic` is only for programming errors (bugs). This RFC defines the rules for `?`, `@must_use`, the panic policy, error type design, a `From`-like conversion proposal, and library API principles.

## Motivation

Exceptions are hidden control flow: whether a function throws an error is not visible in its signature; `catch` blocks do not say at the type level which errors they catch; and stack unwinding costs and `finally`/`Drop` interactions are complicated. Go-style `if err != nil` is explicit but noisy, and carrying error context must be done manually.

Cantle adopts Rust's value-based model and simplifies it in two ways:

- **One operator:** `?` works on both `Result` and `Option`; error conversion is handled by a `From`-like interface (proposed for 0.2).
- **A panic is not an error:** `panic` is only for cases where "this should never happen" and is not part of library APIs.

The goal is for the error path to be **visible, typed, and cost-free**: `Result` is a zero-cost enum (the success path does no extra work), and the error path is rare, so it is laid out similarly to `#[cold]`.

## Guide-level explanation

### Everyday code with `Result` and `Option`

```cnt
use std.fs
use std.io.print

fn ilk_satir(yol: String) -> Result<String, FsError> {
    let icerik = fs.read_to_string(yol)?      // hata olursa erken döner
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

### Chaining with `?` and adding context

```cnt
fn ayarlari_yukle(yol: String) -> Result<Ayarlar, AyarlarHatasi> {
    let metin = fs.read_to_string(yol).context("ayarlar okunamadı")?
    let ayarlar = parse_ayarlar(metin)?            // ParseError -> AyarlarHatasi (From, 0.2)
    if ayarlar.port == 0 {
        return Err(AyarlarHatasi::GecersizPort)
    }
    Ok(ayarlar)
}
```

### The "not present" case with `Option`

```cnt
fn ilk_pozitif(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x > 0 { return Some(x) }
    }
    None
}

fn kullanici_adi(kullanicilar: Map<Int, String>, id: Int) -> Option<String> {
    let ad = kullanicilar.get(id)?          // None ise erken dön
    if ad.bos_mu() { None } else { Some(ad.clone()) }
}
```

### `panic` is only for bugs

```cnt
fn dilim_ortasi(xs: List<Int>) -> Int {
    if xs.len() == 0 {
        panic("dilim_ortasi boş liste ile çağrıldı: çağıranın hatası")
    }
    xs[xs.len() / 2]
}
```

### `@must_use`

```cnt
@must_use
fn dosyayi_sil(yol: String) -> Result<(), FsError> { /* ... */ }

fn main() {
    dosyayi_sil("gecici.tmp")          // W0601: sonuç kullanılmadı
    let _ = dosyayi_sil("gecici.tmp")  // bilinçli yok sayma
}
```

## Detailed design

### 1. `Option<T>` and `Result<T, E>`

They are defined in `core` as ordinary enums:

```cnt
enum Option<T> {
    Some(T),
    None,
}

enum Result<T, E> {
    Ok(T),
    Err(E),
}
```

- **Zero cost:** Pointer-containing options such as `Option<*T>` and `Option<Shared<T>>` fit in a pointer's size through niche optimization; `Result<T, E>` performs no extra allocation on the success path. Because `Result` is an enum, it is subject to `match` exhaustiveness: neither `Ok` nor `Err` can be left unhandled.
- **`Option` and `Result` are `@must_use`.** If their values are discarded, the `W0601` warning is emitted (see §5).
- **Methods:** `map`, `map_err`, `and_then`, `or_else`, `unwrap_or`, `unwrap_or_else`, `ok_or`, `ok_or_else`, `is_some`, `is_none`, `is_ok`, `is_err`, `as_ref` (`let` returns a borrow in 0.1, and the borrow cannot be stored). `unwrap()` and `expect("...")` are available, but `cantle lint` emits the `L0301` warning for them in library code.

### 2. The `?` operator

`?` is written at the end of an expression and means: *if successful, provide the value; if it fails, return early from the current function.*

**Rules:**

1. **On `Result`:** When an expression `e: Result<T, E>` is used as `e?`, the function containing it must return `Result<_, E2>`.
   - **0.1:** `E` and `E2` must be the same type. If the error types differ, convert them manually (`map_err`).
   - **0.2 (proposed):** If `E: Into<E2>` (that is, `E2: From<E>`), conversion is automatic (see §4).
   - Desugaring: `match e { Ok(v) => v, Err(hata) => return Err(donusum(hata)) }`.
2. **On `Option`:** When an expression `o: Option<T>` is used as `o?`, the function containing it must return `Option<_>`; if it is `None`, `return None`.
3. **No mixing.** Applying `?` to an `Option` in a function that returns `Result` is a compile error (`E0603`); convert it explicitly with `o.ok_or(Hata::Yok)?`. Applying `?` to a `Result` in a function that returns `Option` is also an error; convert it to `Option` with `.ok()?` (the error information is intentionally discarded).
4. **The return type must be `Result<T, E>` or `Option<T>`.** `?` cannot be used in a function that returns `()` (`E0602`).
5. **In closures:** `?` works according to the closure's return type; `?` cannot be used unless the closure returns `Result`. Therefore, to use `?` inside `map(|x| ...)`, the closure must return `Result` (use `map_result` or a loop instead of `map`).
6. **In `main`:** You can write `fn main() -> Result<(), E>`; if `E: Show`, `Err` is printed and the process exits with code 1. This allows `?` to be used directly in small CLI tools.
7. **Inside `@noalloc`:** `?` itself does not allocate; however, if creating the error value (for example, an error containing a `String`) allocates, that violates `@noalloc`. `@noalloc` functions should use allocation-free error types (a `u32` code, an enum).
8. **Evaluation order:** `?` behaves like a normal operator in left-to-right evaluation; a chain such as `f()?.g()?.h()` short-circuits from left to right.

```cnt
// in 0.1 the error types must be the same:
fn sayi_oku(s: String) -> Result<Int, ParseError> {
    let n = s.parse_int()?       // ParseError
    Ok(n)
}

// different error type: map_err in 0.1, via From in 0.2:
fn ayar_oku(s: String) -> Result<Int, AyarHatasi> {
    let n = s.parse_int().map_err(AyarHatasi::Sayi)?
    Ok(n)
}
```

### 3. `panic`

- **Definition:** `panic("message")` and `panic_show(x)` (which prints the value with `Show`) stop the program. A panic is not an error; it is meant to expose a programming mistake early and loudly, not to be caught.
- **Panic policy:**
  - **Debug build:** the panic unwinds the stack, `Drop`s in active scopes run, a backtrace (`CANTLE_BACKTRACE=1`) is printed, and the process exits with code 101.
  - **Release build (default):** `panic = "abort"`; `Drop` does not run, and the process terminates immediately. This reduces binary size and landing-pad cost. You can select `panic = "unwind"` in the manifest.
- **Panic requires no allocation:** `@noalloc` functions may panic (the message is a static string; formatting is done on the panic path).
- **No catching:** Cantle code has no panic-catching API in 0.1 (something like `catch_unwind` is used not in the language but on the Rust/C++ side of the FFI boundary). Recoverable errors are distinguished from unrecoverable ones: use `Result` for the former and `panic` for the latter.
- **Operations that may panic:** Out-of-bounds indexing (`xs[i]`; `xs.get(i)` is the safe alternative), division by zero, integer overflow (debug), `unwrap()`/`expect()` on `None`/`Err`. These are documented; `@no_panic` (0.5) will also prohibit these operations.
- **Library rule:** In public APIs, `panic` is used only for contract violations (for example, a precondition that "the list must not be empty") and is documented. Every expected failure returns `Result`.

### 4. Error types and `From`-like conversion (proposed)

**What is an error type?** Any type that implements the `Error` interface (proposed for 0.2). In 0.1, standard library errors are their own enums (`FsError`, `ParseError`, `IoError`...) and implement `Show`.

```cnt
// Draft (0.2) — the Error and From interfaces
interface Error: Show {
    fn message(self) -> String
    fn kaynak(self) -> Option<Box<any Error>> { None }   // `any` 0.2'de gelir
}

interface From<T> {
    fn from(x: T) -> Self
}
```

- **`From<T>` (proposed):** `?` converts an error automatically if one error type can be created from another using `From`. The orphan (coherence) rule applies: `impl From<ParseError> for AyarHatasi` can be written only if either `AyarHatasi` or `ParseError` is defined in this package. This prevents libraries from adding conversions to each other's error types; this restriction is intentional for bridge error types (`PyError`, `FsError`).
- **0.1 status:** The `From` and `Error` interfaces are **proposals**; in 0.1, `?` works only with the same error type. `From` conversions arrive in 0.2, and the `Error` interface arrives in 0.2 (along with `any`). The proposal in this RFC is the starting point for the RFC to be accepted in 0.2.
- **Adding context:** `Result::context(self, message: String) -> Result<T, BaglamliHata<E>>` (0.2, proposed) adds context to an error while preserving the call chain. In 0.1, wrap it manually with `map_err`.
- **Error type design:**
  - **Recoverable variants are enums:** `enum AyarlarHatasi { Yok, GecersizPort, Sayi(ParseError) }`.
  - **Opaque errors are structs:** Libraries that do not expose variants return `pub struct HttpHatasi { ... }`; the internal structure is hidden, and `Show` and `Eq` are implemented.
  - **`String` is not an error type:** The message text is the `Show` output of the error type, not the error itself. Using `Result<T, String>` triggers a `cantle lint` warning (`L0302`).
  - **Error types should implement `Eq`** (for testability) and provide a human-readable message through `Show`.
  - **Memory:** Keep error types small (the enum size affects every `Result<T, E>` return). Use `Box` for large context; use allocation-free error types in `@noalloc` paths.

### 5. `@must_use`

- **Meaning:** The compiler warns (`W0601`) if the return value of a marked function, or the value of a marked type, is discarded as an expression statement.
- **Application:** `@must_use fn ...` is applied to a function; `@must_use enum ...` / `@must_use struct ...` is applied to a type. `Result<T, E>` and `Option<T>` are defined as `@must_use` in `core`; therefore, they are expected to be consumed with `?` or `match`.
- **Suppression:** `let _ = value` documents an intentional discard; `_ = value` means the same thing. `cantle lint` does not report suppressed discards.
- **Scope:** `@must_use` is a warning, not an error; `cantle build` succeeds. You can make it act like an error in CI with `cantle lint --deny W0601`.
- **Rationale:** Ignoring a `Result` is the most common way to silently swallow an error; `@must_use` makes this visible.

### 6. Library API principles

1. **Expected failures use `Result`.** Missing file, network interruption, parse error, invalid input: all use `Result`.
2. **Programming errors use `panic`.** A precondition violation (empty collection, invalid range) may panic; but documenting it and, where possible, making it impossible through the type system (with something like `NonEmptyList<T>`) is essential.
3. **No `unwrap` in library code.** It is allowed in examples and tests; in a library, it triggers the `L0301` warning.
4. **Error types are rich but small.** Each error variant represents a condition the caller might handle differently; a single opaque variant is enough for "other error."
5. **Error messages are actionable.** Not "Invalid input," but "port cannot be 0 (must be between 1 and 65535)."
6. **`?`-friendly APIs.** Functions return a single error type; conversions are explicit with `From` (0.2) or `map_err`.
7. **No resource leaks.** Even when `Result` returns an error, `Drop` closes resources in active scopes; there is no need for `defer`/`finally`.
8. **Testability:** Error types implement `Eq`; tests can write `expect result == Err(...)`.
9. **FFI boundary:** Foreign exceptions are converted to `Result` at the bridge (Plan Section 16.9); Cantle panics do not cross the FFI boundary (the process terminates).
10. **Documentation:** The documentation for every function that returns `Result` lists the `Err` cases it returns; `cantle doc` expects this as a `# Errors` section.

### 7. Diagnostic codes

| Code | Meaning | Example message |
|---|---|---|
| `E0601` | `?` return type mismatch | "`?` cannot be used here: the function returns `()`" |
| `E0602` | The return type for `?` is not `Result`/`Option` | "`?` is used only in a function that returns `Result` or `Option`" |
| `E0603` | `?` type mismatch | "`?` on `Option` cannot be used in a function that returns `Result`; try `.ok_or(...)`" |
| `E0604` | No error type conversion (0.2) | "No `From` from `ParseError` to `AyarHatasi`; use `map_err`" |
| `W0601` | `@must_use` result discarded | "The result of `dosyayi_sil(...)` was unused; `Result` may carry an error" |
| `L0301` | `unwrap` in library code | "`unwrap()` may panic; consider `?` or `unwrap_or`" |
| `L0302` | `Result<T, String>` | "use an enum/struct instead of `String` as the error type" |

## Drawbacks

- **`Result` is visible everywhere.** Even in simple scripts, reading a file returns `Result`, and you have to write `?`/`match`. This gives up the convenience of hidden exceptions.
- **Error type proliferation.** Having each module define its own error enum makes combining different error types cumbersome with `map_err` (0.1) or `From` (0.2). There is no common `any Error` base until 0.2.
- **`From` conversions and the orphan rule.** Automatic conversions cannot be written between external error types; a wrapper is needed for bridge errors.
- **`?` is limited in closures.** To propagate errors in adapters such as `map`/`filter`, the closure must return `Result`, or you must write a loop.
- **No panic catching.** A library cannot catch a `panic` and convert it to `Result`; this places more responsibility on library authors writing reliable server code.
- **The default `panic = "abort"` in release does not run `Drop`s.** Resources (file handles) are closed by the operating system when the process terminates, but in-memory consistency is not guaranteed. This is a deliberate speed/size tradeoff.
- **Error type size affects every use of `Result`.** Large error enums inflate `Result<T, E>`; design discipline is required.

## Alternatives

1. **Exceptions (Java/Python/C++ style).** They introduce hidden control flow, untyped catching, stack-unwinding costs, and `Drop`/`finally` complexity; they conflict with `@noalloc` and real-time targets. Rejected.
2. **Go-style `error` interface + `if err != nil`.** It is explicit, but lacks the brevity of the `?` operator and type-safe error composition. `Result` + `?` was chosen. Rejected.
3. **Checked exceptions (Java `throws`).** They are visible in signatures, but have versioning, exhaustiveness, and type-conversion problems. `Result` is simpler and value-based. Rejected.
4. **Error codes (`errno` style) + return value.** Fast, but not type-safe, easy to forget, and carries no error context. Rejected.
5. **Leaving `Result` without `@must_use`.** Unused results are silently swallowed. The `@must_use` warning was chosen. Rejected.
6. **`try { ... }` blocks (like Rust `try_blocks`).** They group `?` within a scope; extra syntax burden for 0.1. Could be considered in 1.x. Rejected for now.
7. **Catching panics by default (unwind in every profile).** It improves reliability but increases binary size and cost; the balance of abort by default + debug unwind was chosen. Rejected.

## Migration plan

- **0.1:** `Option`, `Result`, `?` (same error type), `@must_use`, `panic`, debug unwind / release abort, standard error enums, no `context`, no `From`.
- **0.2:** `Error` interface (with `any Error`), `From<T>` conversions and automatic conversion by `?`, `.context(...)`, `cantle lint` error rules.
- **0.3:** `try` blocks and evaluation of `@no_panic`; `?` rules in async contexts (RFC 0006).
- **0.5:** `@no_panic`, error preconditions with `requires`/`ensures` contracts.
- **After 1.0:** A breaking change to the error model only with an edition.
