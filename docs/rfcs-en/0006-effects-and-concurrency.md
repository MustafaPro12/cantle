# RFC 0006: Effects and Concurrency

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0004 (type system), RFC 0005 (error handling), Project Plan Sections 7.3, 8, 9.3

## Summary

In Cantle, certain capabilities appear in a function signature as **effects**: `async` (suspendable; 0.3), `grad` (differentiable; 0.4), `io` (external-world access; to be evaluated in 0.5). Effects exist not for "purity," but to make **costs and constraints visible**. **There are no effects in 0.1**, and the language is single-threaded. In 0.3, `async` + structured concurrency + actors arrive; data-race freedom is provided by `Send`/`Sync` constraints, actor isolation, and `inout` exclusivity. `grad` arrives with the AI phase in 0.4, while `io` is evaluated in 0.5.

## Motivation

If what a function "can do" is not visible in its signature, callers cannot know anything about it: whether it can suspend, whether it is differentiable, or whether it touches files. This uncertainty has a cost in three areas:

- **Concurrency:** It is impossible to schedule tasks without knowing whether a function blocks; this is where the async/sync "function coloring" problem comes from.
- **AI:** `grad(f)` can only be applied to functions made up of differentiable operations; a non-differentiable operation (`print`, randomness, global mutation) must be rejected at compile time rather than silently producing an incorrect gradient.
- **Testing and security:** If file/network access is visible in the signature, a function can be tested and sandboxed.

Cantle's answer is to put effects in signatures: `with async`, `with grad`, `with io`. Effects are **inferred and written down**: a function that calls an `async` function is also `async`; you do not have to write this by hand, the tool shows it in the signature; it must be written explicitly in public APIs. `@noalloc` is not an effect, but an **attribute**: effects describe "what you can do," while attributes describe "what you prove you cannot do."

### Why are there no effects in 0.1?

This sequencing is deliberate:

1. **The effect system is the most expensive and most debated part of the type system.** Effect inference interacts with generics, closures, interfaces, and FFI; if added before the core type system (RFC 0004) and borrow checking (RFC 0001, 0002) are settled, every design change would require rewriting the effect rules.
2. **`async` requires a runtime.** The M:N scheduler, task stacks, cancellation, and channels are 0.3 work; 0.1 is a single-threaded language with a small runtime.
3. **`grad` requires tensors.** Tensors, shape types, and `cantle-ml` arrive in 0.4 (Project Plan Section 9).
4. **`io` needs to be measured first.** Propagating the `io` effect to every function may cost ergonomics; it will be evaluated in 0.5 based on lessons from `async` and bridge effects (`with py`).

In 0.1, the `with` keyword and effect names are reserved in the grammar (RFC 0003 §8), avoiding a backward-incompatible change in 0.3.

## Guide-level explanation

### Effects are visible in signatures

```cnt
fn kaydet(yol: String, veri: List<u8>) -> Result<(), FsError> with io {
    ...
}

fn egitim_kaybi<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    ...
}
```

### `async` and `await` (0.3)

```cnt
async fn veri_getir(url: String) -> Result<String, HttpHatasi> {
    let yanit = http.get(url).await?
    Ok(yanit.govde)
}

async fn main() {
    let icerik = veri_getir("https://ornek.dev").await
    print("{icerik}")
}
```

- Calling an `async fn` starts a **task** (`Task<T>`) and returns immediately; `await` waits for the result.
- Because `async` is an effect, the calling function is also `async`; you do not have to write this, `cantle` shows it in the signature (it is written explicitly in public APIs).
- A sync function cannot call an `async` function directly; starting a task requires `Task.spawn` or an `async` scope.

### Structured concurrency

```cnt
async fn uc_kaynak() -> (String, String, String) {
    let gonder = [istek("a"), istek("b"), istek("c")]
    await Task.all(gonder)             // üçü de bitince döner; biri hata verirse diğerleri iptal edilir
}

fn toplam(xs: List<Float>) -> Float {
    var s = 0.0
    par for x in xs reduce s += x      // bağımsız yinelemeler, paralel indirgeme
    s
}
```

### Actors

```cnt
actor Sayac {
    var deger: Int = 0

    fn artir() { deger += 1 }          // mesaj: hemen döner
    fn oku() -> Int { deger }          // yanıt ister
}

async fn main() {
    let s = Sayac()
    s.artir()                          // mesaj gönder
    s.artir()
    let sonuc = await s.oku()          // yanıtı bekle
    print("sayaç: {sonuc}")
}
```

### Blocking calls

```cnt
async fn dosya_isle(yol: String) -> Result<Int, FsError> {
    // the synchronous I/O call is moved to a separate thread; the scheduler is not blocked
    let boyut = block { fs.read_to_string(yol)?.len() }
    Ok(boyut)
}
```

### `grad` (0.4)

```cnt
fn kayip<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    let logits = model.forward(x)          // [B, 10]
    cross_entropy(logits, y)
}

let (k, grads) = grad(kayip)(model, xb, yb)   // ileri + geri yayılım
```

A `with grad` function contains only differentiable operations and pure control flow: `print`, files, randomness, global mutation, and `unsafe` are prohibited. An `@no_grad` block disables gradient recording.

## Detailed design

### 1. Meaning and syntax of effects

- **Syntax:** `fn name(...) -> Return with effect1, effect2 { ... }`. Effects are listed after `with`, separated by commas. Function types also carry effects: `(A) -> B with async`, `(A) -> B with grad`.
- **Set:** Empty in 0.1. `async` in 0.3. `grad`, `py` (bridge effect) in 0.4. Evaluation of `io` in 0.5.
- **Effects compose:** A function's effects are the union of the effects of the functions it calls (transitive closure). A function that calls an `async` function is `async`; one that calls a `grad` function is `grad` (if it calls differentiable operations).
- **Inference and annotation:** Effects are inferred by the compiler (`cantle-effects`). Public APIs that do not explicitly annotate effects produce a compiler warning (`W0701`); annotations are optional on private functions, and LSP inlay hints show inferred effects.
- **Effects are "constraints/costs," not "capabilities":** `async` indicates suspendability, `grad` differentiability, and `io` external-world access. Effects do not grant authority (for security, the `io` constraint in 0.5 makes sense in combination with a sandbox).
- **Distinction from `@noalloc`:** `@noalloc` is not an effect, because it is a constraint proved to the compiler, not a capability. Effects are written with `with`, attributes with `@`.
- **Effect polymorphism is limited in 0.3:** Generic function effects are inferred per instantiation; there is no explicit effect parameter (such as `with e`). Higher-order functions (`map`, `filter`) inherit the caller's effect from the concrete closure. This is the most complex part of `cantle-effects` and will be detailed in the 0.3 RFC.

### 2. `async` model (0.3)

- **Task:** Calling `async fn f(...) -> T` returns `Task<T>` and submits the task to an M:N scheduler (lightweight tasks like Go goroutines). A task may start running immediately; its result is obtained with `await`.
- **`await`:** Used only in an `async` context. Suspends the calling task until the awaited task completes; the scheduler runs other tasks. An `await` point is a cancellation checkpoint.
- **Scheduler:** M:N — M operating-system threads, N lightweight tasks. A single-threaded local executor is the default; use `--threads` or `Runtime` configuration for multiple cores. The first 0.3 release ships with a single-threaded scheduler; a multi-threaded scheduler comes in 0.3.x.
- **Blocking calls:** Synchronous I/O calls inside a `block { ... }` block are moved to a separate thread, so the scheduler does not block. `await` cannot be used inside `block`.
- **`async main`:** The entry point may be `async fn main()`; the runtime starts the scheduler and shuts down when `main` completes.
- **Coloring problem:** Because `async` is an effect, sync functions remain callable from anywhere; async is contagious, but it is **not painted by hand**—the tool shows it. This is a practical approach to Hylo's "no function coloring" goal. The cost is that async is visible in the call graph, and some optimizations (interaction with regions, RFC 0001) must be designed more carefully.
- **Memory:** Local variables of a suspended task live on the task stack; when it is cancelled, `Drop`s in active scopes run deterministically. There is no GC: there is no separate garbage-collected heap per task.

### 3. Structured concurrency

- **Scope rule:** A task cannot escape the lexical scope that started it. All tasks complete or are cancelled before the scope ends. The body of an `async fn`, an `async { ... }` block, or `Task.scope(|s| ...)` defines this scope.
- **`Task.all(starts)`:** Returns the results of all tasks as a tuple; if one fails (or is cancelled), the others are cancelled and the first error is returned. `Task.all` preserves result order.
- **`Task.race(starts)`:** Returns the result of the first task to complete and cancels the others.
- **`Task.any(starts)`:** Returns the first successful (`Ok`/`Some`) result; if all fail, it collects the errors.
- **Cancellation:** Cancellation is cooperative: it is checked at `await` points; when a task sees the cancellation flag, it runs its `Drop`s and exits with `Err(İptal)` or a special `Cancelled` result. Resources of a cancelled task are freed deterministically. A task that ignores cancellation (has no await points) blocks its scope; this is a documented limitation.
- **`par for`:** `par for x in xs reduce s += x` runs independent iterations in parallel and reduces the result. `xs` must be `Sync`, and elements must be `Send`; the reduction operation must be associative, and data-race freedom is checked by the compiler using `Send`/`Sync`. In 0.3, `par for` is supported only on `List`/`Array` and with a single `reduce`.
- **Deterministic testing (0.5):** An `@deterministic` test scheduler determines message order using a seed and makes failures reproducible (a modest version of Vale's "perfect replayability" goal).

### 4. Actors

- **Definition:** `actor Name { var field: T = ...; fn message(...) -> ... { ... } }`. An actor is a type; `Name()` creates one and returns a handle.
- **Isolation:** An actor's internal state cannot be accessed externally; only its methods are messages. This prevents the situation where "two threads mutate the same data at the same time."
- **Message ordering:** FIFO per actor; an actor processes only one message at a time (serialized). `await` cannot be used inside an actor (actor methods run synchronously); long-running work is delegated to other actors or tasks. This is a simplified version of Pony's behavioral references.
- **Sending:** A method call with no return value, `s.artir()`, sends a message and returns immediately. A method call with a return value, `await s.oku()`, waits for a response. Calling `s.oku()` without `await` is a compile error (`E0702`): calling without reading the response is meaningless.
- **`Send` requirement:** Every message and value passed to actors must be `Send`. This means either a deep value copy (moved value types), `Box<T>` (transfer of ownership), or `Shared<T>` (immutable, with an atomic counter). Raw pointers, `Mutex`, and CoW collections are not `Send`.
- **No GC:** There is no separate garbage-collected heap per actor; values owned by an actor are destroyed with the actor's scope, and shared values use `Shared<T>`. When the actor handle `s` is dropped, the actor shuts down: queued messages are processed or cancelled, and resources are freed (the shutdown scope is documented).
- **Actors and tasks:** An actor is a runtime entity; it runs on the scheduler. `actor` arrives alongside `async` in 0.3.

### 5. Why is data-race freedom guaranteed?

- **`Send`/`Sync` constraints:** Values passed between threads must be `Send`, and shared borrows must be `Sync` (RFC 0004 §9). Passing a non-`Send` value across a task boundary is a compile error (`E0703`).
- **Actor isolation:** Internal state is serialized through messages.
- **`inout` exclusivity:** There cannot be two simultaneous mutable accesses to the same value (RFC 0002).
- **`Shared<T>` is immutable:** Shared data is read-only; modifying it requires `Shared<Mutex<T>>`, and lock ordering is documented.
- **Three concepts are taught:** copy (value), transfer (`Box`/`sink`), share (`Shared`, immutable). Pony's full reference capabilities system is not adopted; provable data-race freedom is possible, but the complexity of its capability system killed adoption.

### 6. `io` effect (evaluation in 0.5)

- **Goal:** Make external-world access such as files, network, clock, and environment visible in signatures, for testability (a fake filesystem) and sandboxing (no unauthorized network access).
- **Design sketch:** `fn save(...) -> Result<(), FsError> with io`. The standard library's `fs`/`net` functions carry `with io`; a function without `with io` cannot touch the external world. The principle that the `io` effect is a **constraint**, not authority, is preserved: the effect does not grant permission to access, only makes access visible.
- **Risks:** `io` is contagious; nearly every program's `main` will have `with io`. Combined with `async`, effect sets grow (`with async, io`). That is why it will be measured in 0.5: are the benefits of `io` (testability, sandboxing) worth the ergonomics cost? If not, the approach can be changed to a library-level "capability handle" (`Io` object) only.
- **Sandboxing:** In 0.5, WASM components are already in capability-based sandboxes (RFC 0007); the `io` effect attempts to carry the same idea statically in native code.

### 7. `grad` effect (0.4)

- **Constraint:** A `with grad` function contains only differentiable operations (tensor arithmetic, `matmul`, `relu`, `softmax`, `cross_entropy`...) and pure control flow. `print`, files, randomness, global mutation, and `unsafe` are prohibited; a violation is an `E0710` error.
- **`grad(f)`:** Produces derivatives in reverse mode; `grad(grad(f))` (the Hessian) is for 0.5. Calling `grad(f)` on a function without the `grad` effect is a compile error.
- **`@derivative(of: fn)`:** A function's derivative is written by hand (for a new activation or numerical stability).
- **`@no_grad`:** Disables gradient recording in inference mode, saving memory and time.
- **Combining effects:** Can `grad` and `async` be combined in the same function? In 0.4, `grad` functions must be pure and synchronous; `async` + `grad` will be evaluated in 0.5. `@noalloc` + `grad` is compatible (tensor operations can use preallocated buffers).

### 8. Effect inference rules (summary)

| Case | Rule |
|---|---|
| Call | The caller's effect includes the callee's effect |
| Closure | A closure's effect is reflected in the caller; functions such as `map` are effect-polymorphic (depending on instantiation) |
| Interface method | An interface method declares its effect (`fn get(self) -> T with async`); an implementation may use the same or a narrower effect (only the same in 0.3) |
| Public API | Effects must be explicitly annotated; otherwise `W0701` |
| `extern` / FFI | `extern "c"` functions carry no effects; bridge wrappers explicitly declare the effect (`with py`) |
| `unsafe` | Not an effect; an `unsafe` block does not disable effects, it only permits raw operations |
| `@noalloc` | Not an effect; an `async` function may be `@noalloc` (suspension may require allocation; in 0.3, a suspending `@noalloc` function is prohibited) |

### 9. Diagnostic codes

| Code | Meaning | Example |
|---|---|---|
| `E0701` | Effect violation | "An `async` function cannot be called in a synchronous context; use `await` or `Task.spawn`" |
| `E0702` | Actor call whose response is not awaited | "`s.oku()` returns a value; write `await s.oku()`" |
| `E0703` | Non-`Send` value across a task/actor boundary | "`RcBenzeri` is not `Send`; use `Shared<T>` or a copy" |
| `E0704` | Non-`Sync` value shared in `par for` | "`xs` is not `Sync`" |
| `E0705` | `await` in a non-`async` context | "`await` is only used in an `async` function" |
| `E0706` | `await` inside `block` | "`await` cannot be used inside `block`" |
| `E0710` | `grad` violation | "`print` is not differentiable; it cannot be used in a `with grad` function" |
| `W0701` | Missing effect annotation in public API | "`fn veri_getir` must explicitly declare the `async` effect" |

## Drawbacks

- **Effects are contagious.** Every function that calls an `async` function becomes `async`; if `io` is added, nearly everything becomes `io`. This is the cost opposite to hidden control flow: annotation burden in exchange for visibility.
- **Effect polymorphism is complex.** Effect inference in higher-order functions is intertwined with type inference; some cases (generic interface methods, functions returning closures) will be limited in the first 0.3 release.
- **`async` brings a runtime.** The M:N scheduler, task stacks, and channels increase runtime size; the "hello world < 2 ms" target is preserved for programs that do not use `async`, and is slightly higher for `async` programs.
- **Cancellation is cooperative.** A task with no `await` points cannot be cancelled; scope shutdown may have to wait.
- **Actors have no `await`.** Actor methods run synchronously; long-running work requires additional design (worker actors, tasks).
- **`par for` is limited.** In 0.3, only `List`/`Array` + `reduce` are supported; general parallel reduction and work sharing are in 0.4+.
- **There is no `grad` + `async` combination in 0.4.** Scenarios such as distributed training are deferred to 1.x (Project Plan Section 9.7).
- **There is no `io` until 0.5.** Before 0.5, file/network access is not visible in signatures; testability is provided through library-level abstractions (a fake `Fs` interface).

## Alternatives

1. **No effect system at all (anything goes).** Simple, but the async coloring problem cannot be solved, `grad` safety cannot be checked at the type level, and `io` remains invisible. Rejected.
2. **A fully algebraic effect system (Koka/Effekt style, row polymorphism).** Powerful and elegant, but it would substantially increase type errors and compiler complexity, and steepen the learning curve. Overly general for the three or four concrete effects Cantle needs. Rejected (may be a research topic in 1.x).
3. **Separate async/sync syntax and manual coloring (Rust/JS style).** Proven, but the "color" creates annotation burden and splits the library ecosystem in two. Inference of the `async` effect was preferred. Rejected.
4. **Green threads (Go style, every function can suspend).** No coloring problem, but increases the cost of every call and runtime complexity, and makes FFI and `@noalloc` boundaries harder. The explicit `async` effect was chosen. Rejected.
5. **Shared memory + locks instead of actors (Java/Go style).** Familiar, but data-race risk cannot be eliminated at the language level. Actors + `Send`/`Sync` were chosen. Rejected.
6. **Pony-style full reference capabilities.** Proves data-race freedom, but capability complexity killed adoption. The three concepts (copy, transfer, share) were chosen. Rejected.
7. **Move the `io` effect into 0.1.** Attractive for testability, but adding effects before the core is settled locks in the design. Deferred to 0.5. Rejected.

## Migration plan

- **0.1:** No effects; single-threaded; `with` and effect names are reserved in the grammar.
- **0.2:** Skeleton of the `cantle-effects` crate; type data structures for effect inference; `any` and `Send`/`Sync` infrastructure. No user-visible effects.
- **0.3:** `async`/`await`, M:N scheduler (single-threaded first), structured concurrency (`Task.all/race/any`, `block`, `par for`), actors, `Send`/`Sync` checking. Interaction with `region` (borrowing a region in a suspended task is prohibited).
- **0.4:** `grad` effect, `@derivative`, `@no_grad`; `py` bridge effect (RFC 0007).
- **0.5:** Evaluation of the `io` effect (accept/reject RFC); `@deterministic` test scheduler; `async` + `grad`.
- **After 1.0:** Effect row polymorphism and distributed concurrency are research topics for 1.x.
