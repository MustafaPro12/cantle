//! Recursive-descent parser for the native Cantle subset.
//!
//! Supported shape of a program:
//!
//! ```text
//! const NAME: Int = 10          // compile-time constants (Int or String)
//! fn add(a: Int, b: Int) -> Int { a + b }
//! fn main() { ... }
//! ```
//!
//! Statements are `let` / `var` bindings, assignments, `if` / `else if` /
//! `else`, `while`, `loop`, `break`, `continue`, `return`, and expression
//! statements. Semicolons are optional, like in the interpreted language. The
//! last expression of a block is the block's value, so `fn` bodies and `if`
//! expressions return values without an explicit `return`.

use crate::lexer::{lex, Tok, Token};
use crate::{Error, Pos};

/// A parsed program: its functions and constants, in source order.
#[derive(Debug, Clone)]
pub struct Program {
    pub funcs: Vec<Func>,
    pub consts: Vec<ConstDecl>,
    /// Top-level `var NAME: Type = const_expr` globals (mutable, in `.data` /
    /// `.bss`).
    pub globals: Vec<Global>,
}

/// A top-level mutable global variable.
#[derive(Debug, Clone)]
pub struct Global {
    pub name: String,
    pub init: Option<Expr>,
    pub pos: Pos,
}

/// A function definition. Parameter and return types are parsed and ignored:
/// every native value is one machine word.
#[derive(Debug, Clone)]
pub struct Func {
    pub name: String,
    pub params: Vec<String>,
    pub body: Block,
    pub pos: Pos,
}

/// A top-level `const NAME: Type = expr` declaration.
#[derive(Debug, Clone)]
pub struct ConstDecl {
    pub name: String,
    pub expr: Expr,
    pub pos: Pos,
}

/// A `{ ... }` block: statements followed by an optional tail expression.
#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let { name: String, mutable: bool, init: Option<Expr>, pos: Pos },
    Assign { name: String, op: AssignOp, value: Expr, pos: Pos },
    While { cond: Expr, body: Block, pos: Pos },
    Loop { body: Block, pos: Pos },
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
    /// `&name`: the address of a variable (stack slot or global).
    Addr,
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

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64, Pos),
    Bool(bool, Pos),
    Str(Vec<u8>, Pos),
    Var(String, Pos),
    Unary(UnOp, Box<Expr>, Pos),
    Binary(BinOp, Box<Expr>, Box<Expr>, Pos),
    Call(String, Vec<Expr>, Pos),
    If { cond: Box<Expr>, then: Block, else_: Option<Box<Expr>>, pos: Pos },
    Block(Block, Pos),
}

impl Expr {
    /// The source position the expression starts at.
    pub fn pos(&self) -> Pos {
        match self {
            Expr::Int(_, p)
            | Expr::Bool(_, p)
            | Expr::Str(_, p)
            | Expr::Var(_, p)
            | Expr::Unary(_, _, p)
            | Expr::Binary(_, _, _, p)
            | Expr::Call(_, _, p)
            | Expr::If { pos: p, .. }
            | Expr::Block(_, p) => *p,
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
    let mut p = Parser { toks, i: 0, depth: 0 };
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

    /// Skips a type annotation (`Int`, `List<Int>`, `Map<String, Any>`, ...).
    fn skip_type(&mut self) -> Result<(), Error> {
        let pos = self.pos();
        match self.tok().clone() {
            Tok::Ident(s) if !is_keyword(&s) => {
                self.advance();
            }
            _ => {
                return Err(Error::new(format!("expected a type, found {}", self.describe()), pos));
            }
        }
        if self.is_punct("<") {
            self.advance();
            let mut depth = 1i32;
            loop {
                match self.tok().clone() {
                    Tok::Punct("<") => {
                        depth += 1;
                        self.advance();
                    }
                    Tok::Punct(">") => {
                        depth -= 1;
                        self.advance();
                    }
                    Tok::Punct(">>") => {
                        depth -= 2;
                        self.advance();
                    }
                    Tok::Punct(",") | Tok::Ident(_) => {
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
        }
        Ok(())
    }

    fn program(&mut self) -> Result<Program, Error> {
        let mut funcs = Vec::new();
        let mut consts = Vec::new();
        let mut globals = Vec::new();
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
            } else if self.is_kw("var") {
                self.advance();
                let name = self.expect_ident("a global variable name")?;
                if self.eat_punct(":") {
                    self.skip_type()?;
                }
                let init = if self.eat_punct("=") { Some(self.expr()?.0) } else { None };
                self.eat_punct(";");
                globals.push(Global { name, init, pos });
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
                    "struct" | "enum" | "impl" | "test" | "bench" | "type" | "mod" | "extern" => {
                        "only `fn`, `const` and `var` declarations are supported at the top level of a native build"
                    }
                    _ => "expected `fn`, `const` or `var` at the top level",
                };
                return Err(Error::new(hint, pos));
            }
        }
        Ok(Program { funcs, consts, globals })
    }

    fn func(&mut self) -> Result<Func, Error> {
        let pos = self.pos();
        self.advance(); // `fn`
        let name = self.expect_ident("a function name")?;
        self.expect_punct("(")?;
        let mut params = Vec::new();
        while !self.is_punct(")") {
            // Parameter modifiers used by the interpreter are accepted and ignored.
            while self.is_kw("inout") || self.is_kw("mut") || self.is_kw("shared") {
                self.advance();
            }
            let p = self.expect_ident("a parameter name")?;
            if self.eat_punct(":") {
                self.skip_type()?;
            }
            params.push(p);
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_punct(")")?;
        if self.eat_punct("->") {
            self.skip_type()?;
        }
        let (body, _) = self.block()?;
        Ok(Func { name, params, body, pos })
    }

    fn const_decl(&mut self) -> Result<ConstDecl, Error> {
        let pos = self.pos();
        self.advance(); // `const`
        let name = self.expect_ident("a constant name")?;
        if self.eat_punct(":") {
            self.skip_type()?;
        }
        self.expect_punct("=")?;
        let expr = self.expr()?.0;
        self.eat_punct(";");
        Ok(ConstDecl { name, expr, pos })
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
                if self.eat_punct(":") {
                    self.skip_type()?;
                }
                let init = if self.eat_punct("=") {
                    let (e, d) = self.expr()?;
                    max_d = max_d.max(d + 1);
                    Some(e)
                } else {
                    None
                };
                self.eat_punct(";");
                stmts.push(Stmt::Let { name, mutable, init, pos: lpos });
                continue;
            }
            if self.is_kw("while") {
                let wpos = self.pos();
                self.advance();
                let (cond, cd) = self.expr()?;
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
            // Assignment: `name = value`, `name += value`, ...
            if let (Tok::Ident(name), Tok::Punct(op)) = (self.tok().clone(), self.tok_at(1).clone()) {
                if !is_keyword(&name) {
                    if let Some(aop) = assign_op(op) {
                        let apos = self.pos();
                        self.advance();
                        self.advance();
                        let (value, d) = self.expr()?;
                        max_d = max_d.max(d + 1);
                        self.eat_punct(";");
                        stmts.push(Stmt::Assign { name, op: aop, value, pos: apos });
                        continue;
                    }
                }
            }
            let (e, d) = self.expr()?;
            max_d = max_d.max(d + 1);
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
        let r = self.binary(1);
        self.depth -= 1;
        r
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
            Tok::Punct("-") => Some(UnOp::Neg),
            Tok::Punct("!") => Some(UnOp::Not),
            Tok::Punct("~") => Some(UnOp::BitNot),
            Tok::Punct("&") => Some(UnOp::Addr),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            self.enter()?;
            let inner = self.unary();
            self.depth -= 1;
            let (inner, d) = inner?;
            if op == UnOp::Addr && !matches!(inner, Expr::Var(_, _)) {
                return Err(Error::new("`&` takes a variable name: write `&name`", pos));
            }
            if d + 1 > MAX_TREE_DEPTH {
                return Err(too_complex(pos));
            }
            return Ok((Expr::Unary(op, Box::new(inner), pos), d + 1));
        }
        self.primary()
    }
    fn primary(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        match self.tok().clone() {
            Tok::Int(v) => {
                self.advance();
                Ok((Expr::Int(v, pos), 1))
            }
            Tok::Str(s) => {
                self.advance();
                Ok((Expr::Str(s, pos), 1))
            }
            Tok::Punct("(") => {
                self.advance();
                let e = self.expr()?;
                self.expect_punct(")")?;
                Ok(e)
            }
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
                "match" => Err(Error::new(
                    "`match` is not supported in native builds yet; rewrite it with `if` / `else if`",
                    pos,
                )),
                "loop" => Err(Error::new("`loop` is only supported as a statement in native builds", pos)),
                "fn" => Err(Error::new("nested functions are not supported in native builds", pos)),
                "let" | "var" | "while" | "return" | "break" | "continue" | "else" | "const" | "pub" => {
                    Err(Error::new(format!("unexpected keyword `{}`", name), pos))
                }
                _ => {
                    self.advance();
                    if self.is_punct("(") {
                        self.advance();
                        let mut args = Vec::new();
                        let mut max_d = 0usize;
                        while !self.is_punct(")") {
                            let (a, d) = self.expr()?;
                            max_d = max_d.max(d);
                            args.push(a);
                            if !self.eat_punct(",") {
                                break;
                            }
                        }
                        self.expect_punct(")")?;
                        let d = max_d + 1;
                        if d > MAX_TREE_DEPTH {
                            return Err(too_complex(pos));
                        }
                        Ok((Expr::Call(name, args, pos), d))
                    } else {
                        Ok((Expr::Var(name, pos), 1))
                    }
                }
            },
            _ => Err(Error::new(format!("expected an expression, found {}", self.describe()), pos)),
        }
    }
    fn if_expr(&mut self) -> Result<(Expr, usize), Error> {
        let pos = self.pos();
        self.advance(); // `if`
        let (cond, cd) = self.expr()?;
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
}

fn is_keyword(s: &str) -> bool {
    matches!(
        s,
        "fn" | "let" | "var" | "if" | "else" | "while" | "loop" | "break" | "continue" | "return" | "const"
            | "pub" | "true" | "false" | "match" | "struct" | "enum" | "impl" | "test" | "bench" | "type"
            | "mod" | "use" | "import" | "extern" | "inout" | "mut" | "shared"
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
