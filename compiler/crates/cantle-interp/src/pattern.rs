//! Pattern matching for `let`, `match`, `for`, `if let`, and function
//! parameters.

use std::rc::Rc;

use cantle_diag::Span;
use cantle_lexer::{Token, TokenKind};
use cantle_parser::{Node, NodeKind};

use crate::error::Signal;
use crate::interp::{is_pattern_node, Interpreter};
use crate::program::{first_ident_token, first_node, first_token, pat_path_segs};
use crate::value::{value_eq, EnumPayload, Value};

impl Interpreter {
    /// Tries to match `pat` against `value`. On success, bindings are appended
    /// to `binds` and `Ok(true)` is returned.
    pub fn match_pattern(
        &mut self,
        pat: &Node,
        value: &Value,
        binds: &mut Vec<(Rc<str>, Value)>,
    ) -> Result<bool, Signal> {
        let src = self.source.clone();
        match pat.kind {
            NodeKind::PatWildcard | NodeKind::PatRest => Ok(true),
            NodeKind::PatLiteral => {
                let lit = first_node(pat)
                    .ok_or_else(|| Signal::error("literal pattern expected", Some(pat.span)))?;
                let lv = self.eval_pattern_literal(lit)?;
                Ok(value_eq(&lv, value))
            }
            NodeKind::PatNegInt => {
                let tok = pat
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .find(|t| t.kind == TokenKind::IntLit)
                    .ok_or_else(|| Signal::error("integer expected in pattern", Some(pat.span)))?;
                let n = crate::interp::parse_int_token(tok.text(&src), tok.span)?;
                let neg = n.checked_neg().ok_or_else(|| {
                    Signal::error("integer literal out of range in pattern", Some(pat.span))
                })?;
                Ok(value.as_int() == Some(neg))
            }
            NodeKind::PatRange => {
                let lits: Vec<&Node> = pat.children.iter().filter_map(|e| e.as_node()).collect();
                if lits.len() < 2 {
                    return Err(Signal::error("malformed range pattern", Some(pat.span)));
                }
                let lo = self.eval_pattern_literal(lits[0])?;
                let hi = self.eval_pattern_literal(lits[1])?;
                let inclusive = pat
                    .children
                    .iter()
                    .filter_map(|e| e.as_token())
                    .next()
                    .map(|t| t.text(&src) == "..=")
                    .unwrap_or(true);
                match (lo.as_int(), hi.as_int(), value.as_int()) {
                    (Some(a), Some(b), Some(x)) => {
                        Ok(if inclusive { x >= a && x <= b } else { x >= a && x < b })
                    }
                    _ => match (lo, hi, value) {
                        (Value::Char(a), Value::Char(b), Value::Char(x)) => Ok(if inclusive {
                            *x >= a && *x <= b
                        } else {
                            *x >= a && *x < b
                        }),
                        _ => Err(Signal::error(
                            "range pattern bounds must be Int or Char",
                            Some(pat.span),
                        )),
                    },
                }
            }
            NodeKind::PatOr => {
                let alts: Vec<&Node> = pat
                    .children
                    .iter()
                    .filter_map(|e| e.as_node())
                    .filter(|n| is_pattern_node(n.kind))
                    .collect();
                for alt in alts {
                    let mut trial = binds.clone();
                    if self.match_pattern(alt, value, &mut trial)? {
                        *binds = trial;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            NodeKind::PatBinding => {
                let name = first_ident_token(pat, &src)
                    .ok_or_else(|| Signal::error("binding name expected", Some(pat.span)))?;
                if let Some(sub) = pat
                    .children
                    .iter()
                    .filter_map(|e| e.as_node())
                    .find(|n| is_pattern_node(n.kind))
                {
                    if !self.match_pattern(sub, value, binds)? {
                        return Ok(false);
                    }
                }
                binds.push((Rc::from(name.as_str()), value.clone()));
                Ok(true)
            }
            NodeKind::PatTuple => {
                let items: &Vec<Value> = match value {
                    Value::Tuple(items) => items,
                    _ => return Ok(false),
                };
                let pats: Vec<&Node> = pat
                    .children
                    .iter()
                    .filter_map(|e| e.as_node())
                    .filter(|n| is_pattern_node(n.kind))
                    .collect();
                self.match_sequence(&pats, items, binds, pat.span, "tuple")
            }
            NodeKind::PatSlice => {
                let items: &Vec<Value> = match value {
                    Value::List(items) => items,
                    _ => return Ok(false),
                };
                let pats: Vec<&Node> = pat
                    .children
                    .iter()
                    .filter_map(|e| e.as_node())
                    .filter(|n| is_pattern_node(n.kind))
                    .collect();
                self.match_sequence(&pats, items, binds, pat.span, "list")
            }
            NodeKind::PatPath => {
                let segs = pat_path_segs(pat, &src);
                if segs.is_empty() {
                    return Err(Signal::error("pattern path expected", Some(pat.span)));
                }
                let payload = pat.child_node(NodeKind::PatPayload);
                if payload.is_none() && segs.len() == 1 {
                    let name = &segs[0];
                    // A known unit variant name is matched as a variant, not a binding.
                    let is_unit_variant = self
                        .prog
                        .variant_index
                        .get(name)
                        .map(|entries| {
                            entries.iter().any(|(e, v)| {
                                self.prog
                                    .find_variant(e, v)
                                    .map(|vd| matches!(vd.kind, crate::program::VariantKind::Unit))
                                    .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false);
                    if is_unit_variant {
                        return Ok(match value {
                            Value::Enum(e) => {
                                &*e.variant == name.as_str() && matches!(e.payload, EnumPayload::Unit)
                            }
                            _ => false,
                        });
                    }
                    binds.push((Rc::from(name.as_str()), value.clone()));
                    return Ok(true);
                }
                // Variant pattern (possibly with payload).
                let variant_name = segs.last().unwrap().clone();
                let enum_qual = if segs.len() >= 2 {
                    Some(segs[segs.len() - 2].clone())
                } else {
                    None
                };
                let Value::Enum(e) = value else {
                    return Ok(false);
                };
                if &*e.variant != variant_name.as_str() {
                    return Ok(false);
                }
                if let Some(q) = &enum_qual {
                    if &*e.enum_name != q.as_str() {
                        return Ok(false);
                    }
                }
                match payload {
                    None => Ok(matches!(e.payload, EnumPayload::Unit)),
                    Some(pl) => {
                        let subpats: Vec<&Node> = pl
                            .children
                            .iter()
                            .filter_map(|e| e.as_node())
                            .filter(|n| is_pattern_node(n.kind))
                            .collect();
                        match &e.payload {
                            EnumPayload::Tuple(items) => {
                                self.match_sequence(&subpats, items, binds, pat.span, "variant payload")
                            }
                            EnumPayload::Struct(fields) => {
                                self.match_struct_fields(&subpats, fields, binds, pat.span)
                            }
                            EnumPayload::Unit => Ok(subpats.is_empty()),
                        }
                    }
                }
            }
            NodeKind::PatStruct => {
                let segs = pat_path_segs(pat, &src);
                if segs.is_empty() {
                    return Err(Signal::error("struct pattern path expected", Some(pat.span)));
                }
                let name = segs.last().unwrap().clone();
                let fields_pats: Vec<&Node> = pat.child_nodes(NodeKind::FieldPattern);
                match value {
                    Value::Struct(s) => {
                        if segs.len() == 1 && &*s.name != name.as_str() {
                            return Ok(false);
                        }
                        self.match_field_patterns(&fields_pats, &s.fields, binds, pat.span)
                    }
                    Value::Enum(e) => {
                        if &*e.variant != name.as_str() {
                            return Ok(false);
                        }
                        if segs.len() >= 2 && &*e.enum_name != segs[segs.len() - 2].as_str() {
                            return Ok(false);
                        }
                        match &e.payload {
                            EnumPayload::Struct(fields) => {
                                self.match_field_patterns(&fields_pats, fields, binds, pat.span)
                            }
                            _ => Ok(false),
                        }
                    }
                    _ => Ok(false),
                }
            }
            other => Err(Signal::error(
                format!("unsupported pattern `{}`", other.name()),
                Some(pat.span),
            )),
        }
    }

    fn eval_pattern_literal(&mut self, lit: &Node) -> Result<Value, Signal> {
        match lit.kind {
            NodeKind::LitInt | NodeKind::LitFloat | NodeKind::LitChar | NodeKind::LitBool
            | NodeKind::LitNull | NodeKind::LitStr | NodeKind::LitRawStr => {
                // Literal patterns do not interpolate; reuse the literal evaluator.
                self.eval_pattern_lit_inner(lit)
            }
            _ => Err(Signal::error(
                "literal expected in pattern",
                Some(lit.span),
            )),
        }
    }

    fn eval_pattern_lit_inner(&mut self, lit: &Node) -> Result<Value, Signal> {
        // `eval_expr` handles literals; a string literal without interpolations
        // evaluates to its plain text.
        self.eval_expr(lit)
    }

    fn match_sequence(
        &mut self,
        pats: &[&Node],
        items: &[Value],
        binds: &mut Vec<(Rc<str>, Value)>,
        span: Span,
        what: &str,
    ) -> Result<bool, Signal> {
        let rest_pos = pats.iter().position(|p| p.kind == NodeKind::PatRest);
        match rest_pos {
            None => {
                if pats.len() != items.len() {
                    return Ok(false);
                }
                for (p, v) in pats.iter().zip(items.iter()) {
                    if !self.match_pattern(p, v, binds)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Some(rp) => {
                let before = &pats[..rp];
                let after = &pats[rp + 1..];
                if items.len() + 1 < pats.len() {
                    return Ok(false);
                }
                for (p, v) in before.iter().zip(items.iter()) {
                    if !self.match_pattern(p, v, binds)? {
                        return Ok(false);
                    }
                }
                let tail = &items[items.len() - after.len()..];
                for (p, v) in after.iter().zip(tail.iter()) {
                    if !self.match_pattern(p, v, binds)? {
                        return Ok(false);
                    }
                }
                let _ = (span, what);
                Ok(true)
            }
        }
    }

    fn match_field_patterns(
        &mut self,
        pats: &[&Node],
        fields: &[(Rc<str>, Value)],
        binds: &mut Vec<(Rc<str>, Value)>,
        span: Span,
    ) -> Result<bool, Signal> {
        self.match_struct_fields(pats, fields, binds, span)
    }

    fn match_struct_fields(
        &mut self,
        pats: &[&Node],
        fields: &[(Rc<str>, Value)],
        binds: &mut Vec<(Rc<str>, Value)>,
        span: Span,
    ) -> Result<bool, Signal> {
        let src = self.source.clone();
        for fp in pats {
            if fp.kind != NodeKind::FieldPattern {
                // Tuple-variant payload given as a pattern list.
                if fp.kind == NodeKind::PatRest {
                    continue;
                }
                if fp.kind == NodeKind::PatWildcard {
                    continue;
                }
                return Err(Signal::error(
                    "expected a field pattern",
                    Some(fp.span),
                ));
            }
            let toks: Vec<&Token> = fp.children.iter().filter_map(|e| e.as_token()).collect();
            let name = match toks
                .iter()
                .find(|t| t.kind == TokenKind::Ident)
            {
                Some(t) => t.text(&src).to_string(),
                None => {
                    return Err(Signal::error(
                        "field name expected in struct pattern",
                        Some(fp.span),
                    ))
                }
            };
            let Some((_, fv)) = fields.iter().find(|(n, _)| &**n == name.as_str()) else {
                return Ok(false);
            };
            match fp
                .children
                .iter()
                .filter_map(|e| e.as_node())
                .find(|n| is_pattern_node(n.kind))
            {
                Some(sub) => {
                    if !self.match_pattern(sub, fv, binds)? {
                        return Ok(false);
                    }
                }
                None => {
                    binds.push((Rc::from(name.as_str()), fv.clone()));
                }
            }
        }
        let _ = span;
        Ok(true)
    }
}

/// Unused import guard for `first_token` (kept for symmetry with other modules).
#[allow(dead_code)]
fn _unused(node: &Node) -> Option<&Token> {
    first_token(node)
}
