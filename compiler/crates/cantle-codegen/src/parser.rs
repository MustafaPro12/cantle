//! Recursive-descent parser for the native Cantle subset.
//!
//! Supported shape of a program:
//!
//! ```text
//! struct Point { x: Float, y: Float }
//! enum Shape { Circle(r: Float), Empty }
//! const NAME: Int = 10
//! var counter: Int = 0
//! fn add(a: Int, b: Int) -> Int { a + b }
//! fn main() { ... }
//! ```
//!
//! Statements are `let` / `var` bindings, assignments (to variables, fields,
//! array elements or `*pointer`), `if` / `else if` / `else`, `while`, `loop`,
//! `for ... in ...`, `break`, `continue`, `return`, and expression statements.
//! Semicolons are optional, like in the interpreted language. The last
//! expression of a block is the block's value, so `fn` bodies and `if`
//! expressions return values without an explicit `return`.
//!
//! The parser is only concerned with syntax: names of structs and enums are
//! kept as written and resolved by the code generator, which also type-checks
//! the program.

use crate::lexer::{lex, Tok, Token};
use crate::types::{EnumDecl, StructDecl, VariantDecl};
use crate::{Error, Pos};

/// A parsed program: its functions, constants, globals and type declarations,
/// in source order.
#[derive(Debug, Clone)]
pub struct Program {
    pub funcs: Vec<Func>,
    pub consts: Vec<ConstDecl>,
    /// Top-level `var` / `static` globals (mutable, in `.data` / `.bss`).
    pub globals: Vec<Global>,
    pub structs: Vec<StructDecl>,
    pub enums: Vec<EnumDecl>,
}

/// A top-level mutable global variable.
#[derive(Debug, Clone)]
pub struct Global {
    pub name: String,
    /// Declared type, or `None` when inferred from the initializer.
    pub ty: Option<Type>,
    pub init: Option<Expr>,
    pub pos: Pos,
}

/// A function definition.
#[derive(Debug, Clone)]
pub struct Func {
    pub name: String,
    pub params: Vec<String>,
    /// One type per parameter, in the same order as `params`.
    pub param_types: Vec<Type>,
    /// Whether each parameter was declared with `mut` (assignable).
    pub param_mut: Vec<bool>,
    /// The declared return type; `None` means `Int` (the default).
    pub ret: Option<Type>,
    pub body: Block,
    pub pos: Pos,
}

/// A top-level `const NAME: Type = expr` declaration.
#[derive(Debug, Clone)]
pub struct ConstDecl {
    pub name: String,
    pub ty: Option<Type>,
    pub expr: Expr,
    pub pos: Pos,
}

/// A `{ ... }` block: statements followed by an optional tail expression.
#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
}

/// A `for` loop's source: a range or a value to iterate over.
#[derive(Debug, Clone)]
pub enum ForIter {
    Range { start: Expr, end: Expr, inclusive: bool },
    Value(Expr),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let { name: String, mutable: bool, ty: Option<Type>, init: Option<Expr>, pos: Pos },
    Assign { target: Expr, op: AssignOp, value: Expr, pos: Pos },
    While { cond: Expr, body: Block, pos: Pos },
    Loop { body: Block, pos: Pos },
    For { name: String, iter: ForIter, body: Block, pos: Pos },
    Break(Pos),
    Continue(Pos),
    Return(Option<Expr>, Pos),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
    /// `&place`: the address of a variable, field, element or pointee.
    Addr,
    /// `*ptr`: the value a pointer points to.
    Deref,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

/// One argument of a call: positional, or `name: value` for struct literals
/// and enum constructors.
#[derive(Debug, Clone)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
}

/// A `match` arm.
#[derive(Debug, Clone)]
pub struct Arm {
    pub pattern: Pattern,
    pub body: Expr,
    pub pos: Pos,
}

/// A `match` pattern.
#[derive(Debug, Clone)]
pub enum Pattern {
    /// `_`
    Wildcard,
    /// A lowercase name: matches anything and binds the value.
    Binding(String),
    Int(i64),
    Bool(bool),
    Str(Vec<u8>),
    /// `Shape::Circle(r)` or `Circle(r)`; `fields` holds the payload patterns.
    Variant { enum_name: Option<String>, name: String, fields: Vec<Pattern>, pos: Pos },
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64, Pos),
    Float(f64, Pos),
    Bool(bool, Pos),
    Str(Vec<u8>, Pos),
    Var(String, Pos),
    Unary(UnOp, Box<Expr>, Pos),
    Binary(BinOp, Box<Expr>, Box<Expr>, Pos),
    /// `name(args)` — a function, intrinsic, cast, struct literal, enum
    /// constructor or (with `path`) a qualified enum variant.
    Call { name: String, path: Option<String>, args: Vec<Arg>, pos: Pos },
    /// `Shape::Variant` without a payload, used as a value.
    Path { enum_name: String, variant: String, pos: Pos },
    /// `recv.name(args)` — methods (`.len()`, `.to_int()`, ...).
    Method { recv: Box<Expr>, name: String, args: Vec<Arg>, pos: Pos },
    /// `base.name` — field access.
    Field { base: Box<Expr>, name: String, pos: Pos },
    /// `base[index]` — array or string indexing.
    Index { base: Box<Expr>, index: Box<Expr>, pos: Pos },
    ArrayLit(Vec<Expr>, Pos),
    /// `[value; len]`
    ArrayRepeat { value: Box<Expr>, len: Box<Expr>, pos: Pos },
    If { cond: Box<Expr>, then: Block, else_: Option<Box<Expr>>, pos: Pos },
    Block(Block, Pos),
    /// `start..<end`, `start..=end` or `start..end` (exclusive).
    Range { start: Box<Expr>, end: Box<Expr>, inclusive: bool, pos: Pos },
    Match { scrutinee: Box<Expr>, arms: Vec<Arm>, pos: Pos },
}

impl Expr {
    /// The source position the expression starts at.
    pub fn pos(&self) -> Pos {
        match self {
            Expr::Int(_, p)
            | Expr::Float(_, p)
            | Expr::Bool(_, p)
            | Expr::Str(_, p)
            | Expr::Var(_, p)
            | Expr::Unary(_, _, p)
            | Expr::Binary(_, _, _, p)
            | Expr::Call { pos: p, .. }
            | Expr::Path { pos: p, .. }
            | Expr::Method { pos: p, .. }
            | Expr::Field { pos: p, .. }
            | Expr::Index { pos: p, .. }
            | Expr::ArrayLit(_, p)
            | Expr::ArrayRepeat { pos: p, .. }
            | Expr::If { pos: p, .. }
            | Expr::Block(_, p)
            | Expr::Range { pos: p, .. }
            | Expr::Match { pos: p, .. } => *p,
        }
    }
}

/// A type name written in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Unit,
    Bool,
    Int,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Usize,
    Isize,
    Char,
    Float,
    String,
    /// A function pointer (`fn`), as produced by `&function_name`.
    Fn,
    /// A named type (struct, enum, or an unsupported interpreter type such as
    /// `List<Int>`); the code generator resolves it.
    Named(String),
    Ptr(Box<Type>),
    Array(Box<Type>, usize),
}

impl Type {
    /// Human-readable name used in diagnostics.
    pub fn display(&self) -> String {
        match self {
            Type::Unit => "()".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::Int => "Int".to_string(),
            Type::I8 => "i8".to_string(),
            Type::I16 => "i16".to_string(),
            Type::I32 => "i32".to_string(),
            Type::I64 => "i64".to_string(),
            Type::U8 => "u8".to_string(),
            Type::U16 => "u16".to_string(),
            Type::U32 => "u32".to_string(),
            Type::U64 => "u64".to_string(),
            Type::Usize => "usize".to_string(),
            Type::Isize => "isize".to_string(),
            Type::Char => "Char".to_string(),
            Type::Float => "Float".to_string(),
            Type::String => "String".to_string(),
            Type::Fn => "fn".to_string(),
            Type::Named(n) => n.clone(),
            Type::Ptr(inner) => format!("*{}", inner.display()),
            Type::Array(elem, n) => format!("[{}; {}]", elem.display(), n),
        }
    }
}

/// Maximum depth of the expression tree handed to the code generator, which
/// walks expressions (and drops them) recursively. Flat operator chains
/// (`a + b + c + ...`) build left-deep trees, so this bounds their length too.
const MAX_TREE_DEPTH: usize = 256;
/// Maximum nesting of expressions and blocks while parsing. Deeper input is
/// rejected with a diagnostic instead of exhausting the native stack.
const MAX_NESTING: usize = 256;

/// Parses a whole source file.
pub fn parse_program(src: &str) -> Result<Program, Error> {
    let toks = lex(src)?;
    let mut p = Parser { toks, i: 0, depth: 0, no_struct_lit: false };
    p.program()
}

fn too_complex(pos: Pos) -> Error {
    Error::new(
        format!(
            "expression is too complex: it nests more than {} levels deep; split it up with `let` bindings or a loop",
            MAX_TREE_DEPTH
        ),
        pos,
    )
}

struct Parser {
    toks: Vec<Token>,
    i: usize,
    depth: usize,
    /// True while parsing an expression that is followed by a block (`if`,
    /// `while`, `for`, `match` headers): there `Name {` starts the block, not
    /// a struct literal. Parentheses, brackets, call arguments and block
    /// bodies reset it.
    no_struct_lit: bool,
}

impl Parser {
    /// Counts one level of recursion; fails cleanly past [`MAX_NESTING`].
    fn enter(&mut self) -> Result<(), Error> {
        if self.depth >= MAX_NESTING {
            return Err(Error::new(
                format!("expression or block is nested too deeply (the limit is {} levels)", MAX_NESTING),
                self.pos(),
            ));
        }
        self.depth += 1;
        Ok(())
    }
    /// Parses an expression that is followed by a `{` block. A struct literal
    /// needs parentheses there (`if (Point { x: 1, y: 2 }).x == 1 { ... }`).
    fn header_expr(&mut self) -> Result<(Expr, usize), Error> {
        let saved = self.no_struct_lit;
        self.no_struct_lit = true;
        let r = self.expr();
        self.no_struct_lit = saved;
        r
    }

    fn tok(&self) -> &Tok {
        &self.toks[self.i.min(self.toks.len() - 1)].tok
    }

    fn tok_at(&self, n: usize) -> &Tok {
        &self.toks[(self.i + n).min(self.toks.len() - 1)].tok
    }

    fn pos(&self) -> Pos {
        self.toks[self.i.min(self.toks.len() - 1)].pos
    }

    fn advance(&mut self) -> Tok {
        let t = self.tok().clone();
        if self.i < self.toks.len() - 1 {
            self.i += 1;
        }
        t
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.tok(), Tok::Ident(s) if s == kw)
    }

    fn is_punct(&self, p: &str) -> bool {
        matches!(self.tok(), Tok::Punct(s) if *s == p)
    }

    fn eat_punct(&mut self, p: &str) -> bool {
        if self.is_punct(p) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, p: &str) -> Result<(), Error> {
        if self.eat_punct(p) {
            Ok(())
        } else {
            Err(Error::new(format!("expected `{}`, found {}", p, self.describe()), self.pos()))
        }
    }

    fn describe(&self) -> String {
        match self.tok() {
            Tok::Ident(s) => format!("`{}`", s),
            Tok::Int(v) => format!("`{}`", v),
            Tok::Float(v) => format!("`{}`", v),
            Tok::Str(_) => "a string literal".to_string(),
            Tok::Punct(p) => format!("`{}`", p),
            Tok::Eof => "end of file".to_string(),
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<String, Error> {
        match self.tok().clone() {
            Tok::Ident(s) if !is_keyword(&s) => {
                self.advance();
                Ok(s)
            }
            _ => Err(Error::new(format!("expected {}, found {}", what, self.describe()), self.pos())),
        }
    }

    /// Parses a type annotation.
    fn ty(&mut self) -> Result<Type, Error> {
        let pos = self.pos();
        if self.eat_punct("*") {
            self.eat_kw("mut");
            let inner = self.ty()?;
            return Ok(Type::Ptr(Box::new(inner)));
        }
        if self.eat_punct("[") {
            let elem = self.ty()?;
            self.expect_punct(";")?;
            let n = self.type_int()?;
            self.expect_punct("]")?;
            return Ok(Type::Array(Box::new(elem), n));
        }
        if self.eat_punct("(") {
            self.expect_punct(")")?;
            return Ok(Type::Unit);
        }
        // `fn` is a keyword; it names the type of a function pointer.
        if let Tok::Ident(s) = self.tok().clone() {
            if s == "fn" {
                self.advance();
                return Ok(Type::Fn);
            }
        }
        let name = match self.tok().clone() {
            Tok::Ident(s) if !is_keyword(&s) => {
                self.advance();
                s
            }
            _ => return Err(Error::new(format!("expected a type, found {}", self.describe()), pos)),
        };
        // Generic arguments: `Array<T, N>` is understood; other generic types
        // (`List<Int>`, `Map<String, Any>`) are kept by name and rejected by
        // the code generator with a clear message.
        if self.is_punct("<") {
            if name == "Array" {
                self.advance();
                let elem = self.ty()?;
                self.expect_punct(",")?;
                let n = self.type_int()?;
                self.close_angle()?;
                return Ok(Type::Array(Box::new(elem), n));
            }
            self.skip_generic_args()?;
            return Ok(Type::Named(name));
        }
        Ok(match name.as_str() {
            "Unit" => Type::Unit,
            "Bool" => Type::Bool,
            "Int" | "Int64" | "i64" => Type::Int,
            "Int8" | "i8" => Type::I8,
            "Int16" | "i16" => Type::I16,
            "Int32" | "i32" => Type::I32,
            "UInt8" | "u8" => Type::U8,
            "UInt16" | "u16" => Type::U16,
            "UInt32" | "u32" => Type::U32,
            "UInt64" | "u64" => Type::U64,
            "usize" | "USize" => Type::Usize,
            "isize" | "ISize" => Type::Isize,
            "Char" | "char" => Type::Char,
            "Float" | "f64" => Type::Float,
            "String" => Type::String,
            "Fn" => Type::Fn,
            other => Type::Named(other.to_string()),
        })
    }

    /// Consumes a closing `>` of a generic argument list (also accepting `>>`
    /// when the lexer merged two closing brackets).
    fn close_angle(&mut self) -> Result<(), Error> {
        if self.eat_punct(">") {
            return Ok(());
        }
        Err(Error::new(format!("expected `>`, found {}", self.describe()), self.pos()))
    }

    /// Skips `< ... >` after a generic type name; `>>` closes two levels.
    fn skip_generic_args(&mut self) -> Result<(), Error> {
        self.expect_punct("<")?;
        let mut depth = 1i32;
        loop {
            match self.tok().clone() {
                Tok::Punct(p) if p == "<" => {
                    depth += 1;
                    self.advance();
                }
                Tok::Punct(p) if p == ">" => {
                    depth -= 1;
                    self.advance();
                }
                Tok::Punct(p) if p == ">>" => {
                    depth -= 2;
                    self.advance();
                }
                Tok::Punct(p) if p == "," => {
                    self.advance();
                }
                Tok::Ident(s) if !is_keyword(&s) => {
                    self.advance();
                }
                _ => {
                    return Err(Error::new(
                        format!("unterminated generic type argument, found {}", self.describe()),
                        self.pos(),
                    ));
                }
            }
            if depth <= 0 {
                break;
            }
        }
        Ok(())
    }

    /// An integer constant in a type position (`[u8; 256]`).
    fn type_int(&mut self) -> Result<usize, Error> {
        match self.tok().clone() {
            Tok::Int(v) if v >= 0 => {
                self.advance();
                Ok(v as usize)
            }
            _ => Err(Error::new(format!("expected a non-negative integer, found {}", self.describe()), self.pos())),
        }
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn program(&mut self) -> Result<Program, Error> {
        let mut funcs = Vec::new();
        let mut consts = Vec::new();
        let mut globals = Vec::new();
        let mut structs = Vec::new();
        let mut enums = Vec::new();
        loop {
            if matches!(self.tok(), Tok::Eof) {
                break;
            }
            let pos = self.pos();
            // `pub` is accepted on top-level items and has no effect here.
            if self.is_kw("pub") {
                self.advance();
            }
            if self.is_kw("fn") {
                funcs.push(self.func()?);
            } else if self.is_kw("const") {
                consts.push(self.const_decl()?);
            } else if self.is_kw("var") || self.is_kw("static") {
                self.advance();
                let name = self.expect_ident("a global variable name")?;
                let ty = if self.eat_punct(":") { Some(self.ty()?) } else { None };
                let init = if self.eat_punct("=") { Some(self.expr()?.0) } else { None };
                self.eat_punct(";");
                globals.push(Global { name, ty, init, pos });
            } else if self.is_kw("struct") {
                structs.push(self.struct_decl()?);
            } else if self.is_kw("enum") {
                enums.push(self.enum_decl()?);
            } else if self.is_kw("let") {
                return Err(Error::new(
                    "top-level `let` is not supported in native builds; use `const` for a constant or `var` for a global variable",
                    pos,
                ));
            } else {
                let name = match self.tok() {
                    Tok::Ident(s) => s.clone(),
                    _ => String::new(),
                };
                let hint = match name.as_str() {
                    "use" | "import" => {
                        "`use` is not supported in native builds: the native backend compiles a single file, without packages"
                    }
                    "impl" | "interface" | "trait" | "test" | "bench" | "type" | "mod" | "extern" => {
                        "only `fn`, `const`, `var`, `struct` and `enum` declarations are supported at the top level of a native build"
                    }
                    _ => "expected `fn`, `const`, `var`, `struct` or `enum` at the top level",
                };
                return Err(Error::new(hint, pos));
            }
        }
        Ok(Program { funcs, consts, globals, structs, enums })
    }

    /// `struct Name { field: Type, ... }`
    fn struct_decl(&mut self) -> Result<StructDecl, Error> {
        let pos = self.pos();
        self.advance(); // `struct`
        let name = self.expect_ident("a struct name")?;
        self.expect_punct("{")?;
        let mut fields = Vec::new();
        loop {
            if self.eat_punct("}") {
                break;
            }
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated struct body: `{` is never closed", pos));
            }
            let fpos = self.pos();
            let fname = self.expect_ident("a field name")?;
            self.expect_punct(":")?;
            let fty = to_semantic(&self.ty()?);
            if fname.starts_with("__") {
                return Err(Error::new(format!("field name `{}` is reserved: names starting with `__` are for intrinsics", fname), fpos));
            }
            fields.push((fname, fty));
            if !self.eat_punct(",") {
                // A field may also be ended by a newline without a comma.
                if !self.is_punct("}") && !matches!(self.tok(), Tok::Ident(_)) {
                    return Err(Error::new(format!("expected `,` or `}}` after a field, found {}", self.describe()), self.pos()));
                }
            }
        }
        self.eat_punct(";");
        Ok(StructDecl { name, fields, pos })
    }

    /// `enum Name { Variant, Variant(Type), Variant(name: Type) }`
    fn enum_decl(&mut self) -> Result<EnumDecl, Error> {
        let pos = self.pos();
        self.advance(); // `enum`
        let name = self.expect_ident("an enum name")?;
        self.expect_punct("{")?;
        let mut variants = Vec::new();
        loop {
            if self.eat_punct("}") {
                break;
            }
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated enum body: `{` is never closed", pos));
            }
            let vpos = self.pos();
            let vname = self.expect_ident("a variant name")?;
            let mut fields = Vec::new();
            if self.eat_punct("(") {
                let mut idx = 0usize;
                while !self.is_punct(")") {
                    if matches!(self.tok(), Tok::Eof) {
                        return Err(Error::new("unterminated variant payload: `(` is never closed", vpos));
                    }
                    // `name: Type` or just `Type`.
                    let named = matches!(self.tok(), Tok::Ident(_)) && matches!(self.tok_at(1), Tok::Punct(p) if *p == ":");
                    let fname = if named {
                        let n = self.expect_ident("a field name")?;
                        self.advance(); // `:`
                        n
                    } else {
                        let n = format!("_{}", idx);
                        idx += 1;
                        n
                    };
                    let fty = to_semantic(&self.ty()?);
                    fields.push((fname, fty));
                    if !self.eat_punct(",") {
                        break;
                    }
                }
                self.expect_punct(")")?;
            }
            variants.push(VariantDecl { name: vname, fields, pos: vpos });
            if !self.eat_punct(",") {
                if !self.is_punct("}") && !matches!(self.tok(), Tok::Ident(_)) {
                    return Err(Error::new(format!("expected `,` or `}}` after a variant, found {}", self.describe()), self.pos()));
                }
            }
        }
        self.eat_punct(";");
        Ok(EnumDecl { name, variants, pos })
    }

    fn func(&mut self) -> Result<Func, Error> {
        let pos = self.pos();
        self.advance(); // `fn`
        let name = self.expect_ident("a function name")?;
        self.expect_punct("(")?;
        let mut params = Vec::new();
        let mut param_types = Vec::new();
        let mut param_mut = Vec::new();
        while !self.is_punct(")") {
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated parameter list: `(` is never closed", pos));
            }
            // `inout`, `mut` and `shared` parameters may be assigned to.
            let mut is_mut = false;
            while self.is_kw("inout") || self.is_kw("mut") || self.is_kw("shared") {
                is_mut = true;
                self.advance();
            }
            let p = self.expect_ident("a parameter name")?;
            let pty = if self.eat_punct(":") { self.ty()? } else { Type::Int };
            params.push(p);
            param_types.push(pty);
            param_mut.push(is_mut);
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_punct(")")?;
        let ret = if self.eat_punct("->") { Some(self.ty()?) } else { None };
        let (body, _) = self.block()?;
        Ok(Func { name, params, param_types, param_mut, ret, body, pos })
    }

    fn const_decl(&mut self) -> Result<ConstDecl, Error> {
        let pos = self.pos();
        self.advance(); // `const`
        let name = self.expect_ident("a constant name")?;
        let ty = if self.eat_punct(":") { Some(self.ty()?) } else { None };
        self.expect_punct("=")?;
        let expr = self.expr()?.0;
        self.eat_punct(";");
        Ok(ConstDecl { name, ty, expr, pos })
    }

    fn block(&mut self) -> Result<(Block, usize), Error> {
        self.enter()?;
        let r = self.block_inner();
        self.depth -= 1;
        r
    }

    /// Parses a block and returns it with the depth of the deepest expression
    /// inside it (the block itself counts as one level).
    fn block_inner(&mut self) -> Result<(Block, usize), Error> {
        let start = self.pos();
        self.expect_punct("{")?;
        let mut stmts = Vec::new();
        let mut tail = None;
        let mut max_d = 0usize;
        loop {
            if self.is_punct("}") {
                self.advance();
                break;
            }
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated block: `{` is never closed", start));
            }
            if self.eat_punct(";") {
                continue;
            }
            if self.is_kw("let") || self.is_kw("var") {
                let mutable = self.is_kw("var");
                let lpos = self.pos();
                self.advance();
                if self.is_punct("(") {
                    return Err(Error::new(
                        "destructuring bindings are not supported in native builds; declare one variable per `let`",
                        self.pos(),
                    ));
                }
                let name = self.expect_ident("a variable name")?;
                let ty = if self.eat_punct(":") { Some(self.ty()?) } else { None };
                let init = if self.eat_punct("=") {
                    let (e, d) = self.expr()?;
                    max_d = max_d.max(d + 1);
                    Some(e)
                } else {
                    None
                };
                self.eat_punct(";");
                stmts.push(Stmt::Let { name, mutable, ty, init, pos: lpos });
                continue;
            }
            if self.is_kw("while") {
                let wpos = self.pos();
                self.advance();
                let (cond, cd) = self.header_expr()?;
                let (body, bd) = self.block()?;
                max_d = max_d.max(cd + 1).max(bd + 1);
                stmts.push(Stmt::While { cond, body, pos: wpos });
                continue;
            }
            if self.is_kw("loop") {
                let lpos = self.pos();
                self.advance();
                let (body, bd) = self.block()?;
                max_d = max_d.max(bd + 1);
                stmts.push(Stmt::Loop { body, pos: lpos });
                continue;
            }
            if self.is_kw("for") {
                let fpos = self.pos();
                self.advance();
                let name = self.expect_ident("a loop variable name")?;
                if !self.eat_kw("in") {
                    return Err(Error::new(
                        format!("expected `in` after the loop variable, found {}", self.describe()),
                        self.pos(),
                    ));
                }
                let (it, id) = self.header_expr()?;
                let iter = match it {
                    Expr::Range { start, end, inclusive, .. } => {
                        ForIter::Range { start: *start, end: *end, inclusive }
                    }
                    other => ForIter::Value(other),
                };
                let (body, bd) = self.block()?;
                max_d = max_d.max(id + 1).max(bd + 1);
                stmts.push(Stmt::For { name, iter, body, pos: fpos });
                continue;
            }
            if self.is_kw("break") {
                let bpos = self.pos();
                self.advance();
                self.eat_punct(";");
                stmts.push(Stmt::Break(bpos));
                continue;
            }
            if self.is_kw("continue") {
                let cpos = self.pos();
                self.advance();
                self.eat_punct(";");
                stmts.push(Stmt::Continue(cpos));
                continue;
            }
            if self.is_kw("return") {
                let rpos = self.pos();
                self.advance();
                // `return` takes the expression that follows on the same line;
                // a bare `return` ends the statement.
                let value = if !self.is_punct("}") && !matches!(self.tok(), Tok::Eof) && self.pos().line == rpos.line
                {
                    let (e, d) = self.expr()?;
                    max_d = max_d.max(d + 1);
                    Some(e)
                } else {
                    None
                };
                self.eat_punct(";");
                stmts.push(Stmt::Return(value, rpos));
                continue;
            }
            // An expression, or an assignment when an assignment operator
            // follows the target (`x = v`, `p.x += v`, `a[i] = v`, `*p = v`).
            let (e, d) = self.expr()?;
            max_d = max_d.max(d + 1);
            if let Tok::Punct(p) = self.tok().clone() {
                if let Some(aop) = assign_op(p) {
                    let apos = self.pos();
                    self.advance();
                    let (value, vd) = self.expr()?;
                    max_d = max_d.max(vd + 1);
                    self.eat_punct(";");
                    stmts.push(Stmt::Assign { target: e, op: aop, value, pos: apos });
                    continue;
                }
            }
            if self.eat_punct(";") {
                stmts.push(Stmt::Expr(e));
            } else if self.is_punct("}") {
                tail = Some(Box::new(e));
                self.advance();
                break;
            } else {
                stmts.push(Stmt::Expr(e));
            }
        }
        Ok((Block { stmts, tail }, max_d + 1))
    }

    fn expr(&mut self) -> Result<(Expr, usize), Error> {
        self.enter()?;
        let r = self.expr_inner();
        self.depth -= 1;
        r
    }

    /// An expression, including ranges (`a..<b`, `a..=b`, `a..b`), which have
    /// the lowest precedence and do not associate.
    fn expr_inner(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        let (lhs, ld) = self.binary(1)?;
        if let Tok::Punct(p) = self.tok().clone() {
            let inclusive = match p {
                "..<" => Some(false),
                "..=" => Some(true),
                ".." => Some(false),
                _ => None,
            };
            if let Some(inclusive) = inclusive {
                self.advance();
                let (rhs, rd) = self.binary(1)?;
                let d = ld.max(rd) + 1;
                if d > MAX_TREE_DEPTH {
                    return Err(too_complex(pos));
                }
                return Ok((
                    Expr::Range { start: Box::new(lhs), end: Box::new(rhs), inclusive, pos },
                    d,
                ));
            }
        }
        Ok((lhs, ld))
    }

    fn binary(&mut self, min_prec: u8) -> Result<(Expr, usize), Error> {
        let (mut lhs, mut lhs_d) = self.unary()?;
        loop {
            let (op, prec) = match self.tok() {
                Tok::Punct(p) => match bin_op(p) {
                    Some((op, prec)) => (op, prec),
                    None => break,
                },
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            let pos = self.pos();
            self.advance();
            let (rhs, rhs_d) = self.binary(prec + 1)?;
            let d = lhs_d.max(rhs_d) + 1;
            if d > MAX_TREE_DEPTH {
                return Err(too_complex(pos));
            }
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs), pos);
            lhs_d = d;
        }
        Ok((lhs, lhs_d))
    }

    fn unary(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        let op = match self.tok() {
            Tok::Punct(p) if *p == "-" => Some(UnOp::Neg),
            Tok::Punct(p) if *p == "!" => Some(UnOp::Not),
            Tok::Punct(p) if *p == "~" => Some(UnOp::BitNot),
            Tok::Punct(p) if *p == "&" => Some(UnOp::Addr),
            Tok::Punct(p) if *p == "*" => Some(UnOp::Deref),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            self.enter()?;
            let inner = self.unary();
            self.depth -= 1;
            let (inner, d) = inner?;
            if op == UnOp::Addr
                && !matches!(
                    inner,
                    Expr::Var(_, _) | Expr::Field { .. } | Expr::Index { .. } | Expr::Unary(UnOp::Deref, _, _)
                )
            {
                return Err(Error::new(
                    "`&` needs a place: write `&name`, `&value.field`, `&array[i]` or `&*pointer`",
                    pos,
                ));
            }
            if d + 1 > MAX_TREE_DEPTH {
                return Err(too_complex(pos));
            }
            return Ok((Expr::Unary(op, Box::new(inner), pos), d + 1));
        }
        self.postfix()
    }

    /// Primary expression followed by any number of `.field`, `.method(...)`,
    /// `[index]` and `(...)` call suffixes.
    fn postfix(&mut self) -> Result<(Expr, usize), Error> {
        let (mut e, mut d) = self.primary()?;
        loop {
            if self.is_punct(".") {
                let dotpos = self.pos();
                self.advance();
                let name = self.expect_ident("a field or method name")?;
                if self.is_punct("(") {
                    let (args, ad) = self.call_args()?;
                    e = Expr::Method { recv: Box::new(e), name, args, pos: dotpos };
                    d = d.max(ad) + 1;
                } else {
                    e = Expr::Field { base: Box::new(e), name, pos: dotpos };
                    d += 1;
                }
                if d > MAX_TREE_DEPTH {
                    return Err(too_complex(dotpos));
                }
                continue;
            }
            if self.is_punct("[") {
                let bpos = self.pos();
                self.advance();
                let (idx, id) = self.expr()?;
                self.expect_punct("]")?;
                e = Expr::Index { base: Box::new(e), index: Box::new(idx), pos: bpos };
                d = d.max(id) + 1;
                if d > MAX_TREE_DEPTH {
                    return Err(too_complex(bpos));
                }
                continue;
            }
            if self.is_punct("(") {
                let cpos = e.pos();
                match &e {
                    Expr::Var(name, _) => {
                        let name = name.clone();
                        let (args, ad) = self.call_args()?;
                        d = d.max(ad) + 1;
                        e = Expr::Call { name, path: None, args, pos: cpos };
                    }
                    Expr::Path { enum_name, variant, .. } => {
                        let (en, v) = (enum_name.clone(), variant.clone());
                        let (args, ad) = self.call_args()?;
                        d = d.max(ad) + 1;
                        e = Expr::Call { name: v, path: Some(en), args, pos: cpos };
                    }
                    _ => {
                        return Err(Error::new(
                            "only named functions, struct literals and enum variants can be called in native builds",
                            self.pos(),
                        ))
                    }
                }
                if d > MAX_TREE_DEPTH {
                    return Err(too_complex(cpos));
                }
                continue;
            }
            break;
        }
        Ok((e, d))
    }

    fn call_args(&mut self) -> Result<(Vec<Arg>, usize), Error> {
        let start = self.pos();
        self.expect_punct("(")?;
        let saved_flag = self.no_struct_lit;
        self.no_struct_lit = false;
        let r = self.call_args_inner(start);
        self.no_struct_lit = saved_flag;
        r
    }

    fn call_args_inner(&mut self, start: Pos) -> Result<(Vec<Arg>, usize), Error> {
        let mut args = Vec::new();
        let mut max_d = 0usize;
        while !self.is_punct(")") {
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated argument list: `(` is never closed", start));
            }
            let name = if matches!(self.tok(), Tok::Ident(_))
                && matches!(self.tok_at(1), Tok::Punct(p) if *p == ":")
            {
                let n = self.expect_ident("an argument name")?;
                self.advance();
                Some(n)
            } else {
                None
            };
            let (v, d) = self.expr()?;
            max_d = max_d.max(d);
            args.push(Arg { name, value: v });
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_punct(")")?;
        Ok((args, max_d))
    }

    fn primary(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        match self.tok().clone() {
            Tok::Int(v) => {
                self.advance();
                Ok((Expr::Int(v, pos), 1))
            }
            Tok::Float(v) => {
                self.advance();
                Ok((Expr::Float(v, pos), 1))
            }
            Tok::Str(s) => {
                self.advance();
                Ok((Expr::Str(s, pos), 1))
            }
            Tok::Punct(p) if p == "(" => {
                self.advance();
                let saved_flag = self.no_struct_lit;
                self.no_struct_lit = false;
                let r = self.expr();
                self.no_struct_lit = saved_flag;
                let e = r?;
                self.expect_punct(")")?;
                Ok(e)
            }
            Tok::Punct(p) if p == "[" => {
                self.advance();
                let saved_flag = self.no_struct_lit;
                self.no_struct_lit = false;
                let r = self.primary_array(pos);
                self.no_struct_lit = saved_flag;
                r
            }
            Tok::Punct(p) if p == "{" => {
                Err(Error::new("a block is not an expression here; write `if`, `match` or a function call", pos))
            }
            Tok::Punct(p) if p == "}" => Err(Error::new("unexpected `}`", pos)),
            Tok::Ident(name) => match name.as_str() {
                "true" => {
                    self.advance();
                    Ok((Expr::Bool(true, pos), 1))
                }
                "false" => {
                    self.advance();
                    Ok((Expr::Bool(false, pos), 1))
                }
                "if" => self.if_expr(),
                "match" => self.match_expr(),
                "loop" => Err(Error::new("`loop` is only supported as a statement in native builds", pos)),
                "fn" => Err(Error::new("nested functions are not supported in native builds", pos)),
                "let" | "var" | "while" | "for" | "return" | "break" | "continue" | "else" | "const"
                | "pub" | "in" | "struct" | "enum" => Err(Error::new(format!("unexpected keyword `{}`", name), pos)),
                _ => {
                    self.advance();
                    if self.eat_punct("::") {
                        let variant = self.expect_ident("a variant name")?;
                        Ok((Expr::Path { enum_name: name, variant, pos }, 1))
                    } else if !self.no_struct_lit && self.is_punct("{") {
                        // `Name { field: value, ... }` — struct literal.
                        let (args, ad) = self.struct_lit_fields()?;
                        let d = ad + 1;
                        if d > MAX_TREE_DEPTH {
                            return Err(too_complex(pos));
                        }
                        Ok((Expr::Call { name, path: None, args, pos }, d))
                    } else {
                        Ok((Expr::Var(name, pos), 1))
                    }
                }
            },
            _ => Err(Error::new(format!("expected an expression, found {}", self.describe()), pos)),
        }
    }

    /// Parses `{ field: value, ... }` after a struct name. Fields may also be
    /// written in shorthand (`Point { x, y }`). The opening `{` is current.
    fn struct_lit_fields(&mut self) -> Result<(Vec<Arg>, usize), Error> {
        let start = self.pos();
        self.expect_punct("{")?;
        let saved_flag = self.no_struct_lit;
        self.no_struct_lit = false;
        let r = self.struct_lit_fields_inner(start);
        self.no_struct_lit = saved_flag;
        r
    }

    fn struct_lit_fields_inner(&mut self, start: Pos) -> Result<(Vec<Arg>, usize), Error> {
        let mut args = Vec::new();
        let mut max_d = 0usize;
        while !self.is_punct("}") {
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated struct literal: `{` is never closed", start));
            }
            let fpos = self.pos();
            let name = self.expect_ident("a field name")?;
            if self.eat_punct(":") {
                let (v, d) = self.expr()?;
                max_d = max_d.max(d);
                args.push(Arg { name: Some(name), value: v });
            } else {
                // Shorthand: `Point { x }` means `Point { x: x }`.
                args.push(Arg { name: Some(name.clone()), value: Expr::Var(name, fpos) });
            }
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_punct("}")?;
        Ok((args, max_d))
    }

    /// Parses an array literal after its opening `[` has been consumed.
    fn primary_array(&mut self, pos: Pos) -> Result<(Expr, usize), Error> {
        if self.eat_punct("]") {
            return Ok((Expr::ArrayLit(Vec::new(), pos), 1));
        }
        let (first, mut max_d) = self.expr()?;
        if self.eat_punct(";") {
            let (len, ld) = self.expr()?;
            self.expect_punct("]")?;
            let d = max_d.max(ld) + 1;
            if d > MAX_TREE_DEPTH {
                return Err(too_complex(pos));
            }
            return Ok((Expr::ArrayRepeat { value: Box::new(first), len: Box::new(len), pos }, d));
        }
        let mut items = vec![first];
        while self.eat_punct(",") {
            if self.is_punct("]") {
                break;
            }
            let (e, d) = self.expr()?;
            max_d = max_d.max(d);
            items.push(e);
        }
        self.expect_punct("]")?;
        let d = max_d + 1;
        if d > MAX_TREE_DEPTH {
            return Err(too_complex(pos));
        }
        Ok((Expr::ArrayLit(items, pos), d))
    }

    fn if_expr(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        self.enter()?;
        let r = self.if_expr_inner(pos);
        self.depth -= 1;
        r
    }

    fn if_expr_inner(&mut self, pos: Pos) -> Result<(Expr, usize), Error> {
        self.advance(); // `if`
        let (cond, cd) = self.header_expr()?;
        let (then, td) = self.block()?;
        let (else_, ed) = if self.is_kw("else") {
            self.advance();
            if self.is_kw("if") {
                let (e, d) = self.if_expr()?;
                (Some(Box::new(e)), d)
            } else {
                let bpos = self.pos();
                let (b, bd) = self.block()?;
                (Some(Box::new(Expr::Block(b, bpos))), bd + 1)
            }
        } else {
            (None, 0)
        };
        let d = 1 + cd.max(td).max(ed);
        if d > MAX_TREE_DEPTH {
            return Err(too_complex(pos));
        }
        Ok((Expr::If { cond: Box::new(cond), then, else_, pos }, d))
    }

    fn match_expr(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        self.advance(); // `match`
        let (scrut, sd) = self.header_expr()?;
        self.expect_punct("{")?;
        let mut arms = Vec::new();
        let mut max_d = sd;
        loop {
            if self.eat_punct("}") {
                break;
            }
            if matches!(self.tok(), Tok::Eof) {
                return Err(Error::new("unterminated `match`: `{` is never closed", pos));
            }
            if self.eat_punct(",") {
                continue;
            }
            let apos = self.pos();
            let (pattern, pd) = self.pattern()?;
            if !self.eat_punct("=>") {
                return Err(Error::new(
                    format!("expected `=>` after the pattern, found {}", self.describe()),
                    self.pos(),
                ));
            }
            let (body, bd, was_block) = if self.is_punct("{") {
                let bpos = self.pos();
                let (b, bd) = self.block()?;
                (Expr::Block(b, bpos), bd + 1, true)
            } else {
                let (e, d) = self.expr()?;
                (e, d, false)
            };
            max_d = max_d.max(pd).max(bd).max(1);
            if max_d > MAX_TREE_DEPTH {
                return Err(too_complex(apos));
            }
            arms.push(Arm { pattern, body, pos: apos });
            if self.eat_punct(",") {
                continue;
            }
            if self.is_punct("}") {
                self.advance();
                break;
            }
            if !was_block {
                return Err(Error::new(
                    format!("expected `,` or `}}` after a match arm, found {}", self.describe()),
                    self.pos(),
                ));
            }
        }
        Ok((Expr::Match { scrutinee: Box::new(scrut), arms, pos }, max_d + 1))
    }

    fn pattern(&mut self) -> Result<(Pattern, usize), Error> {
        self.enter()?;
        let r = self.pattern_inner();
        self.depth -= 1;
        r
    }

    fn pattern_inner(&mut self) -> Result<(Pattern, usize), Error> {
        let pos = self.pos();
        match self.tok().clone() {
            Tok::Int(v) => {
                self.advance();
                Ok((Pattern::Int(v), 1))
            }
            Tok::Punct(p) if p == "-" => {
                self.advance();
                match self.tok().clone() {
                    Tok::Int(v) => {
                        self.advance();
                        Ok((Pattern::Int(v.wrapping_neg()), 1))
                    }
                    _ => Err(Error::new(
                        format!("expected an integer after `-` in a pattern, found {}", self.describe()),
                        pos,
                    )),
                }
            }
            Tok::Str(s) => {
                self.advance();
                Ok((Pattern::Str(s), 1))
            }
            Tok::Ident(s) if s == "_" => {
                self.advance();
                Ok((Pattern::Wildcard, 1))
            }
            Tok::Ident(s) if s == "true" || s == "false" => {
                self.advance();
                Ok((Pattern::Bool(s == "true"), 1))
            }
            Tok::Ident(s) if !is_keyword(&s) => {
                self.advance();
                let mut enum_name = None;
                let mut name = s;
                if self.eat_punct("::") {
                    enum_name = Some(name);
                    name = self.expect_ident("a variant name")?;
                }
                let mut fields = Vec::new();
                let mut max_d = 1usize;
                if self.eat_punct("(") {
                    while !self.is_punct(")") {
                        if matches!(self.tok(), Tok::Eof) {
                            return Err(Error::new("unterminated pattern: `(` is never closed", pos));
                        }
                        let (p, d) = self.pattern()?;
                        max_d = max_d.max(d);
                        fields.push(p);
                        if !self.eat_punct(",") {
                            break;
                        }
                    }
                    self.expect_punct(")")?;
                    return Ok((Pattern::Variant { enum_name, name, fields, pos }, max_d + 1));
                }
                if enum_name.is_some()
                    || name.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
                {
                    return Ok((Pattern::Variant { enum_name, name, fields, pos }, 1));
                }
                Ok((Pattern::Binding(name), 1))
            }
            _ => Err(Error::new(format!("expected a pattern, found {}", self.describe()), pos)),
        }
    }
}

fn is_keyword(s: &str) -> bool {
    matches!(
        s,
        "fn" | "let" | "var" | "if" | "else" | "while" | "loop" | "for" | "in" | "break" | "continue"
            | "return" | "const" | "pub" | "true" | "false" | "match" | "struct" | "enum" | "impl"
            | "interface" | "trait" | "test" | "bench" | "type" | "mod" | "use" | "import" | "extern"
            | "inout" | "mut" | "shared" | "static"
    )
}

fn assign_op(p: &str) -> Option<AssignOp> {
    Some(match p {
        "=" => AssignOp::Set,
        "+=" => AssignOp::Add,
        "-=" => AssignOp::Sub,
        "*=" => AssignOp::Mul,
        "/=" => AssignOp::Div,
        "%=" => AssignOp::Rem,
        "&=" => AssignOp::BitAnd,
        "|=" => AssignOp::BitOr,
        "^=" => AssignOp::BitXor,
        "<<=" => AssignOp::Shl,
        ">>=" => AssignOp::Shr,
        _ => return None,
    })
}

fn bin_op(p: &str) -> Option<(BinOp, u8)> {
    Some(match p {
        "||" => (BinOp::Or, 1),
        "&&" => (BinOp::And, 2),
        "|" => (BinOp::BitOr, 3),
        "^" => (BinOp::BitXor, 4),
        "&" => (BinOp::BitAnd, 5),
        "==" => (BinOp::Eq, 6),
        "!=" => (BinOp::Ne, 6),
        "<" => (BinOp::Lt, 7),
        "<=" => (BinOp::Le, 7),
        ">" => (BinOp::Gt, 7),
        ">=" => (BinOp::Ge, 7),
        "<<" => (BinOp::Shl, 8),
        ">>" => (BinOp::Shr, 8),
        "+" => (BinOp::Add, 9),
        "-" => (BinOp::Sub, 9),
        "*" => (BinOp::Mul, 10),
        "/" => (BinOp::Div, 10),
        "%" => (BinOp::Rem, 10),
        _ => return None,
    })
}

/// Converts a syntactic type to the semantic type of the code generator.
pub(crate) fn to_semantic(t: &Type) -> crate::types::Type {
    use crate::types::Type as T;
    match t {
        Type::Unit => T::Unit,
        Type::Bool => T::Bool,
        Type::Int => T::Int,
        Type::I8 => T::I8,
        Type::I16 => T::I16,
        Type::I32 => T::I32,
        Type::I64 => T::I64,
        Type::U8 => T::U8,
        Type::U16 => T::U16,
        Type::U32 => T::U32,
        Type::U64 => T::U64,
        Type::Usize => T::Usize,
        Type::Isize => T::Isize,
        Type::Char => T::Char,
        Type::Float => T::Float,
        Type::String => T::String,
        Type::Fn => T::Fn,
        Type::Named(n) => T::Named(n.clone()),
        Type::Ptr(inner) => T::Ptr(Box::new(to_semantic(inner)), false),
        Type::Array(elem, n) => T::Array(Box::new(to_semantic(elem)), *n),
    }
}
