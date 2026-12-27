# Cantle Language Reference — Decisions on Open Questions (S-01…S-42)

This file consolidates in one table the decisions that closed the 42 open questions (`S-01…S-42`) in Section 18.2 of the [Cantle Language Reference](Cantle-Language-Reference.md). It is the English edition of the decisions that closed the 42 open questions on 27 December 2026. The decisions were made under the project owner's authorisation on that date ("Go with whichever option you think is better") and should be read together with [ADR 0007](../decisions-en/0007-open-questions-decisions.md).

**Status: Draft.** These decisions are not binding until tested against the 0.1 compiler and the RFC process. The reference's Section 18.2 table was not edited in this change; under the rule in 18.1, the questions will be removed from 18.2 and entered in the Section 18.3 decision log in the next documentation pass, and the relevant draft decisions (`T-xx`) will be updated. Until that update, this file is the decision record.

As a rule, the option specified in the reference's own **recommendation** column was chosen. If the recommendation was to defer ("decide in 0.2", "not in 0.1"), the deferral was recorded as-is; if the recommendation included a condition, that condition was preserved. Where the recommendation column did not name an option, we chose the option closest to the Plan's principles (no GC, visible cost, no surprises, small core) that does not conflict with the 0.1 draft.

| Column | Meaning |
|---|---|
| **No.** | The question's ID in the reference (`S-xx`). |
| **Topic** | The topic heading in Reference 18.2. |
| **Decision** | The selected option and its brief outcome. |
| **Rationale** | The reason for the choice (briefly). |
| **Status** | `0.1`: the decision is in effect in 0.1. `0.2+`: the topic belongs to a later release (0.2, 0.3); the decision becomes binding in that release, and the feature is absent in 0.1 or produces a “not supported in this release” diagnostic. `monitor`: a rule is in effect in 0.1, but it was decided that it should be revisited in a particular release. |

## Decision table

| No. | Topic | Decision | Rationale | Status |
|---|---|---|---|---|
| S-01 | Are `loop` and labelled loops permanent in 0.1? | Retained: `loop` and labelled loops (`'label: while ... { break 'label }`) are in 0.1 (T-12). | Because `break` does not return a value, `loop` is just the name for an “infinite loop”; labelled `break` makes exits from nested loops easy to read, and both are harmless. | 0.1 |
| S-02 | `borrow self` receiver | In 0.1, `borrow self` ≡ `self` (T-31); `inout self` is also available. If a distinction is needed, option (c) will be considered in the UI (0.5) release. | With value semantics, `self` is already a read-only borrow; separate syntax makes no semantic difference in 0.1. A finer borrow distinction may be needed in the interface tree. | monitor |
| S-03 | Struct construction: one form, `{ }` or `( )`? | Both forms are valid in 0.1 (T-53); removing the `( )` form in 1.0 will be considered. | `{ }` is readable with field names and is the default form; `( )` is convenient for short structs. Accepting both in 0.1 eases the transition. | monitor |
| S-04 | Separator for type-level associated items: `::` or `.`? | `::` (T-38): `Shared::new(...)`, `Nokta::yeni(...)`. The Plan's `Shared.new` examples will be updated before 0.1. | `.` is for field/method access on a value, while `::` is for type-level items; it is immediately clear which is a type and which is a value. | 0.1 |
| S-05 | `let T` syntax in return types | Retained (T-05): a function returning a borrow writes `-> let T`; this is the only way to return a borrow. | With value semantics, borrowed returns need distinct syntax; a second borrow syntax like `&T` would split the type system in two. | 0.1 |
| S-06 | Return type inference | Not inferred (T-24): if omitted, `()` is assumed; function signatures are explicit. | Plan §5.2 principle: “function signatures are explicit”: fast compilation, readable APIs, good error messages. Inference may be considered in a later release through a separate RFC. | monitor |
| S-07 | Default parameters / late initialization | None (0.1): neither default parameters nor “first `let x: T`, then a single assignment” is available. | `if` expressions and constructors such as `Nokta::yeni` meet the need; default parameters add a stack of rules that conflict with overloading (6.10) and named arguments. | 0.1 |
| S-08 | `region.alloc` return type and region handle | Closed for 0.1 (`region` is 0.2; a “not supported in this release” diagnostic); the final handle design will be decided in 0.2. Current leaning (a): an `Arena<T>` handle, with access to elements through `Id<T>`. | The region API should be designed together with `region` syntax; `region` is out of scope for 0.1 (ADR 0006). The draft in Reference 12.14 leans toward (a). | 0.2+ |
| S-09 | `as` cast operator | None. Conversions use explicit `to_*` / `try_to_*` methods (T-17, T-43); pointer conversion uses `transmute` (unsafe). | The name shows whether a conversion can lose information (`to_*` is saturating, `try_to_*` returns `Option`); `as` would hide silent narrowing. | 0.1 |
| S-10 | Integer design: default `Int` (i64), short names, overflow, `isize`/`usize` | T-07/T-14/T-61: default `Int` (i64), short names (`u8`, `i64`) are aliases, and overflow panics in every mode; `isize`/`usize` are absent. `S-36` was merged into this decision. | Platform-independent size and panics instead of silent wrapping: “make errors visible”. `isize`/`usize` would reintroduce platform-dependent behavior. | 0.1 |
| S-11 | `pub(crate)`, `pub(super)` visibility | None (0.1): only `pub` and module-specific (private) visibility are available. | The 0.1 module tree is shallow; `pub(package)` may be added later for multi-module libraries. | monitor |
| S-12 | `use` grouping and renaming | `use path.item as Name` is available; `use a.{b, c}` grouping is not in 0.1. | Grouping adds rules to the grammar and formatter; single-item `use` lines are sufficient in 0.1. Grouping will be considered in 0.2. | monitor |
| S-13 | Alias scope and `where` clauses | Type aliases have module scope; `where` clauses are absent in 0.1, and constraints are written as `<T: A + B>`. | `where` becomes useful primarily with associated types (0.3); in 0.1, the constraint list is readable in the parameter header. | monitor |
| S-14 | Tuple structs (`struct Nokta(Float, Float)`) | None (0.1): tuple structs and single-field wrappers are written as regular structs (`struct Kimlik { deger: Int }`). | Tuple structs add unnamed field access (`.0`) and additional pattern rules; FFI wrappers are written as regular structs (15.6). | 0.1 |
| S-15 | Pattern forms: `|` or-patterns, ranges, `@`, slice, `&` | 0.1 has `|`, integer/character ranges, and `@`; slice patterns and `&` patterns are absent (`&` patterns are in 0.2 under T-58). | This set meets the everyday needs of `match`; slice and `&` patterns come with borrowed patterns. | 0.1 |
| S-16 | Binding mode in `for` iteration (`for (p, v) in ...`, `query(inout Position, let Velocity)`) | `for x in liste` borrows the list, and `x` is a read-only borrow; use `iter_mut()` to modify it (T-47). `for inout x` and ECS-specific `query(inout ...)` are absent in 0.1. | A single iteration rule is easy to learn; ECS `query` syntax will be considered separately in the game phase (0.6). | monitor |
| S-17 | Order of named arguments | In parameter order (T-35): named arguments may be omitted, but their order cannot be changed. | Keeps calls and error messages simple; arbitrary ordering is needless complexity in a language without overloading. | 0.1 |
| S-18 | Closure capture: borrow or move? Is `move` needed? | Capture by borrow by default (T-36); the `move` keyword and explicit capture lists are absent in 0.1. | With value semantics, a closure borrows variables in its scope; the need to move ownership becomes apparent with async/actors (0.3). | monitor |
| S-19 | Operator overloading | None (0.1); operations are named methods except for numeric types. | In a language without overloading, an operator's meaning stays fixed; hidden allocation by `+` would conflict with the “visible cost” principle. | 0.1 |
| S-20 | Inline modules (`mod name { ... }`) | Available: they follow the same path and visibility rules as file modules. | The grammar already supports them; they allow tests and small helper modules to live in one file. | 0.1 |
| S-21 | `const fn` and associated constants | None (0.1): no `const fn` or `const` inside `impl` (T-54); constants are at module level. | Constant evaluation is limited to constant expressions in 0.1; `const fn` will be considered in 0.2. | monitor |
| S-22 | Can `main` return `Result`? | No (0.1): `main` takes no parameters and returns `()`; errors are handled or `panic`ed inside `main`. | The error path for `main` depends on the runtime's error formatting; a `Result`-returning `main` will be considered in 0.2. | monitor |
| S-23 | Global state / `static` | None (0.1): only `const` is available; mutable global state is not. | Hidden global state conflicts with the “no surprises” principle; `static Mutex<T>` comes with concurrency (0.3). | monitor |
| S-24 | `any` bounds [0.2] | In 0.2, only the `any Interface` form is available; bare `any` and `any A + B` are not. Multi-interface `any` will be considered in 0.3. | Single-interface `any` is the minimal form of dynamic dispatch; a union of types expands the type system. | 0.2+ |
| S-25 | Is `Weak<T>` `Send`/`Sync`? [0.3] | `Weak<T>` is `Send`/`Sync` under the same condition as `Shared<T>`: `T: Send + Sync`. | `Weak::upgrade` shares the same atomic counter; the safety rationale that applies to `Shared<T>` applies equally to `Weak`. | 0.2+ |
| S-26 | Destruction order details (temporaries, fields, closures) | Locals are destroyed in reverse order of definition; temporaries in the same expression are destroyed in reverse order of creation. | Reverse order naturally handles dependencies (derived value first, then source); it is consistent with Rust and C++ practice. | 0.1 |
| S-27 | Panic behavior: unwind or abort? | Abort by default: a panic stops the process (consistent with T-29). `--unwind` will be considered in 0.3. | Unwinding requires running `Drop` in every scope and adding table-based data; abort fits 0.1's small runtime and single-threaded target. | 0.1 |
| S-28 | `extern` details: function pointers, `@repr(c)` enum, ABI names, struct returns | The set in the 0.1 draft: `extern "c"` blocks, `extern "c" fn(...)` pointers, `@repr(c)` enum, and struct returns up to 16 bytes. | Everyday use of the C ABI (SQLite, SDL3, HarfBuzz) is covered by this set; broader ABI support is deferred to 0.2. | 0.1 |
| S-29 | Does `?` conversion use `From`? | Yes: `?` converts `Err(e)` to the error type of the enclosing function using `From` (Plan §15.2). `From` is available for `?` in 0.1. | The Plan defines the error interface through `Error` + `From` conversions; requiring the same type would lock error types together across library boundaries. | 0.1 |
| S-30 | Array repeat invariant `[x; N]` | Available in 0.1; `N` must be constant and `x` must be copyable (`Clone`). | It is convenient for constant tables such as a 64-element zero array; requiring constant `N` and copyable `x` makes repetition free at compile time. | 0.1 |
| S-31 | String type details: `String`/`StringBuilder`/`StringView`; is `print` in the prelude? | `print` is not in the prelude; `use std.io.print` is required. The roles of the three string types are as described in 4.5. | The prelude contains only the language's core types and standard interfaces; I/O is platform-dependent and must be imported explicitly. | 0.1 |
| S-32 | Commas in `match` arms | Commas are optional in block-bodied arms (T-49) and required in expression-bodied arms. | A block already marks the end of an arm; requiring a comma would be needless noise. | 0.1 |
| S-33 | `Id<T>` invalidation [0.2] | Generation increment: the deleted node's generation is incremented, and access through an old `Id` returns `None`. | Returning `Option` makes access to a deleted node defined rather than UB; in a GC-free arena model, the extra cost is one comparison. | 0.2+ |
| S-34 | `@must_use` on types | Not in 0.1: `@must_use` applies only to explicitly annotated functions; `Result`/`Option` are not automatically `@must_use`. Applying it to types will be considered in 0.2. | Keep the warning burden low in 0.1; type-level `@must_use` could flood warnings for every expression returning `Option`/`Result`. | monitor |
| S-35 | Separate entry point for `test`/`bench`? | Not needed: `cantle test` and `cantle bench` generate their own entry points; `test`/`bench` blocks stay in the file. | Not requiring users to write an extra entry point makes tests easier to write; the test framework owns the entry point and reporting. | 0.1 |
| S-36 | — (merged into S-10) | Not a separate question; the decision was made under S-10 (integer design). | This row is an empty row in the reference merged into `S-10`; it has no options of its own. | 0.1 |
| S-37 | Scope and non-escape of `inout` parameters; user types that store borrows | An `inout` borrow parameter cannot escape its scope or be stored; user types that store borrows cannot be written, except for `StringView`. `inout` projection will be considered in 0.3. | Types that store borrows bring lifetime syntax back; in 0.1, borrows live only for the duration of a call. | monitor |
| S-38 | Does indexing copy or borrow? Does `push` move? | `l[i]` copies (if `T: Clone`), and `push(sink)` moves the value. | Consistent with value semantics: indexing produces a value, and `push` transfers ownership to the list. Use `get(i)` and `iter()` to borrow. | 0.1 |
| S-39 | Visibility of interface default methods | Interface methods are `pub`; `pub` is not written separately. | An interface contract is already a public API; writing visibility again would be noise. | 0.1 |
| S-40 | Distinction between `assert` and `expect`; helpers like `assert_eq` | `assert` checks in every mode; `expect` runs only in test/bench contexts and writes failures to the test report. Helpers like `assert_eq` are absent in 0.1. | `assert` protects production invariants (violations panic); `expect` is an idiom for test code. | 0.1 |
| S-41 | Format specifier details (`{:?}`, nested width, named argument) | The format in T-44: `[[fill]align][sign][#][0][width][.precision][type]`; no `{:?}`, no nested width; named arguments use `{name}` interpolation. | The format specifier must be invariant; `{:?}` (Show) was removed in 0.1 (T-45), and nested width requires runtime formatting. | 0.1 |
| S-42 | Standard interface method names and signatures (`eq`, `cmp`, `hash`, `show`, `format`, `clone`, `default`, `from`, `message`, `drop`) | The names in this document (Draft): `eq`, `cmp`, `hash`, `show`, `format`, `clone`, `default`, `from`, `message`, `drop`. | It is a short, consistent set of single-word names; Plan §§7.2 and 15.2 give interface names, but not method names. The 0.1 compiler implements these signatures. | 0.1 |

**Distribution:** Of the 42 questions, 25 are marked `0.1`, 4 are `0.2+`, and 13 are `monitor`.

## Deferred to 0.2 and later

These four questions were not closed in 0.1 because their topics are features for later releases; the decision becomes binding in that release, and the 0.1 compiler emits a “not supported in this release” diagnostic for the relevant syntax (Reference §16.5).

| No. | Deferred release | What is pending |
|---|---|---|
| S-08 | 0.2 (`region`) | `region.alloc` return type and region handle: leaning toward an `Arena<T>` handle + `Id<T>`; final design to be decided in 0.2. |
| S-24 | 0.2 (`any`) | `any` bounds: only `any Interface` in 0.2; multi-interface `any A + B` to be considered in 0.3. |
| S-25 | 0.3 (`async`/concurrency) | `Weak<T>` `Send`/`Sync`: same condition as `Shared<T>` (`T: Send + Sync`). |
| S-33 | 0.2 (`region`) | `Id<T>` invalidation: generation increment; old `Id` returns `None`. |

## Recommended for reconsideration later

The following five questions have a clear rule for 0.1, but they are the decisions with the highest potential cost of reversal; revisiting them with measurements in the relevant release is recommended.

- **S-02 (`borrow self`):** Measure whether a finer borrow distinction is needed in the UI (0.5) interface tree. If needed, switch to `self` = `borrow self`, with a separate `inout self` form; this language change must be made before 0.5 (requires an RFC).
- **S-03 (struct construction forms):** Both forms will coexist until 1.0; measure the usage rate of `( )` and consider removing it. The removal decision must be made by the 1.0 edition.
- **S-16 (`for` binding mode):** In the game phase (0.6), if `iter_mut()` cannot meet ECS's need for `query(inout Position, let Velocity)`, ECS-specific syntax may be considered; it should be tested in 0.6 before being extended to the language as a whole.
- **S-18 (closure capture):** With async and actors in 0.3, a need for `move` may arise; if transferring ownership is needed for closures moved into tasks, consider the `move` keyword in that release.
- **S-34 (`@must_use` on types):** In 0.2, measure automatic `@must_use` for `Result`/`Option`; if the warning burden remains acceptable, add type-level `@must_use`.

## What happens to the draft decisions (T-01…T-61)?

The `T-xx` records in Reference 18.3 cover syntax and semantic details on which the Plan is silent, and are already in effect for the 0.1 compiler. Some of the S decisions above explicitly endorse them; the rest remain as-is as draft decisions and do not conflict with these decisions.

| S decision | Draft decisions it endorses |
|---|---|
| S-01 | T-12 (`loop` and labels) |
| S-02 | T-31 (`borrow self` ≡ `self`) |
| S-03 | T-53 (both struct construction forms) |
| S-04 | T-38 (`::` / `.` distinction) |
| S-05 | T-05 (`let T` return) |
| S-06 | T-24 (return type is not inferred) |
| S-09 | T-17 (`try_to_*`), T-43 (saturating `to_*`) |
| S-10 | T-07 (default `Int`), T-14 (short integer names), T-61 (overflow panics) |
| S-15 | T-58 (`&` pattern in 0.2) |
| S-16 | T-47 (`inout` iterator) |
| S-17 | T-35 (named argument order) |
| S-18 | T-36 (closures capture by borrow) |
| S-21 | T-54 (no associated constants) |
| S-27 | T-29 (panic in `drop` → abort) |
| S-32 | T-49 (comma optional in block-bodied arms) |
| S-41 | T-44 (format specifier); T-45 removed |
| S-42 | Standard interface signatures in this document (draft) |

The `T-xx` records not listed in this table (T-01…T-04, T-06, T-08…T-11, T-13, T-15, T-16, T-18…T-20, T-22, T-23, T-25…T-28, T-30, T-32…T-34, T-37, T-39…T-42, T-46, T-48, T-50…T-52, T-55…T-57, T-59, T-60) remain in effect as draft decisions in the reference. `T-21` is the same as T-13; `T-45` has been removed.

## Draft lines in the reference body that need correction

In three places, the reference body contradicts the recommendation in Section 18.2 and these decisions. Because the reference was not edited in this change, the corrections are deferred to the next documentation pass; the 0.1 compiler follows these decisions.

| Record | Draft line in the reference | Version consistent with the decision |
|---|---|---|
| S-27 | §11.8: “The default panic behavior in the 0.1 draft is to terminate by unwinding; direct termination can be selected with `cantle build --panic=abort`.” | The default is **abort**; a panic stops the process. The `--unwind` option will be considered in 0.3. |
| S-30 | §4.8: “The `[0; 64]` repeat form is absent from the 0.1 draft; use `Array::filled(0)`.” | `[x; N]` is available in 0.1; `N` must be constant and `x` must be copyable/`Clone`. `Array::filled(0)` may still be used. |
| S-29 | §7.9: “The `From` interface and `x.into()` conversion are absent in 0.1.” | `From` is available for `?` conversion in 0.1 (Plan §15.2, Reference §11.3). The `x.into()` shorthand is not needed in 0.1; `to_*` methods are recommended for user types. |

In addition, the S-04 decision requires the Plan's examples `Shared.new(...)`, `World.new()`, and `App.new(...)` to be updated to the `Shared::new(...)` form before 0.1 (the same discrepancy is recorded in Reference Appendix B.2).
