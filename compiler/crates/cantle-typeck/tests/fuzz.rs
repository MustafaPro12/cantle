//! Damaged-input test: the type checker must never panic, whatever the input.
//!
//! Inputs are derived from valid Cantle programs by truncation, deletion,
//! duplication, random character replacement, and garbage insertion. The
//! generator is deterministic (fixed seeds), so a failure is reproducible.

use cantle_diag::Diagnostic;

/// A small deterministic xorshift generator; no external dependencies.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const SEEDS: &[&str] = &[
    // A generic struct with an impl block and a match.
    "struct Box<T> {\n    value: T\n}\nimpl<T> Box<T> {\n    fn get(self) -> T {\n        self.value\n    }\n}\nenum Shape {\n    Circle(r: Float),\n    Empty\n}\nfn area(s: Shape) -> Float {\n    match s {\n        Shape::Circle(r) => 3.14 * r * r\n        Shape::Empty => 0.0\n    }\n}\nfn main() {\n    let b = Box { value: 42 }\n    let n: Int = b.get()\n    let a = area(Shape::Circle(1.0))\n}\n",
    // Result/Option handling with `?`, loops, and a test block.
    "use std.test.assert_eq\nfn find(xs: List<Int>, t: Int) -> Option<Int> {\n    for (i, x) in xs.iter().enumerate() {\n        if x == t {\n            return Some(i)\n        }\n    }\n    None\n}\nfn twice(r: Result<Int, String>) -> Result<Int, String> {\n    let n = r?\n    Ok(n * 2)\n}\ntest \"find\" {\n    assert_eq(find([1, 2, 3], 2), Some(1))\n}\n",
    // Closures, string interpolation, and non-ASCII text.
    "fn main() {\n    let xs = [3, 1, 2]\n    let doubled = xs.map(|v| v * 2)\n    let name = \"değer\"\n    let s = \"{name}: {doubled}\"\n    let len: Int = s.len()\n    println(s)\n}\n",
    // A struct literal, field access, and an interface.
    "interface Show {\n    fn show(self) -> String\n}\nstruct Point {\n    x: Float,\n    y: Float\n}\nfn describe(s: Show) -> String {\n    s.show()\n}\nfn main() {\n    let p = Point { x: 1.0, y: 2.0 }\n    let d = describe(p)\n}\n",
];

/// Every byte offset where a slice may start or end (UTF-8 boundaries).
fn boundaries(src: &str) -> Vec<usize> {
    (0..=src.len()).filter(|&i| src.is_char_boundary(i)).collect()
}

fn mutate(rng: &mut Rng, src: &str) -> String {
    let mut s = src.to_string();
    let rounds = 1 + rng.below(4);
    for _ in 0..rounds {
        if s.is_empty() {
            break;
        }
        let b = boundaries(&s);
        match rng.below(6) {
            0 => {
                // Truncate at a random boundary.
                let cut = b[rng.below(b.len())];
                s.truncate(cut);
            }
            1 => {
                // Delete a random range.
                let i = rng.below(b.len());
                let j = rng.below(b.len());
                let (a, c) = if i <= j { (b[i], b[j]) } else { (b[j], b[i]) };
                s.replace_range(a..c, "");
            }
            2 => {
                // Duplicate a random range.
                let i = rng.below(b.len());
                let j = rng.below(b.len());
                let (a, c) = if i <= j { (b[i], b[j]) } else { (b[j], b[i]) };
                let piece = s[a..c].to_string();
                let at = b[rng.below(b.len())];
                s.insert_str(at, &piece);
            }
            3 => {
                // Insert a random punctuation / keyword fragment.
                let frags = [
                    "(", ")", "{", "}", "[", "]", "<", ">", ",", ":", ";", "->", "=>", "?", "..",
                    "::", "\"", "'", "|", "fn ", "let ", "match ", "self", "use ", "with ", "\n",
                    "0", "1.5", "T", "_", "&", "*", "#", "@", "é", "ğ",
                ];
                let at = b[rng.below(b.len())];
                s.insert_str(at, rng.pick(&frags));
            }
            4 => {
                // Replace one character with another random ASCII character.
                let i = rng.below(b.len());
                let j = rng.below(b.len());
                let (a, c) = if i <= j { (b[i], b[j]) } else { (b[j], b[i]) };
                if a < c {
                    let ch = (b' ' + (rng.below(95) as u8)) as char;
                    s.replace_range(a..c, &ch.to_string());
                }
            }
            _ => {
                // Swap two characters.
                let i = rng.below(b.len());
                let j = rng.below(b.len());
                let (a, c) = if i <= j { (b[i], b[j]) } else { (b[j], b[i]) };
                if a < c {
                    let x = s[a..c].to_string();
                    s.replace_range(a..c, &x.chars().rev().collect::<String>());
                }
            }
        }
    }
    s
}

fn check_spans(src: &str, diags: &[Diagnostic]) {
    let mut last = 0usize;
    for d in diags {
        assert!(d.code.starts_with('T'), "unexpected code {} for {:?}", d.code, src);
        assert!(!d.message.is_empty(), "empty message for {:?}", src);
        assert!(
            d.span.start <= d.span.end && d.span.end <= src.len(),
            "span {:?} out of range for {:?}",
            d.span,
            src
        );
        assert!(
            src.is_char_boundary(d.span.start) && src.is_char_boundary(d.span.end),
            "span {:?} is not on character boundaries for {:?}",
            d.span,
            src
        );
        assert!(d.span.start >= last, "diagnostics are not sorted for {:?}", src);
        last = d.span.start;
    }
}

/// Runs the checker on `src`; panics (with the input) if the checker does.
fn run(src: &str) {
    let parsed = std::panic::catch_unwind(|| cantle_parser::parse(src, "<fuzz>"))
        .unwrap_or_else(|_| panic!("parser panicked on input:\n{:?}", src));
    let diags = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cantle_typeck::check_module(&parsed.tree, src, "<fuzz>")
    }))
    .unwrap_or_else(|_| panic!("type checker panicked on input:\n{:?}", src));
    check_spans(src, &diags);
}

#[test]
fn damaged_programs_never_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut runs = 0usize;
    for seed in SEEDS {
        // Every prefix of every seed (truncated at character boundaries).
        for cut in boundaries(seed) {
            run(&seed[..cut]);
            runs += 1;
        }
        // Random damage.
        for _ in 0..400 {
            let mutated = mutate(&mut rng, seed);
            run(&mutated);
            runs += 1;
        }
    }
    assert!(runs > 1000, "expected a large number of runs, got {}", runs);
}

#[test]
fn random_garbage_never_panics() {
    let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
    let alphabet: Vec<char> = "fn let var struct enum impl match if else while for in return break continue test type const use as self Self Int String Bool Float List Map Option Result Some None Ok Err pub with io true false 0 1 2.5 \"x\" 'c' + - * / % = == != < <= > >= && || ! ? . , : ; ( ) { } [ ] < > -> => :: .. _ \n\t ğ ş ı İ"
        .chars()
        .collect();
    for _ in 0..1000 {
        let len = rng.below(400);
        let mut s = String::new();
        for _ in 0..len {
            s.push(*rng.pick(&alphabet));
        }
        run(&s);
    }
}

#[test]
fn empty_and_tiny_inputs_never_panic() {
    for src in ["", " ", "\n\n", "f", "fn", "fn main", "fn main()", "fn main() {", "}", "{", "let", "let x", "let x =", "let x: ", "match", "use", "struct", "enum", "impl", "test", "\u{0}", "\u{feff}fn main() {}"] {
        run(src);
    }
}

#[test]
fn deeply_nested_input_does_not_crash() {
    // Shallow but wide nesting keeps the recursive-descent parser within its
    // stack budget; the checker must cope with the same shape.
    let mut src = String::from("fn main() {\n    let x = ");
    let depth = 40;
    src.push_str(&"(".repeat(depth));
    src.push('1');
    src.push_str(&")".repeat(depth));
    src.push_str("\n    let y = ");
    src.push_str(&"[".repeat(20));
    src.push('1');
    src.push_str(&"]".repeat(20));
    src.push_str("\n}\n");
    run(&src);

    let mut blocks = String::from("fn f(n: Int) -> Int {\n");
    for i in 0..30 {
        blocks.push_str(&format!("    if n > {} {{\n", i));
    }
    blocks.push_str("        return 1\n");
    for _ in 0..30 {
        blocks.push_str("    }\n");
    }
    blocks.push_str("    0\n}\n");
    run(&blocks);
}
