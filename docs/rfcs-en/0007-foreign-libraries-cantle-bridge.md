# RFC 0007: Foreign Libraries — Cantle Bridge

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0001 (memory model), RFC 0005 (error handling), RFC 0006 (effects), Project Plan Section 16

## Summary

Cantle aims to use libraries from other languages as if they belonged to a "single ecosystem": developers use one package manager (`cantle add`), one manifest (`Cantle.toml`), one lockfile (`Cantle.lock`), and one documentation view; underneath, a package may contain C, C++, Python, JavaScript/TypeScript, Rust, JVM, .NET, or WASM code. Each foreign package becomes a typed, safe Cantle API through a bridge layer called the **Cantle Bridge**.

This RFC defines what the bridge is, the unified package model, bridge layers for each language and their release order (C 0.1; C++ and browser JS 0.2; Python and WASM Component 0.4; Rust and Node 0.5; JVM and .NET 0.6), security boundaries, and performance costs. The essential truth: **this is not magic.** Foreign code does not become Cantle "by magic"; a typed, safe, tested wrapper is written around it, and every bridge has costs, a security boundary, and limitations.

## Motivation

A language's ecosystem is more than its libraries. AI is in Python (PyTorch, NumPy), systems and networking are in C/C++ (SQLite, OpenSSL, libcurl), the web is in JavaScript, and the enterprise world is in the JVM and .NET. Rewriting these ecosystems for a new language would take decades—that is why it is no coincidence that Mojo is investing in Python compatibility and Carbon is trying to call C++.

Cantle's thesis is clear: **"Don't replace Python; build a bridge."** But this is not a promise to "use every library for free." Foreign libraries have three costs: (1) **security**—foreign code is not safe, and a bad pointer can crash the entire process; (2) **performance**—boundary crossings, copies, the GIL, ABI conversions; (3) **cognitive/tooling overhead**—two compilers, two debuggers, two package managers. Rather than hide these costs, Cantle Bridge aims to make them visible and reduce them as much as possible.

## Guide-level explanation

### One command, one manifest, many sources

```sh
cantle add sqlite --from c
cantle add numpy --from pypi
cantle add lodash --from npm
cantle add torch --from pypi --bridge dlpack
```

```toml
[dependencies]
cantle-ml = "0.4"                                         # saf Cantle
sqlite    = { source = "c", version = "3.45", headers = "vendor/sqlite3.h" }
numpy     = { source = "pypi", version = "2.1", bridge = "auto" }
torch     = { source = "pypi", version = "2.9", bridge = "dlpack" }   # sıfır kopya tensör
lodash    = { source = "npm", version = "4.17", bridge = "napi" }
serde_json = { source = "crates.io", version = "1.0", bridge = "cbindgen" }
kafka     = { source = "jvm", version = "3.7", bridge = "jni" }
newtonsoft = { source = "nuget", version = "13.0", bridge = "nativeaot" }
bzip2     = { source = "wasm", version = "1.0", bridge = "wit" }        # kum havuzlu
```

### C bridge (0.1): the foundation of the ecosystem

```cnt
// cantle bind c --header sqlite3.h --library sqlite3
// generated declarations (simplified)
extern "c" {
    fn sqlite3_open(filename: CStr, db: *mut *mut sqlite3) -> c_int
    fn sqlite3_close(db: *mut sqlite3) -> c_int
    fn sqlite3_exec(db: *mut sqlite3, sql: CStr, cb: c_void, arg: c_void, err: *mut CStr) -> c_int
}

// safe wrapper (skeleton from the generator, body by hand)
pub struct Veritabani { ham: *mut sqlite3 }

impl Veritabani {
    pub fn ac(yol: String) -> Result<Veritabani, SqliteHata> {
        var ham: *mut sqlite3 = null
        let kod = unsafe { sqlite3_open(yol.to_cstr(), &mut ham) }
        if kod != 0 { return Err(SqliteHata(kod)) }
        Ok(Veritabani { ham })
    }
}

impl Drop for Veritabani {
    fn drop(inout self) { unsafe { sqlite3_close(self.ham) } }
}
```

### Python bridge (0.4): a critical link for AI

```cnt
use py.*

fn numpy_ortalamasi(x: List<Float>) -> Result<Float, PyError> with py {
    let np = py.import("numpy")?
    let dizi = np.call("array", [x])?
    let ortalama = dizi.attr("mean")?.call([])?
    ortalama.as_f64()
}

fn torch_egit(torch: Py<Module>, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Result<(), PyError> with py {
    // DLPack: a Cantle tensor crosses to PyTorch without a copy
    let tx = torch.call("tensor", [x.to_dlpack()])?
    let ty = torch.call("tensor", [y.to_dlpack()])?
    let kayip = torch.call("cross_entropy", [tx, ty])?
    kayip.attr("backward")?.call([])?
    Ok(())
}
```

### Calling Cantle from Python (the reverse direction)

```cnt
@export(py)
fn hizli_toplam(x: TensorView<Float32, [N]>) -> Float32 {
    var s = 0.0
    for i in 0..<N { s += x[i] }
    s
}
```

`cantle build --python` produces a Python extension (`.so`/`.pyd`) and `pyproject.toml`; a `pip install`-able wheel is built with `cantle py build`. This lets a fast kernel written in Cantle plug directly into the Python ecosystem.

## Detailed design

### 1. Principles

1. **One entry point, many sources.** `cantle add numpy --from pypi`, `cantle add sqlite --from c`, and `cantle add lodash --from npm` are all the same command; only `--from` and the bridge type differ.
2. **Bridge = wrapper + contract.** Foreign code does not become Cantle by magic; a typed, safe, tested wrapper is written around it (by hand or with a generator).
3. **The boundary is visible and `unsafe`.** Every foreign call is `unsafe` underneath; the bridge performs validation (null checks, lengths, error codes, ownership) and exposes a safe API. The trust boundary is documented for each bridge.
4. **Costs are not hidden.** Copies, the GIL, ABI conversions, runtime startup: all are documented and made visible in types/tools where possible (`with py`, `extern "js"`, `TensorView`, `DLPack`).
5. **Prefer sandboxing.** WASM components (Component Model) are the safest bridge wherever possible; native bridges (C, Python) are faster but less safe.
6. **One package model.** Every package in the registry has a `kind`: `cantle`, `c`, `cpp`, `py`, `js`, `rust`, `jvm`, `dotnet`, `wasm`. `cantle add` selects the right bridge and build steps for that kind; the result is written to `Cantle.lock` (exact version, source URL, sha256, bridge type, platform).

### 2. Bridge layers

| Source | Mechanism | Automation | Difficulty | Release |
|---|---|---|---|---|
| **C** | C ABI; `cantle bind c --header x.h` → `extern "c"` declarations + safe wrapper skeleton | High (header → signatures) | Low | **0.1** |
| **C++** | C ABI + thin `extern "C"` shim (manual or semi-automatic); compile with the system C++ compiler | Medium (no templates/ABI) | Medium | **0.2** |
| **JS (browser)** | `extern "js"` + wasm-bindgen-style glue; `web.dom` pre-generated bridge | High | Low–Medium | **0.2** |
| **WASM** | WASI + Component Model (WIT)—a wasm component from any language; embed via wasmtime C API | High (typed WIT) | Medium | **0.4** |
| **Python** | Embedded CPython (`libpython`) + PyO3-style API; zero-copy via buffer protocol / DLPack; GIL management; generate Python extensions in the reverse direction | Medium | Medium | **0.4** |
| **Rust** | No stable ABI → `extern "C"` + `cbindgen`; `staticlib` via `cargo build --release` | Medium | Medium | **0.5** |
| **JS (Node.js)** | `.node` extension via N-API (stable ABI) | Medium | Medium | **0.5** |
| **JVM** | Embed JVM via JNI Invocation API or shared library via GraalVM native-image; wrapper generation via reflection | Low–Medium | High | **0.6** |
| **.NET** | `UnmanagedCallersOnly` exports via NativeAOT or host CoreCLR via `hostfxr` | Low–Medium | High | **0.6** |
| **Other** (Lua, Ruby, PHP...) | Lua: embedded (small); Ruby: C API; PHP: C ABI | Varies | Varies | **0.6+ (community)** |

### 3. C bridge (0.1)

The C ABI is the world's only universal stable binary interface; nearly every language can target the C ABI. This is Cantle's first bridge.

- **Generated:** `extern "c"` signatures, `@repr(c)` structs, constants, enum values.
- **Written by hand:** ownership decisions, error mapping, `Drop`, validation (null, length, code).
- **Limitations:** C macros cannot be called (constants are parsed); variadic functions (`printf`-style) are limited; `setjmp/longjmp` across Cantle stack frames is forbidden; bitfields require wrappers.
- **Build:** Use the system C compiler (MSVC, clang, gcc) or vendored sources (a `cc`-like driver); MSVC Build Tools are required on Windows (the setup wizard checks).
- **Ownership:** C pointers are `unsafe`; the wrapper determines and documents who frees them (`Drop`, `close()`).
- **Security boundary:** Everything the wrapper validates is part of the safe API's contract; unvalidated C behavior remains in an `unsafe` block. `cantle audit` checks C libraries for known CVEs via OSV.

### 4. C++ bridge (0.2)

C++ has no stable ABI (name mangling, templates, exceptions, stdlib ABI). The approach:

- **Thin `extern "C"` shim:** Write a small C wrapper for each C++ library (`extern "C"` functions + opaque handles), compile it with the system C++ compiler, and call it from Cantle via the C ABI. Instantiate templates inside the shim.
- **Semi-automatic (0.4):** `libclang`-based `cantle bind cpp` generates shim skeletons for simple classes; template metaprogramming and exceptions are handled by hand.
- **Be honest:** "Most C++ libraries do not provide a C ABI; a wrapper must be written." This is a small part of Carbon's decade-long goal; Cantle **calls** C++, it does not replace it. `Drop` ↔ RAII, `Result` ↔ C++ exceptions (caught with `try/catch` in the shim).

### 5. Python bridge (0.4)

There are two directions: **calling Python from Cantle (embedded CPython)** and **calling Cantle from Python (extension generation)**.

- **GIL (Global Interpreter Lock):** Python calls acquire the GIL; `cantle-py` manages it with a safe handle (`with gil { ... }`), and releases the GIL during long-running native computations. Free-threaded Python 3.13+ builds are supported in 0.5.
- **Zero-copy:** NumPy arrays are shared without copying via the **buffer protocol**; PyTorch/JAX tensors via **DLPack**. `TensorView` and `DLPack` types are first-class in `cantle-ml`.
- **Error mapping:** Python exceptions are converted to `PyError` (type, message, traceback); they propagate with `?`.
- **Reference counting:** The `Py<T>` wrapper manages CPython reference counts with RAII; tests check for leaks.
- **Effect:** Python calls carry the `with py` effect (RFC 0006); it is a visible cost and constraint in the signature.
- **Honest costs:** The GIL limits thread scaling; ~0.1–1 µs overhead per call; conversion cost (if buffer/DLPack is not used); requiring the CPython runtime to be installed or embedded (10–30 MB) complicates distribution; debugging two runtimes; Python packages use their own resolver (`pip`)—Cantle does not unify the two package managers, but uses Python packages as they are and locks their versions.
- **`pickle` is prohibited:** The Python bridge does not recommend loading models with `pickle`; prefer `safetensors` (Project Plan Section 17.3).

### 6. JavaScript/TypeScript bridge

- **Browser (0.2):** `extern "js"` declarations; `cantle bind js` generates wasm-bindgen-style glue: strings and arrays pass through linear memory, `Promise` ↔ Cantle `async`, and `JsValue` is an opaque handle. The `web.dom`, `web.fetch`, and `web.canvas` bridges are generated from WebIDL.
- **Node.js (0.5):** `.node` extension via N-API (stable ABI); `cantle build --node`; async work uses `napi_async_work` and a threadsafe function.
- **QuickJS (0.5):** An embedding alternative for small scripting extensions that do not require Node.
- **Honest costs:** JavaScript has a GC; JS objects are not in our memory model → `JsValue` handles are released manually or by a finalizer. ~50–200 ns per call; the event loop is single-threaded (blocking calls are prohibited). TypeScript types do not exist at runtime; `cantle bind js` generates Cantle signatures from `.d.ts` files, but the types are "best effort." In the browser, every access to the DOM crosses the boundary; batch updates are needed instead of writing to the DOM one item at a time in a hot loop.

### 7. WASM Component Model (0.4): "one bridge for every language"

If a language can compile to a WASM component (Rust, C/C++, Go/TinyGo, Python `componentize-py`, JS `jco`, C#, Kotlin...), its exported **WIT** interfaces are typed, and Cantle imports them with `cantle add wasm:...`. The component runs **sandboxed** in-process (or in the browser) via the wasmtime C API.

- **Advantages:** Capability-based sandboxing (file/network access is explicitly granted), typed interface, no ABI drift, language-independent, dozens of languages through a single bridge.
- **Costs:** Copying across the boundary; runtime overhead; not every library can be compiled to WASM (threads, GIL, system calls, GPU); WASI preview 2 is maturing.
- **Strategic value:** This is the closest path to the goal of "libraries from all languages as if they were one library," but it covers only the subset that compiles to WASM. Native bridges (C, Python) remain necessary for speed and coverage.

### 8. Rust, JVM, .NET

- **Rust (0.5):** There is no stable ABI; use `#[no_mangle] pub extern "C"` + `cbindgen` headers; `cantle bind rust --crate path` builds a `staticlib` with `cargo build --release` and writes the bindings. Generics, traits, `Result`/`Option` do not cross the boundary (they are lowered to C); panics are caught at the boundary with `catch_unwind`. Rust's own type system is not carried over to Cantle.
- **JVM (0.6):** Load `libjvm` via the JNI Invocation API, create a JVM, load classes, and call methods; alternatively, build a shared library with GraalVM `native-image` and call C entry points (better startup). Wrapper generation is semi-automatic via class scanning/reflection. **Be honest:** Using a JVM library means embedding the JVM: ~100 ms+ startup, tens of MB of memory, and the garbage collector (the JVM's own GC) returns. For this reason, the JVM bridge is positioned as a "last resort."
- **.NET (0.6):** Preferred: compile the C# library with **NativeAOT** to produce a native shared library with `UnmanagedCallersOnly` entry points (no GC, fast startup). Alternative: host CoreCLR with `hostfxr`/`nethost` (heavy; brings GC and the runtime). Wrapper generation from build metadata (0.6).

### 9. Security boundary and threat model

| Issue | Why it is hard | Cantle's approach |
|---|---|---|
| **ABI** | No stable ABI outside C; C++/Rust/JVM/.NET each bring their own rules | C ABI is the only universal boundary; others use adapters (shim, cbindgen, JNI, NativeAOT, WIT) |
| **Security** | Foreign code is not safe; a bad pointer can crash the entire process | Bridge = `unsafe` boundary + validation + `Drop`; WASM sandbox; `cantle audit`; Miri and sanitizers |
| **Performance** | Boundary crossings and copy costs; GIL; event loop | Zero-copy (buffer, DLPack, `StringView`, mmap), batched calls, show boundary crossings in the type (`with py`, `extern "js"`) |
| **Threads** | GIL, JVM threads, Node event loop, .NET sync context | Each bridge documents its concurrency model; blocking is prohibited across an `async` boundary; GIL handle |
| **Error models** | Exceptions ↔ `Result` ↔ error codes ↔ `errno` | Mapping table per bridge; propagation via `?`; preserve backtraces |
| **Memory ownership** | Who allocates, who frees? | `Drop` wrappers; ownership is documented; leak tests |
| **Distribution** | Foreign runtimes (Python, JVM, .NET) increase binary size | "Native dependency" and "embedded runtime" options; WASM is preferred |
| **Tooling** | Two compilers, two debuggers, two package managers | `cantle bind` generators, `cantle bridge test` compatibility tests, per-bridge CI matrix |
| **Licensing** | Foreign licenses (e.g., GPL) may be infectious | The registry shows licenses; `cantle audit --licenses`; compatibility warnings |

**Trust boundary document:** Each bridge package reports the following in `BRIDGE.md` (or a manifest field): which operations are `unsafe`, which inputs are validated, who allocates and who frees, the threading model, error mapping, and known limitations. `cantle audit` checks that this document exists.

**Sandboxing:** WASM components run in a capability-based sandbox; native bridges such as C/C++/Python run in-process and do not provide a complete trust boundary. An application using a native bridge inherits that library's vulnerabilities; for this reason, `cantle audit`, SBOM, and signing (outside this RFC, Project Plan Section 17) work together.

### 10. Performance costs (an honest table)

| Bridge | Typical boundary crossing | Overhead | Mitigation |
|---|---|---|---|
| C | Direct C ABI call | ~1–5 ns (call + `unsafe` wrapper) | Inline the wrapper in hot loops; batch calls |
| C++ (shim) | C ABI + shim | ~1–10 ns + shim copy | Opaque handle, `StringView`, batch operations |
| Python | Embedded CPython + GIL | ~0.1–1 µs/call; zero-copy with DLPack/buffer | Write hot loops in Cantle; pass tensors via DLPack |
| JS (browser) | wasm ↔ JS glue | ~50–200 ns/call + linear-memory copy | Batch updates; `web.dom` batch API |
| Node (N-API) | `.node` extension | ~50–200 ns + async work queue | `napi_async_work`; keep the hot path in Cantle |
| WASM Component | wasmtime + WIT | Copying + runtime; ~µs range | Batched interfaces; use a native bridge if sandboxing is not needed |
| Rust (staticlib) | C ABI | ~1–5 ns | `extern "C"` wrapper; instantiate generics at the boundary |
| JVM | JNI / GraalVM | ~100 ms+ startup; tens of MB; GC | GraalVM native-image; long-running process |
| .NET | NativeAOT | Small startup; no GC (NativeAOT) | Prefer NativeAOT; `hostfxr` as a last resort |

### 11. Why "not magic"?

- **Semantic differences are lost at the boundary.** Python's dynamic types, JS's `undefined`, C++ exceptions, the JVM's GC, and Rust's `Result` do not "automatically" carry over to Cantle's type system; each requires an explicit mapping table in the bridge.
- **Automation is limited.** `cantle bind c` generates signatures but cannot make ownership decisions; `cantle bind cpp` cannot resolve templates; JVM/.NET wrappers are "best effort."
- **Runtime costs can return.** The JVM/.NET/CoreCLR bridge brings GC, the Python bridge brings the GIL, and the JS bridge brings the event loop. Cantle's "no GC" claim does not apply to an embedded foreign runtime; that is a documented cost of the bridge.
- **Two worlds, two debuggers.** Foreign-code bugs surface at the boundary between the two worlds; `cantle bridge test` and the per-bridge CI matrix reduce this burden but do not eliminate it.

### 12. Bridge roadmap

| Release | Bridge | Why then |
|---|---|---|
| 0.1 | **C** | Foundation of the ecosystem; `cantle bind c`; proves 0.1's claim that it can "use existing libraries" |
| 0.2 | C++ shim, browser JS (`extern "js"` + `web.dom`) | Web target and C++ libraries |
| 0.3 | WASI, `cbindgen` infrastructure | Server/edge; foundation for the Rust bridge |
| 0.4 | **Python** (embedding + DLPack) and **WASM Component Model** | AI phase; "one bridge for every language" |
| 0.5 | **Rust** (`cbindgen` + `staticlib`), Node N-API, QuickJS | Rust and JS ecosystems |
| 0.6 | JVM, .NET | Enterprise ecosystem (last resort, heavyweight) |

## Drawbacks

- **Maintenance burden.** Each bridge needs its own CI matrix, version compatibility, and error mapping; Python/JS/JVM versions change quickly. The number of "official" bridges is therefore kept limited (C, Python, JS, WASM first).
- **Weaker security guarantees.** Code using a native bridge inherits the foreign library's memory errors; an `unsafe` boundary enables validation but does not prevent bugs in the foreign code itself.
- **Performance claims do not hold across bridges.** Calling Python/JS in a hot loop erases Cantle's performance advantage; the right pattern is to keep "the hot path in Cantle, the cold path in the bridge."
- **Larger distributions.** Embedded Python is ~10–30 MB, and the JVM is tens of MB; these bridges undermine the goal of a single small binary.
- **Learning burden.** Users may encounter two error models, two threading models, and two package managers.
- **Legal complexity.** Foreign licenses (GPL, AGPL) may be infectious; `cantle audit --licenses` warns, but the legal decision is the user's.
- **The "one bridge for every language" promise is only partially realized in 0.4.** The WASM Component Model covers only the subset that compiles to WASM; libraries that use GPUs, threads, and system calls are excluded.

## Alternatives

1. **Leave bridge writing entirely to the community.** The core stays small, but the ecosystem starts cold; the 0.1 claim that it can "use existing libraries" is not proven. Rejected.
2. **Rely only on the C ABI.** Simple and fast, but there is no access to the Python, JS, JVM, or .NET ecosystems. A layered approach was chosen. Rejected.
3. **Automatically translate foreign code (transpile).** C++→Cantle or Python→Cantle translators are tempting, but are unreliable because of semantic differences (GC, exceptions, dynamic typing) and create a promise of "magic." Rejected.
4. **Use only the WASM sandbox.** The safest approach, but with losses in performance and coverage, and maturity issues. Positioned as the "preferred" approach alongside native bridges. Rejected on its own.
5. **Replace foreign package managers with our own.** Rewriting the `pip`/`npm`/`cargo` ecosystems is unrealistic; Cantle uses them and locks versions. Rejected.
6. **Write a wrapper by hand for every library (community).** Quality would be high, but it does not scale; the chosen balance is generators + skeletons + community contributions. Rejected.

## Migration plan

- **0.1:** C bridge (`cantle bind c`, `extern "c"`, `Drop` wrappers, system library linking), bridge type field in `Cantle.lock`, `cantle bridge test` skeleton.
- **0.2:** C++ shim, browser JS (`extern "js"`, `web.dom`), experimental `cantle bind cpp`.
- **0.3:** WASI, `cbindgen` infrastructure, per-bridge CI matrix.
- **0.4:** Python (embedding, DLPack, buffer protocol, `@export(py)`, `cantle py build`), WASM Component Model (`cantle add wasm:...`, WIT).
- **0.5:** Rust (`cantle bind rust`, `staticlib`), Node N-API, QuickJS, free-threaded Python.
- **0.6:** JVM, .NET (NativeAOT preferred), Lua/Ruby/PHP community bridges.

### Open points

- **Closed (27 December 2026):** Project Plan §16.10 was updated: the 0.3 entry now says "WASI, `cbindgen` infrastructure"; the Rust bridge is in 0.5.
- **Decision:** Browser JS bridge in 0.2 (with the web target), Node in 0.5, WASM in 0.4, Python in 0.4. This is consistent with Plan §16.10.
