//! Corpus test: every parseable Cantle program in the repository must pass the
//! type checker without a single diagnostic.
//!
//! Files that the parser rejects are skipped, but only the ones listed in
//! [`PARSE_SKIPPED`] — a new file that does not parse fails this test, so the
//! allow-list cannot grow silently.

use std::fs;
use std::path::{Path, PathBuf};

use cantle_diag::Renderer;

/// Files that the 0.1 parser cannot read yet (pre-existing grammar gaps, not
/// type errors). Paths are relative to the repository root and use `/`.
/// The native examples and the CantleOS kernel are written for `cantle build`
/// (the typed subset of `cantle-codegen`) and use constructs the interpreter
/// parser does not accept yet, such as enum variants with payloads, `match`
/// arms that bind them and fixed-size array types and literals.
const PARSE_SKIPPED: &[&str] = &[
    "examples/native/arrays.cnt",
    "examples/native/hello.cnt",
    "examples/native/match.cnt",
    "examples/native/strings.cnt",
    "examples/native/structs.cnt",
    "os/src/kernel.cnt",
];

/// Minimum number of files the corpus is expected to contain. Guards against a
/// broken walker that silently finds nothing.
const MIN_CORPUS_FILES: usize = 50;

fn repo_root() -> PathBuf {
    // crates/cantle-typeck -> crates -> compiler -> repository root
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("repository root")
        .to_path_buf()
}

fn collect_cnt(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if matches!(name.as_ref(), "target" | ".git" | "node_modules" | "dist") {
                continue;
            }
            collect_cnt(&path, out);
        } else if path.extension().map(|e| e == "cnt").unwrap_or(false) {
            out.push(path);
        }
    }
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[test]
fn corpus_type_checks_cleanly() {
    let root = repo_root();
    let mut files = Vec::new();
    for top in ["examples", "packages", "compiler", "os"] {
        collect_cnt(&root.join(top), &mut files);
    }
    files.sort();

    let mut checked = 0usize;
    let mut skipped: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for path in &files {
        let rel_path = rel(&root, path);
        let src = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {}", rel_path, e));
        let parsed = cantle_parser::parse(&src, &rel_path);
        if parsed.diagnostics.iter().any(|d| d.is_error()) {
            skipped.push(rel_path);
            continue;
        }
        checked += 1;
        let diags = cantle_typeck::check_module(&parsed.tree, &src, &rel_path);
        if !diags.is_empty() {
            let rendered = Renderer::new(&rel_path, &src).render_all(&diags);
            failures.push(format!("{}\n{}", rel_path, rendered));
        }
    }

    assert!(
        files.len() >= MIN_CORPUS_FILES,
        "corpus walker found only {} `.cnt` files under {}; expected at least {}",
        files.len(),
        root.display(),
        MIN_CORPUS_FILES
    );

    let expected_skipped: Vec<String> = PARSE_SKIPPED.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        skipped, expected_skipped,
        "the set of files the parser rejects changed; fix the file or update PARSE_SKIPPED"
    );

    assert!(
        failures.is_empty(),
        "{} corpus file(s) have type errors:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(checked, files.len() - PARSE_SKIPPED.len());
    println!(
        "corpus: {} files, {} checked, {} skipped by the parser, 0 type diagnostics",
        files.len(),
        checked,
        skipped.len()
    );
}

#[test]
fn corpus_has_no_warnings_either() {
    // The checker currently reports errors only; make sure no corpus file
    // produces a warning either (a warning would still be a regression).
    let root = repo_root();
    let mut files = Vec::new();
    for top in ["examples", "packages", "compiler", "os"] {
        collect_cnt(&root.join(top), &mut files);
    }
    for path in &files {
        let rel_path = rel(&root, path);
        let src = fs::read_to_string(path).expect("read corpus file");
        let parsed = cantle_parser::parse(&src, &rel_path);
        if parsed.diagnostics.iter().any(|d| d.is_error()) {
            continue;
        }
        let (diags, report) = cantle_typeck::check_with_report(&parsed.tree, &src, &rel_path);
        assert!(
            diags.iter().all(|d| !d.is_error()),
            "unexpected non-error diagnostic in {}: {:?}",
            rel_path,
            diags
                .iter()
                .map(|d| format!("{}: {}", d.code, d.message))
                .collect::<Vec<_>>()
        );
        assert_eq!(report.errors, 0, "{}", rel_path);
        assert_eq!(report.warnings, 0, "{}", rel_path);
        assert!(report.checked_expressions > 0 || src.trim().is_empty(), "{}", rel_path);
    }
}
