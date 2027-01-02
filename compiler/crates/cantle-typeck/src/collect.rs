//! Item collection: builds the module index (functions, structs, enums,
//! interfaces, type aliases, constants, impl methods, imports) from a parsed
//! tree and resolves every type annotation that appears in a signature.

use std::collections::{HashMap, HashSet};

use cantle_diag::{Diagnostic, Span};
use cantle_lexer::TokenKind;
use cantle_parser::{Node, NodeKind, Tree};

use crate::builtins;
use crate::codes;
use crate::effects;
use crate::syntax::*;
use crate::types::*;

/// A resolved function parameter.
#[derive(Clone, Debug)]
pub struct ParamSig {
    pub name: Option<String>,
    pub ty: Ty,
    pub span: Span,
}

/// A resolved function signature (free function, method, associated function,
/// extern function, or interface method).
#[derive(Clone, Debug)]
pub struct FnSig {
    pub name: String,
    /// Method-level generic parameters.
    pub type_params: Vec<String>,
    /// Generic parameters of the enclosing `impl` block.
    pub impl_params: Vec<String>,
    /// The `impl` target type with `impl_params` as `Param`s; `None` for free
    /// functions.
    pub self_type: Option<Ty>,
    /// True when the function takes a `self` receiver.
    pub has_self: bool,
    pub params: Vec<ParamSig>,
    pub ret: Ty,
    /// False when the return type was omitted or failed to parse.
    pub ret_annotated: bool,
    /// True when the item carries the `@noalloc` attribute: the function and
    /// everything it calls must not allocate on the heap (`E0421`).
    pub noalloc: bool,
    /// Effect names listed in the `with` clause (`with io + grad` gives
    /// `["io", "grad"]`); empty when the item has no clause.
    pub effects: Vec<String>,
    /// Span of the `with` clause, for effect diagnostics.
    pub effect_span: Option<Span>,
    pub span: Span,
}

impl FnSig {
    /// All generic parameters in binding order: impl parameters first, then
    /// method parameters.
    pub fn all_generics(&self) -> Vec<String> {
        let mut v = self.impl_params.clone();
        v.extend(self.type_params.iter().cloned());
        v
    }

    /// True when the `with` clause lists `name`.
    pub fn has_effect(&self, name: &str) -> bool {
        self.effects.iter().any(|e| e == name)
    }
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub ty: Ty,
    pub has_default: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum VariantKind {
    Unit,
    Tuple(Vec<FieldDef>),
    Struct(Vec<FieldDef>),
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: String,
    pub kind: VariantKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct EnumDef {
    pub name: String,
    pub type_params: Vec<String>,
    pub variants: Vec<VariantDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<FieldDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct InterfaceDef {
    pub name: String,
    pub type_params: Vec<String>,
    pub methods: HashMap<String, FnSig>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AliasDef {
    pub name: String,
    pub type_params: Vec<String>,
    pub target: Ty,
    pub span: Span,
}

/// What an imported name refers to.
#[derive(Clone, Debug)]
pub enum ImportEntry {
    /// A `std.*` built-in function with a checked signature.
    BuiltinFn(&'static str),
    /// A `std.*` built-in constant such as `std.math.PI`.
    BuiltinConst(Ty),
    /// A module (local module, `std`, or an unresolved package module).
    Module,
    /// An imported item that is neither a known function nor a module: it is
    /// treated as dynamic (`Dyn`).
    Unknown,
}

#[derive(Clone, Debug, Default)]
pub struct ImportSet {
    pub names: HashMap<String, ImportEntry>,
    /// True when any glob import (`use x.*`) is present.
    pub glob: bool,
    /// True when any non-`std` import is present. Unknown type names and
    /// unknown qualified calls are then accepted as dynamic.
    pub dynamic: bool,
}

impl ImportSet {
    pub fn is_dynamic_name(&self, name: &str) -> bool {
        matches!(
            self.names.get(name),
            Some(ImportEntry::Module) | Some(ImportEntry::Unknown)
        )
    }
}

/// Everything the checker knows about the declarations of a module.
#[derive(Clone, Debug, Default)]
pub struct ModuleIndex {
    pub fns: HashMap<String, FnSig>,
    pub consts: HashMap<String, Ty>,
    pub structs: HashMap<String, StructDef>,
    pub enums: HashMap<String, EnumDef>,
    pub interfaces: HashMap<String, InterfaceDef>,
    pub aliases: HashMap<String, AliasDef>,
    /// `impl` methods with a `self` receiver: type name -> method name -> sig.
    pub methods: HashMap<String, HashMap<String, FnSig>>,
    /// Associated functions without `self`: type name -> name -> sig.
    pub assoc: HashMap<String, HashMap<String, FnSig>>,
    pub imports: ImportSet,
    /// Names of inline `mod` blocks, treated as modules.
    pub inline_mods: HashSet<String>,
    pub fn_count: usize,
    pub method_count: usize,
    pub struct_count: usize,
    pub enum_count: usize,
    pub interface_count: usize,
    pub alias_count: usize,
    pub const_count: usize,
    pub impl_count: usize,
    pub test_count: usize,
    pub use_count: usize,
}

impl ModuleIndex {
    pub fn struct_def(&self, name: &str) -> Option<&StructDef> {
        self.structs.get(name)
    }

    pub fn enum_def(&self, name: &str) -> Option<&EnumDef> {
        self.enums.get(name)
    }

    pub fn variant(&self, enum_name: &str, variant: &str) -> Option<&VariantDef> {
        self.enums
            .get(enum_name)
            .and_then(|e| e.variants.iter().find(|v| v.name == variant))
    }

    /// Finds a variant by bare name across all enums (`Some`, `None`, `Ok`,
    /// `Err` and user variants). `Option` and `Result` are searched first.
    pub fn find_variant_any(&self, variant: &str) -> Option<(String, &VariantDef)> {
        for builtin in ["Option", "Result"] {
            if let Some(v) = self.variant(builtin, variant) {
                return Some((builtin.to_string(), v));
            }
        }
        let mut names: Vec<&String> = self.enums.keys().collect();
        names.sort();
        for name in names {
            if let Some(v) = self.variant(name, variant) {
                return Some((name.clone(), v));
            }
        }
        None
    }

    /// All method and associated function names available on a type, used in
    /// diagnostics.
    pub fn method_names(&self, ty_name: &str) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        if let Some(m) = self.methods.get(ty_name) {
            names.extend(m.keys().cloned());
        }
        if let Some(a) = self.assoc.get(ty_name) {
            for k in a.keys() {
                if !names.contains(k) {
                    names.push(k.clone());
                }
            }
        }
        names.sort();
        names
    }

    /// Returns true when the name is declared anywhere in the type namespace.
    pub fn has_type_name(&self, name: &str) -> bool {
        self.structs.contains_key(name)
            || self.enums.contains_key(name)
            || self.interfaces.contains_key(name)
            || self.aliases.contains_key(name)
    }
}

/// The type-name environment used while resolving type annotations.
pub struct TypeCtx<'a> {
    pub src: &'a str,
    pub structs: &'a HashMap<String, StructDef>,
    pub enums: &'a HashMap<String, EnumDef>,
    pub interfaces: &'a HashMap<String, InterfaceDef>,
    pub aliases: &'a HashMap<String, AliasDef>,
    pub allow_unknown_types: bool,
}

/// Generic parameters and `Self` in scope while resolving a type.
#[derive(Clone, Debug, Default)]
pub struct TypeEnv {
    pub params: HashMap<String, Ty>,
    pub self_ty: Option<Ty>,
}

impl TypeEnv {
    pub fn with_params(names: &[String], self_ty: Option<Ty>) -> TypeEnv {
        let mut params = HashMap::new();
        for name in names {
            params.insert(name.clone(), Ty::Param(name.clone()));
        }
        TypeEnv { params, self_ty }
    }
}

/// Canonical type name used to key `impl` blocks (`Struct`, `Enum`, `Int`, ...).
pub fn type_key(ty: &Ty) -> Option<String> {
    Some(match ty {
        Ty::Struct(name, _) | Ty::Enum(name, _) | Ty::Interface(name) => name.clone(),
        Ty::Int | Ty::IntLit => "Int".to_string(),
        Ty::IntN(bits, true) => format!("Int{}", bits),
        Ty::IntN(bits, false) => format!("UInt{}", bits),
        Ty::Float | Ty::FloatLit => "Float".to_string(),
        Ty::Float32 => "Float32".to_string(),
        Ty::Bool => "Bool".to_string(),
        Ty::Char => "Char".to_string(),
        Ty::Str | Ty::StrView => "String".to_string(),
        Ty::StrBuilder => "StringBuilder".to_string(),
        Ty::Unit => "Unit".to_string(),
        Ty::List(_) => "List".to_string(),
        Ty::Map(..) => "Map".to_string(),
        Ty::Set(_) => "Set".to_string(),
        Ty::Array(..) => "Array".to_string(),
        Ty::Range(_) => "Range".to_string(),
        Ty::Boxed(_) => "Box".to_string(),
        Ty::Shared(_) => "Shared".to_string(),
        Ty::Weak(_) => "Weak".to_string(),
        Ty::Iter(_) => "Iterator".to_string(),
        Ty::Ptr(_) => "Pointer".to_string(),
        _ => return None,
    })
}

/// Generic arguments written on a path segment's `GenericArgs` node.
fn resolve_generic_args(ctx: &TypeCtx, seg: &Node, env: &TypeEnv, diags: &mut Vec<Diagnostic>) -> Vec<Ty> {
    let Some(args) = seg_generic_args(seg) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for child in child_nodes(args) {
        if is_type_node(child.kind) {
            out.push(resolve_type_node(ctx, child, env, diags));
        } else if child.kind == NodeKind::LitInt {
            out.push(Ty::IntLit);
        } else if child.kind == NodeKind::LitFloat {
            out.push(Ty::FloatLit);
        } else if child.kind == NodeKind::ExprPath || child.kind == NodeKind::ExprField {
            // Const generic expression argument: only its kind matters here.
            out.push(Ty::IntLit);
        } else if is_expr_node(child.kind) {
            out.push(Ty::IntLit);
        }
    }
    out
}

/// Resolves a type annotation node to a [`Ty`], reporting unknown names,
/// wrong type-argument counts, and alias arity errors.
pub fn resolve_type_node(
    ctx: &TypeCtx,
    node: &Node,
    env: &TypeEnv,
    diags: &mut Vec<Diagnostic>,
) -> Ty {
    match node.kind {
        NodeKind::TypeParen | NodeKind::TypeBorrow => child_nodes(node)
            .into_iter()
            .find(|n| is_type_node(n.kind))
            .map(|inner| resolve_type_node(ctx, inner, env, diags))
            .unwrap_or(Ty::Dyn),
        NodeKind::TypeTuple => {
            let ts: Vec<Ty> = child_nodes(node)
                .into_iter()
                .filter(|n| is_type_node(n.kind))
                .map(|n| resolve_type_node(ctx, n, env, diags))
                .collect();
            if ts.is_empty() {
                Ty::Unit
            } else {
                Ty::Tuple(ts)
            }
        }
        NodeKind::TypePointer => {
            let inner = child_nodes(node)
                .into_iter()
                .find(|n| is_type_node(n.kind))
                .map(|n| resolve_type_node(ctx, n, env, diags))
                .unwrap_or(Ty::Dyn);
            Ty::Ptr(Box::new(inner))
        }
        NodeKind::TypeFn => {
            let has_arrow = has_token_text(node, ctx.src, "->");
            let types: Vec<&Node> = child_nodes(node)
                .into_iter()
                .filter(|n| is_type_node(n.kind))
                .collect();
            let (param_nodes, ret_node) = if has_arrow {
                match types.split_last() {
                    Some((last, rest)) => (rest, Some(*last)),
                    None => (&types[..], None),
                }
            } else {
                (&types[..], None)
            };
            let params: Vec<Ty> = param_nodes
                .iter()
                .map(|n| resolve_type_node(ctx, n, env, diags))
                .collect();
            let ret = ret_node
                .map(|n| resolve_type_node(ctx, n, env, diags))
                .unwrap_or(Ty::Unit);
            Ty::Fn(params, Box::new(ret))
        }
        NodeKind::TypeAny | NodeKind::TypeImpl => Ty::Dyn,
        NodeKind::TypePath => resolve_type_path(ctx, node, env, diags),
        _ => Ty::Dyn,
    }
}

fn resolve_type_path(
    ctx: &TypeCtx,
    node: &Node,
    env: &TypeEnv,
    diags: &mut Vec<Diagnostic>,
) -> Ty {
    let segs = path_segs(node);
    let Some(last) = segs.last() else {
        return Ty::Dyn;
    };
    let Some(name) = first_ident(last, ctx.src) else {
        return Ty::Dyn;
    };
    let args = resolve_generic_args(ctx, last, env, diags);

    if let Some(t) = env.params.get(&name) {
        return t.clone();
    }
    if name == "Self" {
        return env.self_ty.clone().unwrap_or(Ty::Dyn);
    }
    // User declarations take precedence over built-in type names, so a
    // program may define its own `struct Box<T>` without being shadowed.
    if let Some(def) = ctx.structs.get(&name) {
        let args = fit_args(&name, &def.type_params, args, node.span, diags);
        return Ty::Struct(name, args);
    }
    if let Some(def) = ctx.enums.get(&name) {
        let args = fit_args(&name, &def.type_params, args, node.span, diags);
        return Ty::Enum(name, args);
    }
    if ctx.interfaces.contains_key(&name) {
        return Ty::Interface(name);
    }
    if let Some(alias) = ctx.aliases.get(&name) {
        let args = fit_args(&name, &alias.type_params, args, node.span, diags);
        let mut bindings = HashMap::new();
        for (p, a) in alias.type_params.iter().zip(args.iter()) {
            bindings.insert(p.clone(), a.clone());
        }
        return alias.target.substitute(&bindings);
    }
    if let Some(t) = builtins::builtin_type(&name) {
        return t;
    }
    if let Some((min, max)) = builtins::builtin_generic_arity(&name) {
        if args.len() > max {
            diags.push(
                Diagnostic::error(
                    codes::TYPE_ARITY,
                    node.span,
                    format!(
                        "type `{}` expects at most {} type argument{}, found {}",
                        name,
                        max,
                        if max == 1 { "" } else { "s" },
                        args.len()
                    ),
                )
                .with_label("too many type arguments"),
            );
        } else if args.len() < min {
            diags.push(
                Diagnostic::error(
                    codes::TYPE_ARITY,
                    node.span,
                    format!(
                        "type `{}` expects {} type argument{}, found {}",
                        name,
                        min,
                        if min == 1 { "" } else { "s" },
                        args.len()
                    ),
                )
                .with_label("missing type arguments")
                .with_help(format!("write `{}<...>` with all type arguments", name)),
            );
        }
        return builtins::builtin_generic_type(&name, &args).unwrap_or(Ty::Dyn);
    }
    if ctx.allow_unknown_types {
        return Ty::Dyn;
    }
    diags.push(
        Diagnostic::error(codes::UNKNOWN_TYPE, node.span, format!("unknown type `{}`", name))
            .with_label("not a built-in type and not declared in this module")
            .with_help("declare it with `struct`/`enum`/`type`, import it, or use `Any` for a dynamic value"),
    );
    Ty::Dyn
}

/// Checks the type-argument count against a declaration's parameters and pads
/// missing arguments with `Dyn`.
fn fit_args(
    name: &str,
    params: &[String],
    args: Vec<Ty>,
    span: Span,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Ty> {
    if args.len() > params.len() {
        diags.push(
            Diagnostic::error(
                codes::TYPE_ARITY,
                span,
                format!(
                    "type `{}` expects {} type argument{}, found {}",
                    name,
                    params.len(),
                    if params.len() == 1 { "" } else { "s" },
                    args.len()
                ),
            )
            .with_label("too many type arguments"),
        );
    }
    let mut out = args;
    while out.len() < params.len() {
        out.push(Ty::Dyn);
    }
    out.truncate(params.len());
    out
}

// ---------------------------------------------------------------------------
// Index building
// ---------------------------------------------------------------------------

struct Builder<'a> {
    src: &'a str,
    diags: &'a mut Vec<Diagnostic>,
    index: ModuleIndex,
    items: Vec<&'a Node>,
    allow_unknown_types: bool,
}

/// Builds the module index for `tree`, reporting duplicate definitions and
/// invalid type annotations in signatures into `diags`.
pub fn build_index(tree: &Tree, src: &str, diags: &mut Vec<Diagnostic>) -> ModuleIndex {
    let mut items: Vec<&Node> = Vec::new();
    collect_items(&tree.root, &mut items);
    let mut b = Builder {
        src,
        diags,
        index: ModuleIndex::default(),
        items,
        allow_unknown_types: false,
    };
    b.register_builtin_enums();
    b.pass_names();
    b.allow_unknown_types = b.index.imports.dynamic || b.index.imports.glob;
    b.pass_aliases();
    b.pass_structs();
    b.pass_enums();
    b.pass_interfaces();
    b.pass_consts();
    b.pass_fns();
    b.pass_externs();
    b.pass_impls();
    b.index
}

/// Flattens items, descending into inline `mod` blocks.
fn collect_items<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    for child in child_nodes(node) {
        match child.kind {
            NodeKind::ModItem => {
                collect_items(child, out);
            }
            NodeKind::Program => collect_items(child, out),
            _ => out.push(child),
        }
    }
}

impl<'a> Builder<'a> {
    fn register_builtin_enums(&mut self) {
        let option = EnumDef {
            name: "Option".to_string(),
            type_params: vec!["T".to_string()],
            variants: vec![
                VariantDef {
                    name: "Some".to_string(),
                    kind: VariantKind::Tuple(vec![FieldDef {
                        name: String::new(),
                        ty: Ty::Param("T".to_string()),
                        has_default: false,
                        span: Span::point(0),
                    }]),
                    span: Span::point(0),
                },
                VariantDef {
                    name: "None".to_string(),
                    kind: VariantKind::Unit,
                    span: Span::point(0),
                },
            ],
            span: Span::point(0),
        };
        let result = EnumDef {
            name: "Result".to_string(),
            type_params: vec!["T".to_string(), "E".to_string()],
            variants: vec![
                VariantDef {
                    name: "Ok".to_string(),
                    kind: VariantKind::Tuple(vec![FieldDef {
                        name: String::new(),
                        ty: Ty::Param("T".to_string()),
                        has_default: false,
                        span: Span::point(0),
                    }]),
                    span: Span::point(0),
                },
                VariantDef {
                    name: "Err".to_string(),
                    kind: VariantKind::Tuple(vec![FieldDef {
                        name: String::new(),
                        ty: Ty::Param("E".to_string()),
                        has_default: false,
                        span: Span::point(0),
                    }]),
                    span: Span::point(0),
                },
            ],
            span: Span::point(0),
        };
        self.index.enums.insert("Option".to_string(), option);
        self.index.enums.insert("Result".to_string(), result);
    }

    fn generic_param_names(&mut self, node: &Node) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(gp) = node_of(node, NodeKind::GenericParams) {
            for p in nodes_of(gp, NodeKind::GenericParam) {
                if let Some(name) = first_ident(p, self.src) {
                    if out.contains(&name) {
                        self.diag(
                            codes::DUPLICATE,
                            p.span,
                            format!("generic parameter `{}` is declared more than once", name),
                        );
                    } else {
                        out.push(name);
                    }
                }
            }
        }
        out
    }

    fn diag(&mut self, code: &str, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic::error(code, span, message));
    }

    fn duplicate_type_check(&mut self, name: &str, span: Span, what: &str) {
        let existing = if self.index.structs.contains_key(name) {
            Some("struct")
        } else if self.index.enums.contains_key(name) && name != "Option" && name != "Result" {
            Some("enum")
        } else if self.index.interfaces.contains_key(name) {
            Some("interface")
        } else if self.index.aliases.contains_key(name) {
            Some("type alias")
        } else {
            None
        };
        if let Some(kind) = existing {
            self.diags.push(
                Diagnostic::error(
                    codes::DUPLICATE,
                    span,
                    format!(
                        "the type name `{}` is already defined as a {} in this module",
                        name, kind
                    ),
                )
                .with_label(format!("redefined here as a {}", what)),
            );
        }
    }

    fn pass_names(&mut self) {
        let items = self.items.clone();
        for item in items {
            match item.kind {
                NodeKind::FnItem => {
                    let Some(name) = first_ident(item, self.src) else {
                        continue;
                    };
                    self.index.fn_count += 1;
                    if self.index.fns.contains_key(&name) || self.index.consts.contains_key(&name)
                    {
                        self.diag(
                            codes::DUPLICATE,
                            item.span,
                            format!("function `{}` is defined more than once in this module", name),
                        );
                        continue;
                    }
                    self.index.fns.insert(
                        name.clone(),
                        FnSig {
                            name,
                            type_params: Vec::new(),
                            impl_params: Vec::new(),
                            self_type: None,
                            has_self: false,
                            params: Vec::new(),
                            ret: Ty::Unit,
                            ret_annotated: false,
                            noalloc: false,
                            effects: Vec::new(),
                            effect_span: None,
                            span: item.span,
                        },
                    );
                }
                NodeKind::StructItem => {
                    let Some(name) = first_ident(item, self.src) else {
                        continue;
                    };
                    self.index.struct_count += 1;
                    self.duplicate_type_check(&name, item.span, "struct");
                    if !self.index.structs.contains_key(&name) {
                        self.index.structs.insert(
                            name.clone(),
                            StructDef {
                                name,
                                type_params: Vec::new(),
                                fields: Vec::new(),
                                span: item.span,
                            },
                        );
                    }
                }
                NodeKind::EnumItem => {
                    let Some(name) = first_ident(item, self.src) else {
                        continue;
                    };
                    self.index.enum_count += 1;
                    self.duplicate_type_check(&name, item.span, "enum");
                    if !self.index.enums.contains_key(&name) || name == "Option" || name == "Result"
                    {
                        self.index.enums.insert(
                            name.clone(),
                            EnumDef {
                                name,
                                type_params: Vec::new(),
                                variants: Vec::new(),
                                span: item.span,
                            },
                        );
                    }
                }
                NodeKind::InterfaceItem => {
                    let Some(name) = first_ident(item, self.src) else {
                        continue;
                    };
                    self.index.interface_count += 1;
                    self.duplicate_type_check(&name, item.span, "interface");
                    if !self.index.interfaces.contains_key(&name) {
                        self.index.interfaces.insert(
                            name.clone(),
                            InterfaceDef {
                                name,
                                type_params: Vec::new(),
                                methods: HashMap::new(),
                                span: item.span,
                            },
                        );
                    }
                }
                NodeKind::TypeItem => {
                    let Some(name) = first_ident(item, self.src) else {
                        continue;
                    };
                    self.index.alias_count += 1;
                    self.duplicate_type_check(&name, item.span, "type alias");
                    if !self.index.aliases.contains_key(&name) {
                        self.index.aliases.insert(
                            name.clone(),
                            AliasDef {
                                name,
                                type_params: Vec::new(),
                                target: Ty::Dyn,
                                span: item.span,
                            },
                        );
                    }
                }
                NodeKind::ConstItem => {
                    let Some(name) = first_ident(item, self.src) else {
                        continue;
                    };
                    self.index.const_count += 1;
                    if self.index.consts.contains_key(&name) || self.index.fns.contains_key(&name) {
                        self.diag(
                            codes::DUPLICATE,
                            item.span,
                            format!("constant `{}` is defined more than once in this module", name),
                        );
                        continue;
                    }
                    self.index.consts.insert(name, Ty::Dyn);
                }
                NodeKind::UseItem => {
                    self.index.use_count += 1;
                    self.register_use(item);
                }
                NodeKind::ModItem => {
                    if let Some(name) = first_ident(item, self.src) {
                        self.index.inline_mods.insert(name);
                    }
                }
                NodeKind::TestItem | NodeKind::BenchItem => {
                    self.index.test_count += 1;
                }
                NodeKind::ImplItem => {
                    self.index.impl_count += 1;
                }
                _ => {}
            }
        }
    }

    fn register_use(&mut self, item: &Node) {
        let Some(path) = node_of(item, NodeKind::UsePath) else {
            return;
        };
        let idents = idents(path, self.src);
        if idents.is_empty() {
            return;
        }
        let glob = tokens(path)
            .iter()
            .any(|t| t.kind == TokenKind::Star || t.text(self.src) == "*");
        // Relative imports are written `use .name` or `use ../name`; a `.`
        // between two segments (`std.io.println`) is a path separator.
        let relative = self
            .src
            .get(path.span.start..path.span.end)
            .map(|t| t.trim_start().starts_with('.'))
            .unwrap_or(false)
            || tokens(path)
                .first()
                .map(|t| matches!(t.kind, TokenKind::Dot | TokenKind::DotDot))
                .unwrap_or(false);
        let alias = use_alias(item, self.src);
        let first = idents[0].as_str();
        if relative {
            self.index.imports.dynamic = true;
            if glob {
                self.index.imports.glob = true;
            } else {
                let name = alias.unwrap_or_else(|| idents[idents.len() - 1].clone());
                self.index.imports.names.insert(name, ImportEntry::Module);
            }
            return;
        }
        if first == "std" {
            if glob {
                self.index.imports.glob = true;
                return;
            }
            let name = alias.unwrap_or_else(|| idents[idents.len() - 1].clone());
            if idents.len() >= 3 {
                let dotted = idents.join(".");
                if let Some(found) = builtins::builtin_fn(&dotted) {
                    self.index
                        .imports
                        .names
                        .insert(name, ImportEntry::BuiltinFn(found.path));
                } else if let Some(ty) = builtins::builtin_assoc_const(&dotted) {
                    self.index
                        .imports
                        .names
                        .insert(name, ImportEntry::BuiltinConst(ty));
                } else {
                    self.index.imports.names.insert(name, ImportEntry::Unknown);
                }
            } else {
                self.index.imports.names.insert(name, ImportEntry::Module);
            }
            return;
        }
        // Non-std import: the checker cannot resolve other modules or packages.
        self.index.imports.dynamic = true;
        if glob {
            self.index.imports.glob = true;
            return;
        }
        let name = alias.unwrap_or_else(|| idents[idents.len() - 1].clone());
        if idents.len() == 1 {
            self.index.imports.names.insert(name, ImportEntry::Module);
        } else {
            self.index.imports.names.insert(name, ImportEntry::Unknown);
        }
    }

    fn pass_aliases(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::TypeItem)
            .collect();
        let mut aliases = std::mem::take(&mut self.index.aliases);
        for _pass in 0..2 {
            for item in &raw {
                let Some(name) = first_ident(item, self.src) else {
                    continue;
                };
                let params = self.generic_param_names(item);
                let env = TypeEnv::with_params(&params, None);
                let target = child_nodes(item)
                    .into_iter()
                    .filter(|n| is_type_node(n.kind))
                    .next_back()
                    .map(|n| {
                        let ctx = TypeCtx {
                            src: self.src,
                            structs: &self.index.structs,
                            enums: &self.index.enums,
                            interfaces: &self.index.interfaces,
                            aliases: &aliases,
                            allow_unknown_types: self.allow_unknown_types,
                        };
                        // The first pass may see forward references as `Dyn`;
                        // the second pass resolves them now that all aliases
                        // exist.
                        let mut local = Vec::new();
                        let ty = resolve_type_node(&ctx, n, &env, &mut local);
                        if _pass == 0 {
                            self.diags.extend(local);
                        }
                        ty
                    })
                    .unwrap_or(Ty::Dyn);
                aliases.insert(
                    name.clone(),
                    AliasDef {
                        name,
                        type_params: params,
                        target,
                        span: item.span,
                    },
                );
            }
        }
        self.index.aliases = aliases;
    }

    fn pass_structs(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::StructItem)
            .collect();
        for item in raw {
            let Some(name) = first_ident(item, self.src) else {
                continue;
            };
            let params = self.generic_param_names(item);
            let self_ty = Ty::Struct(name.clone(), params.iter().map(|p| Ty::Param(p.clone())).collect());
            let env = TypeEnv::with_params(&params, Some(self_ty));
            let mut fields: Vec<FieldDef> = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            for f in nodes_of(item, NodeKind::StructField) {
                let Some(fname) = first_ident(f, self.src) else {
                    continue;
                };
                let fty = child_nodes(f)
                    .into_iter()
                    .find(|n| is_type_node(n.kind))
                    .map(|n| {
                        let ctx = TypeCtx {
                            src: self.src,
                            structs: &self.index.structs,
                            enums: &self.index.enums,
                            interfaces: &self.index.interfaces,
                            aliases: &self.index.aliases,
                            allow_unknown_types: self.allow_unknown_types,
                        };
                        resolve_type_node(&ctx, n, &env, self.diags)
                    })
                    .unwrap_or(Ty::Dyn);
                if !seen.insert(fname.clone()) {
                    self.diag(
                        codes::DUPLICATE,
                        f.span,
                        format!("field `{}` is declared more than once in struct `{}`", fname, name),
                    );
                    continue;
                }
                let has_default = child_nodes(f).iter().any(|n| is_expr_node(n.kind));
                fields.push(FieldDef {
                    name: fname,
                    ty: fty,
                    has_default,
                    span: f.span,
                });
            }
            if let Some(def) = self.index.structs.get_mut(&name) {
                def.type_params = params;
                def.fields = fields;
            }
        }
    }

    fn pass_enums(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::EnumItem)
            .collect();
        for item in raw {
            let Some(name) = first_ident(item, self.src) else {
                continue;
            };
            let params = self.generic_param_names(item);
            let self_ty = Ty::Enum(name.clone(), params.iter().map(|p| Ty::Param(p.clone())).collect());
            let env = TypeEnv::with_params(&params, Some(self_ty));
            let mut variants: Vec<VariantDef> = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            for v in nodes_of(item, NodeKind::Variant) {
                let Some(vname) = first_ident(v, self.src) else {
                    continue;
                };
                let kind = match node_of(v, NodeKind::VariantPayload) {
                    None => VariantKind::Unit,
                    Some(payload) => {
                        let is_brace = tokens(payload).iter().any(|t| t.text(self.src) == "{");
                        let mut fields: Vec<FieldDef> = Vec::new();
                        for vf in nodes_of(payload, NodeKind::VariantField) {
                            let label = first_ident(vf, self.src).unwrap_or_default();
                            let fty = child_nodes(vf)
                                .into_iter()
                                .find(|n| is_type_node(n.kind))
                                .map(|n| {
                                    let ctx = TypeCtx {
                                        src: self.src,
                                        structs: &self.index.structs,
                                        enums: &self.index.enums,
                                        interfaces: &self.index.interfaces,
                                        aliases: &self.index.aliases,
                                        allow_unknown_types: self.allow_unknown_types,
                                    };
                                    resolve_type_node(&ctx, n, &env, self.diags)
                                })
                                .unwrap_or(Ty::Dyn);
                            fields.push(FieldDef {
                                name: label,
                                ty: fty,
                                has_default: false,
                                span: vf.span,
                            });
                        }
                        if is_brace {
                            VariantKind::Struct(fields)
                        } else {
                            VariantKind::Tuple(fields)
                        }
                    }
                };
                if !seen.insert(vname.clone()) {
                    self.diag(
                        codes::DUPLICATE,
                        v.span,
                        format!("variant `{}` is declared more than once in enum `{}`", vname, name),
                    );
                    continue;
                }
                variants.push(VariantDef {
                    name: vname,
                    kind,
                    span: v.span,
                });
            }
            if let Some(def) = self.index.enums.get_mut(&name) {
                def.type_params = params;
                def.variants = variants;
            }
        }
    }

    fn pass_interfaces(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::InterfaceItem)
            .collect();
        for item in raw {
            let Some(name) = first_ident(item, self.src) else {
                continue;
            };
            let params = self.generic_param_names(item);
            let self_ty = Ty::Interface(name.clone());
            let env = TypeEnv::with_params(&params, Some(self_ty));
            let mut methods = HashMap::new();
            for m in nodes_of(item, NodeKind::InterfaceFn) {
                let Some(mname) = first_ident(m, self.src) else {
                    continue;
                };
                let sig = self.resolve_fn_sig(m, &mname, &[], None, &env, true);
                methods.insert(mname, sig);
            }
            if let Some(def) = self.index.interfaces.get_mut(&name) {
                def.type_params = params;
                def.methods = methods;
            }
        }
    }

    fn pass_consts(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::ConstItem)
            .collect();
        for item in raw {
            let Some(name) = first_ident(item, self.src) else {
                continue;
            };
            let env = TypeEnv::default();
            let ty = child_nodes(item)
                .into_iter()
                .find(|n| is_type_node(n.kind))
                .map(|n| {
                    let ctx = TypeCtx {
                        src: self.src,
                        structs: &self.index.structs,
                        enums: &self.index.enums,
                        interfaces: &self.index.interfaces,
                        aliases: &self.index.aliases,
                        allow_unknown_types: self.allow_unknown_types,
                    };
                    resolve_type_node(&ctx, n, &env, self.diags)
                })
                .unwrap_or(Ty::Dyn);
            if let Some(slot) = self.index.consts.get_mut(&name) {
                *slot = ty;
            }
        }
    }

    fn pass_fns(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::FnItem)
            .collect();
        for item in raw {
            let Some(name) = first_ident(item, self.src) else {
                continue;
            };
            if self.index.fns.get(&name).map(|s| s.span) != Some(item.span) {
                // Duplicate definition: only the first one is indexed.
                continue;
            }
            let env = TypeEnv::default();
            let sig = self.resolve_fn_sig(item, &name, &[], None, &env, true);
            self.index.fns.insert(name, sig);
        }
    }

    fn pass_externs(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::ExternBlock)
            .collect();
        for block in raw {
            for f in nodes_of(block, NodeKind::ExternFn) {
                let Some(name) = first_ident(f, self.src) else {
                    continue;
                };
                let env = TypeEnv::default();
                let sig = self.resolve_fn_sig(f, &name, &[], None, &env, true);
                self.index.fns.entry(name).or_insert(sig);
            }
        }
    }

    fn pass_impls(&mut self) {
        let raw: Vec<&Node> = self
            .items
            .iter()
            .copied()
            .filter(|n| n.kind == NodeKind::ImplItem)
            .collect();
        for item in raw {
            let impl_params = self.generic_param_names(item);
            let type_nodes: Vec<&Node> = child_nodes(item)
                .into_iter()
                .filter(|n| is_type_node(n.kind))
                .collect();
            if type_nodes.is_empty() {
                continue;
            }
            let has_for = has_token_text(item, self.src, "for");
            let target_node = if has_for {
                type_nodes[type_nodes.len() - 1]
            } else {
                type_nodes[0]
            };
            let target_ty = {
                let env = TypeEnv::with_params(&impl_params, None);
                let ctx = TypeCtx {
                    src: self.src,
                    structs: &self.index.structs,
                    enums: &self.index.enums,
                    interfaces: &self.index.interfaces,
                    aliases: &self.index.aliases,
                    allow_unknown_types: self.allow_unknown_types,
                };
                resolve_type_node(&ctx, target_node, &env, self.diags)
            };
            let Some(key) = type_key(&target_ty) else {
                continue;
            };
            let env = TypeEnv::with_params(&impl_params, Some(target_ty.clone()));
            for m in nodes_of(item, NodeKind::FnItem) {
                let Some(mname) = first_ident(m, self.src) else {
                    continue;
                };
                let sig = self.resolve_fn_sig(m, &mname, &impl_params, Some(target_ty.clone()), &env, true);
                self.index.method_count += 1;
                let table = if sig.has_self {
                    self.index.methods.entry(key.clone()).or_default()
                } else {
                    self.index.assoc.entry(key.clone()).or_default()
                };
                if table.contains_key(&mname) {
                    self.diag(
                        codes::DUPLICATE,
                        m.span,
                        format!(
                            "`{}` is defined more than once for type `{}` in `impl` blocks",
                            mname, key
                        ),
                    );
                    continue;
                }
                table.insert(mname, sig);
            }
        }
    }

    /// Resolves a function-like item into a [`FnSig`]. `env` carries the
    /// enclosing generic parameters and `Self` type.
    fn resolve_fn_sig(
        &mut self,
        node: &Node,
        name: &str,
        impl_params: &[String],
        self_type: Option<Ty>,
        env: &TypeEnv,
        check_effects: bool,
    ) -> FnSig {
        let type_params = self.generic_param_names(node);
        let mut full_env = env.clone();
        for p in &type_params {
            full_env
                .params
                .insert(p.clone(), Ty::Param(p.clone()));
        }
        let mut has_self = false;
        let mut params: Vec<ParamSig> = Vec::new();
        let mut seen_names: HashSet<String> = HashSet::new();
        if let Some(ps) = node_of(node, NodeKind::Params) {
            for p in child_nodes(ps) {
                if p.kind == NodeKind::SelfParam {
                    has_self = true;
                    continue;
                }
                if p.kind != NodeKind::Param {
                    continue;
                }
                let pat = child_nodes(p).into_iter().find(|n| is_pattern_node(n.kind));
                let pname = pat.and_then(|pat| {
                    if pat.kind == NodeKind::PatPath {
                        let segs = path_segs(pat);
                        if segs.len() == 1 && node_of(pat, NodeKind::PatPayload).is_none() {
                            return first_ident(segs[0], self.src);
                        }
                    }
                    None
                });
                let pty = child_nodes(p)
                    .into_iter()
                    .find(|n| is_type_node(n.kind))
                    .map(|n| {
                        let ctx = TypeCtx {
                            src: self.src,
                            structs: &self.index.structs,
                            enums: &self.index.enums,
                            interfaces: &self.index.interfaces,
                            aliases: &self.index.aliases,
                            allow_unknown_types: self.allow_unknown_types,
                        };
                        resolve_type_node(&ctx, n, &full_env, self.diags)
                    })
                    .unwrap_or(Ty::Dyn);
                if let Some(pn) = &pname {
                    if pn != "_" && !seen_names.insert(pn.clone()) {
                        self.diag(
                            codes::DUPLICATE,
                            p.span,
                            format!("parameter `{}` is declared more than once in `{}`", pn, name),
                        );
                    }
                }
                params.push(ParamSig {
                    name: pname,
                    ty: pty,
                    span: p.span,
                });
            }
        }
        let (ret, ret_annotated) = match node_of(node, NodeKind::ReturnType) {
            None => (Ty::Unit, true),
            Some(rt) => match child_nodes(rt).into_iter().find(|n| is_type_node(n.kind)) {
                Some(tn) => {
                    let ctx = TypeCtx {
                        src: self.src,
                        structs: &self.index.structs,
                        enums: &self.index.enums,
                        interfaces: &self.index.interfaces,
                        aliases: &self.index.aliases,
                        allow_unknown_types: self.allow_unknown_types,
                    };
                    (resolve_type_node(&ctx, tn, &full_env, self.diags), true)
                }
                None => (Ty::Dyn, false),
            },
        };
        if check_effects {
            if let Some(eff) = node_of(node, NodeKind::EffectClause) {
                for effect in idents(eff, self.src) {
                    if !builtins::is_known_effect(&effect) {
                        self.diags.push(
                            Diagnostic::error(
                                codes::UNKNOWN_EFFECT,
                                eff.span,
                                format!("unknown effect `{}`", effect),
                            )
                            .with_label("not a known effect name")
                            .with_help(format!(
                                "known effects are: {}",
                                builtins::KNOWN_EFFECTS.join(", ")
                            )),
                        );
                    }
                }
            }
        }
        FnSig {
            name: name.to_string(),
            type_params,
            impl_params: impl_params.to_vec(),
            self_type,
            has_self,
            params,
            ret,
            ret_annotated,
            noalloc: effects::has_noalloc(node, self.src),
            effects: effects::effect_names(node, self.src),
            effect_span: effects::effect_span(node),
            span: node.span,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_key_covers_primitives_and_named_types() {
        assert_eq!(type_key(&Ty::Int), Some("Int".to_string()));
        assert_eq!(type_key(&Ty::IntN(8, false)), Some("UInt8".to_string()));
        assert_eq!(
            type_key(&Ty::Struct("Point".to_string(), vec![])),
            Some("Point".to_string())
        );
        assert_eq!(type_key(&Ty::Dyn), None);
    }

    #[test]
    fn env_params_resolve_to_param_types() {
        let env = TypeEnv::with_params(&["T".to_string()], None);
        assert_eq!(env.params.get("T"), Some(&Ty::Param("T".to_string())));
    }
}

/// The `name` in `use path as name`, if present.
fn use_alias(item: &Node, src: &str) -> Option<String> {
    let toks = tokens(item);
    let mut seen_as = false;
    for t in toks {
        let text = t.text(src);
        if seen_as && t.kind == TokenKind::Ident {
            return Some(text.to_string());
        }
        if text == "as" {
            seen_as = true;
        }
    }
    None
}
