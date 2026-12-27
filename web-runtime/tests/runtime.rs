//! Native tests for the web runtime: the source bundle, starting a program,
//! event dispatch, wall-clock budgets and diagnostics.
//!
//! The browser side (DOM operations, timers, fetch, storage) is exercised in
//! headless Chromium by `examples/web/verify/verify.mjs`; here the program
//! runs in-process with the interpreter, so `start` and `dispatch` are tested
//! exactly as the page calls them.

use std::time::Instant;

use cantle_interp::value::show;
use cantle_interp::web::{dispatch as dispatch_raw, handler_count, register_function_handler};
use cantle_web_runtime::{start, start_with_budget, Bundle, Session};

/// A bundle with a single module at `/work/main.cnt`.
fn single(source: &str) -> Bundle {
    Bundle {
        cwd: "/work".to_string(),
        entry: "/work/main.cnt".to_string(),
        files: vec![("/work/main.cnt".to_string(), source.to_string())],
        ..Bundle::default()
    }
}

/// Calls the top-level function `name` as if it were a click handler and
/// returns the `show` form of its result. Used to read back what a program
/// computed after `main` returned.
fn call_fn(session: &mut Session, name: &str) -> String {
    let id = register_function_handler(session.interpreter(), name)
        .unwrap_or_else(|| panic!("no function named {}", name));
    let value = dispatch_raw(session.interpreter(), id, "click", 0, "", "")
        .unwrap_or_else(|_| panic!("calling {} failed", name));
    show(&value)
}

fn expect_err(bundle: &Bundle) -> String {
    match start(&bundle.encode()) {
        Ok(_) => panic!("expected the program to fail"),
        Err(message) => message,
    }
}

// ---------------------------------------------------------------------------
// Bundle format
// ---------------------------------------------------------------------------

#[test]
fn bundle_roundtrips_every_field() {
    let bundle = Bundle {
        cwd: "/home/u/app".to_string(),
        entry: "/home/u/app/src/main.cnt".to_string(),
        project_root: Some("/home/u/app".to_string()),
        src_dir: Some("/home/u/app/src".to_string()),
        package_name: Some("app".to_string()),
        package_entry: Some("/home/u/app/src/main.cnt".to_string()),
        deps: vec![("mathx".to_string(), "/home/u/app/vendor/mathx".to_string())],
        files: vec![
            (
                "/home/u/app/src/main.cnt".to_string(),
                "use util.text\n\nfn main() {\n    println(text.shout(\"hi\"))\n}\n"
                    .to_string(),
            ),
            (
                "/home/u/app/src/util/text.cnt".to_string(),
                "pub fn shout(s: String) -> String {\n    s.to_uppercase()\n}\n".to_string(),
            ),
        ],
    };
    let bytes = bundle.encode();
    assert_eq!(&bytes[..4], b"CWEB", "magic");
    let parsed = Bundle::parse(&bytes).expect("bundle parses");
    assert_eq!(parsed, bundle, "every field survives a round trip");
    assert_eq!(parsed.encode(), bytes, "re-encoding is byte-identical");
}

#[test]
fn bundle_keeps_optional_fields_empty() {
    let bundle = single("fn main() {}\n");
    let parsed = Bundle::parse(&bundle.encode()).expect("bundle parses");
    assert_eq!(parsed.project_root, None);
    assert_eq!(parsed.src_dir, None);
    assert_eq!(parsed.package_name, None);
    assert_eq!(parsed.package_entry, None);
    assert!(parsed.deps.is_empty());
    assert_eq!(parsed.files.len(), 1);
}

#[test]
fn bundle_rejects_bad_input() {
    let bytes = single("fn main() {}\n").encode();

    let err = Bundle::parse(b"nope").expect_err("bad magic");
    assert!(err.contains("bad magic"), "{}", err);

    let err = Bundle::parse(&bytes[..bytes.len() - 4]).expect_err("truncated");
    assert!(err.contains("truncated"), "{}", err);

    let mut trailing = bytes.clone();
    trailing.push(0);
    let err = Bundle::parse(&trailing).expect_err("trailing bytes");
    assert!(err.contains("trailing bytes"), "{}", err);

    let mut version = bytes.clone();
    version[4..8].copy_from_slice(&9u32.to_le_bytes());
    let err = Bundle::parse(&version).expect_err("bad version");
    assert!(err.contains("unsupported web bundle version 9"), "{}", err);
}

// ---------------------------------------------------------------------------
// Starting a program
// ---------------------------------------------------------------------------

#[test]
fn start_runs_main() {
    let bundle = single(
        "fn total() -> Int {\n    let xs = [1, 2, 3]\n    xs[0] + xs[2]\n}\n\nfn on_click(e: Any) -> Int {\n    total()\n}\n\nfn main() {\n    let t = total()\n}\n",
    );
    let mut session = start(&bundle.encode()).expect("program starts");
    assert_eq!(call_fn(&mut session, "on_click"), "4");
}

#[test]
fn start_requires_main() {
    let err = expect_err(&single("fn helper() -> Int {\n    1\n}\n"));
    assert!(err.contains("no `main` function found"), "{}", err);
}

#[test]
fn start_reports_syntax_errors_with_location() {
    let err = expect_err(&single("fn main() {\n    let x = 1 +\n}\n"));
    assert!(err.contains("error[E"), "diagnostic code: {}", err);
    assert!(err.contains("main.cnt:"), "file and line: {}", err);
    assert!(err.contains("^"), "caret line: {}", err);
}

#[test]
fn start_reports_runtime_errors_with_location() {
    let err = expect_err(&single("fn main() {\n    let y = nope()\n}\n"));
    assert!(err.contains("undefined function `nope`"), "{}", err);
    assert!(err.contains("main.cnt:2:"), "the line of the call: {}", err);
    assert!(err.contains("let y = nope()"), "the source line: {}", err);
}

#[test]
fn start_reports_the_web_only_error_on_native() {
    let err = expect_err(&single(
        "use std.dom.*\n\nfn main() {\n    let b = body()\n}\n",
    ));
    assert!(err.contains("only available in web builds"), "{}", err);
    assert!(err.contains("cantle build --target web"), "{}", err);
}

#[test]
fn start_enforces_the_main_budget() {
    let bundle = single("fn main() {\n    while true {\n        let x = 1\n    }\n}\n");
    let started = Instant::now();
    let err = match start_with_budget(&bundle.encode(), 120.0) {
        Ok(_) => panic!("a runaway main must be stopped"),
        Err(message) => message,
    };
    assert!(
        err.contains("execution time limit exceeded"),
        "budget message: {}",
        err
    );
    assert!(
        started.elapsed().as_millis() < 3000,
        "the budget stops the loop promptly (took {:?})",
        started.elapsed()
    );
}

#[test]
fn start_again_resets_handlers_and_modules() {
    let first = single("fn on_click(e: Any) -> String {\n    e.kind\n}\n\nfn main() {\n}\n");
    let mut session = start(&first.encode()).expect("first program");
    assert!(register_function_handler(session.interpreter(), "on_click").is_some());
    assert_eq!(handler_count(), 1);

    let second = single("fn other(e: Any) -> Int {\n    1\n}\n\nfn main() {\n}\n");
    let mut session = start(&second.encode()).expect("second program");
    assert_eq!(handler_count(), 0, "handlers of the previous program are dropped");
    assert_eq!(call_fn(&mut session, "other"), "1");
}

// ---------------------------------------------------------------------------
// Event dispatch
// ---------------------------------------------------------------------------

#[test]
fn dispatch_passes_the_event_fields() {
    let bundle = single(
        "fn describe(e: Any) -> String {\n    \"{e.kind}|{e.key}|{e.value}|{e.target}\"\n}\n\nfn main() {\n}\n",
    );
    let mut session = start(&bundle.encode()).expect("program starts");
    let id = register_function_handler(session.interpreter(), "describe").expect("handler found");
    let value = dispatch_raw(session.interpreter(), id, "input", 7, "Enter", "abc")
        .expect("handler runs");
    assert_eq!(show(&value), "input|Enter|abc|7");
}

#[test]
fn dispatch_calls_zero_argument_handlers_without_an_event() {
    let bundle = single("fn ping() -> Int {\n    42\n}\n\nfn main() {\n}\n");
    let mut session = start(&bundle.encode()).expect("program starts");
    let id = register_function_handler(session.interpreter(), "ping").expect("handler found");
    let value = dispatch_raw(session.interpreter(), id, "timer", 0, "", "").expect("handler runs");
    assert_eq!(show(&value), "42");
}

#[test]
fn dispatch_reports_unknown_handler_ids() {
    let bundle = single("fn main() {\n}\n");
    let mut session = start(&bundle.encode()).expect("program starts");
    let err = session
        .dispatch(99, "click", 0, "", "")
        .expect_err("unknown handler");
    assert!(err.contains("unknown event handler id 99"), "{}", err);
}

#[test]
fn dispatch_renders_handler_errors_with_location() {
    let bundle = single("fn bad(e: Any) {\n    missing_thing()\n}\n\nfn main() {\n}\n");
    let mut session = start(&bundle.encode()).expect("program starts");
    let id = register_function_handler(session.interpreter(), "bad").expect("handler found");
    let err = session
        .dispatch(id, "click", 0, "", "")
        .expect_err("the handler fails");
    assert!(err.contains("undefined function `missing_thing`"), "{}", err);
    assert!(err.contains("main.cnt:2:"), "the failing line: {}", err);
}

#[test]
fn dispatch_enforces_the_handler_budget() {
    let bundle = single(
        "fn spin(e: Any) {\n    while true {\n        let x = 1\n    }\n}\n\nfn main() {\n}\n",
    );
    let mut session = start(&bundle.encode()).expect("program starts");
    let id = register_function_handler(session.interpreter(), "spin").expect("handler found");
    let started = Instant::now();
    let err = session
        .dispatch_with_budget(id, "click", 0, "", "", 120.0)
        .expect_err("a runaway handler must be stopped");
    assert!(
        err.contains("execution time limit exceeded"),
        "budget message: {}",
        err
    );
    assert!(started.elapsed().as_millis() < 3000, "stops promptly");

    // A fresh session is unaffected by the budget error of the previous one.
    let ok_bundle = single("fn ping() -> Int {\n    1\n}\n\nfn main() {\n}\n");
    let mut ok_session = start(&ok_bundle.encode()).expect("program starts");
    let id = register_function_handler(ok_session.interpreter(), "ping").expect("handler found");
    assert!(ok_session.dispatch(id, "click", 0, "", "").is_ok());
}

// ---------------------------------------------------------------------------
// Modules and packages through the virtual file system
// ---------------------------------------------------------------------------

#[test]
fn project_modules_and_path_dependencies_load_from_the_bundle() {
    let bundle = Bundle {
        cwd: "/work".to_string(),
        entry: "/work/app/src/main.cnt".to_string(),
        project_root: Some("/work/app".to_string()),
        src_dir: Some("/work/app/src".to_string()),
        package_name: Some("app".to_string()),
        package_entry: Some("/work/app/src/main.cnt".to_string()),
        deps: vec![("mathx".to_string(), "/work/app/vendor/mathx".to_string())],
        files: vec![
            (
                "/work/app/src/main.cnt".to_string(),
                "use greeter\nuse mathx\n\nfn greet_ada(e: Any) -> String {\n    greeter.greet(\"ada\")\n}\n\nfn triple_five(e: Any) -> Int {\n    mathx.triple(5)\n}\n\nfn main() {\n    let a = greeter.greet(\"ada\")\n    let b = mathx.triple(5)\n}\n"
                    .to_string(),
            ),
            (
                "/work/app/src/greeter.cnt".to_string(),
                "use util.text\n\npub fn greet(name: String) -> String {\n    text.shout(name)\n}\n"
                    .to_string(),
            ),
            (
                "/work/app/src/util/text.cnt".to_string(),
                "pub fn shout(name: String) -> String {\n    \"HELLO, {name.to_uppercase()}!\"\n}\n"
                    .to_string(),
            ),
            (
                "/work/app/vendor/mathx/src/mathx.cnt".to_string(),
                "pub fn triple(n: Int) -> Int {\n    n * 3\n}\n".to_string(),
            ),
        ],
    };
    let mut session = start(&bundle.encode()).expect("the project runs from the bundle");
    assert_eq!(call_fn(&mut session, "greet_ada"), "HELLO, ADA!");
    assert_eq!(call_fn(&mut session, "triple_five"), "15");
}

#[test]
fn a_missing_module_names_the_importing_file() {
    let bundle = Bundle {
        cwd: "/work".to_string(),
        entry: "/work/app/src/main.cnt".to_string(),
        project_root: Some("/work/app".to_string()),
        src_dir: Some("/work/app/src".to_string()),
        package_name: Some("app".to_string()),
        package_entry: Some("/work/app/src/main.cnt".to_string()),
        deps: Vec::new(),
        files: vec![(
            "/work/app/src/main.cnt".to_string(),
            "use nosuchmodule\n\nfn main() {\n}\n".to_string(),
        )],
    };
    let err = expect_err(&bundle);
    assert!(err.contains("nosuchmodule"), "{}", err);
    assert!(err.contains("main.cnt"), "{}", err);
}

#[test]
fn a_syntax_error_in_another_module_is_reported_with_its_file() {
    let bundle = Bundle {
        cwd: "/work".to_string(),
        entry: "/work/app/src/main.cnt".to_string(),
        project_root: Some("/work/app".to_string()),
        src_dir: Some("/work/app/src".to_string()),
        package_name: Some("app".to_string()),
        package_entry: Some("/work/app/src/main.cnt".to_string()),
        deps: Vec::new(),
        files: vec![
            (
                "/work/app/src/main.cnt".to_string(),
                "use helper\n\nfn main() {\n    helper.run()\n}\n".to_string(),
            ),
            (
                "/work/app/src/helper.cnt".to_string(),
                "pub fn run() {\n    let x = 1 +\n}\n".to_string(),
            ),
        ],
    };
    let err = expect_err(&bundle);
    assert!(err.contains("error[E"), "{}", err);
    assert!(err.contains("helper.cnt:"), "the module is named: {}", err);
}
