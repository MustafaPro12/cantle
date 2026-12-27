# Cantle Roadmap

For the detailed plan, effort estimates and exit criteria, see the [Cantle Project Plan](docs/plan/Cantle-Project-Plan.md) (Türkçe: [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md)).

| Phase | Version | Main output |
|---|---|---|
| 0. Foundation | — | Draft language reference, grammar, RFCs, decision log |
| 1. Spark | 0.1 | Language core, GC-free memory model, LLVM, C FFI, `cantle` CLI, narrow standard library, first LSP |
| 2. Tooling | 0.2–0.3 | `region`, dynamic interfaces, wasm, package manager and registry alpha, full LSP, debugger, REPL, C++ bridge, async/actors |
| 3. AI | 0.4 | Tensors, `grad`, `cantle-ml`, GPU (SPIR-V), Python bridge, ONNX/DLPack, WASM Component |
| 4. Cantle UI | 0.5 | Desktop UI toolkit: 25 widgets, hot reload, inspector, accessibility |
| 5. Games | 0.6 | ECS, 2D rendering, audio, asset pipeline, sample game; Cantle UI for web |
| 6. Maturity | 0.7–1.0 | Mobile, JVM/.NET bridges, 1.0 language reference, stability, security audit |
