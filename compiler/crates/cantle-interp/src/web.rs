//! `std.dom` and `std.web`: the browser standard library for web builds.
//!
//! A web build (`cantle build --target web`) compiles a Cantle program into a
//! single HTML page that runs the interpreter as WebAssembly. The interpreter
//! itself knows nothing about the browser: every DOM, event, timer, fetch and
//! storage call is forwarded to the page's JavaScript host through two wasm
//! imports (`cantle_host_web` and `cantle_host_web_take`). The host performs
//! the operation and returns a small integer (an element handle, a status, a
//! timer id) or a string.
//!
//! This module owns the parts of the bridge that live inside the interpreter:
//!
//! * the list of built-in names ([`FNS`]) and their argument checking;
//! * the binary request encoding the host reads;
//! * the event-handler registry: closures handed to `std.dom.on_event`,
//!   `std.web.set_timeout` and friends are kept alive here for the lifetime
//!   of the page and called back through [`dispatch`] when the host fires;
//! * a virtual file system used by [`crate::modules`] on wasm, where the
//!   program's modules are bundled into the page instead of read from disk;
//! * a wall-clock budget checked by the evaluator so an infinite loop in a
//!   handler becomes a runtime error instead of a frozen tab.
//!
//! On native targets the built-ins still exist (so the same program parses
//! and loads) but calling one reports that `std.dom`/`std.web` is only
//! available in web builds.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use cantle_diag::Span;
use crate::error::Signal;
use crate::interp::Interpreter;
use crate::native::native_struct;
use crate::value::{value_eq, Value};

/// Canonical built-in names provided by `std.dom` and `std.web`.
pub const FNS: &[&str] = &[
    // DOM
    "std.dom.body",
    "std.dom.query_selector",
    "std.dom.query_selector_in",
    "std.dom.get_element_by_id",
    "std.dom.create_element",
    "std.dom.create_text_node",
    "std.dom.append_child",
    "std.dom.remove",
    "std.dom.clear",
    "std.dom.set_text",
    "std.dom.get_text",
    "std.dom.set_html",
    "std.dom.get_html",
    "std.dom.set_attribute",
    "std.dom.get_attribute",
    "std.dom.remove_attribute",
    "std.dom.add_class",
    "std.dom.remove_class",
    "std.dom.toggle_class",
    "std.dom.set_style",
    "std.dom.on_event",
    "std.dom.off_event",
    "std.dom.get_value",
    "std.dom.set_value",
    "std.dom.get_checked",
    "std.dom.set_checked",
    "std.dom.focus",
    // Web platform
    "std.web.alert",
    "std.web.confirm",
    "std.web.console_log",
    "std.web.console_warn",
    "std.web.console_error",
    "std.web.set_timeout",
    "std.web.set_interval",
    "std.web.clear_timer",
    "std.web.fetch",
    "std.web.poll",
    "std.web.local_storage_get",
    "std.web.local_storage_set",
    "std.web.local_storage_remove",
    "std.web.local_storage_clear",
    "std.web.location_hash",
    "std.web.set_location_hash",
    "std.web.push_state",
    "std.web.replace_state",
    "std.web.set_title",
    "std.web.window_on_event",
    "std.web.window_off_event",
];

/// Element handle the host uses for `document` (an element handle of `0`
/// always means "no element").
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const DOCUMENT: i64 = -2;

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Dispatches a `std.dom.*` or `std.web.*` call.
///
/// Native builds have no browser: the call fails with a clear message that
/// points at `cantle build --target web`. Web builds forward it to the page.
pub fn call(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    #[cfg(target_arch = "wasm32")]
    {
        return bridge::call(name, args, span);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = args;
        let module = if name.starts_with("std.dom.") { "std.dom" } else { "std.web" };
        Err(Signal::error(
            format!(
                "`{}` is only available in web builds; build the page with `cantle build --target web`",
                module
            ),
            Some(span),
        ))
    }
}

// ---------------------------------------------------------------------------
// Event handlers
// ---------------------------------------------------------------------------

thread_local! {
    static HANDLERS: RefCell<Vec<Option<Value>>> = RefCell::new(Vec::new());
}

/// Keeps `callee` alive as an event handler and returns its numeric id.
///
/// Registering the same closure or function again returns the same id, so
/// `on_event` followed by `off_event` with the same closure works without the
/// program having to remember an id. Ids start at 1; 0 means "none".
pub fn register_handler(callee: Value) -> i64 {
    HANDLERS.with(|handlers| {
        let mut handlers = handlers.borrow_mut();
        for (i, slot) in handlers.iter().enumerate() {
            if let Some(existing) = slot {
                if value_eq(existing, &callee) {
                    return i as i64 + 1;
                }
            }
        }
        handlers.push(Some(callee));
        handlers.len() as i64
    })
}

/// Id of a callable that was already registered with [`register_handler`].
pub fn handler_id(callee: &Value) -> Option<i64> {
    HANDLERS.with(|handlers| {
        let handlers = handlers.borrow();
        handlers.iter().enumerate().find_map(|(i, slot)| match slot {
            Some(existing) if value_eq(existing, callee) => Some(i as i64 + 1),
            _ => None,
        })
    })
}

/// Number of handlers kept alive (for tests and diagnostics).
pub fn handler_count() -> usize {
    HANDLERS.with(|handlers| handlers.borrow().iter().filter(|s| s.is_some()).count())
}

/// Drops every registered handler. Called when a new program is started.
pub fn reset_handlers() {
    HANDLERS.with(|handlers| handlers.borrow_mut().clear());
}

/// Registers the top-level function `name` of the interpreter's current
/// module as an event handler and returns its id, or `None` when the module
/// has no such function. Used by tests and tools that drive a session without
/// a browser; in a page, handlers are registered by `std.dom.on_event` and
/// friends.
pub fn register_function_handler(interp: &Interpreter, name: &str) -> Option<i64> {
    let host = interp.host.as_ref()?.borrow();
    let module = host.modules.get(interp.current_module)?;
    if !module.prog.fns.contains_key(name) {
        return None;
    }
    Some(register_handler(Value::Fn(std::rc::Rc::new(crate::value::FnVal {
        name: std::rc::Rc::from(name),
        self_type: None,
        module: interp.current_module,
    }))))
}

/// True when `value` can be called as an event handler.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn is_callable(value: &Value) -> bool {
    matches!(value, Value::Closure(_) | Value::Fn(_) | Value::Builtin(_))
}

/// Number of parameters a callable expects (0 means the handler ignores the
/// event and is called with no arguments).
fn callable_arity(interp: &Interpreter, callee: &Value) -> usize {
    match callee {
        Value::Closure(c) => c.params.len(),
        Value::Fn(f) => interp
            .host
            .as_ref()
            .and_then(|host| {
                let host = host.borrow();
                let module = host.modules.get(f.module)?;
                let def = module.prog.fns.get(f.name.as_ref())?;
                Some(def.params.len())
            })
            .unwrap_or(1),
        _ => 1,
    }
}

/// Source span of a callable, used as the error location when the call itself
/// fails (for example a handler with the wrong number of parameters).
fn callable_span(interp: &Interpreter, callee: &Value) -> Span {
    match callee {
        Value::Closure(c) => c.span,
        Value::Fn(f) => interp
            .host
            .as_ref()
            .and_then(|host| {
                let host = host.borrow();
                let module = host.modules.get(f.module)?;
                let def = module.prog.fns.get(f.name.as_ref())?;
                Some(def.span)
            })
            .unwrap_or(Span::new(0, 0)),
        _ => Span::new(0, 0),
    }
}

/// Calls the handler registered under `handler_id` from the host.
///
/// The event is passed as a single struct value with the fields `kind`
/// (`"click"`, `"input"`, `"timer"`, ...), `target` (the element handle the
/// event was fired on, 0 for timers), `key` (keyboard key, `""` otherwise) and
/// `value` (the `value` of the target element for form events, `""`
/// otherwise). Handlers declared with no parameters are called without
/// arguments. Runtime errors in the handler are returned to the host, which
/// shows them in the page's error overlay.
pub fn dispatch(
    interp: &mut Interpreter,
    handler_id: i64,
    kind: &str,
    target: i64,
    key: &str,
    value: &str,
) -> Result<Value, Signal> {
    let callee = HANDLERS.with(|handlers| {
        let handlers = handlers.borrow();
        if handler_id < 1 {
            return None;
        }
        handlers.get(handler_id as usize - 1).cloned().flatten()
    });
    let Some(callee) = callee else {
        return Err(Signal::error(
            format!("unknown event handler id {}", handler_id),
            None,
        ));
    };
    let event = native_struct(
        "Event",
        vec![
            ("kind", Value::string(kind)),
            ("target", Value::Int(target)),
            ("key", Value::string(key)),
            ("value", Value::string(value)),
        ],
    );
    let arity = callable_arity(interp, &callee);
    let args = if arity == 0 { Vec::new() } else { vec![event] };
    let span = callable_span(interp, &callee);
    interp.call_callable(callee, args, span)
}

// ---------------------------------------------------------------------------
// Virtual file system
// ---------------------------------------------------------------------------

/// The module sources of a web build. On wasm there is no file system: the
/// page carries every module of the program as text and the module loader
/// reads them from here instead of from disk.
struct VirtualFs {
    cwd: String,
    files: HashMap<String, String>,
}

thread_local! {
    static VFS: RefCell<Option<VirtualFs>> = RefCell::new(None);
}

/// Cleans `path` lexically: drops `.` and empty segments, folds `..`.
fn lexical_clean(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => match parts.last() {
                Some(last) if *last != ".." => {
                    parts.pop();
                }
                _ => {
                    if !absolute {
                        parts.push("..");
                    }
                }
            },
            other => parts.push(other),
        }
    }
    if absolute {
        format!("/{}", parts.join("/"))
    } else {
        parts.join("/")
    }
}

/// Installs the virtual file system: `cwd` is the directory the build was
/// started from and `files` are the program's modules as `(absolute path,
/// source)` pairs.
pub fn install_virtual_fs(cwd: &str, files: Vec<(String, String)>) {
    let mut map = HashMap::with_capacity(files.len());
    for (path, source) in files {
        map.insert(lexical_clean(&path), source);
    }
    VFS.with(|vfs| {
        *vfs.borrow_mut() = Some(VirtualFs {
            cwd: lexical_clean(cwd),
            files: map,
        });
    });
}

/// Removes the virtual file system, restoring the real one.
pub fn clear_virtual_fs() {
    VFS.with(|vfs| *vfs.borrow_mut() = None);
}

/// True while a web build's module map is installed.
pub fn virtual_fs_installed() -> bool {
    VFS.with(|vfs| vfs.borrow().is_some())
}

/// Working directory seen by the module loader: the virtual one when a web
/// build is running, otherwise the process's own directory.
pub fn fs_cwd() -> PathBuf {
    let virtual_cwd = VFS.with(|vfs| vfs.borrow().as_ref().map(|fs| fs.cwd.clone()));
    if let Some(cwd) = virtual_cwd {
        return PathBuf::from(cwd);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }
    #[cfg(target_arch = "wasm32")]
    {
        PathBuf::from("/")
    }
}

/// True when `path` is absolute. The wasm standard library reports every
/// path as relative (`Path::is_absolute` is always false there), so on wasm
/// the check is textual: bundle paths are always rooted at `/`.
fn is_absolute_path(path: &Path) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        path.to_string_lossy().starts_with('/')
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        path.is_absolute()
    }
}
/// Key of `path` in the virtual file system.
fn lookup_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if is_absolute_path(path) {
        lexical_clean(&text)
    } else {
        lexical_clean(&format!("{}/{}", fs_cwd().display(), text))
    }
}

/// True when `path` exists in the virtual file system, or on disk when no
/// virtual file system is installed and the target is not wasm.
pub fn file_exists(path: &Path) -> bool {
    if virtual_fs_installed() {
        let key = lookup_key(path);
        return VFS.with(|vfs| {
            vfs.borrow()
                .as_ref()
                .map(|fs| fs.files.contains_key(&key))
                .unwrap_or(false)
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        path.is_file()
    }
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
}

/// Reads a module source through the virtual file system when one is
/// installed, and from disk otherwise.
pub fn read_module_source(path: &Path) -> std::io::Result<String> {
    if virtual_fs_installed() {
        let key = lookup_key(path);
        let found = VFS.with(|vfs| {
            vfs.borrow()
                .as_ref()
                .and_then(|fs| fs.files.get(&key).cloned())
        });
        return match found {
            Some(source) => Ok(source),
            None => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "file is not part of the bundled program",
            )),
        };
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(path)
    }
    #[cfg(target_arch = "wasm32")]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "the file system is not available in web builds",
        ))
    }
}

// ---------------------------------------------------------------------------
// Time budget
// ---------------------------------------------------------------------------
/// Set while a wall-clock budget is active. `check_budget` runs on every
/// expression node, so it tests this plain flag first instead of touching
/// thread-local storage on the common path (a budget is only ever started by
/// the web host, so on native runs the flag is always false).
static BUDGET_ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static BUDGET_DEADLINE: Cell<f64> = Cell::new(0.0);
    static BUDGET_TICKS: Cell<u32> = Cell::new(0);
    static BUDGET_MS: Cell<f64> = Cell::new(0.0);
}

/// Milliseconds since the Unix epoch as a float. On wasm the clock comes from
/// the page (`Date.now()`), which keeps the budget honest in the browser.
#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Clock on wasm: the host's `cantle_host_now_ms` import.
#[cfg(target_arch = "wasm32")]
fn now_ms() -> f64 {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn cantle_host_now_ms() -> f64;
    }
    unsafe { cantle_host_now_ms() }
}

/// Starts a wall-clock budget of `ms` milliseconds for interpreter evaluation.
///
/// The evaluator checks the clock every few hundred expression nodes (see
/// [`check_budget`]); when the budget runs out, evaluation stops with a
/// runtime error pointing at the expression that was running. `ms <= 0`
/// disables the check. The host calls this before `main` and before every
/// event handler so a runaway loop shows an error instead of freezing the tab.
pub fn start_budget(ms: f64) {
    if ms <= 0.0 {
        clear_budget();
        return;
    }
    BUDGET_MS.with(|m| m.set(ms));
    BUDGET_TICKS.with(|t| t.set(0));
    BUDGET_DEADLINE.with(|d| d.set(now_ms() + ms));
    BUDGET_ACTIVE.store(true, Ordering::Relaxed);
}

/// Turns the time budget off.
pub fn clear_budget() {
    BUDGET_DEADLINE.with(|d| d.set(0.0));
    BUDGET_ACTIVE.store(false, Ordering::Relaxed);
}

/// True while a time budget is active (for tests).
pub fn budget_active() -> bool {
    BUDGET_ACTIVE.load(Ordering::Relaxed)
}

/// Evaluator hook: fails with a runtime error once the active budget has
/// expired. Does nothing when no budget is active, and only reads the clock
/// once every 512 calls so the common path stays a thread-local read.
#[inline(always)]
pub(crate) fn check_budget(span: Span) -> Result<(), Signal> {
    if !BUDGET_ACTIVE.load(Ordering::Relaxed) {
        return Ok(());
    }
    let deadline = BUDGET_DEADLINE.with(|d| d.get());
    if deadline == 0.0 {
        return Ok(());
    }
    let tick = BUDGET_TICKS.with(|t| {
        let next = t.get().wrapping_add(1);
        t.set(next);
        next
    });
    if tick & 0x1FF != 0 {
        return Ok(());
    }
    if now_ms() > deadline {
        let seconds = BUDGET_MS.with(|m| m.get()) / 1000.0;
        return Err(Signal::error(
            format!(
                "execution time limit exceeded ({:.1} s): possible infinite loop",
                seconds
            ),
            Some(span),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// wasm host bridge
// ---------------------------------------------------------------------------

/// Wire protocol between the interpreter and the page's JavaScript host.
///
/// A request is a byte string: a little-endian `u32` argument count followed
/// by the arguments, each tagged with its type (`0` = `Int` as `i64`,
/// `1` = `String` as `u32` length plus UTF-8 bytes, `2` = `Bool` as one
/// byte). The host answers with an `i32`: an element handle, a status, a
/// timer id, or — for calls that return a string — the byte length of the
/// pending string, which the interpreter then copies out with
/// `cantle_host_web_take`. A host that fails sets the pending error message
/// and returns [`HOST_ERR`]; the interpreter turns that into a runtime error
/// carrying the Cantle source span of the call.
#[cfg(target_arch = "wasm32")]
mod bridge {
    use super::*;
    use crate::native::{arg_count, need_bool, need_int, need_str};
    use crate::value::show;

    #[link(wasm_import_module = "env")]
    extern "C" {
        fn cantle_host_web(op: u32, ptr: *const u8, len: usize) -> i32;
        fn cantle_host_web_take(ptr: *mut u8, len: usize) -> i32;
    }

    /// Returned by the host when the operation threw; the message is then
    /// read with `OP_TAKE_ERROR`.
    const HOST_ERR: i32 = i32::MIN;
    const OP_TAKE_ERROR: u32 = 0;

    // DOM operations.
    const OP_QUERY_SELECTOR: u32 = 1;
    const OP_GET_BY_ID: u32 = 2;
    const OP_CREATE_ELEMENT: u32 = 3;
    const OP_CREATE_TEXT: u32 = 4;
    const OP_APPEND_CHILD: u32 = 5;
    const OP_REMOVE: u32 = 6;
    const OP_CLEAR: u32 = 7;
    const OP_SET_TEXT: u32 = 8;
    const OP_GET_TEXT: u32 = 9;
    const OP_SET_HTML: u32 = 10;
    const OP_GET_HTML: u32 = 11;
    const OP_SET_ATTR: u32 = 12;
    const OP_GET_ATTR: u32 = 13;
    const OP_REMOVE_ATTR: u32 = 14;
    const OP_ADD_CLASS: u32 = 15;
    const OP_REMOVE_CLASS: u32 = 16;
    const OP_TOGGLE_CLASS: u32 = 17;
    const OP_SET_STYLE_TEXT: u32 = 18;
    const OP_SET_STYLE_PROP: u32 = 19;
    const OP_ON_EVENT: u32 = 20;
    const OP_OFF_EVENT: u32 = 21;
    const OP_GET_VALUE: u32 = 22;
    const OP_SET_VALUE: u32 = 23;
    const OP_GET_CHECKED: u32 = 24;
    const OP_SET_CHECKED: u32 = 25;
    const OP_FOCUS: u32 = 26;
    const OP_BODY: u32 = 27;
    const OP_WINDOW_ON_EVENT: u32 = 28;
    const OP_WINDOW_OFF_EVENT: u32 = 29;

    // Web platform operations.
    const OP_ALERT: u32 = 50;
    const OP_CONFIRM: u32 = 51;
    const OP_CONSOLE: u32 = 52;
    const OP_SET_TIMER: u32 = 53;
    const OP_CLEAR_TIMER: u32 = 54;
    const OP_FETCH: u32 = 55;
    const OP_FETCH_POLL: u32 = 56;
    const OP_FETCH_STATUS: u32 = 57;
    const OP_FETCH_BODY: u32 = 58;
    const OP_FETCH_URL: u32 = 59;
    const OP_FETCH_ERROR: u32 = 60;
    const OP_STORAGE_GET: u32 = 61;
    const OP_STORAGE_SET: u32 = 62;
    const OP_STORAGE_REMOVE: u32 = 63;
    const OP_STORAGE_CLEAR: u32 = 64;
    const OP_GET_HASH: u32 = 65;
    const OP_SET_HASH: u32 = 66;
    const OP_PUSH_STATE: u32 = 67;
    const OP_REPLACE_STATE: u32 = 68;
    const OP_SET_TITLE: u32 = 69;

    /// Encodes the arguments of one host call.
    struct Req {
        buf: Vec<u8>,
        argc: u32,
    }

    impl Req {
        fn new() -> Req {
            Req {
                buf: Vec::with_capacity(32),
                argc: 0,
            }
        }
        fn int(mut self, value: i64) -> Req {
            self.buf.push(0);
            self.buf.extend_from_slice(&value.to_le_bytes());
            self.argc += 1;
            self
        }
        fn str(mut self, value: &str) -> Req {
            self.buf.push(1);
            self.buf
                .extend_from_slice(&(value.len() as u32).to_le_bytes());
            self.buf.extend_from_slice(value.as_bytes());
            self.argc += 1;
            self
        }
        fn bool(mut self, value: bool) -> Req {
            self.buf.push(2);
            self.buf.push(u8::from(value));
            self.argc += 1;
            self
        }
        fn bytes(&self) -> Vec<u8> {
            let mut out = Vec::with_capacity(self.buf.len() + 4);
            out.extend_from_slice(&self.argc.to_le_bytes());
            out.extend_from_slice(&self.buf);
            out
        }
    }

    /// Copies the host's pending string of `len` bytes out of the host.
    fn take_string(len: i32) -> String {
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u8; len as usize];
        let got = unsafe { cantle_host_web_take(buf.as_mut_ptr(), buf.len()) };
        if got <= 0 {
            return String::new();
        }
        buf.truncate((got as usize).min(buf.len()));
        String::from_utf8_lossy(&buf).into_owned()
    }

    /// Builds the runtime error for an operation the host reported as failed.
    fn host_error(name: &str, span: Span) -> Signal {
        let len = unsafe { cantle_host_web(OP_TAKE_ERROR, std::ptr::null(), 0) };
        let message = take_string(len);
        if message.is_empty() {
            Signal::error(format!("`{}` failed in the browser", name), Some(span))
        } else {
            Signal::error(format!("`{}`: {}", name, message), Some(span))
        }
    }

    /// Calls an operation that returns an integer.
    fn host_int(name: &str, op: u32, req: &Req, span: Span) -> Result<i64, Signal> {
        let bytes = req.bytes();
        let result = unsafe { cantle_host_web(op, bytes.as_ptr(), bytes.len()) };
        if result == HOST_ERR {
            return Err(host_error(name, span));
        }
        Ok(result as i64)
    }

    /// Calls an operation that returns a string.
    fn host_str(name: &str, op: u32, req: &Req, span: Span) -> Result<Value, Signal> {
        let bytes = req.bytes();
        let len = unsafe { cantle_host_web(op, bytes.as_ptr(), bytes.len()) };
        if len == HOST_ERR {
            return Err(host_error(name, span));
        }
        Ok(Value::string(take_string(len)))
    }

    /// Calls an operation whose result is ignored.
    fn host_unit(name: &str, op: u32, req: &Req, span: Span) -> Result<Value, Signal> {
        host_int(name, op, req, span)?;
        Ok(Value::Unit)
    }

    fn as_bool(result: i64) -> Value {
        Value::Bool(result != 0)
    }

    /// Resolves a `handler_or_id` argument (`off_event`): a callable is looked
    /// up in the handler table, an integer is taken as an id.
    fn handler_arg(callee: &Value, name: &str, span: Span) -> Result<i64, Signal> {
        match callee {
            Value::Int(id) => Ok(*id),
            Value::Closure(_) | Value::Fn(_) | Value::Builtin(_) => Ok(handler_id(callee).unwrap_or(0)),
            other => Err(Signal::error(
                format!(
                    "`{}` expects a function or a handler id, found `{}`",
                    name,
                    other.type_name()
                ),
                Some(span),
            )),
        }
    }

    fn handler_for_on(callee: &Value, name: &str, span: Span) -> Result<i64, Signal> {
        if !is_callable(callee) {
            return Err(Signal::error(
                format!(
                    "`{}` expects a function argument, found `{}`",
                    name,
                    callee.type_name()
                ),
                Some(span),
            ));
        }
        Ok(register_handler(callee.clone()))
    }

    pub(super) fn call(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
        match name {
            // ----- DOM -----------------------------------------------------
            "std.dom.body" => {
                arg_count(name, args, 0, 0, span)?;
                host_int(name, OP_BODY, &Req::new(), span).map(Value::Int)
            }
            "std.dom.query_selector" => {
                arg_count(name, args, 1, 1, span)?;
                let selector = need_str(name, &args[0], span)?;
                let req = Req::new().int(DOCUMENT).str(&selector);
                host_int(name, OP_QUERY_SELECTOR, &req, span).map(Value::Int)
            }
            "std.dom.query_selector_in" => {
                arg_count(name, args, 2, 2, span)?;
                let root = need_int(name, &args[0], span)?;
                let selector = need_str(name, &args[1], span)?;
                let req = Req::new().int(root).str(&selector);
                host_int(name, OP_QUERY_SELECTOR, &req, span).map(Value::Int)
            }
            "std.dom.get_element_by_id" => {
                arg_count(name, args, 1, 1, span)?;
                let id = need_str(name, &args[0], span)?;
                let req = Req::new().str(&id);
                host_int(name, OP_GET_BY_ID, &req, span).map(Value::Int)
            }
            "std.dom.create_element" => {
                arg_count(name, args, 1, 1, span)?;
                let tag = need_str(name, &args[0], span)?;
                let req = Req::new().str(&tag);
                host_int(name, OP_CREATE_ELEMENT, &req, span).map(Value::Int)
            }
            "std.dom.create_text_node" => {
                arg_count(name, args, 1, 1, span)?;
                let text = need_str(name, &args[0], span)?;
                let req = Req::new().str(&text);
                host_int(name, OP_CREATE_TEXT, &req, span).map(Value::Int)
            }
            "std.dom.append_child" => {
                arg_count(name, args, 2, 2, span)?;
                let parent = need_int(name, &args[0], span)?;
                let child = need_int(name, &args[1], span)?;
                let req = Req::new().int(parent).int(child);
                host_unit(name, OP_APPEND_CHILD, &req, span)
            }
            "std.dom.remove" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_unit(name, OP_REMOVE, &req, span)
            }
            "std.dom.clear" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_unit(name, OP_CLEAR, &req, span)
            }
            "std.dom.set_text" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let text = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&text);
                host_unit(name, OP_SET_TEXT, &req, span)
            }
            "std.dom.get_text" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_str(name, OP_GET_TEXT, &req, span)
            }
            "std.dom.set_html" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let html = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&html);
                host_unit(name, OP_SET_HTML, &req, span)
            }
            "std.dom.get_html" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_str(name, OP_GET_HTML, &req, span)
            }
            "std.dom.set_attribute" => {
                arg_count(name, args, 3, 3, span)?;
                let el = need_int(name, &args[0], span)?;
                let attr = need_str(name, &args[1], span)?;
                let value = need_str(name, &args[2], span)?;
                let req = Req::new().int(el).str(&attr).str(&value);
                host_unit(name, OP_SET_ATTR, &req, span)
            }
            "std.dom.get_attribute" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let attr = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&attr);
                host_str(name, OP_GET_ATTR, &req, span)
            }
            "std.dom.remove_attribute" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let attr = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&attr);
                host_unit(name, OP_REMOVE_ATTR, &req, span)
            }
            "std.dom.add_class" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let class = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&class);
                host_unit(name, OP_ADD_CLASS, &req, span)
            }
            "std.dom.remove_class" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let class = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&class);
                host_unit(name, OP_REMOVE_CLASS, &req, span)
            }
            "std.dom.toggle_class" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let class = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&class);
                host_int(name, OP_TOGGLE_CLASS, &req, span).map(as_bool)
            }
            "std.dom.set_style" => {
                arg_count(name, args, 2, 3, span)?;
                let el = need_int(name, &args[0], span)?;
                if args.len() == 2 {
                    let css = need_str(name, &args[1], span)?;
                    let req = Req::new().int(el).str(&css);
                    host_unit(name, OP_SET_STYLE_TEXT, &req, span)
                } else {
                    let prop = need_str(name, &args[1], span)?;
                    let value = need_str(name, &args[2], span)?;
                    let req = Req::new().int(el).str(&prop).str(&value);
                    host_unit(name, OP_SET_STYLE_PROP, &req, span)
                }
            }
            "std.dom.on_event" => {
                arg_count(name, args, 3, 3, span)?;
                let el = need_int(name, &args[0], span)?;
                let event = need_str(name, &args[1], span)?;
                let id = handler_for_on(&args[2], name, span)?;
                let req = Req::new().int(el).str(&event).int(id);
                host_unit(name, OP_ON_EVENT, &req, span)
            }
            "std.dom.off_event" => {
                arg_count(name, args, 3, 3, span)?;
                let el = need_int(name, &args[0], span)?;
                let event = need_str(name, &args[1], span)?;
                let id = handler_arg(&args[2], name, span)?;
                if id == 0 {
                    return Ok(Value::Unit);
                }
                let req = Req::new().int(el).str(&event).int(id);
                host_unit(name, OP_OFF_EVENT, &req, span)
            }
            "std.dom.get_value" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_str(name, OP_GET_VALUE, &req, span)
            }
            "std.dom.set_value" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let value = need_str(name, &args[1], span)?;
                let req = Req::new().int(el).str(&value);
                host_unit(name, OP_SET_VALUE, &req, span)
            }
            "std.dom.get_checked" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_int(name, OP_GET_CHECKED, &req, span).map(as_bool)
            }
            "std.dom.set_checked" => {
                arg_count(name, args, 2, 2, span)?;
                let el = need_int(name, &args[0], span)?;
                let checked = need_bool(name, &args[1], span)?;
                let req = Req::new().int(el).bool(checked);
                host_unit(name, OP_SET_CHECKED, &req, span)
            }
            "std.dom.focus" => {
                arg_count(name, args, 1, 1, span)?;
                let el = need_int(name, &args[0], span)?;
                let req = Req::new().int(el);
                host_unit(name, OP_FOCUS, &req, span)
            }

            // ----- Web platform -------------------------------------------
            "std.web.alert" => {
                arg_count(name, args, 1, 1, span)?;
                let message = need_str(name, &args[0], span)?;
                let req = Req::new().str(&message);
                host_unit(name, OP_ALERT, &req, span)
            }
            "std.web.confirm" => {
                arg_count(name, args, 1, 1, span)?;
                let message = need_str(name, &args[0], span)?;
                let req = Req::new().str(&message);
                host_int(name, OP_CONFIRM, &req, span).map(as_bool)
            }
            "std.web.console_log" | "std.web.console_warn" | "std.web.console_error" => {
                let level = match name {
                    "std.web.console_warn" => 1,
                    "std.web.console_error" => 2,
                    _ => 0,
                };
                let mut text = String::new();
                for arg in args {
                    text.push_str(&show(arg));
                }
                let req = Req::new().int(level).str(&text);
                host_unit(name, OP_CONSOLE, &req, span)
            }
            "std.web.set_timeout" | "std.web.set_interval" => {
                arg_count(name, args, 2, 2, span)?;
                let id = handler_for_on(&args[0], name, span)?;
                let delay = need_int(name, &args[1], span)?;
                let repeat = name == "std.web.set_interval";
                let req = Req::new().int(id).int(delay).bool(repeat);
                host_int(name, OP_SET_TIMER, &req, span).map(Value::Int)
            }
            "std.web.clear_timer" => {
                arg_count(name, args, 1, 1, span)?;
                let id = need_int(name, &args[0], span)?;
                let req = Req::new().int(id);
                host_unit(name, OP_CLEAR_TIMER, &req, span)
            }
            "std.web.fetch" => {
                arg_count(name, args, 1, 4, span)?;
                let url = need_str(name, &args[0], span)?;
                let method = if args.len() > 1 {
                    need_str(name, &args[1], span)?.to_uppercase()
                } else {
                    "GET".to_string()
                };
                let body = if args.len() > 2 {
                    need_str(name, &args[2], span)?
                } else {
                    std::rc::Rc::from("")
                };
                let content_type = if args.len() > 3 {
                    need_str(name, &args[3], span)?
                } else {
                    std::rc::Rc::from("")
                };
                let req = Req::new()
                    .str(&url)
                    .str(&method)
                    .str(&body)
                    .str(&content_type);
                host_int(name, OP_FETCH, &req, span).map(Value::Int)
            }
            "std.web.poll" => {
                arg_count(name, args, 1, 1, span)?;
                let handle = need_int(name, &args[0], span)?;
                let state = host_int(name, OP_FETCH_POLL, &Req::new().int(handle), span)?;
                if state == 0 {
                    return Ok(Value::none());
                }
                if state < 0 {
                    let message = host_str(name, OP_FETCH_ERROR, &Req::new().int(handle), span)?;
                    return Ok(Value::some(Value::err(message)));
                }
                let status = host_int(name, OP_FETCH_STATUS, &Req::new().int(handle), span)?;
                let body = host_str(name, OP_FETCH_BODY, &Req::new().int(handle), span)?;
                let url = host_str(name, OP_FETCH_URL, &Req::new().int(handle), span)?;
                let ok = (200..300).contains(&status);
                let response = native_struct(
                    "Response",
                    vec![
                        ("status", Value::Int(status)),
                        ("ok", Value::Bool(ok)),
                        ("body", body),
                        ("url", url),
                    ],
                );
                Ok(Value::some(Value::ok(response)))
            }
            "std.web.local_storage_get" => {
                arg_count(name, args, 1, 1, span)?;
                let key = need_str(name, &args[0], span)?;
                host_str(name, OP_STORAGE_GET, &Req::new().str(&key), span)
            }
            "std.web.local_storage_set" => {
                arg_count(name, args, 2, 2, span)?;
                let key = need_str(name, &args[0], span)?;
                let value = need_str(name, &args[1], span)?;
                host_unit(name, OP_STORAGE_SET, &Req::new().str(&key).str(&value), span)
            }
            "std.web.local_storage_remove" => {
                arg_count(name, args, 1, 1, span)?;
                let key = need_str(name, &args[0], span)?;
                host_unit(name, OP_STORAGE_REMOVE, &Req::new().str(&key), span)
            }
            "std.web.local_storage_clear" => {
                arg_count(name, args, 0, 0, span)?;
                host_unit(name, OP_STORAGE_CLEAR, &Req::new(), span)
            }
            "std.web.location_hash" => {
                arg_count(name, args, 0, 0, span)?;
                host_str(name, OP_GET_HASH, &Req::new(), span)
            }
            "std.web.set_location_hash" => {
                arg_count(name, args, 1, 1, span)?;
                let hash = need_str(name, &args[0], span)?;
                host_unit(name, OP_SET_HASH, &Req::new().str(&hash), span)
            }
            "std.web.push_state" => {
                arg_count(name, args, 1, 1, span)?;
                let path = need_str(name, &args[0], span)?;
                host_unit(name, OP_PUSH_STATE, &Req::new().str(&path), span)
            }
            "std.web.replace_state" => {
                arg_count(name, args, 1, 1, span)?;
                let path = need_str(name, &args[0], span)?;
                host_unit(name, OP_REPLACE_STATE, &Req::new().str(&path), span)
            }
            "std.web.set_title" => {
                arg_count(name, args, 1, 1, span)?;
                let title = need_str(name, &args[0], span)?;
                host_unit(name, OP_SET_TITLE, &Req::new().str(&title), span)
            }
            "std.web.window_on_event" => {
                arg_count(name, args, 2, 2, span)?;
                let event = need_str(name, &args[0], span)?;
                let id = handler_for_on(&args[1], name, span)?;
                host_unit(name, OP_WINDOW_ON_EVENT, &Req::new().str(&event).int(id), span)
            }
            "std.web.window_off_event" => {
                arg_count(name, args, 2, 2, span)?;
                let event = need_str(name, &args[0], span)?;
                let id = handler_arg(&args[1], name, span)?;
                if id == 0 {
                    return Ok(Value::Unit);
                }
                host_unit(name, OP_WINDOW_OFF_EVENT, &Req::new().str(&event).int(id), span)
            }
            other => Err(Signal::error(
                format!("unknown function `{}`", other),
                Some(span),
            )),
        }
    }
}
