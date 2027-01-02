//! Body checker: walks function bodies, test bodies, constants, and `impl`
//! methods, and checks every statement and expression against the module
//! index built by [`crate::collect`].
//!
//! The checker is gradual: an expression whose type is not known (an
//! unannotated value, a call into a dynamically imported module, a generic
//! parameter, or a value that already produced an error) has type [`Ty::Dyn`]
//! and never causes a follow-up diagnostic.

use std::collections::{HashMap, HashSet};

use cantle_diag::{Diagnostic, Span};
use cantle_lexer::TokenKind;
use cantle_parser::{Node, NodeKind, Tree};

use crate::builtins;
use crate::codes;
use crate::collect::*;
use crate::effects;
use crate::syntax::*;
use crate::types::*;

/// One argument at a call site (positional or named).
#[derive(Clone, Debug)]
struct ArgInfo<'a> {
    /// The parameter name for `name: value` arguments.
    name: Option<String>,
    /// The argument expression; `None` for a shorthand struct-literal field.
    expr: Option<&'a Node>,
    span: Span,
}

/// Return type and `Self` type of the function or closure being checked.
pub(crate) struct FnCtx {
    ret: Option<Ty>,
    self_ty: Option<Ty>,
    /// True inside the entry `main` without a written return type: `cantle
    /// run` discards the value `main` produces, so `return expr` is not held
    /// to `()`.
    ret_ignored: bool,
}

/// The effect contract of the function whose body is being checked: whether
/// `@noalloc` (`E0421`) and/or `with grad` (`E0503`) apply.
#[derive(Clone, Debug)]
pub(crate) struct EffectCtx {
    /// Name of the function, used in the diagnostic message.
    fn_name: String,
    /// True when the function is marked `@noalloc`.
    noalloc: bool,
    /// True when the function's `with` clause lists `grad`.
    grad: bool,
}

/// The body checker.
pub struct Checker<'a> {
    pub(crate) src: &'a str,
    pub(crate) index: &'a ModuleIndex,
    pub(crate) diags: Vec<Diagnostic>,
    /// Lexical scopes of local bindings; index 0 is the module scope.
    pub(crate) scopes: Vec<HashMap<String, Ty>>,
    pub(crate) fn_stack: Vec<FnCtx>,
    /// One entry per enclosing loop: the type of values passed to `break`.
    pub(crate) loops: Vec<Option<Ty>>,
    /// Generic parameters and `Self` in scope for resolving type annotations.
    pub(crate) env: TypeEnv,
    pub(crate) checked_exprs: usize,
    /// True while checking an expression whose value is thrown away (a
    /// statement). Branch type agreement is only enforced when the value of
    /// the `if`/`match` is actually used.
    pub(crate) discard_value: bool,
    /// Effect contracts of the enclosing functions (outermost first). Empty
    /// outside function bodies.
    pub(crate) effect_stack: Vec<EffectCtx>,
    /// `(code, span.start, span.end)` of effect violations already reported,
    /// so each offending operation is reported once.
    pub(crate) effect_sites: HashSet<(&'static str, usize, usize)>,
    /// Receiver type of the most recently checked index expression, used to
    /// reject `map[key] = value` inside `@noalloc`.
    pub(crate) last_index_base: Option<Ty>,
}

/// Checks every body in `tree`. Returns the diagnostics and the number of
/// expressions that were checked.
pub fn check_program(tree: &Tree, src: &str, index: &ModuleIndex) -> (Vec<Diagnostic>, usize) {
    let mut checker = Checker {
        src,
        index,
        diags: Vec::new(),
        scopes: vec![HashMap::new()],
        fn_stack: Vec::new(),
        loops: Vec::new(),
        env: TypeEnv::default(),
        checked_exprs: 0,
        discard_value: false,
        effect_stack: Vec::new(),
        effect_sites: HashSet::new(),
        last_index_base: None,
    };
    checker.check_items(&tree.root);
    (checker.diags, checker.checked_exprs)
}

/// Parses the arguments of a call. Every `Arg` node has an optional mode
/// token (`let`, `inout`, `sink`), an optional `name:` prefix, and one
/// expression child.
fn parse_args<'a>(arg_list: Option<&'a Node>, src: &str) -> Vec<ArgInfo<'a>> {
    let Some(list) = arg_list else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for arg in nodes_of(list, NodeKind::Arg) {
        let expr = child_nodes(arg)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let toks = tokens(arg);
        let mut name = None;
        for i in 0..toks.len() {
            if toks[i].kind == TokenKind::Ident
                && i + 1 < toks.len()
                && toks[i + 1].kind == TokenKind::Colon
            {
                name = Some(toks[i].text(src).to_string());
                break;
            }
        }
        let span = expr.map(|e| e.span).unwrap_or(arg.span);
        out.push(ArgInfo { name, expr, span });
    }
    out
}

/// Names of the generic parameters on an item (`<T, U>`).
fn generic_param_names(node: &Node, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(gp) = node_of(node, NodeKind::GenericParams) {
        for p in nodes_of(gp, NodeKind::GenericParam) {
            if let Some(name) = first_ident(p, src) {
                out.push(name);
            }
        }
    }
    out
}

/// Turns an unannotated literal type into its default concrete type.
fn normalize_literal(ty: &Ty) -> Ty {
    match ty {
        Ty::IntLit => Ty::Int,
        Ty::FloatLit => Ty::Float,
        Ty::List(t) => Ty::list(normalize_literal(t)),
        Ty::Set(t) => Ty::Set(Box::new(normalize_literal(t))),
        Ty::Map(k, v) => Ty::Map(Box::new(normalize_literal(k)), Box::new(normalize_literal(v))),
        Ty::Array(t, n) => Ty::Array(Box::new(normalize_literal(t)), *n),
        Ty::Range(t) => Ty::range(normalize_literal(t)),
        Ty::Iter(t) => Ty::iter(normalize_literal(t)),
        Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(normalize_literal).collect()),
        Ty::Fn(ps, r) => Ty::Fn(
            ps.iter().map(normalize_literal).collect(),
            Box::new(normalize_literal(r)),
        ),
        Ty::Struct(n, args) => Ty::Struct(n.clone(), args.iter().map(normalize_literal).collect()),
        Ty::Enum(n, args) => Ty::Enum(n.clone(), args.iter().map(normalize_literal).collect()),
        other => other.clone(),
    }
}

/// Splits the top-level comma-separated arguments of a compact type string.
fn split_spec_args(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = text[start..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

/// The type of `elem` for a sum-like type (`Int`, `Float`, or dynamic).
fn sum_ty(elem: &Ty) -> Ty {
    match elem {
        Ty::IntLit | Ty::Int | Ty::IntN(..) => Ty::Int,
        Ty::FloatLit | Ty::Float | Ty::Float32 => Ty::Float,
        other => normalize_literal(other),
    }
}

impl<'a> Checker<'a> {
    // ------------------------------------------------------------ helpers --

    fn err(&mut self, code: &str, span: Span, message: impl Into<String>) -> Ty {
        self.diags.push(Diagnostic::error(code, span, message));
        Ty::Error
    }

    fn err_help(
        &mut self,
        code: &str,
        span: Span,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Ty {
        self.diags
            .push(Diagnostic::error(code, span, message).with_help(help));
        Ty::Error
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn define(&mut self, name: &str, ty: Ty) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<Ty> {
        for scope in self.scopes.iter().rev() {
            if let Some(t) = scope.get(name) {
                return Some(t.clone());
            }
        }
        None
    }

    fn push_fn_ctx(&mut self, ret: Option<Ty>, self_ty: Option<Ty>, ret_ignored: bool) {
        self.fn_stack.push(FnCtx {
            ret,
            self_ty,
            ret_ignored,
        });
    }

    fn pop_fn_ctx(&mut self) {
        self.fn_stack.pop();
    }

    fn fn_ret(&self) -> Option<Ty> {
        self.fn_stack.last().and_then(|c| c.ret.clone())
    }

    fn fn_ret_ignored(&self) -> bool {
        self.fn_stack.last().is_some_and(|c| c.ret_ignored)
    }

    fn fn_self_ty(&self) -> Option<Ty> {
        self.fn_stack.last().and_then(|c| c.self_ty.clone())
    }

    fn in_loop(&self) -> bool {
        !self.loops.is_empty()
    }

    // ---------------------------------------------------------- effects --

    /// True when the innermost function being checked is marked `@noalloc`.
    fn in_noalloc(&self) -> bool {
        self.effect_stack.last().map(|c| c.noalloc).unwrap_or(false)
    }

    /// True when the innermost function being checked is `with grad`.
    fn in_grad(&self) -> bool {
        self.effect_stack.last().map(|c| c.grad).unwrap_or(false)
    }

    /// Name of the innermost function being checked (empty outside bodies).
    fn cur_fn_name(&self) -> String {
        self.effect_stack
            .last()
            .map(|c| c.fn_name.clone())
            .unwrap_or_default()
    }

    /// Records an effect violation once per code and span, so an operation
    /// that passes through several hooks is still reported a single time.
    fn report_effect(
        &mut self,
        code: &'static str,
        span: Span,
        message: String,
        label: String,
        help: String,
    ) {
        if !self.effect_sites.insert((code, span.start, span.end)) {
            return;
        }
        self.diags.push(
            Diagnostic::error(code, span, message)
                .with_label(label)
                .with_help(help),
        );
    }

    /// Reports `E0421` at `span` when the current function is `@noalloc`.
    /// `what` names the allocating operation; `help` says how to avoid it.
    fn noalloc_violation(&mut self, span: Span, what: &str, help: &str) {
        if !self.in_noalloc() {
            return;
        }
        let f = self.cur_fn_name();
        self.report_effect(
            codes::NOALLOC_ALLOC,
            span,
            format!(
                "`@noalloc` function `{}` cannot perform heap allocation",
                f
            ),
            what.to_string(),
            help.to_string(),
        );
    }

    /// Reports `E0503` at `span` when the current function is `with grad`.
    /// `what` names the operation; `help` says how to avoid it.
    fn grad_violation(&mut self, span: Span, what: &str, help: &str) {
        if !self.in_grad() {
            return;
        }
        let f = self.cur_fn_name();
        self.report_effect(
            codes::GRAD_OP,
            span,
            format!(
                "`with grad` function `{}` cannot contain a non-differentiable operation",
                f
            ),
            what.to_string(),
            help.to_string(),
        );
    }

    /// Enforces the callee's contract for a direct call to a user function,
    /// method, or associated function: `@noalloc` callers may only call
    /// `@noalloc` functions and `with grad` callers may only call `with grad`
    /// functions.
    fn effect_check_callee(&mut self, sig: &FnSig, span: Span, display: &str) {
        if self.in_noalloc() && !sig.noalloc {
            let help = format!(
                "mark `{}` with `@noalloc`, or remove `@noalloc` from the calling function",
                display
            );
            self.noalloc_violation(
                span,
                &format!("`{}` is not marked `@noalloc`, so it may allocate", display),
                &help,
            );
        }
        if self.in_grad() && !sig.has_effect("grad") {
            let help = format!(
                "add `with grad` to `{}`, or remove `grad` from the calling function",
                display
            );
            self.grad_violation(
                span,
                &format!("`{}` is not marked `with grad`", display),
                &help,
            );
        }
    }

    /// Enforces the allow-lists for a call to a `std.*` built-in.
    fn effect_check_builtin(&mut self, path: &str, span: Span) {
        if self.in_noalloc() && !effects::builtin_allowed_noalloc(path) {
            let label = format!("`{}` {}", path, effects::builtin_purpose(path));
            self.noalloc_violation(
                span,
                &label,
                "inside `@noalloc` only `std.math.*` and `std.core.assert`/`panic`/`todo`/`unreachable` may be called",
            );
        }
        if self.in_grad() && !effects::builtin_allowed_grad(path) {
            let label = format!("`{}` {}", path, effects::builtin_purpose(path));
            self.grad_violation(
                span,
                &label,
                "inside `with grad` only pure math and differentiable `std.tensor.*` / `std.grad.*` operations may be called",
            );
        }
    }

    /// Enforces the allow-lists for a method that resolved to a built-in
    /// method table (including the generic `clone`/`to_string`/... table).
    fn effect_check_builtin_method(&mut self, recv: &Ty, name: &str, span: Span) {
        if self.in_noalloc() && !effects::method_allowed_noalloc(recv, name) {
            let label = format!("`{}` on `{}` allocates on the heap", name, recv.name());
            self.noalloc_violation(
                span,
                &label,
                "use a borrowing or in-place form of the method, or remove `@noalloc`",
            );
        }
        if self.in_grad() && !effects::method_allowed_grad(recv, name) {
            let label = format!(
                "`{}` on `{}` turns a value into host text and is not differentiable",
                name,
                recv.name()
            );
            self.grad_violation(
                span,
                &label,
                "keep the value as a number or tensor, or remove `grad`",
            );
        }
    }

    /// Enforces the allow-list for a call to a built-in constructor
    /// (`Box::new`, `List::new`, `Some`, ...). All constructors are allowed
    /// inside `with grad`; only value constructors are allowed in `@noalloc`.
    fn effect_check_ctor(&mut self, ctor_path: &str, span: Span) {
        if self.in_noalloc() && !effects::ctor_allowed_noalloc(ctor_path) {
            let label = format!("`{}` allocates on the heap", ctor_path);
            self.noalloc_violation(span, &label, effects::ctor_noalloc_help(ctor_path));
        }
    }

    /// A method call whose receiver type is unknown (`Any`, an interface, a
    /// module, or a value that already failed to check): the checker cannot
    /// prove the method's contract, so it is rejected inside `@noalloc` and
    /// `with grad`.
    fn effect_check_unknown_method(&mut self, recv: &Ty, name: &str, span: Span) {
        if !self.in_noalloc() && !self.in_grad() {
            return;
        }
        let tn = recv.name();
        if self.in_noalloc() {
            let label = format!(
                "`{}` on `{}` has no `@noalloc` guarantee: the receiver type is not statically known",
                name, tn
            );
            self.noalloc_violation(
                span,
                &label,
                "annotate the receiver with a concrete type, or remove `@noalloc`",
            );
        }
        if self.in_grad() {
            let label = format!(
                "`{}` on `{}` has no `with grad` guarantee: the receiver type is not statically known",
                name, tn
            );
            self.grad_violation(
                span,
                &label,
                "annotate the receiver with a concrete type, or remove `grad`",
            );
        }
    }

    /// A call whose target is not statically known (a dynamic import, a glob
    /// import, an inline module, a compiler intrinsic, or a fallback path).
    /// `display` is the name shown in diagnostics; `canonical` is the
    /// `std.*` path when one can be derived (`std.tensor.matmul`), used to
    /// recognise differentiable tensor operations inside `with grad`.
    fn effect_check_unknown_call(&mut self, display: &str, canonical: &str, span: Span) {
        if !self.in_noalloc() && !self.in_grad() {
            return;
        }
        if self.in_noalloc() {
            let label = format!(
                "`{}` has no `@noalloc` guarantee: its target is not statically known",
                display
            );
            self.noalloc_violation(
                span,
                &label,
                "call a `@noalloc` function directly, or remove `@noalloc`",
            );
        }
        if self.in_grad() && !effects::dynamic_call_allowed_grad(display, canonical) {
            let label = format!(
                "`{}` is not a differentiable operation (its target is not statically known)",
                display
            );
            self.grad_violation(
                span,
                &label,
                "inside `with grad` only pure math and differentiable `std.tensor.*` / `std.grad.*` operations may be called",
            );
        }
    }

    /// A call through a function value (a variable, a closure, an element of
    /// a list of functions, or an `Any` value): the target's contract is not
    /// known, so the call is rejected inside `@noalloc` and `with grad`.
    fn effect_check_function_value(&mut self, span: Span) {
        if self.in_noalloc() {
            self.noalloc_violation(
                span,
                "calling a function value has no `@noalloc` guarantee",
                "call a `@noalloc` function by name, or remove `@noalloc`",
            );
        }
        if self.in_grad() {
            self.grad_violation(
                span,
                "calling a function value has no `with grad` guarantee",
                "call a `with grad` function by name, or remove `grad`",
            );
        }
    }

    /// Resolves a type annotation in the current generic environment,
    /// reporting unknown names and wrong type-argument counts.
    fn resolve_type(&mut self, node: &Node) -> Ty {
        let ctx = TypeCtx {
            src: self.src,
            structs: &self.index.structs,
            enums: &self.index.enums,
            interfaces: &self.index.interfaces,
            aliases: &self.index.aliases,
            allow_unknown_types: self.index.imports.dynamic || self.index.imports.glob,
        };
        let env = self.env.clone();
        let mut diags = Vec::new();
        let ty = resolve_type_node(&ctx, node, &env, &mut diags);
        self.diags.extend(diags);
        ty
    }

    /// Resolves the generic arguments written on a `GenericArgs` node in
    /// expression position. Non-type arguments (const generics) become
    /// `Int`-like markers, matching the collector's treatment of types.
    fn resolve_generic_arg_types(&mut self, node: &Node) -> Vec<Ty> {
        let mut out = Vec::new();
        for child in child_nodes(node) {
            if is_type_node(child.kind) {
                out.push(self.resolve_type(child));
            } else if child.kind == NodeKind::LitInt {
                out.push(Ty::IntLit);
            } else if child.kind == NodeKind::LitFloat {
                out.push(Ty::FloatLit);
            } else if is_expr_node(child.kind) {
                out.push(Ty::IntLit);
            }
        }
        out
    }

    fn is_type_name(&self, name: &str) -> bool {
        self.index.has_type_name(name)
            || builtins::builtin_type(name).is_some()
            || builtins::builtin_generic_arity(name).is_some()
    }

    fn is_module_name(&self, name: &str) -> bool {
        if self.lookup(name).is_some() {
            return false;
        }
        name == "std"
            || matches!(self.index.imports.names.get(name), Some(ImportEntry::Module))
            || self.index.inline_mods.contains(name)
    }

    // -------------------------------------------------------------- items --

    fn check_items(&mut self, node: &Node) {
        for child in child_nodes(node) {
            match child.kind {
                NodeKind::Program | NodeKind::ModItem | NodeKind::ExternBlock => {
                    self.check_items(child)
                }
                NodeKind::FnItem => {
                    let name = first_ident(child, self.src).unwrap_or_default();
                    if let Some(sig) = self.index.fns.get(&name).cloned() {
                        if sig.span == child.span {
                            self.check_fn_item(child, &sig);
                        }
                    }
                }
                NodeKind::TestItem | NodeKind::BenchItem => self.check_test_item(child),
                NodeKind::ConstItem => self.check_const_item(child),
                NodeKind::ImplItem => self.check_impl_item(child),
                _ => {}
            }
        }
    }

    fn check_impl_item(&mut self, node: &Node) {
        let impl_params = generic_param_names(node, self.src);
        let type_nodes: Vec<&Node> = child_nodes(node)
            .into_iter()
            .filter(|n| is_type_node(n.kind))
            .collect();
        if type_nodes.is_empty() {
            return;
        }
        let has_for = has_token_text(node, self.src, "for");
        let target_node = if has_for {
            type_nodes[type_nodes.len() - 1]
        } else {
            type_nodes[0]
        };
        let saved_env = std::mem::take(&mut self.env);
        self.env = TypeEnv::with_params(&impl_params, None);
        let target_ty = self.resolve_type(target_node);
        let key = type_key(&target_ty);
        self.env = TypeEnv::with_params(&impl_params, Some(target_ty.clone()));
        for m in nodes_of(node, NodeKind::FnItem) {
            let Some(mname) = first_ident(m, self.src) else {
                continue;
            };
            let Some(key) = &key else {
                continue;
            };
            let sig = self
                .index
                .methods
                .get(key)
                .and_then(|t| t.get(&mname))
                .or_else(|| self.index.assoc.get(key).and_then(|t| t.get(&mname)))
                .cloned();
            if let Some(sig) = sig {
                if sig.span == m.span {
                    self.check_fn_item(m, &sig);
                }
            }
        }
        self.env = saved_env;
    }

    fn check_test_item(&mut self, node: &Node) {
        let saved_env = std::mem::take(&mut self.env);
        let saved_scopes = self.scopes.len();
        self.push_scope();
        self.push_fn_ctx(None, None, false);
        if let Some(b) = block_of(node) {
            self.check_body_block(b);
        }
        self.pop_fn_ctx();
        while self.scopes.len() > saved_scopes {
            self.scopes.pop();
        }
        self.env = saved_env;
    }

    fn check_const_item(&mut self, node: &Node) {
        let ann = child_nodes(node)
            .into_iter()
            .find(|n| is_type_node(n.kind))
            .map(|t| self.resolve_type(t));
        let expr = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        if let Some(e) = expr {
            let ty = self.check_expr_expected(e, ann.as_ref());
            if let Some(a) = &ann {
                if !a.is_dyn() && !a.is_unknown() && !assignable(a, &ty) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BINDING_TYPE,
                            e.span,
                            format!(
                                "constant has type `{}`, but its annotation says `{}`",
                                ty.name(),
                                a.name()
                            ),
                        )
                        .with_label("type mismatch"),
                    );
                }
            }
        }
    }

    fn check_fn_item(&mut self, node: &Node, sig: &FnSig) {
        let all = sig.all_generics();
        let self_ty = sig.self_type.clone();
        let noalloc = sig.noalloc;
        let grad = sig.has_effect("grad");
        if grad {
            if let Some(eff) = effects::grad_conflict(&sig.effects) {
                let span = sig.effect_span.unwrap_or(node.span);
                self.report_effect(
                    codes::GRAD_OP,
                    span,
                    format!(
                        "`with grad` cannot be combined with the `{}` effect",
                        eff
                    ),
                    format!("`{}` is not differentiable", eff),
                    format!(
                        "remove `{}` from the `with` clause, or drop `grad` from `{}`",
                        eff, sig.name
                    ),
                );
            }
        }
        let saved_env = std::mem::replace(
            &mut self.env,
            TypeEnv::with_params(&all, self_ty.clone()),
        );
        let saved_scopes = self.scopes.len();
        self.push_scope();
        if let Some(ps) = node_of(node, NodeKind::Params) {
            let mut idx = 0usize;
            for p in child_nodes(ps) {
                if p.kind == NodeKind::SelfParam {
                    let st = self_ty.clone().unwrap_or(Ty::Dyn);
                    self.define("self", st);
                    continue;
                }
                if p.kind != NodeKind::Param {
                    continue;
                }
                let pat = child_nodes(p)
                    .into_iter()
                    .find(|n| is_pattern_node(n.kind));
                let pty = sig.params.get(idx).map(|p| p.ty.clone()).unwrap_or(Ty::Dyn);
                if let Some(pat) = pat {
                    self.bind_pattern(pat, &pty);
                }
                idx += 1;
            }
        }
        if sig.has_self {
            let st = self_ty.clone().unwrap_or(Ty::Dyn);
            self.define("self", st);
        }
        // `main` is the entry point and `cantle run` discards the value its
        // body produces, so an unannotated `fn main()` may end with an
        // expression of any type and may `return` any value. A written
        // `-> T` on `main` is enforced like on every other function.
        let main_entry = sig.name == "main"
            && sig.self_type.is_none()
            && !sig.has_self
            && node_of(node, NodeKind::ReturnType).is_none();
        self.push_fn_ctx(Some(sig.ret.clone()), self_ty.clone(), main_entry);
        if noalloc || grad {
            self.effect_stack.push(EffectCtx {
                fn_name: sig.name.clone(),
                noalloc,
                grad,
            });
        }
        if let Some(b) = block_of(node) {
            let body_ty = self.check_block(b);
            if sig.ret_annotated
                && !main_entry
                && !sig.ret.is_dyn()
                && !matches!(sig.ret, Ty::Param(_))
                && !assignable(&sig.ret, &body_ty)
            {
                let msg = if body_ty == Ty::Unit {
                    format!(
                        "function `{}` must return `{}`, but its body does not produce a value",
                        sig.name,
                        sig.ret.name()
                    )
                } else {
                    format!(
                        "function `{}` returns `{}`, but its body has type `{}`",
                        sig.name,
                        sig.ret.name(),
                        body_ty.name()
                    )
                };
                self.diags.push(
                    Diagnostic::error(codes::RETURN_TYPE, node.span, msg)
                        .with_label("return type mismatch")
                        .with_help(format!(
                            "end the body with an expression of type `{}`, or change the return type",
                            sig.ret.name()
                        )),
                );
            }
        }
        if noalloc || grad {
            self.effect_stack.pop();
        }
        self.pop_fn_ctx();
        while self.scopes.len() > saved_scopes {
            self.scopes.pop();
        }
        self.env = saved_env;
    }

    // --------------------------------------------------------- statements --

    /// Checks a block and returns the type of its final expression (or `()`).
    fn check_block(&mut self, block: &Node) -> Ty {
        self.push_scope();
        let stmts: Vec<&Node> = child_nodes(block);
        let total = stmts.len();
        let outer = self.discard_value;
        let mut tail = Ty::Unit;
        for (i, stmt) in stmts.iter().enumerate() {
            let last = i + 1 == total;
            match stmt.kind {
                NodeKind::LetStmt => self.check_let(stmt),
                NodeKind::AssignStmt => self.check_assign(stmt),
                NodeKind::ExpectStmt => self.check_expect(stmt),
                NodeKind::ExprStmt => {
                    let e = child_nodes(*stmt)
                        .into_iter()
                        .find(|n| is_expr_node(n.kind));
                    if let Some(e) = e {
                        // Only the final expression of a block produces a value.
                        self.discard_value = !last || outer;
                        let ty = self.check_expr(e);
                        self.discard_value = outer;
                        if last {
                            tail = ty;
                        }
                    }
                }
                k if is_expr_node(k) => {
                    self.discard_value = !last || outer;
                    let ty = self.check_expr(stmt);
                    self.discard_value = outer;
                    if last {
                        tail = ty;
                    }
                }
                _ => {}
            }
        }
        self.discard_value = outer;
        self.pop_scope();
        tail
    }

    /// Checks a loop or block body whose value is never used.
    fn check_body_block(&mut self, block: &Node) {
        let outer = self.discard_value;
        self.discard_value = true;
        self.check_block(block);
        self.discard_value = outer;
    }
    fn check_let(&mut self, node: &Node) {
        let kids = child_nodes(node);
        let pat = kids.iter().find(|n| is_pattern_node(n.kind)).copied();
        let ann = kids
            .iter()
            .find(|n| is_type_node(n.kind))
            .map(|t| self.resolve_type(t));
        let init = kids.iter().find(|n| is_expr_node(n.kind)).copied();
        let mut ty = match (ann.as_ref(), init) {
            (Some(a), Some(e)) => {
                let it = self.check_expr_expected(e, Some(a));
                if !a.is_dyn() && !a.is_unknown() && !assignable(a, &it) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BINDING_TYPE,
                            e.span,
                            format!(
                                "initializer has type `{}`, but the annotation says `{}`",
                                it.name(),
                                a.name()
                            ),
                        )
                        .with_label("type mismatch")
                        .with_help("change the annotation or the value"),
                    );
                }
                a.clone()
            }
            (Some(a), None) => a.clone(),
            (None, Some(e)) => normalize_literal(&self.check_expr_expected(e, None)),
            (None, None) => Ty::Dyn,
        };
        if ty.is_never() {
            ty = Ty::Dyn;
        }
        if let Some(p) = pat {
            self.bind_pattern(p, &ty);
        }
    }

    fn check_expect(&mut self, node: &Node) {
        let exprs: Vec<&Node> = child_nodes(node)
            .into_iter()
            .filter(|n| is_expr_node(n.kind))
            .collect();
        if let Some(e) = exprs.first() {
            self.check_expr(e);
        }
        if let Some(m) = exprs.get(1) {
            self.check_expr(m);
        }
    }

    fn is_place(&self, node: &Node) -> bool {
        match node.kind {
            NodeKind::ExprPath => {
                let names = path_seg_names(node, self.src);
                names.len() == 1 && self.lookup(&names[0]).is_some()
            }
            NodeKind::ExprField | NodeKind::ExprIndex | NodeKind::ExprTupleIndex => true,
            NodeKind::ExprUnary => tokens(node)
                .first()
                .map(|t| t.text(self.src) == "*")
                .unwrap_or(false),
            NodeKind::ExprParen => first_node(node)
                .filter(|n| is_expr_node(n.kind))
                .map(|n| self.is_place(n))
                .unwrap_or(false),
            _ => false,
        }
    }

    fn check_assign(&mut self, node: &Node) {
        let kids = child_nodes(node);
        let mut exprs = kids.iter().filter(|n| is_expr_node(n.kind));
        let lhs = exprs.next().copied();
        let rhs = exprs.next().copied();
        let op = tokens(node)
            .first()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_else(|| "=".to_string());
        let Some(lhs) = lhs else {
            if let Some(r) = rhs {
                self.check_expr(r);
            }
            return;
        };
        let lt = self.check_expr(lhs);
        // `map[key] = value` inserts an entry, which may grow the map's table
        // on the heap. `check_index` recorded the receiver type of the
        // outermost index expression just checked.
        if lhs.kind == NodeKind::ExprIndex && self.in_noalloc() {
            if let Some(base_ty) = self.last_index_base.take() {
                if matches!(base_ty, Ty::Map(..)) {
                    self.noalloc_violation(
                        node.span,
                        "assigning through a map index inserts an entry, which may grow the map on the heap",
                        "fill the map before entering the `@noalloc` function, or remove `@noalloc`",
                    );
                }
            }
        }
        if !lt.is_dyn() && !self.is_place(lhs) {
            self.diags.push(
                Diagnostic::error(
                    codes::BAD_ASSIGN_TARGET,
                    lhs.span,
                    "invalid assignment target",
                )
                .with_label("not assignable")
                .with_help("assign to a variable, a field, or an indexed element"),
            );
        }
        let Some(rhs) = rhs else {
            return;
        };
        if op == "=" {
            let expected = if lt.is_dyn() { None } else { Some(&lt) };
            let rt = self.check_expr_expected(rhs, expected);
            if !lt.is_dyn() && !lt.is_unknown() && !assignable(&lt, &rt) {
                self.diags.push(
                    Diagnostic::error(
                        codes::ASSIGN_TYPE,
                        rhs.span,
                        format!(
                            "cannot assign a value of type `{}` to a place of type `{}`",
                            rt.name(),
                            lt.name()
                        ),
                    )
                    .with_label("type mismatch"),
                );
            }
        } else {
            let base_op = op.trim_end_matches('=');
            let rt = self.check_expr(rhs);
            let res = self.binary_op(base_op, &lt, &rt, node.span);
            if !res.is_dyn() && !res.is_unknown() && !assignable(&lt, &res) {
                self.diags.push(
                    Diagnostic::error(
                        codes::ASSIGN_TYPE,
                        node.span,
                        format!(
                            "cannot assign a value of type `{}` to a place of type `{}`",
                            res.name(),
                            lt.name()
                        ),
                    )
                    .with_label("type mismatch"),
                );
            }
        }
    }

    // ----------------------------------------------------------- patterns --

    fn bind_pattern(&mut self, pat: &Node, ty: &Ty) {
        match pat.kind {
            NodeKind::PatWildcard
            | NodeKind::PatRest
            | NodeKind::PatLiteral
            | NodeKind::PatRange
            | NodeKind::PatNegInt
            | NodeKind::PatPayload => {}
            NodeKind::PatBinding => {
                if let Some(name) = first_ident(pat, self.src) {
                    if name != "_" {
                        self.define(&name, ty.clone());
                    }
                }
                if let Some(sub) = first_node(pat).filter(|n| is_pattern_node(n.kind)) {
                    self.bind_pattern(sub, ty);
                }
            }
            NodeKind::PatTuple => {
                let elems: Vec<Ty> = match ty {
                    Ty::Tuple(ts) => ts.clone(),
                    _ => Vec::new(),
                };
                let subs: Vec<&Node> = child_nodes(pat)
                    .into_iter()
                    .filter(|n| is_pattern_node(n.kind))
                    .collect();
                let rest_pos = subs.iter().position(|s| s.kind == NodeKind::PatRest);
                for (i, sub) in subs.iter().enumerate() {
                    let st = match rest_pos {
                        Some(r) if i > r => {
                            let from_end = subs.len() - i;
                            if elems.len() >= from_end {
                                elems[elems.len() - from_end].clone()
                            } else {
                                Ty::Dyn
                            }
                        }
                        _ => elems.get(i).cloned().unwrap_or(Ty::Dyn),
                    };
                    self.bind_pattern(sub, &st);
                }
            }
            NodeKind::PatSlice => {
                let elem = ty.iter_elem().unwrap_or(Ty::Dyn);
                for sub in child_nodes(pat)
                    .into_iter()
                    .filter(|n| is_pattern_node(n.kind))
                {
                    self.bind_pattern(sub, &elem);
                }
            }
            NodeKind::PatOr => {
                for alt in child_nodes(pat)
                    .into_iter()
                    .filter(|n| is_pattern_node(n.kind))
                {
                    self.bind_pattern(alt, ty);
                }
            }
            NodeKind::PatPath => self.bind_path_pattern(pat, ty),
            NodeKind::PatStruct => self.bind_struct_pattern(pat, ty),
            _ => {}
        }
    }

    /// Bindings and validation for a `Path` or `Path(..)` pattern.
    fn bind_path_pattern(&mut self, pat: &Node, ty: &Ty) {
        let names = path_seg_names(pat, self.src);
        if names.is_empty() {
            return;
        }
        let last = names[names.len() - 1].clone();
        let payload = node_of(pat, NodeKind::PatPayload);
        if names.len() == 1 && payload.is_none() {
            // A unit variant of the scrutinee's enum, or a fresh binding.
            if let Ty::Enum(en, _) = ty {
                if let Some(v) = self.index.variant(en, &last).cloned() {
                    self.bind_variant_payload(pat, &v, en, ty);
                    return;
                }
            }
            if last != "_" {
                self.define(&last, ty.clone());
            }
            return;
        }
        // Qualified or with payload: must name a variant.
        let (enum_name, _variant) = if names.len() >= 2 {
            (names[0].clone(), last.clone())
        } else if let Ty::Enum(en, _) = ty {
            (en.clone(), last.clone())
        } else {
            match self.index.find_variant_any(&last) {
                Some((en, _)) => (en, last.clone()),
                None => {
                    self.diags.push(
                        Diagnostic::error(
                            codes::UNKNOWN_VARIANT,
                            pat.span,
                            format!("unknown variant `{}`", last),
                        )
                        .with_label("not a known variant"),
                    );
                    return;
                }
            }
        };
        let Some(def) = self.index.enums.get(&enum_name).cloned() else {
            if self.index.imports.dynamic || self.index.imports.glob {
                return;
            }
            self.diags.push(
                Diagnostic::error(
                    codes::UNKNOWN_VARIANT,
                    pat.span,
                    format!("unknown variant `{}::{}`", enum_name, last),
                )
                .with_label("no such enum"),
            );
            return;
        };
        match def.variants.iter().find(|v| v.name == last).cloned() {
            Some(v) => self.bind_variant_payload(pat, &v, &enum_name, ty),
            None => {
                let list = def
                    .variants
                    .iter()
                    .map(|v| format!("`{}`", v.name))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.diags.push(
                    Diagnostic::error(
                        codes::UNKNOWN_VARIANT,
                        pat.span,
                        format!("enum `{}` has no variant `{}`", enum_name, last),
                    )
                    .with_label("unknown variant")
                    .with_help(format!("available variants: {}", list)),
                );
            }
        }
    }

    /// Binds the subpatterns of a variant pattern to the variant's fields.
    fn bind_variant_payload(&mut self, pat: &Node, v: &VariantDef, enum_name: &str, ty: &Ty) {
        let payload = node_of(pat, NodeKind::PatPayload);
        let bindings: HashMap<String, Ty> = match ty {
            Ty::Enum(en, args) if en == enum_name => {
                let def = self.index.enums.get(enum_name);
                let mut b = HashMap::new();
                if let Some(def) = def {
                    for (p, a) in def.type_params.iter().zip(args.iter()) {
                        b.insert(p.clone(), a.clone());
                    }
                }
                b
            }
            _ => HashMap::new(),
        };
        let fields: Vec<FieldDef> = match &v.kind {
            VariantKind::Unit => Vec::new(),
            VariantKind::Tuple(fs) | VariantKind::Struct(fs) => fs.clone(),
        };
        let Some(payload) = payload else {
            return;
        };
        let subs: Vec<&Node> = child_nodes(payload)
            .into_iter()
            .filter(|n| is_pattern_node(n.kind))
            .collect();
        match &v.kind {
            VariantKind::Struct(_) => {
                for fp in &subs {
                    if fp.kind == NodeKind::FieldPattern {
                        let fname = first_ident(fp, self.src).unwrap_or_default();
                        let fty = fields
                            .iter()
                            .find(|f| f.name == fname)
                            .map(|f| f.ty.substitute(&bindings))
                            .unwrap_or(Ty::Dyn);
                        match child_nodes(fp)
                            .into_iter()
                            .find(|n| is_pattern_node(n.kind))
                        {
                            Some(sub) => self.bind_pattern(sub, &fty),
                            None => {
                                if !fname.is_empty() {
                                    self.define(&fname, fty);
                                }
                            }
                        }
                    } else if fp.kind == NodeKind::PatRest {
                        continue;
                    } else {
                        self.bind_pattern(fp, &Ty::Dyn);
                    }
                }
            }
            _ => {
                let rest_pos = subs.iter().position(|s| s.kind == NodeKind::PatRest);
                for (i, sub) in subs.iter().enumerate() {
                    let st = match rest_pos {
                        Some(r) if i > r => {
                            let from_end = subs.len() - i;
                            if fields.len() >= from_end {
                                fields[fields.len() - from_end].ty.substitute(&bindings)
                            } else {
                                Ty::Dyn
                            }
                        }
                        _ => fields
                            .get(i)
                            .map(|f| f.ty.substitute(&bindings))
                            .unwrap_or(Ty::Dyn),
                    };
                    self.bind_pattern(sub, &st);
                }
            }
        }
    }

    /// Bindings and validation for a `Point { x, y }` / `Enum::Variant { r }`
    /// pattern.
    fn bind_struct_pattern(&mut self, pat: &Node, ty: &Ty) {
        let names = path_seg_names(pat, self.src);
        let last = names.last().cloned().unwrap_or_default();
        let mut fields: Vec<FieldDef> = Vec::new();
        let mut bindings: HashMap<String, Ty> = HashMap::new();
        let mut known = false;
        if names.len() >= 2 {
            let enum_name = names[0].clone();
            if let Some(def) = self.index.enums.get(&enum_name).cloned() {
                if let Some(v) = def.variants.iter().find(|v| v.name == last).cloned() {
                    match &v.kind {
                        VariantKind::Struct(fs) | VariantKind::Tuple(fs) => fields = fs.clone(),
                        VariantKind::Unit => {}
                    }
                    if let Ty::Enum(en, args) = ty {
                        if en == &enum_name {
                            for (p, a) in def.type_params.iter().zip(args.iter()) {
                                bindings.insert(p.clone(), a.clone());
                            }
                        }
                    }
                    known = true;
                } else {
                    let list = def
                        .variants
                        .iter()
                        .map(|v| format!("`{}`", v.name))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.diags.push(
                        Diagnostic::error(
                            codes::UNKNOWN_VARIANT,
                            pat.span,
                            format!("enum `{}` has no variant `{}`", enum_name, last),
                        )
                        .with_label("unknown variant")
                        .with_help(format!("available variants: {}", list)),
                    );
                    known = true;
                }
            }
        } else if let Ty::Enum(en, args) = ty {
            if let Some(def) = self.index.enums.get(en).cloned() {
                if let Some(v) = def.variants.iter().find(|v| v.name == last).cloned() {
                    match &v.kind {
                        VariantKind::Struct(fs) | VariantKind::Tuple(fs) => fields = fs.clone(),
                        VariantKind::Unit => {}
                    }
                    for (p, a) in def.type_params.iter().zip(args.iter()) {
                        bindings.insert(p.clone(), a.clone());
                    }
                    known = true;
                }
            }
        }
        if !known {
            if let Ty::Struct(sname, args) = ty {
                if let Some(def) = self.index.structs.get(sname).cloned() {
                    if names.len() == 1 && def.name != last && !def.name.is_empty() {
                        // A struct pattern must name the scrutinee's struct.
                        self.diags.push(
                            Diagnostic::error(
                                codes::UNKNOWN_TYPE,
                                pat.span,
                                format!(
                                    "pattern names struct `{}`, but the value has type `{}`",
                                    last,
                                    ty.name()
                                ),
                            )
                            .with_label("wrong struct"),
                        );
                    }
                    fields = def.fields.clone();
                    for (p, a) in def.type_params.iter().zip(args.iter()) {
                        bindings.insert(p.clone(), a.clone());
                    }
                    known = true;
                }
            }
        }
        for fp in child_nodes(pat) {
            match fp.kind {
                NodeKind::PatRest => continue,
                NodeKind::FieldPattern => {
                    let fname = first_ident(fp, self.src).unwrap_or_default();
                    let sub = child_nodes(fp)
                        .into_iter()
                        .find(|n| is_pattern_node(n.kind));
                    let fty = match fields.iter().find(|f| f.name == fname) {
                        Some(f) => f.ty.substitute(&bindings),
                        None => {
                            if known && !fields.is_empty() {
                                let list = fields
                                    .iter()
                                    .map(|f| f.name.clone())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                self.diags.push(
                                    Diagnostic::error(
                                        codes::UNKNOWN_FIELD,
                                        fp.span,
                                        format!("no field `{}` in this pattern", fname),
                                    )
                                    .with_label("unknown field")
                                    .with_help(format!("available fields: {}", list)),
                                );
                            }
                            Ty::Dyn
                        }
                    };
                    match sub {
                        Some(sub) => self.bind_pattern(sub, &fty),
                        None => {
                            if !fname.is_empty() {
                                self.define(&fname, fty);
                            }
                        }
                    }
                }
                k if is_pattern_node(k) => self.bind_pattern(fp, &Ty::Dyn),
                _ => {}
            }
        }
    }
}


// ---------------------------------------------------------------------------
// Expressions
// ---------------------------------------------------------------------------

/// How a `match` arm covers the scrutinee.
enum Cover {
    /// Covers every value (wildcard, binding, irrefutable pattern).
    All,
    /// Covers the listed enum variants.
    Variants(Vec<String>),
    /// Covers nothing (a literal or guarded case).
    Nothing,
}

impl<'a> Checker<'a> {
    fn check_expr_expected(&mut self, node: &Node, expected: Option<&Ty>) -> Ty {
        if node.kind == NodeKind::ExprClosure {
            let params = expected.and_then(|e| match e {
                Ty::Fn(ps, _) => Some(ps.clone()),
                _ => None,
            });
            return self.check_closure(node, params);
        }
        self.check_expr(node)
    }

    fn check_expr(&mut self, node: &Node) -> Ty {
        self.checked_exprs += 1;
        match node.kind {
            NodeKind::LitInt => Ty::IntLit,
            NodeKind::LitFloat => Ty::FloatLit,
            NodeKind::LitBool => Ty::Bool,
            NodeKind::LitChar => Ty::Char,
            NodeKind::LitNull => Ty::Null,
            NodeKind::LitRawStr => Ty::Str,
            NodeKind::LitStr | NodeKind::StrInterp => {
                let mut interpolated = node.kind == NodeKind::StrInterp;
                for n in child_nodes(node) {
                    if n.kind == NodeKind::StrInterp {
                        interpolated = true;
                        for e in child_nodes(n) {
                            if is_expr_node(e.kind) {
                                self.check_expr(e);
                            }
                        }
                    }
                }
                if interpolated {
                    self.noalloc_violation(
                        node.span,
                        "string interpolation formats its parts into a new `String` on the heap",
                        "print or compare the parts separately, or remove `@noalloc`",
                    );
                }
                Ty::Str
            }
            NodeKind::ExprPath => self.check_path_value(node),
            NodeKind::EnumShorthand => Ty::Dyn,
            NodeKind::ExprParen => first_node(node)
                .filter(|n| is_expr_node(n.kind))
                .map(|n| self.check_expr(n))
                .unwrap_or(Ty::Dyn),
            NodeKind::ExprTuple => {
                let mut ts = Vec::new();
                for e in child_nodes(node) {
                    if is_expr_node(e.kind) {
                        ts.push(self.check_expr(e));
                    }
                }
                if ts.is_empty() {
                    Ty::Unit
                } else {
                    Ty::Tuple(ts)
                }
            }
            NodeKind::ExprArray => {
                self.noalloc_violation(
                    node.span,
                    "a list literal builds a `List<T>` on the heap",
                    "use a fixed-size array literal `[value; n]` (`Array<T, N>`), or remove `@noalloc`",
                );
                let mut joined: Option<Ty> = None;
                for e in child_nodes(node) {
                    if is_expr_node(e.kind) {
                        let t = self.check_expr(e);
                        joined = Some(match joined {
                            Some(prev) => join(&prev, &t),
                            None => t,
                        });
                    }
                }
                Ty::list(joined.unwrap_or(Ty::Dyn))
            }
            NodeKind::ExprArrayRepeat => {
                let kids: Vec<&Node> = child_nodes(node)
                    .into_iter()
                    .filter(|n| is_expr_node(n.kind))
                    .collect();
                let elem = kids
                    .first()
                    .map(|e| self.check_expr(e))
                    .unwrap_or(Ty::Dyn);
                if let Some(count) = kids.get(1) {
                    let ct = self.check_expr(count);
                    if !ct.is_dyn() && !ct.is_unknown() && !ct.is_int_like() {
                        self.diags.push(
                            Diagnostic::error(
                                codes::ARG_TYPE,
                                count.span,
                                format!(
                                    "array repeat count must be `Int`, found `{}`",
                                    ct.name()
                                ),
                            )
                            .with_label("not an Int"),
                        );
                    }
                }
                Ty::Array(Box::new(elem), None)
            }
            NodeKind::ExprBlock => block_of(node)
                .map(|b| self.check_block(b))
                .unwrap_or(Ty::Dyn),
            NodeKind::ExprIf => self.check_if(node),
            NodeKind::ExprMatch => self.check_match(node),
            NodeKind::ExprWhile => self.check_while(node),
            NodeKind::ExprFor => self.check_for(node),
            NodeKind::ExprLoop => self.check_loop(node),
            NodeKind::ExprLabeled => child_nodes(node)
                .into_iter()
                .find(|n| {
                    matches!(
                        n.kind,
                        NodeKind::ExprWhile | NodeKind::ExprFor | NodeKind::ExprLoop
                    )
                })
                .map(|n| self.check_expr(n))
                .unwrap_or(Ty::Dyn),
            NodeKind::ExprParFor => self.check_par_for(node),
            NodeKind::ExprClosure => self.check_closure(node, None),
            NodeKind::ExprUnsafe | NodeKind::ExprRegion => {
                if node.kind == NodeKind::ExprUnsafe {
                    self.noalloc_violation(
                        node.span,
                        "`unsafe` may call the allocator or foreign code, which `@noalloc` cannot prove absent",
                        "move the `unsafe` block into a helper and remove `@noalloc`, or remove `unsafe`",
                    );
                    self.grad_violation(
                        node.span,
                        "`unsafe` code cannot be differentiated",
                        "move the `unsafe` block out of the `with grad` function, or remove `grad`",
                    );
                } else {
                    self.noalloc_violation(
                        node.span,
                        "a `region` block owns an arena on the heap",
                        "remove the `region` block or remove `@noalloc`",
                    );
                }
                block_of(node)
                    .map(|b| self.check_block(b))
                    .unwrap_or(Ty::Dyn)
            }
            NodeKind::ExprReturn => self.check_return(node),
            NodeKind::ExprBreak => self.check_break(node),
            NodeKind::ExprContinue => {
                if !self.in_loop() {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BREAK_OUTSIDE_LOOP,
                            node.span,
                            "`continue` outside of a loop",
                        )
                        .with_label("not inside a loop"),
                    );
                }
                Ty::Never
            }
            NodeKind::ExprSelf => {
                if let Some(t) = self.lookup("self") {
                    t
                } else if let Some(t) = self.fn_self_ty() {
                    t
                } else {
                    self.err_help(
                        codes::UNDEFINED_VAR,
                        node.span,
                        "`self` is only available inside a method",
                        "add a `self` parameter to the function or use a named variable",
                    )
                }
            }
            NodeKind::ExprBinary => self.check_binary(node),
            NodeKind::ExprUnary => self.check_unary(node),
            NodeKind::ExprRange => self.check_range(node),
            NodeKind::ExprField => self.check_field(node),
            NodeKind::ExprTupleIndex => self.check_tuple_index(node),
            NodeKind::ExprPathAccess => self.check_path_access(node),
            NodeKind::ExprTurbofish => {
                if let Some(g) = node_of(node, NodeKind::GenericArgs) {
                    for tn in child_nodes(g) {
                        if is_type_node(tn.kind) {
                            self.resolve_type(tn);
                        }
                    }
                }
                first_node(node)
                    .filter(|n| is_expr_node(n.kind))
                    .map(|n| self.check_expr(n))
                    .unwrap_or(Ty::Dyn)
            }
            NodeKind::ExprCall => self.check_call(node),
            NodeKind::ExprIndex => self.check_index(node),
            NodeKind::ExprTry => self.check_try(node),
            NodeKind::ExprStructLit => self.check_struct_lit(node),
            _ => Ty::Dyn,
        }
    }

    fn check_condition(&mut self, cond: &Node, expect_bool: bool) {
        let kids: Vec<&Node> = child_nodes(cond)
            .into_iter()
            .filter(|n| is_pattern_node(n.kind) || is_expr_node(n.kind))
            .collect();
        if has_token_text(cond, self.src, "let") {
            let pat = kids.iter().find(|n| is_pattern_node(n.kind));
            let expr = kids.iter().find(|n| is_expr_node(n.kind));
            let ty = expr.map(|e| self.check_expr(e)).unwrap_or(Ty::Dyn);
            if let Some(p) = pat {
                self.bind_pattern(p, &ty);
            }
            return;
        }
        if let Some(e) = kids.first() {
            let ty = self.check_expr(e);
            if expect_bool
                && !ty.is_dyn()
                && !ty.is_unknown()
                && !matches!(ty, Ty::Interface(_))
                && ty != Ty::Bool
            {
                self.diags.push(
                    Diagnostic::error(
                        codes::CONDITION_TYPE,
                        e.span,
                        format!("condition must be `Bool`, found `{}`", ty.name()),
                    )
                    .with_label("not a Bool")
                    .with_help("compare explicitly, for example `x != 0`"),
                );
            }
        }
    }

    fn check_if(&mut self, node: &Node) -> Ty {
        let cond = node_of(node, NodeKind::Condition);
        let then_block = block_of(node);
        let else_branch = node_of(node, NodeKind::ElseBranch);
        let mut then_ty = Ty::Unit;
        self.push_scope();
        if let Some(c) = cond {
            self.check_condition(c, true);
        }
        if let Some(b) = then_block {
            then_ty = self.check_block(b);
        }
        self.pop_scope();
        match else_branch {
            Some(eb) => {
                let else_ty = if let Some(inner) = node_of(eb, NodeKind::ExprIf) {
                    self.check_expr(inner)
                } else if let Some(b) = block_of(eb) {
                    self.check_block(b)
                } else {
                    Ty::Dyn
                };
                if !self.discard_value && !compatible(&then_ty, &else_ty) {
                    let then_name = normalize_literal(&then_ty).name();
                    let else_name = normalize_literal(&else_ty).name();
                    self.diags.push(
                        Diagnostic::error(
                            codes::BRANCH_TYPE,
                            node.span,
                            format!(
                                "`if` and `else` branches have incompatible types `{}` and `{}`",
                                then_name, else_name
                            ),
                        )
                        .with_label("branches disagree")
                        .with_help(
                            "make both branches produce the same type, or annotate the binding with `Any`",
                        ),
                    );
                }
                join(&then_ty, &else_ty)
            }
            None => Ty::Unit,
        }
    }

    fn check_while(&mut self, node: &Node) -> Ty {
        let cond = node_of(node, NodeKind::Condition);
        let block = block_of(node);
        self.push_scope();
        if let Some(c) = cond {
            self.check_condition(c, true);
        }
        self.loops.push(None);
        if let Some(b) = block {
            self.check_body_block(b);
        }
        self.loops.pop();
        self.pop_scope();
        Ty::Unit
    }

    fn check_for(&mut self, node: &Node) -> Ty {
        let kids: Vec<&Node> = child_nodes(node);
        let pat = kids.iter().find(|n| is_pattern_node(n.kind)).copied();
        let iterable = kids
            .iter()
            .find(|n| is_expr_node(n.kind))
            .copied();
        let block = block_of(node);
        let iter_ty = iterable.map(|e| self.check_expr(e)).unwrap_or(Ty::Dyn);
        let elem = match iter_ty.iter_elem() {
            Some(e) => e,
            None => {
                if !iter_ty.is_dyn()
                    && !iter_ty.is_unknown()
                    && !matches!(iter_ty, Ty::Interface(_))
                {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            iterable.map(|e| e.span).unwrap_or(node.span),
                            format!("cannot iterate over a value of type `{}`", iter_ty.name()),
                        )
                        .with_label("not iterable")
                        .with_help("iterate over a list, array, set, map, range, string, or iterator"),
                    );
                }
                Ty::Dyn
            }
        };
        self.push_scope();
        if let Some(p) = pat {
            self.bind_pattern(p, &elem);
        }
        self.loops.push(None);
        if let Some(b) = block {
            self.check_body_block(b);
        }
        self.loops.pop();
        self.pop_scope();
        Ty::Unit
    }

    fn check_loop(&mut self, node: &Node) -> Ty {
        self.loops.push(None);
        if let Some(b) = block_of(node) {
            self.check_body_block(b);
        }
        let break_ty = self.loops.pop().flatten();
        break_ty.unwrap_or(Ty::Never)
    }

    fn check_par_for(&mut self, node: &Node) -> Ty {
        self.noalloc_violation(
            node.span,
            "`par for` hands work to a task runtime, which allocates on the heap",
            "use a plain `for` loop, or remove `@noalloc`",
        );
        self.push_scope();
        for bind in nodes_of(node, NodeKind::ParBind) {
            let pat = child_nodes(bind)
                .into_iter()
                .find(|n| is_pattern_node(n.kind));
            let expr = child_nodes(bind)
                .into_iter()
                .find(|n| is_expr_node(n.kind));
            let iter_ty = expr.map(|e| self.check_expr(e)).unwrap_or(Ty::Dyn);
            let elem = iter_ty.iter_elem().unwrap_or(Ty::Dyn);
            if let Some(p) = pat {
                self.bind_pattern(p, &elem);
            }
        }
        if let Some(rc) = node_of(node, NodeKind::ReduceClause) {
            for e in child_nodes(rc) {
                if is_expr_node(e.kind) {
                    self.check_expr(e);
                }
            }
        }
        self.loops.push(None);
        if let Some(b) = block_of(node) {
            self.check_body_block(b);
        }
        self.loops.pop();
        self.pop_scope();
        Ty::Dyn
    }

    fn check_return(&mut self, node: &Node) -> Ty {
        let value = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        if self.fn_stack.is_empty() {
            if let Some(e) = value {
                self.check_expr(e);
            }
            return self.err(
                codes::RETURN_OUTSIDE_FN,
                node.span,
                "`return` outside of a function",
            );
        }
        let ret = self.fn_ret();
        let ret_ignored = self.fn_ret_ignored();
        match value {
            Some(e) => {
                let expected = if ret_ignored { None } else { ret.clone() };
                let vt = self.check_expr_expected(e, expected.as_ref());
                if let Some(r) = &ret {
                    if !ret_ignored
                        && !r.is_dyn()
                        && !matches!(r, Ty::Param(_))
                        && !assignable(r, &vt)
                    {
                        self.diags.push(
                            Diagnostic::error(
                                codes::RETURN_TYPE,
                                e.span,
                                format!(
                                    "returned value has type `{}`, but the function returns `{}`",
                                    vt.name(),
                                    r.name()
                                ),
                            )
                            .with_label("return type mismatch"),
                        );
                    }
                }
            }
            None => {
                if let Some(r) = &ret {
                    if !r.is_dyn() && !matches!(r, Ty::Param(_)) && !assignable(r, &Ty::Unit) {
                        self.diags.push(
                            Diagnostic::error(
                                codes::RETURN_TYPE,
                                node.span,
                                format!(
                                    "`return` has no value, but the function returns `{}`",
                                    r.name()
                                ),
                            )
                            .with_label("missing return value"),
                        );
                    }
                }
            }
        }
        Ty::Never
    }

    fn check_break(&mut self, node: &Node) -> Ty {
        let value = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let vt = value
            .map(|e| self.check_expr(e))
            .unwrap_or(Ty::Unit);
        if !self.in_loop() {
            return self.err(
                codes::BREAK_OUTSIDE_LOOP,
                node.span,
                "`break` outside of a loop",
            );
        }
        if let Some(slot) = self.loops.last_mut() {
            let merged = match slot.take() {
                Some(prev) => join(&prev, &vt),
                None => vt,
            };
            *slot = Some(merged);
        }
        Ty::Never
    }

    fn check_unary(&mut self, node: &Node) -> Ty {
        let op = tokens(node)
            .first()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let operand = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let t = operand
            .map(|o| self.check_expr(o))
            .unwrap_or(Ty::Dyn);
        let unknown = t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_));
        match op.as_str() {
            "-" | "+" => {
                if unknown || t.is_numeric() {
                    t
                } else {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            node.span,
                            format!("unary `{}` requires a number, found `{}`", op, t.name()),
                        )
                        .with_label("invalid operand"),
                    );
                    Ty::Error
                }
            }
            "!" => {
                if !unknown && t != Ty::Bool {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            node.span,
                            format!("operator `!` requires a `Bool`, found `{}`", t.name()),
                        )
                        .with_label("invalid operand"),
                    );
                }
                Ty::Bool
            }
            "*" => match &t {
                Ty::Ptr(inner) => (**inner).clone(),
                _ if unknown => Ty::Dyn,
                other => {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            node.span,
                            format!("cannot dereference a value of type `{}`", other.name()),
                        )
                        .with_label("not a pointer"),
                    );
                    Ty::Error
                }
            },
            "~" => {
                if !unknown && !t.is_int_like() {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            node.span,
                            format!("operator `~` requires an integer, found `{}`", t.name()),
                        )
                        .with_label("invalid operand"),
                    );
                }
                if t.is_int_like() {
                    t
                } else {
                    Ty::Int
                }
            }
            // `&x` (borrow) and `x.await` keep the operand type.
            _ => t,
        }
    }

    fn check_range(&mut self, node: &Node) -> Ty {
        let kids: Vec<&Node> = child_nodes(node)
            .into_iter()
            .filter(|n| is_expr_node(n.kind))
            .collect();
        let lt = kids.first().map(|e| self.check_expr(e));
        let rt = kids.get(1).map(|e| self.check_expr(e));
        let elem = match (lt, rt) {
            (Some(a), Some(b)) => join(&a, &b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => Ty::Dyn,
        };
        Ty::range(elem)
    }

    fn check_binary(&mut self, node: &Node) -> Ty {
        let kids: Vec<&Node> = child_nodes(node)
            .into_iter()
            .filter(|n| is_expr_node(n.kind))
            .collect();
        let op = tokens(node)
            .first()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let lt = kids
            .first()
            .map(|e| self.check_expr(e))
            .unwrap_or(Ty::Dyn);
        let rt = kids
            .get(1)
            .map(|e| self.check_expr(e))
            .unwrap_or(Ty::Dyn);
        self.binary_op(&op, &lt, &rt, node.span)
    }

    fn binary_op(&mut self, op: &str, lt: &Ty, rt: &Ty, span: Span) -> Ty {
        let l_unk = lt.is_dyn() || lt.is_unknown() || matches!(lt, Ty::Interface(_));
        let r_unk = rt.is_dyn() || rt.is_unknown() || matches!(rt, Ty::Interface(_));
        match op {
            "&&" | "||" => {
                let bad = (!l_unk && *lt != Ty::Bool) || (!r_unk && *rt != Ty::Bool);
                if bad {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            span,
                            format!(
                                "operator `{}` requires `Bool` operands, found `{}` and `{}`",
                                op,
                                lt.name(),
                                rt.name()
                            ),
                        )
                        .with_label("invalid operands"),
                    );
                }
                Ty::Bool
            }
            "==" | "!=" => {
                if l_unk || r_unk {
                    return Ty::Bool;
                }
                if lt.is_numeric() && rt.is_numeric() {
                    return Ty::Bool;
                }
                let ok = assignable(lt, rt) || assignable(rt, lt) || same_kind(lt, rt);
                if !ok {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            span,
                            format!(
                                "cannot compare `{}` with `{}` using `{}`",
                                lt.name(),
                                rt.name(),
                                op
                            ),
                        )
                        .with_label("incompatible operands")
                        .with_help("both sides must have the same type"),
                    );
                }
                Ty::Bool
            }
            "<" | "<=" | ">" | ">=" => {
                if l_unk || r_unk {
                    return Ty::Bool;
                }
                let ok = (lt.is_numeric() && rt.is_numeric())
                    || same_kind(lt, rt)
                    || (matches!(lt, Ty::Char) && matches!(rt, Ty::Char));
                if !ok {
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OPERAND,
                            span,
                            format!(
                                "cannot compare `{}` and `{}` with `{}`",
                                lt.name(),
                                rt.name(),
                                op
                            ),
                        )
                        .with_label("incompatible operands"),
                    );
                }
                Ty::Bool
            }
            "&" | "|" | "^" => {
                if l_unk || r_unk {
                    return Ty::Dyn;
                }
                if matches!(lt, Ty::Bool) && matches!(rt, Ty::Bool) {
                    return Ty::Bool;
                }
                if lt.is_int_like() && rt.is_int_like() {
                    return int_result(lt, rt);
                }
                self.diags.push(
                    Diagnostic::error(
                        codes::BAD_OPERAND,
                        span,
                        format!(
                            "operator `{}` requires integer or `Bool` operands, found `{}` and `{}`",
                            op,
                            lt.name(),
                            rt.name()
                        ),
                    )
                    .with_label("invalid operands"),
                );
                Ty::Error
            }
            "<<" | ">>" => {
                if l_unk || r_unk {
                    return Ty::Dyn;
                }
                if lt.is_int_like() && rt.is_int_like() {
                    return int_result(lt, rt);
                }
                self.diags.push(
                    Diagnostic::error(
                        codes::BAD_OPERAND,
                        span,
                        format!(
                            "operator `{}` requires integer operands, found `{}` and `{}`",
                            op,
                            lt.name(),
                            rt.name()
                        ),
                    )
                    .with_label("invalid operands"),
                );
                Ty::Error
            }
            "+" | "-" | "*" | "/" | "%" => {
                if op == "+"
                    && self.in_noalloc()
                    && (matches!(lt, Ty::Str | Ty::StrView)
                        || matches!(rt, Ty::Str | Ty::StrView))
                {
                    // Reported before the unknown-operand check, because one
                    // side may be `Any` and the concatenation is still real.
                    self.noalloc_violation(
                        span,
                        "string concatenation with `+` builds a new `String` on the heap",
                        "write into a caller-provided buffer, or remove `@noalloc`",
                    );
                    return Ty::Error;
                }
                if l_unk || r_unk {
                    return Ty::Dyn;
                }
                if lt.is_numeric() && rt.is_numeric() {
                    // The interpreter promotes mixed `Int`/`Float` arithmetic to
                    // `Float`; mirror that here.
                    if lt.is_int_like() && rt.is_int_like() {
                        return int_result(lt, rt);
                    }
                    return float_result(lt, rt);
                }
                if op == "+"
                    && (matches!(lt, Ty::Str | Ty::StrView)
                        || matches!(rt, Ty::Str | Ty::StrView))
                {
                    return self.err_help(
                        codes::BAD_OPERAND,
                        span,
                        format!(
                            "operator `+` is not defined for `{}` and `{}`",
                            lt.name(),
                            rt.name()
                        ),
                        "use string interpolation (\"{a}{b}\") or a `StringBuilder`",
                    );
                }
                self.diags.push(
                    Diagnostic::error(
                        codes::BAD_OPERAND,
                        span,
                        format!(
                            "operator `{}` cannot be applied to `{}` and `{}`",
                            op,
                            lt.name(),
                            rt.name()
                        ),
                    )
                    .with_label("invalid operands"),
                );
                Ty::Error
            }
            _ => Ty::Dyn,
        }
    }

    // -------------------------------------------------------------- match --

    fn check_match(&mut self, node: &Node) -> Ty {
        let scrutinee = first_node(node).filter(|n| is_expr_node(n.kind));
        let scrut_ty = scrutinee
            .map(|s| self.check_expr(s))
            .unwrap_or(Ty::Dyn);
        let mut result: Option<Ty> = None;
        let mut patterns: Vec<&Node> = Vec::new();
        for arm in nodes_of(node, NodeKind::MatchArm) {
            let pat = child_nodes(arm)
                .into_iter()
                .find(|n| is_pattern_node(n.kind));
            let exprs: Vec<&Node> = child_nodes(arm)
                .into_iter()
                .filter(|n| is_expr_node(n.kind))
                .collect();
            let (guard, body) = if exprs.len() >= 2 {
                (Some(exprs[0]), Some(exprs[exprs.len() - 1]))
            } else {
                (None, exprs.last().copied())
            };
            self.push_scope();
            if let Some(p) = pat {
                self.bind_pattern(p, &scrut_ty);
                patterns.push(p);
            }
            if let Some(g) = guard {
                let gt = self.check_expr(g);
                if !gt.is_dyn() && !gt.is_unknown() && gt != Ty::Bool {
                    self.diags.push(
                        Diagnostic::error(
                            codes::CONDITION_TYPE,
                            g.span,
                            format!("match guard must be `Bool`, found `{}`", gt.name()),
                        )
                        .with_label("not a Bool"),
                    );
                }
            }
            let body_ty = body.map(|b| self.check_expr(b)).unwrap_or(Ty::Dyn);
            self.pop_scope();
            result = Some(match result {
                Some(prev) => {
                    if !self.discard_value && !compatible(&prev, &body_ty) {
                        let prev_name = normalize_literal(&prev).name();
                        let body_name = normalize_literal(&body_ty).name();
                        let span = body.map(|b| b.span).unwrap_or(arm.span);
                        self.diags.push(
                            Diagnostic::error(
                                codes::BRANCH_TYPE,
                                span,
                                format!(
                                    "match arm has type `{}`, but an earlier arm has type `{}`",
                                    body_name, prev_name
                                ),
                            )
                            .with_label("arms disagree")
                            .with_help("make every arm produce the same type"),
                        );
                    }
                    join(&prev, &body_ty)
                }
                None => body_ty,
            });
        }
        self.check_exhaustive(node, &scrut_ty, &patterns);
        result.unwrap_or(Ty::Unit)
    }

    fn check_exhaustive(&mut self, node: &Node, scrut: &Ty, patterns: &[&Node]) {
        if scrut.is_dyn() || scrut.is_unknown() || matches!(scrut, Ty::Interface(_)) {
            return;
        }
        let mut covered: Vec<String> = Vec::new();
        let mut has_all = false;
        for p in patterns {
            match self.cover_of(p, scrut) {
                Cover::All => has_all = true,
                Cover::Variants(vs) => covered.extend(vs),
                Cover::Nothing => {}
            }
        }
        if has_all {
            return;
        }
        match scrut {
            Ty::Enum(name, _) => {
                let Some(def) = self.index.enums.get(name).cloned() else {
                    return;
                };
                let missing: Vec<String> = def
                    .variants
                    .iter()
                    .filter(|v| !covered.contains(&v.name))
                    .map(|v| v.name.clone())
                    .collect();
                if !missing.is_empty() {
                    let list = missing
                        .iter()
                        .map(|m| format!("`{}`", m))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.diags.push(
                        Diagnostic::error(
                            codes::NON_EXHAUSTIVE,
                            node.span,
                            format!("non-exhaustive match: missing {}", list),
                        )
                        .with_label("not all cases are covered")
                        .with_help(format!(
                            "add an arm for {} or a wildcard `_` arm",
                            list
                        )),
                    );
                }
            }
            Ty::Bool => {
                let mut has_true = false;
                let mut has_false = false;
                for p in patterns {
                    collect_bool_literals(p, self.src, &mut has_true, &mut has_false);
                }
                if !(has_true && has_false) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::NON_EXHAUSTIVE,
                            node.span,
                            "non-exhaustive match on `Bool`: add arms for `true` and `false`, or a wildcard `_` arm",
                        )
                        .with_label("not all cases are covered"),
                    );
                }
            }
            _ => {
                let irrefutable = patterns.iter().any(|p| self.is_irrefutable(p, scrut));
                if !irrefutable {
                    self.diags.push(
                        Diagnostic::error(
                            codes::NON_EXHAUSTIVE,
                            node.span,
                            format!(
                                "non-exhaustive match on `{}`: add a wildcard `_` arm",
                                scrut.name()
                            ),
                        )
                        .with_label("not all cases are covered")
                        .with_help("a `_ => ...` arm covers every remaining value"),
                    );
                }
            }
        }
    }

    fn cover_of(&self, pat: &Node, ty: &Ty) -> Cover {
        match pat.kind {
            NodeKind::PatWildcard | NodeKind::PatRest => Cover::All,
            NodeKind::PatBinding => first_node(pat)
                .map(|s| self.cover_of(s, ty))
                .unwrap_or(Cover::All),
            NodeKind::PatOr => {
                let mut vs = Vec::new();
                for alt in child_nodes(pat) {
                    if !is_pattern_node(alt.kind) {
                        continue;
                    }
                    match self.cover_of(alt, ty) {
                        Cover::All => return Cover::All,
                        Cover::Variants(v) => vs.extend(v),
                        Cover::Nothing => {}
                    }
                }
                if vs.is_empty() {
                    Cover::Nothing
                } else {
                    Cover::Variants(vs)
                }
            }
            NodeKind::PatPath => {
                let names = path_seg_names(pat, self.src);
                let Some(last) = names.last() else {
                    return Cover::Nothing;
                };
                let has_payload = node_of(pat, NodeKind::PatPayload).is_some();
                if names.len() == 1 && !has_payload {
                    if let Ty::Enum(en, _) = ty {
                        if self.index.variant(en, last).is_some() {
                            return Cover::Variants(vec![last.clone()]);
                        }
                    }
                    // A plain name that is not a variant binds the value.
                    return Cover::All;
                }
                if let Ty::Enum(en, _) = ty {
                    if self.index.variant(en, last).is_some() {
                        return Cover::Variants(vec![last.clone()]);
                    }
                }
                if names.len() >= 2 && self.index.enums.contains_key(&names[0]) {
                    return Cover::Variants(vec![last.clone()]);
                }
                Cover::Nothing
            }
            NodeKind::PatStruct => {
                let names = path_seg_names(pat, self.src);
                let last = names.last().cloned().unwrap_or_default();
                if names.len() >= 2 {
                    return Cover::Variants(vec![last]);
                }
                if let Ty::Enum(en, _) = ty {
                    if self.index.variant(en, &last).is_some() {
                        return Cover::Variants(vec![last]);
                    }
                }
                if self.is_irrefutable(pat, ty) {
                    Cover::All
                } else {
                    Cover::Nothing
                }
            }
            _ => Cover::Nothing,
        }
    }

    fn is_irrefutable(&self, pat: &Node, ty: &Ty) -> bool {
        match pat.kind {
            NodeKind::PatWildcard | NodeKind::PatRest => true,
            NodeKind::PatBinding => first_node(pat)
                .map(|s| self.is_irrefutable(s, ty))
                .unwrap_or(true),
            NodeKind::PatOr => child_nodes(pat)
                .into_iter()
                .any(|alt| is_pattern_node(alt.kind) && self.is_irrefutable(alt, ty)),
            NodeKind::PatPath => {
                let names = path_seg_names(pat, self.src);
                let has_payload = node_of(pat, NodeKind::PatPayload).is_some();
                if names.len() == 1 && !has_payload {
                    if let Some(last) = names.last() {
                        if let Ty::Enum(en, _) = ty {
                            if self.index.variant(en, last).is_some() {
                                return false;
                            }
                        }
                    }
                    true
                } else {
                    false
                }
            }
            NodeKind::PatTuple => {
                let elem_tys: Vec<Ty> = match ty {
                    Ty::Tuple(ts) => ts.clone(),
                    _ => Vec::new(),
                };
                child_nodes(pat).into_iter().enumerate().all(|(i, sub)| {
                    if !is_pattern_node(sub.kind) || sub.kind == NodeKind::PatRest {
                        return true;
                    }
                    let sub_ty = elem_tys.get(i).cloned().unwrap_or(Ty::Dyn);
                    self.is_irrefutable(sub, &sub_ty)
                })
            }
            NodeKind::PatSlice => child_nodes(pat)
                .into_iter()
                .filter(|n| is_pattern_node(n.kind))
                .all(|n| n.kind == NodeKind::PatRest),
            NodeKind::PatStruct => self.struct_pattern_irrefutable(pat, ty),
            _ => false,
        }
    }

    fn struct_pattern_irrefutable(&self, pat: &Node, ty: &Ty) -> bool {
        let names = path_seg_names(pat, self.src);
        if names.len() >= 2 {
            return false;
        }
        let fields: Vec<FieldDef> = match ty {
            Ty::Struct(sname, _) => match self.index.structs.get(sname) {
                Some(def) => def.fields.clone(),
                None => return true,
            },
            Ty::Enum(_, _) => return false,
            _ => return true,
        };
        for fp in child_nodes(pat) {
            if fp.kind != NodeKind::FieldPattern {
                continue;
            }
            let sub = child_nodes(fp)
                .into_iter()
                .find(|n| is_pattern_node(n.kind));
            if let Some(sub) = sub {
                let fname = first_ident(fp, self.src).unwrap_or_default();
                let sub_ty = fields
                    .iter()
                    .find(|f| f.name == fname)
                    .map(|f| f.ty.clone())
                    .unwrap_or(Ty::Dyn);
                if !self.is_irrefutable(sub, &sub_ty) {
                    return false;
                }
            }
        }
        true
    }

    // ------------------------------------------------- fields and indexing --

    fn check_field(&mut self, node: &Node) -> Ty {
        let base = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let fname = tokens(node)
            .last()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let bt = base
            .map(|b| self.check_expr(b))
            .unwrap_or(Ty::Dyn);
        self.field_on(&bt, &fname, node.span)
    }

    fn field_on(&mut self, ty: &Ty, field: &str, span: Span) -> Ty {
        match ty {
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_) | Ty::Module) => {
                Ty::Dyn
            }
            Ty::Boxed(inner) | Ty::Shared(inner) => self.field_on(inner, field, span),
            Ty::Struct(name, args) => {
                let Some(def) = self.index.structs.get(name).cloned() else {
                    return Ty::Dyn;
                };
                match def.fields.iter().find(|f| f.name == field) {
                    Some(f) => {
                        let mut bindings = HashMap::new();
                        for (p, a) in def.type_params.iter().zip(args.iter()) {
                            bindings.insert(p.clone(), a.clone());
                        }
                        f.ty.substitute(&bindings)
                    }
                    None => {
                        let available = def
                            .fields
                            .iter()
                            .map(|f| f.name.clone())
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.diags.push(
                            Diagnostic::error(
                                codes::UNKNOWN_FIELD,
                                span,
                                format!("struct `{}` has no field `{}`", name, field),
                            )
                            .with_label("unknown field")
                            .with_help(format!("available fields: {}", available)),
                        );
                        Ty::Error
                    }
                }
            }
            other => {
                self.diags.push(
                    Diagnostic::error(
                        codes::UNKNOWN_FIELD,
                        span,
                        format!("type `{}` has no field `{}`", other.name(), field),
                    )
                    .with_label("unknown field"),
                );
                Ty::Error
            }
        }
    }

    fn check_tuple_index(&mut self, node: &Node) -> Ty {
        let base = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let text = tokens(node)
            .last()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let idx: usize = text
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0);
        let bt = base
            .map(|b| self.check_expr(b))
            .unwrap_or(Ty::Dyn);
        match &bt {
            Ty::Tuple(ts) => {
                if idx < ts.len() {
                    ts[idx].clone()
                } else {
                    self.diags.push(
                        Diagnostic::error(
                            codes::UNKNOWN_FIELD,
                            node.span,
                            format!(
                                "tuple index `{}` is out of bounds for `{}`",
                                idx,
                                bt.name()
                            ),
                        )
                        .with_label("no such element"),
                    );
                    Ty::Error
                }
            }
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_)) => Ty::Dyn,
            other => {
                self.diags.push(
                    Diagnostic::error(
                        codes::UNKNOWN_FIELD,
                        node.span,
                        format!(
                            "type `{}` has no tuple index `.{}`",
                            other.name(),
                            idx
                        ),
                    )
                    .with_label("not a tuple"),
                );
                Ty::Error
            }
        }
    }

    fn check_index(&mut self, node: &Node) -> Ty {
        let nodes: Vec<&Node> = child_nodes(node)
            .into_iter()
            .filter(|n| is_expr_node(n.kind))
            .collect();
        let Some(base) = nodes.first() else {
            return Ty::Dyn;
        };
        let mut cur = self.check_expr(base);
        let mut outer_base: Option<Ty> = None;
        for idx_node in nodes.iter().skip(1) {
            let idx_ty = self.check_expr(idx_node);
            outer_base = Some(cur.clone());
            cur = self.index_step(&cur, &idx_ty, idx_node.span, node.span);
        }
        self.last_index_base = outer_base;
        cur
    }

    fn index_step(&mut self, base: &Ty, idx: &Ty, idx_span: Span, span: Span) -> Ty {
        match base {
            Ty::List(t) | Ty::Array(t, _) => {
                if matches!(idx, Ty::Range(_)) {
                    Ty::list((**t).clone())
                } else {
                    (**t).clone()
                }
            }
            Ty::Map(_, v) => (**v).clone(),
            Ty::Tuple(_) => Ty::Dyn,
            Ty::Str | Ty::StrView => {
                self.diags.push(
                    Diagnostic::error(
                        codes::NOT_INDEXABLE,
                        span,
                        "String values cannot be indexed; use `.chars()` or `.slice(start, end)`",
                    )
                    .with_label("strings are indexed by character, not by byte"),
                );
                Ty::Error
            }
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_)) => Ty::Dyn,
            other => {
                let _ = idx_span;
                self.diags.push(
                    Diagnostic::error(
                        codes::NOT_INDEXABLE,
                        span,
                        format!("cannot index a value of type `{}`", other.name()),
                    )
                    .with_label("not indexable")
                    .with_help("indexing works on lists, arrays, maps, and tuples"),
                );
                Ty::Error
            }
        }
    }

    fn check_try(&mut self, node: &Node) -> Ty {
        let operand = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let ty = operand
            .map(|e| self.check_expr(e))
            .unwrap_or(Ty::Dyn);
        let value = match &ty {
            Ty::Enum(name, args) if name == "Option" || name == "Result" => {
                args.first().cloned().unwrap_or(Ty::Dyn)
            }
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_)) => Ty::Dyn,
            other => {
                self.diags.push(
                    Diagnostic::error(
                        codes::TRY_ON_NON_RESULT,
                        node.span,
                        format!(
                            "`?` can only be applied to `Result` or `Option`, found `{}`",
                            other.name()
                        ),
                    )
                    .with_label("not a Result or Option")
                    .with_help("use `match` or `unwrap()` to handle this value"),
                );
                Ty::Error
            }
        };
        if let Some(r) = self.fn_ret() {
            let ok = r.is_dyn()
                || matches!(r, Ty::Param(_))
                || matches!(&r, Ty::Enum(n, _) if n == "Option" || n == "Result");
            if !ok {
                self.diags.push(
                    Diagnostic::error(
                        codes::TRY_OUTSIDE_RESULT,
                        node.span,
                        format!(
                            "`?` can only be used in a function that returns `Result` or `Option`, but this function returns `{}`",
                            r.name()
                        ),
                    )
                    .with_label("not allowed here")
                    .with_help(
                        "handle the error with `match` or `unwrap()`, or change the return type",
                    ),
                );
            }
        }
        value
    }

    // -------------------------------------------------------------- paths --

    fn check_path_value(&mut self, node: &Node) -> Ty {
        let segs = path_segs(node);
        let names: Vec<String> = segs
            .iter()
            .filter_map(|s| first_ident(s, self.src))
            .collect();
        if names.is_empty() {
            return Ty::Dyn;
        }
        if names.len() == 1 {
            return self.value_simple_name(&names[0], segs.first().copied(), node.span);
        }
        self.value_qualified(&names, node.span)
    }

    fn value_simple_name(&mut self, name: &str, _seg: Option<&Node>, span: Span) -> Ty {
        if let Some(t) = self.lookup(name) {
            return t;
        }
        if let Some(sig) = self.index.fns.get(name).cloned() {
            return self.fn_value(&sig);
        }
        if let Some(def) = self.index.structs.get(name).cloned() {
            let n = def.type_params.len();
            let bindings: HashMap<String, Ty> =
                def.type_params.iter().map(|p| (p.clone(), Ty::Dyn)).collect();
            let params: Vec<Ty> = def
                .fields
                .iter()
                .map(|f| f.ty.substitute(&bindings))
                .collect();
            return Ty::Fn(
                params,
                Box::new(Ty::Struct(name.to_string(), vec![Ty::Dyn; n])),
            );
        }
        if let Some(path) = builtins::prelude_builtin(name) {
            return self.builtin_fn_value(path);
        }
        match self.index.imports.names.get(name) {
            Some(ImportEntry::BuiltinFn(path)) => {
                let path = *path;
                return self.builtin_fn_value(path);
            }
            Some(ImportEntry::BuiltinConst(ty)) => return ty.clone(),
            _ => {}
        }
        if let Some(ctor) = builtins::builtin_ctor(name) {
            let params = vec![Ty::Dyn; ctor.params.len()];
            let ret = builtins::ctor_result(ctor.ret, &params);
            if params.is_empty() {
                // Unit-like constructors such as `None` are values, not calls.
                return ret;
            }
            return Ty::Fn(params, Box::new(ret));
        }
        if let Some((enum_name, v)) = self.index.find_variant_any(name) {
            if let Some(def) = self.index.enums.get(&enum_name).cloned() {
                let targs = vec![Ty::Dyn; def.type_params.len()];
                let ety = Ty::Enum(enum_name.clone(), targs);
                match &v.kind {
                    VariantKind::Unit => return ety,
                    VariantKind::Tuple(fs) | VariantKind::Struct(fs) => {
                        let bindings: HashMap<String, Ty> = def
                            .type_params
                            .iter()
                            .map(|p| (p.clone(), Ty::Dyn))
                            .collect();
                        let params = fs
                            .iter()
                            .map(|f| f.ty.substitute(&bindings))
                            .collect();
                        return Ty::Fn(params, Box::new(ety));
                    }
                }
            }
        }
        if let Some(t) = self.index.consts.get(name) {
            return t.clone();
        }
        if name == "std" {
            return Ty::Module;
        }
        match self.index.imports.names.get(name) {
            Some(ImportEntry::Module) => return Ty::Module,
            Some(ImportEntry::Unknown) => return Ty::Dyn,
            _ => {}
        }
        if self.index.inline_mods.contains(name) {
            return Ty::Module;
        }
        if self.index.enums.contains_key(name)
            || self.index.interfaces.contains_key(name)
            || self.index.aliases.contains_key(name)
        {
            return Ty::Dyn;
        }
        if self.index.imports.dynamic || self.index.imports.glob {
            return Ty::Dyn;
        }
        if name.starts_with("__") {
            // Compiler intrinsics such as `__syscall3` or `__strlen` are
            // provided by the native backend and have dynamic types.
            return Ty::Dyn;
        }
        self.err_help(
            codes::UNDEFINED_VAR,
            span,
            format!("undefined variable `{}`", name),
            "declare it with `let`, `var`, or a function parameter",
        )
    }

    fn value_qualified(&mut self, names: &[String], span: Span) -> Ty {
        let first = names[0].as_str();
        let last = names[names.len() - 1].as_str();
        let joined = names.join("::");
        if first == "Self" {
            if let Some(st) = self.fn_self_ty() {
                if let Some(key) = type_key(&st) {
                    if let Some(t) = builtins::builtin_assoc_const(&format!("{}::{}", key, last)) {
                        return t;
                    }
                }
            }
            return Ty::Dyn;
        }
        if let Some(def) = self.index.enums.get(first).cloned() {
            if let Some(v) = def.variants.iter().find(|v| v.name == last) {
                let targs = vec![Ty::Dyn; def.type_params.len()];
                let ety = Ty::Enum(first.to_string(), targs);
                match &v.kind {
                    VariantKind::Unit => return ety,
                    VariantKind::Tuple(fs) | VariantKind::Struct(fs) => {
                        let bindings: HashMap<String, Ty> = def
                            .type_params
                            .iter()
                            .map(|p| (p.clone(), Ty::Dyn))
                            .collect();
                        let params = fs
                            .iter()
                            .map(|f| f.ty.substitute(&bindings))
                            .collect();
                        return Ty::Fn(params, Box::new(ety));
                    }
                }
            }
            return Ty::Dyn;
        }
        if self.is_type_name(first) {
            if let Some(t) = builtins::builtin_assoc_const(&joined) {
                return t;
            }
            return Ty::Dyn;
        }
        if first == "std"
            || self.index.imports.is_dynamic_name(first)
            || self.index.inline_mods.contains(first)
        {
            if let Some(t) = builtins::builtin_assoc_const(&joined) {
                return t;
            }
            let dotted = if first == "std" {
                joined.clone()
            } else {
                format!("std.{}", names.join("."))
            };
            if let Some(b) = builtins::builtin_fn(&dotted) {
                return self.builtin_fn_value(b.path);
            }
            return Ty::Dyn;
        }
        if self.index.imports.dynamic || self.index.imports.glob {
            return Ty::Dyn;
        }
        self.err_help(
            codes::UNDEFINED_VAR,
            span,
            format!("undefined variable `{}`", joined),
            "declare it with `let`, `var`, or import it with `use`",
        )
    }

    fn check_path_access(&mut self, node: &Node) -> Ty {
        let base = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let name = tokens(node)
            .last()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let Some(base) = base else {
            return Ty::Dyn;
        };
        if base.kind == NodeKind::ExprPath {
            let mut names = path_seg_names(base, self.src);
            names.push(name);
            return self.value_qualified(&names, node.span);
        }
        let bt = self.check_expr(base);
        match &bt {
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_) | Ty::Module) => {
                Ty::Dyn
            }
            Ty::Enum(ename, _) => {
                if let Some(def) = self.index.enums.get(ename).cloned() {
                    if let Some(v) = def.variants.iter().find(|v| v.name == name) {
                        match v.kind {
                            VariantKind::Unit => {
                                return Ty::Enum(ename.clone(), vec![Ty::Dyn; def.type_params.len()]);
                            }
                            _ => return Ty::Dyn,
                        }
                    }
                }
                Ty::Dyn
            }
            other => {
                if let Some(key) = type_key(other) {
                    if let Some(t) = builtins::builtin_assoc_const(&format!("{}::{}", key, name)) {
                        return t;
                    }
                }
                Ty::Dyn
            }
        }
    }

    fn fn_value(&self, sig: &FnSig) -> Ty {
        let bindings: HashMap<String, Ty> = sig
            .all_generics()
            .into_iter()
            .map(|p| (p, Ty::Dyn))
            .collect();
        let params = sig
            .params
            .iter()
            .map(|p| p.ty.substitute(&bindings))
            .collect();
        let ret = erase_params(&sig.ret.substitute(&bindings));
        Ty::Fn(params, Box::new(ret))
    }

    fn builtin_fn_value(&self, path: &str) -> Ty {
        let Some(b) = builtins::builtin_fn(path) else {
            return Ty::Dyn;
        };
        let params = b
            .params
            .iter()
            .map(|p| match *p {
                "Any" | "Num" => Ty::Dyn,
                other => ty_from_str(other),
            })
            .collect();
        let ret = if b.ret == "Num" {
            Ty::Dyn
        } else {
            ty_from_str(b.ret)
        };
        Ty::Fn(params, Box::new(ret))
    }
}

fn same_kind(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Str, Ty::Str) | (Ty::Str, Ty::StrView) | (Ty::StrView, Ty::Str)
        | (Ty::StrView, Ty::StrView) => true,
        (Ty::Bool, Ty::Bool) | (Ty::Char, Ty::Char) | (Ty::Null, Ty::Null)
        | (Ty::Unit, Ty::Unit) => true,
        (Ty::Struct(n1, _), Ty::Struct(n2, _)) | (Ty::Enum(n1, _), Ty::Enum(n2, _)) => n1 == n2,
        (Ty::Tuple(x), Ty::Tuple(y)) => x.len() == y.len(),
        (Ty::List(_), Ty::List(_)) | (Ty::Map(..), Ty::Map(..)) | (Ty::Set(_), Ty::Set(_)) => true,
        _ => false,
    }
}

fn int_result(a: &Ty, b: &Ty) -> Ty {
    if a == b {
        return a.clone();
    }
    match (a, b) {
        (Ty::IntLit, other) | (other, Ty::IntLit) => other.clone(),
        (Ty::IntN(x, sx), Ty::IntN(y, sy)) if x == y && sx == sy => a.clone(),
        _ => Ty::Int,
    }
}

fn float_result(a: &Ty, b: &Ty) -> Ty {
    if a == b {
        return a.clone();
    }
    match (a, b) {
        (Ty::FloatLit, other) | (other, Ty::FloatLit) => other.clone(),
        (Ty::Float32, Ty::Float) | (Ty::Float, Ty::Float32) => Ty::Float,
        _ => Ty::Float,
    }
}

/// Replaces any generic parameters left in a type with `Dyn`.
pub fn erase_params(ty: &Ty) -> Ty {
    match ty {
        Ty::Param(_) => Ty::Dyn,
        Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(erase_params).collect()),
        Ty::List(t) => Ty::List(Box::new(erase_params(t))),
        Ty::Map(k, v) => Ty::Map(Box::new(erase_params(k)), Box::new(erase_params(v))),
        Ty::Set(t) => Ty::Set(Box::new(erase_params(t))),
        Ty::Array(t, n) => Ty::Array(Box::new(erase_params(t)), *n),
        Ty::Range(t) => Ty::Range(Box::new(erase_params(t))),
        Ty::Boxed(t) => Ty::Boxed(Box::new(erase_params(t))),
        Ty::Shared(t) => Ty::Shared(Box::new(erase_params(t))),
        Ty::Weak(t) => Ty::Weak(Box::new(erase_params(t))),
        Ty::Iter(t) => Ty::Iter(Box::new(erase_params(t))),
        Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(erase_params).collect(), Box::new(erase_params(r))),
        Ty::Struct(n, args) => Ty::Struct(n.clone(), args.iter().map(erase_params).collect()),
        Ty::Enum(n, args) => Ty::Enum(n.clone(), args.iter().map(erase_params).collect()),
        Ty::Ptr(t) => Ty::Ptr(Box::new(erase_params(t))),
        other => other.clone(),
    }
}

fn collect_bool_literals(pat: &Node, src: &str, has_true: &mut bool, has_false: &mut bool) {
    match pat.kind {
        NodeKind::PatLiteral => {
            for n in child_nodes(pat) {
                if n.kind == NodeKind::LitBool {
                    if let Some(t) = tokens(n).first() {
                        match t.text(src) {
                            "true" => *has_true = true,
                            "false" => *has_false = true,
                            _ => {}
                        }
                    }
                }
            }
        }
        NodeKind::PatOr | NodeKind::PatBinding => {
            for n in child_nodes(pat) {
                if is_pattern_node(n.kind) {
                    collect_bool_literals(n, src, has_true, has_false);
                }
            }
        }
        _ => {}
    }
}


// ---------------------------------------------------------------------------
// Calls, methods, closures, and struct literals
// ---------------------------------------------------------------------------

/// A method signature used by the built-in method tables.
///
/// Parameter and return types use the compact type syntax from
/// [`crate::types::ty_from_str`] plus a few receiver-relative names:
/// `Self` (the receiver type), `Elem` (element type), `Key` / `Val` (map key
/// and value, or result error type), `Ret` (the callback's return type),
/// `Init` (the first argument's type), `Arg0` (the same), `Sum` (the numeric
/// sum type of `Elem`), `StrLike` (a string or character), `Fn` (a callback
/// described by `cb`), and `Any` (anything, unchecked).
struct MethodSig {
    name: &'static str,
    params: &'static [&'static str],
    ret: &'static str,
    cb: &'static [&'static str],
}

const fn m(
    name: &'static str,
    params: &'static [&'static str],
    ret: &'static str,
) -> MethodSig {
    MethodSig {
        name,
        params,
        ret,
        cb: &[],
    }
}

const fn cb(
    name: &'static str,
    params: &'static [&'static str],
    ret: &'static str,
    cb: &'static [&'static str],
) -> MethodSig {
    MethodSig {
        name,
        params,
        ret,
        cb,
    }
}

/// Receiver context used to resolve receiver-relative type names.
struct MethodCtx {
    recv: Ty,
    elem: Ty,
    key: Ty,
    val: Ty,
}

impl MethodCtx {
    fn elem(recv: Ty, elem: Ty) -> MethodCtx {
        MethodCtx {
            recv,
            elem: elem.clone(),
            key: elem.clone(),
            val: elem,
        }
    }

    fn map(recv: Ty, key: Ty, val: Ty) -> MethodCtx {
        MethodCtx {
            recv,
            elem: key.clone(),
            key,
            val,
        }
    }
}

static STR_METHODS: &[MethodSig] = &[
    m("len", &[], "Int"),
    m("byte_len", &[], "Int"),
    m("char_count", &[], "Int"),
    m("is_empty", &[], "Bool"),
    m("is_ascii", &[], "Bool"),
    m("to_uppercase", &[], "String"),
    m("to_upper", &[], "String"),
    m("to_lowercase", &[], "String"),
    m("to_lower", &[], "String"),
    m("trim", &[], "String"),
    m("trim_start", &[], "String"),
    m("trim_left", &[], "String"),
    m("trim_end", &[], "String"),
    m("trim_right", &[], "String"),
    m("contains", &["StrLike"], "Bool"),
    m("starts_with", &["StrLike"], "Bool"),
    m("ends_with", &["StrLike"], "Bool"),
    m("find", &["StrLike"], "Option<Int>"),
    m("rfind", &["StrLike"], "Option<Int>"),
    m("split", &["StrLike"], "List<String>"),
    m("split_whitespace", &[], "List<String>"),
    m("lines", &[], "List<String>"),
    m("replace", &["StrLike", "StrLike"], "String"),
    m("repeat", &["Int"], "String"),
    m("chars", &[], "List<Char>"),
    m("bytes", &[], "List<Int>"),
    m("parse_int", &[], "Option<Int>"),
    m("parse_float", &[], "Option<Float>"),
    m("slice", &["Int", "Int"], "String"),
    m("char_at", &["Int"], "Option<Char>"),
    m("to_view", &[], "StringView"),
    m("push_str", &["StrLike"], "String"),
    m("append", &["StrLike"], "String"),
    m("is_alphabetic", &[], "Bool"),
    m("is_alpha", &[], "Bool"),
    m("is_numeric", &[], "Bool"),
    m("is_digit", &[], "Bool"),
    m("is_alphanumeric", &[], "Bool"),
    m("is_alnum", &[], "Bool"),
    m("is_whitespace", &[], "Bool"),
    m("is_uppercase", &[], "Bool"),
    m("is_lowercase", &[], "Bool"),
];

static CHAR_METHODS: &[MethodSig] = &[
    m("to_string", &[], "String"),
    m("to_str", &[], "String"),
    m("is_alphabetic", &[], "Bool"),
    m("is_alpha", &[], "Bool"),
    m("is_numeric", &[], "Bool"),
    m("is_digit", &[], "Bool"),
    m("is_alphanumeric", &[], "Bool"),
    m("is_alnum", &[], "Bool"),
    m("is_whitespace", &[], "Bool"),
    m("is_uppercase", &[], "Bool"),
    m("is_lowercase", &[], "Bool"),
    m("is_ascii", &[], "Bool"),
    m("to_uppercase", &[], "Char"),
    m("to_upper", &[], "Char"),
    m("to_lowercase", &[], "Char"),
    m("to_lower", &[], "Char"),
    m("to_int", &[], "Int"),
    m("as_int", &[], "Int"),
    m("code", &[], "Int"),
];

static INT_METHODS: &[MethodSig] = &[
    m("abs", &[], "Self"),
    m("pow", &["Int"], "Self"),
    m("min", &["Self"], "Self"),
    m("max", &["Self"], "Self"),
    m("clamp", &["Self", "Self"], "Self"),
    m("signum", &[], "Self"),
    m("to_float", &[], "Float"),
    m("as_float", &[], "Float"),
    m("to_int", &[], "Int"),
    m("as_int", &[], "Int"),
    m("is_even", &[], "Bool"),
    m("is_odd", &[], "Bool"),
    m("to_char", &[], "Option<Char>"),
];

static FLOAT_METHODS: &[MethodSig] = &[
    m("abs", &[], "Self"),
    m("sqrt", &[], "Self"),
    m("floor", &[], "Self"),
    m("ceil", &[], "Self"),
    m("round", &[], "Self"),
    m("trunc", &[], "Self"),
    m("sin", &[], "Self"),
    m("cos", &[], "Self"),
    m("tan", &[], "Self"),
    m("ln", &[], "Self"),
    m("log10", &[], "Self"),
    m("log2", &[], "Self"),
    m("exp", &[], "Self"),
    m("signum", &[], "Self"),
    m("pow", &["Self"], "Self"),
    m("min", &["Self"], "Self"),
    m("max", &["Self"], "Self"),
    m("clamp", &["Self", "Self"], "Self"),
    m("to_int", &[], "Int"),
    m("as_int", &[], "Int"),
    m("to_float", &[], "Float"),
    m("as_float", &[], "Float"),
    m("is_nan", &[], "Bool"),
    m("is_infinite", &[], "Bool"),
    m("is_inf", &[], "Bool"),
    m("is_finite", &[], "Bool"),
];

static LIST_METHODS: &[MethodSig] = &[
    m("len", &[], "Int"),
    m("is_empty", &[], "Bool"),
    m("push", &["Elem"], "()"),
    m("append", &["Any"], "()"),
    m("append_item", &["Elem"], "()"),
    m("pop", &[], "Option<Elem>"),
    m("first", &[], "Option<Elem>"),
    m("last", &[], "Option<Elem>"),
    m("get", &["Int"], "Option<Elem>"),
    m("insert", &["Int", "Elem"], "()"),
    m("remove", &["Int"], "Elem"),
    m("clear", &[], "()"),
    m("contains", &["Elem"], "Bool"),
    m("index_of", &["Elem"], "Option<Int>"),
    m("iter", &[], "Iter<Elem>"),
    m("into_iter", &[], "Iter<Elem>"),
    m("iter_mut", &[], "Iter<Elem>"),
    m("to_list", &[], "List<Elem>"),
    m("to_vec", &[], "List<Elem>"),
    cb("map", &["Fn"], "List<Ret>", &["Elem"]),
    cb("filter", &["Fn"], "Self", &["Elem"]),
    cb("fold", &["Init", "Fn"], "Init", &["Init", "Elem"]),
    cb("reduce", &["Fn"], "Option<Ret>", &["Elem", "Elem"]),
    m("sum", &[], "Sum"),
    m("join", &["StrLike"], "String"),
    m("sort", &[], "()"),
    cb("sort_by", &["Fn"], "()", &["Elem", "Elem"]),
    m("reverse", &[], "()"),
    m("rev", &[], "Self"),
    m("slice", &["Int", "Int"], "Self"),
    m("extend", &["Any"], "()"),
    cb("any", &["Fn"], "Bool", &["Elem"]),
    cb("all", &["Fn"], "Bool", &["Elem"]),
    m("count", &[], "Int"),
    cb("find", &["Fn"], "Option<Elem>", &["Elem"]),
    m("enumerate", &[], "Iter<Tuple<Int, Elem>>"),
    m("zip", &["Any"], "Iter<Any>"),
    m("take", &["Int"], "Self"),
    m("skip", &["Int"], "Self"),
    m("min", &[], "Option<Elem>"),
    m("max", &[], "Option<Elem>"),
    m("flatten", &[], "List<Any>"),
    m("swap", &["Int", "Int"], "()"),
];

static MAP_METHODS: &[MethodSig] = &[
    m("len", &[], "Int"),
    m("is_empty", &[], "Bool"),
    m("insert", &["Key", "Val"], "Option<Val>"),
    m("get", &["Key"], "Option<Val>"),
    m("remove", &["Key"], "Option<Val>"),
    m("contains_key", &["Key"], "Bool"),
    m("has_key", &["Key"], "Bool"),
    m("contains", &["Key"], "Bool"),
    m("keys", &[], "List<Key>"),
    m("values", &[], "List<Val>"),
    m("entries", &[], "List<Tuple<Key, Val>>"),
    m("items", &[], "List<Tuple<Key, Val>>"),
    m("iter", &[], "Iter<Tuple<Key, Val>>"),
    m("clear", &[], "()"),
    m("extend", &["Any"], "()"),
];

static SET_METHODS: &[MethodSig] = &[
    m("len", &[], "Int"),
    m("is_empty", &[], "Bool"),
    m("insert", &["Elem"], "Bool"),
    m("contains", &["Elem"], "Bool"),
    m("remove", &["Elem"], "Bool"),
    m("clear", &[], "()"),
    m("to_list", &[], "List<Elem>"),
    m("to_vec", &[], "List<Elem>"),
    m("iter", &[], "Iter<Elem>"),
    m("union", &["Any"], "Self"),
    m("intersection", &["Any"], "Self"),
    m("difference", &["Any"], "Self"),
];

static RANGE_METHODS: &[MethodSig] = &[
    m("start", &[], "Elem"),
    m("end", &[], "Elem"),
    m("contains", &["Elem"], "Bool"),
    m("len", &[], "Int"),
    m("is_empty", &[], "Bool"),
    m("iter", &[], "Iter<Elem>"),
    m("to_list", &[], "List<Elem>"),
    m("rev", &[], "List<Elem>"),
];

static ITER_METHODS: &[MethodSig] = &[
    m("next", &[], "Option<Elem>"),
    cb("map", &["Fn"], "Iter<Ret>", &["Elem"]),
    cb("filter", &["Fn"], "Iter<Elem>", &["Elem"]),
    m("enumerate", &[], "Iter<Tuple<Int, Elem>>"),
    m("zip", &["Any"], "Iter<Any>"),
    m("chain", &["Any"], "Iter<Elem>"),
    m("take", &["Int"], "Iter<Elem>"),
    m("skip", &["Int"], "Iter<Elem>"),
    m("rev", &[], "Iter<Elem>"),
    m("collect", &[], "List<Elem>"),
    m("to_list", &[], "List<Elem>"),
    m("sum", &[], "Sum"),
    cb("fold", &["Init", "Fn"], "Init", &["Init", "Elem"]),
    cb("reduce", &["Fn"], "Option<Ret>", &["Elem", "Elem"]),
    m("count", &[], "Int"),
    cb("any", &["Fn"], "Bool", &["Elem"]),
    cb("all", &["Fn"], "Bool", &["Elem"]),
    cb("find", &["Fn"], "Option<Elem>", &["Elem"]),
    cb("position", &["Fn"], "Option<Int>", &["Elem"]),
    cb("for_each", &["Fn"], "()", &["Elem"]),
    m("min", &[], "Option<Elem>"),
    m("max", &[], "Option<Elem>"),
    m("last", &[], "Option<Elem>"),
    m("nth", &["Int"], "Option<Elem>"),
    m("collect_string", &[], "String"),
];

static OPTION_METHODS: &[MethodSig] = &[
    m("is_some", &[], "Bool"),
    m("is_none", &[], "Bool"),
    m("unwrap", &[], "Elem"),
    m("expect", &["StrLike"], "Elem"),
    m("unwrap_or", &["Elem"], "Elem"),
    cb("unwrap_or_else", &["Fn"], "Ret", &[]),
    m("unwrap_or_default", &[], "Elem"),
    cb("map", &["Fn"], "Option<Ret>", &["Elem"]),
    cb("and_then", &["Fn"], "Option<Ret>", &["Elem"]),
    m("or", &["Self"], "Self"),
    cb("filter", &["Fn"], "Self", &["Elem"]),
    m("ok_or", &["Arg0"], "Result<Elem, Arg0>"),
    m("as_ref", &[], "Option<Elem>"),
    m("to_list", &[], "List<Elem>"),
    m("iter", &[], "Iter<Elem>"),
];

static RESULT_METHODS: &[MethodSig] = &[
    m("is_ok", &[], "Bool"),
    m("is_err", &[], "Bool"),
    m("unwrap", &[], "Elem"),
    m("expect", &["StrLike"], "Elem"),
    m("unwrap_err", &[], "Val"),
    m("unwrap_or", &["Elem"], "Elem"),
    cb("unwrap_or_else", &["Fn"], "Ret", &["Val"]),
    m("unwrap_or_default", &[], "Elem"),
    cb("map", &["Fn"], "Result<Ret, Val>", &["Elem"]),
    cb("map_err", &["Fn"], "Result<Elem, Ret>", &["Val"]),
    cb("and_then", &["Fn"], "Result<Ret, Val>", &["Elem"]),
    m("ok", &[], "Option<Elem>"),
    m("err", &[], "Option<Val>"),
    m("context", &["StrLike"], "Result<Elem, String>"),
];

static STRBUILDER_METHODS: &[MethodSig] = &[
    m("push", &["StrLike"], "()"),
    m("push_str", &["StrLike"], "()"),
    m("append", &["StrLike"], "()"),
    m("push_char", &["Char"], "()"),
    m("build", &[], "String"),
    m("finish", &[], "String"),
    m("to_string", &[], "String"),
    m("len", &[], "Int"),
    m("is_empty", &[], "Bool"),
    m("clear", &[], "()"),
];

static TUPLE_METHODS: &[MethodSig] = &[
    m("len", &[], "Int"),
    m("get", &["Int"], "Option<Any>"),
    m("first", &[], "Option<Elem>"),
    m("last", &[], "Option<Val>"),
    m("to_list", &[], "List<Any>"),
    m("to_vec", &[], "List<Any>"),
    m("iter", &[], "Iter<Any>"),
];

static WEAK_METHODS: &[MethodSig] = &[
    m("upgrade", &[], "Option<Elem>"),
    m("strong_count", &[], "Int"),
    m("ref_count", &[], "Int"),
];

static GENERIC_METHODS: &[MethodSig] = &[
    m("to_string", &[], "String"),
    m("to_str", &[], "String"),
    m("str", &[], "String"),
    m("clone", &[], "Self"),
    m("copy", &[], "Self"),
    m("is_equal", &["Any"], "Bool"),
    m("equals", &["Any"], "Bool"),
    m("eq", &["Any"], "Bool"),
    m("compare", &["Any"], "Int"),
    m("cmp", &["Any"], "Int"),
    m("hash", &[], "Int"),
];

fn find_sig(table: &'static [MethodSig], name: &str) -> Option<&'static MethodSig> {
    table.iter().find(|s| s.name == name)
}

impl<'a> Checker<'a> {
    // -------------------------------------------------------------- calls --

    fn check_call(&mut self, node: &Node) -> Ty {
        let kids = child_nodes(node);
        let callee = kids.iter().find(|n| is_expr_node(n.kind)).copied();
        let args = parse_args(node_of(node, NodeKind::ArgList), self.src);
        if let Some(block) = block_of(node) {
            // Trailing block, e.g. `Column(...) { ... }`.
            self.push_scope();
            self.push_fn_ctx(None, self.fn_self_ty(), false);
            self.check_body_block(block);
            self.pop_fn_ctx();
            self.pop_scope();
        }
        let Some(callee) = callee else {
            return self.check_args_dyn(&args);
        };
        let span = node.span;
        match callee.kind {
            NodeKind::ExprPath => self.check_call_path(callee, Vec::new(), &args, span),
            NodeKind::ExprTurbofish => {
                let explicit = node_of(callee, NodeKind::GenericArgs)
                    .map(|g| self.resolve_generic_arg_types(g))
                    .unwrap_or_default();
                let inner = first_node(callee).filter(|n| is_expr_node(n.kind));
                match inner {
                    Some(inner) if inner.kind == NodeKind::ExprPath => {
                        self.check_call_path(inner, explicit, &args, span)
                    }
                    Some(inner) if inner.kind == NodeKind::ExprField => {
                        let base = child_nodes(inner)
                            .into_iter()
                            .find(|n| is_expr_node(n.kind));
                        let m = tokens(inner)
                            .last()
                            .map(|t| t.text(self.src).to_string())
                            .unwrap_or_default();
                        match base {
                            Some(base) => {
                                let recv = self.check_expr(base);
                                self.check_method_call(&recv, &m, &args, span, explicit)
                            }
                            None => self.check_args_dyn(&args),
                        }
                    }
                    Some(inner) => {
                        let t = self.check_expr(inner);
                        self.call_value(&t, &args, span, inner.span)
                    }
                    None => self.check_args_dyn(&args),
                }
            }
            NodeKind::ExprPathAccess => self.check_call_path_access(callee, &args, span),
            NodeKind::ExprField => {
                // `module.fn(...)` or `value.method(...)`.
                if let Some(names) = self.dotted_names(callee) {
                    if names.len() >= 2 && self.is_module_name(&names[0]) {
                        return self.check_module_call(&names, &args, span);
                    }
                }
                let base = child_nodes(callee)
                    .into_iter()
                    .find(|n| is_expr_node(n.kind));
                let m = tokens(callee)
                    .last()
                    .map(|t| t.text(self.src).to_string())
                    .unwrap_or_default();
                let Some(base) = base else {
                    return self.check_args_dyn(&args);
                };
                let recv = self.check_expr(base);
                self.check_method_call(&recv, &m, &args, span, Vec::new())
            }
            _ => {
                let t = self.check_expr(callee);
                self.call_value(&t, &args, span, callee.span)
            }
        }
    }

    /// Collects the names of a dotted path (`std.math.sqrt`, `a.b.c`).
    fn dotted_names(&self, node: &Node) -> Option<Vec<String>> {
        match node.kind {
            NodeKind::ExprPath => {
                let names = path_seg_names(node, self.src);
                if names.is_empty() {
                    None
                } else {
                    Some(names)
                }
            }
            NodeKind::ExprField | NodeKind::ExprPathAccess => {
                let base = child_nodes(node)
                    .into_iter()
                    .find(|n| is_expr_node(n.kind))?;
                let mut names = self.dotted_names(base)?;
                names.push(tokens(node).last()?.text(self.src).to_string());
                Some(names)
            }
            _ => None,
        }
    }

    fn check_module_call(&mut self, names: &[String], args: &[ArgInfo], span: Span) -> Ty {
        if names.len() >= 2 {
            let dotted = if names[0] == "std" {
                names.join(".")
            } else {
                format!("std.{}", names[1..].join("."))
            };
            if builtins::builtin_fn(&dotted).is_some() {
                return self.check_builtin_call(&dotted, args, span);
            }
            // A module function the type checker has no signature for: a
            // dynamic import, or one of the runtime's `std.tensor.*` /
            // `std.grad.*` operations. `dotted` is the canonical `std.*` path
            // used to recognise differentiable tensor operations in `grad`.
            let shown = names.join(".");
            self.effect_check_unknown_call(&shown, &dotted, span);
        } else if let Some(first) = names.first() {
            self.effect_check_unknown_call(first, first, span);
        }
        self.check_args_dyn(args)
    }

    fn check_call_path(
        &mut self,
        callee: &Node,
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        let segs = path_segs(callee);
        let names: Vec<String> = segs
            .iter()
            .filter_map(|s| first_ident(s, self.src))
            .collect();
        if names.is_empty() {
            return self.check_args_dyn(args);
        }
        let explicit = if explicit.is_empty() {
            segs.last()
                .and_then(|s| seg_generic_args(s))
                .map(|g| self.resolve_generic_arg_types(g))
                .unwrap_or_default()
        } else {
            explicit
        };
        if names.len() == 1 {
            self.check_call_simple(&names[0], explicit, args, span)
        } else {
            self.check_call_qualified(&names, explicit, args, span)
        }
    }

    fn check_call_simple(
        &mut self,
        name: &str,
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        if let Some(t) = self.lookup(name) {
            return self.call_value(&t, args, span, span);
        }
        if let Some(sig) = self.index.fns.get(name).cloned() {
            return self.check_generic_call(&sig, None, explicit, args, span, name);
        }
        if let Some(def) = self.index.structs.get(name).cloned() {
            return self.check_struct_ctor(&def, explicit, args, span);
        }
        if let Some(path) = builtins::prelude_builtin(name) {
            return self.check_builtin_call(path, args, span);
        }
        if let Some(ImportEntry::BuiltinFn(path)) = self.index.imports.names.get(name).cloned() {
            return self.check_builtin_call(path, args, span);
        }
        if let Some(ctor) = builtins::builtin_ctor(name) {
            return self.check_builtin_ctor(ctor.path, explicit, args, span);
        }
        if let Some((enum_name, _)) = self.index.find_variant_any(name) {
            return self.check_variant_ctor(&enum_name, name, explicit, args, span);
        }
        if matches!(
            self.index.imports.names.get(name),
            Some(ImportEntry::Unknown) | Some(ImportEntry::Module)
        ) || self.index.inline_mods.contains(name)
            || self.index.imports.dynamic
            || self.index.imports.glob
        {
            self.effect_check_unknown_call(name, name, span);
            return self.check_args_dyn(args);
        }
        if self.is_type_name(name) {
            return self.err_help(
                codes::NOT_CALLABLE,
                span,
                format!("`{}` is a type, not a function", name),
                "build a struct value with a struct literal, for example `Name { field: value }`",
            );
        }
        if name.starts_with("__") {
            // Compiler intrinsic: signature is backend-defined.
            self.effect_check_unknown_call(name, name, span);
            return self.check_args_dyn(args);
        }
        self.err_help(
            codes::UNDEFINED_FN,
            span,
            format!("undefined function `{}`", name),
            "declare it with `fn`, or import it with `use`",
        )
    }

    fn check_call_qualified(
        &mut self,
        names: &[String],
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        let first = names[0].clone();
        let last = names[names.len() - 1].clone();
        let joined = names.join("::");
        // `Rc::new` / `Arc::new` build a reference-counted heap cell. They are
        // not part of the statically known standard library, so `@noalloc`
        // rejects them by name before normal resolution runs.
        if names.len() == 2 && (first == "Rc" || first == "Arc") && last == "new" {
            self.noalloc_violation(
                span,
                &format!("`{}::new` allocates a reference-counted heap cell", first),
                "take a shared borrow from the caller, or remove `@noalloc`",
            );
        }
        if first == "Self" {
            if let Some(st) = self.fn_self_ty() {
                if let Some(key) = type_key(&st) {
                    if names.len() == 2 {
                        if let Some(sig) = self
                            .index
                            .assoc
                            .get(&key)
                            .and_then(|t| t.get(&last))
                            .cloned()
                        {
                            return self.check_generic_call(
                                &sig,
                                None,
                                explicit,
                                args,
                                span,
                                &format!("{}::{}", key, last),
                            );
                        }
                        if builtins::builtin_ctor(&format!("{}::{}", key, last)).is_some() {
                            return self.check_builtin_ctor(
                                &format!("{}::{}", key, last),
                                explicit,
                                args,
                                span,
                            );
                        }
                        if let Some(def) = self.index.enums.get(&key).cloned() {
                            if def.variants.iter().any(|v| v.name == last) {
                                return self.check_variant_ctor(&key, &last, explicit, args, span);
                            }
                        }
                    }
                }
            }
            self.effect_check_unknown_call(&joined, &joined, span);
            return self.check_args_dyn(args);
        }
        if names.len() == 2 {
            if let Some(def) = self.index.enums.get(&first).cloned() {
                if def.variants.iter().any(|v| v.name == last) {
                    return self.check_variant_ctor(&first, &last, explicit, args, span);
                }
                let list = def
                    .variants
                    .iter()
                    .map(|v| format!("`{}`", v.name))
                    .collect::<Vec<_>>()
                    .join(", ");
                return self.err_help(
                    codes::UNKNOWN_VARIANT,
                    span,
                    format!("enum `{}` has no variant `{}`", first, last),
                    format!("available variants: {}", list),
                );
            }
            if let Some(sig) = self
                .index
                .assoc
                .get(&first)
                .and_then(|t| t.get(&last))
                .cloned()
            {
                return self.check_generic_call(
                    &sig,
                    None,
                    explicit,
                    args,
                    span,
                    &format!("{}::{}", first, last),
                );
            }
        }
        if self.is_type_name(&first) {
            if let Some(ctor) = builtins::builtin_ctor(&joined) {
                return self.check_builtin_ctor(ctor.path, explicit, args, span);
            }
            if self.index.has_type_name(&first) && names.len() == 2 {
                let known = self.index.method_names(&first);
                let help = if known.is_empty() {
                    format!("`{}` has no associated functions", first)
                } else {
                    format!("available on `{}`: {}", first, known.join(", "))
                };
                return self
                    .err_help(
                        codes::UNDEFINED_FN,
                        span,
                        format!("no associated function `{}` on type `{}`", last, first),
                        help,
                    );
            }
            self.effect_check_unknown_call(&joined, &joined, span);
            return self.check_args_dyn(args);
        }
        if self.is_module_name(&first) {
            return self.check_module_call(names, args, span);
        }
        if self.index.imports.dynamic || self.index.imports.glob {
            self.effect_check_unknown_call(&joined, &joined, span);
            return self.check_args_dyn(args);
        }
        self.err_help(
            codes::UNDEFINED_FN,
            span,
            format!("undefined function `{}`", joined),
            "declare it with `fn`, or import it with `use`",
        )
    }

    fn check_call_path_access(&mut self, node: &Node, args: &[ArgInfo], span: Span) -> Ty {
        let base = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let name = tokens(node)
            .last()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let explicit = node_of(node, NodeKind::GenericArgs)
            .map(|g| self.resolve_generic_arg_types(g))
            .unwrap_or_default();
        let Some(base) = base else {
            return self.check_args_dyn(args);
        };
        if base.kind == NodeKind::ExprPath {
            let mut names = path_seg_names(base, self.src);
            names.push(name);
            return self.check_call_qualified(&names, explicit, args, span);
        }
        if base.kind == NodeKind::ExprTurbofish {
            if let Some(inner) = first_node(base).filter(|n| n.kind == NodeKind::ExprPath) {
                let mut names = path_seg_names(inner, self.src);
                names.push(name);
                let mut ex = node_of(base, NodeKind::GenericArgs)
                    .map(|g| self.resolve_generic_arg_types(g))
                    .unwrap_or_default();
                if ex.is_empty() {
                    ex = explicit;
                }
                return self.check_call_qualified(&names, ex, args, span);
            }
        }
        let bt = self.check_expr(base);
        match &bt {
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_) | Ty::Module) => {
                let base_text = self
                    .src
                    .get(base.span.start..base.span.end)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let shown = format!("{}.{}", base_text, name);
                self.effect_check_unknown_call(&shown, &shown, span);
                self.check_args_dyn(args)
            }
            other => {
                if let Some(key) = type_key(other) {
                    if let Some(sig) = self
                        .index
                        .assoc
                        .get(&key)
                        .and_then(|t| t.get(&name))
                        .cloned()
                    {
                        return self.check_generic_call(
                            &sig,
                            None,
                            explicit,
                            args,
                            span,
                            &format!("{}::{}", key, name),
                        );
                    }
                    if builtins::builtin_ctor(&format!("{}::{}", key, name)).is_some() {
                        return self.check_builtin_ctor(
                            &format!("{}::{}", key, name),
                            explicit,
                            args,
                            span,
                        );
                    }
                    let shown = format!("{}::{}", key, name);
                    self.effect_check_unknown_call(&shown, &shown, span);
                    return self.check_args_dyn(args);
                }
                self.check_args_dyn(args)
            }
        }
    }

    /// Checks a call through a function value (a variable, a closure, an
    /// element of a list of functions, ...).
    fn call_value(&mut self, callee: &Ty, args: &[ArgInfo], span: Span, _at: Span) -> Ty {
        self.effect_check_function_value(span);
        match callee {
            Ty::Fn(params, ret) => {
                if args.len() != params.len() {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_COUNT,
                            span,
                            format!(
                                "function expects {} argument(s), found {}",
                                params.len(),
                                args.len()
                            ),
                        )
                        .with_label("wrong number of arguments"),
                    );
                    self.check_args_only(args);
                    return (**ret).clone();
                }
                for (i, (a, exp)) in args.iter().zip(params.iter()).enumerate() {
                    let actual = match a.expr {
                        Some(e) => self.check_expr_expected(e, Some(exp)),
                        None => Ty::Dyn,
                    };
                    if matches!(exp, Ty::Fn(..)) {
                        continue;
                    }
                    if !exp.is_dyn() && !exp.is_unknown() && !assignable(exp, &actual) {
                        self.diags.push(
                            Diagnostic::error(
                                codes::ARG_TYPE,
                                a.span,
                                format!(
                                    "argument {} has type `{}`, expected `{}`",
                                    i + 1,
                                    actual.name(),
                                    exp.name()
                                ),
                            )
                            .with_label("type mismatch"),
                        );
                    }
                }
                (**ret).clone()
            }
            t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_)) => {
                self.check_args_dyn(args)
            }
            other => {
                self.check_args_only(args);
                self.err_help(
                    codes::NOT_CALLABLE,
                    span,
                    format!("cannot call a value of type `{}`", other.name()),
                    "only functions and closures can be called",
                )
            }
        }
    }

    fn check_args_only(&mut self, args: &[ArgInfo]) {
        for a in args {
            if let Some(e) = a.expr {
                self.check_expr_expected(e, None);
            }
        }
    }

    fn check_args_dyn(&mut self, args: &[ArgInfo]) -> Ty {
        self.check_args_only(args);
        Ty::Dyn
    }

    /// Reports an argument-count error when `args.len()` is outside
    /// `min..=max`. Returns true when the count is acceptable.
    fn arity_ok(
        &mut self,
        args: &[ArgInfo],
        min: usize,
        max: usize,
        span: Span,
        what: &str,
    ) -> bool {
        if args.len() >= min && args.len() <= max {
            return true;
        }
        let expected = if min == max {
            format!("{}", min)
        } else if max == usize::MAX {
            format!("at least {}", min)
        } else {
            format!("{} to {}", min, max)
        };
        self.diags.push(
            Diagnostic::error(
                codes::ARG_COUNT,
                span,
                format!(
                    "`{}` expects {} argument(s), found {}",
                    what,
                    expected,
                    args.len()
                ),
            )
            .with_label("wrong number of arguments"),
        );
        false
    }

    // ---------------------------------------------------------- built-ins --

    fn check_builtin_call(&mut self, path: &str, args: &[ArgInfo], span: Span) -> Ty {
        let Some(b) = builtins::builtin_fn(path) else {
            return self.check_args_dyn(args);
        };
        self.effect_check_builtin(path, span);
        let name = path.rsplit('.').next().unwrap_or(path);
        let fallback_ret = if b.ret == "Num" {
            Ty::Int
        } else {
            ty_from_str(b.ret)
        };
        if !self.arity_ok(args, b.min, b.max, span, name) {
            self.check_args_only(args);
            return fallback_ret;
        }
        let mut arg_tys: Vec<Ty> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let spec = b.params.get(i).copied().unwrap_or("Any");
            let expected = match spec {
                "Any" | "Num" => None,
                other => Some(ty_from_str(other)),
            };
            let actual = match a.expr {
                Some(e) => self.check_expr_expected(e, expected.as_ref()),
                None => Ty::Dyn,
            };
            if spec == "Num" {
                if !actual.is_numeric()
                    && !actual.is_unknown()
                    && !matches!(actual, Ty::Interface(_))
                {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_TYPE,
                            a.span,
                            format!(
                                "argument {} of `{}` must be a number, found `{}`",
                                i + 1,
                                name,
                                actual.name()
                            ),
                        )
                        .with_label("not a number"),
                    );
                }
            } else if let Some(exp) = &expected {
                if !assignable(exp, &actual) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_TYPE,
                            a.span,
                            format!(
                                "argument {} of `{}` has type `{}`, expected `{}`",
                                i + 1,
                                name,
                                actual.name(),
                                exp.name()
                            ),
                        )
                        .with_label("type mismatch"),
                    );
                }
            }
            arg_tys.push(actual);
        }
        match b.ret {
            "Num" => arg_tys
                .iter()
                .find(|t| t.is_numeric())
                .map(normalize_literal)
                .unwrap_or(Ty::Int),
            other => ty_from_str(other),
        }
    }

    fn check_builtin_ctor(
        &mut self,
        ctor_path: &str,
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        let Some(ctor) = builtins::builtin_ctor(ctor_path) else {
            return self.check_args_dyn(args);
        };
        self.effect_check_ctor(ctor_path, span);
        let name = ctor_path.rsplit("::").next().unwrap_or(ctor_path);
        if !self.arity_ok(args, ctor.min, ctor.max, span, name) {
            self.check_args_only(args);
            let dyn_args = vec![Ty::Dyn; ctor.params.len()];
            let ret = builtins::ctor_result(ctor.ret, &dyn_args);
            return self.apply_type_args(&ret, &explicit);
        }
        let mut arg_tys: Vec<Ty> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let spec = ctor.params.get(i).copied().unwrap_or("Any");
            let expected = match spec {
                "Any" | "Num" => None,
                other => Some(ty_from_str(other)),
            };
            let actual = match a.expr {
                Some(e) => self.check_expr_expected(e, expected.as_ref()),
                None => Ty::Dyn,
            };
            if spec == "Num" {
                if !actual.is_numeric()
                    && !actual.is_unknown()
                    && !matches!(actual, Ty::Interface(_))
                {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_TYPE,
                            a.span,
                            format!(
                                "argument {} of `{}` must be a number, found `{}`",
                                i + 1,
                                name,
                                actual.name()
                            ),
                        )
                        .with_label("not a number"),
                    );
                }
            } else if let Some(exp) = &expected {
                if !assignable(exp, &actual) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_TYPE,
                            a.span,
                            format!(
                                "argument {} of `{}` has type `{}`, expected `{}`",
                                i + 1,
                                name,
                                actual.name(),
                                exp.name()
                            ),
                        )
                        .with_label("type mismatch"),
                    );
                }
            }
            arg_tys.push(actual);
        }
        let ret = builtins::ctor_result(ctor.ret, &arg_tys);
        self.apply_type_args(&ret, &explicit)
    }

    /// Fills in `Dyn` type arguments of a built-in generic type from explicit
    /// turbofish arguments (`List::<Int>::new()`).
    fn apply_type_args(&self, ty: &Ty, explicit: &[Ty]) -> Ty {
        if explicit.is_empty() {
            return ty.clone();
        }
        let first = explicit[0].clone();
        let second = explicit.get(1).cloned().unwrap_or(Ty::Dyn);
        match ty {
            Ty::List(t) if t.is_dyn() => Ty::list(first),
            Ty::Set(t) if t.is_dyn() => Ty::Set(Box::new(first)),
            Ty::Boxed(t) if t.is_dyn() => Ty::Boxed(Box::new(first)),
            Ty::Shared(t) if t.is_dyn() => Ty::Shared(Box::new(first)),
            Ty::Weak(t) if t.is_dyn() => Ty::Weak(Box::new(first)),
            Ty::Iter(t) if t.is_dyn() => Ty::iter(first),
            Ty::Range(t) if t.is_dyn() => Ty::range(first),
            Ty::Map(k, v) if k.is_dyn() && v.is_dyn() => Ty::Map(Box::new(first), Box::new(second)),
            Ty::Array(t, _) if t.is_dyn() => Ty::Array(Box::new(first), None),
            Ty::Enum(n, args) if n == "Option" && args.first().map(|a| a.is_dyn()).unwrap_or(false) => {
                Ty::option(first)
            }
            Ty::Enum(n, args) if n == "Result" && args.iter().any(|a| a.is_dyn()) => {
                let ok = if args.first().map(|a| a.is_dyn()).unwrap_or(true) {
                    first
                } else {
                    args[0].clone()
                };
                let err = if args.get(1).map(|a| a.is_dyn()).unwrap_or(true) {
                    second
                } else {
                    args[1].clone()
                };
                Ty::result(ok, err)
            }
            other => other.clone(),
        }
    }

    // ------------------------------------------------------------ variants --

    /// Checks a variant constructor call such as `Some(1)`, `Ok(x)`,
    /// `Shape::Circle(2.0)`, or `Shape::Circle { r: 2.0 }`.
    fn check_variant_ctor(
        &mut self,
        enum_name: &str,
        variant: &str,
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        let Some(def) = self.index.enums.get(enum_name).cloned() else {
            return self.check_args_dyn(args);
        };
        let Some(v) = def.variants.iter().find(|v| v.name == variant).cloned() else {
            let list = def
                .variants
                .iter()
                .map(|v| format!("`{}`", v.name))
                .collect::<Vec<_>>()
                .join(", ");
            self.check_args_only(args);
            return self.err_help(
                codes::UNKNOWN_VARIANT,
                span,
                format!("enum `{}` has no variant `{}`", enum_name, variant),
                format!("available variants: {}", list),
            );
        };
        let mut bindings: HashMap<String, Ty> = HashMap::new();
        for (i, p) in def.type_params.iter().enumerate() {
            if let Some(t) = explicit.get(i) {
                bindings.insert(p.clone(), normalize_literal(t));
            }
        }
        let is_unit = matches!(v.kind, VariantKind::Unit);
        let is_struct = matches!(v.kind, VariantKind::Struct(_));
        let fields: Vec<FieldDef> = match &v.kind {
            VariantKind::Unit => Vec::new(),
            VariantKind::Tuple(fs) | VariantKind::Struct(fs) => fs.clone(),
        };
        let result_ty = |bindings: &HashMap<String, Ty>| -> Ty {
            Ty::Enum(
                enum_name.to_string(),
                def.type_params
                    .iter()
                    .map(|p| {
                        bindings
                            .get(p)
                            .map(normalize_literal)
                            .unwrap_or(Ty::Dyn)
                    })
                    .collect(),
            )
        };
        if is_unit && !args.is_empty() {
            self.check_args_only(args);
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!("variant `{}::{}` takes no arguments", enum_name, variant),
                )
                .with_label("unexpected arguments"),
            );
            return result_ty(&bindings);
        }
        let mut slots: Vec<Option<usize>> = vec![None; fields.len()];
        let mut unknown_name: Option<(String, usize)> = None;
        let mut duplicate: Option<(String, usize)> = None;
        let mut extra: Option<usize> = None;
        if is_struct {
            for (ai, a) in args.iter().enumerate() {
                match &a.name {
                    Some(n) => {
                        if let Some(idx) = fields.iter().position(|f| &f.name == n) {
                            if slots[idx].is_some() {
                                if duplicate.is_none() {
                                    duplicate = Some((n.clone(), ai));
                                }
                            } else {
                                slots[idx] = Some(ai);
                            }
                        } else if unknown_name.is_none() {
                            unknown_name = Some((n.clone(), ai));
                        }
                    }
                    None => {
                        if let Some(slot) = slots.iter_mut().find(|s| s.is_none()) {
                            *slot = Some(ai);
                        } else if extra.is_none() {
                            extra = Some(ai);
                        }
                    }
                }
            }
        } else {
            if args.len() > fields.len() {
                extra = Some(fields.len());
            }
            for (i, slot) in slots.iter_mut().enumerate() {
                if i < args.len() {
                    *slot = Some(i);
                }
            }
        }
        if let Some((n, ai)) = unknown_name {
            self.check_args_only(args);
            let list = fields
                .iter()
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            let _ = ai;
            return self.err_help(
                codes::ARG_COUNT,
                span,
                format!(
                    "variant `{}::{}` has no field named `{}`",
                    enum_name, variant, n
                ),
                format!("fields: {}", list),
            );
        }
        if let Some((n, _)) = duplicate {
            self.check_args_only(args);
            return self.err(
                codes::BAD_FIELD,
                span,
                format!(
                    "field `{}` of `{}::{}` is given more than once",
                    n, enum_name, variant
                ),
            );
        }
        if extra.is_some() {
            self.check_args_only(args);
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "variant `{}::{}` expects {} argument(s), found {}",
                        enum_name,
                        variant,
                        fields.len(),
                        args.len()
                    ),
                )
                .with_label("too many arguments"),
            );
            return result_ty(&bindings);
        }
        let mut missing = 0usize;
        for (i, slot) in slots.iter().enumerate() {
            let fd = &fields[i];
            match slot {
                Some(ai) => {
                    let a = &args[*ai];
                    let expected = fd.ty.substitute(&bindings);
                    let actual = match a.expr {
                        Some(e) => self.check_expr_expected(e, Some(&expected)),
                        None => {
                            if fd.name.is_empty() {
                                Ty::Dyn
                            } else {
                                match self.lookup(&fd.name) {
                                    Some(t) => t,
                                    None => {
                                        self.diags.push(
                                            Diagnostic::error(
                                                codes::UNDEFINED_VAR,
                                                a.span,
                                                format!("undefined variable `{}`", fd.name),
                                            )
                                            .with_label("not declared"),
                                        );
                                        Ty::Error
                                    }
                                }
                            }
                        }
                    };
                    if !def.type_params.is_empty() {
                        match_type_params(&fd.ty, &actual, &def.type_params, &mut bindings);
                    }
                    let expected = fd.ty.substitute(&bindings);
                    if !assignable(&expected, &actual) {
                        let label = if fd.name.is_empty() {
                            format!("argument {}", i + 1)
                        } else {
                            format!("field `{}`", fd.name)
                        };
                        self.diags.push(
                            Diagnostic::error(
                                codes::ARG_TYPE,
                                a.span,
                                format!(
                                    "{} of `{}::{}` has type `{}`, expected `{}`",
                                    label,
                                    enum_name,
                                    variant,
                                    actual.name(),
                                    expected.name()
                                ),
                            )
                            .with_label("type mismatch"),
                        );
                    }
                }
                None => missing += 1,
            }
        }
        if missing > 0 {
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "variant `{}::{}` expects {} argument(s), found {}",
                        enum_name,
                        variant,
                        fields.len(),
                        args.len()
                    ),
                )
                .with_label("missing arguments"),
            );
        }
        result_ty(&bindings)
    }

    /// Checks a struct constructor call `Point(1, 2)` or named `Point(x: 1, y: 2)`.
    fn check_struct_ctor(
        &mut self,
        def: &StructDef,
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        let mut bindings: HashMap<String, Ty> = HashMap::new();
        for (i, p) in def.type_params.iter().enumerate() {
            if let Some(t) = explicit.get(i) {
                bindings.insert(p.clone(), normalize_literal(t));
            }
        }
        let result_ty = |bindings: &HashMap<String, Ty>| -> Ty {
            Ty::Struct(
                def.name.clone(),
                def.type_params
                    .iter()
                    .map(|p| bindings.get(p).map(normalize_literal).unwrap_or(Ty::Dyn))
                    .collect(),
            )
        };
        let mut slots: Vec<Option<usize>> = vec![None; def.fields.len()];
        let mut unknown_name: Option<String> = None;
        let mut duplicate: Option<String> = None;
        let mut extra = false;
        for (ai, a) in args.iter().enumerate() {
            match &a.name {
                Some(n) => {
                    if let Some(idx) = def.fields.iter().position(|f| &f.name == n) {
                        if slots[idx].is_some() {
                            if duplicate.is_none() {
                                duplicate = Some(n.clone());
                            }
                        } else {
                            slots[idx] = Some(ai);
                        }
                    } else if unknown_name.is_none() {
                        unknown_name = Some(n.clone());
                    }
                }
                None => {
                    if let Some(slot) = slots.iter_mut().find(|s| s.is_none()) {
                        *slot = Some(ai);
                    } else {
                        extra = true;
                    }
                }
            }
        }
        if let Some(n) = unknown_name {
            self.check_args_only(args);
            let avail = def
                .fields
                .iter()
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            return self.err_help(
                codes::UNKNOWN_FIELD,
                span,
                format!("struct `{}` has no field `{}`", def.name, n),
                format!("available fields: {}", avail),
            );
        }
        if let Some(n) = duplicate {
            self.check_args_only(args);
            return self.err(
                codes::BAD_FIELD,
                span,
                format!("field `{}` of `{}` is given more than once", n, def.name),
            );
        }
        if extra {
            self.check_args_only(args);
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "struct `{}` expects {} field(s), found {}",
                        def.name,
                        def.fields.len(),
                        args.len()
                    ),
                )
                .with_label("too many arguments"),
            );
            return result_ty(&bindings);
        }
        let mut missing = 0usize;
        for (i, slot) in slots.iter().enumerate() {
            let fd = &def.fields[i];
            match slot {
                Some(ai) => {
                    let a = &args[*ai];
                    let expected = fd.ty.substitute(&bindings);
                    let actual = match a.expr {
                        Some(e) => self.check_expr_expected(e, Some(&expected)),
                        None => match self.lookup(&fd.name) {
                            Some(t) => t,
                            None => {
                                self.diags.push(
                                    Diagnostic::error(
                                        codes::UNDEFINED_VAR,
                                        a.span,
                                        format!("undefined variable `{}`", fd.name),
                                    )
                                    .with_label("not declared"),
                                );
                                Ty::Error
                            }
                        },
                    };
                    if !def.type_params.is_empty() {
                        match_type_params(&fd.ty, &actual, &def.type_params, &mut bindings);
                    }
                    let expected = fd.ty.substitute(&bindings);
                    if !assignable(&expected, &actual) {
                        self.diags.push(
                            Diagnostic::error(
                                codes::FIELD_TYPE,
                                a.span,
                                format!(
                                    "field `{}` of struct `{}` has type `{}`, found `{}`",
                                    fd.name,
                                    def.name,
                                    expected.name(),
                                    actual.name()
                                ),
                            )
                            .with_label("type mismatch"),
                        );
                    }
                }
                None => {
                    if !fd.has_default {
                        missing += 1;
                    }
                }
            }
        }
        if missing > 0 {
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "struct `{}` expects {} field(s), found {}",
                        def.name,
                        def.fields.len(),
                        args.len()
                    ),
                )
                .with_label("missing fields"),
            );
        }
        result_ty(&bindings)
    }

    /// Converts the fields of a struct literal into constructor arguments.
    fn struct_lit_args<'n>(&self, node: &'n Node) -> Vec<ArgInfo<'n>> {
        let mut out = Vec::new();
        for f in nodes_of(node, NodeKind::StructLitField) {
            if has_token_text(f, self.src, "..") {
                continue;
            }
            let expr = child_nodes(f)
                .into_iter()
                .find(|n| is_expr_node(n.kind));
            let toks = tokens(f);
            let name = toks
                .iter()
                .find(|t| t.kind == TokenKind::Ident)
                .map(|t| t.text(self.src).to_string());
            let span = expr.map(|e| e.span).unwrap_or(f.span);
            out.push(ArgInfo { name, expr, span });
        }
        out
    }

    fn check_struct_lit(&mut self, node: &Node) -> Ty {
        let path = child_nodes(node)
            .into_iter()
            .find(|n| n.kind == NodeKind::ExprPath);
        let Some(path) = path else {
            self.check_struct_fields_dyn(node);
            return Ty::Dyn;
        };
        let segs = path_segs(path);
        let names: Vec<String> = segs
            .iter()
            .filter_map(|s| first_ident(s, self.src))
            .collect();
        if names.is_empty() {
            self.check_struct_fields_dyn(node);
            return Ty::Dyn;
        }
        let explicit = segs
            .last()
            .and_then(|s| seg_generic_args(s))
            .map(|g| self.resolve_generic_arg_types(g))
            .unwrap_or_default();
        if names.len() >= 2 {
            if self.index.enums.contains_key(&names[0]) {
                let vname = names[names.len() - 1].clone();
                let args = self.struct_lit_args(node);
                return self.check_variant_ctor(&names[0], &vname, explicit, &args, node.span);
            }
            // A module-qualified struct literal from an unresolved module.
            self.check_struct_fields_dyn(node);
            return Ty::Dyn;
        }
        let name = names[0].clone();
        let def: Option<StructDef> = if name == "Self" {
            match self.fn_self_ty() {
                Some(Ty::Struct(n, _)) => self.index.structs.get(&n).cloned(),
                Some(Ty::Enum(n, _)) => self.index.structs.get(&n).cloned(),
                _ => None,
            }
        } else {
            self.index.structs.get(&name).cloned()
        };
        let Some(def) = def else {
            self.check_struct_fields_dyn(node);
            if name == "Self" || self.index.imports.dynamic || self.index.imports.glob {
                return Ty::Dyn;
            }
            if self.is_type_name(&name) {
                return self.err_help(
                    codes::NOT_CALLABLE,
                    node.span,
                    format!("`{}` is not a struct type", name),
                    "only structs can be built with a struct literal",
                );
            }
            return self.err_help(
                codes::UNKNOWN_TYPE,
                node.span,
                format!("unknown type `{}`", name),
                "declare it with `struct`, or check the spelling",
            );
        };
        let mut bindings: HashMap<String, Ty> = HashMap::new();
        for (i, p) in def.type_params.iter().enumerate() {
            if let Some(t) = explicit.get(i) {
                bindings.insert(p.clone(), normalize_literal(t));
            } else if name == "Self" {
                if let Some(Ty::Struct(_, targs)) = self.fn_self_ty() {
                    if let Some(t) = targs.get(i) {
                        bindings.insert(p.clone(), t.clone());
                    }
                }
            }
        }
        let mut provided: Vec<String> = Vec::new();
        let mut has_base = false;
        for f in nodes_of(node, NodeKind::StructLitField) {
            let expr = child_nodes(f)
                .into_iter()
                .find(|n| is_expr_node(n.kind));
            if has_token_text(f, self.src, "..") {
                has_base = true;
                if let Some(e) = expr {
                    let current = Ty::Struct(
                        def.name.clone(),
                        def.type_params
                            .iter()
                            .map(|p| bindings.get(p).cloned().unwrap_or(Ty::Dyn))
                            .collect(),
                    );
                    let bt = self.check_expr_expected(e, Some(&current));
                    if !assignable(&current, &bt) {
                        self.diags.push(
                            Diagnostic::error(
                                codes::ASSIGN_TYPE,
                                e.span,
                                format!(
                                    "struct update base has type `{}`, expected `{}`",
                                    bt.name(),
                                    current.name()
                                ),
                            )
                            .with_label("type mismatch"),
                        );
                    }
                }
                continue;
            }
            let fname = tokens(f)
                .into_iter()
                .find(|t| t.kind == TokenKind::Ident)
                .map(|t| t.text(self.src).to_string());
            let Some(fname) = fname else {
                if let Some(e) = expr {
                    self.check_expr(e);
                }
                continue;
            };
            let field = def.fields.iter().find(|fd| fd.name == fname).cloned();
            let Some(fd) = field else {
                if let Some(e) = expr {
                    self.check_expr(e);
                }
                let avail = def
                    .fields
                    .iter()
                    .map(|fd| fd.name.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.diags.push(
                    Diagnostic::error(
                        codes::BAD_FIELD,
                        f.span,
                        format!("struct `{}` has no field `{}`", def.name, fname),
                    )
                    .with_label("unknown field")
                    .with_help(format!("available fields: {}", avail)),
                );
                continue;
            };
            let expected = fd.ty.substitute(&bindings);
            let actual = match expr {
                Some(e) => self.check_expr_expected(e, Some(&expected)),
                None => match self.lookup(&fname) {
                    Some(t) => t,
                    None => {
                        self.diags.push(
                            Diagnostic::error(
                                codes::UNDEFINED_VAR,
                                f.span,
                                format!("undefined variable `{}`", fname),
                            )
                            .with_label("not declared"),
                        );
                        Ty::Error
                    }
                },
            };
            if !def.type_params.is_empty() {
                match_type_params(&fd.ty, &actual, &def.type_params, &mut bindings);
            }
            let expected = fd.ty.substitute(&bindings);
            if !assignable(&expected, &actual) {
                self.diags.push(
                    Diagnostic::error(
                        codes::FIELD_TYPE,
                        f.span,
                        format!(
                            "field `{}` of struct `{}` has type `{}`, found `{}`",
                            fname,
                            def.name,
                            expected.name(),
                            actual.name()
                        ),
                    )
                    .with_label("type mismatch"),
                );
            }
            if provided.contains(&fname) {
                self.diags.push(
                    Diagnostic::error(
                        codes::BAD_FIELD,
                        f.span,
                        format!("field `{}` is specified more than once", fname),
                    )
                    .with_label("duplicate field"),
                );
            } else {
                provided.push(fname);
            }
        }
        if !has_base {
            for fd in &def.fields {
                if !fd.has_default && !provided.contains(&fd.name) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::MISSING_FIELD,
                            node.span,
                            format!(
                                "missing field `{}` in struct literal of `{}`",
                                fd.name, def.name
                            ),
                        )
                        .with_label("field not provided")
                        .with_help(format!("add `{}: value` or use `..base`", fd.name)),
                    );
                }
            }
        }
        Ty::Struct(
            def.name.clone(),
            def.type_params
                .iter()
                .map(|p| bindings.get(p).map(normalize_literal).unwrap_or(Ty::Dyn))
                .collect(),
        )
    }

    /// Checks the field expressions of a struct literal whose type is not
    /// known (dynamic, or an error that was already reported).
    fn check_struct_fields_dyn(&mut self, node: &Node) {
        for f in nodes_of(node, NodeKind::StructLitField) {
            let expr = child_nodes(f)
                .into_iter()
                .find(|n| is_expr_node(n.kind));
            match expr {
                Some(e) => {
                    self.check_expr(e);
                }
                None => {
                    if !has_token_text(f, self.src, "..") {
                        if let Some(name) = first_ident(f, self.src) {
                            if self.lookup(&name).is_none() {
                                let _ = name;
                            }
                        }
                    }
                }
            }
        }
    }

    // ----------------------------------------------------------- closures --

    fn check_closure(&mut self, node: &Node, expected: Option<Vec<Ty>>) -> Ty {
        self.noalloc_violation(
            node.span,
            "a closure value allocates its captured environment on the heap",
            "use a named function or a plain `fn` value, or remove `@noalloc`",
        );
        let body = child_nodes(node)
            .into_iter()
            .find(|n| is_expr_node(n.kind));
        let mut p_tys: Vec<Ty> = Vec::new();
        self.push_scope();
        if let Some(cp) = node_of(node, NodeKind::ClosureParams) {
            for (i, p) in nodes_of(cp, NodeKind::ClosureParam).iter().enumerate() {
                let pat = child_nodes(p)
                    .into_iter()
                    .find(|n| is_pattern_node(n.kind));
                let ann = child_nodes(p)
                    .into_iter()
                    .find(|n| is_type_node(n.kind))
                    .map(|t| self.resolve_type(t));
                let ty = ann
                    .or_else(|| expected.as_ref().and_then(|v| v.get(i).cloned()))
                    .unwrap_or(Ty::Dyn);
                if let Some(pat) = pat {
                    self.bind_pattern(pat, &ty);
                }
                p_tys.push(ty);
            }
        }
        self.push_fn_ctx(None, self.fn_self_ty(), false);
        let ret = match body {
            Some(b) => self.check_expr(b),
            None => Ty::Unit,
        };
        self.pop_fn_ctx();
        self.pop_scope();
        Ty::Fn(p_tys, Box::new(ret))
    }

    // ---------------------------------------------------- generic functions --

    /// Checks a call to a user-declared function, method, or associated
    /// function, unifying generic parameters from the receiver and arguments.
    fn check_generic_call(
        &mut self,
        sig: &FnSig,
        recv: Option<&Ty>,
        explicit: Vec<Ty>,
        args: &[ArgInfo],
        span: Span,
        display: &str,
    ) -> Ty {
        self.effect_check_callee(sig, span, display);
        let all = sig.all_generics();
        let mut bindings: HashMap<String, Ty> = HashMap::new();
        if let (Some(r), Some(st)) = (recv, sig.self_type.as_ref()) {
            match_type_params(st, r, &sig.impl_params, &mut bindings);
        }
        if explicit.len() > all.len() {
            self.diags.push(
                Diagnostic::error(
                    codes::TYPE_ARITY,
                    span,
                    format!(
                        "`{}` takes {} type argument(s), found {}",
                        display,
                        all.len(),
                        explicit.len()
                    ),
                )
                .with_label("too many type arguments"),
            );
        }
        for (i, p) in all.iter().enumerate() {
            if let Some(t) = explicit.get(i) {
                bindings.insert(p.clone(), normalize_literal(t));
            }
        }
        let mut slot_arg: Vec<Option<usize>> = vec![None; sig.params.len()];
        for (ai, a) in args.iter().enumerate() {
            if let Some(n) = &a.name {
                if let Some(idx) = sig
                    .params
                    .iter()
                    .position(|p| p.name.as_deref() == Some(n.as_str()))
                {
                    if slot_arg[idx].is_some() {
                        self.diags.push(
                            Diagnostic::error(
                                codes::ARG_COUNT,
                                a.span,
                                format!(
                                    "argument `{}` of `{}` is given more than once",
                                    n, display
                                ),
                            )
                            .with_label("duplicate argument"),
                        );
                        if let Some(e) = a.expr {
                            self.check_expr_expected(e, None);
                        }
                    } else {
                        slot_arg[idx] = Some(ai);
                    }
                } else {
                    let names = sig
                        .params
                        .iter()
                        .filter_map(|p| p.name.clone())
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_COUNT,
                            a.span,
                            format!("`{}` has no parameter named `{}`", display, n),
                        )
                        .with_label("unknown named argument")
                        .with_help(format!("parameters: {}", names)),
                    );
                    if let Some(e) = a.expr {
                        self.check_expr_expected(e, None);
                    }
                }
            }
        }
        let mut next_slot = 0usize;
        let mut extra: Vec<&ArgInfo> = Vec::new();
        for a in args.iter() {
            if a.name.is_some() {
                continue;
            }
            while next_slot < slot_arg.len() && slot_arg[next_slot].is_some() {
                next_slot += 1;
            }
            if next_slot < slot_arg.len() {
                slot_arg[next_slot] = Some(args.iter().position(|x| std::ptr::eq(x, a)).unwrap_or(0));
                next_slot += 1;
            } else {
                extra.push(a);
            }
        }
        if !extra.is_empty() {
            for a in &extra {
                if let Some(e) = a.expr {
                    self.check_expr_expected(e, None);
                }
            }
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "`{}` expects {} argument(s), found {}",
                        display,
                        sig.params.len(),
                        args.len()
                    ),
                )
                .with_label("too many arguments"),
            );
        }
        let mut missing = 0usize;
        for (idx, p) in sig.params.iter().enumerate() {
            let expected = p.ty.substitute(&bindings);
            match slot_arg[idx] {
                Some(ai) => {
                    let a = &args[ai];
                    let actual = match a.expr {
                        Some(e) => self.check_expr_expected(e, Some(&expected)),
                        None => Ty::Dyn,
                    };
                    if !all.is_empty() {
                        match_type_params(&p.ty, &actual, &all, &mut bindings);
                    }
                    let expected = p.ty.substitute(&bindings);
                    if !assignable(&expected, &actual) {
                        let pname = p
                            .name
                            .clone()
                            .unwrap_or_else(|| format!("{}", idx + 1));
                        self.diags.push(
                            Diagnostic::error(
                                codes::ARG_TYPE,
                                a.span,
                                format!(
                                    "argument `{}` of `{}` has type `{}`, expected `{}`",
                                    pname,
                                    display,
                                    actual.name(),
                                    expected.name()
                                ),
                            )
                            .with_label("type mismatch"),
                        );
                    }
                }
                None => missing += 1,
            }
        }
        if missing > 0 {
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "`{}` expects {} argument(s), found {}",
                        display,
                        sig.params.len(),
                        sig.params.len() - missing
                    ),
                )
                .with_label("missing arguments"),
            );
        }
        let ret = sig.ret.substitute(&bindings);
        erase_params(&ret)
    }

    // ------------------------------------------------------------ methods --

    fn check_method_call(
        &mut self,
        recv: &Ty,
        name: &str,
        args: &[ArgInfo],
        span: Span,
        explicit: Vec<Ty>,
    ) -> Ty {
        if recv.is_dyn()
            || recv.is_unknown()
            || matches!(recv, Ty::Interface(_) | Ty::Module | Ty::Null)
        {
            self.effect_check_unknown_method(recv, name, span);
            return self.check_args_dyn(args);
        }
        // `2.0.pow(x)` or `5.to_string()`: method resolution works on the
        // concrete type, not on the literal type.
        let recv = &normalize_literal(recv);
        // User-defined methods first (`impl` blocks): their contract is on
        // the method's own signature.
        if let Some(key) = type_key(recv) {
            let is_builtin_enum = matches!(recv, Ty::Enum(n, _) if n == "Option" || n == "Result");
            if !is_builtin_enum {
                if let Some(sig) = self
                    .index
                    .methods
                    .get(&key)
                    .and_then(|t| t.get(name))
                    .cloned()
                {
                    let display = format!("{}.{}", key, name);
                    return self.check_generic_call(
                        &sig,
                        Some(recv),
                        explicit,
                        args,
                        span,
                        &display,
                    );
                }
            }
        }
        if let Some(t) = self.builtin_method(recv, name, args, span, &explicit) {
            self.effect_check_builtin_method(recv, name, span);
            return t;
        }
        if let Some(sig) = find_sig(GENERIC_METHODS, name) {
            self.effect_check_builtin_method(recv, name, span);
            let ctx = MethodCtx::elem(recv.clone(), Ty::Dyn);
            return self.run_method(sig, &ctx, name, args, span);
        }
        self.unknown_method(recv, name, span)
    }

    fn method_for_known(
        &mut self,
        recv: &Ty,
        name: &str,
        args: &[ArgInfo],
        span: Span,
        explicit: &[Ty],
    ) -> Option<Ty> {
        // User-defined methods first (`impl` blocks).
        if let Some(key) = type_key(recv) {
            let is_builtin_enum =
                matches!(recv, Ty::Enum(n, _) if n == "Option" || n == "Result");
            if !is_builtin_enum {
                if let Some(sig) = self
                    .index
                    .methods
                    .get(&key)
                    .and_then(|t| t.get(name))
                    .cloned()
                {
                    let display = format!("{}.{}", key, name);
                    return Some(self.check_generic_call(
                        &sig,
                        Some(recv),
                        explicit.to_vec(),
                        args,
                        span,
                        &display,
                    ));
                }
            }
        }
        if let Some(t) = self.builtin_method(recv, name, args, span, explicit) {
            return Some(t);
        }
        if let Some(sig) = find_sig(GENERIC_METHODS, name) {
            let ctx = MethodCtx::elem(recv.clone(), Ty::Dyn);
            return Some(self.run_method(sig, &ctx, name, args, span));
        }
        None
    }

    fn builtin_method(
        &mut self,
        recv: &Ty,
        name: &str,
        args: &[ArgInfo],
        span: Span,
        explicit: &[Ty],
    ) -> Option<Ty> {
        let _ = explicit;
        match recv {
            Ty::Str | Ty::StrView => {
                let sig = find_sig(STR_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), Ty::Char);
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Char => {
                let sig = find_sig(CHAR_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), Ty::Char);
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Int | Ty::IntLit | Ty::IntN(..) => {
                let sig = find_sig(INT_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), recv.clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Float | Ty::FloatLit | Ty::Float32 => {
                let sig = find_sig(FLOAT_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), recv.clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::List(t) | Ty::Array(t, _) => {
                let sig = find_sig(LIST_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), (**t).clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Map(k, v) => {
                let sig = find_sig(MAP_METHODS, name)?;
                let ctx = MethodCtx::map(recv.clone(), (**k).clone(), (**v).clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Set(t) => {
                let sig = find_sig(SET_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), (**t).clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Range(t) => {
                let sig = find_sig(RANGE_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), (**t).clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Iter(t) => {
                let sig = find_sig(ITER_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), (**t).clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::StrBuilder => {
                let sig = find_sig(STRBUILDER_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), Ty::Char);
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Tuple(ts) => {
                let sig = find_sig(TUPLE_METHODS, name)?;
                let first = ts.first().cloned().unwrap_or(Ty::Dyn);
                let last = ts.last().cloned().unwrap_or(Ty::Dyn);
                let ctx = MethodCtx {
                    recv: recv.clone(),
                    elem: first,
                    key: ts.first().cloned().unwrap_or(Ty::Dyn),
                    val: last,
                };
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Weak(t) => {
                let sig = find_sig(WEAK_METHODS, name)?;
                let ctx = MethodCtx::elem(recv.clone(), (**t).clone());
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Boxed(t) => {
                if name == "strong_count" || name == "ref_count" {
                    let sig = MethodSig {
                        name: "strong_count",
                        params: &[],
                        ret: "Int",
                        cb: &[],
                    };
                    return Some(self.run_method(&sig, &MethodCtx::elem(recv.clone(), (**t).clone()), name, args, span));
                }
                if name == "get" || name == "deref" || name == "unwrap" {
                    let sig = MethodSig {
                        name: "get",
                        params: &[],
                        ret: "Elem",
                        cb: &[],
                    };
                    return Some(self.run_method(&sig, &MethodCtx::elem(recv.clone(), (**t).clone()), name, args, span));
                }
                self.method_for_known(t, name, args, span, explicit)
            }
            Ty::Shared(t) => {
                if name == "strong_count" || name == "ref_count" {
                    let sig = MethodSig {
                        name: "strong_count",
                        params: &[],
                        ret: "Int",
                        cb: &[],
                    };
                    return Some(self.run_method(&sig, &MethodCtx::elem(recv.clone(), (**t).clone()), name, args, span));
                }
                if name == "downgrade" {
                    let sig = MethodSig {
                        name: "downgrade",
                        params: &[],
                        ret: "Weak<Elem>",
                        cb: &[],
                    };
                    return Some(self.run_method(&sig, &MethodCtx::elem(recv.clone(), (**t).clone()), name, args, span));
                }
                if name == "get" || name == "deref" || name == "unwrap" {
                    let sig = MethodSig {
                        name: "get",
                        params: &[],
                        ret: "Elem",
                        cb: &[],
                    };
                    return Some(self.run_method(&sig, &MethodCtx::elem(recv.clone(), (**t).clone()), name, args, span));
                }
                self.method_for_known(t, name, args, span, explicit)
            }
            Ty::Enum(en, args_t) if en == "Option" => {
                let sig = find_sig(OPTION_METHODS, name)?;
                let elem = args_t.first().cloned().unwrap_or(Ty::Dyn);
                let ctx = MethodCtx {
                    recv: recv.clone(),
                    elem,
                    key: Ty::Dyn,
                    val: Ty::Dyn,
                };
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            Ty::Enum(en, args_t) if en == "Result" => {
                let sig = find_sig(RESULT_METHODS, name)?;
                let ok = args_t.first().cloned().unwrap_or(Ty::Dyn);
                let err = args_t.get(1).cloned().unwrap_or(Ty::Dyn);
                let ctx = MethodCtx {
                    recv: recv.clone(),
                    elem: ok,
                    key: Ty::Dyn,
                    val: err,
                };
                Some(self.run_method(sig, &ctx, name, args, span))
            }
            _ => None,
        }
    }

    fn unknown_method(&mut self, recv: &Ty, name: &str, span: Span) -> Ty {
        let tn = recv.name();
        let mut d = Diagnostic::error(
            codes::UNKNOWN_METHOD,
            span,
            format!("type `{}` has no method `{}`", tn, name),
        )
        .with_label("unknown method");
        if let Some(key) = type_key(recv) {
            let names = self.index.method_names(&key);
            if !names.is_empty() {
                d = d.with_help(format!("methods on `{}`: {}", key, names.join(", ")));
            }
        }
        self.diags.push(d);
        Ty::Error
    }

    /// Resolves a receiver-relative type specification used in the method
    /// tables.
    fn resolve_spec(
        &self,
        spec: &str,
        ctx: &MethodCtx,
        arg_tys: &[Ty],
        cb_ret: &Ty,
    ) -> Ty {
        let s = spec.trim();
        if let Some(open) = s.find('<') {
            if s.ends_with('>') {
                let head = &s[..open];
                let inner = &s[open + 1..s.len() - 1];
                let parts = split_spec_args(inner);
                let tys: Vec<Ty> = parts
                    .iter()
                    .map(|p| self.resolve_spec(p, ctx, arg_tys, cb_ret))
                    .collect();
                let arg = |i: usize| tys.get(i).cloned().unwrap_or(Ty::Dyn);
                match head {
                    "List" => return Ty::list(arg(0)),
                    "Set" => return Ty::Set(Box::new(arg(0))),
                    "Option" => return Ty::option(arg(0)),
                    "Iter" => return Ty::iter(arg(0)),
                    "Range" => return Ty::range(arg(0)),
                    "Box" => return Ty::Boxed(Box::new(arg(0))),
                    "Shared" => return Ty::Shared(Box::new(arg(0))),
                    "Weak" => return Ty::Weak(Box::new(arg(0))),
                    "Result" => return Ty::result(arg(0), arg(1)),
                    "Tuple" => return Ty::Tuple(tys),
                    "Map" => return Ty::Map(Box::new(arg(0)), Box::new(arg(1))),
                    _ => {}
                }
            }
        }
        match s {
            "Self" => ctx.recv.clone(),
            "Elem" => ctx.elem.clone(),
            "Key" => ctx.key.clone(),
            "Val" => ctx.val.clone(),
            "Ret" => cb_ret.clone(),
            "Init" | "Arg0" => arg_tys.first().cloned().unwrap_or(Ty::Dyn),
            "Sum" => sum_ty(&ctx.elem),
            "StrLike" => Ty::Str,
            "Any" | "Fn" => Ty::Dyn,
            other => ty_from_str(other),
        }
    }

    /// Checks a call against a table method signature.
    fn run_method(
        &mut self,
        sig: &MethodSig,
        ctx: &MethodCtx,
        name: &str,
        args: &[ArgInfo],
        span: Span,
    ) -> Ty {
        let recv_name = ctx.recv.name();
        if args.len() != sig.params.len() {
            self.diags.push(
                Diagnostic::error(
                    codes::ARG_COUNT,
                    span,
                    format!(
                        "method `{}` on `{}` expects {} argument(s), found {}",
                        name,
                        recv_name,
                        sig.params.len(),
                        args.len()
                    ),
                )
                .with_label("wrong number of arguments"),
            );
            self.check_args_only(args);
            return self.resolve_spec(sig.ret, ctx, &[], &Ty::Dyn);
        }
        let mut arg_tys: Vec<Ty> = Vec::new();
        let mut cb_ret = Ty::Dyn;
        for (i, (spec, a)) in sig.params.iter().zip(args.iter()).enumerate() {
            let is_cb = *spec == "Fn";
            let expected = if is_cb {
                let cb_params: Vec<Ty> = sig
                    .cb
                    .iter()
                    .map(|s| self.resolve_spec(s, ctx, &arg_tys, &cb_ret))
                    .collect();
                Some(Ty::Fn(cb_params, Box::new(Ty::Dyn)))
            } else if *spec == "Any" || *spec == "StrLike" {
                None
            } else {
                Some(self.resolve_spec(spec, ctx, &arg_tys, &cb_ret))
            };
            let actual = match a.expr {
                Some(e) => self.check_expr_expected(e, expected.as_ref()),
                None => Ty::Dyn,
            };
            if is_cb {
                match &actual {
                    Ty::Fn(_, r) => cb_ret = (**r).clone(),
                    t if t.is_dyn() || t.is_unknown() || matches!(t, Ty::Interface(_)) => {
                        cb_ret = Ty::Dyn
                    }
                    other => {
                        self.diags.push(
                            Diagnostic::error(
                                codes::ARG_TYPE,
                                a.span,
                                format!(
                                    "argument {} of `{}` on `{}` must be a function, found `{}`",
                                    i + 1,
                                    name,
                                    recv_name,
                                    other.name()
                                ),
                            )
                            .with_label("not a function")
                            .with_help("pass a closure, for example `|x| x + 1`"),
                        );
                        cb_ret = Ty::Dyn;
                    }
                }
            } else if *spec == "StrLike" {
                if !matches!(actual, Ty::Str | Ty::StrView | Ty::Char)
                    && !actual.is_dyn()
                    && !actual.is_unknown()
                    && !matches!(actual, Ty::Interface(_))
                {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_TYPE,
                            a.span,
                            format!(
                                "argument {} of `{}` on `{}` must be a string, found `{}`",
                                i + 1,
                                name,
                                recv_name,
                                actual.name()
                            ),
                        )
                        .with_label("not a string"),
                    );
                }
            } else if let Some(exp) = &expected {
                if !assignable(exp, &actual) {
                    self.diags.push(
                        Diagnostic::error(
                            codes::ARG_TYPE,
                            a.span,
                            format!(
                                "argument {} of `{}` on `{}` has type `{}`, expected `{}`",
                                i + 1,
                                name,
                                recv_name,
                                actual.name(),
                                exp.name()
                            ),
                        )
                        .with_label("type mismatch"),
                    );
                }
            }
            arg_tys.push(actual);
        }
        self.resolve_spec(sig.ret, ctx, &arg_tys, &cb_ret)
    }
}
