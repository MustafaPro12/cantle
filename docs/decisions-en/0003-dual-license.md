# ADR 0003: Dual License (MIT OR Apache-2.0)

- **Status:** Accepted
- **Date:** 27 December 2026
- **Related:** Project Plan Sections 21.2, 25 (decision 5); `LICENSE-MIT`, `LICENSE-APACHE`, `TRADEMARK.md`

## Context

Cantle's license must do three things at once: be familiar to the systems programming community and not discourage contributions; allow companies to use it in production and embed the compiler; and avoid legal barriers to bridging libraries from the C/C++/Rust/BSD ecosystems. The project must also not be able to unilaterally change the license in the future — this gives contributors confidence.

## Decision

1. **Dual license: `MIT OR Apache-2.0`.** Users choose one of the two licenses. Scope: the compiler, runtime, standard library, tools (`cantleup`, LSP, formatter), Cantle UI, and official bridges. Repository files are distributed under `LICENSE-MIT` and `LICENSE-APACHE`; license headers are not required at the start of each source file, since the root `LICENSE-*` files and `README` are sufficient.
2. **Documentation: `CC BY 4.0`.** The book, language reference, and tutorials under `docs/`; code examples remain `MIT OR Apache-2.0`.
3. **No CLA; DCO required.** Contributors retain copyright. Every commit carries a `Signed-off-by` line (`git commit -s`); DCO checks are required in CI. The project cannot relicense contributions under a separate license.
4. **Trademark remains separate.** The name and logo are governed by `TRADEMARK.md`; the license does not grant trademark rights (forks use the name/logo differently).
5. **Dependency compatibility:** The runtime and compiler contain third-party code only under MIT, Apache-2.0, BSD, ISC, Zlib, or the LLVM exception license. GPL/AGPL dependencies are rejected; `cargo-deny` checks the license list in CI.

## Consequences

**Positive:**

- It is the Rust ecosystem standard and is familiar to contributors to a Rust-written compiler and to `cargo` dependencies.
- Apache-2.0's patent license protects users and contributors from patent litigation; MIT makes things easy for those who want the simplest option.
- Bridging (the Cantle Bridge) and static linking with MIT-licensed C/C++/Rust/BSD libraries work without issue.
- Having no CLA gives contributors confidence: the project is structurally unable to threaten to “switch to a closed-source license one day.”
- DCO is a lightweight way to record contribution ownership; the sign-off process does not slow contributions.

**Negative and costs:**

- **Relicensing is practically impossible:** all contributors must agree. This is an intentional cost that buys license stability and trust.
- Apache-2.0's patent and change-notice provisions are more detailed than MIT's; some users choose MIT, while some corporate legal departments prefer Apache-2.0 — they have to read both files.
- DCO checks add a CI step; PRs from contributors who forget `Signed-off-by` fail (requiring a rewrite).
- The `CC BY 4.0` documentation license differs from the code license; users need to distinguish between them.
- This is not legal advice; consult a lawyer about trademark and licensing before commercial use (see ADR 0005).

## Alternatives

- **MIT only:** Simplest and most permissive; but it includes no patent license and is less reassuring to corporate legal departments than Apache-2.0. Dual licensing offers both options. Rejected.
- **Apache-2.0 only:** Strong patent protection; but gives up MIT's simplicity and familiarity in the C ecosystem. Rejected.
- **MPL-2.0:** File-level copyleft; restricts contributions and internal company forks, and requires additional legal review. Rejected.
- **GPL/AGPL:** Discourages commercial use and the bridge ecosystem; prevents embedding the compiler. Rejected.
- **Dual license + CLA (company ownership):** Provides project flexibility to relicense; but forces contributors to give up copyright and reduces trust. Rejected.
- **License + exception (LLVM style):** Unnecessary complexity; dual licensing already provides sufficient flexibility. Rejected.
