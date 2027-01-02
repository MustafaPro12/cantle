//! End-to-end tests for the interpreter commands of the `cantle` binary:
//! `cantle run`, `cantle eval` and `cantle test`.
//!
//! Every test starts the real binary (`CARGO_BIN_EXE_cantle`) and checks its
//! output, its diagnostics and its exit code. The robustness tests at the end
//! feed damaged and random sources to the binary and check that the process
//! never aborts: every input must end with an ordinary exit code (0 success,
//! 1 runtime error or syntax error, 2 usage error, 70 panic).
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

/// The `compiler/` directory (the Cargo workspace root).
fn compiler_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The repository `examples/` directory (a sibling of `compiler/`).
fn examples_dir() -> PathBuf {
    compiler_dir().join("../examples")
}

fn example(name: &str) -> String {
    examples_dir()
        .join(name)
        .to_str()
        .expect("example path is UTF-8")
        .to_string()
}

/// A scratch directory removed when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "cantle-run-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("cannot create the scratch directory");
        TempDir { path }
    }

    fn write(&self, name: &str, content: &str) -> String {
        let p = self.path.join(name);
        fs::write(&p, content).expect("cannot write the scratch file");
        p.to_str().expect("scratch path is UTF-8").to_string()
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn cantle(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("cannot start cantle")
}

fn cantle_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("cannot start cantle")
}

fn cantle_with_stdin(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start cantle");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(input.as_bytes())
        .expect("cannot write to stdin");
    child.wait_with_output().expect("cannot wait for cantle")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

/// Runs `cantle run <path>` and gives up after `timeout`. Returns `None` if
/// the program was still running (for example a damaged loop that never
/// ends); such a run is killed.
fn run_with_timeout(path: &str, input: Option<&str>, timeout: Duration) -> Option<Output> {
    let mut child = Command::new(BIN)
        .arg("run")
        .arg(path)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start cantle");
    if let Some(text) = input {
        let _ = child
            .stdin
            .as_mut()
            .expect("stdin pipe")
            .write_all(text.as_bytes());
    }
    // Close stdin so that programs reading it see end of input.
    drop(child.stdin.take());
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Some(child.wait_with_output().expect("cannot collect output")),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("cannot poll cantle: {}", e),
        }
    }
}

#[test]
fn arguments_are_evaluated_in_the_callers_scope() {
    // Regression: parameters used to be bound one at a time while later
    // arguments were still being evaluated, so a callee parameter name could
    // shadow the caller's variable inside a later argument.
    let dir = TempDir::new("arg-scope");
    let src = dir.write(
        "scope.cnt",
        r#"use std.io.println
fn join2(xs: List<Int>, ys: List<Int>) -> String {
    let a = xs.join("-")
    let b = ys.join("-")
    "{a}|{b}"
}
fn first(xs: List<Int>, n: Int) -> List<Int> {
    var out = List::new()
    var i = 0
    while i < n && i < xs.len() {
        out.push(xs[i])
        i = i + 1
    }
    out
}
fn main() {
    let xs = [1, 2, 3, 4]
    println(join2(xs, first(xs, 2)))
    println(join2(first(xs, 1), xs))
}
"#,
    );
    let o = cantle(&["run", &src]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "1-2-3-4|1-2\n1|1-2-3-4\n");
}
// ----------------------------------------------------------------------
// `cantle run` on the shipped examples
// ----------------------------------------------------------------------

#[test]
fn fizzbuzz_prints_the_classic_sequence() {
    let o = cantle(&["run", &example("fizzbuzz.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stderr(&o), "");
    let out = stdout(&o);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 100);
    assert_eq!(lines[0], "1");
    assert_eq!(lines[2], "Fizz");
    assert_eq!(lines[4], "Buzz");
    assert_eq!(lines[14], "FizzBuzz");
    assert_eq!(lines[99], "Buzz");
    assert!(out.ends_with('\n'));
}

#[test]
fn fibonacci_matches_known_values() {
    let o = cantle(&["run", &example("fibonacci.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "fib(0..=12) iterative: 0 1 1 2 3 5 8 13 21 34 55 89 144\n\
         fib(20) recursive = 6765\n\
         fib(20) iterative = 6765\n\
         fib(50) iterative = 12586269025\n\
         fib(90) iterative = 2880067194370816120\n"
    );
}

#[test]
fn shapes_reports_areas_and_errors() {
    let o = cantle(&["run", &example("shapes.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "circle(r=1.0): area = 3.142, perimeter = 6.283\n\
         rect(3.0 x 4.0): area = 12.000, perimeter = 14.000\n\
         triangle(3.0, 4.0, 5.0): area = 6.000, perimeter = 12.000\n\
         rect(0.0 x 2.0): invalid shape: width must be positive, got 0.0\n\
         triangle(1.0, 1.0, 10.0): invalid shape: sides 1.0, 1.0, 10.0 do not form a triangle\n\
         valid shapes: 3 of 5\n\
         total area: 21.142\n"
    );
}

#[test]
fn matrix_multiplies_and_transposes() {
    let o = cantle(&["run", &example("matrix.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let out = stdout(&o);
    for needle in [
        "A * B:",
        "  [ 58,  64]",
        "  [139, 154]",
        "transpose(A * B):",
        "  [ 58, 139]",
        "  [ 64, 154]",
        "(A * B) * transpose(A * B):",
        "  [ 7460, 17918]",
        "  [17918, 43037]",
        "A * A failed as expected: dimension mismatch: 2x3 cannot multiply 2x3",
        "identity(3):",
        "value semantics: a[0][1] = 2, copy[0][1] = 99",
    ] {
        assert!(out.contains(needle), "missing {:?} in:\n{}", needle, out);
    }
}

#[test]
fn calculator_runs_built_in_demos_without_arguments() {
    let o = cantle(&["run", &example("calculator.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "1 + 2 * 3 = 7.0\n\
         (1 + 2) * 3 = 9.0\n\
         2 * (3 + 4) - 5 / 2 = 11.5\n\
         10 / 4 = 2.5\n\
         -3 * -4 + 1 = 13.0\n\
         8 / (3 - 3) -> error: division by zero\n\
         2 + * 3 -> error: unexpected *\n\
         (1 + 2 -> error: expected `)` but the expression ended\n"
    );
}

#[test]
fn calculator_evaluates_an_expression_given_after_double_dash() {
    let o = cantle(&[
        "run",
        &example("calculator.cnt"),
        "--",
        "2 * (3 + 4) - 5 / 2",
    ]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "2 * (3 + 4) - 5 / 2 = 11.5\n");

    let o = cantle(&["run", &example("calculator.cnt"), "--", "10 / 0"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "10 / 0 -> error: division by zero\n");
}

#[test]
fn word_count_reads_text_from_stdin() {
    let o = cantle_with_stdin(
        &["run", &example("word_count.cnt")],
        "the quick brown fox jumps over the lazy dog. The DOG barks; the fox runs!\n",
    );
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "words: 15, distinct: 10\n\
         barks |   1\n\
         brown |   1\n\
         dog   |   2\n\
         fox   |   2\n\
         jumps |   1\n\
         lazy  |   1\n\
         over  |   1\n\
         quick |   1\n\
         runs  |   1\n\
         the   |   4\n"
    );
}

#[test]
fn word_count_explains_missing_input() {
    let o = cantle_with_stdin(&["run", &example("word_count.cnt")], "");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("no input on stdin"), "{}", out);
    assert!(out.contains("usage:"), "{}", out);
}

#[test]
fn existing_turkish_examples_still_run() {
    let o = cantle(&["run", &example("merhaba.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "Merhaba, dünya!");

    let o = cantle(&["run", &example("tur.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "Toplam alan: 9.14159Uzaklık: 5.0");
}
#[test]
fn multi_file_example_runs() {
    let o = cantle(&["run", &example("modules/main.cnt")]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stderr(&o), "");
    assert_eq!(
        stdout(&o),
        "Hello, Ada!\nHello, Grace!\nHello, Linus!\n------------------------------\nHello, Ada! | Hello, Grace! | Hello, Linus!\n"
    );
    // The same files pass `cantle check` without diagnostics.
    let c = cantle(&["check", &example("modules/main.cnt")]);
    assert_eq!(code(&c), 0, "{}", stderr(&c));
    assert!(stdout(&c).trim_end().ends_with(": no errors"), "{}", stdout(&c));
}

// ----------------------------------------------------------------------
// `cantle run`: errors, panics, exit codes, arguments, stdin
// ----------------------------------------------------------------------

#[test]
fn index_out_of_bounds_is_a_panic_with_location_and_exit_70() {
    let dir = TempDir::new("oob");
    let file = dir.write(
        "oob.cnt",
        "fn main() {\n    let xs = [1, 2]\n    let y = xs[10]\n}\n",
    );
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 70);
    assert_eq!(stdout(&o), "");
    let err = stderr(&o);
    assert!(err.starts_with("panic: index out of bounds"), "{}", err);
    assert!(err.contains("oob.cnt:3:"), "{}", err);
    assert!(err.contains('^'), "{}", err);
}

#[test]
fn runtime_error_reports_file_line_column_and_exits_1() {
    let dir = TempDir::new("typeerr");
    // `Any` keeps the program acceptable to the type checker, so the failure
    // is the interpreter's at run time — which is what this test is about.
    let file = dir.write(
        "bad.cnt",
        "fn main() {\n    let a: Any = 1\n    let b: Any = \"a\"\n    let x = a + b\n}\n",
    );
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 1);
    let err = stderr(&o);
    assert!(err.starts_with("error:"), "{}", err);
    assert!(err.contains("bad.cnt:4:"), "{}", err);
    assert!(err.contains("cannot be applied to `Int` and `String`"), "{}", err);
    assert!(err.contains('^'), "{}", err);
}

#[test]
fn panic_builtin_exits_with_70() {
    let dir = TempDir::new("panic70");
    let file = dir.write("boom.cnt", "fn main() {\n    panic(\"boom\")\n}\n");
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 70);
    let err = stderr(&o);
    assert!(err.contains("panic: boom"), "{}", err);
    assert!(err.contains("boom.cnt:2:"), "{}", err);
}

#[test]
fn explicit_exit_code_is_passed_through() {
    let dir = TempDir::new("exit");
    let file = dir.write("bye.cnt", "fn main() {\n    std.process.exit(3)\n}\n");
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 3);
    assert_eq!(stdout(&o), "");
    assert_eq!(stderr(&o), "");
}

#[test]
fn runaway_recursion_is_a_clean_runtime_error() {
    let dir = TempDir::new("deep");
    let file = dir.write(
        "deep.cnt",
        "fn down(n: Int) -> Int {\n    if n <= 0 { 0 } else { 1 + down(n - 1) }\n}\nfn main() {\n    down(100000)\n}\n",
    );
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("maximum call depth"), "{}", err);
    assert!(!err.contains("overflowed its stack"), "{}", err);
}

#[test]
fn syntax_error_in_run_exits_1_and_points_at_the_line() {
    let dir = TempDir::new("syntax");
    let file = dir.write("broken.cnt", "fn main() {\n    let x = [1, 2\n}\n");
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 1);
    let err = stderr(&o);
    assert!(err.contains("broken.cnt:"), "{}", err);
    assert!(stdout(&o).is_empty());
}

#[test]
fn run_passes_program_arguments_after_double_dash() {
    let dir = TempDir::new("args");
    let file = dir.write(
        "args.cnt",
        "use std.io.println\nfn main() {\n    let args = std.env.args()\n    println(\"{args.len()} {args.join(\",\")}\")\n}\n",
    );
    let o = cantle(&["run", &file, "--", "one", "two three"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "2 one,two three\n");

    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "0 \n");
}

#[test]
fn run_accepts_a_program_on_standard_input() {
    let src = "use std.io.println\nfn main() {\n    println(\"from stdin\")\n}\n";
    let o = cantle_with_stdin(&["run", "-"], src);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "from stdin\n");

    // Diagnostics name the pseudo file `<stdin>`.
    let o = cantle_with_stdin(&["run", "-"], "fn main() {\n    let xs = [1]\n    xs[4]\n}\n");
    assert_eq!(code(&o), 70);
    assert!(stderr(&o).contains("<stdin>:3:"), "{}", stderr(&o));
}

#[test]
fn run_usage_errors_exit_with_2() {
    let o = cantle(&["run"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("usage: cantle run"), "{}", stderr(&o));

    let o = cantle(&["run", "--bogus"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("unknown option `--bogus`"), "{}", stderr(&o));

    let o = cantle(&["run", "a.cnt", "b.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("single file"), "{}", stderr(&o));

    let o = cantle(&["run", "/nonexistent/cantle/missing.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("cannot read"), "{}", stderr(&o));

    let o = cantle(&["run", "--help"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("cantle run"), "{}", stdout(&o));
}

#[test]
fn run_supports_stdin_reading_builtins() {
    let dir = TempDir::new("readline");
    let file = dir.write(
        "echo.cnt",
        "use std.io.println\nuse std.io.read_line\nfn main() {\n    let line = read_line()\n    match line {\n        Some(text) => println(\"got: {text}\"),\n        None => println(\"got: nothing\"),\n    }\n}\n",
    );
    let o = cantle_with_stdin(&["run", &file], "hello cantle\n");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "got: hello cantle\n");

    let o = cantle_with_stdin(&["run", &file], "");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "got: nothing\n");
}

// ----------------------------------------------------------------------
// `cantle eval`
// ----------------------------------------------------------------------

#[test]
fn eval_prints_the_value_of_the_last_expression() {
    let cases = [
        ("1 + 2 * 3", "7\n"),
        ("(1 + 2) * 3", "9\n"),
        ("\"hello\"", "\"hello\"\n"),
        ("'a'", "'a'\n"),
        ("[1, 2, 3]", "[1, 2, 3]\n"),
        ("(1, \"x\")", "(1, \"x\")\n"),
        ("Some(41 + 1)", "Some(42)\n"),
        ("None", "None\n"),
        ("1.5 * 2.0", "3.0\n"),
        ("true && !false", "true\n"),
        ("let x = 5\nx * 2", "10\n"),
        ("var total = 0\nfor i in 1..=10 { total = total + i }\ntotal", "55\n"),
    ];
    for (src, want) in cases {
        let o = cantle(&["eval", src]);
        assert_eq!(code(&o), 0, "eval {:?}: {}", src, stderr(&o));
        assert_eq!(stdout(&o), want, "eval {:?}", src);
        assert_eq!(stderr(&o), "", "eval {:?}", src);
    }
}

#[test]
fn eval_prints_nothing_for_statements() {
    let o = cantle(&["eval", "let x = 5"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
    assert_eq!(stderr(&o), "");
}

#[test]
fn eval_has_the_io_prelude_available() {
    let o = cantle(&["eval", "println(\"hi from eval\")"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "hi from eval\n");
}

#[test]
fn eval_runtime_panic_exits_with_70() {
    let o = cantle(&["eval", "1 / 0"]);
    assert_eq!(code(&o), 70);
    let err = stderr(&o);
    assert!(err.contains("panic:"), "{}", err);
    assert!(err.contains("divide by zero"), "{}", err);
    assert!(err.contains("<eval>:1:"), "{}", err);

    let o = cantle(&["eval", "let xs = [1, 2]\nxs[5]"]);
    assert_eq!(code(&o), 70);
    assert!(stderr(&o).contains("<eval>:2:"), "{}", stderr(&o));
}

#[test]
fn eval_syntax_error_exits_with_1() {
    let o = cantle(&["eval", "1 +"]);
    assert_eq!(code(&o), 1);
    assert!(stderr(&o).contains("<eval>"), "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
}

#[test]
fn eval_runs_a_whole_program_with_main() {
    let src = "use std.io.println\nfn greet(name: String) -> String {\n    \"hello, {name}!\"\n}\nfn main() {\n    println(greet(\"cantle\"))\n}\n";
    let o = cantle(&["eval", src]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "hello, cantle!\n");
}

#[test]
fn eval_usage_errors_exit_with_2() {
    let o = cantle(&["eval"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("usage: cantle eval"), "{}", stderr(&o));

    let o = cantle(&["eval", "1", "2"]);
    assert_eq!(code(&o), 2);

    let o = cantle(&["eval", "--nope"]);
    assert_eq!(code(&o), 2);
}

// ----------------------------------------------------------------------
// `cantle test`
// ----------------------------------------------------------------------

#[test]
fn test_command_runs_the_language_suite() {
    let suite = compiler_dir().join("tests/language.cnt");
    let o = cantle(&["test", suite.to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let out = stdout(&o);
    let ok_lines = out.lines().filter(|l| l.ends_with(" ... ok")).count();
    assert_eq!(ok_lines, 17, "{}", out);
    assert!(out.contains("17 passed, 0 failed"), "{}", out);
    assert_eq!(stderr(&o), "");
}

#[test]
fn test_command_defaults_to_the_tests_directory() {
    let o = cantle_in(&compiler_dir(), &["test"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("17 passed, 0 failed"), "{}", stdout(&o));
}

#[test]
fn test_command_reports_failures_and_exits_with_1() {
    let dir = TempDir::new("failing");
    let file = dir.write(
        "failing.cnt",
        "use std.test.assert_eq\n\
         test \"passes\" {\n    assert_eq(1 + 1, 2)\n}\n\
         test \"wrong sum\" {\n    assert_eq(1 + 1, 3)\n}\n\
         test \"boom\" {\n    panic(\"kaboom\")\n}\n\
         test \"expect fails\" {\n    expect 1 == 2, \"one is not two\"\n}\n",
    );
    let o = cantle(&["test", &file]);
    assert_eq!(code(&o), 1);
    let out = stdout(&o);
    assert!(out.contains("test passes ... ok"), "{}", out);
    assert!(out.contains("test wrong sum ... FAILED"), "{}", out);
    assert!(out.contains("assertion failed"), "{}", out);
    assert!(out.contains("left:  2"), "{}", out);
    assert!(out.contains("right: 3"), "{}", out);
    assert!(out.contains("kaboom"), "{}", out);
    assert!(out.contains("one is not two"), "{}", out);
    assert!(out.contains("failing.cnt:"), "{}", out);
    assert!(out.contains("1 passed, 3 failed"), "{}", out);
}

#[test]
fn test_command_handles_a_file_with_syntax_errors() {
    let dir = TempDir::new("badsyntax");
    let file = dir.write("bad.cnt", "test \"broken\" {\n    let x = [1, 2\n}\n");
    let o = cantle(&["test", &file]);
    assert_eq!(code(&o), 1);
    assert!(stderr(&o).contains("syntax errors"), "{}", stderr(&o));
    assert!(stdout(&o).contains("0 passed, 0 failed"), "{}", stdout(&o));
}

// ----------------------------------------------------------------------
// `cantle run` and `cantle test` type check by default
// ----------------------------------------------------------------------

#[test]
fn run_type_checks_before_running_and_runs_nothing_on_a_type_error() {
    let dir = TempDir::new("typecheck");
    let file = dir.write(
        "typed.cnt",
        "use std.io.println\nfn main() {\n    println(\"started\")\n    let n: Int = \"oops\"\n}\n",
    );
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 1);
    assert_eq!(stdout(&o), "", "the program must not run");
    let err = stderr(&o);
    assert!(err.contains("error[T0205]"), "{}", err);
    assert!(err.contains("typed.cnt:4:"), "{}", err);
    assert!(err.contains("nothing was run"), "{}", err);
    assert!(err.contains("--no-check"), "{}", err);

    // The opt-out flag runs the same program as it is.
    let o = cantle(&["run", "--no-check", &file]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "started\n");
}

#[test]
fn run_type_checks_the_modules_it_imports() {
    let dir = TempDir::new("typecheckmod");
    dir.write("lib.cnt", "pub fn add(a: Int, b: Int) -> Int {\n    \"not a number\"\n}\n");
    let main = dir.write(
        "main.cnt",
        "use std.io.println\nuse ./lib\nfn main() {\n    println(\"{lib.add(1, 2)}\")\n}\n",
    );
    let o = cantle(&["run", &main]);
    assert_eq!(code(&o), 1);
    assert_eq!(stdout(&o), "");
    let err = stderr(&o);
    assert!(err.contains("error[T0203]"), "{}", err);
    assert!(err.contains("lib.cnt:"), "{}", err);
    assert!(err.contains("in 1 file"), "{}", err);

    let o = cantle(&["run", "--no-check", &main]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "not a number\n");
}

#[test]
fn run_accepts_a_main_whose_body_ends_with_a_value() {
    // `cantle run` discards the value of `main`, so the type checker does not
    // hold an unannotated `main` to `()`.
    let dir = TempDir::new("mainvalue");
    let file = dir.write(
        "value.cnt",
        "fn main() {\n    let xs = [1, 2]\n    xs[0]\n}\n",
    );
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
    assert_eq!(stderr(&o), "");

    // An annotated return type on `main` is still enforced.
    let file = dir.write("annotated.cnt", "fn main() -> Int {\n    \"s\"\n}\n");
    let o = cantle(&["run", &file]);
    assert_eq!(code(&o), 1);
    assert!(stderr(&o).contains("error[T0203]"), "{}", stderr(&o));
}

#[test]
fn test_command_reports_type_errors_and_skips_the_file() {
    let dir = TempDir::new("testtype");
    let file = dir.write(
        "bad.cnt",
        "use std.test.assert_eq\nfn broken() -> Int {\n    \"nope\"\n}\ntest \"adds\" {\n    assert_eq(1 + 1, 2)\n}\n",
    );
    let o = cantle(&["test", &file]);
    assert_eq!(code(&o), 1);
    let err = stderr(&o);
    assert!(err.contains("error[T0203]"), "{}", err);
    assert!(err.contains("FAILED (type errors)"), "{}", err);
    let out = stdout(&o);
    assert!(!out.contains("test adds ... ok"), "{}", out);
    assert!(out.contains("0 passed, 0 failed"), "{}", out);

    let o = cantle(&["test", "--no-check", &file]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("test adds ... ok"), "{}", stdout(&o));
    assert_eq!(stderr(&o), "");
}

#[test]
fn run_and_test_help_document_no_check() {
    for cmd in ["run", "test"] {
        let o = cantle(&[cmd, "--help"]);
        assert_eq!(code(&o), 0, "{}", cmd);
        let s = stdout(&o);
        assert!(s.contains("--no-check"), "{}: {}", cmd, s);
        assert!(s.contains("TYPE CHECKING"), "{}: {}", cmd, s);
    }
    let o = cantle(&["--help"]);
    assert!(stdout(&o).contains("--no-check"), "{}", stdout(&o));
}

#[test]
fn test_command_usage_errors_exit_with_2() {
    let dir = TempDir::new("notests");
    let o = cantle_in(dir.path(), &["test"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("usage: cantle test"), "{}", stderr(&o));

    let o = cantle(&["test", "/nonexistent/cantle/missing.cnt"]);
    assert_eq!(code(&o), 2);

    let o = cantle(&["test", "--bogus"]);
    assert_eq!(code(&o), 2);

    let o = cantle(&["test", "--help"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("cantle test"), "{}", stdout(&o));
}

// ----------------------------------------------------------------------
// The earlier commands keep working
// ----------------------------------------------------------------------

#[test]
fn check_parse_and_lex_are_unchanged() {
    let fizz = example("fizzbuzz.cnt");
    let o = cantle(&["check", &fizz]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("no errors"), "{}", stdout(&o));

    let o = cantle(&["lex", &fizz]);
    assert_eq!(code(&o), 0);
    assert!(!stdout(&o).is_empty());

    let o = cantle(&["parse", &fizz]);
    assert_eq!(code(&o), 0);
    assert!(!stdout(&o).is_empty());

    let dir = TempDir::new("checkbad");
    let bad = dir.write("bad.cnt", "fn main( {\n");
    let o = cantle(&["check", &bad]);
    assert_eq!(code(&o), 1);
    assert!(!stderr(&o).is_empty());
}

// ----------------------------------------------------------------------
// Robustness: damaged and random inputs never abort the process
// ----------------------------------------------------------------------

const CRASH_MARKERS: [&str; 6] = [
    "panicked at",
    "RUST_BACKTRACE",
    "overflowed its stack",
    "Aborted",
    "Segmentation fault",
    "fatal runtime error",
];

fn assert_clean_exit(o: &Output, what: &str) {
    let c = code(o);
    assert!(
        matches!(c, 0 | 1 | 2 | 70),
        "{}: unexpected exit code {} ({:?})\nstderr: {}",
        what,
        c,
        o.status,
        stderr(o)
    );
    let err = stderr(o);
    for marker in CRASH_MARKERS {
        assert!(
            !err.contains(marker),
            "{}: stderr contains {:?}:\n{}",
            what,
            marker,
            err
        );
    }
}

/// A small deterministic pseudo random generator (xorshift64*), so the
/// damaged sources are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Builds damaged variants of a source: truncations, removed and duplicated
/// lines, single character replacements and appended garbage.
fn damaged_variants(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    for pct in [8usize, 25, 45, 60, 80, 95] {
        let n = chars.len() * pct / 100;
        out.push(chars[..n].iter().collect());
    }
    let lines: Vec<&str> = src.lines().collect();
    let step = (lines.len() / 5).max(1);
    for i in (0..lines.len()).step_by(step) {
        let mut removed = lines.clone();
        removed.remove(i);
        out.push(format!("{}\n", removed.join("\n")));
        let mut doubled = lines.clone();
        doubled.insert(i, lines[i]);
        out.push(format!("{}\n", doubled.join("\n")));
    }
    let alphabet: Vec<char> = "{}()[]<>+-*/=:;,\"'._0123456789abn \n".chars().collect();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..12 {
        let pos = rng.below(chars.len());
        let repl = alphabet[rng.below(alphabet.len())];
        let mut changed = chars.clone();
        changed[pos] = repl;
        out.push(changed.into_iter().collect());
    }
    for suffix in [
        "\n}\n",
        "\n{\n",
        "\nlet x = \n",
        "\nfn main( {\n",
        "\n// trailing comment\n",
        "\n\"unterminated\n",
        "\n'x\n",
        "\n0x\n",
        "\nreturn\n",
    ] {
        out.push(format!("{}{}", src, suffix));
    }
    out
}

#[test]
fn damaged_examples_never_crash_the_interpreter() {
    let dir = TempDir::new("damaged");
    let names = [
        "fizzbuzz.cnt",
        "fibonacci.cnt",
        "word_count.cnt",
        "shapes.cnt",
        "matrix.cnt",
        "calculator.cnt",
    ];
    let mut runs = 0usize;
    let mut hung = 0usize;
    for name in names {
        let src = fs::read_to_string(examples_dir().join(name)).expect("cannot read the example");
        for (i, variant) in damaged_variants(&src).into_iter().enumerate() {
            let file = dir.write(&format!("{}-{}.cnt", name.replace('.', "_"), i), &variant);
            // `word_count` reads stdin, so give every run an empty stdin.
            match run_with_timeout(&file, Some(""), Duration::from_secs(3)) {
                Some(o) => assert_clean_exit(&o, &format!("{} variant {}", name, i)),
                None => {
                    // A damaged loop may simply never end; that is not a crash.
                    hung += 1;
                }
            }
            runs += 1;
        }
    }
    assert!(runs >= 200, "expected a few hundred damaged programs, ran {}", runs);
    assert!(
        hung * 4 < runs,
        "too many damaged programs did not finish: {} of {}",
        hung,
        runs
    );
}

#[test]
fn random_token_soup_never_crashes_the_interpreter() {
    let dir = TempDir::new("soup");
    let tokens = [
        "fn", "main", "let", "var", "if", "else", "for", "in", "while", "loop", "match", "return",
        "break", "continue", "struct", "enum", "impl", "use", "test", "assert", "panic", "(", ")",
        "{", "}", "[", "]", "<", ">", "+", "-", "*", "/", "=", "==", "=>", "->", "..", "..<",
        "..=", ":", "::", ".", ",", ";", "\"text\"", "'c'", "42", "1.5", "true", "false", "None",
        "Some", "x", "y", "self", "Int", "String", "?", "!", "&", "|", "\n", "\n", "\n",
    ];
    let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
    for case in 0..80 {
        let len = 1 + rng.below(28);
        let mut src = String::new();
        for _ in 0..len {
            src.push_str(tokens[rng.below(tokens.len())]);
            if rng.below(3) != 0 {
                src.push(' ');
            }
        }
        src.push('\n');
        let file = dir.write(&format!("soup-{}.cnt", case), &src);
        let o = run_with_timeout(&file, Some(""), Duration::from_secs(3))
            .unwrap_or_else(|| panic!("random program {} did not finish:\n{}", case, src));
        assert_clean_exit(&o, &format!("soup {}: {:?}", case, src));
    }
}

#[test]
fn garbage_input_is_rejected_cleanly_by_every_command() {
    let dir = TempDir::new("garbage");
    let samples: [&str; 10] = [
        "",
        "\0\0\0",
        "\u{feff}fn main() {}",
        "\"unterminated",
        "'",
        "/* never closed",
        "fn main() { loop { } }",
        "fn main() { let x = 99999999999999999999999999 }",
        "fn main() { let x = 1 << 200 }",
        "test \"x\" { assert(false) }",
    ];
    for (i, src) in samples.iter().enumerate() {
        let file = dir.write(&format!("garbage-{}.cnt", i), src);
        for args in [
            vec!["run", file.as_str()],
            vec!["check", file.as_str()],
            vec!["parse", file.as_str()],
            vec!["lex", file.as_str()],
            vec!["test", file.as_str()],
        ] {
            let o = run_with_timeout_args(&args, Some(""), Duration::from_secs(3));
            if let Some(o) = o {
                assert_clean_exit(&o, &format!("{:?} on {:?}", args, src));
            }
        }
    }
    for src in ["(((", "let x =", "fn main() {", "\"", "match 1 {", "1 +", "}", "0x", "1.."] {
        let o = cantle(&["eval", src]);
        assert_clean_exit(&o, &format!("eval {:?}", src));
    }
}

/// Like `run_with_timeout` but for arbitrary arguments (the first one is the
/// command name). Only `run` receives `input` on stdin.
fn run_with_timeout_args(args: &[&str], input: Option<&str>, timeout: Duration) -> Option<Output> {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start cantle");
    if let Some(text) = input {
        let _ = child
            .stdin
            .as_mut()
            .expect("stdin pipe")
            .write_all(text.as_bytes());
    }
    drop(child.stdin.take());
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Some(child.wait_with_output().expect("cannot collect output")),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("cannot poll cantle: {}", e),
        }
    }
}

#[test]
fn run_and_serve_accept_a_project_directory() {
    let tmp = TempDir::new("rundir");
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    tmp.write(
        "Cantle.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nentry = \"src/main.cnt\"\n",
    );
    tmp.write(
        "src/main.cnt",
        "use std.io.println\nfn main() {\n    println(\"from the project directory\")\n}\n",
    );
    let dir = tmp.path().to_str().expect("temp path is UTF-8");
    for cmd in ["run", "serve"] {
        let o = cantle(&[cmd, dir]);
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
        assert_eq!(stdout(&o), "from the project directory\n");
    }
    // A directory without a Cantle.toml is a usage error, not a crash.
    let empty = TempDir::new("rundir-empty");
    let o = cantle(&["run", empty.path().to_str().expect("temp path is UTF-8")]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("without a Cantle.toml"), "{}", stderr(&o));
}
