//! Cantle 0.1 soyut sözdizimi ağacı (CST: betik yaprak düğümleriyle birlikte).
//!
//! Ağaç, ayrıştırıcının ürettiği *betikli* (concrete) ağaçtır: her düğüm bir
//! [`NodeKind`] taşır, çocukları ya başka düğümler ya da ham belirteçlerdir.
//! Bu sayede kaynak metnin tamamı kayıpsız temsil edilir; biçimlendirici,
//! dil sunucusu ve tanılama araçları aynı ağacı kullanabilir.
//!
//! 0.1 iskeleti ağaç üzerinde anlam çözümlemesi yapmaz; `cantle check` yalnızca
//! sözlüksel ve sözdizimsel tanıları raporlar.

use cantle_diag::Span;
use cantle_lexer::Token;

/// Ağaç düğümü türleri. Adlar kararlıdır; `parse --json` ve dökümlerde
/// bu adlar kullanılır (küçük harf, alt çizgili).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum NodeKind {
    // Kök
    Program,
    /// Hata kurtarma sırasında atlanan bölge.
    Error,

    // Öğeler
    FnItem,
    StructItem,
    EnumItem,
    InterfaceItem,
    ImplItem,
    ConstItem,
    TypeItem,
    UseItem,
    ModItem,
    ExternBlock,
    ExternFn,
    TestItem,
    BenchItem,
    ActorItem,
    ActorField,
    Attribute,
    AttrArg,
    GenericParams,
    GenericParam,
    Bounds,
    EffectClause,
    Params,
    Param,
    SelfParam,
    ReturnType,
    StructField,
    Variant,
    VariantPayload,
    VariantField,
    InterfaceFn,
    AssociatedType,
    UsePath,

    // Deyimler
    Block,
    LetStmt,
    ExpectStmt,
    AssignStmt,
    ExprStmt,

    // Desenler
    PatWildcard,
    PatLiteral,
    PatNegInt,
    PatTuple,
    PatSlice,
    PatPath,
    PatPayload,
    PatStruct,
    PatBinding,
    PatRange,
    PatOr,
    PatRest,
    FieldPattern,

    // Değişmezler
    LitInt,
    LitFloat,
    LitStr,
    LitRawStr,
    LitChar,
    LitBool,
    LitNull,
    StrInterp,

    // İfadeler
    ExprPath,
    PathSeg,
    EnumShorthand,
    ExprParen,
    ExprTuple,
    ExprArray,
    ExprArrayRepeat,
    ExprBlock,
    ExprIf,
    Condition,
    ElseBranch,
    ExprMatch,
    MatchArm,
    ExprWhile,
    ExprFor,
    ExprLoop,
    ExprLabeled,
    ExprParFor,
    ParBind,
    ReduceClause,
    ExprClosure,
    ClosureParams,
    ClosureParam,
    ExprUnsafe,
    ExprRegion,
    ExprReturn,
    ExprBreak,
    ExprContinue,
    ExprSelf,
    ExprBinary,
    ExprUnary,
    ExprRange,
    ExprField,
    ExprTupleIndex,
    ExprPathAccess,
    ExprTurbofish,
    ExprCall,
    ArgList,
    Arg,
    ExprIndex,
    ExprTry,
    ExprStructLit,
    StructLitField,

    // Türler
    TypePath,
    TypeParen,
    TypeTuple,
    TypePointer,
    TypeFn,
    TypeAny,
    TypeImpl,
    TypeBorrow,
    GenericArgs,
    ShapeArg,
    ShapeDim,
}

impl NodeKind {
    /// Düğüm türünün kararlı adı (döküm ve JSON çıktısı).
    pub fn name(self) -> &'static str {
        use NodeKind::*;
        match self {
            Program => "program",
            Error => "hata",
            FnItem => "fn_item",
            StructItem => "struct_item",
            EnumItem => "enum_item",
            InterfaceItem => "interface_item",
            ImplItem => "impl_item",
            ConstItem => "const_item",
            TypeItem => "type_item",
            UseItem => "use_item",
            ModItem => "mod_item",
            ExternBlock => "extern_block",
            ExternFn => "extern_fn",
            TestItem => "test_item",
            BenchItem => "bench_item",
            ActorItem => "actor_item",
            ActorField => "actor_field",
            Attribute => "attribute",
            AttrArg => "attr_arg",
            GenericParams => "generic_params",
            GenericParam => "generic_param",
            Bounds => "bounds",
            EffectClause => "effect_clause",
            Params => "params",
            Param => "param",
            SelfParam => "self_param",
            ReturnType => "return_type",
            StructField => "struct_field",
            Variant => "variant",
            VariantPayload => "variant_payload",
            VariantField => "variant_field",
            InterfaceFn => "interface_fn",
            AssociatedType => "associated_type",
            UsePath => "use_path",
            Block => "block",
            LetStmt => "let_stmt",
            ExpectStmt => "expect_stmt",
            AssignStmt => "assign_stmt",
            ExprStmt => "expr_stmt",
            PatWildcard => "pat_wildcard",
            PatLiteral => "pat_literal",
            PatNegInt => "pat_neg_int",
            PatTuple => "pat_tuple",
            PatSlice => "pat_slice",
            PatPath => "pat_path",
            PatPayload => "pat_payload",
            PatStruct => "pat_struct",
            PatBinding => "pat_binding",
            PatRange => "pat_range",
            PatOr => "pat_or",
            PatRest => "pat_rest",
            FieldPattern => "field_pattern",
            LitInt => "lit_int",
            LitFloat => "lit_float",
            LitStr => "lit_str",
            LitRawStr => "lit_raw_str",
            LitChar => "lit_char",
            LitBool => "lit_bool",
            LitNull => "lit_null",
            StrInterp => "str_interp",
            ExprPath => "expr_path",
            PathSeg => "path_seg",
            EnumShorthand => "enum_shorthand",
            ExprParen => "expr_paren",
            ExprTuple => "expr_tuple",
            ExprArray => "expr_array",
            ExprArrayRepeat => "expr_array_repeat",
            ExprBlock => "expr_block",
            ExprIf => "expr_if",
            Condition => "condition",
            ElseBranch => "else_branch",
            ExprMatch => "expr_match",
            MatchArm => "match_arm",
            ExprWhile => "expr_while",
            ExprFor => "expr_for",
            ExprLoop => "expr_loop",
            ExprLabeled => "expr_labeled",
            ExprParFor => "expr_par_for",
            ParBind => "par_bind",
            ReduceClause => "reduce_clause",
            ExprClosure => "expr_closure",
            ClosureParams => "closure_params",
            ClosureParam => "closure_param",
            ExprUnsafe => "expr_unsafe",
            ExprRegion => "expr_region",
            ExprReturn => "expr_return",
            ExprBreak => "expr_break",
            ExprContinue => "expr_continue",
            ExprSelf => "expr_self",
            ExprBinary => "expr_binary",
            ExprUnary => "expr_unary",
            ExprRange => "expr_range",
            ExprField => "expr_field",
            ExprTupleIndex => "expr_tuple_index",
            ExprPathAccess => "expr_path_access",
            ExprTurbofish => "expr_turbofish",
            ExprCall => "expr_call",
            ArgList => "arg_list",
            Arg => "arg",
            ExprIndex => "expr_index",
            ExprTry => "expr_try",
            ExprStructLit => "expr_struct_lit",
            StructLitField => "struct_lit_field",
            TypePath => "type_path",
            TypeParen => "type_paren",
            TypeTuple => "type_tuple",
            TypePointer => "type_pointer",
            TypeFn => "type_fn",
            TypeAny => "type_any",
            TypeImpl => "type_impl",
            TypeBorrow => "type_borrow",
            GenericArgs => "generic_args",
            ShapeArg => "shape_arg",
            ShapeDim => "shape_dim",
        }
    }
}

/// Ağacın bir çocuğu: ya alt düğüm ya da ham belirteç (yaprak).
#[derive(Clone, Debug)]
pub enum Element {
    Node(Node),
    Token(Token),
}

impl Element {
    pub fn as_node(&self) -> Option<&Node> {
        match self {
            Element::Node(n) => Some(n),
            Element::Token(_) => None,
        }
    }
    pub fn as_token(&self) -> Option<&Token> {
        match self {
            Element::Token(t) => Some(t),
            Element::Node(_) => None,
        }
    }
    pub fn span(&self) -> Span {
        match self {
            Element::Node(n) => n.span,
            Element::Token(t) => t.span,
        }
    }
}

/// Betikli ağaç düğümü.
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    /// Düğümün kaynaktaki aralığı (çocukların en dışındaki sınırlar).
    pub span: Span,
    pub children: Vec<Element>,
}

impl Node {
    pub fn new(kind: NodeKind, span: Span, children: Vec<Element>) -> Node {
        Node { kind, span, children }
    }
    pub fn push_node(&mut self, n: Node) {
        self.span = self.span.to(n.span);
        self.children.push(Element::Node(n));
    }
    pub fn push_token(&mut self, t: Token) {
        self.span = self.span.to(t.span);
        self.children.push(Element::Token(t));
    }
    /// Doğrudan çocuk düğümler arasında ilk `kind` türündekini bulur.
    pub fn child_node(&self, kind: NodeKind) -> Option<&Node> {
        self.children
            .iter()
            .filter_map(|e| e.as_node())
            .find(|n| n.kind == kind)
    }
    /// Doğrudan çocuk düğümler arasında `kind` türündekileri sırayla döndürür.
    pub fn child_nodes(&self, kind: NodeKind) -> Vec<&Node> {
        self.children
            .iter()
            .filter_map(|e| e.as_node())
            .filter(|n| n.kind == kind)
            .collect()
    }

    /// Girintili S-ifadesi dökümü (insan-okur `cantle parse` çıktısı).
    /// Belirteç yaprakları `src` kaynağından kesilerek yazılır.
    pub fn dump(&self, src: &str) -> String {
        let mut out = String::new();
        self.dump_into(&mut out, 0, src);
        out
    }

    fn dump_into(&self, out: &mut String, indent: usize, src: &str) {
        for _ in 0..indent {
            out.push_str("  ");
        }
        out.push('(');
        out.push_str(self.kind.name());
        for child in &self.children {
            match child {
                Element::Node(n) => {
                    out.push('\n');
                    n.dump_into(out, indent + 1, src);
                }
                Element::Token(t) => {
                    out.push(' ');
                    out.push_str(t.kind.name());
                    out.push(':');
                    out.push_str(&quote(t.text(src)));
                }
            }
        }
        out.push(')');
    }

    /// JSON dökümü: `{"tur":..., "bas":..., "son":..., "cocuklar":[...]}`.
    pub fn dump_json(&self, src: &str) -> String {
        let mut out = String::new();
        self.json_into(&mut out, src);
        out
    }

    fn json_into(&self, out: &mut String, src: &str) {
        out.push_str("{\"tur\":\"");
        out.push_str(self.kind.name());
        out.push_str("\",\"baş\":");
        out.push_str(&self.span.start.to_string());
        out.push_str(",\"son\":");
        out.push_str(&self.span.end.to_string());
        out.push_str(",\"çocuklar\":[");
        for (i, child) in self.children.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            match child {
                Element::Node(n) => n.json_into(out, src),
                Element::Token(t) => {
                    out.push_str("{\"tur\":\"belirteç\",\"değer\":");
                    out.push_str(&json_string(t.text(src)));
                    out.push_str(",\"baş\":");
                    out.push_str(&t.span.start.to_string());
                    out.push_str(",\"son\":");
                    out.push_str(&t.span.end.to_string());
                    out.push('}');
                }
            }
        }
        out.push_str("]}");
    }
}

/// Ağacın kökü.
#[derive(Clone, Debug)]
pub struct Tree {
    pub root: Node,
}

impl Tree {
    pub fn dump(&self, src: &str) -> String {
        self.root.dump(src)
    }
    pub fn dump_json(&self, src: &str) -> String {
        self.root.dump_json(src)
    }
}

/// Dökümde dizge metinlerini tırnaklar (kaçışlar korunur).
fn quote(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('"');
    for c in text.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// JSON dizgesi (kaçışlı).
pub fn json_string(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('"');
    for c in text.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}
