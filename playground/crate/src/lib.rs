//! Cantle playground core.
//!
//! One function, [`run_source`], runs Cantle source the way `cantle eval` does
//! and reports what happened as a plain [`Outcome`] (and as JSON through
//! [`to_json`]). The same crate is the browser playground's WebAssembly module:
//! on `wasm32-unknown-unknown` it additionally exports the small C ABI the
//! page talks to (`pg_alloc`, `pg_run`, `pg_result_ptr`, ...) and provides the
//! two host hooks the interpreter needs there — `cantle_host_write` (captured
//! `print`/`println`/`eprintln` output) and `cantle_host_now_ms` (a clock).
//!
//! # What runs
//!
//! * a *fragment* — statements and expressions, like `cantle eval`: the value
//!   of the last expression is reported in `value`;
//! * a *module* — items plus a `main` function, which is called;
//! * a *test file* — `test "name" { ... }` blocks with no `main`: every test
//!   runs and the report is written to standard output.
//!
//! # Standard library in the playground
//!
//! `std.io.print`/`println`/`eprintln`, `std.time.now_ms`/`now_ns`, pure
//! modules (`std.math`, `std.string`, `std.cell`, `std.crypto`, ...) work.
//! Anything that needs the operating system — files, sockets, HTTP servers,
//! environment variables, process control, standard input — reports a clean
//! error (or an empty result for stdin) instead of trapping.

pub mod examples;

use std::path::Path;

use cantle_diag::{Diagnostic, LineIndex};
use cantle_interp::{
    mask_uses, show, show_nested, Interpreter, LoadFailure, ModuleEnv, ModuleHost, RunError, Value,
};
use cantle_parser::{parse, parse_fragment};

/// The file name used in diagnostics.
pub const FILE: &str = "<playground>";

/// What went wrong, in a form the page can show and the editor can jump to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// `syntax`, `module`, `runtime`, `panic`, `exit`, `tests` or `no-main`.
    pub kind: &'static str,
    /// One-line message.
    pub message: String,
    /// 1-based line of the first error, when the failure has a source span.
    pub line: Option<usize>,
    /// 1-based column of the first error, when the failure has a source span.
    pub col: Option<usize>,
    /// The full multi-line diagnostic (location, source line, caret, help).
    pub rendered: String,
}

/// The result of one run.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// True when the program finished without an error.
    pub ok: bool,
    /// `fragment`, `module` or `tests`.
    pub mode: &'static str,
    /// Everything written to standard output (wasm: captured; native: empty,
    /// because the program wrote to the process's own stdout).
    pub stdout: String,
    /// Everything written to standard error (wasm: captured).
    pub stderr: String,
    /// The value of the last expression of a fragment, pretty-printed.
    pub value: Option<String>,
    /// Type name of `value` (`Int`, `String`, `List<Int>`, ...).
    pub value_type: Option<String>,
    /// The failure, when `ok` is false.
    pub error: Option<Failure>,
    /// Interpreter warnings (unused imports, unreachable code, ...).
    pub warnings: Vec<String>,
    /// Wall-clock time of the run in milliseconds.
    pub duration_ms: f64,
}

// ---------------------------------------------------------------------------
// clock and output capture
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

#[cfg(target_arch = "wasm32")]
fn now_ms() -> f64 {
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Provided by the page: `Date.now()`.
        fn cantle_host_now_ms() -> f64;
    }
    unsafe { cantle_host_now_ms() }
}

/// Writes text the playground itself produces (the test report) to standard
/// output: captured on wasm, printed on native.
fn write_out(text: &str) {
    #[cfg(target_arch = "wasm32")]
    host::push_stdout(text.as_bytes());
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write;
        let stdout = std::io::stdout();
        let mut h = stdout.lock();
        let _ = h.write_all(text.as_bytes());
        let _ = h.flush();
    }
}

/// Host side of the wasm build: `print` capture and a few exports.
#[cfg(target_arch = "wasm32")]
mod host {
    use std::cell::{Cell, RefCell};

    /// The most output a program may print before it is stopped.
    pub const OUTPUT_LIMIT: usize = 1 << 20;

    thread_local! {
        static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static ERR: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static LIMIT_HIT: Cell<bool> = const { Cell::new(false) };
    }

    pub fn reset() {
        OUT.with(|b| b.borrow_mut().clear());
        ERR.with(|b| b.borrow_mut().clear());
        LIMIT_HIT.with(|f| f.set(false));
    }

    pub fn push_stdout(bytes: &[u8]) {
        push(&OUT, bytes);
    }

    fn push(slot: &'static std::thread::LocalKey<RefCell<Vec<u8>>>, bytes: &[u8]) {
        slot.with(|b| {
            let mut b = b.borrow_mut();
            if b.len() + bytes.len() > OUTPUT_LIMIT {
                let room = OUTPUT_LIMIT.saturating_sub(b.len());
                b.extend_from_slice(&bytes[..room]);
                drop(b);
                LIMIT_HIT.with(|f| f.set(true));
                // There is no way to unwind out of the interpreter from here:
                // aborting traps the module and the page reports the limit.
                std::process::abort();
            }
            b.extend_from_slice(bytes);
        });
    }

    pub fn take() -> (String, String) {
        let out = OUT.with(|b| String::from_utf8_lossy(&b.borrow()).into_owned());
        let err = ERR.with(|b| String::from_utf8_lossy(&b.borrow()).into_owned());
        (out, err)
    }

    pub fn limit_hit() -> bool {
        LIMIT_HIT.with(|f| f.get())
    }

    /// Called by the interpreter for every `std.io.print` / `println` /
    /// `eprintln` on wasm. `stream` is 0 for stdout, 1 for stderr.
    #[no_mangle]
    pub extern "C" fn cantle_host_write(ptr: *const u8, len: usize, stream: u32) {
        if ptr.is_null() || len == 0 {
            return;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        if stream == 1 {
            push(&ERR, bytes);
        } else {
            push(&OUT, bytes);
        }
    }

    /// Runs Cantle source; returns the byte length of the JSON result, which
    /// stays readable through [`pg_result_ptr`] until the next call.
    #[no_mangle]
    pub extern "C" fn pg_run(ptr: *const u8, len: usize) -> usize {
        let bytes: &[u8] = if ptr.is_null() || len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(ptr, len) }
        };
        let src = String::from_utf8_lossy(bytes);
        let json = super::to_json(&super::run_source(&src));
        RESULT.with(|r| {
            let mut r = r.borrow_mut();
            r.clear();
            r.extend_from_slice(json.as_bytes());
            r.len()
        })
    }

    /// Pointer to the JSON produced by the last [`pg_run`] (or [`pg_examples`]).
    #[no_mangle]
    pub extern "C" fn pg_result_ptr() -> *const u8 {
        RESULT.with(|r| r.borrow().as_ptr())
    }

    /// Serialises the embedded example list and returns its length.
    #[no_mangle]
    pub extern "C" fn pg_examples() -> usize {
        let json = super::examples::examples_json();
        RESULT.with(|r| {
            let mut r = r.borrow_mut();
            r.clear();
            r.extend_from_slice(json.as_bytes());
            r.len()
        })
    }

    /// Allocates `len` bytes for the page to copy a source string into.
    #[no_mangle]
    pub extern "C" fn pg_alloc(len: usize) -> *mut u8 {
        let mut buf = Vec::<u8>::with_capacity(len.max(1));
        let ptr = buf.as_mut_ptr();
        std::mem::forget(buf);
        ptr
    }

    /// Frees a buffer returned by [`pg_alloc`].
    ///
    /// # Safety
    /// `ptr` must come from [`pg_alloc`] with the same `len`.
    #[no_mangle]
    pub unsafe extern "C" fn pg_free(ptr: *mut u8, len: usize) {
        if !ptr.is_null() {
            drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
        }
    }

    /// 1 when the last run stopped because it printed more than
    /// [`pg_output_limit`] bytes, 0 otherwise.
    #[no_mangle]
    pub extern "C" fn pg_limit_hit() -> u32 {
        u32::from(limit_hit())
    }

    /// The output limit in bytes.
    #[no_mangle]
    pub extern "C" fn pg_output_limit() -> usize {
        OUTPUT_LIMIT
    }

    thread_local! {
        static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }
}

// ---------------------------------------------------------------------------
// running source
// ---------------------------------------------------------------------------

/// Runs `src` (fragment, module or test file) and reports what happened.
///
/// This never panics on bad input: syntax errors, load errors, runtime errors,
/// panics and `std.env.exit` all come back as a failed [`Outcome`].
pub fn run_source(src: &str) -> Outcome {
    let started = now_ms();
    #[cfg(target_arch = "wasm32")]
    host::reset();

    let mut out = Outcome { ok: true, mode: "fragment", ..Outcome::default() };
    if src.trim().is_empty() {
        return finish(out, started);
    }

    let masked = mask_uses(src);
    let frag = parse_fragment(&masked, FILE);
    let full = parse(src, FILE);
    let module_mode = if !frag.has_errors() {
        false
    } else if !full.has_errors() {
        true
    } else {
        looks_like_module(src)
    };

    if !module_mode {
        if frag.has_errors() {
            syntax_failure(&mut out, src, &frag.diagnostics);
            return finish(out, started);
        }
        let loaded = match ModuleHost::load_eval(FILE, Path::new("."), src.to_string(), ModuleEnv::empty()) {
            Ok(l) => l,
            Err(f) => {
                load_failure(&mut out, &f);
                return finish(out, started);
            }
        };
        let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new()).with_io_prelude();
        let result = interp.eval_fragment(&frag.tree);
        out.warnings = interp.warnings().to_vec();
        match result {
            Ok(Some(v)) if !v.is_unit() => {
                out.value = Some(show_eval(&v));
                out.value_type = Some(v.type_name().to_string());
            }
            Ok(_) => {}
            Err(RunError::Runtime(e)) => runtime_failure(&mut out, &interp, &e, src),
            Err(RunError::Exit(code)) => exit_failure(&mut out, code),
        }
        return finish(out, started);
    }

    out.mode = "module";
    if full.has_errors() {
        syntax_failure(&mut out, src, &full.diagnostics);
        return finish(out, started);
    }
    let loaded = match ModuleHost::load_eval(FILE, Path::new("."), src.to_string(), ModuleEnv::empty()) {
        Ok(l) => l,
        Err(f) => {
            load_failure(&mut out, &f);
            return finish(out, started);
        }
    };
    let (has_main, test_count) = {
        let h = loaded.host.borrow();
        let prog = &h.modules[loaded.entry].prog;
        (prog.fns.contains_key("main"), prog.tests.len())
    };
    if has_main {
        let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new()).with_io_prelude();
        let result = interp.run_main();
        out.warnings = interp.warnings().to_vec();
        match result {
            Ok(()) => {}
            Err(RunError::Runtime(e)) => runtime_failure(&mut out, &interp, &e, src),
            Err(RunError::Exit(code)) => exit_failure(&mut out, code),
        }
        return finish(out, started);
    }
    if test_count > 0 {
        out.mode = "tests";
        let outcomes = ModuleHost::run_all_tests(&loaded.host);
        let mut passed = 0usize;
        let mut failed = 0usize;
        let mut report = String::new();
        for o in &outcomes {
            match &o.failure {
                None => {
                    passed += 1;
                    report.push_str(&format!("test {} ... ok\n", o.name));
                }
                Some(msg) => {
                    failed += 1;
                    report.push_str(&format!("test {} ... FAILED\n", o.name));
                    for line in msg.lines() {
                        report.push_str(&format!("    {}\n", line));
                    }
                }
            }
        }
        report.push_str(&format!("\n{} passed, {} failed\n", passed, failed));
        write_out(&report);
        if failed > 0 {
            out.ok = false;
            out.error = Some(Failure {
                kind: "tests",
                message: format!("{} of {} tests failed", failed, passed + failed),
                line: None,
                col: None,
                rendered: format!("{} of {} tests failed", failed, passed + failed),
            });
        }
        return finish(out, started);
    }

    out.ok = false;
    let message = format!("no `main` function found in `{}`", FILE);
    out.error = Some(Failure { kind: "no-main", message: message.clone(), line: None, col: None, rendered: format!("error: {}\n", message) });
    finish(out, started)
}

/// Attaches captured output and the duration to `out`.
fn finish(mut out: Outcome, started: f64) -> Outcome {
    #[cfg(target_arch = "wasm32")]
    {
        let (stdout, stderr) = host::take();
        out.stdout.push_str(&stdout);
        out.stderr.push_str(&stderr);
    }
    out.duration_ms = (now_ms() - started).max(0.0);
    out
}

/// True when the source starts like a module item (so module diagnostics are
/// the useful ones). Mirrors `cantle eval`.
fn looks_like_module(src: &str) -> bool {
    const STARTS: &[&str] = &[
        "fn ", "pub ", "struct ", "enum ", "impl ", "test ", "bench ", "const ", "type ", "mod ", "use ", "extern ",
        "actor ", "interface ", "#[",
    ];
    src.lines().map(|l| l.trim_start()).any(|l| STARTS.iter().any(|s| l.starts_with(s)))
}

/// How `cantle eval` prints a value: strings and chars are quoted, everything
/// else uses the ordinary `show`.
fn show_eval(v: &Value) -> String {
    match v {
        Value::Str(_) | Value::Char(_) => show_nested(v),
        other => show(other),
    }
}

/// Renders syntax diagnostics as `error[Exxxx]: ...` with location, source
/// snippet, label and help (the same layout as the CLI).
fn render_syntax_errors(file: &str, src: &str, diags: &[Diagnostic]) -> String {
    let index = LineIndex::new(src);
    let mut out = String::new();
    for d in diags.iter().filter(|d| d.is_error()) {
        out.push_str(&format!("error[{}]: {}\n", d.code, d.message));
        let (line, col) = index.line_col(src, d.span.start);
        out.push_str(&format!("  --> {}:{}:{}\n", file, line, col));
        let text = index.line_text(src, line - 1);
        let l = line.to_string();
        let pad = " ".repeat(l.len());
        out.push_str(&format!("{} |\n", pad));
        out.push_str(&format!("{} | {}\n", l, text));
        let start_col = index.line_col(src, index.line_start(line - 1)).1;
        let caret_col = col.saturating_sub(start_col);
        out.push_str(&format!("{} | {}{}\n", pad, " ".repeat(caret_col), "^"));
        if let Some(label) = &d.label {
            out.push_str(&format!("{} | {}{}\n", pad, " ".repeat(caret_col), label));
        }
        if let Some(help) = &d.help {
            out.push_str(&format!("  = help: {}\n", help));
        }
    }
    out
}

fn syntax_failure(out: &mut Outcome, src: &str, diags: &[Diagnostic]) {
    let index = LineIndex::new(src);
    let first = diags.iter().find(|d| d.is_error());
    let rendered = render_syntax_errors(FILE, src, diags);
    let (line, col, message) = match first {
        Some(d) => {
            let (l, c) = index.line_col(src, d.span.start);
            (Some(l), Some(c), format!("error[{}]: {}", d.code, d.message))
        }
        None => (None, None, "syntax error".to_string()),
    };
    out.ok = false;
    out.error = Some(Failure { kind: "syntax", message, line, col, rendered });
}

fn load_failure(out: &mut Outcome, failure: &LoadFailure) {
    let rendered = match failure {
        LoadFailure::Parse { file, source, diagnostics } => render_syntax_errors(file, source, diagnostics),
        LoadFailure::Module(e) => e.render(),
    };
    let message = rendered.lines().next().unwrap_or("cannot load the program").to_string();
    let (kind, line, col) = match failure {
        LoadFailure::Parse { source, diagnostics, .. } => {
            let index = LineIndex::new(source);
            match diagnostics.iter().find(|d| d.is_error()) {
                Some(d) => {
                    let (l, c) = index.line_col(source, d.span.start);
                    ("syntax", Some(l), Some(c))
                }
                None => ("syntax", None, None),
            }
        }
        LoadFailure::Module(_) => ("module", None, None),
    };
    out.ok = false;
    out.error = Some(Failure { kind, message, line, col, rendered });
}

fn runtime_failure(out: &mut Outcome, interp: &Interpreter, err: &cantle_interp::RtError, src: &str) {
    let index = LineIndex::new(src);
    let (line, col) = match err.span {
        Some(span) => {
            let (l, c) = index.line_col(src, span.start);
            (Some(l), Some(c))
        }
        None => (None, None),
    };
    out.ok = false;
    out.error = Some(Failure {
        kind: match err.kind {
            cantle_interp::ErrorKind::Panic => "panic",
            _ => "runtime",
        },
        message: err.message.clone(),
        line,
        col,
        rendered: interp.render_error(err),
    });
}

fn exit_failure(out: &mut Outcome, code: i32) {
    let message = format!("program exited with status {}", code);
    out.ok = code == 0;
    if !out.ok {
        out.error = Some(Failure {
            kind: "exit",
            message: message.clone(),
            line: None,
            col: None,
            rendered: format!("exit: {}\n", message),
        });
    }
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// Appends `s` as a JSON string literal.
fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_opt_string(out: &mut String, s: &Option<String>) {
    match s {
        Some(v) => push_json_string(out, v),
        None => out.push_str("null"),
    }
}

fn push_opt_usize(out: &mut String, v: Option<usize>) {
    match v {
        Some(n) => out.push_str(&n.to_string()),
        None => out.push_str("null"),
    }
}

/// Serialises an [`Outcome`] as the JSON object the playground page reads.
///
/// ```text
/// { "ok": true, "mode": "fragment", "stdout": "", "stderr": "", "value": "42",
///   "valueType": "Int", "error": null, "warnings": [], "durationMs": 0.31 }
/// ```
/// `error`, when present, is `{ "kind", "message", "line", "col", "rendered" }`.
pub fn to_json(out: &Outcome) -> String {
    let mut s = String::with_capacity(256 + out.stdout.len() + out.stderr.len());
    s.push_str("{\"ok\":");
    s.push_str(if out.ok { "true" } else { "false" });
    s.push_str(",\"mode\":");
    push_json_string(&mut s, out.mode);
    s.push_str(",\"stdout\":");
    push_json_string(&mut s, &out.stdout);
    s.push_str(",\"stderr\":");
    push_json_string(&mut s, &out.stderr);
    s.push_str(",\"value\":");
    push_opt_string(&mut s, &out.value);
    s.push_str(",\"valueType\":");
    push_opt_string(&mut s, &out.value_type);
    s.push_str(",\"error\":");
    match &out.error {
        None => s.push_str("null"),
        Some(e) => {
            s.push_str("{\"kind\":");
            push_json_string(&mut s, e.kind);
            s.push_str(",\"message\":");
            push_json_string(&mut s, &e.message);
            s.push_str(",\"line\":");
            push_opt_usize(&mut s, e.line);
            s.push_str(",\"col\":");
            push_opt_usize(&mut s, e.col);
            s.push_str(",\"rendered\":");
            push_json_string(&mut s, &e.rendered);
            s.push('}');
        }
    }
    s.push_str(",\"warnings\":[");
    for (i, w) in out.warnings.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        push_json_string(&mut s, w);
    }
    s.push_str("],\"durationMs\":");
    s.push_str(&format!("{:.3}", out.duration_ms));
    s.push('}');
    s
}
