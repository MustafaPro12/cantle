//! Lexer for the native (ahead-of-time) Cantle backend.
//!
//! The native backend compiles a statically typed subset of Cantle straight to
//! x86 machine code, without the interpreter. This lexer covers the tokens that
//! subset needs: identifiers, integers, floats, strings, characters,
//! punctuation, and `//` / `/* */` comments.

use crate::{Error, Pos};

/// A lexical token.
#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// An identifier or keyword (`fn`, `let`, `if`, ... are matched by name).
    Ident(String),
    /// An integer literal (`42`, `0x1F`, `0b1010`, `1_000`, `'a'`).
    Int(i64),
    /// A floating-point literal (`3.14`, `1e9`, `2.5e-3`).
    Float(f64),
    /// A string literal, already decoded to bytes (UTF-8, no trailing NUL).
    Str(Vec<u8>),
    /// A punctuator or operator (`+`, `==`, `->`, `=>`, `..<`, ...).
    Punct(&'static str),
    /// End of input.
    Eof,
}

/// A token with its source position.
#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub pos: Pos,
}

/// Multi-character operators, longest match first.
const PUNCTS: &[&str] = &[
    "<<=", ">>=", "..<", "..=", "&&", "||", "==", "!=", "<=", ">=", "<<", ">>", "->", "=>", "..",
    "::", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "+", "-", "*", "/", "%", "&", "|", "^",
    "~", "!", "<", ">", "=", "(", ")", "{", "}", "[", "]", ",", ";", ":", ".",
];

/// Tokenizes `src`, returning the tokens followed by [`Tok::Eof`].
pub fn lex(src: &str) -> Result<Vec<Token>, Error> {
    let chars: Vec<char> = src.chars().collect();
    let mut lx = Lexer { chars: &chars, i: 0, line: 1, col: 1 };
    let mut out = Vec::new();
    loop {
        lx.skip_trivia()?;
        let pos = lx.pos();
        let Some(c) = lx.peek() else {
            out.push(Token { tok: Tok::Eof, pos });
            return Ok(out);
        };
        if c.is_ascii_alphabetic() || c == '_' {
            out.push(Token { tok: Tok::Ident(lx.ident()), pos });
        } else if c.is_ascii_digit() {
            out.push(Token { tok: lx.number(pos)?, pos });
        } else if c == '"' {
            out.push(Token { tok: Tok::Str(lx.string(pos)?), pos });
        } else if c == '\'' {
            out.push(Token { tok: Tok::Int(lx.char_literal(pos)?), pos });
        } else if let Some(p) = lx.punct() {
            out.push(Token { tok: Tok::Punct(p), pos });
        } else {
            return Err(Error::new(format!("unexpected character `{}`", c), pos));
        }
    }
}

struct Lexer<'a> {
    chars: &'a [char],
    i: usize,
    line: u32,
    col: u32,
}

impl<'a> Lexer<'a> {
    fn pos(&self) -> Pos {
        Pos { line: self.line, col: self.col }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.chars.get(self.i + n).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.i).copied()?;
        self.i += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn skip_trivia(&mut self) -> Result<(), Error> {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let start = self.pos();
                    self.bump();
                    self.bump();
                    loop {
                        match self.bump() {
                            Some('*') if self.peek() == Some('/') => {
                                self.bump();
                                break;
                            }
                            Some(_) => {}
                            None => {
                                return Err(Error::new("unterminated block comment", start));
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn ident(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                s.push(c);
                self.bump();
            } else {
                break;
            }
        }
        s
    }

    /// Scans a number: an integer in base 10, 16, 2 or 8, or a decimal float
    /// with an optional fraction (`3.14`) and exponent (`1e9`, `2.5e-3`).
    /// A `.` only starts a fraction when a digit follows it, so `1..<10` and
    /// `3.to_int()` lex as an integer followed by punctuation.
    fn number(&mut self, pos: Pos) -> Result<Tok, Error> {
        let mut digits = String::new();
        let mut radix = 10u32;
        if self.peek() == Some('0') {
            match self.peek_at(1) {
                Some('x') | Some('X') => {
                    radix = 16;
                    self.bump();
                    self.bump();
                }
                Some('b') | Some('B') => {
                    radix = 2;
                    self.bump();
                    self.bump();
                }
                Some('o') | Some('O') => {
                    radix = 8;
                    self.bump();
                    self.bump();
                }
                _ => {}
            }
        }
        while let Some(c) = self.peek() {
            if c == '_' {
                self.bump();
            } else if c.is_digit(radix) {
                digits.push(c);
                self.bump();
            } else if c.is_ascii_alphanumeric() {
                // An `e`/`E` after decimal digits starts an exponent (`1e9`);
                // anything else is a mistake such as `0b2` or `12abc`.
                if radix == 10 && (c == 'e' || c == 'E') && self.exponent_follows() {
                    break;
                }
                return Err(Error::new(
                    format!("invalid digit `{}` in a base-{} integer literal", c, radix),
                    self.pos(),
                ));
            } else {
                break;
            }
        }
        if digits.is_empty() {
            return Err(Error::new("integer literal has no digits", pos));
        }
        if radix == 10 {
            let mut text = digits.clone();
            let mut is_float = false;
            if self.peek() == Some('.') && matches!(self.peek_at(1), Some(d) if d.is_ascii_digit()) {
                is_float = true;
                self.bump();
                text.push('.');
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        text.push(c);
                        self.bump();
                    } else if c == '_' {
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            if (self.peek() == Some('e') || self.peek() == Some('E')) && self.exponent_follows() {
                is_float = true;
                self.bump();
                text.push('e');
                if matches!(self.peek(), Some('+') | Some('-')) {
                    text.push(self.bump().unwrap());
                }
                let mut n = 0;
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        text.push(c);
                        n += 1;
                        self.bump();
                    } else if c == '_' {
                        self.bump();
                    } else {
                        break;
                    }
                }
                if n == 0 {
                    return Err(Error::new("floating-point exponent has no digits", self.pos()));
                }
            }
            if is_float {
                return match text.parse::<f64>() {
                    Ok(v) if v.is_finite() => Ok(Tok::Float(v)),
                    Ok(_) => Err(Error::new(format!("floating-point literal {} is out of range", text), pos)),
                    Err(_) => Err(Error::new(format!("invalid floating-point literal {}", text), pos)),
                };
            }
        }
        match u64::from_str_radix(&digits, radix) {
            Ok(v) if radix == 10 && v > i64::MAX as u64 => {
                Err(Error::new(format!("integer literal {} is too large for a 64-bit signed Int", digits), pos))
            }
            Ok(v) => Ok(Tok::Int(v as i64)),
            Err(_) => Err(Error::new(format!("integer literal {} is too large for a 64-bit Int", digits), pos)),
        }
    }

    /// True when the `e`/`E` under the cursor begins a well-formed exponent.
    fn exponent_follows(&self) -> bool {
        let mut n = 1;
        if matches!(self.peek_at(n), Some('+') | Some('-')) {
            n += 1;
        }
        matches!(self.peek_at(n), Some(d) if d.is_ascii_digit())
    }

    /// Decodes one escape sequence after the backslash has been consumed.
    fn escape(&mut self, start: Pos) -> Result<u8, Error> {
        let Some(c) = self.bump() else {
            return Err(Error::new("unterminated escape sequence", start));
        };
        Ok(match c {
            'n' => b'\n',
            'r' => b'\r',
            't' => b'\t',
            '\\' => b'\\',
            '"' => b'"',
            '\'' => b'\'',
            '0' => 0,
            '{' => b'{',
            '}' => b'}',
            'x' => {
                let mut v = 0u32;
                for _ in 0..2 {
                    let Some(h) = self.peek().and_then(|c| c.to_digit(16)) else {
                        return Err(Error::new("`\\x` escape needs two hex digits", self.pos()));
                    };
                    v = v * 16 + h;
                    self.bump();
                }
                v as u8
            }
            'u' => {
                // Multi-byte escapes are decoded by the callers (strings and
                // character literals) before they reach this single-byte path.
                return Err(Error::new("`\\u{...}` escape is not valid here", start));
            }
            other => {
                return Err(Error::new(format!("unknown escape sequence `\\{}`", other), start));
            }
        })
    }

    fn string(&mut self, start: Pos) -> Result<Vec<u8>, Error> {
        self.bump(); // opening quote
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(Error::new("unterminated string literal", start));
            };
            match c {
                '"' => {
                    self.bump();
                    return Ok(out);
                }
                '\\' => {
                    let esc_pos = self.pos();
                    self.bump();
                    if self.peek() == Some('u') {
                        // Full Unicode escape: may encode to several bytes.
                        self.bump();
                        if self.peek() != Some('{') {
                            return Err(Error::new("`\\u` escape needs braces: \\u{1F600}", self.pos()));
                        }
                        self.bump();
                        let mut v = 0u32;
                        let mut n = 0;
                        while let Some(h) = self.peek().and_then(|c| c.to_digit(16)) {
                            v = v.saturating_mul(16).saturating_add(h);
                            n += 1;
                            self.bump();
                        }
                        if n == 0 || self.peek() != Some('}') {
                            return Err(Error::new("`\\u{...}` escape needs 1 to 6 hex digits", self.pos()));
                        }
                        self.bump();
                        let Some(ch) = char::from_u32(v) else {
                            return Err(Error::new(
                                format!("\\u{{{:X}}} is not a valid Unicode scalar value", v),
                                esc_pos,
                            ));
                        };
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    } else {
                        out.push(self.escape(esc_pos)?);
                    }
                }
                '{' => {
                    if self.peek_at(1) == Some('{') {
                        self.bump();
                        self.bump();
                        out.push(b'{');
                    } else {
                        return Err(Error::new(
                            "string interpolation is not supported in native builds; build the text from separate strings",
                            self.pos(),
                        ));
                    }
                }
                '}' => {
                    self.bump();
                    if self.peek() == Some('}') {
                        self.bump();
                    }
                    out.push(b'}');
                }
                other => {
                    self.bump();
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
                }
            }
        }
    }

    fn char_literal(&mut self, start: Pos) -> Result<i64, Error> {
        self.bump(); // opening quote
        let Some(c) = self.peek() else {
            return Err(Error::new("unterminated character literal", start));
        };
        let value: i64 = if c == '\\' {
            self.bump();
            if self.peek() == Some('u') {
                self.bump();
                if self.peek() != Some('{') {
                    return Err(Error::new("`\\u` escape needs braces: \\u{41}", self.pos()));
                }
                self.bump();
                let mut v = 0u32;
                let mut n = 0;
                while let Some(h) = self.peek().and_then(|c| c.to_digit(16)) {
                    v = v.saturating_mul(16).saturating_add(h);
                    n += 1;
                    self.bump();
                }
                if n == 0 || self.peek() != Some('}') {
                    return Err(Error::new("`\\u{...}` escape needs 1 to 6 hex digits", self.pos()));
                }
                self.bump();
                match char::from_u32(v) {
                    Some(ch) => ch as i64,
                    None => return Err(Error::new(format!("\\u{{{:X}}} is not a Unicode scalar value", v), start)),
                }
            } else {
                self.escape(start)? as i64
            }
        } else {
            self.bump();
            c as i64
        };
        if self.peek() != Some('\'') {
            return Err(Error::new("character literal must hold exactly one character", self.pos()));
        }
        self.bump();
        Ok(value)
    }

    fn punct(&mut self) -> Option<&'static str> {
        for p in PUNCTS {
            let n = p.chars().count();
            if p.chars().enumerate().all(|(k, pc)| self.peek_at(k) == Some(pc)) {
                for _ in 0..n {
                    self.bump();
                }
                return Some(p);
            }
        }
        None
    }
}
