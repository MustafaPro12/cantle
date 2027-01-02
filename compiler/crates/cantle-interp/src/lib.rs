//! Cantle interpreter: a tree-walking evaluator for the Cantle 0.1 CST.
//!
//! This crate executes programs produced by `cantle-parser` without any
//! compiler backend. It is a dynamic prototype: values are owned and GC-free,
//! collections use copy-on-write `Rc`, and `Shared`/`Weak` use `Rc` explicitly.
//!
//! Entry points:
//! - [`Interpreter::run_main`] runs a program's `main` function.
//! - [`Interpreter::eval_fragment`] evaluates a statement fragment (`cantle eval`).
//! - [`Interpreter::run_tests`] runs every `test "name" { ... }` block.

pub mod builtins;
pub mod cell;
pub mod crypto;
pub mod error;
pub mod format;
pub mod grad;
pub mod http;
pub mod interp;
pub mod methods;
pub mod modules;
pub mod native;
pub mod net;
pub mod pattern;
pub mod program;
pub mod python;
pub mod sys;
pub mod tensor;
pub mod ui;
pub mod value;
pub mod web;

pub use error::{ErrorKind, RtError, RunError, Signal};
pub use format::{format_with_spec, parse_spec, FormatSpec};
pub use interp::{ArgSpec, Interpreter, MethodOut, Place, TestOutcome};
pub use modules::{
    mask_uses, Imported, LoadFailure, Loaded, ModuleEnv, ModuleError, ModuleHost, ModuleState,
};
pub use program::{Program, TestBlock};
pub use value::{
    format_float, show, show_nested, value_cmp, value_eq, Binding, ClosureVal, EnumPayload,
    EnumVal, FnDef, FnVal, IterState, ParamDef, ParamMode, RangeVal, StructVal, Value,
};
