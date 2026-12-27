//! Recursive-descent parser (Cantle 0.1).
//!
//! The parser makes a single pass: it consumes tokens in order, builds the concrete tree
//! ([`crate::ast`]), and accumulates the syntax errors it encounters with `E00xx`
//! codes. Error recovery skips to a newline (or a closing
//! delimiter); each loop iteration is guaranteed to make progress.

use crate::ast::{Element, Node, NodeKind, Tree};
use cantle_diag::{sort_diagnostics, Diagnostic, Span};
use cantle_lexer::{lex_at, StringPart, Token, TokenKind};
use cantle_lexer::TokenKind::*;

/// Maximum nesting depth (to prevent stack overflow).
const MAX_DEPTH: usize = 128;
/// Maximum number of diagnostics the parser will produce for one file.
const MAX_DIAGNOSTICS: usize = 64;

/// Parse result: tree plus lexical and syntax diagnostics.
#[derive(Clone, Debug)]
pub struct ParseResult {
    pub tree: Tree,
    /// Lexical (`E00xx`) and syntax diagnostics, sorted by location.
    pub diagnostics: Vec<Diagnostic>,
}

impl ParseResult {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.is_error())
    }
}

/// Parses a complete source file (a sequence of items).
///
/// The returned diagnostics also include lexer diagnostics.
pub fn parse(src: &str, file: &str) -> ParseResult {
    let lexed = cantle_lexer::lex(src);
    let mut diags = lexed.diagnostics;
    let mut p = Parser::new(src, file, lexed.tokens);
    let root = p.parse_program();
    diags.extend(p.diagnostics);
    sort_diagnostics(&mut diags);
    ParseResult { tree: Tree { root }, diagnostics: diags }
}

/// Parses a sequence of statements (for example, a function body); the root node has kind `block`
/// but has no braces.
pub fn parse_fragment(src: &str, file: &str) -> ParseResult {
    let lexed = cantle_lexer::lex(src);
    let mut diags = lexed.diagnostics;
    let mut p = Parser::new(src, file, lexed.tokens);
    let root = p.parse_fragment_root();
    diags.extend(p.diagnostics);
    sort_diagnostics(&mut diags);
    ParseResult { tree: Tree { root }, diagnostics: diags }
}

/// Parser state.
pub struct Parser<'a> {
    src: &'a str,
    file: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    pub diagnostics: Vec<Diagnostic>,
    depth: usize,
    depth_reported: bool,
    capped: bool,
    /// End of the last consumed token (used to close node spans).
    last_end: usize,
}

impl<'a> Parser<'a> {
    /// Creates a parser from a token sequence (which must end with `Eof`).
    pub fn new(src: &'a str, file: &'a str, tokens: Vec<Token>) -> Parser<'a> {
        Parser {
            src,
            file,
            tokens,
            pos: 0,
            diagnostics: Vec::new(),
            depth: 0,
            depth_reported: false,
            capped: false,
            last_end: 0,
        }
    }

    // ------------------------------------------------------------ core --

    fn cur(&self) -> &Token {
        let i = self.pos.min(self.tokens.len().saturating_sub(1));
        &self.tokens[i]
    }

    fn kind(&self) -> TokenKind {
        self.cur().kind
    }

    fn nth_kind(&self, n: usize) -> TokenKind {
        self.tokens.get(self.pos + n).map(|t| t.kind).unwrap_or(Eof)
    }


    fn cur_span(&self) -> Span {
        self.cur().span
    }

    fn cur_text(&self) -> &'a str {
        self.cur().text(self.src)
    }

    fn at(&self, k: TokenKind) -> bool {
        self.kind() == k
    }

    /// Is the current token the contextual keyword `s` (`mut`, `borrow`, ...)?
    fn at_ctx(&self, s: &str) -> bool {
        self.kind() == Ident && self.cur_text() == s
    }


    /// Consumes and returns the current token (does not advance at `Eof`).
    fn bump(&mut self) -> Token {
        let t = self.cur().clone();
        if t.kind != Eof {
            self.pos += 1;
            if t.span.end > self.last_end {
                self.last_end = t.span.end;
            }
        }
        t
    }

    /// Consumes the current token and adds it as a leaf unless it is `NL` or `Eof`.
    fn bump_to(&mut self, kids: &mut Vec<Element>) -> Token {
        let t = self.bump();
        if t.kind != Eof && t.kind != NL {
            kids.push(Element::Token(t.clone()));
        }
        t
    }

    fn eat_to(&mut self, k: TokenKind, kids: &mut Vec<Element>) -> bool {
        if self.at(k) {
            self.bump_to(kids);
            true
        } else {
            false
        }
    }

    fn skip_nls(&mut self) {
        while self.at(NL) {
            self.pos += 1;
        }
    }

    /// Finishes a node using the supplied start and the end of the last consumed token.
    fn fin(&self, kind: NodeKind, start: usize, kids: Vec<Element>) -> Node {
        let end = self.last_end.max(start);
        Node::new(kind, Span::new(start, end), kids)
    }

    fn prefix_start(kids: &[Element], fallback: usize) -> usize {
        kids.first().map(|e| e.span().start).unwrap_or(fallback)
    }

    // ---------------------------------------------------------- diagnostics --

    fn push_diag(&mut self, d: Diagnostic) {
        if self.diagnostics.len() >= MAX_DIAGNOSTICS {
            if !self.capped {
                self.capped = true;
                self.diagnostics.push(Diagnostic::error(
                    "E0028",
                    d.span,
                    "too many errors; parsing stopped",
                ));
            }
            return;
        }
        self.diagnostics.push(d);
    }

    fn diag(&mut self, code: &str, span: Span, msg: impl Into<String>) {
        self.push_diag(Diagnostic::error(code, span, msg));
    }

    fn diag_with(
        &mut self,
        code: &str,
        span: Span,
        msg: impl Into<String>,
        label: Option<&str>,
        help: Option<&str>,
    ) {
        let mut d = Diagnostic::error(code, span, msg);
        if let Some(l) = label {
            d = d.with_label(l);
        }
        if let Some(h) = help {
            d = d.with_help(h);
        }
        self.push_diag(d);
    }

    /// Emits an “expected `kind`” diagnostic; returns `None` without advancing if it is missing.
    fn expect(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            let sp = self.cur_span();
            let msg = format!("expected `{}`", token_display(kind));
            self.diag("E0021", sp, msg);
            None
        }
    }

    fn expect_to(&mut self, kind: TokenKind, kids: &mut Vec<Element>) -> Option<Token> {
        let t = self.expect(kind)?;
        if t.kind != Eof && t.kind != NL {
            kids.push(Element::Token(t.clone()));
        }
        Some(t)
    }

    /// Expects an identifier; `what` is used in the diagnostic text (for example, “a function name”).
    fn expect_name(&mut self, what: &str, kids: &mut Vec<Element>) -> Option<Token> {
        if self.at(Ident) {
            Some(self.bump_to(kids))
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0021",
                sp,
                format!("expected {}", what),
                None,
                None,
            );
            None
        }
    }

    fn enter(&mut self, span: Span) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            if !self.depth_reported {
                self.depth_reported = true;
                self.diag_with(
                    "E0028",
                    span,
                    "nesting is too deep; parsing stopped here",
                    Some("recursion limit exceeded"),
                    Some("split the expression or type into smaller parts"),
                );
            }
            return false;
        }
        true
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    // --------------------------------------------------------- recovery --

    /// Skips from the current position to a newline (or closing delimiter);
    /// skipped tokens are added to `kids` (for the error node).
    fn recover_into(&mut self, kids: &mut Vec<Element>) {
        let mut depth = 0i32;
        while !self.at(Eof) {
            match self.kind() {
                LBrace | LParen | LBracket => {
                    depth += 1;
                    self.bump_to(kids);
                }
                RBrace => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    self.bump_to(kids);
                }
                RParen | RBracket => {
                    if depth > 0 {
                        depth -= 1;
                    }
                    self.bump_to(kids);
                }
                NL if depth == 0 => break,
                _ => {
                    self.bump_to(kids);
                }
            }
        }
    }

    fn recover_to_nl(&mut self) {
        let mut scratch = Vec::new();
        self.recover_into(&mut scratch);
    }

    /// Skips to a comma or closing delimiter (in parameter and field lists).
    fn recover_to_comma_or_close(&mut self) {
        let mut depth = 0i32;
        while !self.at(Eof) {
            match self.kind() {
                Comma | RParen | RBracket if depth == 0 => break,
                RBrace if depth == 0 => break,
                LBrace | LParen | LBracket => {
                    depth += 1;
                    self.bump();
                }
                RBrace | RParen | RBracket => {
                    if depth > 0 {
                        depth -= 1;
                    }
                    self.bump();
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    // -------------------------------------------------------- program --

    fn parse_program(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.skip_nls();
        while !self.at(Eof) {
            let before = self.pos;
            let item = self.parse_item();
            kids.push(Element::Node(item));
            self.item_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.fin(NodeKind::Program, start, kids)
    }

    fn parse_fragment_root(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.skip_nls();
        while !self.at(Eof) {
            let before = self.pos;
            if self.at(RBrace) {
                let sp = self.cur_span();
                self.diag_with(
                    "E0020",
                    sp,
                    "unexpected `}`",
                    None,
                    Some("remove the unmatched closing delimiter"),
                );
                let mut ek = Vec::new();
                self.bump_to(&mut ek);
                kids.push(Element::Node(Node::new(NodeKind::Error, sp, ek)));
                self.skip_nls();
                continue;
            }
            let stmt = self.parse_stmt();
            kids.push(Element::Node(stmt));
            self.stmt_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.fin(NodeKind::Block, start, kids)
    }

    fn item_separator(&mut self) {
        match self.kind() {
            Eof | NL | RBrace => {}
            Semi => {
                let t = self.bump();
                self.diag_with(
                    "E0012",
                    t.span,
                    "`;` is not an item separator; separate items with a newline",
                    Some("remove this semicolon"),
                    None,
                );
            }
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0030",
                    sp,
                    "only one item may start on a line; put each item on its own line",
                    None,
                    None,
                );
                self.recover_to_nl();
            }
        }
    }

    // ----------------------------------------------------------- items --

    fn parse_item(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        while self.at(At) {
            let a = self.parse_attribute();
            kids.push(Element::Node(a));
            self.skip_nls();
        }
        // Modifiers: [pub] [unsafe] [async] [extern "abi"]
        loop {
            match self.kind() {
                KwPub | KwUnsafe | KwAsync => {
                    self.bump_to(&mut kids);
                }
                KwExtern if self.nth_kind(1) == StrLit => {
                    if self.nth_kind(2) == LBrace && kids.is_empty() {
                        // An `extern "c" { ... }` block, not a modifier.
                        break;
                    }
                    self.bump_to(&mut kids);
                    self.bump_to(&mut kids);
                }
                _ => break,
            }
        }
        let kind = self.kind();
        if kind == KwFn {
            return self.parse_fn_common(kids, NodeKind::FnItem, true);
        }
        if kind == KwExtern {
            return self.parse_extern_block(kids);
        }
        if kind == Ident {
            let text = self.cur_text();
            if (text == "test" || text == "bench") && self.nth_kind(1) == StrLit {
                let k = if text == "test" { NodeKind::TestItem } else { NodeKind::BenchItem };
                return self.parse_test_item(kids, k);
            }
        }
        match kind {
            KwStruct => return self.parse_struct_item(kids),
            KwEnum => return self.parse_enum_item(kids),
            KwInterface => return self.parse_interface_item(kids),
            KwImpl => return self.parse_impl_item(kids),
            KwConst => return self.parse_const_item(kids),
            KwType => return self.parse_type_item(kids),
            KwUse => return self.parse_use_item(kids),
            KwMod => return self.parse_mod_item(kids),
            KwActor => return self.parse_actor_item(kids),
            _ => {}
        }
        let sp = self.cur_span();
        self.diag_with(
            "E0025",
            sp,
            "expected an item",
            Some("no item starts here"),
            Some("item kinds: fn, struct, enum, interface, impl, const, type, use, mod, extern, test, bench, actor"),
        );
        let start = Self::prefix_start(&kids, start);
        self.recover_into(&mut kids);
        self.fin(NodeKind::Error, start, kids)
    }

    fn parse_attribute(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(At, &mut kids);
        self.expect_name("an attribute name", &mut kids);
        if self.at(LParen) {
            self.bump_to(&mut kids);
            self.skip_nls();
            if !self.at(RParen) {
                loop {
                    let arg = self.parse_attr_arg();
                    kids.push(Element::Node(arg));
                    self.skip_nls();
                    if self.eat_to(Comma, &mut kids) {
                        self.skip_nls();
                        if self.at(RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.skip_nls();
            self.expect_to(RParen, &mut kids);
        }
        self.fin(NodeKind::Attribute, start, kids)
    }

    fn parse_attr_arg(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(Ident) && self.nth_kind(1) == Colon {
            self.bump_to(&mut kids);
            self.bump_to(&mut kids);
        }
        if self.at(Minus) {
            self.bump_to(&mut kids);
            if self.at(IntLit) {
                self.bump_to(&mut kids);
            } else {
                let sp = self.cur_span();
                self.diag("E0021", sp, "expected an integer literal");
            }
        } else if self.is_literal_start() {
            let lit = self.parse_literal();
            kids.push(Element::Node(lit));
        } else if self.at(Ident) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0020",
                sp,
                "expected an attribute argument",
                None,
                Some("an attribute argument may be a name, a literal, or `-number`"),
            );
        }
        self.fin(NodeKind::AttrArg, start, kids)
    }

    // ------------------------------------------------------- functions --

    /// A function starting with `fn` (modifiers are collected in `prefix`).
    fn parse_fn_common(&mut self, mut kids: Vec<Element>, kind: NodeKind, require_body: bool) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwFn, &mut kids);
        self.expect_name("a function name", &mut kids);
        if self.at(Lt) {
            let g = self.parse_generic_params();
            kids.push(Element::Node(g));
        }
        let params = self.parse_params();
        kids.push(Element::Node(params));
        if self.at(Arrow) {
            let r = self.parse_return_type();
            kids.push(Element::Node(r));
        }
        if self.at(KwWith) {
            let e = self.parse_effect_clause();
            kids.push(Element::Node(e));
        }
        if require_body {
            self.skip_nls();
            if self.at(LBrace) {
                let b = self.parse_block();
                kids.push(Element::Node(b));
            } else {
                let sp = self.cur_span();
                self.diag_with(
                    "E0021",
                    sp,
                    "expected a function body (`{`)",
                    None,
                    None,
                );
            }
        } else if self.at(LBrace) {
            let b = self.parse_block();
            kids.push(Element::Node(b));
        }
        self.fin(kind, start, kids)
    }

    fn parse_params(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(LParen, &mut kids);
        self.skip_nls();
        while !self.at(RParen) && !self.at(Eof) {
            let before = self.pos;
            let p = self.parse_param();
            kids.push(Element::Node(p));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.at(RParen) {
                break;
            }
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `,` or `)`");
            self.recover_to_comma_or_close();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_to(RParen, &mut kids);
        self.fin(NodeKind::Params, start, kids)
    }

    fn parse_param(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        // [let | borrow | inout | sink] — `let` is a keyword; the others are contextual.
        loop {
            let is_mod = self.at(KwLet)
                || self.at_ctx("borrow")
                || self.at_ctx("inout")
                || self.at_ctx("sink");
            if is_mod && self.nth_kind(1) != Colon && self.nth_kind(1) != Eof {
                self.bump_to(&mut kids);
            } else {
                break;
            }
        }
        if self.at(KwSelf) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::SelfParam, start, kids);
        }
        let pat = self.parse_pattern(false);
        kids.push(Element::Node(pat));
        self.expect_to(Colon, &mut kids);
        self.skip_nls();
        // param_type = [let | inout] type
        if self.at(KwLet) {
            self.bump_to(&mut kids);
        } else if self.at_ctx("inout") && self.starts_type_at(1) {
            self.bump_to(&mut kids);
        }
        let ty = self.parse_type();
        kids.push(Element::Node(ty));
        self.fin(NodeKind::Param, start, kids)
    }

    fn parse_return_type(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(Arrow, &mut kids);
        self.skip_nls();
        if self.at(KwLet) {
            self.bump_to(&mut kids);
        } else if self.at_ctx("inout") && self.starts_type_at(1) {
            self.bump_to(&mut kids);
        }
        let ty = self.parse_type();
        kids.push(Element::Node(ty));
        self.fin(NodeKind::ReturnType, start, kids)
    }

    fn parse_generic_params(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(Lt, &mut kids);
        self.skip_nls();
        while !self.at(Gt) && !self.at(Eof) && !self.at(RBrace) {
            let p = self.parse_generic_param();
            kids.push(Element::Node(p));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            break;
        }
        self.expect_to(Gt, &mut kids);
        self.fin(NodeKind::GenericParams, start, kids)
    }

    fn parse_generic_param(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(KwConst) {
            self.bump_to(&mut kids);
        }
        self.expect_name("a generic parameter name", &mut kids);
        if self.at(Colon) {
            self.bump_to(&mut kids);
            let b = self.parse_bounds();
            kids.push(Element::Node(b));
        }
        self.fin(NodeKind::GenericParam, start, kids)
    }

    fn parse_bounds(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_name("a bound name", &mut kids);
        while self.at(Plus) {
            self.bump_to(&mut kids);
            self.expect_name("a bound name", &mut kids);
        }
        self.fin(NodeKind::Bounds, start, kids)
    }

    fn parse_effect_clause(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(KwWith, &mut kids);
        self.expect_name("an effect name", &mut kids);
        while self.at(Plus) {
            self.bump_to(&mut kids);
            self.expect_name("an effect name", &mut kids);
        }
        self.fin(NodeKind::EffectClause, start, kids)
    }
}

/// Human-readable form of a token kind for diagnostic messages.
fn token_display(k: TokenKind) -> &'static str {
    match k {
        NL => "a newline",
        Eof => "end of file",
        _ => k.name(),
    }
}

impl<'a> Parser<'a> {
    // ------------------------------------------------ structs, enums, interfaces --

    fn parse_attrs_into(&mut self, kids: &mut Vec<Element>) {
        while self.at(At) {
            let a = self.parse_attribute();
            kids.push(Element::Node(a));
            self.skip_nls();
        }
    }

    fn parse_struct_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwStruct, &mut kids);
        self.expect_name("a struct name", &mut kids);
        if self.at(Lt) {
            let g = self.parse_generic_params();
            kids.push(Element::Node(g));
        }
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::StructItem, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let f = self.parse_struct_field();
            kids.push(Element::Node(f));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.at(RBrace) {
                break;
            }
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `,` or `}`");
            self.recover_to_comma_or_close();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "struct body", &mut kids);
        self.fin(NodeKind::StructItem, start, kids)
    }

    fn expect_close(&mut self, k: TokenKind, what: &str, kids: &mut Vec<Element>) {
        if self.at(k) {
            self.bump_to(kids);
        } else {
            let sp = self.cur_span();
            let msg = format!("expected `{}`; the {} is not closed", token_display(k), what);
            self.diag("E0021", sp, msg);
        }
    }

    fn parse_struct_field(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        if self.at(KwPub) {
            self.bump_to(&mut kids);
        }
        self.expect_name("a field name", &mut kids);
        self.expect_to(Colon, &mut kids);
        let ty = self.parse_type();
        kids.push(Element::Node(ty));
        if self.at(Eq) {
            self.bump_to(&mut kids);
            let e = self.parse_expr(true);
            kids.push(Element::Node(e));
        }
        self.fin(NodeKind::StructField, start, kids)
    }

    fn parse_enum_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwEnum, &mut kids);
        self.expect_name("an enum name", &mut kids);
        if self.at(Lt) {
            let g = self.parse_generic_params();
            kids.push(Element::Node(g));
        }
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::EnumItem, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let v = self.parse_variant();
            kids.push(Element::Node(v));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.at(RBrace) {
                break;
            }
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `,` or `}`");
            self.recover_to_comma_or_close();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "enum body", &mut kids);
        self.fin(NodeKind::EnumItem, start, kids)
    }

    fn parse_variant(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        self.expect_name("a variant name", &mut kids);
        if self.at(LParen) {
            let p = self.parse_variant_payload(LParen, RParen);
            kids.push(Element::Node(p));
        } else if self.at(LBrace) {
            let p = self.parse_variant_payload(LBrace, RBrace);
            kids.push(Element::Node(p));
        }
        self.fin(NodeKind::Variant, start, kids)
    }

    fn parse_variant_payload(&mut self, open: TokenKind, close: TokenKind) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(open, &mut kids);
        self.skip_nls();
        while !self.at(close) && !self.at(Eof) {
            let before = self.pos;
            let f = self.parse_variant_field();
            kids.push(Element::Node(f));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.at(close) {
                break;
            }
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `,` or a closing delimiter");
            self.recover_to_comma_or_close();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(close, "variant payload", &mut kids);
        self.fin(NodeKind::VariantPayload, start, kids)
    }

    fn parse_variant_field(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        if self.at(KwPub) {
            self.bump_to(&mut kids);
        }
        if self.at(Ident) && self.nth_kind(1) == Colon {
            self.bump_to(&mut kids);
            self.bump_to(&mut kids);
        }
        let ty = self.parse_type();
        kids.push(Element::Node(ty));
        self.fin(NodeKind::VariantField, start, kids)
    }

    fn parse_interface_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwInterface, &mut kids);
        self.expect_name("an interface name", &mut kids);
        if self.at(Lt) {
            let g = self.parse_generic_params();
            kids.push(Element::Node(g));
        }
        if self.at(Colon) {
            self.bump_to(&mut kids);
            let b = self.parse_bounds();
            kids.push(Element::Node(b));
        }
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::InterfaceItem, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let m = self.parse_interface_member();
            kids.push(Element::Node(m));
            self.item_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "interface body", &mut kids);
        self.fin(NodeKind::InterfaceItem, start, kids)
    }

    fn parse_interface_member(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        let base = Self::prefix_start(&kids, start);
        match self.kind() {
            KwType => {
                self.bump_to(&mut kids);
                self.expect_name("an associated type name", &mut kids);
                if self.at(Colon) {
                    self.bump_to(&mut kids);
                    let b = self.parse_bounds();
                    kids.push(Element::Node(b));
                }
                self.fin(NodeKind::AssociatedType, base, kids)
            }
            KwAsync => {
                self.bump_to(&mut kids);
                if self.at(KwFn) {
                    self.parse_fn_common(kids, NodeKind::InterfaceFn, false)
                } else {
                    let sp = self.cur_span();
                    self.diag("E0021", sp, "expected `fn`");
                    self.recover_into(&mut kids);
                    self.fin(NodeKind::Error, base, kids)
                }
            }
            KwFn => self.parse_fn_common(kids, NodeKind::InterfaceFn, false),
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0025",
                    sp,
                    "expected an interface member (`fn` or `type`)",
                    None,
                    None,
                );
                self.recover_into(&mut kids);
                self.fin(NodeKind::Error, base, kids)
            }
        }
    }

    fn parse_impl_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwImpl, &mut kids);
        if self.at(Lt) {
            let g = self.parse_generic_params();
            kids.push(Element::Node(g));
        }
        if self.starts_type() {
            let ty = self.parse_type();
            kids.push(Element::Node(ty));
        } else {
            let sp = self.cur_span();
            self.diag("E0024", sp, "expected a type (`impl` for which type?)");
        }
        if self.at(KwFor) {
            self.bump_to(&mut kids);
            if self.starts_type() {
                let ty = self.parse_type();
                kids.push(Element::Node(ty));
            } else {
                let sp = self.cur_span();
                self.diag("E0024", sp, "expected a type after `for`");
            }
        }
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::ImplItem, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let m = self.parse_fn_with_prefix();
            kids.push(Element::Node(m));
            self.item_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "impl body", &mut kids);
        self.fin(NodeKind::ImplItem, start, kids)
    }

    fn parse_fn_modifiers_into(&mut self, kids: &mut Vec<Element>) {
        loop {
            match self.kind() {
                KwPub | KwUnsafe | KwAsync => {
                    self.bump_to(kids);
                }
                KwExtern if self.nth_kind(1) == StrLit && self.nth_kind(2) != LBrace => {
                    self.bump_to(kids);
                    self.bump_to(kids);
                }
                _ => break,
            }
        }
    }

    fn parse_fn_after_attrs(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.parse_fn_modifiers_into(&mut kids);
        if self.at(KwFn) {
            self.parse_fn_common(kids, NodeKind::FnItem, true)
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0025",
                sp,
                "expected `fn`",
                Some("only function items are allowed here"),
                None,
            );
            self.recover_into(&mut kids);
            self.fin(NodeKind::Error, start, kids)
        }
    }

    fn parse_fn_with_prefix(&mut self) -> Node {
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        self.parse_fn_after_attrs(kids)
    }

    // ------------------------------------------- constants, aliases, modules --

    fn parse_const_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwConst, &mut kids);
        self.expect_name("a constant name", &mut kids);
        self.expect_to(Colon, &mut kids);
        let ty = self.parse_type();
        kids.push(Element::Node(ty));
        self.expect_to(Eq, &mut kids);
        let e = self.parse_expr(true);
        kids.push(Element::Node(e));
        self.fin(NodeKind::ConstItem, start, kids)
    }

    fn parse_type_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwType, &mut kids);
        self.expect_name("an alias", &mut kids);
        if self.at(Lt) {
            let g = self.parse_generic_params();
            kids.push(Element::Node(g));
        }
        self.expect_to(Eq, &mut kids);
        let ty = self.parse_type();
        kids.push(Element::Node(ty));
        self.fin(NodeKind::TypeItem, start, kids)
    }

    fn parse_use_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwUse, &mut kids);
        let path = self.parse_use_path();
        kids.push(Element::Node(path));
        if self.at_ctx("as") {
            self.bump_to(&mut kids);
            self.expect_name("an alias", &mut kids);
        }
        self.fin(NodeKind::UseItem, start, kids)
    }

    /// Parses the path of a `use` item.
    ///
    /// Paths are either rooted at the project/package namespace (`json.parse`,
    /// `std.io.print`, `sub.mod.*`) or relative to the importing file
    /// (`./helpers`, `../shared/util`, `./sub/mod.*`).
    fn parse_use_path(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(Dot) || self.at(DotDot) {
            // Relative path: `./name`, `../name`, `./a/b`, `../../a/b`.
            while self.at(Dot) || self.at(DotDot) || self.at(Slash) {
                self.bump_to(&mut kids);
            }
            if self.at(Ident) {
                self.bump_to(&mut kids);
                loop {
                    if self.at(Slash) {
                        self.bump_to(&mut kids);
                        if self.at(Ident) {
                            self.bump_to(&mut kids);
                        } else if self.at(Star) {
                            self.bump_to(&mut kids);
                            break;
                        } else {
                            let sp = self.cur_span();
                            self.diag("E0021", sp, "expected a name to import");
                            break;
                        }
                    } else if self.at(Dot) {
                        // `./util.*` glob form or `./util.item` item import.
                        self.bump_to(&mut kids);
                        if self.at(Star) {
                            self.bump_to(&mut kids);
                            break;
                        }
                        if self.at(Ident) {
                            self.bump_to(&mut kids);
                            continue;
                        }
                        let sp = self.cur_span();
                        self.diag("E0021", sp, "expected a name or `*` after `.` in a relative import path");
                        break;
                    } else {
                        break;
                    }
                }
            } else {
                let sp = self.cur_span();
                self.diag("E0021", sp, "expected a module name after the relative path");
            }
            return self.fin(NodeKind::UsePath, start, kids);
        }
        self.expect_name("a module name", &mut kids);
        while self.at(Dot) {
            self.bump_to(&mut kids);
            if self.at(Star) {
                self.bump_to(&mut kids);
                break;
            }
            if self.at(Ident) {
                self.bump_to(&mut kids);
            } else {
                let sp = self.cur_span();
                self.diag("E0021", sp, "expected a name to import");
                break;
            }
        }
        self.fin(NodeKind::UsePath, start, kids)
    }

    fn parse_mod_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwMod, &mut kids);
        self.expect_name("a module name", &mut kids);
        if self.at(LBrace) {
            self.bump_to(&mut kids);
            self.skip_nls();
            while !self.at(RBrace) && !self.at(Eof) {
                let before = self.pos;
                let item = self.parse_item();
                kids.push(Element::Node(item));
                self.item_separator();
                self.skip_nls();
                if self.pos == before {
                    self.bump();
                }
            }
            self.expect_close(RBrace, "module body", &mut kids);
        }
        self.fin(NodeKind::ModItem, start, kids)
    }

    // ------------------------------------------------------- C FFI, tests --

    fn parse_extern_block(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwExtern, &mut kids);
        if self.at(StrLit) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0021",
                sp,
                "the ABI name must be a string literal (for example \"c\")",
                None,
                None,
            );
        }
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::ExternBlock, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let f = self.parse_extern_fn();
            kids.push(Element::Node(f));
            self.item_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "`extern` block", &mut kids);
        self.fin(NodeKind::ExternBlock, start, kids)
    }

    fn parse_extern_fn(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        let base = Self::prefix_start(&kids, start);
        if self.at(KwFn) {
            self.bump_to(&mut kids);
            self.expect_name("a function name", &mut kids);
            let params = self.parse_params();
            kids.push(Element::Node(params));
            if self.at(Arrow) {
                let r = self.parse_return_type();
                kids.push(Element::Node(r));
            }
            if self.at(KwWith) {
                let e = self.parse_effect_clause();
                kids.push(Element::Node(e));
            }
            self.fin(NodeKind::ExternFn, base, kids)
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0025",
                sp,
                "expected `fn` in the `extern` block",
                None,
                None,
            );
            self.recover_into(&mut kids);
            self.fin(NodeKind::Error, base, kids)
        }
    }

    fn parse_test_item(&mut self, mut kids: Vec<Element>, kind: NodeKind) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.bump_to(&mut kids);
        if self.at(StrLit) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0021",
                sp,
                "the test name must be a string literal",
                None,
                None,
            );
        }
        self.skip_nls();
        if self.at(LBrace) {
            let b = self.parse_block();
            kids.push(Element::Node(b));
        } else {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected a test body (`{`)");
        }
        self.fin(kind, start, kids)
    }

    // --------------------------------------------------------- actors --

    fn parse_actor_item(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.expect_to(KwActor, &mut kids);
        self.expect_name("an actor name", &mut kids);
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::ActorItem, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let m = self.parse_actor_member();
            kids.push(Element::Node(m));
            self.item_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "actor body", &mut kids);
        self.fin(NodeKind::ActorItem, start, kids)
    }

    fn parse_actor_member(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        let base = Self::prefix_start(&kids, start);
        if self.at(KwLet) || self.at(KwVar) {
            self.bump_to(&mut kids);
            self.expect_name("a field name", &mut kids);
            self.expect_to(Colon, &mut kids);
            let ty = self.parse_type();
            kids.push(Element::Node(ty));
            if self.at(Eq) {
                self.bump_to(&mut kids);
                let e = self.parse_expr(true);
                kids.push(Element::Node(e));
            }
            self.fin(NodeKind::ActorField, base, kids)
        } else {
            self.parse_fn_after_attrs(kids)
        }
    }

    // ------------------------------------------------- statements and blocks --

    fn parse_block(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(LBrace) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `{`");
            return self.fin(NodeKind::Block, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let stmt = self.parse_stmt();
            kids.push(Element::Node(stmt));
            self.stmt_separator();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "block", &mut kids);
        self.fin(NodeKind::Block, start, kids)
    }

    fn stmt_separator(&mut self) {
        match self.kind() {
            NL | RBrace | Eof => {}
            Semi => {
                let t = self.bump();
                self.diag_with(
                    "E0012",
                    t.span,
                    "`;` is not a statement separator in Cantle; separate statements with a newline",
                    Some("remove this semicolon"),
                    None,
                );
            }
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0030",
                    sp,
                    "only one statement may start on a line; put each statement on its own line",
                    None,
                    None,
                );
                self.recover_to_nl();
            }
        }
    }

    fn is_assign_op(&self) -> bool {
        matches!(
            self.kind(),
            Eq | PlusEq
                | MinusEq
                | StarEq
                | SlashEq
                | PercentEq
                | AmpEq
                | PipeEq
                | CaretEq
                | ShlEq
                | ShrEq
        )
    }

    fn parse_stmt(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.parse_attrs_into(&mut kids);
        let base = Self::prefix_start(&kids, start);
        if self.at(KwLet) || self.at(KwVar) {
            return self.parse_let_stmt(kids);
        }
        if self.at_ctx("expect") && self.starts_expr_at(1) {
            self.bump_to(&mut kids);
            let e = self.parse_expr(true);
            kids.push(Element::Node(e));
            if self.at(Comma) {
                self.bump_to(&mut kids);
                let m = self.parse_expr(true);
                kids.push(Element::Node(m));
            }
            return self.fin(NodeKind::ExpectStmt, base, kids);
        }
        if !self.starts_expr() {
            let sp = self.cur_span();
            self.diag_with(
                "E0026",
                sp,
                "expected a statement",
                Some("no statement starts here"),
                None,
            );
            self.recover_into(&mut kids);
            return self.fin(NodeKind::Error, base, kids);
        }
        let lhs = self.parse_expr(true);
        kids.push(Element::Node(lhs));
        if self.is_assign_op() {
            let op = self.bump();
            kids.push(Element::Token(op));
            let rhs = self.parse_expr(true);
            kids.push(Element::Node(rhs));
            return self.fin(NodeKind::AssignStmt, base, kids);
        }
        self.fin(NodeKind::ExprStmt, base, kids)
    }

    fn parse_let_stmt(&mut self, mut kids: Vec<Element>) -> Node {
        let start = Self::prefix_start(&kids, self.cur_span().start);
        self.bump_to(&mut kids);
        let pat = self.parse_pattern(true);
        kids.push(Element::Node(pat));
        if self.at(Colon) {
            self.bump_to(&mut kids);
            let ty = self.parse_type();
            kids.push(Element::Node(ty));
        }
        if self.at(Eq) {
            self.bump_to(&mut kids);
            let e = self.parse_expr(true);
            kids.push(Element::Node(e));
        }
        self.fin(NodeKind::LetStmt, start, kids)
    }
}

impl<'a> Parser<'a> {
    // --------------------------------------------------------- expressions --

    /// Can the token at offset `n` start an expression?
    fn starts_expr_at(&self, n: usize) -> bool {
        matches!(
            self.nth_kind(n),
            Ident
                | IntLit
                | FloatLit
                | StrLit
                | RawStrLit
                | CharLit
                | KwTrue
                | KwFalse
                | KwSelf
                | LParen
                | LBracket
                | LBrace
                | KwIf
                | KwMatch
                | KwWhile
                | KwFor
                | KwLoop
                | KwPar
                | KwUnsafe
                | KwRegion
                | KwReturn
                | KwBreak
                | KwContinue
                | Dot
                | Pipe
                | OrOr
                | Minus
                | Plus
                | Bang
                | Tilde
                | Star
                | Amp
                | KwAwait
                | Label
        )
    }

    fn starts_expr(&self) -> bool {
        self.starts_expr_at(0)
    }

    /// Is the current token a literal (number, string, character, `true`/`false`/`null`)?
    fn is_literal_start(&self) -> bool {
        matches!(
            self.kind(),
            IntLit | FloatLit | StrLit | RawStrLit | CharLit | KwTrue | KwFalse
        ) || self.at_ctx("null")
    }

    fn parse_expr(&mut self, allow_struct: bool) -> Node {
        if !self.enter(self.cur_span()) {
            let sp = self.cur_span();
            return Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new());
        }
        let n = self.parse_range_expr(allow_struct);
        self.leave();
        n
    }

    fn parse_range_expr(&mut self, allow_struct: bool) -> Node {
        let start = self.cur_span().start;
        let lhs = self.parse_bin_expr(allow_struct, 1);
        if self.at(DotDotLt) || self.at(DotDotEq) {
            let mut kids: Vec<Element> = vec![Element::Node(lhs)];
            let op = self.bump();
            kids.push(Element::Token(op));
            if self.starts_expr() {
                let rhs = self.parse_bin_expr(allow_struct, 1);
                kids.push(Element::Node(rhs));
            } else {
                let sp = self.cur_span();
                self.diag_with(
                    "E0022",
                    sp,
                    "expected the end of a range",
                    None,
                    Some("write an end expression as in `a..<b`"),
                );
            }
            return self.fin(NodeKind::ExprRange, start, kids);
        }
        lhs
    }
    /// Binary operator precedence: (precedence, is comparison?). Higher values bind more tightly.
    fn bin_prec(kind: TokenKind) -> Option<(u8, bool)> {
        Some(match kind {
            TokenKind::OrOr => (1, false),
            TokenKind::AndAnd => (2, false),
            TokenKind::EqEq | TokenKind::Ne | TokenKind::Lt | TokenKind::Le | TokenKind::Gt
            | TokenKind::Ge => (3, true),
            TokenKind::Pipe => (4, false),
            TokenKind::Caret => (5, false),
            TokenKind::Amp => (6, false),
            TokenKind::Shl | TokenKind::Shr => (7, false),
            TokenKind::Plus | TokenKind::Minus => (8, false),
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent => (9, false),
            _ => return None,
        })
    }
    /// Precedence-climbing binary operator parser. Operators below `min_prec`
    /// are left to the caller; all binary operators are left-associative.
    fn parse_bin_expr(&mut self, allow_struct: bool, min_prec: u8) -> Node {
        let start = self.cur_span().start;
        let mut lhs = self.parse_unary_expr(allow_struct);
        while let Some((prec, is_cmp)) = Self::bin_prec(self.kind()) {
            if prec < min_prec {
                break;
            }
            let mut kids: Vec<Element> = vec![Element::Node(lhs)];
            let op = self.bump();
            kids.push(Element::Token(op));
            self.skip_nls_after_op();
            let rhs = self.parse_bin_expr(allow_struct, prec + 1);
            kids.push(Element::Node(rhs));
            lhs = self.fin(NodeKind::ExprBinary, start, kids);
            if is_cmp && matches!(self.kind(), EqEq | Ne | Lt | Le | Gt | Ge) {
                let sp = self.cur_span();
                self.diag_with(
                    "E0027",
                    sp,
                    "comparison operators cannot be chained",
                    Some("the second comparison is here"),
                    Some("write `a < b && b < c` instead of `a < b < c`"),
                );
                while matches!(self.kind(), EqEq | Ne | Lt | Le | Gt | Ge) {
                    let mut kids: Vec<Element> = vec![Element::Node(lhs)];
                    let op = self.bump();
                    kids.push(Element::Token(op));
                    self.skip_nls_after_op();
                    let rhs = self.parse_bin_expr(allow_struct, prec + 1);
                    kids.push(Element::Node(rhs));
                    lhs = self.fin(NodeKind::ExprBinary, start, kids);
                }
            }
        }
        lhs
    }
    /// Skips a newline after an operator (unless suppressed): `a +` followed by a newline and `b`.
    fn skip_nls_after_op(&mut self) {
        self.skip_nls();
    }
    fn parse_unary_expr(&mut self, allow_struct: bool) -> Node {
        let start = self.cur_span().start;
        let is_unary = matches!(
            self.kind(),
            Bang | Minus | Plus | Tilde | Star | KwAwait
        ) || self.at(Amp);
        if !is_unary {
            return self.parse_postfix_expr(allow_struct);
        }
        if !self.enter(self.cur_span()) {
            let sp = self.cur_span();
            return Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new());
        }
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        if self.at_ctx("mut") && matches!(self.nth_kind(1), Ident | LParen | LBracket | Star) {
            // `&mut x` (contextual `mut`)
            self.bump_to(&mut kids);
        }
        let operand = self.parse_unary_expr(allow_struct);
        kids.push(Element::Node(operand));
        self.leave();
        self.fin(NodeKind::ExprUnary, start, kids)
    }

    fn parse_postfix_expr(&mut self, allow_struct: bool) -> Node {
        let start = self.cur_span().start;
        let mut base = self.parse_primary(allow_struct);
        loop {
            match self.kind() {
                Dot => {
                    let mut kids: Vec<Element> = vec![Element::Node(base)];
                    let dot = self.bump();
                    kids.push(Element::Token(dot));
                    if self.at(IntLit) {
                        let t = self.bump();
                        kids.push(Element::Token(t));
                        base = self.fin(NodeKind::ExprTupleIndex, start, kids);
                    } else if self.at(Ident)
                        || (self.kind().is_keyword()
                            && !matches!(self.kind(), KwTrue | KwFalse | KwSelf))
                    {
                        let t = self.bump();
                        kids.push(Element::Token(t));
                        base = self.fin(NodeKind::ExprField, start, kids);
                    } else {
                        let sp = self.cur_span();
                        self.diag_with(
                            "E0021",
                            sp,
                            "expected a field name or tuple index after `.`",
                            None,
                            None,
                        );
                        base = self.fin(NodeKind::ExprField, start, kids);
                    }
                }
                ColonColon => {
                    if self.nth_kind(1) == Lt {
                        let mut kids: Vec<Element> = vec![Element::Node(base)];
                        let cc = self.bump();
                        kids.push(Element::Token(cc));
                        let g = self.parse_generic_args();
                        kids.push(Element::Node(g));
                        base = self.fin(NodeKind::ExprTurbofish, start, kids);
                    } else if self.nth_kind(1) == Ident {
                        let mut kids: Vec<Element> = vec![Element::Node(base)];
                        let cc = self.bump();
                        kids.push(Element::Token(cc));
                        let id = self.bump();
                        kids.push(Element::Token(id));
                        if self.at(Lt) {
                            let g = self.parse_generic_args();
                            kids.push(Element::Node(g));
                        }
                        base = self.fin(NodeKind::ExprPathAccess, start, kids);
                    } else {
                        let sp = self.cur_span();
                        self.diag_with(
                            "E0021",
                            sp,
                            "expected a name or `<` after `::`",
                            None,
                            None,
                        );
                        break;
                    }
                }
                LParen => {
                    let mut kids: Vec<Element> = vec![Element::Node(base)];
                    let args = self.parse_arg_list();
                    kids.push(Element::Node(args));
                    base = self.fin(NodeKind::ExprCall, start, kids);
                    if allow_struct && self.at(LBrace) {
                        // A block after a call: a trailing closure (for example, `Column(...) { ... }`).
                        let b = self.parse_block();
                        base.push_node(b);
                    }
                }
                LBracket => {
                    let mut kids: Vec<Element> = vec![Element::Node(base)];
                    self.bump_to(&mut kids);
                    self.skip_nls();
                    if !self.at(RBracket) {
                        // `a[i]`, `a[i, j]`, `a[i, j,]` (expr_list)
                        loop {
                            let before = self.pos;
                            let idx = self.parse_expr(true);
                            kids.push(Element::Node(idx));
                            self.skip_nls();
                            if self.eat_to(Comma, &mut kids) {
                                self.skip_nls();
                                if self.at(RBracket) {
                                    break;
                                }
                                continue;
                            }
                            if self.pos == before {
                                self.bump();
                            }
                            break;
                        }
                    }
                    self.skip_nls();
                    self.expect_to(RBracket, &mut kids);
                    base = self.fin(NodeKind::ExprIndex, start, kids);
                }
                Question => {
                    let mut kids: Vec<Element> = vec![Element::Node(base)];
                    let q = self.bump();
                    kids.push(Element::Token(q));
                    base = self.fin(NodeKind::ExprTry, start, kids);
                }
                _ => break,
            }
        }
        base
    }

    fn parse_arg_list(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(LParen, &mut kids);
        self.skip_nls();
        while !self.at(RParen) && !self.at(Eof) {
            let before = self.pos;
            let a = self.parse_arg();
            kids.push(Element::Node(a));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.at(RParen) {
                break;
            }
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `,` or `)`");
            self.recover_to_comma_or_close();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_to(RParen, &mut kids);
        self.fin(NodeKind::ArgList, start, kids)
    }

    fn parse_arg(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        loop {
            let is_mod = self.at(KwLet) || self.at_ctx("inout") || self.at_ctx("sink");
            if is_mod && self.nth_kind(1) != Colon && self.nth_kind(1) != RParen && self.nth_kind(1) != Comma
            {
                self.bump_to(&mut kids);
            } else {
                break;
            }
        }
        if self.at(Ident) && self.nth_kind(1) == Colon {
            self.bump_to(&mut kids);
            self.bump_to(&mut kids);
        }
        let e = self.parse_expr(true);
        kids.push(Element::Node(e));
        self.fin(NodeKind::Arg, start, kids)
    }

    fn parse_struct_lit_field(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(DotDot) {
            self.bump_to(&mut kids);
            let e = self.parse_expr(true);
            kids.push(Element::Node(e));
            return self.fin(NodeKind::StructLitField, start, kids);
        }
        if self.at(Ident) && self.nth_kind(1) == Colon {
            self.bump_to(&mut kids);
            self.bump_to(&mut kids);
            let e = self.parse_expr(true);
            kids.push(Element::Node(e));
            return self.fin(NodeKind::StructLitField, start, kids);
        }
        if self.at(Ident) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::StructLitField, start, kids);
        }
        let sp = self.cur_span();
        self.diag_with(
            "E0020",
            sp,
            "expected a struct literal field",
            None,
            Some("write `field: value`, `field`, or `..base`"),
        );
        self.fin(NodeKind::StructLitField, start, kids)
    }

    fn parse_primary(&mut self, allow_struct: bool) -> Node {
        let start = self.cur_span().start;
        match self.kind() {
            IntLit | FloatLit | StrLit | RawStrLit | CharLit | KwTrue | KwFalse => {
                self.parse_literal()
            }
            Ident if self.cur_text() == "null" => self.parse_literal(),
            Ident => {
                let mut path = self.parse_path_expr();
                if allow_struct && self.at(Dot) {
                    // `module.Type { .. }`: a `.`-separated path followed by `{`.
                    let mut n = 0usize;
                    loop {
                        if self.nth_kind(n) == Dot && self.nth_kind(n + 1) == Ident {
                            n += 2;
                        } else {
                            break;
                        }
                    }
                    if n > 0 && self.nth_kind(n) == LBrace {
                        let mut kids = std::mem::take(&mut path.children);
                        let mut end = path.span.end;
                        for _ in 0..(n / 2) {
                            let dot = self.bump();
                            kids.push(Element::Token(dot));
                            let seg = self.parse_path_seg(false);
                            end = seg.span.end;
                            kids.push(Element::Node(seg));
                        }
                        path.children = kids;
                        path.span.end = end;
                    }
                }
                if allow_struct && self.at(LBrace) {
                    let mut kids: Vec<Element> = vec![Element::Node(path)];
                    self.bump_to(&mut kids);
                    self.skip_nls();
                    while !self.at(RBrace) && !self.at(Eof) {
                        let before = self.pos;
                        let f = self.parse_struct_lit_field();
                        kids.push(Element::Node(f));
                        self.skip_nls();
                        if self.eat_to(Comma, &mut kids) {
                            self.skip_nls();
                            continue;
                        }
                        if self.at(RBrace) {
                            break;
                        }
                        let sp = self.cur_span();
                        self.diag("E0021", sp, "expected `,` or `}`");
                        self.recover_to_comma_or_close();
                        self.skip_nls();
                        if self.pos == before {
                            self.bump();
                        }
                    }
                    self.expect_close(RBrace, "struct literal", &mut kids);
                    self.fin(NodeKind::ExprStructLit, start, kids)
                } else {
                    path
                }
            }
            Dot => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.expect_name("a variant name", &mut kids);
                self.fin(NodeKind::EnumShorthand, start, kids)
            }
            LParen => self.parse_paren_expr(),
            LBracket => self.parse_array_expr(),
            LBrace => {
                let b = self.parse_block();
                let mut node = Node::new(NodeKind::ExprBlock, b.span, Vec::new());
                node.push_node(b);
                node
            }
            KwIf => self.parse_if_expr(),
            KwMatch => self.parse_match_expr(),
            KwWhile => self.parse_while_expr(),
            KwFor => self.parse_for_expr(),
            KwLoop => self.parse_loop_expr(),
            Label => self.parse_labeled_expr(),
            KwPar => self.parse_par_for_expr(),
            Pipe | OrOr => self.parse_closure_expr(allow_struct),
            KwUnsafe => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.skip_nls();
                let b = self.parse_block();
                kids.push(Element::Node(b));
                self.fin(NodeKind::ExprUnsafe, start, kids)
            }
            KwRegion => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.expect_name("a region name", &mut kids);
                self.skip_nls();
                let b = self.parse_block();
                kids.push(Element::Node(b));
                self.fin(NodeKind::ExprRegion, start, kids)
            }
            KwReturn => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                if self.starts_expr() {
                    let e = self.parse_expr(true);
                    kids.push(Element::Node(e));
                }
                self.fin(NodeKind::ExprReturn, start, kids)
            }
            KwBreak => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                if self.at(Label) {
                    self.bump_to(&mut kids);
                }
                if self.starts_expr() {
                    let e = self.parse_expr(true);
                    kids.push(Element::Node(e));
                }
                self.fin(NodeKind::ExprBreak, start, kids)
            }
            KwContinue => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                if self.at(Label) {
                    self.bump_to(&mut kids);
                }
                self.fin(NodeKind::ExprContinue, start, kids)
            }
            KwSelf => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.fin(NodeKind::ExprSelf, start, kids)
            }
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0022",
                    sp,
                    format!("expected an expression; `{}` cannot start an expression here", self.cur_text()),
                    Some("expected an expression here"),
                    None,
                );
                Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new())
            }
        }
    }

    fn parse_paren_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(LParen, &mut kids);
        self.skip_nls();
        if self.at(RParen) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::ExprTuple, start, kids);
        }
        let first = self.parse_expr(true);
        kids.push(Element::Node(first));
        self.skip_nls();
        if self.at(Comma) {
            while self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                if self.at(RParen) {
                    break;
                }
                let e = self.parse_expr(true);
                kids.push(Element::Node(e));
                self.skip_nls();
            }
            self.expect_to(RParen, &mut kids);
            self.fin(NodeKind::ExprTuple, start, kids)
        } else {
            self.expect_to(RParen, &mut kids);
            self.fin(NodeKind::ExprParen, start, kids)
        }
    }

    fn parse_array_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(LBracket, &mut kids);
        self.skip_nls();
        if self.at(RBracket) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::ExprArray, start, kids);
        }
        let first = self.parse_expr(true);
        kids.push(Element::Node(first));
        self.skip_nls();
        if self.at(Semi) {
            self.bump_to(&mut kids);
            self.skip_nls();
            let count = self.parse_expr(true);
            kids.push(Element::Node(count));
            self.skip_nls();
            self.expect_to(RBracket, &mut kids);
            return self.fin(NodeKind::ExprArrayRepeat, start, kids);
        }
        while self.eat_to(Comma, &mut kids) {
            self.skip_nls();
            if self.at(RBracket) {
                break;
            }
            let e = self.parse_expr(true);
            kids.push(Element::Node(e));
            self.skip_nls();
        }
        self.expect_to(RBracket, &mut kids);
        self.fin(NodeKind::ExprArray, start, kids)
    }

    fn parse_path_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        let seg = self.parse_path_seg(false);
        kids.push(Element::Node(seg));
        while self.at(ColonColon) && self.nth_kind(1) == Ident {
            let cc = self.bump();
            kids.push(Element::Token(cc));
            let seg = self.parse_path_seg(true);
            kids.push(Element::Node(seg));
        }
        self.fin(NodeKind::ExprPath, start, kids)
    }

    /// Parses a path segment. In expression position, generic arguments are allowed only after `::`
    /// (`allow_generic`); otherwise they could be confused with the comparison
    /// `a < b`.
    fn parse_path_seg(&mut self, allow_generic: bool) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(Ident) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected a name");
        }
        if allow_generic && self.at(Lt) {
            let g = self.parse_generic_args();
            kids.push(Element::Node(g));
        }
        self.fin(NodeKind::PathSeg, start, kids)
    }

    fn parse_literal(&mut self) -> Node {
        let start = self.cur_span().start;
        let kind = self.kind();
        let node_kind = match kind {
            IntLit => Some(NodeKind::LitInt),
            FloatLit => Some(NodeKind::LitFloat),
            RawStrLit => Some(NodeKind::LitRawStr),
            CharLit => Some(NodeKind::LitChar),
            KwTrue | KwFalse => Some(NodeKind::LitBool),
            StrLit => None,
            Ident if self.cur_text() == "null" => Some(NodeKind::LitNull),
            _ => None,
        };
        if kind == StrLit {
            return self.parse_string_literal();
        }
        match node_kind {
            Some(k) => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.fin(k, start, kids)
            }
            None => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0022",
                    sp,
                    "expected a literal",
                    None,
                    None,
                );
                Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new())
            }
        }
    }

    fn parse_string_literal(&mut self) -> Node {
        let start = self.cur_span().start;
        let tok = self.bump();
        let mut kids: Vec<Element> = Vec::new();
        let parts = tok.parts.clone();
        kids.push(Element::Token(tok));
        if let Some(parts) = parts {
            for p in parts {
                if let StringPart::Interp { span, format_spec, .. } = p {
                    let node = self.parse_interp(span, format_spec);
                    kids.push(Element::Node(node));
                }
            }
        }
        self.fin(NodeKind::LitStr, start, kids)
    }

    /// Parses an interpolated string expression against the main source.
    fn parse_interp(
        &mut self,
        span: Span,
        format_spec: Option<cantle_lexer::FormatSpec>,
    ) -> Node {
        let text = &self.src[span.start.min(self.src.len())..span.end.min(self.src.len())];
        let mut lr = lex_at(text, span.start);
        let tokens = std::mem::take(&mut lr.tokens);
        for d in lr.diagnostics {
            self.push_diag(d);
        }
        let mut sub = Parser::new(self.src, self.file, tokens);
        let mut kids: Vec<Element> = Vec::new();
        if !sub.at(Eof) {
            let e = sub.parse_expr(true);
            kids.push(Element::Node(e));
            sub.skip_nls();
            if !sub.at(Eof) {
                let sp = sub.cur_span();
                sub.diag_with(
                    "E0020",
                    sp,
                    "unexpected token in an interpolation expression",
                    None,
                    Some("`{expression}` must contain a single expression"),
                );
                sub.recover_into(&mut kids);
            }
        }
        let sub_diags = std::mem::take(&mut sub.diagnostics);
        for d in sub_diags {
            self.push_diag(d);
        }
        let mut end = span.end;
        if let Some(fs) = format_spec {
            let t = Token {
                kind: FormatSpec,
                span: fs.span,
                parts: None,
                char_value: None,
            };
            end = fs.span.end;
            kids.push(Element::Token(t));
        }
        Node::new(NodeKind::StrInterp, Span::new(span.start, end), kids)
    }

    fn parse_condition(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(KwLet) {
            self.bump_to(&mut kids);
            let pat = self.parse_pattern(true);
            kids.push(Element::Node(pat));
            self.expect_to(Eq, &mut kids);
            let e = self.parse_expr(false);
            kids.push(Element::Node(e));
        } else {
            let e = self.parse_expr(false);
            kids.push(Element::Node(e));
        }
        self.fin(NodeKind::Condition, start, kids)
    }

    fn parse_if_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        let cond = self.parse_condition();
        kids.push(Element::Node(cond));
        self.skip_nls();
        let b = self.parse_block();
        kids.push(Element::Node(b));
        if self.at(KwElse) {
            let estart = self.cur_span().start;
            let mut ek: Vec<Element> = Vec::new();
            self.bump_to(&mut ek);
            self.skip_nls();
            if self.at(KwIf) {
                let e = self.parse_if_expr();
                ek.push(Element::Node(e));
            } else {
                let b = self.parse_block();
                ek.push(Element::Node(b));
            }
            let en = self.fin(NodeKind::ElseBranch, estart, ek);
            kids.push(Element::Node(en));
        }
        self.fin(NodeKind::ExprIf, start, kids)
    }

    fn parse_match_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        let scrutinee = self.parse_expr(false);
        kids.push(Element::Node(scrutinee));
        self.skip_nls();
        if self.expect_to(LBrace, &mut kids).is_none() {
            return self.fin(NodeKind::ExprMatch, start, kids);
        }
        self.skip_nls();
        while !self.at(RBrace) && !self.at(Eof) {
            let before = self.pos;
            let arm = self.parse_match_arm();
            kids.push(Element::Node(arm));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_close(RBrace, "`match` body", &mut kids);
        self.fin(NodeKind::ExprMatch, start, kids)
    }

    fn parse_match_arm(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        let pat = self.parse_pattern(true);
        kids.push(Element::Node(pat));
        if self.at(KwIf) {
            self.bump_to(&mut kids);
            let g = self.parse_expr(true);
            kids.push(Element::Node(g));
        }
        self.expect_to(FatArrow, &mut kids);
        let body = self.parse_expr(true);
        kids.push(Element::Node(body));
        self.fin(NodeKind::MatchArm, start, kids)
    }

    fn parse_while_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        let cond = self.parse_condition();
        kids.push(Element::Node(cond));
        self.skip_nls();
        let b = self.parse_block();
        kids.push(Element::Node(b));
        self.fin(NodeKind::ExprWhile, start, kids)
    }

    fn parse_for_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        let pat = self.parse_pattern(false);
        kids.push(Element::Node(pat));
        self.expect_to(KwIn, &mut kids);
        let iter = self.parse_expr(false);
        kids.push(Element::Node(iter));
        self.skip_nls();
        let b = self.parse_block();
        kids.push(Element::Node(b));
        self.fin(NodeKind::ExprFor, start, kids)
    }

    fn parse_loop_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        self.skip_nls();
        let b = self.parse_block();
        kids.push(Element::Node(b));
        self.fin(NodeKind::ExprLoop, start, kids)
    }

    fn parse_labeled_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        self.expect_to(Colon, &mut kids);
        match self.kind() {
            KwWhile => {
                let e = self.parse_while_expr();
                kids.push(Element::Node(e));
            }
            KwFor => {
                let e = self.parse_for_expr();
                kids.push(Element::Node(e));
            }
            KwLoop => {
                let e = self.parse_loop_expr();
                kids.push(Element::Node(e));
            }
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0021",
                    sp,
                    "expected a labeled loop (`while`, `for`, or `loop`)",
                    None,
                    None,
                );
            }
        }
        self.fin(NodeKind::ExprLabeled, start, kids)
    }

    fn parse_par_for_expr(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.bump_to(&mut kids);
        self.expect_to(KwFor, &mut kids);
        loop {
            let bstart = self.cur_span().start;
            let mut bk: Vec<Element> = Vec::new();
            let pat = self.parse_pattern(false);
            bk.push(Element::Node(pat));
            self.expect_to(KwIn, &mut bk);
            let e = self.parse_expr(false);
            bk.push(Element::Node(e));
            let bind = self.fin(NodeKind::ParBind, bstart, bk);
            kids.push(Element::Node(bind));
            if self.eat_to(Comma, &mut kids) {
                continue;
            }
            break;
        }
        self.skip_nls();
        if self.at(KwReduce) {
            let rstart = self.cur_span().start;
            let mut rk: Vec<Element> = Vec::new();
            self.bump_to(&mut rk);
            let e = self.parse_expr(true);
            rk.push(Element::Node(e));
            if self.is_assign_op() {
                let op = self.bump();
                rk.push(Element::Token(op));
                let v = self.parse_expr(true);
                rk.push(Element::Node(v));
            } else {
                let sp = self.cur_span();
                self.diag_with(
                    "E0021",
                    sp,
                    "expected an assignment operator after `reduce` (`=`, `+=`, ...)",
                    None,
                    None,
                );
            }
            let r = self.fin(NodeKind::ReduceClause, rstart, rk);
            kids.push(Element::Node(r));
        } else if self.at(LBrace) {
            let b = self.parse_block();
            kids.push(Element::Node(b));
        } else {
            let sp = self.cur_span();
            self.diag_with(
                "E0021",
                sp,
                "expected `{` or `reduce`",
                None,
                None,
            );
        }
        self.fin(NodeKind::ExprParFor, start, kids)
    }

    fn parse_closure_expr(&mut self, allow_struct: bool) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(OrOr) {
            self.bump_to(&mut kids);
            let body = self.parse_expr(allow_struct);
            kids.push(Element::Node(body));
            return self.fin(NodeKind::ExprClosure, start, kids);
        }
        self.bump_to(&mut kids);
        let pstart = self.cur_span().start;
        let mut pk: Vec<Element> = Vec::new();
        self.skip_nls();
        while !self.at(Pipe) && !self.at(Eof) {
            let before = self.pos;
            let p = self.parse_closure_param();
            pk.push(Element::Node(p));
            self.skip_nls();
            if self.eat_to(Comma, &mut pk) {
                self.skip_nls();
                continue;
            }
            if self.pos == before {
                self.bump();
            }
            break;
        }
        let cp = self.fin(NodeKind::ClosureParams, pstart, pk);
        kids.push(Element::Node(cp));
        self.expect_to(Pipe, &mut kids);
        let body = self.parse_expr(allow_struct);
        kids.push(Element::Node(body));
        self.fin(NodeKind::ExprClosure, start, kids)
    }

    fn parse_closure_param(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        let pat = self.parse_pattern(false);
        kids.push(Element::Node(pat));
        if self.at(Colon) {
            self.bump_to(&mut kids);
            let ty = self.parse_type();
            kids.push(Element::Node(ty));
        }
        self.fin(NodeKind::ClosureParam, start, kids)
    }
}

impl<'a> Parser<'a> {
    // --------------------------------------------------------- patterns --

    fn parse_pattern(&mut self, allow_or: bool) -> Node {
        if !self.enter(self.cur_span()) {
            let sp = self.cur_span();
            return Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new());
        }
        let start = self.cur_span().start;
        let mut node = self.parse_single_pattern();
        if allow_or && self.at(Pipe) {
            let mut kids: Vec<Element> = vec![Element::Node(node)];
            while self.at(Pipe) {
                let op = self.bump();
                kids.push(Element::Token(op));
                self.skip_nls();
                let p = self.parse_single_pattern();
                kids.push(Element::Node(p));
            }
            node = self.fin(NodeKind::PatOr, start, kids);
        }
        self.leave();
        node
    }

    fn parse_single_pattern(&mut self) -> Node {
        let start = self.cur_span().start;
        match self.kind() {
            Ident if self.cur_text() == "_" && self.nth_kind(1) != At => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.fin(NodeKind::PatWildcard, start, kids)
            }
            Ident if self.nth_kind(1) == At => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.bump_to(&mut kids);
                let sub = self.parse_single_pattern();
                kids.push(Element::Node(sub));
                self.fin(NodeKind::PatBinding, start, kids)
            }
            Ident if self.cur_text() == "null" && self.nth_kind(1) != ColonColon => {
                self.parse_literal_pattern()
            }
            Ident => self.parse_path_pattern(),
            IntLit | FloatLit | StrLit | RawStrLit | CharLit | KwTrue | KwFalse => {
                self.parse_literal_pattern()
            }
            Minus => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                if self.at(IntLit) {
                    self.bump_to(&mut kids);
                } else {
                    let sp = self.cur_span();
                    self.diag("E0021", sp, "expected an integer literal");
                }
                self.fin(NodeKind::PatNegInt, start, kids)
            }
            LParen => self.parse_tuple_pattern(),
            LBracket => self.parse_slice_pattern(),
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0023",
                    sp,
                    format!("expected a pattern; `{}` cannot start a pattern here", self.cur_text()),
                    Some("expected a pattern here"),
                    None,
                );
                Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new())
            }
        }
    }

    fn parse_literal_pattern(&mut self) -> Node {
        let start = self.cur_span().start;
        let lit = self.parse_literal();
        if self.at(DotDotLt) || self.at(DotDotEq) {
            let mut kids: Vec<Element> = vec![Element::Node(lit)];
            let op = self.bump();
            kids.push(Element::Token(op));
            let hi = self.parse_literal();
            kids.push(Element::Node(hi));
            return self.fin(NodeKind::PatRange, start, kids);
        }
        let mut node = Node::new(NodeKind::PatLiteral, lit.span, Vec::new());
        node.push_node(lit);
        node
    }

    fn parse_pattern_seg(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(Ident) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected a name");
        }
        if self.at(Lt) {
            let g = self.parse_generic_args();
            kids.push(Element::Node(g));
        }
        self.fin(NodeKind::PathSeg, start, kids)
    }

    fn parse_pattern_path_kids(&mut self) -> Vec<Element> {
        let mut kids: Vec<Element> = Vec::new();
        let seg = self.parse_pattern_seg();
        kids.push(Element::Node(seg));
        while self.at(ColonColon) && self.nth_kind(1) == Ident {
            let cc = self.bump();
            kids.push(Element::Token(cc));
            let seg = self.parse_pattern_seg();
            kids.push(Element::Node(seg));
        }
        kids
    }

    fn parse_path_pattern(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids = self.parse_pattern_path_kids();
        if self.at(LParen) {
            let pstart = self.cur_span().start;
            let mut pk: Vec<Element> = Vec::new();
            self.bump_to(&mut pk);
            self.skip_nls();
            while !self.at(RParen) && !self.at(Eof) {
                let before = self.pos;
                let p = self.parse_pattern(true);
                pk.push(Element::Node(p));
                self.skip_nls();
                if self.eat_to(Comma, &mut pk) {
                    self.skip_nls();
                    continue;
                }
                if self.at(RParen) {
                    break;
                }
                let sp = self.cur_span();
                self.diag("E0021", sp, "expected `,` or `)`");
                self.recover_to_comma_or_close();
                self.skip_nls();
                if self.pos == before {
                    self.bump();
                }
            }
            self.expect_close(RParen, "variant pattern", &mut pk);
            let payload = self.fin(NodeKind::PatPayload, pstart, pk);
            kids.push(Element::Node(payload));
            self.fin(NodeKind::PatPath, start, kids)
        } else if self.at(LBrace) {
            self.bump_to(&mut kids);
            self.skip_nls();
            while !self.at(RBrace) && !self.at(Eof) {
                let before = self.pos;
                let f = self.parse_field_pattern();
                kids.push(Element::Node(f));
                self.skip_nls();
                if self.eat_to(Comma, &mut kids) {
                    self.skip_nls();
                    continue;
                }
                if self.at(RBrace) {
                    break;
                }
                let sp = self.cur_span();
                self.diag("E0021", sp, "expected `,` or `}`");
                self.recover_to_comma_or_close();
                self.skip_nls();
                if self.pos == before {
                    self.bump();
                }
            }
            self.expect_close(RBrace, "struct pattern", &mut kids);
            self.fin(NodeKind::PatStruct, start, kids)
        } else {
            self.fin(NodeKind::PatPath, start, kids)
        }
    }

    fn parse_field_pattern(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(DotDot) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::PatRest, start, kids);
        }
        if self.at(Ident) && self.nth_kind(1) == Colon {
            self.bump_to(&mut kids);
            self.bump_to(&mut kids);
            let p = self.parse_pattern(true);
            kids.push(Element::Node(p));
            return self.fin(NodeKind::FieldPattern, start, kids);
        }
        if self.at(Ident) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::FieldPattern, start, kids);
        }
        let sp = self.cur_span();
        self.diag_with(
            "E0020",
            sp,
            "expected a field pattern",
            None,
            Some("write `field`, `field: pattern`, or `..`"),
        );
        self.fin(NodeKind::FieldPattern, start, kids)
    }

    fn parse_tuple_pattern(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(LParen, &mut kids);
        self.skip_nls();
        if self.at(RParen) {
            self.bump_to(&mut kids);
            return self.fin(NodeKind::PatTuple, start, kids);
        }
        loop {
            if self.at(DotDot) {
                let rstart = self.cur_span().start;
                let mut rk: Vec<Element> = Vec::new();
                self.bump_to(&mut rk);
                let r = self.fin(NodeKind::PatRest, rstart, rk);
                kids.push(Element::Node(r));
            } else {
                let p = self.parse_pattern(true);
                kids.push(Element::Node(p));
            }
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                if self.at(RParen) {
                    break;
                }
                continue;
            }
            break;
        }
        self.expect_close(RParen, "tuple pattern", &mut kids);
        self.fin(NodeKind::PatTuple, start, kids)
    }

    fn parse_slice_pattern(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        self.expect_to(LBracket, &mut kids);
        self.skip_nls();
        while !self.at(RBracket) && !self.at(Eof) {
            let before = self.pos;
            if self.at(DotDot) {
                let rstart = self.cur_span().start;
                let mut rk: Vec<Element> = Vec::new();
                self.bump_to(&mut rk);
                let r = self.fin(NodeKind::PatRest, rstart, rk);
                kids.push(Element::Node(r));
            } else {
                let p = self.parse_pattern(true);
                kids.push(Element::Node(p));
            }
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.pos == before {
                self.bump();
            }
            break;
        }
        self.expect_close(RBracket, "slice pattern", &mut kids);
        self.fin(NodeKind::PatSlice, start, kids)
    }

    // ----------------------------------------------------------- types --

    fn starts_type(&self) -> bool {
        self.starts_type_at(0)
    }

    fn starts_type_at(&self, n: usize) -> bool {
        matches!(
            self.nth_kind(n),
            Ident | LParen | Star | KwFn | KwExtern | KwAny | KwImpl
        )
    }

    fn parse_type(&mut self) -> Node {
        if !self.enter(self.cur_span()) {
            let sp = self.cur_span();
            return Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new());
        }
        let n = self.parse_type_inner();
        self.leave();
        n
    }

    fn parse_type_inner(&mut self) -> Node {
        let start = self.cur_span().start;
        match self.kind() {
            KwExtern | KwFn => self.parse_fn_type(),
            LParen => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.skip_nls();
                if self.at(RParen) {
                    self.bump_to(&mut kids);
                    return self.fin(NodeKind::TypeTuple, start, kids);
                }
                let first = self.parse_type();
                kids.push(Element::Node(first));
                self.skip_nls();
                if self.at(Comma) {
                    while self.eat_to(Comma, &mut kids) {
                        self.skip_nls();
                        if self.at(RParen) {
                            break;
                        }
                        let t = self.parse_type();
                        kids.push(Element::Node(t));
                        self.skip_nls();
                    }
                    self.expect_to(RParen, &mut kids);
                    self.fin(NodeKind::TypeTuple, start, kids)
                } else {
                    self.expect_to(RParen, &mut kids);
                    self.fin(NodeKind::TypeParen, start, kids)
                }
            }
            Star => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                if self.at_ctx("mut") {
                    self.bump_to(&mut kids);
                }
                let t = self.parse_type();
                kids.push(Element::Node(t));
                self.fin(NodeKind::TypePointer, start, kids)
            }
            KwAny => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                let b = self.parse_bounds();
                kids.push(Element::Node(b));
                self.fin(NodeKind::TypeAny, start, kids)
            }
            KwImpl => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                let b = self.parse_bounds();
                kids.push(Element::Node(b));
                self.fin(NodeKind::TypeImpl, start, kids)
            }
            Ident => self.parse_path_type(),
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0024",
                    sp,
                    format!("expected a type; `{}` cannot start a type here", self.cur_text()),
                    Some("a type is expected here"),
                    None,
                );
                Node::new(NodeKind::Error, Span::new(sp.start, sp.start), Vec::new())
            }
        }
    }

    fn parse_fn_type(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(KwExtern) {
            self.bump_to(&mut kids);
            if self.at(StrLit) {
                self.bump_to(&mut kids);
            } else {
                let sp = self.cur_span();
                self.diag("E0021", sp, "the ABI name must be a string literal (for example \"c\")");
            }
        }
        self.expect_to(KwFn, &mut kids);
        self.expect_to(LParen, &mut kids);
        self.skip_nls();
        while !self.at(RParen) && !self.at(Eof) {
            let before = self.pos;
            let t = self.parse_type();
            kids.push(Element::Node(t));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.at(RParen) {
                break;
            }
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `,` or `)`");
            self.recover_to_comma_or_close();
            self.skip_nls();
            if self.pos == before {
                self.bump();
            }
        }
        self.expect_to(RParen, &mut kids);
        if self.at(Arrow) {
            self.bump_to(&mut kids);
            let t = self.parse_type();
            kids.push(Element::Node(t));
        }
        if self.at(KwWith) {
            let e = self.parse_effect_clause();
            kids.push(Element::Node(e));
        }
        self.fin(NodeKind::TypeFn, start, kids)
    }

    fn parse_path_type(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        let seg = self.parse_type_seg();
        kids.push(Element::Node(seg));
        while self.at(Dot) && self.nth_kind(1) == Ident {
            let d = self.bump();
            kids.push(Element::Token(d));
            let seg = self.parse_type_seg();
            kids.push(Element::Node(seg));
        }
        self.fin(NodeKind::TypePath, start, kids)
    }

    fn parse_type_seg(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if self.at(Ident) {
            self.bump_to(&mut kids);
        } else {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected a type name");
        }
        if self.at(Lt) {
            let g = self.parse_generic_args();
            kids.push(Element::Node(g));
        }
        self.fin(NodeKind::PathSeg, start, kids)
    }

    /// Is a closing `>` expected? The `>>` token can be split into two `>` tokens.
    fn at_gt(&self) -> bool {
        matches!(self.kind(), Gt | Shr)
    }

    /// Consumes `>`; for `>>`, consumes the first `>` and leaves the second in place.
    fn take_gt(&mut self, kids: &mut Vec<Element>) -> bool {
        match self.kind() {
            Gt => {
                self.bump_to(kids);
                true
            }
            Shr => {
                let t = self.cur().clone();
                let first = Token {
                    kind: Gt,
                    span: Span::new(t.span.start, t.span.start + 1),
                    parts: None,
                    char_value: None,
                };
                if first.span.end > self.last_end {
                    self.last_end = first.span.end;
                }
                kids.push(Element::Token(first));
                let rest = Token {
                    kind: Gt,
                    span: Span::new(t.span.start + 1, t.span.end),
                    parts: None,
                    char_value: None,
                };
                self.tokens[self.pos] = rest;
                true
            }
            _ => false,
        }
    }

    fn parse_generic_args(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        if !self.at(Lt) {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `<`");
            return self.fin(NodeKind::GenericArgs, start, kids);
        }
        self.bump_to(&mut kids);
        self.skip_nls();
        loop {
            if self.at_gt() || self.at(Eof) {
                break;
            }
            let before = self.pos;
            let a = self.parse_generic_arg();
            kids.push(Element::Node(a));
            self.skip_nls();
            if self.eat_to(Comma, &mut kids) {
                self.skip_nls();
                continue;
            }
            if self.pos == before {
                self.bump();
            }
            break;
        }
        if !self.take_gt(&mut kids) {
            let sp = self.cur_span();
            self.diag("E0021", sp, "expected `>` (generic argument list is not closed)");
        }
        self.fin(NodeKind::GenericArgs, start, kids)
    }

    fn parse_generic_arg(&mut self) -> Node {
        let start = self.cur_span().start;
        match self.kind() {
            LBracket => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                self.skip_nls();
                while !self.at(RBracket) && !self.at(Eof) {
                    let before = self.pos;
                    let d = self.parse_shape_dim();
                    kids.push(Element::Node(d));
                    self.skip_nls();
                    if self.eat_to(Comma, &mut kids) {
                        self.skip_nls();
                        continue;
                    }
                    if self.pos == before {
                        self.bump();
                    }
                    break;
                }
                self.expect_to(RBracket, &mut kids);
                self.fin(NodeKind::ShapeArg, start, kids)
            }
            Minus => {
                let mut kids: Vec<Element> = Vec::new();
                self.bump_to(&mut kids);
                if self.at(IntLit) {
                    self.bump_to(&mut kids);
                } else {
                    let sp = self.cur_span();
                    self.diag("E0021", sp, "expected an integer literal");
                }
                self.fin(NodeKind::LitInt, start, kids)
            }
            IntLit | FloatLit | StrLit | RawStrLit | CharLit | KwTrue | KwFalse => {
                self.parse_literal()
            }
            Ident if self.cur_text() == "null" => self.parse_literal(),
            _ => self.parse_type(),
        }
    }

    fn parse_shape_dim(&mut self) -> Node {
        let start = self.cur_span().start;
        let mut kids: Vec<Element> = Vec::new();
        match self.kind() {
            Ident | IntLit | Question => {
                self.bump_to(&mut kids);
            }
            _ => {
                let sp = self.cur_span();
                self.diag_with(
                    "E0020",
                    sp,
                    "expected a format size (name, integer, or `?`)",
                    None,
                    None,
                );
            }
        }
        self.fin(NodeKind::ShapeDim, start, kids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::NodeKind;

    fn p(src: &str) -> ParseResult {
        parse(src, "test.cnt")
    }

    fn codes(r: &ParseResult) -> Vec<String> {
        r.diagnostics.iter().map(|d| d.code.clone()).collect()
    }

    /// Recursively finds the first node of `kind` in the tree.
    fn find<'n>(n: &'n Node, kind: NodeKind) -> Option<&'n Node> {
        if n.kind == kind {
            return Some(n);
        }
        for c in &n.children {
            if let Element::Node(cn) = c {
                if let Some(f) = find(cn, kind) {
                    return Some(f);
                }
            }
        }
        None
    }

    fn count(n: &Node, kind: NodeKind) -> usize {
        let mut total = if n.kind == kind { 1 } else { 0 };
        for c in &n.children {
            if let Element::Node(cn) = c {
                total += count(cn, kind);
            }
        }
        total
    }

    #[test]
    fn merhaba_parses_clean() {
        let src = "// merhaba.cnt\nuse std.io.print\n\nfn main() {\n    let ad = \"dünya\"\n    print(\"Merhaba, {ad}!\")\n}\n";
        let r = p(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(r.tree.root.kind, NodeKind::Program);
        assert_eq!(count(&r.tree.root, NodeKind::UseItem), 1);
        assert_eq!(count(&r.tree.root, NodeKind::FnItem), 1);
        assert_eq!(count(&r.tree.root, NodeKind::LetStmt), 1);
        assert_eq!(count(&r.tree.root, NodeKind::ExprStmt), 1);
        assert_eq!(count(&r.tree.root, NodeKind::StrInterp), 1);
    }

    #[test]
    fn tur_example_parses_clean() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../examples/tur.cnt");
        let src = std::fs::read_to_string(path).expect("examples/tur.cnt must be readable");
        let r = p(&src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::StructItem), 1);
        assert_eq!(count(&r.tree.root, NodeKind::EnumItem), 1);
        assert_eq!(count(&r.tree.root, NodeKind::ImplItem), 1);
        assert!(count(&r.tree.root, NodeKind::MatchArm) >= 2);
        // `Nokta(x: 0.0, y: 0.0)` is a call with named arguments, not a struct literal.
        assert!(count(&r.tree.root, NodeKind::ExprCall) >= 4);
        assert_eq!(count(&r.tree.root, NodeKind::ExprStructLit), 0);
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        let r = p("fn f() -> Int { 1 + 2 * 3 }");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let ret = find(&r.tree.root, NodeKind::ExprStmt).expect("statement");
        let bin = ret.child_node(NodeKind::ExprBinary).expect("ikili");
        // The root is `+`; the right child is `*`.
        let toks: Vec<&str> = bin
            .children
            .iter()
            .filter_map(|e| e.as_token())
            .map(|t| t.kind.name())
            .collect();
        assert_eq!(toks, vec!["+"]);
        let rhs = bin.child_nodes(NodeKind::ExprBinary);
        assert_eq!(rhs.len(), 1, "there must be a single `*` node on the right");
    }

    #[test]
    fn shift_right_splits_for_nested_generics() {
        let r = p("fn f(x: List<List<Int>>) -> Map<Str, List<Int>> { x }");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::GenericArgs), 4);
        // Splitting `>>` leaves two distinct `>` tokens in the tree.
        let mut gts = 0;
        fn walk(n: &Node, gts: &mut usize) {
            for c in &n.children {
                match c {
                    Element::Token(t) if t.kind == Gt && t.span.len() == 1 => *gts += 1,
                    Element::Node(cn) => walk(cn, gts),
                    _ => {}
                }
            }
        }
        walk(&r.tree.root, &mut gts);
        assert!(gts >= 4);
    }

    #[test]
    fn struct_literal_only_outside_conditions() {
        let ok = p("fn f() { let p = Nokta { x: 1.0, y: 2.0 } }");
        assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
        assert_eq!(count(&ok.tree.root, NodeKind::ExprStructLit), 1);
        // `if x { }` is not a struct literal.
        let cond = p("fn f() { if x { y() } }");
        assert!(cond.diagnostics.is_empty(), "{:?}", cond.diagnostics);
        assert_eq!(count(&cond.tree.root, NodeKind::ExprStructLit), 0);
        assert_eq!(count(&cond.tree.root, NodeKind::ExprIf), 1);
    }

    #[test]
    fn if_let_and_while_let() {
        let r = p("fn f(x: Option<Int>) {\n    if let Some(v) = x { v }\n    while let None = x { }\n}");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::Condition), 2);
        assert!(count(&r.tree.root, NodeKind::PatPayload) >= 1);
    }

    #[test]
    fn trailing_closure_after_call() {
        let r = p("fn f() {\n    Column(gap: 12, style: .kart) {\n        Text(\"a\")\n    }\n}");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let call = find(&r.tree.root, NodeKind::ExprCall).expect("call");
        assert!(call.child_node(NodeKind::Block).is_some(), "block after the call");
    }

    #[test]
    fn question_mark_ends_statement() {
        let r = p("fn f() {\n    let a = oku()?\n    let b = 2\n}");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::LetStmt), 2);
        assert_eq!(count(&r.tree.root, NodeKind::ExprTry), 1);
    }

    #[test]
    fn interpolation_spans_are_absolute() {
        let src = "fn f() { let s = \"x {a + 1} y\" }";
        let r = p(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let interp = find(&r.tree.root, NodeKind::StrInterp).expect("interpolation");
        let text = interp.span.slice(src);
        assert_eq!(text, "a + 1");
    }

    #[test]
    fn interpolation_errors_are_reported_without_panic() {
        let r = p("fn f() { let s = \"{a +}\" }");
        assert!(!r.diagnostics.is_empty());
        assert!(r.diagnostics.iter().any(|d| d.code == "E0022"));
    }

    #[test]
    fn semicolon_is_rejected_with_helpful_code() {
        let r = p("fn f() {\n    let a = 1;\n    let b = 2\n}");
        assert_eq!(codes(&r), vec!["E0012"]);
        // Parsing continues after the error.
        assert_eq!(count(&r.tree.root, NodeKind::LetStmt), 2);
    }

    #[test]
    fn two_statements_on_one_line() {
        let r = p("fn f() {\n    let a = 1 let b = 2\n}");
        assert_eq!(codes(&r), vec!["E0030"]);
    }

    #[test]
    fn missing_expression_recovers_at_next_line() {
        let r = p("fn f() {\n    let a =\n    let b = 2\n    let c = 3\n}");
        assert!(r.diagnostics.iter().any(|d| d.code == "E0022"), "{:?}", r.diagnostics);
        // Parsing recovers after the malformed line and processes subsequent lines.
        assert!(count(&r.tree.root, NodeKind::LetStmt) >= 2, "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::FnItem), 1);
    }

    #[test]
    fn unclosed_brace_is_reported() {
        let r = p("fn f() {\n    let a = 1\n");
        assert!(r.diagnostics.iter().any(|d| d.code == "E0021"), "{:?}", r.diagnostics);
    }

    #[test]
    fn chained_comparison_is_rejected() {
        let r = p("fn f() -> Bool { 1 < 2 < 3 }");
        assert!(r.diagnostics.iter().any(|d| d.code == "E0027"), "{:?}", r.diagnostics);
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let depth = 600;
        let src = format!("fn f() -> Int {{ {}1{} }}", "(".repeat(depth), ")".repeat(depth));
        let r = p(&src);
        assert!(r.diagnostics.iter().any(|d| d.code == "E0028"), "a depth diagnostic is expected");
    }

    #[test]
    fn deep_unary_chain_does_not_overflow() {
        let src = format!("fn f() -> Bool {{ {}true }}", "!".repeat(400));
        let r = p(&src);
        assert!(r.diagnostics.iter().any(|d| d.code == "E0028"), "{:?}", r.diagnostics.first());
    }

    #[test]
    fn error_storm_is_capped() {
        let src = format!("fn f() {{\n{}\n}}", "let = = =\n".repeat(200));
        let r = p(&src);
        assert!(!r.diagnostics.is_empty());
        assert!(r.diagnostics.len() <= MAX_DIAGNOSTICS + 1, "{}", r.diagnostics.len());
    }

    #[test]
    fn future_syntax_parses_without_diagnostics() {
        let src = "\
actor Sayac {
    let adet: Int = 0
    async fn artir(borrow self) -> Int {
        await self.oku()
    }
}
@noalloc
fn paralel(n: Int) -> Int {
    par for i in 0..<n reduce toplam += i
}
fn bolge(x: Int) -> Int with io + grad {
    region r { x }
}
fn tipler(a: any Show + Clone, b: impl Show) -> fn(Int) -> Int {
    unsafe { a }
}
";
        let r = p(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::ActorItem), 1);
        assert_eq!(count(&r.tree.root, NodeKind::ExprParFor), 1);
        assert_eq!(count(&r.tree.root, NodeKind::ExprRegion), 1);
        assert_eq!(count(&r.tree.root, NodeKind::TypeAny), 1);
        assert_eq!(count(&r.tree.root, NodeKind::TypeImpl), 1);
        assert_eq!(count(&r.tree.root, NodeKind::TypeFn), 1);
        assert_eq!(count(&r.tree.root, NodeKind::EffectClause), 1);
        // `with io + grad`: both effects are inside the clause node.
        let ec = find(&r.tree.root, NodeKind::EffectClause).unwrap();
        let toks: Vec<&str> = ec.children.iter().filter_map(|e| e.as_token()).map(|t| t.text(src)).collect();
        assert!(toks.contains(&"io") && toks.contains(&"grad"), "{:?}", toks);
    }

    #[test]
    fn extern_block_and_extern_fn_items() {
        let src = "\
extern \"c\" {
    fn topla(a: Int, b: Int) -> Int
}
@export(c)
extern \"c\" fn carp(a: Int, b: Int) -> Int { a * b }
";
        let r = p(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(count(&r.tree.root, NodeKind::ExternBlock), 1);
        assert_eq!(count(&r.tree.root, NodeKind::ExternFn), 1);
        assert_eq!(count(&r.tree.root, NodeKind::FnItem), 1);
    }

    #[test]
    fn fragment_mode_parses_statements() {
        let r = parse_fragment("let a = 1\nlet b = 2\na + b\n", "frag.cnt");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(r.tree.root.kind, NodeKind::Block);
        assert_eq!(count(&r.tree.root, NodeKind::LetStmt), 2);
    }

    #[test]
    fn json_dump_is_well_formed_enough() {
        let src = "fn main() {\n    print(\"Merhaba, {ad}!\")\n}\n";
        let r = p(src);
        let json = r.tree.dump_json(src);
        assert!(json.starts_with("{\"kind\":\"program\""));
        assert!(json.ends_with("]}"));
        assert!(json.contains("\"children\""));
        // Check balanced parentheses and quotes (rough but useful).
        let mut depth = 0i32;
        let mut in_str = false;
        let mut esc = false;
        for c in json.chars() {
            if in_str {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    in_str = false;
                }
                continue;
            }
            match c {
                '"' => in_str = true,
                '{' | '[' => depth += 1,
                '}' | ']' => depth -= 1,
                _ => {}
            }
            assert!(depth >= 0);
        }
        assert_eq!(depth, 0);
        assert!(!in_str);
    }

    #[test]
    fn dump_contains_kinds_and_tokens() {
        let src = "fn main() { let x = 1 }";
        let r = p(src);
        let dump = r.tree.dump(src);
        assert!(dump.contains("(program"));
        assert!(dump.contains("(fn_item"));
        assert!(dump.contains("(let_stmt"));
        assert!(dump.contains("fn:\"fn\""));
    }
}
