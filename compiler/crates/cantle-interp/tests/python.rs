//! Tests for `std.py`: the persistent Python bridge.
//!
//! Every case is a small Cantle program run through the same path as
//! `cantle run`, against a real `python3` process. The tests only use Python's
//! standard library (`math`, `json`, built-ins) so they run on any machine
//! with Python 3 installed. They cover value conversion in both directions,
//! session persistence, tensor transfer, Python errors, bridge errors and
//! session reset (`py.close`, a dead process).
use std::rc::Rc;

use cantle_interp::{Interpreter, Program, RunError};
use cantle_parser::parse;

/// Imports shared by every test program.
const PRELUDE: &str = r#"
use std.test.assert_eq
use std.py
use std.math.*
use std.tensor.*
"#;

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

fn program(body: &str) -> String {
    format!("{}\n{}", PRELUDE, body)
}

/// Runs a test program that is expected to succeed.
fn ok(body: &str) {
    let src = program(body);
    let mut interp = build(&src);
    if let Err(e) = interp.run_main() {
        panic!("program failed unexpectedly: {}", describe(&interp, e));
    }
}

/// Runs a test program that is expected to fail and returns the rendered
/// error.
fn err(body: &str) -> String {
    let src = program(body);
    let mut interp = build(&src);
    match interp.run_main() {
        Ok(()) => panic!("expected the program to fail, but it succeeded"),
        Err(e) => describe(&interp, e),
    }
}

/// Asserts that `body` fails with a runtime error that mentions `needle`.
fn err_contains(body: &str, needle: &str) {
    let msg = err(body);
    assert!(
        msg.contains(needle),
        "expected the error to mention {:?}, got:\n{}",
        needle,
        msg
    );
}

// ---------------------------------------------------------------------------
// value conversion
// ---------------------------------------------------------------------------
#[test]
fn eval_numbers_and_bool() {
    ok(r#"
fn main() {
    assert_eq(py.eval("1 + 2"), 3)
    assert_eq(py.eval("7 // 2"), 3)
    assert_eq(py.eval("1 + 2.5"), 3.5)
    assert_eq(py.eval("10 / 4"), 2.5)
    assert_eq(py.eval("True"), true)
    assert_eq(py.eval("not False"), true)
    assert_eq(py.eval("9223372036854775807"), Int::MAX)
    assert_eq(py.eval("-9223372036854775808"), Int::MIN)
    assert_eq(py.eval("float('inf')"), INF)
    assert(py.eval("float('nan')") != py.eval("float('nan')"))
}
"#);
}

#[test]
fn eval_strings_round_trip() {
    ok(r#"
fn main() {
    assert_eq(py.eval("'hello' + ' ' + 'world'"), "hello world")
    assert_eq(py.eval("'café'"), "café")
    assert_eq(py.eval("'a\\nb\\tc'"), "a\nb\tc")
    assert_eq(py.eval("'it\\'s'"), "it's")
    assert_eq(py.eval("'😀'"), "\u{1F600}")
    assert_eq(py.call("len", ["café"]), 4)
    assert_eq(py.call("len", ["\u{1F600}"]), 1)
    assert_eq(py.eval("'cantle'.upper()"), "CANTLE")
    assert_eq(py.eval("repr(None)"), "None")
    assert_eq(py.call("repr", [py.eval("None")]), "None")
}
"#);
}

#[test]
fn eval_collections() {
    ok(r#"
fn main() {
    assert_eq(py.eval("[1, 2, 3]"), [1, 2, 3])
    assert_eq(py.eval("(4, 5)"), [4, 5])
    assert_eq(py.eval("[[1, 2], [3]]"), [[1, 2], [3]])
    assert_eq(py.eval("['a', 'b']"), ["a", "b"])
    assert_eq(py.eval("list(range(4))"), [0, 1, 2, 3])
    assert_eq(py.eval("[]"), [])
    let d = py.eval("{{'a': 1, 'b': [True, False]}}")
    assert_eq(d["a"], 1)
    assert_eq(d["b"], [true, false])
    assert_eq(py.eval("len({{'x': 1, 'y': 2}})"), 2)
}
"#);
}

#[test]
fn cantle_values_reach_python() {
    ok(r#"
fn main() {
    assert_eq(py.call("sum", [[1, 2, 3, 4]]), 10)
    assert_eq(py.call("max", [[1, 5, 3]]), 5)
    assert_eq(py.call("len", [[1, 2, 3]]), 3)
    assert_eq(py.call("sorted", [[3, 1, 2]]), [1, 2, 3])
    assert_eq(py.call("abs", [-7]), 7)
    assert_eq(py.call("abs", [-2.5]), 2.5)
    assert_eq(py.call("str", [true]), "True")
    py.exec("def describe(m): return sorted(m.items())")
    let entries = py.call("describe", [py.eval("{{'k': 2}}")])
    assert_eq(entries, [["k", 2]])
}
"#);
}

#[test]
fn tensor_crosses_as_nested_list() {
    ok(r#"
fn main() {
    let t = ones([2, 2])
    assert_eq(py.call("len", [t]), 2)
    assert_eq(py.call("sum", [ones([4])]), 4.0)
    let flat = py.eval("list(range(3))")
    let u = from_list(flat)
    assert_eq(u.shape(), [3])
    assert_eq(u.to_list(), [0.0, 1.0, 2.0])
    assert_eq(py.eval("[[1.0, 2.0], [3.0, 4.0]]"), [[1.0, 2.0], [3.0, 4.0]])
}
"#);
}

// ---------------------------------------------------------------------------
// session behaviour
// ---------------------------------------------------------------------------
#[test]
fn session_persists_between_calls() {
    ok(r#"
fn main() {
    py.exec("x = 41")
    assert_eq(py.eval("x + 1"), 42)
    py.exec("items = []")
    py.exec("items.append('a')")
    py.exec("items.append('b')")
    assert_eq(py.eval("items"), ["a", "b"])
    py.exec("def double(n): return n * 2")
    assert_eq(py.call("double", [21]), 42)
    assert_eq(py.eval("x"), 41)
    py.exec("x = 0")
    assert_eq(py.eval("x"), 0)
}
"#);
}

#[test]
fn import_binds_module_name() {
    ok(r#"
fn main() {
    py.import("math")
    assert_eq(py.call("math.sqrt", [16.0]), 4.0)
    assert_eq(py.call("math.factorial", [5]), 120)
    assert_eq(py.call("math.gcd", [12, 18]), 6)
    py.import("json")
    py.exec("doc = json.loads('{{\"a\": [1, 2]}}')")
    assert_eq(py.eval("doc['a'][1]"), 2)
    assert_eq(py.call("json.dumps", [[1, 2, 3]]), "[1, 2, 3]")
}
"#);
}

#[test]
fn print_inside_python_keeps_protocol_intact() {
    ok(r#"
fn main() {
    py.exec("print('hello from python')")
    assert_eq(py.eval("2 + 2"), 4)
    py.exec("import sys")
    py.exec("print('to stderr', file=sys.stderr)")
    assert_eq(py.eval("3 * 3"), 9)
}
"#);
}

#[test]
fn close_starts_a_fresh_session() {
    ok(r#"
fn main() {
    py.exec("kept = 1")
    assert_eq(py.eval("kept"), 1)
    py.close()
    py.close()
    assert_eq(py.eval("'fresh'"), "fresh")
    py.exec("kept = 2")
    assert_eq(py.eval("kept"), 2)
}
"#);
}

// ---------------------------------------------------------------------------
// errors
// ---------------------------------------------------------------------------
#[test]
fn python_exceptions_become_runtime_errors() {
    err_contains(r#"fn main() { py.eval("1 / 0") }"#, "ZeroDivisionError");
    err_contains(r#"fn main() { py.eval("undefined_name") }"#, "NameError");
    err_contains(r#"fn main() { py.eval("'a' + 1") }"#, "TypeError");
    err_contains(
        r#"fn main() { py.import("no_such_module_xyz") }"#,
        "ModuleNotFoundError",
    );
    err_contains(r#"fn main() { py.call("math.sqrt", [4.0]) }"#, "NameError");
}

#[test]
fn unconvertible_results_name_the_python_type() {
    err_contains(
        r#"fn main() { py.eval("object()") }"#,
        "cannot convert Python object",
    );
    err_contains(
        r#"fn main() { py.eval("lambda x: x") }"#,
        "cannot convert Python function",
    );
    // Anything with a tolist() method is converted through it (NumPy arrays
    // and scalars do this).
    ok(r#"
fn main() {
    py.exec("class Point:\n    def __init__(self, x, y):\n        self.x, self.y = x, y\n    def tolist(self):\n        return [self.x, [self.y]]")
    assert_eq(py.eval("Point(1, 2)"), [1, [2]])
    py.exec("class Plain:\n    pass")
}
"#);
    err_contains(
        r#"fn main() {
    py.exec("class Plain:\n    pass")
    py.eval("Plain()")
}"#,
        "cannot convert Python Plain",
    );
    err_contains(
        r#"fn main() { py.eval("{{1, 2}}") }"#,
        "cannot convert Python set",
    );
}

#[test]
fn bad_arguments_are_reported() {
    err_contains(
        r#"fn main() { py.call("abs", "not a list") }"#,
        "expects a List of arguments",
    );
    err_contains(
        r#"fn main() { py.call("abs", []) }"#,
        "TypeError",
    );
    err_contains(
        r#"fn main() { py.eval(1) }"#,
        "expects a String argument",
    );
}

#[test]
fn dead_process_is_reported_and_replaced() {
    err_contains(
        r#"fn main() { py.exec("import os; os._exit(0)") }"#,
        "exited before answering",
    );
    // After the failure the bridge starts a new session on the next call.
    ok(r#"
fn main() {
    assert_eq(py.eval("1 + 1"), 2)
    py.close()
    assert_eq(py.eval("2 + 2"), 4)
}
"#);
}
