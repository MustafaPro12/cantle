//! End-to-end tests of `cantle fmt`.
//!
//! Every test runs the real binary (`CARGO_BIN_EXE_cantle`) against temporary
//! files or standard input and checks the formatted output, the messages and
//! the exit codes.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// A temporary directory that is removed when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "cantle-fmt-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("cannot create temp dir");
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("cannot create parent dir");
        }
        fs::write(&p, text).expect("cannot write temp file");
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run_in(dir: Option<&Path>, args: &[&str], stdin: &str) -> Run {
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let mut child = cmd.spawn().expect("cannot start cantle");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("cannot write to stdin");
    let out = child.wait_with_output().expect("cannot wait for cantle");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn run(args: &[&str], stdin: &str) -> Run {
    run_in(None, args, stdin)
}

fn s(p: &Path) -> &str {
    p.to_str().expect("temp path must be UTF-8")
}

const MESSY: &str = "fn main() {\nlet x = 1\n  if x > 0 {\nprintln(\"hi\")\n  }\n}\n";
const TIDY: &str = "fn main() {\n    let x = 1\n    if x > 0 {\n        println(\"hi\")\n    }\n}\n";

#[test]
fn stdin_is_formatted_to_stdout() {
    let r = run(&["fmt", "-"], MESSY);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, TIDY);
    assert_eq!(r.stderr, "");
}

#[test]
fn formatting_is_idempotent() {
    let once = run(&["fmt", "-"], MESSY);
    let twice = run(&["fmt", "-"], &once.stdout);
    assert_eq!(twice.code, 0);
    assert_eq!(twice.stdout, once.stdout);
    let check = run(&["fmt", "--check", "-"], &once.stdout);
    assert_eq!(check.code, 0, "stdout: {}", check.stdout);
    assert_eq!(check.stdout, "");
}

#[test]
fn check_stdin_reports_dirty_source() {
    let r = run(&["fmt", "--check", "-"], MESSY);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("<stdin>: needs formatting"), "stdout: {}", r.stdout);
    assert_eq!(r.stderr, "");
}

#[test]
fn single_file_prints_without_writing() {
    let dir = TempDir::new("print");
    let file = dir.file("main.cnt", MESSY);
    let r = run(&["fmt", s(&file)], "");
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, TIDY);
    assert_eq!(fs::read_to_string(&file).expect("read"), MESSY);
}

#[test]
fn check_directory_lists_only_unformatted_files() {
    let dir = TempDir::new("checkdir");
    let dirty = dir.file("dirty.cnt", MESSY);
    let clean = dir.file("clean.cnt", TIDY);
    let r = run(&["fmt", "--check", s(dir.path())], "");
    assert_eq!(r.code, 1, "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert_eq!(r.stderr, "");
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert_eq!(lines[0], format!("{}: needs formatting", s(&dirty)));
    assert!(!r.stdout.contains(s(&clean)));
}

#[test]
fn write_rewrites_files_and_check_passes_afterwards() {
    let dir = TempDir::new("write");
    let dirty = dir.file("a.cnt", MESSY);
    let clean = dir.file("b.cnt", TIDY);
    let r = run(&["fmt", "--write", s(dir.path())], "");
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stderr, "");
    assert_eq!(r.stdout, format!("formatted {}\n", s(&dirty)));
    assert_eq!(fs::read_to_string(&dirty).expect("read"), TIDY);
    assert_eq!(fs::read_to_string(&clean).expect("read"), TIDY);
    let again = run(&["fmt", "--check", s(dir.path())], "");
    assert_eq!(again.code, 0, "stdout: {}", again.stdout);
    assert_eq!(again.stdout, "");
    let second = run(&["fmt", "--write", s(dir.path())], "");
    assert_eq!(second.code, 0);
    assert_eq!(second.stdout, "");
}

#[test]
fn directory_walk_skips_hidden_and_build_directories() {
    let dir = TempDir::new("walk");
    let hidden = dir.file(".hidden/a.cnt", MESSY);
    let target = dir.file("target/a.cnt", MESSY);
    let modules = dir.file("node_modules/a.cnt", MESSY);
    let nested = dir.file("sub/deep/b.cnt", MESSY);
    let ignored = dir.file("notes.txt", MESSY);
    let r = run(&["fmt", "--check", s(dir.path())], "");
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines, vec![format!("{}: needs formatting", s(&nested))], "stdout: {}", r.stdout);
    let w = run(&["fmt", "--write", s(dir.path())], "");
    assert_eq!(w.code, 0, "stderr: {}", w.stderr);
    assert_eq!(fs::read_to_string(&nested).expect("read"), TIDY);
    assert_eq!(fs::read_to_string(&hidden).expect("read"), MESSY);
    assert_eq!(fs::read_to_string(&target).expect("read"), MESSY);
    assert_eq!(fs::read_to_string(&modules).expect("read"), MESSY);
    assert_eq!(fs::read_to_string(&ignored).expect("read"), MESSY);
}

#[test]
fn multiline_strings_raw_strings_and_block_comments_are_untouched() {
    let input = "fn main() {\nlet s = \"line one\n      line two\n  line three\"\nlet r = r#\"\n   raw\n\"#\n/* block\n   comment\n*/\nlet x = 1\n  x\n}\n";
    let expected = "fn main() {\n    let s = \"line one\n      line two\n  line three\"\n    let r = r#\"\n   raw\n\"#\n    /* block\n   comment\n*/\n    let x = 1\n    x\n}\n";
    let r = run(&["fmt", "-"], input);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, expected);
    let again = run(&["fmt", "-"], &r.stdout);
    assert_eq!(again.stdout, r.stdout);
}

#[test]
fn fmt_ignore_keeps_the_item_verbatim() {
    let input = "@fmt(ignore)\nfn raw() {\n  let x=1\n     x\n}\n\nfn tidy() {\nlet y=2\ny\n}\n";
    let expected = "@fmt(ignore)\nfn raw() {\n  let x=1\n     x\n}\n\nfn tidy() {\n    let y=2\n    y\n}\n";
    let r = run(&["fmt", "-"], input);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, expected);
}

#[test]
fn lexical_errors_leave_the_file_unchanged() {
    let dir = TempDir::new("lexerr");
    let broken = "fn main() {\n    let s = \"unterminated\n}\n";
    let file = dir.file("broken.cnt", broken);
    let r = run(&["fmt", "--write", s(&file)], "");
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("was left unchanged: it has lexical errors"),
        "stderr: {}",
        r.stderr
    );
    assert_eq!(fs::read_to_string(&file).expect("read"), broken);
    let check = run(&["fmt", "--check", s(&file)], "");
    assert_eq!(check.code, 1);
    assert!(check.stdout.is_empty(), "stdout: {}", check.stdout);
}

#[test]
fn line_endings_trailing_space_and_blank_lines_are_normalized() {
    let input = "fn main() {\r\n    let x = 1   \r\n\r\n\r\n\r\n    x\r\n}";
    let expected = "fn main() {\n    let x = 1\n\n    x\n}\n";
    let r = run(&["fmt", "-"], input);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, expected);
    assert!(!r.stdout.contains('\r'));
}

#[test]
fn nested_blocks_dedent_closing_delimiters() {
    let input = "fn main() {\n    let x = 1\n\n\n    if x > 0 {\nfoo()\n    } else {\nbar()\n    }\n    let v = [\n1,\n2,\n]\n}\n";
    let expected = "fn main() {\n    let x = 1\n\n    if x > 0 {\n        foo()\n    } else {\n        bar()\n    }\n    let v = [\n        1,\n        2,\n    ]\n}\n";
    let r = run(&["fmt", "-"], input);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, expected);
    let again = run(&["fmt", "-"], &r.stdout);
    assert_eq!(again.stdout, r.stdout);
}

#[test]
fn double_dash_ends_option_parsing() {
    let dir = TempDir::new("dash");
    dir.file("-dash.cnt", MESSY);
    let r = run_in(Some(dir.path()), &["fmt", "--check", "--", "-dash.cnt"], "");
    assert_eq!(r.code, 1, "stderr: {}", r.stderr);
    assert_eq!(r.stdout, "-dash.cnt: needs formatting\n");
    let plain = run_in(Some(dir.path()), &["fmt", "--", "-dash.cnt"], "");
    assert_eq!(plain.code, 0, "stderr: {}", plain.stderr);
    assert_eq!(plain.stdout, TIDY);
}

#[test]
fn usage_errors_exit_with_code_two() {
    let dir = TempDir::new("usage");
    let a = dir.file("a.cnt", MESSY);
    let b = dir.file("b.cnt", MESSY);
    let missing = dir.path().join("missing.cnt");
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["fmt"], "needs a file path"),
        (vec!["fmt", "--check", "--write", s(&a)], "cannot be used together"),
        (vec!["fmt", "--write", "-"], "standard input"),
        (vec!["fmt", "--bogus", s(&a)], "unknown option"),
        (vec!["fmt", s(&a), s(&b)], "needs a single file"),
        (vec!["fmt", "--check", s(&missing)], "cannot read"),
    ];
    for (args, needle) in cases {
        let r = run(&args, "");
        assert_eq!(r.code, 2, "args {:?} stdout: {} stderr: {}", args, r.stdout, r.stderr);
        assert!(r.stdout.is_empty(), "args {:?} stdout: {}", args, r.stdout);
        assert!(r.stderr.contains(needle), "args {:?} stderr: {}", args, r.stderr);
    }
}

#[test]
fn help_exits_zero_and_documents_the_style() {
    let r = run(&["fmt", "--help"], "");
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "");
    for needle in ["USAGE", "STYLE", "@fmt(ignore)", "--check", "--write"] {
        assert!(r.stdout.contains(needle), "help is missing `{}`:\n{}", needle, r.stdout);
    }
}

fn collect_cnt(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .expect("cannot read dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if p.is_dir() {
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            collect_cnt(&p, out);
        } else if name.ends_with(".cnt") {
            out.push(p);
        }
    }
}

#[test]
fn repository_sources_format_idempotently_and_keep_their_diagnostics() {
    let root = repo_root();
    let mut files = Vec::new();
    for top in ["examples", "packages"] {
        let dir = root.join(top);
        if dir.is_dir() {
            collect_cnt(&dir, &mut files);
        }
    }
    assert!(files.len() >= 40, "expected many .cnt files, found {}", files.len());

    let dir = TempDir::new("sweep");
    let copy = dir.path().join("copy");
    let mut pairs: Vec<(PathBuf, PathBuf)> = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&root).expect("relative path");
        let target = copy.join(rel);
        fs::create_dir_all(target.parent().expect("parent")).expect("cannot create dir");
        fs::copy(f, &target).expect("cannot copy file");
        pairs.push((f.clone(), target));
    }

    let write = run(&["fmt", "--write", s(&copy)], "");
    assert_eq!(write.code, 0, "fmt --write failed:\n{}", write.stderr);
    let check = run(&["fmt", "--check", s(&copy)], "");
    assert_eq!(check.code, 0, "formatting is not idempotent:\n{}", check.stdout);

    let mut changed = 0usize;
    for (original, formatted) in &pairs {
        if fs::read(original).expect("read") != fs::read(formatted).expect("read") {
            changed += 1;
        }
        let before = run(&["check", s(original)], "");
        let after = run(&["check", s(formatted)], "");
        let errors_before: Vec<&str> = before.stderr.lines().filter(|l| l.starts_with("error[")).collect();
        let errors_after: Vec<&str> = after.stderr.lines().filter(|l| l.starts_with("error[")).collect();
        let parse_before = errors_before.iter().filter(|l| l.starts_with("error[E00")).count();
        let parse_after = errors_after.iter().filter(|l| l.starts_with("error[E00")).count();
        assert_eq!(
            parse_before, parse_after,
            "formatting changed parse errors of {}",
            original.display()
        );
        assert_eq!(
            errors_before.len(),
            errors_after.len(),
            "formatting changed diagnostics of {}\nbefore: {:?}\nafter: {:?}",
            original.display(),
            errors_before,
            errors_after
        );
        assert_eq!(
            before.code,
            after.code,
            "formatting changed `cantle check` exit code of {}",
            original.display()
        );
    }
    // The repository sources are already close to the style, so only a
    // minority of hand-indented files may differ; formatting never changes
    // the diagnostics of any of them (checked above).
    assert!(
        changed * 4 < files.len(),
        "{} of {} repository files changed under `cantle fmt --write`",
        changed,
        files.len()
    );
}
