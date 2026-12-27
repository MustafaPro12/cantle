# ADR 0007: Open Questions and Decisions — Closing Section 25 of the Plan

- **Status:** Accepted
- **Date:** 27 December 2026
- **Related:** Project Plan Section 1 ("6 decisions to make now"), Section 25 (15 decisions), Sections 7.3, 11.1, 13.1, 14.1, 19.4, 21.2, 22, 23; ADRs 0001–0006; Language Reference Section 18.2 (`S-01…S-42`); [`Open-Questions-Decisions.md`](../reference/Open-Questions-Decisions.md)

## Context

The Project Plan left questions awaiting decisions in two lists: the "6 decisions to make now" in Section 1 and 15 decision rows with options and recommendations in Section 25. Some of these rows had been closed by the first ADRs (compiler language, memory model, license, repository structure, name, 0.1 scope); the rest remained open, and each directly affected the 0.1 schedule, scope, or community decisions. An open question leaves the 0.1 scope and documentation ambiguous: in its closing section, the Plan says "the first step is to make decisions 1–7 in Section 25."

On 27 December 2026, the project owner delegated the selection of these options ("Go with whichever you think is better"). This ADR closes all of Section 25 and records the option recommended by the Plan itself for each question. If a recommendation is to defer (such as "closed in 0.1, decide in 0.2"), that deferral is recorded as-is; if a recommendation is conditional, the condition is preserved.

The Section 25 table of the Plan contains 15 rows in this version. The first 13 rows concern language, licensing, platforms, and community; row 14 (the "Cantle UI" name) and row 15 (the funding model) are two additional decisions in the same table, closed using the same method. In addition, the 42 open questions in Section 18.2 of the Language Reference (`S-01…S-42`) have been closed in the comparison table attached to this ADR.

## Decision

### Decision table

| # | Question | Decision | Basis | Review |
|---|---|---|---|---|
| 1 | Compiler language | Rust | ADR 0001; Plan §13.1 | 0.1 (Risk 15) |
| 2 | Syntax style | Braced `{ }`, no semicolons | Plan §5.2 | — |
| 3 | `inout` call notation | `&x` | Plan §5.3 | 0.2 ergonomics study |
| 4 | Memory model | No GC (final) | ADR 0002 | — |
| 5 | License | `MIT OR Apache-2.0` | ADR 0003 | — |
| 6 | Name | Cantle (subject to trademark research) | ADR 0005 | Before 0.1 |
| 7 | Initial platforms | 3 OSes (development on Linux) | Plan §11.1, §19.1 | 0.2 (Tier 2) |
| 8 | Package registry | 0.1: git + path; 0.2: own registry | Plan §14.1 | 0.2 |
| 9 | Effect names and scope | `async` (0.3), `grad` (0.4), `io` (evaluate in 0.5) | Plan §7.3 | 0.3, 0.5 |
| 10 | Self-hosting | Experimental in 1.x | ADR 0001 | 1.0 |
| 11 | UI repository | Separate repository (`cantle-ui`, 0.5) | ADR 0004 | End of 0.4 |
| 12 | Community language | EN primary, TR in parallel | Plan §22, §25 | 0.1, 1.0 |
| 13 | `Gc<T>` | Not in the core; could be a community package in 1.x | ADR 0002 | 1.0 |
| 14 | "Cantle UI" name | Cantle UI (no separate brand) | ADR 0005 | 0.5 |
| 15 | Funding model | Sponsorship + grants + support | Plan §19.4 | End of Phase 0, 0.1, 1.0 |

### 1. Compiler language — Rust

- **Decision:** The compiler, runtime, and toolchain will be written in Rust; backends will be LLVM (release) and Cranelift (debug/JIT); self-hosting is not a target until 1.x (ADR 0001).
- **Rationale:** Mature components such as `salsa`, `rowan`, `tower-lsp`, `inkwell`, and `cranelift` save months; a memory bug in the compiler surfaces to users as a "miscompiled program," so Rust's safety directly contributes to product quality; the contributor pool is broad (Plan §13.1).
- **Consequences:** Fast start, ready-made testing and fuzzing infrastructure; on the other hand, contributors must learn two languages (Cantle + Rust) and live with Rust's compile times. Monitor: if compiler speed stays below 500 lines per week in 0.1, revisit the technology choice (Risk 15).
- **Review:** 0.1 release.

### 2. Syntax style — braced `{ }`

- **Decision:** Blocks use `{ }`; there are no semicolons, and newlines separate statements (T-10). Indentation is not significant; `cantle fmt` enforces one canonical format (Plan §5.2, §14.2).
- **Rationale:** Familiar to C/JS/Rust users; no indentation errors from copy-and-paste; consistent with the formatter's configuration-free "one format" principle.
- **Consequences:** Newline rules and continuation-line ambiguities must be resolved explicitly in the grammar (Reference §2.7, §3.3). Users accustomed to Python may find the braces and parentheses redundant.
- **Review:** None; can change only through an edition after 1.0.

### 3. `inout` call notation — `&x`

- **Decision:** Mutable borrows are passed at the call site as `&x` (`add(&buffer, 1)`). For `let` (read-only) parameters, `&` is optional, and the formatter omits it. The `inout x` call form is not used.
- **Rationale:** The intent to mutate is visible at the call site; the parameter mode (`inout`) and call notation do not repeat each other; `&` is familiar to Rust/C++ readers. `&` is only call notation; it does not introduce a second borrow syntax such as `&T` into the type system (Reference §5.7).
- **Consequences:** It may be confused with C/C++'s address-of operator (`&`). Without a separate borrow type notation, holding a borrow in a variable is uncommon and experimental. The `inout`/`region` design will be measured in the 0.2 ergonomics study; simplify it if the gain over Rust is below 30% (ADR 0002, Plan §24).
- **Review:** 0.2 ergonomics study.

### 4. Memory model — no GC (final)

- **Decision:** Cantle has no garbage collector; this is a foundation of the language, not a feature that can be closed off later (ADR 0002). Value semantics are the default; memory is managed with `let`/`inout`/`sink`, inferred lifetimes, `Box`, `Shared`/`Weak`, `region` (0.2), `@noalloc` verification, and `unsafe` blocks.
- **Rationale:** Game frame budgets, audio, low-latency servers, wasm/edge, embedded systems, and GPU kernels cannot tolerate GC pauses; the absence of GC is the source of Cantle's claims of speed and predictability (Plan §6.1).
- **Consequences:** Zero GC pauses, predictable memory, small runtime. The cost is design discipline in cyclic graphs (`Weak` or arena + `Id`) and requiring `Mutex`/actors for shared mutable state.
- **Review:** None (final); ergonomics will be measured in 0.2.

### 5. License — `MIT OR Apache-2.0`

- **Decision:** Code is distributed under the dual `MIT OR Apache-2.0` license, and documentation under `CC BY 4.0`; there is no CLA, but there is a DCO; trademarks are separate from the license (ADR 0003).
- **Rationale:** A company-friendly, patent-protected model familiar to the systems programming community; it does not make bridging to C/C++/Rust/BSD libraries legally difficult (Plan §21.2).
- **Consequences:** Contributors retain their copyright, and the project cannot unilaterally change the license. On the other hand, relicensing is practically impossible, and DCO checking adds a step to CI.
- **Review:** None.

### 6. Name — Cantle

- **Decision:** The language is named Cantle; the GitHub organization will be `cantle-lang`, the domain `cantle.dev`, and the file extension `.cnt`. Before 0.1 is made public, trademark research will be conducted at the USPTO, EUIPO, and the Turkish Patent and Trademark Office; if a conflict is found, coexistence, the suffix "Cantle Language," or renaming will be considered, in that order (ADR 0005).
- **Rationale:** Short and easy to pronounce, and not in use by a programming language in the December 2026 check; confusion with the service company of the same name will be managed with a distinctive identity (organization name, descriptive suffix, original logo) (Plan §23).
- **Consequences:** Trademark research and name reservation add work before 0.1. If the research finds a conflict, the cost of renaming will be much higher after 0.1.
- **Review:** Trademark research before 0.1.

### 7. Initial platforms — three operating systems

- **Decision:** 0.1 targets three operating systems as Tier 1: `x86_64-pc-windows-msvc`; `x86_64-apple-darwin` and `aarch64-apple-darwin`; `x86_64-unknown-linux-gnu` (glibc) and `x86_64-unknown-linux-musl`. Development will take place on Linux, with cross-compilation built in. `aarch64-unknown-linux-gnu`, `wasm32-wasi`, and `wasm32-web` are deferred to 0.2 as Tier 2 (Plan §11.1).
- **Rationale:** "A single language, with binaries running on three operating systems" is part of the 0.1 showcase; the 0.1 claim is not proven until C FFI (SQLite) and the CLI demo have been tested on all three platforms.
- **Consequences:** The CI matrix covers three operating systems; the Windows ABI and UTF-16 conversions, plus macOS signing/notarization, become 0.1 work. There is more platform work than starting with Linux alone.
- **Review:** 0.2 (Tier 2 targets).

### 8. Package registry — git + path in 0.1, own registry in 0.2

- **Decision:** In 0.1, dependencies are limited to path and git dependencies; the registry (`pkg.cantle.dev`: sparse index + CDN, immutable tarballs, signing, revocation) opens in 0.2. `Cantle.toml` and the single lockfile, `Cantle.lock`, exist starting in 0.1 (Plan §14.1).
- **Rationale:** A registry brings operational burdens such as name ownership, signing, malware scanning, and trusted publishing; the 0.1 scope is limited to the language core (ADR 0006).
- **Consequences:** 0.1 users will use git URLs to share packages. Bridged foreign packages (`source = "pypi"`, `source = "c"`) become useful alongside the registry.
- **Review:** Start of 0.2.

### 9. Effect names and scope

- **Decision:** There are no effects in 0.1. The effect names are set as `async` (0.3), `grad` (0.4), and `io` (to be evaluated in 0.5); `@noalloc` is an attribute, not an effect (Plan §7.3).
- **Rationale:** An effect system is the most expensive and debated part of the type system; it will not be added before the language core settles. `async` arrives with concurrency (0.3), and `grad` with the AI phase (0.4); in 0.5, we will measure whether the testability benefit of `io` is worth its cost.
- **Consequences:** There are no effect signatures in 0.1–0.2 code. When `async` is added in 0.3, the signatures of calling functions will also change (a breaking change in 0.x, announced six weeks in advance). If the `io` effect is not added, file/network access will not appear in signatures.
- **Review:** 0.3 (`async`), 0.5 (`io` decision).

### 10. Self-hosting — experimental in 1.x

- **Decision:** Self-hosting is not a 1.0 target. From 0.1 onward, the standard library and tools will be written in Cantle (dogfooding); in 1.x, a compiler written in Cantle (stage 1) will be added experimentally, while the Rust compiler (stage 0) remains the reference (ADR 0001).
- **Rationale:** Self-hosting is a sign of maturity, not a goal; forcing it too early slows progress (Plan §13.1).
- **Consequences:** Contributing to the compiler will continue to require knowing two languages; on the other hand, the language's self-sufficiency will be tested early through the standard library and tools.
- **Review:** 1.0.

### 11. UI repository — separate repository (0.5)

- **Decision:** `cantle-ui` will live in a repository separate from the core and split off in 0.5; its dependency on the compiler will come from the registry as a versioned package, with no git submodule or path dependency (ADR 0004).
- **Rationale:** UI has its own release cadence and needs its own maintainer team; it must not burden the core's CI or release train (Plan §20).
- **Consequences:** A separate UI repository will not be opened until 0.5; at the time of the split, git history will be migrated and release management set up. `cantle-ui` will be published in the registry with an "official" badge (Plan §15.3).
- **Review:** End of 0.4 (0.5 planning).

### 12. Community language — EN primary, TR in parallel

- **Decision:** The project's canonical language is English: the README, RFCs, ADRs, Language Reference, and Cantle Book will be maintained in English, with Turkish editions updated in parallel. Turkish content may lead during the initial adoption period (Plan §22.3).
- **Rationale:** International contributions, the registry, and the ecosystem operate in English; since the initial audience is the developer community and universities in Turkey, Turkish content is an advantage early on (Plan §22, §25).
- **Consequences:** Bilingual documentation brings a permanent translation burden and risks drift between editions; the terminology glossary (Reference §19) reduces this burden. This ADR and current drafts are in Turkish; the canonical English edition will be prepared before 0.1.
- **Review:** 0.1 (Book EN + TR), 1.0.

### 13. `Gc<T>` — not in the core; could be a community package in 1.x

- **Decision:** A library-level cycle collector (`Gc<T>`) is not in the core or standard library; it may be written as a community package in 1.x. The language's type system and standard library will not depend on it (ADR 0002).
- **Rationale:** "We can add GC later" is not a design option; even if `Gc<T>` is written as a community package, it will not change the language's memory model, only build on top of it.
- **Consequences:** Users who want GC will work with `Shared`/`Weak` and `region` until 1.x. A community package will make sense only after the registry (0.2) and a stable type system (1.0).
- **Review:** 1.0.

### 14. "Cantle UI" name — Cantle UI

- **Decision:** The UI toolkit will be released under the name "Cantle UI"; no separate brand will be created. The package and repository name will be `cantle-ui`.
- **Rationale:** This aligns with the trademark discipline in ADR 0005: recognition under one name, avoiding the legal research and registration costs of a separate brand; UI is already positioned as an integral part of the language (Plan §12.7).
- **Consequences:** The success or failure of UI will be associated with the Cantle name. Marketing "Cantle UI" as a separate product would require a new ADR. Any potential name confusion will be limited to Cantle Technology Corporation.
- **Review:** 0.5 (UI 0.1 release).

### 15. Funding model — sponsorship + grants + support

- **Decision:** The project will be funded through sponsorship (GitHub Sponsors, Open Collective), research grants (European programs such as NLnet and the Sovereign Tech Fund; eligibility to be researched), corporate sponsorship, and support/training contracts after 1.0. There will be no license-based revenue model; the code will remain `MIT OR Apache-2.0` (ADR 0003, Plan §19.4).
- **Rationale:** Venture capital for an openly licensed language and toolchain brings pressure to change the license or roadmap; grants and sponsorship preserve this independence.
- **Consequences:** Revenue is unpredictable and slow; grant applications are competitive and time-consuming. The Plan's three-to-four-person team scenario can be built up only gradually with this income; the solo scenario is therefore the realistic default assumption (Plan §19.4).
- **Review:** End of Phase 0 (first grant application), 0.1 release, after 1.0.

### Mapping the six decisions in Section 1

| Decision in Section 1 | Where recorded |
|---|---|
| 1. Compiler language: Rust | ADR 0001; this ADR, decision 1 |
| 2. Memory model: no GC | ADR 0002; this ADR, decision 4 |
| 3. Effect system: not in 0.1; `async` 0.3, `grad` 0.4 | This ADR, decision 9 |
| 4. License: `MIT OR Apache-2.0` | ADR 0003; this ADR, decision 5 |
| 5. Name and corporate identity: Cantle | ADR 0005; this ADR, decision 6 |
| 6. Initial release scope: 0.1 "Spark" | ADR 0006 |

### Open questions in the Language Reference

Section 18.2 of the Language Reference lists 42 open questions numbered `S-01…S-42`. All of these questions have been decided in the [`Open-Questions-Decisions.md`](../reference/Open-Questions-Decisions.md) file attached to this ADR: 42/42 questions are closed, 4 have been deferred to a later release (`S-08` region handle, `S-24` `any` boundaries, `S-25` `Weak<T>` `Send`/`Sync`, `S-33` `Id<T>` invalidation), and 13 have been marked "under watch" after setting a rule in 0.1 for later review. All decisions follow the Reference's own recommendation column; `S-36` is an empty row in the Reference merged into `S-10`.

The Reference's Section 18.2 table was not edited in this change (existing files are not being touched). Under the rule in 18.1, the questions will be removed from 18.2 and entered in the 18.3 decision log in the next documentation cycle; until then, this ADR and its attached table are the decision record. Three draft rows in the Reference contradict these decisions (`S-27` in §11.8, `S-30` in §4.8, `S-29` in §7.9); each is called out individually in the correction list at the end of the attachment.

## Consequences

**Positive:**

- The 15 rows in Section 25 and the 6 decisions in Section 1 are closed in one record; the pre-0.1 "awaiting decision" list is empty.
- Since every decision follows the Plan's own recommendation, no new contradiction is introduced between the Plan, Reference, and ADRs.
- Deferred questions (region, `any`, `Weak<T>` `Send`/`Sync`, `Id<T>` invalidation) are recorded along with their release and owner; statements that something is "closed in 0.1" are explicit.
- Every decision has a review point; none is declared "fixed forever."
- Since the Reference's open questions were also closed the same day, the Language Reference now has an actionable record for the 0.1 compiler.

**Negative and costs:**

- The decisions were made under delegation from the project owner and took effect without community discussion. Decisions that affect the language itself can change through the RFC process; this ADR only records the direction.
- Questions deferred as "decide in 0.2" will be reopened during 0.2 planning; the current direction is not binding.
- The decision to make English the primary language adds work before 0.1 to translate the existing Turkish drafts.
- The grant and sponsorship model makes revenue unpredictable; team growth depends on this income.
- Community language and funding are not about the language itself; nevertheless, recording them on the same date as the Language Reference's open questions keeps the decision log in one place.

## Alternatives

- **Leave the questions open until 0.1:** The Plan already says "the first step is to make the decisions in Section 25"; every remaining open question would leave the 0.1 scope and documentation ambiguous. Rejected.
- **Choose an option other than the Plan's recommendation for each question:** The Plan's recommendations are written with their own rationale; unjustified deviation would create new contradictions among the Plan, Reference, and ADRs. Only draft rows contradicting the Plan's own text were marked with a correction note. Rejected.
- **C++, Zig, or Swift as the compiler language:** Evaluated and rejected in ADR 0001.
- **Indentation-based syntax:** Short for users familiar with Python, but it carries invisible meaning that invites copy-and-paste errors and conflicts with the formatter's one-format principle. Rejected.
- **`inout x` as the `inout` call notation:** It uses the same word for the parameter mode and call site; `&x` is shorter and more familiar. Rejected.
- **Start with Linux only:** Reduces platform work, but weakens the 0.1 showcase of "one binary running on three operating systems" and the C FFI evidence. Rejected.
- **Open our own registry in 0.1:** Expands the scope and operational burden; the 0.1 exit criteria focus on the language core. Rejected.
- **A separate brand for UI:** Brings recognition and legal research costs; "Cantle UI" follows the one-name discipline. Rejected.
- **English-only community:** Removes translation work, but excludes the initial audience of developers and universities in Turkey. Rejected.
- **Venture capital funding:** Builds a team faster, but creates pressure on the license and roadmap and weakens the open-license commitment. Rejected.
- **Add `Gc<T>` to the core:** Undermines the no-GC claim and splits the type system; rejected in ADR 0002.
