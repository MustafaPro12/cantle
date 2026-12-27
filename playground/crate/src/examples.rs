//! Examples embedded in the playground at build time.
//!
//! The programs are the repository's own `examples/*.cnt` files (verbatim) and
//! the compiler's language test suite `compiler/tests/language.cnt`, which the
//! playground runs as a test file. One short fragment shows the `cantle eval`
//! style, where the value of the last expression is the result.

/// One example program.
pub struct Example {
    /// Stable identifier (used in `#example=<id>` links).
    pub id: &'static str,
    /// Short title shown in the picker.
    pub title: &'static str,
    /// One sentence about what the program shows.
    pub blurb: &'static str,
    /// The program source.
    pub source: &'static str,
}

/// `fragment`, `module` or `tests` — what kind of program it is.
pub fn kind_of(e: &Example) -> &'static str {
    if e.id == "language-tests" {
        "tests"
    } else if e.id == "fragment" {
        "fragment"
    } else {
        "module"
    }
}

const FRAGMENT: &str = r#"// A fragment works like `cantle eval`: no `fn main` is needed and the value
// of the last expression is shown in the console.
//
// Try editing it: change a number, add a method call, or print something
// with println(...) before the final expression.
let xs = [3, 1, 4, 1, 5, 9, 2, 6]
let evens = xs.iter().filter(|v| v % 2 == 0).map(|v| v * 10).to_list()
let total = xs.iter().fold(0, |acc, v| acc + v)
"evens x10 = {evens.join(", ")} | sum of all = {total} | largest = {xs.iter().reduce(|a, b| if a > b { a } else { b }).unwrap()}"
"#;

/// Every embedded example, in the order the picker shows them.
pub const EXAMPLES: &[Example] = &[
    Example {
        id: "fibonacci",
        title: "Fibonacci, two ways",
        blurb: "Recursion, `if` as an expression, loops, lists and string interpolation.",
        source: include_str!("../../../examples/fibonacci.cnt"),
    },
    Example {
        id: "fizzbuzz",
        title: "FizzBuzz 1..=100",
        blurb: "Functions with types, `if` as an expression and a String-returning helper.",
        source: include_str!("../../../examples/fizzbuzz.cnt"),
    },
    Example {
        id: "shapes",
        title: "Shapes: enums and Result",
        blurb: "Enum payloads, `match` destructuring, the `?` operator and `std.math`.",
        source: include_str!("../../../examples/shapes.cnt"),
    },
    Example {
        id: "matrix",
        title: "Matrix multiply",
        blurb: "Nested lists, value semantics, indexing and loops.",
        source: include_str!("../../../examples/matrix.cnt"),
    },
    Example {
        id: "calculator",
        title: "Expression calculator",
        blurb: "A tokenizer and recursive-descent parser written in Cantle.",
        source: include_str!("../../../examples/calculator.cnt"),
    },
    Example {
        id: "tur",
        title: "Türkçe: struct, enum, impl",
        blurb: "A short tour written in Turkish: methods, pattern matching, iterators.",
        source: include_str!("../../../examples/tur.cnt"),
    },
    Example {
        id: "merhaba",
        title: "Merhaba, dünya",
        blurb: "The smallest program: a string and print without a newline.",
        source: include_str!("../../../examples/merhaba.cnt"),
    },
    Example {
        id: "fragment",
        title: "Fragment (no main)",
        blurb: "Statements and a final expression: the value is the result, like `cantle eval`.",
        source: FRAGMENT,
    },
    Example {
        id: "language-tests",
        title: "Language test suite",
        blurb: "The compiler's own tests: every `test \"...\"` block runs and reports ok or FAILED.",
        source: include_str!("../../../compiler/tests/language.cnt"),
    },
];

/// The example with `id`, if any.
pub fn find(id: &str) -> Option<&'static Example> {
    EXAMPLES.iter().find(|e| e.id == id)
}

/// The example the playground opens with.
pub fn default_example() -> &'static Example {
    &EXAMPLES[0]
}

/// The example list as the JSON array the page reads:
/// `[{ "id", "title", "blurb", "kind", "source" }, ...]`.
pub fn examples_json() -> String {
    let mut s = String::from("[");
    for (i, e) in EXAMPLES.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"id\":");
        crate::push_json_string(&mut s, e.id);
        s.push_str(",\"title\":");
        crate::push_json_string(&mut s, e.title);
        s.push_str(",\"blurb\":");
        crate::push_json_string(&mut s, e.blurb);
        s.push_str(",\"kind\":");
        crate::push_json_string(&mut s, kind_of(e));
        s.push_str(",\"source\":");
        crate::push_json_string(&mut s, e.source);
        s.push('}');
    }
    s.push(']');
    s
}
