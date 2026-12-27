//! Cantle web runtime.
//!
//! `cantle build --target web` turns a Cantle program (a single file or a
//! whole project with modules and packages) into one HTML page. The page
//! carries two payloads: the Cantle sources (a *bundle*, produced by the CLI)
//! and this crate compiled to WebAssembly. The page's small JavaScript host
//! loads the module, hands it the bundle, and from then on the interpreter
//! runs inside the browser tab:
//!
//! * [`start`] reads the bundle into the interpreter's virtual file system,
//!   loads the module graph, creates the interpreter and calls `main`;
//! * [`Session::dispatch`] calls back into the program when the host fires a
//!   DOM event, a timer, or anything else a handler was registered for;
//! * every `std.dom.*` / `std.web.*` call the program makes is answered by
//!   the JavaScript host through the wasm imports `cantle_host_web` and
//!   `cantle_host_web_take` (see `cantle_interp::web` for the protocol).
//!
//! On wasm the crate exports a tiny C ABI for the page (`wb_*`, described in
//! `docs/WEB.md`). The same functions are plain Rust on native targets, so
//! the whole pipeline is covered by ordinary `cargo test` runs.
//!
//! # Bundle format
//!
//! A bundle is a little-endian byte string:
//!
//! ```text
//! "CWEB"                  magic
//! u32                     format version (1)
//! str cwd                 directory the build ran in
//! str entry               absolute path of the entry module
//! opt-str project_root    directory holding Cantle.toml, when there is one
//! opt-str src_dir         <project_root>/src
//! opt-str package_name    package name from Cantle.toml
//! opt-str package_entry   the package's entry module
//! u32 n, n * (str name, str dir)      path dependencies
//! u32 m, m * (str path, str source)   every module of the program
//! ```
//!
//! `str` is a `u32` byte length followed by UTF-8; `opt-str` is a `u8` flag
//! (0 or 1) followed by a `str` when the flag is 1.

use std::path::{Path, PathBuf};

use cantle_diag::{Diagnostic, LineIndex};
use cantle_interp::{
    Interpreter, LoadFailure, ModuleEnv, ModuleHost, RunError,
};

/// Version of the bundle format and of the wasm ABI (`wb_api_version`).
pub const API_VERSION: u32 = 1;

/// Wall-clock budget for `main`, in milliseconds. A program that runs longer
/// stops with a runtime error instead of freezing the tab.
pub const MAIN_BUDGET_MS: f64 = 5000.0;

/// Wall-clock budget for one event handler, in milliseconds.
pub const HANDLER_BUDGET_MS: f64 = 2000.0;

/// The module sources of one web build, as written by `cantle build --target web`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bundle {
    /// Directory the build ran in.
    pub cwd: String,
    /// Absolute path of the entry module.
    pub entry: String,
    /// Directory holding `Cantle.toml`, for project builds.
    pub project_root: Option<String>,
    /// Source directory of the project.
    pub src_dir: Option<String>,
    /// Package name from `Cantle.toml`.
    pub package_name: Option<String>,
    /// Entry module declared by the package.
    pub package_entry: Option<String>,
    /// Path dependencies: package name and package directory.
    pub deps: Vec<(String, String)>,
    /// Every module of the program: absolute path and source text.
    pub files: Vec<(String, String)>,
}

impl Bundle {
    /// Parses a bundle, rejecting truncated or malformed input with a message
    /// that names the field that went wrong.
    pub fn parse(bytes: &[u8]) -> Result<Bundle, String> {
        let mut r = Reader { bytes, pos: 0 };
        let magic = r.take(4)?;
        if magic != b"CWEB" {
            return Err("not a Cantle web bundle (bad magic)".to_string());
        }
        let version = r.u32()?;
        if version != API_VERSION {
            return Err(format!(
                "unsupported web bundle version {} (this runtime reads version {})",
                version, API_VERSION
            ));
        }
        let cwd = r.string()?;
        let entry = r.string()?;
        let project_root = r.opt_string()?;
        let src_dir = r.opt_string()?;
        let package_name = r.opt_string()?;
        let package_entry = r.opt_string()?;
        let dep_count = r.u32()? as usize;
        let mut deps = Vec::with_capacity(dep_count.min(1024));
        for _ in 0..dep_count {
            let name = r.string()?;
            let dir = r.string()?;
            deps.push((name, dir));
        }
        let file_count = r.u32()? as usize;
        let mut files = Vec::with_capacity(file_count.min(4096));
        for _ in 0..file_count {
            let path = r.string()?;
            let source = r.string()?;
            files.push((path, source));
        }
        if r.pos != bytes.len() {
            return Err("trailing bytes after the web bundle".to_string());
        }
        Ok(Bundle {
            cwd,
            entry,
            project_root,
            src_dir,
            package_name,
            package_entry,
            deps,
            files,
        })
    }

    /// Serialises the bundle. The inverse of [`Bundle::parse`]; used by tests
    /// and tools that build pages without the CLI.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"CWEB");
        out.extend_from_slice(&API_VERSION.to_le_bytes());
        put_string(&mut out, &self.cwd);
        put_string(&mut out, &self.entry);
        put_opt_string(&mut out, self.project_root.as_deref());
        put_opt_string(&mut out, self.src_dir.as_deref());
        put_opt_string(&mut out, self.package_name.as_deref());
        put_opt_string(&mut out, self.package_entry.as_deref());
        out.extend_from_slice(&(self.deps.len() as u32).to_le_bytes());
        for (name, dir) in &self.deps {
            put_string(&mut out, name);
            put_string(&mut out, dir);
        }
        out.extend_from_slice(&(self.files.len() as u32).to_le_bytes());
        for (path, source) in &self.files {
            put_string(&mut out, path);
            put_string(&mut out, source);
        }
        out
    }
}

fn put_string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn put_opt_string(out: &mut Vec<u8>, s: Option<&str>) {
    match s {
        Some(s) => {
            out.push(1);
            put_string(out, s);
        }
        None => out.push(0),
    }
}

/// Cursor over a bundle.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.bytes.len() {
            return Err("truncated web bundle".to_string());
        }
        let slice = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn string(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "web bundle contains invalid UTF-8".to_string())
    }
    fn opt_string(&mut self) -> Result<Option<String>, String> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.string()?)),
            other => Err(format!("invalid option flag {} in web bundle", other)),
        }
    }
}

/// A running Cantle program: the interpreter after `main` returned.
pub struct Session {
    interp: Interpreter,
}

impl Session {
    /// Calls the handler registered under `handler_id`, as the host does for
    /// a DOM event, a timer or a window event. Returns the rendered runtime
    /// error when the handler fails.
    pub fn dispatch(
        &mut self,
        handler_id: i64,
        kind: &str,
        target: i64,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        self.dispatch_with_budget(handler_id, kind, target, key, value, HANDLER_BUDGET_MS)
    }

    /// Like [`Session::dispatch`], with an explicit wall-clock budget in
    /// milliseconds for this call. The page uses [`HANDLER_BUDGET_MS`]; tests
    /// pass a short budget to check that a runaway handler is stopped.
    pub fn dispatch_with_budget(
        &mut self,
        handler_id: i64,
        kind: &str,
        target: i64,
        key: &str,
        value: &str,
        budget_ms: f64,
    ) -> Result<(), String> {
        cantle_interp::web::start_budget(budget_ms);
        let result = cantle_interp::web::dispatch(
            &mut self.interp,
            handler_id,
            kind,
            target,
            key,
            value,
        );
        cantle_interp::web::clear_budget();
        match result {
            Ok(_) => Ok(()),
            Err(signal) => match RunError::from_signal(signal) {
                RunError::Exit(0) => Ok(()),
                RunError::Exit(code) => Err(format!("program exited with status {}", code)),
                RunError::Runtime(err) => Err(self.interp.render_error(&err)),
            },
        }
    }

    /// The interpreter behind the session (for tests and tools).
    pub fn interpreter(&mut self) -> &mut Interpreter {
        &mut self.interp
    }
}

/// Loads `bundle` and runs the program's `main`, returning the session the
/// host uses to deliver events. Every failure — a malformed bundle, a syntax
/// error, a runtime error, a time budget overrun — comes back as a rendered
/// diagnostic with the module, line and column, ready to show to the user.
pub fn start(bundle: &[u8]) -> Result<Session, String> {
    start_with_budget(bundle, MAIN_BUDGET_MS)
}

/// Like [`start`], with an explicit wall-clock budget in milliseconds for
/// `main`. The page uses [`MAIN_BUDGET_MS`]; tests pass a short budget to
/// check that a runaway program is stopped.
pub fn start_with_budget(bundle: &[u8], main_budget_ms: f64) -> Result<Session, String> {
    let bundle = Bundle::parse(bundle)?;
    cantle_interp::web::reset_handlers();
    cantle_interp::web::clear_budget();
    cantle_interp::web::install_virtual_fs(&bundle.cwd, bundle.files.clone());
    let env = ModuleEnv {
        project_root: bundle.project_root.as_ref().map(PathBuf::from),
        src_dir: bundle.src_dir.as_ref().map(PathBuf::from),
        package_name: bundle.package_name.clone(),
        entry: bundle.package_entry.as_ref().map(PathBuf::from),
        deps: bundle
            .deps
            .iter()
            .map(|(name, dir)| (name.clone(), PathBuf::from(dir)))
            .collect(),
    };
    let loaded = match ModuleHost::load(Path::new(&bundle.entry), env) {
        Ok(loaded) => loaded,
        Err(failure) => return Err(render_load_failure(&failure)),
    };
    let mut interp = Interpreter::with_host(loaded.host, loaded.entry, Vec::new()).with_io_prelude();
    cantle_interp::web::start_budget(main_budget_ms);
    let result = interp.run_main();
    cantle_interp::web::clear_budget();
    match result {
        Ok(()) => Ok(Session { interp }),
        Err(RunError::Exit(0)) => Ok(Session { interp }),
        Err(RunError::Exit(code)) => Err(format!("program exited with status {}", code)),
        Err(RunError::Runtime(err)) => Err(interp.render_error(&err)),
    }
}

/// Stops the running program and forgets its modules and handlers.
pub fn shutdown() {
    cantle_interp::web::reset_handlers();
    cantle_interp::web::clear_budget();
    cantle_interp::web::clear_virtual_fs();
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

/// Renders syntax diagnostics as `error[Exxxx]: ...` with location, source
/// snippet, label and help (the same layout as the CLI and the playground).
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

/// Renders a module-loading failure (syntax error or module error).
fn render_load_failure(failure: &LoadFailure) -> String {
    match failure {
        LoadFailure::Parse {
            file,
            source,
            diagnostics,
        } => render_syntax_errors(file, source, diagnostics),
        LoadFailure::Module(e) => e.render(),
    }
}

// ---------------------------------------------------------------------------
// wasm ABI
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
mod host {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static SESSION: RefCell<Option<Session>> = RefCell::new(None);
        static PENDING: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    }

    fn set_pending(text: &str) {
        PENDING.with(|p| {
            let mut p = p.borrow_mut();
            p.clear();
            p.extend_from_slice(text.as_bytes());
        });
    }

    unsafe fn slice<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
        if ptr.is_null() || len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(ptr, len)
        }
    }

    /// Decodes the argument list of an event payload.
    enum Arg {
        Int(i64),
        Str(String),
        Bool,
    }

    fn read_arg(r: &mut Reader) -> Result<Arg, String> {
        match r.u8()? {
            0 => {
                let b = r.take(8)?;
                Ok(Arg::Int(i64::from_le_bytes([
                    b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                ])))
            }
            1 => Ok(Arg::Str(r.string()?)),
            2 => {
                r.u8()?;
                Ok(Arg::Bool)
            }
            other => Err(format!("event payload: unknown argument tag {}", other)),
        }
    }

    fn decode_event(bytes: &[u8]) -> Result<(i64, String, i64, String, String), String> {
        let mut r = Reader { bytes, pos: 0 };
        let handler_id = r.u32()? as i64;
        let argc = r.u32()?;
        if argc != 4 {
            return Err(format!("event payload has {} arguments, expected 4", argc));
        }
        let kind = match read_arg(&mut r)? {
            Arg::Str(s) => s,
            _ => return Err("event payload: kind must be a String".to_string()),
        };
        let target = match read_arg(&mut r)? {
            Arg::Int(i) => i,
            _ => return Err("event payload: target must be an Int".to_string()),
        };
        let key = match read_arg(&mut r)? {
            Arg::Str(s) => s,
            _ => return Err("event payload: key must be a String".to_string()),
        };
        let value = match read_arg(&mut r)? {
            Arg::Str(s) => s,
            _ => return Err("event payload: value must be a String".to_string()),
        };
        Ok((handler_id, kind, target, key, value))
    }

    /// Version of the wasm ABI the page must speak. The page refuses to run a
    /// module whose version it does not know.
    #[no_mangle]
    pub extern "C" fn wb_api_version() -> u32 {
        API_VERSION
    }

    /// Allocates `len` bytes for the page to copy a payload into.
    #[no_mangle]
    pub extern "C" fn wb_alloc(len: usize) -> *mut u8 {
        let mut v: Vec<u8> = Vec::with_capacity(len);
        let ptr = v.as_mut_ptr();
        std::mem::forget(v);
        ptr
    }

    /// Frees a buffer returned by [`wb_alloc`].
    #[no_mangle]
    pub extern "C" fn wb_free(ptr: *mut u8, len: usize) {
        if !ptr.is_null() {
            unsafe {
                drop(Vec::from_raw_parts(ptr, 0, len));
            }
        }
    }

    /// Loads the bundle at `ptr..ptr+len` and runs `main`. Returns 0 on
    /// success, 1 on failure; the rendered diagnostic is then read with
    /// [`wb_pending_len`] and [`wb_pending_take`].
    #[no_mangle]
    pub extern "C" fn wb_start(ptr: *const u8, len: usize) -> i32 {
        let bytes = unsafe { slice(ptr, len) };
        shutdown();
        SESSION.with(|s| *s.borrow_mut() = None);
        match super::start(bytes) {
            Ok(session) => {
                SESSION.with(|s| *s.borrow_mut() = Some(session));
                0
            }
            Err(message) => {
                set_pending(&message);
                1
            }
        }
    }

    /// Delivers one host event: `[u32 handler_id][u32 argc][kind: str,
    /// target: int, key: str, value: str]`. Returns 0 when the handler
    /// returned normally, 1 when it failed (the diagnostic is pending).
    #[no_mangle]
    pub extern "C" fn wb_dispatch(ptr: *const u8, len: usize) -> i32 {
        let bytes = unsafe { slice(ptr, len) };
        let (handler_id, kind, target, key, value) = match decode_event(bytes) {
            Ok(event) => event,
            Err(message) => {
                set_pending(&message);
                return 1;
            }
        };
        let result = SESSION.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(session) = slot.as_mut() else {
                return Err("no Cantle program is running".to_string());
            };
            session.dispatch(handler_id, &kind, target, &key, &value)
        });
        match result {
            Ok(()) => 0,
            Err(message) => {
                set_pending(&message);
                1
            }
        }
    }

    /// Byte length of the pending message (0 when there is none).
    #[no_mangle]
    pub extern "C" fn wb_pending_len() -> usize {
        PENDING.with(|p| p.borrow().len())
    }

    /// Copies the pending message into `ptr..ptr+len` and clears it.
    /// Returns the number of bytes copied.
    #[no_mangle]
    pub extern "C" fn wb_pending_take(ptr: *mut u8, len: usize) -> usize {
        PENDING.with(|p| {
            let mut p = p.borrow_mut();
            let n = p.len().min(len);
            if n > 0 && !ptr.is_null() {
                unsafe {
                    std::ptr::copy_nonoverlapping(p.as_ptr(), ptr, n);
                }
            }
            p.clear();
            p.shrink_to_fit();
            n
        })
    }

    /// Stops the running program and frees its state.
    #[no_mangle]
    pub extern "C" fn wb_reset() {
        SESSION.with(|s| *s.borrow_mut() = None);
        shutdown();
        PENDING.with(|p| p.borrow_mut().clear());
    }
}
