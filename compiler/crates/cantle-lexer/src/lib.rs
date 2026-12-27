//! # cantle-lexer
//!
//! Cantle 0.1 lexer. Implements section 2 of the language reference and
//! the token classes in `docs/reference/grammar.ebnf`:
//!
//! * UTF-8 source, optional BOM, and `\n` / `\r\n` / `\r` line endings,
//! * Unicode XID identifiers (including `ı`, `İ`, `ç`, `ğ`, `ö`, `ş`, `ü`),
//! * `//`, `///`, `//!`, and nested `/* ... */` comments (stored as trivia),
//! * integer and decimal literals (`_` separators, `0x`/`0o`/`0b`, suffixes),
//! * strings: escapes, `{expression}` / `{expression:format}` interpolation, `{{`/`}}`,
//! * raw strings `r"..."`, `r###"..."###`,
//! * character literals and labels (`'a'` / `'dis:`),
//! * newline suppression rules (§2.7) and the `NL` token.
//!
//! A newline **after** the `?` token is not suppressed in this implementation,
//! although it appears in the the reference section 2.7 list: valid examples in the
//! reference (such as `let` lines ending in `?`) would otherwise fail to parse. See `CONFORMANCE.md`.
#![forbid(unsafe_code)]

use cantle_diag::{Diagnostic, Span};

/// Token kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TokenKind {
    Ident,
    IntLit,
    FloatLit,
    StrLit,
    RawStrLit,
    CharLit,
    Label,
    /// Synthetic token produced only by the parser (format specifier text).
    FormatSpec,

    // Keywords (0.1)
    KwFn,
    KwLet,
    KwVar,
    KwStruct,
    KwEnum,
    KwInterface,
    KwImpl,
    KwConst,
    KwType,
    KwUse,
    KwMod,
    KwPub,
    KwIf,
    KwElse,
    KwMatch,
    KwWhile,
    KwFor,
    KwIn,
    KwLoop,
    KwReturn,
    KwBreak,
    KwContinue,
    KwTrue,
    KwFalse,
    KwSelf,
    KwUnsafe,
    KwExtern,

    // Future-version keywords (in the grammar; parsed by 0.1)
    KwAny,
    KwRegion,
    KwActor,
    KwAsync,
    KwAwait,
    KwWith,
    KwPar,
    KwReduce,

    // Operators and punctuation
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    AmpEq,
    PipeEq,
    CaretEq,
    ShlEq,
    ShrEq,
    Dot,
    DotDot,
    DotDotLt,
    DotDotEq,
    Comma,
    Colon,
    ColonColon,
    Semi,
    Arrow,
    FatArrow,
    Question,
    At,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,

    /// Statement-separating newline (after suppression rules).
    NL,
    Eof,
}

impl TokenKind {
    /// Human-readable name (used in `lex` output and diagnostics).
    pub fn name(self) -> &'static str {
        use TokenKind::*;
        match self {
            Ident => "ident",
            IntLit => "int",
            FloatLit => "float",
            StrLit => "string",
            RawStrLit => "raw_string",
            CharLit => "char",
            Label => "label",
            FormatSpec => "format_spec",
            KwFn => "fn",
            KwLet => "let",
            KwVar => "var",
            KwStruct => "struct",
            KwEnum => "enum",
            KwInterface => "interface",
            KwImpl => "impl",
            KwConst => "const",
            KwType => "type",
            KwUse => "use",
            KwMod => "mod",
            KwPub => "pub",
            KwIf => "if",
            KwElse => "else",
            KwMatch => "match",
            KwWhile => "while",
            KwFor => "for",
            KwIn => "in",
            KwLoop => "loop",
            KwReturn => "return",
            KwBreak => "break",
            KwContinue => "continue",
            KwTrue => "true",
            KwFalse => "false",
            KwSelf => "self",
            KwUnsafe => "unsafe",
            KwExtern => "extern",
            KwAny => "any",
            KwRegion => "region",
            KwActor => "actor",
            KwAsync => "async",
            KwAwait => "await",
            KwWith => "with",
            KwPar => "par",
            KwReduce => "reduce",
            Plus => "+",
            Minus => "-",
            Star => "*",
            Slash => "/",
            Percent => "%",
            Eq => "=",
            EqEq => "==",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            AndAnd => "&&",
            OrOr => "||",
            Bang => "!",
            Amp => "&",
            Pipe => "|",
            Caret => "^",
            Tilde => "~",
            Shl => "<<",
            Shr => ">>",
            PlusEq => "+=",
            MinusEq => "-=",
            StarEq => "*=",
            SlashEq => "/=",
            PercentEq => "%=",
            AmpEq => "&=",
            PipeEq => "|=",
            CaretEq => "^=",
            ShlEq => "<<=",
            ShrEq => ">>=",
            Dot => ".",
            DotDot => "..",
            DotDotLt => "..<",
            DotDotEq => "..=",
            Comma => ",",
            Colon => ":",
            ColonColon => "::",
            Semi => ";",
            Arrow => "->",
            FatArrow => "=>",
            Question => "?",
            At => "@",
            LParen => "(",
            RParen => ")",
            LBracket => "[",
            RBracket => "]",
            LBrace => "{",
            RBrace => "}",
            NL => "NL",
            Eof => "EOF",
        }
    }

    /// Is this a future-version keyword (parsed by 0.1, warned about by `check`)?
    pub fn is_future_keyword(self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            KwAny | KwRegion | KwActor | KwAsync | KwAwait | KwWith | KwPar | KwReduce
        )
    }
    /// Is this token a keyword token (`fn`, `any`, `reduce`, ...)? Member names
    /// after `.` may reuse keywords (`xs.iter().any(...)`, `.reduce(...)`).
    pub fn is_keyword(self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            KwFn | KwLet
                | KwVar
                | KwStruct
                | KwEnum
                | KwInterface
                | KwImpl
                | KwConst
                | KwType
                | KwUse
                | KwMod
                | KwPub
                | KwIf
                | KwElse
                | KwMatch
                | KwWhile
                | KwFor
                | KwIn
                | KwLoop
                | KwReturn
                | KwBreak
                | KwContinue
                | KwTrue
                | KwFalse
                | KwSelf
                | KwUnsafe
                | KwExtern
                | KwAny
                | KwRegion
                | KwActor
                | KwAsync
                | KwAwait
                | KwWith
                | KwPar
                | KwReduce
        )
    }

    /// Is this a continuation token that suppresses a following newline (§2.7)?
    pub fn continues_line(self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            Plus | Minus
                | Star
                | Slash
                | Percent
                | EqEq
                | Ne
                | Lt
                | Le
                | Gt
                | Ge
                | AndAnd
                | OrOr
                | Amp
                | Pipe
                | Caret
                | Shl
                | Shr
                | Comma
                | Colon
                | Arrow
                | FatArrow
                | Eq
                | PlusEq
                | MinusEq
                | StarEq
                | SlashEq
                | PercentEq
                | AmpEq
                | PipeEq
                | CaretEq
                | ShlEq
                | ShrEq
                | Dot
                | ColonColon
                | LParen
                | LBracket
                | At
                | KwIn
                | KwIf
                | KwMatch
                | KwLet
                | KwVar
                | KwReturn
                | KwWith
                | KwElse
                | DotDotLt
                | DotDotEq
                | DotDot
                | LBrace
        )
    }
}

/// Format specifier in string interpolation (`{x:>8.2}` → `>8.2`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatSpec {
    pub text: String,
    pub span: Span,
}

/// Part of a string literal: plain text (with escapes decoded) or
/// interpolation (`{expression}` / `{expression:format}`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StringPart {
    Text(String),
    Interp {
        expr: String,
        span: Span,
        format_spec: Option<FormatSpec>,
    },
}

/// Token: kind, source span, and (if present) string/character data.
#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// Set only for `StrLit` and `RawStrLit`.
    pub parts: Option<Vec<StringPart>>,
    /// Set only for `CharLit`.
    pub char_value: Option<char>,
}

impl Token {
    /// Source text of the token.
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        self.span.slice(source)
    }
}

/// Comment kind (trivia).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommentKind {
    Line,
    Doc,
    ModuleDoc,
    Block,
}

/// A comment found in the source.
#[derive(Clone, Debug)]
pub struct Comment {
    pub kind: CommentKind,
    pub span: Span,
    pub text: String,
}

/// Lexing result.
#[derive(Clone, Debug)]
pub struct LexResult {
    /// All tokens, including `NL` and the final `Eof`.
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<Diagnostic>,
    /// Comments (trivia): excluded from the parser tree and retained for tools.
    pub comments: Vec<Comment>,
}

/// Lexes source text (spans are relative to the start of the source).
pub fn lex(source: &str) -> LexResult {
    Lexer::new(source, 0).run()
}

/// Lexes a fragment starting `base` bytes into the source; all spans are
/// offset relative to the main source (used for interpolation expressions).
pub fn lex_at(source: &str, base: usize) -> LexResult {
    Lexer::new(source, base).run()
}

/// Is `c` a valid identifier start (Unicode XID_Start or `_`)?
pub fn is_ident_start(c: char) -> bool {
    c == '_' || unicode_ident::is_xid_start(c)
}

/// Is `c` a valid identifier continuation (Unicode XID_Continue)?
pub fn is_ident_continue(c: char) -> bool {
    unicode_ident::is_xid_continue(c)
}

/// Tells whether a string is a keyword or an identifier.
pub fn keyword_kind(text: &str) -> Option<TokenKind> {
    use TokenKind::*;
    Some(match text {
        "fn" => KwFn,
        "let" => KwLet,
        "var" => KwVar,
        "struct" => KwStruct,
        "enum" => KwEnum,
        "interface" => KwInterface,
        "impl" => KwImpl,
        "const" => KwConst,
        "type" => KwType,
        "use" => KwUse,
        "mod" => KwMod,
        "pub" => KwPub,
        "if" => KwIf,
        "else" => KwElse,
        "match" => KwMatch,
        "while" => KwWhile,
        "for" => KwFor,
        "in" => KwIn,
        "loop" => KwLoop,
        "return" => KwReturn,
        "break" => KwBreak,
        "continue" => KwContinue,
        "true" => KwTrue,
        "false" => KwFalse,
        "self" => KwSelf,
        "unsafe" => KwUnsafe,
        "extern" => KwExtern,
        "any" => KwAny,
        "region" => KwRegion,
        "actor" => KwActor,
        "async" => KwAsync,
        "await" => KwAwait,
        "with" => KwWith,
        "par" => KwPar,
        "reduce" => KwReduce,
        _ => return None,
    })
}

const MAX_IDENT_SCALARS: usize = 255;
const MAX_RAW_HASHES: usize = 255;

struct Lexer<'a> {
    src: &'a str,
    base: usize,
    pos: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    comments: Vec<Comment>,
    /// Nesting depth of `(` / `[`; when greater than 0 outside braces,
    /// newlines are suppressed.
    depth: i32,
    /// `{` / `}` depth. Newlines inside a block are always significant
    /// (for example, a closure body inside a call argument).
    brace_depth: i32,
    saw_newline: bool,
    newline_pos: usize,
    last_kind: Option<TokenKind>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str, base: usize) -> Lexer<'a> {
        Lexer {
            src,
            base,
            pos: 0,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
            comments: Vec::new(),
            depth: 0,
            brace_depth: 0,
            saw_newline: false,
            newline_pos: 0,
            last_kind: None,
        }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.base + start, self.base + end.max(start))
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_at(&self, off: usize) -> Option<char> {
        let mut it = self.src[self.pos..].chars();
        for _ in 0..off {
            it.next()?;
        }
        it.next()
    }

    fn diag(&mut self, code: &str, start: usize, end: usize, msg: impl Into<String>, help: &str) {
        let mut d = Diagnostic::error(code, self.span(start, end), msg);
        if !help.is_empty() {
            d = d.with_help(help);
        }
        self.diagnostics.push(d);
    }

    fn emit(&mut self, kind: TokenKind, start: usize, end: usize) {
        let tok = Token {
            kind,
            span: self.span(start, end),
            parts: None,
            char_value: None,
        };
        self.tokens.push(tok);
        self.after_token(kind);
    }

    fn emit_token(&mut self, tok: Token) {
        let kind = tok.kind;
        self.tokens.push(tok);
        self.after_token(kind);
    }

    fn after_token(&mut self, kind: TokenKind) {
        self.last_kind = Some(kind);
        self.saw_newline = false;
        match kind {
            TokenKind::LParen | TokenKind::LBracket => self.depth += 1,
            TokenKind::RParen | TokenKind::RBracket => self.depth = (self.depth - 1).max(0),
            TokenKind::LBrace => self.brace_depth += 1,
            TokenKind::RBrace => self.brace_depth = (self.brace_depth - 1).max(0),
            _ => {}
        }
    }

    fn run(mut self) -> LexResult {
        // Optional UTF-8 BOM.
        if self.src.starts_with('\u{feff}') {
            self.pos = '\u{feff}'.len_utf8();
        }
        loop {
            self.skip_trivia();
            if self.pos >= self.src.len() {
                if self.saw_newline && self.should_emit_nl() {
                    let p = self.newline_pos;
                    self.emit(TokenKind::NL, p, (p + 1).min(self.src.len()));
                }
                self.emit(TokenKind::Eof, self.pos, self.pos);
                break;
            }
            if self.saw_newline && self.should_emit_nl() {
                let p = self.newline_pos;
                self.emit(TokenKind::NL, p, (p + 1).min(self.src.len()));
                continue;
            }
            let before = self.pos;
            self.lex_token();
            if self.pos == before {
                // Safety net: no path should result in an infinite loop.
                let len = self.peek().map(|c| c.len_utf8()).unwrap_or(1);
                self.pos = (self.pos + len).min(self.src.len());
            }
        }
        LexResult {
            tokens: self.tokens,
            diagnostics: self.diagnostics,
            comments: self.comments,
        }
    }

    /// Skips whitespace, newlines, and comments; updates `saw_newline` and `newline_pos`
    /// values.
    fn skip_trivia(&mut self) {
        loop {
            let b = self.src.as_bytes().get(self.pos).copied();
            match b {
                Some(b' ') | Some(b'\t') => self.pos += 1,
                Some(b'\n') => {
                    if !self.saw_newline {
                        self.newline_pos = self.pos;
                        self.saw_newline = true;
                    }
                    self.pos += 1;
                }
                Some(b'\r') => {
                    if !self.saw_newline {
                        self.newline_pos = self.pos;
                        self.saw_newline = true;
                    }
                    self.pos += 1;
                    if self.src.as_bytes().get(self.pos) == Some(&b'\n') {
                        self.pos += 1;
                    }
                }
                Some(b'/') => match self.src.as_bytes().get(self.pos + 1) {
                    Some(b'/') => self.skip_line_comment(),
                    Some(b'*') => self.skip_block_comment(),
                    _ => break,
                },
                _ => break,
            }
        }
    }

    fn skip_line_comment(&mut self) {
        let start = self.pos;
        let rest = &self.src[start..];
        let kind = if rest.starts_with("//!") {
            CommentKind::ModuleDoc
        } else if rest.starts_with("///") && !rest.starts_with("////") {
            CommentKind::Doc
        } else {
            CommentKind::Line
        };
        while let Some(c) = self.peek() {
            if c == '\n' || c == '\r' {
                break;
            }
            self.pos += c.len_utf8();
        }
        let text = self.src[start..self.pos].to_string();
        self.comments.push(Comment {
            kind,
            span: self.span(start, self.pos),
            text,
        });
    }

    fn skip_block_comment(&mut self) {
        let start = self.pos;
        self.pos += 2;
        let mut depth = 1usize;
        while depth > 0 {
            if self.pos >= self.src.len() {
                self.diag(
                    "E0006",
                    start,
                    self.pos,
                    "unterminated block comment",
                    "add `*/` at the end of the comment",
                );
                break;
            }
            let rest = &self.src[self.pos..];
            if rest.starts_with("/*") {
                depth += 1;
                self.pos += 2;
            } else if rest.starts_with("*/") {
                depth -= 1;
                self.pos += 2;
            } else {
                let c = self.peek().unwrap();
                if c == '\n' {
                    if !self.saw_newline {
                        self.newline_pos = self.pos;
                        self.saw_newline = true;
                    }
                    self.pos += 1;
                } else if c == '\r' {
                    if !self.saw_newline {
                        self.newline_pos = self.pos;
                        self.saw_newline = true;
                    }
                    self.pos += 1;
                    if self.src.as_bytes().get(self.pos) == Some(&b'\n') {
                        self.pos += 1;
                    }
                } else {
                    self.pos += c.len_utf8();
                }
            }
        }
        let text = self.src[start..self.pos].to_string();
        self.comments.push(Comment {
            kind: CommentKind::Block,
            span: self.span(start, self.pos),
            text,
        });
    }

    /// Suppress a newline if the next real token is `}`, `.` or `else`.
    fn next_token_blocks_nl(&self) -> bool {
        let rest = &self.src[self.pos..];
        if rest.starts_with('}') || rest.starts_with('.') {
            return true;
        }
        if let Some(after) = rest.strip_prefix("else") {
            match after.chars().next() {
                Some(c) if is_ident_continue(c) => false,
                _ => true,
            }
        } else {
            false
        }
    }

    fn should_emit_nl(&self) -> bool {
        if self.depth > 0 && self.brace_depth == 0 {
            return false;
        }
        match self.last_kind {
            None | Some(TokenKind::NL) | Some(TokenKind::Eof) => return false,
            Some(k) if k.continues_line() && !self.is_wildcard_star() => return false,
            _ => {}
        }
        !self.next_token_blocks_nl()
    }

    /// The wildcard in `use module.*` does not continue a line: a newline after `.*`
    /// is a real separator (the §2.7 continuation rule applies to binary operators).
    fn is_wildcard_star(&self) -> bool {
        if self.last_kind != Some(TokenKind::Star) {
            return false;
        }
        let n = self.tokens.len();
        n >= 2
            && matches!(
                self.tokens[n - 2].kind,
                TokenKind::Dot | TokenKind::ColonColon
            )
    }

    fn lex_token(&mut self) {
        let c = match self.peek() {
            Some(c) => c,
            None => return,
        };
        match c {
            '"' => self.lex_string(),
            '\'' => self.lex_char_or_label(),
            '0'..='9' => self.lex_number(),
            'r' if matches!(self.peek_at(1), Some('"') | Some('#')) => self.lex_raw_string(),
            c if is_ident_start(c) => self.lex_ident_or_keyword(),
            _ => self.lex_punct_or_error(),
        }
    }

    fn lex_ident_or_keyword(&mut self) {
        let start = self.pos;
        let mut count = 0usize;
        while let Some(c) = self.peek() {
            if is_ident_continue(c) {
                self.pos += c.len_utf8();
                count += 1;
            } else {
                break;
            }
        }
        let text = &self.src[start..self.pos];
        let kind = keyword_kind(text).unwrap_or(TokenKind::Ident);
        if kind == TokenKind::Ident && count > MAX_IDENT_SCALARS {
            self.diag(
                "E0009",
                start,
                self.pos,
                format!("an identifier can be at most {MAX_IDENT_SCALARS} scalars long"),
                "choose a shorter name",
            );
        }
        self.emit(kind, start, self.pos);
    }

    // ---------------------------------------------------------------- numbers

    /// Reads digits (and `_` separators). Returns `(has at least one digit,
    /// are the separators valid)`.
    fn consume_digits(&mut self, radix: u32) -> (bool, bool) {
        let mut any = false;
        let mut last_digit = false;
        let mut ok = true;
        loop {
            match self.peek() {
                Some(c) if c.is_digit(radix) => {
                    any = true;
                    last_digit = true;
                    self.pos += c.len_utf8();
                }
                Some('_') => {
                    if !last_digit {
                        ok = false;
                    }
                    last_digit = false;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        if any && !last_digit {
            ok = false;
        }
        (any, ok)
    }

    fn lex_suffix(&mut self, is_float: bool) {
        let s = self.pos;
        if !matches!(self.peek(), Some(c) if is_ident_continue(c)) {
            return;
        }
        while let Some(c) = self.peek() {
            if is_ident_continue(c) {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let suffix = &self.src[s..self.pos];
        let ok = if is_float {
            matches!(suffix, "f32" | "f64")
        } else {
            matches!(
                suffix,
                "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
            )
        };
        if !ok {
            if is_float {
                self.diag(
                    "E0007",
                    s,
                    self.pos,
                    format!("invalid float suffix `{suffix}`"),
                    "valid float suffixes: `f32`, `f64`",
                );
            } else {
                self.diag(
                    "E0007",
                    s,
                    self.pos,
                    format!("invalid integer suffix `{suffix}`"),
                    "valid integer suffixes: `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`",
                );
            }
        }
    }

    fn lex_number(&mut self) {
        let start = self.pos;
        let mut radix = 10u32;
        if self.peek() == Some('0') {
            match self.peek_at(1) {
                Some('x') | Some('X') => {
                    radix = 16;
                    self.pos += 2;
                }
                Some('o') | Some('O') => {
                    radix = 8;
                    self.pos += 2;
                }
                Some('b') | Some('B') => {
                    radix = 2;
                    self.pos += 2;
                }
                _ => {}
            }
        }
        if radix != 10 {
            let prefix = self.src[start..self.pos].to_string();
            let dstart = self.pos;
            let (any, ok) = self.consume_digits(radix);
            if !any {
                self.diag(
                    "E0007",
                    start,
                    self.pos,
                    format!("expected at least one digit after the `{prefix}` prefix"),
                    "example: `0xFF`, `0o17`, `0b1010`",
                );
            } else if !ok {
                self.diag(
                    "E0007",
                    dstart,
                    self.pos,
                    "invalid number literal: `_` may only appear between two digits",
                    "example: `0xFF_FF`",
                );
            }
            self.lex_suffix(false);
            self.emit(TokenKind::IntLit, start, self.pos);
            return;
        }

        let dstart = self.pos;
        let (_, ok) = self.consume_digits(10);
        if !ok {
            self.diag(
                "E0007",
                dstart,
                self.pos,
                "invalid number literal: `_` may only appear between two digits",
                "example: `1_000`",
            );
        }
        let mut is_float = false;
        if self.peek() == Some('.') && matches!(self.peek_at(1), Some(c) if c.is_ascii_digit()) {
            is_float = true;
            self.pos += 1;
            let fstart = self.pos;
            let (_, ok) = self.consume_digits(10);
            if !ok {
                self.diag(
                    "E0007",
                    fstart,
                    self.pos,
                    "invalid float literal: `_` may only appear between two digits",
                    "example: `3.14_15`",
                );
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            let mut k = 1usize;
            if matches!(self.peek_at(k), Some('+') | Some('-')) {
                k += 1;
            }
            if matches!(self.peek_at(k), Some(d) if d.is_ascii_digit()) {
                is_float = true;
                self.pos += 1;
                if matches!(self.peek(), Some('+') | Some('-')) {
                    self.pos += 1;
                }
                let estart = self.pos;
                let (_, ok) = self.consume_digits(10);
                if !ok {
                    self.diag(
                        "E0007",
                        estart,
                        self.pos,
                        "invalid exponent: `_` may only appear between two digits",
                        "example: `1e-3`, `2.5e10`",
                    );
                }
            }
        }
        self.lex_suffix(is_float);
        self.emit(
            if is_float {
                TokenKind::FloatLit
            } else {
                TokenKind::IntLit
            },
            start,
            self.pos,
        );
    }

    // --------------------------------------------------------------- dizgiler

    fn lex_string(&mut self) {
        let start = self.pos;
        self.pos += 1; // '"'
        let mut parts: Vec<StringPart> = Vec::new();
        let mut buf = String::new();
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => {
                    self.diag(
                        "E0003",
                        start,
                        self.pos,
                        "unterminated string literal",
                        "add `\"` at the end of the string",
                    );
                    break;
                }
            };
            match c {
                '"' => {
                    self.pos += 1;
                    break;
                }
                '\\' => {
                    if let Some(ch) = self.lex_escape() {
                        buf.push(ch);
                    }
                }
                '{' => {
                    if self.peek_at(1) == Some('{') {
                        buf.push('{');
                        self.pos += 2;
                    } else {
                        if !buf.is_empty() {
                            parts.push(StringPart::Text(std::mem::take(&mut buf)));
                        }
                        if let Some(part) = self.lex_interpolation() {
                            parts.push(part);
                        }
                    }
                }
                '}' => {
                    if self.peek_at(1) == Some('}') {
                        buf.push('}');
                        self.pos += 2;
                    } else {
                        self.diag(
                            "E0011",
                            self.pos,
                            self.pos + 1,
                            "a single `}` inside a string is invalid",
                            "write `}}` for a literal brace",
                        );
                        buf.push('}');
                        self.pos += 1;
                    }
                }
                '\r' => {
                    self.pos += 1;
                    if self.peek() == Some('\n') {
                        self.pos += 1;
                    }
                    buf.push('\n');
                }
                _ => {
                    buf.push(c);
                    self.pos += c.len_utf8();
                }
            }
        }
        if !buf.is_empty() || parts.is_empty() {
            parts.push(StringPart::Text(buf));
        }
        let span = self.span(start, self.pos);
        self.emit_token(Token {
            kind: TokenKind::StrLit,
            span,
            parts: Some(parts),
            char_value: None,
        });
    }

    /// Reads interpolation starting at `{`; advances `pos` past the closing `}`.
    fn lex_interpolation(&mut self) -> Option<StringPart> {
        let open = self.pos;
        let expr_start = self.pos + 1;
        let mut j = expr_start;
        let mut brace = 0i32;
        let mut paren = 0i32;
        let mut bracket = 0i32;
        loop {
            let c = match self.src[j..].chars().next() {
                Some(c) => c,
                None => {
                    self.diag(
                        "E0011",
                        open,
                        j,
                        "unterminated interpolation; add `}`",
                        "an interpolation has the form `{expression}`",
                    );
                    self.pos = self.src.len();
                    return None;
                }
            };
            match c {
                '"' => j = skip_nested_string(self.src, j + 1),
                '\'' => j = skip_nested_char(self.src, j + 1),
                '{' => {
                    brace += 1;
                    j += 1;
                }
                '}' => {
                    if brace == 0 && paren == 0 && bracket == 0 {
                        let raw = &self.src[expr_start..j];
                        let trimmed = raw.trim();
                        self.pos = j + 1;
                        if trimmed.is_empty() {
                            self.diag(
                                "E0011",
                                open,
                                j + 1,
                                "empty interpolation expression",
                                "write an expression inside `{expression}`; use `{{` for a literal `{`",
                            );
                            return None;
                        }
                        let off = raw.len() - raw.trim_start().len();
                        let span = self.span(expr_start + off, expr_start + off + trimmed.len());
                        return Some(StringPart::Interp {
                            expr: trimmed.to_string(),
                            span,
                            format_spec: None,
                        });
                    }
                    brace -= 1;
                    j += 1;
                }
                ':' if brace == 0 && paren == 0 && bracket == 0 => {
                    // `::` is a path separator inside the expression, not the
                    // start of a format specifier (`{Enum::Variant(x):>8}`).
                    if self.src[j + 1..].starts_with(':') {
                        j += 2;
                        continue;
                    }
                    let raw = &self.src[expr_start..j];
                    let trimmed = raw.trim();
                    let spec_start = j + 1;
                    let mut k = spec_start;
                    let mut closed = false;
                    loop {
                        match self.src[k..].chars().next() {
                            None => {
                                self.diag(
                                    "E0011",
                                    open,
                                    k,
                                    "unterminated interpolation format specifier; add `}`",
                                    "the format is `{expression:specifier}`",
                                );
                                break;
                            }
                            Some('}') => {
                                closed = true;
                                break;
                            }
                            Some(ch) => k += ch.len_utf8(),
                        }
                    }
                    self.pos = (k + 1).min(self.src.len());
                    if trimmed.is_empty() {
                        self.diag(
                            "E0011",
                            open,
                            self.pos,
                            "empty interpolation expression",
                            "write an expression inside `{expression}`",
                        );
                        return None;
                    }
                    let off = raw.len() - raw.trim_start().len();
                    let span = self.span(expr_start + off, expr_start + off + trimmed.len());
                    let spec = if closed {
                        Some(FormatSpec {
                            text: self.src[spec_start..k].to_string(),
                            span: self.span(spec_start, k),
                        })
                    } else {
                        None
                    };
                    return Some(StringPart::Interp {
                        expr: trimmed.to_string(),
                        span,
                        format_spec: spec,
                    });
                }
                '(' => {
                    paren += 1;
                    j += 1;
                }
                ')' => {
                    paren -= 1;
                    j += 1;
                }
                '[' => {
                    bracket += 1;
                    j += 1;
                }
                ']' => {
                    bracket -= 1;
                    j += 1;
                }
                '\\' => {
                    j += 1;
                    if let Some(ch) = self.src[j..].chars().next() {
                        j += ch.len_utf8();
                    }
                }
                _ => j += c.len_utf8(),
            }
        }
    }

    fn lex_raw_string(&mut self) {
        let start = self.pos;
        self.pos += 1; // 'r'
        let mut hashes = 0usize;
        while self.peek() == Some('#') {
            hashes += 1;
            self.pos += 1;
        }
        if self.peek() != Some('"') {
            self.diag(
                "E0008",
                start,
                self.pos,
                "ham dizgi a raw string has the form `r\"...\"` or `r###\"...\"###`",
                "`r` must be followed by `\"` or `#`",
            );
            let span = self.span(start, self.pos);
            self.emit_token(Token {
                kind: TokenKind::RawStrLit,
                span,
                parts: Some(vec![StringPart::Text(String::new())]),
                char_value: None,
            });
            return;
        }
        if hashes > MAX_RAW_HASHES {
            self.diag(
                "E0008",
                start,
                self.pos,
                format!("a raw string may use at most {MAX_RAW_HASHES} `#` characters"),
                "use fewer `#` characters",
            );
        }
        self.pos += 1; // '"'
        let content_start = self.pos;
        let mut close_pos: Option<usize> = None;
        loop {
            if self.pos >= self.src.len() {
                break;
            }
            if self.src.as_bytes()[self.pos] == b'"' {
                let mut k = self.pos + 1;
                let mut cnt = 0usize;
                while cnt < hashes && self.src.as_bytes().get(k) == Some(&b'#') {
                    k += 1;
                    cnt += 1;
                }
                if cnt == hashes {
                    close_pos = Some(self.pos);
                    self.pos = k;
                    break;
                }
            }
            let c = self.peek().unwrap();
            self.pos += c.len_utf8();
        }
        let content_end = close_pos.unwrap_or(self.pos);
        if close_pos.is_none() {
            self.diag(
                "E0008",
                start,
                self.pos,
                "unterminated raw string",
                "add the closing `\"` and the same number of `#` characters",
            );
        }
        let text = self.src[content_start..content_end].to_string();
        let span = self.span(start, self.pos);
        self.emit_token(Token {
            kind: TokenKind::RawStrLit,
            span,
            parts: Some(vec![StringPart::Text(text)]),
            char_value: None,
        });
    }

    /// Reads an escape sequence starting at `\` (emits a diagnostic if invalid).
    fn lex_escape(&mut self) -> Option<char> {
        let esc = self.pos;
        self.pos += 1;
        let c = match self.peek() {
            Some(c) => c,
            None => {
                self.diag(
                    "E0004",
                    esc,
                    self.pos,
                    "incomplete escape sequence",
                    "a backslash must be followed by an escape character",
                );
                return None;
            }
        };
        self.pos += c.len_utf8();
        match c {
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            '\\' => Some('\\'),
            '"' => Some('"'),
            '\'' => Some('\''),
            '0' => Some('\0'),
            '{' => Some('{'),
            '}' => Some('}'),
            'x' => {
                let hs = self.pos;
                let mut v: u32 = 0;
                let mut n = 0;
                while n < 2 {
                    match self.peek().and_then(|c| c.to_digit(16)) {
                        Some(d) => {
                            v = v * 16 + d;
                            self.pos += 1;
                            n += 1;
                        }
                        None => break,
                    }
                }
                if n < 2 {
                    self.diag(
                        "E0004",
                        esc,
                        self.pos.max(hs),
                        "expected two hex digits after `\\x`",
                        "example: `\\x41`",
                    );
                    None
                } else {
                    char::from_u32(v)
                }
            }
            'u' => {
                if self.peek() != Some('{') {
                    self.diag(
                        "E0004",
                        esc,
                        self.pos,
                        "expected `{...}` after `\\u`",
                        "example: `\\u{1F600}`",
                    );
                    return None;
                }
                self.pos += 1;
                let hs = self.pos;
                let mut v: u32 = 0;
                let mut n = 0;
                loop {
                    match self.peek() {
                        Some('}') => {
                            self.pos += 1;
                            break;
                        }
                        Some(ch) => match ch.to_digit(16) {
                            Some(d) if n < 6 => {
                                v = v * 16 + d;
                                n += 1;
                                self.pos += 1;
                            }
                            _ => {
                                self.diag(
                                    "E0004",
                                    hs,
                                    self.pos + ch.len_utf8(),
                                    "invalid Unicode escape",
                                    "1-6 hex digits: `\\u{1F600}`",
                                );
                                return None;
                            }
                        },
                        None => {
                            self.diag(
                                "E0004",
                                esc,
                                self.pos,
                                "unterminated `\\u{...}`",
                                "`}` ekleyin",
                            );
                            return None;
                        }
                    }
                }
                if n == 0 {
                    self.diag(
                        "E0004",
                        hs,
                        self.pos,
                        "`\\u{}` is empty; at least one hex digit is required",
                        "example: `\\u{41}`",
                    );
                    return None;
                }
                match char::from_u32(v) {
                    Some(ch) => Some(ch),
                    None => {
                        self.diag(
                            "E0004",
                            hs,
                            self.pos,
                            format!("invalid Unicode scalar value `{v:X}`"),
                            "use a valid scalar value (for example `\\u{1F600}`)",
                        );
                        None
                    }
                }
            }
            other => {
                self.diag(
                    "E0004",
                    esc,
                    self.pos,
                    format!("unknown escape sequence `\\{other}`"),
                    "valid escapes: `\\n \\r \\t \\\\ \\\" \\' \\0 \\xHH \\u{H...} \\{ \\}`",
                );
                None
            }
        }
    }

    fn lex_char_or_label(&mut self) {
        let start = self.pos;
        let rest = &self.src[start + 1..];
        let mut it = rest.chars();
        let c1 = match it.next() {
            Some(c) => c,
            None => {
                self.diag(
                    "E0005",
                    start,
                    start + 1,
                    "unterminated character literal",
                    "example: `'a'`",
                );
                self.pos = start + 1;
                self.emit(TokenKind::CharLit, start, self.pos);
                return;
            }
        };
        if c1 == '\\' {
            self.pos = start + 1;
            let ch = self.lex_escape();
            if self.peek() == Some('\'') {
                self.pos += 1;
                let span = self.span(start, self.pos);
                self.emit_token(Token {
                    kind: TokenKind::CharLit,
                    span,
                    parts: None,
                    char_value: ch,
                });
            } else {
                self.diag(
                    "E0005",
                    start,
                    self.pos,
                    "a character literal must be closed with `'`",
                    "example: `'\\n'`",
                );
                let span = self.span(start, self.pos);
                self.emit_token(Token {
                    kind: TokenKind::CharLit,
                    span,
                    parts: None,
                    char_value: ch,
                });
            }
            return;
        }
        let after = it.next();
        if after == Some('\'') {
            self.pos = start + 1 + c1.len_utf8() + 1;
            let span = self.span(start, self.pos);
            self.emit_token(Token {
                kind: TokenKind::CharLit,
                span,
                parts: None,
                char_value: Some(c1),
            });
            return;
        }
        if c1 == '\'' {
            self.diag(
                "E0005",
                start,
                start + 2,
                "empty character literal (`''`) is invalid",
                "write a single scalar value: `'a'`",
            );
            self.pos = start + 2;
            let span = self.span(start, self.pos);
            self.emit_token(Token {
                kind: TokenKind::CharLit,
                span,
                parts: None,
                char_value: None,
            });
            return;
        }
        if is_ident_start(c1) {
            // A label (`'dis`) or an invalid multi-scalar character literal (`'ab'`).
            let mut j = start + 1;
            while let Some(c) = self.src[j..].chars().next() {
                if is_ident_continue(c) {
                    j += c.len_utf8();
                } else {
                    break;
                }
            }
            if self.src[j..].starts_with('\'') {
                self.diag(
                    "E0005",
                    start,
                    j + 1,
                    "character literal contains more than one scalar value",
                    "write a single scalar value: `'a'`",
                );
                self.pos = j + 1;
                let span = self.span(start, self.pos);
                self.emit_token(Token {
                    kind: TokenKind::CharLit,
                    span,
                    parts: None,
                    char_value: None,
                });
            } else {
                self.pos = j;
                self.emit(TokenKind::Label, start, self.pos);
            }
            return;
        }
        // One scalar with no closing quote: for example, `'ab` or `'1`.
        let j = start + 1 + c1.len_utf8();
        self.diag(
            "E0005",
            start,
            j,
            "invalid character literal or label",
            "write `'a'` for a character and `'name:` for a label",
        );
        self.pos = j;
        let span = self.span(start, self.pos);
        self.emit_token(Token {
            kind: TokenKind::CharLit,
            span,
            parts: None,
            char_value: None,
        });
    }

    // ------------------------------------------------------- operators/punctuation

    fn lex_punct_or_error(&mut self) {
        let start = self.pos;
        let rest = &self.src[start..];
        let mut found: Option<(TokenKind, usize)> = None;
        for (text, kind) in PUNCT_TABLE {
            if rest.starts_with(text) {
                found = Some((*kind, text.len()));
                break;
            }
        }
        if let Some((kind, len)) = found {
            self.pos += len;
            self.emit(kind, start, self.pos);
            return;
        }
        let c = self.peek().unwrap();
        if c == '\0' {
            self.diag(
                "E0010",
                start,
                start + 1,
                "kaynakta NUL (U+0000) bulunamaz",
                "remove the NUL character",
            );
        } else if c.is_whitespace() {
            self.diag(
                "E0002",
                start,
                start + c.len_utf8(),
                format!(
                    "invalid whitespace character `U+{:04X}`; only space and tab are allowed",
                    c as u32
                ),
                "replace this character with a space or a tab",
            );
        } else {
            self.diag(
                "E0001",
                start,
                start + c.len_utf8(),
                format!("unrecognized character `{c}`"),
                "remove this character or write a valid Cantle token",
            );
        }
        self.pos += c.len_utf8();
    }
}

/// Operator and punctuation table, ordered by longest match first.
const PUNCT_TABLE: &[(&str, TokenKind)] = &[
    ("..=", TokenKind::DotDotEq),
    ("..<", TokenKind::DotDotLt),
    ("<<=", TokenKind::ShlEq),
    (">>=", TokenKind::ShrEq),
    ("..", TokenKind::DotDot),
    ("::", TokenKind::ColonColon),
    ("==", TokenKind::EqEq),
    ("!=", TokenKind::Ne),
    ("<=", TokenKind::Le),
    (">=", TokenKind::Ge),
    ("&&", TokenKind::AndAnd),
    ("||", TokenKind::OrOr),
    ("<<", TokenKind::Shl),
    (">>", TokenKind::Shr),
    ("+=", TokenKind::PlusEq),
    ("-=", TokenKind::MinusEq),
    ("*=", TokenKind::StarEq),
    ("/=", TokenKind::SlashEq),
    ("%=", TokenKind::PercentEq),
    ("&=", TokenKind::AmpEq),
    ("|=", TokenKind::PipeEq),
    ("^=", TokenKind::CaretEq),
    ("->", TokenKind::Arrow),
    ("=>", TokenKind::FatArrow),
    ("+", TokenKind::Plus),
    ("-", TokenKind::Minus),
    ("*", TokenKind::Star),
    ("/", TokenKind::Slash),
    ("%", TokenKind::Percent),
    ("=", TokenKind::Eq),
    ("<", TokenKind::Lt),
    (">", TokenKind::Gt),
    ("!", TokenKind::Bang),
    ("&", TokenKind::Amp),
    ("|", TokenKind::Pipe),
    ("^", TokenKind::Caret),
    ("~", TokenKind::Tilde),
    ("?", TokenKind::Question),
    ("@", TokenKind::At),
    (",", TokenKind::Comma),
    (":", TokenKind::Colon),
    (";", TokenKind::Semi),
    ("(", TokenKind::LParen),
    (")", TokenKind::RParen),
    ("[", TokenKind::LBracket),
    ("]", TokenKind::RBracket),
    ("{", TokenKind::LBrace),
    ("}", TokenKind::RBrace),
    (".", TokenKind::Dot),
];

/// Skips a nested string starting with `"`; returns the position after its closing quote.
fn skip_nested_string(src: &str, mut j: usize) -> usize {
    while j < src.len() {
        let c = src[j..].chars().next().unwrap();
        if c == '\\' {
            j += 1;
            if let Some(ch) = src[j..].chars().next() {
                j += ch.len_utf8();
            }
        } else if c == '"' {
            return j + 1;
        } else {
            j += c.len_utf8();
        }
    }
    j
}

/// Skips a nested character literal starting with `'`.
fn skip_nested_char(src: &str, mut j: usize) -> usize {
    let mut limit = 0;
    while j < src.len() && limit < 12 {
        let c = src[j..].chars().next().unwrap();
        if c == '\\' {
            j += 1;
            if let Some(ch) = src[j..].chars().next() {
                j += ch.len_utf8();
            }
        } else if c == '\'' {
            return j + 1;
        } else if c == '\n' {
            return j;
        } else {
            j += c.len_utf8();
        }
        limit += 1;
    }
    j
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        lex(src)
            .tokens
            .iter()
            .map(|t| t.kind)
            .filter(|k| *k != TokenKind::Eof)
            .collect()
    }

    fn texts(src: &str) -> Vec<String> {
        lex(src)
            .tokens
            .iter()
            .filter(|t| t.kind != TokenKind::Eof)
            .map(|t| t.text(src).to_string())
            .collect()
    }

    fn codes(src: &str) -> Vec<String> {
        lex(src).diagnostics.iter().map(|d| d.code.clone()).collect()
    }

    #[test]
    fn keywords_and_identifiers() {
        use TokenKind::*;
        let src = "fn main() { let ışık = Dikdörtgen; if x { } else { } }";
        let ks = kinds(src);
        assert_eq!(ks[0], KwFn);
        assert_eq!(ks[1], Ident);
        assert!(ks.contains(&KwLet));
        assert!(ks.contains(&KwIf));
        assert!(ks.contains(&KwElse));
        assert!(lex(src).diagnostics.is_empty());
        // `iff` is a single identifier.
        let r = lex("iff if f");
        assert_eq!(r.tokens[0].kind, Ident);
        assert_eq!(r.tokens[0].text("iff if f"), "iff");
    }

    #[test]
    fn turkish_identifiers_are_identifiers() {
        let src = "deger ışık Dikdörtgen Çıkış ğ ş ü ö ç İ";
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        for t in &r.tokens[..r.tokens.len() - 1] {
            assert_eq!(t.kind, TokenKind::Ident, "{}", t.text(src));
        }
    }

    #[test]
    fn numbers_and_suffixes() {
        use TokenKind::*;
        let r = lex("1 1_000 0xFF 0o17 0b1010 1u8 2i64 3.14 1e-3 2.5e10 1.5f32 3.9");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let ks: Vec<_> = r.tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            ks,
            vec![
                IntLit, IntLit, IntLit, IntLit, IntLit, IntLit, IntLit, FloatLit, FloatLit,
                FloatLit, FloatLit, FloatLit, Eof
            ]
        );
    }

    #[test]
    fn number_errors() {
        assert_eq!(codes("1_"), vec!["E0007"]);
        assert_eq!(codes("1__0"), vec!["E0007"]);
        assert_eq!(codes("0x_FF"), vec!["E0007"]);
        assert_eq!(codes("0x"), vec!["E0007"]);
        assert_eq!(codes("12abc"), vec!["E0007"]);
        assert_eq!(codes("1f32"), vec!["E0007"]);
        assert_eq!(codes("1.5i8"), vec!["E0007"]);
        assert!(codes("0xFF_FF 1_000 1e-3 0.5f64").is_empty());
    }

    #[test]
    fn range_and_tuple_index_lexing() {
        use TokenKind::*;
        assert_eq!(
            kinds("0..<10"),
            vec![IntLit, DotDotLt, IntLit]
        );
        assert_eq!(kinds("0..=9"), vec![IntLit, DotDotEq, IntLit]);
        assert_eq!(kinds("d.2"), vec![Ident, Dot, IntLit]);
        assert_eq!(kinds("a..b"), vec![Ident, DotDot, Ident]);
        assert_eq!(kinds("3.9.to_int()"), vec![FloatLit, Dot, Ident, LParen, RParen]);
    }

    #[test]
    fn string_interpolation_parts() {
        let src = r#""Merhaba, {ad}! Ondalık: {3.14159:>8.2} {{x}}""#;
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let tok = &r.tokens[0];
        assert_eq!(tok.kind, TokenKind::StrLit);
        let parts = tok.parts.as_ref().unwrap();
        match &parts[0] {
            StringPart::Text(t) => assert_eq!(t, "Merhaba, "),
            _ => panic!("the first part should be text"),
        }
        match &parts[1] {
            StringPart::Interp {
                expr,
                format_spec,
                span,
            } => {
                assert_eq!(expr, "ad");
                assert!(format_spec.is_none());
                assert_eq!(span.slice(src), "ad");
            }
            _ => panic!("the second part should be interpolation"),
        }
        match &parts[3] {
            StringPart::Interp {
                expr, format_spec, ..
            } => {
                assert_eq!(expr, "3.14159");
                assert_eq!(format_spec.as_ref().unwrap().text, ">8.2");
            }
            _ => panic!("expected formatted interpolation"),
        }
        match parts.last().unwrap() {
            StringPart::Text(t) => assert_eq!(t, " {x}"),
            _ => panic!("the last part should be text"),
        }
    }

    #[test]
    fn interpolation_with_struct_literal_and_named_args() {
        let src = r#""{orijin.uzaklik_kare(Nokta { x: 3.0, y: 4.0 })} {f(a: 1)}""#;
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let parts = r.tokens[0].parts.as_ref().unwrap();
        match &parts[0] {
            StringPart::Interp { expr, .. } => {
                assert_eq!(expr, "orijin.uzaklik_kare(Nokta { x: 3.0, y: 4.0 })")
            }
            _ => panic!(),
        }
        match &parts[2] {
            StringPart::Interp { expr, .. } => assert_eq!(expr, "f(a: 1)"),
            _ => panic!(),
        }
    }

    #[test]
    fn escapes_are_decoded() {
        let src = r#""a\nb\t\"c\" \{x\} \x41 \u{1F600}""#;
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let parts = r.tokens[0].parts.as_ref().unwrap();
        match &parts[0] {
            StringPart::Text(t) => assert_eq!(t, "a\nb\t\"c\" {x} A \u{1F600}"),
            _ => panic!(),
        }
    }

    #[test]
    fn string_errors() {
        assert_eq!(codes("\"kapanmadı"), vec!["E0003"]);
        assert_eq!(codes("\"tek } parantez\""), vec!["E0011"]);
        assert_eq!(codes(r#""\q""#), vec!["E0004"]);
        assert_eq!(codes(r#""\x4""#), vec!["E0004"]);
        // Unclosed nesting produces both E0011 and unterminated string E0003.
        assert_eq!(codes("\"a {b\""), vec!["E0011", "E0003"]);
    }

    #[test]
    fn raw_strings() {
        let src = r####"r#"printf("%d\n", x);"# r###"a "b" ### c"###"####;
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(r.tokens[0].kind, TokenKind::RawStrLit);
        match &r.tokens[0].parts.as_ref().unwrap()[0] {
            StringPart::Text(t) => assert_eq!(t, r#"printf("%d\n", x);"#),
            _ => panic!(),
        }
        match &r.tokens[1].parts.as_ref().unwrap()[0] {
            StringPart::Text(t) => assert_eq!(t, r#"a "b" ### c"#),
            _ => panic!(),
        }
        assert_eq!(codes("r#\"kapanmadı"), vec!["E0008"]);
        // `r` alone is an identifier.
        assert_eq!(kinds("r"), vec![TokenKind::Ident]);
    }

    #[test]
    fn chars_and_labels() {
        use TokenKind::*;
        let src = "'a' '\\n' '\\u{41}' 'dis: for x in y { break 'dis }";
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        assert_eq!(r.tokens[0].kind, CharLit);
        assert_eq!(r.tokens[0].char_value, Some('a'));
        assert_eq!(r.tokens[1].char_value, Some('\n'));
        assert_eq!(r.tokens[2].char_value, Some('A'));
        assert_eq!(r.tokens[3].kind, Label);
        assert_eq!(r.tokens[3].text(src), "'dis");
        assert_eq!(codes("''"), vec!["E0005"]);
        assert_eq!(codes("'ab'"), vec!["E0005"]);
    }

    #[test]
    fn comments_are_trivia_and_nested() {
        let src = "// satır\n/// doküman\n//! modül\n/* dış /* iç */ hâlâ */\nfn x() {}";
        let r = lex(src);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let kinds: Vec<_> = r.comments.iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            vec![
                CommentKind::Line,
                CommentKind::Doc,
                CommentKind::ModuleDoc,
                CommentKind::Block
            ]
        );
        // Comments do not produce tokens; the first real token is `fn`.
        let first = r.tokens.iter().find(|t| t.kind != TokenKind::NL).unwrap();
        assert_eq!(first.kind, TokenKind::KwFn);
        assert_eq!(codes("/* açık"), vec!["E0006"]);
    }

    #[test]
    fn semicolon_is_a_token_for_the_parser_to_reject() {
        assert_eq!(kinds("let a = 1;"), vec![TokenKind::KwLet, TokenKind::Ident, TokenKind::Eq, TokenKind::IntLit, TokenKind::Semi]);
    }

    #[test]
    fn newline_suppression_inside_parens_and_brackets() {
        use TokenKind::*;
        let ks = kinds("f(\n 1,\n 2\n)\n[1,\n 2]\n");
        let nl = ks.iter().filter(|k| **k == NL).count();
        assert!(nl >= 1 && nl <= 2, "only newlines outside expressions: {:?}", ks);
        let r = lex("f(\n 1,\n 2\n)");
        assert!(!r.tokens.iter().any(|t| t.kind == NL));
        let r = lex("[1,\n 2,\n]");
        assert!(!r.tokens.iter().any(|t| t.kind == NL));
    }

    #[test]
    fn newlines_inside_a_block_within_parens_are_kept() {
        // A closure body inside a call argument: statements are separated by newlines.
        let src = "f(|g| {\n a()\n b()\n})";
        let r = lex(src);
        // Suppress newlines after `{` and before `}`; keep the ones in between.
        assert_eq!(r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count(), 1);
        // Parenthesis-based suppression resumes after the block closes:
        // suppress the newline after `, 2` again, but keep the one inside the block.
        let r = lex("f({\n a()\n b()\n}, 2\n)");
        assert_eq!(r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count(), 1);
        // A newline before `}` is always suppressed.
        let r = lex("f({\n a()\n}, 2)");
        assert_eq!(r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count(), 0);
        let r = lex("f(\n 1,\n 2\n)");
        assert_eq!(r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count(), 0);
    }
    #[test]
    fn wildcard_import_star_does_not_continue_the_line() {
        let r = lex("use game.*\nfn f() {}\n");
        let ks: Vec<TokenKind> = r.tokens.iter().map(|t| t.kind).collect();
        assert!(ks.contains(&TokenKind::NL), "a newline should follow use game.*: {:?}", ks);
        // A real multiplication operator continues the line.
        let r = lex("let x = a *\n b");
        assert!(!r.tokens.iter().any(|t| t.kind == TokenKind::NL));
    }
    #[test]
    fn question_mark_does_not_continue_the_line() {
        let r = lex("let a = oku()?\nlet b = 2\n");
        let ks: Vec<TokenKind> = r.tokens.iter().map(|t| t.kind).collect();
        assert!(ks.contains(&TokenKind::NL), "{:?}", ks);
    }
    #[test]
    fn newline_after_continuation_tokens_is_suppressed() {
        let r = lex("let a = 1 +\n 2");
        assert!(!r.tokens.iter().any(|t| t.kind == TokenKind::NL));
        let r = lex("let a =\n 1");
        assert!(!r.tokens.iter().any(|t| t.kind == TokenKind::NL));
        let r = lex("x.\n foo()");
        assert!(!r.tokens.iter().any(|t| t.kind == TokenKind::NL));
        let r = lex("if a { b() }\nelse { c() }");
        assert!(!r.tokens.iter().any(|t| t.kind == TokenKind::NL));
    }

    #[test]
    fn newline_suppression_after_brace_and_before_close_brace() {
        let r = lex("{\n let a = 1\n a\n}");
        let nl_count = r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count();
        assert_eq!(nl_count, 1);
    }

    #[test]
    fn newline_is_emitted_between_statements() {
        let r = lex("let a = 1\nlet b = 2\n");
        let ks: Vec<_> = r.tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            ks,
            vec![
                TokenKind::KwLet,
                TokenKind::Ident,
                TokenKind::Eq,
                TokenKind::IntLit,
                TokenKind::NL,
                TokenKind::KwLet,
                TokenKind::Ident,
                TokenKind::Eq,
                TokenKind::IntLit,
                TokenKind::NL,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn question_mark_ends_a_statement() {
        let r = lex("let a = f()?\nlet b = 1");
        assert_eq!(
            r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count(),
            1
        );
    }

    #[test]
    fn block_comment_with_newline_counts_as_newline() {
        let r = lex("let a = 1 /* yorum\n satır */ let b = 2");
        assert_eq!(
            r.tokens.iter().filter(|t| t.kind == TokenKind::NL).count(),
            1
        );
    }

    #[test]
    fn invalid_characters_produce_diagnostics_without_panicking() {
        assert_eq!(codes("let a = 1 $ 2"), vec!["E0001"]);
        assert_eq!(codes("let\u{00a0}a = 1"), vec!["E0002"]);
        assert_eq!(codes("let a = 1\u{0000}"), vec!["E0010"]);
    }

    #[test]
    fn bom_is_skipped() {
        let r = lex("\u{feff}fn main() {}");
        assert_eq!(r.tokens[0].kind, TokenKind::KwFn);
        assert!(r.diagnostics.is_empty());
    }

    #[test]
    fn spans_are_absolute_in_lex_at() {
        let r = lex_at("ad + 1", 10);
        assert_eq!(r.tokens[0].span, Span::new(10, 12));
    }

    #[test]
    fn a_comment_after_slash_is_not_division() {
        let r = lex("a/*b*/c");
        assert_eq!(r.tokens[0].kind, TokenKind::Ident);
        assert_eq!(r.tokens[1].kind, TokenKind::Ident);
        assert_eq!(r.tokens[1].text("a/*b*/c"), "c");
        assert_eq!(r.comments.len(), 1);
    }

    #[test]
    fn token_texts_roundtrip() {
        let src = "fn f(x: Int) -> Int { x + 1 }";
        let joined: Vec<String> = texts(src);
        assert_eq!(joined[0], "fn");
        assert_eq!(joined.last().unwrap(), "}");
    }
}
