//! End-to-end tests of the `cantle` command line tool.
//!
//! Every test runs the real binary (`CARGO_BIN_EXE_cantle`) and checks the
//! output, the diagnostic format, the JSON format and the exit codes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn example(name: &str) -> Option<PathBuf> {
    let p = repo_root().join("examples").join(name);
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("cannot run cantle")
}

fn run_with_input(args: &[&str], input: &str) -> Output {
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
        .expect("stdin")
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

/// Writes a temporary source file for a test and returns its path.
fn temp(name: &str, content: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "cantle_cli_test_{}_{}.cnt",
        std::process::id(),
        name
    ));
    std::fs::write(&path, content).expect("cannot write temporary file");
    path
}

fn path_str(p: &Path) -> &str {
    p.to_str().expect("path must be UTF-8")
}

// ------------------------------------------------------------ tiny JSON reader --

struct Json<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Json<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn string(&mut self) -> bool {
        if self.peek() != Some(b'"') {
            return false;
        }
        self.i += 1;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'"' => return true,
                b'\\' => {
                    let e = match self.peek() {
                        Some(e) => e,
                        None => return false,
                    };
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {}
                        b'u' => {
                            for _ in 0..4 {
                                match self.peek() {
                                    Some(h) if h.is_ascii_hexdigit() => self.i += 1,
                                    _ => return false,
                                }
                            }
                        }
                        _ => return false,
                    }
                }
                c if c < 0x20 => return false,
                _ => {}
            }
        }
        false
    }
    fn number(&mut self) -> bool {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == start {
            return false;
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.i += 1;
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        true
    }
    fn array(&mut self) -> bool {
        self.i += 1; // [
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return true;
        }
        loop {
            self.skip_ws();
            if !self.value() {
                return false;
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return true;
                }
                _ => return false,
            }
        }
    }
    fn object(&mut self) -> bool {
        self.i += 1; // {
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return true;
        }
        loop {
            self.skip_ws();
            if !self.string() {
                return false;
            }
            self.skip_ws();
            if self.peek() != Some(b':') {
                return false;
            }
            self.i += 1;
            self.skip_ws();
            if !self.value() {
                return false;
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return true;
                }
                _ => return false,
            }
        }
    }
    fn value(&mut self) -> bool {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string(),
            Some(b't') => {
                self.i += 4;
                true
            }
            Some(b'f') => {
                self.i += 5;
                true
            }
            Some(b'n') => {
                self.i += 4;
                true
            }
            Some(_) => self.number(),
            None => false,
        }
    }
}

/// Is the whole text one valid JSON document?
fn is_valid_json(s: &str) -> bool {
    let mut j = Json {
        b: s.as_bytes(),
        i: 0,
    };
    j.skip_ws();
    if !j.value() {
        return false;
    }
    j.skip_ws();
    j.i == j.b.len()
}

// ------------------------------------------------------------------ version/help --

#[test]
fn version_flags() {
    for flag in ["--version", "-V", "version"] {
        let o = run(&[flag]);
        assert_eq!(code(&o), 0, "{}: exit code", flag);
        let s = stdout(&o);
        assert!(
            s.starts_with("cantle 0.4.2"),
            "{}: unexpected version line: {:?}",
            flag,
            s
        );
        assert!(s.contains("Cantle language toolchain"), "{}: {:?}", flag, s);
        assert!(stderr(&o).is_empty());
    }
}

#[test]
fn help_flags() {
    for flag in ["--help", "-h", "help"] {
        let o = run(&[flag]);
        assert_eq!(code(&o), 0, "{}: exit code", flag);
        let s = stdout(&o);
        for part in [
            "USAGE",
            "COMMANDS",
            "OPTIONS",
            "EXIT CODES",
            "lex",
            "parse",
            "check",
            "run",
            "test",
            "repl",
            "new",
            "install",
            "publish",
            "--json",
            "--registry",
            "cantle check examples/merhaba.cnt",
        ] {
            assert!(s.contains(part), "{}: help text has no `{}`", flag, part);
        }
    }
}

#[test]
fn no_arguments_shows_usage_error() {
    let o = run(&[]);
    assert_eq!(code(&o), 2);
    assert!(stdout(&o).is_empty());
    assert!(stderr(&o).contains("USAGE"), "{}", stderr(&o));
}

#[test]
fn unknown_command() {
    let o = run(&["compile", "x.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(
        stderr(&o).contains("unknown command `compile`"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn unknown_option() {
    let f = temp("option", "fn main() {}\n");
    let o = run(&["check", "--bright", path_str(&f)]);
    assert_eq!(code(&o), 2);
    assert!(
        stderr(&o).contains("unknown option `--bright`"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn missing_and_extra_arguments() {
    let o = run(&["check"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("needs a file path"), "{}", stderr(&o));

    let f = temp("extra", "fn main() {}\n");
    let o = run(&["check", path_str(&f), "second.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("single file"), "{}", stderr(&o));
}

#[test]
fn missing_file() {
    let o = run(&["check", "/tmp/cantle_no_such_file_12345.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("cannot read"), "{}", stderr(&o));
}

// ---------------------------------------------------------------------- examples --

#[test]
fn example_files_are_clean() {
    for name in ["merhaba.cnt", "tur.cnt"] {
        let Some(path) = example(name) else {
            eprintln!("{} not found; skipping example test", name);
            continue;
        };
        let o = run(&["check", path_str(&path)]);
        assert_eq!(code(&o), 0, "{}: {}\n{}", name, stdout(&o), stderr(&o));
        assert!(
            stdout(&o).trim_end().ends_with(": no errors"),
            "{}: unexpected output: {:?}",
            name,
            stdout(&o)
        );
        assert!(stderr(&o).is_empty(), "{}: {}", name, stderr(&o));
    }
}

// ------------------------------------------------------------------------- check --

#[test]
fn check_clean_source() {
    let f = temp("clean", "fn main() {\n    let x = 1\n    print(\"{x}\")\n}\n");
    let o = run(&["check", path_str(&f)]);
    assert_eq!(code(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains(path_str(&f)), "{}", s);
    assert!(s.trim_end().ends_with(": no errors"), "{}", s);
    assert!(stderr(&o).is_empty());
}

#[test]
fn check_bad_source_reports_diagnostic() {
    let f = temp("semicolon", "fn main() {\n    let a = 1;\n    let b = 2\n}\n");
    let o = run(&["check", path_str(&f)]);
    assert_eq!(code(&o), 1, "{}\n{}", stdout(&o), stderr(&o));
    let e = stderr(&o);
    assert!(e.contains("error[E0012]"), "{}", e);
    assert!(e.contains("-->"), "{}", e);
    assert!(e.contains("not a statement separator"), "{}", e);
    assert!(e.contains("remove this semicolon"), "{}", e);
    assert!(stdout(&o).contains("1 error"), "{}", stdout(&o));
}

#[test]
fn check_includes_help_line() {
    let f = temp("chain", "fn f() -> Bool {\n    1 < 2 < 3\n}\n");
    let o = run(&["check", path_str(&f)]);
    assert_eq!(code(&o), 1);
    let e = stderr(&o);
    assert!(e.contains("error[E0027]"), "{}", e);
    assert!(e.contains("help:"), "{}", e);
    assert!(e.contains("a < b && b < c"), "{}", e);
}

#[test]
fn check_json_output() {
    let f = temp("cleanjson", "fn main() {\n    let x = 1\n}\n");
    let o = run(&["check", "--json", path_str(&f)]);
    assert_eq!(code(&o), 0);
    let s = stdout(&o);
    assert!(is_valid_json(&s), "invalid JSON: {}", s);
    assert!(s.contains("\"file\":"), "{}", s);
    assert!(s.contains("\"diagnostics\":[]"), "{}", s);
    assert!(s.contains("\"errors\":0"), "{}", s);
    assert!(s.contains("\"warnings\":0"), "{}", s);
}

#[test]
fn check_json_bad_source() {
    let f = temp("badjson", "fn main() {\n    let = 2\n}\n");
    let o = run(&["check", "--json", path_str(&f)]);
    assert_eq!(code(&o), 1);
    let s = stdout(&o);
    assert!(is_valid_json(&s), "invalid JSON: {}", s);
    assert!(s.contains("\"code\":\"E00"), "{}", s);
    assert!(!s.contains("\"errors\":0"), "{}", s);
    // Human-readable diagnostics go to stdout in JSON mode, not to stderr.
    assert!(stderr(&o).is_empty(), "{}", stderr(&o));
}

#[test]
fn check_reads_stdin() {
    let o = run_with_input(&["check", "--json", "-"], "fn main() {\n    let x = 1\n}\n");
    assert_eq!(code(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(is_valid_json(&s), "{}", s);
    assert!(s.contains("\"file\":\"<stdin>\""), "{}", s);
}

// ------------------------------------------------------------------------- parse --

#[test]
fn parse_tree_dump() {
    let f = temp("tree", "fn main() {\n    let x = 1\n}\n");
    let o = run(&["parse", path_str(&f)]);
    assert_eq!(code(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("(program"), "{}", s);
    assert!(s.contains("(fn_item"), "{}", s);
    assert!(s.contains("(let_stmt"), "{}", s);
    assert!(stderr(&o).is_empty());
}

#[test]
fn parse_json_output() {
    let Some(path) = example("tur.cnt") else {
        eprintln!("tur.cnt missing; test skipped");
        return;
    };
    let o = run(&["parse", "--json", path_str(&path)]);
    assert_eq!(code(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(is_valid_json(&s), "invalid JSON: {}", &s[..s.len().min(300)]);
    assert!(s.contains("\"tree\":"), "{}", &s[..s.len().min(300)]);
    assert!(
        s.contains("\"kind\":\"program\""),
        "{}",
        &s[..s.len().min(300)]
    );
    assert!(
        s.contains("\"children\":"),
        "{}",
        &s[..s.len().min(300)]
    );
    assert!(
        s.contains("\"diagnostics\":[]"),
        "{}",
        &s[..s.len().min(300)]
    );
    assert!(stderr(&o).is_empty());
}

#[test]
fn parse_json_bad_source() {
    let f = temp("badtree", "fn main() {\n    let x = (\n}\n");
    let o = run(&["parse", "--json", path_str(&f)]);
    assert_eq!(code(&o), 1);
    let s = stdout(&o);
    assert!(is_valid_json(&s), "invalid JSON: {}", &s[..s.len().min(300)]);
    assert!(
        s.contains("\"diagnostics\":[{"),
        "{}",
        &s[..s.len().min(300)]
    );
    assert!(s.contains("\"code\":\"E00"), "{}", &s[..s.len().min(300)]);
}

// --------------------------------------------------------------------------- lex --

#[test]
fn lex_lists_tokens() {
    let f = temp("lex", "fn main() {\n    let name = \"world\"\n}\n");
    let o = run(&["lex", path_str(&f)]);
    assert_eq!(code(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("fn"), "{}", s);
    assert!(s.contains("ident"), "{}", s);
    assert!(s.contains("string"), "{}", s);
    assert!(s.contains("world"), "{}", s);
    // `line:column` format: the first token is at 1:1.
    assert!(
        s.lines().next().unwrap_or("").trim_start().starts_with("1:1"),
        "{}",
        s
    );
    assert!(stderr(&o).is_empty());
}

#[test]
fn lex_json_output() {
    let f = temp("lexjson", "fn main() {}\n");
    let o = run(&["lex", "--json", path_str(&f)]);
    assert_eq!(code(&o), 0);
    let s = stdout(&o);
    assert!(is_valid_json(&s), "invalid JSON: {}", s);
    assert!(s.contains("\"tokens\":[{"), "{}", s);
    assert!(s.contains("\"kind\":\"fn\""), "{}", s);
    assert!(s.contains("\"line\":1"), "{}", s);
    assert!(s.contains("\"column\":1"), "{}", s);
}

#[test]
fn lex_reports_lexical_error() {
    let f = temp("lexerror", "fn main() {\n    let s = \"unterminated\n}\n");
    let o = run(&["lex", path_str(&f)]);
    assert_eq!(code(&o), 1, "{}\n{}", stdout(&o), stderr(&o));
    let e = stderr(&o);
    assert!(e.contains("error[E00"), "{}", e);
    assert!(e.contains("-->"), "{}", e);
}

#[test]
fn lex_reads_stdin() {
    let o = run_with_input(&["lex", "-"], "let x = 1\n");
    assert_eq!(code(&o), 0, "{}\n{}", stdout(&o), stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("let"), "{}", s);
    assert!(s.contains("int"), "{}", s);
}
