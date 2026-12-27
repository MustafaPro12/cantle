//! Cantle 0.1 parser.
//!
//! `cantle-parser` converts lexer tokens into a concrete syntax tree
//! ([`ast::Tree`]) using recursive descent. In the 0.1 skeleton, the parser
//! produces *only* syntax diagnostics (`E00xx`); future-version constructs
//! (`actor`, `region`, `par for`, `with`, `async`/`await`, `any`, `impl`
//! bounds) are parsed according to the grammar and produce no diagnostics — version
//! checks are handled by the `cantle check` layer.
//!
//! Entry points:
//! - [`parse`]: parses a complete source file (a sequence of items),
//! - [`parse_fragment`]: parses a sequence of statements (for example, a `fn` body).
//!
//! The returned [`ParseResult::diagnostics`] also includes lexical diagnostics and is
//! sorted by location.

pub mod ast;
pub mod parser;

pub use ast::{Element, Node, NodeKind, Tree};
pub use parser::{parse, parse_fragment, ParseResult, Parser};
