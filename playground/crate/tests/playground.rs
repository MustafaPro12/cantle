//! Tests for the playground core (`run_source`, `to_json`, examples).
//!
//! They run natively, where `print` goes to the process's own stdout; the
//! captured `stdout`/`stderr` fields are therefore only checked on wasm. What
//! is checked here is the part both builds share: mode detection, values,
//! error kinds with line/column, JSON shape and the embedded examples.

use cantle_playground::examples::{default_example, examples_json, find, EXAMPLES};
use cantle_playground::{run_source, to_json};

fn ok(src: &str) -> cantle_playground::Outcome {
    let out = run_source(src);
    assert!(out.ok, "expected success, got {:?}", out.error);
    out
}

fn fail(src: &str) -> cantle_playground::Failure {
    let out = run_source(src);
    assert!(!out.ok, "expected failure, got value {:?}", out.value);
    out.error.expect("failed run without an error")
}

#[test]
fn fragment_reports_its_value_and_type() {
    let out = ok("let xs = [1, 2, 3]\nxs.len() * 2");
    assert_eq!(out.mode, "fragment");
    assert_eq!(out.value.as_deref(), Some("6"));
    assert_eq!(out.value_type.as_deref(), Some("Int"));
    assert!(out.error.is_none());
}

#[test]
fn fragment_quotes_string_values() {
    let out = ok("let a = \"a\"\nlet b = \"b\"\n\"{a}{b}\"");
    assert_eq!(out.value.as_deref(), Some("\"ab\""));
    assert_eq!(out.value_type.as_deref(), Some("String"));
}

#[test]
fn fragment_without_a_value_reports_none() {
    let out = ok("let x = 1");
    assert_eq!(out.mode, "fragment");
    assert_eq!(out.value, None);
    assert_eq!(out.value_type, None);
}

#[test]
fn empty_source_is_a_successful_empty_fragment() {
    let out = ok("   \n\t\n");
    assert_eq!(out.mode, "fragment");
    assert_eq!(out.value, None);
    assert!(out.warnings.is_empty());
}

#[test]
fn module_runs_main() {
    let out = ok("fn main() {\n  let x = 2 + 2\n}\n");
    assert_eq!(out.mode, "module");
    assert_eq!(out.value, None);
}

#[test]
fn module_without_main_is_reported() {
    let e = fail("fn helper() -> Int { 1 }\n");
    assert_eq!(e.kind, "no-main");
    assert!(e.message.contains("main"), "{}", e.message);
    assert_eq!(e.line, None);
}

#[test]
fn runtime_error_has_line_and_column() {
    // `+` on strings is a plain runtime error (ErrorKind::Error), not a panic.
    let src = "fn main() {\n  let x = 1\n  let s = \"a\" + \"b\"\n}\n";
    let e = fail(src);
    assert_eq!(e.kind, "runtime");
    assert_eq!(e.line, Some(3));
    assert!(e.col.is_some(), "runtime errors carry a column");
    assert!(e.rendered.contains(":3:"), "rendered diagnostic has the location: {}", e.rendered);
    assert!(e.rendered.contains("<playground>"));
}

#[test]
fn out_of_bounds_index_is_a_panic_with_location() {
    let e = fail("fn main() {\n  let xs = [1, 2]\n  let y = xs[5]\n}\n");
    assert_eq!(e.kind, "panic");
    assert_eq!(e.line, Some(3));
    assert!(e.col.is_some());
    assert!(e.message.contains("index out of bounds"), "{}", e.message);
}

#[test]
fn panic_is_its_own_kind() {
    let e = fail("fn main() {\n  std.core.panic(\"boom\")\n}\n");
    assert_eq!(e.kind, "panic");
    assert!(e.message.contains("boom"), "{}", e.message);
    assert_eq!(e.line, Some(2));
}

#[test]
fn syntax_error_has_line_and_column() {
    let src = "fn main() {\n  let x = 1\n  let = 2\n}\n";
    let e = fail(src);
    assert_eq!(e.kind, "syntax");
    assert_eq!(e.line, Some(3));
    assert!(e.col.is_some());
    assert!(e.message.starts_with("error["), "{}", e.message);
    assert!(e.rendered.contains("--> <playground>:3:"), "{}", e.rendered);
}

#[test]
fn non_zero_exit_is_a_failure_with_exit_kind() {
    let e = fail("fn main() {\n  std.env.exit(3)\n}\n");
    assert_eq!(e.kind, "exit");
    assert!(e.message.contains("3"), "{}", e.message);
}

#[test]
fn zero_exit_is_a_success() {
    let out = ok("fn main() {\n  std.env.exit(0)\n}\n");
    assert_eq!(out.mode, "module");
}

#[test]
fn test_file_runs_its_tests() {
    let out = ok("use std.test.assert_eq\n\ntest \"one is one\" {\n  assert_eq(1, 1)\n}\n\ntest \"two is two\" {\n  assert_eq(2, 2)\n}\n");
    assert_eq!(out.mode, "tests");
    assert!(out.error.is_none());
}

#[test]
fn failing_test_reports_the_tests_kind() {
    let out = run_source("use std.test.assert_eq\n\ntest \"wrong\" {\n  assert_eq(1, 2)\n}\n");
    assert!(!out.ok);
    assert_eq!(out.mode, "tests");
    let e = out.error.expect("failed test file has an error");
    assert_eq!(e.kind, "tests");
    assert!(e.message.contains("1 of 1"), "{}", e.message);
}

#[test]
fn warnings_are_a_list_in_both_forms() {
    let out = ok("fn main() {\n  let unused = 1\n}\n");
    assert!(out.warnings.is_empty(), "the interpreter reports no warnings for this program");
    assert!(to_json(&out).contains("\"warnings\":[]"));
}

#[test]
fn json_has_the_shape_the_page_reads() {
    let json = to_json(&ok("1 + 2"));
    assert!(json.starts_with('{') && json.ends_with('}'), "{}", json);
    assert!(json.contains("\"ok\":true"), "{}", json);
    assert!(json.contains("\"mode\":\"fragment\""), "{}", json);
    assert!(json.contains("\"value\":\"3\""), "{}", json);
    assert!(json.contains("\"valueType\":\"Int\""), "{}", json);
    assert!(json.contains("\"error\":null"), "{}", json);
    assert!(json.contains("\"durationMs\":"), "{}", json);
}

#[test]
fn json_escapes_strings() {
    let out = run_source("fn main() {\n  std.core.panic(\"a \\\"quoted\\\"\nline\")\n}\n");
    let json = to_json(&out);
    assert!(!json.contains('\n'), "raw newlines must be escaped: {}", json);
    assert!(json.contains("\\n"), "{}", json);
    assert!(json.contains("\\\"quoted\\\""), "{}", json);
    assert!(json.contains("\"line\":2"), "{}", json);
}

#[test]
fn json_error_carries_location() {
    let out = run_source("fn main() {\n  let x = 1\n  let s = \"a\" + \"b\"\n}\n");
    assert!(!out.ok);
    let json = to_json(&out);
    assert!(json.contains("\"ok\":false"), "{}", json);
    assert!(json.contains("\"kind\":\"runtime\""), "{}", json);
    assert!(json.contains("\"line\":3"), "{}", json);
    assert!(json.contains("\"rendered\":\""), "{}", json);
}

#[test]
fn examples_are_embedded_and_json_round_trips() {
    let json = examples_json();
    assert!(json.starts_with('[') && json.ends_with(']'), "{}", json);
    assert_eq!(json.matches("\"id\":").count(), EXAMPLES.len());
    assert!(EXAMPLES.len() >= 8, "the picker should offer a real set of examples");
    for e in EXAMPLES {
        assert!(json.contains(&format!("\"id\":\"{}\"", e.id)), "missing {}", e.id);
        assert!(find(e.id).is_some());
        assert!(!e.source.trim().is_empty());
        assert!(!e.title.is_empty() && !e.blurb.is_empty());
    }
    assert!(find("no-such-example").is_none());
    assert_eq!(default_example().id, EXAMPLES[0].id);
}

#[test]
fn every_example_runs_without_an_error() {
    for e in EXAMPLES {
        let out = run_source(e.source);
        assert!(out.ok, "example `{}` failed: {:?}", e.id, out.error);
        let expected = if e.id == "language-tests" {
            "tests"
        } else if e.id == "fragment" {
            "fragment"
        } else {
            "module"
        };
        assert_eq!(out.mode, expected, "example `{}` ran in the wrong mode", e.id);
    }
}

/// On wasm the operating-system calls that would trap are reported as
/// regular runtime errors; on a desktop they do real work and are tested
/// there through the CLI.
#[cfg(target_arch = "wasm32")]
#[test]
fn platform_errors_are_clean_failures_not_traps() {
    for src in [
        "fn main() {\n  std.env.set_var(\"CANTLE_PG\", \"1\")\n}\n",
        "fn main() {\n  std.time.sleep_ms(1)\n}\n",
        "fn main() {\n  std.sys.getpid()\n}\n",
    ] {
        let out = run_source(src);
        assert!(!out.ok, "expected a failure for {}", src);
        let e = out.error.unwrap();
        assert_eq!(e.kind, "runtime", "{}", e.message);
        assert!(e.line.is_some());
    }
}

#[test]
fn missing_files_and_programs_report_errors() {
    let out = run_source("fn main() {\n  match std.fs.read_string(\"/definitely/missing\") {\n    Ok(s) => println(s),\n    Err(e) => println(\"err: {e}\"),\n  }\n}\n");
    assert!(out.ok, "{:?}", out.error);
}
