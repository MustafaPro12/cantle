//! Shared helpers for the `cantle-typeck` integration tests.
#![allow(dead_code)]

use cantle_diag::Diagnostic;
use cantle_parser::{parse, Tree};

/// Parses `src`, asserting that it is syntactically valid. Test sources must
/// exercise the type checker, not the parser.
pub fn parse_ok(src: &str) -> Tree {
    let parsed = parse(src, "<test>");
    let errors: Vec<&Diagnostic> = parsed.diagnostics.iter().filter(|d| d.is_error()).collect();
    assert!(
        errors.is_empty(),
        "test source has syntax errors: {:?}\n---\n{}",
        errors,
        src
    );
    parsed.tree
}

/// Type-checks `src` and returns every diagnostic.
pub fn check(src: &str) -> Vec<Diagnostic> {
    let tree = parse_ok(src);
    cantle_typeck::check_module(&tree, src, "<test>")
}

/// The diagnostic codes reported for `src`, in source order.
pub fn codes(src: &str) -> Vec<String> {
    check(src).iter().map(|d| d.code.clone()).collect()
}

/// Asserts that `src` type-checks without any diagnostic.
#[track_caller]
pub fn assert_ok(src: &str) {
    let diags = check(src);
    assert!(
        diags.is_empty(),
        "expected no diagnostics, got {:?}\n---\n{}",
        diags
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>(),
        src
    );
}

/// Asserts that `src` reports `code` (and that the diagnostic is an error).
#[track_caller]
pub fn assert_code(src: &str, code: &str) {
    let diags = check(src);
    let found = diags.iter().any(|d| d.code == code && d.is_error());
    assert!(
        found,
        "expected diagnostic {}, got {:?}\n---\n{}",
        code,
        diags
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>(),
        src
    );
}

/// Asserts that `src` reports `code` with a message containing `needle`.
#[track_caller]
pub fn assert_code_msg(src: &str, code: &str, needle: &str) {
    let diags = check(src);
    let found = diags
        .iter()
        .any(|d| d.code == code && d.message.contains(needle));
    assert!(
        found,
        "expected diagnostic {} containing {:?}, got {:?}\n---\n{}",
        code,
        needle,
        diags
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>(),
        src
    );
}

/// Asserts that `src` reports exactly `expected` diagnostics, in order.
#[track_caller]
pub fn assert_codes(src: &str, expected: &[&str]) {
    let got = codes(src);
    assert_eq!(
        got,
        expected.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        "unexpected diagnostics for:\n{}",
        src
    );
}
