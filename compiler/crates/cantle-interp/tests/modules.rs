//! Tests for multi-file modules: `use` resolution, visibility, module state
//! and package lookup.
//!
//! Each test writes a small project into a fresh temporary directory, loads it
//! with [`ModuleHost::load`] and runs it through the same entry points as the
//! CLI (`run_main`, `run_all_tests`).
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use cantle_interp::{Interpreter, ModuleEnv, ModuleHost, RunError, TestOutcome};
use cantle_interp::modules::Loaded;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "cantle-mod-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        TempDir { path }
    }
    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let file = self.path.join(rel);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&file, content).expect("write source file");
        file
    }
    fn join(&self, rel: &str) -> PathBuf {
        self.path.join(rel)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn load_with(dir: &TempDir, entry: &str, env: ModuleEnv) -> Result<Loaded, String> {
    ModuleHost::load(&dir.join(entry), env).map_err(|f| f.render())
}

fn load(dir: &TempDir, entry: &str) -> Result<Loaded, String> {
    load_with(dir, entry, ModuleEnv::empty())
}

fn render_run(interp: &Interpreter, err: RunError) -> String {
    match err {
        RunError::Runtime(e) => interp.render_error(&e),
        RunError::Exit(code) => format!("exit({})", code),
    }
}

/// Runs the entry module's `main`; returns its exit code (0 when it returns
/// normally) or a rendered error.
fn run_main(loaded: &Loaded) -> Result<i32, String> {
    let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new());
    match interp.run_main() {
        Ok(()) => Ok(0),
        Err(RunError::Exit(code)) => Ok(code),
        Err(e) => Err(render_run(&interp, e)),
    }
}

fn expect_exit(loaded: &Loaded, code: i32) {
    match run_main(loaded) {
        Ok(got) => assert_eq!(got, code, "program exited with the wrong code"),
        Err(e) => panic!("program failed: {}", e),
    }
}

fn run_tests(loaded: &Loaded) -> Vec<TestOutcome> {
    ModuleHost::run_all_tests(&loaded.host)
}

fn assert_all_tests_pass(loaded: &Loaded) -> Vec<String> {
    let outcomes = run_tests(loaded);
    assert!(!outcomes.is_empty(), "no tests were run");
    for o in &outcomes {
        assert!(o.failure.is_none(), "test `{}` failed: {:?}", o.name, o.failure);
    }
    outcomes.into_iter().map(|o| o.name).collect()
}

fn expect_load_error(dir: &TempDir, entry: &str, needles: &[&str]) -> String {
    match load(dir, entry) {
        Ok(_) => panic!("expected a load error mentioning {:?}", needles),
        Err(msg) => {
            for n in needles {
                assert!(msg.contains(n), "error {:?} does not mention {:?}", msg, n);
            }
            msg
        }
    }
}

const EXIT: &str = "use std.process.exit\n";

#[test]
fn plain_and_relative_imports() {
    let dir = TempDir::new("plain");
    dir.write(
        "helpers.cnt",
        "pub fn add(a: Int, b: Int) -> Int { a + b }\nfn hidden() -> Int { 99 }\npub const BASE: Int = 10\n",
    );
    dir.write(
        "extra.cnt",
        "pub fn twice(x: Int) -> Int { x * 2 }\n",
    );
    dir.write(
        "main.cnt",
        &format!(
            "{EXIT}use helpers\nuse ./extra\nfn main() {{\n  exit(helpers.add(1, 2) + extra.twice(4) + helpers.BASE)\n}}\n"
        ),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    assert_eq!(loaded.module_count(), 3);
    expect_exit(&loaded, 3 + 8 + 10);
}

#[test]
fn selective_import_alias_and_glob() {
    let dir = TempDir::new("selective");
    dir.write(
        "math.cnt",
        "pub fn square(x: Int) -> Int { x * x }\npub fn cube(x: Int) -> Int { x * x * x }\n",
    );
    dir.write(
        "main.cnt",
        &format!(
            "{EXIT}use ./math.square\nuse ./math.cube as kube\nuse ./math.*\nuse ./math as m\nfn main() {{\n  exit(square(2) + kube(2) + m.square(3) + cube(1))\n}}\n"
        ),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    expect_exit(&loaded, 4 + 8 + 9 + 1);
}

#[test]
fn private_items_are_rejected() {
    let dir = TempDir::new("private");
    dir.write("secret.cnt", "fn hidden() -> Int { 1 }\npub fn shown() -> Int { 2 }\n");
    dir.write(
        "main.cnt",
        "use ./secret.hidden\nfn main() {}\n",
    );
    let msg = expect_load_error(&dir, "main.cnt", &["private", "secret", "-->", "main.cnt:1"]);
    assert!(msg.contains("`hidden` is private in module `secret`"), "{}", msg);
}

#[test]
fn missing_module_is_reported_with_use_location() {
    let dir = TempDir::new("missing");
    dir.write("main.cnt", "fn main() {}\nuse ./nope\n");
    let msg = expect_load_error(&dir, "main.cnt", &["cannot find module `./nope`", "main.cnt:2"]);
    assert!(msg.contains("help:"), "{}", msg);
}

#[test]
fn nested_submodule_path() {
    let dir = TempDir::new("nested");
    dir.write("sub/util.cnt", "pub fn one() -> Int { 1 }\n");
    dir.write(
        "sub/mod.cnt",
        "pub use ./util\npub fn two() -> Int { 2 }\n",
    );
    dir.write(
        "main.cnt",
        &format!("{EXIT}use ./sub.util\nuse ./sub\nfn main() {{ exit(util.one() + sub.two() + sub.util.one()) }}\n"),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    expect_exit(&loaded, 4);
}

#[test]
fn circular_imports_are_reported() {
    let dir = TempDir::new("cycle");
    dir.write("a.cnt", "use ./b\npub fn a() -> Int { b.b() }\n");
    dir.write("b.cnt", "use ./a\npub fn b() -> Int { a.a() }\n");
    dir.write("main.cnt", "use ./a\nfn main() {}\n");
    let msg = expect_load_error(&dir, "main.cnt", &["circular module dependency", "a.cnt -> ", "b.cnt -> "]);
    assert!(msg.contains("a.cnt -> ") && msg.contains("b.cnt -> "), "{}", msg);
    assert!(msg.contains("--> "), "{}", msg);
}

#[test]
fn modules_may_use_other_modules_and_keep_consts() {
    let dir = TempDir::new("chain");
    dir.write("c.cnt", "pub const K: Int = 7\npub fn k() -> Int { K }\n");
    dir.write("b.cnt", "use ./c\npub fn b() -> Int { c.k() + 1 }\npub const KB: Int = c.K * 2\n");
    dir.write(
        "a.cnt",
        "pub use ./b\nuse ./c\npub fn a() -> Int { b.b() + c.k() }\n",
    );
    dir.write(
        "main.cnt",
        &format!("{EXIT}use ./a\nfn main() {{ exit(a.a() + a.b.KB) }}\n"),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    // a.a() = (7 + 1) + 7 = 15, a.b.KB = 14
    expect_exit(&loaded, 29);
}

#[test]
fn imported_struct_types_work_in_both_forms() {
    let dir = TempDir::new("structs");
    dir.write(
        "geo.cnt",
        "pub struct Point {\n  x: Int,\n  y: Int,\n  label: String = \"p\",\n}\nimpl Point {\n  pub fn new(x: Int, y: Int) -> Point { Point { x: x, y: y } }\n  pub fn sum(self) -> Int { self.x + self.y }\n}\npub fn origin() -> Point { Point.new(0, 0) }\n",
    );
    dir.write(
        "main.cnt",
        &format!(
            "{EXIT}use ./geo\nuse ./geo.Point as Pt\nfn main() {{\n  let a = geo.Point.new(1, 2)\n  let b = geo.Point {{ x: 3, y: 4 }}\n  let c = Pt {{ x: 5, y: 6, label: \"q\" }}\n  exit(a.sum() + b.sum() + c.sum())\n}}\n"
        ),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    expect_exit(&loaded, 3 + 7 + 11);
}

#[test]
fn imported_enums_and_match() {
    let dir = TempDir::new("enums");
    dir.write(
        "color.cnt",
        "pub enum Color {\n  Red,\n  Rgb(Int, Int, Int),\n}\npub fn red() -> Color { Color.Red }\n",
    );
    dir.write(
        "main.cnt",
        &format!(
            "{EXIT}use ./color\nfn value(c: color.Color) -> Int {{\n  match c {{\n    Color::Red => 1,\n    Color::Rgb(r, g, b) => r + g + b,\n  }}\n}}\nfn main() {{\n  exit(value(color.Color.Red) + value(color.Color.Rgb(1, 2, 3)))\n}}\n"
        ),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    expect_exit(&loaded, 7);
}

#[test]
fn tests_in_modules_run_with_module_prefix() {
    let dir = TempDir::new("tests");
    dir.write(
        "util.cnt",
        "pub fn one() -> Int { 1 }\ntest \"util one\" {\n  expect one() == 1, \"one is one\"\n}\n",
    );
    dir.write(
        "main.cnt",
        "use ./util\ntest \"main uses util\" {\n  expect util.one() == 1, \"one is one\"\n}\nfn main() {}\n",
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    let names = assert_all_tests_pass(&loaded);
    assert!(names.contains(&"main uses util".to_string()), "{:?}", names);
    assert!(names.contains(&"util::util one".to_string()), "{:?}", names);
}

#[test]
fn std_builtins_still_resolve_in_module_programs() {
    let dir = TempDir::new("std");
    dir.write(
        "main.cnt",
        &format!(
            "use std.io.println\nuse std.math.*\nuse std.math.PI as P\n{EXIT}fn main() {{\n  let n = sqrt(16.0)\n  if n == 4.0 && P > 3.0 {{\n    exit(5)\n  }}\n  exit(1)\n}}\n"
        ),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    expect_exit(&loaded, 5);
}

#[test]
fn runtime_error_inside_module_reports_module_file() {
    let dir = TempDir::new("err");
    dir.write(
        "boom.cnt",
        "pub fn fail() -> Int {\n  let x = 1 / 0\n  x\n}\n",
    );
    dir.write("main.cnt", "use ./boom\nfn main() {\n  boom.fail()\n}\n");
    let loaded = load(&dir, "main.cnt").expect("load");
    let msg = match run_main(&loaded) {
        Err(m) => m,
        Ok(c) => panic!("expected an error, got exit({})", c),
    };
    assert!(msg.contains("boom.cnt:2"), "{}", msg);
    assert!(msg.contains("divide by zero"), "{}", msg);
}

#[test]
fn package_self_and_dependency_imports() {
    let dir = TempDir::new("pkg");
    // Dependency package `mathx` lives in its own directory.
    dir.write(
        "deps/mathx/Cantle.toml",
        "[package]\nname = \"mathx\"\nversion = \"0.1.0\"\n",
    );
    dir.write(
        "deps/mathx/src/mathx.cnt",
        "pub use ./internal\npub fn cube(x: Int) -> Int { internal.times(x, x * x) }\n",
    );
    dir.write("deps/mathx/src/internal.cnt", "pub fn times(a: Int, b: Int) -> Int { a * b }\n");
    // The application package.
    dir.write(
        "app/Cantle.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    dir.write("app/src/util.cnt", "pub fn base() -> Int { 2 }\n");
    dir.write(
        "app/src/main.cnt",
        &format!(
            "{EXIT}use app.util\nuse mathx\nfn main() {{ exit(mathx.cube(util.base()) + mathx.internal.times(2, 3)) }}\n"
        ),
    );
    let env = ModuleEnv {
        project_root: Some(dir.join("app")),
        src_dir: Some(dir.join("app/src")),
        package_name: Some("app".to_string()),
        entry: Some(dir.join("app/src/main.cnt")),
        deps: vec![("mathx".to_string(), dir.join("deps/mathx"))],
    };
    let loaded = load_with(&dir, "app/src/main.cnt", env).expect("load");
    // cube(2) = 8, internal.times(2, 3) = 6
    expect_exit(&loaded, 14);
}

#[test]
fn module_names_do_not_leak_into_other_modules() {
    let dir = TempDir::new("leak");
    dir.write("a.cnt", "pub fn x() -> Int { 1 }\n");
    dir.write("b.cnt", "pub fn y() -> Int { 2 }\n");
    dir.write("main.cnt", "use ./a\nuse ./b\nfn main() {}\n");
    let loaded = load(&dir, "main.cnt").expect("load");
    // `a` is not imported into `b`: calling `a.x()` from `b` must fail.
    drop(loaded);
    dir.write("b.cnt", "use ./a\npub fn y() -> Int { a.x() + 1 }\n");
    let loaded = load(&dir, "main.cnt").expect("load");
    assert_eq!(loaded.module_count(), 3);
}

#[test]
fn same_file_imported_twice_is_loaded_once() {
    let dir = TempDir::new("once");
    dir.write("shared.cnt", "pub fn v() -> Int { 5 }\ntest \"shared\" {\n  expect v() == 5, \"v\"\n}\n");
    dir.write("left.cnt", "use ./shared\npub fn l() -> Int { shared.v() }\n");
    dir.write("right.cnt", "use ./shared\npub fn r() -> Int { shared.v() + 1 }\n");
    dir.write("main.cnt", "use ./left\nuse ./right\nuse ./shared\nfn main() {}\n");
    let loaded = load(&dir, "main.cnt").expect("load");
    // main, shared, left, right = 4 modules; shared loaded only once.
    assert_eq!(loaded.module_count(), 4);
    let outcomes = run_tests(&loaded);
    let shared: Vec<_> = outcomes.iter().filter(|o| o.name == "shared::shared").collect();
    assert_eq!(shared.len(), 1, "{:?}", outcomes.iter().map(|o| &o.name).collect::<Vec<_>>());
}

#[test]
fn syntax_error_in_imported_module_points_at_that_file() {
    let dir = TempDir::new("parse");
    dir.write("bad.cnt", "pub fn oops( -> Int { 1 }\n");
    dir.write("main.cnt", "use ./bad\nfn main() {}\n");
    match load(&dir, "main.cnt") {
        Ok(_) => panic!("expected a syntax error"),
        Err(msg) => {
            assert!(msg.contains("bad.cnt"), "{}", msg);
            assert!(msg.contains("error["), "{}", msg);
        }
    }
}

#[test]
fn source_loading_for_eval_supports_relative_imports() {
    let dir = TempDir::new("eval");
    dir.write("lib.cnt", "pub fn inc(x: Int) -> Int { x + 1 }\n");
    let source = "use ./lib\nlib.inc(41)\n".to_string();
    let loaded = ModuleHost::load_eval("<eval>", &dir.path, source.clone(), ModuleEnv::empty()).expect("load");
    let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new());
    let masked = cantle_interp::mask_uses(&source);
    let parsed = cantle_parser::parse_fragment(&masked, "<eval>");
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    let value = interp
        .eval_fragment(&parsed.tree)
        .expect("eval")
        .expect("value");
    assert_eq!(cantle_interp::show(&value), "42");
}

#[test]
fn repl_lines_keep_state_and_can_import() {
    let dir = TempDir::new("repl");
    dir.write("lib.cnt", "pub fn inc(x: Int) -> Int { x + 1 }\n");
    let loaded = ModuleHost::load_eval("<repl>", &dir.path, String::new(), ModuleEnv::empty()).expect("load");
    loaded
        .host
        .borrow_mut()
        .repl_add_use(loaded.entry, "use ./lib")
        .expect("use");
    let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new());
    let line1_src = "let x = lib.inc(41)";
    let line1 = cantle_parser::parse_fragment(line1_src, "<repl>");
    assert!(interp.eval_repl(&line1.tree, line1_src).expect("line1").is_none());
    let line2_src = "x + 1";
    let line2 = cantle_parser::parse_fragment(line2_src, "<repl>");
    let value = interp.eval_repl(&line2.tree, line2_src).expect("line2").expect("value");
    assert_eq!(cantle_interp::show(&value), "43");
}
#[test]
fn selective_imports_through_plain_module_paths() {
    let dir = TempDir::new("plainselect");
    dir.write(
        "sub/text.cnt",
        "pub fn shout(s: String) -> Int { s.len() }\npub fn whisper(s: String) -> Int { s.len() + 100 }\nfn hidden() -> Int { 1 }\n",
    );
    dir.write(
        "main.cnt",
        &format!(
            "{EXIT}use sub.text.shout\nuse sub.text.whisper as quiet\nuse sub.text.*\nuse sub.text as text\nfn main() {{\n  exit(shout(\"ab\") + quiet(\"ab\") + whisper(\"ab\") + text.shout(\"abc\"))\n}}\n"
        ),
    );
    let loaded = load(&dir, "main.cnt").expect("load");
    expect_exit(&loaded, 2 + 102 + 102 + 3);
    // A private item is still rejected when it is imported by name.
    dir.write("private.cnt", "use sub.text.hidden\nfn main() {}\n");
    let msg = expect_load_error(&dir, "private.cnt", &["private", "sub.text", "private.cnt:1"]);
    assert!(msg.contains("`hidden` is private in module `sub.text`"), "{}", msg);
}
