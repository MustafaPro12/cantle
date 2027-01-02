//! Built-in standard library functions (`std.*`) and built-in constructors
//! (`List::new`, `Box::new`, ...).

use std::io::Read;
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use cantle_diag::Span;

use crate::error::{EvalResult, Signal};
use crate::interp::Interpreter;
use crate::value::{show, show_nested, value_eq, Value};

/// Names of all built-in functions, including `std.*` paths and `Type::new`
/// style constructors.
pub const BUILTIN_FNS: &[&str] = &[
    "std.io.print",
    "std.io.println",
    "std.io.eprintln",
    "std.io.read_line",
    "std.io.read_to_string",
    "std.io.read_file",
    "std.io.write_file",
    "std.fs.read_string",
    "std.fs.read_to_string",
    "std.fs.write_string",
    "std.fs.exists",
    "std.env.args",
    "std.env.var",
    "std.env.cwd",
    "std.env.exit",
    "std.process.exit",
    "std.math.sqrt",
    "std.math.abs",
    "std.math.min",
    "std.math.max",
    "std.math.pow",
    "std.math.sin",
    "std.math.cos",
    "std.math.tan",
    "std.math.asin",
    "std.math.acos",
    "std.math.atan",
    "std.math.atan2",
    "std.math.floor",
    "std.math.ceil",
    "std.math.round",
    "std.math.trunc",
    "std.math.ln",
    "std.math.log10",
    "std.math.log2",
    "std.math.exp",
    "std.math.clamp",
    "std.time.now_ms",
    "std.time.now_ns",
    "std.core.panic",
    "std.core.assert",
    "std.core.todo",
    "std.core.unreachable",
    "std.core.drop",
    "std.test.assert",
    "std.test.assert_eq",
    "List::new",
    "List::filled",
    "List::from",
    "Map::new",
    "Set::new",
    "Set::from",
    "StringBuilder::new",
    "StringBuilder::from",
    "String::new",
    "String::from",
    "Box::new",
    "Shared::new",
    "Shared::downgrade",
    "Weak::upgrade",
    "Array::filled",
    "Option::Some",
    "Option::None",
    "Result::Ok",
    "Result::Err",
    "Char::from_code",
    "Int::from",
    "Float::from",
    "Int::parse",
    "Float::parse",
    "Iterator::empty",
];

/// Names of all built-in constants accepted by [`builtin_const`].
pub const BUILTIN_CONSTS: &[&str] = &[
    "std.math.PI",
    "std.math.TAU",
    "std.math.E",
    "std.math.INF",
    "std.math.INFINITY",
    "std.math.NAN",
    "std.math.MAX_INT",
    "std.math.MIN_INT",
    "Int::MAX",
    "Int::MIN",
    "Float::INFINITY",
    "Float::NAN",
    "Float::EPSILON",
    "Float::MAX",
    "Float::MIN",
];
/// All built-in function names, including the ones provided by the
/// `std.crypto`, `std.net`, `std.http`, `std.sys` and extended `std.fs`/
/// `std.io`/`std.time`/`std.env`/`std.process` modules.
pub fn builtin_fn_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = BUILTIN_FNS.to_vec();
    names.extend_from_slice(crate::crypto::FNS);
    names.extend_from_slice(crate::net::FNS);
    names.extend_from_slice(crate::http::FNS);
    names.extend_from_slice(crate::sys::SYS_FNS);
    names.extend_from_slice(crate::sys::FS_FNS);
    names.extend_from_slice(crate::sys::IO_FNS);
    names.extend_from_slice(crate::sys::TIME_FNS);
    names.extend_from_slice(crate::sys::ENV_FNS);
    names.extend_from_slice(crate::sys::PROCESS_FNS);
    names.extend_from_slice(crate::cell::FNS);
    names.extend_from_slice(crate::ui::FNS);
    names.extend_from_slice(crate::web::FNS);
    names.extend_from_slice(crate::tensor::FNS);
    names.extend_from_slice(crate::tensor::GRAD_FNS);
    names.extend_from_slice(crate::python::FNS);
    names
}

/// All built-in constant names (including the platform `std.sys.*` constants).
pub fn builtin_const_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = BUILTIN_CONSTS.to_vec();
    names.extend(crate::sys::consts().into_iter().map(|(n, _)| n));
    names
}

/// Returns true when `name` is a built-in function name.
pub fn is_builtin_fn(name: &str) -> bool {
    if BUILTIN_FNS.contains(&name) {
        return true;
    }
    builtin_fn_names().contains(&name)
}

/// Bare prelude names available without any import.
pub fn prelude_builtin(name: &str) -> Option<&'static str> {
    match name {
        "panic" => Some("std.core.panic"),
        "assert" => Some("std.core.assert"),
        "todo" => Some("std.core.todo"),
        "unreachable" => Some("std.core.unreachable"),
        "drop" => Some("std.core.drop"),
        _ => None,
    }
}

/// Standard library constants such as `std.math.PI`.
pub fn builtin_const(full: &str) -> Option<Value> {
    // `std.ui` is a namespace of functions (`use std.ui` → `ui.app(...)`).
    if full == "std.ui" {
        return Some(crate::ui::namespace());
    }
    // `std.py` is the same kind of namespace (`use std.py` → `py.eval(...)`).
    if full == "std.py" {
        return Some(crate::python::namespace());
    }
    match full {
        "std.math.PI" => Some(Value::Float(std::f64::consts::PI)),
        "std.math.TAU" => Some(Value::Float(std::f64::consts::TAU)),
        "std.math.E" => Some(Value::Float(std::f64::consts::E)),
        "std.math.INF" | "std.math.INFINITY" => Some(Value::Float(f64::INFINITY)),
        "std.math.NAN" => Some(Value::Float(f64::NAN)),
        "std.math.MAX_INT" => Some(Value::Int(i64::MAX)),
        "std.math.MIN_INT" => Some(Value::Int(i64::MIN)),
        "Int::MAX" => Some(Value::Int(i64::MAX)),
        "Int::MIN" => Some(Value::Int(i64::MIN)),
        "Float::INFINITY" => Some(Value::Float(f64::INFINITY)),
        "Float::NAN" => Some(Value::Float(f64::NAN)),
        "Float::EPSILON" => Some(Value::Float(f64::EPSILON)),
        "Float::MAX" => Some(Value::Float(f64::MAX)),
        "Float::MIN" => Some(Value::Float(f64::MIN)),
        _ => crate::sys::consts()
            .into_iter()
            .find(|(name, _)| *name == full)
            .map(|(_, v)| Value::Int(v)),
    }
}

fn arg_count(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<(), Signal> {
    let n = args.len();
    if n < min || n > max {
        let expect = if min == max {
            format!("{}", min)
        } else {
            format!("{} to {}", min, max)
        };
        return Err(Signal::error(
            format!(
                "`{}` expects {} argument(s), got {}",
                name, expect, n
            ),
            Some(span),
        ));
    }
    Ok(())
}

fn need_str(name: &str, v: &Value, span: Span) -> Result<Rc<str>, Signal> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(Signal::error(
            format!(
                "`{}` expects a String argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

fn need_int(name: &str, v: &Value, span: Span) -> Result<i64, Signal> {
    v.as_int().ok_or_else(|| {
        Signal::error(
            format!(
                "`{}` expects an Int argument, found `{}`",
                name,
                v.type_name()
            ),
            Some(span),
        )
    })
}

fn need_float(name: &str, v: &Value, span: Span) -> Result<f64, Signal> {
    match v {
        Value::Float(f) => Ok(*f),
        Value::Int(i) => Ok(*i as f64),
        other => Err(Signal::error(
            format!(
                "`{}` expects a Float argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

fn fs_read(path: &str) -> Value {
    match std::fs::read_to_string(path) {
        Ok(s) => Value::ok(Value::string(s)),
        Err(e) => Value::err(Value::string(format!("{}: {}", path, e))),
    }
}

fn fs_write(path: &str, content: &str) -> Value {
    match std::fs::write(path, content) {
        Ok(()) => Value::ok(Value::Unit),
        Err(e) => Value::err(Value::string(format!("{}: {}", path, e))),
    }
}

/// Writes `bytes` to standard output (or standard error).
///
/// Native builds write to the process's own streams. On wasm there are no
/// streams: the bytes go to the host through `cantle_host_write`, so a host
/// such as the browser playground can capture, print or discard them.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_stream(bytes: &[u8], to_stderr: bool) {
    if to_stderr {
        let stderr = std::io::stderr();
        let mut h = stderr.lock();
        let _ = h.write_all(bytes);
        let _ = h.flush();
    } else {
        let stdout = std::io::stdout();
        let mut h = stdout.lock();
        let _ = h.write_all(bytes);
        let _ = h.flush();
    }
}

/// On wasm output is handed to the host (see [`write_stream`]'s native twin).
#[cfg(target_arch = "wasm32")]
pub(crate) fn write_stream(bytes: &[u8], to_stderr: bool) {
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Host hook: consumes `len` bytes at `ptr`; `stream` is 0 for stdout
        /// and 1 for stderr. A host that defines the symbol itself (the
        /// playground does) captures it; otherwise it is an import.
        fn cantle_host_write(ptr: *const u8, len: usize, stream: u32);
    }
    unsafe { cantle_host_write(bytes.as_ptr(), bytes.len(), u32::from(to_stderr)) }
}

/// Milliseconds since the Unix epoch.
#[cfg(not(target_arch = "wasm32"))]
fn now_ms(span: Span) -> Result<i64, Signal> {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Signal::error(format!("system clock error: {}", e), Some(span)))?;
    Ok(d.as_millis() as i64)
}

/// Nanoseconds since the Unix epoch.
#[cfg(not(target_arch = "wasm32"))]
fn now_ns(span: Span) -> Result<i64, Signal> {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Signal::error(format!("system clock error: {}", e), Some(span)))?;
    Ok(d.as_nanos() as i64)
}

/// On wasm the clock comes from the host (`Date.now()`).
#[cfg(target_arch = "wasm32")]
fn now_ms(_span: Span) -> Result<i64, Signal> {
    Ok(host_now_ms() as i64)
}

/// On wasm `now_ns` is the host's millisecond clock with sub-millisecond
/// resolution no finer than a millisecond (the browser does not expose more).
#[cfg(target_arch = "wasm32")]
fn now_ns(_span: Span) -> Result<i64, Signal> {
    Ok((host_now_ms() * 1_000_000.0) as i64)
}

/// Host hook: milliseconds since the Unix epoch.
#[cfg(target_arch = "wasm32")]
fn host_now_ms() -> f64 {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn cantle_host_now_ms() -> f64;
    }
    unsafe { cantle_host_now_ms() }
}

impl Interpreter {
    /// Calls a built-in function by its canonical name.
    pub fn builtin_call(&mut self, name: &str, args: Vec<Value>, span: Span) -> EvalResult {
        if name.starts_with("std.crypto.") {
            return crate::crypto::call(name, &args, span);
        }
        if name.starts_with("std.net.") {
            return crate::net::call(name, &args, span);
        }
        if name.starts_with("std.http.") {
            return crate::http::call(self, name, &args, span);
        }
        if name.starts_with("std.ui.") {
            return crate::ui::call(self, name, &args, span);
        }
        if name.starts_with("std.sys.") {
            return crate::sys::call(name, &args, span);
        }
        if crate::sys::FS_FNS.contains(&name) {
            return crate::sys::call_fs(name, &args, span);
        }
        if crate::sys::IO_FNS.contains(&name) {
            return crate::sys::call_io(name, &args, span);
        }
        if crate::sys::TIME_FNS.contains(&name) {
            return crate::sys::call_time(name, &args, span);
        }
        if crate::sys::ENV_FNS.contains(&name) {
            return crate::sys::call_env(name, &args, span);
        }
        if crate::sys::PROCESS_FNS.contains(&name) {
            return crate::sys::call_process(name, &args, span);
        }
        if name.starts_with("std.cell.") {
            return crate::cell::call(name, &args, span);
        }
        if name.starts_with("std.dom.") || name.starts_with("std.web.") {
            return crate::web::call(name, &args, span);
        }
        if name.starts_with("std.tensor.") || name.starts_with("std.grad.") {
            return crate::tensor::call(self, name, &args, span);
        }
        if name.starts_with("std.py.") {
            return crate::python::call(self, name, &args, span);
        }
        match name {
            "std.io.print" | "std.io.println" | "std.io.eprintln" => {
                let mut s = String::new();
                for a in &args {
                    s.push_str(&show(a));
                }
                if name != "std.io.print" {
                    s.push('\n');
                }
                write_stream(s.as_bytes(), name == "std.io.eprintln");
                Ok(Value::Unit)
            }
            "std.io.read_line" => {
                arg_count(name, &args, 0, 0, span)?;
                let mut line = String::new();
                match std::io::stdin().read_line(&mut line) {
                    Ok(0) => Ok(Value::none()),
                    Ok(_) => {
                        while line.ends_with('\n') || line.ends_with('\r') {
                            line.pop();
                        }
                        Ok(Value::some(Value::string(line)))
                    }
                    Err(e) => Err(Signal::error(
                        format!("failed to read from standard input: {}", e),
                        Some(span),
                    )),
                }
            }
            "std.io.read_to_string" | "std.fs.read_to_string" => {
                arg_count(name, &args, 0, 0, span)?;
                let mut s = String::new();
                match std::io::stdin().read_to_string(&mut s) {
                    Ok(_) => Ok(Value::ok(Value::string(s))),
                    Err(e) => Ok(Value::err(Value::string(e.to_string()))),
                }
            }
            "std.io.read_file" | "std.fs.read_string" => {
                arg_count(name, &args, 1, 1, span)?;
                let p = need_str(name, &args[0], span)?;
                Ok(fs_read(&p))
            }
            "std.io.write_file" | "std.fs.write_string" => {
                arg_count(name, &args, 2, 2, span)?;
                let p = need_str(name, &args[0], span)?;
                let c = need_str(name, &args[1], span)?;
                Ok(fs_write(&p, &c))
            }
            "std.fs.exists" => {
                arg_count(name, &args, 1, 1, span)?;
                let p = need_str(name, &args[0], span)?;
                Ok(Value::Bool(std::path::Path::new(&*p).exists()))
            }
            "std.env.args" => {
                arg_count(name, &args, 0, 0, span)?;
                Ok(Value::list(
                    self.args
                        .clone()
                        .into_iter()
                        .map(Value::string)
                        .collect(),
                ))
            }
            "std.env.var" => {
                arg_count(name, &args, 1, 1, span)?;
                let k = need_str(name, &args[0], span)?;
                match std::env::var(&*k) {
                    Ok(v) => Ok(Value::some(Value::string(v))),
                    Err(_) => Ok(Value::none()),
                }
            }
            "std.env.cwd" => {
                arg_count(name, &args, 0, 0, span)?;
                match std::env::current_dir() {
                    Ok(p) => Ok(Value::string(p.display().to_string())),
                    Err(e) => Err(Signal::error(
                        format!("cannot read current directory: {}", e),
                        Some(span),
                    )),
                }
            }
            "std.env.exit" | "std.process.exit" => {
                arg_count(name, &args, 1, 1, span)?;
                let code = need_int(name, &args[0], span)?;
                if !(0..=255).contains(&code) {
                    return Err(Signal::error(
                        format!("exit code {} is outside the range 0..=255", code),
                        Some(span),
                    ));
                }
                Err(Signal::Exit(code as i32))
            }
            "std.math.sqrt" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::Float(need_float(name, &args[0], span)?.sqrt()))
            }
            "std.math.abs" => {
                arg_count(name, &args, 1, 1, span)?;
                match &args[0] {
                    Value::Int(i) => i
                        .checked_abs()
                        .map(Value::Int)
                        .ok_or_else(|| Signal::panic("attempt to negate with overflow", Some(span))),
                    Value::Float(f) => Ok(Value::Float(f.abs())),
                    other => Err(Signal::error(
                        format!(
                            "`{}` expects Int or Float, found `{}`",
                            name,
                            other.type_name()
                        ),
                        Some(span),
                    )),
                }
            }
            "std.math.min" | "std.math.max" => {
                arg_count(name, &args, 2, 2, span)?;
                let is_min = name == "std.math.min";
                match (&args[0], &args[1]) {
                    (Value::Int(a), Value::Int(b)) => {
                        Ok(Value::Int(if is_min { *a.min(b) } else { *a.max(b) }))
                    }
                    _ => {
                        let a = need_float(name, &args[0], span)?;
                        let b = need_float(name, &args[1], span)?;
                        Ok(Value::Float(if is_min { a.min(b) } else { a.max(b) }))
                    }
                }
            }
            "std.math.clamp" => {
                arg_count(name, &args, 3, 3, span)?;
                match (&args[0], &args[1], &args[2]) {
                    (Value::Int(x), Value::Int(lo), Value::Int(hi)) => {
                        if lo > hi {
                            return Err(Signal::error(
                                "`std.math.clamp` called with min > max",
                                Some(span),
                            ));
                        }
                        Ok(Value::Int((*x).clamp(*lo, *hi)))
                    }
                    _ => {
                        let x = need_float(name, &args[0], span)?;
                        let lo = need_float(name, &args[1], span)?;
                        let hi = need_float(name, &args[2], span)?;
                        if lo > hi {
                            return Err(Signal::error(
                                "`std.math.clamp` called with min > max",
                                Some(span),
                            ));
                        }
                        Ok(Value::Float(if x < lo { lo } else if x > hi { hi } else { x }))
                    }
                }
            }
            "std.math.pow" => {
                arg_count(name, &args, 2, 2, span)?;
                match (&args[0], &args[1]) {
                    (Value::Int(a), Value::Int(b)) => {
                        if *b < 0 {
                            return Ok(Value::Float((*a as f64).powf(*b as f64)));
                        }
                        match a.checked_pow(*b as u32) {
                            Some(v) => Ok(Value::Int(v)),
                            None => Err(Signal::panic("attempt to multiply with overflow", Some(span))),
                        }
                    }
                    _ => {
                        let a = need_float(name, &args[0], span)?;
                        let b = need_float(name, &args[1], span)?;
                        Ok(Value::Float(a.powf(b)))
                    }
                }
            }
            "std.math.sin" => unary_float(name, &args, span, f64::sin),
            "std.math.cos" => unary_float(name, &args, span, f64::cos),
            "std.math.tan" => unary_float(name, &args, span, f64::tan),
            "std.math.asin" => unary_float(name, &args, span, f64::asin),
            "std.math.acos" => unary_float(name, &args, span, f64::acos),
            "std.math.atan" => unary_float(name, &args, span, f64::atan),
            "std.math.floor" => unary_float(name, &args, span, f64::floor),
            "std.math.ceil" => unary_float(name, &args, span, f64::ceil),
            "std.math.round" => unary_float(name, &args, span, f64::round),
            "std.math.trunc" => unary_float(name, &args, span, f64::trunc),
            "std.math.ln" => unary_float(name, &args, span, f64::ln),
            "std.math.log10" => unary_float(name, &args, span, f64::log10),
            "std.math.log2" => unary_float(name, &args, span, f64::log2),
            "std.math.exp" => unary_float(name, &args, span, f64::exp),
            "std.math.atan2" => {
                arg_count(name, &args, 2, 2, span)?;
                let y = need_float(name, &args[0], span)?;
                let x = need_float(name, &args[1], span)?;
                Ok(Value::Float(y.atan2(x)))
            }
            "std.time.now_ms" => {
                arg_count(name, &args, 0, 0, span)?;
                Ok(Value::Int(now_ms(span)?))
            }
            "std.time.now_ns" => {
                arg_count(name, &args, 0, 0, span)?;
                Ok(Value::Int(now_ns(span)?))
            }
            "std.core.panic" => {
                arg_count(name, &args, 1, 1, span)?;
                Err(Signal::panic(show(&args[0]), Some(span)))
            }
            "std.core.assert" | "std.test.assert" => {
                arg_count(name, &args, 1, 2, span)?;
                let ok = args[0].as_bool().ok_or_else(|| {
                    Signal::error(
                        format!(
                            "`assert` condition must be Bool, found `{}`",
                            args[0].type_name()
                        ),
                        Some(span),
                    )
                })?;
                if ok {
                    Ok(Value::Unit)
                } else {
                    let msg = if args.len() > 1 {
                        format!("assertion failed: {}", show(&args[1]))
                    } else {
                        "assertion failed".to_string()
                    };
                    Err(Signal::panic(msg, Some(span)))
                }
            }
            "std.test.assert_eq" => {
                arg_count(name, &args, 2, 3, span)?;
                if value_eq(&args[0], &args[1]) {
                    Ok(Value::Unit)
                } else {
                    let mut msg = format!(
                        "assertion failed: left == right\n  left:  {}\n  right: {}",
                        show_nested(&args[0]),
                        show_nested(&args[1])
                    );
                    if args.len() > 2 {
                        msg.push_str(&format!("\n  message: {}", show(&args[2])));
                    }
                    Err(Signal::panic(msg, Some(span)))
                }
            }
            "std.core.todo" => {
                arg_count(name, &args, 0, 1, span)?;
                let msg = if args.is_empty() {
                    "not yet implemented".to_string()
                } else {
                    format!("not yet implemented: {}", show(&args[0]))
                };
                Err(Signal::panic(msg, Some(span)))
            }
            "std.core.unreachable" => {
                arg_count(name, &args, 0, 0, span)?;
                Err(Signal::panic("entered unreachable code", Some(span)))
            }
            "std.core.drop" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::Unit)
            }
            "List::new" | "Map::new" | "Set::new" | "Iterator::empty" => {
                arg_count(name, &args, 0, 0, span)?;
                match name {
                    "List::new" | "Iterator::empty" => Ok(Value::list(Vec::new())),
                    "Map::new" => Ok(Value::map(Vec::new())),
                    _ => Ok(Value::set(Vec::new())),
                }
            }
            "List::filled" | "Array::filled" => {
                arg_count(name, &args, 2, 2, span)?;
                let count = need_int(name, &args[1], span)?;
                if count < 0 {
                    return Err(Signal::panic(
                        format!("negative array repeat count {}", count),
                        Some(span),
                    ));
                }
                let mut items = Vec::new();
                for _ in 0..count {
                    items.push(args[0].clone());
                }
                Ok(Value::list(items))
            }
            "List::from" => {
                arg_count(name, &args, 1, 1, span)?;
                let items = self.iterable_items(&args[0], span)?;
                Ok(Value::list(items))
            }
            "Set::from" => {
                arg_count(name, &args, 1, 1, span)?;
                let items = self.iterable_items(&args[0], span)?;
                let mut out: Vec<Value> = Vec::new();
                for it in items {
                    if !out.iter().any(|x| value_eq(x, &it)) {
                        out.push(it);
                    }
                }
                Ok(Value::set(out))
            }
            "StringBuilder::new" => {
                arg_count(name, &args, 0, 0, span)?;
                Ok(Value::StrBuilder(Rc::new(String::new())))
            }
            "StringBuilder::from" => {
                arg_count(name, &args, 1, 1, span)?;
                let s = need_str(name, &args[0], span)?;
                Ok(Value::StrBuilder(Rc::new(s.to_string())))
            }
            "String::new" => {
                arg_count(name, &args, 0, 0, span)?;
                Ok(Value::string(String::new()))
            }
            "String::from" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::string(show(&args[0])))
            }
            "Box::new" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::Boxed(Rc::new(args[0].clone())))
            }
            "Shared::new" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::Shared(Rc::new(args[0].clone())))
            }
            "Shared::downgrade" => {
                arg_count(name, &args, 1, 1, span)?;
                match &args[0] {
                    Value::Shared(rc) => Ok(Value::Weak(Rc::downgrade(rc))),
                    other => Err(Signal::error(
                        format!(
                            "`Shared::downgrade` expects a Shared value, found `{}`",
                            other.type_name()
                        ),
                        Some(span),
                    )),
                }
            }
            "Weak::upgrade" => {
                arg_count(name, &args, 1, 1, span)?;
                match &args[0] {
                    Value::Weak(w) => match w.upgrade() {
                        Some(rc) => Ok(Value::some(Value::Shared(rc))),
                        None => Ok(Value::none()),
                    },
                    other => Err(Signal::error(
                        format!(
                            "`Weak::upgrade` expects a Weak value, found `{}`",
                            other.type_name()
                        ),
                        Some(span),
                    )),
                }
            }
            "Option::Some" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::some(args[0].clone()))
            }
            "Option::None" => {
                arg_count(name, &args, 0, 0, span)?;
                Ok(Value::none())
            }
            "Result::Ok" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::ok(args[0].clone()))
            }
            "Result::Err" => {
                arg_count(name, &args, 1, 1, span)?;
                Ok(Value::err(args[0].clone()))
            }
            "Char::from_code" => {
                arg_count(name, &args, 1, 1, span)?;
                let code = need_int(name, &args[0], span)?;
                let c = u32::try_from(code)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| {
                        Signal::error(
                            format!("{} is not a valid Unicode scalar value", code),
                            Some(span),
                        )
                    })?;
                Ok(Value::Char(c))
            }
            "Int::from" => {
                arg_count(name, &args, 1, 1, span)?;
                match &args[0] {
                    Value::Int(i) => Ok(Value::Int(*i)),
                    Value::Float(f) => Ok(Value::Int(*f as i64)),
                    Value::Char(c) => Ok(Value::Int(*c as i64)),
                    Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
                    Value::Str(s) => s.trim().parse::<i64>().map(Value::Int).map_err(|_| {
                        Signal::error(format!("cannot parse `{}` as Int", s), Some(span))
                    }),
                    other => Err(Signal::error(
                        format!("cannot convert `{}` to Int", other.type_name()),
                        Some(span),
                    )),
                }
            }
            "Float::from" => {
                arg_count(name, &args, 1, 1, span)?;
                match &args[0] {
                    Value::Int(i) => Ok(Value::Float(*i as f64)),
                    Value::Float(f) => Ok(Value::Float(*f)),
                    Value::Str(s) => s.trim().parse::<f64>().map(Value::Float).map_err(|_| {
                        Signal::error(format!("cannot parse `{}` as Float", s), Some(span))
                    }),
                    other => Err(Signal::error(
                        format!("cannot convert `{}` to Float", other.type_name()),
                        Some(span),
                    )),
                }
            }
            "Int::parse" => {
                arg_count(name, &args, 1, 1, span)?;
                let s = need_str(name, &args[0], span)?;
                match s.trim().parse::<i64>() {
                    Ok(v) => Ok(Value::some(Value::Int(v))),
                    Err(_) => Ok(Value::none()),
                }
            }
            "Float::parse" => {
                arg_count(name, &args, 1, 1, span)?;
                let s = need_str(name, &args[0], span)?;
                match s.trim().parse::<f64>() {
                    Ok(v) => Ok(Value::some(Value::Float(v))),
                    Err(_) => Ok(Value::none()),
                }
            }
            other => Err(Signal::error(
                format!("unknown built-in function `{}`", other),
                Some(span),
            )),
        }
    }
}

fn unary_float(
    name: &str,
    args: &[Value],
    span: Span,
    f: fn(f64) -> f64,
) -> Result<Value, Signal> {
    arg_count(name, args, 1, 1, span)?;
    let x = need_float(name, &args[0], span)?;
    Ok(Value::Float(f(x)))
}
