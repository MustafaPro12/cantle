//! `std.cell`: a shared, mutable box for state that outlives a single call.
//!
//! Closures in Cantle capture variables by value, so a counter, cache or table
//! kept in a captured local is copied on every call and changes are lost. A
//! `Cell` is a reference-counted handle with interior mutability: every copy
//! of the handle refers to the same storage, so request handlers and other
//! callbacks can share in-memory state:
//!
//! ```text
//! let hits = std.cell.new(0)
//! app.get("/count", |req| {
//!     let n = hits.update(|c| c + 1)
//!     std.http.text("{n}")
//! })
//! ```
use std::cell::RefCell;
use std::rc::Rc;
use cantle_diag::Span;
use crate::error::Signal;
use crate::interp::Interpreter;
use crate::native::{arg_count, NativeObj};
use crate::value::Value;
/// Canonical built-in names provided by this module.
pub const FNS: &[&str] = &["std.cell.new"];
/// Dispatches a `std.cell.*` call.
pub fn call(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.cell.new" => {
            arg_count(name, args, 1, 1, span)?;
            let obj = NativeObj::Cell(RefCell::new(args[0].clone()));
            Ok(Value::Native(Rc::new(obj)))
        }
        other => Err(Signal::error(
            format!("unknown function `{}`", other),
            Some(span),
        )),
    }
}
/// Dispatches `cell.get()`, `cell.set(value)` and `cell.update(fn)`.
///
/// The cell is never borrowed while user code runs: `update` reads the
/// current value, calls the closure with it, and stores the result, so a
/// closure may read or update the same cell again without a borrow error.
pub fn method(
    interp: &mut Interpreter,
    cell: &RefCell<Value>,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<Value, Signal> {
    match name {
        "get" => {
            arg_count(name, args, 0, 0, span)?;
            let current = cell.borrow().clone();
            Ok(current)
        }
        "set" | "swap" => {
            arg_count(name, args, 1, 1, span)?;
            Ok(cell.replace(args[0].clone()))
        }
        "update" | "modify" => {
            arg_count(name, args, 1, 1, span)?;
            let callee = args[0].clone();
            let current = cell.borrow().clone();
            let next = interp.call_callable(callee, vec![current], span)?;
            cell.replace(next.clone());
            Ok(next)
        }
        other => Err(Signal::error(
            format!(
                "`Cell` has no method `{}` (available: get, set, update)",
                other
            ),
            Some(span),
        )),
    }
}
