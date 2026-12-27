# Cantle 0.1 — conformance report

This document records how closely the 0.1 compiler front end (`cantle-lexer` +
`cantle-parser`, plus the gradual type checker `cantle-typeck` described at the
end) matches the examples in the language reference, and lists the deliberate
deviations.

## Summary

| Measure | Value |
|---|---|
| Source | [`docs/reference/Cantle-Dil-Referansi.md`](../docs/reference/Cantle-Dil-Referansi.md) (the original Turkish reference) |
| ```` ```cnt ```` blocks extracted | **106** |
| Parsed as-is as a whole program | **86** |
| Parsed inside a `fn __fragment() { ... }` body | **20** |
| Excluded blocks | **0** |
| Blocks producing a diagnostic | **0** |
| Result | **106 / 106 clean** |

The English edition of the same document is
[`docs/reference/Cantle-Language-Reference.md`](../docs/reference/Cantle-Language-Reference.md);
the test parses the Turkish original so that the block count stays pinned to one
document.

Conformance test: [`crates/cantle-parser/tests/conformance.rs`](crates/cantle-parser/tests/conformance.rs).

```sh
cargo test -p cantle-parser --test conformance -- --nocapture
# conformance: 106/106 blocks clean (86 whole programs, 20 statement/expression fragments)
```

`examples/merhaba.cnt` and `examples/tur.cnt` (verbatim copies of the "Cantle in
60 seconds" snippets in the README) also parse without diagnostics; the same test
file checks them.

## Method

1. The reference document is scanned line by line. Every line that starts with
   ```` ```cnt ```` opens a block that runs until the next fence. Other fences in
   the document (`ebnf`, plain ```` ``` ````, shell samples) are ignored.
2. Each block is parsed as a **whole program** with `parse()`. If no diagnostic
   is produced, the block counts.
3. If a diagnostic appears, the block is wrapped in a function body and tried
   again:

   ```
   fn __fragment() {
   <block>
   }
   ```
4. If the wrapped form also produces a diagnostic, the block fails; the test
   prints the block number, the block itself and the diagnostics of both
   attempts before failing.
5. The test pins the number of blocks (106), whole programs (86) and fragments
   (20). If a block is added to the reference or the parser starts accepting a
   fragment at the top level, the test says so and this document is updated.

**No block is excluded.** Invalid examples in the document are not marked
separately; they carry `// ERROR: ...` comments inside the block. Those lines are
comments, so they do not affect parsing, and every block can be treated as valid.
All 106 blocks therefore enter the test; none is filtered out.

## The 20 blocks parsed as fragments

These blocks illustrate **statements** or **expressions** in the language
reference; they contain no top-level item (function, struct, ...). They are
therefore parsed inside a function body rather than as a whole program. Numbers
are the order of the ```` ```cnt ```` blocks in the document (starting at 1);
"line" is the line number of the block's first code line in the document.

| # | Line | Content (first line) | Why a fragment |
|---:|---:|---|---|
| 003 | 362 | `let c_kodu = r#"printf("%d\n", x);"#` | Raw string literals; top-level statement |
| 005 | 440 | `let cizim = Canvas(size: (240, 140), on_draw: \|g\| {` | Closure body inside a call argument (line-break rule example) |
| 015 | 1255 | `let pi = 3.14159        // immutable` | Immutable binding; invalid lines are in comments |
| 016 | 1273 | `let n: Int = 42` | Bindings with type annotations |
| 017 | 1286 | `let a = 1          // valid` | Shadowing example; invalid lines are in comments |
| 018 | 1294 | `let sinir = if ayarlar.buyuk { 100 } else { 10 }` | Binding with an `if` expression |
| 020 | 1325 | `let x = {` | Binding with a block expression |
| 021 | 1345 | `let s1 = "merhaba".to_string()` | String methods, moves and `clone` |
| 030 | 1585 | `let iki_kat = \|x: Int\| x * 2` | Closure expressions |
| 040 | 1884 | `if let Some(deger) = sozluk.get("anahtar") {` | `if let` statement |
| 042 | 1946 | `let ad = match durum {` | `match` expression (guards and block bodies) |
| 043 | 1966 | `var i = 0` | `while` loop |
| 045 | 1989 | `loop {` | `loop` loop, `break`/`continue` |
| 047 | 2021 | `let sonuc = hesapla({` | Block as a call argument |
| 052 | 2170 | `if hata_var {` | `if`/`match` statements, no warnings |
| 054 | 2232 | `let p = Nokta { x: 1.0, y: 2.0 }` | Struct literal and `..p` update syntax |
| 055 | 2246 | `let p = Nokta(x: 1.0, y: 2.0)` | Call form with named arguments |
| 067 | 2731 | `let icerik = std.fs.read_string(yol).context("...")?` | Binding containing the `?` operator |
| 071 | 2940 | `var a = [1, 2, 3]` | Copy-on-write discussion; top-level statements |
| 100 | 4071 | `let x: Tensor<Float32, [128, 784]> = Tensor.zeros()` | Tensor shape types; invalid line in comment |

## The language the parser covers

For the conformance test to pass, the 0.1 parser accepts the full syntax of the
reference:

- items: `fn`, `struct`, `enum`, `interface`, `impl`, `const`, `type`, `use`
  (`as`, `.*`, relative `./` and `../` paths), `mod`, `extern "c" { ... }`,
  `extern "c" fn`, `test`, `bench`, `actor` (fields and methods), `pub`/`unsafe`/
  `async` qualifiers, `@attribute(...)`s;
- statements: `let`/`var`, assignment and compound assignment, `expect`,
  expression statements;
- expressions: all binary/unary operators, ranges (`..<`, `..=`), calls (named
  arguments, trailing closure block), field access, tuple index (`d.2`), indexing
  (`a[i]`, `a[i, k]`), `?`, turbofish (`f::<T>()`), struct literals, `.Variant`,
  `if`/`if let`/`while`/`while let`/`for`/`loop`/labelled loops/`par for ... reduce`,
  `match` (guarded, block bodies, `|` patterns), closures, `unsafe`, `region`,
  `return`, `break`, `continue`, `self`, `await`, string interpolation (`"{x}"`,
  format specifiers);
- patterns: wildcard, literal, range, tuple, slice, path, tuple-struct
  (`Some(v)`, `Dikdortgen(w, h)`), struct (`Nokta { x, .. }`), `name @ pattern`,
  `|`;
- types: path types and generics (`List<Int>`, `Map<String, List<Int>>`,
  `Tensor<Float32, [B, 784]>`), tuple, parenthesized, pointer (`*mut T`), function
  types (`fn(Int) -> Int`, `extern "c" fn`), `any`, `impl`, `let`/`inout`
  parameter and return modes, `with a + b` effect clauses, `const` generic
  parameters;
- forward-looking syntax (`actor`, `async`/`await`, `par for ... reduce`, `region`,
  `any`/`impl`, `with`, `grad`, `@gpu`, `@noalloc`, ...) parses **without
  diagnostics**; its meaning is not checked in 0.1 (see README "Known limitations").

All parser diagnostics are in English (the renderer, the message catalogue and
the CLI help were translated; the Turkish reference document is kept unchanged
because it is the source of the conformance blocks).

## Deliberate deviations from the reference

In the following places the parser applies a rule of the grammar text (§2.7,
`grammar.ebnf`) differently because that rule contradicts the reference's own
examples. Every one of them is needed for the valid blocks in the reference to
parse cleanly, and the grammar text can be updated accordingly in the future.

1. **`?` does not continue a line.** §2.7/2 lists `?` among the continuation
   tokens. The reference, however, writes a new statement on the line after
   `let icerik = std.fs.read_string(yol)?` (blocks 039, 045, 067, 070 and 105;
   lines 1834, 1990, 2731, 2828, 4245–4247). If `?` counted as continuation, two
   statements would merge into one and `E0030` would fire. Therefore the line end
   after `?` is **not** suppressed; the statement ends.
2. **The `*` in `use mod.*` does not continue a line.** `*` is a continuation
   token as a binary operator, but `use game.*` / `use ui.*` / `use py.*` (blocks
   103, 104, 105) is an item followed by another item on the next line. The parser
   treats a `*` right after `.` or `::` as a **glob** and does not continue the
   line. A real multiplication operator (`a *` + newline + `b`) still continues
   the line.
3. **Generic arguments in expression position are written with turbofish only.**
   `grammar.ebnf` says `path_expr ::= IDENT [generic_args] ...`. To avoid
   ambiguity with `a < b` comparisons, the parser accepts generic arguments in
   expression position only as `::<...>` (`.collect::<List<Int>>()`,
   `std.mem.size_of::<Record>()`). All examples in the reference use this form.
   In type position `List<Int>` is the normal spelling; `::IDENT` path access can
   also take `::<...>` generics.
4. **Indexing accepts an expression list.** `a[i, k]` (block 102, matrix
   multiplication) parses as `expr "[" expr { "," expr } "]"`; `grammar.ebnf`
   shows a single index expression. `a[i, k]` and `a[i, k, l]` are valid; `a[i]`
   is the one-element form of the same rule.
5. **Chained comparison is rejected.** `a < b < c` parses but produces `E0027`
   (the grammar defines comparison as a single operator). This is a syntax
   diagnostic, not a semantic check.
6. **`;` is not a statement/item separator.** On `;` the parser produces `E0012`
   and keeps parsing (consistent with §2.7 "A semicolon is a syntax error").
7. **Contextual keywords.** `mut`, `null`, `borrow`, `inout`, `sink`, `as`,
   `test`, `bench`, `expect` are `ident` tokens in the lexer; the parser treats
   them as keywords only where it expects them. These names can therefore also be
   used as variable/field names (`mut` is special only in `*mut`, `&mut` and
   parameter modes).
8. **Parentheses inside blocks (§2.7 "Important distinction").** Line ends
   inside `(` / `[` are suppressed; however, if a `{ ... }` block appears in that
   range, line ends inside the block are kept. The reference asks for this
   explicitly (the Canvas closure example, block 005); the lexer tracks it with
   `{`/`}` depth.

## The type checker in 0.1

The conformance test above measures **syntax only**. Type checking is a separate
crate, [`crates/cantle-typeck`](crates/cantle-typeck), run by `cantle check`
after a successful parse. It is *gradual*: a type annotation that is written is
enforced, an unannotated binding is inferred from its initializer where that is
obvious and is `Any` otherwise, and `Any` is compatible with every type. Its
diagnostics use the `T0xxx` range; the rule list is in
[`README.md`](README.md#cantle-check-and-the-type-checker).

The checker is measured against the repository corpus, not against the reference
blocks: `crates/cantle-typeck/tests/corpus.rs` walks `examples/`, `packages/`,
`compiler/` and `os/`, checks every `.cnt` file that parses with the 0.1 grammar,
and requires **zero** type diagnostics.

| Measure | Value |
|---|---|
| `.cnt` files found in the repository (grows as examples are added) | **77** |
| Parsed by `cantle-parser` and checked | **75** |
| Checked by `cantle-typeck` with diagnostics | **0** |
| Not parsed (pre-existing grammar gaps, pinned in the test) | **2** (`examples/native/hello.cnt`, `os/src/kernel.cnt`) |

```sh
cargo test -p cantle-typeck --test corpus -- --nocapture
# corpus: 77 files, 75 checked, 2 skipped by the parser, 0 type diagnostics
```

The two files that do not parse use forms the 0.1 grammar does not accept yet;
they are skipped by the corpus test through an explicit allow-list so that a new
file failing to parse is a test failure. Running the checker on the corpus found
real bugs in `examples/ui/dashboard.cnt` (a `let mut` binding that the language
does not have, and two mis-parenthesized expressions); they were fixed in the
example.

What the checker covers: annotated bindings, arguments, return types,
assignments, struct literals, operators and conditions on known types, calls
and argument counts, unknown variables/functions/types/fields/methods/variants,
match exhaustiveness, `?` outside a `Result`/`Option` function and on non-`Result`
values, `break`/`continue` outside a loop, `return` outside a function, duplicate
definitions, unknown effect names and wrong type-argument counts, with generic
functions and structs checked by simple unification.

## Not yet checked in 0.1

The semantic rules of the reference that no 0.1 component checks are borrow and
lifetime checking, mutability (`let`/`var`), full effect checking, `@noalloc`,
shape checking and structural interface checking; the `E01xx`–`E05xx` runtime
codes are produced by the interpreter when a program runs, not statically.
Comments such as `// ERROR: ... (E03xx)` inside the reference blocks are
therefore only comments and neither the parser nor the checker sees them. Those
rules are the job of later components (`cantle-hir`, `cantle-borrow`,
`cantle-effects`); see the roadmap in [`README.md`](README.md).

## Native builds are a separate front end
`cantle build` (the `cantle-codegen` crate) does not go through `cantle-lexer`
and `cantle-parser`. It has its own lexer and parser for a statically typed
subset of the same surface syntax — `fn`, `const`, `var`, `let`, `if`, `while`,
`loop`, `break`, `continue`, `return`, expressions, `&name` and the `__`
intrinsics — and rejects the rest (`match`, `struct`, `enum`, `impl`, `use`,
closures, string interpolation, nested functions, destructuring) with a
diagnostic that names the alternative. The syntax it accepts is unchanged
Cantle, so the 106 / 106 result above still describes the language; the subset
and its limits are documented in [`../docs/NATIVE.md`](../docs/NATIVE.md).
