//! Built-in names known to the type checker: primitive type names, the
//! prelude, `std.*` functions, constructors of the built-in generic types,
//! and the effect names accepted in `with` clauses.
//!
//! The tables mirror the runtime behaviour of `cantle-interp`; they only
//! carry what the checker needs (parameter types and result types).

use crate::types::{ty_from_str, Ty};

/// Effect names accepted in a `with` clause.
pub const KNOWN_EFFECTS: &[&str] = &[
    "io", "async", "grad", "py", "alloc", "panic", "net", "fs", "time", "sys", "rand", "gpu",
    "blocking", "env", "process", "console", "tensor", "ffi", "native", "send", "sync", "await",
];

pub fn is_known_effect(name: &str) -> bool {
    KNOWN_EFFECTS.contains(&name)
}

/// Resolves a non-generic built-in type name.
pub fn builtin_type(name: &str) -> Option<Ty> {
    Some(match name {
        "Bool" => Ty::Bool,
        "Int" | "Int64" | "i64" => Ty::Int,
        "Int8" | "i8" => Ty::IntN(8, true),
        "Int16" | "i16" => Ty::IntN(16, true),
        "Int32" | "i32" => Ty::IntN(32, true),
        "UInt" | "UInt64" | "u64" => Ty::IntN(64, false),
        "UInt8" | "u8" => Ty::IntN(8, false),
        "UInt16" | "u16" => Ty::IntN(16, false),
        "UInt32" | "u32" => Ty::IntN(32, false),
        "Float" | "Float64" | "f64" => Ty::Float,
        "Float32" | "f32" => Ty::Float32,
        "Char" => Ty::Char,
        "String" | "Str" => Ty::Str,
        "StringView" => Ty::StrView,
        "StringBuilder" => Ty::StrBuilder,
        "Unit" | "Void" => Ty::Unit,
        "Never" => Ty::Never,
        "Any" | "any" => Ty::Dyn,
        _ => return None,
    })
}

/// Generic built-in type constructors: name -> (minimum args, maximum args).
pub fn builtin_generic_arity(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        "List" | "Set" | "Option" | "Box" | "Shared" | "Weak" | "Iterator" | "Range"
        | "RangeInclusive" => (1, 1),
        "Map" => (2, 2),
        "Result" => (2, 2),
        "Array" => (1, 2),
        _ => return None,
    })
}

/// Builds a generic built-in type from resolved arguments. Missing arguments
/// become `Dyn` (lenient); extra arguments are ignored here (the caller
/// reports the arity error).
pub fn builtin_generic_type(name: &str, args: &[Ty]) -> Option<Ty> {
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Ty::Dyn);
    Some(match name {
        "List" => Ty::list(arg(0)),
        "Set" => Ty::Set(Box::new(arg(0))),
        "Option" => Ty::option(arg(0)),
        "Box" => Ty::Boxed(Box::new(arg(0))),
        "Shared" => Ty::Shared(Box::new(arg(0))),
        "Weak" => Ty::Weak(Box::new(arg(0))),
        "Iterator" => Ty::iter(arg(0)),
        "Range" | "RangeInclusive" => Ty::range(arg(0)),
        "Map" => Ty::Map(Box::new(arg(0)), Box::new(arg(1))),
        "Result" => Ty::result(arg(0), arg(1)),
        "Array" => Ty::Array(Box::new(arg(0)), None),
        _ => return None,
    })
}

/// Names available without an import.
pub fn prelude_builtin(name: &str) -> Option<&'static str> {
    Some(match name {
        "panic" => "std.core.panic",
        "assert" => "std.core.assert",
        "todo" => "std.core.todo",
        "unreachable" => "std.core.unreachable",
        "drop" => "std.core.drop",
        "print" => "std.io.print",
        "println" => "std.io.println",
        "eprintln" => "std.io.eprintln",
        _ => return None,
    })
}

/// A built-in function signature. `params` uses the compact type syntax from
/// [`ty_from_str`], plus two special names: `"Any"` (anything, unchecked) and
/// `"Num"` (any numeric type; the result is the argument type when `ret` is
/// `"Num"`).
pub struct BuiltinFn {
    pub path: &'static str,
    pub params: &'static [&'static str],
    pub ret: &'static str,
    pub min: usize,
    pub max: usize,
}

const fn f(
    path: &'static str,
    params: &'static [&'static str],
    ret: &'static str,
    min: usize,
    max: usize,
) -> BuiltinFn {
    BuiltinFn {
        path,
        params,
        ret,
        min,
        max,
    }
}

const UNBOUNDED: usize = usize::MAX;

/// Built-in functions with checked signatures. `std.*` names not listed here
/// (crypto, net, http, sys, cell, extended fs/io) are accepted as dynamic.
pub static BUILTIN_FNS: &[BuiltinFn] = &[
    f("std.io.print", &["Any"], "()", 0, UNBOUNDED),
    f("std.io.println", &["Any"], "()", 0, UNBOUNDED),
    f("std.io.eprintln", &["Any"], "()", 0, UNBOUNDED),
    f("std.io.read_line", &[], "String", 0, 0),
    f("std.io.read_to_string", &[], "Result<String, String>", 0, 0),
    f("std.io.read_file", &["String"], "Result<String, String>", 1, 1),
    f("std.io.write_file", &["String", "String"], "Result<(), String>", 2, 2),
    f("std.fs.read_string", &["String"], "Result<String, String>", 1, 1),
    f("std.fs.read_to_string", &[], "Result<String, String>", 0, 0),
    f("std.fs.write_string", &["String", "String"], "Result<(), String>", 2, 2),
    f("std.fs.exists", &["String"], "Bool", 1, 1),
    f("std.env.args", &[], "List<String>", 0, 0),
    f("std.env.var", &["String"], "Option<String>", 1, 1),
    f("std.env.cwd", &[], "Result<String, String>", 0, 0),
    f("std.env.exit", &["Int"], "Never", 1, 1),
    f("std.process.exit", &["Int"], "Never", 1, 1),
    f("std.math.sqrt", &["Num"], "Float", 1, 1),
    f("std.math.abs", &["Num"], "Num", 1, 1),
    f("std.math.min", &["Num", "Num"], "Num", 2, 2),
    f("std.math.max", &["Num", "Num"], "Num", 2, 2),
    f("std.math.pow", &["Num", "Num"], "Float", 2, 2),
    f("std.math.sin", &["Num"], "Float", 1, 1),
    f("std.math.cos", &["Num"], "Float", 1, 1),
    f("std.math.tan", &["Num"], "Float", 1, 1),
    f("std.math.asin", &["Num"], "Float", 1, 1),
    f("std.math.acos", &["Num"], "Float", 1, 1),
    f("std.math.atan", &["Num"], "Float", 1, 1),
    f("std.math.atan2", &["Num", "Num"], "Float", 2, 2),
    f("std.math.floor", &["Num"], "Float", 1, 1),
    f("std.math.ceil", &["Num"], "Float", 1, 1),
    f("std.math.round", &["Num"], "Float", 1, 1),
    f("std.math.trunc", &["Num"], "Float", 1, 1),
    f("std.math.ln", &["Num"], "Float", 1, 1),
    f("std.math.log10", &["Num"], "Float", 1, 1),
    f("std.math.log2", &["Num"], "Float", 1, 1),
    f("std.math.exp", &["Num"], "Float", 1, 1),
    f("std.math.clamp", &["Num", "Num", "Num"], "Num", 3, 3),
    f("std.time.now_ms", &[], "Int", 0, 0),
    f("std.time.now_ns", &[], "Int", 0, 0),
    f("std.core.panic", &["Any"], "Never", 1, 1),
    f("std.core.assert", &["Bool", "Any"], "()", 1, 2),
    f("std.core.todo", &["Any"], "Never", 0, 1),
    f("std.core.unreachable", &[], "Never", 0, 0),
    f("std.core.drop", &["Any"], "()", 1, 1),
    f("std.test.assert", &["Bool", "Any"], "()", 1, 2),
    f("std.test.assert_eq", &["Any", "Any", "Any"], "()", 2, 3),
    f("std.py.eval", &["String"], "Any", 1, 1),
    f("std.py.exec", &["String"], "()", 1, 1),
    f("std.py.import", &["String"], "()", 1, 1),
    f("std.py.call", &["String", "Any"], "Any", 2, 2),
    f("std.py.close", &[], "()", 0, 0),
];

/// Looks up a built-in function by its dotted path (`std.math.sqrt`).
pub fn builtin_fn(path: &str) -> Option<&'static BuiltinFn> {
    BUILTIN_FNS.iter().find(|b| b.path == path)
}

/// Built-in associated functions and constructors (`List::new`, `Some`,
/// `Option::Some`, ...). `params` and `ret` use the same compact syntax as
/// [`BuiltinFn`]; `ret` may also be `"ListOfArg"`, `"SetOfArg"`, `"BoxOfArg"`,
/// `"SharedOfArg"`, `"ArrayOfArg"`, `"OptionOfArg"`, `"OkOfArg"`,
/// `"ErrOfArg"`, `"WeakOfArg"`, `"ListElem"`, `"SetElem"` for constructors
/// whose result depends on the argument type.
pub struct BuiltinCtor {
    pub path: &'static str,
    pub params: &'static [&'static str],
    pub ret: &'static str,
    pub min: usize,
    pub max: usize,
}

const fn c(
    path: &'static str,
    params: &'static [&'static str],
    ret: &'static str,
    min: usize,
    max: usize,
) -> BuiltinCtor {
    BuiltinCtor {
        path,
        params,
        ret,
        min,
        max,
    }
}

pub static BUILTIN_CTORS: &[BuiltinCtor] = &[
    c("List::new", &[], "List<Any>", 0, 0),
    c("List::filled", &["Any", "Int"], "ListOfArg", 2, 2),
    c("List::from", &["Any"], "ListElem", 1, 1),
    c("Map::new", &[], "Map<Any, Any>", 0, 0),
    c("Set::new", &[], "Set<Any>", 0, 0),
    c("Set::from", &["Any"], "SetElem", 1, 1),
    c("StringBuilder::new", &[], "StringBuilder", 0, 0),
    c("StringBuilder::from", &["String"], "StringBuilder", 1, 1),
    c("String::new", &[], "String", 0, 0),
    c("String::from", &["Any"], "String", 1, 1),
    c("Box::new", &["Any"], "BoxOfArg", 1, 1),
    c("Shared::new", &["Any"], "SharedOfArg", 1, 1),
    c("Shared::downgrade", &["Any"], "WeakOfArg", 1, 1),
    c("Weak::upgrade", &["Any"], "OptionOfArg", 1, 1),
    c("Array::filled", &["Any", "Int"], "ArrayOfArg", 2, 2),
    c("Option::Some", &["Any"], "OptionOfArg", 1, 1),
    c("Option::None", &[], "Option<Any>", 0, 0),
    c("Result::Ok", &["Any"], "OkOfArg", 1, 1),
    c("Result::Err", &["Any"], "ErrOfArg", 1, 1),
    c("Char::from_code", &["Int"], "Char", 1, 1),
    c("Int::from", &["Any"], "Int", 1, 1),
    c("Float::from", &["Any"], "Float", 1, 1),
    c("Int::parse", &["String"], "Option<Int>", 1, 1),
    c("Float::parse", &["String"], "Option<Float>", 1, 1),
    c("Iterator::empty", &[], "Iterator<Any>", 0, 0),
    // Prelude enum shorthands (also usable as plain calls).
    c("Some", &["Any"], "OptionOfArg", 1, 1),
    c("None", &[], "Option<Any>", 0, 0),
    c("Ok", &["Any"], "OkOfArg", 1, 1),
    c("Err", &["Any"], "ErrOfArg", 1, 1),
];

pub fn builtin_ctor(path: &str) -> Option<&'static BuiltinCtor> {
    BUILTIN_CTORS.iter().find(|b| b.path == path)
}

/// Built-in associated constants (`Int::MAX`, `Float::INFINITY`, ...).
pub fn builtin_assoc_const(path: &str) -> Option<Ty> {
    Some(match path {
        "Int::MAX" | "Int::MIN" => Ty::Int,
        "Float::INFINITY" | "Float::NAN" | "Float::EPSILON" | "Float::MAX" | "Float::MIN" => {
            Ty::Float
        }
        "std.math.PI" | "std.math.TAU" | "std.math.E" | "std.math.INF" | "std.math.INFINITY"
        | "std.math.NAN" => Ty::Float,
        "std.math.MAX_INT" | "std.math.MIN_INT" => Ty::Int,
        _ => return None,
    })
}

/// Resolves the result of a constructor whose type depends on an argument
/// type (see [`BUILTIN_CTORS`]).
pub fn ctor_result(ret: &str, arg_tys: &[Ty]) -> Ty {
    let first = arg_tys.first().cloned().unwrap_or(Ty::Dyn);
    match ret {
        "ListOfArg" => Ty::list(first),
        "BoxOfArg" => Ty::Boxed(Box::new(first)),
        "SharedOfArg" => Ty::Shared(Box::new(first)),
        "ArrayOfArg" => Ty::Array(Box::new(first), None),
        "OptionOfArg" => Ty::option(first),
        "OkOfArg" => Ty::result(first, Ty::Dyn),
        "ErrOfArg" => Ty::result(Ty::Dyn, first),
        "ListElem" => Ty::list(first.iter_elem().unwrap_or(Ty::Dyn)),
        "SetElem" => Ty::Set(Box::new(first.iter_elem().unwrap_or(Ty::Dyn))),
        "WeakOfArg" => match first {
            Ty::Shared(inner) => Ty::Weak(inner),
            _ => Ty::Weak(Box::new(Ty::Dyn)),
        },
        other => ty_from_str(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelude_names_resolve() {
        assert_eq!(prelude_builtin("println"), Some("std.io.println"));
        assert!(builtin_fn(prelude_builtin("panic").unwrap()).is_some());
        assert!(prelude_builtin("nope").is_none());
    }

    #[test]
    fn every_builtin_fn_parses() {
        for b in BUILTIN_FNS {
            for p in b.params {
                assert!(
                    *p == "Any" || *p == "Num" || ty_from_str(p) != Ty::Dyn,
                    "unparsed param `{}` of {}",
                    p,
                    b.path
                );
            }
            let ret = b.ret;
            // `Num` and `Any` are the two unchecked result names: `Any` is a
            // dynamic value the checker does not inspect.
            if ret != "Num" && ret != "Any" {
                assert!(ty_from_str(ret) != Ty::Dyn, "unparsed return `{}`", b.path);
            }
        }
    }

    #[test]
    fn constructor_results() {
        assert_eq!(
            ctor_result("OptionOfArg", &[Ty::IntLit]),
            Ty::option(Ty::IntLit)
        );
        assert_eq!(
            ctor_result("ListElem", &[Ty::list(Ty::Str)]),
            Ty::list(Ty::Str)
        );
        assert_eq!(
            ctor_result("WeakOfArg", &[Ty::Shared(Box::new(Ty::Int))]),
            Ty::Weak(Box::new(Ty::Int))
        );
    }

    #[test]
    fn generic_type_names() {
        assert_eq!(builtin_generic_arity("Map"), Some((2, 2)));
        assert_eq!(builtin_generic_arity("List"), Some((1, 1)));
        assert_eq!(builtin_type("Int8"), Some(Ty::IntN(8, true)));
        assert_eq!(builtin_type("UInt64"), Some(Ty::IntN(64, false)));
        assert!(builtin_type("NotAType").is_none());
    }
}
