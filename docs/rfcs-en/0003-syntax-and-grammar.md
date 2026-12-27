# RFC 0003: Syntax and Grammar

- **Status:** Accepted (0.1 draft) — 27 December 2026
- **Author(s):** Cantle Project Team
- **Date:** 27 December 2026
- **Related:** RFC 0002 (parameter modes), RFC 0004 (type system), Project Plan Sections 5.1, 5.2, 5.4, 5.7

## Summary

Cantle's syntax is **block-based (`{ }`)**, **semicolon-free** (a newline ends a statement), and **expression-oriented** (a block, `if`, and `match` return a value). This RFC defines the newline rule, the distinction between expressions and non-expressions, the syntax for `fn` and `let`/`var`, `match` patterns, string interpolation, keywords, a brief grammar sketch, and the rationale for these decisions.

## Motivation

Syntax is a language's most visible face, but Cantle's principle is "consistency, not syntactic novelty" (Project Plan Section 4, Principle 5). Three goals are decisive:

1. **Familiarity with C/JS/Rust:** A developer learning a new language should not have to relearn their habits with parentheses and blocks. Indentation-based syntax is prone to breaking during copy-and-paste and in chat tools; having the formatter enforce one canonical form is more fragile with indentation.
2. **Low noise:** Semicolons, `return`, and temporary `let result = ...` variables bloat everyday code. An expression-oriented language uses the result of `if`/`match`/a block directly as a value.
3. **Tool-friendly:** Rules must be unambiguous for a lossless CST (rowan-style), error recovery, the formatter (`cantle fmt`, no configuration, line width 100), LSP, and syntax highlighters.

This RFC turns the decision table in Project Plan Section 5.2 into binding rules and defines details that are illustrated with examples in the plan but not specified as rules (line continuation, patterns, and interpolation).

## Guide-level explanation

### Hello, world

```cnt
// hello.cnt
use std.io.print

fn main() {
    let ad = "dünya"
    print("Merhaba, {ad}!")
}
```

### Blocks, expressions, and results

```cnt
fn kategori(yas: Int) -> String {
    let etiket = if yas < 13 {
        "çocuk"
    } else if yas < 20 {
        "genç"
    } else {
        "yetişkin"
    }
    etiket
}

fn mutlak(x: Int) -> Int {
    if x < 0 { -x } else { x }     // the block value is the return value directly
}
```

The final expression (without a semicolon) is the function's return value. `return` is only for early exits:

```cnt
fn ilk_pozitif(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x > 0 { return Some(x) }
    }
    None
}
```

### `let` and `var`

```cnt
let sabit = 10            // immutable
var sayac = 0             // mutable; explicit
sayac += 1
let oran: Float = 0.5     // optional type annotation
let (x, y) = (1.0, 2.0)   // tuple destructuring
```

### `match`

```cnt
enum Komut {
    Ekle(Kullanici),
    Sil(id: Int),
    Listele { limit: Int, sadece_aktif: Bool },
    Cikis,
}

fn uygula(k: Komut) -> String {
    match k {
        Ekle(u) if u.yas < 0   => "geçersiz yaş".to_string(),
        Ekle(u)                => "eklendi: {u.ad}",
        Sil(id)                => "silindi: {id}",
        Listele { limit, .. }  => "listeleniyor: {limit}",
        Cikis                  => "görüşürüz",
    }
}
```

### String interpolation

```cnt
let ad = "Cantle"
let surum = 1
print("{ad} {surum}. sürüm")           // Cantle 1. sürüm
print("Değer: {1 + 2}")                // expressions are also accepted
print("Hizalı: {surum:>4}")            // format specifier: right-aligned, width 4
print("Fiyat: {fiyat:.2}")             // two decimal places
print("Kaçış: {{ ve }}")               // literal { and }
```

### Functions and methods

```cnt
pub fn toplam<T: Alan>(seyler: List<T>) -> Float {
    var toplam = 0.0
    for s in seyler { toplam += s.alan() }
    toplam
}

impl Nokta {
    fn uzaklik(self, diger: Nokta) -> Float { /* ... */ }
    fn tasi(inout self, dx: Float, dy: Float) { self.x += dx; self.y += dy }
}
```

If a function's last parameter is a closure, a "trailing lambda" can be written outside the parentheses at the call site; the UI DSL is built on this rule, and no special syntax is added to the language:

```cnt
Column(gap: 12, padding: 16, style: .kart) {
    Text("Sayaç: {self.adet.value}", style: .baslik)
    Row(gap: 8) {
        Button("+", on_click: || self.adet.update(|n| n + 1))
    }
}
```

### Tests are embedded in the language

```cnt
test "nokta toplamı" {
    let p = Nokta(x: 1.0, y: 2.0)
    expect p.x + p.y == 3.0
}

bench "nokta oluşturma" {
    Nokta(x: 1.0, y: 2.0)
}
```

## Detailed design

### 1. Newline rule (no semicolons)

**Rule:** A statement ends at the end of a line; no semicolon is needed, and semicolons are not part of the language grammar. A newline is **not treated as a statement separator** (the line continues) if any of the following conditions holds:

1. The line ends with a token that cannot finish a statement: a binary operator (`+ - * / % == != < <= > >= && || ?? = += -= *= /= %= => -> : , . ?`), an opening delimiter (`( [ {`), `|` (closure parameters), `with`, `if` (in a guard context), or `else`.
2. The next line starts with a "continuation token": `.` (chained call), a binary operator (`+ - * / % == != < <= > >= && ||`), `??`, `) ] }`, `else`, or `,`.
3. If an opening delimiter (`( [ {`) has not been closed, the newline is ignored; newlines inside an unclosed delimiter are not separators.
4. Inside `match`, every arm ends with a `=>` expression; commas between arms are not required (an optional comma is accepted and removed by the formatter).

Examples:

```cnt
let toplam = 1 + 2 +
    3 + 4                          // Rule 1: ends with `+`

let uzunluk = noktalar
    .iter()
    .filter(|p| p.x > 0.0)
    .count()                       // Rule 2: starts with `.`

let dizi = [
    1,
    2,
    3,
]                                 // Rule 3: the square bracket is not closed

if x > 0 {
    "pozitif"
} else {
    "değil"
}                                  // `}` + `else` on the same line or at the start of the next
```

**Closing rule:** A `}` at the end of a line ends the expression. Both writing `} else {` and writing `else` on the following line are valid; the formatter enforces the `} else {` form.

**Why eliminate semicolons entirely?** "Optional semicolons" (JS, Go) create two forms and lead to style debates. Cantle has one canonical form: no semicolons. (The lone `;` in the Python bridge example in Plan Section 16.5 is a typo; it will be corrected in the language reference — see "Open points".)

**Struct literal ambiguity:** A bare struct literal in an `if`, `while`, or `for` condition confuses the `{` with the start of a block (`if Nokta { x: 1 } == p`). The Rust rule applies: in a condition context, a struct literal must be parenthesized (`if (Nokta { x: 1 }) == p`). This restriction does not apply in equality or call contexts.

### 2. Expression-oriented design

- **Every block is an expression.** The value of a `{ statement...; final_expression }` block is its final expression; the final expression does not end with `;` (there are no `;` anyway), and the block produces a type other than `()`.
- **`if` is an expression.** If an `if` has a branch but no `else`, its type is `()`; if it has two branches, the types of the branches must unify (compatible types: the same type or `Never`). If the value of an `if` is not used, it is written like a statement.
- **`match` is an expression.** All arms must have the same type; an arm that returns `Never` (`return`, `panic(...)`) is compatible with any type.
- **`return` exits early.** In a function whose return type is `()`, write `return` by itself. The type of a `return` expression is `Never`.
- **Statements:** `let`, `var`, assignment (`=`, `+=`...), `while`, `for`, `loop`, `break`, `continue`, and expressions with no value at the end of a block are statements. If an expression whose value is not `()` is used as a statement, its value is discarded; this is a warning for `@must_use` types (RFC 0005).
- **Assignment is not an expression** (it has no value); `a = b = c` cannot be written.

### 3. `fn` and `impl` syntax

```cnt
@noalloc
pub fn matmul_add<const M: Nat, const K: Nat, const N: Nat>(
    a: Tensor<Float32, [M, K]>,
    b: Tensor<Float32, [K, N]>,
    c: Tensor<Float32, [M, N]>,
) -> Tensor<Float32, [M, N]> {
    /* ... */
}
```

- Form: [attributes] [pub] fn name[<generics>](#3-fn-and-impl-syntax) [-> Return] [with effects] { body }.
- **Parameter:** `[mode] name: Type`. The mode is `let` (default, writable), `inout`, or `sink` (RFC 0002). The receiver is the first parameter: `self`, `inout self`, `sink self`.
- The **return type** is written with `->`; omit it if the body returns `()`.
- **Generic parameters** have the form `<T: Constraint + Constraint2, U, const N: Nat>`; constraints are joined with `+` after `:`.
- **Trailing commas** are allowed in parameter lists, arguments, arrays, and struct literals; the formatter preserves a trailing comma in multiline lists.
- **Methods** are in `impl Type { ... }` and `impl Interface for Type { ... }` blocks.
- **Local functions** are not available in 0.1; nested closures are. (This may be considered in 0.3.)
- **`extern "c" fn`** is used only for C ABI declarations (Project Plan Section 16.3).

### 4. Call, struct, and enum syntax

- **Positional arguments** come first: `area(Circle(1.0))`.
- **Named arguments** follow positional arguments and are written as `name: value`: `Tensor.randn(seed: 0)`, `Button("+", on_click: ...)`. Named arguments can be written independently of parameter order.
- **Struct literals** are written with field names: `Point(x: 0.0, y: 0.0)`; the shorthand `Point { x, y }` fills fields from variables with the same names. Remaining fields can be copied with `..other` (requires `@derive(Clone)` in 0.1).
- **Enum variants:** positional `Circle(1.0)`, named `Delete(id: 3)`, or struct-like `List { limit: 10, only_active: true }`. When the variant name is known from context (e.g. `style: .card`), the dot shorthand can be used.
- **Indexing** is `x[i]` (zero-based), **field access** is `x.field`, and **ranges** are `0..<n` (exclusive) and `0..=n` (inclusive).
- A **closure** is `|a, b| expression` or `|a, b| { ... }`; a closure with no parameters is `|| expression`; types are inferred from context, or can be written as `|x: Int| ...` when needed.

### 5. `match` patterns and exhaustiveness

Supported patterns (0.1):

| Pattern | Example |
|---|---|
| Wildcard | `_` |
| Binding | `x` |
| Constant | `0`, `"evet"`, `true` |
| Enum variant | `Add(u)`, `Delete(id)` |
| Struct pattern | `List { limit, .. }`, `Point { x: 0.0, y }` |
| Tuple pattern | `(a, b)` |
| Or-pattern | `1 \| 2 \| 3`, `Ok(_) \| Err(Timeout)` |
| Range pattern | `0..<10`, `'a'..='z'` |
| `@` binding | `n @ 1..<10` |
| `if` guard | `Add(u) if u.age < 0 => ...` |
| Type test | `x: Int => ...` (extended with `any` in 0.2) |

- **Exhaustiveness is required.** A missing variant is a compile error (`E0402`); the compiler lists missing patterns with examples. The wildcard `_` ensures exhaustiveness.
- **Reachability check:** An arm covered by an earlier arm produces a warning (`W0401`).
- **`if let` and `while let`:** `if let Some(e) = c.parent.upgrade() { ... }`; `while let Some(x) = stack.pop() { ... }`. These are one-arm shorthands for `match`.
- **Moves and patterns:** `match k` takes ownership (moves), while `match &k` matches by borrowing. In 0.1, bindings in patterns are made by copying/moving; borrow bindings (`ref`) will be considered in 0.3. Therefore, in 0.1, `match &k` and patterns that borrow inner fields (for non-copy fields) are limited for large enums.

### 6. String interpolation

- String literals use double quotes: `"..."`; escapes are `\n`, `\t`, `\"`, `\\`, `\u{1F600}`.
- `{expression}` formats an expression and embeds it in a string. The expression can be a full expression: `"{a.distance(b)}"`, `"{1 + 2}"`.
- A format specifier follows `:`: `"{x:>8.2}"` (fill/alignment, width, precision). Formatting uses the `Format`/`Show` interface (Project Plan Section 15.1).
- Write `{{` and `}}` for literal `{` and `}`.
- **Type safety:** Interpolation accepts values that implement `Format` (or `Show`); a type that does not implement either produces an `E0410` error. `@derive(Show)` provides this for user-defined types.
- **Signal integration (Cantle UI):** Reading `Signal.value` in `Text("Counter: {self.adet.value}")` causes the text node to subscribe to the signal (Project Plan Section 12.3). This is library behavior; the language's interpolation rule does not change.
- **Strings are immutable:** `String` is UTF-8 and is a value type; use `StringBuilder` or `.to_string()` rather than concatenation with `+` (in 0.1, `"a" + b` is not supported, so the memory/CoW cost remains visible).

### 7. Comments and doc comments

- `//` line comment; `///` doc comment (attaches to the next item and is emitted by `cantle doc`).
- `/* ... */` block comment; **block comments can be nested** (`/* outer /* inner */ outer */`).
- `@fmt(ignore)` disables formatting of an item.

### 8. Keywords

**Keywords active in 0.1:**

`fn`, `let`, `var`, `struct`, `enum`, `interface`, `impl`, `for`, `in`, `while`, `loop`, `break`, `continue`, `if`, `else`, `match`, `return`, `use`, `mod`, `pub`, `self`, `test`, `bench`, `expect`, `true`, `false`, `inout`, `sink`, `unsafe`, `extern`, `const`, `type`, `as`, `with`.

Note: `Never` is a type name, not a keyword. `where` is not used in 0.1; it is reserved for future versions.

**Reserved for future versions (cannot be used as identifiers in 0.1):**

`async`, `await`, `actor`, `region`, `grad`, `par`, `yield`, `macro`, `move`, `spawn`, `defer`, `borrow`.

**Contextual (not keywords; meaningful only in specific positions):** `reduce` (`par for ... reduce`), `from`, `auto`, `get`, `set`.

**Absent:** `null`/`nil` do not exist in the language (`Option<T>`); `true`/`false` are constants; `void` does not exist (`()`); `class` does not exist (`struct`).

### 9. Naming conventions

| Item | Rule | Example |
|---|---|---|
| Type, interface, enum variant | `CamelCase` | `Nokta`, `Alan`, `Daire` |
| Function, method, variable, field | `snake_case` | `uzaklik`, `sadece_aktif` |
| Constant | `UPPER_SNAKE` | `PI`, `EN_FAZLA` |
| Generic parameter | Short uppercase letter or `CamelCase` | `T`, `K`, `V`, `B` |
| File and module | `snake_case.cnt` | `kare_adimi.cnt` |
| Attribute | `@snake_case` | `@noalloc`, `@must_use` |

`cantle lint` reports naming warnings (`L0101`–`L0104`); `cantle fmt` does not change names. Standard library APIs are in English; user code can use names in its own language (Turkish identifiers are valid; Unicode letters are accepted).

### 10. Brief grammar sketch (EBNF-like)

```ebnf
dosya      = { öğe } ;
öğe        = { öznitelik } [ "pub" ] ( fn | struct | enum | interface | impl | mod | use | test | bench | const ) ;
fn         = "fn" ad [ generikler ] "(" [ parametre { "," parametre } [ "," ] ] ")" [ "->" tür ] [ efektler ] blok ;
parametre  = [ "let" | "inout" | "sink" ] ( "self" | ad ":" tür ) ;
blok       = "{" { deyim } [ ifade ] "}" ;
deyim      = let | var | atama | while | for | loop | if_deyim | match_deyim | ifade ;
let        = "let" desen [ ":" tür ] "=" ifade ;
var        = "var" desen [ ":" tür ] "=" ifade ;
ifade      = öncelikli_ifade { ikili_op öncelikli_ifade } ;
öncelikli_ifade = sayı | metin | "true" | "false" | yol | "(" [ ifade { "," ifade } ] ")"
                | "[" [ ifade { "," ifade } [ "," ] ] "]" | struct_literali | enum_literali
                | kapanış | blok | if_deyim | match_deyim | "return" [ ifade ] | "break" [ ifade ] | "continue"
                | ifade "." ad [ çağrı ] | ifade "[" ifade "]" | ifade "?" | ifade "!" ;
çağrı      = "(" [ argüman { "," argüman } [ "," ] ] ")" [ blok ] ;   // block = trailing lambda
argüman    = ifade | ad ":" ifade ;
match_deyim = "match" ifade "{" { kol } "}" ;
kol        = desen [ "if" ifade ] "=>" ( ifade | blok ) [ "," ] ;
for        = "for" desen "in" ifade [ "reduce" ifade ] blok ;
```

This grammar sketch is not complete; its purpose is to make ambiguities (newlines, trailing lambdas, struct literals) visible. The definitive grammar will be maintained in `docs/reference/grammar.ebnf`.

### 11. Design rationale (summary)

| Decision | Rationale | Cost |
|---|---|---|
| Block-based `{ }` | Familiarity with C/JS/Rust; robust in copy-and-paste and chat tools | Gives up the brevity of indentation-based languages |
| No semicolons | One canonical form; no style debates | Requires understanding line continuation rules for long expressions |
| Expression-oriented | Fewer `return`s and temporary variables | Type unification for `if`/`match` can complicate error messages |
| `let`/`var` | Immutability by default; explicit intent | The burden of writing `var` |
| Local type inference | Short code; fast incremental compilation | Function signatures must be explicit |
| Exhaustive `match` | No forgotten variants | Small enum changes affect many arms |
| `0..<n` / `0..=n` | Clear exclusive/inclusive distinction | Differs from other languages (`..` vs `..=`) |
| `@attribute` | Metadata is in the language; no separate syntax | If attributes proliferate, the language surface grows |
| Trailing lambda | No need for special syntax for the UI DSL | Creates ambiguity with struct literals in conditions |

## Drawbacks

- **Newline sensitivity.** In semicolon-free languages, splitting long expressions depends on rules; a newline in the wrong place can produce a different parse. The formatter and LSP compensate for this to a large extent, but error messages must clearly explain "unexpected newline" cases.
- **Grammar ambiguities.** Distinguishing a trailing lambda (`foo(a) { ... }`) from `if`/`while` followed by a block requires context; the struct literal restriction in conditions is also a source of friction.
- **The density of `let`/`var` and module keywords.** For developers accustomed to C++/Python, `var`, `inout`, and `sink` add noise.
- **Expression-oriented design complicates error messages.** Errors such as type mismatches between `if` branches or an unexpected type for the final value of a block may seem abstract to beginners; the diagnostics culture must carry this burden.
- **Interpolation depends on `Format`.** Printing a type without a derived `Show` is a compile error; rapid prototyping requires an additional `@derive(Show)`.
- **Backward compatibility:** Syntax may change before 0.1; after 1.0, breaking changes require an edition.

## Alternatives

1. **Indentation-based syntax (Python/Hylo-style).** Concise and clean, but introduces copy-and-paste issues, tab sensitivity, and formatter fragility. Rejected.
2. **Mandatory semicolons (C/Rust-style).** Unambiguous, but adds noise and style debates (the trailing `;` rule). Rejected.
3. **Optional semicolons (Go/JS-style).** Creates two forms and ASI-like dark corners. Rejected.
4. **Everything is an expression (`if` must always produce a value).** Consistent, but makes control flow returning `()` unreadable. Rejected; in Cantle, `if`/`match` are both statements and expressions.
5. **The `end` keyword instead of braces (Lua/Ruby-style).** Reduces newline ambiguity but sacrifices familiarity and brevity. Rejected.
6. **Syntax macros / special DSL blocks.** Special syntax for the UI DSL (e.g. JSX-like) was appealing; a trailing lambda achieves the same result with less novelty. Rejected.

## Migration plan

- **0.1:** All syntax in this RFC (including test/bench/expect). The grammar is published as `docs/reference/grammar.ebnf`; `cantle fmt` enforces one canonical form (line width 100).
- **0.2:** Type-test patterns with `any`; no edition is needed if there is no syntax change.
- **0.3:** `async`/`await`, `region`, iteration forms other than `for x in &xs`; `ref` bindings will be considered.
- **After 1.0:** Syntax changes require an edition; code from older editions continues to compile.

### Open points

- **Closed (27 December 2026):** The `;` was removed from the Python bridge example in Project Plan §16.5; there are no semicolons in the language.
- The `where` keyword is not used in 0.1; constraints are written as `<T: Constraint>`. `where` will be considered in 0.3 for complex constraints.
- `for x in &xs` syntax was accepted with RFC 0002 and incorporated into Language Reference §8.
