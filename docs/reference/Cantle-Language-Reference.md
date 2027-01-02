# Cantle Language Reference — Draft

> **Document status: DRAFT.** This document is a **language reference draft** based on the Cantle 0.1 "Spark" target; it is not a published, stable standard. Every decision in it is consistent with the decisions in the project plan (`docs/plan/Cantle-Proje-Plani.md`). Points the plan leaves open are explicitly marked as **Draft decision** or **Open question**; no statement should be considered "final" until those markers are removed.
>
> **English edition.** This is the English edition of the reference; the Turkish original remains at [`Cantle-Dil-Referansi.md`](Cantle-Dil-Referansi.md).

| | |
|---|---|
| **Document** | Cantle Language Reference (Draft) |
| **Language version** | 0.1 target ("Spark") — sections belonging to 0.2 and later are marked separately |
| **Edition** | `2026` |
| **Source decisions** | `docs/plan/Cantle-Proje-Plani.md` §4–§19 |
| **Grammar** | Section 3 of this document and `docs/reference/grammar.en.ebnf` (same content) |
| **File extension** | `.cnt` |
| **Status** | Draft — may change before the 0.1 release |

## Contents

1. [Scope, Document Status and Terms](#bolum-1)
2. [Lexical Structure](#bolum-2)
3. [Full EBNF Grammar](#bolum-3)
4. [Types](#bolum-4)
5. [Variables, Immutability, Shadowing, Scope and Drop Order](#bolum-5)
6. [Functions](#bolum-6)
7. [Expressions and Operators](#bolum-7)
8. [Statements and Control Flow](#bolum-8)
9. [Structs, Enums, Pattern Matching and `@derive`](#bolum-9)
10. [Interfaces, Generics, Bounds and Static Dispatch](#bolum-10)
11. [Error Handling](#bolum-11)
12. [Memory Model](#bolum-12)
13. [Modules and Packages](#bolum-13)
14. [Attributes, Test and Benchmark Syntax](#bolum-14)
15. [C FFI and `extern "c"`](#bolum-15)
16. [Features Outside 0.1 and Future-Release Features](#bolum-16)
17. [Diagnostic Code Scheme — Draft](#bolum-17)
18. [Open Questions](#bolum-18)
19. [Glossary (Turkish–English)](#bolum-19)
- [Appendix A — End-to-End Small Example](#ek-a)
- [Appendix B — Consistency Checklist with Plan Decisions](#ek-b)

---

<a id="bolum-1"></a>
## 1. Scope, Document Status and Terms

### 1.1 Purpose and scope

This document is the **language reference** for the Cantle programming language: it defines in one place the syntax, the type system, the memory model, and the contract boundaries with the standard library. Its goal is to describe what the language is **precisely and verifiably**; it is not a tutorial. Tutorial material is the job of the "Cantle Book".

The document covers:

- Lexical structure (source encoding, comments, identifiers, keywords, literals, operators, the newline rule).
- The full EBNF grammar of the language (Section 3 and `grammar.en.ebnf`).
- Types, variables, functions, expressions, statements, control flow.
- Structs, enums, pattern matching, interfaces, generics.
- Error handling, memory model, modules and packages.
- Attributes, `test`/`bench`/`expect`, C FFI.
- For features outside 0.1 scope (effects, `async`, `grad`, GPU, `region`, `any`), only their **place in the grammar and version marker**; detailed discussion is left to future releases.
- The diagnostic code scheme (draft), the open questions list, and the glossary.

The document does **not** cover: the compiler's internal architecture (`docs/internals/`), the standard library's function-by-function API documentation (generated with `cantle doc`), package registry operation, installation, and toolchain management (`cantleup`).

### 1.2 Status of this document

1. This document is a **draft**. Even sentences that look normative may change through the RFC process before the 0.1 release.
2. The document is **subordinate to** the decisions in the project plan. If the document and the plan conflict, the plan prevails, and a correction must be opened in this document.
3. Where the plan is silent or two different examples imply two different things, this document **does not invent a decision**; it marks the point as `Draft decision (T-xx)` or `Open question (S-xx)` and links it to the list in Section 18.
4. The Cantle code examples in this document are **design drafts** (in the plan's §5 phrasing): they show what the syntax and semantics will be; they are not compiled output. When the 0.1 compiler is ready, the goal is to turn these examples into conformance tests.
5. Syntax given for features not in 0.1 is considered **reserved**: the 0.1 compiler recognizes these constructs syntactically and produces a diagnostic meaning "this feature is not in 0.1" (see Section 16).

### 1.3 Normative language

The normative terms used in this document have the following meanings (similar to the RFC 2119/8174 tradition, but with terms specific to this document):

| Term | Meaning |
|---|---|
| **is required** | A conforming compiler must enforce this rule; a violation is a compile-time error (unless stated otherwise). |
| **is not required** | This rule does not make an error mandatory; conforming compilers may behave differently. |
| **is recommended** | A violation of the rule is not an error; however, conforming tools (formatter, lint) are expected to produce a warning. |
| **is discouraged** | Its use is not encouraged; a lint warning may be produced (e.g. `L0xxx`). |
| **is forbidden** | A violation goes beyond defined behavior (a compile error or, inside `unsafe`, undefined behavior). |
| **may / can** | Optional behavior; not required for conformance. |
| **undefined behavior (UB)** | Possible only in an `unsafe` context; the compiler guarantees nothing. UB **is forbidden** in the safe subset. |

Wherever a rule is marked as an "error", the relevant diagnostic code is chosen from the scheme in Section 17. Diagnostic codes in this document are **drafts**; they will be fixed in 0.1 with diagnostic tests (golden tests).

### 1.4 Version markers

The following markers are used in this document to show which version a feature arrived in. The version order follows the roadmap in the plan (plan §19.1) exactly.

| Marker | Meaning |
|---|---|
| *(unmarked)* | In Cantle 0.1 "Spark" scope. |
| **[0.2]** | 0.2: `region`/`Arena`/`Id`, `any` dynamic interfaces, the `wasm` target, the C++ bridge, `extern "js"`, the package registry (alpha). |
| **[0.3]** | 0.3: `async`/`await`, actors, `Send`/`Sync`, `Mutex`, associated types, `impl Interface`, `Cell`, `BTreeMap`, Cantle Miri, `block { }`, `par for ... reduce`. |
| **[0.4]** | 0.4: tensors, the `grad` effect, GPU (`@gpu`, SPIR-V), the Python bridge, the WASM Component Model. |
| **[0.5]** | 0.5: Cantle UI, a `no_std`-like mode, evaluation of the `io` effect, the Node.js bridge, `Float8`, `Layout`, `@tile`. |
| **[0.6]** | 0.6: game layer, JVM/.NET bridges. |
| **[0.7]** | 0.7: mobile targets. |

**Draft decision (T-01):** The 0.1 grammar **reserves** future-release keywords (`any`, `region`, `actor`, `async`, `await`, `with`, `par`, `reduce`). That is, these words cannot be used as identifiers in 0.1; the 0.1 compiler recognizes these constructs syntactically and produces a "not usable in 0.1" diagnostic. Rationale: to be able to add the grammar of future releases without colliding with 0.1.

### 1.5 Code examples

Code examples are written according to these rules:

- Blocks labelled `cnt` show **valid syntax**. A `// ERROR` comment inside them marks a line that the example **compiler rejects** (the syntax is correct, the semantics are wrong).
- Blocks labelled `cnt,gecersiz` contain **deliberate syntax errors**; they must not be accepted by the grammar.
- Blocks labelled `text` are diagnostic output, terminal commands, or configuration files.
- In the examples, `todo()` (a body not yet written) is used in place of `...`. A `todo()` call in 0.1 is equivalent to `panic("henüz yazılmadı")`.
- The examples preserve the naming in the plan's examples (Turkish identifiers); for naming rules see 2.3.

### 1.6 Terms

The basic terms used in this document are briefly defined below; the full list is in Section 19.

- **Value semantics:** Assigning, passing, or returning a value is logically a copy; in collections this copy is O(1) through copy-on-write (12.6).
- **Borrow:** Temporarily accessing a value without taking ownership; a `let` parameter is a read-only borrow (12.5).
- **Lifetime:** The region of code in which a borrow is valid. In Cantle, lifetimes are **not written**; the compiler infers them (12.11).
- **Move:** Transferring ownership from one variable to another; the source variable is marked "moved" (12.4).
- **Monomorphization:** Producing a separate copy of a generic function for each concrete type; the basis of static dispatch (10.6).
- **Effect:** A capability visible in a function signature (`async`, `grad`, `io`); not in 0.1 (7.12, 16.2).
- **Attribute:** Metadata attached to an item, such as `@noalloc` (14.1).
- **Draft decision (T-xx):** A point the plan left open and this document provisionally decides.
- **Open question (S-xx):** A point the plan left open and this document does not decide; listed in Section 18.

### 1.7 Conformance

1. A **conforming compiler** must implement the normative rules in Sections 2, 3, and 4–15 of this document. A compiler that rejects any `cnt` example (one stated to be valid) is not conforming.
2. A **conforming formatter** (`cantle fmt`) must convert every program permitted by the grammar into a single canonical form; this form follows the newline rule (2.7) and does not produce semicolons.
3. A **conforming lint** (`cantle lint`) implements at least the rules with `L0xxx` codes (17.6).
4. A compiler **must not accept additional syntax** not defined in this document. (Extensions come only through RFCs, added to the language; there are no macros.)
5. A compiler **must not reject syntax defined** in this document; the only exception is constructs whose version marker is outside this release's scope (Section 16).

---
<a id="bolum-2"></a>
## 2. Lexical Structure

This section defines how the character sequence of source code is divided into tokens. The lexical structure supplies the terminal classes (uppercase names) of the grammar in Section 3.

### 2.1 Source Code Encoding

- Source files must be encoded in **UTF-8**. An invalid UTF-8 sequence is a lexical error (`E00xx`).
- A UTF-8 BOM (`U+FEFF`) may appear at the beginning of the file; the compiler ignores it. (Draft decision (T-02): BOMs are allowed; the formatter does not write a BOM.)
- Line endings may be `LF` (`\n`), `CRLF` (`\r\n`), or `CR` (`\r`); all count as a single line ending. The formatter writes `LF`.
- The file extension is `.cnt`. Source file names are written as `snake_case.cnt` (recommended).
- The source file must not contain the `U+0000` (NUL) character; its presence is an error.
- Indentation and whitespace are **not significant** (the language is not indentation-sensitive). The tab (`U+0009`) character counts as a space; the formatter writes indentation as four spaces (recommended).
- Other Unicode whitespace characters (`U+00A0`, `U+200B`, etc.) do **not** count as whitespace in source code; using them is an error (`E00xx`). This is intended to prevent invisible errors caused by copy-and-paste.

### 2.2 Comments

There are four kinds of comments:

| Form | Name | Meaning |
|---|---|---|
| `// text` | line comment | Ignored to the end of the line. |
| `/// text` | doc comment | Attached to the **following item**; `cantle doc` generates documentation from this comment. |
| `//! text` | module doc comment | Written at the beginning of the file (module); it is the module's documentation. |
| `/* text */` | block comment | May span multiple lines; may be **nested** (`/* a /* b */ c */` is a single comment). |

Rules:

- Comments are token separators: `let/*x*/a = 1` and `let a = 1` produce the same token sequence. However, a comment must **not join** two tokens: `a/*x*/b` is two separate `IDENT`s, not `ab`.
- A comment that starts with `/*` and is not closed by the end of the file is an error (`E00xx`).
- Doc comments (`///`, `//!`) are meaningful only at the beginning of an item (before or after attributes); inside a statement, `///` behaves like an ordinary line comment (Draft decision (T-03)).
- The compiler does **not lose** comments: the parser produces a lossless CST (plan §13.2); the formatter and LSP preserve comments.
- The `@fmt(ignore)` attribute keeps an item in a form the formatter will not touch (14.4).

```cnt
// Line comment: this line is ignored.

/// Computes the Euclidean distance between two points.
/// `diger` and `self` have the same type.
fn uzaklik(self, diger: Nokta) -> Float {
    let dx = self.x - diger.x
    let dy = self.y - diger.y
    (dx * dx + dy * dy).sqrt()
}

/* Block comment
   /* nested comment */
   we are still inside the same comment */
fn sabit() -> Int { 42 }
```

### 2.3 Identifiers

An identifier (`IDENT`) is a sequence that begins with a Unicode `XID_Start` (or `_`) and continues with `XID_Continue` characters. Turkish letters (`ç, ğ, ı, İ, ö, ş, ü` and their uppercase counterparts) are within `XID_Start`/`XID_Continue` and may be used in identifiers.

Rules:

- Identifiers are **case-sensitive**: `deger` and `Deger` are different names.
- Comparison is performed according to **Unicode NFC**. If the source is not in NFC, the compiler normalizes it and produces a warning (Draft decision (T-04)). For example, `İ` (U+0130) must be written as a single character; it must not be written as the sequence `I` + combining dot.
- `_` by itself is **not** an identifier; it is a wildcard pattern (9.6). Names such as `_gecici` and `__ic` that begin with an underscore are identifiers; however, names beginning with an underscore are considered "internal use" and are not recommended in public APIs.
- Keywords cannot be used as identifiers. Contextual keywords (`mut`, `null`, `borrow`) count as keywords only in their respective contexts; elsewhere they can be identifiers (for example, `let borrow = 1` is valid; `let null = 1` is invalid because `null` is a literal—see 2.4).
- An identifier may contain at most 255 Unicode scalar values (Draft decision (T-05)).

**Naming conventions (recommended; checked by the formatter/lint):**

| Item | Form | Example |
|---|---|---|
| Types (`struct`, `enum`, `interface`) | `CamelCase` | `Nokta`, `Dikdörtgen`, `FsError` |
| Functions, methods, variables, fields, modules | `snake_case` | `uzaklik`, `kare_adimi`, `toplam_alan` |
| Constants (`const`) | `UPPER_SNAKE` | `MAKS_GENISLIK`, `PI` |
| Type parameters | short `CamelCase` (single letters are common) | `T`, `K`, `V`, `E` |
| Const generic parameters | short `CamelCase` | `N`, `M`, `K`, `B` |
| Package names | `kebab-case` | `cantle-web`, `web-sunucu` |
| File names | `snake_case.cnt` | `ilk_satir.cnt` |

In Turkish naming, uppercase/lowercase folding follows **the letters of the language itself, not English rules**: `Dikdörtgen` is correct; `DikDörtgen` is not recommended (advisory only; not an error).

### 2.4 Keywords

The following table lists all reserved words in the language with their version markers. Words marked "contextual" are keywords only in the specified context.

**Keywords active in 0.1:**

| Word | Where used |
|---|---|
| `fn` | Function, method, interface method, `extern` function definition |
| `let` | Immutable variable binding; read-only borrow parameter/return (`let Nokta`) |
| `var` | Mutable variable binding |
| `struct` | Struct definition |
| `enum` | Enum definition |
| `interface` | Interface definition |
| `impl` | Implementation block (inherent methods or interface implementation) |
| `const` | Constant definition; const generic parameter (`const N: Nat`) |
| `type` | Type alias; associated type (0.3) |
| `use` | Import |
| `mod` | Module declaration |
| `pub` | Visibility (public) |
| `if` | Conditional expression; `if let`; match guard |
| `else` | `if`/`else` branch |
| `match` | Pattern-matching expression |
| `while` | Conditional loop |
| `for` | `for ... in` loop |
| `in` | `for` and `par for` binding |
| `loop` | Infinite loop (draft—see 8.4, T-12) |
| `return` | Early return |
| `break` | Exit from a loop |
| `continue` | Next iteration of a loop |
| `true`, `false` | Boolean literals |
| `self` | Receiver (method) |
| `unsafe` | Unsafe block/function |
| `extern` | Foreign (C ABI) block or function |

**Contextual keywords (0.1):**

| Word | Context |
|---|---|
| `mut` | Only in the `*mut T` pointer type and the `&mut x` borrow expression. An identifier elsewhere. |
| `null` | Only as a raw pointer literal, inside `unsafe` (2.5.8). An identifier elsewhere. |
| `borrow` | Only in a method receiver (`borrow self`), 6.5 and Open question S-02. |

**0.2 and later (reserved in 0.1; included in the grammar, rejected by the compiler):**

| Word | Version | Where used |
|---|---|---|
| `any` | 0.2 | Dynamic interface type: `any Alan` |
| `region` | 0.2 | Region expression: `region g { ... }` |

**0.3 and later (reserved in 0.1):**

| Word | Version | Where used |
|---|---|---|
| `actor` | 0.3 | Actor definition |
| `async` | 0.3 | Asynchronous function/effect |
| `await` | 0.3 | Awaiting a task result (prefix operator) |
| `with` | 0.3 | Effect clause: `-> T with async` |
| `par` | 0.3 | Parallel `for` loop |
| `reduce` | 0.3 | `par for ... reduce` reduction |

**Notes:**

- `c`, `system`, and `js` are **not keywords**: they are written inside a **string literal** as ABI names, as in `extern "c"` (15.2).
- `io` and `grad` are effect names and ordinary identifiers; they acquire a special meaning only after a `with` clause (16.2). `py` is also an attribute argument (`@export(py)`), not a keyword.
- Using these reserved words as identifiers in 0.1 is a syntax error (`E00xx`); writing 0.2/0.3 constructs produces a "not supported in this version" diagnostic (16.5).

### 2.5 Literals

#### 2.5.1 Integer Literals

| Form | Example | Value |
|---|---|---|
| Decimal | `0`, `42`, `1_000_000` | Base 10 |
| Hexadecimal | `0xFF`, `0xdead_beef` | Base 16 |
| Octal | `0o755` | Base 8 |
| Binary | `0b1010_0110` | Base 2 |

- The underscore `_` may appear only **between consecutive digits**: `1_000` is valid; `_1`, `1_`, `1__0`, and `0x_FF` are invalid (syntax error).
- A leading zero does not make a decimal number octal: `0123` is decimal `123` (unlike in C, it is not octal).
- **Type suffix (Draft decision T-06):** Numeric literals may have an optional type suffix: `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`. Example: `42u8`, `0xFFu32`, `1_000i64`. The suffix fixes the type of the literal; if the value does not fit in that type's range, it is a compile error.
- **Default type:** If there is no suffix and the context does not determine a type, an integer literal has type `Int` (i64) (Draft decision (T-07); see Open question S-10).
- If the value does not fit in the target type's range, it is a compile error (`E02xx`).

#### 2.5.2 Decimal (Floating-Point) Literals

- Form: `1.0`, `3.14159`, `1_000.5`, `1e-3`, `2.5E+10`, `1.0f32`.
- The decimal point requires digits on both sides: `1.` and `.5` are invalid. Write `1.0`.
- Exponent notation (`e`/`E`, optional `+`/`-`) may also be used without a decimal point: `1e9`.
- **Type suffix (Draft decision T-08):** `f32` or `f64`. If there is no suffix and the context does not determine a type, the type is `Float` (f64).
- For `Float32`, the suffix is `f32`: `let x = 1.0f32`. (The plan uses the type name `Float32`; the suffix is lowercase.)

#### 2.5.3 Boolean Literals

`true` and `false` — type `Bool`.

#### 2.5.4 Character Literals

- Form: `'a'`, `'ğ'`, `'İ'`, `' '`, `'\n'`.
- A single-quoted literal contains **exactly one** Unicode scalar value. The empty character literal `''` is invalid; multiple scalar values (`'ab'`) are invalid.
- Escape sequences (2.5.6) may also be used in character literals: `'\''`, `'\\'`, `'\u{1F600}'`.
- The type is `Char` (4.4).

#### 2.5.5 String Literals and Interpolation

- Form: `"..."` in double quotes — UTF-8, type `String`.
- Escape sequences: see 2.5.6.
- **Interpolation:** When `{expression}` is written inside a string, `expression` is evaluated and formatted (7.11). Examples: `"Hello, {ad}!"`, `"Total: {a + b}"`, `"Distance: {a.uzaklik(b)}"`.
- **Format specifier:** `{expression:specifier}` supplies formatting control: `"{x:>8.2}"` (right-align, width 8, 2 decimal places). The full table is in 7.11.
- **Escaped braces (Draft decision T-09):** Use `{{` and `}}` to write a literal `{` or `}` in a string; alternatively, use `\{`, `\}`.
- A string literal may span multiple lines; line endings inside it become part of the string as-is (LF/CRLF in the source count as a single `\n`).
- In interpolation, `expression` may be **any expression**; however, because `:` starts a format specifier, a colon cannot be used within the expression (there is no ternary operator anyway, 7.1).
- Interpolation works only in **string** literals, not in raw strings.

```cnt
use std.io.print

fn main() {
    let ad = "dünya"
    let yas = 7
    print("Merhaba, {ad}! Yaş: {yas}")
    print("Ondalık: {3.14159:>8.2}")
    print("Süslü parantez: {{ ve }}")
}
```

#### 2.5.6 Escape Sequences

| Escape | Meaning |
|---|---|
| `\n` | Line feed (U+000A) |
| `\r` | Carriage return (U+000D) |
| `\t` | Tab (U+0009) |
| `\\` | Backslash |
| `\"` | Double quote (inside a string) |
| `\'` | Single quote (inside a character) |
| `\0` | NUL (U+0000) — only in string/character data, not in source code |
| `\xHH` | Byte specified by two hexadecimal digits (U+0000–U+00FF) |
| `\u{H...}` | Unicode scalar value specified by 1–6 hexadecimal digits (`\u{1F600}`) |
| `\{`, `\}` | Interpolation escape: literal brace (T-09) |

An unknown escape (`\q`) is a lexical error. The value inside `\u{...}` must be a Unicode scalar value (surrogate pairs `U+D800–U+DFFF` are not accepted).

#### 2.5.7 Raw String Literals

- Form: `r"..."` or `r###"..."###` — starts with `r`, followed by 0–255 `#` characters and `"`, then the content, and closes with the same number of `#` characters and `"`.
- Raw strings have **no escape sequences** and **no interpolation**; the content is taken as-is. The string ends if the closing sequence (`"###`) is not present in the content.
- Intended for multiline raw strings (embedded C code, regex, JSON).

```cnt
let c_kodu = r#"printf("%d\n", x);"#
let json = r#"{"ad": "Cantle", "surum": 1}"#
```

#### 2.5.8 `null`

`null` is a literal only for raw pointer (`*T`, `*mut T`) types and may be written **only in an `unsafe` context**. In safe code, absence is represented by `Option<T>` (4.10). Using `null` in a safe context is a compile error (`E02xx`).

```cnt
unsafe fn sifirla(p: *mut Int) {
    if p != null { *p = 0 }
}
```

### 2.6 Operators and Punctuation

The following table gives all operator and punctuation tokens in the language. Precedence and associativity rules are in 7.2.

| Token | Name | Usage |
|---|---|---|
| `+` | Addition / unary plus | `a + b`, `+x` |
| `-` | Subtraction / unary minus / negative literal | `a - b`, `-x`, `-1` |
| `*` | Multiplication / raw pointer / dereference | `a * b`, `*T`, `*p` |
| `/` | Division | `a / b` |
| `%` | Remainder | `a % b` |
| `==`, `!=` | Equality / inequality | `a == b` |
| `<`, `<=`, `>`, `>=` | Ordering | `a < b` |
| `&&` | Logical and (short-circuit) | `a && b` |
| `\|\|` | Logical or (short-circuit) / empty closure | `a \|\| b`, `\|\| expression` |
| `!` | Logical not | `!a` |
| `&` | Bitwise and / borrow marker (inout call) / address-of | `a & b`, `f(&x)`, `&ham` |
| `\|` | Bitwise or / closure bar / pattern separator | `a \| b`, `\|x\| x`, `A \| B` |
| `^` | Bitwise exclusive or | `a ^ b` |
| `~` | Bitwise not (unary) | `~a` |
| `<<`, `>>` | Bit shift | `a << 2`, `a >> 1` |
| `=` | Assignment / binding / default value | `x = 1`, `let x = 1`, `ad: String = "a"` |
| `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | Compound assignment | `x += 1` |
| `.` | Field/method access / module path | `a.x`, `a.uzaklik()`, `.kart`, `std.io.print` |
| `::` | Associated item / enum variant separator (type-level) | `List::new`, `Durum::Baslangic` (draft, T-38) |
| `,` | Separator | `f(a, b)` |
| `:` | Type annotation / named argument / label | `x: Int`, `f(a: 1)`, `'etiket:` |
| `->` | Return type / function type | `fn f() -> Int`, `(A) -> B` |
| `=>` | Match arm arrow | `Some(x) => x` |
| `..<` | Range (exclusive end) | `0..<n` |
| `..=` | Range (inclusive end) | `0..=n` |
| `..` | Remainder field/item pattern | `Listele { limit, .. }` |
| `?` | Error propagation operator / dynamic dimension | `f()?`, `Tensor<Float32, [?]>` |
| `@` | Attribute / pattern binding | `@derive(...)`, `x @ 1..=5` |
| `_` | Wildcard pattern / unused binding | `let _ = f()` |
| `'` | Label (loop label) | `'dis: while ...` |
| `(`, `)` | Grouping / call / tuple / type | `f(x)`, `(A, B)` |
| `[`, `]` | Array / indexing / shape | `a[0]`, `[1, 2]`, `[M, N]` |
| `{`, `}` | Block / body / format | `fn f() { }` |
| `;` | **Does not exist** | Semicolons are not in the grammar (2.7). |

### 2.7 Line Endings and the Semicolon Rule

Cantle has block syntax and **no semicolons**; statements are separated by line endings (plan §5.2). This section specifies exactly when a line ending counts as a "statement separator." These rules are draft (Draft decision (T-10)) and will be fixed with conformance tests in 0.1.

**Basic rule:** Inside a block (`{ ... }`), there must be at least one line ending between two statements. Using a semicolon is a syntax error (`E00xx`); the formatter never writes semicolons.

**Cases where line endings are ignored (suppressed):**

1. **Inside parentheses and square brackets:** Line endings inside `(...)` and `[...]` are ignored. Thus, argument lists, tuples, array literals, and shape lists can be split across multiple lines.
2. **After continuation tokens:** A line ending immediately after one of the following tokens is ignored (the expression continues on the next line):
   - binary operators: `+ - * / % == != < <= > >= && || & | ^ << >>`;
   - `,`, `:`, `->`, `=>`, `=`, compound assignment operators;
   - `.`, `::`, `(`, `[`, `@`;
   - keywords: `in`, `if`, `match`, `let`, `var`, `return`, `with`, `else`;
   - closure bar `|` (end of closure parameters);
   - `..<`, `..=`, `..`, `?`.
3. **Before continuation tokens:** A line ending is ignored if it immediately precedes the `.` or `else` token. Thus, chained method calls and `else` can be written at the beginning of a line.
4. **Lines containing comments:** Lines containing only a comment and whitespace do not count as line endings; consecutive line endings are reduced to a single `NL` token.
5. **At the beginning and end of a block:** Line endings immediately after `{` and immediately before `}` are ignored.

**Important distinction — parentheses inside a block:** Even though line endings inside parentheses are ignored, line endings at the block level are **always** separators while inside a `{ ... }` block. For example, the following closure contains two separate statements, even though it is inside parentheses:

```cnt
let cizim = Canvas(size: (240, 140), on_draw: |g| {
    g.clear(theme.background)
    g.line((12.0, 12.0), (228.0, 128.0), stroke: Stroke(width: 2, color: theme.accent))
})
```

**Distinguishing conditions from blocks:** The `{` that follows the condition in an `if`, `while`, or `for` header starts a **block**; it is not a struct literal (3.3). Parentheses are required to use a struct literal in a condition expression: `if (Nokta { x: 1.0, y: 2.0 }).x > 0.0 { ... }`.

**Multiple statements on the same line are forbidden:** `let a = 1 let b = 2` is a syntax error. `let a = 1; let b = 2` is also an error. Single-line blocks are valid: `fn kare(x: Int) -> Int { x * x }`, `if x < 0 { return 0 }`.

### 2.8 Lexical Resolution (Maximal Munch) and Ambiguities

The compiler produces tokens according to the **maximal munch** rule, but context comes into play in a few places:

| Case | Rule |
|---|---|
| `>>` | In expression context, it is the shift operator (`a >> 1`). In a type/generic argument list context, it is split into two `>` tokens: `List<List<Int>>` is valid. The split occurs when constructing the syntax tree (by counting angle-bracket depth); this is the only place where the parser must split a lexical token (3.3). |
| `\|` and `\|\|` | At the **beginning** of an expression, `\|` starts a closure (`\|x\| x + 1`); `\|\|` starts an empty closure (`\|\| 1`). In the middle of an expression, `\|\|` is logical or, and `\|` is the bitwise or operator. In pattern context, `\|` separates an "or pattern." |
| `'` | Starts either a character literal (`'a'`, `'\n'`) or a loop label (`'dis:`). If a single character followed by `'` occurs after `'`, it is a character; if an identifier followed by `:` occurs after `'`, it is a label. |
| `.` and `..` | Maximal munch: try `..=` and `..<` first; then `..`; finally `.` and `.` followed by a number (tuple access `t.0`). `0..<n` is correct; `0.. < n` is not. |
| `.` followed by an integer | `demet.0` is tuple element access. `x.0` does not conflict with `0.5`: `0.5` is a decimal literal, while `x.0` is access. |
| `-` followed by a number | `-1` is not a **negative literal**, but `1` with unary minus applied (exception: in patterns, `-1` counts as a single negative integer pattern, 9.6). |
| `r"` | A raw string starts when the letter `r` is immediately followed by `"` or `#`; `r` by itself is an identifier. |
| Keywords | A keyword is not split even when an identifier starts with it: `iff` is an identifier, not `if f`. |
| `/*` | A comment starts when `/` is followed by `*`; `a/*b` is not division. Whitespace is required for `a / *p` (division and dereference). |

---

<a id="bolum-3"></a>
## 3. Full EBNF Grammar

### 3.1 Notation

The grammar is written in extended Backus–Naur form (EBNF):

| Notation | Meaning |
|---|---|
| `=`, `;` | Rule definition and end of rule |
| `\|` | Alternative |
| `{ x }` | Zero or more `x` |
| `[ x ]` | Zero or one `x` |
| `( x )` | Grouping |
| `"x"` | Lexical token (terminal) |
| `UPPER` | Lexical token class (`IDENT`, `INT_LIT`, `NL` …) |
| `(* ... *)` | Comment |

The terminal classes (`IDENT`, `INT_LIT`, `FLOAT_LIT`, `STRING_LIT`, `RAW_STRING_LIT`, `CHAR_LIT`, `LABEL`, `NL`) are defined in Section 2. `NL` in the grammar is the "statement-separating newline" token produced **after** the suppression rules in 2.7.

### 3.2 Grammar

The block below is **identical** to the `docs/reference/grammar.en.ebnf` file; the two copies must be updated together on every change.

```ebnf
(* ============================================================================
   Cantle — Grammar (EBNF)
   Version: draft 0.1 (Cantle 0.1 "Spark" target)
   Document: Cantle Language Reference Draft, Section 3
   ----------------------------------------------------------------------------
   NOTATION
     =        definition
     ;        end of rule
     |        alternative
     { x }    zero or more x
     [ x ]    zero or one x
     ( x )    grouping
     "x"      lexical token (terminal)
     UPPER    lexical token class (see the terminal table below)

   LEXICAL TOKEN CLASSES (as regular expressions)
     IDENT            Identifier starting with Unicode XID_Start (or "_"),
                      continuing with XID_Continue characters. Source must be in
                      NFC form. Example: deger, ışık, Dikdörtgen, Çıkış.
     INT_LIT          [0-9] ( [0-9_]* [0-9] )?
                      | "0x" [0-9a-fA-F] ( [0-9a-fA-F_]* [0-9a-fA-F] )?
                      | "0o" [0-7] ( [0-7_]* [0-7] )?
                      | "0b" [01] ( [01_]* [01] )?
                      followed by an optional type suffix:
                      ("i8"|"i16"|"i32"|"i64"|"u8"|"u16"|"u32"|"u64")
     FLOAT_LIT        [0-9] [0-9_]* "." [0-9] ( [0-9_]* [0-9] )?
                      [ ("e"|"E") ["+"|"-"] [0-9] ( [0-9_]* [0-9] )? ]
                      | [0-9] [0-9_]* ("e"|"E") ["+"|"-"] [0-9] ( [0-9_]* [0-9] )?
                      followed by an optional type suffix: ("f32"|"f64")
     STRING_LIT       "..." — contains escape sequences and {expression} interpolation
     RAW_STRING_LIT   r"..." or r###"..."### (0–255 "#" characters; no interpolation)
     CHAR_LIT         'c' or an escape sequence; a single Unicode scalar value
     LABEL            "'" IDENT — only in the context of 'label: and break/continue
     NL               one or more newlines (produced only after the suppression
                      rules in 2.7; consecutive newlines and lines that contain
                      only comments become a single NL)
     EOF              end of file

   KEYWORDS (written as terminals)
     fn let var struct enum interface impl const type use mod pub
     if else match while for in loop return break continue
     true false self unsafe extern
     -- 0.2 and later (included in the grammar in this draft; the compiler rejects them):
     any region
     -- 0.3 and later:
     actor async await with par reduce
     -- contextual keywords: mut, null, borrow
     -- (ABI names "c", "system", "js" are string literals; effect
     --  names io, grad and the attribute name py are ordinary identifiers)

   COMMENTS
     // ... to end of line                (comment)
     /// ... doc comment                  (attached to an item)
     //! ... module doc comment
     /* ... */ nested block comment
   ============================================================================ *)

(* ---------------------------------------------------------------- Program -- *)

program        = nls [ item { NL item } ] nls ;
nls            = { NL } ;

item           = { attribute nls } item_kind ;

item_kind      = fn_item
               | struct_item
               | enum_item
               | interface_item
               | impl_item
               | const_item
               | type_item
               | use_item
               | mod_item
               | extern_block
               | test_item
               | bench_item
               | actor_item ;

attribute      = "@" IDENT [ "(" [ attr_args ] ")" ] ;
attr_args      = attr_arg { "," attr_arg } [ "," ] ;
attr_arg       = [ IDENT ":" ] ( IDENT | literal | "-" INT_LIT ) ;

(* ------------------------------------------------------------- Attribute -- *)

(* ------------------------------------------------------------- Functions -- *)

fn_item        = [ "pub" ] [ "unsafe" ] [ "async" ] [ "extern" STRING_LIT ]
                 "fn" IDENT [ generic_params ] "(" [ params ] ")"
                 [ "->" return_type ] [ effect_clause ] block ;

params         = param { "," param } [ "," ] ;
param          = self_param
               | [ "let" | "inout" | "sink" ] pattern ":" param_type ;
self_param     = [ "let" | "borrow" | "inout" | "sink" ] "self" ;
param_type     = [ "let" | "inout" ] type ;
return_type    = [ "let" | "inout" ] type ;

generic_params = "<" generic_param { "," generic_param } [ "," ] ">" ;
generic_param  = [ "const" ] IDENT [ ":" bounds ] ;
bounds         = bound { "+" bound } ;
bound          = IDENT ;

effect_clause  = "with" effect_name { "+" effect_name } ;
effect_name    = IDENT ;

(* --------------------------------------------------------------- Structs -- *)

struct_item    = [ "pub" ] "struct" IDENT [ generic_params ]
                 "{" nls [ struct_fields ] nls "}" ;
struct_fields  = struct_field { "," nls struct_field } [ "," ] ;
struct_field   = { attribute nls } [ "pub" ] IDENT ":" type [ "=" expr ] ;

(* ----------------------------------------------------------------- Enums -- *)

enum_item      = [ "pub" ] "enum" IDENT [ generic_params ]
                 "{" nls [ variants ] nls "}" ;
variants       = variant { "," nls variant } [ "," ] ;
variant        = { attribute nls } IDENT [ variant_payload ] ;
variant_payload= "(" [ variant_fields ] ")" | "{" [ variant_fields ] "}" ;
variant_fields = variant_field { "," nls variant_field } [ "," ] ;
variant_field  = { attribute nls } [ "pub" ] ( IDENT ":" type | type ) ;

(* ------------------------------------------------------------ Interfaces -- *)

interface_item = [ "pub" ] "interface" IDENT [ generic_params ]
                 [ ":" bounds ] "{" nls { interface_member nls } "}" ;
interface_member = { attribute nls } ( interface_fn | associated_type ) ;
interface_fn   = [ "async" ] "fn" IDENT [ generic_params ]
                 "(" [ params ] ")" [ "->" return_type ] [ effect_clause ]
                 [ block ] ;
associated_type= "type" IDENT [ ":" bounds ] ;          (* 0.3 *)

(* -------------------------------------------------------- Implementations -- *)

impl_item      = "impl" [ generic_params ] type [ "for" type ]
                 "{" nls { impl_member nls } "}" ;
impl_member    = { attribute nls } fn_item ;

(* --------------------------------------------------- Constants and aliases -- *)

const_item     = [ "pub" ] "const" IDENT ":" type "=" expr ;
type_item      = [ "pub" ] "type" IDENT [ generic_params ] "=" type ;

(* ------------------------------------------------------ Modules and imports -- *)

use_item       = [ "pub" ] "use" use_path [ "as" IDENT ] ;
use_path       = IDENT { "." IDENT } [ "." "*" ] ;
mod_item       = [ "pub" ] "mod" IDENT [ "{" nls { item nls } "}" ] ;

(* ----------------------------------------------------------- C FFI block -- *)

extern_block   = [ "pub" ] "extern" STRING_LIT "{" nls { extern_fn nls } "}" ;
extern_fn      = { attribute nls } "fn" IDENT "(" [ params ] ")"
                 [ "->" return_type ] [ effect_clause ] ;

(* ---------------------------------------------------------- Test and bench -- *)

test_item      = "test" STRING_LIT block ;
bench_item     = "bench" STRING_LIT block ;

(* ---------------------------------------------------------- Actor (0.3) -- *)

actor_item     = "actor" IDENT "{" nls { actor_member nls } "}" ;
actor_member   = { attribute nls } ( ( "let" | "var" ) IDENT ":" type [ "=" expr ]
                                     | fn_item ) ;

(* ------------------------------------------------------------ Statements -- *)

block          = "{" nls [ stmt { NL stmt } ] nls "}" ;

stmt           = { attribute nls } stmt_kind ;
stmt_kind      = let_stmt
               | expect_stmt
               | expr [ assign_op expr ] ;
let_stmt       = ( "let" | "var" ) pattern [ ":" type ] [ "=" expr ] ;
expect_stmt    = "expect" expr [ "," expr ] ;
assign_op      = "=" | "+=" | "-=" | "*=" | "/=" | "%="
               | "&=" | "|=" | "^=" | "<<=" | ">>=" ;

(* ------------------------------------------------------------- Expressions -- *)

expr           = range_expr ;

range_expr     = or_expr [ range_op or_expr ] ;
range_op       = "..<" | "..=" ;

or_expr        = and_expr { "||" and_expr } ;
and_expr       = compare_expr { "&&" compare_expr } ;

compare_expr   = bitor_expr [ compare_op bitor_expr ] ;
compare_op     = "==" | "!=" | "<" | "<=" | ">" | ">=" ;

bitor_expr     = bitxor_expr { "|" bitxor_expr } ;
bitxor_expr    = bitand_expr { "^" bitand_expr } ;
bitand_expr    = shift_expr { "&" shift_expr } ;
shift_expr     = add_expr { shift_op add_expr } ;
shift_op       = "<<" | ">>" ;
add_expr       = mul_expr { add_op mul_expr } ;
add_op         = "+" | "-" ;
mul_expr       = unary_expr { mul_op unary_expr } ;
mul_op         = "*" | "/" | "%" ;

unary_expr     = unary_op unary_expr | postfix_expr ;
unary_op       = "!" | "-" | "+" | "~" | "*" | "&" [ "mut" ] | "await" ;

postfix_expr   = primary { postfix_op } ;
postfix_op     = "." IDENT [ generic_args ]
               | "::" IDENT [ generic_args ]
               | "::" generic_args                  (* turbofish: collect::<List<Int>>() *)
               | "." INT_LIT
               | "(" [ args ] ")" [ block ]
               | "[" [ expr_list ] "]"
               | "?" ;

primary        = literal
               | enum_shorthand
               | "(" [ expr { "," expr } [ "," ] ] ")"
               | "[" [ array_items ] "]"
               | block
               | if_expr
               | match_expr
               | while_expr
               | for_expr
               | loop_expr
               | labeled_expr
               | par_for_expr
               | closure_expr
               | unsafe_expr
               | region_expr
               | struct_lit
               | path_expr
               | "return" [ expr ]
               | "break" [ LABEL ] [ expr ]
               | "continue" [ LABEL ]
               | "self" ;

path_expr      = IDENT [ generic_args ] { "::" IDENT [ generic_args ] } ;
enum_shorthand = "." IDENT ;
struct_lit     = path_expr "{" nls [ struct_lit_fields ] nls "}" ;
struct_lit_fields = struct_lit_field { "," nls struct_lit_field } [ "," ] ;
struct_lit_field  = IDENT [ ":" expr ] | ".." expr ;

args           = arg { "," arg } [ "," ] ;
arg            = [ "let" | "inout" | "sink" ] [ IDENT ":" ] expr ;   (* mode-prefixed argument: ECS query parameters (draft) *)
expr_list      = expr { "," expr } [ "," ] ;

array_items    = expr { "," expr } [ "," ] | expr ";" expr ;

(* ------------------------------------------------------------- Control flow -- *)

if_expr        = "if" condition block [ "else" ( if_expr | block ) ] ;
condition      = "let" pattern "=" expr | expr ;

match_expr     = "match" expr "{" nls [ match_arms ] nls "}" ;
match_arms     = match_arm { [ "," ] nls match_arm } [ "," ] ;
match_arm      = pattern [ "if" expr ] "=>" expr ;

while_expr     = "while" condition block ;
for_expr       = "for" pattern "in" expr block ;
loop_expr      = "loop" block ;                               (* draft *)
labeled_expr   = LABEL ":" ( while_expr | for_expr | loop_expr ) ;  (* draft: 'dis: for ... *)
par_for_expr   = "par" "for" par_bind { "," par_bind }
                 ( block | "reduce" expr assign_op expr ) ;   (* 0.3 *)
par_bind       = pattern "in" expr ;

unsafe_expr    = "unsafe" block ;
region_expr    = "region" IDENT block ;                       (* 0.2 *)

closure_expr   = "|" [ closure_params ] "|" expr
               | "||" expr ;
closure_params = closure_param { "," closure_param } [ "," ] ;
closure_param  = pattern [ ":" type ] ;

(* --------------------------------------------------------------- Patterns -- *)

pattern        = or_pattern ;
or_pattern     = single_pattern { "|" single_pattern } ;      (* draft *)
single_pattern = "_"
               | literal
               | "-" INT_LIT
               | "(" [ pattern { "," pattern } [ "," ] ] ")"
               | "[" [ pattern_items ] "]"
               | path_expr [ "(" [ pattern { "," pattern } [ "," ] ] ")" ]
               | path_expr "{" nls [ field_patterns ] nls "}"
               | IDENT "@" single_pattern                     (* draft *)
               | range_pattern ;                              (* draft *)
pattern_items  = pattern { "," pattern } [ "," ]
               | ".." ;
field_patterns = field_pattern { "," nls field_pattern } [ "," ] ;
field_pattern  = IDENT [ ":" pattern ] | ".." ;
range_pattern  = literal ( "..<" | "..=" ) literal ;

(* ------------------------------------------------------------------ Types -- *)

type           = fn_type | base_type ;
fn_type        = [ "extern" STRING_LIT ] "fn" "(" [ type { "," type } [ "," ] ] ")"
                 [ "->" type ] [ effect_clause ] ;
base_type      = "(" [ type { "," type } [ "," ] ] ")"
               | pointer_type
               | "any" bounds                                 (* 0.2 *)
               | "impl" bounds                                (* 0.3 *)
               | path_type ;
pointer_type   = "*" [ "mut" ] type ;
path_type      = IDENT [ generic_args ] { "." IDENT [ generic_args ] } ;

generic_args   = "<" generic_arg { "," generic_arg } [ "," ] ">" ;
generic_arg    = type | shape_arg | literal | "-" INT_LIT ;
shape_arg      = "[" shape_dim { "," shape_dim } [ "," ] "]" ;
shape_dim      = IDENT | INT_LIT | "?" ;

(* --------------------------------------------------------------- Literals -- *)

literal        = INT_LIT | FLOAT_LIT | STRING_LIT | RAW_STRING_LIT | CHAR_LIT
               | "true" | "false" | "null" ;

(* ============================================================================
   END
   ============================================================================ *)
```

### 3.3 Ambiguity resolution rules

EBNF alone does not settle all parsing decisions. The following 13 rules **require** how the parser resolves these ambiguities (Draft decision (T-11)). These rules are verified in 0.1 with conformance tests.

1. **A `{` after a condition is a block.** A `{` following the header of `if`, `while`, `for`, or `match` always starts the body block; it is not interpreted as a struct literal. If a struct literal is needed in the condition, parentheses are required: `if (Nokta { x: 1.0, y: 2.0 }).x > 0.0 { ... }`.
2. **`if` in a `match` guard.** An `if` in a `match` arm is a **guard**, not an `if let`; the guard's condition ends before `{` or `=>`.
3. **`if let`.** If `let` comes immediately after the word `if`, this is an `if let` expression; even if `let` is a variable name (e.g. `if let == 3`), `let` is a keyword and `if let` is parsed.
4. **Splitting `>>`.** In type position (after `:`, after `as`, inside type arguments, after `->`), `>>` counts as two separate `>` tokens; thus `List<List<Int>>` is valid. In expression position, `>>` is the shift operator. A `>` immediately after the closing of a type list stays a shift in expression context: `(a as List<Int>) >> 1`.
5. **Type arguments in expression position.** To give a type argument inside an expression, the turbofish form is required: `bos_liste::<Int>()`. `bos_liste<Int>()` is parsed as a comparison and leads to an error (T-60). On paths (`a::b`) and associated items reached with `::` (`List::<Int>::new()`), angle brackets can be used directly.
6. **Unary and binary operators.** `-`, `*`, `&`, `!`, `~` are unary when they appear at the **start** of an expression (or after another operator, `(`, `,`, `=>`, `=`, `return`, and similar delimiters), and binary when they follow an expression. `&` in unary position is address-of/borrow, in binary position it is bitwise AND.
7. **Closure bars.** At the start of an expression, `|` begins a closure parameter list (`|x| ...`), and `||` begins a parameterless closure (`|| ...`). The closure body extends to the end of the expression between the opening `|` and the closing `|`; the body may contain the `|` operator because after the parameter list `|` closes only once: `|a| a | 1` is valid (`a | 1` is the body).
8. **`|` in patterns.** In pattern context, `|` separates "or patterns"; its scope extends to the next `=>`, `if`, `,`, `)`, or `}` token. The `|` operator cannot be used in patterns.
9. **`..` and `..=` ranges.** In expression context, `a..<b` and `a..=b` are two-ended ranges. `a..` (no upper bound) is valid only in indexing and a `for` header (`a[1..]`, `for i in 1..`). In pattern context, `..` is the "remaining elements" wildcard, not a range.
10. **Label and character literal.** If `'` is followed by a single scalar value and `'`, it is a character literal; if `'` is followed by an identifier and `:`, it is a label. `'a'` is a character; `'a:` is a label. Labels are valid only at the start of a loop (`'ad: while ...`) and in `break 'ad` / `continue 'ad` position.
11. **Closures and following blocks.** If `{` follows a call (`f(a, b)`) in the same expression, it is a **trailing closure** argument (6.8): `f(a) { |x| x }` = `f(a, |x| x)`. `if`, `while`, `for`, `match`, and blocks starting with `{` are outside this rule: `if koşul { ... }` is a block, not a closure argument.
12. **The `?` operator.** `?` following an expression (postfix) is the error propagation operator. Inside square brackets in type form (`Tensor<Float32, [?]>`) it is a dynamic dimension. The two positions do not conflict.
13. **`else` binding.** `else` always binds to the nearest unmatched `if`. In `if a { if b { x } else { y } }`, the `else` belongs to the inner `if`.

### 3.4 Version markers

The grammar also includes constructs that are not active in 0.1. These are distinguished by version markers; the 0.1 compiler parses these constructs but rejects them with a "not supported in this release" diagnostic (16.5).

| Construct | Version | Status in 0.1 |
|---|---|---|
| `any Interface` type (4.14) | 0.2 | Parsed; `E01xx` "not supported in this release" |
| `region name { ... }` expression, `Arena<T>`, `Id<T>` (12.14) | 0.2 | Parsed; rejected |
| `Tensor<...>` type, tensor literals, `@gpu`, `grad`, `with grad` (4.15, 16.3) | 0.4 | Parsed; rejected |
| `async fn`, `.await`, `with async`, `actor`, `par for`, `Task<T>` (16.2) | 0.3 | Parsed; rejected |
| `Send`, `Sync` interfaces, `Mutex`, `Cell`, `Atomic` (12.18) | 0.3 | Parsed; rejected |
| `loop` and labeled loops (8.4) | 0.1 (draft) | Active (T-12); whether `loop` will be permanent is open in S-01 |
| `borrow self` receiver (6.5) | 0.1 (draft) | Active; equivalent to `self` (T-31, S-02) |
| Associated types (`type Name;` inside, 4.19) | 0.3 | Parsed; rejected |
| `type Name = ...` type alias | 0.1 | Active |

**Rule:** Reserved keywords (2.4) cannot be used as identifiers in 0.1. Code that resembles a version-marked construct but has another valid parse is accepted with that parse (e.g. `any` remains usable as a variable name: `let any = 1` is valid, because `any` is a keyword only in type position).

---
<a id="bolum-4"></a>
## 4. Types

### 4.1 Overview of the type system

Cantle's type system is **static**, **nominal**, and **based on value semantics** (plan §6). Every expression has exactly one type at compile time; types are not erased at runtime (generics are monomorphized, plan §7.6). The following principles apply to all types:

- **Value semantics are the default.** When you write `let b = a`, `b` receives the value of `a`; when one changes, the other is unaffected. For large data, the compiler defers copying through **copy-on-write** (12.6).
- **`let` bindings are immutable.** `var` is required to change their value (5.1).
- **There are no hidden copies.** A large value is copied either through an explicit `.clone()` call or by moving the value; moves occur in `let`/`var` bindings, `sink` parameters, and `return` (12.5).
- **Absence is represented by `Option<T>`, errors by `Result<T, E>`.** `null` exists only for `unsafe` raw pointers (2.5.8).
- **Types belong to three families:** primitive types (4.2–4.6), compound types (tuples, arrays, collections, functions, ranges, tensors), and user-defined types (`struct`, `enum`, `interface`, 9–10).

Type notation:

| Type | Notation |
|---|---|
| Named type | `Nokta`, `String`, `Int` |
| Generic type | `List<Int>`, `Map<String, Nokta>`, `Result<(), FsError>` |
| Tuple | `(Int, String)`, `()` |
| Array | `Array<Int, 3>` |
| Function | `fn(Int, String) -> Bool` |
| Borrowed type | `let Nokta`, `inout Nokta` (only in parameter and return positions, 4.12) |
| Raw pointer | `*u8`, `*mut u8` (only in `unsafe`, 12.16) |
| Dynamic interface (0.2) | `any Alan` |
| Tensor (0.4) | `Tensor<Float32, [B, T]>` |

### 4.2 Primitive types

| Type | Bits | Range / value set | Default |
|---|---|---|---|
| `Bool` | 8 | `true`, `false` | — |
| `Int` | 64 | −2⁶³ … 2⁶³−1 (i64) | Default for integer literals |
| `Int8`, `Int16`, `Int32`, `Int64` | 8/16/32/64 | Two's-complement signed | `Int64` = `Int` |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | 8/16/32/64 | 0 … 2ⁿ−1 | — |
| `Float` | 64 | IEEE-754 double precision (f64) | Default for floating-point literals |
| `Float32` | 32 | IEEE-754 single precision | — |
| `Char` | 32 | A Unicode scalar value (0 … 0x10FFFF, excluding the surrogate range) | — |
| `String` | — | UTF-8 text (4.5) | — |

**Short aliases (Draft decision (T-14)):** The names `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64` are **exact aliases** for the `Int8` … `UInt64` types; they are defined in 0.1 because the plan's examples use short names such as `List<u8>` and `*u8`. `f32` and `f64` are used **only as literal suffixes**; the type names are written `Float32` and `Float`.

**Notes:**

- `Char` is a 32-bit Unicode scalar value (Draft decision (T-18)); it has the same size as `u32` but is a distinct type, so explicit conversion is required.
- `Bool` is a 1-byte type, not a 1-bit type; `List<Bool>` does not perform bit packing (0.1).
- `Int` is always 64 bits regardless of platform; there is no platform-dependent integer type like `isize`/`usize` (the use of `Nat` for a size type is discussed in Open question S-10).

### 4.3 Numeric behavior

**Arithmetic.** The operators `+`, `-`, `*`, `/`, `%` operate on two numbers of the same type and produce a result of the same type; there is **no** implicit conversion between different types (`Int` + `Int32` is an error; `x.to_int32()` is required).

**Integer division.** For integers, `/` truncates toward zero (`-7 / 2 == -3`), and `%` carries the sign of the dividend (`-7 % 2 == -1`). Division by zero and `MIN / -1` overflow are runtime errors (panics).

**Overflow (Draft decision (T-61)).** In 0.1, integer overflow is **checked**: overflow causes a panic in both debug and release builds. Wrapping and saturating arithmetic are performed through explicit methods: `x.wrapping_add(y)`, `x.saturating_add(y)`, `x.checked_add(y) -> Option<Int>`, `x.overflowing_add(y) -> (Int, Bool)`. Whether overflow changes to wrapping in release mode is an Open question in S-10; the language must resolve this question by 1.0.

**Floating point.** IEEE-754 semantics apply: `NaN`, `+∞`, `-∞`, `-0.0` exist. `NaN == NaN` is **false**; use `x.is_nan()` for comparison. Therefore, `Float` and `Float32` do **not implement** the `Eq` and `Ord` interfaces (Draft decision (T-15)); they cannot be used as keys in `Map<Float, T>`. For floating point, the `%` operator calculates the remainder (`fmod` semantics, T-16). Floating-point division by zero does not panic; it returns the IEEE result (`∞`/`NaN`).

**Conversions.**

| Conversion | Method | Loss behavior |
|---|---|---|
| Widening integer (`Int8` → `Int`) | `x.to_int()` | Lossless |
| Narrowing integer (`Int` → `Int8`) | `x.to_int8()` | **Saturating** (Draft decision (T-43)): out-of-range values are clamped to the limit |
| Integer → floating point | `x.to_float()` | Rounding for integers larger than 53 bits |
| Floating point → integer | `x.to_int()` | Truncates toward zero; saturates if out of range |
| Preserving the bit pattern | `x.to_bits()`, `Float::from_bits(u64)` | Bit-for-bit |
| Checked (`Option`) | `x.try_to_int8()` | `None` if out of range (Draft decision (T-17)) |

The `as` keyword **does not exist** in 0.1 (Open question S-09); all numeric conversions are performed with explicit methods. This prevents silent loss.

```cnt
fn ornek() -> Int {
    let a: Int = 300
    let kucuk = a.to_int8()          // saturating: 127
    let denetimli = a.try_to_int8()  // None
    let f = 3.9.to_int()             // 3 (truncates toward zero)
    let toplam = kucuk.to_int() + f
    toplam
}
```

### 4.4 `Bool` and `Char`

- `Bool` has two values: `true`, `false`. `&&` and `||` short-circuit; `!` is the NOT operator. An `if`/`while` condition can be **only `Bool`**; an integer cannot be used as a truth value (`if 1 { }` is an error).
- `Char` is a single Unicode scalar value. Comparison is by code point; `Char` implements `Eq` and `Ord`.
- On `Char`: `is_alphabetic()`, `is_numeric()`, `is_whitespace()`, `is_uppercase()`, `is_lowercase()`, `to_uppercase() -> Char`, `to_lowercase() -> Char`, `to_int() -> Int` (code point), `Char::from_int(n: Int) -> Option<Char>`.
- There is no implicit conversion between `Char` and `String`: `let s = 'a'.to_string()` requires an explicit call (or `"{c}"` interpolation).

### 4.5 `String`, `StringView` and `StringBuilder`

**`String`** — owned, growable, UTF-8-encoded text. It is one of the three text types in plan §7.3.

- It always contains valid UTF-8. Byte access is performed with the `s.bytes()` iterator; `s[i]` **indexing does not exist** (Draft decision (T-19)), because a UTF-8 character can occupy 1–4 bytes and indexing is not O(1). Character access is performed with the `s.chars()` iterator, and slice access with `s.slice(bas: Int, son: Int) -> StringView` (byte positions; boundaries must be character boundaries).
- The `+` operator is **not defined** for `String` (Draft decision (T-41)); concatenation is performed with `.append(...)` (inout) or `StringBuilder`. Writing `s1 + s2` is a compile error.
- Common methods: `len() -> Int` (bytes), `char_count() -> Int`, `is_empty() -> Bool`, `contains(desen: StringView) -> Bool`, `starts_with`, `ends_with`, `find`, `split(ayirici: Char) -> List<String>`, `trim() -> StringView`, `to_uppercase() -> String`, `to_lowercase() -> String`, `parse_int() -> Option<Int>`, `repeat(n: Int) -> String`, `clone() -> String`.
- Text literals have type `String` (`"abc"`); the compiler places literals in static data and may defer copying (12.6).

**`StringView`** — a borrowed, immutable view of a `String` (or raw UTF-8 memory). `let StringView` is used as a parameter type; it does not own the data, and copying it is cheap (pointer + length).

- There is an implicit conversion from `String` to `StringView`: a `String` can be passed to a parameter that expects `StringView` (the compiler borrows it). The reverse is not available.
- The lifetime of `StringView` is inferred by the compiler; it cannot outlive the `String` it borrows from (12.11).
- `StringView` is copied into an owned `String` with `.to_string()`.

**`StringBuilder`** — an owned buffer for building text piece by piece. `StringBuilder::new()`, `b.push(parca: StringView)` (inout), `b.push_char(c: Char)`, `b.push_fmt(...)`? In 0.1, formatting is done with interpolation: `b.push("{ad}: {yas}")`; `b.build() -> String` (sink) returns the final text. Plan §7.3 lists these three types as “the three text types” (lifetime details remain open in Open question S-31).

```cnt
use std.io.print

fn birlestir(parcalar: List<String>) -> String {
    var b = StringBuilder::new()
    for (i, p) in parcalar.iter().enumerate() {
        if i > 0 { b.push(", ") }
        b.push(p)
    }
    b.build()
}

fn main() {
    let s = birlestir(["elma", "armut", "kiraz"])
    print("{s} — {s.len()} bayt")
}
```

### 4.6 Unit type and `Never`

- **Unit type `()`**: its only value is `()`. It is the return type of functions that do not return a value (if no return type is written, the default is `()`, T-24). It is also written as an empty tuple; it is used as the success value in types such as `Result<(), Hata>`.
- **`Never`**: a type with no values. It is the type of expressions that never return normally: `return`, `break`, `continue`, `panic(...)`, `todo()`, `unreachable()`. `Never` converts to every type (empty type, bottom type): the expression `if x > 0 { x } else { panic("negatif") }` has type `Int`. `Never` cannot be the type of a variable and cannot be written as a function return type (0.1 draft; writing `-> Never` produces `E02xx`).

### 4.7 Tuples

A tuple is a compound value containing ordered, fixed-size elements of different types: `(Int, String, Bool)`. The empty tuple `()` is the unit type. There is **no** one-element tuple (`(Int)` is `Int` in parentheses).

- Elements are accessed with `d.0`, `d.1` ... A tuple index must be an integer literal.
- Tuples can contain 2 to 12 elements (Draft decision (T-20)); use a struct for more elements.
- Tuples can be copied, moved, compared (a tuple implements `Eq`/`Ord` if its elements do), and destructured with a pattern: `let (x, y) = nokta`.
- Tuple types are structurally equal: `(Int, String)` is the same type everywhere.

```cnt
fn bolum(a: Int, b: Int) -> (Int, Int) {
    (a / b, a % b)
}

fn ornek() -> Int {
    let (bolum, kalan) = bolum(17, 5)
    let d = (1, "iki", true)
    if d.2 { bolum + kalan } else { 0 }
}
```

### 4.8 `Array<T, N>` — fixed-size array

`Array<T, N>` is a homogeneous array of `N` elements in contiguous memory, with a fixed size. `N` is a **const generic** parameter (`Nat`, a non-negative integer constant) and is known at compile time.

- Notation: `Array<Int, 3>`, `Array<u8, 16>`. The size is part of the type: `Array<Int, 3>` and `Array<Int, 4>` are different types.
- Literal: `[1, 2, 3]` (when the expected type is `Array<Int, 3>`). The repeat form `[0; 64]` **is not in the 0.1 draft** (Open question S-30); use `Array::filled(0)` for a 64-element zero array (in a const context, write `[0, 0, 0, ...]` explicitly or `const SIFIRLAR: Array<u8, 64> = [0, 0, ...]`).
- `len() -> Int` is a compile-time constant. `a[i]` is bounds-checked; out-of-bounds access panics (the compiler checks constant indices).
- It has value semantics: `let b = a` copies the array (the compiler may defer the copy, 12.6); elements of a `var` array are mutable (`a[0] = 1`).
- It resides on the stack (12.2); very large arrays are moved to the heap with `Box<Array<...>>` or `List<T>`.
- `Array<T, N>` implements `Iterable<T>` when `N` is known; iterate with `for x in dizi`.

```cnt
fn toplam(d: Array<Int, 4>) -> Int {
    var t = 0
    for x in d { t += x }
    t
}

fn ornek() -> Int {
    var d: Array<Int, 4> = [1, 2, 3, 4]
    d[0] = 10
    toplam(d)
}
```

### 4.9 Collections: `List<T>`, `Map<K, V>`, `Set<T>`

Collections are growable, owned types that live on the heap (`std.collections`). They all have **value semantics**: copying is deferred through copy-on-write; `Shared<...>` is required for a shared mutable collection (12.12).

| Type | Meaning | Example |
|---|---|---|
| `List<T>` | Ordered, indexable, dynamic array | `List<Int>`, `List<String>` |
| `Map<K, V>` | Dictionary with `Eq + Hash` keys | `Map<String, Int>` |
| `Set<T>` | Set of `Eq + Hash` elements | `Set<Int>` |

**Common rules:**

- Literal notation is `[a, b, c]` and `{k: v, ...}`; create an empty collection with `List::new()`, `Map::new()`, `Set::new()` (or `[]`, `{}` with inference from the expected type) (T-13: the type of an array literal is `Array` or `List` according to the expected type).
- A `Map` key must implement `Eq` + `Hash`; `Float` cannot be a key (T-15).
- Iterate with `for x in k` (see 12.10 for ownership/borrow rules); if an index is needed, use `k.iter().enumerate()` (T-47: `inout` iterator elements are mutable bindings).
- Standard method signatures are in Open question S-42; common names in the 0.1 draft are below.

**`List<T>`:** `push(sink deger: T)` (moves the element; it cannot be used afterward, S-38), `pop() -> Option<T>`, `insert(i: Int, sink deger: T)`, `remove(i: Int) -> T`, `get(i: Int) -> Option<T>`, `first() -> Option<T>`, `last() -> Option<T>`, `len() -> Int`, `is_empty() -> Bool`, `clear()`, `contains(x: let T) -> Bool`, `iter()`, `iter_mut()`, `sort()` (`T: Ord`), `sort_by(karsilastir: fn(let T, let T) -> Int)`, `reverse()`, `slice(bas: Int, son: Int) -> List<T>` (copy), `reserve(n: Int)`, `capacity() -> Int`, `extend(...)`, `filter(...)`, `map(...)` (on iterators, 4.9.1).

**`Map<K, V>`:** `insert(sink k: K, sink v: V) -> Option<V>`, `get(k: let K) -> Option<V>`, `get_mut(k: let K) -> Option<inout V>`, `remove(k: let K) -> Option<V>`, `contains_key(k: let K) -> Bool`, `len() -> Int`, `is_empty() -> Bool`, `keys()`, `values()`, `entries()` (iterators), `clear()`.

**`Set<T>`:** `insert(sink x: T) -> Bool`, `contains(x: let T) -> Bool`, `remove(x: let T) -> Bool`, `len() -> Int`, `union`, `intersection`, `difference`, `iter()`.

#### 4.9.1 Iterators (`Iterable<T>`, `Iterator<T>`)

In 0.1, the iterator protocol is a **concrete** interface (Draft decision (T-25); associated types do not exist until 0.3, 4.19):

```cnt
interface Iterator<T> {
    fn next(inout self) -> Option<T>
}

interface Iterable<T> {
    fn iter(self) -> Iterator<T>
}
```

- The expression `for x in deger` calls `deger.iter()` if `deger` implements `Iterable<T>` and iterates until `next()` returns `None`.
- Adapters are methods on `Iterator<T>`: `map(f: fn(T) -> U) -> Iterator<U>`, `filter(f: fn(let T) -> Bool) -> Iterator<T>`, `take(n: Int)`, `skip(n: Int)`, `enumerate() -> Iterator<(Int, T)>`, `zip(...)`, `chain(...)`, `rev()` (on a double-ended iterator), `collect<C: FromIterator<T>>() -> C` (`collect::<List<Int>>()`).
- Consuming methods: `count() -> Int`, `sum() -> T` (`T: Add`), `fold<A>(baslangic: A, f: fn(A, T) -> A) -> A`, `for_each(f: fn(T))`, `any(f: fn(T) -> Bool) -> Bool`, `all(...) -> Bool`, `find(f) -> Option<T>`, `position(f) -> Option<Int>`, `min()`, `max()`, `to_list() -> List<T>`.
- `iter_mut()` / `inout` iterator: yields elements as mutable bindings (T-47): `for x in list.iter_mut() { x.alan = 0 }` (here `x` is an `inout` binding; assignment changes the element itself).
- It is lazy: `map`/`filter` do not compute immediately; `collect`, `for`, or a consuming method executes them. In 0.1, borrow rules apply to chains that consume iterators concurrently (12.10).

```cnt
use std.io.print

fn ornek(liste: List<Int>) -> Int {
    let ciftler = liste.iter().filter(|x| x % 2 == 0).map(|x| x * x).collect::<List<Int>>()
    let t = ciftler.iter().fold(0, |a, x| a + x)
    print("Kare toplamı: {t}")
    t
}
```

### 4.10 `Option<T>` and `Result<T, E>`

These are the language's absence and error types; they are defined as `enum`s in the standard library (plan §7.4). Both derive `@derive(Eq, Clone, Show)` (if `T`/`E` implement the appropriate interfaces).

```cnt
enum Option<T> {
    Some(T),
    None,
}

enum Result<T, E> {
    Ok(T),
    Err(E),
}
```

**`Option<T>` methods:** `is_some()`, `is_none()`, `unwrap() -> T` (panics), `unwrap_or(alternatif: T) -> T`, `unwrap_or_default() -> T` (`T: Default`), `map<U>(f: fn(T) -> U) -> Option<U>`, `and_then<U>(f: fn(T) -> Option<U>) -> Option<U>`, `or(alternatif: Option<T>) -> Option<T>`, `filter(f: fn(let T) -> Bool) -> Option<T>`, `ok_or<E>(hata: E) -> Result<T, E>`, `as_ref() -> Option<let T>`.

**`Result<T, E>` methods:** `is_ok()`, `is_err()`, `unwrap() -> T` (panics), `unwrap_or(alternatif: T) -> T`, `unwrap_err() -> E`, `map<U>(f: fn(T) -> U) -> Result<U, E>`, `map_err<F>(f: fn(E) -> F) -> Result<T, F>`, `and_then<U>(f: fn(T) -> Result<U, E>) -> Result<U, E>`, `ok() -> Option<T>`, `err() -> Option<E>`, `context(mesaj: StringView) -> Result<T, Hata>` (11.5).

**Why is there no `expect` method?** `expect` is a keyword (`expect kosul`, in a test body, 8.5 and 14.6); therefore, a method named `expect(...)` is **not defined** on `Option`/`Result` (Draft decision; S-42). For a panic with a message, call `panic("...")` with `match` or `if let`; for a panic without a message, `unwrap()` is available (11.2).

- `Option` and `Result` are **value types**; the values inside them are stored inline, with no extra heap allocation.
- The `?` operator can be used only in functions that return `Option` or `Result` (7.8, 11.3).
- `Option<T>` automatically inherits `T`'s `Eq`/`Ord`/`Hash` implementations; `None` is less than `Some(x)` (derived ordering: first by variant order).
- `?` converts an `Err(e)` value to the error type of the enclosing function through the `From` interface (plan §15.2: “`?` conversions (`From`)”): if the enclosing function returns `Result<U, E2>`, `E2` must implement `From<E1>`. If `From` is not implemented, it is a compile error; explicit conversion is done with `.map_err(...)` (S-29).

### 4.11 Function types

A function type has the form `fn(Parameters) -> Return`: `fn(Int, String) -> Bool`, and for a parameterless function, `fn() -> ()` (abbreviated `fn()`).

- A function type consists of **named functions** (function items, static methods) and **non-capturing closures**. Capturing closures have their own anonymous types (6.7) and do not expect `fn(...)`; if a closure captures nothing, it converts to an `fn(...)` type.
- Parameter modes are not written in a function type: not `fn(inout Nokta)`, but `fn(Nokta) -> ()`. Borrow and `inout` information is determined at the call site; a function type is a value type and can be copied (pointer-sized).
- The `fn(...)` type implements `Send` and `Sync` (12.18, 0.3).
- Foreign C functions have type `extern "c" fn(...)` and are called only inside `unsafe` (15.4).

```cnt
fn uygula(f: fn(Int) -> Int, x: Int) -> Int {
    f(x)
}

fn kare(x: Int) -> Int { x * x }

fn ornek() -> Int {
    uygula(kare, 5)            // 25
    uygula(|x| x + 1, 5)       // 6 — non-capturing closure converts to fn(Int) -> Int
}
```

### 4.12 Ownership types: `let T`, `inout T`, `sink T`

The parameter type specifies **how a value is passed** to a function (plan §6.2). These three forms are valid only in parameter and return type positions; they cannot be written as variable types (they must not be confused with the `let`/`var` binding keywords in 5.1).

| Mode | Notation | Meaning | At call |
|---|---|---|---|
| Borrow (read-only) | `x: let T` (short: `x: T`) | The caller owns it; the function reads it but cannot store it | `f(&a)` or `f(a)` — both are valid; the compiler borrows if needed |
| Borrow (mutable) | `x: inout T` | The function can modify the value in place | `f(&a)`; `a` must be `var` |
| Ownership | `x: sink T` | The function takes ownership; the caller's value is consumed | `f(a)`; `a` cannot be used afterward |

- Writing `T` in a parameter type is the same as `let T`; the default mode is **borrow**.
- A `sink` parameter **moves** a value: the caller cannot use the value again. Inside `sink`, the value behaves like a local `var`; the `sink` value can be returned with `return` (the `tuket` example in plan §6.2).
- An `inout` parameter cannot be bound to another variable or stored; it is valid only for the duration of the call (Open question S-37: the scope of an `inout` parameter and whether it can escape).
- Writing `let T` as a return type means **returning a borrow**; the returned borrow must be tied to a parameter that it borrows from (12.11, Open question S-05). A `sink T` return type means transferring ownership and is the same as writing `T`.

```cnt
fn uzunluk(liste: let List<Int>) -> Int { liste.len() }     // reads, does not copy
fn ekle(inout liste: List<Int>, x: Int) { liste.push(x) } // modifies in place
fn tuket(sink liste: List<Int>) -> List<Int> { liste }    // takes ownership and returns it

fn ornek() -> Int {
    var l: List<Int> = [1, 2]
    ekle(&l, 3)
    let l2 = tuket(l)   // l can no longer be used
    uzunluk(l2) + l2.len()
}
```

### 4.13 Ranges

Range expressions are written with `..<` (exclusive end) and `..=` (inclusive end): `0..<n`, `0..=255`, `'a'..='z'`.

- The range types are named `Range<T>` (exclusive) and `RangeInclusive<T>` (inclusive), where `T: Ord` (the names are drafts; they may also be a single type). Ranges implement `Iterable<T>`: `for i in 0..<n { ... }`.
- `a..<b` may be empty (`b <= a`); in this case, the iterator produces no elements.
- Ranges are used in `List` slicing (`l[1..<3]` → a copy of `List<T>`) and in `match` patterns (in the 0.1 draft, only integer/character range patterns; S-15).
- The open-ended form `a..` is valid only in indexing (`l[2..]`) and in a `for` header (`for i in 1..`).

### 4.14 `any` — dynamic interface type (0.2)

The `any Interface` type holds any value that implements the interface through type erasure; calls are made through a virtual table (vtable). **It belongs to version 0.2**; if written in 0.1, it produces an `E01xx` “not supported in this version” diagnostic (3.4).

- `let x: any Alan = daire` — valid if `Daire` implements `Alan`.
- `any Alan` is not `Send`; sharing across threads will require bounds such as `any Alan + Send` in 0.3 (Open question S-24).
- In 0.1, **generics** (monomorphized, 10.6) and closed sets using `enum` are used instead of dynamic dispatch (plan §7.6).

### 4.15 Tensor types (0.4)

`Tensor<Element, [Dimensions...]>` — multidimensional, contiguous arrays for numerical computation and `grad` (0.4). **It belongs to version 0.4.**

- `Tensor<Float32, [B, T]>` — two-dimensional; `Tensor<Float32, [?]>` — dynamic dimension (shape is determined at runtime).
- Used with the `@gpu` attribute and `with grad` effects (16.3); a shape mismatch is caught at compile time with `E0501` (17.3).
- In 0.1, these types are parsed but rejected; 0.1 users use `Array`/`List` for numerical work.

### 4.16 Type aliases and `Self`

**Alias:** `type Mesafe = Float`, `type Sonuc<T> = Result<T, Hata>`. An alias does **not create** a new type; it only gives another name. An alias has module scope and can be made public with `pub type` (Open question S-13: whether aliases are considered equivalent in interfaces).

**`Self`:** Refers to the type itself inside an `impl` or `interface` block. `impl Nokta { fn sifir() -> Self { Nokta { x: 0.0, y: 0.0 } } }` (Draft decision (T-23)). Inside an interface, `Self` refers to the type implementing the interface: `interface Karsilastir { fn karsilastir(self, diger: Self) -> Int }`.

### 4.17 Type inference

Types do not have to be written everywhere; the compiler infers the type in the following places (plan §7.2, §13.1):

| Place | Source of inference |
|---|---|
| `let x = expression` | Type of `expression` |
| Closure parameters | Expected function type; otherwise, call/context |
| Generic function call | From argument types (and expected return type) |
| Expression after `?` | Return type of the enclosing function |
| Literals | Context; otherwise, defaults (`Int`, `Float`) |
| `Vec`/`List` literals | Expected type (T-13); otherwise, `List<T>` |
| Loop variable | The `T` of `Iterable<T>` |
| Return type (block-bodied `fn`) | **Not inferred** (T-24): if omitted, it is `()`. Open question S-06. |

Rules:

- Inference is **local and flow-sensitive**; the compiler sees the entire function body, but cannot infer the function's return type from callers (the return type must be written for mutually recursive functions).
- If a type remains ambiguous, an error (`E02xx`) is produced; `let x = List::new()` cannot be written, and `let x: List<Int> = List::new()` is required.
- A type annotation always **takes precedence over** inference; a mismatch is an error.

### 4.18 Value types and standard interfaces

Every type (including primitive types) can implement the following interfaces. They are defined in `std.core` and can be automatically derived with `@derive(...)` (9.7).

| Interface | Meaning | Derivable |
|---|---|---|
| `Eq` | `fn eq(self, diger: Self) -> Bool` — equivalence relation | Yes |
| `Ord` | `fn cmp(self, diger: Self) -> Int` (`-1`, `0`, `1`); requires `Eq` | Yes |
| `Hash` | `fn hash(self) -> UInt64`; requires `Eq` | Yes |
| `Clone` | `fn clone(self) -> Self` — explicit deep copy | Yes |
| `Default` | `fn default() -> Self` — default value | Yes |
| `Show` | `fn show(self) -> String` — human-readable format (`{}`) | Yes |
| `Format` | `fn format(self, belirtec: StringView) -> String` — format specifier (`{:>8.2}`) | No (manual) |
| `From` | `fn from(deger: T) -> Self` — conversion (including error conversion with `?`, 11.3) | No (manual) |
| `Error` | `fn message(self) -> String` — error message (11.6) | No (manual) |
| `Num` | `+`, `-`, `*`, `/` operations (primitive numbers) | No |
| `Drop` | `fn drop(inout self)` — destructor (12.15) | No (manual) |
| `Send`, `Sync` | 0.3 marker interfaces (12.18) | Automatic |
| `Drop` | `fn drop(inout self)` — destructor (12.15) | No (manual) |

- `Eq` and `Ord` must be **consistent**: if `a == b`, then `a.cmp(b) == 0` must hold (recommended; the compiler does not check this).
- `Float`/`Float32` do not implement `Eq` and `Ord` (T-15). `Map`/`Set` keys require `Eq + Hash`.
- Every type that implements `Show` can be written with `{}` in interpolation; when a format specifier (`{:>8.2}`) is provided, `Format` is required (7.11). If a type that does not implement `Show` is written with `{}`, it is a compile error (`E02xx`); there is no fallback to another format.
- `Clone` is an **explicit** copy: no copy occurs without calling `let b = a.clone()` (except for copy-on-write deferral, 12.6).
- There is **no** `Copy` interface: small values (numbers, `Bool`, `Char`, tuples) are copied trivially by the compiler; for user-defined types, copying is always explicit.

### 4.19 Associated types (0.3)

In 0.3, interfaces can declare associated types: `interface Iterator { type Item; fn next(inout self) -> Option<Item> }` (plan §7.6). Associated types **do not exist** in 0.1 (T-25); the iterator protocol is written with a type parameter as `Iterator<T>` (4.9.1). If the 0.1 compiler sees `type Ad;` inside an `interface`, it produces `E01xx`.

`where` clauses (Open question S-13) and type inference will be extended along with associated types; this is one of the major language changes in 0.3.

---

<a id="bolum-5"></a>
## 5. Variables, Immutability, Shadowing, Scope and Drop Order

### 5.1 `let` and `var`

In Cantle, variables are bound with two keywords (plan §5.1):

- **`let`** — immutable binding. Its value cannot be changed after binding, and it cannot be passed as `inout`. This is the language's **default**; every value that will not change must be bound with `let`.
- **`var`** — mutable binding. Its value can be reassigned, its fields/elements can be changed, and it can be passed as `inout`.

```cnt
let pi = 3.14159        // immutable
var sayac = 0           // mutable
sayac += 1              // valid
// pi = 3.0             // ERROR: assignment to immutable binding (E03xx)
```

Rules:

- A `let` binding is immutable, but it does not claim that the value it binds is **deeply** immutable: a `let liste: List<Int>` binding cannot be passed as `inout` and `liste.push(...)` cannot be called, but if a copy of `liste` is `var`, it can be modified. (By value semantics, the contents of `let liste` are not shared; another `var` binding cannot affect it.)
- `let`/`var` is a **binding**, not an assignment: writing it a second time with the same name creates a new binding (shadowing) (5.4); it does not change the old binding.
- A `var` binding cannot be read before it has been initialized (5.3).
- `let`/`var` is a **statement** (separated by a line inside a block), not an expression; it has no value.

### 5.2 Type annotation

Form: `let name: Type = expression`, `var name: Type = expression`. A type annotation is optional; when written, it must match the type of the expression **exactly** (there are no implicit conversions).

```cnt
let n: Int = 42
let kesir: Float = 1.5
let bos: List<Int> = []
let nokta: Nokta = Nokta { x: 1.0, y: 2.0 }
```

A type annotation is **required** in the following cases: (a) when the type of the expression cannot be inferred from context (`let l: List<Int> = List::new()`), (b) when the literal's type is to differ from the default (`let x: Int8 = 5`), (c) it is recommended for readability in public APIs.

### 5.3 Initialization requirement

Every `let`/`var` binding must receive an initial value **where it is defined** (Draft decision (T-26)):

```cnt
let a = 1          // valid
// var b: Int      // ERROR: no initial value (E03xx)
// b = 2
```

The "define first, assign later" pattern does **not exist** in 0.1 (Open question S-07). When conditional initialization is needed, the value is bound directly because `if` is an **expression**:

```cnt
let sinir = if ayarlar.buyuk { 100 } else { 10 }
```

A value to be accumulated in a loop is bound with an initial value: `var toplam = 0`.

### 5.4 Shadowing

Writing a new `let`/`var` with the same name in the same scope or an inner scope **shadows** the previous binding. Shadowing is used to change the type (e.g. `Int` → `String`) or convert a value, and is **recommended**:

```cnt
fn ornek(girdi: String) -> Int {
    let girdi = girdi.trim()          // new binding: StringView (trim returns a view)
    let uzunluk = girdi.len()          // StringView.len() -> Int
    let uzunluk = uzunluk.to_float()   // type changed: Float
    uzunluk.to_int()
}
```

- The shadowed binding is **destroyed** (its owned resource is released, T-28) at the moment the new binding is created, because the new binding occupies the same name and the old value is no longer accessible.
- Shadowing can turn a `let` binding into `var` and vice versa; immutability cannot be changed through shadowing: `let x = 1; var x = 2` creates a new variable; it does not change the old `x`.
- Each iteration in a loop body is a new scope; a `let` binding inside the loop is destroyed at the end of the iteration.
- Shadowing is not valid for defining a **second `fn`/`struct`** with the same name in the same scope (items are not shadowed; a duplicate definition is an error).

### 5.5 Scope and lifetime

- The scope of a binding extends to the **end of the block** in which it is defined (inclusive). A block is a body written with `{ ... }` (function body, `if`/`else` branch, loop body, `unsafe` block, `region` block, bare block).
- When a block ends, the bindings in scope are **destroyed in reverse order** (the last bound is destroyed first; fields are destroyed in declaration order — Open question S-26).
- The same destruction order applies when exiting a block early with `return`, `break`, `continue`, or `?`.
- A block is an **expression**; its final expression (ending with a newline and followed by `}`) is the value of the block (7.1). `let x = { let a = 1; a + 1 }` is invalid (no semicolon); the correct form is:

```cnt
let x = {
    let a = 1
    a + 1
}   // x == 2
```

- Borrows cannot outlive their scope: a borrow assigned to a variable cannot live longer than that variable's scope (12.11). The compiler checks this through scope analysis; explicit lifetime notation is not available.

### 5.6 Move and copy

What happens in the binding `let b = a` depends on the type of `a`:

| Type of `a` | Behavior | `a` afterward |
|---|---|---|
| Primitive (`Int`, `Float`, `Bool`, `Char`) | Trivial copy (the value is copied) | Usable |
| Tuple, `Array`, small `struct` (primitive fields only) | The value is copied | Usable |
| Owned types (`String`, `List`, `Map`, `Set`, `Box`, `Shared`, `StringBuilder`, user types) | **Move**: ownership passes to `b` | **Unusable** (`E03xx`: use of moved value) |
| Borrowed type (`let T`) | Borrow is copied (pointer copy) | Usable (if borrow rules are followed) |

```cnt
let s1 = "merhaba".to_string()
let s2 = s1              // move
// print(s1)             // ERROR: s1 was moved
let s3 = s2.clone()      // explicit copy: both are independent
print("{s2} {s3}")       // valid
```

- Rebinding a variable does not revive a moved value; assigning a new value gives it new ownership: `var s = "a".to_string(); let t = s; s = "b".to_string(); print(s)` is valid (the assignment gives `s` a new owned value).
- A moved value cannot be used in a loop; if a move is needed inside a loop, use `.clone()` or a borrow (a `let T` parameter).
- A field inside a moved value can also be moved: `let ad = kisi.ad` (`kisi` becomes partially moved; `kisi` as a whole is no longer usable, but its remaining fields are usable — partial move).
- Copy-on-write (12.6): the compiler **defers** the copy of large values in `let b = a`; the two variables share the same memory, and the copy is made only when one attempts to modify it (only a `var` can be modified). This does not change observable behavior.

### 5.7 Borrowing: `&x`

To pass a variable to an `inout` parameter, use `&` at the call site: `ekle(&liste, 3)`. For `let` (read-only) parameters, `&` is optional: `uzunluk(&ad)` and `uzunluk(ad)` are the same; the formatter writes it without `&` (recommended).

```cnt
fn artir(inout x: Int) { x += 1 }

fn ornek() -> Int {
    var n = 41
    artir(&n)        // n == 42
    n
}
```

Rules:

- `&` can borrow only a **variable** (or a mutable place expression: `&dizi[0]`, `&nokta.x`, `&liste.ilk`); you cannot mutably borrow a temporary expression as `inout`: `artir(&(1 + 2))` is an error (`E03xx`).
- A `let` binding cannot be passed as `inout` with `&` (`E03xx`: an immutable binding cannot be mutably borrowed).
- **Aliasing conflict:** The same variable can be borrowed at the same time either by multiple read-only borrows or by **one** `inout` borrow; the two cannot coexist. The rule is checked statically by the compiler (12.9).
- An `&` expression produces a **borrowed type** (`inout T`); the borrow lives for the duration of the call (or the scope in which it is bound).

```cnt
fn ornek2() -> Int {
    var l: List<Int> = [1, 2, 3]
    let r = &l            // r: inout List<Int> borrow (mutable borrow type is a draft)
    // ekle(&l, 4)        // ERROR: l is already borrowed (E03xx)
    r.len()
}
```

> **Note:** A variable of borrowed type (`let r = &l`) is valid in the 0.1 draft, but is rarely used; borrows are usually passed directly as call arguments.

### 5.8 Constants (`const`)

Constants are values computed at compile time and defined at the **module level**:

```cnt
const PI: Float = 3.141592653589793
const MAKS_GENISLIK: Int = 1024
const ANAHTAR: String = "cantle-2026"     // String constants are supported in 0.1 (draft)
```

- Form: `const NAME: Type = expression`. The type is **required** (no inference), and the name SHOULD be `UPPER_SNAKE`.
- A constant expression must be **computable at compile time**: literals, other constants, basic arithmetic, `if`/`match`, `const fn` (not in 0.1, Open question S-21), and type constructors. Runtime calls (such as `std.io.print`, or operations that allocate on the heap such as `List::new()`) cannot be used in a constant expression.
- `const` cannot be defined **inside a function** (Draft decision (T-30)); use `let` for a value that does not change inside a function. This avoids conceptual confusion between a "constant" and an "immutable local".
- Constants can be made public with `pub const`. Constants have no memory; they are copied where they are used (value semantics).
- `const` is also a const generic parameter (`N: Nat` in `Array<Int, N>`; 9.9).

### 5.9 Assignment is a statement

Assignments such as `x = expression` and `x += expression` are **statements** (of type `()`), not expressions:

- `let a = (b = 1)` is invalid; `if x = 1 { }` is invalid (there is no assignment in a condition; write `==`).
- The **left-hand side** of an assignment expression is a mutable place: a `var` variable, field (`nokta.x = 1.0`), array element (`d[i] = 0`), indexed collection (`l[0] = 5`), raw pointer target (`*p = 1`, `unsafe`).
- Compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`) mean `x = x op y`; the right-hand side is evaluated once.
- Assignment to a `let` binding is a compile error (`E03xx`). Reassigning the same value (`x = x`) does not produce a warning (Draft decision (T-27)).
- By value semantics, assignment **copies/moves**: when `a = b` is written, if `b` is an owned value, it is moved (and cannot be used afterward); if it is primitive, it is copied. To preserve `b`, use `a = b.clone()`.

### 5.10 Common mistakes

| Mistake | Diagnostic | Solution |
|---|---|---|
| `let x = 1` followed by `x = 2` | `E03xx`: assignment to immutable binding | Use `var x = 1` |
| `var x: Int` (without an initial value) | `E03xx`: missing initial value | Provide the initial value at the definition |
| Using a moved variable | `E03xx`: moved value | `.clone()` or borrow it |
| Passing a `let` variable as `inout` with `&` | `E03xx`: cannot borrow immutably as mutable | Make it `var` |
| Using `&x` and `x` at the same time | `E03xx`: aliasing conflict | Separate the usage periods |
| `const` inside a function | `E00xx`/`E03xx`: syntax | Use `let` |
| Separating two lines with a semicolon | `E00xx`: unexpected `;` | Remove the semicolon |

---

<a id="bolum-6"></a>
## 6. Functions

### 6.1 Definition form

```text
fn name(Parameters) -> ReturnType {
    statements
    final_expression
}
```

- It starts with the `fn` keyword, followed by the name, a parenthesized parameter list, an optional `-> ReturnType`, and a brace-delimited body.
- The body is a **block** (expression); its final expression is the return value (6.3).
- A single-expression body has the same form: `fn kare(x: Int) -> Int { x * x }`.
- Functions are **top-level items** (defined inside a module). Functions cannot be defined inside functions (Draft decision (T-32)); use a closure (6.7) if a local helper is needed.
- Naming: `snake_case` is recommended.
- Functions are private to the module by default; write `pub fn` to make one public (13.4).

```cnt
/// Calculates the area of the rectangle.
fn alan(en: Float, boy: Float) -> Float {
    en * boy
}

fn main() {
    let a = alan(3.0, 4.5)
    if a > 10.0 { std.io.print("büyük: {a}") }
}
```

### 6.2 Parameters

Form: `name: Type`, separated by commas; a comma **may** follow the last parameter (trailing comma). The parameter type must **always** be written; it is not inferred.

- Parameter names can also be used as named arguments in a call (6.6).
- Parameters are immutable bindings (like `let`); they cannot be reassigned in the body. Use `inout` (6.4) to modify them. (A `sink` parameter can be used like `var` in the body.)
- Using the `_` prefix for unused parameters is recommended: `_kullanilmayan: Int`.
- Default parameter values do **not exist** in 0.1 (Open question S-07).

### 6.3 Return type and `return`

- If no return type is written, it is `()` (Draft decision (T-24)); the compiler does **not infer** the return type from the body (Open question S-06).
- The **final expression** in a function's body is its return value. `return` is used only for **early** returns:

```cnt
fn isaret(x: Int) -> Int {
    if x < 0 { return -1 }
    if x > 0 { return 1 }
    0
}
```

- The type of a `return expression` expression is `Never` (4.6). A bare `return` returns `()` and is used only in a function whose return type is `()`.
- Return values are subject to ownership rules: returning an owned local value **moves** it (valid); to return a value borrowed from a parameter, the return type must be `let T`, and the borrow is tied to the parameter (12.11).
- If `return` is used inside a closure, it returns from the **closure**, not the enclosing function (Draft decision (T-33)).
- In a function whose return type is `()`, the final expression must be `()`. An error is reported if the final expression produces a value (`E02xx`: expected `()`, found `Int`). There is no such thing as discarding the final expression with a semicolon; to discard a value, write `let _ = expression` (5.4).

### 6.4 Parameter modes

| Mode | Syntax | At call site | Meaning |
|---|---|---|---|
| Borrow (read-only, default) | `x: T` or `x: let T` | `f(x)` / `f(&x)` | Reads; cannot store or return the value (the parameter borrow can be returned, 12.11) |
| Mutable borrow | `x: inout T` | `f(&x)` | Modifies in place; `x` must be `var` |
| Ownership | `x: sink T` | `f(x)` | Takes ownership; the caller's value is consumed |
| Receiver (method) | `self`, `inout self`, `sink self`, `borrow self` | `o.m()` | 6.5 |

```cnt
fn doldur(inout tampon: List<Int>, deger: Int, adet: Int) {
    var i = 0
    while i < adet {
        tampon.push(deger)
        i += 1
    }
}

fn topla(sink liste: List<Int>) -> Int {
    var t = 0
    for x in liste { t += x }
    t
}

fn ornek() -> Int {
    var l: List<Int> = []
    doldur(&l, 7, 3)
    topla(l)        // l was moved
}
```

### 6.5 Methods and `self` receivers

Methods are defined inside an `impl` block (9.10, 10.6). The first parameter is `self` and has four forms:

| Receiver | Meaning | Call |
|---|---|---|
| `self` | Read-only borrow (for value types, a borrow rather than a copy of the value) | `o.m()` — `o` can be `let` or `var` |
| `inout self` | Mutable borrow | `o.m()` — `o` must be `var` |
| `sink self` | Takes ownership (consuming method) | `o.m()` — `o` is moved |
| `borrow self` | Equivalent to `self` (Draft decision (T-31); Open question S-02) | `o.m()` |

- `self` is a **named** parameter; it is accessed in the body with `self.field`. `self` cannot be rebound; even with `inout self`, writing `self = other` is not allowed.
- In a method that takes `inout self`, `self.x = 1` modifies the field.
- Receiverless (associated) functions are `fn`s inside `impl` whose first parameter is not `self`, and are called with `Type::name(...)`: `Nokta::sifir()` (Draft decision (T-38): type-level associated items and enum variants use `::`; fields/methods of values and module paths use `.` — `std.io.print`, `geo.Nokta`. This distinction is Open question S-04).
- `impl` blocks can be written only in the **module** where the type is defined (Draft decision (T-37)); methods cannot be added to foreign types (except through extension interfaces in 10.7).

```cnt
struct Sayac {
    deger: Int,
}

impl Sayac {
    fn yeni() -> Sayac { Sayac { deger: 0 } }        // associated function

    fn artir(inout self) {                            // modifies
        self.deger += 1
    }

    fn oku(self) -> Int { self.deger }                // reads
    fn al(sink self) -> Int { self.deger }            // consumes
}

fn ornek() -> Int {
    var s = Sayac::yeni()
    s.artir()
    s.artir()
    let son = s.oku()
    s.al() + son
}
```

### 6.6 Named arguments

Arguments can be named in a call in the form `name: value`:

```cnt
fn dikdortgen_ciz(genislik: Int, yukseklik: Int, renk: Renk, dolgu: Bool) { todo() }

fn ornek() {
    dikdortgen_ciz(120, 80, renk: kirmizi, dolgu: true)
    dikdortgen_ciz(genislik: 120, yukseklik: 80, renk: kirmizi, dolgu: false)
}
```

Rules:

- Named arguments come **after positional arguments** (Draft decision (T-34)); `f(a: 1, 2)` is invalid.
- Named arguments must be written **in parameter order** (Draft decision (T-35)); the order cannot be mixed up (Open question S-17).
- Positional and named arguments can be mixed in a call, but each parameter is supplied once; missing or extra arguments are errors.
- Using a named argument makes the parameter name **part of the API**; changing a parameter name is a breaking change (recommended: treat parameter names in `pub` APIs as documented).
- Closures do not have named arguments (they have no parameter names).

### 6.7 Closures (anonymous functions)

Form: `|parameters| expression`, `|| expression` (no parameters), or `|parameters| { statements }` with a block body. A closure's return type is **not written**; the type is inferred from the body.

```cnt
let iki_kat = |x: Int| x * 2
let toplam = |a: Int, b: Int| { a + b }
let sabit = || 42
let yazdir = |x| { std.io.print("deger: {x}") }   // parameter type is inferred from context
```

- Parameter types can be inferred when they are given in a context expecting a closure; otherwise, they must be written.
- If the body is a single expression, `{}` is not needed; if it has multiple statements, `{}` is required and the final expression is the return value.
- **Capture:** A closure captures surrounding variables **by borrow** (Draft decision (T-36); plan §6.4: "closure ... captures by borrow"). No capture list is written; the compiler infers which variables are captured.
  - A variable used read-only is borrowed read-only; a modified variable is borrowed as `inout` (the enclosing variable must be `var`).
  - The closure's borrows are valid **as long as the closure is called**; if the closure is stored in a variable, the borrows live until the scope of that variable.
- **Escaping closure:** A closure returned outside its scope or placed in a struct cannot outlive the variables it captures; owned capture (the `move` keyword) does **not exist** in 0.1 (Open question S-18). Use a named function (`fn(...)`) or a type with a `sink` parameter for a function that needs to escape.
- `return` inside a closure returns from the closure (T-33). `break`/`continue` inside a closure can belong only to a loop inside the closure, not an outer loop.
- A closure's type is anonymous; it is a movable value and cannot be copied. It converts to an `fn(...)` type only if it captures nothing (4.11). Since generic parameters can take only interface bounds (6.9), a parameter for "any closure" is written as `fn(...)` in 0.1 and called with non-capturing closures; passing a capturing closure as a parameter is addressed by Open question S-18.

```cnt
fn uygula<T>(x: T, f: fn(T) -> T) -> T { f(x) }

fn ornek() -> Int {
    var sayac = 0
    let artir = || {
        sayac += 1
        sayac
    }
    let sonuc = uygula(10, |x| x + 1)   // non-capturing closure: fn(Int) -> Int
    artir()
    sonuc + sayac
}
```

> **Warning:** The `artir` closure borrows `sayac` as `inout`. Reading `sayac` elsewhere in the same scope or capturing it in another closure causes an aliasing conflict (`E03xx`) as long as `artir` lives, even when `artir` is not called: it holds the borrow. The borrow's scope is the scope in which the closure is bound.

### 6.8 Trailing closure

If a function's **last parameter** is a closure (a function type or anonymous closure), it can be supplied in the call as a `{ ... }` block outside the parentheses (rule 11 in 3.3):

```cnt
fn tekrarla(adet: Int, is: fn(Int)) {
    var i = 0
    while i < adet {
        is(i)
        i += 1
    }
}

fn ornek() {
    tekrarla(3) { |i| std.io.print("adım {i}") }
    // equivalent: tekrarla(3, |i| std.io.print("adım {i}"))
}
```

- A trailing closure requires **omitting** the final argument inside the parentheses; both cannot be supplied.
- A closure inside the parentheses is written in the `|x| ...` form; the same form is used for a trailing closure.
- **Named** closure arguments such as `Canvas(size: (240, 140), on_draw: |g| { ... })` are not affected by the trailing-closure rule; they remain inside the parentheses (example in 2.7).

### 6.9 Generic functions

```cnt
fn kimlik<T>(x: T) -> T { x }
fn cift<A, B>(a: A, b: B) -> (A, B) { (a, b) }
fn en_buyuk<T: Ord>(a: T, b: T) -> T { if a.cmp(b) >= 0 { a } else { b } }
```

- Type parameters are comma-separated inside `<...>`; each can optionally take an interface bound (`T: Ord`). Multiple bounds are written with `+`: `<T: Eq + Hash>` (bound syntax is a draft; 10.6).
- **Monomorphization:** A generic function is compiled separately for each distinct type argument (plan §7.6). No type information is carried at runtime; `any` (4.14) is not available until 0.2.
- Type arguments are inferred at the call site: `kimlik(5)`. To provide one explicitly, use turbofish: `kimlik::<Int>(5)` (T-60; `::<>` is required because `<...>` in expression position would be confused with comparison).
- Inside generic functions, only methods of interfaces in the bounds can be called on `T`; with no bounds, only move/copy/borrow operations can be performed.
- Const generics are also supported: `fn sifir_dizi<N: Nat>() -> Array<Int, N> { ... }` — the body can compute with `N` (for `Array` in 0.1; 9.9).

### 6.10 No overloading

Two functions with the same name cannot be defined in the same module, even if their number/types of parameters differ: `E02xx` "duplicate definition". Use a different name (`yaz_int`, `yaz_float`) for different behavior or use an interface method (10.6). Methods also cannot be defined twice with the same name in the same `impl` block.

### 6.11 Recursion

Functions can call themselves; mutual recursion is allowed within a module (declaration order does not matter). When no return type is written, recursion is assumed to return `()`; the return type **must be written** for a recursive function that returns a value.

Cantle does **not guarantee tail-call optimization** (Draft decision (T-46)); deep recursion can cause a stack overflow (panic). Large loops are written with `while`/`for` (recommended).

```cnt
fn faktoriyel(n: Int) -> Int {
    if n <= 1 { return 1 }
    n * faktoriyel(n - 1)
}
```

### 6.12 Foreign function declarations

Functions linked to the C ABI are declared in an `extern "c"` block and called only inside `unsafe` (15.2):

```cnt
extern "c" {
    fn abs(girdi: Int32) -> Int32
}

fn mutlak(x: Int32) -> Int32 {
    unsafe { abs(x) }
}
```

### 6.13 The `main` function

The entry point of an executable package is `main`:

```cnt
fn main() {
    std.io.print("Merhaba, Cantle!")
}
```

- `main` takes no parameters and returns `()`. Command-line arguments are read with `std.env.args() -> List<String>` (Draft decision (T-39)); do not write `fn main(args: List<String>)`.
- Whether `main` is allowed to return `Result<(), Hata>` is an Open question in S-22; in the 0.1 draft, `main` returns only `()`, and errors are handled or panicked on inside `main`.
- `main` exists only in the root module of a **binary target**; library packages do not have `main`. A package can have multiple `main` functions (one in each binary target's root file; `Cantle.toml` `[[bin]]`).
- `main` does not have to be `pub`; it also cannot be (`visibility warning`).
- If a panic is not caught while `main` runs, the process terminates with a nonzero code (11.7).

### 6.14 Visibility and documentation

- `pub fn`, `pub struct`, `pub enum`, `pub interface`, `pub const`, `pub type`, `pub mod` make the item public outside the module (13.4). `pub(crate)` is not available in 0.1 (Open question S-11).
- All types in the signature of a `pub` item must also be accessible ("private type leakage" error `E02xx`).
- `///` doc comments are attached to the item and included in the document generated with `cantle doc` (14.x). Doc comments are recommended on `pub` items; a lint similar to `#![warn(missing_docs)]` is not available in 0.1 (Open question).

### 6.15 Rule summary

| Question | Answer |
|---|---|
| Are parameter types inferred? | No; every parameter type is written |
| Is the return type inferred? | No; if not written, it is `()` |
| Is the final expression the return value? | Yes |
| Nested functions? | No (use a closure) |
| Overloading? | None |
| Default parameters? | Not in 0.1 (S-07) |
| Named arguments? | Yes; after positional arguments, in parameter order |
| What do closures capture? | By borrow (T-36); no `move` (S-18) |
| `main` arguments? | `std.env.args()` |

---

<a id="bolum-7"></a>
## 7. Expressions and Operators

### 7.1 Blocks and an Expression-Oriented Language

Cantle is **expression-oriented** (plan §5.2): `if`, `match`, blocks `{ ... }`, and loops are expressions and produce values. The value of a block is the value of its **last expression**; if a block is empty or its last item is a statement (assignment, `let`, loop), its value is `()`.

```cnt
fn kategori(yas: Int) -> String {
    let etiket = if yas < 13 {
        "çocuk"
    } else if yas < 20 {
        "genç"
    } else {
        "yetişkin"
    }
    etiket.to_string()
}
```

Rules:

- Statements inside a block `{ ... }` are separated by newlines (2.7); there are no semicolons.
- To discard a value without using it, write `let _ = expression`. If the value of an expression in the middle of a block is not `()` and is unused, a **warning** is issued (`W0xxx`: unused value); `let _ =` suppresses this warning.
- `if`, `match`, `while`, `for`, `loop`, and `{ ... }` may appear at the **beginning of an expression** or to the right of an operator: `let x = if condition { 1 } else { 2 }`, `let y = (if a { 1 } else { 2 }) + 3`.
- For an `if` expression to produce a value, **both branches** must have the same type; without `else`, its value is `()` and it can only be used as a statement.
- `match` arms must also produce the same type (except when an arm is `Never`).

### 7.2 Precedence and Associativity Table

A higher number binds more tightly. Operators at the same level are **left-associative**, except where the table specifies otherwise.

| # | Level | Operators | Associativity |
|---|---|---|---|
| 1 | Primary | literals, names, `( expression )`, block, `if`, `match`, loops, closure, tuple `(a, b)`, array `[a, b]`, struct literal | — |
| 2 | Postfix | `f(...)`, `a.b`, `a[i]`, `f()?`, `x.await` (0.3), `f(a) { ... }` (trailing closure) | Left-to-right |
| 3 | Unary prefix | `-`, `!`, `~`, `*` (deref), `&` (address/borrow), `return`, `break`, `continue`, `await` (0.3) | Right-to-left |
| 4 | Multiplication | `*`, `/`, `%` | Left-to-right |
| 5 | Addition | `+`, `-` | Left-to-right |
| 6 | Shift | `<<`, `>>` | Left-to-right |
| 7 | Bitwise AND | `&` | Left-to-right |
| 8 | Bitwise XOR | `^` | Left-to-right |
| 9 | Bitwise OR | `\|` | Left-to-right |
| 10 | Comparison | `==`, `!=`, `<`, `<=`, `>`, `>=` | **Cannot be chained** (7.4) |
| 11 | Logical AND | `&&` | Left-to-right, short-circuit |
| 12 | Logical OR | `\|\|` | Left-to-right, short-circuit |
| 13 | Range | `..<`, `..=` | Cannot be chained |
| — | Assignment (statement-level) | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | **Right-to-left** |
| — | Closure | `\|x\| body` | The body extends to the end of the closure |

**Notes:**

- Bitwise operators (`&`, `^`, `|`, shifts) bind **more tightly** than comparison operators (Draft decision (T-42)): `a & b == 0` = `(a & b) == 0`. This is a deliberate deviation from C's precedence trap. Parentheses are required to use a bitwise operator on the right side of a comparison: `a == (b & 0xFF)`.
- Logical operators bind **less tightly** than comparison operators: `a < b && c < d` = `(a < b) && (c < d)`.
- Range operators bind less tightly than logical operators: in `for i in 0..<n`, `n` is part of the range. `a && b` cannot be a range.
- A closure's body extends to the end of the closure and ends at the comma, `)`, `]`, `}`, or newline that encloses it. Thus, the call `f(|x| x + 1, 2)` is parsed as `f((|x| x + 1), 2)`; parentheses are required to use a comma in the body: `f(|x| (x, x + 1))`.

### 7.3 Arithmetic Operators

`+`, `-`, `*`, `/`, `%` are defined for integer and floating-point types (4.3). Unary `-` negates; there is no unary `+` (writing it is an error).

- Operators work only with operands of the **same type**; mixed types are an error.
- Integer overflow panics (T-61); division by zero panics.
- There is no `+` for `String` (T-41). There is no `+` for `List` (concatenation is a draft via `.extend(...)` or `List::concat`).
- Operator overloading is not available in 0.1 (Open question S-19); named methods such as `.topla(...)` are used for user-defined types.

### 7.4 Comparison Operators

`==` and `!=` are defined for types that implement `Eq`; `<`, `<=`, `>`, and `>=` are defined for types that implement `Ord`. The result is `Bool`.

- **No chaining:** `a < b < c` is a syntax/semantics error (`Bool` cannot be compared with `Int`); write `a < b && b < c`.
- The types on both sides of `==` and `!=` must be the same; `1 == 1.0` is an error.
- When reference/borrow types are compared, their **values** are compared (not pointer addresses).
- `Float` comparisons follow IEEE semantics; all comparisons with `NaN` are `false` (`x != x` is `true` for `NaN`).

### 7.5 Logical Operators

`&&`, `||`, and `!` work only on `Bool` and **short-circuit**: in `a && b`, if `a` is `false`, `b` is not evaluated; in `a || b`, if `a` is `true`, `b` is not evaluated. This enables patterns such as `x != null && x.deger > 0` — however, in Cantle, `null` is only available in `unsafe`; the safe pattern is `if let Some(x) = x { ... }` (7.10) or `x.is_some() && x.unwrap() > 0` (safe thanks to short-circuiting).

The `!` operator is logical only for `Bool`; for bitwise NOT on integers, use `~` (7.6).

### 7.6 Bitwise Operators

`&`, `|`, `^`, `~` (unary), `<<`, and `>>` are defined for integer types. The shift amount must be an integer of the same type; shifting by an amount greater than or equal to the bit width **panics** (Draft decision; to be reviewed in S-10). Arithmetic right shift (`>>`) preserves the sign in signed types (two's-complement arithmetic shift); explicit methods such as `x.rotate_right(n)` / `x.wrapping_shl` are available for logical shifts.

```cnt
fn bayraklari_oku(secenekler: UInt32) -> (Bool, Bool) {
    let okunabilir = (secenekler & 0b001) != 0
    let yazilabilir = (secenekler & 0b010) != 0
    (okunabilir, yazilabilir)
}
```

### 7.7 Assignment Operators

Assignment (`=`) and compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`) are **statements**, have type `()`, and are right-associative (5.9). `a = b = c` is invalid (because `b = c` does not produce a value). The left-hand side of an assignment must be a mutable place.

### 7.8 The `?` Error-Propagation Operator

It has the form `expression?`. `expression` must be `Option<T>` or `Result<T, E>`:

- For `Option<T>`: produces `v` if it is `Some(v)`; if it is `None`, returns `None` from the enclosing function (the function must return `Option<U>`).
- For `Result<T, E>`: produces `v` if it is `Ok(v)`; if it is `Err(e)`, returns `Err(converted)` from the enclosing function. Conversion uses the `From` interface: if the enclosing function returns `Result<U, E2>`, then `E2: From<E>` must hold (plan §15.2; S-29). If the types are the same, conversion is the identity (`From<T> for T`).

```cnt
fn ilk_sayi(metinler: List<String>) -> Option<Int> {
    let ilk = metinler.first()?          // returns None if empty
    ilk.parse_int()?                     // returns None if it cannot be parsed
}

fn dosya_boyu(yol: String) -> Result<Int, FsError> {
    let icerik = std.fs.read_string(yol)?
    Ok(icerik.len())
}
```

Rules:

- `?` is used only in the body of a function whose return type is `Option` or `Result` (or in a closure, if the closure returns the same type); it cannot be used in `main` (S-22).
- `?` does not convert an `Option` to a `Result` (or vice versa); convert explicitly with `ok_or`/`ok_or_else`: `metinler.first().ok_or(FsError::Bos)?`.
- Different error types are combined with `From` (`impl From<IoHata> for UygulamaHatasi`) or explicitly converted with `.map_err(|e| ...)` (11.4).
- `?` is a postfix operator (precedence 2); `f()?.alan` = `(f()?).alan`.
- The error value propagated by `?` is **moved** (its ownership is transferred to the enclosing function).

### 7.9 Type Conversions

In 0.1, type conversion is performed using **explicit methods**; there is no `as` keyword (Open question S-09):

| Conversion | Example |
|---|---|
| Integer widening/narrowing | `x.to_int()`, `x.to_int32()`, `x.to_uint8()` (narrowing is saturating, T-43) |
| Checked narrowing | `x.try_to_uint8() -> Option<UInt8>` (T-17) |
| Integer ↔ floating point | `x.to_float()`, `x.to_float32()`, `f.to_int()` (truncates toward zero) |
| Character ↔ integer | `c.to_int() -> Int`, `Char::from_int(n) -> Option<Char>` |
| Number → text | `x.to_string() -> String` (or `"{x}"`) |
| Text → number | `s.parse_int() -> Option<Int>`, `s.parse_float() -> Option<Float>` |
| `String` ↔ `StringView` | `s.to_view()` / `v.to_string()` (there is an implicit conversion from a borrow to `StringView`, 4.5) |
| Bit pattern | `f.to_bits() -> UInt64`, `Float.from_bits(u: UInt64) -> Float` |

- The `From` interface and `x.into()` conversion are **not available** in 0.1 (Draft decision; to be considered together with S-29). Type conversions are performed using named methods in the standard library; for user-defined types, writing methods named `to_*` is recommended.
- If conversion methods are **lossy**, they are named `try_to_*` or `to_*` (saturating); a method that silently loses information is not named as such (recommendation).

### 7.10 `if`, `if let`, `else if`, `else`

```text
if condition {
    ...
} else if other_condition {
    ...
} else {
    ...
}
```

- The condition must be `Bool` (4.4); parentheses are not required. The `{` between the condition and the body begins a block (rule 1 of 3.3).
- `if` is an expression: if `else` is present, its value is the common type of the two branches; otherwise its value is `()`.
- `else if` chains are unrestricted; `else` is optional.

**`if let` pattern binding:**

```cnt
if let Some(deger) = sozluk.get("anahtar") {
    std.io.print("bulundu: {deger}")
} else {
    std.io.print("yok")
}
```

- `if let PATTERN = EXPRESSION { ... }`: if the expression matches the pattern, the block runs and names bound by the pattern are in scope inside the block; if it does not match, the `else` branch (if present) runs.
- An `else if let ...` chain may be written.
- The value of an `if let` expression is always `()` in 0.1 (the bindings in the two branches differ); use `match` when a value is needed (7.12).
- Bindings are in scope only in the `if let` block; they are not visible in the `else` branch.

### 7.11 Text Interpolation and Formatting

Inside text literals, `{expression}` and `{expression:specifier}` can be written (2.5.5). Interpolation is converted to calls **at compile time**: `{}` without a specifier calls the type's `Show` implementation, while `{:...}` with a specifier calls its `Format` implementation (4.18, 10.7).

**Format specifier syntax (Draft decision (T-44); details in S-41):**

```
[[fill]alignment][sign][#][0][width][.precision][type]
```

| Component | Values | Example |
|---|---|---|
| Fill + alignment | `<` left, `>` right, `^` center; fill character immediately before alignment (space by default) | `{:>8}`, `{:*^10}` |
| Sign | `+` (also `+` for positive values), `-` (default) | `{:+}` |
| `#` | Alternate format: number-base prefix (`0x`, `0b`, `0o`) | `{:#x}` |
| `0` | Zero padding (up to the width) | `{:08}` |
| Width | Minimum number of characters (decimal) | `{:8}` |
| Precision | Number of decimal places for floating point; maximum number of characters for text | `{:.3}`, `{:.10}` |
| Type | `s` text (default), `x`/`X` hexadecimal, `b` binary, `o` octal, `e`/`E` scientific, `%` percentage | `{:x}`, `{:%}` |

```cnt
use std.io.print

fn ornek() {
    let x = 3.14159
    let n = 255
    let ad = "Cantle"
    print("{x:.2}")            // "3.14"
    print("{x:>10.3}")         // "     3.142"
    print("{x:010.3}")         // "000003.142"
    print("{n:#x}")            // "0xff"
    print("{n:b}")             // "11111111"
    print("{ad:^10}")          // "  Cantle  "
    print("{ad:.3}")           // "Can"
    print("{0.125:%}")         // "12.50%"
    print("{{düz}}")           // "{düz}"
}
```

Rules:

- For `{}`, the type must implement `Show`; when any format specifier is given, `Format` is required. If it is missing, this is a compile error (`E02xx`).
- Primitive numeric types implement `Format` out of the box in the standard library; for user-defined types, a specifier such as `{:>8}` cannot be used without `Format` (S-41).
- The format specifier must be a **literal**; nested formatting such as `"{x:>genislik}"` for a width calculated at runtime is **not available** in 0.1 (S-41).
- `:` cannot be used inside an expression in interpolation (it begins a format specifier); putting parentheses around an expression that requires `:` does not help either — bind the expression to a variable first: `let a = if b { 1 } else { 2 }`, then `"{a}"`. (Since there is no ternary operator, `:` appears only in type annotations and named arguments; these cannot occur in an interpolation expression.)
- Interpolation works only in regular text literals; it does not work in `r"..."` raw strings (2.5.7).

### 7.12 The `match` Expression

```cnt
let ad = match durum {
    Durum::Baslangic => "başlıyor",
    Durum::Calisiyor(yuzde) if yuzde > 90 => "bitmek üzere",
    Durum::Calisiyor(_) => "çalışıyor",
    Durum::Hata(kod) => "hata {kod}",
}
```

- `match expression { arm, arm, ... }` — each arm has the form `pattern [if guard] => expression`. Arms are separated by commas; **commas are optional for arms with block bodies** (Draft decision (T-49); S-32).
- `match` is an **expression**; all arms must have the same type (except for an arm that is `Never`).
- **Exhaustiveness:** The arms must cover all possible values of the expression; a missing pattern is a compile error (`E04xx`: non-exhaustive pattern). A wildcard `_` or a binding may be placed last.
- `if guard` has access only to names bound by the pattern; the guard must be `Bool`.
- A `match` expression handles **ownership**: if the matched value is owned (a variable) and the pattern contains a binding, the value is moved; if the value is a borrow (a parameter), the bindings are borrows (Draft decision (T-48)). In borrowed matching, `let` pattern bindings produce borrows, not copies.
- For pattern types, ranges, inclusive patterns, and `@` bindings, see 9.6.

### 7.13 Loops

**`while`** — repeats while the condition is true:

```cnt
var i = 0
while i < 10 {
    i += 1
}
```

**`for ... in`** — iterates over an `Iterable<T>`:

```cnt
fn ornek(liste: List<Int>) {
    for x in liste { std.io.print("{x}") }
    for (i, x) in liste.iter().enumerate() { std.io.print("{i}: {x}") }
    for i in 0..<10 { std.io.print("{i}") }
}
```

- `for PATTERN in EXPRESSION { body }` — `PATTERN` is a pattern: `for x in ...`, `for (a, b) in ...`, `for _ in ...`.
- Ownership of the iterated value: in `for x in liste`, if `liste` is a variable, it is **borrowed** (not copied); `x` is a read-only borrow of the item on each iteration. To modify it, use `liste.iter_mut()`, and `x` becomes a mutable binding (T-47). The exact behavior of this is an Open question in S-16.
- In a `for` body, `x` is a new binding for each iteration; `x` can be shadowed in the body.

**`loop`** — infinite loop (draft, T-12; Open question S-01):

```cnt
loop {
    let satir = oku()?
    if satir.is_empty() { break }
    isle(satir)
}
```

**`break` and `continue`:**

- `break` exits the nearest enclosing loop; `continue` proceeds to the next iteration. Both have type `Never`.
- In the 0.1 draft, `break` does **not carry a value**; loops have type `()`. To create a value-producing loop pattern, use `let sonuc = match ...` or a `var` accumulator.
- **Labels (draft):** `'etiket: while ...` and `break 'etiket`, `continue 'etiket` may be written (T-12). Labels are used to exit an outer loop from nested loops.

```cnt
fn ornek(satirlar: List<List<Int>>) {
    'dis: for satir in satirlar {
        for hücre in satir {
            if hücre == 0 { continue 'dis }
            if hücre < 0 { break 'dis }
        }
    }
}
```

### 7.14 Block Expressions

- **Bare block** `{ statements }`: opens a new scope and its value is its last expression. Used to narrow the scope of variables (recommended).
- **`unsafe { ... }`**: unsafe operations (raw pointer deref, `extern "c"` call, `null`, `@repr(c)` union) can be performed only in this block (12.16, 15). The block is an expression and produces a value: `let x = unsafe { *p }`. `unsafe` only **marks the scope**; the programmer is responsible for the correctness of the rules inside it.
- **`region name { ... }`** (0.2): a block that allocates in a region; at the end of the block, all `Arena` memory in the region is freed as a group (12.14). In 0.1, it is parsed and rejected.
- Blocks may appear **in expression position**: `let x = { ... }` or as a call argument. A block argument containing multiple statements is written across multiple lines:

```cnt
let sonuc = hesapla({
    let a = 1
    let b = 2
    a + b
})
```

```cnt
fn ornek(ham: *Int) -> Int {
    let deger = unsafe { *ham }     // unsafe block as an expression
    let toplam = {
        let a = deger + 1
        let b = a * 2
        a + b
    }
    toplam
}
```

### 7.15 `return`, `break`, `continue`, and `Never`

- `return [expression]` returns from the enclosing function (or closure, T-33); its type is `Never`. A valueless `return` is permitted only in a function that returns `()`.
- `break` and `continue` have type `Never` and can be used only inside a loop.
- The expressions `panic(message)`, `todo()`, `unreachable()`, and `assert(condition)` (if it fails) have type `Never` (11.7). Therefore, in a `match` arm or `if` branch, an expression producing `Never` does not have to produce the same type as the other branch.

```cnt
fn olmayan(kod: Int) -> String {
    match kod {
        0 => "sıfır",
        1 => "bir",
        _ => unreachable("kod yalnızca 0 veya 1 olabilir"),
    }
}
```

### 7.16 Ranges, Indexing, and Slicing

- **Indexing** `a[i]`: `Int` index for `Array<T, N>` and `List<T>`; out-of-bounds access **panics** (if known at compile time, it is a compile error). `Map` is not indexed (use `get`).
- **Slicing** `a[start..<end]`: a new `List<T>` copy for `List<T>` (S-38: whether a slice is a copy or a view; draft says copy); there is no slice expression for `Array<T, N>` (copy with a loop). `String` slicing is performed with `s.slice(start, end) -> StringView` (byte positions, character boundaries required).
- Open-ended `a[k..]` = `a[k..<a.len()]`.
- **Range expressions** are in 4.13: `a..<b`, `a..=b`. Ranges are used in `for` and slicing; elsewhere they are a value (`let r = 0..<10`).

### 7.17 Summary of Expression Types

| Expression | Value | Note |
|---|---|---|
| Literal, name | Its own type | 2.5, 5 |
| `( e )` | Type of `e` | Grouping |
| `{ ... }` | Type of the last expression or `()` | 7.14 |
| `if ... else ...` | Common branch type | `()` if there is no `else` |
| `if let ...` | `()` | 7.10 |
| `match ... { ... }` | Common arm type | Must be exhaustive |
| `while`, `for`, `loop` | `()` | `break` carries no value |
| `return`, `break`, `continue` | `Never` | 7.15 |
| `f(...)`, `o.m()` | Return type | 6 |
| `a.b`, `a[i]`, `f()?` | Field / item / inner type | 7.2 |
| `\|x\| ...` | Anonymous closure type | 6.7 |
| `unsafe { ... }` | Block value | 7.14 |
| `panic(...)`, `todo()`, `unreachable()` | `Never` | 11.7 |
| Assignment `x = e` | `()` | Statement |

---

<a id="bolum-8"></a>
## 8. Statements and Control Flow

### 8.1 What Is a Statement?

A **statement** is a unit separated by newlines inside a block `{ ... }`. Since Cantle is expression-oriented, the distinction between statements and expressions is subtle: each item in a block is either a **binding statement** (`let`/`var`), an **expect statement**, or an **expression** (whose value is discarded when used in statement position). Assignment is also an expression (of type `()`), used in statement position.

Statement types:

| Statement | Form | Type |
|---|---|---|
| Binding | `let pattern [: Type] = expression`, `var pattern [: Type] = expression` | — |
| Expression statement | `expression` | Must be `()` or its value must be discarded with `let _ =` |
| Assignment | `place = expression`, `place op= expression` | `()` |
| `expect` | `expect condition [, message]` | `()` (only in a `test`/`bench` body) |
| Loop | `while ...`, `for ...`, `loop ...` | `()` |
| Jump | `return ...`, `break`, `continue` | `Never` |
| Block | `{ ... }`, `unsafe { ... }`, `region name { ... }` | Block value (discarded) |

### 8.2 Binding Statement

`let` and `var` statements are defined in Section 5. Their use as statements is emphasized here:

- A binding statement appears inside a **block** (function body, `if` branch, loop body, `unsafe` block, bare block); it does **not** appear at the module level (at module level, there are `const`, `fn`, `struct`, `enum`, `interface`, `impl`, `type`, `mod`, `use`, `test`, `bench`, `extern`).
- The left-hand side may be a pattern: `let (x, y) = nokta` is valid, but `let Some(v) = ...` is not (refutable patterns are forbidden in `let`, `E04xx`; use `if let` or `match`).
- A binding statement has no value; it cannot be used in expression position (`let a = (let b = 1)` is invalid).

### 8.3 Expression Statement and Discarding a Value

If an expression that produces a value is not the last one in a block, that value is **discarded**. In 0.1, this produces a warning (`W0xxx`: unused value) — ignoring the result of a call that returns `Option`/`Result` may be dangerous in particular (`@must_use` in 11.9).

```cnt
fn ornek() {
    hesapla()             // warning: unused value (returns Int)
    let _ = hesapla()     // no warning: explicitly discarded
    std.io.print("bitti") // returns (), no warning
}
```

- `let _ = expression` explicitly discards the value; `_` is a wildcard pattern (9.6).
- The **last** expression in a block becomes the block value; it is not discarded. In a function with return type `()`, the value of the last expression must be `()` (6.3).

### 8.4 Assignment Statement

Assignment and compound assignments are expressions, but are used as statements (7.7). The left-hand side is a mutable place expression: a `var` variable, field, index, or deref (unsafe). Assignment to a `let` binding is an `E03xx` error.

### 8.5 `expect` Statement

`expect` asserts that a condition is true **in a test and benchmark body** (plan §5.6, §15):

```cnt
test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

test "ayrıştırma hataları" {
    expect "abc".parse_int().is_none(), "abc sayı değildir"
}
```

- Form: `expect condition` or `expect condition, message` (the second expression is text that converts to `StringView`; draft). If the condition is `false`, the test **fails** and the message (if any) is reported.
- `expect` may be used only in `test` and `bench` bodies; elsewhere it is an `E00xx`/`E03xx` error. Use the core function `assert(condition)` for condition checking in runtime code (11.7).
- `expect` is a **statement**, not an expression; it has no value.
- The distinction between `assert` and `expect` (whether `assert` is removed in production builds) is an Open question in S-40; in the 0.1 draft, `assert` checks in both modes and panics on failure.

### 8.6 Loop Statements

When `while`, `for`, and `loop` expressions are used as statements, their type is `()` (7.13). The loop body is a block; flow is controlled with `break`/`continue`. There are no loop values in 0.1 (no `break value`).

### 8.7 Jump Statements

`return`, `break`, `continue` (7.15). All have type `Never`; they may appear as the last expression in their blocks. Using `break`/`continue` outside a loop, or `return` outside a function/closure, is an `E03xx` error.

### 8.8 Block Statements

- **Bare block** `{ ... }`: new scope; bindings inside are destroyed at the end of the block (5.5).
- **`unsafe { ... }`**: unsafe operations (12.16).
- **`region name { ... }`** (0.2): region allocation (12.14).
- The value of a block statement is discarded; to use its value, write `let x = { ... }` in expression position.

### 8.9 `if` and `match` as Statements

If `if`/`match` produces a value and is in statement position, its value is discarded; this results in an "expression whose value is ignored" warning. An `if` without a value (all branches are `()`) and a `match` whose arms are `()` do not produce a warning.

```cnt
if hata_var {
    std.io.print("hata")
}                      // () — no warning

match kod {
    0 => std.io.print("sıfır"),
    _ => std.io.print("başka"),
}                      // () — no warning
```

### 8.10 Statement List Rules and Summary

1. Statements in a block are separated by **newlines**; there are no semicolons (2.7). Two statements cannot be written on the same line.
2. A statement may span multiple lines: newlines inside parentheses and after continuation tokens are suppressed (2.7).
3. If the last statement in a block is an expression, that is the block value; if the last statement is a binding, `expect`, or loop, the block value is `()`.
4. A pattern bound with `let`/`var` must be **irrefutable** (`let (a, b) = ...` is valid; `let Some(a) = ...` is invalid).
5. Expressions that produce a value in statement position produce a warning; suppress it with `let _ =`.
6. An `unsafe` block is entered from safe code only by writing it explicitly; calling an `unsafe fn` also requires an `unsafe` block (12.16).

---

<a id="bolum-9"></a>
## 9. Structs, Enums, Pattern Matching and `@derive`

### 9.1 `struct` definition

```cnt
pub struct Nokta {
    pub x: Float,
    pub y: Float,
}

struct Tampon {
    veri: List<u8>,
    konum: Int = 0,          // field default value (9.2)
}
```

- Form: `[pub] struct Name [<GenericParameters>] { field: Type, ... }`. Fields are separated by commas; a comma **may** follow the last field. Commas **are required** (Draft decision (T-51)): newlines do not separate fields; if there is no comma between the `x: Float` and `y: Float` lines, an error is reported. This allows the field list to be safely edited across separate lines.
- Field visibility: `pub x: Float` makes the field accessible from outside; `x: Float` is accessible only within the module. Even if the struct is `pub`, its fields are private unless separately marked `pub`.
- The field type must be `Sized` (all 0.1 types are; `any` is not).
- Structs are **nominal**: two structs with the same fields are different types.
- Field order is implementation-defined except under the memory layout contract (`@repr(c)`); the compiler may reorder fields (Section 12).
- A recursive struct cannot be direct (infinite size); use `Box<Düğüm>` or `Option<Box<Düğüm>>` for self-reference (12.13).
- An empty struct (`struct Birim {}`) is valid and has a single value (`Birim {}`).
- Field names must be unique within a struct; they cannot have the same name as type parameters.

### 9.2 Field default values

A field can have a default value with `= expression`: `konum: Int = 0`. The default value is evaluated **when omitted** during field construction (Draft decision (T-52)); if a value is provided, the default is never evaluated.

- The default expression must have the field's type and be evaluable at the time the struct is constructed (it cannot access other fields; there is no `self`).
- Default values also apply to `pub` fields and are part of the API.
- A struct whose all fields have defaults can be constructed with `Tampon {}` (without providing any fields).

### 9.3 Struct construction forms

In 0.1, a struct can be constructed in **two forms** (Draft decision (T-53); Open question S-03):

**1. Brace form (canonical):**

```cnt
let p = Nokta { x: 1.0, y: 2.0 }
let t = Tampon { veri: [1u8, 2u8] }              // konum defaults to 0
let k = Nokta { x, y }                            // field shorthand: x: x, y: y
let g = Nokta { x: 3.0, ..p }                     // struct update: remaining fields from p
```

- Field names are written; **field shorthand** (`Nokta { x, y }`) assigns the same-named variable to the field.
- **Struct update** (`..p`): unspecified fields are copied/moved from `p`. `..p` must be last; if `p` is an owned type and the copied fields are moved, `p` is partially moved.
- All fields must be provided or have defaults; a missing field is an `E02xx` error.
- Parentheses are required in a condition context because brace form `{` can be confused with a block (Rule 1 in 3.3).

**2. Parenthesized form (named-argument call):**

```cnt
let p = Nokta(x: 1.0, y: 2.0)
```

- This form, used in the plan's examples, is parsed like a named-argument call to the struct name; arguments **must be named** and all fields (except those with defaults) must be provided.
- Field shorthand and `..` update are **not available** in parenthesized form.
- Both forms produce the same value; the formatter and `cantle doc` use the canonical brace form (recommended: use brace form in new code).

### 9.4 `enum` definitions

```cnt
pub enum Durum {
    Baslangic,
    Calisiyor(Int),                       // positional field
    Hata { kod: Int, mesaj: String },     // named fields
    Beklemede,                            // unit variant
}

enum Option<T> {
    Some(T),
    None,
}
```

- There are three kinds of variants: **unit** (`Baslangic`), **positional** (`Calisiyor(Int)`, may have multiple fields: `Cift(Int, Int)`), and **named** (`Hata { kod: Int, mesaj: String }`). Positional and named fields cannot be mixed in the same variant (Draft decision (T-55): variant fields are either all positional or all named).
- Variants are separated by commas (a trailing comma is allowed). An enum has no discriminant value; an `enum` is not converted to an integer (0.1).
- Variant construction: `Durum::Calisiyor(50)`, `Durum::Hata { kod: 404, mesaj: "yok" }`, `Durum::Baslangic`.
- Variant fields are accessed with `match`; direct `.field` access is not available.
- Enums can be generic (`Option<T>`, `Result<T, E>`).
- All variants of an enum must be in the same module and the same enum definition (enums are closed sets; they cannot be extended).
- Memory: an enum value occupies the size of its largest variant plus a discriminant tag. In cases such as `Option<Box<T>>`, the tag may be compressed into the pointer's null value (implementation-defined).

### 9.5 `impl` blocks

```cnt
impl Nokta {
    fn sifir() -> Nokta { Nokta { x: 0.0, y: 0.0 } }        // associated function

    fn uzunluk(self) -> Float {                              // method
        (self.x * self.x + self.y * self.y).sqrt()
    }

    fn tasi(inout self, dx: Float, dy: Float) {             // mutating method
        self.x += dx
        self.y += dy
    }
}
```

- An `impl Type { ... }` block contains only **functions** (methods and associated functions); it cannot contain constants (Draft decision (T-54): there are no associated constants; `const` is at module level). The need for associated constants will be considered together with Open question S-21.
- Multiple `impl` blocks may be written for the same type; all of them must be in the **module** where the type is defined (T-37). An empty `impl` block is valid (for interfaces with default methods, T-59).
- For generic types: `impl<T> Kutu<T> { ... }`; for bounded implementations: `impl<T: Ord> ...` (bound syntax is a draft; 10.6).
- Method names must be unique for a given type; an inherent method with the same name as an interface method is a name conflict error (`E02xx`).
- The `impl Interface for Type { ... }` form is an interface implementation (10.6).

### 9.6 Patterns

Patterns are used in `match`, `if let`, `let` (irrefutable patterns only), `for`, and function parameters.

| Pattern | Example | Meaning |
|---|---|---|
| Wildcard | `_` | Any value; does not bind |
| Variable | `x` | Binds any value |
| Literal | `0`, `"abc"`, `true`, `'a'` | Equality |
| Negative integer | `-1` | The value `-1` |
| Tuple | `(a, b)`, `(0, x)` | Element by element |
| Struct | `Nokta { x, y }`, `Nokta { x, .. }` | By field name; `..` ignores the remaining fields (T-56: without `..`, all fields are written) |
| Enum variant | `Some(x)`, `Durum::Hata { kod, .. }`, `Durum::Baslangic` | Variant and its fields |
| Array | `[a, b, c]`, `[..]` | Exact length or any length (no partial patterns such as `[first, ..]` in 0.1 — S-15) |
| Or | `1 \| 2 \| 3`, `Durum::Baslangic \| Durum::Beklemede` | One of the alternatives |
| Range | `0..=9`, `'a'..='z'` | Inclusive/exclusive bounds (draft; S-15) |
| Binding | `x @ 1..=5` | Binds the matched value to `x` (draft; S-15) |

Rules:

- **Irrefutability:** `let` and `for` patterns must match every value (be irrefutable): `let (a, b) = ...` is valid, `let Some(a) = ...` is invalid (`E04xx`). `if let` and `match` accept refutable patterns.
- **Ownership (T-48):** If the value being `match`ed is an **owned** value (a variable), binding patterns (`x`, `Some(x)`, `Nokta { x, .. }`) **move** the value's fields; if the value is a **borrow** (a parameter), bindings borrow. A moved value cannot be used afterward.
- All alternatives in or-patterns must create the **same bindings** with the same types.
- Range patterns are valid only for integer and `Char` literals; there are no floating-point ranges.
- `&pattern` (borrow pattern) is **not present** in the 0.1 grammar (S-15); when matching a borrowed value, write the pattern directly.
- Patterns can be nested: `Some(Nokta { x: 0.0, .. })`, `(Some(a), [b, _])`.
- `match` exhaustiveness is checked by the compiler (7.12); for enum patterns, all variants, and for integers, whether ranges cover all possibilities (in 0.1, only a wildcard guarantees exhaustiveness — complete range analysis is a draft).

### 9.7 `@derive`

The `@derive(...)` attribute **automatically generates** implementations of standard interfaces for structs and enums (plan §5.5, §7.6):

```cnt
@derive(Eq, Ord, Hash, Clone, Show)
pub struct Nokta {
    pub x: Float,       // ERROR: Float does not implement Eq/Ord → derive will fail to compile (T-15)
    pub y: Float,
}

@derive(Eq, Ord, Hash, Clone, Show)
pub enum Renk {
    Kirmizi,
    Yesil,
    Mavi,
}
```

| Interface | Derivable | Derivation rule |
|---|---|---|
| `Eq` | Yes | All fields/variant fields must be `Eq`; fields are compared in order |
| `Ord` | Yes | Fields in order; for enums, first **variant order**, then fields |
| `Hash` | Yes | Fields are hashed in order; consistent with `Eq` |
| `Clone` | Yes | All fields must be `Clone`; fields are copied (deeply) |
| `Default` | Yes | All fields must be `Default` or have field defaults; for enums, it can be derived only for a **single-variant** enum (if that variant is unit) |
| `Show` | Yes | Prints in the form `Name { x: 1.0, y: 2.0 }` (with `{x}` interpolation) |
| `Format` | No | Implemented manually |
| `Drop` | No | Implemented manually (12.15) |

Rules:

- Derive **requires** the field types to implement the relevant interface; if a field type does not, the error `E02xx` identifies that field's type. `@derive(Eq)` cannot be used on a struct with a `Float` field (T-15) — write a method manually for comparisons instead of `Ord`.
- The derived implementation has the same visibility as an `impl` block and is **visible** in `cantle doc` documentation (T-57: derived methods are written in the documentation).
- The same interface cannot be implemented by both `@derive` and a manual `impl` (conflict error `E02xx`).
- `@derive` may be written multiple times; they are merged. An unknown interface name is an `E01xx`/`E02xx` error.
- The derived `Show` format is stable (considered part of the API): `Name { field: value, ... }`. For text shown to users, writing `Show` manually (recommended) produces cleaner output.

### 9.8 `@repr(c)` and memory layout

The `@repr(c)` attribute lays out a struct's fields according to the C ABI: fields are placed **in declaration order**, using C alignment rules; padding may be added between them.

```cnt
@repr(c)
pub struct Kayit {
    pub kimlik: UInt32,
    pub boyut: UInt32,
    pub ad: *u8,        // raw pointer (unsafe fields only in FFI structs)
}
```

- `@repr(c)` is for **structs** only; its use on enums is not supported in 0.1 (Open question S-28; to be evaluated in 0.3).
- Fields of `@repr(c)` structs may only be types with C equivalents: integers, `Float`/`Float32`, `Bool` (1 byte, C `_Bool`), raw pointers, nested `@repr(c)` structs, and `Array<T, N>`.
- The layout of structs without `@repr(c)` is **implementation-defined**; they cannot be passed directly to `extern "c"` functions (compile error).
- The size of `@repr(c)` structs can be obtained with `std.mem.size_of<T>() -> Int` (0.1 core).

### 9.9 Const generics and `Nat`

`Nat` is the type of non-negative integer **const generic** parameters; it is used only in type parameter positions:

```cnt
struct Sablon<const N: Nat> {
    veri: Array<u8, N>,
}

fn sifirla<const N: Nat>(inout d: Array<u8, N>) {
    var i = 0
    while i < N {
        d[i] = 0
        i += 1
    }
}

fn ornek() -> Array<u8, 4> {
    var d: Array<u8, 4> = [1, 2, 3, 4]
    sifirla(&d)
    d
}
```

- `N` can be used inside the body like an integer constant (comparison, arithmetic, `Array` size).
- A value supplied as a type argument must be a **constant expression** (`Sablon<8>`, `Array<Int, 2 + 2>`).
- The maximum value of `Nat` is not platform-dependent; `Array` sizes are in the range of `Int` (Draft).
- `Nat` is valid only in a const generic parameter position; it cannot be used as a normal variable type (`let n: Nat = 3` is invalid).

### 9.10 Common errors

| Error | Diagnostic | Solution |
|---|---|---|
| Missing comma between fields | `E00xx`/`E02xx`: expected `,` | Add a comma (T-51) |
| `Nokta(1.0, 2.0)` instead of `Nokta(x: 1.0, y: 2.0)` | `E02xx`: expected named argument | Write the field names |
| `@derive(Eq)` on a struct with a `Float` field | `E02xx`: `Float` does not implement `Eq` | Write an `eq` method manually |
| Accessing an enum variant with `.` | `E02xx`: no such field | Use `::` (`Durum::Baslangic`) |
| `let Some(x) = o` | `E04xx`: refutable pattern | Use `if let` / `match` |
| Direct recursive struct | `E02xx`: infinite size | Use `Box<...>` |

---

<a id="bolum-10"></a>
## 10. Interfaces, Generics, Bounds and Static Dispatch

### 10.1 `interface` definition

```ebnf
interface_item   = [ "pub" ] "interface" IDENT [ generic_params ]
                   [ ":" bounds ] "{" nls { interface_member nls } "}" ;
interface_member = { attribute nls } ( interface_fn | associated_type ) ;
interface_fn     = [ "async" ] "fn" IDENT [ generic_params ]
                   "(" [ params ] ")" [ "->" return_type ] [ effect_clause ]
                   [ block ] ;
```

- An interface lists the **method signatures** (and associated types [0.3]) that a type must implement.
- A method signature is written without a body (`fn alan(self) -> Float`); a body defines a **default method** (10.2).
- Interface names are `CamelCase`; interfaces are made public with `pub`.
- An interface can extend another interface as a **bound**: `interface Sekil : Alan + Show { ... }` — a type implementing `Sekil` must also implement `Alan` and `Show` (`[ ":" bounds ]` in the grammar).
- Interfaces are used in 0.1 for **static dispatch**: as generic bounds (`<T: Alan>`) or as `impl Interface` parameters [0.3]. Dynamic dispatch comes with `any Interface` [0.2] (10.9).
- Interfaces do not have their own bodies; they have only a list of signatures and default methods.
- Methods inside an interface are not written with `pub` (the interface's visibility covers its members).

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }
}
```

### 10.2 Default methods

- An interface method written with a body is a **default implementation**; if the implementing type does not write this method, the default is used.
- A default method can call other methods of the interface (`self.alan()`).
- A default method cannot access the implementing type's fields (it knows only the interface contract).
- The implementing type can **override** the default (by writing the same signature in its own `impl` block).
- An interface with a default method can be implemented for a type using `impl Interface for Type { }` (an empty body) — provided all methods have defaults or associated types are assigned (Draft decision (T-59)).

### 10.3 Type aliases and associated types

- **Alias:** `type Metin = String` — not a new type, but a synonymous name (4.16). Its scope is S-13.
- **Associated type [0.3]:** `interface Iterator { type Item  fn next(inout self) -> Option<Item> }`. The implementation uses `type Item = Int`. Not available in 0.1 (4.19, T-25).

### 10.4 Interface implementation (`impl Arayüz for Tür`)

```ebnf
impl_item   = "impl" [ generic_params ] type [ "for" type ]
              "{" nls { impl_member nls } "}" ;
impl_member = { attribute nls } fn_item ;
```

Rules:

1. `impl Alan for Daire { ... }` — declares that the `Daire` type implements the `Alan` interface.
2. The `impl` block must contain **all** of the interface's bodyless methods (and associated types [0.3]); a missing method is a compile error (`E09xx`). Default methods may be omitted.
3. Method signatures must **match exactly** the signatures in the interface (parameter types, modes, return type, effect).
4. A type cannot implement the same interface **twice**; it can implement two different interfaces.
5. An `impl` block contains only functions; additional helper functions for an interface implementation are written in an inherent `impl Tür { ... }` block.
6. The `self` receiver must have the same mode as the receiver in the interface signature (`self` → `self`, `inout self` → `inout self`).
7. **Empty implementation (marker interface):** bodyless interfaces such as `interface Send {}` are marker interfaces; they are implemented with `impl Send for Tür {}` (they become meaningful in 0.3, 12.18).

```cnt
struct Daire { r: Float }
struct Dikdortgen { w: Float, h: Float }

impl Alan for Daire {
    fn alan(self) -> Float { 3.14159 * self.r * self.r }
    fn ad(self) -> String { "daire" }
}

impl Alan for Dikdortgen {
    fn alan(self) -> Float { self.w * self.h }
}

fn toplam_alan<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}
```

### 10.5 Coherence (orphan) rule

Plan §5.5: **"`impl` can be written in the package that owns either the type or the interface."**

1. A package can implement any interface for **its own type** (`impl Alan for Daire` — if `Daire` is in this package).
2. A package can implement **its own interface** for any type (`impl BenimArayuzum for Int`).
3. A package cannot write an `impl` if it owns neither the type nor the interface (orphan rule violation, `E09xx`).
4. Two different `impl`s cannot be written for the same `(type, interface)` pair (conflict error, `E09xx`).
5. **Extension methods** (adding methods to a foreign type using a foreign interface) arrive in 0.2, with the same rule (plan §5.5).
6. Coherence also applies to generic types: `impl<T> Alan for List<T>` can be written only if either `List` or `Alan` is in this package.

### 10.6 Generic parameters, bounds and monomorphization

- **Generic parameter:** `<T>`, `<T: Bound>`, `<T: A + B>`, `<const N: Nat>`, `<T, U>`.
- **Bound:** Interfaces a generic parameter must implement. An unbounded `T` cannot do anything except move/copy (no comparison, formatting, or field access).
- **Monomorphization:** A generic function is compiled as a separate copy for each concrete type argument; `toplam_alan<Daire>` and `toplam_alan<Dikdortgen>` are two separate functions. Result: zero-cost, can be inlined, no virtual table (plan §5.5).
- **Static dispatch (0.1):** Interface calls are resolved at compile time; the `s.alan()` call goes directly to `Daire`'s `alan` function.
- **Binary size:** Monomorphization can increase code size; the compiler shares identical instantiations (plan §7.2).
- **Type inference for generic parameters:** Type arguments are inferred at the call site (`toplam_alan(seyler)`); if ambiguous, they are written explicitly (`f::<Int>(x)` or `f<Int>(x)` — draft, T-60: type arguments are written with `::<>` in an expression).
- **Where bounds are written:** Inside `<...>`. A `where` clause is **not in the draft** (S-13).

```cnt
fn en_buyuk<T: Ord>(a: T, b: T) -> T {
    if a.cmp(b) >= 0 { a } else { b }
}

fn yazdir<T: Show>(x: T) { std.io.print("{x}") }

fn ornek() -> Int {
    let m = en_buyuk(3, 7)
    yazdir(m)
    m
}
```

### 10.7 Standard interfaces

| Interface | Meaning | Methods (draft) | Note |
|---|---|---|---|
| `Eq` | Exact equality | `eq(self, diger: Self) -> Bool` | Not implemented by `Float` |
| `Ord` | Total order | `cmp(self, diger: Self) -> Int` (or `Ordering`) | Requires `Eq` |
| `Hash` | Hash value | `hash(self) -> UInt64` | Requires `Eq` |
| `Show` | Human-readable representation | `show(self) -> String` | `@derive(Show)` |
| `Format` | Formatting | `format(self, belirteç)` | For `"{x:>8.2}"` |
| `Clone` | Deep copy | `clone(self) -> Self` | `@derive(Clone)` |
| `Default` | Default value | `default() -> Self` | `@derive(Default)` |
| `Num` | Numeric operations | `+`, `-`, `*`, `/` | For primitive numbers |
| `Iterable` | Iterability | `iter(self)` | Basis for the `for` loop |
| `Iterator<T>` | Iterator (concrete in 0.1) | `next(inout self) -> Option<T>` | In 0.3: `Iterator` + associated `Item` type (4.19) |
| `Drop` | Destructor | `drop(inout self)` | 12.15 |
| `From` | Conversion | `from(deger: T) -> Self` | 7.9 |
| `Error` | Error | `message(self) -> String` | 11.6 |
| `Send` [0.3] | Transferable across tasks | — (marker) | 12.18 |
| `Sync` [0.3] | Safe for shared access | — (marker) | 12.18 |

Notes:

- `Num`, `Ord`, `Eq`, `Hash`, `Show`, `Default`, `Iterable`, `Send`, and `Sync` are the standard bounds listed in plan §7.2; `Clone`, `Drop`, `Format`, `From`, and `Error` appear in plan §15.1–§15.2. The method names in the table are a **draft** (S-42: standard interface method signatures).
- Difference between `Show` and `Format`: `Show` is human-readable (`"42"`), while `Format` uses format specifiers (`"{x:>8.2}"`). Interpolation can use both (7.11).
- `Send`/`Sync` are not defined in 0.1; they arrive in 0.3.

### 10.8 Const generics

- The dimensions of `Array<T, N>`, `Tensor<Float32, [M, K]>`, and `Matrix<Float32, M, N>` are compile-time constants.
- Const generic parameters: `fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(...)` (plan §9.5).
- Const arguments: integer literal, `const` constant, const generic parameter, or `const` expression (S-21).
- `Nat` = non-negative integer constant type (compile time).
- In a shape context, `[M, K]` is a const argument list (`shape_arg` in the grammar).

### 10.9 Dynamic dispatch: `any Interface` [0.2] and `impl Interface` [0.3]

- **`any Alan` [0.2]:** Dynamic dispatch with type erasure; the value is carried as a vtable + data pointer. `let sekiller: List<any Alan> = [Daire(1.0), Dikdortgen(2.0, 3.0)]` (draft). Dynamic dispatch is written **explicitly**; it is not the default.
- **`impl Alan` parameter [0.3]:** `fn yazdir(s: impl Alan)` — an interface bound without the caller specifying the type; equivalent to `fn yazdir<T: Alan>(s: T)` (syntax shorthand).
- Neither is available in 0.1; `any` is a reserved word (2.4).

### 10.10 Bound resolution and diagnostics

- The compiler checks a generic function's body **against its bounds**: within `<T: Alan>`, only `Alan` methods can be called on `T`.
- If a bound is not satisfied, the diagnostic is in the `E09xx` or `E02xx` range: "The `Dikdortgen` type does not implement the `Alan` interface."
- A bound cycle (e.g. if `impl<T: A> A for List<T>` refers to itself) is a compile error (`E09xx`).
- Missing method: "The `impl Alan for Daire` block does not contain the `alan` method" (`E09xx`).
- Extra method: "`cevre` in `impl Alan for Daire` is not defined in the interface" (`E09xx`).
- Signature mismatch: "The return type of method `ad` was expected to be `String`, but `Int` was found" (`E09xx`/`E02xx`).

### 10.11 Example: generics and static dispatch

```cnt
interface Alan {
    fn alan(self) -> Float
    fn ad(self) -> String { "şekil" }
}

struct Daire { r: Float }
struct Dikdortgen { w: Float, h: Float }

impl Alan for Daire {
    fn alan(self) -> Float { 3.14159 * self.r * self.r }
    fn ad(self) -> String { "daire" }
}

impl Alan for Dikdortgen {
    fn alan(self) -> Float { self.w * self.h }
}

fn toplam_alan<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}

fn rapor<T: Alan + Show>(s: T) -> String {
    let a = s.alan()
    "{s}: {a}"
}

fn ornek() -> Float {
    let daireler = [Daire(r: 1.0), Daire(r: 2.0)]
    let t = toplam_alan(daireler)
    std.io.print(rapor(Daire(r: 3.0)))
    t
}
```

---

<a id="bolum-11"></a>
## 11. Error Handling

### 11.1 Principles

There are **no exceptions** in Cantle and **no `null` in safe code** (plan §7.4). Errors are divided into two groups:

| Group | Representation | When | How to handle |
|---|---|---|---|
| **Expected error** | `Result<T, E>`, `Option<T>` | File not found, parsing failed, network disconnected, value not found | As a return value; `match`, `if let`, `?`, `.unwrap_or(...)` |
| **Programming error (error/panic)** | `panic(...)`, `assert(...)` | Out-of-bounds index, integer overflow, impossible state | Panic: process terminates (11.7) |

- **Errors are values:** `Result<T, E>` is a normal value; it can be stored, returned, held in a collection, and propagated with `?`.
- **No silent swallowing:** a warning is issued if `Result`/`Option` values marked with `#[must_use]` (`@must_use`) are not used (11.9).
- **A panic is not an error-handling tool:** panics are for internal inconsistencies from which the program cannot continue. Every failure from the outside world, such as user input, the file system, or the network, is returned as a `Result` (recommended; `panic` only for documented contract violations).
- **The process is not terminated anywhere except `main`:** `std.process.exit(code)` is an explicit exception (the scope of `std.process` in 0.1 is a draft).

### 11.2 `Option` and `Result` overview

These types are detailed in 4.10. Usage patterns from the perspective of error handling:

```cnt
fn ayristir(metin: String) -> Result<Int, AyristirmaHatasi> {
    if metin.is_empty() {
        return Err(AyristirmaHatasi::Bos)
    }
    match metin.parse_int() {
        Some(n) => Ok(n),
        None => Err(AyristirmaHatasi::Gecersiz(metin)),
    }
}

fn guvenli(metin: String) -> Int {
    ayristir(metin).unwrap_or(0)          // swallow the error, use a default
}

fn zorunlu(metin: String) -> Int {
    match ayristir(metin) {
        Ok(n) => n,
        Err(_) => panic("girdi sayı olmalı"),   // panic if there is an error (with a message)
    }
}
```

| Pattern | Method | When |
|---|---|---|
| Matching | `match`, `if let` | Different behavior for different error types |
| Propagation | `?` | Pass the error to the caller |
| Default | `unwrap_or`, `unwrap_or_default` | Error is unimportant |
| Panic | `unwrap`, `match` + `panic("...")` | There should be no error (contract); `expect` is not a method because it is a keyword (11.2) |
| Conversion | `ok()`, `err()`, `ok_or(e)` | `Option` ↔ `Result` |
| Mapping | `map`, `map_err`, `and_then` | Convert the value/error type |

### 11.3 Rules for the `?` operator

`?` (7.8) is the primary way to propagate errors:

1. **The enclosing function's return type must be appropriate:** `Option<U>` for `Option<T>`, `Result<U, E2>` for `Result<T, E>`.
2. **Error conversion is done with `From`:** `From<E>` is applied to `Err(e)` (`e: E`) to convert it into the enclosing function's `Err` value, where `E2: From<E>` (plan §15.2). Identity conversion (`From<T> for T`) exists for the same type; also, if `From` is not implemented, `?` is a compile error (`E09xx`: `From<...>` not implemented).
3. **`?` does not convert between `Option` and `Result`.** To go from `Option` to `Result`, use `.ok_or(error)?` or `.ok_or_else(|| error)?`.
4. **`?` propagates a `None` or `Err` value**; ownership of the error value passes to the enclosing function.
5. **`?` cannot be used in `main`** (0.1 draft; `main` returns `()` — S-22).
6. **`?` can be used inside a closure**; the closure's return type must be appropriate.

```cnt
enum UygulamaHatasi {
    Dosya(DosyaHatasi),
    Ayristirma(AyristirmaHatasi),
}

impl From<DosyaHatasi> for UygulamaHatasi {
    fn from(e: DosyaHatasi) -> UygulamaHatasi { UygulamaHatasi::Dosya(e) }
}

impl From<AyristirmaHatasi> for UygulamaHatasi {
    fn from(e: AyristirmaHatasi) -> UygulamaHatasi { UygulamaHatasi::Ayristirma(e) }
}

fn yapilandirma_oku(yol: String) -> Result<Int, UygulamaHatasi> {
    let metin = std.fs.read_string(yol)?      // DosyaHatasi → UygulamaHatasi (From)
    let deger = ayristir(metin)?               // AyristirmaHatasi → UygulamaHatasi (From)
    Ok(deger)
}
```

### 11.4 Error type design

- **Libraries define `enum` error types:** `enum DosyaHatasi { Bulunamadi(String), IzinYok(String), Io(IoHatasi) }`. Variants can be handled in detail with `match`; implement `Show` and `Error`.
- **Applications** collect them in a single `UygulamaHatasi` enum and convert sub-errors with `From` (Section 11.3 example).
- **The error type must be `Sized`**; `any Error` is not available until 0.2 (10.9).
- **The error type must implement `Show`** (a message that can be shown to the user); the `Error` interface (11.6) extends it.
- **The error type does not have to implement `Clone`**; ownership of the error value is transferred (moved).
- **Panic messages and `Result` error values are not confused:** a `Result` error type is a *value* (it has fields and variants); a panic message is *text*.
- The `From` implementation **should have no side effects** (recommended); `From` can also be used outside error conversion (7.9).

### 11.5 Adding context with `.context(...)`

Plan §15.2: "adding context (`.context(\"dosya okunamadı\")`)". A method that adds human-readable context to a `Result<T, E>` value:

```cnt
let icerik = std.fs.read_string(yol).context("ayarlar dosyası okunamadı")?
```

- `.context(message: StringView) -> Result<T, BaglamliHata<E>>` (draft name; S-42): if there is an error, produces a `BaglamliHata<E>` carrying the `E` value and message; the `Ok` value is unchanged.
- `BaglamliHata<E>` implements the `Error` interface and writes the context chain in `message()`: `"ayarlar dosyası okunamadı: dosya bulunamadı"`.
- `.context(...)` is used together with `?`; it is called before `?`. `.with_context(|| "...")` (lazy message) is not in the draft; the message is always evaluated (it is expected to be an inexpensive string literal).
- There is no `.context(...)` for `Option<T>`; use `.ok_or(error)` to go from `Option` to a contextual error.

### 11.6 The `Error` interface

```cnt
interface Error {
    fn message(self) -> String
}
```

- `Error` extends `Show` (10.1): `interface Error : Show { fn message(self) -> String }` — an error provides both `Show` and `message()`.
- `message()` returns **short, actionable** text to be shown to the user (recommended).
- `Error` is used **statically** in 0.1: `fn f<E: Error>(...)`; `any Error` arrives in 0.2 (10.9).
- The `Error` interface is error *behavior*, not an error *type*; in `Result<T, E>`, `E` can be any type, and the `E: Error` requirement is only needed to report the error (recommended: library error types implement `Error`).

### 11.7 `panic`, `assert`, `todo`, `unreachable`

| Name | Form | Meaning |
|---|---|---|
| `panic` | `panic(message: StringView) -> Never` | Stops the program; writes the message and location |
| `assert` | `assert(condition: Bool) -> ()` | `panic` if the condition is `false` (core function) |
| `todo` | `todo() -> Never` | Body not yet written; equivalent to `panic("henüz yazılmadı")` (T-50) |
| `unreachable` | `unreachable(message: StringView) -> Never` | Branch that should not be reached; equivalent to `panic` but documents intent |

- They all return `Never` (4.6) and can therefore be used in any expression position.
- A `panic` message can use string interpolation: `panic("geçersiz indeks: {i}, uzunluk: {n}")`.
- `todo()` and `unreachable()` are **core functions** (not keywords, T-50); they can be shadowed, but this is discouraged.
- The panic message and location can be customized with `std.panic.set_hook(...)` (0.1 draft; scope of `std.panic` is S-42).
- Runtime panics (out-of-bounds index, overflow, division by zero) follow the same path as `panic`.

### 11.8 Panic behavior

- The default panic behavior in the 0.1 draft is **termination by unwinding**: implementations of `Drop` for values in scope run as the stack unwinds, then the process exits with a nonzero code. Direct termination can be selected with `cantle build --panic=abort` (S-27).
- **If a panic occurs during `Drop`, the process terminates directly (abort)** (Draft decision (T-29)); a second unwind is not started.
- Panic catching (similar to `catch_unwind`) is **not available** in 0.1; a panic always terminates the process. In 0.3, panics are contained within the task at the `Task` boundary (16.2).
- A panic in a `test` body **fails** the test; a failed `expect` also uses the panic path but is caught and reported by the test framework.

### 11.9 `@must_use`

The `@must_use` attribute (14.3) indicates that the result of a function or type **must be used**:

```cnt
@must_use
fn kaydet(yol: String, veri: List<u8>) -> Result<(), DosyaHatasi> { todo() }

fn ornek() {
    kaydet("a.txt", [1u8, 2u8])       // WARNING: W0xxx unused @must_use value
    let _ = kaydet("a.txt", [1u8])    // no warning: explicitly ignored
}
```

- `Result` and `Option` types are **not @must_use** in 0.1 (Draft decision; S-34: `@must_use` on a type). Only explicitly marked functions are checked.
- The warning is `W0xxx`; `cantle build` does not treat the warning as an error, while `cantle lint` reports it.
- `let _ = expression` is explicit ignoring and suppresses the warning (8.3).

### 11.10 C FFI errors

C functions do not return `Result`; they report errors with error codes, `errno`, or a null pointer (`null`) (15.5):

- The bridge layer (a manually written thin wrapper) maps the error code to an `enum` error type and returns `Result<T, E>`.
- A raw `extern "c"` call is made inside `unsafe`; error checking is the programmer's responsibility.
- C functions that return `null` return a raw pointer, not `Option<*T>`; the wrapper checks for `null` and produces `Option<T>`/`Result`.

### 11.11 Comprehensive example

```cnt
use std.io.print

enum YapilandirmaHatasi {
    Dosya(DosyaHatasi),
    Satir { numara: Int, mesaj: String },
}

impl From<DosyaHatasi> for YapilandirmaHatasi {
    fn from(e: DosyaHatasi) -> YapilandirmaHatasi { YapilandirmaHatasi::Dosya(e) }
}

impl Show for YapilandirmaHatasi {
    fn show(self) -> String { self.message() }
}

impl Error for YapilandirmaHatasi {
    fn message(self) -> String {
        match self {
            YapilandirmaHatasi::Dosya(e) => "dosya: {e.message()}",
            YapilandirmaHatasi::Satir { numara, mesaj } => "satır {numara}: {mesaj}",
        }
    }
}

fn ayar_oku(yol: String) -> Result<Map<String, String>, YapilandirmaHatasi> {
    let icerik = std.fs.read_string(yol)?
    var sonuc: Map<String, String> = Map::new()
    var numara = 0
    for satir in icerik.split('\n') {
        numara += 1
        let satir = satir.trim()
        if satir.is_empty() || satir.starts_with("#") { continue }
        let parcalar = satir.split('=')
        if parcalar.len() != 2 {
            return Err(YapilandirmaHatasi::Satir { numara, mesaj: "beklenen anahtar=deger" })
        }
        sonuc.insert(parcalar[0].trim().to_string(), parcalar[1].trim().to_string())
    }
    Ok(sonuc)
}

fn main() {
    match ayar_oku("ayarlar.ini") {
        Ok(ayar) => print("yüklendi: {ayar.len()} anahtar"),
        Err(e) => print("hata: {e.message()}"),
    }
}
```

> **Note:** The `?` in the call `std.fs.read_string(yol)?` converts `DosyaHatasi` using the `From<DosyaHatasi> for YapilandirmaHatasi` implementation (11.3). If `.context(...)` were used, the error would first become `BaglamliHata<DosyaHatasi>`, which would also require `impl From<BaglamliHata<DosyaHatasi>> for YapilandirmaHatasi` (11.5; draft, S-42).

---

<a id="bolum-12"></a>
## 12. Memory Model

### 12.1 Principles

Cantle's memory model is the central thesis of plan §6: **"safety without GC"** — there is no garbage collector, yet memory errors in safe code (use-after-free, double-free, dangling pointer, data race) are prevented at compile time.

| Principle | Meaning |
|---|---|
| **No GC** | No runtime pauses; memory deallocation is deterministic (`drop`). |
| **Value semantics by default** | Assignment, passing, and returning are logical copies; copying collections is O(1) with copy-on-write (12.6). |
| **Ownership is unidirectional** | Every value has a single owner; moving (`sink`, assignment, return) transfers ownership (12.3, 12.4). |
| **Borrowing is not ownership** | `let T` and `inout T` are temporary access; a borrow cannot outlive the value it borrows (12.5, 12.11). |
| **Lifetimes are not written** | There is no lifetime-parameter syntax; the compiler infers regions (12.11). |
| **Unsafety is explicit** | Raw pointers, FFI, and allocators are only inside an `unsafe` block (12.16). |

### 12.2 Stack and heap

Where a value lives in Cantle is determined by its type and context:

| Value | Placement | Deallocation |
|---|---|---|
| Primitive types, `Char`, `Bool`, small `struct`/`enum`, tuple, `Array<T, N>` | **Stack** (in local variables) or inside the container (inline) | Automatically, at end of scope |
| `String`, `List`, `Map`, `Set`, `StringBuilder` | Header on the stack, **buffer on the heap** | Header is destroyed at end of scope; buffer is freed with `drop` |
| `Box<T>` | Header (pointer) on stack, `T` on heap | `T` is freed when `Box` is destroyed |
| `Shared<T>` | Header on stack, control block + `T` on heap | When the last `Shared` is destroyed |
| `Arena<T>` inside a `region` [0.2] | Region block on heap, bulk allocated | All at once when the `region` block ends |
| If `Array<T, N>` is very large | `Box<Array<...>>` (recommended) to prevent stack overflow | `Box` rule |

- Stack size is known at compile time; heap allocation happens at runtime and is an **explicit** operation (`List::new`, `String::from`, `Box::new`, `Shared::new`). There are no hidden allocations (`@noalloc` in 12.17).
- There is no concept of an "address" in safe code; there is only ownership and borrowing. Seeing or storing the address of a value numerically requires a raw pointer (`*T`, `*mut T`) and can only be done inside `unsafe` (12.16).

### 12.3 The concept of ownership

Every owned value has a single **owner**: a variable, a field, a collection element, a `Box`/`Shared`, or a return value. When the owner is destroyed, the value is destroyed as well (12.15).

- **Ownership can be transferred:** `let b = a`, `f(a)` (`sink`), `return a` — the source variable is marked "moved" and can no longer be used (12.4).
- **Ownership can be borrowed:** `f(&a)` (`inout`), `f(a)` (`let` parameter) — ownership is not transferred (12.5).
- **Ownership can be shared (read-only):** `Shared<T>` — multiple owners, immutable access (12.12).
- **Ownership can be collective:** `region` + `Arena<T>` — the region owns all nodes (12.14, 0.2).

### 12.4 Move

A **move** is the transfer of an owned value from one place to another. The compiler marks the moved variable as **moved**; subsequent use is an `E03xx` error ("use of moved value").

Places where a move occurs:

| Place | Example |
|---|---|
| Binding | `let b = a` |
| `sink` parameter | `tuket(a)` |
| Return | `return a` / final expression `a` |
| Struct/collection construction | `Nokta { x: a, y: b }`, `liste.push(a)` |
| Assignment | `x = a` |
| `match` pattern (ownership matching) | `match a { Some(x) => x, ... }` (T-48) |

Rules:

- **Partial move:** A field of a struct can be moved (`let x = n.x`); the entire struct can no longer be used, but unmoved fields can still be used.
- **A moved variable can be reassigned:** assigning a new value to a `var` variable gives it new ownership (5.6).
- **No moving in a loop:** moving an outer variable in the loop body is an error in the next iteration; a copy (`.clone()`) or borrow is required.
- **Can a value holding a borrow be moved?** A borrow (`let T` parameter) can be moved/copied (pointer copy), but **cannot be stored** (12.5).
- A move is **not a copy**: copyable types (primitive, tuple, `Array`, `Clone` call) are not moved; `let b = a` is a copy for those types.

### 12.5 Borrow

The no-copy way of passing a value to a function is a **borrow** (plan §6.3):

| Mode | Syntax | Call | Duration | Can it mutate? |
|---|---|---|---|---|
| Read-only borrow | `x: T` / `x: let T` | `f(a)` or `f(&a)` | Duration of call | No |
| Mutable borrow | `x: inout T` | `f(&a)` | Duration of call | Yes (only `var`) |

- A borrow **cannot be stored**: a borrow parameter cannot be bound to another variable, placed in a struct field, added to a collection, or returned (except for the special case of return type `let T`, 12.11).
- **`inout` is exclusive:** no other access (read or write) to the value is allowed during the call (12.9). This prevents data races at the language level.
- **Read-only borrows can be duplicated:** multiple `let` borrows can exist at the same time.
- **A borrow's lifetime is limited to the call:** in 0.1 it is possible to hold a borrow in a variable (`let r = &x`), but `r` lives only within the scope of `x` and prevents other uses of `x` (5.7).
- An `inout` borrow can only be taken from a mutable place expression (`var` variable, `var` field, `var` array element).

### 12.6 Copy-on-write (CoW)

Copying large values (`List<T>`, `Map<K, V>`, `Set<T>`, `String`) on assignment is **deferred**:

```cnt
var a = [1, 2, 3]
var b = a            // O(1): the same buffer is shared (copy-on-write)
b.push(4)            // copied here; a is still [1, 2, 3]
```

Rules:

- Observable behavior is **always value semantics**: changing `b` never affects `a`. CoW is only an optimization; the program cannot observe it.
- CoW is implemented with the buffer's **reference count** (non-atomic counter; 0.1 draft). If the count is 1, mutation is performed in place; if greater than one, it is copied before mutation.
- There is no difference between `let b = a` and `var b = a`; the `var` value is mutable, while the `let` value is not.
- **Explicit copy:** `a.clone()` always produces a separate buffer (independent of CoW sharing).
- **Borrowing and CoW:** passing a collection to a `let` parameter does not increment the CoW counter; a borrow is not a copy.
- **Difference from `Shared<T>`:** CoW has value semantics (the copy is independent); `Shared<T>` is shared ownership (all copies see the same value, which cannot be mutated).

### 12.7 `sink` parameters and ownership transfer

A `sink x: T` parameter **takes** ownership (plan §6.3: "`sink` moves"):

- The caller moves the value: after the call `tuket(b)`, `b` cannot be used.
- A `sink` parameter can be used like `var` in the body (mutable) and returned with `return` (the `tuket` example in plan §6.3: `fn tuket(sink b: Tampon) -> List<u8> { b.veri }`).
- A `sink` parameter can **store** a value (put it in another struct/collection), because it owns it.
- Do not write `&` for a `sink` parameter: `tuket(b)`, not `tuket(&b)` (`E00xx`/`E03xx`).
- A `sink` parameter cannot be used as an `inout` parameter (you cannot pass `&x`), but it can be used as a `let` parameter (borrowed).
- **Consuming methods:** a `sink self` receiver is a method that consumes the object (6.5), similar to `liste.into_list()`. In the 0.1 draft, `sink self` methods are rare; `sink` is mostly a function parameter.

### 12.8 Temporary values and expression ownership

- An owned value produced by an expression is **temporary**: unless bound, it is destroyed at the end of the expression (end of line).
- A temporary value can be passed to a `sink` parameter (`tuket(Tampon(veri: []))`); ownership is taken.
- A temporary value cannot be passed to an `inout` parameter (`ekle(&Tampon(veri: []), 1)` is an error), because it is not a mutable place.
- **Chaining:** in a call like `a.b().c()`, `a.b()` produces a temporary value and `.c()` is applied to it as a `let`/`inout` borrow; the temporary lives until the end of the expression.
- **Return value:** the value returned from a function is the caller's temporary; if it is not bound, it is destroyed.
- **Drop order:** temporaries in the same expression are destroyed in the reverse order of their creation (Draft; S-26).

### 12.9 Borrow conflict checking (aliasing)

At every use, the compiler checks the following rule: **a value can be borrowed either by multiple read-only borrows at the same time or by a single `inout` borrow; both cannot occur together.**

```cnt
fn ornek() -> Int {
    var l: List<Int> = [1, 2, 3]
    let a = l.len()          // read-only borrow: released when the call ends
    ekle(&l, 4)              // inout borrow: no conflict
    l.push(5)                // previous borrows have ended: no conflict
    a + l.len()
}
```

```cnt
fn topla(l: inout List<Int>, n: Int) -> Int { n }

fn hatali() -> Int {
    var l: List<Int> = [1, 2, 3]
    topla(&l, l.len())   // ERROR: `l` was first borrowed as `inout`, then read again in the same call
}
```

Rules:

- **Call-duration rule:** in a call like `f(&l, l.len())`, arguments are evaluated left to right (T-40); after `&l` is borrowed as `inout`, `l.len()` tries to access the same value → **error** (`E03xx`). Solution: compute `let n = l.len()` first.
- **Field-based disjointness:** **Different fields** of the same struct can be borrowed simultaneously: `f(&n.x, &n.y)` is valid (the fields are independent places). Two `inout` borrows of the same field are an error.
- **Collection elements:** `f(&l[0], &l[1])` is an **error** in the 0.1 draft (disjointness cannot be proven due to runtime bounds checking for indexing); borrow the elements sequentially.
- **Borrow lifetime:** a borrow lives until its last use (non-lexical), so the following code is valid:

```cnt
fn ornek2() -> Int {
    var l: List<Int> = [1, 2, 3]
    let n = l.len()
    l.push(4)
    l.push(n)
    l.len()
}
```

- **For the duration of an `inout` call,** there is no other access to the value; even the value's name cannot be used inside the call (on the caller's side).
- Borrow conflict errors have code `E03xx` ("borrow conflict"); the diagnostic shows where the two borrows begin.

### 12.10 Iteration and borrowing rules

`for` loops and iterators (4.9.1) operate through borrowing:

- **Read-only iteration:** `for x in liste` — `liste` is read-only borrowed for the duration of the call; `liste` cannot be mutated in the body (`push` → `E03xx`). `x` is a **borrow** of the element (not a copy); if a copy is needed, write `x.clone()` explicitly (S-38).
- **Mutable iteration:** `for x in liste.iter_mut()` or `for (i, x) in liste.enumerate_mut()` — the loop variable binds as `inout` and can only be used with a `var` variable (T-47): `for p in liste.iter_mut() { p.x += 1.0 }`.
- **Prohibition on modifying the collection:** mutating the source as `inout` during iteration (adding/removing an element) is `E03xx`; a new `List` is created when filtering elements (`filter`, `fold`, 4.9.1).
- **`break`/`continue` in a `for` body** drops the iterator and releases borrows.
- **Owned iteration:** `for x in liste.into_iter()` takes the source as `sink` and yields owned elements (`T`); the source cannot be used after the loop.
- **The iterator stores a borrow:** `let it = liste.iter()` — `it` stores a borrow; `liste` cannot be used as `inout` until `it` ends (4.9.1, S-37).
- **`@noalloc` and `for`:** borrowed iteration does not allocate; therefore, the example `for (p, v) in fizik.parcaciklar` in plan §6.6 is valid in an `@noalloc` function. The `(p, v)` tuple binds elements of the parallel arrays (the `x` array, the `vx` array) at the same index as `inout`/`let`; the syntax of this special pattern is marked as an open question in S-16.

### 12.11 Lifetime inference

There is **no syntax for lifetime parameters, lifetime markers, or lifetime variables** in Cantle (plan §6.4). The compiler infers the "region" of each borrow and applies these three rules:

1. **Parameter region:** a borrow passed to a function lives for the duration of the call.
2. **Return region:** if a function returns `let T`, the returned borrow is tied either to a `let`/`inout` parameter or to `self`; if there is a single parameter, there is no ambiguity; if there are multiple borrowed parameters and the return selects one of them, the compiler asks which one you mean (`E03xx`, "source of returned borrow is ambiguous").
3. **Caller checking:** the result of a function that returns a borrow takes the lifetime of the value to which it is bound at the call site.

```cnt
fn ilk(parcalar: List<String>) -> let String {
    &parcalar[0]        // the returned borrow is tied to the single borrowed parameter
}

fn uzun(parca: let String) -> Int { parca.len() }   // does not return a borrow: safe
```

Escape error:

```cnt
fn yerel_referans() -> let Nokta {
    let p = Nokta(x: 1.0, y: 2.0)
    p            // ERROR: p will cease to exist when this function's scope ends
}
```

```text
error[E0310]: `p` cannot be returned as a borrow; it outlives its scope
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` will be destroyed at the end of this scope
   |
help: return a copy of the value (`p.clone()`) or define `p` outside the scope
```

- **Lifetimes are not printed when required:** if the compiler is forced to infer lifetimes, it does not suggest lifetime syntax; it suggests **changing the structure of the code**: move the value (`sink`), copy it (`.clone()`), use `Shared<T>`, or move it into a `region` (plan §6.4).
- **Types that hold borrows:** `StringView` (4.6) is the only standard type that holds a borrow; in 0.1, a `StringView` bound to a variable can only be used within the source's scope. User-defined types cannot have borrowed fields (S-37).
- **`inout` projection in 0.3:** accessors that return a borrow of a field of an `inout` parameter will arrive in 0.3; in 0.1, accessors return values or `inout` is used directly (plan §6.4).
- **The lifetime of functions returning borrows** is indicated by the `let T` return type (5.7; `let` return types are an open question in S-05, T-05).

### 12.12 `Shared<T>` and `Weak<T>`

`Shared<T>` is shared **immutable** ownership (reference counting; plan §6.5). `clone()` increments the atomic counter (T-22); when the last `Shared` is destroyed, `T` is freed.

- **Immutability:** `T` inside `Shared<T>` cannot be mutated through the safe path. Mutable sharing arrives in 0.3 with `Shared<Mutex<T>>` (multithreaded) or `Shared<Cell<T>>` (single-threaded) (12.18).
- **`Weak<T>`** does not provide ownership; ownership is temporarily acquired with `upgrade() -> Option<Shared<T>>`. `Weak` is for breaking cycles.
- **`new_cyclic`:** for self-referential structs, the `Shared::new_cyclic(|zayif| ...)` callback receives a `Weak<T>` (Draft syntax: plan examples write `Shared.new_cyclic`; this document uses `::` as required by T-38, S-04).

```cnt
use std.io.print
use std.shared

struct Ebeveyn {
    ad: String,
    cocuklar: List<Shared<Cocuk>>,
}
struct Cocuk {
    ad: String,
    ebeveyn: Weak<Ebeveyn>,        // breaks the cycle: no ownership
}

fn agac_kur() -> Shared<Ebeveyn> {
    Shared::new_cyclic(|kok_zayif| Ebeveyn {
        ad: "kök",
        cocuklar: [Shared::new(Cocuk(ad: "yaprak", ebeveyn: kok_zayif.clone()))],
    })
}

fn main() {
    let kok = agac_kur()
    for c in kok.cocuklar {
        if let Some(e) = c.ebeveyn.upgrade() {
            print("{c.ad} → {e.ad}")
        }
    }
}
```

Rules:

- `Shared<T>` is `Send` only if `T: Send + Sync` [0.3] (S-25).
- **Leak risk:** a cycle that does not use `Weak` causes a leak; when `cantle lint` detects a possible `Shared<T>` cycle in struct fields, it issues a "possible cycle" warning (`L0xxx`).
- `Shared<T>` is more expensive than `Box<T>` because of the atomic counter; it is not used on the hot path (12.17 `@noalloc`).
- Other than `Shared::clone` and `Weak::upgrade`, the `Shared` API is small: `Shared::new`, `Shared::new_cyclic`, `Weak::new` (empty), `Shared::strong_count`, `Shared::weak_count` (draft names; decisions similar to S-42).

### 12.13 `Box<T>` and recursive types

`Box<T>` is a **single-owner** pointer that holds `T` on the heap. Use cases:

- **Recursive types:** a type cannot hold itself inline in its own field; `Box` is required:

```cnt
enum Liste {
    Bos,
    Dugum(deger: Int, sonraki: Box<Liste>),
}
```

- **Moving large values:** `Box::new(Array<u8, 65536>::new())` reduces stack usage.
- **Dynamic ownership:** `Box<dyn>` does not exist; `Box` holds a concrete `T` (10.11).

Rules: `Box::new(value)` allocates; `*b` (unboxing) moves `b` (`let x = *b`); `b.field` accesses via automatic unboxing (6.6); `Box<T>` is `Send` if `T: Send` [0.3]; `Box::new` is forbidden in an `@noalloc` function (`E0421`).

### 12.14 `region`, `Arena<T>` and `Id<T>` [0.2]

A `region` block creates an **arena** that owns all the nodes inside it; they are freed all at once when the block ends (plan §6.5). It is the basic tool for cyclic graphs, trees, and game ECSs.

```cnt
struct Dugum {
    deger: Int,
    komsular: List<Id<Dugum>>,     // index + generation: safe, GC-free, cache-friendly
}

fn grafik_isle() {
    region g {
        let a = g.alloc(Dugum(deger: 1, komsular: []))
        let b = g.alloc(Dugum(deger: 2, komsular: []))
        a.komsular.push(b.id())    // a → b
        b.komsular.push(a.id())    // b → a: cycle, but not a problem
        gez(a)
    }   // entire graph is freed all at once
}
```

Rules:

- `g.alloc(value)` places the value in the region and returns an `Arena<T>` handle; `Id<T>` is a generational handle (`t.id()`).
- **Lifetime:** values inside the region can only be used within the `region` block; they cannot be moved outside it (`E03xx`). The region handle (`g`) cannot leave the block.
- **`Id<T>` safety:** accessing with a deleted or generation-changed handle returns `Option` at runtime (an invalid handle yields `None`); the invalidation rules for `Id<T>` are open in S-33.
- **Region allocation is heap allocation:** an `@noalloc` function cannot open a `region` or call `alloc`; the function that creates the region cannot be `@noalloc` (12.17).
- `region` is in version 0.2; in 0.1, the compiler issues a "not supported in this version" (`E01xx`) diagnostic (16.5).
- **Draft decision:** the value of the `region` block is its final expression; `Shared`/`Box` values inside the region are destroyed at the end of the block according to the normal rules.

### 12.15 `Drop` and drop order

When a value leaves scope (end of block, `return`, `break`/`continue`, panic), it is **destroyed**: first, the `drop` method of the type that implements the `Drop` interface (10.7), then its fields in order.

- **Drop order:** local variables are destroyed in the **reverse order of their definition** (Draft; S-26). Temporaries in the same expression are destroyed in the reverse order of their creation.
- **`Drop`:** `interface Drop { fn drop(inout self) }`; the `drop` method takes `inout self`, and its body may panic, but a `drop` that panics **during destruction** terminates the process (T-29: double panic = abort).
- **Moved values are not destroyed:** the new owner destroys the moved value; the old scope does not.
- **`Drop` and `Clone`:** a type implementing `Drop` should not derive `Clone` (the compiler issues an `E09xx` warning); `clone` can be written manually.
- **Shadowing:** `let x = ...; let x = ...` — the old `x` is destroyed at the shadowing point (where the new binding is defined) (T-28).
- **The `drop` function:** `std.core.drop(value)` can be used to destroy a value early (draft name).
- **Resource leaks:** operating system resources such as files and sockets are also closed with `Drop` (`std.fs.File`).

### 12.16 Raw pointers and `unsafe`

The only way out of safe code is an `unsafe` block (plan §5.8, §6.7):

```cnt
@repr(c)
struct Baslik { uzunluk: u32, tur: u16 }

unsafe fn tamponu_kopyala(kaynak: *u8, hedef: *mut u8, n: Int) {
    var i = 0
    while i < n {
        // Rationale: `kaynak` and `hedef` are valid for at least `n` bytes and do not overlap (caller contract).
        *hedef.add(i) = *kaynak.add(i)
        i += 1
    }
}
```

Rules:

- **Raw pointer types:** `*T` (readable) and `*mut T` (writable). There are no raw pointers in safe code; an `unsafe` block or `unsafe fn` is required.
- **Permitted operations:** creating/reading raw pointers (the address of `&x` inside `unsafe`), reading/writing `*p`, `p.add(n)`, `transmute`, FFI calls, special allocator APIs.
- **Converting to a pointer:** `&x` (shared borrow) gives `*T`; `&mut x` can only be taken from a `var` place and gives `*mut T`. A raw pointer is not a borrow: it is read/written with `*p`; if it needs to be passed to a place expecting a borrow, it is borrowed again inside `unsafe` (`&*p`, `&mut *p`).
- **A rationale is required:** every `unsafe` block must include its rationale in a preceding comment; `cantle lint` issues a "missing unsafe rationale" warning (`L0xxx`).
- A call to an **`unsafe fn`** must also be inside an `unsafe` block; calling a safe function inside an `unsafe` block is allowed.
- **Undefined behavior:** the safe subset contains no UB; errors inside `unsafe` (invalid pointer, double-free, data race) are the caller's responsibility. **Cantle Miri** (0.3) catches UB in `unsafe` code at runtime; every library containing `unsafe` must pass Miri in CI.
- The **standard library** uses `unsafe` internally and provides a safe API externally; the target is for the proportion of packages using `unsafe` in the ecosystem to be below 5%.
- **`unsafe` and borrowing:** an `unsafe` block does not disable borrow checking; it only permits raw pointer operations.

### 12.17 `@noalloc`: hot-path guarantee

The `@noalloc` attribute lets the compiler prove that a function (and its callees) **cannot perform heap allocation** (plan §6.6). This is the "real-time" guarantee for game loops, audio, physics, core loops, and GPU kernels.

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {     // borrowed iteration: no allocation
        p.x += v.x * dt
        p.y += v.y * dt
    }
}

@noalloc
fn hatali() -> List<Int> {
    let l = [1, 2, 3]        // E0421
    l
}
```

```text
error[E0421]: `@noalloc` function cannot perform heap allocation
  --> oyun/kare.cnt:8:13
   |
 8 |     let l = [1, 2, 3]
   |             ^^^^^^^^^ allocates a `List<Int>` buffer on the heap
   |
help: use `Array<Int, 3>` (fixed-size, on the stack) or remove `@noalloc`
```

Rules:

- **Forbidden operations:** `Box::new`, `Shared::new`, growing `List` (`push`, `List` inference such as `[1, 2, 3]`), `String` concatenation (formatting containing `{}`, `String::from`), `region.alloc`, any function call that allocates, and all operations that can panic.
- **Permitted operations:** arithmetic, `Array<T, N>`, tuple, struct, borrowed iteration; not an allocation-free version of `print` — `print` formatting can allocate, so calling `print` in an `@noalloc` function is `E0421` (Draft decision; an allocation-free error channel may be added in 0.2).
- **Panics:** `@noalloc` functions can panic (panicking does not require allocation; the process terminates). `@no_panic` arrives as a separate attribute in 0.5 (16.4).
- **Generics:** generic `@noalloc` functions must not allocate in any instantiation; otherwise there is a compile error (`E0421`).
- **`region`:** `@noalloc` also forbids `region` allocation (a region is ultimately on the heap); the function that calls the region cannot be `@noalloc`, but code inside the region can be if it does not allocate (only reads/computes).
- **Checking scope:** `@noalloc` checks the call graph; functions called in the body must also be marked `@noalloc` (otherwise the compiler cannot prove the absence of allocation).

### 12.18 `Send`, `Sync`, `Mutex`, `Cell`, `Atomic` [0.3]

Concurrency arrives in 0.3 (16.2); the memory model is prepared for it today:

| Tool | Scope | Meaning |
|---|---|---|
| `Send` | Marker interface [0.3] | A value can be **moved** to another thread |
| `Sync` | Marker interface [0.3] | A value can be accessed **by borrowing** from other threads |
| `Mutex<T>` | `std.sync` [0.3] | Mutual exclusion lock; `lock() -> MutexGuard<T>` (the guard releases the lock with `Drop`) |
| `RwLock<T>` | `std.sync` [0.3] | Multiple readers / single writer |
| `Cell<T>` | `std.cell` [0.3] | Single-threaded interior mutability; copy-read / modify (`get`, `set`) |
| `AtomicU64`, `AtomicBool`, `AtomicUsize`... | `std.sync` [0.3] | Atomic operations (`load`, `store`, `fetch_add`, `compare_exchange`) |
| `Channel<T>` | `std.task` [0.3] | Actor/task messaging |

Rules:

- **There are no data races:** shared mutable state is established either with `Mutex`/`RwLock`/`Atomic` or with an actor (message passing); `Shared<T>` is immutable (12.12).
- `Shared<T>` is `Send + Sync` only if `T: Send + Sync`; this decision is open for `Weak<T>` in S-25.
- `Mutex<T>` is `Sync` if `T: Send`; `Cell<T>` is `Send` but not `Sync`.
- **There is no lock poisoning (draft):** `lock()` returns the lock even after a panic; lock-order violations (deadlocks) are not checked by the compiler.
- `Send`/`Sync` are automatic marker interfaces: they are declared as `unsafe interface Send {}` and can be implemented manually (10.7).

### 12.19 Decision and summary table

| Need | Tool | Section | Version |
|---|---|---|---|
| Single owner, transfer without copying | `sink` | 12.7 | 0.1 |
| Temporary mutation | `inout` | 12.5 | 0.1 |
| Shared reading, no copying | `let T` borrow | 12.5 | 0.1 |
| Value copy (CoW) | `var b = a`, `.clone()` | 12.6 | 0.1 |
| Recursive type | `Box<T>` | 12.13 | 0.1 |
| Shared, immutable graph | `Shared<T>` + `Weak<T>` | 12.12 | 0.1 |
| Cyclic graph, bulk lifetime | `region` + `Arena<T>` + `Id<T>` | 12.14 | 0.2 |
| Multithreaded sharing | `Mutex`/`RwLock`/`Atomic` | 12.18 | 0.3 |
| Single-threaded interior mutation | `Cell<T>` | 12.18 | 0.3 |
| Allocation-free hot path | `@noalloc` | 12.17 | 0.1 |
| Raw memory / C | `unsafe`, `*T`, `*mut T` | 12.16 | 0.1 |

**Honest summary of plan §6.8:** this model provides (1) zero GC pauses, (2) deterministic resource management, (3) a small runtime, (4) cyclic graphs, (5) no need to write lifetimes/borrows in most code, and (6) proven hot paths with `@noalloc`; the tradeoffs are design discipline for cyclic graphs, `Mutex`/`Cell`/actors for shared mutable state, borrow checking at boundaries (`inout`, `sink`, `region`), the atomic cost of `Shared<T>`, and the risk of leaks with `Weak`.

---

<a id="bolum-13"></a>
## 13. Modules and Packages

### 13.1 Source Files and Module Tree

The rule in plan §5.7 is three sentences: **file = module; directory = module tree; package = smallest compilation unit defined by `Cantle.toml`.**

| Concept | Rule |
|---|---|
| Extension | `.cnt` (required) |
| Encoding | UTF-8, BOM-less is recommended (BOM is ignored, T-02); line ending `\n` (CRLF is read, formatter writes `\n`) |
| File name | Is the module name: `geo.cnt` → `geo`. The name must be a `lower_snake_case` identifier (`E00xx`) |
| Root file | `src/main.cnt` in a binary package, `src/lib.cnt` in a library package |
| Directory | Module tree: `src/geo/sekilli.cnt` → `geo.sekilli`; `src/geo.cnt` and `src/geo/` can coexist |
| Within a file | Items (`fn`, `struct`, `enum`, `interface`, `impl`, `use`, `mod`, `test`, `bench`, `extern`) in any order; `use` and `mod` declarations are **recommended** at the beginning of the file |
| Hidden files | Files starting with `_` are not modules; the compiler ignores them |

**Draft decision:** There are no special file names such as `mod.cnt`/`lib.cnt`; the module's root is its own file (13.2). A file's submodules have the same name as its directory.

### 13.2 `mod` Declarations and Module Paths

A file **must declare** another module in order to use it:

> **In 0.1** the `cantle` interpreter loads modules directly from `use` declarations and does not
> require a `mod` line; see 13.3.1 for the rules it implements. The `mod` form below is the
> design for the static compiler.

```cnt
// src/main.cnt
mod geo
use geo.Nokta
use std.io.print

fn main() {
    let p = Nokta(x: 1.0, y: 2.0)
    print("{p.x}")
}
```

```cnt
// src/geo.cnt
pub struct Nokta { pub x: Float, pub y: Float }
```

Rules:

- An empty `mod name` declaration searches for the `name.cnt` file (or the `name/` directory): first in the same directory, then in the `src/` root.
- **Nested modules:** If `mod sekilli` is written in `src/geo.cnt`, the file searched for is `src/geo/sekilli.cnt`. The path is `geo.sekilli`.
- **Inline module:** Can be written with a `mod testler { ... }` body (the grammar supports it). In 0.1, visibility and path rules for inline modules are **Open question S-20**; they are subject to the same rules as file-based modules (Draft decision).
- **Root module:** `src/main.cnt` or `src/lib.cnt` is the root module; module paths start at the root (`geo.Nokta`, `geo.sekilli.Dikdortgen`).
- **Path separator:** module paths are written with `.` (T-38: `::` is for type-level associated items, `.` is for module paths and value access; S-04).
- **Duplicate declaration is an error:** declaring the same module twice with `mod` or providing two files with the same name is `E00xx`.
- **Cyclic modules are allowed:** `a.cnt` can use `b`, and `b.cnt` can use `a`; modules form a single type graph within compilation units (the “every type is visible everywhere” rule in 10.2).
- **A file joins only the module tree accessible from the root module:** a file not declared with `mod` is not compiled.

### 13.3 `use` Declarations

`use` introduces the **item** (type, function, constant, interface) in a module path into the current scope:

```cnt
use std.io.print
use geo.Nokta
use geo.sekilli.Dikdortgen as Dikdortgen
use std.collections.List
```

| Form | Meaning | 0.1 |
|---|---|---|
| `use a.b.c` | Introduces `c` | Yes |
| `use a.b.c as d` | Introduces `c` under the name `d` | Yes |
| `use a.b.*` | Introduces all **public** items of the `a.b` module | Yes (the grammar supports `.*`) |
| `use a.b.{c, d}` | Group | **No** — not in the grammar (Open question S-12) |
| `use a.b` (the module itself) | Introduces the module under the name `b`; accessed as `b.c` | Yes |
| `pub use a.b.c` | Re-export | Yes (the grammar supports `pub use`; Draft decision) |

Rules:

- `use` **only introduces a name**, it does not generate code; an unused `use` is a `W0xxx` warning.
- Introducing the same name twice is `E00xx`; resolve it with `as`.
- A local item (`fn`/`struct` in the same module) takes **precedence over** the name introduced by `use` (shadows it).
- **Prelude:** the language's core types (`Int`, `Float`, `Bool`, `Char`, `String`, `StringView`, `Option`, `Result`, `List`, `Map`, `Set`, `Array`, `Box`, `Shared`, `Weak`, `Iterator`, `Iterable`, and standard interfaces) are **automatically** visible in every file; no `use` is needed. I/O items such as `print`, `eprintln`, and file operations are **not** in the prelude: writing `use std.io.print` is required (Draft decision; S-31).
- **Fully qualified use:** writing `std.io.print("...")` without `use` is valid; the first component of the module path is the root module or the name of an external package.
- **Across packages:** an item from another package is accessed by the path `package_name.item` (if the dependency is declared in `Cantle.toml`); `use package_name.item` is recommended.

#### 13.3.1 As implemented in 0.1

The 0.1 interpreter (`cantle` 0.1.0) loads modules **directly from `use` declarations**: no `mod` declaration has to be written, and every `.cnt` file reached by a `use` is a module whose name is its file stem. The rules below are the ones the tool actually enforces today; where they are narrower than the draft above, the difference is listed in `compiler/CONFORMANCE.md`.

| Form | Meaning |
|---|---|
| `use helpers` | Loads `helpers.cnt` next to the importing file (or `helpers/mod.cnt`), or `helpers.cnt` in the project's `src/` directory |
| `use util.text` | Loads `util/text.cnt` (or `util/text/mod.cnt`) relative to the importing file, then `src/` |
| `use ./util/text`, `use ../shared`, `use ./a/b/c` | Relative to the directory of the importing file; `/` separates path components and `.cnt` is appended |
| `use helpers.greet` | Loads module `helpers` and introduces its public item `greet` directly |
| `use ./util/text.shout` | Same, through a relative path: the longest prefix that names a file is the module, the last segment is the item |
| `use helpers.*` | Introduces every `pub` item of `helpers` |
| `use helpers as h` | Introduces the module under the name `h`; items are reached as `h.greet` |
| `use json`, `use json.parse`, `use json.*` | A package dependency (or the project's own package, entry `src/<name>.cnt`); `use json` introduces the module `json` |
| `pub use helpers.greet` | Re-exports the name from the current module |
| `use std.env.*`, `use std.io.print` | Standard library; `std.io.print` and the prelude types are always available |

Rules the 0.1 tool enforces:

- **Resolution order.** A relative path (`./`, `../`) is resolved only from the importing file's directory. A plain path (`helpers`, `util.text`) is tried next to the importing file first, then in the project `src/` directory, then as a package: the first segment is looked up as a dependency in `Cantle.toml` (or the project's own package name), and the rest is a dotted path inside that package.
- **File or directory.** For a path `a/b`, the loader looks for `a/b.cnt` and then `a/b/mod.cnt`. A module name that matches an existing file wins over an item of the same name in a parent module.
- **Selective imports.** `use mod.item` and `use mod.*` work for relative, plain and package paths. An item imported this way is bound directly in the current scope.
- **Visibility.** Only items declared `pub` are visible outside their module. Accessing a private item is a runtime diagnostic: `` `hidden` is private in module `secret` `` with the hint to declare it with `pub`.
- **Load once.** A file is loaded at most once per run, however many modules import it, and its top-level `const`s and functions share that one instance.
- **Cycles are errors.** `a.cnt` importing `b.cnt` which imports `a.cnt` fails with `circular module dependency: a.cnt -> b.cnt -> a.cnt`; mutually recursive types across files are not supported in 0.1.
- **Diagnostics carry locations.** A missing module is reported at the `use` line with the file names that were looked for (`cannot find module `./nope`` followed by `looked for .../nope.cnt and .../nope/mod.cnt`); a missing item inside an existing package module is reported as `cannot find module `X` in package `Y``.
- **Tests in modules.** `test` blocks in an imported file run with the module name as a prefix (`helpers::greet works`); tests in the entry file run unprefixed.
- **Inline modules.** `mod name { ... }` parses, but the 0.1 interpreter flattens its items into the enclosing file; it does not create a separate namespace or a separate file search path.

```cnt
// examples/modules/main.cnt
use std.io.println
use greeter
use util.text as text

fn main() {
    let names = ["ada", "grace", "linus"]
    for name in names {
        println(greeter.greet(name))
    }
    println(text.repeat("-", 30))
    println(greeter.summary(names))
}
```

```cnt
// examples/modules/greeter.cnt — a module that itself imports another module
use util.text

const GREETING: String = "Hello"

pub fn greet(name: String) -> String {
    "{GREETING}, {text.capitalize(name)}!"
}
```

`greeter.cnt` imports `util.text` on its own; `main.cnt` imports the same file under the alias
`text`. The file is loaded once, and both modules see the same `capitalize` function.

### 13.4 Visibility (`pub`)

**Visibility is private by default** (within the module): an item can be accessed only from its own module and its submodules.

| Item | Private (default) | `pub` |
|---|---|---|
| `fn` | Within module | Throughout the package and externally (library API) |
| `struct` | Type is within module | Type is visible everywhere; **fields must be `pub` separately** |
| `struct` field | Only the module where it is defined | `pub x: Float` |
| `enum` | Type is within module | Type and **all variants** are visible everywhere (there is no per-variant visibility) |
| `interface` | Within module | Interface and its methods are visible everywhere |
| `impl` | — | Visibility is not written on `impl` blocks; a method may be `pub` |
| `type` (alias) | Within module | Visible everywhere |
| `const` | Within module | Visible everywhere |
| `mod` | Submodule is accessible only from the parent module | `pub mod` exposes the submodule |
| `extern "c"` block | Within module | `pub extern "c"` blocks are exposed |
| `test` / `bench` | Always private | There is no `pub test` |

Rules:

- Mixing `pub struct` and `pub` fields is permitted: `pub struct Nokta { pub x: Float, y: Float }` — `y` can only be read from the `geo` module.
- **Accessibility rule:** to access an item via `a.b.c`, each of `a`, `b`, and `c` must be accessible along the visibility chain; otherwise, `E02xx` ("private item").
- **`impl` blocks are written in the module that defines the type** (T-37, plan §7.2): writing an `impl` for a type in another module is `E09xx`.
- **`pub(crate)`, `pub(super)`, and `pub(in ...)` are not available in 0.1** (they are not in the grammar either; **Open question S-11**).
- Implementations generated by `@derive` receive the visibility of the item from which they are derived and are visible in the documentation (T-57).
- **Field privacy and struct invariant:** fields that are not `pub` are intended to preserve the struct's invariants; another module **cannot construct** the `Nokta { x: 1.0, y: 2.0 }` literal unless all fields are `pub` (`E02xx`). A constructor function (`Nokta::yeni(...)`) is required in this case.

### 13.5 Package: `Cantle.toml` and `Cantle.lock`

A package is the smallest compilation unit, defined by `Cantle.toml` (plan §14.1):

```toml
[package]
name = "web-sunucu"
version = "0.1.0"
edition = "2026"
license = "MIT OR Apache-2.0"
description = "Örnek Cantle web sunucusu"

[dependencies]
cantle-web = "0.5"
json = "1.2"
# Foreign-source packages (Section 16)
numpy  = { source = "pypi", version = "2.1", bridge = "auto" }
sqlite = { source = "c", version = "3.45", headers = "vendor/sqlite3.h" }

[dev-dependencies]
fuzz = "0.2"

[profile.release]
lto = true
panic = "abort"
```

| Section / field | Meaning | Required |
|---|---|---|
| `[package] name` | Package name (`lower-kebab-case`); unique in the registry | Yes |
| `[package] version` | Semver (`MAJOR.MINOR.PATCH`) | Yes |
| `[package] edition` | Language edition; `"2026"` for 0.1 | Yes |
| `[package] license`, `description` | License (SPDX expression), description | Recommended |
| `[dependencies]` | `ad = "sürüm"` or detailed table (`source`, `version`, `bridge`, `headers`, `features`) | No |
| `[dev-dependencies]` | For `test`, `bench`, and examples only | No |
| `[profile.release]` | Code-generation profile such as `lto = true`, `panic = "abort"` | No |

Rules:

- **Single lock file (`Cantle.lock`):** exact versions, source URLs, sha256 digests, bridge type, and platform information for all packages (Cantle and foreign) are stored here. `Cantle.lock` **must be checked into the repository**; `cantle build --locked` and `--frozen` are for reproducibility (plan §14.1).
- **Registry:** `pkg.cantle.dev`; sparse index + CDN; immutable tarballs; scoped names (`@user/package`) are for unverified publishers.
- **Foreign sources:** the `source = "pypi" | "npm" | "crates" | "c" | ...` field indicates that the package is fetched through Cantle Bridge (16.6).
- **Workspace:** single-package directories are supported in 0.1; multi-package workspaces will arrive in 0.2 (Draft decision).
- **Offline:** `--offline`; dependencies are reproduced from `Cantle.lock` and the content-addressed cache (`~/.cantle/cache`).

### 13.6 Standard library layers and module names

The layers from plan §15.1:

| Layer | Contents | Allocation | Platform |
|---|---|---|---|
| `core` | Primitives, `Option`, `Result`, iterators, slices, `StringView`, arithmetic, SIMD types, `Show`/`Format`, `Drop`, `Clone`, `Eq`, `Ord`, `Hash` | None | None (for embedded/core) |
| `alloc` | `Box`, `Shared`, `Weak`, `List`, `String`, `Map`, `Set`, `Arena`, `Id` | Yes | No |
| `std` | `io`, `fs`, `net`, `thread`, `sync`, `time`, `env`, `process`, `path`, `collections`, `json`, `regex`, `rand`, `hash`, `unicode`, `fmt`, `num`, `iter` | Yes | Yes (Windows/macOS/Linux) |
| `test` | `test`, `bench`, `expect`, `assert`, property testing (0.4), fuzz target | Yes | Yes |

**Module names and 0.1 status (draft):**

| Module path | Contents | Version |
|---|---|---|
| `std.core` | Primitives, `Option`, `Result`, standard interfaces; source of the prelude | 0.1 |
| `std.io` | `print`, `println`, `eprintln`, `read_line`, `stdout`, `stderr`, `BufReader`/`BufWriter` | 0.1 |
| `std.fs` | `File`, `read_to_string`, `write`, `metadata`, `Path` | 0.1 |
| `std.env` | `args() -> List<String>`, `var(ad) -> Option<String>`, `cwd()` | 0.1 |
| `std.process` | `exit(kod)`, `Command`, `Command::output()` | 0.1 |
| `std.collections` | `List`, `Map`, `Set`, `Deque`, `BinaryHeap`; `BTreeMap` in 0.3 | 0.1 |
| `std.shared` | `Shared`, `Weak` | 0.1 |
| `std.mem` | `Box`, `swap`, `replace`, `size_of`, allocator API (`unsafe` only) | 0.1 |
| `std.panic` | `panic`, `todo`, `unreachable`, backtrace hooks | 0.1 |
| `std.crypto` | `sha256`, `blake3`, `random_bytes` (hashing and secure randomness only) | 0.1 |
| `std.fmt` | Formatting helpers, `Format` implementations | 0.1 |
| `std.num` | Numeric helpers, `parse_int`, `parse_float` | 0.1 |
| `std.iter` | Iterator adapters (`map`, `filter`, `fold`, `zip`, `enumerate`) | 0.1 |
| `std.time` | `Instant`, `Duration`, `sleep` | 0.1 |
| `std.path` | Path joining, extension, normalization | 0.1 |
| `std.json` | JSON parsing and writing | 0.1 |
| `std.regex` | Regular expressions | 0.1 |
| `std.rand` | Pseudorandom number generators (non-cryptographic) | 0.1 |
| `std.hash` | Hash helpers; there is no `Hasher` (10.7: `Hash` interface) | 0.1 |
| `std.unicode` | Grapheme clusters, normalization | 0.1 |
| `std.net` | TCP/UDP sockets; HTTP client in 0.2 | 0.2 |
| `std.thread`, `std.sync`, `std.task` | Thread, `Mutex`/`RwLock`/`Atomic`, `Task`/`Channel` | 0.3 |

Rules (plan §15.2): there is **no hidden global state, hidden allocation, or hidden thread** in `std`; every cost is documented. `std` modules that use `unsafe` (allocator, string, io) pass Miri. TLS and cryptography (other than hashing) are **not written in-house**: verified C libraries are brought in through the bridge.

### 13.7 Entry point `main` and compilation units

- **Binary package:** `fn main()` is required in `src/main.cnt`. `main` takes no parameters and returns `()`; in 0.1, `main` cannot return `Result` (**Open question S-22**), and on error it panics or calls `std.process.exit(1)`.
- **Command-line arguments:** `main` takes no parameters; arguments are obtained through `std.env.args()` (T-39).
- **Library package:** `src/lib.cnt`; there is no `main`, and `pub` items are exposed externally.
- **Tests:** `test` blocks are compiled and run even without `main` (`cantle test`); `test` blocks **are not included in production builds** (plan §5.7).
- **Compilation unit:** the root file (`main.cnt`/`lib.cnt`) and all files reached through `mod`; there is no separate compilation (in 0.1, incremental compilation is at the file and query level, plan §13.3).
- **Targets:** cross-compilation with `cantle build --target <hedef>`; Tier 1 targets in 0.1 are `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`, and `x86_64-unknown-linux-musl`.

### 13.8 `cantle` command line (summary)

`cantle` is a single binary; it includes the compiler, package manager, formatter, linter, test/benchmark runner, LSP, REPL, documentation generator, profiler, and debugger front end (plan §11.2):

| Command | What it does |
|---|---|
| `cantle new <ad>` | New project scaffold (binary, library, web, CLI, game templates) |
| `cantle init` | Converts an existing directory into a Cantle package |
| `cantle add <paket>` | Adds a dependency (`--from pypi/npm/crates/...` for a foreign source) |
| `cantle build [--release] [--target ...]` | Builds; incremental, parallel, cached; `--locked`, `--frozen`, `--offline` |
| `cantle run [--watch] [--stats]` | Builds and runs; `--watch` reruns when a file changes; `--stats` reports allocation/time |
| `cantle test [--filter] [--coverage] [--fuzz]` | Tests; coverage; fuzz target |
| `cantle bench [--compare baseline]` | Benchmark; statistics (median, p95, confidence interval) |
| `cantle fmt [--check]` | Formats (one canonical form) |
| `cantle lint` | Lint (unsafe rationale, unused result, suspected loop...) |
| `cantle doc [--open]` | Generates documentation (including doc tests) |
| `cantle repl` | Interactive REPL (Cranelift JIT) |
| `cantle lsp` | Language server |
| `cantle dbg` | Debugger (DAP; LLDB/GDB backends) |
| `cantle profile` | Sampling profiler, flame graph |
| `cantle publish` / `cantle audit` / `cantle update` | Registry operations; security audit; update |
| `cantle target add <hedef>` | Installs a cross-compilation target |
| `cantle tree` / `cantle why <paket>` | Dependency tree; why a dependency was included |
| `cantle install <araç>` | Installs a CLI tool from the registry (`~/.cantle/bin`) |
| `cantle bind c --header <başlık> --library <kütüphane>` | Generates `extern "c"` declarations from a C header (15.6) |
| `cantle --explain <kod>` | Shows the explanation, example, and incorrect/correct code for a diagnostic code (17.7) |
| `cantle eval "<ifade>"` | Evaluates a one-line expression |
| `cantle help <konu>` | Help for a topic |

Additional rules: `.cnt` files can be run directly with `#!/usr/bin/env cantle`; diagnostics are colored, aligned, and support `--json` output; CLI startup is targeted at < 30 ms and incremental compilation for small changes at < 1 s.

### 13.9 Versioning, edition, and compatibility

- **Edition:** 0.1's edition is `2026`. `std` is tied to the language edition; after 1.0, breaking changes arrive only in a new edition (plan §15.2).
- **Deprecation:** announced at least one release in advance; marked with `@deprecated` (14.3), and the compiler produces a `W0xxx` warning.
- **Version pinning:** `cantle-toolchain.toml` (`channel = "0.3"`) selects a project-specific toolchain; `cantleup` channels are `stable`, `beta`, and `nightly` (plan §14.6).
- **Stability:** minor releases in 0.x may be breaking; this document is a **draft** and may change until the 0.1 release (1.2).

---

<a id="bolum-14"></a>
## 14. Attributes, Test and Benchmark Syntax

### 14.1 Attribute concept and general rules

An **attribute** (`@name` or `@name(arguments)`) is compile-time metadata attached to the **item** that follows it (function, struct, enum, interface, `impl`, `const`, `type`, `extern` block).

```ebnf
attribute      = "@" IDENT [ "(" [ attr_args ] ")" ] ;
attr_args      = attr_arg { "," attr_arg } [ "," ] ;
attr_arg       = [ IDENT ":" ] ( IDENT | literal | "-" INT_LIT ) ;
```

Rules:

- Attributes are written at the **start of an item**, on their own line; multiple attributes may be written one below another, and the same attribute (except for `@derive` in 14.2) **cannot be repeated** (`E01xx`).
- Attribute names are `snake_case` (`@must_use`, `@noalloc`, `@repr(c)`).
- Arguments may be identifiers (`c`, `ignore`), string literals (`"..."`), numeric literals, or in the form `ad: deger`. Attribute arguments are **not expressions**: they are limited to constants and identifiers.
- **In 0.1, defined attributes apply only to items.** The grammar also parses attribute syntax at the start of fields, variants, and statements (3.2); however, no attributes are defined for these positions in 0.1, so such syntax is an `E01xx` ("unknown attribute") error. Writing an attribute on a parameter or `match` arm is a syntax error (`E00xx`).
- An unknown attribute name is an `E01xx` ("unknown attribute") error; applying an attribute to an item of the wrong kind (e.g., `@derive` on a function) is also `E01xx`.
- **Attributes are not user-defined:** defining your own attribute (macro/procedural attribute) is not available in 0.1; it is not planned for future releases either (plan §4: "there are no macros").
- The complete list of attributes recognized in 0.1 is in 14.8.

### 14.2 `@derive`

`@derive(...)` generates implementations of standard interfaces for structs and enums. The detailed rules, table of derivable interfaces, and derivation rules are in **9.7**; only the attribute form is summarized here:

```cnt
@derive(Eq, Ord, Hash, Clone, Show)
pub struct Surum {
    pub ana: UInt16,
    pub yan: UInt16,
    pub yama: UInt16,
}

@derive(Eq, Clone, Show)
pub enum Yon {
    Kuzey,
    Guney,
}
```

- Derivable interfaces: `Eq`, `Ord`, `Hash`, `Clone`, `Default`, `Show`. `Format`, `Drop`, `From`, `Error`, and `Num` **cannot be derived** (they are written manually).
- `@derive` may be written multiple times; they are combined: `@derive(Eq)` + `@derive(Clone)` = `@derive(Eq, Clone)`.
- `Default` can be derived only for structs whose **all fields implement `Default`** and for **single-variant** enums (9.7).
- The derived `Show` format is `Ad { alan: deger, ... }` and is considered part of the API (T-57: visible in documentation).

### 14.3 `@must_use`, `@noalloc`, and `@deprecated`

**`@must_use`** — functions and types whose result must be used:

```cnt
@must_use
fn kaydet(yol: StringView, veri: StringView) -> Result<(), FsError> {
    todo()
}

fn main() {
    kaydet("not.txt", "merhaba")   // WARNING: `kaydet` result unused (W0xxx)
}
```

- If `@must_use` is applied to a function, a `W0xxx` warning is produced unless the call's return value is explicitly discarded with `let _ = ...`. In 0.1, `Result<T, E>` and `Option<T>` types are **not @must_use**; only explicitly marked functions are checked (11.9).
- Applying `@must_use` to a type is **Open question S-34**; in 0.1, it is valid only on functions (Draft decision).
- A warning is not an error; it can be made an error with `--deny warnings`.

**`@noalloc`** — a function that does not perform heap allocation (plan §6.6):

```cnt
@noalloc
fn kare_adimi(fizik: inout Fizik, dt: Float) {
    for (p, v) in fizik.parcaciklar {
        p.x += v.x * dt
        p.y += v.y * dt
    }
}
```

- The complete rules and diagnostics are in **12.17** (`E0421`).
- `@noalloc` applies only to functions; it also applies to methods (`fn` inside `impl`).
- `@noalloc` is a **call-graph** check: functions called in the body must also be `@noalloc`.

**`@deprecated`** — a deprecated item:

```cnt
@deprecated("0.3'te kaldırılacak: `eski_baglan` yerine `baglan` kullanın")
pub fn eski_baglan(adres: StringView) -> Result<(), NetHata> {
    baglan(adres)
}
```

- The argument is a **string literal**, and the message is recommended to state what should be used instead of the item.
- `@deprecated` produces a `W0xxx` ("deprecated item") warning wherever the item is used; it is not produced within the item itself.
- Deprecation policy: announced at least one release in advance (plan §15.2, 13.9). Removal without `@deprecated` is a breaking change.
- `@deprecated` does not produce a warning in tests or `test` blocks (it is legitimate for test code to exercise the old API).

### 14.4 `@fmt(ignore)`

`@fmt(ignore)` keeps an item in a form the formatter (`cantle fmt`) will not touch (plan §14.2, 02.3):

```cnt
@fmt(ignore)
const TABLO: Array<Int, 8> = [
    1,   2,   3,   4,
    5,   6,   7,   8,
]
```

- The formatter leaves the item's **own lines** as they are; it arranges blank lines around the item.
- Rationale: manually aligned tables, matrices, generated code.
- `@fmt(ignore)` is an **advisory** attribute: it has no semantic effect and does not change code generation.
- General rules for the formatter are in 02.7 (newline rule) and plan §14.2: one canonical form, comments are preserved, `cantle fmt --check` for CI.

### 14.5 `@repr(c)`, `@export(...)`, `@gpu`, and `@tile`

| Attribute | Applied to | Meaning | Version |
|---|---|---|---|
| `@repr(c)` | `struct` | Arranges fields according to the C ABI (9.8, 15.3) | 0.1 |
| `@export(c)` | `fn` | Exposes a function with the C ABI (by symbol name) (15.8) | 0.1 |
| `@export(py)` | `fn`, `struct` | Exposes a function/type to the Python bridge (16.6) | 0.4 |
| `@export(js)` | `fn` | Exposes a function to the JavaScript/TypeScript bridge | 0.5 |
| `@gpu` | `fn` | Compiles a function as a GPU kernel (SPIR-V) (16.3) | 0.4 |
| `@tile` | `fn` | Tensor loop tiling hint (plan §9.4) | 0.5 |

```cnt
@repr(c)
pub struct Kayit {
    pub kimlik: UInt32,
    pub boyut: UInt32,
}

@export(c)
pub fn kayit_boyut() -> Int {
    std.mem.size_of::<Kayit>()
}
```

- Parameter and return types of an `@export(c)` function must be **types with C equivalents** (integers, `Float`, `Bool`, `Char` (32-bit code point), `@repr(c)` structs, raw pointers); otherwise, `E01xx`/`E02xx`.
- An `@export(c)` function does not have to be `pub`; however, `@export` produces an externally exposed symbol, so writing `pub` is **recommended**.
- 0.4/0.5 attributes are parsed by the 0.1 compiler and produce a "not supported in this version" (`E01xx`) diagnostic (16.5).
- All rules concerning **`@repr(c)` structs** (C types, enum restriction S-28, `size_of`) are in 9.8.

### 14.6 `test`, `bench`, `expect`, and `assert`

Tests and benchmarks are **built into the language** and are not included in production builds (plan §5.7):

```cnt
test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

bench "nokta oluşturma" {
    Nokta(x: 1.0, y: 2.0)
}
```

**Syntax (grammar):**

```ebnf
test_item      = "test" STRING_LIT block ;
bench_item     = "bench" STRING_LIT block ;
```

| Item | Rule |
|---|---|
| `test "ad" { ... }` | The name is **required** and is a string literal; the body returns `()`. Attributes such as `pub` and `@derive` do not apply to tests. |
| `bench "ad" { ... }` | The body's final expression is the work being measured (`Nokta(...)` in the example); the runner executes this expression many times and reports statistics (median, p95, confidence interval — plan §11.2, §18.2). |
| `expect kosul` / `expect kosul, mesaj` | If the condition is false inside a test, the test **fails** and `message` is printed. Can be used only in a `test` body (and in `test` functions); `E00xx`/`E01xx` elsewhere. |
| `assert(kosul: Bool)` | A function from `std.core`: panics if the condition is false (`11.7`). Can also be used outside tests; `expect` is preferred in tests (S-40). |
| Helpers like `assert_eq` | Not available in 0.1 (S-40); `expect a == b` and `assert(a == b)` are sufficient. |

Rules:

- **Test isolation:** each `test` block is compiled like a separate function; a panicking test does not stop the others (the test is considered failed and the next test runs).
- **Helper functions:** helpers used by tests are written as `fn`; `test` blocks cannot **call another `test` block** (they have no names).
- **Filtering:** `cantle test --filter <metin>` filters by test name; `cantle test --coverage` produces a coverage report; `cantle test --fuzz` runs a fuzz target (plan §11.2).
- **Compiling tests:** `cantle build` does not compile tests; `cantle test` and `cantle bench` compile the package with the test configuration. Tests run even without `main` (**Open question S-35**: a separate entry point is not needed for `test` in a library package — Draft decision).
- **`expect` and `?`:** a `test` body does not return `Result`; `?` cannot be used. To test an error condition, use `match`/`if let` or panic on the error (`11.3`, S-22).
- **Doc tests:** ```` ```cnt ```` blocks in `///` doc comments are compiled and run with `cantle doc` and `cantle test --doc` (14.7).
- **Property testing and fuzz targets** arrive in 0.4 (`std.test` layer; plan §15.1).

### 14.7 Doc comments and doc tests

| Comment | Meaning |
|---|---|
| `/// metin` | Doc comment for the following item (T-03) |
| `//! metin` | Doc comment for the file (module); at the start of the file |

```cnt
//! Small vector helpers.

/// Computes the Euclidean distance between two points.
///
/// # Example
/// ```cnt
/// let a = Nokta(x: 0.0, y: 0.0)
/// let b = Nokta(x: 3.0, y: 4.0)
/// expect uzaklik(a, b) == 5.0
/// ```
pub fn uzaklik(a: Nokta, b: Nokta) -> Float {
    todo()
}
```

- `cantle doc [--open]` generates documentation; implementations generated by `@derive` are visible in the documentation (T-57).
- **Doc tests:** a code block labelled `cnt` in a doc comment is compiled with `cantle test --doc` (and `cantle doc`); blocks containing `expect` are run. Labels such as `ignore` or `no_run` are **not available** in 0.1 (a decision similar to S-41; Draft decision: the ```` ```cnt,ignore ```` form for excluding a block from testing will be considered in 0.2).
- Doc comments are written only with `///`, not with an attribute like `#[doc]`.

### 14.8 Attribute and test summary table

| Name | Item | Meaning | Version | Section |
|---|---|---|---|---|
| `@derive(...)` | `struct`, `enum` | Generates standard interface implementations | 0.1 | 9.7, 14.2 |
| `@must_use` | `fn` | Result must be used (warning) | 0.1 | 14.3, 11.9 |
| `@noalloc` | `fn` | Heap allocation forbidden (error `E0421`) | 0.1 | 12.17 |
| `@deprecated("...")` | any item | Deprecation warning | 0.1 | 14.3 |
| `@fmt(ignore)` | any item | Formatter does not touch it | 0.1 | 14.4 |
| `@repr(c)` | `struct` | C ABI layout | 0.1 | 9.8, 15.3 |
| `@export(c)` | `fn` | Exposes as a C symbol | 0.1 | 15.8 |
| `@export(py)` / `@export(js)` | `fn`, `struct` | Exposes to the Python / JS bridge | 0.4 / 0.5 | 16.6 |
| `@gpu` | `fn` | GPU kernel | 0.4 | 16.3 |
| `@tile(...)` | `fn` | Tiling hint | 0.5 | 16.4 |
| `@no_panic` | `fn` | Non-panicking function | 0.5 | 16.4 |

| Test item | Form | Version |
|---|---|---|
| `test "ad" { ... }` | Grammar item | 0.1 |
| `bench "ad" { ... }` | Grammar item | 0.1 |
| `expect kosul [, mesaj]` | Statement in test body | 0.1 |
| `assert(kosul)` | `std.core` function | 0.1 |
| `///` doc test (`cnt` block) | `cantle test --doc` | 0.1 |
| Property testing, fuzz target | `std.test` (0.4) | 0.4 |

---

<a id="bolum-15"></a>
## 15. C FFI and `extern "c"`

### 15.1 Overview and principles

The C ABI is the world's only universal stable binary interface and Cantle's **first bridge** (plan §16.3, 0.1). This section defines how C functions are called from Cantle, how Cantle functions are exposed to C, and the safety rules on both sides of the boundary.

| Principle | Meaning |
|---|---|
| **C calls are `unsafe`** | `extern "c"` functions are called only inside an `unsafe` block (12.16). |
| **The C ABI is written explicitly** | Every struct passed to C must be `@repr(c)` (9.8, 15.3). |
| **Raw pointers are at the boundary** | C pointers are `*T` / `*mut T`; `null` is valid only inside `unsafe` and only in a raw-pointer context (15.5). |
| **Error codes are mapped manually** | C does not return `Result`; a thin wrapper converts the error code to an `enum` error type (15.5). |
| **Ownership is the wrapper's responsibility** | A raw `extern "c"` declaration knows nothing about ownership; the wrapper determines and documents who allocates/frees (`Drop`, `close()`) (plan §16.3). |
| **Generation + manual writing** | `cantle bind c` generates signatures, `@repr(c)` structs, and constants; ownership decisions, error mapping, and `Drop` are written manually. |

### 15.2 `extern "c"` blocks

```ebnf
extern_block   = [ "pub" ] "extern" STRING_LIT "{" nls { extern_fn nls } "}" ;
extern_fn      = { attribute nls } "fn" IDENT "(" [ params ] ")"
                 [ "->" return_type ] [ effect_clause ] ;
```

```cnt
extern "c" {
    fn abs(girdi: Int32) -> Int32
}

fn mutlak(x: Int32) -> Int32 {
    unsafe { abs(x) }
}
```

Rules:

- An `extern "c"` block contains **declarations only**: `fn` lines have no body. The form `fn extern "c" fn ad(...) { ... }` with a body (a Cantle function callable from C) is also valid and is equivalent to `@export(c)` (15.8).
- The **ABI name** is a string literal: `"c"` is the only ABI in 0.1. Names such as `"system"`, `"stdcall"`, and `"cdecl"` are **not available** in 0.1 (**Open question S-28**); any name other than `"c"` produces `E01xx`.
- `extern "c"` blocks can be `pub`: `pub extern "c" { ... }` exposes the declarations in the block. The declarations themselves are not marked `pub`.
- **Calls require `unsafe`:** calling `abs(x)` without `unsafe { abs(x) }` is an `E03xx`/`E01xx` ("unsafe call") error.
- **Parameter types:** types with C equivalents (15.3). Cantle types such as `String`, `List`, `Map`, `Option`, `Result`, `enum`, closures, and `Box` cannot be passed to C (`E02xx`).
- **Return type:** `()` (C `void`), integers, `Float`/`Float32`, `Bool`, raw pointers, and `@repr(c)` structs (returning a struct in C depends on the ABI; the 0.1 draft supports only structs up to 16 bytes, S-28).
- **Name collisions:** declaring functions with the same name in two `extern "c"` blocks produces `E00xx`; aliasing with `as` is not possible (there is no `as` in `extern` declarations in 0.1; use different names).
- **Linking:** the library is declared with a `[dependencies]` entry in `Cantle.toml` (`source = "c"`, `headers = ...`) or with the `--link` option (plan §14.1). A missing symbol is a link-time error.

### 15.3 C types, `CStr`, and `@repr(c)` data layout

| C type | Cantle type | Note |
|---|---|---|
| `int`, `long`, `short`, `char` (integer) | `c_int`, `c_long`, `c_short`, `c_char` | Platform width matches C; use `Int32`, `Int64`, etc. for fixed width. |
| `unsigned int` ... | `c_uint`, `c_ulong`, `c_ushort`, `c_uchar` | |
| `size_t`, `ssize_t`, `ptrdiff_t` | `c_size`, `c_ssize`, `c_ptrdiff` | |
| `float`, `double` | `Float32`, `Float` | `Float` = 64 bits (4.3) |
| `_Bool` | `Bool` | 1 byte |
| `char32_t` / code point | `Char` | 4 bytes (T-18) |
| `void` | `()` | Return type only |
| `void*` | `*mut c_void` / `*c_void` | `c_void` is an opaque type |
| `char*` (C string) | `CStr` (read-only), `*mut c_char` (writable) | `CStr` is a non-owning, NUL-terminated view |
| `struct` | `@repr(c) struct` | 9.8 |
| function pointer | `extern "c" fn(...) -> ...` | 15.4 |
| C `enum` | `c_int` constants (`const`) | There is no `@repr(c) enum` in 0.1 (S-28) |

**`CStr`:** A **non-owning** view of a NUL-terminated byte sequence; it is produced from `String`/`StringView` with `to_cstr()` (`std.mem` / `std.core`) and converted to a Cantle `String` with `to_string()` (allocates and returns `Result` for invalid UTF-8: `to_string() -> Result<String, Utf8Hata>`).

```cnt
extern "c" {
    fn puts(metin: CStr) -> c_int
}

fn yazdir(metin: StringView) {
    unsafe {
        // Rationale: `to_cstr()` produces a temporary NUL-terminated buffer; it is valid for the duration of the call.
        puts(metin.to_cstr())
    }
}
```

Rules:

- `to_cstr()` produces a **temporary**; a `CStr` cannot be stored in a variable (it has no ownership, 12.11).
- `CStr` cannot contain an embedded NUL (`\0`); `to_cstr()` panics on an embedded NUL.
- `@repr(c)` structs can be passed directly to C; structs without `@repr(c)` cannot (`E02xx`).
- Fields of `@repr(c)` structs can only have types with C equivalents (9.8).

### 15.4 Function pointers and callbacks

C function pointers have the type `extern "c" fn(...) -> ...` (4.10):

```cnt
extern "c" {
    fn qsort(taban: *mut c_void, adet: c_size, boyut: c_size,
             karsilastir: extern "c" fn(*c_void, *c_void) -> c_int)
}

extern "c" fn sayi_karsilastir(a: *c_void, b: *c_void) -> c_int {
    unsafe {
        // Rationale: `qsort` calls this callback for an array of `*c_int`.
        let x: *c_int = transmute(a)
        let y: *c_int = transmute(b)
        if *x < *y { -1 } else if *x > *y { 1 } else { 0 }
    }
}
```

Rules:

- The `extern "c" fn(...)` type consists **only** of `extern "c" fn` items, `@export(c)` functions, and declarations in an `extern "c"` block; an ordinary `fn(...)` does not convert to this type (`E02xx`).
- C callbacks **must not panic** inside `unsafe`: a panic escaping an `extern "c" fn` body is undefined behavior (a panic cannot pass through the C stack; the process is terminated in 0.1, Draft decision; S-27).
- Capturing closures cannot be passed to C; use a `*mut c_void` "user data" parameter to carry context.
- The `as` operator is **not available** in 0.1 (**Open question S-09**); conversion between pointer types is done with `transmute` inside `unsafe` (as in the example above; the turbofish form `transmute::<*c_void, *c_int>(a)` is also valid, T-60).

### 15.5 Error codes, `errno`, and `null`

C functions do not return `Result`; they report errors with error codes, `errno`, or a null pointer (`null`) (11.10). The wrapper translates this contract into Cantle:

| C pattern | Wrapper |
|---|---|
| `int` return, `0` = success | `if kod != 0 { return Err(Hata { kod }) }` |
| `NULL` return | `if p.is_null() { return Err(...) }`; `Some`/value on success |
| `errno` | `let e = std.io.errno()` (draft name) and produce `Err` |
| output parameter (`*mut T`) | `var deger: T = ...` and `&mut deger` (15.7) |
| `size_t` length return | Check conversion from `c_size` to `Int` with `try_to_int()` (T-17) |

Rules:

- **`null`** is valid only inside `unsafe` and only in a raw-pointer context (`let p: *mut sqlite3 = null`); there is no `null` in safe code (plan §5.3: "there is no null"; there is `Option`).
- `is_null()` is a raw-pointer method; conversion to `Option` is the wrapper's responsibility.
- The error type can implement the `Error` interface (11.6) and be propagated to the upper layer with `?` (11.3).

### 15.6 Bridge generation: `cantle bind c`

```text
cantle bind c --header sqlite3.h --library sqlite3
```

Example from plan §16.3 (simplified; the generator produces the wrapper skeleton, the body is written manually):

```cnt
// generated declarations (simplified)
extern "c" {
    fn sqlite3_open(filename: CStr, db: *mut *mut sqlite3) -> c_int
    fn sqlite3_close(db: *mut sqlite3) -> c_int
    fn sqlite3_exec(db: *mut sqlite3, sql: CStr, cb: c_void, arg: c_void, err: *mut CStr) -> c_int
}

// safe wrapper (skeleton generated, body written manually)
pub struct Veritabani { ham: *mut sqlite3 }

pub struct SqliteHata { kod: c_int }

impl Veritabani {
    pub fn ac(yol: String) -> Result<Veritabani, SqliteHata> {
        var ham: *mut sqlite3 = null
        let kod = unsafe { sqlite3_open(yol.to_cstr(), &mut ham) }
        if kod != 0 { return Err(SqliteHata { kod }) }
        Ok(Veritabani { ham })
    }
}

impl Drop for Veritabani {
    fn drop(inout self) { unsafe { sqlite3_close(self.ham) } }
}
```

Notes:

- The `SqliteHata(kod)` notation in the plan example **implies a tuple struct**; tuple structs are not in the 0.1 grammar (**Open question S-14**). This document uses a regular single-field struct (`SqliteHata { kod }`).
- **Generated:** `extern "c"` signatures, `@repr(c)` structs, constants, enum values. **Written manually:** ownership decisions, error mapping, `Drop`.
- In 0.1, `cantle bind c` is based on `libclang`; macros in header files cannot be called (constants are parsed), variadic functions (the `printf` style) have limited support, and bitfields require a wrapper.
- **Compilation:** the system C compiler (MSVC, clang, gcc) or vendored sources are used; MSVC Build Tools are required on Windows (the installer checks this).
- `setjmp`/`longjmp` across Cantle stack frames is **forbidden**.

### 15.7 Ownership, memory, and lifetime rules

| Who allocates | Who frees | Pattern |
|---|---|---|
| C (`sqlite3_open`) | C (`sqlite3_close`) | Wrapper struct implements `Drop`; pointer is stored in a non-`pub` field |
| Cantle (`Box`, `String`) | Cantle | Borrowed by C only for the duration of the call: `veri.as_ptr()` / `veri.as_mut_ptr()` (draft names) |
| C allocates, Cantle frees | `free` wrapper | `unsafe { free(p) }` inside `Drop` |
| Cantle object passed to a C callback | Duration of the call | `*mut c_void` is valid only for the duration of the call; it cannot be stored |

Rules:

- **Borrowed buffer:** the pointer to `String`/`List` data passed to C becomes **invalid** when the collection grows or changes; changing the collection during a C call is forbidden on `unsafe` grounds (the borrow checker prevents it: `as_ptr()` returns a borrow, 12.9).
- The pointers passed in are valid **until the C call returns**; whether C stores the pointer is a contract the wrapper must document.
- **`Drop` order:** the wrapper struct's `drop` method takes `inout self` and frees the C resource; field structs run their own `Drop` (12.15).
- **Leak:** a wrapper that does not implement `Drop` causes a leak; `cantle lint` warns for `pub` structs with raw pointer fields and no `Drop` (Draft decision).

### 15.8 Exposing Cantle functions to C

```cnt
@export(c)
pub fn toplam(a: Int32, b: Int32) -> Int32 {
    a + b
}
```

- `@export(c)` emits a symbol (`toplam`) with the **C ABI** for the function; the C header is written manually with this declaration or generated with `cantle bind c --export` (draft).
- Parameter and return types must have C equivalents (15.3).
- `@export(c)` functions **must not panic**: a panic cannot pass through the C stack (15.4); the process is terminated in 0.1.
- The form `pub extern "c" fn toplam(a: Int32, b: Int32) -> Int32 { ... }` with a body is also valid and is equivalent to `@export(c)` (`extern "c"` in the `fn_item` grammar).
- A Cantle function called from C is not `unsafe`; however, if it uses raw pointers received from C, an `unsafe` block is required.

### 15.9 Boundaries and safety

- **C macros cannot be called** (constants are parsed); variadic functions are limited; bitfields require a wrapper; `setjmp`/`longjmp` are forbidden (plan §16.3).
- **`unsafe` rationale:** since every FFI call is in an `unsafe` block, a rationale comment is required (12.16, `L0xxx`).
- **Cantle Miri (0.3):** FFI boundaries cannot be checked with Miri; therefore, libraries containing `unsafe` must pass both Miri **and** sanitizers in CI (`cantle test --sanitizer=address|thread|undefined`, 0.2; plan §14.4).
- **Safety target:** fewer than 5% of packages in the ecosystem use `unsafe`; the C bridge makes up most of this budget, so wrappers are kept thin and provide a safe API (plan §6.7).
- **Foreign source packages:** the `source = "c"` entry in `Cantle.toml` pins the header file and version; `Cantle.lock` carries the sha256 digest (13.5).
- **Other bridges:** details of C++ (0.2), Python (0.4), JavaScript (0.2/0.5), and the WASM Component Model (0.4) are in 16.6.

---

<a id="bolum-16"></a>
## 16. Features Outside 0.1 and Future-Release Features

### 16.1 Overview and version markers

Cantle 0.1 "Spark" is deliberately a **small** language. This section summarizes features that are not in 0.1 but whose place in the grammar is **reserved**: their spellings, the release in which they will arrive, and what the 0.1 compiler does when it encounters these constructs.

| Feature | Spelling | Release | Section |
|---|---|---|---|
| Region allocation | `region g { ... }`, `Arena<T>`, `Id<T>` | 0.2 | 12.14, 16.4 |
| Dynamic interface | `any Arayüz` | 0.2 | 4.14, 16.4 |
| C++ bridge | `cantle bind cpp` | 0.2 | 16.6 |
| Browser target / JS bridge | `extern "js"`, `cantle bind js` | 0.2 | 16.6 |
| `async`/`await`, actors, `Send`/`Sync`, `Mutex`, `Task`, `Channel` | `async fn`, `actor`, `await` | 0.3 | 16.2 |
| Associated types | `type Oge` inside an `interface` | 0.3 | 4.19 |
| `block { }`, `par for ... reduce` | — | 0.3 | 16.2 |
| Tensors, `grad` effect, `@gpu`, `Tensor<...>` | `Tensor<Float32, [M, N]>`, `with grad` | 0.4 | 16.3 |
| Python bridge, `with py` | `py.import(...)`, `@export(py)` | 0.4 | 16.6 |
| WASM Component Model | `cantle add wasm:...` | 0.4 | 16.6 |
| Cantle UI, `no_std` mode, `@tile`, `Float8`, `Layout` | `Column(...) { ... }` (trailing lambda) | 0.5 | 16.4 |
| Game ECS, `@hot`, JVM/.NET bridges | `dunya.query(...)` | 0.6 | 16.4 |
| Mobile targets | `--target aarch64-apple-ios` etc. | 0.7 | 16.7 |

**Reserved words (T-01):** The 0.1 grammar **reserves** future-release keywords (`any`, `region`, `actor`, `async`, `await`, `with`, `par`, `reduce`): these words cannot be used as identifiers in 0.1 (`E00xx`); the 0.1 compiler recognizes these constructs syntactically and produces the "not supported in this release" diagnostic in 16.5. Rationale: to be able to add the grammar of future releases without colliding with 0.1.

All code snippets in this section are **design drafts**; the 0.1 compiler does not compile them.

### 16.2 Effects and concurrency [0.3]

**Effects** (plan §7.3): a `with` clause in a function signature that indicates the capabilities a function uses.

```ebnf
effect_clause  = "with" effect_name { "+" effect_name } ;
```

```cnt
fn kaydet(yol: String, veri: List<u8>) -> Result<(), FsError> with io {
    todo()
}

fn egitim_kaybi<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    todo()
}
```

| Effect | Meaning | Release |
|---|---|---|
| `io` | Access to the outside world, such as files/network (for testability) | To be evaluated in 0.5 |
| `async` | Function can be suspended (contains `await`) | 0.3 |
| `grad` | Function consists of differentiable operations; its derivative can be taken with `grad(f)` | 0.4 |
| `py` | Access to the Python interpreter (16.6) | 0.4 |

Rules (plan §7.3):

- Effects are **inferred and written**: a function that calls an `async` function also becomes `async`; you do not have to write this manually, the tool shows it in the signature. It **is required** to write them explicitly in public APIs (for contract readability).
- `@noalloc` is not an effect, but an **attribute**: effects express "what you can do," while attributes express "what you prove you cannot do" (plan §7.3).
- **There are no effects in 0.1:** a `with` clause is parsed by the 0.1 compiler and produces `E01xx` (16.5).

**Tasks, `async`/`await`, and actors [0.3]** (plan §8):

```cnt
actor Sayac {
    var deger: Int = 0
    fn artir() { deger += 1 }          // message: returns immediately
    fn oku() -> Int { deger }          // requests a response
}

async fn main() {
    let s = Sayac()
    s.artir()                          // send a message
    s.artir()
    let sonuc = await s.oku()          // wait for the response
    std.io.print("sayaç: {sonuc}")
}
```

| Concept | Rule |
|---|---|
| `async fn` | Calling it starts a **task**; `await` waits for the result. M:N scheduler (plan §8.1). |
| `actor` | State is inside the actor; it is accessed only through messages; there is a FIFO message order per actor. Calling an actor method is a **message**. |
| `Task` | Structured concurrency: `Task.all`, `Task.race`, `Task.any`. Tasks cannot escape their scope; all complete or are canceled before the scope ends. |
| `Channel<T>` | Typed channel between tasks (`send`, `recv`); `T` must be `Send`. |
| `Send` | Every value passed between actors must be `Send`: a copy of a value type, `Box<T>`, transfer with `sink`, or `Shared<T>` (immutable, atomic counter). |
| `par for ... reduce` | Parallel execution and reduction of independent iterations: `par for x in xs reduce s += x`. |
| `block { ... }` | Moves synchronous I/O calls inside to a separate thread; the scheduler is not blocked. |
| Cancellation | Checked at `await` points; propagates automatically through structured scope. |

**The color problem (plan §8.4):** Since `async` is an effect, there is a "color," but it is **not painted manually**: the caller automatically becomes `async`, while synchronous functions remain callable from anywhere.

**There are no data races (plan §8.2):** there is no shared mutable state; state is either inside an actor or protected by `Mutex`/`RwLock`/`Atomic` (12.18). Pony's reference capabilities are not adopted; three concepts are taught: **copy** (value), **transfer** (`Box`/`sink`), **share** (`Shared`, immutable).

### 16.3 Tensors, `grad`, and GPU [0.4]

**Tensors and shape types** (plan §9.2):

```cnt
let x: Tensor<Float32, [128, 784]> = Tensor.zeros()
let w: Tensor<Float32, [784, 10]>  = Tensor.randn(seed: 0)
let y = x.matmul(w)                 // Tensor<Float32, [128, 10]> — shape checked at compile time
// let z = x.matmul(x)              // ERROR: [128, 784] × [128, 784] are incompatible (E0501)
```

| Concept | Rule |
|---|---|
| Data types (dtype) | `Float32`, `Float16`, `BFloat16`, `Float8` (0.5), `Int8`, `Int32`, `Int64`, `Bool` |
| Shapes | Fixed dimensions `[128, 784]`; symbolic dimensions `B` (generic `B: Nat`); dynamic dimensions `?` (runtime check) |
| View / owner | `TensorView<Float32, [M, N]>` is a zero-copy slice; `Tensor` owns |
| Device | `Tensor<Float32, [M, N], Gpu>` (0.4) or `x.to(Gpu(0))` at runtime; the device is carried in the type, and CPU↔GPU copying is explicit |
| Memory layout | Row-major by default; `Layout` parameter (strided, NHWC) in 0.5 |
| Shape checking | Shape mismatches are caught at **compile time** with `E0501` (17.3) |

**Automatic differentiation — `grad` effect** (plan §9.3):

```cnt
fn kayip<B: Nat>(model: Net, x: Tensor<Float32, [B, 784]>, y: Tensor<Int32, [B]>) -> Float32 with grad {
    let logits = model.forward(x)
    cross_entropy(logits, y)
}

fn egit() {
    var model = Net.init(seed: 42)
    let opt = Adam.new(&model, lr: 1e-3)
    for adim in 0..<2000 {
        let (xb, yb) = mnist.next_batch(64)
        let (k, grads) = grad(kayip)(model, xb, yb)   // forward + backpropagation
        opt.step(&model, grads)
        if adim % 100 == 0 { std.io.print("adım {adim}: kayıp {k}") }
    }
}
```

- A function with `with grad` may contain only **differentiable operations** (tensor arithmetic, `matmul`, `relu`, `softmax`, `cross_entropy`...) and pure control flow; `print`, files, randomness, and `unsafe` are **rejected by the compiler** (plan §9.3).
- `grad(f)` generates the reverse-mode derivative; `grad(grad(f))` (Hessian) is in 0.5.
- A custom derivative can be written manually with `@derivative(of: fn)`; a `@no_grad` block turns off gradient recording (0.5).

**GPU kernels — `@gpu`** (plan §9.5):

```cnt
@gpu
fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(
    a: Tensor<Float32, [M, K]>,
    b: Tensor<Float32, [K, N]>,
    c: Tensor<Float32, [M, N]>,
) -> Tensor<Float32, [M, N]> {
    par for i in 0..<M, j in 0..<N {
        var acc = 0.0
        for k in 0..<K { acc += a[i, k] * b[k, j] }
        c[i, j] + acc
    }
}
```

- The first GPU target is **SPIR-V compute** in 0.4 (Vulkan, WebGPU; via translation to Metal); CUDA/HIP in 0.5.
- There are no raw pointers inside `@gpu` functions, only tensor views.
- `@gpu` functions can also be compiled and run on the CPU (for unit testing).
- `par for` is used on the CPU in 0.3 (parallel iteration) and on the GPU in 0.4; the `@tile` tiling hint is in 0.5 (plan §9.4).

### 16.4 Other future-release features

**`any` — dynamic interface [0.2]:** The `any Arayüz` type carries different concrete types through a single interface (4.14). The bounds of `any` are **Open question S-24**; in 0.2, `any Arayüz` is used with an `interface` name, and `any` on its own (any type) is not available (Draft decision).

**Game ECS and `query` [0.6]** (plan §10.2):

```cnt
use game.*

struct Position { x: Float, y: Float }
struct Velocity { x: Float, y: Float }

@noalloc
fn hareket(dunya: inout World, dt: Float) {
    for (p, v) in dunya.query(inout Position, let Velocity) {
        p.x += v.x * dt
        p.y += v.y * dt
    }
}
```

- `inout`/`let` in the call `dunya.query(inout Position, let Velocity)` is **special syntax** (not in the 0.1 grammar; **Open question S-16**: iteration binding mode). The ECS is archetype-based; components are stored in structure-of-arrays (SoA), and `query` returns cache-friendly slices; it is `@noalloc`.
- `Entity` is a generational handle; scene data can be freed in bulk at the end of a frame or scene with `region`/arena (12.14).
- `@hot` (toolchain in 0.3, game layer in 0.6) is a hot-reload marker.

**Cantle UI and `borrow self` [0.5]** (plan §12.3):

```cnt
use ui.*

struct Sayac {
    adet: Signal<Int> = signal(0)
}

impl Sayac {
    fn gorunum(borrow self) -> Node {
        Column(gap: 12, padding: 16, style: .kart) {
            Text("Sayaç: {self.adet.value}", style: .baslik)
            Row(gap: 8) {
                Button("−", on_click: || self.adet.update(|n| n - 1))
                Button("+", on_click: || self.adet.update(|n| n + 1))
            }
        }
    }
}
```

- The `borrow self` receiver is **active** in 0.1 and is equivalent to `self` (T-31, 6.5; Open question S-02); this spelling in the UI draft for 0.5 is already valid today. The `Signal`, `Node`, `Column`, and `Button` types in the UI draft are in the `cantle-ui` package (0.5).
- `Column(gap: 12) { ... }` is not a special macro: it is a function call whose last parameter is a closure (trailing lambda).
- The interface tree is built without a GC using `Arena<Node>` + `Id<Node>` (12.14); drawing and layout paths in the steady state are `@noalloc` (plan §12.2).

**Contracts and `@no_panic` [0.5]** (plan §7.4):

| Feature | Spelling | Meaning |
|---|---|---|
| Precondition | `requires condition` | Must be true at function entry; checked in debug mode, disabled with `--release` |
| Postcondition | `ensures condition` | Must be true on exit |
| Invariant | `invariant condition` | Struct invariant |
| No-panic | `@no_panic` | The function and its callees cannot panic (0.5) |
| `no_std` mode | `@no_std` / profile | Embedded and kernel code with `core` + `alloc` (0.5) |

- `requires`/`ensures`/`invariant` are not in the 0.1 grammar; they arrive in 0.5. `@no_panic` is a sibling of `@noalloc`: `@noalloc` means "no allocation," and `@no_panic` means "no panic" (12.17).

### 16.5 0.1 compiler behavior: "not supported in this release" diagnostic

The 0.1 compiler **parses** future-release constructs but **rejects** them: it produces a release diagnostic, not a syntax error. The diagnostic code is from the `E01xx` family (17.2).

```text
error[E0104]: `region` block is not supported in this release (0.1)
  --> src/grafik.cnt:4:5
   |
 4 |     region g {
   |     ^^^^^^^^ this construct will arrive in release 0.2
   |
help: in 0.1, use `Shared<T>` + `Weak<T>` (12.12) or `Box<T>` (12.13)
```

| Construct | Diagnostic | Recommendation |
|---|---|---|
| `region g { ... }`, `Arena`, `Id` | `E0104` | `Shared<T>`/`Weak<T>`, `Box<T>` |
| `any Arayüz` | `E0105` | Concrete type or generic `T: Arayüz` |
| `async fn`, `await`, `actor`, `Task`, `Channel` | `E0101` | Synchronous code until 0.3 |
| `with io` / `with grad` / `with py` | `E0102` | Remove the effect clause |
| `Tensor<...>`, `grad(...)`, `@gpu` | `E0103` | Arrays/loops until 0.4 |
| `@no_panic`, `requires`/`ensures`/`invariant`, `no_std` | `E0106` | Manual checks until 0.5 |
| `par for ... reduce`, `block { }` | `E0107` | `for` until 0.3 |
| `type Oge` inside `mod` (associated type) | `E0108` | Generic parameter until 0.3 (4.19) |
| `extern "js"`, `@export(py)`, `@tile` | `E0109` | The bridge/attribute arrives in that release |

- **Reserved words:** `any`, `region`, `actor`, `async`, `await`, `with`, `par`, `reduce` cannot be used as identifiers in 0.1; their use produces `E00xx` (T-01).
- **Attribute:** an unrecognized attribute produces `E01xx` (14.1); future-release attributes (`@gpu`, `@export(py)`, `@tile`, `@no_panic`) produce a diagnostic from this family in 0.1.
- Diagnostic code numbers (`E0101`…`E0109`) are **drafts**; they will be fixed for the 0.1 release according to the scheme in Section 17.

### 16.6 Cantle Bridge: one ecosystem, many sources

The principle in plan §16: **one entry point, many sources.** `cantle add numpy --from pypi`, `cantle add sqlite --from c`, and `cantle add lodash --from npm` are all the same command; the difference is `--from` and the bridge type.

| Bridge | Release | How |
|---|---|---|
| **C** | 0.1 | `extern "c"`, `@repr(c)`, `cantle bind c` (Section 15) |
| **C++** | 0.2 | Thin `extern "C"` shim + opaque handles; `libclang`-based `cantle bind cpp` skeleton in 0.4 |
| **JavaScript (browser)** | 0.2 | `extern "js"`, `cantle bind js`; strings/arrays in linear memory; `Promise` ↔ `async`; opaque `JsValue` handle |
| **WASM Component Model** | 0.4 | WIT interfaces; `cantle add wasm:...`; sandboxed with wasmtime |
| **Python** | 0.4 | Embedded CPython; `with py`, `py.import(...)`, `Py<Module>`; tensors pass zero-copy through DLPack — **0.4.2 status:** `std.py` ships a subprocess bridge (`py.eval`, `py.exec`, `py.import`, `py.call`, `py.close`, one persistent `python3` session, values and tensors crossing as JSON data); embedded CPython, `Py<T>` handles, DLPack and enforced `with py` are still planned (see `docs/PYTHON.md`) |
| **JavaScript (Node.js)** | 0.5 | `.node` addon with N-API (stable ABI); `cantle build --node` |
| **Rust, JVM, .NET** | 0.6 | Wrapper through the C ABI; JNI / .NET host |

**What 0.4.2 implements.** `use std.py` binds a `py` namespace with five functions: `py.eval(code)` evaluates a Python expression, `py.exec(code)` runs statements, `py.import(module)` imports a module into the session, `py.call(name, args)` calls a function or method by name with a list of arguments, and `py.close()` ends the session. `Int`, `Float`, `Bool`, `String`, `List`, `Map` with `String` keys, `null` and tensors (as nested lists) are converted in both directions; a Python object with a `tolist()` method is converted through it; a Python exception becomes a run-time error at the call site. `docs/PYTHON.md` is the guide.

**Python bridge example [0.4]** (plan §16.5) — the target design, not yet implemented:

```cnt
use py.*

fn numpy_ortalamasi(x: List<Float>) -> Result<Float, PyError> with py {
    let np = py.import("numpy")?
    let dizi = np.call("array", [x])?
    let ortalama = dizi.attr("mean")?.call([])?
    ortalama.as_f64()
}
```

Rules (plan §16.5, §16.6, §16.7):

- Python/JS objects are **not part of** Cantle's memory model: `Py<...>` and `JsValue` are opaque handles, their ownership is managed by the bridge; Python's GIL and JS's GC apply.
- **Best-effort types:** `cantle bind js` generates Cantle signatures from `.d.ts` files; TypeScript types do not exist at runtime.
- **Costs are documented honestly:** ~50–200 ns per call (JS); in the browser, every DOM access crosses the boundary, so batch updates are required in hot loops (plan §16.6).
- **Foreign packages** are declared in `Cantle.toml` with `source = "pypi" | "npm" | "crates" | "c" | "wasm"`; `Cantle.lock` carries the bridge type and sha256 digest (13.5).

### 16.7 Roadmap and stability

The phases in plan §19.1 (same as this document's version markers):

| Release | Name | Main deliverable |
|---|---|---|
| **0.1** | Spark | Language core, GC-free memory model, LLVM, C FFI, CLI, LSP-min, std-core, 3 operating systems |
| 0.2–0.3 | Tools | `region`, `any`, wasm, package manager + registry alpha, full LSP, debugger, REPL, C++ shim, async/actors (0.3), playground |
| 0.4 | AI | Tensors, `grad`, `cantle-ml`, GPU (SPIR-V), Python bridge, ONNX/DLPack, WASM Component |
| 0.5 | Cantle UI | Desktop UI (3 OS), 25 widgets, hot reload, inspector, accessibility foundation |
| 0.6 | Game | ECS, 2D rendering, audio, asset pipeline, hot reload, example game |
| 0.7–1.0 | Maturity | Mobile (0.7), JVM/.NET bridges, language reference 1.0, edition, stability, security audit |

- **0.1 exit criteria** (plan §19.1): 150+ conformance tests, 6 benchmarks, speed within 20% of Rust on n-body, 0.1.0 release, 0 panics in 24-hour fuzzing.
- **Stability:** after 1.0 there are no breaking changes; breaking changes come only in a new edition; deprecations are announced at least one release in advance (plan §15.2, 21.4).
- **This document is a draft:** the design drafts in Section 16 may change through the RFC process before the 0.1 release (1.2).

---

<a id="bolum-17"></a>
## 17. Diagnostic Code Scheme — Draft

### 17.1 Diagnostic format and principles

Plan §13.4: each diagnostic is derived from a code (`E0xxx` error, `W0xxx` warning, `L0xxx` lint); `cantle --explain E0421` shows the explanation, example, and incorrect/correct code. Diagnostics have **three parts**: **what happened**, **why it happened**, **what you can do**. The goal is Rust's diagnostic quality; this is fixed starting with 0.1 through "diagnostic tests" (golden tests).

```text
error[E0310]: `p` cannot be returned as a borrow; it lives longer than its scope
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` will be destroyed at the end of this scope
   |
help: return a copy of the value (`p.clone()`) or define `p` outside the scope
```

Formatting rules:

| Element | Rule |
|---|---|
| Header | `error[CODE]: <what happened>` — one line; a second sentence separated by a semicolon gives the **reason** |
| Location | `--> file:line:column` (1-based); file path is relative to the working directory |
| Source | Line number, `\|` bar, source line, `^` marker, and a short explanation below it |
| Help | `help: <what you can do>` — at most one line; multiple suggestions are joined with `or` |
| Note | `note: ...` — additional context (e.g. "borrow started here") |
| Warning | `warning[W0xxx]: ...` — same format |
| Lint | `lint[L0xxx]: ...` — in `cantle lint` output |
| Output | Human-readable (colored, aligned) or `--json` (editor/CI) |
| Order | Diagnostics are in **deterministic** order (file, line, column, code); this does not change in parallel compilation either (plan §13.3) |

Principles:

- **Codes are stable:** a diagnostic code acquires a meaning once and its meaning does not change; the code of a removed diagnostic is **not reused**.
- **Codes are draft:** the numbers in this section may change until the 0.1 release; they are fixed at release and `cantle --explain` explanations are linked to the document.
- **Error recovery:** the parser produces a meaningful CST even for invalid code; the focus is on one error rather than dozens of misleading errors after an error (plan §13.3).
- **Help is required:** an actionable `help:` line is written for every error (where possible); empty help such as "invalid syntax" is not accepted.

### 17.2 Code families

The code format is `E0xxx`/`W0xxx`/`L0xxx`: the first two digits are the **family** (subsystem), and the last two are the order within the family. By family:

| Family | Topic | Typical examples | Section |
|---|---|---|---|
| `E00xx` | **Lexing and parsing** | unexpected token, missing `)`, semicolon (`;`), invalid integer literal, incorrect indentation/newline | 2, 3 |
| `E01xx` | **Version, attribute, configuration, ABI** | "not supported in this version" (`E0101`…`E0109`), unknown attribute, invalid `extern "..."` ABI name | 14, 15, 16.5 |
| `E02xx` | **Type checking** | type mismatch, unknown type, wrong argument count/name, private item access, bound not satisfied, `Eq` for `Float` | 4, 6, 9, 10 |
| `E03xx` | **Ownership, borrow, lifetime** | use of moved value, aliasing conflict, assignment to `let`, `&` where there is no `inout`, escaping `E0310` | 5, 12 |
| `E04xx` | **Pattern and allocation checking** | `E0401`–`E0419`: `match` incompleteness (not exhaustive), pattern type mismatch; `E042x`: `E0421` `@noalloc` allocation | 8, 9, 12.17 |
| `E05xx` | **Tensor shape [0.4]** | `E0501` shape mismatch, `E0502` unknown device, `E0503` operation outside `grad` | 16.3 |
| `E09xx` | **Interface and `impl` conformance** | missing method, extra method, signature mismatch, duplicate `impl`, `impl` in wrong module, `@derive` conflict | 9.7, 10 |
| `W0xxx` | **Warning** (compiler) | unused variable, unused `use`, `@must_use` result, `@deprecated`, unreachable code | 14 |
| `L0xxx` | **Lint** (`cantle lint`) | missing unsafe rationale, possible cycle, unused result, FFI field without `Drop` | 12.12, 12.16, 15.7 |

**Note:** `E04xx` is divided into two subranges: `E0401`–`E0419` for pattern matching, `E0420`–`E0429` for resource/allocation checking. `E0421` is a code fixed in plan §6.6 (`@noalloc`).

### 17.3 Shape and future-release diagnostics

The `E05xx` family is reserved for **tensor and shape** checking; it becomes active in 0.4. There are no codes in this family in 0.1; the 0.1 compiler rejects tensor constructs with `E0103` (16.5).

**Status in 0.4.1.** `E0501` is active: `cantle check` runs a gradual shape analysis over `std.tensor` calls (constructors, broadcasting, `matmul`, `transpose`, `swap_axes`, `reshape`, `ravel`, `slice`, `get`, `index_select`, `cat`, `stack`, reductions, `cross_entropy`, `mse_loss`) and reports a contradiction where it occurs, naming the operation, both shapes and the rule to fix it. Shapes it cannot see (function results, parameters, run-time dimensions) stay unknown and silent, branches are joined, loop-carried tensors are widened and `const` dimensions are folded. `E0503` (`with grad`) is active too. `E0502` and `E0504` are reserved for the GPU and symbolic-shape work and are not emitted yet.

```text
error[E0501]: tensor shapes are incompatible for `matmul`
  --> src/model.cnt:12:15
   |
12 |     let z = x.matmul(x)
   |             ^^^^^^^^^^^ `[128, 784]` × `[128, 784]`: inner dimensions `784` and `128` are not equal
   |
help: use `x.transpose()` to get `[784, 128]` or multiply by the `w` tensor (`[784, 10]`)
```

| Code | Name | Example | Version |
|---|---|---|---|
| `E0501` | Tensor shape mismatch | `[128, 784]` × `[128, 784]` | 0.4 |
| `E0502` | Device mismatch | CPU tensor and GPU tensor in the same operation | 0.4 |
| `E0503` | Non-differentiable operation (`with grad`) | `print` in a `grad` function | 0.4 |
| `E0504` | Dynamic shape (`?`) runtime check failed | `reshape` | 0.4 |

### 17.4 Example diagnostics

**Escape (ownership) — `E0310`** (plan §6.4):

```text
error[E0310]: `p` cannot be returned as a borrow; it lives longer than its scope
  --> src/main.cnt:3:5
   |
 3 |     p
   |     ^ `p` will be destroyed at the end of this scope
   |
help: return a copy of the value (`p.clone()`) or define `p` outside the scope
```

**Allocation (`@noalloc`) — `E0421`** (plan §6.6):

```text
error[E0421]: an `@noalloc` function cannot perform heap allocation
  --> oyun/kare.cnt:8:13
   |
 8 |     let l = [1, 2, 3]
   |             ^^^^^^^^^ `List<Int>` buffer allocates on the heap
   |
help: use `Array<Int, 3>` (fixed size, on the stack) or remove `@noalloc`
```

**Aliasing conflict — `E0320`** (12.9; draft code):

```text
error[E0320]: `l` is used again here while borrowed as `inout`
  --> src/main.cnt:5:17
   |
 5 |     topla(&l, l.len())
   |            --  ^^^^^^ second access: `inout` borrow is active
   |            |
   |            `inout` borrow started here and lasts for the duration of the call
   |
help: first compute `let n = l.len()`, then call `topla(&l, n)`
```

**Version diagnostic — `E0104`** (16.5):

```text
error[E0104]: `region` blocks are not supported in this version (0.1)
  --> src/grafik.cnt:4:5
   |
 4 |     region g {
   |     ^^^^^^^^ this construct will arrive in version 0.2
   |
help: in 0.1, use `Shared<T>` + `Weak<T>` (12.12) or `Box<T>` (12.13)
```

**Warning — `W0103`** (14.3):

```text
warning[W0103]: result of `@must_use` function was not used
  --> src/main.cnt:6:5
   |
 6 |     kaydet("not.txt", "merhaba")
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this `Result<(), FsError>` value is being ignored
   |
help: propagate it with `?` or write `let _ = kaydet(...)` to ignore it intentionally
```

### 17.5 Warnings (`W0xxx`)

Warnings do not stop compilation; they can be turned into errors with `--deny warnings`, and are reported by `cantle lint`.

| Code | Name | Example | Section |
|---|---|---|---|
| `W0101` | Unused variable | `let x = 1` and never using it | 5 |
| `W0102` | Unused `use` | `use geo.Nokta` but `Nokta` is not used | 13.3 |
| `W0103` | `@must_use` result not used | `kaydet(...)` | 14.3, 11.9 |
| `W0104` | Use of `@deprecated` item | `eski_baglan(...)` | 14.3 |
| `W0105` | Unreachable code | statement after `return` | 8.7 |
| `W0106` | Unused `var` (a `var` that is never modified) | `var x = 1` with no subsequent `x = 2` | 5 |

Rules:

- `let _ = expression` is an explicit ignore and suppresses `W0103` (8.3).
- Variable names beginning with `_` (`_gecici`) do not produce `W0101`.
- **Redundant assignment (`x = x`) does not produce a warning** (T-27, 5.9); there is no such lint in 0.1.

### 17.6 Lint rules (`L0xxx`)

In addition to warnings produced by the compiler, `cantle lint` checks style and safety rules (plan §11.2: "unsafe rationale, unused result, possible cycle..."). Lint rules are **advisory**: they are not errors, but they can be turned into errors with `--deny lint`.

| Code | Name | What it looks for | Recommendation | Section |
|---|---|---|---|---|
| `L0001` | `missing unsafe rationale` | No rationale in the comment before an `unsafe` block | Write `// Rationale: ...` above the block | 12.16 |
| `L0002` | `possible cycle` | `Shared<T>` cycle in struct fields (not broken with a `Weak<T>`) | Break the cycle with `Weak<T>` (12.12) | 12.12 |
| `L0003` | `unused result` | Result of a call returning `Result`/`Option` is ignored, but not marked `@must_use` | `?`, `match`, or `let _ =` | 11.9 |
| `L0004` | `FFI handle without Drop` | Raw pointer field in a `pub` struct but no `Drop` | Implement `Drop` or make the field private (15.7) | 15.7 |
| `L0005` | `unused label` | Label in a labeled loop that is never used | Remove the label | 8.6 |
| `L0006` | `non-constant const` | Expression that allocates in a `const` item | Use a constant expression | 5.8 |

Rules:

- Lint output has the form `lint[L0001]: ...`; it is machine-readable with `--json`.
- Lint rules can be **disabled** (`cantle lint --allow L0001`), but the `unsafe rationale` rule (L0001) has **recommended** status as required by the plan; every library containing `unsafe` should keep it enabled in CI.
- The lint list is a draft; new rules may be **added** after 0.1, but the meaning of existing codes does not change.

### 17.7 `--explain`, JSON output, and diagnostic tests

- **`cantle --explain <code>`:** shows the code's explanation, example, and incorrect/correct code comparison (plan §13.4). Explanations are linked to Section 17 of this document and the error index at `docs.cantle.dev`.
- **`--json`:** each diagnostic is an object in the form `{ "code": "E0310", "severity": "error", "message": "...", "file": "...", "line": 3, "column": 5, "help": "...", "notes": [...] }` (field names are draft).
- **Diagnostic tests (golden tests):** there is at least one test for every diagnostic code that compares the expected `error[CODE]: ...` output exactly; the test fails if the diagnostic text changes (plan §13.4).
- **Diagnostic order is deterministic** (file, line, column, code); `--json` output is also produced in this order.
- **Editor experience:** the LSP publishes the same diagnostics; thanks to error recovery, it offers meaningful suggestions even with incomplete code.

---
<a id="bolum-18"></a>
## 18. Open Questions

> **Status of open questions.** All 42 open questions (`S-01…S-42`) were decided on 27 December 2026. The decisions are recorded in [`docs/reference/Open-Questions-Decisions.md`](Open-Questions-Decisions.md). The 18.2 table below is kept as the original record and is not rewritten here.

### 18.1 How to use this list

This section gathers in one place the points that the plan (or this reference draft) **does not decide**. Each row is an **open question** (`S-xx`); if you see `S-xx` somewhere in the body text, the rule there is a **draft decision**, not final.

| Field | Meaning |
|---|---|
| **ID** | Stable identifier; in-text links use it. |
| **Topic** | The decision under discussion. |
| **Options** | The options considered (briefly). |
| **Recommendation** | This draft's inclination; not binding. |
| **Section** | The relevant reference section. |

Rule: When an `S-xx` is closed, the relevant **draft decision (T-xx)** in this document is also updated, and the question is removed from the table and entered in the decision log in 18.3. Before the 0.1 release, **all** `S-xx` questions must either be closed or marked "post-0.1".

### 18.2 Open questions table

| ID | Topic | Options | Recommendation | Section |
|---|---|---|---|---|
| S-01 | Are `loop` and labeled loops permanent in 0.1? | (a) Keep them (T-12); (b) remove `loop`, only `while`/`for`; (c) keep labeled loops, remove `loop` | (a) keep: because `break` carries no value, `loop` is only a name for "infinite loop"; harmless | 8.6 |
| S-02 | `borrow self` receiver | (a) Equivalent to `self` (T-31); (b) remove it; (c) `self` = `borrow self`, plus `inout self` | (a) keep equivalent in 0.1; if UI (0.5) needs the distinction, (c) | 6.5 |
| S-03 | Struct construction: `{ }` or `( )` as the single form? | (a) Both (T-53); (b) only `{ }`; (c) only `( )` | (a) both in 0.1; consider removing `( )` in 1.0 | 9.3 |
| S-04 | Separator for type-level associated items: `::` or `.`? | (a) `::` (T-38); (b) `.` (plan examples: `Shared.new`); (c) both depending on context | (a) `::`; plan examples must be updated before 0.1 | 6.11, 12.12 |
| S-05 | `let T` in return type | (a) Keep it (T-05); (b) a separate syntax like `&T`; (c) borrow return only in `self` methods | (a) keep: the only way to return a borrow | 5.7, 12.11 |
| S-06 | Return type inference | (a) Not inferred (T-24: if omitted, `()`); (b) inferred from the body in a `fn` with a block; (c) inferred only in private functions | (a) explicit in 0.1; inference can be considered in a later release | 6.4, 4.17 |
| S-07 | Default parameters / delayed initialization | (a) None (0.1); (b) default parameters; (c) `let x: T` then a single assignment | (a); alternatively, the `if` expression and `Nokta::yeni` are enough | 6.3, 5.3 |
| S-08 | `region.alloc` return type and region handle | (a) `Arena<T>` handle, access with `Id<T>`; (b) return `Id<T>` directly; (c) a borrow like `&T` | (a) decide in 0.2; closed in 0.1 | 12.14 |
| S-09 | `as` conversion operator | (a) None; explicit `to_*` methods (T-17, T-43); (b) `as` only between numbers; (c) `as` only between pointers | (a) none; pointer conversion is `transmute` | 7.9, 4.3, 15.4 |
| S-10 | Integer design: default `Int` (i64), short names (`u8`, `i64`), overflow behavior, `isize`/`usize` | (a) T-07/T-14/T-61 (overflow panics, short names are aliases); (b) add platform-dependent `isize`/`usize`; (c) overflow wraps in release | (a); `S-36` was merged into this question | 4.3 |
| S-11 | `pub(crate)`, `pub(super)` visibilities | (a) None (0.1); (b) add `pub(package)`; (c) `pub` + `internal` as a separate word | (a); (b) can be considered for multi-module libraries | 13.4 |
| S-12 | `use` grouping and renaming | (a) `as` exists, no grouping (0.1); (b) add `use a.{b, c}`; (c) `use a.b as _` (import without binding) | (a); grouping can be added to the grammar in 0.2 | 13.3 |
| S-13 | Alias scope and `where` clauses | (a) Alias is module-scoped, no `where`; (b) `where` clause; (c) alias is global (everywhere) | (a); `where` together with associated types (0.3) | 4.16, 10.6 |
| S-14 | Tuple structs (`struct Nokta(Float, Float)`) | (a) None (0.1); (b) add; (c) only single-field wrappers (`struct Kimlik(Int)`) | (a); FFI wrappers are written as normal structs | 9.1, 15.6 |
| S-15 | Pattern kinds: `\|` or, range, `@`, slice, `&` | (a) in 0.1 `\|`, integer/character ranges, `@` exist; slice and `&` do not; (b) all in 0.1; (c) none | (a); `&` pattern (T-58) in 0.2 | 9.6 |
| S-16 | Binding mode in `for` iteration (`for (p, v) in ...`, `query(inout Position, let Velocity)`) | (a) `for x in liste` borrows the list, `x` is a read-only borrow, use `iter_mut()` to modify (T-47); (b) `for inout x in liste` syntax; (c) ECS-specific `query(inout ...)` syntax | (a) 0.1; (c) to be considered separately for ECS in 0.6 | 12.10, 16.4 |
| S-17 | Order of named arguments | (a) In parameter order (T-35); (b) free order; (c) only trailing parameters can be named | (a) | 6.3 |
| S-18 | Closure capture: borrow or move? Is `move` needed? | (a) Borrow by default (T-36), no `move`; (b) `move` keyword; (c) explicit capture list (`\|x\| [a] ...`) | (a); `move` can be considered in 0.3 together with async | 6.7 |
| S-19 | Operator overloading | (a) None (0.1); (b) `Add`, `Sub`, ... interfaces; (c) only `==`/`<` (Eq/Ord) | (a); named methods other than numeric types | 7.10 |
| S-20 | Inline modules (`mod name { ... }`) | (a) Yes, same rules as file modules (Draft); (b) No, files only; (c) Only for `test` | (a) 0.1 grammar supports it; paths/visibility are the same | 13.2 |
| S-21 | `const fn` and associated constants | (a) None (0.1, T-54); (b) `const fn`; (c) associated constant (`const` inside `impl`) | (a); (b) can be considered in 0.2 | 5.8, 9.5 |
| S-22 | Can `main` return `Result`? | (a) No (0.1); (b) `fn main() -> Result<(), E>`; (c) `fn main() -> !` | (a) 0.1; (b) in 0.2 | 6.13, 11.3 |
| S-23 | Global state / `static` | (a) None (0.1); (b) `const` is enough; (c) `static` + `Mutex` (0.3) | (a); global mutable state can arrive in 0.3 with `static Mutex<T>` | 5.8 |
| S-24 | `any` bounds [0.2] | (a) Only `any Interface`; (b) `any` (any type); (c) `any A + B` (multi-interface) | (a) 0.2; (c) can be considered in 0.3 | 4.14 |
| S-25 | Is `Weak<T>` `Send`/`Sync`? [0.3] | (a) `Weak<T>`, like `Shared<T>` (with `T: Send + Sync`); (b) `Weak` is always `Send`; (c) `Weak` is never `Send` | (a) | 12.12, 12.18 |
| S-26 | Drop order details (temporaries, fields, closures) | (a) Reverse declaration order, temporaries in reverse creation order (Draft); (b) declaration order; (c) unspecified (left to the implementation) | (a) | 12.15 |
| S-27 | Panic behavior: unwind or abort? | (a) Abort by default; `--unwind` 0.3; (b) unwind by default; (c) always abort | (a) 0.1: a panic stops the process (consistent with T-29) | 11.8 |
| S-28 | `extern` details: function pointers, `@repr(c)` enum, ABI names, struct return | (a) The set in the 0.1 draft: `extern "c"` blocks, `extern "c" fn(...)` pointers, `@repr(c)` enum, struct return up to 16 bytes (Draft); (b) broader ABI support; (c) only pointers and integers | (a) 0.1 | 15.2, 15.3, 15.4 |
| S-29 | Is `?` conversion through `From`? | (a) Yes, `From` (plan §15.2); (b) same type required; (c) `From` + explicit `map_err` is enough | (a) | 11.3 |
| S-30 | Array repeat literal `[x; N]` | (a) Present in 0.1 (grammar); (b) only constant expressions; (c) none | (a) only if `N` is constant and `x` is copyable/`Clone` | 4.9 |
| S-31 | Text type details: `String`/`StringBuilder`/`StringView`, is `print` in the prelude? | (a) `print` is not in the prelude, `use std.io.print` is required (Draft); (b) in the prelude; (c) `println` also in the prelude | (a); keeping the prelude small | 4.6, 13.3 |
| S-32 | Comma in `match` arms | (a) Optional in braced arms (T-49); (b) always required; (c) never required | (a) | 9.6 |
| S-33 | `Id<T>` invalidation [0.2] | (a) Generation increment, old `Id` returns `None` (Draft); (b) compile-time region lifetime; (c) panic instead of `Option` | (a) | 12.14 |
| S-34 | `@must_use` on types | (a) Not in 0.1, only on functions; (b) also on types (`Result`/`Option` automatic); (c) only `Result`/`Option` | (b) can be considered in 0.2; (a) in 0.1 | 14.3, 11.9 |
| S-35 | Separate entry point for `test`/`bench` | (a) Not needed, `cantle test` generates its own entry (Draft); (b) `test main` required; (c) only `run_tests()` from `main` | (a) | 14.6, 13.7 |
| S-36 | — | Merged into S-10 | — | 4.3 |
| S-37 | Scope of `inout` parameter and that it cannot escape; user types that store borrows | (a) A borrow cannot be stored; no borrowing types other than `StringView` (Draft); (b) types with `let` fields; (c) `inout` projection (0.3) | (a) 0.1; (c) 0.3 | 12.5, 12.11 |
| S-38 | Is indexing a copy or a borrow? Does `push` move? | (a) `l[i]` copies (if the type is `Clone`), `push(sink)` moves (Draft); (b) `l[i]` returns a borrow; (c) both borrow | (a) 0.1 | 4.9 |
| S-39 | Visibility of interface default methods | (a) Interface methods are `pub` (Draft); (b) `pub` can be written; (c) default methods are not `pub` | (a) | 10.5 |
| S-40 | Distinction between `assert` and `expect`; helpers like `assert_eq` | (a) `assert` checks in every mode, `expect` only in tests (Draft); (b) `assert` is removed in production; (c) add `assert_eq` | (a) 0.1 | 14.6, 11.7 |
| S-41 | Format specifier details (`{:?}`, nested width, named arguments) | (a) 0.1: `[[fill]alignment][sign][#][0][width][.precision][type]` (T-44), no `{:?}`, no nested width; (b) add `{:?}` (Show); (c) add nested width | (a) | 4.6 |
| S-42 | Standard interface method names and signatures (`eq`, `cmp`, `hash`, `show`, `format`, `clone`, `default`, `from`, `message`, `drop`) | (a) The names in this document (Draft); (b) the names in plan §7.2/§15.2; (c) alternatives like `compare`/`to_string` | (a) | 10.7 |

### 18.3 Decision log (draft decisions made in this draft)

Independent of the open questions, decisions that are **made** in this draft and do not conflict with the plan are marked with `T-xx` identifiers. Full list:

| Range | Topic |
|---|---|
| T-01…T-12 | Lexical and syntax: reserved words (T-01), BOM (T-02), doc comments (T-03), NFC (T-04), `let T` return (T-05), integer suffix (T-06), default `Int` (T-07), `f32`/`f64` suffix (T-08), `{`/`}` escapes (T-09), newline rule (T-10), ambiguity (T-11), `loop`/label (T-12) |
| T-13…T-24 | Types: array literal from expected type (T-13), short integer names (T-14), `Float` does not implement `Eq`/`Ord` (T-15), `%` on floating point (T-16), `try_to_*` (T-17), `Char` 4 bytes (T-18), `String` is not indexable (T-19), tuples 2–12 (T-20), `Shared::clone` atomic (T-22), `Self` (T-23), return type not inferred (T-24) |
| T-25…T-37 | Items and functions: no associated types (T-25), initial value at binding (T-26), no redundant-assignment warning (T-27), destruction of the shadowed value (T-28), panic in `drop` (T-29), no local `const` (T-30), `borrow self` ≡ `self` (T-31), no nested `fn` (T-32), `return` in a closure (T-33), named argument order (T-34, T-35), closure captures by borrow (T-36), `impl` in the defining module (T-37) |
| T-38…T-50 | Operators and control: `::`/`.` distinction (T-38), `main` arguments (T-39), left-to-right evaluation (T-40), no `String` `+` (T-41), bit operators tighter than comparison (T-42), `to_*` saturating (T-43), format specifier (T-44), no tail-call guarantee (T-46), `inout` iterator (T-47), `match` binding ownership (T-48), comma optional in braced arm (T-49), `todo`/`unreachable` (T-50) |
| T-51…T-61 | Structs and interfaces: field comma (T-51), field default (T-52), two struct literal forms (T-53), no associated constant (T-54), variant fields (T-55), all fields in struct pattern (T-56), derived `impl` in the doc (T-57), `&` pattern 0.2 (T-58), empty `impl` (T-59), turbofish (T-60), overflow panics (T-61) |

**Note:** `T-21` is the same as T-13; `T-45` (Debug `{:?}`) has been deprecated (there is no `{:?}` in 0.1, S-41).

---
<a id="bolum-19"></a>
## 19. Glossary (Turkish–English)

### 19.1 Terms

This glossary gives the English equivalents and short definitions of Turkish terms used in this document. Keywords used in source code remain **English** (`fn`, `let`, `struct`, `match`...); this glossary covers only terms in the **document language**. The first Section in which a term appears is given in the "Section" column.

| Turkish term | English | Short definition | Section |
|---|---|---|---|
| Öznitelik | Attribute | Compile-time metadata attached to an item in the form `@name` | 14.1 |
| Bağlama | Binding | Binding a value to a name with `let x = ...` | 5.1 |
| Ödünç | Borrow | Temporary access without transferring ownership (`let T`, `inout T`) | 12.5 |
| Ödünç çakışması | Aliasing conflict | Simultaneous `inout` and other access to the same value | 12.9 |
| Ödünç denetleyici | Borrow checker | Compiler component that enforces borrow rules at compile time | 12.9 |
| Bölge | Region / Arena | Heap region released all at once (`region g { ... }`, 0.2) | 12.14 |
| Kopyala-üzerine-yaz | Copy-on-write (CoW) | Copying a value on its first write | 12.6 |
| Çöp toplayıcı | Garbage collector (GC) | **Does not exist** in Cantle; memory is managed deterministically with `drop` | 12.1 |
| Yıkım | Destruction / Drop | Destruction of a value at the end of its scope; `Drop::drop` | 12.15 |
| Yıkım sırası | Drop order | Destruction of locals in reverse definition order | 12.15 |
| Yığın | Stack | Memory with compile-time size, managed automatically by scope | 12.2 |
| Öbek | Heap | Runtime-allocated memory (`Box`, `List`, `String` buffers) | 12.2 |
| Öbek tahsisi | Heap allocation | Explicit operations such as `Box::new`, `List::push` | 12.2 |
| Geçici değer | Temporary value | Unbound expression result; destroyed at the end of the expression | 12.8 |
| Sahiplik | Ownership | The rule that each owned value has a single owner | 12.3 |
| Taşıma | Move | Transfer of ownership; the source can no longer be used | 12.4 |
| Kısmi taşıma | Partial move | Moving only one field of a struct | 12.4 |
| Kapsam | Scope | Block region in which a name is visible | 5.5 |
| Gölgeleme | Shadowing | New binding with the same name; the old value is destroyed | 5.4 |
| Yaşam süresi | Lifetime | Region in which a borrow is valid (not written, inferred) | 12.11 |
| Ömür çıkarımı | Lifetime inference | Compiler's automatic determination of borrow regions | 12.11 |
| Kaçış | Escape | A local borrow/value outliving its scope (`E0310`) | 12.11 |
| Değer semantiği | Value semantics | Assignment/passing is a logical copy | 12.6 |
| Paylaşımlı sahiplik | Shared ownership | Multiple owners with `Shared<T>`, immutable access | 12.12 |
| Zayıf tutamaç | Weak handle | `Weak<T>`; does not provide ownership, gains ownership with `upgrade()` | 12.12 |
| Döngüsel başvuru | Reference cycle | `Shared` cycle; broken with `Weak` | 12.12 |
| Jenerasyonlu tutamaç | Generational handle | `Id<T>`; access to a deleted item returns `None` | 12.14 |
| Ham işaretçi | Raw pointer | `*T` / `*mut T`; only inside `unsafe` | 12.16 |
| Güvensiz blok | `unsafe` block | Block containing raw operations; a rationale comment is required | 12.16 |
| Tanımsız davranış | Undefined behaviour (UB) | Behavior not in the safe subset | 12.16 |
| Tahsissizlik | Allocation freedom | `@noalloc`; the function and its callees cannot perform heap allocations | 12.17 |
| Sıcak yol | Hot path | Code executed most often within the frame budget; `@noalloc` target | 12.17 |
| İş parçacığı | Thread | Execution thread (0.3) | 12.18 |
| Veri yarışı | Data race | Concurrent conflicting access to the same memory; prevented at the language level | 12.18 |
| Görev | Task | Lightweight execution unit started by an `async fn` call (0.3) | 16.2 |
| Aktör | Actor | Concurrent unit that holds its state internally and is accessed only through messages | 16.2 |
| Kanal | Channel | Typed message queue between tasks | 16.2 |
| Yapılandırılmış eşzamanlılık | Structured concurrency | Tasks cannot escape their scope; `Task.all`/`race`/`any` | 16.2 |
| Efekt | Effect | Capability visible in a signature (`with io`, `with grad`, `async`) | 16.2 |
| Tensör | Tensor | Multidimensional array whose shape is carried in its type | 16.3 |
| Biçim | Shape | Tensor dimensions `[M, N]` | 16.3 |
| Veri türü | Dtype | Tensor element type (`Float32`, `Int32`...) | 16.3 |
| Görünüm | View | Copy-free slice; `TensorView`, `StringView` | 16.3, 4.6 |
| Otomatik türev | Automatic differentiation | Backpropagation with `grad(f)` | 16.3 |
| Çekirdek | Kernel | `@gpu` function running on a GPU | 16.3 |
| Döşeme | Tiling | Loop block that improves memory access (`@tile`, 0.5) | 16.4 |
| Köprü | Bridge | Foreign library/language connection (Cantle Bridge) | 16.6 |
| Yabancı kaynak | Foreign source | `source = "pypi" \| "npm" \| "c" ...` | 13.5 |
| Paket | Package | Smallest compilation unit defined by `Cantle.toml` | 13.5 |
| Kayıt defteri | Registry | Package directory at `pkg.cantle.dev` | 13.5 |
| Kilit dosyası | Lock file | `Cantle.lock`; exact versions, sha256 hashes | 13.5 |
| Edition | Edition | Language version mode (`2026`) | 13.9 |
| Modül | Module | A `.cnt` file; declared with `mod` | 13.2 |
| Görünürlük | Visibility | Private by default; public with `pub` | 13.4 |
| Yeniden dışa aktarma | Re-export | `pub use` | 13.3 |
| Ön bilgi | Prelude | Core types automatically visible in every file | 13.3 |
| Tanı | Diagnostic | Compiler message: what, why, what you can do | 17.1 |
| Tanı kodu | Diagnostic code | `E0xxx` / `W0xxx` / `L0xxx` | 17.2 |
| Hata kodu ailesi | Error family | Code's subsystem group (such as `E03xx` for ownership) | 17.2 |
| Lint | Lint | Advisory-level rules for `cantle lint` (`L0xxx`) | 17.6 |
| Altın tanı testi | Golden test | Test that compares diagnostic output exactly | 17.7 |
| Açık soru | Open question | Unresolved point (`S-xx`) | 18.2 |
| Taslak karar | Draft decision | Decision made in this draft that does not conflict with the plan (`T-xx`) | 18.3 |
| Normatif | Normative | Binding rule such as "is required" | 1.3 |
| Biçimlendirici | Formatter | `cantle fmt`; the one correct format | 14.4 |
| Dil sunucusu | Language server | `cantle lsp` (LSP) | 13.8 |
| Doküman testi | Doc test | Running a `cnt` block in a `///` comment | 14.7 |
| Özellik testi | Property test | Testing a property with random inputs (0.4) | 14.6 |
| Kapsam raporu | Coverage | `cantle test --coverage` | 14.6 |
| Şablon | Template | Project skeleton generated by `cantle new` | 13.8 |
| Uyumluluk testi | Conformance test | 0.1 exit criterion: 150+ tests | 16.7 |
| Miri | Cantle Miri | Interpreter that catches UB in `unsafe` code (0.3) | 12.16 |
| Sanitizer | Sanitizer | `cantle test --sanitizer=...` (0.2) | 15.9 |
| Arketip | Archetype | Storage grouped by component composition in ECS | 16.4 |
| Sinyal | Signal | Fine-grained reactive value in UI (`Signal<Int>`, 0.5) | 16.4 |
| Bildirimsel arayüz | Declarative UI | Call-based tree construction such as `Column { ... }` | 16.4 |
| Sözleşme | Contract | `requires`/`ensures`/`invariant` (0.5) | 16.4 |
| Sürüm işareti | Version marker | Document markers such as `[0.2]`, `[0.3]` | 1.4 |

### 19.2 Spelling of terms

- **Keywords are English** (`fn`, `let`, `var`, `struct`, `enum`, `interface`, `impl`, `match`, `if`, `while`, `for`, `return`, `break`, `continue`, `use`, `mod`, `pub`, `unsafe`, `extern`, `test`, `bench`, `expect`, `true`, `false`, `self`, `Self`, `const`, `type`) and are not translated.
- **Standard type and interface names are English** (`Int`, `String`, `List`, `Option`, `Result`, `Show`, `Eq`...).
- **User-defined names** may be Turkish; identifier rules (2.3) accept Unicode letters: `Nokta`, `uzaklik`, `Sekil`.
- **Type names must be `CamelCase`, value names `lower_snake_case`, and constants `SCREAMING_SNAKE_CASE`** (2.3; the formatter and lint recommend this).

---

<a id="ek-a"></a>
## Appendix A — End-to-End Small Example

This appendix shows all the main rules of the 0.1 draft in a single file: module documentation, `use`, derive, struct and enum, `impl`, the `Error` interface, `Result`/`Err`, `match`, `for`, interpolation, `if let`, `test`, and `bench`. The code is a **design draft**: it is written so that when the 0.1 compiler is released, this file will run as-is with `cantle run`, `cantle test`, and `cantle bench`.

```cnt
//! Cantle 0.1 — small end-to-end example (Appendix A).
//!
//! Calculates the total area of the shapes in the drawing list and reports invalid
//! radii. A single file: `cantle run ornek.cnt`.

use std.io.print

/// A point in the plane. `Eq`/`Ord` cannot be derived because its fields are `Float` (T-15).
@derive(Clone, Show)
pub struct Nokta {
    pub x: Float,
    pub y: Float,
}

impl Nokta {
    /// The origin point.
    pub fn sifir() -> Self {
        Nokta { x: 0.0, y: 0.0 }
    }

    /// Squared distance between two points (without taking the square root).
    pub fn uzaklik_kare(self, diger: Nokta) -> Float {
        let dx = self.x - diger.x
        let dy = self.y - diger.y
        dx * dx + dy * dy
    }
}

/// Drawable shape: positional and named variants together.
@derive(Clone, Show)
pub enum Sekil {
    Nokta(Nokta),
    Cember { merkez: Nokta, yaricap: Float },
}

/// Error type for shape operations. `Show` is derived because the `Error` interface requires it.
@derive(Clone, Show)
pub enum Hata {
    GecersizYaricap(Float),
}

impl Error for Hata {
    fn message(self) -> String {
        match self {
            Hata::GecersizYaricap(r) => "geçersiz yarıçap: {r}",
        }
    }
}

/// The number pi; can be used in a constant context.
const PI: Float = 3.14159265358979

/// The shape's area. A point's area is zero; a negative radius returns `Err`.
/// `let` parameter: the caller lends the shape; no copy is needed (6.5).
pub fn alan(sekil: let Sekil) -> Result<Float, Hata> {
    match sekil {
        Sekil::Nokta(_) => Ok(0.0),
        Sekil::Cember { yaricap, .. } => {
            if yaricap < 0.0 {
                return Err(Hata::GecersizYaricap(yaricap))
            }
            Ok(PI * yaricap * yaricap)
        }
    }
}

fn main() {
    let sekiller: List<Sekil> = [
        Sekil::Nokta(Nokta::sifir()),
        Sekil::Cember { merkez: Nokta { x: 1.0, y: 2.0 }, yaricap: 2.0 },
        Sekil::Cember { merkez: Nokta::sifir(), yaricap: -1.0 },
    ]
    let adet = sekiller.len()
    var toplam = 0.0
    var hata_sayisi = 0
    for s in sekiller {
        match alan(s) {
            Ok(a) => { toplam += a },
            Err(h) => {
                hata_sayisi += 1
                std.io.eprintln("hata: {h.message()}")
            },
        }
    }
    print("şekil: {adet}, toplam alan: {toplam:.2}, hata: {hata_sayisi}")

    let orijin = Nokta::sifir()
    print("orijinden (3, 4)'e kare uzaklık: {orijin.uzaklik_kare(Nokta { x: 3.0, y: 4.0 })}")

    if let Ok(birim) = alan(Sekil::Cember { merkez: Nokta::sifir(), yaricap: 1.0 }) {
        print("birim çemberin alanı ≈ {birim:.3}")
    }
    if hata_sayisi > 0 {
        print("bazı şekiller geçersizdi, atlandı")
    }
}

test "alan hesapları" {
    match alan(Sekil::Cember { merkez: Nokta::sifir(), yaricap: 2.0 }) {
        Ok(a) => { expect a > 12.5 },
        Err(_) => { expect false },
    }
    match alan(Sekil::Nokta(Nokta::sifir())) {
        Ok(a) => { expect a == 0.0 },
        Err(_) => { expect false },
    }
    match alan(Sekil::Cember { merkez: Nokta::sifir(), yaricap: -1.0 }) {
        Ok(_) => { expect false },
        Err(h) => { expect h.message().contains("yarıçap") },
    }
}

bench "toplam alan" {
    let sekiller: List<Sekil> = [
        Sekil::Cember { merkez: Nokta::sifir(), yaricap: 1.0 },
        Sekil::Cember { merkez: Nokta::sifir(), yaricap: 2.0 },
        Sekil::Nokta(Nokta::sifir()),
    ]
    var toplam = 0.0
    for s in sekiller {
        match alan(s) {
            Ok(a) => { toplam += a },
            Err(_) => { },
        }
    }
    toplam
}
```

**Where is each rule shown?**

| Usage in the example | Relevant section |
|---|---|
| `//!` module documentation and `///` doc comments | 14.7 |
| `use std.io.print`; `print` not being in the prelude (S-31) | 13.3, 4.6 |
| `@derive(Clone, Show)`; inability to derive `Eq` for a struct with `Float` fields (T-15) | 9.7, 14.2 |
| `impl Nokta`, `Self`, associated function `Nokta::sifir()` (T-38 `::`) | 9.4, 10.2 |
| Positional (`Nokta(Nokta)`) and named (`Cember { ... }`) variants | 9.3 |
| The `Error` interface requiring `Show`; implementation of `message(self)` | 10.7, 11.4 |
| `const PI: Float = ...` | 5.6 |
| `match` + `..` rest pattern; block-bodied arms (T-49) | 7.4, 7.6 |
| `return Err(...)`; no use of `?` in `main` (S-22) | 11.3 |
| `for s in sekiller` iterates over the list by borrowing (S-16); `s` is borrowed, `alan(let Sekil)` requires no copy | 12.10 |
| `{toplam:.2}` format specifier (T-44) | 4.6 |
| `if let Ok(birim) = ...` | 7.5 |
| `test "..." { ... expect ... }` | 14.6 |
| `bench "..." { ... }` and measuring the body's final expression | 14.6 |
| No semicolons; block- and newline-based syntax | 5.2 |

Conditions required to compile this file: version 0.1; the `std.io` and `std.core` layers; `len()` for `List<T>`, and `message()`/`contains()` for `String`. Features from 0.2+ (`region`, `Shared`, `async`, `grad`) are deliberately not used in the example; these features are shown separately with examples in §16.

---

<a id="ek-b"></a>
## Appendix B — Consistency Checklist with Plan Decisions

This appendix shows where each major decision in the project plan (`Cantle-Proje-Plani.md`) is addressed in this reference. The "Status" column: **Consistent** = exactly matches the plan; **T-xx** = a draft decision this document makes where the plan is silent (18.3); **S-xx** = a point the plan does not decide and this document leaves as an open question (18.2); **Out of scope** = not a language-reference topic (licensing, governance, adoption).

### B.1 Decision mapping

| Plan decision (plan §) | In this reference | Status |
|---|---|---|
| Design principles: no GC, no `null`, no exceptions, no macros, zero cost (§4) | 1.2, 11.1, 12.1 | Consistent |
| "Cantle in 60 seconds" tour (§5.1) | 3 (full grammar), Appendix A | Consistent |
| Syntax: block-based, no semicolons, expression-oriented `if`/`match` (§5.2) | 5.2, 7.1, 7.6, 7.7 | Consistent |
| Parameter modes: `let` (default), `inout`, `sink`; no copies, no surprises (§5.3) | 6.2–6.5, 12.5, 12.7 | Consistent |
| Structs, enums, pattern matching (§5.4) | 9.2–9.3, 7.4–7.6 | Consistent; no tuple structs (S-14) |
| Interfaces and monomorphized generics (§5.5) | 10.1–10.7 | Consistent; method names S-42 |
| Error handling: `Option`/`Result`, `?`, panic, no exceptions (§5.6) | 11.1–11.9 | Consistent; `Result` is not `@must_use` (S-34) |
| Modules, packages, tests: `use`, `pub`, `test`, `bench`, `expect` (§5.7) | 13.1–13.4, 14.6 | Consistent |
| `unsafe` blocks, low level (§5.8) | 12.16, 15.1–15.9 | Consistent |
| No GC; deterministic memory (§6.1) | 12.1, 12.2, 12.15 | Consistent |
| Building blocks: value, `Box`, `Shared`/`Weak`, `region` (§6.2) | 12.2, 12.12–12.14 | Consistent |
| Value semantics and copy-on-write (§6.3) | 12.3, 12.6, 12.4 | Consistent |
| Safety without writing lifetimes, lifetime inference (§6.4) | 12.11 | Consistent |
| Cyclic and shared graphs: `Shared`/`Weak`/`new_cyclic`, `region`+`Arena`+`Id` (0.2), recursive type with `Box` (§6.5) | 12.12, 12.13, 12.14 | Consistent |
| `@noalloc`: hot-path guarantee (§6.6) | 12.17, 14.3 | Consistent |
| `unsafe`: Miri (0.3), line-count target <%5 (§6.7) | 12.16, 15.9 | Consistent |
| Model limits (§6.8) | 12.19 | Consistent |
| Types: integers, `Float`, `String`/`StringView`/`StringBuilder`, collections (§7.1) | 4.1–4.9 | Consistent; numeric overflow T-61 |
| Inference, generics, bounds (§7.2) | 5.7, 10.2–10.4 | Consistent |
| Effects: `with io`, `grad`, `async` (§7.3) | 16.2 | Consistent; `io` in 0.5, `grad` in 0.4 |
| `unsafe` and undefined behavior (§7.4) | 12.16, 15.9 | Consistent |
| Concurrency: messaging, structured tasks, `Send`/`Sync`, cancellation (§8.1–8.4) | 16.2, 12.18 | Consistent (0.3) |
| AI: tensors, shape types, `grad`, `@gpu`, `par for` (§9.1–9.7) | 16.3 | Consistent (0.4); error families E05xx |
| Games: ECS, frame loop, hot reload, `region` (§10.1–10.5) | 16.4, 12.14 | Consistent (0.6) |
| Web, app, terminal CLI: single binary, CLI commands (§11.1–11.4) | 13.8, 16.6, 16.7 | Consistent |
| Cantle UI: declarative tree, GC-free nodes, `Signal` (§12.1–12.7) | 16.4 | Consistent (0.5) |
| Compiler: written in Rust, pipeline, incrementality, determinism (§13.1–13.3) | 17.1, 17.7 | Consistent |
| Diagnostics codes and error messages (§13.4) | 17.1–17.7 | Consistent; codes are drafts (17.2) |
| Backends: LLVM, Cranelift, SPIR-V; no custom backend (§13.5) | 1.5, 16.7 | Consistent |
| Package manager, registry, `Cantle.toml`, `Cantle.lock` (§14.1) | 13.5 | Consistent |
| Formatter, LSP, debugger, playground, `cantleup` (§14.2–14.6) | 13.8, 14.4 | Consistent |
| Standard library layers: `core`/`alloc`/`std`/`test` (§15.1–15.2) | 13.6 | Consistent |
| Out-of-scope std areas (§15.3) | 13.6 | Consistent |
| Cantle Bridge: C (0.1), C++ (0.2), Python (0.4), JS (0.2/0.5), WASM (0.4) (§16.1–16.10) | 15.1–15.9, 16.6 | Consistent |
| Security: language-level and toolchain (§17.1–17.4) | 15.9, 17.6 | Consistent |
| Test pyramid, benchmark methodology (§18.1–18.2) | 14.6, 17.7 | Consistent |
| Roadmap: 0.1–1.0 phases, MVP scope (§19.1–19.4) | 16.1, 16.7 | Consistent |
| Repository structure (§20) | 13.1 | Consistent |
| License, governance, release policy (§21) | — | Out of scope |
| Adoption strategy (§22) | — | Out of scope |
| Open questions list (§25) | 18.2 | Consistent (S-01…S-42) |

### B.2 Deliberate deviations

A few spellings in the plan's examples are written differently in this document because they conflict with the plan's own text or were not clarified in the 0.1 draft. Each deviation is tied to an entry (`T-xx`/`S-xx`), and these entries will be closed when the plan is updated.

| Spelling in the plan | Spelling in this document | Rationale / entry |
|---|---|---|
| `Shared.new(...)`, `World.new()`, `App.new(...)` | `Shared::new(...)`, `World::new()`, `App::new(...)` | `::` for type-level associated items; plan examples should be updated before 0.1 (T-38, S-04) |
| `Nokta(x: 1.0, y: 2.0)` | `Nokta { x: 1.0, y: 2.0 }` (parenthesized form is also valid) | A single form `{ }`; `( )` will be evaluated up to 1.0 (T-53, S-03) |
| `SqliteHata(kod)` call (assumes a tuple struct) | `pub struct SqliteHata { kod: c_int }` | Tuple structs are not in 0.1 (S-14, 15.6) |
| `print(...)` in the prelude | `use std.io.print` required | `std.io` is not in the prelude (S-31, 13.3) |
| `borrow self` (plan §6.5, §12.2) | `borrow self` is active, equivalent to `self` | T-31, S-02; will be expanded if UI (0.5) requires a distinction |
| `@must_use` for `Result`/`Option` | In 0.1, `@must_use` applies only to explicitly marked functions (W0103) | S-34, 11.9 |
| `{:?}` debug format | Not in 0.1; `{}` (`Show`) and `{:...}` (`Format`) are available | T-44, S-41 |
| `for (p, v) in fizik.parcaciklar` (parallel arrays) | Borrowed iteration `for p in liste`; tuple pattern is an open question in S-16 | S-16, 12.10 |

### B.3 Status of this document

1. **The plan is authoritative.** This reference is a draft detailing the plan's language decisions (1.2). In any conflict, the plan prevails, and a correction must be opened in this document.
2. **Draft decisions (T-01…T-61)** are syntactic and semantic details on which the plan is silent (18.3). The 0.1 compiler implements them; they may change through the RFC process.
3. **Open questions (S-01…S-42)** are points this document does not decide (18.2). Each must be resolved by 1.0; if an open question remains unresolved, the feature is not in 0.1 scope.
4. **Version markers:** Unmarked `[0.1]` content is in 0.1; headings marked `[0.2]`, `[0.3]`, `[0.4]`, `[0.5]`, `[0.6]` denote features deferred to the relevant release (1.4, 16.7).
5. **Update rule:** When the relevant section of the plan changes, the corresponding row in this appendix's B.1 table and the relevant section of the reference are updated in the same change; if a deviation is resolved, it is removed from B.2.
6. **Conformance:** When 0.1 is released, the `cnt` examples in this document (including Appendix A) are compiled and run as "conformance tests"; an example that does not compile is considered a document error (1.2, §18.1).
