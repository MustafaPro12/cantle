//! Runtime errors, panics and control-flow signals of the interpreter.
//!
//! The interpreter is a dynamic prototype: static type checking and borrow
//! checking are out of scope, but every runtime failure carries an English
//! message and, when available, a source span so the CLI can point at the
//! offending line and column.

use cantle_diag::Span;

use crate::value::Value;

/// Classification of a runtime failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// Ordinary runtime error (exit code 1): undefined name, type mismatch,
    /// immutable assignment, non-exhaustive match, ...
    Error,
    /// A language panic (exit code 70): `panic(...)`, `assert`, `unwrap` on
    /// `None`, division by zero, index out of bounds, integer overflow, ...
    Panic,
    /// A failed `expect` statement (tests report it as a failure).
    Expect,
    /// A construct that is parsed but not implemented by the interpreter yet.
    /// The payload is the diagnostic code (`E05xx`).
    Unsupported(&'static str),
}

/// A runtime diagnostic with an English message and an optional source span.
#[derive(Clone, Debug)]
pub struct RtError {
    pub kind: ErrorKind,
    pub message: String,
    pub span: Option<Span>,
    /// Id of the module whose source `span` refers to. `None` means the
    /// module that was running when the error reached the top level.
    pub module: Option<usize>,
}

impl RtError {
    pub fn error(message: impl Into<String>, span: Option<Span>) -> RtError {
        RtError {
            kind: ErrorKind::Error,
            message: message.into(),
            span,
            module: None,
        }
    }

    pub fn panic(message: impl Into<String>, span: Option<Span>) -> RtError {
        RtError {
            kind: ErrorKind::Panic,
            message: message.into(),
            span,
            module: None,
        }
    }

    pub fn expect(message: impl Into<String>, span: Option<Span>) -> RtError {
        RtError {
            kind: ErrorKind::Expect,
            message: message.into(),
            span,
            module: None,
        }
    }

    /// Builds a "not supported in the interpreter yet" diagnostic with an
    /// `E05xx` code.
    pub fn unsupported(code: &'static str, what: impl AsRef<str>, span: Option<Span>) -> RtError {
        RtError {
            kind: ErrorKind::Unsupported(code),
            message: format!(
                "not supported in the interpreter yet: {}",
                what.as_ref()
            ),
            span,
            module: None,
        }
    }

    /// Process exit code for this failure: 70 for panics, 1 otherwise.
    pub fn exit_code(&self) -> u8 {
        match self.kind {
            ErrorKind::Panic => 70,
            _ => 1,
        }
    }

    /// Short kind label used in rendered diagnostics.
    pub fn label(&self) -> &'static str {
        match self.kind {
            ErrorKind::Error => "error",
            ErrorKind::Panic => "panic",
            ErrorKind::Expect => "error",
            ErrorKind::Unsupported(_) => "error",
        }
    }

    /// Records the module a span belongs to, unless it is already known.
    pub fn tag_module(&mut self, module: usize) {
        if self.span.is_some() && self.module.is_none() {
            self.module = Some(module);
        }
    }

    /// Optional `[Exxxx]` code shown after the label.
    pub fn code(&self) -> Option<&'static str> {
        match self.kind {
            ErrorKind::Unsupported(c) => Some(c),
            _ => None,
        }
    }
}

/// Internal control flow: evaluation returns `Err(Signal)` for non-local
/// transfers as well as errors.
#[derive(Clone, Debug)]
pub enum Signal {
    Return(Value),
    Break(Option<String>, Option<Value>),
    Continue(Option<String>),
    /// `std.process.exit(code)` unwinds to the CLI.
    Exit(i32),
    /// A runtime error. The payload is boxed so `Signal` (and therefore every
    /// `EvalResult` returned by the evaluator) stays pointer-sized instead of
    /// carrying a whole `RtError` on every call.
    Throw(Box<RtError>),
}

impl From<RtError> for Signal {
    fn from(err: RtError) -> Signal {
        Signal::Throw(Box::new(err))
    }
}

impl Signal {
    pub fn throw(err: RtError) -> Signal {
        Signal::Throw(Box::new(err))
    }

    pub fn error(message: impl Into<String>, span: Option<Span>) -> Signal {
        Signal::Throw(Box::new(RtError::error(message, span)))
    }

    pub fn panic(message: impl Into<String>, span: Option<Span>) -> Signal {
        Signal::Throw(Box::new(RtError::panic(message, span)))
    }

    pub fn unsupported(code: &'static str, what: impl AsRef<str>, span: Option<Span>) -> Signal {
        Signal::Throw(Box::new(RtError::unsupported(code, what, span)))
    }

    /// Extracts the error from a thrown signal; control-flow signals are
    /// turned into an "internal control flow escaped" error.
    pub fn into_runtime_error(self) -> RtError {
        match self {
            Signal::Throw(e) => *e,
            Signal::Exit(c) => RtError::error(format!("process exited with code {}", c), None),
            Signal::Return(_) => {
                RtError::error("`return` escaped the enclosing function", None)
            }
            Signal::Break(_, _) => RtError::error("`break` used outside of a loop", None),
            Signal::Continue(_) => RtError::error("`continue` used outside of a loop", None),
        }
    }
}

/// Result alias used throughout expression evaluation.
pub type EvalResult = Result<Value, Signal>;

/// Error type returned by the public entry points (`run`, `eval`, tests).
#[derive(Clone, Debug)]
pub enum RunError {
    /// A runtime error or panic with diagnostic information.
    Runtime(RtError),
    /// The program called `std.process.exit(code)`.
    Exit(i32),
}

impl RunError {
    pub fn from_signal(sig: Signal) -> RunError {
        match sig {
            Signal::Exit(code) => RunError::Exit(code),
            other => RunError::Runtime(other.into_runtime_error()),
        }
    }
}
