//! Tree-walking evaluator for the Cantle 0.1 CST.
//!
//! The interpreter is a dynamic prototype: it executes the existing parser
//! tree directly, with owned GC-free values, copy-on-write collections and
//! runtime checks for mutability, `inout`/`sink` passing and pattern matching.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use cantle_diag::{LineIndex, Span};
use cantle_lexer::{StringPart, Token, TokenKind};
use cantle_parser::{Element, Node, NodeKind, Tree};

use crate::builtins::{builtin_const, is_builtin_fn, prelude_builtin};
use crate::error::{EvalResult, RtError, RunError, Signal};
use crate::format::format_with_spec;
use crate::modules::{Imported, ModuleCtx, ModuleHost};
use crate::program::{
    first_ident_token, first_node, first_token, is_type_node, node_after_token, parse_fn_def,
    plain_single_path,
    pat_path_segs, pattern_simple_name, string_token_value, type_node_name, EnumDef, Program,
    StructDef, TestBlock, VariantKind,
};
use crate::value::*;
/// Maximum number of nested Cantle function calls. Deeper recursion is
/// reported as a runtime error instead of exhausting the host stack.
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_CALL_DEPTH: usize = 1000;
/// A WebAssembly module runs on the host's much smaller stack (about 1 MB in
/// browsers), where the tree-walking interpreter's frames fit only a few
/// hundred levels. The lower limit keeps a wide margin and turns what would
/// be an engine trap into the same regular runtime error a desktop run reports.
#[cfg(target_arch = "wasm32")]
pub const MAX_CALL_DEPTH: usize = 350;
/// Result of walking an import path through module exports.
enum Walked {
    /// The path resolved to an imported item.
    Item(Imported),
    /// A member access on an imported type (`mod.Point.new`, `Color.Red`).
    Member(usize, Rc<str>, Rc<str>),
}
/// A place expression: something assignable or passable as `inout`.
#[derive(Clone, Debug)]
pub enum Place {
    Slot {
        slot: Rc<RefCell<Value>>,
        mutable: bool,
        name: Rc<str>,
        span: Option<Span>,
    },
    Field {
        base: Box<Place>,
        field: Rc<str>,
        span: Option<Span>,
    },
    Index {
        base: Box<Place>,
        index: usize,
        span: Option<Span>,
    },
    TupleIndex {
        base: Box<Place>,
        index: usize,
        span: Option<Span>,
    },
    MapKey {
        base: Box<Place>,
        key: Value,
        span: Option<Span>,
    },
}

/// Outcome of one `for` loop iteration.
enum ForStep {
    /// Keep looping.
    Next,
    /// `break` matched this loop; the payload is the loop's value.
    Stop(Value),
}

impl Place {
    pub fn read(&self) -> Result<Value, RtError> {
        match self {
            Place::Slot { slot, name, .. } => {
                let v = slot.borrow().clone();
                if matches!(v, Value::Moved) {
                    return Err(RtError::error(
                        format!("use of moved value `{}`", name),
                        None,
                    ));
                }
                Ok(v)
            }
            Place::Field { base, field, span } => {
                let b = base.read()?;
                match b.deref_ref() {
                    Value::Struct(s) => s
                        .fields
                        .iter()
                        .find(|(n, _)| &**n == &**field)
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| {
                            RtError::error(
                                format!("type `{}` has no field `{}`", s.name, field),
                                *span,
                            )
                        }),
                    Value::Enum(e) => match &e.payload {
                        EnumPayload::Struct(fields) => fields
                            .iter()
                            .find(|(n, _)| &**n == &**field)
                            .map(|(_, v)| v.clone())
                            .ok_or_else(|| {
                                RtError::error(
                                    format!(
                                        "enum `{}` variant `{}` has no field `{}`",
                                        e.enum_name, e.variant, field
                                    ),
                                    *span,
                                )
                            }),
                        _ => Err(RtError::error(
                            format!(
                                "enum `{}` variant `{}` has no named fields",
                                e.enum_name, e.variant
                            ),
                            *span,
                        )),
                    },
                    other => Err(RtError::error(
                        format!("no field `{}` on type `{}`", field, other.type_name()),
                        *span,
                    )),
                }
            }
            Place::Index { base, index, span } => {
                let b = base.read()?;
                match b.deref_ref() {
                    Value::List(items) => items.get(*index).cloned().ok_or_else(|| {
                        RtError::panic(
                            format!(
                                "index out of bounds: the length is {} but the index is {}",
                                items.len(),
                                index
                            ),
                            *span,
                        )
                    }),
                    Value::Tuple(items) => items.get(*index).cloned().ok_or_else(|| {
                        RtError::panic(
                            format!(
                                "tuple index out of bounds: the length is {} but the index is {}",
                                items.len(),
                                index
                            ),
                            *span,
                        )
                    }),
                    other => Err(RtError::error(
                        format!("cannot index a value of type `{}`", other.type_name()),
                        *span,
                    )),
                }
            }
            Place::TupleIndex { base, index, span } => {
                let b = base.read()?;
                match b.deref_ref() {
                    Value::Tuple(items) => items.get(*index).cloned().ok_or_else(|| {
                        RtError::panic(
                            format!(
                                "tuple index out of bounds: the length is {} but the index is {}",
                                items.len(),
                                index
                            ),
                            *span,
                        )
                    }),
                    other => Err(RtError::error(
                        format!(
                            "tuple index access on a value of type `{}`",
                            other.type_name()
                        ),
                        *span,
                    )),
                }
            }
            Place::MapKey { base, key, span } => {
                let b = base.read()?;
                match b.deref_ref() {
                    Value::Map(entries) => entries
                        .iter()
                        .find(|(k, _)| value_eq(k, key))
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| {
                            RtError::error(
                                format!("key not found in map: {}", show(key)),
                                *span,
                            )
                        }),
                    other => Err(RtError::error(
                        format!("cannot index a value of type `{}`", other.type_name()),
                        *span,
                    )),
                }
            }
        }
    }

    pub fn write(&self, value: Value) -> Result<(), RtError> {
        if let Some(result) = self.write_in_place(value.clone()) {
            return result;
        }
        match self {
            Place::Slot {
                slot,
                mutable,
                name,
                span,
            } => {
                if !*mutable {
                    return Err(RtError::error(
                        format!("cannot assign to immutable binding `{}`", name),
                        *span,
                    ));
                }
                *slot.borrow_mut() = value;
                Ok(())
            }
            Place::Field { base, field, span } => {
                let b = base.read()?;
                match b {
                    Value::Struct(mut rc) => {
                        set_struct_field(Rc::make_mut(&mut rc), field, value, *span)?;
                        base.write(Value::Struct(rc))
                    }
                    Value::Boxed(inner) => {
                        let mut inner_v = (*inner).clone();
                        set_field_on_value(&mut inner_v, field, value, *span)?;
                        base.write(Value::Boxed(Rc::new(inner_v)))
                    }
                    Value::Shared(_) => Err(RtError::error(
                        format!("cannot mutate field `{}` of a `Shared` value", field),
                        *span,
                    )),
                    Value::Enum(mut rc) => {
                        let e = Rc::make_mut(&mut rc);
                        match &mut e.payload {
                            EnumPayload::Struct(fields) => {
                                if let Some(entry) = fields.iter_mut().find(|(n, _)| &**n == &**field)
                                {
                                    entry.1 = value;
                                } else {
                                    return Err(RtError::error(
                                        format!(
                                            "enum `{}` variant `{}` has no field `{}`",
                                            e.enum_name, e.variant, field
                                        ),
                                        *span,
                                    ));
                                }
                            }
                            _ => {
                                return Err(RtError::error(
                                    format!(
                                        "enum `{}` variant `{}` has no named fields",
                                        e.enum_name, e.variant
                                    ),
                                    *span,
                                ))
                            }
                        }
                        base.write(Value::Enum(rc))
                    }
                    other => Err(RtError::error(
                        format!("no field `{}` on type `{}`", field, other.type_name()),
                        *span,
                    )),
                }
            }
            Place::Index { base, index, span } => {
                let b = base.read()?;
                match b {
                    Value::List(mut rc) => {
                        if *index >= rc.len() {
                            return Err(RtError::panic(
                                format!(
                                    "index out of bounds: the length is {} but the index is {}",
                                    rc.len(),
                                    index
                                ),
                                *span,
                            ));
                        }
                        Rc::make_mut(&mut rc)[*index] = value;
                        base.write(Value::List(rc))
                    }
                    Value::Tuple(mut rc) => {
                        if *index >= rc.len() {
                            return Err(RtError::panic(
                                format!(
                                    "tuple index out of bounds: the length is {} but the index is {}",
                                    rc.len(),
                                    index
                                ),
                                *span,
                            ));
                        }
                        Rc::make_mut(&mut rc)[*index] = value;
                        base.write(Value::Tuple(rc))
                    }
                    Value::Boxed(inner) => {
                        let mut inner_v = (*inner).clone();
                        index_write_value(&mut inner_v, *index, value, *span)?;
                        base.write(Value::Boxed(Rc::new(inner_v)))
                    }
                    other => Err(RtError::error(
                        format!("cannot index a value of type `{}`", other.type_name()),
                        *span,
                    )),
                }
            }
            Place::TupleIndex { base, index, span } => {
                let b = base.read()?;
                match b {
                    Value::Tuple(mut rc) => {
                        if *index >= rc.len() {
                            return Err(RtError::panic(
                                format!(
                                    "tuple index out of bounds: the length is {} but the index is {}",
                                    rc.len(),
                                    index
                                ),
                                *span,
                            ));
                        }
                        Rc::make_mut(&mut rc)[*index] = value;
                        base.write(Value::Tuple(rc))
                    }
                    other => Err(RtError::error(
                        format!(
                            "tuple index access on a value of type `{}`",
                            other.type_name()
                        ),
                        *span,
                    )),
                }
            }
            Place::MapKey { base, key, span } => {
                let b = base.read()?;
                match b {
                    Value::Map(mut rc) => {
                        let entries = Rc::make_mut(&mut rc);
                        if let Some(entry) = entries.iter_mut().find(|(k, _)| value_eq(k, key)) {
                            entry.1 = value;
                        } else {
                            entries.push((key.clone(), value));
                        }
                        base.write(Value::Map(rc))
                    }
                    other => Err(RtError::error(
                        format!("cannot index a value of type `{}`", other.type_name()),
                        *span,
                    )),
                }
            }
        }
    }

    /// Marks this place as moved-out, as a `sink` argument does. Unlike
    /// `write`, this is allowed for immutable (`let`) bindings too: the value
    /// has left the binding, so it cannot be read again. A `var` binding
    /// becomes usable again once it is assigned a new value.
    pub fn mark_moved(&self) {
        match self {
            Place::Slot { slot, .. } => {
                *slot.borrow_mut() = Value::Moved;
            }
            other => {
                let _ = other.write(Value::Moved);
            }
        }
    }

    /// Writes `value` into a nested place by mutating the container chain in
    /// place through its root slot. `read` followed by `write` bumps the
    /// container's `Rc` refcount, so `Rc::make_mut` would deep-clone it on
    /// every nested write; going through the root slot keeps `xs[i] = v`
    /// O(1) instead of O(len(xs)). Returns `None` when the place is not a
    /// plain slot-rooted chain of fields and indices, so the caller falls
    /// back to the generic path (which also reports its diagnostics).
    fn write_in_place(&self, value: Value) -> Option<Result<(), RtError>> {
        // Fast path: `x.field = value` / `self.field = value`, the most common
        // nested write, needs no step list at all.
        if let Place::Field { base, field, .. } = self {
            if let Place::Slot {
                slot,
                mutable,
                name,
                span,
            } = &**base
            {
                if !*mutable {
                    return Some(Err(RtError::error(
                        format!("cannot assign to immutable binding `{}`", name),
                        *span,
                    )));
                }
                let mut root = slot.borrow_mut();
                match &mut *root {
                    Value::Struct(rc) => {
                        let s = Rc::make_mut(rc);
                        if s.fields.iter().any(|(n, _)| &**n == &**field) {
                            return Some(set_struct_field(s, field, value, *span));
                        }
                    }
                    Value::Enum(rc) => {
                        let e = Rc::make_mut(rc);
                        if let EnumPayload::Struct(fields) = &mut e.payload {
                            if let Some(entry) = fields.iter_mut().find(|(n, _)| &**n == &**field) {
                                entry.1 = value;
                                return Some(Ok(()));
                            }
                        }
                    }
                    _ => {}
                }
                // Anything else (missing field, boxed value, wrong type) goes
                // through the generic path below for its usual diagnostics.
            }
        }
        let mut steps: Vec<ChainStep> = Vec::new();
        let mut cur = self;
        let slot = loop {
            match cur {
                Place::Field { base, field, .. } => {
                    steps.push(ChainStep::Field(field));
                    cur = base;
                }
                Place::Index { base, index, .. } => {
                    steps.push(ChainStep::Index(*index));
                    cur = base;
                }
                Place::TupleIndex { base, index, .. } => {
                    steps.push(ChainStep::TupleIndex(*index));
                    cur = base;
                }
                Place::Slot {
                    slot,
                    mutable,
                    name,
                    span,
                } => {
                    if steps.is_empty() {
                        return None;
                    }
                    if !*mutable {
                        return Some(Err(RtError::error(
                            format!("cannot assign to immutable binding `{}`", name),
                            *span,
                        )));
                    }
                    break slot;
                }
                _ => return None,
            }
        };
        let mut root = slot.borrow_mut();
        // Validate the whole chain before touching it, so a step that needs
        // the generic path falls back with its original error or panic.
        {
            let mut probe: &Value = &root;
            for step in steps.iter().rev() {
                probe = match step {
                    ChainStep::Field(field) => match probe {
                        Value::Struct(s) => &s.fields.iter().find(|(n, _)| &**n == &***field)?.1,
                        Value::Enum(e) => match &e.payload {
                            EnumPayload::Struct(fields) => {
                                &fields.iter().find(|(n, _)| &**n == &***field)?.1
                            }
                            _ => return None,
                        },
                        _ => return None,
                    },
                    ChainStep::Index(index) => match probe {
                        Value::List(items) => items.get(*index)?,
                        Value::Tuple(items) => items.get(*index)?,
                        _ => return None,
                    },
                    ChainStep::TupleIndex(index) => match probe {
                        Value::Tuple(items) => items.get(*index)?,
                        _ => return None,
                    },
                };
            }
        }
        let mut target: &mut Value = &mut root;
        for step in steps.iter().rev() {
            let next: &mut Value = match step {
                ChainStep::Field(field) => match target {
                    Value::Struct(rc) => {
                        let s = Rc::make_mut(rc);
                        &mut s
                            .fields
                            .iter_mut()
                            .find(|(n, _)| &**n == &***field)
                            .unwrap()
                            .1
                    }
                    Value::Enum(rc) => {
                        let e = Rc::make_mut(rc);
                        match &mut e.payload {
                            EnumPayload::Struct(fields) => &mut fields
                                .iter_mut()
                                .find(|(n, _)| &**n == &***field)
                                .unwrap()
                                .1,
                            _ => unreachable!(),
                        }
                    }
                    _ => unreachable!(),
                },
                ChainStep::Index(index) => match target {
                    Value::List(items) => &mut Rc::make_mut(items)[*index],
                    Value::Tuple(items) => &mut Rc::make_mut(items)[*index],
                    _ => unreachable!(),
                },
                ChainStep::TupleIndex(index) => match target {
                    Value::Tuple(items) => &mut Rc::make_mut(items)[*index],
                    _ => unreachable!(),
                },
            };
            target = next;
        }
        *target = value;
        Some(Ok(()))
    }
}

/// One step of a slot-rooted place chain, used by `Place::write_in_place`.
enum ChainStep<'a> {
    Field(&'a Rc<str>),
    Index(usize),
    TupleIndex(usize),
}

fn set_struct_field(
    s: &mut StructVal,
    field: &str,
    value: Value,
    span: Option<Span>,
) -> Result<(), RtError> {
    if let Some(entry) = s.fields.iter_mut().find(|(n, _)| &**n == field) {
        entry.1 = value;
        Ok(())
    } else {
        Err(RtError::error(
            format!("type `{}` has no field `{}`", s.name, field),
            span,
        ))
    }
}

fn set_field_on_value(
    v: &mut Value,
    field: &str,
    value: Value,
    span: Option<Span>,
) -> Result<(), RtError> {
    match v {
        Value::Struct(rc) => set_struct_field(Rc::make_mut(rc), field, value, span),
        Value::Boxed(inner) => {
            let mut inner_v = (**inner).clone();
            set_field_on_value(&mut inner_v, field, value, span)?;
            *inner = Rc::new(inner_v);
            Ok(())
        }
        Value::Shared(_) => Err(RtError::error(
            format!("cannot mutate field `{}` of a `Shared` value", field),
            span,
        )),
        other => Err(RtError::error(
            format!("no field `{}` on type `{}`", field, other.type_name()),
            span,
        )),
    }
}

fn index_write_value(
    v: &mut Value,
    index: usize,
    value: Value,
    span: Option<Span>,
) -> Result<(), RtError> {
    match v {
        Value::List(rc) => {
            let items = Rc::make_mut(rc);
            if index >= items.len() {
                return Err(RtError::panic(
                    format!(
                        "index out of bounds: the length is {} but the index is {}",
                        items.len(),
                        index
                    ),
                    span,
                ));
            }
            items[index] = value;
            Ok(())
        }
        Value::Tuple(rc) => {
            let items = Rc::make_mut(rc);
            if index >= items.len() {
                return Err(RtError::panic(
                    format!(
                        "tuple index out of bounds: the length is {} but the index is {}",
                        items.len(),
                        index
                    ),
                    span,
                ));
            }
            items[index] = value;
            Ok(())
        }
        Value::Boxed(inner) => {
            let mut inner_v = (**inner).clone();
            index_write_value(&mut inner_v, index, value, span)?;
            *inner = Rc::new(inner_v);
            Ok(())
        }
        other => Err(RtError::error(
            format!("cannot index a value of type `{}`", other.type_name()),
            span,
        )),
    }
}

/// Source-level argument: an expression node (or a trailing block) and an
/// optional named-argument label.
pub struct ArgSpec<'a> {
    pub name: Option<String>,
    pub node: &'a Node,
    pub is_block: bool,
}

enum SelfArg {
    Value(Value),
    Place(Place),
    Sink { place: Option<Place>, value: Value },
}

enum Callee {
    User {
        def: Rc<FnDef>,
        self_type: Option<Rc<str>>,
        /// Module that defines the function.
        module: usize,
    },
    Closure(Rc<ClosureVal>),
    Builtin(Rc<str>),
    Variant {
        enum_name: Rc<str>,
        variant: Rc<str>,
        /// Module that defines the enum.
        module: usize,
    },
    Struct {
        def: Rc<StructDef>,
        module: usize,
    },
}

/// Result of a built-in method call: the returned value and, for mutating
/// methods, the updated receiver to write back into its place.
pub struct MethodOut {
    pub value: Value,
    pub updated_recv: Option<Value>,
}

/// Outcome of a single `test` block.
#[derive(Clone, Debug)]
pub struct TestOutcome {
    pub name: String,
    pub failure: Option<String>,
}

/// The tree-walking interpreter.
pub struct Interpreter {
    pub prog: Rc<Program>,
    pub source: Rc<str>,
    pub file: String,
    pub args: Vec<String>,
    pub(crate) scopes: Vec<Vec<(Rc<str>, Binding)>>,
    pub(crate) globals: HashMap<String, Binding>,
    current_self_type: Vec<Rc<str>>,
    /// Shared `"self"` name, reused for every `self` binding instead of
    /// allocating a fresh `Rc<str>` on each call.
    self_name: Rc<str>,
    /// Type-name strings handed to `current_self_type` while a method runs.
    /// One entry per type that has had a method called, so repeated calls do
    /// not allocate a new `Rc<str>` for the same name.
    type_name_cache: Vec<(String, Rc<str>)>,
    fn_depth: usize,
    prelude_io: bool,
    consts_ready: bool,
    line_index: LineIndex,
    /// Module graph when the program is loaded from files (`cantle run`,
    /// `cantle test`, `cantle eval`). `None` for single-file embedding.
    pub host: Option<Rc<RefCell<ModuleHost>>>,
    /// Id of the module whose context is active in this interpreter.
    pub current_module: usize,
    /// Persistent Python session of the `std.py` bridge, started on first use.
    pub(crate) py: Option<crate::python::Session>,
}

impl Interpreter {
    /// Creates an interpreter for a single-file program (no module graph).
    pub fn new(
        prog: Rc<Program>,
        file: &str,
        source: Rc<str>,
        args: Vec<String>,
    ) -> Interpreter {
        let line_index = LineIndex::new(&source);
        Interpreter {
            prog,
            source,
            file: file.to_string(),
            args,
            scopes: Vec::new(),
            globals: HashMap::new(),
            current_self_type: Vec::new(),
            self_name: Rc::from("self"),
            type_name_cache: Vec::new(),
            fn_depth: 0,
            prelude_io: false,
            consts_ready: false,
            line_index,
            host: None,
            current_module: 0,
            py: None,
        }
    }

    /// Creates an interpreter that runs module `module` of a loaded program.
    pub fn with_host(
        host: Rc<RefCell<ModuleHost>>,
        module: usize,
        args: Vec<String>,
    ) -> Interpreter {
        let (prog, source, file, globals, consts_ready, line_index) = {
            let mut h = host.borrow_mut();
            let md = &mut h.modules[module];
            let prog = md.prog.clone();
            match md.ctx.take() {
                Some(c) => (prog, c.source, c.file, c.globals, c.consts_ready, c.line_index),
                None => (
                    prog,
                    md.source.clone(),
                    md.file.clone(),
                    HashMap::new(),
                    false,
                    LineIndex::new(&md.source),
                ),
            }
        };
        Interpreter {
            prog,
            source,
            file,
            args,
            scopes: Vec::new(),
            globals,
            current_self_type: Vec::new(),
            self_name: Rc::from("self"),
            type_name_cache: Vec::new(),
            fn_depth: 0,
            prelude_io: false,
            consts_ready,
            line_index,
            host: Some(host),
            current_module: module,
            py: None,
        }
    }

    /// Makes module `target` the active module and returns the previous one.
    ///
    /// The active module's state lives in `self`; every other module keeps its
    /// state in the shared [`ModuleHost`], so switching is a cheap swap.
    pub(crate) fn switch_module(&mut self, target: usize) -> usize {
        let prev = self.current_module;
        if prev == target {
            return prev;
        }
        let Some(host) = self.host.clone() else {
            return prev;
        };
        let mut h = host.borrow_mut();
        let cur = ModuleCtx {
            source: self.source.clone(),
            file: std::mem::take(&mut self.file),
            line_index: std::mem::replace(&mut self.line_index, LineIndex::new("")),
            globals: std::mem::take(&mut self.globals),
            consts_ready: std::mem::replace(&mut self.consts_ready, false),
        };
        h.modules[prev].ctx = Some(cur);
        let tgt_prog = h.modules[target].prog.clone();
        let tgt = h.modules[target]
            .ctx
            .take()
            .expect("module context is already active");
        self.prog = tgt_prog;
        self.source = tgt.source;
        self.file = tgt.file;
        self.line_index = tgt.line_index;
        self.globals = tgt.globals;
        self.consts_ready = tgt.consts_ready;
        self.current_module = target;
        prev
    }

    /// Makes `print` and `println` available without an import (used by `eval`).
    pub fn with_io_prelude(mut self) -> Interpreter {
        self.prelude_io = true;
        self
    }

    pub fn warnings(&self) -> &[String] {
        &self.prog.warnings
    }

    /// Renders a runtime diagnostic in English with `file:line:column`.
    pub fn render_error(&self, err: &RtError) -> String {
        let mut out = String::new();
        match err.code() {
            Some(code) => out.push_str(&format!("{}[{}]: {}\n", err.label(), code, err.message)),
            None => out.push_str(&format!("{}: {}\n", err.label(), err.message)),
        }
        if let Some(span) = err.span {
            let (file, source, line_index) = self.error_context(err);
            let (line, col) = line_index.line_col(&source, span.start);
            out.push_str(&format!("  --> {}:{}:{}\n", file, line, col));
            let text = line_index.line_text(&source, line - 1);
            let line_str = line.to_string();
            let pad = " ".repeat(line_str.len());
            out.push_str(&format!("{} |\n", pad));
            out.push_str(&format!("{} | {}\n", line_str, text));
            let start_col = line_index
                .line_col(&source, line_index.line_start(line - 1))
                .1;
            let caret_col = col.saturating_sub(start_col);
            let width = {
                let end = span.end.min(source.len());
                let (_, end_col) = line_index.line_col(&source, end);
                let end_line = line_index.line_of(end);
                if end_line == line - 1 && end_col > col {
                    end_col - col
                } else {
                    1
                }
            };
            let caret = "^".repeat(width.max(1));
            out.push_str(&format!(
                "{} | {}{}\n",
                pad,
                " ".repeat(caret_col),
                caret
            ));
        }
        out
    }

    /// File name, source text and line index a diagnostic refers to. Errors
    /// raised in another module carry that module's id.
    fn error_context(&self, err: &RtError) -> (String, Rc<str>, LineIndex) {
        if let (Some(m), Some(host)) = (err.module, &self.host) {
            let h = host.borrow();
            if let Some(md) = h.modules.get(m) {
                return (md.file.clone(), md.source.clone(), LineIndex::new(&md.source));
            }
        }
        (
            self.file.clone(),
            self.source.clone(),
            LineIndex::new(&self.source),
        )
    }

    /// Evaluates all `const` items once.
    pub fn init_consts(&mut self) -> Result<(), RtError> {
        if self.consts_ready {
            return Ok(());
        }
        self.consts_ready = true;
        let consts: Vec<(Rc<str>, Rc<Node>, Span)> = self.prog.consts.clone();
        for (name, expr, span) in consts {
            let saved_scopes = std::mem::take(&mut self.scopes);
            let value = match self.eval_expr(&expr) {
                Ok(v) => v,
                Err(sig) => {
                    self.scopes = saved_scopes;
                    let mut e = sig.into_runtime_error();
                    e.tag_module(self.current_module);
                    return Err(e);
                }
            };
            self.scopes = saved_scopes;
            self.globals
                .insert(name.to_string(), Binding::new(value, false));
            let _ = span;
        }
        Ok(())
    }

    /// Runs the program's `main` function.
    pub fn run_main(&mut self) -> Result<(), RunError> {
        self.init_consts().map_err(RunError::Runtime)?;
        let main = self.prog.fns.get("main").cloned();
        let Some(main) = main else {
            return Err(RunError::Runtime(RtError::error(
                "no `main` function found",
                None,
            )));
        };
        if !main.params.is_empty() {
            return Err(RunError::Runtime(RtError::error(
                "`main` must not take parameters; use `std.env.args()` for command-line arguments",
                Some(main.span),
            )));
        }
        let module = self.current_module;
        match self.call_user_fn_values(&main, None, module, None, Vec::new(), main.span) {
            Ok(_) => Ok(()),
            Err(sig) => Err(RunError::from_signal(sig)),
        }
    }

    /// Runs all `test` blocks of the active module in isolated interpreter states.
    pub fn run_tests(&self) -> Vec<TestOutcome> {
        let mut out = Vec::new();
        for tb in &self.prog.tests {
            out.push(self.run_one_test(tb));
        }
        out
    }

    /// Runs one `test` block in a fresh interpreter state for the same module.
    pub(crate) fn run_one_test(&self, tb: &TestBlock) -> TestOutcome {
        let mut interp = self.fresh_same_module();
        let result = (|| -> Result<(), RtError> {
            interp.init_consts()?;
            match interp.eval_block(&tb.block) {
                Ok(_) => Ok(()),
                Err(Signal::Exit(code)) => Err(RtError::error(
                    format!("test called `exit({})`", code),
                    Some(tb.span),
                )),
                Err(sig) => Err(sig.into_runtime_error()),
            }
        })();
        let failure = match result {
            Ok(()) => None,
            Err(mut e) => {
                e.tag_module(interp.current_module);
                let (file, source, line_index) = interp.error_context(&e);
                let mut msg = e.message.clone();
                if let Some(sp) = e.span {
                    let (l, c) = line_index.line_col(&source, sp.start);
                    msg = format!("{} ({}:{}:{})", msg, file, l, c);
                }
                Some(msg)
            }
        };
        TestOutcome {
            name: tb.name.clone(),
            failure,
        }
    }

    /// A fresh interpreter for the active module (used to isolate tests).
    fn fresh_same_module(&self) -> Interpreter {
        Interpreter {
            prog: self.prog.clone(),
            source: self.source.clone(),
            file: self.file.clone(),
            args: self.args.clone(),
            scopes: Vec::new(),
            globals: HashMap::new(),
            current_self_type: Vec::new(),
            self_name: Rc::from("self"),
            type_name_cache: Vec::new(),
            fn_depth: 0,
            prelude_io: self.prelude_io,
            consts_ready: false,
            line_index: LineIndex::new(&self.source),
            host: self.host.clone(),
            current_module: self.current_module,
            py: None,
        }
    }

    /// Evaluates a statement fragment (`parse_fragment`) and returns the value
    /// of the last expression statement, if any.
    pub fn eval_fragment(&mut self, tree: &Tree) -> Result<Option<Value>, RunError> {
        self.init_consts().map_err(RunError::Runtime)?;
        self.scopes.push(Vec::new());
        let result = (|| -> Result<Option<Value>, Signal> {
            let stmts: Vec<&Node> = tree.root.children.iter().filter_map(|e| e.as_node()).collect();
            let mut last_value = None;
            for (i, st) in stmts.iter().enumerate() {
                let is_last = i + 1 == stmts.len();
                if is_last && st.kind == NodeKind::ExprStmt {
                    let expr = first_node(st)
                        .ok_or_else(|| Signal::error("empty expression statement", Some(st.span)))?;
                    last_value = Some(self.eval_expr(expr)?);
                } else {
                    self.eval_stmt(st)?;
                }
            }
            Ok(last_value)
        })();
        self.scopes.pop();
        result.map_err(RunError::from_signal)
    }

    /// Evaluates a REPL line: like [`Interpreter::eval_fragment`], but `let`
    /// and `var` bindings stay alive for the following lines.
    pub fn eval_repl(&mut self, tree: &Tree, src: &str) -> Result<Option<Value>, RunError> {
        self.init_consts().map_err(RunError::Runtime)?;
        if self.scopes.is_empty() {
            self.scopes.push(Vec::new());
        }
        let saved_source = std::mem::replace(&mut self.source, Rc::from(src));
        let saved_index = std::mem::replace(&mut self.line_index, LineIndex::new(src));
        let result = (|| -> Result<Option<Value>, Signal> {
            let stmts: Vec<&Node> = tree.root.children.iter().filter_map(|e| e.as_node()).collect();
            let mut last_value = None;
            for (i, st) in stmts.iter().enumerate() {
                let is_last = i + 1 == stmts.len();
                if is_last && st.kind == NodeKind::ExprStmt {
                    let expr = first_node(st)
                        .ok_or_else(|| Signal::error("empty expression statement", Some(st.span)))?;
                    last_value = Some(self.eval_expr(expr)?);
                } else {
                    self.eval_stmt(st)?;
                }
            }
            Ok(last_value)
        })();
        match result {
            Ok(v) => {
                self.source = saved_source;
                self.line_index = saved_index;
                Ok(v)
            }
            // Keep the text that was just evaluated so the caller can render
            // the error with the line the user typed it on.
            Err(sig) => Err(RunError::from_signal(sig)),
        }
    }

    /// Refreshes the indexed program and the source text after the REPL
    /// added new items (`fn`, `struct`, `enum`, `impl`, `const`, ...) to the
    /// active module with [`ModuleHost::repl_add_items`].
    pub fn repl_reload_program(&mut self) {
        let host = self.host.clone();
        let Some(host) = host else {
            return;
        };
        let (prog, source, line_index) = {
            let h = host.borrow();
            let md = &h.modules[self.current_module];
            (md.prog.clone(), md.source.clone(), md.line_index.clone())
        };
        if prog.consts.len() > self.prog.consts.len() {
            // New constants must be evaluated before the next expression.
            self.consts_ready = false;
        }
        self.prog = prog;
        self.source = source;
        self.line_index = line_index;
    }

    // ------------------------------------------------------------------
    // Environment helpers
    // ------------------------------------------------------------------

    pub(crate) fn lookup_binding(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            for (n, b) in scope.iter().rev() {
                if &**n == name {
                    return Some(b.clone());
                }
            }
        }
        self.globals.get(name).cloned()
    }

    /// Reads the value of a binding without cloning its `Binding` handle.
    /// Returns `None` when no binding with that name is visible. Used on the
    /// hot path of reading a plain variable; `Value::Moved` is returned as-is
    /// so callers keep their own moved-value diagnostics.
    #[inline]
    pub(crate) fn read_binding(&self, name: &str) -> Option<Value> {
        for scope in self.scopes.iter().rev() {
            for (n, b) in scope.iter().rev() {
                if &**n == name {
                    return Some(b.slot.borrow().clone());
                }
            }
        }
        self.globals.get(name).map(|b| b.read())
    }

    /// Like [`Self::lookup_binding`], but also hands back the binding's own
    /// name handle so callers (`Place::Slot`) can reuse it instead of
    /// allocating a new `Rc<str>` on every assignment or method call.
    pub(crate) fn lookup_binding_named(&self, name: &str) -> Option<(Rc<str>, Binding)> {
        for scope in self.scopes.iter().rev() {
            for (n, b) in scope.iter().rev() {
                if &**n == name {
                    return Some((n.clone(), b.clone()));
                }
            }
        }
        self.globals
            .get(name)
            .map(|b| (Rc::from(name), b.clone()))
    }

    fn is_local_binding(&self, name: &str) -> bool {
        for scope in self.scopes.iter().rev() {
            for (n, _) in scope.iter().rev() {
                if &**n == name {
                    return true;
                }
            }
        }
        false
    }

    /// True when a field-access base is `self` or a plain local variable, so
    /// the whole `base.field` chain is a value field access and never a path
    /// into a module, namespace or type (`std.io.println`, `Self::new`).
    fn field_base_is_local(&self, base: &Node, src: &str) -> bool {
        match base.kind {
            NodeKind::ExprSelf => first_token(base)
                .map(|t| t.text(src) == "self")
                .unwrap_or(false),
            _ => plain_single_path(base, src)
                .map(|name| self.is_local_binding(name))
                .unwrap_or(false),
        }
    }

    pub(crate) fn define(&mut self, name: Rc<str>, value: Value, mutable: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push((name, Binding::new(value, mutable)));
        } else {
            self.globals
                .insert(name.to_string(), Binding::new(value, mutable));
        }
    }

    pub(crate) fn install_binds(&mut self, binds: Vec<(Rc<str>, Value)>, mutable: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            for (n, v) in binds {
                scope.push((n, Binding::new(v, mutable)));
            }
        } else {
            for (n, v) in binds {
                self.globals.insert(n.to_string(), Binding::new(v, mutable));
            }
        }
    }

    fn current_type(&self) -> Option<Rc<str>> {
        self.current_self_type.last().cloned()
    }

    /// Returns the `Rc<str>` for a dynamic type name, reusing the cached
    /// allocation when the same type already had a method called on it.
    fn self_type_rc(&mut self, name: &str) -> Rc<str> {
        if let Some((_, rc)) = self.type_name_cache.iter().find(|(k, _)| k == name) {
            return rc.clone();
        }
        let rc: Rc<str> = Rc::from(name);
        self.type_name_cache.push((name.to_string(), rc.clone()));
        rc
    }

    // ------------------------------------------------------------------
    // Statements and blocks
    // ------------------------------------------------------------------

    pub(crate) fn eval_block(&mut self, block: &Node) -> EvalResult {
        self.scopes.push(Vec::new());
        let r = self.eval_block_inner(block);
        self.scopes.pop();
        r
    }

    fn eval_block_inner(&mut self, block: &Node) -> EvalResult {
        // Count statements first so the hot path does not allocate a `Vec`.
        let total = block.children.iter().filter(|e| e.as_node().is_some()).count();
        if total == 0 {
            return Ok(Value::Unit);
        }
        let mut index = 0usize;
        for e in block.children.iter() {
            let Some(st) = e.as_node() else { continue };
            index += 1;
            if index == total {
                if st.kind == NodeKind::ExprStmt {
                    let expr = first_node(st)
                        .ok_or_else(|| Signal::error("empty expression statement", Some(st.span)))?;
                    return self.eval_expr(expr);
                }
                return self.eval_stmt(st);
            }
            self.eval_stmt(st)?;
        }
        Ok(Value::Unit)
    }

    pub(crate) fn eval_stmt(&mut self, stmt: &Node) -> EvalResult {
        match stmt.kind {
            NodeKind::LetStmt => {
                let src = self.source.clone();
                let mutable = stmt
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src) == "var")
                    .unwrap_or(false);
                let pattern = stmt
                    .children
                    .iter()
                    .filter_map(|e| e.as_node())
                    .find(|n| is_pattern_node(n.kind))
                    .ok_or_else(|| Signal::error("binding pattern expected", Some(stmt.span)))?;
                let init = node_after_token(stmt, &src, "=").ok_or_else(|| {
                    Signal::error(
                        "a `let`/`var` binding must have an initializer in Cantle 0.1",
                        Some(stmt.span),
                    )
                })?;
                let value = self.eval_expr(init)?;
                let mut binds = Vec::new();
                if !self.match_pattern(pattern, &value, &mut binds)? {
                    return Err(Signal::error(
                        format!("pattern does not match value {}", show_nested(&value)),
                        Some(pattern.span),
                    ));
                }
                self.install_binds(binds, mutable);
                Ok(Value::Unit)
            }
            NodeKind::AssignStmt => {
                // Fast path: `x = expr` and `x op= expr` on a plain mutable
                // variable, without building a `Place` or cloning strings.
                if let Some(result) = self.eval_plain_assign(stmt) {
                    return result;
                }
                let src = self.source.clone();
                let mut kids = stmt.children.iter().filter_map(|e| e.as_node());
                let (Some(lhs), Some(rhs)) = (kids.next(), kids.next()) else {
                    return Err(Signal::error("malformed assignment", Some(stmt.span)));
                };
                let op = stmt
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src))
                    .unwrap_or("=");
                let place = self.place_of(lhs)?.ok_or_else(|| {
                    Signal::error(
                        "left-hand side of an assignment must be a variable, field, or index",
                        Some(lhs.span),
                    )
                })?;
                let new_value = if op == "=" {
                    self.eval_expr(rhs)?
                } else {
                    let op_base = &op[..op.len().saturating_sub(1)];
                    let cur = place.read().map_err(Signal::from)?;
                    let val = self.eval_expr(rhs)?;
                    self.apply_binop(op_base, cur, val, stmt.span)?
                };
                place.write(new_value).map_err(Signal::from)?;
                Ok(Value::Unit)
            }
            NodeKind::ExpectStmt => {
                let nodes: Vec<&Node> = stmt.children.iter().filter_map(|e| e.as_node()).collect();
                if nodes.is_empty() {
                    return Err(Signal::error("`expect` requires a condition", Some(stmt.span)));
                }
                let cond = self.eval_expr(nodes[0])?;
                let ok = cond.as_bool().ok_or_else(|| {
                    Signal::error(
                        format!(
                            "`expect` condition must be Bool, found `{}`",
                            cond.type_name()
                        ),
                        Some(nodes[0].span),
                    )
                })?;
                if ok {
                    return Ok(Value::Unit);
                }
                let msg = if nodes.len() > 1 {
                    let m = self.eval_expr(nodes[1])?;
                    match m {
                        Value::Str(s) => s.to_string(),
                        other => show(&other),
                    }
                } else {
                    "expectation failed".to_string()
                };
                Err(Signal::throw(RtError::expect(msg, Some(stmt.span))))
            }
            NodeKind::ExprStmt => {
                let expr = first_node(stmt)
                    .ok_or_else(|| Signal::error("empty expression statement", Some(stmt.span)))?;
                self.eval_expr(expr)
            }
            _ => Err(Signal::error(
                format!("unexpected statement node `{}`", stmt.kind.name()),
                Some(stmt.span),
            )),
        }
    }

    /// Fast path for `x = expr` and `x op= expr` where `x` is a plain mutable
    /// variable. Returns `None` for every other shape (field/index targets,
    /// immutable or moved bindings, malformed statements) so the general
    /// assignment path runs and reports its usual diagnostics.
    fn eval_plain_assign(&mut self, stmt: &Node) -> Option<EvalResult> {
        let mut kids = stmt.children.iter().filter_map(|e| e.as_node());
        let (lhs, rhs) = (kids.next()?, kids.next()?);
        if kids.next().is_some() || lhs.kind != NodeKind::ExprPath {
            return None;
        }
        let slot = {
            let name = plain_single_path(lhs, &self.source)?;
            let b = self.lookup_binding(name)?;
            if !b.mutable {
                return None;
            }
            b.slot.clone()
        };
        let op = stmt
            .children
            .iter()
            .filter_map(|e| e.as_token())
            .find(|t| is_assign_op(t.kind))
            .map(|t| t.kind.name())
            .unwrap_or("=");
        if op == "=" {
            let value = match self.eval_expr(rhs) {
                Ok(v) => v,
                Err(e) => return Some(Err(e)),
            };
            *slot.borrow_mut() = value;
            return Some(Ok(Value::Unit));
        }
        let op_base = op.strip_suffix('=')?;
        let current = slot.borrow().clone();
        if matches!(current, Value::Moved) {
            // Let the general path report the moved-value error.
            return None;
        }
        let value = match self.eval_expr(rhs) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        let new_value = match self.apply_binop(op_base, current, value, stmt.span) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        *slot.borrow_mut() = new_value;
        Some(Ok(Value::Unit))
    }

    // ------------------------------------------------------------------
    // Expressions
    // ------------------------------------------------------------------

    pub(crate) fn eval_expr(&mut self, node: &Node) -> EvalResult {
        // Web builds run with a wall-clock budget so a runaway loop becomes a
        // runtime error instead of a frozen page (see `crate::web`).
        crate::web::check_budget(node.span)?;
        // Hot-path dispatch before the source `Rc` is cloned: these node kinds
        // make up most of what a running program evaluates.
        match node.kind {
            NodeKind::LitInt => {
                let tok = first_token(node)
                    .ok_or_else(|| Signal::error("missing integer literal", Some(node.span)))?;
                return Ok(Value::Int(parse_int_token(tok.text(&self.source), tok.span)?));
            }
            NodeKind::ExprPath => {
                // Fast path: a plain name is almost always a local variable.
                if let Some(name) = plain_single_path(node, &self.source) {
                    if let Some(v) = self.read_binding(name) {
                        if matches!(v, Value::Moved) {
                            return Err(Signal::error(
                                format!("use of moved value `{}`", name),
                                Some(node.span),
                            ));
                        }
                        return Ok(v);
                    }
                }
            }
            NodeKind::ExprBinary => return self.eval_binary(node),
            NodeKind::ExprParen => {
                let inner = first_node(node)
                    .ok_or_else(|| Signal::error("empty parentheses", Some(node.span)))?;
                return self.eval_expr(inner);
            }
            NodeKind::ExprSelf => {
                // Fast path: `self` inside a method is always a local binding.
                if first_token(node)
                    .map(|t| t.text(&self.source) == "self")
                    .unwrap_or(false)
                {
                    if let Some(v) = self.read_binding("self") {
                        if matches!(v, Value::Moved) {
                            return Err(Signal::error(
                                "use of moved value `self`",
                                Some(node.span),
                            ));
                        }
                        return Ok(v);
                    }
                }
            }
            _ => {}
        }
        let src = self.source.clone();
        match node.kind {
            NodeKind::LitInt | NodeKind::LitFloat | NodeKind::LitStr | NodeKind::LitRawStr
            | NodeKind::LitChar | NodeKind::LitBool | NodeKind::LitNull => {
                self.eval_literal(node, &src)
            }
            NodeKind::ExprPath => {
                // Fast path: a plain name is almost always a local variable.
                if let Some(name) = plain_single_path(node, &src) {
                    if let Some(b) = self.lookup_binding(name) {
                        let v = b.read();
                        if matches!(v, Value::Moved) {
                            return Err(Signal::error(
                                format!("use of moved value `{}`", name),
                                Some(node.span),
                            ));
                        }
                        return Ok(v);
                    }
                }
                let Some(segs) = self.flatten_path(node) else {
                    return Err(Signal::error("malformed path expression", Some(node.span)));
                };
                if segs.len() == 1 {
                    let name = &segs[0];
                    if let Some(b) = self.lookup_binding(name) {
                        let v = b.read();
                        if matches!(v, Value::Moved) {
                            return Err(Signal::error(
                                format!("use of moved value `{}`", name),
                                Some(node.span),
                            ));
                        }
                        return Ok(v);
                    }
                }
                self.resolve_path_value(&segs, Some(node.span))
            }
            NodeKind::ExprSelf => {
                if first_token(node)
                    .map(|t| t.text(&src) == "Self")
                    .unwrap_or(false)
                {
                    return Err(Signal::error(
                        "`Self` is a type, not a value; use `Self::...` or a constructor",
                        Some(node.span),
                    ));
                }
                if let Some(b) = self.lookup_binding("self") {
                    let v = b.read();
                    if matches!(v, Value::Moved) {
                        return Err(Signal::error("use of moved value `self`", Some(node.span)));
                    }
                    return Ok(v);
                }
                Err(Signal::error(
                    "`self` is only available inside a method",
                    Some(node.span),
                ))
            }
            NodeKind::ExprField => {
                // A field on a local variable or `self` is never a module path:
                // skip `flatten_path`, which allocates a `String` per segment.
                let base = first_node(node)
                    .ok_or_else(|| Signal::error("malformed field access", Some(node.span)))?;
                if !self.field_base_is_local(base, &src) {
                    if let Some(segs) = self.flatten_path(node) {
                        if !segs.is_empty() && segs[0] != "self" && !self.is_local_binding(&segs[0]) {
                            return self.resolve_path_value(&segs, Some(node.span));
                        }
                    }
                }
                let base_val = self.eval_expr(base)?;
                let field = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Ident || t.kind.is_keyword())
                    .map(|t| t.text(&src))
                    .ok_or_else(|| Signal::error("field name expected", Some(node.span)))?;
                self.field_get(&base_val, field, node.span)
            }
            NodeKind::ExprPathAccess | NodeKind::ExprTurbofish => {
                if let Some(segs) = self.flatten_path(node) {
                    if segs.first().map(|s| s == "self").unwrap_or(false) {
                        return Err(Signal::error(
                            "invalid path starting with `self`",
                            Some(node.span),
                        ));
                    }
                    return self.resolve_path_value(&segs, Some(node.span));
                }
                Err(Signal::error(
                    "unsupported qualified path expression",
                    Some(node.span),
                ))
            }
            NodeKind::ExprCall => self.eval_call(node),
            NodeKind::ExprTupleIndex => {
                let base = first_node(node)
                    .ok_or_else(|| Signal::error("malformed tuple index", Some(node.span)))?;
                let idx_tok = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::IntLit)
                    .ok_or_else(|| Signal::error("tuple index expected", Some(node.span)))?;
                let idx = parse_int_token(idx_tok.text(&src), idx_tok.span)?;
                if idx < 0 {
                    return Err(Signal::panic(
                        format!("tuple index out of bounds: the index is {}", idx),
                        Some(node.span),
                    ));
                }
                let base_val = self.eval_expr(base)?;
                match base_val.deref_ref() {
                    Value::Tuple(items) => items.get(idx as usize).cloned().ok_or_else(|| {
                        Signal::panic(
                            format!(
                                "tuple index out of bounds: the length is {} but the index is {}",
                                items.len(),
                                idx
                            ),
                            Some(node.span),
                        )
                    }),
                    other => Err(Signal::error(
                        format!(
                            "tuple index access on a value of type `{}`",
                            other.type_name()
                        ),
                        Some(node.span),
                    )),
                }
            }
            NodeKind::ExprIndex => {
                let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
                if nodes.is_empty() {
                    return Err(Signal::error("malformed index expression", Some(node.span)));
                }
                let mut cur = self.eval_expr(nodes[0])?;
                for idx_node in &nodes[1..] {
                    let idx = self.eval_expr(idx_node)?;
                    cur = self.index_read(&cur, &idx, idx_node.span)?;
                }
                Ok(cur)
            }
            NodeKind::ExprTry => {
                if self.fn_depth == 0 {
                    return Err(Signal::error(
                        "`?` can only be used inside a function or closure",
                        Some(node.span),
                    ));
                }
                let expr = first_node(node)
                    .ok_or_else(|| Signal::error("malformed `?` expression", Some(node.span)))?;
                let val = self.eval_expr(expr)?;
                match val.as_enum() {
                    Some(e) if &*e.enum_name == "Option" => match &e.payload {
                        EnumPayload::Tuple(items) if &*e.variant == "Some" => Ok(items
                            .first()
                            .cloned()
                            .unwrap_or(Value::Unit)),
                        _ if &*e.variant == "None" => Err(Signal::Return(Value::none())),
                        _ => Err(Signal::error(
                            "`?` applied to a malformed Option value",
                            Some(node.span),
                        )),
                    },
                    Some(e) if &*e.enum_name == "Result" => match &e.payload {
                        EnumPayload::Tuple(items) if &*e.variant == "Ok" => Ok(items
                            .first()
                            .cloned()
                            .unwrap_or(Value::Unit)),
                        _ if &*e.variant == "Err" => Err(Signal::Return(val.clone())),
                        _ => Err(Signal::error(
                            "`?` applied to a malformed Result value",
                            Some(node.span),
                        )),
                    },
                    _ => Err(Signal::error(
                        format!(
                            "`?` requires an Option or Result, found `{}`",
                            val.type_name()
                        ),
                        Some(node.span),
                    )),
                }
            }
            NodeKind::ExprStructLit => self.eval_struct_lit(node),
            NodeKind::ExprArray => {
                let mut items = Vec::new();
                for el in node.children.iter().filter_map(|e| e.as_node()) {
                    items.push(self.eval_expr(el)?);
                }
                Ok(Value::list(items))
            }
            NodeKind::ExprArrayRepeat => {
                let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
                if nodes.len() < 2 {
                    return Err(Signal::error("malformed array repeat", Some(node.span)));
                }
                let v = self.eval_expr(nodes[0])?;
                let n = self.eval_expr(nodes[1])?;
                let count = n.as_int().ok_or_else(|| {
                    Signal::error("array repeat count must be an Int", Some(nodes[1].span))
                })?;
                if count < 0 {
                    return Err(Signal::panic(
                        format!("negative array repeat count {}", count),
                        Some(node.span),
                    ));
                }
                let mut items = Vec::new();
                for _ in 0..count {
                    items.push(v.clone());
                }
                Ok(Value::list(items))
            }
            NodeKind::ExprTuple => {
                let mut items = Vec::new();
                for el in node.children.iter().filter_map(|e| e.as_node()) {
                    items.push(self.eval_expr(el)?);
                }
                if items.is_empty() {
                    Ok(Value::Unit)
                } else {
                    Ok(Value::tuple(items))
                }
            }
            NodeKind::ExprParen => {
                let inner = first_node(node)
                    .ok_or_else(|| Signal::error("empty parentheses", Some(node.span)))?;
                self.eval_expr(inner)
            }
            NodeKind::ExprBlock => {
                let block = node
                    .child_node(NodeKind::Block)
                    .ok_or_else(|| Signal::error("malformed block", Some(node.span)))?;
                self.eval_block(block)
            }
            NodeKind::ExprUnsafe => {
                let block = node
                    .child_node(NodeKind::Block)
                    .ok_or_else(|| Signal::error("malformed `unsafe` block", Some(node.span)))?;
                self.eval_block(block)
            }
            NodeKind::ExprRegion => Err(Signal::unsupported(
                "E0502",
                "`region` blocks (manual memory regions)",
                Some(node.span),
            )),
            NodeKind::ExprIf => self.eval_if(node),
            NodeKind::ExprMatch => self.eval_match(node),
            NodeKind::ExprWhile | NodeKind::ExprLoop | NodeKind::ExprFor => {
                self.eval_loop(node, None)
            }
            NodeKind::ExprLabeled => {
                let label = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Label)
                    .map(|t| t.text(&src).trim_start_matches('\'').to_string());
                let inner = first_node(node)
                    .ok_or_else(|| Signal::error("labeled expression expected", Some(node.span)))?;
                match inner.kind {
                    NodeKind::ExprWhile | NodeKind::ExprLoop | NodeKind::ExprFor => {
                        self.eval_loop(inner, label.as_deref())
                    }
                    _ => Err(Signal::unsupported(
                        "E0502",
                        "labels on non-loop expressions",
                        Some(node.span),
                    )),
                }
            }
            NodeKind::ExprParFor => Err(Signal::unsupported(
                "E0502",
                "`par for` parallel loops",
                Some(node.span),
            )),
            NodeKind::ExprClosure => {
                let mut params = Vec::new();
                if let Some(cps) = node.child_node(NodeKind::ClosureParams) {
                    for cp in cps.child_nodes(NodeKind::ClosureParam) {
                        let pattern = cp
                            .children
                            .iter()
                            .filter_map(|e| e.as_node())
                            .find(|n| is_pattern_node(n.kind))
                            .ok_or_else(|| {
                                Signal::error("closure parameter pattern expected", Some(cp.span))
                            })?;
                        let mode = cp
                            .children
                            .iter()
                            .filter_map(|e| e.as_token())
                            .find_map(|t| match t.text(&src) {
                                "inout" => Some(ParamMode::Inout),
                                "sink" => Some(ParamMode::Sink),
                                _ => None,
                            })
                            .unwrap_or(ParamMode::Read);
                        params.push(ParamDef {
                            name: pattern_simple_name(pattern, &src),
                            pattern: Rc::new(pattern.clone()),
                            mode,
                        });
                    }
                }
                let body = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_node())
                    .filter(|n| n.kind != NodeKind::ClosureParams)
                    .last()
                    .ok_or_else(|| Signal::error("closure body expected", Some(node.span)))?;
                Ok(Value::Closure(Rc::new(ClosureVal {
                    params,
                    body: Rc::new(body.clone()),
                    captured: self.scopes.clone(),
                    span: node.span,
                    module: self.current_module,
                    source: self.source.clone(),
                })))
            }
            NodeKind::ExprReturn => {
                if self.fn_depth == 0 {
                    return Err(Signal::error(
                        "`return` can only be used inside a function or closure",
                        Some(node.span),
                    ));
                }
                let value = match first_node(node) {
                    Some(e) => self.eval_expr(e)?,
                    None => Value::Unit,
                };
                Err(Signal::Return(value))
            }
            NodeKind::ExprBreak => {
                let label = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Label)
                    .map(|t| t.text(&src).trim_start_matches('\'').to_string());
                let value = match first_node(node) {
                    Some(e) => Some(self.eval_expr(e)?),
                    None => None,
                };
                Err(Signal::Break(label, value))
            }
            NodeKind::ExprContinue => {
                let label = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Label)
                    .map(|t| t.text(&src).trim_start_matches('\'').to_string());
                Err(Signal::Continue(label))
            }
            NodeKind::ExprBinary => {
                let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
                if nodes.len() < 2 {
                    return Err(Signal::error("malformed binary expression", Some(node.span)));
                }
                let op = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src).to_string())
                    .unwrap_or_default();
                if op == "&&" || op == "||" {
                    let lhs = self.eval_expr(nodes[0])?;
                    let lb = lhs.as_bool().ok_or_else(|| {
                        Signal::error(
                            format!(
                                "operator `{}` requires Bool operands, found `{}`",
                                op,
                                lhs.type_name()
                            ),
                            Some(nodes[0].span),
                        )
                    })?;
                    if op == "&&" && !lb {
                        return Ok(Value::Bool(false));
                    }
                    if op == "||" && lb {
                        return Ok(Value::Bool(true));
                    }
                    let rhs = self.eval_expr(nodes[1])?;
                    let rb = rhs.as_bool().ok_or_else(|| {
                        Signal::error(
                            format!(
                                "operator `{}` requires Bool operands, found `{}`",
                                op,
                                rhs.type_name()
                            ),
                            Some(nodes[1].span),
                        )
                    })?;
                    return Ok(Value::Bool(rb));
                }
                let lhs = self.eval_expr(nodes[0])?;
                let rhs = self.eval_expr(nodes[1])?;
                self.apply_binop(&op, lhs, rhs, node.span)
            }
            NodeKind::ExprUnary => {
                let op = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src).to_string())
                    .unwrap_or_default();
                let operand = first_node(node)
                    .ok_or_else(|| Signal::error("unary operand expected", Some(node.span)))?;
                let val = self.eval_expr(operand)?;
                match op.as_str() {
                    "-" if crate::tensor::as_tensor_opt(&val).is_some() => {
                        match crate::tensor::try_neg(&val, node.span)? {
                            Some(neg) => Ok(neg),
                            None => Ok(val),
                        }
                    }
                    "-" => match val {
                        Value::Int(i) => i.checked_neg().map(Value::Int).ok_or_else(|| {
                            Signal::panic("attempt to negate with overflow", Some(node.span))
                        }),
                        Value::Float(f) => Ok(Value::Float(-f)),
                        other => Err(Signal::error(
                            format!("cannot negate a value of type `{}`", other.type_name()),
                            Some(node.span),
                        )),
                    },
                    "!" => match val {
                        Value::Bool(b) => Ok(Value::Bool(!b)),
                        other => Err(Signal::error(
                            format!(
                                "operator `!` requires Bool, found `{}`",
                                other.type_name()
                            ),
                            Some(node.span),
                        )),
                    },
                    "~" => match val {
                        Value::Int(i) => Ok(Value::Int(!i)),
                        other => Err(Signal::error(
                            format!(
                                "operator `~` requires Int, found `{}`",
                                other.type_name()
                            ),
                            Some(node.span),
                        )),
                    },
                    "&" => Ok(val),
                    "*" => Ok(val.deref_owned()),
                    other => Err(Signal::error(
                        format!("unknown unary operator `{}`", other),
                        Some(node.span),
                    )),
                }
            }
            NodeKind::ExprRange => {
                let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
                let op = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src).to_string())
                    .unwrap_or_default();
                if nodes.len() < 2 {
                    return Err(Signal::unsupported(
                        "E0502",
                        "open-ended ranges (write both bounds, e.g. `0..<n`)",
                        Some(node.span),
                    ));
                }
                let a = self.eval_expr(nodes[0])?;
                let b = self.eval_expr(nodes[1])?;
                let (Some(start), Some(end)) = (a.as_int(), b.as_int()) else {
                    return Err(Signal::error(
                        format!(
                            "range bounds must be Int, found `{}` and `{}`",
                            a.type_name(),
                            b.type_name()
                        ),
                        Some(node.span),
                    ));
                };
                Ok(Value::Range(RangeVal {
                    start,
                    end,
                    inclusive: op == "..=",
                }))
            }
            NodeKind::EnumShorthand => {
                let name = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Ident)
                    .map(|t| t.text(&src).to_string())
                    .unwrap_or_default();
                Err(Signal::unsupported(
                    "E0502",
                    format!(
                        "enum shorthand `.{}` (write the qualified variant `Enum::{}` instead)",
                        name, name
                    ),
                    Some(node.span),
                ))
            }
            NodeKind::StrInterp => {
                // A bare interpolation node is not an expression on its own.
                let inner = first_node(node)
                    .ok_or_else(|| Signal::error("malformed interpolation", Some(node.span)))?;
                self.eval_expr(inner)
            }
            NodeKind::Error => Err(Signal::error(
                "cannot evaluate a syntax error node",
                Some(node.span),
            )),
            other => Err(Signal::unsupported(
                "E0502",
                format!("expression `{}`", other.name()),
                Some(node.span),
            )),
        }
    }

    /// Evaluates a binary expression. The operator text comes from the token
    /// kind (`TokenKind::name` spells every operator exactly like its source
    /// text), so no `String` is allocated per operator, and the common
    /// `Int op Int` cases are computed without going through `apply_binop`.
    fn eval_binary(&mut self, node: &Node) -> EvalResult {
        let mut kids = node.children.iter().filter_map(|e| e.as_node());
        let (Some(lhs_node), Some(rhs_node)) = (kids.next(), kids.next()) else {
            return Err(Signal::error("malformed binary expression", Some(node.span)));
        };
        let op = node
            .children
            .iter()
            .filter_map(|e| e.as_token())
            .next()
            .map(|t| t.kind.name())
            .unwrap_or("");
        if op == "&&" || op == "||" {
            let lhs = self.eval_expr(lhs_node)?;
            let lb = lhs.as_bool().ok_or_else(|| {
                Signal::error(
                    format!(
                        "operator `{}` requires Bool operands, found `{}`",
                        op,
                        lhs.type_name()
                    ),
                    Some(lhs_node.span),
                )
            })?;
            if op == "&&" && !lb {
                return Ok(Value::Bool(false));
            }
            if op == "||" && lb {
                return Ok(Value::Bool(true));
            }
            let rhs = self.eval_expr(rhs_node)?;
            let rb = rhs.as_bool().ok_or_else(|| {
                Signal::error(
                    format!(
                        "operator `{}` requires Bool operands, found `{}`",
                        op,
                        rhs.type_name()
                    ),
                    Some(rhs_node.span),
                )
            })?;
            return Ok(Value::Bool(rb));
        }
        let lhs = self.eval_expr(lhs_node)?;
        let rhs = self.eval_expr(rhs_node)?;
        if let (Value::Int(a), Value::Int(b)) = (&lhs, &rhs) {
            let (a, b) = (*a, *b);
            match op {
                "+" => {
                    return a.checked_add(b).map(Value::Int).ok_or_else(|| {
                        Signal::panic("attempt to add with overflow", Some(node.span))
                    })
                }
                "-" => {
                    return a.checked_sub(b).map(Value::Int).ok_or_else(|| {
                        Signal::panic("attempt to subtract with overflow", Some(node.span))
                    })
                }
                "*" => {
                    return a.checked_mul(b).map(Value::Int).ok_or_else(|| {
                        Signal::panic("attempt to multiply with overflow", Some(node.span))
                    })
                }
                "<" => return Ok(Value::Bool(a < b)),
                "<=" => return Ok(Value::Bool(a <= b)),
                ">" => return Ok(Value::Bool(a > b)),
                ">=" => return Ok(Value::Bool(a >= b)),
                "==" => return Ok(Value::Bool(a == b)),
                "!=" => return Ok(Value::Bool(a != b)),
                _ => {}
            }
        }
        self.apply_binop(op, lhs, rhs, node.span)
    }

    fn eval_literal(&mut self, node: &Node, src: &str) -> EvalResult {
        match node.kind {
            NodeKind::LitInt => {
                let tok = first_token(node)
                    .ok_or_else(|| Signal::error("missing integer literal", Some(node.span)))?;
                Ok(Value::Int(parse_int_token(tok.text(src), tok.span)?))
            }
            NodeKind::LitFloat => {
                let tok = first_token(node)
                    .ok_or_else(|| Signal::error("missing float literal", Some(node.span)))?;
                let clean: String = tok.text(src).chars().filter(|c| *c != '_').collect();
                clean.parse::<f64>().map(Value::Float).map_err(|_| {
                    Signal::error(
                        format!("invalid float literal `{}`", tok.text(src)),
                        Some(tok.span),
                    )
                })
            }
            NodeKind::LitChar => {
                let tok = first_token(node)
                    .ok_or_else(|| Signal::error("missing char literal", Some(node.span)))?;
                Ok(Value::Char(tok.char_value.unwrap_or('\0')))
            }
            NodeKind::LitBool => {
                let tok = first_token(node)
                    .ok_or_else(|| Signal::error("missing bool literal", Some(node.span)))?;
                Ok(Value::Bool(tok.text(src) == "true"))
            }
            NodeKind::LitNull => Ok(Value::Null),
            NodeKind::LitStr | NodeKind::LitRawStr => {
                let tok = first_token(node)
                    .ok_or_else(|| Signal::error("missing string literal", Some(node.span)))?;
                let interps = node.child_nodes(NodeKind::StrInterp);
                let mut k = 0usize;
                let mut out = String::new();
                if let Some(parts) = &tok.parts {
                    for part in parts {
                        match part {
                            StringPart::Text(t) => out.push_str(t),
                            StringPart::Interp { format_spec, .. } => {
                                let Some(inode) = interps.get(k) else {
                                    return Err(Signal::error(
                                        "malformed string interpolation",
                                        Some(node.span),
                                    ));
                                };
                                k += 1;
                                let expr = first_node(inode).ok_or_else(|| {
                                    Signal::error(
                                        "malformed string interpolation",
                                        Some(inode.span),
                                    )
                                })?;
                                let val = self.eval_expr(expr)?;
                                match format_spec {
                                    Some(fs) => out.push_str(&format_with_spec(&val, &fs.text)),
                                    None => out.push_str(&show(&val)),
                                }
                            }
                        }
                    }
                }
                Ok(Value::string(out))
            }
            _ => Err(Signal::error("not a literal", Some(node.span))),
        }
    }

    // ------------------------------------------------------------------
    // Field access and indexing
    // ------------------------------------------------------------------

    pub(crate) fn field_get(&self, base: &Value, field: &str, span: Span) -> EvalResult {
        match base.deref_ref() {
            Value::Struct(s) => s
                .fields
                .iter()
                .find(|(n, _)| &**n == field)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| {
                    Signal::error(
                        format!("type `{}` has no field `{}`", s.name, field),
                        Some(span),
                    )
                }),
            Value::Enum(e) => match &e.payload {
                EnumPayload::Struct(fields) => fields
                    .iter()
                    .find(|(n, _)| &**n == field)
                    .map(|(_, v)| v.clone())
                    .ok_or_else(|| {
                        Signal::error(
                            format!(
                                "enum `{}` variant `{}` has no field `{}`",
                                e.enum_name, e.variant, field
                            ),
                            Some(span),
                        )
                    }),
                _ => Err(Signal::error(
                    format!(
                        "enum `{}` variant `{}` has no named fields",
                        e.enum_name, e.variant
                    ),
                    Some(span),
                )),
            },
            other => Err(Signal::error(
                format!("no field `{}` on type `{}`", field, other.type_name()),
                Some(span),
            )),
        }
    }

    fn index_read(&self, base: &Value, idx: &Value, span: Span) -> EvalResult {
        match base.deref_ref() {
            Value::List(items) => {
                let i = idx.as_int().ok_or_else(|| {
                    Signal::error(
                        format!("list index must be Int, found `{}`", idx.type_name()),
                        Some(span),
                    )
                })?;
                if i < 0 || (i as usize) >= items.len() {
                    return Err(Signal::panic(
                        format!(
                            "index out of bounds: the length is {} but the index is {}",
                            items.len(),
                            i
                        ),
                        Some(span),
                    ));
                }
                Ok(items[i as usize].clone())
            }
            Value::Tuple(items) => {
                let i = idx.as_int().ok_or_else(|| {
                    Signal::error(
                        format!("tuple index must be Int, found `{}`", idx.type_name()),
                        Some(span),
                    )
                })?;
                if i < 0 || (i as usize) >= items.len() {
                    return Err(Signal::panic(
                        format!(
                            "tuple index out of bounds: the length is {} but the index is {}",
                            items.len(),
                            i
                        ),
                        Some(span),
                    ));
                }
                Ok(items[i as usize].clone())
            }
            Value::Map(entries) => entries
                .iter()
                .find(|(k, _)| value_eq(k, idx))
                .map(|(_, v)| v.clone())
                .ok_or_else(|| {
                    Signal::error(format!("key not found in map: {}", show_nested(idx)), Some(span))
                }),
            Value::Str(_) => Err(Signal::error(
                "String values cannot be indexed (UTF-8); use `.chars()` or `.slice(start, end)`",
                Some(span),
            )),
            other => Err(Signal::error(
                format!("cannot index a value of type `{}`", other.type_name()),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Paths, calls and methods
    // ------------------------------------------------------------------

    pub(crate) fn flatten_path(&self, node: &Node) -> Option<Vec<String>> {
        let src = self.source.clone();
        match node.kind {
            NodeKind::ExprPath => {
                let mut segs = Vec::new();
                for seg in node.child_nodes(NodeKind::PathSeg) {
                    let name = first_ident_token(seg, &src)?;
                    segs.push(name);
                }
                if segs.is_empty() {
                    None
                } else {
                    Some(segs)
                }
            }
            NodeKind::ExprField | NodeKind::ExprPathAccess => {
                let base = first_node(node)?;
                let mut segs = self.flatten_path(base)?;
                // A member name may be spelled like a keyword: `std.env.var` is
                // the standard library's environment lookup, and fields such as
                // `.type` or `.in` are legal names in path position.
                let name = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Ident || t.kind.is_keyword())?;
                segs.push(name.text(&src).to_string());
                Some(segs)
            }
            NodeKind::ExprSelf => {
                let t = first_token(node)?;
                if t.text(&src) == "Self" {
                    Some(vec!["Self".to_string()])
                } else {
                    Some(vec!["self".to_string()])
                }
            }
            NodeKind::ExprTurbofish => {
                let base = first_node(node)?;
                self.flatten_path(base)
            }
            NodeKind::ExprParen => {
                let inner = first_node(node)?;
                self.flatten_path(inner)
            }
            _ => None,
        }
    }

    /// Resolves `ns.member` where `ns` is a namespace value imported in
    /// single-file mode (for example `use std.ui` makes `ui` a namespace of
    /// functions such as `ui.app`). Returns `None` when `first` is not such a
    /// namespace, so the regular path rules can run.
    fn single_file_namespace_member(
        &mut self,
        first: &str,
        rest: &[String],
        span: Option<Span>,
    ) -> Option<EvalResult> {
        if self.host.is_some()
            || self.prog.structs.contains_key(first)
            || self.prog.enums.contains_key(first)
        {
            return None;
        }
        let uses = self.prog.uses.clone();
        let matches = uses.iter().any(|u| {
            !u.glob
                && u.alias
                    .clone()
                    .unwrap_or_else(|| u.path.last().cloned().unwrap_or_default())
                    == first
        });
        if !matches {
            return None;
        }
        let Ok(Some(Value::Struct(sv))) = self.resolve_use_name(first, span) else {
            return None;
        };
        if rest.len() == 1 {
            if let Some((_, v)) = sv.fields.iter().find(|(n, _)| &**n == rest[0].as_str()) {
                return Some(Ok(v.clone()));
            }
            let names: Vec<&str> = sv.fields.iter().map(|(n, _)| &**n).collect();
            return Some(Err(Signal::error(
                format!(
                    "`{}` has no member `{}`; available: {}",
                    sv.name,
                    rest[0],
                    names.join(", ")
                ),
                span,
            )));
        }
        Some(Err(Signal::error(
            format!(
                "`{}` is a namespace of functions, not a module; `{}.{}` cannot be looked up",
                sv.name,
                first,
                rest.join(".")
            ),
            span,
        )))
    }

    pub(crate) fn resolve_path_value(&mut self, segs: &[String], span: Option<Span>) -> EvalResult {
        if segs.is_empty() {
            return Err(Signal::error("empty path", span));
        }
        let mut segs: Vec<String> = segs.to_vec();
        if segs[0] == "Self" {
            match self.current_type() {
                Some(t) => segs[0] = t.to_string(),
                None => {
                    return Err(Signal::error(
                        "`Self` is only valid inside an `impl` block",
                        span,
                    ))
                }
            }
        }
        let first = segs[0].clone();
        if first == "std" {
            let full = segs.join(".");
            if let Some(v) = builtin_const(&full) {
                return Ok(v);
            }
            if is_builtin_fn(&full) {
                return Ok(Value::Builtin(Rc::from(full.as_str())));
            }
            return Err(Signal::error(
                format!("unknown standard library item `{}`", full),
                span,
            ));
        }
        // Namespace values imported in single-file mode (`use std.ui`).
        if segs.len() >= 2 {
            let rest: Vec<String> = segs[1..].to_vec();
            if let Some(r) = self.single_file_namespace_member(&first, &rest, span) {
                return r;
            }
        }
        // Names imported from other modules (`use json`, `use json.parse`,
        // `use ./helpers.clean`).
        if self.host.is_some()
            && !self.prog.structs.contains_key(&first)
            && !self.prog.enums.contains_key(&first)
        {
            if let Some(target) = self.imported(&first) {
                let display = segs.join(".");
                if segs.len() == 1 {
                    return self.imported_to_value(target, &display, span);
                }
                let rest = segs[1..].to_vec();
                return match self.walk_import(target, &rest, span)? {
                    Walked::Item(t) => self.imported_to_value(t, &display, span),
                    Walked::Member(m, t, member) => {
                        self.imported_type_member_value(m, &t, &member, span)
                    }
                };
            }
        }
        if segs.len() == 1 {
            let name = &segs[0];
            if let Some(def) = self.prog.fns.get(name) {
                let _ = def;
                return Ok(Value::Fn(Rc::new(FnVal {
                    name: Rc::from(name.as_str()),
                    self_type: None,
                    module: self.current_module,
                })));
            }
            if let Some(v) = self.variant_value_checked(name, None, span)? {
                return Ok(v);
            }
            if self.prog.structs.contains_key(name) {
                return Err(Signal::error(
                    format!(
                        "`{}` is a type; construct a value with `{} {{ ... }}` or `{}(...)`",
                        name, name, name
                    ),
                    span,
                ));
            }
            if self.prog.enums.contains_key(name) {
                return Err(Signal::error(
                    format!("`{}` is an enum type; use one of its variants", name),
                    span,
                ));
            }
            if self.host.is_none() {
                if let Some(v) = self.resolve_use_name(name, span)? {
                    return Ok(v);
                }
            }
            if let Some(b) = prelude_builtin(name) {
                return Ok(Value::Builtin(Rc::from(b)));
            }
            if self.prelude_io && (name == "print" || name == "println" || name == "eprintln") {
                return Ok(Value::Builtin(Rc::from(format!("std.io.{}", name).as_str())));
            }
            return Err(Signal::error(format!("undefined name `{}`", name), span));
        }
        if segs.len() == 2 {
            let (a, b) = (segs[0].clone(), segs[1].clone());
            let qualified = format!("{}::{}", a, b);
            if let Some(v) = builtin_const(&qualified) {
                return Ok(v);
            }
            if is_builtin_fn(&qualified) {
                return Ok(Value::Builtin(Rc::from(qualified.as_str())));
            }
            if self.prog.enums.contains_key(&a) {
                if let Some(v) = self.variant_value_checked(&b, Some(&a), span)? {
                    return Ok(v);
                }
                if self
                    .prog
                    .assoc
                    .get(&a)
                    .map(|m| m.contains_key(&b))
                    .unwrap_or(false)
                {
                    return Ok(Value::Fn(Rc::new(FnVal {
                    name: Rc::from(b.as_str()),
                    self_type: Some(Rc::from(a.as_str())),
                    module: self.current_module,
                })));
                }
                return Err(Signal::error(
                    format!(
                        "enum `{}` has no variant or associated function `{}`",
                        a, b
                    ),
                    span,
                ));
            }
            if self.prog.structs.contains_key(&a) {
                if self
                    .prog
                    .assoc
                    .get(&a)
                    .map(|m| m.contains_key(&b))
                    .unwrap_or(false)
                {
                    return Ok(Value::Fn(Rc::new(FnVal {
                    name: Rc::from(b.as_str()),
                    self_type: Some(Rc::from(a.as_str())),
                    module: self.current_module,
                })));
                }
                return Err(Signal::error(
                    format!("type `{}` has no associated function `{}`", a, b),
                    span,
                ));
            }
            return Err(Signal::error(
                format!("undefined name `{}::{}`", a, b),
                span,
            ));
        }
        Err(Signal::error(
            format!("undefined name `{}`", segs.join("::")),
            span,
        ))
    }

    fn resolve_use_name(&mut self, name: &str, span: Option<Span>) -> Result<Option<Value>, Signal> {
        let uses = self.prog.uses.clone();
        for u in &uses {
            if u.glob {
                let candidate = format!("{}.{}", u.path.join("."), name);
                if let Some(v) = builtin_const(&candidate) {
                    return Ok(Some(v));
                }
                if is_builtin_fn(&candidate) {
                    return Ok(Some(Value::Builtin(Rc::from(candidate.as_str()))));
                }
                continue;
            }
            let effective = u.alias.clone().unwrap_or_else(|| {
                u.path.last().cloned().unwrap_or_default()
            });
            if effective != name {
                continue;
            }
            let target = u.path.join(".");
            if let Some(v) = builtin_const(&target) {
                return Ok(Some(v));
            }
            if is_builtin_fn(&target) {
                return Ok(Some(Value::Builtin(Rc::from(target.as_str()))));
            }
            if let Some(last) = u.path.last() {
                if self.prog.fns.contains_key(last) {
                    return Ok(Some(Value::Fn(Rc::new(FnVal {
                    name: Rc::from(last.as_str()),
                    self_type: None,
                    module: self.current_module,
                }))));
                }
            }
            return Err(Signal::error(
                format!("imported item `{}` is not available", target),
                span,
            ));
        }
        Ok(None)
    }

    // ------------------------------------------------------------------
    // Module support
    // ------------------------------------------------------------------

    /// Looks up `name` in the import table of the active module.
    /// Source text of module `m` (the active module's own source when `m` is
    /// the active one).
    pub(crate) fn module_source(&self, m: usize) -> Rc<str> {
        if m == self.current_module {
            return self.source.clone();
        }
        if let Some(host) = &self.host {
            let h = host.borrow();
            if let Some(md) = h.modules.get(m) {
                return md.source.clone();
            }
        }
        self.source.clone()
    }

    /// Runs `f` with `src` as the active source text (for reading names out of
    /// another module's syntax tree).
    fn with_source<R>(&mut self, src: Rc<str>, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = std::mem::replace(&mut self.source, src);
        let r = f(self);
        self.source = saved;
        r
    }

    pub(crate) fn imported(&self, name: &str) -> Option<Imported> {
        let host = self.host.as_ref()?;
        let h = host.borrow();
        h.modules[self.current_module].imports.get(name).cloned()
    }

    /// Runs `f` on the indexed program of module `m`.
    fn with_module_prog<R>(&self, m: usize, f: impl FnOnce(&Program) -> R) -> Option<R> {
        match &self.host {
            Some(host) => {
                let h = host.borrow();
                h.modules.get(m).map(|md| f(&md.prog))
            }
            None => Some(f(&self.prog)),
        }
    }

    fn module_has_enum(&self, m: usize, name: &str) -> bool {
        self.with_module_prog(m, |p| p.enums.contains_key(name))
            .unwrap_or(false)
    }

    fn module_has_struct(&self, m: usize, name: &str) -> bool {
        self.with_module_prog(m, |p| p.structs.contains_key(name))
            .unwrap_or(false)
    }

    fn module_fn(&self, m: usize, name: &str) -> Option<Rc<FnDef>> {
        self.with_module_prog(m, |p| p.fns.get(name).cloned()).flatten()
    }

    fn module_struct(&self, m: usize, name: &str) -> Option<Rc<StructDef>> {
        self.with_module_prog(m, |p| p.structs.get(name).cloned()).flatten()
    }

    fn module_assoc(&self, m: usize, type_name: &str, name: &str) -> Option<Rc<FnDef>> {
        self.with_module_prog(m, |p| {
            p.assoc.get(type_name).and_then(|mm| mm.get(name)).cloned()
        })
        .flatten()
    }

    /// Walks `segs` through module exports, starting at an imported target.
    fn walk_import(
        &mut self,
        mut target: Imported,
        segs: &[String],
        span: Option<Span>,
    ) -> Result<Walked, Signal> {
        for (i, seg) in segs.iter().enumerate() {
            match target.clone() {
                Imported::Module(m) => {
                    let found = {
                        let host = self.host.as_ref().expect("module host");
                        let h = host.borrow();
                        h.modules[m].exports.get(seg).cloned()
                    };
                    match found {
                        Some(t) => target = t,
                        None => {
                            let mname = {
                                let host = self.host.as_ref().expect("module host");
                                let h = host.borrow();
                                h.modules[m].name.clone()
                            };
                            let mut msg =
                                format!("module `{}` has no public item `{}`", mname, seg);
                            let is_private = self
                                .with_module_prog(m, |p| {
                                    (p.fns.contains_key(seg) && !p.pub_fns.contains(seg))
                                        || (p.structs.contains_key(seg)
                                            && !p.pub_structs.contains(seg))
                                        || (p.enums.contains_key(seg)
                                            && !p.pub_enums.contains(seg))
                                        || (p.consts
                                            .iter()
                                            .any(|(n, _, _)| &**n == seg.as_str())
                                            && !p.pub_consts.contains(seg))
                                })
                                .unwrap_or(false);
                            if is_private {
                                msg = format!(
                                    "`{}` is private in module `{}`; declare it with `pub` to export it",
                                    seg, mname
                                );
                            }
                            return Err(Signal::error(msg, span));
                        }
                    }
                }
                Imported::Type(m, t) => {
                    if i + 1 == segs.len() {
                        return Ok(Walked::Member(m, t, Rc::from(seg.as_str())));
                    }
                    return Err(Signal::error(
                        format!(
                            "cannot look up `{}` on type `{}`; only one member may follow a type",
                            segs[i + 1..].join("."),
                            t
                        ),
                        span,
                    ));
                }
                // A namespace value such as `use std.ui` (`ui.app(...)`).
                Imported::BuiltinConst(Value::Struct(sv)) => {
                    if i + 1 == segs.len() {
                        if let Some((_, v)) = sv.fields.iter().find(|(n, _)| &**n == seg.as_str()) {
                            return Ok(Walked::Item(Imported::BuiltinConst(v.clone())));
                        }
                        let names: Vec<&str> = sv.fields.iter().map(|(n, _)| &**n).collect();
                        return Err(Signal::error(
                            format!(
                                "`{}` has no member `{}`; available: {}",
                                sv.name,
                                seg,
                                names.join(", ")
                            ),
                            span,
                        ));
                    }
                    return Err(Signal::error(
                        format!(
                            "`{}` is a namespace of functions, not a module; `{}.{}` cannot be looked up",
                            sv.name,
                            segs[..=i].join("."),
                            segs[i + 1..].join(".")
                        ),
                        span,
                    ));
                }
                other => {
                    let what = match other {
                        Imported::Fn(..) => "a function",
                        Imported::Const(..) => "a constant",
                        Imported::Type(..) => "a type",
                        Imported::Builtin(..) | Imported::BuiltinConst(..) => "a built-in item",
                        Imported::Module(..) => "a module",
                    };
                    return Err(Signal::error(
                        format!("`{}` is {}, not a module", segs[..i].join("."), what),
                        span,
                    ));
                }
            }
        }
        Ok(Walked::Item(target))
    }

    /// Converts an imported name to a value in expression position.
    fn imported_to_value(
        &mut self,
        target: Imported,
        display: &str,
        span: Option<Span>,
    ) -> EvalResult {
        match target {
            Imported::Fn(m, name) => Ok(Value::Fn(Rc::new(FnVal {
                name,
                self_type: None,
                module: m,
            }))),
            Imported::Const(m, name) => self.module_const_value(m, &name, span),
            Imported::Builtin(name) => Ok(Value::Builtin(name)),
            Imported::BuiltinConst(v) => Ok(v),
            Imported::Module(_) => Err(Signal::error(
                format!("`{}` is a module, not a value", display),
                span,
            )),
            Imported::Type(m, name) => {
                if self.module_has_struct(m, &name) {
                    Err(Signal::error(
                        format!(
                            "`{}` is a type; construct a value with `{} {{ ... }}` or `{}(...)`",
                            name, name, name
                        ),
                        span,
                    ))
                } else {
                    Err(Signal::error(
                        format!("`{}` is an enum type; use one of its variants", name),
                        span,
                    ))
                }
            }
        }
    }

    /// Converts an imported name to a callable target.
    fn imported_to_callee(
        &mut self,
        target: Imported,
        display: &str,
        span: Span,
    ) -> Result<Callee, Signal> {
        match target {
            Imported::Fn(m, name) => match self.module_fn(m, &name) {
                Some(def) => Ok(Callee::User {
                    def,
                    self_type: None,
                    module: m,
                }),
                None => Err(Signal::error(
                    format!("undefined function `{}`", display),
                    Some(span),
                )),
            },
            Imported::Builtin(name) => Ok(Callee::Builtin(name)),
            Imported::BuiltinConst(Value::Builtin(name)) => Ok(Callee::Builtin(name)),
            Imported::BuiltinConst(_) | Imported::Const(..) => Err(Signal::error(
                format!("`{}` is a constant, not a function", display),
                Some(span),
            )),
            Imported::Module(_) => Err(Signal::error(
                format!("`{}` is a module, not a function", display),
                Some(span),
            )),
            Imported::Type(m, name) => {
                if self.module_has_struct(m, &name) {
                    match self.module_struct(m, &name) {
                        Some(def) => Ok(Callee::Struct { def, module: m }),
                        None => Err(Signal::error(
                            format!("undefined type `{}`", name),
                            Some(span),
                        )),
                    }
                } else {
                    Err(Signal::error(
                        format!("enum `{}` is not callable; call one of its variants", name),
                        Some(span),
                    ))
                }
            }
        }
    }

    /// Reads a constant from module `m`, evaluating that module's constants first.
    pub(crate) fn module_const_value(
        &mut self,
        m: usize,
        name: &str,
        span: Option<Span>,
    ) -> EvalResult {
        self.ensure_module_consts(m).map_err(Signal::from)?;
        if m == self.current_module {
            if let Some(b) = self.globals.get(name) {
                return Ok(b.read());
            }
        } else if let Some(host) = &self.host {
            let h = host.borrow();
            if let Some(v) = h.modules[m]
                .ctx
                .as_ref()
                .and_then(|c| c.globals.get(name).map(|b| b.read()))
            {
                return Ok(v);
            }
        }
        Err(Signal::error(
            format!("constant `{}` is not defined", name),
            span,
        ))
    }

    /// Like [`Interpreter::ensure_module_consts`] but returns a runtime signal.
    fn activate_module_consts(&mut self, m: usize) -> Result<(), Signal> {
        self.ensure_module_consts(m).map_err(Signal::from)
    }

    /// Evaluates the `const` items of module `m` once.
    pub(crate) fn ensure_module_consts(&mut self, m: usize) -> Result<(), RtError> {
        if self.host.is_none() || m == self.current_module {
            return self.init_consts();
        }
        let ready = {
            let host = self.host.as_ref().expect("module host");
            let h = host.borrow();
            h.modules[m]
                .ctx
                .as_ref()
                .map(|c| c.consts_ready)
                .unwrap_or(true)
        };
        if ready {
            return Ok(());
        }
        let prev = self.switch_module(m);
        let res = self.init_consts();
        self.switch_module(prev);
        res
    }

    /// Finds a `self` method for `type_name`: active module first, then every
    /// loaded module.
    fn find_method(&self, type_name: &str, name: &str) -> Option<(usize, Rc<FnDef>)> {
        if let Some(def) = self.prog.methods.get(type_name).and_then(|m| m.get(name)) {
            return Some((self.current_module, def.clone()));
        }
        let host = self.host.as_ref()?;
        let h = host.borrow();
        for md in &h.modules {
            if md.id == self.current_module {
                continue;
            }
            if let Some(def) = md.prog.methods.get(type_name).and_then(|m| m.get(name)) {
                return Some((md.id, def.clone()));
            }
        }
        None
    }

    /// Finds an associated function for `type_name`: active module first, then
    /// every loaded module.
    fn find_assoc(&self, type_name: &str, name: &str) -> Option<(usize, Rc<FnDef>)> {
        if let Some(def) = self.prog.assoc.get(type_name).and_then(|m| m.get(name)) {
            return Some((self.current_module, def.clone()));
        }
        let host = self.host.as_ref()?;
        let h = host.borrow();
        for md in &h.modules {
            if md.id == self.current_module {
                continue;
            }
            if let Some(def) = md.prog.assoc.get(type_name).and_then(|m| m.get(name)) {
                return Some((md.id, def.clone()));
            }
        }
        None
    }

    /// `Enum::Variant` (or `Type::assoc`) where `Enum` is an imported type.
    fn imported_type_member_value(
        &mut self,
        m: usize,
        type_name: &str,
        member: &str,
        span: Option<Span>,
    ) -> EvalResult {
        if self.module_has_enum(m, type_name) {
            let vdef = self
                .with_module_prog(m, |p| p.find_variant(type_name, member).cloned())
                .flatten();
            return match vdef {
                Some(vd) => match vd.kind {
                    VariantKind::Unit => Ok(Value::enum_value(type_name, member, EnumPayload::Unit)),
                    _ => Err(Signal::error(
                        format!(
                            "variant `{}::{}` requires arguments; construct it with `{}::{}(...)` or `{}::{}({{ ... }})`",
                            type_name, member, type_name, member, type_name, member
                        ),
                        span,
                    )),
                },
                None => Err(Signal::error(
                    format!("enum `{}` has no variant `{}`", type_name, member),
                    span,
                )),
            };
        }
        if self.module_assoc(m, type_name, member).is_some() {
            return Ok(Value::Fn(Rc::new(FnVal {
                name: Rc::from(member),
                self_type: Some(Rc::from(type_name)),
                module: m,
            })));
        }
        Err(Signal::error(
            format!("type `{}` has no associated function `{}`", type_name, member),
            span,
        ))
    }

    /// `Enum::Variant(...)` (or `Type::assoc(...)`) where `Enum` is imported.
    fn imported_type_member_callee(
        &mut self,
        m: usize,
        type_name: &str,
        member: &str,
        span: Span,
    ) -> Result<Callee, Signal> {
        if self.module_has_enum(m, type_name) {
            let has = self
                .with_module_prog(m, |p| p.find_variant(type_name, member).is_some())
                .unwrap_or(false);
            if has {
                return Ok(Callee::Variant {
                    enum_name: Rc::from(type_name),
                    variant: Rc::from(member),
                    module: m,
                });
            }
            if let Some(def) = self.module_assoc(m, type_name, member) {
                return Ok(Callee::User {
                    def,
                    self_type: Some(Rc::from(type_name)),
                    module: m,
                });
            }
            return Err(Signal::error(
                format!(
                    "enum `{}` has no variant or associated function `{}`",
                    type_name, member
                ),
                Some(span),
            ));
        }
        if let Some(def) = self.module_assoc(m, type_name, member) {
            return Ok(Callee::User {
                def,
                self_type: Some(Rc::from(type_name)),
                module: m,
            });
        }
        Err(Signal::error(
            format!("type `{}` has no associated function `{}`", type_name, member),
            Some(span),
        ))
    }

    fn variant_value_checked(
        &mut self,
        variant: &str,
        qualifier: Option<&str>,
        span: Option<Span>,
    ) -> Result<Option<Value>, Signal> {
        let entries = self.prog.variant_index.get(variant).cloned().unwrap_or_default();
        let candidates: Vec<(Rc<str>, Rc<str>)> = match qualifier {
            Some(q) => entries.into_iter().filter(|(e, _)| &**e == q).collect(),
            None => entries,
        };
        if candidates.is_empty() {
            return Ok(None);
        }
        if candidates.len() > 1 {
            return Err(Signal::error(
                format!(
                    "ambiguous variant `{}`; qualify it as `Enum::{}`",
                    variant, variant
                ),
                span,
            ));
        }
        let (enum_name, var_name) = candidates[0].clone();
        let Some(vdef) = self.prog.find_variant(&enum_name, &var_name) else {
            return Ok(None);
        };
        match vdef.kind {
            VariantKind::Unit => Ok(Some(Value::enum_value(
                &*enum_name,
                &*var_name,
                EnumPayload::Unit,
            ))),
            VariantKind::Tuple(_) | VariantKind::Struct(_) => Err(Signal::error(
                format!(
                    "variant `{}::{}` requires arguments; construct it with `{}::{}(...)` or `{}::{}({{ ... }})`",
                    enum_name, var_name, enum_name, var_name, enum_name, var_name
                ),
                span,
            )),
        }
    }

    fn resolve_callee(&mut self, callee: &Node) -> Result<Callee, Signal> {
        // Fast path: a plain function name (`fib(n)`), no path allocation.
        {
            let src = self.source.clone();
            if let Some(name) = plain_single_path(callee, &src) {
                if let Some(v) = self.read_binding(name) {
                    return self.callee_from_value(v, callee.span);
                }
                if let Some(def) = self.prog.fns.get(name).cloned() {
                    return Ok(Callee::User {
                        def,
                        self_type: None,
                        module: self.current_module,
                    });
                }
            }
        }
        if let Some(segs) = self.flatten_path(callee) {
            let first_is_self = segs.first().map(|s| s == "self").unwrap_or(false);
            if segs.len() == 1 && !first_is_self {
                let name = &segs[0];
                if let Some(b) = self.lookup_binding(name) {
                    let v = b.read();
                    return self.callee_from_value(v, callee.span);
                }
            }
            if !first_is_self {
                return self.resolve_path_callee(&segs, callee.span);
            }
        }
        let val = self.eval_expr(callee)?;
        self.callee_from_value(val, callee.span)
    }

    fn callee_from_value(&mut self, val: Value, span: Span) -> Result<Callee, Signal> {
        match val {
            Value::Closure(c) => Ok(Callee::Closure(c)),
            Value::Fn(f) => {
                if let Some(t) = &f.self_type {
                    if let Some(def) = self.module_assoc(f.module, t, &f.name) {
                        return Ok(Callee::User {
                            def,
                            self_type: Some(t.clone()),
                            module: f.module,
                        });
                    }
                    if let Some((module, def)) = self.find_assoc(t, &f.name) {
                        return Ok(Callee::User {
                            def,
                            self_type: Some(t.clone()),
                            module,
                        });
                    }
                    if let Some((module, def)) = self.find_method(t, &f.name) {
                        return Ok(Callee::User {
                            def,
                            self_type: Some(t.clone()),
                            module,
                        });
                    }
                    return Err(Signal::error(
                        format!("`{}::{}` is not defined", t, f.name),
                        Some(span),
                    ));
                }
                if let Some(def) = self.module_fn(f.module, &f.name) {
                    return Ok(Callee::User {
                        def,
                        self_type: None,
                        module: f.module,
                    });
                }
                Err(Signal::error(
                    format!("undefined function `{}`", f.name),
                    Some(span),
                ))
            }
            Value::Builtin(name) => Ok(Callee::Builtin(name)),
            other => Err(Signal::error(
                format!("value of type `{}` is not callable", other.type_name()),
                Some(span),
            )),
        }
    }

    fn resolve_path_callee(&mut self, segs: &[String], span: Span) -> Result<Callee, Signal> {
        let mut segs: Vec<String> = segs.to_vec();
        if segs[0] == "Self" {
            match self.current_type() {
                Some(t) => segs[0] = t.to_string(),
                None => {
                    return Err(Signal::error(
                        "`Self` is only valid inside an `impl` block",
                        Some(span),
                    ))
                }
            }
        }
        let first = segs[0].clone();
        if first == "std" {
            let full = segs.join(".");
            if is_builtin_fn(&full) {
                return Ok(Callee::Builtin(Rc::from(full.as_str())));
            }
            if builtin_const(&full).is_some() {
                return Err(Signal::error(
                    format!("`{}` is a constant, not a function", full),
                    Some(span),
                ));
            }
            return Err(Signal::error(
                format!("unknown standard library function `{}`", full),
                Some(span),
            ));
        }
        if self.host.is_some()
            && !self.prog.structs.contains_key(&first)
            && !self.prog.enums.contains_key(&first)
        {
            if let Some(target) = self.imported(&first) {
                let display = segs.join(".");
                if segs.len() == 1 {
                    return self.imported_to_callee(target, &display, span);
                }
                let rest = segs[1..].to_vec();
                return match self.walk_import(target, &rest, Some(span))? {
                    Walked::Item(t) => self.imported_to_callee(t, &display, span),
                    Walked::Member(m, t, member) => {
                        self.imported_type_member_callee(m, &t, &member, span)
                    }
                };
            }
        }
        // Namespace values imported in single-file mode (`use std.ui` →
        // `ui.app(...)`).
        if segs.len() >= 2 {
            let rest: Vec<String> = segs[1..].to_vec();
            if let Some(r) = self.single_file_namespace_member(&first, &rest, Some(span)) {
                return match r? {
                    Value::Builtin(name) => Ok(Callee::Builtin(name)),
                    other => Err(Signal::error(
                        format!("value of type `{}` is not callable", other.type_name()),
                        Some(span),
                    )),
                };
            }
        }
        if segs.len() == 1 {
            let name = &segs[0];
            if self.prog.fns.contains_key(name) {
                let def = self.prog.fns.get(name).cloned().unwrap();
                return Ok(Callee::User {
                    def,
                    self_type: None,
                    module: self.current_module,
                });
            }
            // use aliases
            let uses = self.prog.uses.clone();
            for u in &uses {
                let matches = if u.glob {
                    true
                } else {
                    u.alias.as_deref() == Some(name.as_str())
                        || u.path.last().map(|s| s == name).unwrap_or(false)
                };
                if !matches {
                    continue;
                }
                let target = if u.glob {
                    format!("{}.{}", u.path.join("."), name)
                } else {
                    u.path.join(".")
                };
                if is_builtin_fn(&target) {
                    return Ok(Callee::Builtin(Rc::from(target.as_str())));
                }
                if let Some(last) = target.rsplit('.').next() {
                    if let Some(def) = self.prog.fns.get(last).cloned() {
                        return Ok(Callee::User {
                        def,
                        self_type: None,
                        module: self.current_module,
                    });
                    }
                }
            }
            if let Some(b) = prelude_builtin(name) {
                return Ok(Callee::Builtin(Rc::from(b)));
            }
            if self.prelude_io && (name == "print" || name == "println" || name == "eprintln") {
                let full = format!("std.io.{}", name);
                return Ok(Callee::Builtin(Rc::from(full.as_str())));
            }
            if self.prog.structs.contains_key(name) {
                let def = self.prog.structs.get(name).cloned().unwrap();
                return Ok(Callee::Struct {
                    def,
                    module: self.current_module,
                });
            }
            if let Some(entries) = self.prog.variant_index.get(name) {
                if entries.len() > 1 {
                    return Err(Signal::error(
                        format!(
                            "ambiguous variant `{}`; qualify it as `Enum::{}`",
                            name, name
                        ),
                        Some(span),
                    ));
                }
                if let Some((enum_name, var_name)) = entries.first() {
                    return Ok(Callee::Variant {
                        enum_name: enum_name.clone(),
                        variant: var_name.clone(),
                        module: self.current_module,
                    });
                }
            }
            if self.prog.enums.contains_key(name) {
                return Err(Signal::error(
                    format!("enum `{}` is not callable; call one of its variants", name),
                    Some(span),
                ));
            }
            return Err(Signal::error(
                format!("undefined function `{}`", name),
                Some(span),
            ));
        }
        if segs.len() == 2 {
            let (a, b) = (segs[0].clone(), segs[1].clone());
            let qualified = format!("{}::{}", a, b);
            if is_builtin_fn(&qualified) {
                return Ok(Callee::Builtin(Rc::from(qualified.as_str())));
            }
            if self.prog.enums.contains_key(&a) {
                if self.prog.find_variant(&a, &b).is_some() {
                    return Ok(Callee::Variant {
                        enum_name: Rc::from(a.as_str()),
                        variant: Rc::from(b.as_str()),
                        module: self.current_module,
                    });
                }
                if let Some(def) = self
                    .prog
                    .assoc
                    .get(&a)
                    .and_then(|m| m.get(&b))
                    .cloned()
                {
                    return Ok(Callee::User {
                        def,
                        self_type: Some(Rc::from(a.as_str())),
                        module: self.current_module,
                    });
                }
                return Err(Signal::error(
                    format!("enum `{}` has no variant or associated function `{}`", a, b),
                    Some(span),
                ));
            }
            if self.prog.structs.contains_key(&a) {
                if let Some(def) = self
                    .prog
                    .assoc
                    .get(&a)
                    .and_then(|m| m.get(&b))
                    .cloned()
                {
                    return Ok(Callee::User {
                        def,
                        self_type: Some(Rc::from(a.as_str())),
                        module: self.current_module,
                    });
                }
                return Err(Signal::error(
                    format!("type `{}` has no associated function `{}`", a, b),
                    Some(span),
                ));
            }
            return Err(Signal::error(
                format!("undefined function `{}::{}`", a, b),
                Some(span),
            ));
        }
        Err(Signal::error(
            format!("undefined function `{}`", segs.join("::")),
            Some(span),
        ))
    }

    fn parse_arg_specs<'a>(&self, arg_list: &'a Node, trailing: Option<&'a Node>) -> Vec<ArgSpec<'a>> {
        let src = self.source.clone();
        let mut out: Vec<ArgSpec<'a>> = Vec::with_capacity(arg_list.children.len() + 1);
        for el in arg_list.children.iter() {
            let Some(a) = el.as_node() else { continue };
            if a.kind != NodeKind::Arg {
                continue;
            }
            let mut name = None;
            let mut prev_ident: Option<&Token> = None;
            let mut expr: Option<&Node> = None;
            for c in a.children.iter() {
                match c {
                    Element::Token(t) => {
                        if t.kind == TokenKind::Colon {
                            if let Some(p) = prev_ident {
                                name = Some(p.text(&src).to_string());
                            }
                        }
                        prev_ident = if t.kind == TokenKind::Ident { Some(t) } else { None };
                    }
                    Element::Node(n) => expr = Some(n),
                }
            }
            if let Some(expr) = expr {
                out.push(ArgSpec {
                    name,
                    node: expr,
                    is_block: false,
                });
            }
        }
        if let Some(b) = trailing {
            out.push(ArgSpec {
                name: None,
                node: b,
                is_block: true,
            });
        }
        out
    }

    fn eval_arg_value(&mut self, a: &ArgSpec) -> EvalResult {
        if a.is_block {
            self.eval_block(a.node)
        } else {
            self.eval_expr(a.node)
        }
    }

    fn eval_args_plain(&mut self, args: &[ArgSpec]) -> Result<Vec<Value>, Signal> {
        let mut out = Vec::new();
        for a in args {
            out.push(self.eval_arg_value(a)?);
        }
        Ok(out)
    }

    fn eval_call(&mut self, node: &Node) -> EvalResult {
        let callee = first_node(node)
            .ok_or_else(|| Signal::error("malformed call expression", Some(node.span)))?;
        let arg_list = node
            .child_node(NodeKind::ArgList)
            .ok_or_else(|| Signal::error("malformed argument list", Some(node.span)))?;
        let trailing = node
            .children
            .iter()
            .filter_map(|e| e.as_node())
            .find(|n| n.kind == NodeKind::Block);
        // Fast path: a direct call to a module function with plain read-only
        // parameters and positional arguments (`add3(i, 1, 2)`). It skips the
        // `ArgSpec` list, pattern matching and the generic binding plans.
        if trailing.is_none() && callee.kind == NodeKind::ExprPath {
            if let Some(def) = self.direct_fn_callee(callee) {
                if self.fn_has_simple_params(&def)
                    && positional_args_only(arg_list, def.params.len())
                {
                    return self.call_user_fn_plain(&def, self.current_module, arg_list, node.span);
                }
            }
        }
        // A call without arguments (`c.bump()`, `next()`) needs no `ArgSpec`
        // vector at all.
        let has_args = trailing.is_some()
            || arg_list
                .children
                .iter()
                .any(|e| e.as_node().map(|n| n.kind == NodeKind::Arg).unwrap_or(false));
        let args = if has_args {
            self.parse_arg_specs(arg_list, trailing)
        } else {
            Vec::new()
        };
        // Method call? (`recv.method(...)`)
        if callee.kind == NodeKind::ExprField {
            // `recv.method(...)` is a method call when the receiver is a local
            // variable; only other shapes need the path flattened (which
            // allocates a `String` per segment).
            let is_path = match first_node(callee).and_then(|b| plain_single_path(b, &self.source)) {
                Some(first) => first != "self" && !self.is_local_binding(first),
                None => match self.flatten_path(callee) {
                    Some(segs) => {
                        !segs.is_empty() && segs[0] != "self" && !self.is_local_binding(&segs[0])
                    }
                    None => false,
                },
            };
            if !is_path {
                let base = first_node(callee)
                    .ok_or_else(|| Signal::error("malformed method call", Some(callee.span)))?;
                let src = self.source.clone();
                let method = callee
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Ident || t.kind.is_keyword())
                    .map(|t| t.text(&src))
                    .ok_or_else(|| Signal::error("method name expected", Some(callee.span)))?;
                let place = self.place_of(base)?;
                let recv = match &place {
                    Some(p) => p.read().map_err(Signal::from)?,
                    None => self.eval_expr(base)?,
                };
                return self.call_method(recv, place, method, &args, node.span);
            }
        }
        let target = self.resolve_callee(callee)?;
        match target {
            Callee::User {
                def,
                self_type,
                module,
            } => {
                self.call_user_fn_exprs(&def, self_type, module, None, &args, node.span)
            }
            Callee::Closure(c) => self.call_closure_exprs(&c, &args, node.span),
            Callee::Builtin(name) => {
                let values = self.eval_args_plain(&args)?;
                self.builtin_call(&name, values, node.span)
            }
            Callee::Variant {
                enum_name,
                variant,
                module,
            } => self.construct_variant(&enum_name, &variant, module, &args, node.span),
            Callee::Struct { def, module } => {
                self.construct_struct(&def, module, &args, node.span)
            }
        }
    }

    /// Resolves a plain-name callee (`f(...)`) to a module function when the
    /// name is not shadowed by a local or global binding.
    fn direct_fn_callee(&self, callee: &Node) -> Option<Rc<FnDef>> {
        let name = plain_single_path(callee, &self.source)?;
        if self.is_local_binding(name) || self.globals.contains_key(name) {
            return None;
        }
        self.prog.fns.get(name).cloned()
    }

    /// True when `name` is a known unit variant: pattern matching treats such
    /// a name as a variant pattern, not as a binding.
    fn is_unit_variant_name(&self, name: &str) -> bool {
        let Some(entries) = self.prog.variant_index.get(name) else {
            return false;
        };
        entries.iter().any(|(e, v)| {
            self.prog
                .find_variant(e, v)
                .map(|vd| matches!(vd.kind, crate::program::VariantKind::Unit))
                .unwrap_or(false)
        })
    }

    /// True when a function takes no `self` and every parameter is a plain
    /// read-only binding (`x: T`), so a call can install arguments directly
    /// instead of running pattern matching and binding plans.
    fn fn_has_simple_params(&self, def: &FnDef) -> bool {
        def.self_mode.is_none() && self.params_are_simple(def)
    }

    /// True when every parameter is a plain read-only binding (`x: T`). Used
    /// for the direct-call and method-call fast paths.
    fn params_are_simple(&self, def: &FnDef) -> bool {
        def.params.iter().all(|p| {
            p.mode == ParamMode::Read
                && p.pattern.kind == NodeKind::PatPath
                && p.pattern.child_node(NodeKind::PatPayload).is_none()
                && match p.name.as_deref() {
                    Some(name) => !self.is_unit_variant_name(name),
                    None => false,
                }
        })
    }

    /// Calls a module function whose parameters are all plain read-only
    /// bindings, with positional argument expressions. Argument evaluation
    /// order and scoping match `call_user_fn_exprs`: every argument is
    /// evaluated in the caller's scopes before the callee frame replaces them.
    fn call_user_fn_plain(
        &mut self,
        def: &Rc<FnDef>,
        module: usize,
        arg_list: &Node,
        span: Span,
    ) -> EvalResult {
        self.check_call_depth(span)?;
        self.activate_module_consts(module)?;
        let mut values = Vec::with_capacity(def.params.len());
        for el in arg_list.children.iter() {
            let Some(arg) = el.as_node() else { continue };
            if arg.kind != NodeKind::Arg {
                continue;
            }
            let Some(expr) = first_node(arg) else { continue };
            values.push(self.eval_expr(expr)?);
        }
        debug_assert_eq!(values.len(), def.params.len());
        let saved_scopes = std::mem::replace(&mut self.scopes, Vec::with_capacity(1));
        let mut frame = Vec::with_capacity(def.params.len());
        for (p, v) in def.params.iter().zip(values) {
            let name = p.name.clone().expect("simple parameter has a name");
            frame.push((name, Binding::new(v, false)));
        }
        self.scopes.push(frame);
        let body = def.body.clone();
        self.fn_depth += 1;
        let prev_module = self.switch_module(module);
        let mut result = self.eval_block(&body);
        self.switch_module(prev_module);
        self.fn_depth -= 1;
        self.scopes = saved_scopes;
        if let Err(Signal::Throw(e)) = &mut result {
            e.tag_module(module);
        }
        match result {
            Ok(v) => Ok(v),
            Err(Signal::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }

    fn call_method(
        &mut self,
        recv: Value,
        recv_place: Option<Place>,
        name: &str,
        args: &[ArgSpec],
        span: Span,
    ) -> EvalResult {
        let type_name = recv.type_name();
        if let Some((module, def)) = self.find_method(type_name, name) {
            let mode = def.self_mode.unwrap_or(ParamMode::Read);
            // Fast path: plain positional arguments to a method whose
            // parameters are all read-only bindings (`c.bump()`, `c.get()`).
            // Skips the `SelfArg` enum, the binding plans and the writeback
            // vectors of the generic call path.
            if mode != ParamMode::Sink
                && args.len() == def.params.len()
                && args.iter().all(|a| a.name.is_none() && !a.is_block)
                && self.params_are_simple(&def)
            {
                if mode == ParamMode::Inout && recv_place.is_none() {
                    return Err(Signal::error(
                        format!(
                            "cannot call `inout self` method `{}` on a temporary value",
                            name
                        ),
                        Some(span),
                    ));
                }
                let self_type = self.self_type_rc(type_name);
                return self.call_method_plain(
                    &def, self_type, module, recv, recv_place, args, span,
                );
            }
            let self_arg = match mode {
                ParamMode::Read => SelfArg::Value(recv.clone()),
                ParamMode::Inout => match recv_place.clone() {
                    Some(p) => SelfArg::Place(p),
                    None => {
                        return Err(Signal::error(
                            format!(
                                "cannot call `inout self` method `{}` on a temporary value",
                                name
                            ),
                            Some(span),
                        ))
                    }
                },
                ParamMode::Sink => SelfArg::Sink {
                    place: recv_place.clone(),
                    value: recv.clone(),
                },
            };
            return self.call_user_fn_exprs(
                &def,
                Some(Rc::from(type_name)),
                module,
                Some(self_arg),
                args,
                span,
            );
        }
        let values = self.eval_args_plain(args)?;
        // In-place container mutation: when the receiver is a mutable variable
        // holding a list, map, set or string builder and the method mutates
        // it, move the value out of its slot first. The builtin then owns the
        // only reference, so `Rc::make_mut` inside `methods.rs` updates the
        // container in place instead of copying it on every call. Every
        // method accepted by `in_place_mutator` always reports its updated
        // receiver, so the slot is always filled again. If the call fails the
        // error aborts the program (Cantle has no catch), so a temporarily
        // emptied slot can never be observed.
        let mut emptied = false;
        if in_place_mutator(name)
            && matches!(
                recv,
                Value::List(_) | Value::Map(_) | Value::Set(_) | Value::StrBuilder(_)
            )
        {
            if let Some(Place::Slot {
                slot,
                mutable: true,
                ..
            }) = &recv_place
            {
                *slot.borrow_mut() = Value::Moved;
                emptied = true;
            }
        }
        let out = self.builtin_method(recv, name, values, span)?;
        debug_assert!(
            !emptied || out.updated_recv.is_some(),
            "in-place mutator `{}` did not report an updated receiver",
            name
        );
        if let (Some(updated), Some(place)) = (out.updated_recv, recv_place) {
            place.write(updated).map_err(Signal::from)?;
        }
        Ok(out.value)
    }

    /// Fast path for a method call whose receiver is read or `inout` and whose
    /// parameters are all plain read-only bindings, called with positional
    /// arguments. Semantics mirror `call_user_fn_exprs`: arguments are
    /// evaluated in the caller's scopes, then the callee gets a fresh frame
    /// holding `self` and the parameters; an `inout self` cell is written back
    /// to the receiver's place after the body runs, error or not.
    #[allow(clippy::too_many_arguments)]
    fn call_method_plain(
        &mut self,
        def: &Rc<FnDef>,
        self_type: Rc<str>,
        module: usize,
        recv: Value,
        recv_place: Option<Place>,
        args: &[ArgSpec],
        span: Span,
    ) -> EvalResult {
        self.check_call_depth(span)?;
        self.activate_module_consts(module)?;
        let mut values = Vec::with_capacity(def.params.len());
        for a in args {
            values.push(self.eval_expr(a.node)?);
        }
        let mode = def.self_mode.unwrap_or(ParamMode::Read);
        let saved_scopes = std::mem::replace(&mut self.scopes, Vec::with_capacity(1));
        let mut frame = Vec::with_capacity(def.params.len() + 1);
        let writeback: Option<(Rc<RefCell<Value>>, Place)> = if mode == ParamMode::Inout {
            let place = recv_place.expect("inout self requires a receiver place");
            let cell = Rc::new(RefCell::new(recv));
            frame.push((
                self.self_name.clone(),
                Binding {
                    slot: cell.clone(),
                    mutable: true,
                },
            ));
            Some((cell, place))
        } else {
            frame.push((self.self_name.clone(), Binding::new(recv, false)));
            None
        };
        for (p, v) in def.params.iter().zip(values) {
            let name = p.name.clone().expect("simple parameter has a name");
            frame.push((name, Binding::new(v, false)));
        }
        self.scopes.push(frame);
        let body = def.body.clone();
        self.current_self_type.push(self_type);
        self.fn_depth += 1;
        let prev_module = self.switch_module(module);
        let mut result = self.eval_block(&body);
        self.switch_module(prev_module);
        self.fn_depth -= 1;
        self.current_self_type.pop();
        self.scopes = saved_scopes;
        if let Err(Signal::Throw(e)) = &mut result {
            e.tag_module(module);
        }
        if let Some((cell, place)) = writeback {
            let v = cell.borrow().clone();
            place.write(v).map_err(Signal::from)?;
        }
        match result {
            Ok(v) => Ok(v),
            Err(Signal::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_params(
        &mut self,
        params: &[ParamDef],
        args: &[ArgSpec],
        fn_name: &str,
        span: Span,
        pat_src: Rc<str>,
        writebacks: &mut Vec<(Rc<RefCell<Value>>, Place)>,
        moved_places: &mut Vec<Place>,
        saved_scopes: &mut Option<Vec<Vec<(Rc<str>, Binding)>>>,
    ) -> Result<(), Signal> {
        let n = params.len();
        let mut slots: Vec<Option<&ArgSpec>> = vec![None; n];
        let mut positional = 0usize;
        for a in args {
            if let Some(nm) = &a.name {
                let idx = params
                    .iter()
                    .position(|p| p.name.as_deref() == Some(nm.as_str()))
                    .ok_or_else(|| {
                        Signal::error(
                            format!("no parameter named `{}` in `{}`", nm, fn_name),
                            Some(a.node.span),
                        )
                    })?;
                if slots[idx].is_some() {
                    return Err(Signal::error(
                        format!("argument `{}` given more than once", nm),
                        Some(a.node.span),
                    ));
                }
                slots[idx] = Some(a);
            } else {
                while positional < n && slots[positional].is_some() {
                    positional += 1;
                }
                if positional >= n {
                    return Err(Signal::error(
                        format!(
                            "`{}` expects {} argument(s), but more were given",
                            fn_name, n
                        ),
                        Some(span),
                    ));
                }
                slots[positional] = Some(a);
                positional += 1;
            }
        }
        for i in 0..n {
            if slots[i].is_none() {
                let pname = params[i]
                    .name
                    .as_deref()
                    .map(|s| format!(" `{}`", s))
                    .unwrap_or_default();
                return Err(Signal::error(
                    format!(
                        "missing argument for parameter{} of `{}`",
                        pname, fn_name
                    ),
                    Some(span),
                ));
            }
        }
        // Phase 1: evaluate every argument in the caller's scope, before any
        // parameter binding is installed. Binding lazily (one parameter at a
        // time) would let the callee's parameter names shadow the caller's
        // variables inside later arguments: `concat(xs, first(xs, 2))` would
        // read the callee's `xs` instead of the caller's `xs`.
        enum Plan {
            Inout { place: Place, value: Value },
            Sink { value: Value, place: Option<Place> },
            Read { value: Value },
        }
        let mut plans: Vec<Plan> = Vec::with_capacity(n);
        for (i, p) in params.iter().enumerate() {
            let a = slots[i].unwrap();
            match p.mode {
                ParamMode::Inout => {
                    let inner = unwrap_borrow(a.node);
                    let place = self.place_of(inner)?.ok_or_else(|| {
                        Signal::error(
                            "inout argument must be a place (a variable, field, or element)",
                            Some(a.node.span),
                        )
                    })?;
                    let value = place.read().map_err(Signal::from)?;
                    plans.push(Plan::Inout { place, value });
                }
                ParamMode::Sink => {
                    let value = self.eval_arg_value(a)?;
                    let place = match self.place_of(unwrap_borrow(a.node)) {
                        Ok(Some(pl)) => Some(pl),
                        _ => None,
                    };
                    plans.push(Plan::Sink { value, place });
                }
                ParamMode::Read => {
                    let value = self.eval_arg_value(a)?;
                    plans.push(Plan::Read { value });
                }
            }
        }
        // Phase 1 ran in the caller's scope. From here on the callee gets its
        // own scope stack: the caller's locals are hidden (lexical scoping)
        // and the module's globals stay reachable through `self.globals`.
        *saved_scopes = Some(std::mem::replace(&mut self.scopes, vec![Vec::new()]));
        // Phase 2: install the bindings into the callee's frame.
        for (i, p) in params.iter().enumerate() {
            match &plans[i] {
                Plan::Inout { place, value } => {
                    let Some(name) = &p.name else {
                        return Err(Signal::unsupported(
                            "E0503",
                            "destructuring an `inout` parameter",
                            Some(p.pattern.span),
                        ));
                    };
                    let cell = Rc::new(RefCell::new(value.clone()));
                    self.scopes
                        .last_mut()
                        .unwrap()
                        .push((name.clone(), Binding { slot: cell.clone(), mutable: true }));
                    writebacks.push((cell, place.clone()));
                }
                Plan::Sink { value, place } => {
                    let mut binds = Vec::new();
                    let pat_src = pat_src.clone();
                    if !self.with_source(pat_src, |this| this.match_pattern(&p.pattern, value, &mut binds))? {
                        return Err(Signal::error(
                            format!("pattern for parameter of `{}` did not match", fn_name),
                            Some(p.pattern.span),
                        ));
                    }
                    self.install_binds(binds, true);
                    if let Some(pl) = place {
                        moved_places.push(pl.clone());
                    }
                }
                Plan::Read { value } => {
                    let mut binds = Vec::new();
                    let pat_src = pat_src.clone();
                    if !self.with_source(pat_src, |this| this.match_pattern(&p.pattern, value, &mut binds))? {
                        return Err(Signal::error(
                            format!("pattern for parameter of `{}` did not match", fn_name),
                            Some(p.pattern.span),
                        ));
                    }
                    self.install_binds(binds, false);
                }
            }
        }
        Ok(())
    }

    /// Guards against runaway recursion. A tree-walking interpreter uses the
    /// host stack for every Cantle call, so an accidental infinite recursion
    /// must be reported as an ordinary runtime error instead of letting the
    /// process overflow its stack and abort.
    fn check_call_depth(&self, span: Span) -> Result<(), Signal> {
        if self.fn_depth >= MAX_CALL_DEPTH {
            return Err(Signal::error(
                format!(
                    "maximum call depth of {} exceeded (possible infinite recursion)",
                    MAX_CALL_DEPTH
                ),
                Some(span),
            ));
        }
        Ok(())
    }

    fn call_user_fn_exprs(
        &mut self,
        def: &Rc<FnDef>,
        self_type: Option<Rc<str>>,
        module: usize,
        self_arg: Option<SelfArg>,
        args: &[ArgSpec],
        span: Span,
    ) -> EvalResult {
        self.check_call_depth(span)?;
        self.activate_module_consts(module)?;
        let mut writebacks: Vec<(Rc<RefCell<Value>>, Place)> = Vec::new();
        let mut moved_places: Vec<Place> = Vec::new();
        // Read the receiver in the caller's scope; it is installed in the
        // callee's frame once `bind_params` has switched scopes.
        let mut self_value: Option<Value> = None;
        let mut self_writeback: Option<Place> = None;
        let mut self_moved: Option<Place> = None;
        if let Some(sa) = self_arg {
            match sa {
                SelfArg::Value(v) => self_value = Some(v),
                SelfArg::Place(p) => {
                    let v = p.read().map_err(Signal::from)?;
                    self_value = Some(v);
                    self_writeback = Some(p);
                }
                SelfArg::Sink { place, value } => {
                    self_value = Some(value);
                    self_moved = place;
                }
            }
        }
        let pat_src = self.module_source(module);
        // `bind_params` evaluates arguments in the caller's scopes and then
        // swaps them out for a fresh frame, so the callee only sees its own
        // locals, its parameters and the module's globals.
        let mut caller_scopes: Option<Vec<Vec<(Rc<str>, Binding)>>> = None;
        let bind_result = self.bind_params(
            &def.params,
            args,
            &def.name,
            span,
            pat_src,
            &mut writebacks,
            &mut moved_places,
            &mut caller_scopes,
        );
        if let Err(e) = bind_result {
            if let Some(saved) = caller_scopes {
                self.scopes = saved;
            }
            return Err(e);
        }
        if let Some(v) = self_value {
            if let Some(p) = self_writeback {
                let cell = Rc::new(RefCell::new(v));
                self.scopes
                    .last_mut()
                    .unwrap()
                    .push((self.self_name.clone(), Binding { slot: cell.clone(), mutable: true }));
                writebacks.push((cell, p));
            } else {
                let mutable = self_moved.is_some();
                self.define(self.self_name.clone(), v, mutable);
                if let Some(p) = self_moved {
                    moved_places.push(p);
                }
            }
        }
        let body = def.body.clone();
        if let Some(t) = &self_type {
            self.current_self_type.push(t.clone());
        }
        self.fn_depth += 1;
        let prev_module = self.switch_module(module);
        let mut result = self.eval_block(&body);
        self.switch_module(prev_module);
        self.fn_depth -= 1;
        if self_type.is_some() {
            self.current_self_type.pop();
        }
        if let Some(saved) = caller_scopes {
            self.scopes = saved;
        }
        if let Err(Signal::Throw(e)) = &mut result {
            e.tag_module(module);
        }
        for (cell, place) in writebacks {
            let v = cell.borrow().clone();
            place.write(v).map_err(Signal::from)?;
        }
        for p in moved_places {
            p.mark_moved();
        }
        match result {
            Ok(v) => Ok(v),
            Err(Signal::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }

    /// Calls a user function with already-evaluated argument values (used by
    /// higher-order builtins such as `map`, `filter`, `fold`, `sort_by`).
    pub(crate) fn call_user_fn_values(
        &mut self,
        def: &Rc<FnDef>,
        self_type: Option<Rc<str>>,
        module: usize,
        self_val: Option<Value>,
        values: Vec<Value>,
        span: Span,
    ) -> EvalResult {
        self.check_call_depth(span)?;
        self.activate_module_consts(module)?;
        if values.len() != def.params.len() {
            return Err(Signal::error(
                format!(
                    "`{}` expects {} argument(s), got {}",
                    def.name,
                    def.params.len(),
                    values.len()
                ),
                Some(span),
            ));
        }
        // The callee gets its own scope stack: the caller's locals are hidden
        // (lexical scoping) while module globals stay reachable.
        let caller_scopes = std::mem::replace(&mut self.scopes, vec![Vec::new()]);
        if let Some(v) = self_val {
            self.define(self.self_name.clone(), v, false);
        }
        let mut bind_err = None;
        let pat_src = self.module_source(module);
        self.with_source(pat_src, |this| {
            for (p, v) in def.params.iter().zip(values.into_iter()) {
                let mut binds = Vec::new();
                match this.match_pattern(&p.pattern, &v, &mut binds) {
                    Ok(true) => this.install_binds(binds, false),
                    Ok(false) => {
                        bind_err = Some(Signal::error(
                            format!("pattern for parameter of `{}` did not match", def.name),
                            Some(p.pattern.span),
                        ));
                        break;
                    }
                    Err(e) => {
                        bind_err = Some(e);
                        break;
                    }
                }
            }
        });
        if let Some(e) = bind_err {
            self.scopes = caller_scopes;
            return Err(e);
        }
        let body = def.body.clone();
        if let Some(t) = &self_type {
            self.current_self_type.push(t.clone());
        }
        self.fn_depth += 1;
        let prev_module = self.switch_module(module);
        let mut result = self.eval_block(&body);
        self.switch_module(prev_module);
        self.fn_depth -= 1;
        if self_type.is_some() {
            self.current_self_type.pop();
        }
        self.scopes = caller_scopes;
        if let Err(Signal::Throw(e)) = &mut result {
            e.tag_module(module);
        }
        match result {
            Ok(v) => Ok(v),
            Err(Signal::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }

    fn call_closure_exprs(
        &mut self,
        closure: &Rc<ClosureVal>,
        args: &[ArgSpec],
        span: Span,
    ) -> EvalResult {
        if args.len() != closure.params.len() {
            return Err(Signal::error(
                format!(
                    "closure expects {} argument(s), got {}",
                    closure.params.len(),
                    args.len()
                ),
                Some(span),
            ));
        }
        let mut values = Vec::new();
        for a in args {
            if a.name.is_some() {
                return Err(Signal::error(
                    "closures do not support named arguments",
                    Some(a.node.span),
                ));
            }
            values.push(self.eval_arg_value(a)?);
        }
        self.call_closure_values(closure, values, span)
    }

    pub(crate) fn call_closure_values(
        &mut self,
        closure: &Rc<ClosureVal>,
        values: Vec<Value>,
        span: Span,
    ) -> EvalResult {
        if values.len() != closure.params.len() {
            return Err(Signal::error(
                format!(
                    "closure expects {} argument(s), got {}",
                    closure.params.len(),
                    values.len()
                ),
                Some(span),
            ));
        }
        self.activate_module_consts(closure.module)?;
        let saved = std::mem::replace(&mut self.scopes, closure.captured.clone());
        let prev_module = self.switch_module(closure.module);
        let src = closure.source.clone();
        let result = self.with_source(src, |this| this.call_closure_body(closure, values));
        self.switch_module(prev_module);
        self.scopes = saved;
        let mut result = result;
        if let Err(Signal::Throw(e)) = &mut result {
            e.tag_module(closure.module);
        }
        match result {
            Ok(v) => Ok(v),
            Err(Signal::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }
    /// Binds closure parameters and evaluates the body in the closure's
    /// module and source (caller already switched module and scope).
    fn call_closure_body(&mut self, closure: &Rc<ClosureVal>, values: Vec<Value>) -> EvalResult {
        self.scopes.push(Vec::new());
        let mut bind_err = None;
        for (p, v) in closure.params.iter().zip(values.into_iter()) {
            let mut binds = Vec::new();
            match self.match_pattern(&p.pattern, &v, &mut binds) {
                Ok(true) => self.install_binds(binds, false),
                Ok(false) => {
                    bind_err = Some(Signal::error(
                        "closure parameter pattern did not match",
                        Some(p.pattern.span),
                    ));
                    break;
                }
                Err(e) => {
                    bind_err = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = bind_err {
            return Err(e);
        }
        let body = closure.body.clone();
        self.fn_depth += 1;
        let result = self.eval_expr(&body);
        self.fn_depth -= 1;
        result
    }
    /// Calls any callable value from host code (used by UI callbacks).
    ///
    /// Errors are returned as [`Signal`]s; render them with
    /// [`Interpreter::render_error`] after converting with
    /// [`Signal::into_runtime_error`].
    pub fn call_value(&mut self, callee: &Value, args: Vec<Value>) -> Result<Value, Signal> {
        self.call_callable(callee.clone(), args, Span::new(0, 0))
    }
    /// Calls any callable value (closure, named function, builtin) with
    /// positional values.
    pub(crate) fn call_callable(&mut self, callee: Value, values: Vec<Value>, span: Span) -> EvalResult {
        match callee {
            Value::Closure(c) => self.call_closure_values(&c, values, span),
            Value::Fn(f) => {
                if let Some(t) = &f.self_type {
                    if let Some(def) = self.module_assoc(f.module, t, &f.name) {
                        return self.call_user_fn_values(
                            &def,
                            Some(t.clone()),
                            f.module,
                            None,
                            values,
                            span,
                        );
                    }
                    let found = self
                        .find_assoc(t, &f.name)
                        .or_else(|| self.find_method(t, &f.name));
                    let Some((module, def)) = found else {
                        return Err(Signal::error(
                            format!("`{}::{}` is not defined", t, f.name),
                            Some(span),
                        ));
                    };
                    if def.self_mode.is_some() {
                        if values.is_empty() {
                            return Err(Signal::error(
                                format!("method `{}::{}` needs a receiver", t, f.name),
                                Some(span),
                            ));
                        }
                        let mut it = values.into_iter();
                        let recv = it.next().unwrap();
                        let rest: Vec<Value> = it.collect();
                        return self.call_user_fn_values(
                            &def,
                            Some(t.clone()),
                            module,
                            Some(recv),
                            rest,
                            span,
                        );
                    }
                    return self.call_user_fn_values(
                        &def,
                        Some(t.clone()),
                        module,
                        None,
                        values,
                        span,
                    );
                }
                if let Some(def) = self.module_fn(f.module, &f.name) {
                    return self.call_user_fn_values(&def, None, f.module, None, values, span);
                }
                Err(Signal::error(
                    format!("undefined function `{}`", f.name),
                    Some(span),
                ))
            }
            Value::Builtin(name) => self.builtin_call(&name, values, span),
            other => Err(Signal::error(
                format!("value of type `{}` is not callable", other.type_name()),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Constructors
    // ------------------------------------------------------------------

    fn construct_struct(
        &mut self,
        def: &Rc<StructDef>,
        module: usize,
        args: &[ArgSpec],
        span: Span,
    ) -> EvalResult {
        let mut values: Vec<Option<Value>> = vec![None; def.fields.len()];
        let mut positional = 0usize;
        for a in args {
            let idx = match &a.name {
                Some(nm) => def
                    .fields
                    .iter()
                    .position(|f| &*f.name == nm.as_str())
                    .ok_or_else(|| {
                        Signal::error(
                            format!("struct `{}` has no field `{}`", def.name, nm),
                            Some(a.node.span),
                        )
                    })?,
                None => {
                    while positional < def.fields.len() && values[positional].is_some() {
                        positional += 1;
                    }
                    if positional >= def.fields.len() {
                        return Err(Signal::error(
                            format!(
                                "struct `{}` has {} field(s), but more arguments were given",
                                def.name,
                                def.fields.len()
                            ),
                            Some(span),
                        ));
                    }
                    let idx = positional;
                    positional += 1;
                    idx
                }
            };
            if values[idx].is_some() {
                return Err(Signal::error(
                    format!("field `{}` given more than once", def.fields[idx].name),
                    Some(a.node.span),
                ));
            }
            values[idx] = Some(self.eval_arg_value(a)?);
        }
        self.activate_module_consts(module)?;
        let prev_module = self.switch_module(module);
        let defaults = (|| -> EvalResult {
            let mut fields = Vec::new();
            for (i, f) in def.fields.iter().enumerate() {
                let v = match values[i].take() {
                    Some(v) => v,
                    None => match &f.default {
                        Some(expr) => self.eval_expr(expr)?,
                        None => {
                            return Err(Signal::error(
                                format!("missing field `{}` in `{}`", f.name, def.name),
                                Some(span),
                            ))
                        }
                    },
                };
                fields.push((f.name.clone(), v));
            }
            Ok(Value::Struct(Rc::new(StructVal {
                name: def.name.clone(),
                fields,
            })))
        })();
        self.switch_module(prev_module);
        match defaults {
            Ok(v) => Ok(v),
            Err(Signal::Throw(mut e)) => {
                e.tag_module(module);
                Err(Signal::Throw(e))
            }
            Err(e) => Err(e),
        }
    }

    fn construct_variant(
        &mut self,
        enum_name: &str,
        variant: &str,
        module: usize,
        args: &[ArgSpec],
        span: Span,
    ) -> EvalResult {
        let found = self.with_module_prog(module, |p| p.find_variant(enum_name, variant).cloned());
        let Some(vdef) = found.flatten() else {
            return Err(Signal::error(
                format!("enum `{}` has no variant `{}`", enum_name, variant),
                Some(span),
            ));
        };
        match &vdef.kind {
            VariantKind::Unit => {
                if !args.is_empty() {
                    return Err(Signal::error(
                        format!(
                            "unit variant `{}::{}` takes no arguments",
                            enum_name, variant
                        ),
                        Some(span),
                    ));
                }
                Ok(Value::enum_value(enum_name, variant, EnumPayload::Unit))
            }
            VariantKind::Tuple(labels) => {
                let n = labels.len();
                let mut values: Vec<Option<Value>> = vec![None; n];
                let mut positional = 0usize;
                for a in args {
                    let idx = match &a.name {
                        Some(nm) => labels
                            .iter()
                            .position(|l| l.as_deref() == Some(nm.as_str()))
                            .ok_or_else(|| {
                                Signal::error(
                                    format!(
                                        "variant `{}::{}` has no field named `{}`",
                                        enum_name, variant, nm
                                    ),
                                    Some(a.node.span),
                                )
                            })?,
                        None => {
                            while positional < n && values[positional].is_some() {
                                positional += 1;
                            }
                            if positional >= n {
                                return Err(Signal::error(
                                    format!(
                                        "variant `{}::{}` takes {} argument(s)",
                                        enum_name, variant, n
                                    ),
                                    Some(span),
                                ));
                            }
                            let idx = positional;
                            positional += 1;
                            idx
                        }
                    };
                    values[idx] = Some(self.eval_arg_value(a)?);
                }
                let mut items = Vec::new();
                for (i, v) in values.into_iter().enumerate() {
                    match v {
                        Some(v) => items.push(v),
                        None => {
                            return Err(Signal::error(
                                format!(
                                    "missing argument {} for variant `{}::{}`",
                                    i + 1,
                                    enum_name,
                                    variant
                                ),
                                Some(span),
                            ))
                        }
                    }
                }
                Ok(Value::enum_value(enum_name, variant, EnumPayload::Tuple(items)))
            }
            VariantKind::Struct(names) => {
                let mut values: Vec<Option<Value>> = vec![None; names.len()];
                let mut positional = 0usize;
                for a in args {
                    let idx = match &a.name {
                        Some(nm) => names
                            .iter()
                            .position(|f| &**f == nm.as_str())
                            .ok_or_else(|| {
                                Signal::error(
                                    format!(
                                        "variant `{}::{}` has no field `{}`",
                                        enum_name, variant, nm
                                    ),
                                    Some(a.node.span),
                                )
                            })?,
                        None => {
                            if positional >= names.len() {
                                return Err(Signal::error(
                                    format!(
                                        "variant `{}::{}` has {} field(s)",
                                        enum_name,
                                        variant,
                                        names.len()
                                    ),
                                    Some(span),
                                ));
                            }
                            let idx = positional;
                            positional += 1;
                            idx
                        }
                    };
                    values[idx] = Some(self.eval_arg_value(a)?);
                }
                let mut fields = Vec::new();
                for (i, name) in names.iter().enumerate() {
                    match values[i].take() {
                        Some(v) => fields.push((name.clone(), v)),
                        None => {
                            return Err(Signal::error(
                                format!(
                                    "missing field `{}` in `{}::{}`",
                                    name, enum_name, variant
                                ),
                                Some(span),
                            ))
                        }
                    }
                }
                Ok(Value::enum_value(
                    enum_name,
                    variant,
                    EnumPayload::Struct(fields),
                ))
            }
        }
    }

    fn eval_struct_lit(&mut self, node: &Node) -> EvalResult {
        let src = self.source.clone();
        let path_node = first_node(node)
            .ok_or_else(|| Signal::error("malformed struct literal", Some(node.span)))?;
        let segs = self
            .flatten_path(path_node)
            .ok_or_else(|| Signal::error("malformed struct literal path", Some(path_node.span)))?;
        let init_nodes = node.child_nodes(NodeKind::StructLitField);
        // Imported struct types: `Point { .. }` after `use json.Point`, or
        // `json.Point { .. }` after `use json`.
        let mut imported_struct: Option<(usize, Rc<StructDef>)> = None;
        if segs.len() == 1
            && !self.prog.structs.contains_key(&segs[0])
            && !self.prog.variant_index.contains_key(&segs[0])
        {
            if let Some(Imported::Type(m, name)) = self.imported(&segs[0]) {
                if let Some(def) = self.module_struct(m, &name) {
                    imported_struct = Some((m, def));
                }
            }
        } else if segs.len() == 2 {
            if let Some(Imported::Module(m)) = self.imported(&segs[0]) {
                if let Some(def) = self.module_struct(m, &segs[1]) {
                    imported_struct = Some((m, def));
                }
            }
        }
        // Determine whether this is a struct or an enum struct variant.
        let enum_variant: Option<(Rc<str>, Rc<str>)> = if imported_struct.is_some() {
            None
        } else if segs.len() == 2 {
            Some((Rc::from(segs[0].as_str()), Rc::from(segs[1].as_str())))
        } else if segs.len() == 1 {
            if self.prog.structs.contains_key(&segs[0]) {
                None
            } else if let Some(entries) = self.prog.variant_index.get(&segs[0]) {
                if entries.len() == 1 {
                    Some(entries[0].clone())
                } else if entries.is_empty() {
                    None
                } else {
                    return Err(Signal::error(
                        format!(
                            "ambiguous variant `{}`; qualify it as `Enum::{}`",
                            segs[0], segs[0]
                        ),
                        Some(node.span),
                    ));
                }
            } else {
                None
            }
        } else {
            return Err(Signal::error(
                format!("invalid struct literal path `{}`", segs.join("::")),
                Some(node.span),
            ));
        };
        if let Some((enum_name, variant)) = enum_variant {
            let Some(vdef) = self.prog.find_variant(&enum_name, &variant).cloned() else {
                return Err(Signal::error(
                    format!("enum `{}` has no variant `{}`", enum_name, variant),
                    Some(node.span),
                ));
            };
            let VariantKind::Struct(names) = &vdef.kind else {
                return Err(Signal::error(
                    format!(
                        "variant `{}::{}` does not have named fields",
                        enum_name, variant
                    ),
                    Some(node.span),
                ));
            };
            let mut values: Vec<Option<Value>> = vec![None; names.len()];
            let mut base: Option<Value> = None;
            for f in &init_nodes {
                if is_rest_field(f, &src) {
                    let e = f
                        .children
                        .iter()
                        .filter_map(|x| x.as_node())
                        .last()
                        .ok_or_else(|| {
                            Signal::error("`..` update base expression expected", Some(f.span))
                        })?;
                    base = Some(self.eval_expr(e)?);
                    continue;
                }
                let name = first_ident_token(f, &src)
                    .ok_or_else(|| Signal::error("field name expected", Some(f.span)))?;
                let idx = names
                    .iter()
                    .position(|n| &**n == name.as_str())
                    .ok_or_else(|| {
                        Signal::error(
                            format!(
                                "variant `{}::{}` has no field `{}`",
                                enum_name, variant, name
                            ),
                            Some(f.span),
                        )
                    })?;
                let v = self.eval_struct_field_value(f, &src, &name)?;
                values[idx] = Some(v);
            }
            if let Some(b) = base {
                let Value::Enum(e) = b.deref_ref() else {
                    return Err(Signal::error(
                        "`..` update base must be the same enum variant",
                        Some(node.span),
                    ));
                };
                if e.enum_name != enum_name || e.variant != variant {
                    return Err(Signal::error(
                        "`..` update base must be the same enum variant",
                        Some(node.span),
                    ));
                }
                if let EnumPayload::Struct(fields) = &e.payload {
                    for (i, n) in names.iter().enumerate() {
                        if values[i].is_none() {
                            values[i] = fields
                                .iter()
                                .find(|(fnm, _)| fnm == n)
                                .map(|(_, v)| v.clone());
                        }
                    }
                }
            }
            let mut fields = Vec::new();
            for (i, n) in names.iter().enumerate() {
                match values[i].take() {
                    Some(v) => fields.push((n.clone(), v)),
                    None => {
                        return Err(Signal::error(
                            format!(
                                "missing field `{}` in `{}::{}`",
                                n, enum_name, variant
                            ),
                            Some(node.span),
                        ))
                    }
                }
            }
            return Ok(Value::enum_value(
                &enum_name,
                &variant,
                EnumPayload::Struct(fields),
            ));
        }
        // Plain struct
        let sname = &segs[0];
        let (smod, sdef) = if let Some((m, def)) = imported_struct {
            (m, def)
        } else {
            match self.prog.structs.get(sname).cloned() {
                Some(def) => (self.current_module, def),
                None => {
                    return Err(Signal::error(
                        format!("undefined struct `{}`", sname),
                        Some(node.span),
                    ))
                }
            }
        };
        let mut values: Vec<Option<Value>> = vec![None; sdef.fields.len()];
        let mut base: Option<Value> = None;
        for f in &init_nodes {
            if is_rest_field(f, &src) {
                let e = f
                    .children
                    .iter()
                    .filter_map(|x| x.as_node())
                    .last()
                    .ok_or_else(|| {
                        Signal::error("`..` update base expression expected", Some(f.span))
                    })?;
                base = Some(self.eval_expr(e)?);
                continue;
            }
            let name = first_ident_token(f, &src)
                .ok_or_else(|| Signal::error("field name expected", Some(f.span)))?;
            let idx = sdef
                .fields
                .iter()
                .position(|fd| &*fd.name == name.as_str())
                .ok_or_else(|| {
                    Signal::error(
                        format!("struct `{}` has no field `{}`", sdef.name, name),
                        Some(f.span),
                    )
                })?;
            let v = self.eval_struct_field_value(f, &src, &name)?;
            values[idx] = Some(v);
        }
        if let Some(b) = base {
            let Value::Struct(bs) = b.deref_ref() else {
                return Err(Signal::error(
                    "`..` update base must be a struct value",
                    Some(node.span),
                ));
            };
            if bs.name != sdef.name {
                return Err(Signal::error(
                    format!(
                        "`..` update base has type `{}`, expected `{}`",
                        bs.name, sdef.name
                    ),
                    Some(node.span),
                ));
            }
            for (i, fd) in sdef.fields.iter().enumerate() {
                if values[i].is_none() {
                    values[i] = bs
                        .fields
                        .iter()
                        .find(|(n, _)| n == &fd.name)
                        .map(|(_, v)| v.clone());
                }
            }
        }
        self.activate_module_consts(smod)?;
        let prev_module = self.switch_module(smod);
        let built = (|| -> EvalResult {
            let mut fields = Vec::new();
            for (i, fd) in sdef.fields.iter().enumerate() {
                let v = match values[i].take() {
                    Some(v) => v,
                    None => match &fd.default {
                        Some(expr) => self.eval_expr(expr)?,
                        None => {
                            return Err(Signal::error(
                                format!("missing field `{}` in `{}`", fd.name, sdef.name),
                                Some(node.span),
                            ))
                        }
                    },
                };
                fields.push((fd.name.clone(), v));
            }
            Ok(Value::Struct(Rc::new(StructVal {
                name: sdef.name.clone(),
                fields,
            })))
        })();
        self.switch_module(prev_module);
        match built {
            Ok(v) => Ok(v),
            Err(Signal::Throw(mut e)) => {
                e.tag_module(smod);
                Err(Signal::Throw(e))
            }
            Err(e) => Err(e),
        }
    }

    fn eval_struct_field_value(&mut self, f: &Node, _src: &str, name: &str) -> EvalResult {
        if let Some(expr) = f.children.iter().filter_map(|e| e.as_node()).last() {
            self.eval_expr(expr)
        } else {
            // Field shorthand: `Nokta { x, y }`.
            match self.lookup_binding(name) {
                Some(b) => {
                    let v = b.read();
                    if matches!(v, Value::Moved) {
                        return Err(Signal::error(
                            format!("use of moved value `{}`", name),
                            Some(f.span),
                        ));
                    }
                    Ok(v)
                }
                None => Err(Signal::error(
                    format!("undefined name `{}` in field shorthand", name),
                    Some(f.span),
                )),
            }
        }
    }

    // ------------------------------------------------------------------
    // Control flow: if, match, loops
    // ------------------------------------------------------------------

    fn eval_condition(&mut self, cond: &Node) -> Result<Option<Vec<(Rc<str>, Value)>>, Signal> {
        let has_let = cond
            .children
            .iter()
            .filter_map(|e| e.as_token())
            .any(|t| t.kind == TokenKind::KwLet);
        if has_let {
            let mut nodes = cond.children.iter().filter_map(|e| e.as_node());
            let (Some(pat), Some(expr)) = (nodes.next(), nodes.next()) else {
                return Err(Signal::error("malformed `if let` condition", Some(cond.span)));
            };
            let val = self.eval_expr(expr)?;
            let mut binds = Vec::new();
            if self.match_pattern(pat, &val, &mut binds)? {
                Ok(Some(binds))
            } else {
                Ok(None)
            }
        } else {
            // Common case: a plain Bool expression. No `Vec` is allocated.
            let expr = cond
                .children
                .iter()
                .filter_map(|e| e.as_node())
                .next()
                .ok_or_else(|| Signal::error("condition expression expected", Some(cond.span)))?;
            let val = self.eval_expr(expr)?;
            match val.as_bool() {
                Some(true) => Ok(Some(Vec::new())),
                Some(false) => Ok(None),
                None => Err(Signal::error(
                    format!(
                        "condition must be Bool, found `{}`",
                        val.type_name()
                    ),
                    Some(expr.span),
                )),
            }
        }
    }

    fn eval_if(&mut self, node: &Node) -> EvalResult {
        let cond = node
            .child_node(NodeKind::Condition)
            .ok_or_else(|| Signal::error("malformed `if`", Some(node.span)))?;
        let block = node
            .child_node(NodeKind::Block)
            .ok_or_else(|| Signal::error("malformed `if` block", Some(node.span)))?;
        if let Some(binds) = self.eval_condition(cond)? {
            self.scopes.push(Vec::new());
            self.install_binds(binds, false);
            let r = self.eval_block(block);
            self.scopes.pop();
            return r;
        }
        if let Some(else_branch) = node.child_node(NodeKind::ElseBranch) {
            if let Some(inner) = first_node(else_branch) {
                if inner.kind == NodeKind::Block {
                    return self.eval_block(inner);
                }
                return self.eval_expr(inner);
            }
        }
        Ok(Value::Unit)
    }

    fn eval_match(&mut self, node: &Node) -> EvalResult {
        let src = self.source.clone();
        let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
        if nodes.is_empty() {
            return Err(Signal::error("malformed `match`", Some(node.span)));
        }
        let scrutinee = self.eval_expr(nodes[0])?;
        for arm in node.child_nodes(NodeKind::MatchArm) {
            let arm_nodes: Vec<&Node> = arm.children.iter().filter_map(|e| e.as_node()).collect();
            if arm_nodes.is_empty() {
                continue;
            }
            let pat = arm_nodes[0];
            let has_guard = arm
                .children
                .iter()
                .filter_map(|e| e.as_token())
                .any(|t| t.text(&src) == "if");
            let (guard, body) = if has_guard && arm_nodes.len() >= 3 {
                (Some(arm_nodes[1]), arm_nodes[2])
            } else if arm_nodes.len() >= 2 {
                (None, arm_nodes[1])
            } else {
                continue;
            };
            let mut binds = Vec::new();
            if !self.match_pattern(pat, &scrutinee, &mut binds)? {
                continue;
            }
            if let Some(g) = guard {
                self.scopes.push(Vec::new());
                self.install_binds(binds.clone(), false);
                let gv = self.eval_expr(g);
                self.scopes.pop();
                let gv = gv?;
                match gv.as_bool() {
                    Some(true) => {}
                    Some(false) => continue,
                    None => {
                        return Err(Signal::error(
                            format!("match guard must be Bool, found `{}`", gv.type_name()),
                            Some(g.span),
                        ))
                    }
                }
            }
            self.scopes.push(Vec::new());
            self.install_binds(binds, false);
            let r = self.eval_expr(body);
            self.scopes.pop();
            return r;
        }
        Err(Signal::error(
            format!(
                "non-exhaustive match: no pattern matched value {}",
                show_nested(&scrutinee)
            ),
            Some(node.span),
        ))
    }

    fn eval_loop(&mut self, node: &Node, label: Option<&str>) -> EvalResult {
        match node.kind {
            NodeKind::ExprLoop => {
                let block = node
                    .child_node(NodeKind::Block)
                    .ok_or_else(|| Signal::error("malformed `loop`", Some(node.span)))?;
                loop {
                    match self.eval_block(block) {
                        Ok(_) => {}
                        Err(Signal::Break(l, v)) => {
                            if loop_label_matches(&l, label) {
                                return Ok(v.unwrap_or(Value::Unit));
                            }
                            return Err(Signal::Break(l, v));
                        }
                        Err(Signal::Continue(l)) => {
                            if loop_label_matches(&l, label) {
                                continue;
                            }
                            return Err(Signal::Continue(l));
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            NodeKind::ExprWhile => {
                let cond = node
                    .child_node(NodeKind::Condition)
                    .ok_or_else(|| Signal::error("malformed `while`", Some(node.span)))?;
                let block = node
                    .child_node(NodeKind::Block)
                    .ok_or_else(|| Signal::error("malformed `while` body", Some(node.span)))?;
                loop {
                    let Some(binds) = self.eval_condition(cond)? else {
                        return Ok(Value::Unit);
                    };
                    self.scopes.push(Vec::new());
                    self.install_binds(binds, false);
                    let r = self.eval_block(block);
                    self.scopes.pop();
                    match r {
                        Ok(_) => {}
                        Err(Signal::Break(l, v)) => {
                            if loop_label_matches(&l, label) {
                                return Ok(v.unwrap_or(Value::Unit));
                            }
                            return Err(Signal::Break(l, v));
                        }
                        Err(Signal::Continue(l)) => {
                            if loop_label_matches(&l, label) {
                                continue;
                            }
                            return Err(Signal::Continue(l));
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            NodeKind::ExprFor => {
                let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
                if nodes.len() < 3 {
                    return Err(Signal::error("malformed `for` loop", Some(node.span)));
                }
                let pat = nodes[0];
                let iterable = nodes[1];
                let block = node
                    .child_node(NodeKind::Block)
                    .ok_or_else(|| Signal::error("malformed `for` body", Some(node.span)))?;
                let iter_val = self.eval_expr(iterable)?;
                let simple = pattern_simple_name(pat, &self.source.clone());
                // Ranges and lists iterate in place: no intermediate `Vec` copy.
                match iter_val.deref_ref().clone() {
                    Value::Range(r) => {
                        let mut i = r.start;
                        loop {
                            if r.inclusive {
                                if i > r.end {
                                    break;
                                }
                            } else if i >= r.end {
                                break;
                            }
                            match self.for_step(pat, &simple, Value::Int(i), block, label)? {
                                ForStep::Next => {}
                                ForStep::Stop(v) => return Ok(v),
                            }
                            if i == i64::MAX {
                                break;
                            }
                            i += 1;
                        }
                        Ok(Value::Unit)
                    }
                    Value::List(items) => {
                        for item in items.iter() {
                            match self.for_step(pat, &simple, item.clone(), block, label)? {
                                ForStep::Next => {}
                                ForStep::Stop(v) => return Ok(v),
                            }
                        }
                        Ok(Value::Unit)
                    }
                    _ => {
                        let items = self.iterable_items(&iter_val, iterable.span)?;
                        for item in items {
                            match self.for_step(pat, &simple, item, block, label)? {
                                ForStep::Next => {}
                                ForStep::Stop(v) => return Ok(v),
                            }
                        }
                        Ok(Value::Unit)
                    }
                }
            }
            _ => Err(Signal::error(
                "expected a loop expression",
                Some(node.span),
            )),
        }
    }

    /// One iteration of a `for` loop: bind the pattern, run the body, and map
    /// `break`/`continue` to the loop. A plain identifier pattern skips pattern
    /// matching entirely (the common `for i in 0..<n` case).
    fn for_step(
        &mut self,
        pat: &Node,
        simple: &Option<Rc<str>>,
        item: Value,
        block: &Node,
        label: Option<&str>,
    ) -> Result<ForStep, Signal> {
        self.scopes.push(Vec::new());
        if let Some(name) = simple {
            if let Some(scope) = self.scopes.last_mut() {
                scope.push((name.clone(), Binding::new(item, false)));
            }
        } else {
            let mut binds = Vec::new();
            if !self.match_pattern(pat, &item, &mut binds)? {
                self.scopes.pop();
                return Err(Signal::error(
                    format!(
                        "pattern in `for` loop does not match element {}",
                        show_nested(&item)
                    ),
                    Some(pat.span),
                ));
            }
            self.install_binds(binds, false);
        }
        let r = self.eval_block_inner(block);
        self.scopes.pop();
        match r {
            Ok(_) => Ok(ForStep::Next),
            Err(Signal::Break(l, v)) => {
                if loop_label_matches(&l, label) {
                    Ok(ForStep::Stop(v.unwrap_or(Value::Unit)))
                } else {
                    Err(Signal::Break(l, v))
                }
            }
            Err(Signal::Continue(l)) => {
                if loop_label_matches(&l, label) {
                    Ok(ForStep::Next)
                } else {
                    Err(Signal::Continue(l))
                }
            }
            Err(e) => Err(e),
        }
    }

    pub(crate) fn iterable_items(&mut self, v: &Value, span: Span) -> Result<Vec<Value>, Signal> {
        match v.deref_ref() {
            Value::List(items) => Ok((**items).clone()),
            Value::Range(r) => Ok(r.to_values()),
            Value::Str(s) => Ok(s.chars().map(Value::Char).collect()),
            Value::Set(items) => Ok((**items).clone()),
            Value::Map(entries) => Ok(entries
                .iter()
                .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                .collect()),
            Value::Iter(state) => {
                let mut st = state.borrow_mut();
                Ok(st.remaining())
            }
            other => Err(Signal::error(
                format!("value of type `{}` is not iterable", other.type_name()),
                Some(span),
            )),
        }
    }

    // ------------------------------------------------------------------
    // Places
    // ------------------------------------------------------------------

    pub(crate) fn place_of(&mut self, node: &Node) -> Result<Option<Place>, Signal> {
        let src = self.source.clone();
        match node.kind {
            NodeKind::ExprPath => {
                // Fast path: a plain name, resolved without building path strings.
                if let Some(name) = plain_single_path(node, &src) {
                    return Ok(self.lookup_binding_named(name).map(|(n, b)| Place::Slot {
                        slot: b.slot,
                        mutable: b.mutable,
                        name: n,
                        span: Some(node.span),
                    }));
                }
                let Some(segs) = self.flatten_path(node) else {
                    return Ok(None);
                };
                if segs.len() != 1 {
                    return Ok(None);
                }
                let name = &segs[0];
                if let Some(b) = self.lookup_binding(name) {
                    return Ok(Some(Place::Slot {
                        slot: b.slot.clone(),
                        mutable: b.mutable,
                        name: Rc::from(name.as_str()),
                        span: Some(node.span),
                    }));
                }
                Ok(None)
            }
            NodeKind::ExprSelf => {
                if let Some(b) = self.lookup_binding("self") {
                    return Ok(Some(Place::Slot {
                        slot: b.slot.clone(),
                        mutable: b.mutable,
                        name: self.self_name.clone(),
                        span: Some(node.span),
                    }));
                }
                Ok(None)
            }
            NodeKind::ExprParen => match first_node(node) {
                Some(inner) => self.place_of(inner),
                None => Ok(None),
            },
            NodeKind::ExprUnary => {
                let op = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src).to_string())
                    .unwrap_or_default();
                if op == "*" {
                    if let Some(inner) = first_node(node) {
                        return self.place_of(inner);
                    }
                }
                Ok(None)
            }
            NodeKind::ExprField => {
                let base = first_node(node)
                    .ok_or_else(|| Signal::error("malformed field access", Some(node.span)))?;
                // A field on a local variable or `self` needs no path
                // flattening (which would allocate a `String` per segment).
                if !self.field_base_is_local(base, &src) {
                    if let Some(segs) = self.flatten_path(node) {
                        if !segs.is_empty() && segs[0] != "self" && !self.is_local_binding(&segs[0]) {
                            return Ok(None);
                        }
                    }
                }
                let Some(base_place) = self.place_of(base)? else {
                    return Ok(None);
                };
                let field = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::Ident || t.kind.is_keyword())
                    .map(|t| t.text(&src))
                    .ok_or_else(|| Signal::error("field name expected", Some(node.span)))?;
                Ok(Some(Place::Field {
                    base: Box::new(base_place),
                    field: Rc::from(field),
                    span: Some(node.span),
                }))
            }
            NodeKind::ExprTupleIndex => {
                let base = first_node(node)
                    .ok_or_else(|| Signal::error("malformed tuple index", Some(node.span)))?;
                let idx_tok = node
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::IntLit)
                    .ok_or_else(|| Signal::error("tuple index expected", Some(node.span)))?;
                let idx = parse_int_token(idx_tok.text(&src), idx_tok.span)?;
                if idx < 0 {
                    return Ok(None);
                }
                let Some(base_place) = self.place_of(base)? else {
                    return Ok(None);
                };
                Ok(Some(Place::TupleIndex {
                    base: Box::new(base_place),
                    index: idx as usize,
                    span: Some(node.span),
                }))
            }
            NodeKind::ExprIndex => {
                let nodes: Vec<&Node> = node.children.iter().filter_map(|e| e.as_node()).collect();
                if nodes.is_empty() {
                    return Ok(None);
                }
                let Some(mut place) = self.place_of(nodes[0])? else {
                    return Ok(None);
                };
                for idx_node in &nodes[1..] {
                    let cur = place.read().map_err(Signal::from)?;
                    let idx = self.eval_expr(idx_node)?;
                    if matches!(cur.deref_ref(), Value::Map(_)) {
                        place = Place::MapKey {
                            base: Box::new(place),
                            key: idx,
                            span: Some(node.span),
                        };
                    } else {
                        let i = idx.as_int().ok_or_else(|| {
                            Signal::error(
                                format!(
                                    "index must be Int, found `{}`",
                                    idx.type_name()
                                ),
                                Some(idx_node.span),
                            )
                        })?;
                        if i < 0 {
                            return Err(Signal::panic(
                                format!(
                                    "index out of bounds: the index is {}",
                                    i
                                ),
                                Some(idx_node.span),
                            ));
                        }
                        place = Place::Index {
                            base: Box::new(place),
                            index: i as usize,
                            span: Some(node.span),
                        };
                    }
                }
                Ok(Some(place))
            }
            _ => Ok(None),
        }
    }

    // ------------------------------------------------------------------
    // Operators
    // ------------------------------------------------------------------

    pub(crate) fn apply_binop(
        &self,
        op: &str,
        lhs: Value,
        rhs: Value,
        span: Span,
    ) -> EvalResult {
        match op {
            "==" => return Ok(Value::Bool(value_eq(&lhs, &rhs))),
            "!=" => return Ok(Value::Bool(!value_eq(&lhs, &rhs))),
            "<" | "<=" | ">" | ">=" => {
                let Some(ord) = value_cmp(&lhs, &rhs) else {
                    return Err(Signal::error(
                        format!(
                            "cannot compare values of type `{}` and `{}` with `{}`",
                            lhs.type_name(),
                            rhs.type_name(),
                            op
                        ),
                        Some(span),
                    ));
                };
                let res = match op {
                    "<" => ord.is_lt(),
                    "<=" => ord.is_le(),
                    ">" => ord.is_gt(),
                    _ => ord.is_ge(),
                };
                return Ok(Value::Bool(res));
            }
            _ => {}
        }
        if let Some(res) = crate::tensor::try_binop(op, &lhs, &rhs, span)? {
            return Ok(res);
        }
        match (lhs, rhs) {
            (Value::Int(a), Value::Int(b)) => self.int_binop(op, a, b, span),
            (Value::Float(a), Value::Float(b)) => self.float_binop(op, a, b, span),
            (Value::Int(a), Value::Float(b)) => self.float_binop(op, a as f64, b, span),
            (Value::Float(a), Value::Int(b)) => self.float_binop(op, a, b as f64, span),
            (Value::Bool(a), Value::Bool(b)) => match op {
                "&" => Ok(Value::Bool(a & b)),
                "|" => Ok(Value::Bool(a | b)),
                "^" => Ok(Value::Bool(a ^ b)),
                _ => Err(Signal::error(
                    format!("operator `{}` is not defined for `Bool`", op),
                    Some(span),
                )),
            },
            (Value::Str(a), Value::Str(b)) => {
                if op == "+" {
                    Err(Signal::error(
                        "operator `+` is not defined for `String`; use string interpolation or a `StringBuilder`",
                        Some(span),
                    ))
                } else {
                    let _ = (a, b);
                    Err(Signal::error(
                        format!("operator `{}` is not defined for `String`", op),
                        Some(span),
                    ))
                }
            }
            (Value::Char(a), Value::Char(b)) => match op {
                "==" => Ok(Value::Bool(a == b)),
                "<" => Ok(Value::Bool(a < b)),
                "<=" => Ok(Value::Bool(a <= b)),
                ">" => Ok(Value::Bool(a > b)),
                ">=" => Ok(Value::Bool(a >= b)),
                _ => Err(Signal::error(
                    format!("operator `{}` is not defined for `Char`", op),
                    Some(span),
                )),
            },
            (Value::List(a), Value::List(b)) if op == "==" || op == "!=" => {
                let eq = value_eq(&Value::List(a), &Value::List(b));
                Ok(Value::Bool(if op == "==" { eq } else { !eq }))
            }
            (a, b) => Err(Signal::error(
                format!(
                    "operator `{}` cannot be applied to `{}` and `{}`",
                    op,
                    a.type_name(),
                    b.type_name()
                ),
                Some(span),
            )),
        }
    }

    fn int_binop(&self, op: &str, a: i64, b: i64, span: Span) -> EvalResult {
        let overflow = |what: &str| {
            Signal::panic(
                format!("attempt to {} with overflow", what),
                Some(span),
            )
        };
        match op {
            "+" => a.checked_add(b).map(Value::Int).ok_or_else(|| overflow("add")),
            "-" => a.checked_sub(b).map(Value::Int).ok_or_else(|| overflow("subtract")),
            "*" => a.checked_mul(b).map(Value::Int).ok_or_else(|| overflow("multiply")),
            "/" => {
                if b == 0 {
                    Err(Signal::panic("attempt to divide by zero", Some(span)))
                } else {
                    a.checked_div(b)
                        .map(Value::Int)
                        .ok_or_else(|| overflow("divide"))
                }
            }
            "%" => {
                if b == 0 {
                    Err(Signal::panic(
                        "attempt to calculate the remainder with a divisor of zero",
                        Some(span),
                    ))
                } else {
                    a.checked_rem(b)
                        .map(Value::Int)
                        .ok_or_else(|| overflow("calculate the remainder"))
                }
            }
            "&" => Ok(Value::Int(a & b)),
            "|" => Ok(Value::Int(a | b)),
            "^" => Ok(Value::Int(a ^ b)),
            "<<" => {
                if !(0..64).contains(&b) {
                    return Err(Signal::panic(
                        format!("attempt to shift left with overflow (shift amount {})", b),
                        Some(span),
                    ));
                }
                Ok(Value::Int(a.wrapping_shl(b as u32)))
            }
            ">>" => {
                if !(0..64).contains(&b) {
                    return Err(Signal::panic(
                        format!("attempt to shift right with overflow (shift amount {})", b),
                        Some(span),
                    ));
                }
                Ok(Value::Int(a.wrapping_shr(b as u32)))
            }
            _ => Err(Signal::error(
                format!("operator `{}` is not defined for `Int`", op),
                Some(span),
            )),
        }
    }

    fn float_binop(&self, op: &str, a: f64, b: f64, span: Span) -> EvalResult {
        match op {
            "+" => Ok(Value::Float(a + b)),
            "-" => Ok(Value::Float(a - b)),
            "*" => Ok(Value::Float(a * b)),
            "/" => Ok(Value::Float(a / b)),
            "%" => Ok(Value::Float(a % b)),
            _ => Err(Signal::error(
                format!("operator `{}` is not defined for `Float`", op),
                Some(span),
            )),
        }
    }
}

fn loop_label_matches(signal_label: &Option<String>, loop_label: Option<&str>) -> bool {
    match signal_label {
        None => true,
        Some(l) => loop_label.map(|x| x == l).unwrap_or(false),
    }
}

/// True for the assignment operator tokens (`=`, `+=`, `<<=`, ...).
fn is_assign_op(kind: TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        kind,
        Eq | PlusEq
            | MinusEq
            | StarEq
            | SlashEq
            | PercentEq
            | AmpEq
            | PipeEq
            | CaretEq
            | ShlEq
            | ShrEq
    )
}

/// Builtin methods that mutate their receiver container in place and always
/// return the updated receiver in `MethodOut::updated_recv`. Only these may
/// have their receiver moved out of its slot for the duration of the call
/// (see `call_method`), which lets `Rc::make_mut` update the container
/// without copying it.
fn in_place_mutator(name: &str) -> bool {
    matches!(
        name,
        "push" | "append_item"
            | "pop"
            | "insert"
            | "remove"
            | "clear"
            | "sort"
            | "sort_by"
            | "reverse"
            | "extend"
            | "swap"
            | "push_str"
            | "append"
            | "push_char"
    )
}

/// True when `arg_list` holds exactly `expected` arguments and every one of
/// them is a plain positional expression: no `name: value` (no `:` token) and
/// no block argument.
fn positional_args_only(arg_list: &Node, expected: usize) -> bool {
    let mut count = 0usize;
    for el in arg_list.children.iter() {
        let Some(arg) = el.as_node() else { continue };
        if arg.kind != NodeKind::Arg {
            continue;
        }
        let mut nodes = 0usize;
        for c in arg.children.iter() {
            match c {
                Element::Token(t) if t.kind == TokenKind::Colon => return false,
                Element::Token(_) => {}
                Element::Node(_) => nodes += 1,
            }
        }
        if nodes != 1 {
            return false;
        }
        count += 1;
    }
    count == expected
}

fn unwrap_borrow(node: &Node) -> &Node {
    if node.kind == NodeKind::ExprUnary {
        if let Some(t) = first_token(node) {
            if t.kind == TokenKind::Amp {
                if let Some(inner) = first_node(node) {
                    return unwrap_borrow(inner);
                }
            }
        }
    }
    node
}

fn is_rest_field(f: &Node, src: &str) -> bool {
    f.children
        .iter()
        .filter_map(|e| e.as_token())
        .next()
        .map(|t| t.text(src) == "..")
        .unwrap_or(false)
}

pub(crate) fn is_pattern_node(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::PatWildcard
            | NodeKind::PatLiteral
            | NodeKind::PatNegInt
            | NodeKind::PatTuple
            | NodeKind::PatSlice
            | NodeKind::PatPath
            | NodeKind::PatStruct
            | NodeKind::PatBinding
            | NodeKind::PatRange
            | NodeKind::PatOr
            | NodeKind::PatRest
    )
}

pub(crate) fn parse_int_token(text: &str, span: Span) -> Result<i64, Signal> {
    // Fast path: a plain decimal literal without underscores or a prefix.
    // Up to 18 digits always fit in an `i64`, so the result is exact.
    if !text.is_empty() && text.len() <= 18 && text.bytes().all(|b| b.is_ascii_digit()) {
        let mut value: i64 = 0;
        for b in text.bytes() {
            value = value * 10 + i64::from(b - b'0');
        }
        return Ok(value);
    }
    let clean: String = text.chars().filter(|c| *c != '_').collect();
    let (radix, digits): (u32, &str) = if let Some(r) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        (16, r)
    } else if let Some(r) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        (2, r)
    } else if let Some(r) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        (8, r)
    } else {
        (10, clean.as_str())
    };
    let end = digits
        .find(|c: char| !c.is_digit(radix))
        .unwrap_or(digits.len());
    let body = &digits[..end];
    if body.is_empty() {
        return Err(Signal::error(
            format!("invalid integer literal `{}`", text),
            Some(span),
        ));
    }
    i64::from_str_radix(body, radix).map_err(|_| {
        Signal::error(
            format!("integer literal `{}` does not fit in a 64-bit signed integer", text),
            Some(span),
        )
    })
}

// Keep unused-import warnings away for helpers used only in some cfgs.
#[allow(dead_code)]
fn _keep_helpers_used(src: &str, node: &Node) -> Option<String> {
    let _ = (src, node);
    let _ = parse_fn_def;
    let _ = pattern_simple_name;
    let _ = pat_path_segs;
    let _ = type_node_name;
    let _ = string_token_value;
    let _ = is_type_node;
    let _ = first_ident_token;
    let _: Option<&EnumDef> = None;
    None
}
