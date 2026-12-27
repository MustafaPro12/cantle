# ADR 0005: Name and Identity: “Cantle”

- **Status:** Accepted (subject to trademark search)
- **Date:** 27 December 2026
- **Related:** Project Plan Sections 23, 25 (decision 6); ADR 0003, `TRADEMARK.md`

## Context

The language's name is both a technical and legal choice: it should be short, easy to pronounce, suitable for a file extension, and unused. A check in December 2026 found no programming language named “Cantle.” In English, “cantle” means the back part of a saddle and is also used as a surname.

However, there is a software company with the same name: **Cantle Technology Corporation** (Parrish, Florida). It is a small services company providing API, AWS, SAP, web development, and consulting services. It is a different business (a services company, not a language product), but both are in “software”; the risk of trademark confusion is not zero.

## Decision

1. **The language keeps the name “Cantle.”** In introductions and early references, use the descriptive phrase “Cantle Programming Language” (in Turkish, “Cantle programlama dili”); the name alone will not be positioned as a software product.
2. **Choose a distinctive identity:** the GitHub organization is `cantle-lang` (not just `cantle`), the domain is `cantle.dev` (if unavailable, `cantle-lang.org`, and if that is also taken, `cantle-language.org`), the registry is `pkg.cantle.dev`, the documentation is `docs.cantle.dev`, and the playground is `play.cantle.dev`. The logo will be an original design that does not resemble Cantle Technology Corporation's visual identity.
3. **Reserve names early:** reserve `cantle` / `cantle-lang` on `crates.io`, PyPI, npm, Docker Hub, YouTube, X/Twitter, Bluesky, and Mastodon before 0.1. The file extension will be `.cnt`, the MIME type `text/x-cantle`, and language registration with GitHub Linguist will be done in 0.2.
4. **Conduct a trademark search before 0.1 is made public:** search USPTO, EUIPO, and the Turkish Patent and Trademark Office for “Cantle” in class 9 (software) and class 42 (software services). If a conflict is found, the options, in order, are: coexistence (low risk at hobby scale), a distinguishing addition (“Cantle Language”), or **renaming**. The least costly time to rename is before 0.1.
5. **The trademark is separate from the license.** Code is distributed under `MIT OR Apache-2.0` (ADR 0003); the name and logo “Cantle” are protected by `TRADEMARK.md`. Nominative use (mentioning the language's name or saying “written in Cantle”) is permitted; use as a product name requires permission. Governance in 0.x is by the project owner (BDFL) and maintainers; an independent foundation is envisioned after 1.0.

## Consequences

**Positive:**

- The name is short, easy to pronounce, and has clean technical associations; the `.cnt` extension and `cnt` code-block label fit naturally.
- The `cantle-lang` organization and descriptive phrase “Cantle Programming Language” make it easier to distinguish the project from the services company with the same name.
- Since the trademark search and reservations happen before 0.1, the cost of any potential conflict is addressed at the least costly point.
- Managing the trademark separately from the license allows the code to be freely forked while preventing confusion over the name.

**Negative and costs:**

- **Trademark risk is not eliminated:** being in the same “software” field as Cantle Technology Corporation carries a risk of confusion in search results and possible objections. This is acceptable at hobby scale; commercial use requires legal advice.
- Trademark searches and registration (USPTO, EUIPO, Turkish Patent and Trademark Office) require money and time and may delay 0.1.
- If `cantle.dev` is taken, a longer name such as `cantle-lang.org` or `cantle-language.org` will be used; this somewhat weakens promotional consistency.
- Reserving names early (`crates.io`, PyPI, npm, social accounts) creates account security and continuity responsibilities.
- This ADR is not legal advice; consulting a trademark attorney before commercial use is recommended.

## Alternatives

- **Change the name now (for example, an original name such as “Concept,” “Essence,” or “Structure”):** Would greatly reduce the risk of conflict; however, “Cantle” is already established in the project plan, repository, and initial RFCs, and is better suited to international use. Risk management (distinctive identity + search) was chosen. Rejected for now; renaming remains an option if the search finds a conflict.
- **Never use “Cantle” by itself, and use only the descriptive name (“Cantle Language”):** Would reduce confusion; but the phrase would be difficult to protect as a trademark and cumbersome in use. Using the descriptive addition in introductions was considered sufficient. Rejected.
- **Hold 0.1 until the trademark is registered:** Safer; but would delay the first release by months. The search was scheduled before 0.1 and registration after 0.1. Rejected.
- **Commit only to `cantle.dev` as the domain:** Short and memorable; but risks unavailability and reliance on a single domain. Chosen with backup domains. Rejected.
- **Release the trademark entirely along with the license:** Simple; but would leave no way to control the quality or prevent confusion around the language's name. Rejected.
