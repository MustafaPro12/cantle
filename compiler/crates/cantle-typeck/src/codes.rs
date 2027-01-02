//! Diagnostic codes emitted by the Cantle type checker.
//!
//! Body and signature checks use the `T0xxx` range so they can be told apart
//! from lexer, parser (`E0xxx`), and runtime diagnostics. The two effect
//! contracts use the language-wide codes fixed by the reference manual:
//! `E0421` for `@noalloc` and `E0503` for `with grad` (section 17.2).

/// A name in value position was never declared.
pub const UNDEFINED_VAR: &str = "T0101";
/// A called function name does not resolve to a declaration or built-in.
pub const UNDEFINED_FN: &str = "T0102";
/// A type annotation names a type that does not exist.
pub const UNKNOWN_TYPE: &str = "T0103";
/// Field access on a struct that has no such field.
pub const UNKNOWN_FIELD: &str = "T0104";
/// Method call on a known type that has no such method.
pub const UNKNOWN_METHOD: &str = "T0105";
/// A pattern or constructor names a variant the enum does not have.
pub const UNKNOWN_VARIANT: &str = "T0106";

/// A call passes too few or too many arguments.
pub const ARG_COUNT: &str = "T0201";
/// An argument type is not assignable to the declared parameter type.
pub const ARG_TYPE: &str = "T0202";
/// A returned value does not match the declared return type.
pub const RETURN_TYPE: &str = "T0203";
/// Assignment target and value types disagree.
pub const ASSIGN_TYPE: &str = "T0204";
/// A `let`/`var` annotation disagrees with its initializer.
pub const BINDING_TYPE: &str = "T0205";
/// An operator is applied to operands it does not accept.
pub const BAD_OPERAND: &str = "T0206";
/// A condition expression is not a `Bool`.
pub const CONDITION_TYPE: &str = "T0207";
/// A call targets a value that is not a function.
pub const NOT_CALLABLE: &str = "T0208";
/// Indexing a value that cannot be indexed.
pub const NOT_INDEXABLE: &str = "T0209";
/// A struct literal omits a field that has no default.
pub const MISSING_FIELD: &str = "T0210";
/// A struct literal repeats a field or names one that does not exist.
pub const BAD_FIELD: &str = "T0211";
/// A struct literal gives a field a value of the wrong type.
pub const FIELD_TYPE: &str = "T0212";

/// A `match` does not cover every case.
pub const NON_EXHAUSTIVE: &str = "T0301";
/// `?` used in a function that does not return `Result` or `Option`.
pub const TRY_OUTSIDE_RESULT: &str = "T0303";
/// `break` or `continue` used outside a loop.
pub const BREAK_OUTSIDE_LOOP: &str = "T0304";
/// `return` used outside a function.
pub const RETURN_OUTSIDE_FN: &str = "T0305";
/// `?` applied to a value that is neither `Result` nor `Option`.
pub const TRY_ON_NON_RESULT: &str = "T0306";
/// The branches of an `if` or the arms of a `match` produce incompatible types.
pub const BRANCH_TYPE: &str = "T0307";

/// Two declarations share a name.
pub const DUPLICATE: &str = "T0401";
/// An effect name in a `with` clause is not a known effect.
pub const UNKNOWN_EFFECT: &str = "T0402";
/// A generic type or function is used with the wrong number of type arguments.
pub const TYPE_ARITY: &str = "T0403";
/// The left-hand side of an assignment is not a place expression.
pub const BAD_ASSIGN_TARGET: &str = "T0406";

/// An operation inside an `@noalloc` function can allocate on the heap.
pub const NOALLOC_ALLOC: &str = "E0421";
/// An operation inside a `with grad` function is not differentiable.
pub const GRAD_OP: &str = "E0503";

/// Tensor operands have statically incompatible shapes.
pub const SHAPE_MISMATCH: &str = "E0501";
