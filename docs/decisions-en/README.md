# Architecture Decision Records (ADRs)

This directory contains the Cantle project's **architecture decision records** (ADRs). Each ADR briefly and permanently records a single decision that affects the project's direction, including its context, rationale, consequences, and alternatives considered. ADRs are the archive of “why did we do it this way?”; code and RFCs answer “what and how.”

## ADR or RFC?

- **RFC (`rfcs/`)** are design proposals about the language itself: syntax, type system, memory model, error handling, effects, and bridges. They go through the Draft → discussion → FCP (10-day final comment period) → accept/reject → implemented process and are open to community comment.
- **ADR (`decisions/`)** are project and architecture decisions: the compiler's implementation language, license, repository structure, name, and first-milestone scope. They are short (1–2 pages), focus on a single decision, and are immutable; they can only be superseded by a new ADR.

When an RFC is accepted, it changes the language's design; an ADR records project decisions (tools, process, scope, identity) that put that design into practice. They refer to each other but are not interchangeable.

## Format

File names use the `NNNN-short-name.md` format (for example, `0001-compiler-language-rust.md`); numbering starts at zero, uses four digits, and is never reused. The English edition uses English file names; the Turkish originals remain in `decisions/`. Each ADR contains the following headings:

```md
# ADR NNNN: Title

- **Status:** Proposed | Accepted | Superseded | Retired
- **Date:** DD Month YYYY
- **Related:** RFC/ADR/Plan section, if applicable

## Context
The situation, constraints, and problem that led to the decision.

## Decision
Clear, measurable statements in the form “X will be done.”

## Consequences
The positive and negative consequences, costs, and monitoring criteria of the decision.

## Alternatives
The options considered and rejected, and the reasons for rejecting them.
```

### Status values

| Status | Meaning |
|---|---|
| **Proposed** | Open for discussion; not yet in effect. |
| **Accepted** | In effect. For conditional acceptance, the condition is stated in the status line or the decision. |
| **Superseded** | Replaced by a new ADR; the old record is not deleted or struck through, only its status is updated and the new ADR number is identified. |
| **Retired** | No longer applies and has not been replaced by another decision. |

The text of an accepted ADR is not changed afterward; if a correction is needed, a new ADR is written and the old one is marked “Superseded.”

## Index

| No. | Title | Status | Date |
|---|---|---|---|
| [0001](0001-compiler-language-rust.md) | Writing the Compiler in Rust | Accepted | 27 December 2026 |
| [0002](0002-no-garbage-collector.md) | No Garbage Collector | Accepted (final) | 27 December 2026 |
| [0003](0003-dual-license.md) | Dual License (MIT OR Apache-2.0) | Accepted | 27 December 2026 |
| [0004](0004-monorepo-and-repo-layout.md) | Monorepo and Repository Layout | Accepted | 27 December 2026 |
| [0005](0005-name-and-identity.md) | Name and Identity: “Cantle” | Accepted (subject to trademark search) | 27 December 2026 |
| [0006](0006-first-milestone-0-1.md) | First Milestone — Cantle 0.1 “Spark” | Accepted | 27 December 2026 |
| [0007](0007-open-questions-decisions.md) | Open Questions and Decisions — Closing Plan Section 25 | Accepted | 27 December 2026 |

## Related documents

- Project Plan: [`Cantle-Project-Plan.md`](../plan/Cantle-Project-Plan.md) — the source on which these ADRs are based.
- RFCs: [`rfcs-en/`](../rfcs-en/) — language design proposals (0001–0007).
- Governance and process: `GOVERNANCE.md`, `CONTRIBUTING.md`.
