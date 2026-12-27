//! Small CST navigation helpers shared by the collector and the checker.
//!
//! Every helper is total: damaged trees (from parser error recovery) yield
//! `None`/empty results instead of panicking.

use cantle_lexer::{Token, TokenKind};
use cantle_parser::{Element, Node, NodeKind};

pub fn is_type_node(k: NodeKind) -> bool {
    matches!(
        k,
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

pub fn is_pattern_node(k: NodeKind) -> bool {
    matches!(
        k,
        NodeKind::PatWildcard
            | NodeKind::PatLiteral
            | NodeKind::PatNegInt
            | NodeKind::PatTuple
            | NodeKind::PatSlice
            | NodeKind::PatPath
            | NodeKind::PatPayload
            | NodeKind::PatStruct
            | NodeKind::PatBinding
            | NodeKind::PatRange
            | NodeKind::PatOr
            | NodeKind::PatRest
    )
}

pub fn is_expr_node(k: NodeKind) -> bool {
    matches!(
        k,
        NodeKind::ExprPath
            | NodeKind::EnumShorthand
            | NodeKind::ExprParen
            | NodeKind::ExprTuple
            | NodeKind::ExprArray
            | NodeKind::ExprArrayRepeat
            | NodeKind::ExprBlock
            | NodeKind::ExprIf
            | NodeKind::ExprMatch
            | NodeKind::ExprWhile
            | NodeKind::ExprFor
            | NodeKind::ExprLoop
            | NodeKind::ExprLabeled
            | NodeKind::ExprParFor
            | NodeKind::ExprClosure
            | NodeKind::ExprUnsafe
            | NodeKind::ExprRegion
            | NodeKind::ExprReturn
            | NodeKind::ExprBreak
            | NodeKind::ExprContinue
            | NodeKind::ExprSelf
            | NodeKind::ExprBinary
            | NodeKind::ExprUnary
            | NodeKind::ExprRange
            | NodeKind::ExprField
            | NodeKind::ExprTupleIndex
            | NodeKind::ExprPathAccess
            | NodeKind::ExprTurbofish
            | NodeKind::ExprCall
            | NodeKind::ExprIndex
            | NodeKind::ExprTry
            | NodeKind::ExprStructLit
            | NodeKind::LitInt
            | NodeKind::LitFloat
            | NodeKind::LitStr
            | NodeKind::LitRawStr
            | NodeKind::LitChar
            | NodeKind::LitBool
            | NodeKind::LitNull
            | NodeKind::StrInterp
    )
}

/// All direct child nodes of `node`.
pub fn child_nodes(node: &Node) -> Vec<&Node> {
    node.children.iter().filter_map(|e| e.as_node()).collect()
}

/// First direct child node.
pub fn first_node(node: &Node) -> Option<&Node> {
    node.children.iter().find_map(|e| e.as_node())
}

/// Last direct child node.
pub fn last_node(node: &Node) -> Option<&Node> {
    node.children.iter().rev().find_map(|e| e.as_node())
}

/// Direct child nodes of the given kind, in order.
pub fn nodes_of(node: &Node, kind: NodeKind) -> Vec<&Node> {
    node.children
        .iter()
        .filter_map(|e| e.as_node())
        .filter(|n| n.kind == kind)
        .collect()
}

/// First direct child node of the given kind.
pub fn node_of(node: &Node, kind: NodeKind) -> Option<&Node> {
    node.children
        .iter()
        .filter_map(|e| e.as_node())
        .find(|n| n.kind == kind)
}

/// All direct child tokens of `node`.
pub fn tokens(node: &Node) -> Vec<&Token> {
    node.children.iter().filter_map(|e| e.as_token()).collect()
}

/// Text of the first direct token of the given kind.
pub fn token_text_of(node: &Node, src: &str, kind: TokenKind) -> Option<String> {
    node.children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == kind)
        .map(|t| t.text(src).to_string())
}

/// Text of the first direct token.
pub fn first_token_text(node: &Node, src: &str) -> Option<String> {
    node.children
        .iter()
        .filter_map(|e| e.as_token())
        .next()
        .map(|t| t.text(src).to_string())
}

/// Text of the first direct identifier token.
pub fn first_ident(node: &Node, src: &str) -> Option<String> {
    node.children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == TokenKind::Ident)
        .map(|t| t.text(src).to_string())
}

/// Identifiers directly under `node` (tokens only), in order.
pub fn idents(node: &Node, src: &str) -> Vec<String> {
    node.children
        .iter()
        .filter_map(|e| e.as_token())
        .filter(|t| t.kind == TokenKind::Ident)
        .map(|t| t.text(src).to_string())
        .collect()
}

/// True when the node has a direct token with the given text.
pub fn has_token_text(node: &Node, src: &str, text: &str) -> bool {
    node.children
        .iter()
        .filter_map(|e| e.as_token())
        .any(|t| t.text(src) == text)
}

/// Path segments of an `ExprPath`, `TypePath`, `PatPath`, `PatStruct`, or
/// `UsePath`-like node. Segments are `PathSeg` child nodes; each carries an
/// identifier token and an optional `GenericArgs` child.
pub fn path_segs(node: &Node) -> Vec<&Node> {
    node.children
        .iter()
        .filter_map(|e| e.as_node())
        .filter(|n| n.kind == NodeKind::PathSeg)
        .collect()
}

/// Identifier texts of a path node's segments.
pub fn path_seg_names(node: &Node, src: &str) -> Vec<String> {
    path_segs(node)
        .into_iter()
        .filter_map(|seg| first_ident(seg, src))
        .collect()
}

/// The `GenericArgs` child of a `PathSeg`, if any.
pub fn seg_generic_args(seg: &Node) -> Option<&Node> {
    node_of(seg, NodeKind::GenericArgs)
}

/// The `Block` child of a node, if any.
pub fn block_of(node: &Node) -> Option<&Node> {
    node_of(node, NodeKind::Block)
}

/// Returns the token slice text for an element (used for literal text).
pub fn element_text<'a>(e: &'a Element, src: &'a str) -> Option<&'a str> {
    e.as_token().map(|t| t.text(src))
}
