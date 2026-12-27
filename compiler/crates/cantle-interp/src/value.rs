//! Runtime values of the Cantle interpreter.
//!
//! Values are owned and GC-free. Collections use `Rc` only for copy-on-write
//! value semantics (`Rc::make_mut` clones the buffer when it is shared), and
//! `Shared`/`Weak` use `Rc` explicitly. There are no reference cycles created
//! by the interpreter itself: closures capture variable slots (`Rc<RefCell>`)
//! and `Shared` is immutable.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::{Rc, Weak};

use cantle_diag::Span;
use cantle_parser::Node;

/// Parameter passing mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamMode {
    /// Read-only borrow / copy (`let`, `borrow`, plain parameters).
    Read,
    /// Mutable borrow (`inout`): writes are copied back to the caller place.
    Inout,
    /// Ownership transfer (`sink`): the caller's place is marked moved.
    Sink,
}

/// A function or method definition extracted from the CST.
#[derive(Clone, Debug)]
pub struct FnDef {
    pub name: Rc<str>,
    /// Parameters excluding `self`.
    pub params: Vec<ParamDef>,
    /// `Some(mode)` when the function has a `self` parameter.
    pub self_mode: Option<ParamMode>,
    pub body: Rc<Node>,
    pub span: Span,
    pub noalloc: bool,
}

/// A single parameter binding.
#[derive(Clone, Debug)]
pub struct ParamDef {
    /// Simple binding name when the pattern is a plain identifier.
    pub name: Option<Rc<str>>,
    pub pattern: Rc<Node>,
    pub mode: ParamMode,
}

/// A captured variable binding: a shared slot plus mutability.
#[derive(Clone, Debug)]
pub struct Binding {
    pub slot: Rc<RefCell<Value>>,
    pub mutable: bool,
}

impl Binding {
    pub fn new(value: Value, mutable: bool) -> Binding {
        Binding {
            slot: Rc::new(RefCell::new(value)),
            mutable,
        }
    }

    pub fn read(&self) -> Value {
        self.slot.borrow().clone()
    }

    pub fn write(&self, value: Value) {
        *self.slot.borrow_mut() = value;
    }
}

/// A closure value: parameters, body and the captured lexical environment.
#[derive(Clone, Debug)]
pub struct ClosureVal {
    pub params: Vec<ParamDef>,
    pub body: Rc<Node>,
    pub captured: Vec<Vec<(Rc<str>, Binding)>>,
    pub span: Span,
    /// Module whose source the body belongs to.
    pub module: usize,
    /// Exact source text the body and parameter patterns were parsed from.
    pub source: Rc<str>,
}

/// Reference to a named function or associated function.
#[derive(Clone, Debug)]
pub struct FnVal {
    pub name: Rc<str>,
    pub self_type: Option<Rc<str>>,
    /// Module that defines the function.
    pub module: usize,
}

/// Struct instance.
#[derive(Clone, Debug)]
pub struct StructVal {
    pub name: Rc<str>,
    pub fields: Vec<(Rc<str>, Value)>,
}

/// Payload of an enum value.
#[derive(Clone, Debug)]
pub enum EnumPayload {
    Unit,
    Tuple(Vec<Value>),
    Struct(Vec<(Rc<str>, Value)>),
}

/// Enum instance (`Option` and `Result` are ordinary enums named `Option` and
/// `Result`).
#[derive(Clone, Debug)]
pub struct EnumVal {
    pub enum_name: Rc<str>,
    pub variant: Rc<str>,
    pub payload: EnumPayload,
}

/// Integer range value (`a..<b` or `a..=b`).
#[derive(Clone, Copy, Debug)]
pub struct RangeVal {
    pub start: i64,
    pub end: i64,
    pub inclusive: bool,
}

impl RangeVal {
    /// Materialises the range into a list of integers (empty when `end < start`).
    pub fn to_values(&self) -> Vec<Value> {
        let mut out = Vec::new();
        if self.end < self.start {
            return out;
        }
        let mut i = self.start;
        loop {
            if self.inclusive {
                out.push(Value::Int(i));
                if i == i64::MAX {
                    break;
                }
                i += 1;
                if i > self.end {
                    break;
                }
            } else {
                if i >= self.end {
                    break;
                }
                out.push(Value::Int(i));
                if i == i64::MAX {
                    break;
                }
                i += 1;
            }
        }
        out
    }

    pub fn contains(&self, x: i64) -> bool {
        if self.inclusive {
            x >= self.start && x <= self.end
        } else {
            x >= self.start && x < self.end
        }
    }

    pub fn len(&self) -> usize {
        if self.end < self.start {
            return 0;
        }
        let span = (self.end as i128) - (self.start as i128);
        let n = if self.inclusive { span + 1 } else { span };
        if n < 0 {
            0
        } else {
            n.min(usize::MAX as i128) as usize
        }
    }
}

/// State of an iterator value. Iterators are eager snapshots with a cursor;
/// adapters (`map`, `filter`, ...) build a new snapshot.
#[derive(Debug)]
pub struct IterState {
    pub items: Vec<Value>,
    pub pos: usize,
}

impl IterState {
    pub fn new(items: Vec<Value>) -> IterState {
        IterState { items, pos: 0 }
    }

    pub fn next(&mut self) -> Option<Value> {
        if self.pos < self.items.len() {
            let v = self.items[self.pos].clone();
            self.pos += 1;
            Some(v)
        } else {
            None
        }
    }

    pub fn remaining(&mut self) -> Vec<Value> {
        let rest = self.items.split_off(self.pos.min(self.items.len()));
        self.pos = self.items.len();
        rest
    }
}

/// A runtime value.
#[derive(Clone, Debug)]
pub enum Value {
    Unit,
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Char(char),
    /// Immutable shared string (`Rc<str>`), cheap to clone.
    Str(Rc<str>),
    /// Copy-on-write list.
    List(Rc<Vec<Value>>),
    /// Insertion-ordered map with linear key lookup.
    Map(Rc<Vec<(Value, Value)>>),
    /// Insertion-ordered set.
    Set(Rc<Vec<Value>>),
    Tuple(Rc<Vec<Value>>),
    Struct(Rc<StructVal>),
    Enum(Rc<EnumVal>),
    Range(RangeVal),
    Iter(Rc<RefCell<IterState>>),
    Closure(Rc<ClosureVal>),
    Fn(Rc<FnVal>),
    Builtin(Rc<str>),
    /// Mutable, growable string builder (copy-on-write).
    StrBuilder(Rc<String>),
    /// `Shared<T>`: immutable reference-counted value.
    Shared(Rc<Value>),
    /// `Weak<T>`: non-owning reference to a `Shared<T>`.
    Weak(Weak<Value>),
    /// `Box<T>`: unique heap allocation; field access and `*` auto-deref.
    Boxed(Rc<Value>),
    /// A native resource handle (TCP listener/stream, UDP socket, HTTP
    /// server). Handles are opaque values dispatched through `native.rs`.
    Native(Rc<crate::native::NativeObj>),
    /// Placeholder left behind by a `sink` parameter after a move.
    Moved,
}

impl Value {
    pub fn str(s: impl AsRef<str>) -> Value {
        Value::Str(Rc::from(s.as_ref()))
    }

    pub fn string(s: impl AsRef<str>) -> Value {
        Value::Str(Rc::from(s.as_ref()))
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(items))
    }

    pub fn map(entries: Vec<(Value, Value)>) -> Value {
        Value::Map(Rc::new(entries))
    }

    pub fn set(items: Vec<Value>) -> Value {
        Value::Set(Rc::new(items))
    }

    pub fn tuple(items: Vec<Value>) -> Value {
        Value::Tuple(Rc::new(items))
    }

    pub fn enum_value(
        enum_name: impl AsRef<str>,
        variant: impl AsRef<str>,
        payload: EnumPayload,
    ) -> Value {
        Value::Enum(Rc::new(EnumVal {
            enum_name: Rc::from(enum_name.as_ref()),
            variant: Rc::from(variant.as_ref()),
            payload,
        }))
    }

    pub fn some(v: Value) -> Value {
        Value::enum_value("Option", "Some", EnumPayload::Tuple(vec![v]))
    }

    pub fn none() -> Value {
        Value::enum_value("Option", "None", EnumPayload::Unit)
    }

    pub fn ok(v: Value) -> Value {
        Value::enum_value("Result", "Ok", EnumPayload::Tuple(vec![v]))
    }

    pub fn err(v: Value) -> Value {
        Value::enum_value("Result", "Err", EnumPayload::Tuple(vec![v]))
    }

    /// The dynamic type name used for method lookup and diagnostics.
    pub fn type_name(&self) -> &str {
        match self {
            Value::Unit => "Unit",
            Value::Null => "Null",
            Value::Bool(_) => "Bool",
            Value::Int(_) => "Int",
            Value::Float(_) => "Float",
            Value::Char(_) => "Char",
            Value::Str(_) => "String",
            Value::List(_) => "List",
            Value::Map(_) => "Map",
            Value::Set(_) => "Set",
            Value::Tuple(_) => "Tuple",
            Value::Struct(s) => &s.name,
            Value::Enum(e) => &e.enum_name,
            Value::Range(_) => "Range",
            Value::Iter(_) => "Iterator",
            Value::Closure(_) => "Closure",
            Value::Fn(_) | Value::Builtin(_) => "Function",
            Value::StrBuilder(_) => "StringBuilder",
            Value::Shared(_) => "Shared",
            Value::Weak(_) => "Weak",
            Value::Boxed(_) => "Box",
            Value::Native(obj) => crate::native::type_name(obj),
            Value::Moved => "<moved>",
        }
    }

    /// Unwraps `Box`/`Shared` layers for field access and printing.
    pub fn deref_owned(&self) -> Value {
        let mut v = self.clone();
        loop {
            match v {
                Value::Boxed(inner) => v = (*inner).clone(),
                Value::Shared(inner) => v = (*inner).clone(),
                other => return other,
            }
        }
    }

    /// Borrowed view that sees through `Box`/`Shared`.
    pub fn deref_ref(&self) -> &Value {
        let mut v = self;
        loop {
            match v {
                Value::Boxed(inner) => v = inner,
                Value::Shared(inner) => v = inner,
                other => return other,
            }
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&Rc<Vec<Value>>> {
        match self {
            Value::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn is_unit(&self) -> bool {
        matches!(self, Value::Unit)
    }

    /// For `Option`/`Result` enums: returns `(enum_name, variant, payload)`.
    pub fn as_enum(&self) -> Option<&EnumVal> {
        match self {
            Value::Enum(e) => Some(e),
            _ => None,
        }
    }

    /// True for `Option::None`.
    pub fn is_none_option(&self) -> bool {
        matches!(self, Value::Enum(e) if &*e.enum_name == "Option" && &*e.variant == "None")
    }

    /// True for `Option::Some`.
    pub fn is_some_option(&self) -> bool {
        matches!(self, Value::Enum(e) if &*e.enum_name == "Option" && &*e.variant == "Some")
    }

    /// True for `Result::Ok`.
    pub fn is_ok_result(&self) -> bool {
        matches!(self, Value::Enum(e) if &*e.enum_name == "Result" && &*e.variant == "Ok")
    }

    /// True for `Result::Err`.
    pub fn is_err_result(&self) -> bool {
        matches!(self, Value::Enum(e) if &*e.enum_name == "Result" && &*e.variant == "Err")
    }
}

/// Formats a float the way Cantle's `Show` does: whole numbers keep a `.0`
/// suffix so `5.0` stays visibly a float.
pub fn format_float(f: f64) -> String {
    if f.is_nan() {
        return "NaN".to_string();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    if f == f.trunc() && f.abs() < 1e16 {
        format!("{:.1}", f)
    } else {
        format!("{}", f)
    }
}

fn escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_char(c: char) -> String {
    match c {
        '\n' => "'\\n'".to_string(),
        '\r' => "'\\r'".to_string(),
        '\t' => "'\\t'".to_string(),
        '\'' => "'\\''".to_string(),
        '\\' => "'\\\\'".to_string(),
        c => format!("'{}'", c),
    }
}

/// Top-level display of a value: strings are printed raw, everything else
/// uses its `Show` representation.
pub fn show(v: &Value) -> String {
    match v {
        Value::Str(s) => s.to_string(),
        Value::StrBuilder(s) => s.to_string(),
        Value::Char(c) => c.to_string(),
        _ => show_nested(v),
    }
}

/// `Show` representation used inside containers and nested positions:
/// strings and chars are quoted.
pub fn show_nested(v: &Value) -> String {
    match v {
        Value::Unit => "()".to_string(),
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format_float(*f),
        Value::Char(c) => escape_char(*c),
        Value::Str(s) => escape_string(s),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(show_nested).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", show_nested(k), show_nested(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Set(items) => {
            let parts: Vec<String> = items.iter().map(show_nested).collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Tuple(items) => {
            let parts: Vec<String> = items.iter().map(show_nested).collect();
            format!("({})", parts.join(", "))
        }
        Value::Struct(s) => {
            let parts: Vec<String> = s
                .fields
                .iter()
                .map(|(n, v)| format!("{}: {}", n, show_nested(v)))
                .collect();
            if parts.is_empty() {
                format!("{} {{}}", s.name)
            } else {
                format!("{} {{ {} }}", s.name, parts.join(", "))
            }
        }
        Value::Enum(e) => {
            let qualified = match (&*e.enum_name, &*e.variant) {
                ("Option", _) | ("Result", _) => e.variant.to_string(),
                (en, var) => format!("{}::{}", en, var),
            };
            match &e.payload {
                EnumPayload::Unit => qualified,
                EnumPayload::Tuple(items) => {
                    let parts: Vec<String> = items.iter().map(show_nested).collect();
                    format!("{}({})", qualified, parts.join(", "))
                }
                EnumPayload::Struct(fields) => {
                    let parts: Vec<String> = fields
                        .iter()
                        .map(|(n, v)| format!("{}: {}", n, show_nested(v)))
                        .collect();
                    format!("{} {{ {} }}", qualified, parts.join(", "))
                }
            }
        }
        Value::Range(r) => {
            if r.inclusive {
                format!("{}..={}", r.start, r.end)
            } else {
                format!("{}..<{}", r.start, r.end)
            }
        }
        Value::Iter(_) => "<iterator>".to_string(),
        Value::Closure(_) => "<closure>".to_string(),
        Value::Fn(f) => match &f.self_type {
            Some(t) => format!("<fn {}::{}>", t, f.name),
            None => format!("<fn {}>", f.name),
        },
        Value::Builtin(name) => format!("<builtin {}>", name),
        Value::StrBuilder(b) => escape_string(b),
        Value::Shared(inner) => show_nested(inner),
        Value::Weak(_) => "<weak>".to_string(),
        Value::Boxed(inner) => show_nested(inner),
        Value::Native(obj) => format!("<{}>", crate::native::type_name(obj)),
        Value::Moved => "<moved>".to_string(),
    }
}

/// Structural equality (used by `==`, `!=`, `match`, `contains`, map keys...).
pub fn value_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Unit, Value::Unit) | (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x), Value::Float(y)) => (*x as f64) == *y,
        (Value::Float(x), Value::Int(y)) => *x == (*y as f64),
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::List(x), Value::List(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| value_eq(a, b))
        }
        (Value::Tuple(x), Value::Tuple(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| value_eq(a, b))
        }
        (Value::Map(x), Value::Map(y)) => {
            if x.len() != y.len() {
                return false;
            }
            x.iter().all(|(k, v)| {
                y.iter()
                    .find(|(k2, _)| value_eq(k, k2))
                    .map(|(_, v2)| value_eq(v, v2))
                    .unwrap_or(false)
            })
        }
        (Value::Set(x), Value::Set(y)) => {
            x.len() == y.len() && x.iter().all(|v| y.iter().any(|w| value_eq(v, w)))
        }
        (Value::Struct(x), Value::Struct(y)) => {
            x.name == y.name
                && x.fields.len() == y.fields.len()
                && x.fields
                    .iter()
                    .zip(y.fields.iter())
                    .all(|((n1, v1), (n2, v2))| n1 == n2 && value_eq(v1, v2))
        }
        (Value::Enum(x), Value::Enum(y)) => {
            x.enum_name == y.enum_name
                && x.variant == y.variant
                && match (&x.payload, &y.payload) {
                    (EnumPayload::Unit, EnumPayload::Unit) => true,
                    (EnumPayload::Tuple(a), EnumPayload::Tuple(b)) => {
                        a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| value_eq(a, b))
                    }
                    (EnumPayload::Struct(a), EnumPayload::Struct(b)) => {
                        a.len() == b.len()
                            && a.iter()
                                .zip(b.iter())
                                .all(|((n1, v1), (n2, v2))| n1 == n2 && value_eq(v1, v2))
                    }
                    _ => false,
                }
        }
        (Value::Range(x), Value::Range(y)) => {
            x.start == y.start && x.end == y.end && x.inclusive == y.inclusive
        }
        (Value::Fn(x), Value::Fn(y)) => x.name == y.name && x.self_type == y.self_type,
        (Value::Builtin(x), Value::Builtin(y)) => x == y,
        (Value::Closure(x), Value::Closure(y)) => Rc::ptr_eq(x, y),
        (Value::Shared(x), Value::Shared(y)) => Rc::ptr_eq(x, y) || value_eq(x, y),
        (Value::Boxed(x), Value::Boxed(y)) => value_eq(x, y),
        (Value::Native(x), Value::Native(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

/// Ordering used by `sort`, `<`, `<=`, `>`, `>=`, `min`, `max`.
/// Mixed `Int`/`Float` compares numerically. Returns `None` for values that
/// are not orderable (functions, iterators, ...).
pub fn value_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Some(x.cmp(y)),
        (Value::Float(x), Value::Float(y)) => x.partial_cmp(y),
        (Value::Int(x), Value::Float(y)) => (*x as f64).partial_cmp(y),
        (Value::Float(x), Value::Int(y)) => x.partial_cmp(&(*y as f64)),
        (Value::Str(x), Value::Str(y)) => Some(x.as_ref().cmp(y.as_ref())),
        (Value::Char(x), Value::Char(y)) => Some(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        (Value::Unit, Value::Unit) => Some(Ordering::Equal),
        (Value::Tuple(x), Value::Tuple(y)) | (Value::List(x), Value::List(y)) => {
            for (a, b) in x.iter().zip(y.iter()) {
                let c = value_cmp(a, b)?;
                if c != Ordering::Equal {
                    return Some(c);
                }
            }
            Some(x.len().cmp(&y.len()))
        }
        (Value::Struct(x), Value::Struct(y)) if x.name == y.name => {
            for ((_, a), (_, b)) in x.fields.iter().zip(y.fields.iter()) {
                let c = value_cmp(a, b)?;
                if c != Ordering::Equal {
                    return Some(c);
                }
            }
            Some(Ordering::Equal)
        }
        (Value::Enum(x), Value::Enum(y)) if x.enum_name == y.enum_name => {
            fn enum_rank(e: &EnumVal) -> usize {
                match (&*e.enum_name, &*e.variant) {
                    ("Option", "None") => 0,
                    ("Option", "Some") => 1,
                    ("Result", "Ok") => 0,
                    ("Result", "Err") => 1,
                    _ => 0,
                }
            }
            let c = enum_rank(x)
                .cmp(&enum_rank(y))
                .then_with(|| x.variant.cmp(&y.variant));
            if c != Ordering::Equal {
                return Some(c);
            }
            match (&x.payload, &y.payload) {
                (EnumPayload::Tuple(a), EnumPayload::Tuple(b)) => {
                    for (a, b) in a.iter().zip(b.iter()) {
                        let c = value_cmp(a, b)?;
                        if c != Ordering::Equal {
                            return Some(c);
                        }
                    }
                    Some(a.len().cmp(&b.len()))
                }
                _ => Some(Ordering::Equal),
            }
        }
        (Value::Range(x), Value::Range(y)) => {
            Some((x.start, x.end, x.inclusive).cmp(&(y.start, y.end, y.inclusive)))
        }
        _ => None,
    }
}
