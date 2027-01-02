# Cantle Roadmap

For the detailed plan, effort estimates and exit criteria, see the [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md) (Türkçe: [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md)).

| Phase | Version | Main output |
|---|---|---|
| 0. Foundation | — | Draft language reference, grammar, RFCs, decision log |
| 1. Spark | 0.1 | Language core, GC-free memory model, LLVM, C FFI, `cantle` CLI, narrow standard library, first LSP |
| 2. Tooling | 0.2–0.3 | `region`, dynamic interfaces, wasm, package manager and registry alpha, full LSP, debugger, REPL, C++ bridge, async/actors |
| 3. AI | 0.4 | Tensors, `grad`, `cantle-ml`, GPU (SPIR-V), Python bridge, ONNX/DLPack, WASM Component |
| 4. Cantle UI | 0.5 | Desktop UI toolkit: 47 widgets (already in the `ui/` prototype), hot reload, inspector, accessibility |
| 5. Games | 0.6 | ECS, 2D rendering, audio, asset pipeline, sample game; Cantle UI for web |
| 6. Maturity | 0.7–1.0 | Mobile, JVM/.NET bridges, 1.0 language reference, stability, security audit |

## Status (0.4.3, January 2027)
- Delivered: `cantle` CLI (`run`, `eval`, `test`, `repl`, `fmt`, `lsp`, `check`, `build`), gradual type checker with compiler-checked `@noalloc` (`E0421`), `with grad` (`E0503`) and compile-time tensor shapes (`E0501`), interpreter 2.4x–2.9x faster than 0.3.0 on call and loop benchmarks, package manager and registry, single-file web target, Cantle UI (47 widgets, native window, web runtime) driven from Cantle, Windows and Termux builds, the `std.py` Python bridge (one persistent `python3` session; `py.eval`/`py.exec`/`py.import`/`py.call`/`py.close`; values and tensors cross as data), and type checking on by default in `cantle run` and `cantle test` (`--no-check` opts out; every loaded module is checked and an unannotated `main` may produce a value).
- Next: one source of truth for the docs and the version, transitive dependency resolution, the native backend on the shared parser and the borrow checker design, the borrow checker, the rest of the Python bridge (embedded CPython, DLPack zero-copy tensors, typed Python object handles, `with py` checked by the compiler), GPU kernels, optimizing native backend for the whole language. (`E0502` device mismatch and `E0504` dynamic-shape check are reserved codes for the GPU and symbolic-shape work.)
