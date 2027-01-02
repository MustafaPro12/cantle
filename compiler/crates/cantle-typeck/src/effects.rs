//! Static effect contracts: `@noalloc` and `with grad`.
//!
//! Two of Cantle's distinctive claims are checked here, in the type checker,
//! rather than at run time:
//!
//! * **`@noalloc`** — the function, and everything it calls, must not perform
//!   a heap allocation. A violation is `E0421`.
//! * **`with grad`** — the function may contain only differentiable
//!   operations: no console or file I/O, no randomness, no clocks, no
//!   `unsafe`, and no call to a function that is not itself `with grad`. A
//!   violation is `E0503`.
//!
//! Both checks are *call-graph contracts*: a direct call to a user function,
//! method, or associated function is accepted only when the callee carries the
//! matching contract itself. That makes the check local to one body (no
//! fixpoint iteration) and keeps the guarantee transitive: if `a` is
//! `@noalloc` and only calls `@noalloc` functions, then nothing `a` reaches
//! allocates. The same holds for `with grad`.
//!
//! This module only holds the rules (which operations are allowed) and the
//! syntax helpers that read attributes and `with` clauses off a CST node. The
//! reporting happens in [`crate::check`], where the type of every expression
//! (and therefore the receiver of every method call) is known.

use cantle_diag::Span;
use cantle_parser::{Node, NodeKind, Tree};

use crate::syntax::*;
use crate::types::Ty;

// ---------------------------------------------------------------------------
// Reading attributes and effect clauses from the CST
// ---------------------------------------------------------------------------

/// True when `node` carries the attribute `@name` (`@noalloc`, `@gpu`, ...).
///
/// An attribute is a direct `Attribute` child of the item; its name is the
/// first identifier token directly under it, so `@noalloc` and `@noalloc()`
/// both match. Damaged trees simply yield `false`.
pub fn has_attribute(node: &Node, src: &str, name: &str) -> bool {
    nodes_of(node, NodeKind::Attribute)
        .into_iter()
        .any(|a| first_ident(a, src).as_deref() == Some(name))
}

/// True when `node` carries `@noalloc`.
pub fn has_noalloc(node: &Node, src: &str) -> bool {
    has_attribute(node, src, "noalloc")
}

/// Effect names listed in the `with` clause of `node` (`with io + grad`
/// yields `["io", "grad"]`). Empty when there is no clause.
pub fn effect_names(node: &Node, src: &str) -> Vec<String> {
    match node_of(node, NodeKind::EffectClause) {
        Some(eff) => idents(eff, src),
        None => Vec::new(),
    }
}

/// Span of the `with` clause of `node`, used to point `E0503` at it.
pub fn effect_span(node: &Node) -> Option<Span> {
    node_of(node, NodeKind::EffectClause).map(|eff| eff.span)
}

/// Effects that cannot coexist with `grad`: they read or change state outside
/// the differentiable computation, so a function claiming both is
/// contradictory.
pub const GRAD_CONFLICTING_EFFECTS: &[&str] = &[
    "io", "console", "fs", "net", "process", "env", "sys", "rand", "ffi", "native", "py",
];

/// Returns the first effect listed alongside `grad` that contradicts it.
pub fn grad_conflict(effects: &[String]) -> Option<&'static str> {
    if !effects.iter().any(|e| e == "grad") {
        return None;
    }
    for e in effects {
        if let Some(c) = GRAD_CONFLICTING_EFFECTS.iter().find(|c| *c == e) {
            return Some(c);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// `@noalloc`: allow-lists for built-ins
// ---------------------------------------------------------------------------

/// `std.math.*` functions: pure arithmetic on numbers, never allocate.
pub const MATH_FNS: &[&str] = &[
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
];

/// Built-ins allowed inside `@noalloc`: arithmetic and control-flow helpers.
///
/// `std.core.assert` is allowed because a failed assertion panics, and
/// panicking does not allocate (the process terminates); `std.test.assert_eq`
/// is *not* allowed because it formats its operands into a message.
/// `std.core.drop` is not allowed because it may run a user `Drop` method
/// whose body is not known to be allocation-free.
pub const NOALLOC_CORE_FNS: &[&str] = &[
    "std.core.panic",
    "std.core.assert",
    "std.core.todo",
    "std.core.unreachable",
    "std.test.assert",
];

/// True when the `std.*` built-in `path` is proven allocation-free.
pub fn builtin_allowed_noalloc(path: &str) -> bool {
    MATH_FNS.contains(&path) || NOALLOC_CORE_FNS.contains(&path)
}

/// Built-ins allowed inside `with grad`: pure math, control-flow helpers, and
/// the differentiable tensor / autograd operations.
pub const GRAD_CORE_FNS: &[&str] = &[
    "std.core.panic",
    "std.core.assert",
    "std.core.todo",
    "std.core.unreachable",
    "std.core.drop",
    "std.test.assert",
    "std.test.assert_eq",
];

/// `std.tensor.*` / `std.grad.*` operations that are differentiable (or pure
/// metadata / gradient bookkeeping that does not break the computation graph).
///
/// Kept in sync with `cantle-interp/src/tensor.rs` (`FNS` and `GRAD_FNS`).
pub const GRAD_TENSOR_OPS: &[&str] = &[
    // Creation from literals and shapes (deterministic).
    "zeros", "ones", "full", "arange", "from_list", "one_hot", "zeros_like", "ones_like",
    // Metadata and predicates (used in control flow).
    "shape", "ndim", "size", "numel", "is_leaf", "requires_grad", "equal", "allclose", "eq", "ne",
    "lt", "le", "gt", "ge",
    // Differentiable elementwise and shape operations.
    "clone", "neg", "abs", "exp", "log", "sqrt", "tanh", "relu", "sigmoid", "gelu", "clamp",
    "pow", "square", "add", "sub", "mul", "div", "maximum", "minimum", "matmul", "transpose",
    "swap_axes", "sum", "mean", "max", "min", "argmax", "softmax", "cross_entropy", "mse_loss",
    "reshape", "ravel", "flatten", "slice", "get", "index_select", "cat", "stack",
    // Autograd drivers and gradient bookkeeping.
    "grad", "backward", "zero_grad", "is_grad_enabled",
];

/// Tensor operations rejected inside `with grad`: randomness, conversions to
/// host data, in-place mutation of graph tensors, detaching from the graph,
/// and turning gradient recording off.
pub const GRAD_TENSOR_FORBIDDEN: &[&str] = &[
    "rand",
    "randn",
    "randint",
    "randperm",
    "manual_seed",
    "to_list",
    "to_int_list",
    "to_string",
    "item",
    "detach",
    "set",
    "set_at",
    "assign",
    "no_grad",
];

/// True when the bare operation name (`matmul`, `relu`, ...) is a
/// differentiable tensor operation.
pub fn tensor_name_allowed_grad(name: &str) -> bool {
    GRAD_TENSOR_OPS.contains(&name) && !GRAD_TENSOR_FORBIDDEN.contains(&name)
}

/// True when `path` (`std.tensor.matmul`, `std.grad.grad`) is a differentiable
/// tensor or autograd operation.
pub fn tensor_op_allowed_grad(path: &str) -> bool {
    if let Some(name) = path.strip_prefix("std.tensor.") {
        return tensor_name_allowed_grad(name);
    }
    if let Some(name) = path.strip_prefix("std.grad.") {
        // `std.grad` only exposes the autograd drivers.
        return matches!(name, "grad" | "backward" | "zero_grad" | "is_grad_enabled");
    }
    false
}

/// True when the `std.*` built-in `path` may be called inside `with grad`.
pub fn builtin_allowed_grad(path: &str) -> bool {
    MATH_FNS.contains(&path)
        || GRAD_CORE_FNS.contains(&path)
        || tensor_op_allowed_grad(path)
}

/// True when a call whose target is not statically known (a glob import or a
/// dynamic module) may still be treated as differentiable inside `with grad`.
/// `display` is the name as written (`matmul`, `tensor.matmul`,
/// `torch.matmul`); `canonical` is the derived `std.*` path
/// (`std.tensor.matmul`).
pub fn dynamic_call_allowed_grad(display: &str, canonical: &str) -> bool {
    if tensor_op_allowed_grad(canonical) {
        return true;
    }
    // A bare operation name reached through `use std.tensor.*`.
    !display.contains('.') && !display.contains("::") && tensor_name_allowed_grad(display)
}

/// A short English phrase describing what a `std.*` built-in does, used in the
/// label of `E0421` / `E0503` diagnostics.
pub fn builtin_purpose(path: &str) -> &'static str {
    let name = path.rsplit('.').next().unwrap_or(path);
    match path {
        "std.io.print" | "std.io.println" | "std.io.eprintln" => "writes to the console",
        "std.io.read_line" | "std.io.read_to_string" | "std.io.read_file" => "reads input or a file",
        "std.io.write_file" => "writes a file",
        "std.fs.read_string" | "std.fs.read_to_string" => "reads a file",
        "std.fs.write_string" => "writes a file",
        "std.fs.exists" => "queries the file system",
        "std.env.args" | "std.env.var" | "std.env.cwd" => "reads the environment",
        "std.env.exit" | "std.process.exit" => "terminates the process",
        "std.time.now_ms" | "std.time.now_ns" => "reads the clock",
        _ => match path.split('.').nth(1) {
            Some("io") | Some("fs") => "performs file or console I/O",
            Some("env") | Some("process") => "touches the process environment",
            Some("time") => "reads the clock",
            Some("net") | Some("http") => "uses the network",
            Some("sys") => "calls into the operating system",
            Some("crypto") => "runs a cryptographic primitive",
            Some("rand") => "generates random numbers",
            Some("tensor") => {
                if matches!(name, "rand" | "randn" | "randint" | "randperm" | "manual_seed") {
                    "generates random numbers"
                } else if matches!(name, "to_list" | "to_int_list" | "to_string" | "item") {
                    "copies a tensor into host data"
                } else if matches!(name, "set" | "set_at" | "assign") {
                    "mutates a tensor in place"
                } else if name == "detach" {
                    "detaches a tensor from the gradient graph"
                } else {
                    "is a tensor operation that is not differentiable"
                }
            }
            Some("grad") => "changes gradient recording",
            _ => "is not on the allocation-free allow-list",
        },
    }
}

/// Built-in constructors allowed inside `@noalloc`: value constructors that
/// build a tuple-like value on the stack, plus refcount and parsing helpers
/// that never touch the heap.
///
/// Rejected: `Box::new`, `Shared::new`, `List::new`, `List::filled`,
/// `List::from`, `Map::new`, `Set::new`, `Set::from`, `StringBuilder::new`,
/// `StringBuilder::from`, `String::new`, `String::from`, `Array::filled`
/// (the runtime builds a heap buffer for it), and `Iterator::empty`.
pub fn ctor_allowed_noalloc(path: &str) -> bool {
    matches!(
        path,
        "Option::Some"
            | "Option::None"
            | "Result::Ok"
            | "Result::Err"
            | "Some"
            | "None"
            | "Ok"
            | "Err"
            | "Char::from_code"
            | "Int::from"
            | "Float::from"
            | "Int::parse"
            | "Float::parse"
            | "Shared::downgrade"
            | "Weak::upgrade"
    )
}

/// Help text for a built-in constructor that `@noalloc` rejects.
pub fn ctor_noalloc_help(path: &str) -> &'static str {
    match path {
        "Box::new" => "store the value inline, in a fixed `Array<T, N>`, or remove `@noalloc`",
        "Shared::new" => "shared ownership allocates a control block; use a borrow or remove `@noalloc`",
        "String::new" | "String::from" | "StringBuilder::new" | "StringBuilder::from" => {
            "strings live on the heap; pass a `StringView` borrow or remove `@noalloc`"
        }
        "Array::filled" => "use the fixed-size array literal `[value; n]` or remove `@noalloc`",
        _ => "use a fixed-size `Array<T, N>`, pass the value by borrow, or remove `@noalloc`",
    }
}

// ---------------------------------------------------------------------------
// `@noalloc`: allow-lists for built-in methods
// ---------------------------------------------------------------------------

/// Methods from the generic table (`GENERIC_METHODS`) that allocate for any
/// receiver: formatting into a new `String` and cloning a value that may own
/// heap storage.
fn generic_method_allocates(name: &str) -> bool {
    matches!(name, "to_string" | "to_str" | "str" | "clone")
}

/// True when the built-in method `name` on a receiver of type `recv` is proven
/// not to allocate. Only called for methods that resolved to a built-in table
/// entry, so a `false` result means "this method allocates".
pub fn method_allowed_noalloc(recv: &Ty, name: &str) -> bool {
    match recv {
        // Dereferencing a `Box`/`Shared` or reading its refcounts is free; any
        // other method is looked up on the inner type.
        Ty::Boxed(inner) | Ty::Shared(inner) => {
            if generic_method_allocates(name) {
                return false;
            }
            matches!(
                name,
                "strong_count" | "ref_count" | "get" | "deref" | "unwrap" | "downgrade"
            ) || method_allowed_noalloc(inner, name)
        }
        Ty::Weak(_) => !generic_method_allocates(name),
        // String views and strings: scans, comparisons and parses are fine;
        // anything that returns a new `String` or a `List` builds on the heap.
        Ty::Str | Ty::StrView => matches!(
            name,
            "len" | "byte_len"
                | "char_count"
                | "is_empty"
                | "is_ascii"
                | "contains"
                | "starts_with"
                | "ends_with"
                | "find"
                | "rfind"
                | "char_at"
                | "to_view"
                | "parse_int"
                | "parse_float"
                | "is_alphabetic"
                | "is_alpha"
                | "is_numeric"
                | "is_digit"
                | "is_alphanumeric"
                | "is_alnum"
                | "is_whitespace"
                | "is_uppercase"
                | "is_lowercase"
        ),
        // Characters and numbers: every table method, except the generic
        // conversions that format into a new `String`.
        Ty::Char => !matches!(name, "to_string" | "to_str" | "str"),
        Ty::Int | Ty::IntLit | Ty::IntN(..) | Ty::Float | Ty::FloatLit | Ty::Float32 => {
            !matches!(name, "to_string" | "to_str" | "str")
        }
        // Lists and fixed arrays: reads, in-place updates and borrow iterators.
        Ty::List(_) | Ty::Array(..) => matches!(
            name,
            "len" | "is_empty"
                | "first"
                | "last"
                | "get"
                | "pop"
                | "remove"
                | "clear"
                | "contains"
                | "index_of"
                | "iter"
                | "into_iter"
                | "iter_mut"
                | "enumerate"
                | "zip"
                | "sum"
                | "count"
                | "min"
                | "max"
                | "swap"
                | "reverse"
                | "any"
                | "all"
                | "find"
                | "fold"
                | "reduce"
        ),
        Ty::Map(..) => matches!(
            name,
            "len" | "is_empty" | "get" | "remove" | "clear" | "contains_key" | "has_key"
                | "contains" | "iter"
        ),
        Ty::Set(_) => matches!(
            name,
            "len" | "is_empty" | "contains" | "remove" | "clear" | "iter"
        ),
        Ty::Range(_) => matches!(
            name,
            "start" | "end" | "contains" | "len" | "is_empty" | "iter" | "rev"
        ),
        // Lazy iterator adapters never allocate; collecting into a `List` does.
        Ty::Iter(_) => matches!(
            name,
            "next" | "map"
                | "filter"
                | "enumerate"
                | "zip"
                | "chain"
                | "take"
                | "skip"
                | "rev"
                | "sum"
                | "fold"
                | "reduce"
                | "count"
                | "any"
                | "all"
                | "find"
                | "position"
                | "for_each"
                | "min"
                | "max"
                | "last"
                | "nth"
        ),
        Ty::StrBuilder => matches!(name, "len" | "is_empty" | "clear"),
        Ty::Tuple(_) => matches!(name, "len" | "get" | "first" | "last" | "iter"),
        Ty::Enum(en, _) if en == "Option" => {
            !generic_method_allocates(name) && name != "to_list"
        }
        Ty::Enum(en, _) if en == "Result" => {
            !generic_method_allocates(name) && name != "context"
        }
        // Any other known receiver only gets the value-level generic methods
        // that cannot allocate (`clone` copies and `to_string` formats, so both
        // are rejected).
        _ => matches!(
            name,
            "copy" | "is_equal" | "equals" | "eq" | "compare" | "cmp" | "hash"
        ),
    }
}

/// True when the built-in method `name` on a known receiver type may be called
/// inside `with grad`. Built-in methods on known types are pure value
/// operations (no I/O, no randomness); the only exception is conversion of a
/// value to host text, which detaches it from the computation.
pub fn method_allowed_grad(_recv: &Ty, name: &str) -> bool {
    !matches!(name, "to_string" | "to_str" | "str")
}

// ---------------------------------------------------------------------------
// Summary
// ---------------------------------------------------------------------------

/// Names of the functions that declare an effect contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectSummary {
    /// Free functions and methods marked `@noalloc`.
    pub noalloc: Vec<String>,
    /// Free functions and methods whose `with` clause lists `grad`.
    pub grad: Vec<String>,
}

/// Collects the effect contracts declared in a parsed module. Used by tools
/// that want a quick overview without running the whole checker.
pub fn summarize(tree: &Tree, src: &str) -> EffectSummary {
    let mut out = EffectSummary::default();
    collect_summary(&tree.root, src, &mut out);
    out
}

fn collect_summary(node: &Node, src: &str, out: &mut EffectSummary) {
    for child in child_nodes(node) {
        match child.kind {
            NodeKind::FnItem => {
                if let Some(name) = first_ident(child, src) {
                    if has_noalloc(child, src) {
                        out.noalloc.push(name.clone());
                    }
                    if effect_names(child, src).iter().any(|e| e == "grad") {
                        out.grad.push(name);
                    }
                }
                collect_summary(child, src, out);
            }
            NodeKind::Program
            | NodeKind::ModItem
            | NodeKind::ImplItem
            | NodeKind::ExternBlock
            | NodeKind::Block
            | NodeKind::TestItem
            | NodeKind::BenchItem => collect_summary(child, src, out),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantle_parser::parse;

    fn attr_names(src: &str) -> (bool, Vec<String>) {
        let parsed = parse(src, "<test>");
        let mut noalloc = false;
        let mut effs = Vec::new();
        fn walk(n: &Node, s: &str, noalloc: &mut bool, effs: &mut Vec<String>) {
            if n.kind == NodeKind::FnItem {
                *noalloc |= has_noalloc(n, s);
                effs.extend(effect_names(n, s));
            }
            for c in child_nodes(n) {
                walk(c, s, noalloc, effs);
            }
        }
        walk(&parsed.tree.root, src, &mut noalloc, &mut effs);
        (noalloc, effs)
    }

    #[test]
    fn reads_attributes_and_effect_clauses() {
        let (noalloc, effs) = attr_names("@noalloc\nfn f() -> Int with io + grad {\n    1\n}\n");
        assert!(noalloc);
        assert_eq!(effs, vec!["io".to_string(), "grad".to_string()]);
        let (noalloc, effs) = attr_names("fn g() -> Int {\n    1\n}\n");
        assert!(!noalloc);
        assert!(effs.is_empty());
    }

    #[test]
    fn grad_conflicts_are_detected() {
        let effs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(grad_conflict(&effs(&["grad"])), None);
        assert_eq!(grad_conflict(&effs(&["grad", "io"])), Some("io"));
        assert_eq!(grad_conflict(&effs(&["io"])), None);
        assert_eq!(grad_conflict(&effs(&["grad", "rand"])), Some("rand"));
    }

    #[test]
    fn noalloc_builtin_allow_list() {
        assert!(builtin_allowed_noalloc("std.math.sqrt"));
        assert!(builtin_allowed_noalloc("std.core.assert"));
        assert!(!builtin_allowed_noalloc("std.io.print"));
        assert!(!builtin_allowed_noalloc("std.time.now_ms"));
        assert!(!builtin_allowed_noalloc("std.core.drop"));
        assert!(!builtin_allowed_noalloc("std.test.assert_eq"));
    }

    #[test]
    fn grad_builtin_allow_list() {
        assert!(builtin_allowed_grad("std.math.exp"));
        assert!(builtin_allowed_grad("std.tensor.matmul"));
        assert!(builtin_allowed_grad("std.grad.grad"));
        assert!(!builtin_allowed_grad("std.io.print"));
        assert!(!builtin_allowed_grad("std.tensor.rand"));
        assert!(!builtin_allowed_grad("std.tensor.to_string"));
        assert!(!builtin_allowed_grad("std.time.now_ns"));
        assert!(!builtin_allowed_grad("std.grad.no_grad"));
    }

    #[test]
    fn noalloc_ctor_allow_list() {
        assert!(ctor_allowed_noalloc("Option::Some"));
        assert!(!ctor_allowed_noalloc("Box::new"));
        assert!(!ctor_allowed_noalloc("Shared::new"));
        assert!(!ctor_allowed_noalloc("List::new"));
        assert!(!ctor_allowed_noalloc("String::from"));
        assert!(!ctor_allowed_noalloc("Array::filled"));
    }

    #[test]
    fn noalloc_method_allow_list() {
        let list_int = Ty::list(Ty::Int);
        assert!(method_allowed_noalloc(&list_int, "len"));
        assert!(method_allowed_noalloc(&list_int, "get"));
        assert!(method_allowed_noalloc(&list_int, "iter"));
        assert!(!method_allowed_noalloc(&list_int, "push"));
        assert!(!method_allowed_noalloc(&list_int, "append"));
        assert!(!method_allowed_noalloc(&list_int, "join"));
        assert!(!method_allowed_noalloc(&Ty::Str, "trim"));
        assert!(!method_allowed_noalloc(&Ty::Str, "to_upper"));
        assert!(method_allowed_noalloc(&Ty::Str, "len"));
        assert!(method_allowed_noalloc(&Ty::Float, "sqrt"));
        assert!(!method_allowed_noalloc(&Ty::Char, "to_string"));
        assert!(method_allowed_noalloc(&Ty::StrBuilder, "len"));
        assert!(!method_allowed_noalloc(&Ty::StrBuilder, "push"));
        assert!(!method_allowed_noalloc(&Ty::Int, "to_string"));
        assert!(method_allowed_noalloc(&Ty::Int, "to_float"));
        assert!(method_allowed_noalloc(&Ty::Map(Box::new(Ty::Str), Box::new(Ty::Int)), "get"));
        assert!(!method_allowed_noalloc(&Ty::Map(Box::new(Ty::Str), Box::new(Ty::Int)), "keys"));
    }

    #[test]
    fn summary_lists_declared_contracts() {
        let src = "@noalloc\nfn a() -> Int {\n    1\n}\nfn b() -> Int with grad {\n    2\n}\nstruct P {\n    x: Int\n}\nimpl P {\n    @noalloc\n    fn get(self) -> Int {\n        self.x\n    }\n}\n";
        let parsed = parse(src, "<test>");
        let s = summarize(&parsed.tree, src);
        assert_eq!(s.noalloc, vec!["a".to_string(), "get".to_string()]);
        assert_eq!(s.grad, vec!["b".to_string()]);
    }
}
