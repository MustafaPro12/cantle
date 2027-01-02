//! Built-in methods on primitive and standard library types.
//!
//! Mutating methods return the updated receiver in `MethodOut::updated_recv`;
//! the caller writes it back into the receiver's place (so mutating an
//! immutable binding is a runtime error).

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use cantle_diag::Span;

use crate::error::Signal;
use crate::interp::{Interpreter, MethodOut};
use crate::value::{show, show_nested, value_cmp, value_eq, IterState, Value};

fn arity(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<(), Signal> {
    let n = args.len();
    if n < min || n > max {
        let expect = if min == max {
            format!("{}", min)
        } else {
            format!("{} to {}", min, max)
        };
        return Err(Signal::error(
            format!("method `{}` expects {} argument(s), got {}", name, expect, n),
            Some(span),
        ));
    }
    Ok(())
}

fn as_string(name: &str, v: &Value, span: Span) -> Result<Rc<str>, Signal> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(Signal::error(
            format!(
                "method `{}` expects a String argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

fn as_int(name: &str, v: &Value, span: Span) -> Result<i64, Signal> {
    v.as_int().ok_or_else(|| {
        Signal::error(
            format!(
                "method `{}` expects an Int argument, found `{}`",
                name,
                v.type_name()
            ),
            Some(span),
        )
    })
}

fn as_float(name: &str, v: &Value, span: Span) -> Result<f64, Signal> {
    match v {
        Value::Float(f) => Ok(*f),
        Value::Int(i) => Ok(*i as f64),
        other => Err(Signal::error(
            format!(
                "method `{}` expects a Float argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

fn as_bool(name: &str, v: &Value, span: Span) -> Result<bool, Signal> {
    v.as_bool().ok_or_else(|| {
        Signal::error(
            format!(
                "method `{}` expects a Bool argument, found `{}`",
                name,
                v.type_name()
            ),
            Some(span),
        )
    })
}

/// Splits an `Option` value into `(is_some, payload)`.
fn option_parts(v: &Value) -> Option<(bool, Option<Value>)> {
    let e = v.as_enum()?;
    if &*e.enum_name != "Option" {
        return None;
    }
    match &e.payload {
        crate::value::EnumPayload::Unit => Some((&*e.variant == "Some", None)),
        crate::value::EnumPayload::Tuple(items) => {
            Some((&*e.variant == "Some", items.first().cloned()))
        }
        crate::value::EnumPayload::Struct(_) => None,
    }
}

/// Splits a `Result` value into `(is_ok, payload)`.
fn result_parts(v: &Value) -> Option<(bool, Option<Value>)> {
    let e = v.as_enum()?;
    if &*e.enum_name != "Result" {
        return None;
    }
    match &e.payload {
        crate::value::EnumPayload::Unit => Some((&*e.variant == "Ok", None)),
        crate::value::EnumPayload::Tuple(items) => {
            Some((&*e.variant == "Ok", items.first().cloned()))
        }
        crate::value::EnumPayload::Struct(_) => None,
    }
}

impl Interpreter {
    /// Dispatches a built-in method call on `recv`.
    pub fn builtin_method(
        &mut self,
        recv: Value,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        // Methods that belong to the pointer-like wrappers themselves are
        // handled before seeing through `Shared`/`Weak`/`Box`.
        match &recv {
            Value::Shared(rc) => match name {
                "get" | "deref" => {
                    arity(name, &args, 0, 0, span)?;
                    return Ok(MethodOut {
                        value: (**rc).clone(),
                        updated_recv: None,
                    });
                }
                "strong_count" => {
                    arity(name, &args, 0, 0, span)?;
                    // The receiver is a temporary clone made for this call, so
                    // it is not one of the user's handles.
                    return Ok(MethodOut {
                        value: Value::Int(Rc::strong_count(rc).saturating_sub(1) as i64),
                        updated_recv: None,
                    });
                }
                "clone" => {
                    arity(name, &args, 0, 0, span)?;
                    return Ok(MethodOut {
                        value: recv.clone(),
                        updated_recv: None,
                    });
                }
                _ => {}
            },
            Value::Weak(w) => match name {
                "upgrade" => {
                    arity(name, &args, 0, 0, span)?;
                    let value = match w.upgrade() {
                        Some(rc) => Value::some(Value::Shared(rc)),
                        None => Value::none(),
                    };
                    return Ok(MethodOut {
                        value,
                        updated_recv: None,
                    });
                }
                "strong_count" => {
                    arity(name, &args, 0, 0, span)?;
                    return Ok(MethodOut {
                        value: Value::Int(w.strong_count() as i64),
                        updated_recv: None,
                    });
                }
                "clone" => {
                    arity(name, &args, 0, 0, span)?;
                    return Ok(MethodOut {
                        value: recv.clone(),
                        updated_recv: None,
                    });
                }
                _ => {}
            },
            Value::Boxed(rc) => {
                if name == "get" || name == "deref" {
                    arity(name, &args, 0, 0, span)?;
                    return Ok(MethodOut {
                        value: (**rc).clone(),
                        updated_recv: None,
                    });
                }
            }
            _ => {}
        }
        // See through Box / Shared layers.
        // The receiver is moved into `method_on` (no clone), so a container
        // receiver whose slot was emptied for this call is the only owner and
        // `Rc::make_mut` inside the list/map/set/string-builder methods can
        // update it in place instead of copying it.
        let (inner, boxed, shared) = match recv {
            Value::Boxed(b) => ((*b).clone(), true, false),
            Value::Shared(s) => ((*s).clone(), false, true),
            other => (other, false, false),
        };
        let out = self.method_on(inner, name, args, span)?;
        let mut updated = out.updated_recv;
        if shared && updated.is_some() {
            return Err(Signal::error(
                format!("cannot call mutating method `{}` on a `Shared` value", name),
                Some(span),
            ));
        }
        if boxed {
            updated = updated.map(|u| Value::Boxed(Rc::new(u)));
        }
        Ok(MethodOut {
            value: out.value,
            updated_recv: updated,
        })
    }

    fn method_on(
        &mut self,
        recv: Value,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| Ok(MethodOut {
            value: v,
            updated_recv: None,
        });
        match recv {
            Value::Str(s) => self.string_method(s, name, args, span),
            Value::Char(c) => self.char_method(c, name, args, span),
            Value::Int(i) => self.int_method(i, name, args, span),
            Value::Float(f) => self.float_method(f, name, args, span),
            Value::List(items) => self.list_method(items, name, args, span),
            Value::Map(entries) => self.map_method(entries, name, args, span),
            Value::Set(items) => self.set_method(items, name, args, span),
            Value::Range(r) => self.range_method(r, name, args, span),
            Value::Iter(state) => self.iter_method(state, name, args, span),
            Value::Tuple(items) => match name {
                "len" => {
                    arity(name, &args, 0, 0, span)?;
                    plain(Value::Int(items.len() as i64))
                }
                "get" => {
                    arity(name, &args, 1, 1, span)?;
                    let i = as_int(name, &args[0], span)?;
                    if i < 0 || (i as usize) >= items.len() {
                        plain(Value::none())
                    } else {
                        plain(Value::some(items[i as usize].clone()))
                    }
                }
                "to_list" | "to_vec" => {
                    arity(name, &args, 0, 0, span)?;
                    plain(Value::list((*items).clone()))
                }
                _ => self.generic_method(Value::Tuple(items), name, args, span),
            },
            Value::StrBuilder(sb) => self.strbuilder_method(sb, name, args, span),
            Value::Enum(e) => {
                let ename = e.enum_name.clone();
                if &*ename == "Option" {
                    return self.option_method(Value::Enum(e), name, args, span);
                }
                if &*ename == "Result" {
                    return self.result_method(Value::Enum(e), name, args, span);
                }
                self.generic_method(Value::Enum(e), name, args, span)
            }
            Value::Native(obj) => crate::native::method(self, &obj, name, args, span),
            Value::Struct(s) if &*s.name == "Request" => {
                crate::http::request_method(&s, name, &args, span)
            }
            Value::Struct(s) if &*s.name == "Response" => {
                crate::http::response_method(&s, name, &args, span)
            }
            other => self.generic_method(other, name, args, span),
        }
    }

    fn generic_method(
        &mut self,
        recv: Value,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        match name {
            "to_string" | "str" => {
                arity(name, &args, 0, 0, span)?;
                Ok(MethodOut {
                    value: Value::string(show(&recv)),
                    updated_recv: None,
                })
            }
            "clone" | "copy" => {
                arity(name, &args, 0, 0, span)?;
                Ok(MethodOut {
                    value: recv.clone(),
                    updated_recv: None,
                })
            }
            "is_equal" | "eq" => {
                arity(name, &args, 1, 1, span)?;
                Ok(MethodOut {
                    value: Value::Bool(value_eq(&recv, &args[0])),
                    updated_recv: None,
                })
            }
            "compare" | "cmp" => {
                arity(name, &args, 1, 1, span)?;
                match value_cmp(&recv, &args[0]) {
                    Some(Ordering::Less) => Ok(MethodOut {
                        value: Value::Int(-1),
                        updated_recv: None,
                    }),
                    Some(Ordering::Equal) => Ok(MethodOut {
                        value: Value::Int(0),
                        updated_recv: None,
                    }),
                    Some(Ordering::Greater) => Ok(MethodOut {
                        value: Value::Int(1),
                        updated_recv: None,
                    }),
                    None => Err(Signal::error(
                        format!(
                            "cannot compare `{}` with `{}`",
                            recv.type_name(),
                            args[0].type_name()
                        ),
                        Some(span),
                    )),
                }
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `{}`", name, recv.type_name()),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // String
    // ------------------------------------------------------------------

    fn string_method(
        &mut self,
        s: Rc<str>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        match name {
            "len" | "byte_len" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(s.len() as i64))
            }
            "char_count" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(s.chars().count() as i64))
            }
            "is_empty" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(s.is_empty()))
            }
            "to_uppercase" | "to_upper" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::string(s.to_uppercase()))
            }
            "to_lowercase" | "to_lower" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::string(s.to_lowercase()))
            }
            "trim" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::str(s.trim()))
            }
            "trim_start" | "trim_left" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::str(s.trim_start()))
            }
            "trim_end" | "trim_right" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::str(s.trim_end()))
            }
            "contains" => {
                arity(name, &args, 1, 1, span)?;
                let sub = as_string(name, &args[0], span)?;
                plain(Value::Bool(s.contains(&*sub)))
            }
            "starts_with" => {
                arity(name, &args, 1, 1, span)?;
                let sub = as_string(name, &args[0], span)?;
                plain(Value::Bool(s.starts_with(&*sub)))
            }
            "ends_with" => {
                arity(name, &args, 1, 1, span)?;
                let sub = as_string(name, &args[0], span)?;
                plain(Value::Bool(s.ends_with(&*sub)))
            }
            "find" => {
                arity(name, &args, 1, 1, span)?;
                let sub = as_string(name, &args[0], span)?;
                match s.find(&*sub) {
                    Some(i) => plain(Value::some(Value::Int(i as i64))),
                    None => plain(Value::none()),
                }
            }
            "rfind" => {
                arity(name, &args, 1, 1, span)?;
                let sub = as_string(name, &args[0], span)?;
                match s.rfind(&*sub) {
                    Some(i) => plain(Value::some(Value::Int(i as i64))),
                    None => plain(Value::none()),
                }
            }
            "split" => {
                arity(name, &args, 1, 1, span)?;
                let parts: Vec<Value> = match &args[0] {
                    Value::Char(c) => s.split(*c).map(Value::str).collect(),
                    Value::Str(sep) => {
                        if sep.is_empty() {
                            return Err(Signal::error(
                                "`split` separator must not be empty",
                                Some(span),
                            ));
                        }
                        s.split(&**sep).map(Value::str).collect()
                    }
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`split` expects a Char or String separator, found `{}`",
                                other.type_name()
                            ),
                            Some(span),
                        ))
                    }
                };
                plain(Value::list(parts))
            }
            "split_whitespace" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(
                    s.split_whitespace().map(Value::str).collect(),
                ))
            }
            "lines" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(s.lines().map(Value::str).collect()))
            }
            "replace" => {
                arity(name, &args, 2, 2, span)?;
                let from = as_string(name, &args[0], span)?;
                let to = as_string(name, &args[1], span)?;
                plain(Value::string(s.replace(&*from, &*to)))
            }
            "repeat" => {
                arity(name, &args, 1, 1, span)?;
                let n = as_int(name, &args[0], span)?;
                if n < 0 {
                    return Err(Signal::error(
                        format!("`repeat` count must not be negative, got {}", n),
                        Some(span),
                    ));
                }
                if n > 0 && s.len().saturating_mul(n as usize) > 256 * 1024 * 1024 {
                    return Err(Signal::error(
                        "`repeat` result would be too large",
                        Some(span),
                    ));
                }
                plain(Value::string(s.repeat(n as usize)))
            }
            "chars" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(s.chars().map(Value::Char).collect()))
            }
            "bytes" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(s.bytes().map(|b| Value::Int(b as i64)).collect()))
            }
            "parse_int" => {
                arity(name, &args, 0, 0, span)?;
                match s.trim().parse::<i64>() {
                    Ok(v) => plain(Value::some(Value::Int(v))),
                    Err(_) => plain(Value::none()),
                }
            }
            "parse_float" => {
                arity(name, &args, 0, 0, span)?;
                match s.trim().parse::<f64>() {
                    Ok(v) => plain(Value::some(Value::Float(v))),
                    Err(_) => plain(Value::none()),
                }
            }
            "slice" => {
                arity(name, &args, 2, 2, span)?;
                let start = as_int(name, &args[0], span)?;
                let end = as_int(name, &args[1], span)?;
                if start < 0 || end < start || end as usize > s.len() {
                    return Err(Signal::error(
                        format!(
                            "invalid string slice {}..{} for a string of {} bytes",
                            start,
                            end,
                            s.len()
                        ),
                        Some(span),
                    ));
                }
                let (a, b) = (start as usize, end as usize);
                if !s.is_char_boundary(a) || !s.is_char_boundary(b) {
                    return Err(Signal::error(
                        format!(
                            "string slice {}..{} does not fall on UTF-8 character boundaries",
                            start, end
                        ),
                        Some(span),
                    ));
                }
                plain(Value::str(&s[a..b]))
            }
            "char_at" => {
                arity(name, &args, 1, 1, span)?;
                let i = as_int(name, &args[0], span)?;
                if i < 0 {
                    return plain(Value::none());
                }
                match s.chars().nth(i as usize) {
                    Some(c) => plain(Value::some(Value::Char(c))),
                    None => plain(Value::none()),
                }
            }
            "to_string" | "to_view" | "clone" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Str(s))
            }
            "push_str" | "append" => {
                arity(name, &args, 1, 1, span)?;
                let other = as_string(name, &args[0], span)?;
                let mut out = String::with_capacity(s.len() + other.len());
                out.push_str(&s);
                out.push_str(&other);
                Ok(MethodOut {
                    value: Value::str(&out),
                    updated_recv: Some(Value::string(out)),
                })
            }
            "is_ascii" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(s.is_ascii()))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `String`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Char
    // ------------------------------------------------------------------

    fn char_method(
        &mut self,
        c: char,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        arity(name, &args, 0, 0, span)?;
        match name {
            "to_string" => plain(Value::string(c.to_string())),
            "is_alphabetic" | "is_alpha" => plain(Value::Bool(c.is_alphabetic())),
            "is_numeric" | "is_digit" => plain(Value::Bool(c.is_numeric())),
            "is_alphanumeric" | "is_alnum" => plain(Value::Bool(c.is_alphanumeric())),
            "is_whitespace" => plain(Value::Bool(c.is_whitespace())),
            "is_uppercase" => plain(Value::Bool(c.is_uppercase())),
            "is_lowercase" => plain(Value::Bool(c.is_lowercase())),
            "is_ascii" => plain(Value::Bool(c.is_ascii())),
            "to_uppercase" | "to_upper" => {
                plain(Value::Char(c.to_uppercase().next().unwrap_or(c)))
            }
            "to_lowercase" | "to_lower" => {
                plain(Value::Char(c.to_lowercase().next().unwrap_or(c)))
            }
            "to_int" | "as_int" | "code" => plain(Value::Int(c as i64)),
            _ => Err(Signal::error(
                format!("no method `{}` on type `Char`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Int
    // ------------------------------------------------------------------

    fn int_method(
        &mut self,
        i: i64,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        // UI element handles are integers; chainable style methods such as
        // `elem.gap(8.0)` are dispatched here (a no-op for every other integer).
        if let Some(value) = crate::ui::element_method(i, name, &args, span)? {
            return plain(value);
        }
        match name {
            "abs" => {
                arity(name, &args, 0, 0, span)?;
                match i.checked_abs() {
                    Some(v) => plain(Value::Int(v)),
                    None => Err(Signal::panic("attempt to negate with overflow", Some(span))),
                }
            }
            "pow" => {
                arity(name, &args, 1, 1, span)?;
                let e = as_int(name, &args[0], span)?;
                if e < 0 {
                    return Err(Signal::error(
                        "`Int::pow` exponent must not be negative; use `Float::pow` instead",
                        Some(span),
                    ));
                }
                match i.checked_pow(e as u32) {
                    Some(v) => plain(Value::Int(v)),
                    None => Err(Signal::panic("attempt to multiply with overflow", Some(span))),
                }
            }
            "min" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Int(i.min(as_int(name, &args[0], span)?)))
            }
            "max" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Int(i.max(as_int(name, &args[0], span)?)))
            }
            "clamp" => {
                arity(name, &args, 2, 2, span)?;
                let lo = as_int(name, &args[0], span)?;
                let hi = as_int(name, &args[1], span)?;
                if lo > hi {
                    return Err(Signal::error("`clamp` called with min > max", Some(span)));
                }
                plain(Value::Int(i.clamp(lo, hi)))
            }
            "to_string" => plain(Value::string(i.to_string())),
            "to_float" | "as_float" => plain(Value::Float(i as f64)),
            "to_int" | "as_int" => plain(Value::Int(i)),
            "is_even" => plain(Value::Bool(i % 2 == 0)),
            "is_odd" => plain(Value::Bool(i % 2 != 0)),
            "signum" => plain(Value::Int(i.signum())),
            "to_char" => {
                arity(name, &args, 0, 0, span)?;
                match u32::try_from(i).ok().and_then(char::from_u32) {
                    Some(c) => plain(Value::some(Value::Char(c))),
                    None => plain(Value::none()),
                }
            }
            "clone" => plain(Value::Int(i)),
            _ => Err(Signal::error(
                format!("no method `{}` on type `Int`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Float
    // ------------------------------------------------------------------

    fn float_method(
        &mut self,
        f: f64,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        match name {
            "abs" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.abs()))
            }
            "sqrt" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.sqrt()))
            }
            "pow" => {
                arity(name, &args, 1, 1, span)?;
                let e = as_float(name, &args[0], span)?;
                plain(Value::Float(f.powf(e)))
            }
            "floor" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.floor()))
            }
            "ceil" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.ceil()))
            }
            "round" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.round()))
            }
            "trunc" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.trunc()))
            }
            "min" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Float(f.min(as_float(name, &args[0], span)?)))
            }
            "max" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Float(f.max(as_float(name, &args[0], span)?)))
            }
            "clamp" => {
                arity(name, &args, 2, 2, span)?;
                let lo = as_float(name, &args[0], span)?;
                let hi = as_float(name, &args[1], span)?;
                if lo > hi {
                    return Err(Signal::error("`clamp` called with min > max", Some(span)));
                }
                plain(Value::Float(if f < lo { lo } else if f > hi { hi } else { f }))
            }
            "to_string" => plain(Value::string(show(&Value::Float(f)))),
            "to_int" | "as_int" => plain(Value::Int(f as i64)),
            "to_float" | "as_float" => plain(Value::Float(f)),
            "is_nan" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(f.is_nan()))
            }
            "is_infinite" | "is_inf" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(f.is_infinite()))
            }
            "is_finite" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(f.is_finite()))
            }
            "signum" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Float(f.signum()))
            }
            "sin" => plain(Value::Float(f.sin())),
            "cos" => plain(Value::Float(f.cos())),
            "tan" => plain(Value::Float(f.tan())),
            "ln" => plain(Value::Float(f.ln())),
            "log10" => plain(Value::Float(f.log10())),
            "log2" => plain(Value::Float(f.log2())),
            "exp" => plain(Value::Float(f.exp())),
            "clone" => plain(Value::Float(f)),
            _ => Err(Signal::error(
                format!("no method `{}` on type `Float`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // List
    // ------------------------------------------------------------------

    fn list_method(
        &mut self,
        items: Rc<Vec<Value>>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        let mutating = |value: Value, updated: Value| {
            Ok(MethodOut {
                value,
                updated_recv: Some(updated),
            })
        };
        match name {
            "len" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(items.len() as i64))
            }
            "is_empty" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(items.is_empty()))
            }
            "push" | "append_item" => {
                arity(name, &args, 1, 1, span)?;
                let mut v = Rc::unwrap_or_clone(items);
                v.push(args[0].clone());
                mutating(Value::Unit, Value::list(v))
            }
            "pop" => {
                arity(name, &args, 0, 0, span)?;
                let mut v = Rc::unwrap_or_clone(items);
                let popped = v.pop();
                mutating(
                    match popped {
                        Some(x) => Value::some(x),
                        None => Value::none(),
                    },
                    Value::list(v),
                )
            }
            "first" => {
                arity(name, &args, 0, 0, span)?;
                plain(match items.first() {
                    Some(x) => Value::some(x.clone()),
                    None => Value::none(),
                })
            }
            "last" => {
                arity(name, &args, 0, 0, span)?;
                plain(match items.last() {
                    Some(x) => Value::some(x.clone()),
                    None => Value::none(),
                })
            }
            "get" => {
                arity(name, &args, 1, 1, span)?;
                let i = as_int(name, &args[0], span)?;
                if i < 0 || (i as usize) >= items.len() {
                    plain(Value::none())
                } else {
                    plain(Value::some(items[i as usize].clone()))
                }
            }
            "insert" => {
                arity(name, &args, 2, 2, span)?;
                let i = as_int(name, &args[0], span)?;
                let mut v = Rc::unwrap_or_clone(items);
                if i < 0 || (i as usize) > v.len() {
                    return Err(Signal::panic(
                        format!(
                            "insertion index out of bounds: the length is {} but the index is {}",
                            v.len(),
                            i
                        ),
                        Some(span),
                    ));
                }
                v.insert(i as usize, args[1].clone());
                mutating(Value::Unit, Value::list(v))
            }
            "remove" => {
                arity(name, &args, 1, 1, span)?;
                let i = as_int(name, &args[0], span)?;
                let mut v = Rc::unwrap_or_clone(items);
                if i < 0 || (i as usize) >= v.len() {
                    return Err(Signal::panic(
                        format!(
                            "removal index out of bounds: the length is {} but the index is {}",
                            v.len(),
                            i
                        ),
                        Some(span),
                    ));
                }
                let removed = v.remove(i as usize);
                mutating(removed, Value::list(v))
            }
            "clear" => {
                arity(name, &args, 0, 0, span)?;
                mutating(Value::Unit, Value::list(Vec::new()))
            }
            "contains" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Bool(items.iter().any(|x| value_eq(x, &args[0]))))
            }
            "index_of" => {
                arity(name, &args, 1, 1, span)?;
                match items.iter().position(|x| value_eq(x, &args[0])) {
                    Some(i) => plain(Value::some(Value::Int(i as i64))),
                    None => plain(Value::none()),
                }
            }
            "iter" | "into_iter" | "iter_mut" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(
                    (*items).clone(),
                )))))
            }
            "to_list" | "clone" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::List(items))
            }
            "map" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let mut out = Vec::with_capacity(items.len());
                for it in items.iter() {
                    out.push(self.call_callable(f.clone(), vec![it.clone()], span)?);
                }
                plain(Value::list(out))
            }
            "filter" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let mut out = Vec::new();
                for it in items.iter() {
                    let keep = self.call_callable(f.clone(), vec![it.clone()], span)?;
                    if as_bool("filter", &keep, span)? {
                        out.push(it.clone());
                    }
                }
                plain(Value::list(out))
            }
            "fold" => {
                arity(name, &args, 2, 2, span)?;
                let mut acc = args[0].clone();
                let f = args[1].clone();
                for it in items.iter() {
                    acc = self.call_callable(f.clone(), vec![acc, it.clone()], span)?;
                }
                plain(acc)
            }
            "reduce" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let mut iter = items.iter();
                let Some(first) = iter.next() else {
                    return plain(Value::none());
                };
                let mut acc = first.clone();
                for it in iter {
                    acc = self.call_callable(f.clone(), vec![acc, it.clone()], span)?;
                }
                plain(Value::some(acc))
            }
            "sum" => {
                arity(name, &args, 0, 0, span)?;
                plain(sum_values(&items, span)?)
            }
            "join" => {
                arity(name, &args, 1, 1, span)?;
                let sep = as_string(name, &args[0], span)?;
                let parts: Vec<String> = items.iter().map(show).collect();
                plain(Value::string(parts.join(&sep)))
            }
            "sort" => {
                arity(name, &args, 0, 0, span)?;
                let mut v = Rc::unwrap_or_clone(items);
                let mut err = None;
                v.sort_by(|a, b| match value_cmp(a, b) {
                    Some(o) => o,
                    None => {
                        if err.is_none() {
                            err = Some(Signal::error(
                                format!(
                                    "cannot compare `{}` with `{}` while sorting",
                                    a.type_name(),
                                    b.type_name()
                                ),
                                Some(span),
                            ));
                        }
                        Ordering::Equal
                    }
                });
                if let Some(e) = err {
                    return Err(e);
                }
                mutating(Value::Unit, Value::list(v))
            }
            "sort_by" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let mut v = Rc::unwrap_or_clone(items);
                let n = v.len();
                for i in 1..n {
                    let mut j = i;
                    while j > 0 {
                        let before = self.call_callable(
                            f.clone(),
                            vec![v[j - 1].clone(), v[j].clone()],
                            span,
                        )?;
                        let swap = match before {
                            Value::Bool(b) => !b,
                            Value::Int(i) => i > 0,
                            other => {
                                return Err(Signal::error(
                                    format!(
                                        "`sort_by` comparator must return Bool or Int, found `{}`",
                                        other.type_name()
                                    ),
                                    Some(span),
                                ))
                            }
                        };
                        if swap {
                            v.swap(j - 1, j);
                            j -= 1;
                        } else {
                            break;
                        }
                    }
                }
                mutating(Value::Unit, Value::list(v))
            }
            "reverse" => {
                arity(name, &args, 0, 0, span)?;
                let mut v = Rc::unwrap_or_clone(items);
                v.reverse();
                mutating(Value::Unit, Value::list(v))
            }
            "slice" => {
                arity(name, &args, 2, 2, span)?;
                let start = as_int(name, &args[0], span)?;
                let end = as_int(name, &args[1], span)?;
                if start < 0 || end < start || end as usize > items.len() {
                    return Err(Signal::error(
                        format!(
                            "invalid list slice {}..{} for a list of length {}",
                            start,
                            end,
                            items.len()
                        ),
                        Some(span),
                    ));
                }
                plain(Value::list(items[start as usize..end as usize].to_vec()))
            }
            "extend" => {
                arity(name, &args, 1, 1, span)?;
                let extra = self.iterable_items(&args[0], span)?;
                let mut v = Rc::unwrap_or_clone(items);
                v.extend(extra);
                mutating(Value::Unit, Value::list(v))
            }
            "any" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let mut found = false;
                for it in items.iter() {
                    let r = self.call_callable(f.clone(), vec![it.clone()], span)?;
                    if as_bool("any", &r, span)? {
                        found = true;
                        break;
                    }
                }
                plain(Value::Bool(found))
            }
            "all" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let mut all = true;
                for it in items.iter() {
                    let r = self.call_callable(f.clone(), vec![it.clone()], span)?;
                    if !as_bool("all", &r, span)? {
                        all = false;
                        break;
                    }
                }
                plain(Value::Bool(all))
            }
            "count" => match args.len() {
                0 => plain(Value::Int(items.len() as i64)),
                1 => {
                    let f = args[0].clone();
                    let mut n = 0i64;
                    for it in items.iter() {
                        let r = self.call_callable(f.clone(), vec![it.clone()], span)?;
                        if as_bool("count", &r, span)? {
                            n += 1;
                        }
                    }
                    plain(Value::Int(n))
                }
                _ => Err(Signal::error(
                    format!("method `count` expects 0 to 1 argument(s), got {}", args.len()),
                    Some(span),
                )),
            },
            "find" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                for it in items.iter() {
                    let r = self.call_callable(f.clone(), vec![it.clone()], span)?;
                    if as_bool("find", &r, span)? {
                        return plain(Value::some(it.clone()));
                    }
                }
                plain(Value::none())
            }
            "enumerate" => {
                arity(name, &args, 0, 0, span)?;
                let out: Vec<Value> = items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| Value::tuple(vec![Value::Int(i as i64), v.clone()]))
                    .collect();
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "zip" => {
                arity(name, &args, 1, 1, span)?;
                let other = self.iterable_items(&args[0], span)?;
                let out: Vec<Value> = items
                    .iter()
                    .zip(other.into_iter())
                    .map(|(a, b)| Value::tuple(vec![a.clone(), b]))
                    .collect();
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "take" => {
                arity(name, &args, 1, 1, span)?;
                let n = as_int(name, &args[0], span)?;
                let n = if n < 0 { 0 } else { n as usize };
                plain(Value::list(items.iter().take(n).cloned().collect()))
            }
            "skip" => {
                arity(name, &args, 1, 1, span)?;
                let n = as_int(name, &args[0], span)?;
                let n = if n < 0 { 0 } else { n as usize };
                plain(Value::list(items.iter().skip(n).cloned().collect()))
            }
            "rev" => {
                arity(name, &args, 0, 0, span)?;
                let mut v = (*items).clone();
                v.reverse();
                plain(Value::list(v))
            }
            "min" | "max" => {
                arity(name, &args, 0, 0, span)?;
                let is_min = name == "min";
                let mut best: Option<Value> = None;
                for it in items.iter() {
                    match &best {
                        None => best = Some(it.clone()),
                        Some(b) => match value_cmp(it, b) {
                            Some(o) => {
                                if (is_min && o == Ordering::Less)
                                    || (!is_min && o == Ordering::Greater)
                                {
                                    best = Some(it.clone());
                                }
                            }
                            None => {
                                return Err(Signal::error(
                                    format!(
                                        "cannot compare `{}` with `{}`",
                                        it.type_name(),
                                        b.type_name()
                                    ),
                                    Some(span),
                                ))
                            }
                        },
                    }
                }
                plain(match best {
                    Some(b) => Value::some(b),
                    None => Value::none(),
                })
            }
            "flatten" => {
                arity(name, &args, 0, 0, span)?;
                let mut out = Vec::new();
                for it in items.iter() {
                    match it.deref_ref() {
                        Value::List(inner) => out.extend(inner.iter().cloned()),
                        other => {
                            return Err(Signal::error(
                                format!(
                                    "`flatten` requires a list of lists, found an element of type `{}`",
                                    other.type_name()
                                ),
                                Some(span),
                            ))
                        }
                    }
                }
                plain(Value::list(out))
            }
            "swap" => {
                arity(name, &args, 2, 2, span)?;
                let i = as_int(name, &args[0], span)?;
                let j = as_int(name, &args[1], span)?;
                let mut v = Rc::unwrap_or_clone(items);
                let len = v.len();
                if i < 0 || j < 0 || i as usize >= len || j as usize >= len {
                    return Err(Signal::panic(
                        format!(
                            "swap index out of bounds: the length is {} but the indices are {} and {}",
                            len, i, j
                        ),
                        Some(span),
                    ));
                }
                v.swap(i as usize, j as usize);
                mutating(Value::Unit, Value::list(v))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `List`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Map
    // ------------------------------------------------------------------

    fn map_method(
        &mut self,
        entries: Rc<Vec<(Value, Value)>>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        let mutating = |value: Value, updated: Value| {
            Ok(MethodOut {
                value,
                updated_recv: Some(updated),
            })
        };
        match name {
            "len" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(entries.len() as i64))
            }
            "is_empty" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(entries.is_empty()))
            }
            "insert" => {
                arity(name, &args, 2, 2, span)?;
                let mut v = Rc::unwrap_or_clone(entries);
                let mut old = None;
                if let Some(slot) = v.iter_mut().find(|(k, _)| value_eq(k, &args[0])) {
                    old = Some(slot.1.clone());
                    slot.1 = args[1].clone();
                } else {
                    v.push((args[0].clone(), args[1].clone()));
                }
                let ret = match old {
                    Some(o) => Value::some(o),
                    None => Value::none(),
                };
                mutating(ret, Value::map(v))
            }
            "get" => {
                arity(name, &args, 1, 1, span)?;
                plain(match entries.iter().find(|(k, _)| value_eq(k, &args[0])) {
                    Some((_, v)) => Value::some(v.clone()),
                    None => Value::none(),
                })
            }
            "remove" => {
                arity(name, &args, 1, 1, span)?;
                let mut v = Rc::unwrap_or_clone(entries);
                let pos = v.iter().position(|(k, _)| value_eq(k, &args[0]));
                let ret = match pos {
                    Some(i) => Value::some(v.remove(i).1),
                    None => Value::none(),
                };
                mutating(ret, Value::map(v))
            }
            "contains_key" | "has_key" | "contains" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Bool(
                    entries.iter().any(|(k, _)| value_eq(k, &args[0])),
                ))
            }
            "keys" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(
                    entries.iter().map(|(k, _)| k.clone()).collect(),
                ))
            }
            "values" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(
                    entries.iter().map(|(_, v)| v.clone()).collect(),
                ))
            }
            "entries" | "items" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(
                    entries
                        .iter()
                        .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                        .collect(),
                ))
            }
            "iter" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(
                    entries
                        .iter()
                        .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                        .collect(),
                )))))
            }
            "clear" => {
                arity(name, &args, 0, 0, span)?;
                mutating(Value::Unit, Value::map(Vec::new()))
            }
            "clone" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Map(entries))
            }
            "extend" => {
                arity(name, &args, 1, 1, span)?;
                let Value::Map(other) = args[0].deref_ref() else {
                    return Err(Signal::error(
                        format!(
                            "`extend` on a Map expects a Map, found `{}`",
                            args[0].type_name()
                        ),
                        Some(span),
                    ));
                };
                let mut v = Rc::unwrap_or_clone(entries);
                for (k, val) in other.iter() {
                    if let Some(slot) = v.iter_mut().find(|(ek, _)| value_eq(ek, k)) {
                        slot.1 = val.clone();
                    } else {
                        v.push((k.clone(), val.clone()));
                    }
                }
                mutating(Value::Unit, Value::map(v))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `Map`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Set
    // ------------------------------------------------------------------

    fn set_method(
        &mut self,
        items: Rc<Vec<Value>>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        let mutating = |value: Value, updated: Value| {
            Ok(MethodOut {
                value,
                updated_recv: Some(updated),
            })
        };
        let other_items = |_s: &mut Self, v: &Value| -> Result<Vec<Value>, Signal> {
            match v.deref_ref() {
                Value::Set(x) => Ok((**x).clone()),
                Value::List(x) => Ok((**x).clone()),
                other => Err(Signal::error(
                    format!(
                        "expected a Set or List argument, found `{}`",
                        other.type_name()
                    ),
                    Some(span),
                )),
            }
        };
        match name {
            "len" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(items.len() as i64))
            }
            "is_empty" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(items.is_empty()))
            }
            "insert" => {
                arity(name, &args, 1, 1, span)?;
                let mut v = Rc::unwrap_or_clone(items);
                if v.iter().any(|x| value_eq(x, &args[0])) {
                    mutating(Value::Bool(false), Value::set(v))
                } else {
                    v.push(args[0].clone());
                    mutating(Value::Bool(true), Value::set(v))
                }
            }
            "contains" => {
                arity(name, &args, 1, 1, span)?;
                plain(Value::Bool(items.iter().any(|x| value_eq(x, &args[0]))))
            }
            "remove" => {
                arity(name, &args, 1, 1, span)?;
                let mut v = Rc::unwrap_or_clone(items);
                let pos = v.iter().position(|x| value_eq(x, &args[0]));
                let removed = pos.is_some();
                if let Some(i) = pos {
                    v.remove(i);
                }
                mutating(Value::Bool(removed), Value::set(v))
            }
            "clear" => {
                arity(name, &args, 0, 0, span)?;
                mutating(Value::Unit, Value::set(Vec::new()))
            }
            "to_list" | "clone" | "iter" if name != "iter" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list((*items).clone()))
            }
            "iter" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(
                    (*items).clone(),
                )))))
            }
            "union" => {
                arity(name, &args, 1, 1, span)?;
                let mut v = (*items).clone();
                for x in other_items(self, &args[0])? {
                    if !v.iter().any(|y| value_eq(y, &x)) {
                        v.push(x);
                    }
                }
                plain(Value::set(v))
            }
            "intersection" => {
                arity(name, &args, 1, 1, span)?;
                let other = other_items(self, &args[0])?;
                let v: Vec<Value> = items
                    .iter()
                    .filter(|x| other.iter().any(|y| value_eq(x, y)))
                    .cloned()
                    .collect();
                plain(Value::set(v))
            }
            "difference" => {
                arity(name, &args, 1, 1, span)?;
                let other = other_items(self, &args[0])?;
                let v: Vec<Value> = items
                    .iter()
                    .filter(|x| !other.iter().any(|y| value_eq(x, y)))
                    .cloned()
                    .collect();
                plain(Value::set(v))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `Set`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Range
    // ------------------------------------------------------------------

    fn range_method(
        &mut self,
        r: crate::value::RangeVal,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        match name {
            "start" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(r.start))
            }
            "end" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(r.end))
            }
            "contains" => {
                arity(name, &args, 1, 1, span)?;
                let x = as_int(name, &args[0], span)?;
                plain(Value::Bool(r.contains(x)))
            }
            "len" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(r.len() as i64))
            }
            "is_empty" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(r.len() == 0))
            }
            "iter" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(
                    r.to_values(),
                )))))
            }
            "to_list" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(r.to_values()))
            }
            "rev" => {
                arity(name, &args, 0, 0, span)?;
                let mut v = r.to_values();
                v.reverse();
                plain(Value::list(v))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `Range`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Iterator
    // ------------------------------------------------------------------

    fn iter_method(
        &mut self,
        state: Rc<RefCell<IterState>>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        // Methods that consume the remaining items.
        let take_rest = |st: &Rc<RefCell<IterState>>| -> Vec<Value> {
            let mut b = st.borrow_mut();
            b.remaining()
        };
        match name {
            "next" => {
                arity(name, &args, 0, 0, span)?;
                let mut b = state.borrow_mut();
                plain(match b.next() {
                    Some(v) => Value::some(v),
                    None => Value::none(),
                })
            }
            "map" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(self.call_callable(f.clone(), vec![it], span)?);
                }
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "filter" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut out = Vec::new();
                for it in items {
                    let keep = self.call_callable(f.clone(), vec![it.clone()], span)?;
                    if as_bool("filter", &keep, span)? {
                        out.push(it);
                    }
                }
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "enumerate" => {
                arity(name, &args, 0, 0, span)?;
                let items = take_rest(&state);
                let out: Vec<Value> = items
                    .into_iter()
                    .enumerate()
                    .map(|(i, v)| Value::tuple(vec![Value::Int(i as i64), v]))
                    .collect();
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "zip" => {
                arity(name, &args, 1, 1, span)?;
                let items = take_rest(&state);
                let other = self.iterable_items(&args[0], span)?;
                let out: Vec<Value> = items
                    .into_iter()
                    .zip(other.into_iter())
                    .map(|(a, b)| Value::tuple(vec![a, b]))
                    .collect();
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "chain" => {
                arity(name, &args, 1, 1, span)?;
                let mut items = take_rest(&state);
                items.extend(self.iterable_items(&args[0], span)?);
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(items)))))
            }
            "take" => {
                arity(name, &args, 1, 1, span)?;
                let n = as_int(name, &args[0], span)?;
                let n = if n < 0 { 0 } else { n as usize };
                let mut b = state.borrow_mut();
                let mut out = Vec::new();
                for _ in 0..n {
                    match b.next() {
                        Some(v) => out.push(v),
                        None => break,
                    }
                }
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "skip" => {
                arity(name, &args, 1, 1, span)?;
                let n = as_int(name, &args[0], span)?;
                let n = if n < 0 { 0 } else { n as usize };
                let items = take_rest(&state);
                let out: Vec<Value> = items.into_iter().skip(n).collect();
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(out)))))
            }
            "rev" => {
                arity(name, &args, 0, 0, span)?;
                let mut items = take_rest(&state);
                items.reverse();
                plain(Value::Iter(Rc::new(RefCell::new(IterState::new(items)))))
            }
            "collect" | "to_list" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::list(take_rest(&state)))
            }
            "sum" => {
                arity(name, &args, 0, 0, span)?;
                let items = take_rest(&state);
                plain(sum_values(&items, span)?)
            }
            "fold" => {
                arity(name, &args, 2, 2, span)?;
                let mut acc = args[0].clone();
                let f = args[1].clone();
                let items = take_rest(&state);
                for it in items {
                    acc = self.call_callable(f.clone(), vec![acc, it], span)?;
                }
                plain(acc)
            }
            "reduce" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut iter = items.into_iter();
                let Some(first) = iter.next() else {
                    return plain(Value::none());
                };
                let mut acc = first;
                for it in iter {
                    acc = self.call_callable(f.clone(), vec![acc, it], span)?;
                }
                plain(Value::some(acc))
            }
            "count" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(take_rest(&state).len() as i64))
            }
            "any" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut found = false;
                for it in items {
                    let r = self.call_callable(f.clone(), vec![it], span)?;
                    if as_bool("any", &r, span)? {
                        found = true;
                        break;
                    }
                }
                plain(Value::Bool(found))
            }
            "all" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut all = true;
                for it in items {
                    let r = self.call_callable(f.clone(), vec![it], span)?;
                    if !as_bool("all", &r, span)? {
                        all = false;
                        break;
                    }
                }
                plain(Value::Bool(all))
            }
            "find" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut found = None;
                for it in items {
                    let r = self.call_callable(f.clone(), vec![it.clone()], span)?;
                    if as_bool("find", &r, span)? {
                        found = Some(it);
                        break;
                    }
                }
                plain(match found {
                    Some(v) => Value::some(v),
                    None => Value::none(),
                })
            }
            "position" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                let mut pos = None;
                for (i, it) in items.into_iter().enumerate() {
                    let r = self.call_callable(f.clone(), vec![it], span)?;
                    if as_bool("position", &r, span)? {
                        pos = Some(Value::Int(i as i64));
                        break;
                    }
                }
                plain(match pos {
                    Some(v) => Value::some(v),
                    None => Value::none(),
                })
            }
            "for_each" => {
                arity(name, &args, 1, 1, span)?;
                let f = args[0].clone();
                let items = take_rest(&state);
                for it in items {
                    self.call_callable(f.clone(), vec![it], span)?;
                }
                plain(Value::Unit)
            }
            "min" | "max" => {
                arity(name, &args, 0, 0, span)?;
                let is_min = name == "min";
                let items = take_rest(&state);
                let mut best: Option<Value> = None;
                for it in items {
                    match &best {
                        None => best = Some(it),
                        Some(b) => match value_cmp(&it, b) {
                            Some(o) => {
                                if (is_min && o == Ordering::Less)
                                    || (!is_min && o == Ordering::Greater)
                                {
                                    best = Some(it);
                                }
                            }
                            None => {
                                return Err(Signal::error(
                                    format!(
                                        "cannot compare `{}` with `{}`",
                                        it.type_name(),
                                        b.type_name()
                                    ),
                                    Some(span),
                                ))
                            }
                        },
                    }
                }
                plain(match best {
                    Some(v) => Value::some(v),
                    None => Value::none(),
                })
            }
            "last" => {
                arity(name, &args, 0, 0, span)?;
                let items = take_rest(&state);
                plain(match items.last() {
                    Some(v) => Value::some(v.clone()),
                    None => Value::none(),
                })
            }
            "nth" => {
                arity(name, &args, 1, 1, span)?;
                let n = as_int(name, &args[0], span)?;
                let mut b = state.borrow_mut();
                let mut res = Value::none();
                for _ in 0..=n.max(0) {
                    match b.next() {
                        Some(v) => res = Value::some(v),
                        None => {
                            res = Value::none();
                            break;
                        }
                    }
                }
                plain(res)
            }
            "collect_string" => {
                arity(name, &args, 0, 0, span)?;
                let items = take_rest(&state);
                let mut s = String::new();
                for it in items {
                    s.push_str(&show(&it));
                }
                plain(Value::string(s))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `Iterator`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Option / Result
    // ------------------------------------------------------------------

    fn option_method(
        &mut self,
        recv: Value,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        let Some((is_some, payload)) = option_parts(&recv) else {
            return Err(Signal::error("malformed Option value", Some(span)));
        };
        match name {
            "is_some" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(is_some))
            }
            "is_none" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(!is_some))
            }
            "unwrap" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if is_some => plain(v),
                    _ => Err(Signal::panic(
                        "called `Option::unwrap()` on a `None` value",
                        Some(span),
                    )),
                }
            }
            "expect" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => plain(v),
                    _ => Err(Signal::panic(
                        format!(
                            "{}: called `Option::expect()` on a `None` value",
                            show(&args[0])
                        ),
                        Some(span),
                    )),
                }
            }
            "unwrap_or" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => plain(v),
                    _ => plain(args[0].clone()),
                }
            }
            "unwrap_or_else" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => plain(v),
                    _ => plain(self.call_callable(args[0].clone(), vec![], span)?),
                }
            }
            "unwrap_or_default" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if is_some => plain(v),
                    _ => plain(Value::Unit),
                }
            }
            "map" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => {
                        let r = self.call_callable(args[0].clone(), vec![v], span)?;
                        plain(Value::some(r))
                    }
                    _ => plain(Value::none()),
                }
            }
            "and_then" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => {
                        plain(self.call_callable(args[0].clone(), vec![v], span)?)
                    }
                    _ => plain(Value::none()),
                }
            }
            "or" => {
                arity(name, &args, 1, 1, span)?;
                if is_some {
                    plain(recv.clone())
                } else {
                    plain(args[0].clone())
                }
            }
            "filter" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => {
                        let keep = self.call_callable(args[0].clone(), vec![v.clone()], span)?;
                        if as_bool("filter", &keep, span)? {
                            plain(Value::some(v))
                        } else {
                            plain(Value::none())
                        }
                    }
                    _ => plain(Value::none()),
                }
            }
            "ok_or" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_some => plain(Value::ok(v)),
                    _ => plain(Value::err(args[0].clone())),
                }
            }
            "as_ref" => {
                arity(name, &args, 0, 0, span)?;
                if is_some {
                    plain(recv.clone())
                } else {
                    plain(Value::none())
                }
            }
            "to_list" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if is_some => plain(Value::list(vec![v])),
                    _ => plain(Value::list(Vec::new())),
                }
            }
            "clone" => {
                arity(name, &args, 0, 0, span)?;
                plain(recv.clone())
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `Option`", name),
                Some(span),
            )),
        }
    }

    fn result_method(
        &mut self,
        recv: Value,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        let Some((is_ok, payload)) = result_parts(&recv) else {
            return Err(Signal::error("malformed Result value", Some(span)));
        };
        match name {
            "is_ok" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(is_ok))
            }
            "is_err" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(!is_ok))
            }
            "unwrap" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if is_ok => plain(v),
                    Some(e) => Err(Signal::panic(
                        format!(
                            "called `Result::unwrap()` on an `Err` value: {}",
                            show_nested(&e)
                        ),
                        Some(span),
                    )),
                    None => Err(Signal::panic(
                        "called `Result::unwrap()` on an `Err` value",
                        Some(span),
                    )),
                }
            }
            "unwrap_err" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if !is_ok => plain(v),
                    Some(v) => Err(Signal::panic(
                        format!(
                            "called `Result::unwrap_err()` on an `Ok` value: {}",
                            show_nested(&v)
                        ),
                        Some(span),
                    )),
                    None => Err(Signal::panic(
                        "called `Result::unwrap_err()` on an `Ok` value",
                        Some(span),
                    )),
                }
            }
            "expect" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => plain(v),
                    Some(e) => Err(Signal::panic(
                        format!("{}: {}", show(&args[0]), show_nested(&e)),
                        Some(span),
                    )),
                    None => Err(Signal::panic(format!("{}", show(&args[0])), Some(span))),
                }
            }
            "unwrap_or" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => plain(v),
                    _ => plain(args[0].clone()),
                }
            }
            "unwrap_or_else" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => plain(v),
                    Some(e) => plain(self.call_callable(args[0].clone(), vec![e], span)?),
                    None => plain(self.call_callable(args[0].clone(), vec![Value::Unit], span)?),
                }
            }
            "map" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => {
                        let r = self.call_callable(args[0].clone(), vec![v], span)?;
                        plain(Value::ok(r))
                    }
                    Some(e) => plain(Value::err(e)),
                    None => plain(Value::err(Value::Unit)),
                }
            }
            "map_err" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => plain(Value::ok(v)),
                    Some(e) => {
                        let r = self.call_callable(args[0].clone(), vec![e], span)?;
                        plain(Value::err(r))
                    }
                    None => plain(Value::err(Value::Unit)),
                }
            }
            "and_then" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => plain(self.call_callable(args[0].clone(), vec![v], span)?),
                    Some(e) => plain(Value::err(e)),
                    None => plain(Value::err(Value::Unit)),
                }
            }
            "ok" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if is_ok => plain(Value::some(v)),
                    _ => plain(Value::none()),
                }
            }
            "err" => {
                arity(name, &args, 0, 0, span)?;
                match payload {
                    Some(v) if !is_ok => plain(Value::some(v)),
                    _ => plain(Value::none()),
                }
            }
            "context" => {
                arity(name, &args, 1, 1, span)?;
                match payload {
                    Some(v) if is_ok => plain(Value::ok(v)),
                    Some(e) => plain(Value::err(Value::string(format!(
                        "{}: {}",
                        show(&args[0]),
                        show(&e)
                    )))),
                    None => plain(Value::err(Value::string(show(&args[0])))),
                }
            }
            "clone" => {
                arity(name, &args, 0, 0, span)?;
                plain(recv.clone())
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `Result`", name),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // StringBuilder
    // ------------------------------------------------------------------

    fn strbuilder_method(
        &mut self,
        sb: Rc<String>,
        name: &str,
        args: Vec<Value>,
        span: Span,
    ) -> Result<MethodOut, Signal> {
        let plain = |v: Value| {
            Ok(MethodOut {
                value: v,
                updated_recv: None,
            })
        };
        let mutating = |value: Value, updated: Rc<String>| {
            Ok(MethodOut {
                value,
                updated_recv: Some(Value::StrBuilder(updated)),
            })
        };
        match name {
            "push" | "push_str" | "append" => {
                arity(name, &args, 1, 1, span)?;
                let s = as_string(name, &args[0], span)?;
                let mut rc = sb;
                Rc::make_mut(&mut rc).push_str(&s);
                mutating(Value::Unit, rc)
            }
            "push_char" => {
                arity(name, &args, 1, 1, span)?;
                let Value::Char(c) = args[0] else {
                    return Err(Signal::error(
                        format!(
                            "method `push_char` expects a Char argument, found `{}`",
                            args[0].type_name()
                        ),
                        Some(span),
                    ));
                };
                let mut rc = sb;
                Rc::make_mut(&mut rc).push(c);
                mutating(Value::Unit, rc)
            }
            "build" | "to_string" | "finish" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::str(&*sb))
            }
            "len" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Int(sb.len() as i64))
            }
            "is_empty" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::Bool(sb.is_empty()))
            }
            "clear" => {
                arity(name, &args, 0, 0, span)?;
                mutating(Value::Unit, Rc::new(String::new()))
            }
            "clone" => {
                arity(name, &args, 0, 0, span)?;
                plain(Value::StrBuilder(Rc::new((*sb).clone())))
            }
            _ => Err(Signal::error(
                format!("no method `{}` on type `StringBuilder`", name),
                Some(span),
            )),
        }
    }
}

fn sum_values(items: &[Value], span: Span) -> Result<Value, Signal> {
    let mut is_float = false;
    let mut acc_int: i64 = 0;
    let mut acc_float: f64 = 0.0;
    for it in items {
        match it {
            Value::Int(i) => {
                if is_float {
                    acc_float += *i as f64;
                } else {
                    acc_int = acc_int.checked_add(*i).ok_or_else(|| {
                        Signal::panic("attempt to add with overflow while summing", Some(span))
                    })?;
                }
            }
            Value::Float(f) => {
                if !is_float {
                    is_float = true;
                    acc_float = acc_int as f64;
                }
                acc_float += *f;
            }
            other => {
                return Err(Signal::error(
                    format!(
                        "`sum` requires numeric elements, found `{}`",
                        other.type_name()
                    ),
                    Some(span),
                ))
            }
        }
    }
    if is_float {
        Ok(Value::Float(acc_float))
    } else {
        Ok(Value::Int(acc_int))
    }
}
