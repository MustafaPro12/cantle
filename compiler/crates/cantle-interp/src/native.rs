//! Native resource handles and shared helpers for the `std.*` modules.
//!
//! Handles (sockets, HTTP servers) are heap objects owned by the interpreter
//! and wrapped in [`Value::Native`]. They behave like opaque values: they can
//! be copied and passed around, they compare equal only when they refer to the
//! same handle, and their methods are dispatched by [`method`].

use std::cell::RefCell;
use std::rc::Rc;

use cantle_diag::Span;

use crate::error::Signal;
use crate::interp::{Interpreter, MethodOut};
use crate::value::Value;

// ---------------------------------------------------------------------------
// argument helpers shared by the std modules
// ---------------------------------------------------------------------------

/// Checks that `args` has between `min` and `max` arguments.
pub fn arg_count(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<(), Signal> {
    let n = args.len();
    if n < min || n > max {
        let expect = if min == max {
            format!("{}", min)
        } else {
            format!("{} to {}", min, max)
        };
        return Err(Signal::error(
            format!("`{}` expects {} argument(s), got {}", name, expect, n),
            Some(span),
        ));
    }
    Ok(())
}

/// Requires a `String` argument.
pub fn need_str(name: &str, v: &Value, span: Span) -> Result<Rc<str>, Signal> {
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

/// Requires an `Int` argument.
pub fn need_int(name: &str, v: &Value, span: Span) -> Result<i64, Signal> {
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

/// Requires a `Float` or `Int` argument.
pub fn need_float(name: &str, v: &Value, span: Span) -> Result<f64, Signal> {
    v.as_float().ok_or_else(|| {
        Signal::error(
            format!(
                "`{}` expects a Float argument, found `{}`",
                name,
                v.type_name()
            ),
            Some(span),
        )
    })
}

/// Requires a `Bool` argument.
pub fn need_bool(name: &str, v: &Value, span: Span) -> Result<bool, Signal> {
    v.as_bool().ok_or_else(|| {
        Signal::error(
            format!(
                "`{}` expects a Bool argument, found `{}`",
                name,
                v.type_name()
            ),
            Some(span),
        )
    })
}

/// Requires a byte sequence: either a `String` (its UTF-8 bytes) or a
/// `List<Int>` whose elements are in `0..=255`.
pub fn need_bytes(name: &str, v: &Value, span: Span) -> Result<Vec<u8>, Signal> {
    match v.deref_ref() {
        Value::Str(s) => Ok(s.as_bytes().to_vec()),
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                match item {
                    Value::Int(n) if (0..=255).contains(n) => out.push(*n as u8),
                    Value::Int(n) => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: byte at index {} is {}, but bytes must be in 0..=255",
                                name, i, n
                            ),
                            Some(span),
                        ))
                    }
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: byte at index {} must be an Int, found `{}`",
                                name,
                                i,
                                other.type_name()
                            ),
                            Some(span),
                        ))
                    }
                }
            }
            Ok(out)
        }
        other => Err(Signal::error(
            format!(
                "`{}` expects a String or a List<Int> of bytes, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Requires a `List` argument.
pub fn need_list<'a>(name: &str, v: &'a Value, span: Span) -> Result<&'a Rc<Vec<Value>>, Signal> {
    match v.deref_ref() {
        Value::List(items) => Ok(items),
        other => Err(Signal::error(
            format!(
                "`{}` expects a List argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Requires a `Map` argument with `String` keys and `String` values, returning
/// its entries in insertion order.
pub fn need_string_map(name: &str, v: &Value, span: Span) -> Result<Vec<(String, String)>, Signal> {
    match v.deref_ref() {
        Value::Map(entries) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, val) in entries.iter() {
                let key = match k {
                    Value::Str(s) => s.to_string(),
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: map keys must be Strings, found `{}`",
                                name,
                                other.type_name()
                            ),
                            Some(span),
                        ))
                    }
                };
                let value = match val {
                    Value::Str(s) => s.to_string(),
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: map value for key `{}` must be a String, found `{}`",
                                name,
                                key,
                                other.type_name()
                            ),
                            Some(span),
                        ))
                    }
                };
                out.push((key, value));
            }
            Ok(out)
        }
        other => Err(Signal::error(
            format!(
                "`{}` expects a Map argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Builds a `Map` with `String` keys and `String` values.
pub fn string_map(entries: Vec<(String, String)>) -> Value {
    Value::map(
        entries
            .into_iter()
            .map(|(k, v)| (Value::string(k), Value::string(v)))
            .collect(),
    )
}

/// Builds a `Struct` value with the given type name and fields.
pub fn native_struct(name: &str, fields: Vec<(&str, Value)>) -> Value {
    Value::Struct(Rc::new(crate::value::StructVal {
        name: Rc::from(name),
        fields: fields
            .into_iter()
            .map(|(n, v)| (Rc::from(n), v))
            .collect(),
    }))
}

/// Converts an OS error into a stable English message.
pub fn io_error(context: &str, e: &std::io::Error) -> String {
    format!("{}: {}", context, e)
}

// ---------------------------------------------------------------------------
// native handles
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
pub use real::*;

#[cfg(target_arch = "wasm32")]
pub use stub::*;

/// Text shown for a native handle: tensors print their shape and data, other
/// handles print as `<TypeName>`.
pub fn show(obj: &NativeObj) -> String {
    crate::tensor::show(obj)
}

/// Equality of two native handles: tensors compare by shape and data, other
/// handles compare by identity.
pub fn value_eq(a: &Rc<NativeObj>, b: &Rc<NativeObj>) -> bool {
    crate::tensor::value_eq(a, b)
}

#[cfg(not(target_arch = "wasm32"))]
mod real {
    use super::*;
    use std::net::{TcpListener, TcpStream, UdpSocket};

    /// State of an open TCP connection: the socket (after `close()` it is
    /// `None`) and bytes read ahead by `read_line`.
    #[derive(Debug)]
    pub struct TcpStreamState {
        pub stream: Option<TcpStream>,
        pub buf: Vec<u8>,
    }

    /// A native resource owned by the interpreter.
    #[derive(Debug)]
    pub enum NativeObj {
        TcpListener(RefCell<Option<TcpListener>>),
        TcpStream(RefCell<TcpStreamState>),
        UdpSocket(RefCell<Option<UdpSocket>>),
        HttpServer(crate::http::ServerState),
        Cell(RefCell<Value>),
        Tensor(Rc<crate::tensor::Tensor>),
    }

    /// Type name of a native handle (used by `type_name()` and diagnostics).
    pub fn type_name(obj: &NativeObj) -> &'static str {
        match obj {
            NativeObj::TcpListener(_) => "TcpListener",
            NativeObj::TcpStream(_) => "TcpStream",
            NativeObj::UdpSocket(_) => "UdpSocket",
            NativeObj::HttpServer(_) => "HttpServer",
            NativeObj::Cell(_) => "Cell",
            NativeObj::Tensor(_) => "Tensor",
        }
    }

    /// Dispatches a method call on a native handle.
    pub fn method(
        interp: &mut Interpreter,
        obj: &Rc<NativeObj>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |value: Value| MethodOut {
            value,
            updated_recv: None,
        };
        match &**obj {
            NativeObj::TcpListener(cell) => crate::net::listener_method(cell, name, &args, span).map(plain),
            NativeObj::TcpStream(cell) => crate::net::stream_method(cell, name, &args, span).map(plain),
            NativeObj::UdpSocket(cell) => crate::net::udp_method(cell, name, &args, span).map(plain),
            NativeObj::HttpServer(_) => crate::http::server_method(interp, obj, name, &args, span),
            NativeObj::Cell(cell) => crate::cell::method(interp, cell, name, &args, span).map(plain),
            NativeObj::Tensor(t) => crate::tensor::method(interp, t, name, &args, span),
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod stub {
    use super::*;

    /// On wasm there are no operating-system sockets yet. `Cell` (`std.cell`)
    /// is plain memory and behaves the same on every target.
    #[derive(Debug)]
    pub enum NativeObj {
        Cell(RefCell<Value>),
        Tensor(Rc<crate::tensor::Tensor>),
    }

    pub fn type_name(obj: &NativeObj) -> &'static str {
        match obj {
            NativeObj::Cell(_) => "Cell",
            NativeObj::Tensor(_) => "Tensor",
        }
    }

    pub fn method(
        interp: &mut Interpreter,
        obj: &Rc<NativeObj>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |value: Value| MethodOut {
            value,
            updated_recv: None,
        };
        match &**obj {
            NativeObj::Cell(cell) => crate::cell::method(interp, cell, name, &args, span).map(plain),
            NativeObj::Tensor(t) => crate::tensor::method(interp, t, name, &args, span),
        }
    }
}
