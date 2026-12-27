# ADR 0004: Monorepo and Repository Layout

- **Status:** Accepted
- **Date:** 27 December 2026
- **Related:** Project Plan Sections 20, 21.1, 25 (decision 11); ADR 0001

## Context

Cantle's core is tightly coupled: when the compiler adds a new syntax rule, the language reference, conformance tests, diagnostic codes, LSP, formatter, and standard library must be updated in the same change. If these changes are split across separate repositories, each produces a separate PR and release, along with version mismatches; a fragile matrix like “compiler 0.3, stdlib 0.2” results. On the other hand, higher-level packages such as Cantle UI, Cantle ML, games, and web apps release on their own schedules and need their own maintainer teams; keeping them in the same repository as the core would slow builds.

## Decision

1. **The core lives in a single monorepo: `cantle-lang/cantle`.** Contents: `compiler/` (Rust workspace; all crates from `cantle-lexer` to `cantle-abi`), `runtime/` (`cantle-rt`), `stdlib/` (`core`, `alloc`, `std`, `test`), `bridges/` (c, cpp, py, js, rust, jvm, dotnet, wasm), `tools/` (`cantleup`, `vscode-cantle`, `tree-sitter-cantle`, `playground`, `xtask`), `tests/` (conformance, ui, integration, fuzz, diff), `benchmarks/`, `examples/`, `docs/` (book, reference, error-index, internals), `rfcs/` (0000-template.md, accepted/, rejected/), `decisions/`, `.github/`. The root contains `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, and governance/license files.
2. **Official higher-level packages live in separate repositories:** `cantle-ui` (split out in 0.5), `cantle-ml`, `cantle-game`, `cantle-web`, `cantle-tui`, `cantle-registry`, `website`, `awesome-cantle`, and large `examples`. They are separate because they require independent release schedules and maintainer teams; their compiler dependencies come from the registry as versioned packages, not git submodules or path dependencies.
3. **Branch and tag conventions:** `main` is protected; releases are maintained on branches such as `release/0.1`, `release/0.2`; release tags use the `v0.1.0` format; nightly is published under the `nightly` tag; release notes are generated from Conventional Commits history with `git-cliff`.
4. **Release train:** stable every 6 weeks, beta at the same cadence, nightly daily; security releases are issued out-of-band. SemVer is used; in 0.x, minor releases may contain breaking changes (announced 6 weeks in advance and deprecated for at least one release). After 1.0, breaking changes are made only through an edition.
5. **Contribution rules:** Conventional Commits + DCO (`Signed-off-by`), `CODEOWNERS`, required review on `main`, required CI, linear history and merge queue; Dependabot; release drafts. RFCs are recorded under `rfcs/`, and architecture decisions are recorded as ADRs under `decisions/`.

## Consequences

**Positive:**

- The language, compiler, standard library, tools, and tests can be updated atomically in one commit; version mismatches do not occur.
- One CI configuration, one `Cargo.lock`, one release tag; contributors can clone one repository and run everything.
- RFC, ADR, test, and documentation changes appear in the same PR, making review easier.
- Higher-level packages release on their own schedules; the core team is not slowed by maintaining UI/ML.

**Negative and costs:**

- Repository size and CI time grow (Rust compiler, Cantle stdlib, multilingual bridges). Mitigations: incremental builds with `salsa`, `sccache` + Cargo cache, CI selection based on affected crates, and separate nightly fuzz/bench jobs.
- Access control is at the repository level; write access granted to the UI or ML team covers the entire core. `CODEOWNERS` and branch protections mitigate this; if needed, the separate-repository decision can be revisited.
- A monorepo carries one version; a breaking change in one crate affects the others and can block the release train.
- Moving to separate repositories (for example, `cantle-ui` in 0.5) requires moving git history and setting up releases; the split should not happen before it is needed.
- Large binary assets (sample datasets, golden images) can bloat the repository; Git LFS or external storage may be needed.

## Alternatives

- **Multiple repositories from the start (polyrepo):** Each component has independent releases; clean for independent teams, but language changes become multi-repository PR chains and create version mismatches. Rejected.
- **Separating only the compiler and runtime:** The runtime ABI changes frequently; separate versioning would cause ABI drift. Rejected.
- **One monorepo forever:** Heavy packages with different cadences, such as UI, ML, and games, would overwhelm core CI and the release train. Splitting into separate repositories when the time comes was chosen. Rejected.
- **Higher-level packages via git submodules or path dependencies:** Conflicts with the release and registry package model; users would not get them through the same `cantle add` workflow. Rejected.
- **Hosting outside a GitHub organization (for example, an individual account):** Hosting under an organization and the `cantle-lang` name were chosen together with the branding decision (ADR 0005). Rejected.
