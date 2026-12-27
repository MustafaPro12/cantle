//! Language-level tests for the Cantle 0.1 tree-walking interpreter.
//!
//! Expression tests use `eval_fragment` (the same path as `cantle eval`);
//! program tests run `main` with `run_main` (the same path as `cantle run`).

use std::rc::Rc;

use cantle_interp::{show, Interpreter, Program, RunError, Value};
use cantle_parser::{parse, parse_fragment};

fn describe(interp: &Interpreter, err: RunError) -> String {
    match err {
        RunError::Runtime(e) => interp.render_error(&e),
        RunError::Exit(code) => format!("exit({})", code),
    }
}

fn build(src: &str) -> Interpreter {
    let parsed = parse(src, "test.cnt");
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.message.clone())
        .collect();
    assert!(errors.is_empty(), "unexpected syntax errors: {:?}", errors);
    let program = Program::build(&parsed.tree.root, src);
    Interpreter::new(Rc::new(program), "test.cnt", Rc::from(src), Vec::new())
}

fn run_ok(src: &str) {
    let mut interp = build(src);
    if let Err(e) = interp.run_main() {
        panic!("program failed unexpectedly: {}", describe(&interp, e));
    }
}

fn run_err(src: &str) -> String {
    let mut interp = build(src);
    match interp.run_main() {
        Ok(()) => panic!("expected the program to fail, but it succeeded"),
        Err(e) => describe(&interp, e),
    }
}

fn eval(src: &str) -> String {
    let parsed = parse_fragment(src, "<eval>");
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.message.clone())
        .collect();
    assert!(errors.is_empty(), "unexpected syntax errors: {:?}", errors);
    let program = Program::build(&parsed.tree.root, src);
    let mut interp = Interpreter::new(Rc::new(program), "<eval>", Rc::from(src), Vec::new())
        .with_io_prelude();
    match interp.eval_fragment(&parsed.tree) {
        Ok(Some(v)) => show(&v),
        Ok(None) => "()".to_string(),
        Err(e) => panic!("eval failed: {}", describe(&interp, e)),
    }
}

fn eval_err(src: &str) -> String {
    let parsed = parse_fragment(src, "<eval>");
    assert!(
        !parsed.diagnostics.iter().any(|d| d.is_error()),
        "unexpected syntax errors in eval input"
    );
    let program = Program::build(&parsed.tree.root, src);
    let mut interp = Interpreter::new(Rc::new(program), "<eval>", Rc::from(src), Vec::new())
        .with_io_prelude();
    match interp.eval_fragment(&parsed.tree) {
        Ok(_) => panic!("expected eval to fail, but it returned a value"),
        Err(e) => describe(&interp, e),
    }
}

// ----------------------------------------------------------------------
// Expressions: arithmetic, precedence, operators
// ----------------------------------------------------------------------

#[test]
fn arithmetic_and_precedence() {
    assert_eq!(eval("1 + 2 * 3"), "7");
    assert_eq!(eval("(1 + 2) * 3"), "9");
    assert_eq!(eval("10 - 4 - 3"), "3");
    assert_eq!(eval("7 / 2"), "3");
    assert_eq!(eval("7 % 3"), "1");
    assert_eq!(eval("-7 / 2"), "-3");
    assert_eq!(eval("-(-5)"), "5");
    assert_eq!(eval("2 * -3"), "-6");
    assert_eq!(eval("1 + 2.5"), "3.5");
    assert_eq!(eval("1.0 / 2.0"), "0.5");
    assert_eq!(eval("1_000_000"), "1000000");
    assert_eq!(eval("0xFF + 0b1010 + 0o17"), "280");
    assert_eq!(eval("2.5e2"), "250.0");
}

#[test]
fn comparison_and_logic() {
    assert_eq!(eval("1 < 2"), "true");
    assert_eq!(eval("2 <= 2"), "true");
    assert_eq!(eval("3 == 3"), "true");
    assert_eq!(eval("3 != 3"), "false");
    assert_eq!(eval("true && false"), "false");
    assert_eq!(eval("true || false"), "true");
    assert_eq!(eval("!true"), "false");
    // Short-circuit: the right side must not be evaluated.
    assert_eq!(eval("false && (1 / 0 == 0)"), "false");
    assert_eq!(eval("true || (1 / 0 == 0)"), "true");
}

#[test]
fn bitwise_operators() {
    assert_eq!(eval("6 & 3"), "2");
    assert_eq!(eval("6 | 3"), "7");
    assert_eq!(eval("6 ^ 3"), "5");
    assert_eq!(eval("1 << 4"), "16");
    assert_eq!(eval("256 >> 4"), "16");
    assert_eq!(eval("~0"), "-1");
}

#[test]
fn division_by_zero_is_a_panic() {
    let msg = eval_err("1 / 0");
    assert!(msg.starts_with("panic: "), "{}", msg);
    assert!(msg.contains("divide by zero"), "{}", msg);
    assert!(msg.contains("<eval>:1:1"), "{}", msg);
    assert_eq!(eval("1.0 / 0.0"), "inf");
    assert_eq!(eval("-1.0 / 0.0"), "-inf");
    assert_eq!(eval("0.0 / 0.0"), "NaN");
}

#[test]
fn string_concat_with_plus_is_an_error() {
    let msg = eval_err("\"a\" + \"b\"");
    assert!(msg.starts_with("error"), "{}", msg);
    assert!(msg.contains("`+`"), "{}", msg);
}

#[test]
fn type_errors_are_reported_not_panics() {
    let msg = eval_err("1 + \"a\"");
    assert!(msg.starts_with("error"), "{}", msg);
    let msg = eval_err("true + 1");
    assert!(msg.starts_with("error"), "{}", msg);
    let msg = eval_err("let x = 5\nx = 6\nx");
    assert!(msg.contains("immutable"), "{}", msg);
}

// ----------------------------------------------------------------------
// Strings, chars, interpolation, format specs
// ----------------------------------------------------------------------

#[test]
fn string_interpolation_and_specs() {
    assert_eq!(eval("\"hello\""), "hello");
    assert_eq!(eval("\"a{1 + 2}b\""), "a3b");
    assert_eq!(eval("\"{1.0}\""), "1.0");
    assert_eq!(eval("\"{3.14159:.2}\""), "3.14");
    assert_eq!(eval("\"{255:x}\""), "ff");
    assert_eq!(eval("\"{255:#X}\""), "0XFF");
    assert_eq!(eval("\"{10:b}\""), "1010");
    assert_eq!(eval("\"{42:>6}\""), "    42");
    assert_eq!(eval("\"{42:<6}|\""), "42    |");
    assert_eq!(eval("\"{42:^6}|\""), "  42  |");
    assert_eq!(eval("\"{42:*^6}|\""), "**42**|");
    assert_eq!(eval("\"{7:03}\""), "007");
    assert_eq!(eval("\"{5:+}\""), "+5");
    assert_eq!(eval("\"{0.25:%}\""), "25.00%");
    assert_eq!(eval("\"{\"hi\":>4}\""), "  hi");
    assert_eq!(eval("\"{\"abcdef\":.3}\""), "abc");
}

#[test]
fn string_methods() {
    assert_eq!(eval("\"abc\".len()"), "3");
    assert_eq!(eval("\"héllo\".char_count()"), "5");
    assert_eq!(eval("\"héllo\".len()"), "6");
    assert_eq!(eval("\"abc\".to_uppercase()"), "ABC");
    assert_eq!(eval("\"ABC\".to_lowercase()"), "abc");
    assert_eq!(eval("\"  x  \".trim()"), "x");
    assert_eq!(eval("\"a,b,c\".split(\",\").len()"), "3");
    assert_eq!(eval("\"a b  c\".split_whitespace()"), "[\"a\", \"b\", \"c\"]");
    assert_eq!(eval("\"ab\".repeat(3)"), "ababab");
    assert_eq!(eval("\"banana\".replace(\"a\", \"o\")"), "bonono");
    assert_eq!(eval("\"hello\".starts_with(\"he\")"), "true");
    assert_eq!(eval("\"hello\".find(\"l\")"), "Some(2)");
    assert_eq!(eval("\"hello\".char_at(1)"), "Some('e')");
    assert_eq!(eval("\"42\".parse_int()"), "Some(42)");
    assert_eq!(eval("\"nope\".parse_int()"), "None");
    assert_eq!(eval("\"hello\".chars().len()"), "5");
    assert_eq!(eval("\"a,b\".split(\",\").join(\"-\")"), "a-b");
    assert_eq!(eval("\"abc\".contains(\"b\")"), "true");
    assert_eq!(eval("\"abc\".is_empty()"), "false");
    assert!(eval_err("\"abc\"[0]").contains("cannot be indexed"));
}

#[test]
fn char_methods() {
    assert_eq!(eval("'a'"), "a");
    assert_eq!(eval("'a'.to_uppercase()"), "A");
    assert_eq!(eval("'5'.is_digit()"), "true");
    assert_eq!(eval("' '.is_whitespace()"), "true");
    assert_eq!(eval("'x'.is_alphabetic()"), "true");
    assert_eq!(eval("Char::from_code(65)"), "A");
    assert_eq!(eval("'A'.code()"), "65");
    assert_eq!(eval("'a' < 'b'"), "true");
}

// ----------------------------------------------------------------------
// Collections and iterators
// ----------------------------------------------------------------------

#[test]
fn list_literals_and_methods() {
    assert_eq!(eval("[1, 2, 3]"), "[1, 2, 3]");
    assert_eq!(eval("[1, 2, 3].len()"), "3");
    assert_eq!(eval("[1, 2, 3][1]"), "2");
    assert_eq!(eval("[1, 2, 3].first()"), "Some(1)");
    assert_eq!(eval("[1, 2, 3].last()"), "Some(3)");
    assert_eq!(eval("[].first()"), "None");
    assert_eq!(eval("[1, 2, 3].map(|v| v * 2)"), "[2, 4, 6]");
    assert_eq!(eval("[1, 2, 3, 4].filter(|v| v % 2 == 0)"), "[2, 4]");
    assert_eq!(eval("[1, 2, 3].fold(10, |acc, v| acc + v)"), "16");
    assert_eq!(eval("[1, 2, 3].reduce(|a, b| a * b)"), "Some(6)");
    assert_eq!(eval("[1, 2, 3].sum()"), "6");
    assert_eq!(eval("[1, 2, 3].join(\",\")"), "1,2,3");
    assert_eq!(eval("[1, 2, 3].contains(2)"), "true");
    assert_eq!(eval("[1, 2, 3].index_of(3)"), "Some(2)");
    assert_eq!(eval("[3, 1, 2].rev()"), "[2, 1, 3]");
    assert_eq!(eval("[[1], [2, 3]].flatten()"), "[1, 2, 3]");
    assert_eq!(eval("List::filled(0, 3)"), "[0, 0, 0]");
    assert_eq!(eval("List::from(0..<3)"), "[0, 1, 2]");
    assert_eq!(eval("[1, 2] == [1, 2]"), "true");
    assert_eq!(eval("[1, 2] == [1, 3]"), "false");
}

#[test]
fn list_mutation_uses_copy_on_write() {
    assert_eq!(
        eval("var xs = [1, 2]\nlet ys = xs\nxs.push(3)\nys"),
        "[1, 2]"
    );
    assert_eq!(
        eval("var xs = [1, 2]\nlet ys = xs\nxs.push(3)\nxs"),
        "[1, 2, 3]"
    );
    assert_eq!(eval("var xs = [1, 2]\nxs[0] = 9\nxs"), "[9, 2]");
    assert_eq!(eval("var xs = [1, 2]\nxs.pop()"), "Some(2)");
    assert_eq!(eval("var xs = [1, 2]\nxs.insert(1, 7)\nxs"), "[1, 7, 2]");
    assert_eq!(eval("var xs = [1, 2]\nxs.remove(0)"), "1");
    assert_eq!(eval("var xs = [3, 1, 2]\nxs.sort()\nxs"), "[1, 2, 3]");
    assert_eq!(
        eval("var xs = [1, 3, 2]\nxs.sort_by(|a, b| a > b)\nxs"),
        "[3, 2, 1]"
    );
    assert_eq!(eval("var xs = [1, 2]\nxs.extend([3])\nxs"), "[1, 2, 3]");
    assert_eq!(eval("var xs = [1, 2]\nxs.clear()\nxs"), "[]");
}

#[test]
fn out_of_bounds_index_is_a_panic() {
    let msg = eval_err("[1, 2][5]");
    assert!(msg.starts_with("panic: "), "{}", msg);
    assert!(msg.contains("out of bounds"), "{}", msg);
}

#[test]
fn maps_and_sets() {
    assert_eq!(
        eval("var m = Map::new()\nm.insert(\"a\", 1)\nm.insert(\"b\", 2)\nm.len()"),
        "2"
    );
    assert_eq!(
        eval("var m = Map::new()\nm.insert(\"a\", 1)\nm.get(\"a\")"),
        "Some(1)"
    );
    assert_eq!(eval("var m = Map::new()\nm.get(\"a\")"), "None");
    assert_eq!(
        eval("var m = Map::new()\nm.insert(\"k\", 5)\nm[\"k\"]"),
        "5"
    );
    assert_eq!(
        eval("var m = Map::new()\nm[\"k\"] = 7\nm[\"k\"]"),
        "7"
    );
    assert_eq!(
        eval("var m = Map::new()\nm.insert(\"a\", 1)\nm.insert(\"a\", 2)\nm.len()"),
        "1"
    );
    assert_eq!(
        eval("var m = Map::new()\nm.insert(\"a\", 1)\nm.contains_key(\"a\")"),
        "true"
    );
    assert_eq!(
        eval("var m = Map::new()\nm.insert(\"a\", 1)\nm.remove(\"a\")"),
        "Some(1)"
    );
    assert_eq!(
        eval("var m = Map::new()\nm.insert(1, \"one\")\nm.insert(2, \"two\")\nvar ks = m.keys()\nks.sort()\nks"),
        "[1, 2]"
    );
    assert_eq!(eval("var s = Set::new()\ns.insert(1)\ns.insert(1)\ns.len()"), "1");
    assert_eq!(eval("Set::from([1, 2, 2])"), "{1, 2}");
    assert_eq!(eval("Set::from([1, 2]).contains(2)"), "true");
}

#[test]
fn iterators_chain_eagerly() {
    assert_eq!(eval("[1, 2, 3, 4, 5].iter().filter(|v| v > 2).to_list()"), "[3, 4, 5]");
    assert_eq!(eval("[1, 2, 3, 4, 5].iter().skip(3).to_list()"), "[4, 5]");
    assert_eq!(eval("[1, 2, 3, 4, 5].iter().take(2).to_list()"), "[1, 2]");
    assert_eq!(eval("[1, 2, 3].iter().rev().to_list()"), "[3, 2, 1]");
    assert_eq!(eval("[1, 2, 3].iter().enumerate().to_list()[1]"), "(1, 2)");
    assert_eq!(eval("[1, 2, 3].iter().find(|v| v > 1)"), "Some(2)");
    assert_eq!(eval("[1, 2, 3].iter().position(|v| v == 3)"), "Some(2)");
    assert_eq!(eval("[1, 2, 3].iter().any(|v| v == 2)"), "true");
    assert_eq!(eval("[1, 2, 3].iter().all(|v| v > 0)"), "true");
    assert_eq!(eval("[1, 2, 3].iter().count()"), "3");
    assert_eq!(eval("[1, 2, 3].iter().sum()"), "6");
    assert_eq!(eval("[1, 5, 3].iter().max()"), "Some(5)");
    assert_eq!(eval("[1, 5, 3].iter().min()"), "Some(1)");
    assert_eq!(eval("[1, 2].iter().chain([3]).to_list()"), "[1, 2, 3]");
    assert_eq!(eval("Iterator::empty().count()"), "0");
}

// ----------------------------------------------------------------------
// Control flow
// ----------------------------------------------------------------------

#[test]
fn if_else_is_an_expression() {
    assert_eq!(eval("if 1 < 2 { 10 } else { 20 }"), "10");
    assert_eq!(eval("if 1 > 2 { 10 } else if 2 > 3 { 15 } else { 20 }"), "20");
    assert_eq!(eval("if false { 1 }"), "()");
}

#[test]
fn loops_and_labels() {
    assert_eq!(
        eval("var s = 0\nfor i in 0..<5 {\ns = s + i\n}\ns"),
        "10"
    );
    assert_eq!(
        eval("var s = 0\nfor i in 1..=3 {\ns = s + i\n}\ns"),
        "6"
    );
    assert_eq!(
        eval("var n = 0\nwhile n < 4 {\nn = n + 1\n}\nn"),
        "4"
    );
    assert_eq!(eval("let v = loop {\nbreak 7\n}\nv"), "7");
    assert_eq!(
        eval("var total = 0\n'outer: for i in 0..<4 {\nfor j in 0..<4 {\nif j == 2 {\ncontinue 'outer\n}\nif i == 3 {\nbreak 'outer\n}\ntotal = total + 1\n}\n}\ntotal"),
        "6"
    );
    assert_eq!(
        eval("var s = 0\nfor x in [1, 2, 3, 4] {\nif x == 3 {\nbreak\n}\ns = s + x\n}\ns"),
        "3"
    );
    assert_eq!(eval("var i = 0\nwhile true {\ni = i + 1\nif i == 5 {\nbreak\n}\n}\ni"), "5");
}

// ----------------------------------------------------------------------
// Functions, closures, structs, enums, matching
// ----------------------------------------------------------------------

#[test]
fn functions_recursion_and_higher_order() {
    let src = r#"
fn fib(n: Int) -> Int {
    if n < 2 {
        n
    } else {
        fib(n - 1) + fib(n - 2)
    }
}
fn apply(f: fn(Int) -> Int, x: Int) -> Int {
    f(x)
}
fn main() {
    assert(fib(10) == 55)
    assert(apply(|v| v * 3, 7) == 21)
    let add = |a, b| a + b
    assert(add(2, 3) == 5)
    assert([1, 2, 3].map(|v| v + 1) == [2, 3, 4])
}
"#;
    run_ok(src);
}

#[test]
fn structs_methods_and_inout() {
    let src = r#"
struct Counter {
    value: Int
}
impl Counter {
    fn new() -> Counter {
        Counter { value: 0 }
    }
    fn bump(inout self) {
        self.value = self.value + 1
    }
    fn get(self) -> Int {
        self.value
    }
}
fn double(inout n: Int) {
    n = n * 2
}
fn main() {
    var c = Counter::new()
    c.bump()
    c.bump()
    assert(c.get() == 2)
    let copy = c
    c.bump()
    assert(c.get() == 3)
    assert(copy.get() == 2)
    var n = 21
    double(&n)
    assert(n == 42)
}
"#;
    run_ok(src);
}

#[test]
fn inout_requires_a_mutable_variable() {
    let src = r#"
fn double(inout n: Int) {
    n = n * 2
}
fn main() {
    let n = 21
    double(&n)
}
"#;
    let msg = run_err(src);
    assert!(msg.contains("immutable"), "{}", msg);
    assert!(msg.contains("test.cnt:"), "{}", msg);
}

#[test]
fn sink_moves_and_reports_use_after_move() {
    let src = r#"
fn consume(sink s: String) -> Int {
    s.len()
}
fn main() {
    var text = "hello"
    assert(consume(text) == 5)
    text = "world!"
    let n = consume(text)
    assert(n == 6)
}
"#;
    run_ok(src);

    let src = r#"
fn consume(sink s: String) -> Int {
    s.len()
}
fn main() {
    let text = "hello"
    let n = consume(text)
    let m = consume(text)
}
"#;
    let msg = run_err(src);
    assert!(msg.contains("moved"), "{}", msg);
    assert!(msg.starts_with("error"), "{}", msg);
}

#[test]
fn enums_match_guards_and_patterns() {
    let src = r#"
enum Shape {
    Circle(r: Float),
    Rect(w: Float, h: Float),
    Empty
}
fn area(s: Shape) -> Float {
    match s {
        Shape::Circle(r) if r > 0.0 => 3.0 * r * r
        Shape::Circle(_) => 0.0
        Shape::Rect(w, h) => w * h
        Shape::Empty => 0.0
    }
}
fn classify(n: Int) -> String {
    match n {
        0 => "zero"
        1 | 2 | 3 => "small"
        4..=6 => "medium"
        _ => "big"
    }
}
fn main() {
    assert(area(Shape::Circle(r: 2.0)) == 12.0)
    assert(area(Shape::Circle(r: -1.0)) == 0.0)
    assert(area(Shape::Rect(w: 2.0, h: 3.0)) == 6.0)
    assert(area(Shape::Empty) == 0.0)
    assert(classify(0) == "zero")
    assert(classify(2) == "small")
    assert(classify(5) == "medium")
    assert(classify(9) == "big")
}
"#;
    run_ok(src);
}

#[test]
fn non_exhaustive_match_is_an_error() {
    let src = r#"
fn main() {
    let x = 5
    let y = match x {
        1 => "one"
    }
}
"#;
    let msg = run_err(src);
    assert!(msg.contains("non-exhaustive"), "{}", msg);
}

#[test]
fn option_and_result_with_question_mark() {
    let src = r#"
fn parse_double(s: String) -> Result<Int, String> {
    match s.parse_int() {
        Some(n) => Ok(n * 2)
        None => Err("not a number: {s}")
    }
}
fn chain(s: String) -> Result<Int, String> {
    let n = parse_double(s)?
    Ok(n + 1)
}
fn main() {
    assert(chain("20") == Ok(41))
    assert(chain("x") == Err("not a number: x"))
    let some = Some(4)
    assert(some.unwrap() == 4)
    assert(some.map(|v| v + 1) == Some(5))
    assert(some.unwrap_or(0) == 4)
    let none: Option<Int> = None
    assert(none.unwrap_or(9) == 9)
    assert(none.is_none())
    assert(none.ok_or("bad") == Err("bad"))
}
"#;
    run_ok(src);
}

#[test]
fn unwrap_none_panics() {
    let src = r#"
fn main() {
    let x: Option<Int> = None
    x.unwrap()
}
"#;
    let msg = run_err(src);
    assert!(msg.starts_with("panic: "), "{}", msg);
}

#[test]
fn closures_capture_variable_slots() {
    let src = r#"
fn main() {
    let base = 10
    let add_base = |v| v + base
    assert(add_base(5) == 15)
    var counter = 0
    let read = || counter
    counter = 41
    assert(read() == 41)
    let fns = [|x| x + 1, |x| x * 2]
    assert(fns[0](10) == 11)
    assert(fns[1](10) == 20)
}
"#;
    run_ok(src);
}

#[test]
fn tuples_destructuring_and_if_let() {
    let src = r#"
fn main() {
    let t = (1, "two", 3.0)
    assert(t.0 == 1)
    assert(t.1 == "two")
    assert(t.2 == 3.0)
    let (a, b) = (10, 20)
    assert(a + b == 30)
    if let Some(v) = Some(7) {
        assert(v == 7)
    } else {
        panic("if let did not match")
    }
    match (1, 2) {
        (1, y) => assert(y == 2)
        _ => panic("tuple pattern did not match")
    }
}
"#;
    run_ok(src);
}

#[test]
fn value_semantics_for_structs_and_nested_lists() {
    let src = r#"
struct Point {
    x: Int,
    y: Int
}
fn main() {
    var a = [Point { x: 1, y: 2 }]
    var b = a
    b[0].x = 99
    assert(a[0].x == 1)
    assert(b[0].x == 99)
    var m = [[1, 2], [3, 4]]
    var n = m
    n[0][0] = 7
    assert(m[0][0] == 1)
    assert(n[0][0] == 7)
}
"#;
    run_ok(src);
}

#[test]
fn shared_weak_and_box() {
    assert_eq!(eval("let s = Shared::new(5)\ns.get()"), "5");
    assert_eq!(eval("let s = Shared::new(5)\nlet t = s\ns.strong_count()"), "2");
    assert_eq!(eval("let s = Shared::new(5)\nShared::downgrade(s).upgrade()"), "Some(5)");
    assert_eq!(eval("Box::new(7).get()"), "7");
    assert_eq!(eval("let b = Box::new([1, 2])\nb.len()"), "2");
}

// ----------------------------------------------------------------------
// Standard library
// ----------------------------------------------------------------------

#[test]
fn math_builtins() {
    assert_eq!(eval("std.math.sqrt(16.0)"), "4.0");
    assert_eq!(eval("std.math.abs(-3)"), "3");
    assert_eq!(eval("std.math.min(2, 5)"), "2");
    assert_eq!(eval("std.math.max(2, 5)"), "5");
    assert_eq!(eval("std.math.pow(2.0, 10.0)"), "1024.0");
    assert_eq!(eval("std.math.floor(2.7)"), "2.0");
    assert_eq!(eval("std.math.ceil(2.1)"), "3.0");
    assert_eq!(eval("std.math.round(2.5)"), "3.0");
    assert_eq!(eval("std.math.clamp(15, 0, 10)"), "10");
    assert_eq!(eval("std.math.PI > 3.14 && std.math.PI < 3.15"), "true");
    assert_eq!(eval("std.math.E > 2.7 && std.math.E < 2.8"), "true");
}

#[test]
fn conversions_and_predicates() {
    assert_eq!(eval("3.to_float()"), "3.0");
    assert_eq!(eval("3.9.to_int()"), "3");
    assert_eq!(eval("(-3.5).abs()"), "3.5");
    assert_eq!(eval("4.is_even()"), "true");
    assert_eq!(eval("4.is_odd()"), "false");
    assert_eq!(eval("42.to_string()"), "42");
    assert_eq!(eval("Int::from(\"7\")"), "7");
    assert_eq!(eval("Float::parse(\"1.5\")"), "Some(1.5)");
    assert_eq!(eval("Int::MAX > 0"), "true");
}

#[test]
fn string_builder() {
    assert_eq!(
        eval("var sb = StringBuilder::new()\nsb.push(\"a\")\nsb.push_char('b')\nsb.build()"),
        "ab"
    );
    assert_eq!(eval("StringBuilder::from(\"xy\").build()"), "xy");
    assert_eq!(eval("var sb = StringBuilder::new()\nsb.push(\"a\")\n\"{sb}\""), "a");
}

// ----------------------------------------------------------------------
// Test blocks, panics, exit, unsupported features
// ----------------------------------------------------------------------

#[test]
fn test_blocks_run_and_report() {
    let src = r#"
test "passes" {
    expect 1 + 1 == 2
}
test "fails" {
    expect 1 == 2, "one is not two"
}
test "panics" {
    panic("boom")
}
"#;
    let interp = build(src);
    let outcomes = interp.run_tests();
    assert_eq!(outcomes.len(), 3);
    assert_eq!(outcomes[0].name, "passes");
    assert!(outcomes[0].failure.is_none());
    let fail = outcomes[1].failure.as_ref().expect("second test should fail");
    assert!(fail.contains("one is not two"), "{}", fail);
    let panic = outcomes[2].failure.as_ref().expect("third test should panic");
    assert!(panic.contains("boom"), "{}", panic);
}

#[test]
fn panic_exit_code_and_message() {
    let src = r#"
fn main() {
    panic("something went wrong")
}
"#;
    let mut interp = build(src);
    let err = interp.run_main().expect_err("panic should fail");
    match err {
        RunError::Runtime(e) => {
            assert_eq!(e.exit_code(), 70);
            let text = interp.render_error(&e);
            assert!(text.starts_with("panic: something went wrong"), "{}", text);
            assert!(text.contains("test.cnt:3:5"), "{}", text);
        }
        other => panic!("unexpected error: {:?}", other),
    }
}

#[test]
fn exit_builtin_stops_the_program() {
    let src = r#"
fn main() {
    std.process.exit(3)
}
"#;
    let mut interp = build(src);
    match interp.run_main() {
        Err(RunError::Exit(3)) => {}
        other => panic!("expected exit(3), got {:?}", other),
    }
}

#[test]
fn runtime_error_reports_file_line_and_column() {
    let src = "fn main() {\n    let xs = [1, 2]\n    let y = xs[10]\n}\n";
    let msg = run_err(src);
    assert!(msg.starts_with("panic"), "{}", msg);
    assert!(msg.contains("test.cnt:3:16"), "{}", msg);
    assert!(msg.contains("out of bounds"), "{}", msg);
    // A snippet with a caret is part of the rendering.
    assert!(msg.contains("^"), "{}", msg);
}

#[test]
fn unsupported_features_report_e05xx_codes() {
    let msg = eval_err("par for i in 0..<3 { }");
    assert!(msg.contains("E0502"), "{}", msg);
    assert!(msg.contains("par for"), "{}", msg);

    let msg = eval_err("let x = .Name");
    assert!(msg.contains("E0502"), "{}", msg);

    let src = r#"
fn main() {
    region r {
        1
    }
}
"#;
    let msg = run_err(src);
    assert!(msg.contains("E0502"), "{}", msg);
    assert!(msg.contains("region"), "{}", msg);
}

#[test]
fn show_and_equality_are_structural() {
    assert_eq!(eval("Some([1, 2])"), "Some([1, 2])");
    assert_eq!(eval("Some([1, 2]) == Some([1, 2])"), "true");
    assert_eq!(eval("Ok(\"x\") == Ok(\"x\")"), "true");
    assert_eq!(eval("(1, 2) == (1, 2)"), "true");
    assert_eq!(eval("1 == 1.0"), "true");
    assert_eq!(eval("\"a\" == 'a'"), "false");
    let v: Value = Value::Int(3);
    assert_eq!(show(&v), "3");
}

#[test]
fn eval_returns_unit_for_statements() {
    assert_eq!(eval("let x = 5"), "()");
    assert_eq!(eval("var x = 1\nx = 2\nx"), "2");
}

#[test]
fn functions_are_lexically_scoped() {
    // A local variable in the caller that happens to share a name with a
    // module function must not shadow that function inside the callee: a
    // call only sees its own locals, its parameters and module globals.
    run_ok(
        r#"
fn helper() -> Int { 1 }
fn call_it() -> Int { helper() }
fn double(n: Int) -> Int { n * 2 }
fn main() {
    let helper = 5
    assert(call_it() == 1)
    assert(helper == 5)
    // Higher-order builtins calling a named function behave the same way.
    let xs = [1, 2, 3]
    let ys = xs.map(double)
    assert(ys.join(",") == "2,4,6")
}
"#,
    );
}

#[test]
fn function_parameters_do_not_leak_into_the_caller() {
    run_ok(
        r#"
fn inner(value: Int) -> Int {
    let tmp = value * 2
    tmp
}
fn main() {
    let tmp = 10
    assert(inner(4) == 8)
    assert(tmp == 10)
}
"#,
    );
}
