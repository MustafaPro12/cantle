//! Program model: items extracted from the CST once before execution.
//!
//! The parser produces a lossy concrete syntax tree. The interpreter keeps the
//! tree for function bodies and expressions, and pre-indexes top-level items
//! (functions, structs, enums, impl methods, constants, imports, tests) so name
//! resolution and method lookup are cheap.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cantle_diag::Span;
use cantle_lexer::{Token, TokenKind};
use cantle_parser::{Element, Node, NodeKind};

use crate::value::{EnumPayload, FnDef, ParamDef, ParamMode, Value};

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: Rc<str>,
    pub default: Option<Rc<Node>>,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: Rc<str>,
    pub fields: Vec<FieldDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum VariantKind {
    Unit,
    /// Tuple payload; entries are optional field labels (`Daire(r: Float)`).
    Tuple(Vec<Option<Rc<str>>>),
    /// Named-field payload.
    Struct(Vec<Rc<str>>),
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: Rc<str>,
    pub kind: VariantKind,
}

#[derive(Clone, Debug)]
pub struct EnumDef {
    pub name: Rc<str>,
    pub variants: Vec<VariantDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct UseDecl {
    /// Path segments, e.g. `["std", "io", "print"]` or `["std", "io"]` for a glob.
    ///
    /// Relative imports keep their leading `.` and `..` segments, so
    /// `use ./helpers` is stored as `[".", "helpers"]` and `use ../shared/x`
    /// as `["..", "shared", "x"]`.
    pub path: Vec<String>,
    pub alias: Option<String>,
    pub glob: bool,
    pub span: Span,
    /// True when the path starts with `./` or `../` (resolved relative to the
    /// importing file instead of the project namespace).
    pub relative: bool,
    /// True for `pub use ...` re-exports.
    pub reexport: bool,
}

impl UseDecl {
    /// The name a non-glob import binds in the importing module.
    pub fn bound_name(&self) -> Option<String> {
        if let Some(a) = &self.alias {
            return Some(a.clone());
        }
        self.path.last().cloned()
    }
}

#[derive(Clone, Debug)]
pub struct TestBlock {
    pub name: String,
    pub block: Rc<Node>,
    pub span: Span,
}

/// Pre-indexed program items.
#[derive(Clone)]
pub struct Program {
    pub fns: HashMap<String, Rc<FnDef>>,
    pub structs: HashMap<String, Rc<StructDef>>,
    pub enums: HashMap<String, Rc<EnumDef>>,
    /// Variant name -> `(enum name, variant name)` for unqualified lookup.
    pub variant_index: HashMap<String, Vec<(Rc<str>, Rc<str>)>>,
    /// Methods with a `self` receiver: type name -> method name -> definition.
    pub methods: HashMap<String, HashMap<String, Rc<FnDef>>>,
    /// Associated functions without `self`: type name -> name -> definition.
    pub assoc: HashMap<String, HashMap<String, Rc<FnDef>>>,
    pub consts: Vec<(Rc<str>, Rc<Node>, Span)>,
    pub uses: Vec<UseDecl>,
    /// Names declared with `pub` (exported when the file is imported as a module).
    pub pub_fns: HashSet<String>,
    pub pub_structs: HashSet<String>,
    pub pub_enums: HashSet<String>,
    pub pub_consts: HashSet<String>,
    pub tests: Vec<TestBlock>,
    pub benches: Vec<TestBlock>,
    pub warnings: Vec<String>,
}

impl Program {
    /// Builds the program index from a parsed program root.
    pub fn build(root: &Node, src: &str) -> Program {
        let mut prog = Program {
            fns: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            variant_index: HashMap::new(),
            methods: HashMap::new(),
            assoc: HashMap::new(),
            consts: Vec::new(),
            uses: Vec::new(),
            pub_fns: HashSet::new(),
            pub_structs: HashSet::new(),
            pub_enums: HashSet::new(),
            pub_consts: HashSet::new(),
            tests: Vec::new(),
            benches: Vec::new(),
            warnings: Vec::new(),
        };
        prog.register_builtin_enums();
        prog.collect_items(root, src);
        prog
    }

    fn register_builtin_enums(&mut self) {
        let option = EnumDef {
            name: Rc::from("Option"),
            variants: vec![
                VariantDef {
                    name: Rc::from("Some"),
                    kind: VariantKind::Tuple(vec![None]),
                },
                VariantDef {
                    name: Rc::from("None"),
                    kind: VariantKind::Unit,
                },
            ],
            span: Span::new(0, 0),
        };
        let result = EnumDef {
            name: Rc::from("Result"),
            variants: vec![
                VariantDef {
                    name: Rc::from("Ok"),
                    kind: VariantKind::Tuple(vec![None]),
                },
                VariantDef {
                    name: Rc::from("Err"),
                    kind: VariantKind::Tuple(vec![None]),
                },
            ],
            span: Span::new(0, 0),
        };
        for e in [option, result] {
            for v in &e.variants {
                self.variant_index
                    .entry(v.name.to_string())
                    .or_default()
                    .push((e.name.clone(), v.name.clone()));
            }
            self.enums.insert(e.name.to_string(), Rc::new(e));
        }
    }

    fn collect_items(&mut self, root: &Node, src: &str) {
        for child in root.children.iter().filter_map(|e| e.as_node()) {
            self.collect_item(child, src);
        }
    }

    fn collect_item(&mut self, item: &Node, src: &str) {
        let is_pub = has_pub_modifier(item, src);
        match item.kind {
            NodeKind::FnItem => {
                if let Some(def) = parse_fn_def(item, src) {
                    if is_pub {
                        self.pub_fns.insert(def.name.to_string());
                    }
                    self.fns.insert(def.name.to_string(), Rc::new(def));
                }
            }
            NodeKind::StructItem => {
                if let Some(sd) = parse_struct_def(item, src) {
                    if is_pub {
                        self.pub_structs.insert(sd.name.to_string());
                    }
                    self.structs.insert(sd.name.to_string(), Rc::new(sd));
                }
            }
            NodeKind::EnumItem => {
                if let Some(ed) = parse_enum_def(item, src) {
                    for v in &ed.variants {
                        self.variant_index
                            .entry(v.name.to_string())
                            .or_default()
                            .push((ed.name.clone(), v.name.clone()));
                    }
                    if is_pub {
                        self.pub_enums.insert(ed.name.to_string());
                    }
                    self.enums.insert(ed.name.to_string(), Rc::new(ed));
                }
            }
            NodeKind::ImplItem => self.collect_impl(item, src),
            NodeKind::ConstItem => {
                let name = first_ident_token(item, src).unwrap_or_default();
                if let Some(expr) = node_after_token(item, src, "=") {
                    if is_pub {
                        self.pub_consts.insert(name.clone());
                    }
                    self.consts
                        .push((Rc::from(name.as_str()), Rc::new(expr.clone()), item.span));
                }
            }
            NodeKind::UseItem => self.collect_use(item, src, is_pub),
            NodeKind::TestItem | NodeKind::BenchItem => {
                if let Some(tb) = parse_test_block(item, src) {
                    if item.kind == NodeKind::TestItem {
                        self.tests.push(tb);
                    } else {
                        self.benches.push(tb);
                    }
                }
            }
            NodeKind::ModItem => {
                // Inline modules: register their items as if they were top-level
                // (the 0.1 interpreter has a single namespace per file).
                if let Some(block) = item.child_node(NodeKind::Block) {
                    self.collect_items(block, src);
                } else {
                    for child in item.children.iter().filter_map(|e| e.as_node()) {
                        self.collect_item(child, src);
                    }
                }
            }
            NodeKind::InterfaceItem => {
                // Interfaces are accepted syntactically; default methods are not
                // available to the dynamic interpreter yet.
            }
            NodeKind::TypeItem => {
                // Type aliases are erased by the dynamic interpreter.
            }
            NodeKind::ExternBlock => {}
            NodeKind::ActorItem => {
                self.warnings
                    .push("actor items are not executed by the interpreter yet".to_string());
            }
            _ => {}
        }
    }

    fn collect_impl(&mut self, item: &Node, src: &str) {
        let type_nodes: Vec<&Node> = item
            .children
            .iter()
            .filter_map(|e| e.as_node())
            .filter(|n| is_type_node(n.kind))
            .collect();
        let has_for = item
            .children
            .iter()
            .filter_map(|e| e.as_token())
            .any(|t| t.text(src) == "for");
        let target = if has_for {
            type_nodes.last().copied()
        } else {
            type_nodes.first().copied()
        };
        let Some(target) = target else { return };
        let Some(type_name) = type_node_name(target, src) else {
            return;
        };
        for m in item.child_nodes(NodeKind::FnItem) {
            if let Some(def) = parse_fn_def(m, src) {
                let def = Rc::new(def);
                if def.self_mode.is_some() {
                    self.methods
                        .entry(type_name.clone())
                        .or_default()
                        .insert(def.name.to_string(), def);
                } else {
                    self.assoc
                        .entry(type_name.clone())
                        .or_default()
                        .insert(def.name.to_string(), def);
                }
            }
        }
    }

    fn collect_use(&mut self, item: &Node, src: &str, reexport: bool) {
        let Some(path_node) = item.child_node(NodeKind::UsePath) else {
            return;
        };
        let mut path = Vec::new();
        let mut glob = false;
        let toks: Vec<&Token> = path_node.children.iter().filter_map(|e| e.as_token()).collect();
        let relative = matches!(
            toks.first().map(|t| t.kind),
            Some(TokenKind::Dot) | Some(TokenKind::DotDot)
        );
        let mut seen_name = false;
        for t in &toks {
            match t.kind {
                TokenKind::Ident => {
                    seen_name = true;
                    path.push(t.text(src).to_string());
                }
                // Leading `.` / `..` segments belong to a relative path;
                // later dots only separate segments (`std.math.sqrt`).
                TokenKind::Dot if relative && !seen_name => path.push(".".to_string()),
                TokenKind::DotDot if relative && !seen_name => path.push("..".to_string()),
                _ if t.text(src) == "*" => glob = true,
                _ => {}
            }
        }
        if path.is_empty() {
            return;
        }
        // An alias is the identifier that follows the `as` keyword.
        let mut alias = None;
        let toks: Vec<&Token> = item.children.iter().filter_map(|e| e.as_token()).collect();
        for (i, t) in toks.iter().enumerate() {
            if t.kind == TokenKind::Ident && t.text(src) == "as" {
                if let Some(next) = toks.get(i + 1) {
                    if next.kind == TokenKind::Ident {
                        alias = Some(next.text(src).to_string());
                    }
                }
                break;
            }
        }
        self.uses.push(UseDecl {
            path,
            alias,
            glob,
            span: item.span,
            relative,
            reexport,
        });
    }

    /// Finds a variant definition by enum name and variant name.
    pub fn find_variant(&self, enum_name: &str, variant: &str) -> Option<&VariantDef> {
        self.enums
            .get(enum_name)
            .and_then(|e| e.variants.iter().find(|v| &*v.name == variant))
    }
}

// ---------------------------------------------------------------------------
// CST extraction helpers
// ---------------------------------------------------------------------------

pub fn is_type_node(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::TypePath
            | NodeKind::TypeParen
            | NodeKind::TypeTuple
            | NodeKind::TypePointer
            | NodeKind::TypeFn
            | NodeKind::TypeAny
            | NodeKind::TypeImpl
            | NodeKind::TypeBorrow
    )
}

/// True when an item node carries a `pub` modifier.
pub fn has_pub_modifier(item: &Node, src: &str) -> bool {
    item.children
        .iter()
        .filter_map(|e| e.as_token())
        .any(|t| t.kind == TokenKind::KwPub && t.text(src) == "pub")
}

/// Name of a type node (`Nokta`, `List`, ...); generic arguments are ignored.
pub fn type_node_name(node: &Node, src: &str) -> Option<String> {
    match node.kind {
        NodeKind::TypePath => node
            .child_nodes(NodeKind::PathSeg)
            .first()
            .and_then(|seg| first_ident_token(seg, src)),
        NodeKind::TypeParen | NodeKind::TypeBorrow | NodeKind::TypePointer => node
            .children
            .iter()
            .filter_map(|e| e.as_node())
            .find(|n| is_type_node(n.kind))
            .and_then(|n| type_node_name(n, src)),
        _ => None,
    }
}

pub fn first_node(node: &Node) -> Option<&Node> {
    node.children.iter().find_map(|e| e.as_node())
}

pub fn first_token(node: &Node) -> Option<&Token> {
    node.children.iter().find_map(|e| e.as_token())
}

/// Text of a plain single-segment path (`name`, with no `::` and no generics).
/// Used as a zero-allocation fast path for the most common expressions.
pub fn plain_single_path<'a>(node: &Node, src: &'a str) -> Option<&'a str> {
    if node.kind != NodeKind::ExprPath {
        return None;
    }
    let mut nodes = node.children.iter().filter_map(|e| e.as_node());
    let seg = nodes.next()?;
    if nodes.next().is_some() {
        return None;
    }
    if seg.kind != NodeKind::PathSeg || seg.children.len() != 1 {
        return None;
    }
    let tok = seg.children[0].as_token()?;
    if tok.kind != TokenKind::Ident {
        return None;
    }
    Some(tok.text(src))
}

pub fn first_ident_token(node: &Node, src: &str) -> Option<String> {
    node.children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == TokenKind::Ident)
        .map(|t| t.text(src).to_string())
}

pub fn node_after_token<'a>(node: &'a Node, src: &str, text: &str) -> Option<&'a Node> {
    let mut seen = false;
    for el in &node.children {
        match el {
            Element::Token(t) => {
                if seen {
                    continue;
                }
                if t.text(src) == text {
                    seen = true;
                }
            }
            Element::Node(n) => {
                if seen {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub fn string_token_value(tok: &Token) -> String {
    if let Some(parts) = &tok.parts {
        let mut out = String::new();
        for p in parts {
            if let cantle_lexer::StringPart::Text(t) = p {
                out.push_str(t);
            }
        }
        out
    } else {
        String::new()
    }
}

/// Extracts a function definition from a `fn_item` node.
pub fn parse_fn_def(node: &Node, src: &str) -> Option<FnDef> {
    let name = first_ident_token(node, src)?;
    let mut self_mode = None;
    let mut params = Vec::new();
    if let Some(ps) = node.child_node(NodeKind::Params) {
        for p in ps.children.iter().filter_map(|e| e.as_node()) {
            match p.kind {
                NodeKind::SelfParam => {
                    self_mode = Some(param_mode_from_tokens(p, src));
                }
                NodeKind::Param => {
                    let mode = param_mode_from_tokens(p, src);
                    let pattern = first_node(p)?;
                    let pname = pattern_simple_name(pattern, src);
                    params.push(ParamDef {
                        name: pname,
                        pattern: Rc::new(pattern.clone()),
                        mode,
                    });
                }
                _ => {}
            }
        }
    }
    let body = node.child_node(NodeKind::Block)?;
    let noalloc = node
        .child_nodes(NodeKind::Attribute)
        .iter()
        .any(|a| first_ident_token(a, src).as_deref() == Some("noalloc"));
    Some(FnDef {
        name: Rc::from(name.as_str()),
        params,
        self_mode,
        body: Rc::new(body.clone()),
        span: node.span,
        noalloc,
    })
}

fn param_mode_from_tokens(node: &Node, src: &str) -> ParamMode {
    for t in node.children.iter().filter_map(|e| e.as_token()) {
        match t.text(src) {
            "inout" => return ParamMode::Inout,
            "sink" => return ParamMode::Sink,
            _ => {}
        }
    }
    ParamMode::Read
}

/// Simple binding name of a pattern (`x` -> `Some("x")`).
pub fn pattern_simple_name(pat: &Node, src: &str) -> Option<Rc<str>> {
    if pat.kind == NodeKind::PatPath {
        let segs = pat_path_segs(pat, src);
        let has_payload = pat.child_node(NodeKind::PatPayload).is_some();
        if segs.len() == 1 && !has_payload {
            return Some(Rc::from(segs[0].as_str()));
        }
    }
    None
}

/// Path segments of a `pat_path` or `pat_struct` node.
pub fn pat_path_segs(node: &Node, src: &str) -> Vec<String> {
    node.child_nodes(NodeKind::PathSeg)
        .iter()
        .filter_map(|seg| first_ident_token(seg, src))
        .collect()
}

fn parse_struct_def(node: &Node, src: &str) -> Option<StructDef> {
    let name = first_ident_token(node, src)?;
    let mut fields = Vec::new();
    for f in node.child_nodes(NodeKind::StructField) {
        let Some(fname) = first_ident_token(f, src) else {
            continue;
        };
        let default = node_after_token(f, src, "=").map(|n| Rc::new(n.clone()));
        fields.push(FieldDef {
            name: Rc::from(fname.as_str()),
            default,
        });
    }
    Some(StructDef {
        name: Rc::from(name.as_str()),
        fields,
        span: node.span,
    })
}

fn parse_enum_def(node: &Node, src: &str) -> Option<EnumDef> {
    let name = first_ident_token(node, src)?;
    let mut variants = Vec::new();
    for v in node.child_nodes(NodeKind::Variant) {
        let Some(vname) = first_ident_token(v, src) else {
            continue;
        };
        let kind = match v.child_node(NodeKind::VariantPayload) {
            None => VariantKind::Unit,
            Some(payload) => {
                let open = payload.children.iter().find_map(|e| e.as_token());
                let is_paren = open.map(|t| t.kind == TokenKind::LParen).unwrap_or(false);
                let mut field_names: Vec<Option<Rc<str>>> = Vec::new();
                for vf in payload.child_nodes(NodeKind::VariantField) {
                    // A field label is a direct `ident :` pair before the type node.
                    let mut label = None;
                    let toks: Vec<&Token> = vf.children.iter().filter_map(|e| e.as_token()).collect();
                    if let Some(pos) = toks.iter().position(|t| t.kind == TokenKind::Colon) {
                        if pos > 0 && toks[pos - 1].kind == TokenKind::Ident {
                            label = Some(Rc::from(toks[pos - 1].text(src)));
                        }
                    }
                    if is_paren {
                        field_names.push(label);
                    } else if let Some(l) = label {
                        field_names.push(Some(l));
                    } else {
                        field_names.push(None);
                    }
                }
                if is_paren {
                    VariantKind::Tuple(field_names)
                } else {
                    VariantKind::Struct(
                        field_names
                            .into_iter()
                            .enumerate()
                            .map(|(i, l)| l.unwrap_or_else(|| Rc::from(format!("_{}", i).as_str())))
                            .collect(),
                    )
                }
            }
        };
        variants.push(VariantDef {
            name: Rc::from(vname.as_str()),
            kind,
        });
    }
    Some(EnumDef {
        name: Rc::from(name.as_str()),
        variants,
        span: node.span,
    })
}

fn parse_test_block(node: &Node, src: &str) -> Option<TestBlock> {
    let name_tok = node
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == TokenKind::StrLit || t.kind == TokenKind::RawStrLit)?;
    let name = string_token_value(name_tok);
    let block = node.child_node(NodeKind::Block)?;
    let _ = src;
    Some(TestBlock {
        name,
        block: Rc::new(block.clone()),
        span: node.span,
    })
}

/// Convenience: builds a `Unit` payload helper used by enum construction.
pub fn unit_payload() -> EnumPayload {
    EnumPayload::Unit
}

/// Convenience: a `Value` from a token's string value.
pub fn token_string_value(tok: &Token) -> Value {
    Value::str(string_token_value(tok))
}
