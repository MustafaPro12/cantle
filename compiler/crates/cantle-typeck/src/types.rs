//! Type representation for the Cantle gradual type checker.
//!
//! The checker is *gradual*: [`Ty::Dyn`] is a top type that unifies with
//! everything and suppresses cascading diagnostics. Annotations that are
//! present are enforced; unannotated bindings get the type inferred from
//! their initializer when that is obvious (literals, constructors, calls to
//! annotated functions, known built-ins) and `Dyn` otherwise.

use std::fmt;

/// A static Cantle type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    /// The dynamic / unknown top type. Compatible with every type.
    Dyn,
    /// Poison type produced after an error; compatible with everything and
    /// never reported again (prevents cascading diagnostics).
    Error,
    /// The bottom type (`Never`): a diverging expression or `return`/`break`.
    Never,
    /// The unit type `()`.
    Unit,
    Bool,
    /// The default integer type (`Int` / `Int64`).
    Int,
    /// The type of an unannotated integer literal.
    IntLit,
    /// A fixed-width integer: `(bits, signed)`.
    IntN(u16, bool),
    /// The default floating point type (`Float` / `Float64`).
    Float,
    /// The type of an unannotated floating point literal.
    FloatLit,
    /// `Float32`.
    Float32,
    Char,
    /// `String`.
    Str,
    /// `StringView`. `String` is implicitly assignable to it.
    StrView,
    /// `StringBuilder`.
    StrBuilder,
    /// The type of `null`.
    Null,
    Tuple(Vec<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Set(Box<Ty>),
    /// `Array<T, N>`; the length is `None` when unknown.
    Array(Box<Ty>, Option<usize>),
    /// `Range<T>` or `RangeInclusive<T>`.
    Range(Box<Ty>),
    Boxed(Box<Ty>),
    Shared(Box<Ty>),
    Weak(Box<Ty>),
    /// An iterator produced by `iter()`, `range`, `enumerate`, ...
    Iter(Box<Ty>),
    /// A function or closure value: parameter types and return type.
    Fn(Vec<Ty>, Box<Ty>),
    /// A user-defined struct with type arguments.
    Struct(String, Vec<Ty>),
    /// A user-defined enum (including `Option` and `Result`) with type args.
    Enum(String, Vec<Ty>),
    /// An interface (trait) name. Used as an expectation it accepts anything;
    /// interfaces are not checked structurally in 0.1.
    Interface(String),
    /// A rigid generic type parameter of the enclosing function/type.
    Param(String),
    /// An imported module or the `std` namespace.
    Module,
    /// A raw pointer `*T`.
    Ptr(Box<Ty>),
}

impl Ty {
    pub fn list(inner: Ty) -> Ty {
        Ty::List(Box::new(inner))
    }
    pub fn iter(inner: Ty) -> Ty {
        Ty::Iter(Box::new(inner))
    }
    pub fn option(inner: Ty) -> Ty {
        Ty::Enum("Option".to_string(), vec![inner])
    }
    pub fn result(ok: Ty, err: Ty) -> Ty {
        Ty::Enum("Result".to_string(), vec![ok, err])
    }
    pub fn range(inner: Ty) -> Ty {
        Ty::Range(Box::new(inner))
    }

    /// True for the dynamic/unknown types that suppress diagnostics.
    pub fn is_dyn(&self) -> bool {
        matches!(self, Ty::Dyn | Ty::Error)
    }

    pub fn is_never(&self) -> bool {
        matches!(self, Ty::Never)
    }

    pub fn is_int_like(&self) -> bool {
        matches!(self, Ty::Int | Ty::IntLit | Ty::IntN(..))
    }

    pub fn is_float_like(&self) -> bool {
        matches!(self, Ty::Float | Ty::FloatLit | Ty::Float32)
    }

    pub fn is_numeric(&self) -> bool {
        self.is_int_like() || self.is_float_like()
    }

    /// True when a value of this type may be used in a context where the
    /// concrete type is not known (dynamic, error, generic parameter).
    pub fn is_unknown(&self) -> bool {
        matches!(self, Ty::Dyn | Ty::Error | Ty::Param(_) | Ty::Never)
    }

    /// The element type yielded by iterating over this type, if known.
    pub fn iter_elem(&self) -> Option<Ty> {
        match self {
            Ty::List(t) | Ty::Set(t) | Ty::Array(t, _) | Ty::Range(t) | Ty::Iter(t) => {
                Some((**t).clone())
            }
            Ty::Map(k, v) => Some(Ty::Tuple(vec![(**k).clone(), (**v).clone()])),
            Ty::Str | Ty::StrView => Some(Ty::Char),
            Ty::Boxed(t) | Ty::Shared(t) => t.iter_elem(),
            _ => None,
        }
    }

    /// Replaces generic parameters by their bindings.
    pub fn substitute(&self, bindings: &std::collections::HashMap<String, Ty>) -> Ty {
        if bindings.is_empty() {
            return self.clone();
        }
        match self {
            Ty::Param(name) => bindings.get(name).cloned().unwrap_or_else(|| self.clone()),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| t.substitute(bindings)).collect()),
            Ty::List(t) => Ty::List(Box::new(t.substitute(bindings))),
            Ty::Set(t) => Ty::Set(Box::new(t.substitute(bindings))),
            Ty::Range(t) => Ty::Range(Box::new(t.substitute(bindings))),
            Ty::Boxed(t) => Ty::Boxed(Box::new(t.substitute(bindings))),
            Ty::Shared(t) => Ty::Shared(Box::new(t.substitute(bindings))),
            Ty::Weak(t) => Ty::Weak(Box::new(t.substitute(bindings))),
            Ty::Iter(t) => Ty::Iter(Box::new(t.substitute(bindings))),
            Ty::Ptr(t) => Ty::Ptr(Box::new(t.substitute(bindings))),
            Ty::Array(t, n) => Ty::Array(Box::new(t.substitute(bindings)), *n),
            Ty::Map(k, v) => Ty::Map(
                Box::new(k.substitute(bindings)),
                Box::new(v.substitute(bindings)),
            ),
            Ty::Fn(params, ret) => Ty::Fn(
                params.iter().map(|p| p.substitute(bindings)).collect(),
                Box::new(ret.substitute(bindings)),
            ),
            Ty::Struct(name, args) => Ty::Struct(
                name.clone(),
                args.iter().map(|a| a.substitute(bindings)).collect(),
            ),
            Ty::Enum(name, args) => Ty::Enum(
                name.clone(),
                args.iter().map(|a| a.substitute(bindings)).collect(),
            ),
            _ => self.clone(),
        }
    }

    /// Human-readable name used in diagnostics.
    pub fn name(&self) -> String {
        match self {
            Ty::Dyn => "Any".to_string(),
            Ty::Error => "{error}".to_string(),
            Ty::Never => "Never".to_string(),
            Ty::Unit => "()".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Int | Ty::IntLit => "Int".to_string(),
            Ty::IntN(bits, true) => format!("Int{}", bits),
            Ty::IntN(bits, false) => format!("UInt{}", bits),
            Ty::Float | Ty::FloatLit => "Float".to_string(),
            Ty::Float32 => "Float32".to_string(),
            Ty::Char => "Char".to_string(),
            Ty::Str => "String".to_string(),
            Ty::StrView => "StringView".to_string(),
            Ty::StrBuilder => "StringBuilder".to_string(),
            Ty::Null => "null".to_string(),
            Ty::Tuple(ts) => {
                if ts.len() == 1 {
                    format!("({},)", ts[0].name())
                } else {
                    let parts: Vec<String> = ts.iter().map(|t| t.name()).collect();
                    format!("({})", parts.join(", "))
                }
            }
            Ty::List(t) => format!("List<{}>", t.name()),
            Ty::Map(k, v) => format!("Map<{}, {}>", k.name(), v.name()),
            Ty::Set(t) => format!("Set<{}>", t.name()),
            Ty::Array(t, Some(n)) => format!("Array<{}, {}>", t.name(), n),
            Ty::Array(t, None) => format!("Array<{}>", t.name()),
            Ty::Range(t) => format!("Range<{}>", t.name()),
            Ty::Boxed(t) => format!("Box<{}>", t.name()),
            Ty::Shared(t) => format!("Shared<{}>", t.name()),
            Ty::Weak(t) => format!("Weak<{}>", t.name()),
            Ty::Iter(t) => format!("Iterator<{}>", t.name()),
            Ty::Fn(params, ret) => {
                let parts: Vec<String> = params.iter().map(|p| p.name()).collect();
                format!("fn({}) -> {}", parts.join(", "), ret.name())
            }
            Ty::Struct(name, args) | Ty::Enum(name, args) => {
                if args.is_empty() {
                    name.clone()
                } else {
                    let parts: Vec<String> = args.iter().map(|a| a.name()).collect();
                    format!("{}<{}>", name, parts.join(", "))
                }
            }
            Ty::Interface(name) => name.clone(),
            Ty::Param(name) => name.clone(),
            Ty::Module => "module".to_string(),
            Ty::Ptr(t) => format!("*{}", t.name()),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

/// Returns true when a value of type `actual` may be used where `expected` is
/// required. This is the gradual assignability relation: `Dyn` is compatible
/// with everything on both sides, `Never` is the bottom type, and `String`
/// converts implicitly to `StringView`.
pub fn assignable(expected: &Ty, actual: &Ty) -> bool {
    use Ty::*;
    if expected.is_unknown() || actual.is_unknown() {
        return true;
    }
    if expected == actual {
        return true;
    }
    match (expected, actual) {
        // Literals adapt to the annotated numeric type.
        (Int, IntLit) | (IntN(..), IntLit) | (Int, IntN(..)) => true,
        (Float, FloatLit) | (Float32, FloatLit) => true,
        // String converts implicitly to StringView.
        (StrView, Str) => true,
        // Containers: compatible when element types are compatible.
        (List(e), List(a)) | (Set(e), Set(a)) | (Range(e), Range(a)) | (Iter(e), Iter(a)) => {
            assignable(e, a)
        }
        (Boxed(e), Boxed(a)) | (Shared(e), Shared(a)) | (Weak(e), Weak(a)) => assignable(e, a),
        (Ptr(e), Ptr(a)) => assignable(e, a),
        (Ptr(_), Null) => true,
        (Map(ek, ev), Map(ak, av)) => assignable(ek, ak) && assignable(ev, av),
        (Array(e, _), Array(a, _)) => assignable(e, a),
        // Array literals and `[v; n]` produce list-like values.
        (Array(e, _), List(a)) | (List(e), Array(a, _)) => assignable(e, a),
        (Tuple(es), Tuple(as_)) => {
            es.len() == as_.len() && es.iter().zip(as_.iter()).all(|(e, a)| assignable(e, a))
        }
        (Fn(ep, er), Fn(ap, ar)) => {
            ep.len() == ap.len()
                && ep
                    .iter()
                    .zip(ap.iter())
                    .all(|(e, a)| assignable(e, a) || assignable(a, e))
                && assignable(er, ar)
        }
        (Struct(n1, a1), Struct(n2, a2)) | (Enum(n1, a1), Enum(n2, a2)) if n1 == n2 => {
            args_compatible(a1, a2)
        }
        // An expected interface accepts any value (interfaces are not checked
        // structurally in 0.1).
        (Interface(_), _) => true,
        (Param(a), Param(b)) => a == b,
        _ => false,
    }
}

fn args_compatible(expected: &[Ty], actual: &[Ty]) -> bool {
    if expected.is_empty() || actual.is_empty() {
        // Missing type arguments are treated as unknown.
        return true;
    }
    if expected.len() != actual.len() {
        return false;
    }
    expected
        .iter()
        .zip(actual.iter())
        .all(|(e, a)| assignable(e, a))
}

/// True when two types can be combined without losing information: either one
/// is assignable to the other, or both have the same structure with compatible
/// parts. `Dyn` (and other unknown types) match anything.
pub fn compatible(a: &Ty, b: &Ty) -> bool {
    use Ty::*;
    if a.is_unknown() || b.is_unknown() {
        return true;
    }
    if assignable(a, b) || assignable(b, a) {
        return true;
    }
    match (a, b) {
        (List(x), List(y))
        | (Set(x), Set(y))
        | (Range(x), Range(y))
        | (Iter(x), Iter(y))
        | (Boxed(x), Boxed(y))
        | (Shared(x), Shared(y))
        | (Weak(x), Weak(y))
        | (Ptr(x), Ptr(y))
        | (Array(x, _), Array(y, _))
        | (Array(x, _), List(y))
        | (List(x), Array(y, _)) => compatible(x, y),
        (Map(k1, v1), Map(k2, v2)) => compatible(k1, k2) && compatible(v1, v2),
        (Tuple(xs), Tuple(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| compatible(x, y))
        }
        (Struct(n1, a1), Struct(n2, a2)) | (Enum(n1, a1), Enum(n2, a2)) => {
            n1 == n2
                && (a1.is_empty()
                    || a2.is_empty()
                    || (a1.len() == a2.len()
                        && a1.iter().zip(a2.iter()).all(|(x, y)| compatible(x, y))))
        }
        _ => false,
    }
}

/// Least upper bound used to combine branch, match arm, and element types.
/// Returns `Dyn` when the two types have nothing useful in common.
pub fn join(a: &Ty, b: &Ty) -> Ty {
    use Ty::*;
    if a == b {
        return a.clone();
    }
    if a.is_never() {
        return b.clone();
    }
    if b.is_never() {
        return a.clone();
    }
    if a.is_dyn() || b.is_dyn() {
        return Dyn;
    }
    match (a, b) {
        (List(x), List(y)) => List(Box::new(join(x, y))),
        (Set(x), Set(y)) => Set(Box::new(join(x, y))),
        (Range(x), Range(y)) => Range(Box::new(join(x, y))),
        (Iter(x), Iter(y)) => Iter(Box::new(join(x, y))),
        (Boxed(x), Boxed(y)) => Boxed(Box::new(join(x, y))),
        (Shared(x), Shared(y)) => Shared(Box::new(join(x, y))),
        (Weak(x), Weak(y)) => Weak(Box::new(join(x, y))),
        (Ptr(x), Ptr(y)) => Ptr(Box::new(join(x, y))),
        (Array(x, n), Array(y, m)) => Array(Box::new(join(x, y)), if n == m { *n } else { None }),
        (Array(x, _), List(y)) | (List(x), Array(y, _)) => List(Box::new(join(x, y))),
        (Map(k1, v1), Map(k2, v2)) => Map(Box::new(join(k1, k2)), Box::new(join(v1, v2))),
        (Tuple(xs), Tuple(ys)) if xs.len() == ys.len() => {
            Tuple(xs.iter().zip(ys.iter()).map(|(x, y)| join(x, y)).collect())
        }
        (Fn(p1, r1), Fn(p2, r2)) if p1.len() == p2.len() => Fn(
            p1.iter().map(|_| Dyn).collect(),
            Box::new(join(r1, r2)),
        ),
        (Struct(n1, a1), Struct(n2, a2)) | (Enum(n1, a1), Enum(n2, a2)) if n1 == n2 => {
            let args = if a1.len() == a2.len() {
                a1.iter().zip(a2.iter()).map(|(x, y)| join(x, y)).collect()
            } else {
                Vec::new()
            };
            if matches!(a, Enum(..)) {
                Enum(n1.clone(), args)
            } else {
                Struct(n1.clone(), args)
            }
        }
        (IntLit, Int) | (Int, IntLit) | (Int, IntN(..)) | (IntN(..), Int) => Int,
        (IntN(..), IntLit) | (IntLit, IntN(..)) => {
            if matches!(a, IntN(..)) {
                a.clone()
            } else {
                b.clone()
            }
        }
        (IntN(x, sx), IntN(y, sy)) => {
            if x == y && sx == sy {
                a.clone()
            } else {
                Int
            }
        }
        (Float, FloatLit) | (FloatLit, Float) => Float,
        (Float32, FloatLit) | (FloatLit, Float32) => Float32,
        (Float, Float32) | (Float32, Float) => Float,
        (Str, StrView) | (StrView, Str) => StrView,
        (Ptr(_), Null) | (Null, Ptr(_)) => {
            if matches!(a, Ptr(_)) {
                a.clone()
            } else {
                b.clone()
            }
        }
        // If one side is a supertype of the other, use it.
        (x, y) => {
            if assignable(x, y) {
                x.clone()
            } else if assignable(y, x) {
                y.clone()
            } else {
                Dyn
            }
        }
    }
}

/// Infers generic parameter bindings by matching a declared parameter type
/// against an actual argument type (one-way structural matching, no full HM
/// inference).
pub fn match_type_params(
    pattern: &Ty,
    actual: &Ty,
    params: &[String],
    out: &mut std::collections::HashMap<String, Ty>,
) {
    if actual.is_dyn() {
        return;
    }
    match (pattern, actual) {
        (Ty::Param(name), _) if params.iter().any(|p| p == name) => {
            match out.get(name).cloned() {
                Some(prev) => {
                    out.insert(name.clone(), join(&prev, actual));
                }
                None => {
                    out.insert(name.clone(), actual.clone());
                }
            }
        }
        (Ty::List(p), Ty::List(a))
        | (Ty::Set(p), Ty::Set(a))
        | (Ty::Range(p), Ty::Range(a))
        | (Ty::Iter(p), Ty::Iter(a))
        | (Ty::Boxed(p), Ty::Boxed(a))
        | (Ty::Shared(p), Ty::Shared(a))
        | (Ty::Weak(p), Ty::Weak(a))
        | (Ty::Ptr(p), Ty::Ptr(a))
        | (Ty::Array(p, _), Ty::Array(a, _)) => match_type_params(p, a, params, out),
        (Ty::Array(p, _), Ty::List(a)) | (Ty::List(p), Ty::Array(a, _)) => {
            match_type_params(p, a, params, out)
        }
        (Ty::Map(pk, pv), Ty::Map(ak, av)) => {
            match_type_params(pk, ak, params, out);
            match_type_params(pv, av, params, out);
        }
        (Ty::Tuple(ps), Ty::Tuple(as_)) if ps.len() == as_.len() => {
            for (p, a) in ps.iter().zip(as_.iter()) {
                match_type_params(p, a, params, out);
            }
        }
        (Ty::Fn(ps, pr), Ty::Fn(as_, ar)) if ps.len() == as_.len() => {
            for (p, a) in ps.iter().zip(as_.iter()) {
                match_type_params(p, a, params, out);
            }
            match_type_params(pr, ar, params, out);
        }
        (Ty::Struct(n1, ps), Ty::Struct(n2, as_)) | (Ty::Enum(n1, ps), Ty::Enum(n2, as_))
            if n1 == n2 && ps.len() == as_.len() =>
        {
            for (p, a) in ps.iter().zip(as_.iter()) {
                match_type_params(p, a, params, out);
            }
        }
        _ => {}
    }
}

/// Parses the compact type syntax used in built-in signature tables.
pub fn ty_from_str(text: &str) -> Ty {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("List<").and_then(|s| s.strip_suffix('>')) {
        return Ty::list(ty_from_str(rest));
    }
    if let Some(rest) = t.strip_prefix("Set<").and_then(|s| s.strip_suffix('>')) {
        return Ty::Set(Box::new(ty_from_str(rest)));
    }
    if let Some(rest) = t.strip_prefix("Range<").and_then(|s| s.strip_suffix('>')) {
        return Ty::range(ty_from_str(rest));
    }
    if let Some(rest) = t.strip_prefix("Iter<").and_then(|s| s.strip_suffix('>')) {
        return Ty::iter(ty_from_str(rest));
    }
    if let Some(rest) = t.strip_prefix("Option<").and_then(|s| s.strip_suffix('>')) {
        return Ty::option(ty_from_str(rest));
    }
    if let Some(rest) = t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
        return Ty::Boxed(Box::new(ty_from_str(rest)));
    }
    if let Some(rest) = t.strip_prefix("Shared<").and_then(|s| s.strip_suffix('>')) {
        return Ty::Shared(Box::new(ty_from_str(rest)));
    }
    if let Some(rest) = t.strip_prefix("Weak<").and_then(|s| s.strip_suffix('>')) {
        return Ty::Weak(Box::new(ty_from_str(rest)));
    }
    if let Some(rest) = t.strip_prefix("Result<").and_then(|s| s.strip_suffix('>')) {
        let parts = split_top_level(rest);
        if parts.len() == 2 {
            return Ty::result(ty_from_str(&parts[0]), ty_from_str(&parts[1]));
        }
    }
    if let Some(rest) = t.strip_prefix("Map<").and_then(|s| s.strip_suffix('>')) {
        let parts = split_top_level(rest);
        if parts.len() == 2 {
            return Ty::Map(
                Box::new(ty_from_str(&parts[0])),
                Box::new(ty_from_str(&parts[1])),
            );
        }
    }
    match t {
        "()" | "Unit" => Ty::Unit,
        "Bool" => Ty::Bool,
        "Int" => Ty::Int,
        "Float" => Ty::Float,
        "Float32" => Ty::Float32,
        "Char" => Ty::Char,
        "Str" | "String" => Ty::Str,
        "StrView" | "StringView" => Ty::StrView,
        "StrBuilder" | "StringBuilder" => Ty::StrBuilder,
        "Never" => Ty::Never,
        "null" => Ty::Null,
        _ => Ty::Dyn,
    }
}

fn split_top_level(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut cur = String::new();
    for c in text.chars() {
        match c {
            '<' => {
                depth += 1;
                cur.push(c);
            }
            '>' => {
                depth = depth.saturating_sub(1);
                cur.push(c);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dyn_is_compatible_both_ways() {
        assert!(assignable(&Ty::Dyn, &Ty::Int));
        assert!(assignable(&Ty::Int, &Ty::Dyn));
        assert!(assignable(&Ty::list(Ty::Dyn), &Ty::list(Ty::Int)));
        assert!(assignable(&Ty::list(Ty::Int), &Ty::list(Ty::Dyn)));
    }

    #[test]
    fn literals_adapt_to_numeric_annotations() {
        assert!(assignable(&Ty::Int, &Ty::IntLit));
        assert!(assignable(&Ty::IntN(8, true), &Ty::IntLit));
        assert!(assignable(&Ty::Float32, &Ty::FloatLit));
        assert!(!assignable(&Ty::IntN(8, true), &Ty::Int));
        assert!(!assignable(&Ty::Int, &Ty::FloatLit));
    }

    #[test]
    fn string_converts_to_string_view_only() {
        assert!(assignable(&Ty::StrView, &Ty::Str));
        assert!(!assignable(&Ty::Str, &Ty::StrView));
    }

    #[test]
    fn never_is_bottom() {
        assert!(assignable(&Ty::Int, &Ty::Never));
        assert!(assignable(&Ty::list(Ty::Int), &Ty::Never));
    }

    #[test]
    fn join_picks_common_supertype() {
        assert_eq!(join(&Ty::IntLit, &Ty::Int), Ty::Int);
        assert_eq!(
            join(&Ty::option(Ty::IntLit), &Ty::option(Ty::Dyn)),
            Ty::option(Ty::Dyn)
        );
        assert_eq!(join(&Ty::Int, &Ty::Str), Ty::Dyn);
        assert_eq!(join(&Ty::Never, &Ty::Bool), Ty::Bool);
    }

    #[test]
    fn parses_compact_type_names() {
        assert_eq!(ty_from_str("List<Str>"), Ty::list(Ty::Str));
        assert_eq!(
            ty_from_str("Map<Str, List<Int>>"),
            Ty::Map(Box::new(Ty::Str), Box::new(Ty::list(Ty::Int)))
        );
        assert_eq!(
            ty_from_str("Result<Str, Str>"),
            Ty::result(Ty::Str, Ty::Str)
        );
        assert_eq!(ty_from_str("()"), Ty::Unit);
    }
}
