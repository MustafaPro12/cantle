//! Gradual compile-time tensor shape checking (`E0501`).
//!
//! Cantle's tensors are runtime values, so shapes are checked *gradually*:
//! the analysis follows tensor shapes through a function body and reports
//! `E0501` only when it is certain that an operation cannot succeed. When a
//! shape is not known statically — a function parameter, the result of a
//! user function, a value that depends on run-time control flow — the
//! analysis stays silent instead of guessing.
//!
//! What is tracked:
//!
//! * constructors whose shape is a constant list: `zeros`, `ones`, `full`,
//!   `rand`, `randn`, `randint`, `arange`, `from_list`, `one_hot`,
//!   `zeros_like`, `ones_like`;
//! * elementwise operations and comparisons with NumPy broadcasting
//!   (`add`, `sub`, `mul`, `div`, `maximum`, `minimum`, `pow`, `eq`, `ne`,
//!   `lt`, `le`, `gt`, `ge`, and the operators `+ - * /` on tensors);
//! * `matmul` with NumPy rank rules (1-D promotion, batch broadcasting);
//! * shape operations: `transpose`, `swap_axes`, `reshape`, `ravel` /
//!   `flatten`, `slice`, `get`, `index_select`, `cat`, `stack`;
//! * reductions: `sum`, `mean`, `max`, `min` (with and without `axis`);
//! * shape-preserving unary operations, `softmax` and the two losses;
//! * local bindings (`let`, assignment, shadowing), branches and loops.
//!
//! Dimension expressions are folded to integers from literals, arithmetic,
//! parentheses and `const` items of the module.
//!
//! Soundness rules that keep the check free of false positives:
//!
//! * a value the analysis cannot classify is `Other`, and operations on
//!   `Other` operands produce an unknown shape without a diagnostic;
//! * `if` / `match` branches are analysed on copies of the environment and
//!   joined afterwards: a name keeps a known shape only when every branch
//!   agrees, otherwise it becomes unknown;
//! * a loop body is analysed with every variable it assigns set to unknown
//!   before the first iteration, because a loop-carried value can change
//!   shape between iterations (`t = t.transpose()`);
//! * after a reported mismatch the expression has an unknown shape, so one
//!   mistake yields one diagnostic instead of a cascade.
//!
//! Method calls (`t.matmul(w)`, `w.transpose()`, ...) are handled by the same
//! table as the `std.tensor.*` functions: the runtime prepends the receiver
//! as the first argument, and so does this module.

use std::collections::{HashMap, HashSet};

use cantle_diag::{Diagnostic, Span};
use cantle_parser::{Node, NodeKind, Tree};

use crate::builtins;
use crate::codes;
use crate::collect::{ImportEntry, ModuleIndex};
use crate::syntax::{
    block_of, child_nodes, first_ident, first_node, is_expr_node, is_pattern_node, node_of,
    nodes_of, path_seg_names, tokens,
};

/// Abstract shape of a tensor value.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Shape {
    /// Every dimension is known; an empty vector is a 0-d (scalar) tensor.
    Known(Vec<usize>),
    /// Known to be a tensor, but the shape or rank is not known statically.
    Unknown,
}

/// Abstract value of an expression.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Val {
    /// A tensor value.
    Tensor(Shape),
    /// A number or boolean known not to be a tensor. Broadcasting treats it
    /// like a 0-d tensor, so `t * 2.0` keeps the shape of `t`.
    Scalar,
    /// A value the analysis cannot classify: a parameter, the result of a
    /// user function, a field, an element of a list, ...
    Other,
}

impl Val {
    /// The value as a known dimension list, if it is a tensor of known shape.
    fn known(&self) -> Option<&Vec<usize>> {
        match self {
            Val::Tensor(Shape::Known(dims)) => Some(dims),
            _ => None,
        }
    }

    /// True when the value is a tensor (of known or unknown shape).
    fn is_tensor(&self) -> bool {
        matches!(self, Val::Tensor(_))
    }
}

/// What a local name is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Binding {
    /// A tensor with the given shape.
    Tensor(Shape),
    /// A non-tensor scalar (a number or boolean).
    Scalar,
    /// Anything else: a string, a list, a struct, a closure, ...
    NotTensor,
}

impl Binding {
    /// The binding that corresponds to an abstract value.
    fn of(val: &Val) -> Binding {
        match val {
            Val::Tensor(s) => Binding::Tensor(s.clone()),
            Val::Scalar => Binding::Scalar,
            Val::Other => Binding::NotTensor,
        }
    }

    /// The abstract value a read of this binding produces.
    fn value(&self) -> Val {
        match self {
            Binding::Tensor(s) => Val::Tensor(s.clone()),
            Binding::Scalar => Val::Scalar,
            Binding::NotTensor => Val::Other,
        }
    }
}

/// One lexical scope: local name to binding. A scope records non-tensor
/// bindings too, so that a `let` shadows an outer tensor instead of leaking
/// the outer shape through it.
type Scope = HashMap<String, Binding>;

/// The shape analysis over one parsed module.
struct Analyzer<'a> {
    src: &'a str,
    index: &'a ModuleIndex,
    diags: Vec<Diagnostic>,
    /// Lexical scopes of local bindings; the last entry is the innermost.
    scopes: Vec<Scope>,
    /// Folded integer constants (`const N = 3`) of the module.
    consts: HashMap<String, i64>,
    /// Spans already reported, so one bad expression yields one diagnostic.
    reported: HashSet<(usize, usize)>,
}

/// Runs the shape analysis over `tree` and returns its `E0501` diagnostics.
///
/// `index` is the module index built by the collector; it supplies the import
/// table used to recognise `std.tensor.*` calls under any import form.
pub fn check_shapes(tree: &Tree, src: &str, index: &ModuleIndex) -> Vec<Diagnostic> {
    let mut analyzer = Analyzer {
        src,
        index,
        diags: Vec::new(),
        scopes: vec![HashMap::new()],
        consts: HashMap::new(),
        reported: HashSet::new(),
    };
    analyzer.collect_consts(&tree.root);
    analyzer.walk_items(&tree.root);
    analyzer.diags
}

impl<'a> Analyzer<'a> {
    // ------------------------------------------------------------ items --

    /// Folds the module's integer `const` items in source order. A constant
    /// that refers to an earlier one (`const N = M * 2`) is folded too; a
    /// constant that cannot be folded is simply left out.
    fn collect_consts(&mut self, node: &Node) {
        if node.kind == NodeKind::ConstItem {
            if let Some(name) = first_ident(node, self.src) {
                if let Some(init) = child_nodes(node).into_iter().find(|n| is_expr_node(n.kind)) {
                    if let Some(value) = self.int_expr(init) {
                        self.consts.insert(name, value);
                    }
                }
            }
            return;
        }
        for child in child_nodes(node) {
            self.collect_consts(child);
        }
    }

    /// Checks every function body in the tree: free functions, `impl`
    /// methods, `test` and `bench` blocks. Nested `fn` items inside a body
    /// are checked from [`Analyzer::stmt`].
    fn walk_items(&mut self, node: &Node) {
        match node.kind {
            NodeKind::FnItem | NodeKind::TestItem | NodeKind::BenchItem => {
                if let Some(body) = block_of(node) {
                    self.check_body(body);
                }
            }
            NodeKind::ImplItem | NodeKind::ActorItem => {
                for child in child_nodes(node) {
                    if child.kind == NodeKind::FnItem {
                        if let Some(body) = block_of(child) {
                            self.check_body(body);
                        }
                    }
                }
            }
            NodeKind::Program | NodeKind::ModItem => {
                for child in child_nodes(node) {
                    self.walk_items(child);
                }
            }
            _ => {}
        }
    }

    /// Analyses one function body with an empty environment: parameters are
    /// `Other` because the analysis does not know what callers pass.
    fn check_body(&mut self, body: &Node) {
        let saved = std::mem::take(&mut self.scopes);
        self.scopes = vec![HashMap::new()];
        self.check_block(body);
        self.scopes = saved;
    }

    // ----------------------------------------------------------- scopes --

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    /// Looks a name up from the innermost scope outwards.
    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    /// Binds `name` in the innermost scope.
    fn bind(&mut self, name: &str, binding: Binding) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), binding);
        }
    }

    /// Assigns to an existing binding in the nearest scope that has it, or
    /// creates one in the innermost scope when the name is new.
    fn assign(&mut self, name: &str, binding: Binding) {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), binding);
                return;
            }
        }
        self.bind(name, binding);
    }

    // ------------------------------------------------------- statements --

    /// Checks a block: pushes a scope, walks the statements in order and
    /// returns the value of the trailing expression (if any).
    fn check_block(&mut self, block: &Node) -> Val {
        self.push_scope();
        let mut tail = Val::Other;
        for stmt in child_nodes(block) {
            tail = self.stmt(stmt);
        }
        self.pop_scope();
        tail
    }

    /// Checks one statement or trailing expression and returns its value.
    fn stmt(&mut self, node: &Node) -> Val {
        match node.kind {
            NodeKind::LetStmt => self.let_stmt(node),
            NodeKind::AssignStmt => self.assign_stmt(node),
            NodeKind::ExpectStmt => {
                for child in child_nodes(node) {
                    if is_expr_node(child.kind) {
                        self.expr(child);
                    }
                }
                Val::Other
            }
            NodeKind::ExprStmt => {
                match child_nodes(node).into_iter().find(|n| is_expr_node(n.kind)) {
                    Some(e) => self.expr(e),
                    None => Val::Other,
                }
            }
            NodeKind::FnItem => {
                // A nested function: its own body, its own environment.
                if let Some(body) = block_of(node) {
                    self.check_body(body);
                }
                Val::Other
            }
            k if is_expr_node(k) => self.expr(node),
            _ => Val::Other,
        }
    }

    /// `let pattern[: Type] = init`.
    fn let_stmt(&mut self, node: &Node) -> Val {
        let kids = child_nodes(node);
        let pattern = kids.iter().find(|n| is_pattern_node(n.kind)).copied();
        let init = kids.iter().find(|n| is_expr_node(n.kind)).copied();
        let val = match init {
            Some(e) => self.expr(e),
            None => Val::Other,
        };
        if let Some(pattern) = pattern {
            let names = self.pattern_names(pattern);
            if names.len() == 1 {
                self.bind(&names[0], Binding::of(&val));
            } else {
                // Destructuring: every bound name loses any outer shape.
                for name in names {
                    self.bind(&name, Binding::NotTensor);
                }
            }
        }
        val
    }

    /// `place = value` and the compound forms `+=`, `-=`, `*=`, `/=`.
    fn assign_stmt(&mut self, node: &Node) -> Val {
        let mut exprs = child_nodes(node).into_iter().filter(|n| is_expr_node(n.kind));
        let lhs = exprs.next();
        let rhs = exprs.next();
        let op = tokens(node)
            .first()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_else(|| "=".to_string());
        let rhs_val = match rhs {
            Some(r) => self.expr(r),
            None => Val::Other,
        };
        let Some(lhs) = lhs else {
            return Val::Other;
        };
        // The left-hand side is read first: for a compound assignment it is
        // an operand of the operation.
        let lhs_val = self.expr(lhs);
        let value = if op == "=" {
            rhs_val
        } else {
            let bin = match op.as_str() {
                "+=" => "+",
                "-=" => "-",
                "*=" => "*",
                "/=" => "/",
                _ => return rhs_val,
            };
            self.binary_values(&lhs_val, &rhs_val, bin, node.span)
        };
        if lhs.kind == NodeKind::ExprPath {
            let names = path_seg_names(lhs, self.src);
            if names.len() == 1 {
                self.assign(&names[0], Binding::of(&value));
            }
        }
        value
    }

    /// Names bound by a pattern. `let x = ...` yields one name; destructuring
    /// yields several (or none for `_`).
    fn pattern_names(&self, pattern: &Node) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_pattern_names(pattern, &mut out);
        out
    }

    fn collect_pattern_names(&self, node: &Node, out: &mut Vec<String>) {
        match node.kind {
            NodeKind::PatBinding => {
                if let Some(name) = first_ident(node, self.src) {
                    out.push(name);
                }
                return;
            }
            NodeKind::PatPath => {
                let names = path_seg_names(node, self.src);
                if names.len() == 1 {
                    out.push(names[0].clone());
                }
                return;
            }
            NodeKind::PatWildcard | NodeKind::PatLiteral | NodeKind::PatNegInt => return,
            _ => {}
        }
        for child in child_nodes(node) {
            self.collect_pattern_names(child, out);
        }
    }

    // ------------------------------------------------------ expressions --

    /// Analyses an expression and returns its abstract value.
    fn expr(&mut self, node: &Node) -> Val {
        match node.kind {
            NodeKind::LitInt | NodeKind::LitFloat | NodeKind::LitBool | NodeKind::LitChar => {
                Val::Scalar
            }
            NodeKind::ExprParen => match first_node(node) {
                Some(inner) => self.expr(inner),
                None => Val::Other,
            },
            NodeKind::ExprPath => self.path_val(node),
            NodeKind::ExprBinary => self.binary_expr(node),
            NodeKind::ExprUnary => self.unary_expr(node),
            NodeKind::ExprCall => self.call_expr(node),
            NodeKind::ExprIf => self.if_expr(node),
            NodeKind::ExprMatch => self.match_expr(node),
            NodeKind::ExprWhile => {
                if let Some(cond) = node_of(node, NodeKind::Condition) {
                    self.condition(cond);
                }
                if let Some(body) = block_of(node) {
                    self.check_loop_body(body);
                }
                Val::Other
            }
            NodeKind::ExprFor => {
                let kids = child_nodes(node);
                let pattern = kids.iter().find(|n| is_pattern_node(n.kind)).copied();
                if let Some(iterable) = kids.iter().find(|n| is_expr_node(n.kind)) {
                    self.expr(iterable);
                }
                // The loop variable holds an element of the iterable, which
                // the analysis does not track.
                self.push_scope();
                if let Some(pattern) = pattern {
                    for name in self.pattern_names(pattern) {
                        self.bind(&name, Binding::NotTensor);
                    }
                }
                if let Some(body) = block_of(node) {
                    self.check_loop_body(body);
                }
                self.pop_scope();
                Val::Other
            }
            NodeKind::ExprLoop => {
                if let Some(body) = block_of(node) {
                    self.check_loop_body(body);
                }
                Val::Other
            }
            NodeKind::ExprLabeled => {
                if let Some(inner) = first_node(node).filter(|n| is_expr_node(n.kind)) {
                    self.expr(inner);
                }
                Val::Other
            }
            NodeKind::ExprBlock => match block_of(node) {
                Some(block) => self.check_block(block),
                None => Val::Other,
            },
            NodeKind::ExprUnsafe | NodeKind::ExprRegion => match block_of(node) {
                Some(block) => self.check_block(block),
                None => Val::Other,
            },
            NodeKind::ExprClosure => self.closure_expr(node),
            NodeKind::ExprReturn | NodeKind::ExprBreak | NodeKind::ExprContinue => {
                for child in child_nodes(node) {
                    if is_expr_node(child.kind) {
                        self.expr(child);
                    }
                }
                Val::Other
            }
            NodeKind::ExprSelf | NodeKind::LitStr | NodeKind::LitRawStr | NodeKind::LitNull => {
                Val::Other
            }
            // Everything else (arrays, tuples, struct literals, ranges, field
            // access, indexing, `?`, ...) is not a tensor. Its sub-expressions
            // are still analysed for their own diagnostics.
            _ => {
                for child in child_nodes(node) {
                    self.stmt(child);
                }
                Val::Other
            }
        }
    }

    /// A plain name: a local binding, a folded constant, or something else.
    fn path_val(&self, node: &Node) -> Val {
        let names = path_seg_names(node, self.src);
        if names.len() != 1 {
            return Val::Other;
        }
        match self.lookup(&names[0]) {
            Some(binding) => binding.value(),
            None if self.consts.contains_key(&names[0]) => Val::Scalar,
            None => Val::Other,
        }
    }

    /// The condition of an `if` or `while`: every expression inside it.
    fn condition(&mut self, cond: &Node) {
        for child in child_nodes(cond) {
            self.stmt(child);
        }
    }

    /// `-x`, `!x`.
    fn unary_expr(&mut self, node: &Node) -> Val {
        let op = tokens(node)
            .first()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let operand = match child_nodes(node).into_iter().find(|n| is_expr_node(n.kind)) {
            Some(e) => self.expr(e),
            None => return Val::Other,
        };
        match op.as_str() {
            "-" | "+" => operand,
            "!" => Val::Scalar,
            _ => Val::Other,
        }
    }

    /// `a op b`.
    fn binary_expr(&mut self, node: &Node) -> Val {
        let op = tokens(node)
            .first()
            .map(|t| t.text(self.src).to_string())
            .unwrap_or_default();
        let mut operands = child_nodes(node).into_iter().filter(|n| is_expr_node(n.kind));
        let lhs = match operands.next() {
            Some(e) => self.expr(e),
            None => return Val::Other,
        };
        let rhs = match operands.next() {
            Some(e) => self.expr(e),
            None => return Val::Other,
        };
        match op.as_str() {
            // The arithmetic operators dispatch to the elementwise tensor
            // operations when an operand is a tensor.
            "+" | "-" | "*" | "/" => self.binary_values(&lhs, &rhs, &op, node.span),
            // `==` and `!=` work on tensors and produce a `Bool`; the ordering
            // operators only work on scalars (the type checker rejects them
            // on tensors).
            "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                if matches!(op.as_str(), "==" | "!=") || !(lhs.is_tensor() || rhs.is_tensor()) {
                    Val::Scalar
                } else {
                    Val::Other
                }
            }
            "&&" | "||" => Val::Scalar,
            _ => Val::Other,
        }
    }

    /// The result of an elementwise binary operation on two abstract values.
    ///
    /// A non-tensor scalar behaves like a 0-d tensor, so `t * 2.0` keeps the
    /// shape of `t`. An operand that is not classified at all could be a
    /// tensor of any shape, so a tensor meeting one loses its known shape.
    fn binary_values(&mut self, lhs: &Val, rhs: &Val, op: &str, span: Span) -> Val {
        match (lhs, rhs) {
            (Val::Tensor(Shape::Known(a)), Val::Tensor(Shape::Known(b))) => match broadcast(a, b) {
                Some(dims) => Val::Tensor(Shape::Known(dims)),
                None => {
                    let (axis, da, db) = first_mismatch(a, b);
                    self.shape_error(
                        span,
                        format!(
                            "`{}`: shapes {} and {} cannot be broadcast together",
                            op,
                            fmt_shape(a),
                            fmt_shape(b)
                        ),
                        &format!("axis {} has size {} on the left and {} on the right", axis, da, db),
                        "broadcasting aligns shapes from the right; each pair of dimensions must be equal or one of them must be 1",
                    );
                    Val::Tensor(Shape::Unknown)
                }
            },
            (Val::Tensor(shape), Val::Scalar) | (Val::Scalar, Val::Tensor(shape)) => {
                Val::Tensor(shape.clone())
            }
            (Val::Tensor(_), _) | (_, Val::Tensor(_)) => Val::Tensor(Shape::Unknown),
            (Val::Scalar, Val::Scalar) => Val::Scalar,
            _ => Val::Other,
        }
    }

    /// `if cond { .. } else { .. }`. Both branches are analysed on copies of
    /// the environment, which are joined afterwards.
    fn if_expr(&mut self, node: &Node) -> Val {
        if let Some(cond) = node_of(node, NodeKind::Condition) {
            self.condition(cond);
        }
        let before = self.snapshot();
        let then_val = match block_of(node) {
            Some(block) => self.check_block(block),
            None => Val::Other,
        };
        let after_then = self.snapshot();
        let Some(else_branch) = node_of(node, NodeKind::ElseBranch) else {
            // Without an `else`, the branch may not run at all.
            self.restore(join_stacks(&[before, after_then]));
            return Val::Other;
        };
        self.restore(before);
        let else_val = if let Some(inner) = node_of(else_branch, NodeKind::ExprIf) {
            self.expr(inner)
        } else if let Some(block) = block_of(else_branch) {
            self.check_block(block)
        } else {
            Val::Other
        };
        let after_else = self.snapshot();
        self.restore(join_stacks(&[after_then, after_else]));
        join_values(&then_val, &else_val)
    }

    /// `match scrutinee { arm => body, ... }`. Every arm is analysed on a copy
    /// of the environment and the copies are joined afterwards.
    fn match_expr(&mut self, node: &Node) -> Val {
        if let Some(scrutinee) = first_node(node).filter(|n| is_expr_node(n.kind)) {
            self.expr(scrutinee);
        }
        let base = self.snapshot();
        let mut results: Vec<Vec<Scope>> = Vec::new();
        let mut values: Vec<Val> = Vec::new();
        for arm in nodes_of(node, NodeKind::MatchArm) {
            self.restore(base.clone());
            let exprs: Vec<&Node> = child_nodes(arm)
                .into_iter()
                .filter(|n| is_expr_node(n.kind))
                .collect();
            // A guard (if any) is the first expression, the body the last.
            let (guard, body) = if exprs.len() >= 2 {
                (Some(exprs[0]), exprs.last().copied())
            } else {
                (None, exprs.last().copied())
            };
            if let Some(guard) = guard {
                self.expr(guard);
            }
            // Pattern bindings hold values the analysis does not track.
            let names = child_nodes(arm)
                .into_iter()
                .find(|n| is_pattern_node(n.kind))
                .map(|p| self.pattern_names(p))
                .unwrap_or_default();
            self.push_scope();
            for name in names {
                self.bind(&name, Binding::NotTensor);
            }
            let value = match body {
                Some(body) => self.expr(body),
                None => Val::Other,
            };
            self.pop_scope();
            values.push(value);
            results.push(self.snapshot());
        }
        if results.is_empty() {
            return Val::Other;
        }
        self.restore(join_stacks(&results));
        values
            .into_iter()
            .reduce(|a, b| join_values(&a, &b))
            .unwrap_or(Val::Other)
    }

    /// A closure: its parameters are unknown values and its body is analysed
    /// in its own scope. The closure itself is not a tensor.
    fn closure_expr(&mut self, node: &Node) -> Val {
        self.push_scope();
        for child in child_nodes(node) {
            if child.kind == NodeKind::ClosureParam || child.kind == NodeKind::ClosureParams {
                for name in self.pattern_names(child) {
                    self.bind(&name, Binding::NotTensor);
                }
            }
        }
        let body = child_nodes(node).into_iter().find(|n| {
            is_expr_node(n.kind)
                && n.kind != NodeKind::ClosureParams
                && n.kind != NodeKind::ClosureParam
        });
        if let Some(body) = body {
            self.expr(body);
        }
        self.pop_scope();
        Val::Other
    }

    // ----------------------------------------------------- control flow --

    /// A snapshot of every scope, used to analyse branches on copies.
    fn snapshot(&self) -> Vec<Scope> {
        self.scopes.clone()
    }

    /// Restores a snapshot taken with [`Analyzer::snapshot`].
    fn restore(&mut self, snapshot: Vec<Scope>) {
        if snapshot.len() == self.scopes.len() {
            self.scopes = snapshot;
        }
    }

    /// Analyses a loop body soundly: every variable the body assigns may hold
    /// a different value at the top of the next iteration, so tensor bindings
    /// among them are widened to an unknown shape before the first iteration.
    /// A loop may run zero times, so the widened environment is also the one
    /// that holds after the loop.
    fn check_loop_body(&mut self, body: &Node) {
        let mut assigned = HashSet::new();
        self.collect_assigned(body, &mut assigned);
        for scope in self.scopes.iter_mut() {
            for name in &assigned {
                if let Some(binding) = scope.get_mut(name) {
                    if matches!(binding, Binding::Tensor(_)) {
                        *binding = Binding::Tensor(Shape::Unknown);
                    }
                }
            }
        }
        let before = self.snapshot();
        self.check_block(body);
        self.restore(before);
    }

    /// Collects the names assigned anywhere inside `node`.
    fn collect_assigned(&self, node: &Node, out: &mut HashSet<String>) {
        if node.kind == NodeKind::AssignStmt {
            if let Some(lhs) = child_nodes(node).into_iter().find(|n| is_expr_node(n.kind)) {
                if lhs.kind == NodeKind::ExprPath {
                    let names = path_seg_names(lhs, self.src);
                    if names.len() == 1 {
                        out.insert(names[0].clone());
                    }
                }
            }
        }
        for child in child_nodes(node) {
            self.collect_assigned(child, out);
        }
    }

    // ------------------------------------------------------------ calls --

    /// `callee(args...)`.
    fn call_expr(&mut self, node: &Node) -> Val {
        let kids = child_nodes(node);
        let callee = kids.iter().find(|n| is_expr_node(n.kind)).copied();
        let args: Vec<&Node> = node_of(node, NodeKind::ArgList)
            .map(|list| {
                child_nodes(list)
                    .into_iter()
                    .filter(|n| n.kind == NodeKind::Arg)
                    .collect()
            })
            .unwrap_or_default();
        // A trailing block argument (`Column(...) { ... }`) is a block.
        if let Some(block) = block_of(node) {
            self.check_block(block);
        }
        // Arguments are evaluated left to right.
        let values: Vec<Val> = args.iter().map(|a| self.arg_value(a)).collect();
        let nodes: Vec<Option<&Node>> = args.iter().map(|a| Self::arg_expr(a)).collect();
        let Some(callee) = callee else {
            return Val::Other;
        };
        self.dispatch_call(callee, &values, &nodes, node.span)
    }

    /// The value expression of an `Arg` node (`name: value` carries a name
    /// token in front of the value).
    fn arg_expr(arg: &Node) -> Option<&Node> {
        child_nodes(arg).into_iter().find(|n| is_expr_node(n.kind))
    }

    /// Analyses the value expression of an `Arg` node.
    fn arg_value(&mut self, arg: &Node) -> Val {
        match Self::arg_expr(arg) {
            Some(e) => self.expr(e),
            None => Val::Other,
        }
    }

    /// Resolves the callee of a call to a `std.tensor` operation and checks
    /// the arguments against it.
    fn dispatch_call(
        &mut self,
        callee: &Node,
        values: &[Val],
        nodes: &[Option<&Node>],
        span: Span,
    ) -> Val {
        match callee.kind {
            NodeKind::ExprParen => match first_node(callee) {
                Some(inner) => self.dispatch_call(inner, values, nodes, span),
                None => Val::Other,
            },
            NodeKind::ExprTurbofish => match first_node(callee).filter(|n| is_expr_node(n.kind)) {
                Some(inner) => self.dispatch_call(inner, values, nodes, span),
                None => Val::Other,
            },
            NodeKind::ExprPath => {
                // A bare name: only a tensor operation when the import table
                // says so (`use std.tensor.*`, `use std.tensor.zeros`).
                let names = path_seg_names(callee, self.src);
                match self.tensor_fn_path(&names) {
                    Some(path) => {
                        let op = op_name(&path);
                        self.tensor_op(op, values, nodes, span)
                    }
                    None => Val::Other,
                }
            }
            NodeKind::ExprField | NodeKind::ExprPathAccess => {
                // Function form: `std.tensor.matmul(a, b)` or, after
                // `use std.tensor`, `tensor.matmul(a, b)`.
                if let Some(names) = self.dotted_names(callee) {
                    if let Some(path) = self.tensor_fn_path(&names) {
                        let op = op_name(&path);
                        return self.tensor_op(op, values, nodes, span);
                    }
                }
                // Method form: `receiver.method(args...)`. The runtime
                // prepends the receiver as the first argument of the
                // `std.tensor` operation, so the analysis does the same.
                let method = tokens(callee)
                    .last()
                    .map(|t| t.text(self.src).to_string())
                    .unwrap_or_default();
                let Some(base) = child_nodes(callee)
                    .into_iter()
                    .find(|n| is_expr_node(n.kind))
                else {
                    return Val::Other;
                };
                let receiver = self.expr(base);
                let op = canonical_op(&method);
                if !is_tensor_op(op) {
                    return Val::Other;
                }
                let mut full_values = Vec::with_capacity(values.len() + 1);
                full_values.push(receiver);
                full_values.extend_from_slice(values);
                let mut full_nodes: Vec<Option<&Node>> = Vec::with_capacity(nodes.len() + 1);
                full_nodes.push(None);
                full_nodes.extend_from_slice(nodes);
                self.tensor_op(op, &full_values, &full_nodes, span)
            }
            _ => {
                // A closure or function value: analyse the callee expression.
                self.expr(callee);
                Val::Other
            }
        }
    }

    /// The dotted name chain of a callee such as `std.tensor.matmul` or
    /// `value.method`; `None` when the chain is rooted at a call or another
    /// expression that is not a plain path.
    fn dotted_names(&self, node: &Node) -> Option<Vec<String>> {
        match node.kind {
            NodeKind::ExprPath => {
                let names = path_seg_names(node, self.src);
                if names.is_empty() {
                    None
                } else {
                    Some(names)
                }
            }
            NodeKind::ExprField | NodeKind::ExprPathAccess => {
                let base = child_nodes(node)
                    .into_iter()
                    .find(|n| is_expr_node(n.kind))?;
                let mut names = self.dotted_names(base)?;
                names.push(tokens(node).last()?.text(self.src).to_string());
                Some(names)
            }
            _ => None,
        }
    }

    /// The canonical `std.tensor.*` path of a called name, if the name
    /// certainly refers to a tensor operation. Returns `None` when the name
    /// may be a local, a user function, a struct constructor, another
    /// built-in, or anything else the analysis should not touch.
    fn tensor_fn_path(&self, names: &[String]) -> Option<String> {
        let first = names.first()?;
        if names.len() >= 2 {
            if first == "std" {
                let dotted = names.join(".");
                return if dotted.starts_with("std.tensor.") {
                    Some(dotted)
                } else {
                    None
                };
            }
            // `use std.tensor` brings the module itself into scope, so
            // `tensor.zeros(...)` is `std.tensor.zeros(...)`.
            if self.lookup(first).is_none()
                && matches!(self.index.imports.names.get(first), Some(ImportEntry::Module))
                && !self.index.imports.dynamic
                && (first == "tensor" || first == "grad")
            {
                return Some(format!("std.{}", names.join(".")));
            }
            return None;
        }
        let name = first.as_str();
        // A local binding, user function, struct or constant with this name
        // shadows any import.
        if self.lookup(name).is_some()
            || self.index.fns.contains_key(name)
            || self.index.structs.contains_key(name)
            || self.index.consts.contains_key(name)
        {
            return None;
        }
        if let Some(entry) = self.index.imports.names.get(name) {
            return match entry {
                ImportEntry::BuiltinFn(path) if path.starts_with("std.tensor.") => {
                    Some(path.to_string())
                }
                ImportEntry::BuiltinFn(_) | ImportEntry::BuiltinConst(_) | ImportEntry::Module => {
                    None
                }
                // `use std.tensor.zeros`: the collector does not know tensor
                // operations, so the import names the operation directly.
                ImportEntry::Unknown if is_tensor_op(canonical_op(name)) => {
                    Some(format!("std.tensor.{name}"))
                }
                ImportEntry::Unknown => None,
            };
        }
        if builtins::builtin_fn(name).is_some() || builtins::prelude_builtin(name).is_some() {
            return None;
        }
        // A glob import (`use std.tensor.*`) or a dynamic import may bring the
        // name in; only the glob form is certain to mean `std.tensor`.
        if self.index.imports.glob
            && !self.index.imports.dynamic
            && is_tensor_op(canonical_op(name))
        {
            return Some(format!("std.tensor.{name}"));
        }
        None
    }

    // ----------------------------------------------------- tensor rules --

    /// Checks one `std.tensor` operation. `args[0]` is the tensor operand in
    /// both the function form and the method form.
    fn tensor_op(
        &mut self,
        op: &str,
        args: &[Val],
        nodes: &[Option<&Node>],
        span: Span,
    ) -> Val {
        match op {
            // ---- constructors ----
            "zeros" | "ones" | "rand" | "randn" | "full" => self.shape_arg(args, nodes, 0),
            "randint" => self.shape_arg(args, nodes, 2),
            "zeros_like" | "ones_like" => same_shape(args, 0),
            "arange" => self.arange_shape(args, nodes),
            "from_list" => match nodes.first().and_then(|n| *n).and_then(|n| self.list_shape(n)) {
                Some(dims) => Val::Tensor(Shape::Known(dims)),
                None => Val::Tensor(Shape::Unknown),
            },
            "one_hot" => {
                let Some(len) = nodes
                    .first()
                    .and_then(|n| *n)
                    .map(unwrap_paren)
                    .filter(|n| n.kind == NodeKind::ExprArray)
                    .map(array_len)
                else {
                    return Val::Tensor(Shape::Unknown);
                };
                match self.arg_int(nodes, 1) {
                    Some(classes) if classes > 0 => {
                        Val::Tensor(Shape::Known(vec![len, classes as usize]))
                    }
                    _ => Val::Tensor(Shape::Unknown),
                }
            }
            "randperm" => match self.arg_int(nodes, 0) {
                Some(n) if n >= 0 => Val::Tensor(Shape::Known(vec![n as usize])),
                _ => Val::Tensor(Shape::Unknown),
            },

            // ---- operations that do not produce a tensor ----
            "ndim" | "size" | "numel" | "item" | "equal" | "allclose" | "is_leaf"
            | "requires_grad" => Val::Scalar,
            "shape" | "to_list" | "to_int_list" | "to_string" | "argmax" | "manual_seed"
            | "backward" | "zero_grad" | "assign" | "set" | "set_at" | "no_grad"
            | "is_grad_enabled" | "grad" => Val::Other,

            // ---- unary operations that keep the shape ----
            "neg" | "abs" | "exp" | "log" | "sqrt" | "tanh" | "relu" | "sigmoid" | "gelu"
            | "square" | "clamp" | "detach" | "clone" | "softmax" => same_shape(args, 0),

            // ---- elementwise binary operations and comparisons ----
            "add" | "sub" | "mul" | "div" | "maximum" | "minimum" | "pow" | "eq" | "ne" | "lt"
            | "le" | "gt" | "ge" => match (args.first(), args.get(1)) {
                (Some(a), Some(b)) => self.binary_values(a, b, op, span),
                _ => Val::Other,
            },

            // ---- matrix multiplication ----
            "matmul" => self.matmul(args, span),

            // ---- shape operations ----
            "transpose" => match args.first().and_then(|v| v.known()) {
                Some(dims) => {
                    if args.len() == 1 {
                        let mut out = dims.clone();
                        out.reverse();
                        Val::Tensor(Shape::Known(out))
                    } else if args.len() == 3 {
                        match self.swapped(dims, nodes, 1, 2) {
                            Some(out) => Val::Tensor(Shape::Known(out)),
                            None => Val::Tensor(Shape::Unknown),
                        }
                    } else {
                        // The 2-argument form is a run-time error.
                        Val::Tensor(Shape::Unknown)
                    }
                }
                None => same_shape(args, 0),
            },
            "swap_axes" => match args.first().and_then(|v| v.known()) {
                Some(dims) if args.len() == 3 => match self.swapped(dims, nodes, 1, 2) {
                    Some(out) => Val::Tensor(Shape::Known(out)),
                    None => Val::Tensor(Shape::Unknown),
                },
                _ => same_shape(args, 0),
            },
            "reshape" => self.reshape(args, nodes, span),
            "ravel" => match args.first().and_then(|v| v.known()) {
                Some(dims) => match dims.iter().try_fold(1usize, |acc, d| acc.checked_mul(*d)) {
                    Some(n) => Val::Tensor(Shape::Known(vec![n])),
                    None => Val::Tensor(Shape::Unknown),
                },
                None => same_shape(args, 0),
            },
            "slice" => self.slice(args, nodes),
            "get" => self.get(args, nodes),
            "index_select" => self.index_select(args, nodes),
            "cat" => self.cat_or_stack(args, nodes, span, false),
            "stack" => self.cat_or_stack(args, nodes, span, true),

            // ---- reductions ----
            "sum" | "mean" | "max" | "min" => self.reduction(args, nodes),

            // ---- losses: always 0-d tensors ----
            "cross_entropy" => Val::Tensor(Shape::Known(Vec::new())),
            "mse_loss" => {
                if let (Some(a), Some(b)) = (args.first().and_then(|v| v.known()), args.get(1).and_then(|v| v.known())) {
                    if broadcast(a, b).is_none() {
                        let (axis, da, db) = first_mismatch(a, b);
                        self.shape_error(
                            span,
                            format!(
                                "`mse_loss`: shapes {} and {} cannot be broadcast together",
                                fmt_shape(a),
                                fmt_shape(b)
                            ),
                            &format!("axis {} has size {} on the left and {} on the right", axis, da, db),
                            "the prediction and the target must have the same shape or broadcast to one",
                        );
                    }
                }
                Val::Tensor(Shape::Known(Vec::new()))
            }

            // Unknown `std.tensor` operation: stay silent.
            _ => Val::Other,
        }
    }

    /// The shape of a constructor whose shape is the argument at `index`
    /// (`zeros([2, 3])`, `randint(0, 10, [4])`).
    fn shape_arg(&self, args: &[Val], nodes: &[Option<&Node>], index: usize) -> Val {
        if args.len() <= index {
            return Val::Other;
        }
        match nodes
            .get(index)
            .and_then(|n| *n)
            .and_then(|n| self.shape_literal(n))
            .and_then(|dims| dims_usize(&dims))
        {
            Some(dims) => Val::Tensor(Shape::Known(dims)),
            None => Val::Tensor(Shape::Unknown),
        }
    }

    /// `arange(end)`, `arange(start, end)`, `arange(start, end, step)`.
    fn arange_shape(&self, args: &[Val], nodes: &[Option<&Node>]) -> Val {
        if args.is_empty() || args.len() > 3 {
            return Val::Other;
        }
        let mut bounds = Vec::new();
        for i in 0..args.len() {
            match self.arg_int(nodes, i) {
                Some(v) => bounds.push(v as i128),
                None => return Val::Tensor(Shape::Unknown),
            }
        }
        let (start, end, step) = match bounds.as_slice() {
            [end] => (0, *end, 1),
            [start, end] => (*start, *end, 1),
            [start, end, step] => (*start, *end, *step),
            _ => return Val::Tensor(Shape::Unknown),
        };
        if step == 0 {
            return Val::Tensor(Shape::Unknown);
        }
        let span = end - start;
        // `ceil(span / step)`, clamped at zero: the runtime counts
        // `((end - start) / step).ceil()` and returns an empty tensor when the
        // count is not positive.
        let count = if (span > 0) == (step > 0) {
            (span.abs() + step.abs() - 1) / step.abs()
        } else {
            0
        };
        match usize::try_from(count) {
            Ok(n) => Val::Tensor(Shape::Known(vec![n])),
            Err(_) => Val::Tensor(Shape::Unknown),
        }
    }

    /// The shape of a nested numeric list literal (`from_list([[1, 2], [3, 4]])`).
    /// Returns `None` for anything that is not a list of numbers of one
    /// consistent shape.
    fn list_shape(&self, node: &Node) -> Option<Vec<usize>> {
        let node = unwrap_paren(node);
        if node.kind == NodeKind::ExprArray {
            let items: Vec<&Node> = child_nodes(node)
                .into_iter()
                .filter(|n| is_expr_node(n.kind))
                .collect();
            if items.is_empty() {
                return Some(vec![0]);
            }
            let first = self.list_shape(items[0])?;
            for item in &items[1..] {
                if self.list_shape(item)? != first {
                    return None;
                }
            }
            let mut dims = vec![items.len()];
            dims.extend(first);
            return Some(dims);
        }
        match node.kind {
            // A number is a 0-d leaf of the nested list.
            NodeKind::LitInt | NodeKind::LitFloat => Some(Vec::new()),
            NodeKind::ExprUnary => match first_node(node) {
                Some(n) if matches!(n.kind, NodeKind::LitInt | NodeKind::LitFloat) => {
                    Some(Vec::new())
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// `matmul(a, b)` / `a.matmul(b)` with NumPy rank rules.
    fn matmul(&mut self, args: &[Val], span: Span) -> Val {
        let (Some(a), Some(b)) = (args.first(), args.get(1)) else {
            return Val::Other;
        };
        let (Some(x), Some(y)) = (a.known(), b.known()) else {
            return if a.is_tensor() || b.is_tensor() {
                Val::Tensor(Shape::Unknown)
            } else {
                Val::Other
            };
        };
        match matmul_shape(x, y) {
            Ok(dims) => Val::Tensor(Shape::Known(dims)),
            Err(reason) => {
                self.shape_error(
                    span,
                    format!(
                        "`matmul`: {} (shapes {} and {})",
                        reason,
                        fmt_shape(x),
                        fmt_shape(y)
                    ),
                    "the operands cannot be multiplied",
                    "the inner dimensions must agree: a [m, k] tensor multiplies a [k, n] tensor; 1-D operands are treated as a row on the left and a column on the right",
                );
                Val::Tensor(Shape::Unknown)
            }
        }
    }

    /// The shape after swapping two axes of `dims`.
    fn swapped(&self, dims: &[usize], nodes: &[Option<&Node>], a: usize, b: usize) -> Option<Vec<usize>> {
        let rank = dims.len() as i64;
        let i = axis_index(self.arg_int(nodes, a)?, rank)?;
        let j = axis_index(self.arg_int(nodes, b)?, rank)?;
        let mut out = dims.to_vec();
        out.swap(i, j);
        Some(out)
    }

    /// `reshape(t, [..])` / `t.reshape([..])`: one dimension may be `-1`.
    fn reshape(&mut self, args: &[Val], nodes: &[Option<&Node>], span: Span) -> Val {
        let Some(dims) = args.first().and_then(|v| v.known()) else {
            return same_shape(args, 0);
        };
        let Some(target) = nodes.get(1).and_then(|n| *n).and_then(|n| self.shape_literal(n)) else {
            return Val::Tensor(Shape::Unknown);
        };
        let Some(numel) = dims.iter().try_fold(1usize, |acc, d| acc.checked_mul(*d)) else {
            return Val::Tensor(Shape::Unknown);
        };
        match resolve_reshape(&target, numel) {
            Ok(new_dims) => Val::Tensor(Shape::Known(new_dims)),
            Err(reason) => {
                self.shape_error(
                    span,
                    format!(
                        "`reshape`: cannot reshape a tensor of {} element{} with shape {} into {}",
                        numel,
                        if numel == 1 { "" } else { "s" },
                        fmt_shape(dims),
                        fmt_target(&target)
                    ),
                    &reason,
                    "the product of the new shape must equal the number of elements; one dimension may be -1 to infer it",
                );
                Val::Tensor(Shape::Unknown)
            }
        }
    }

    /// `slice(t, start, end)` slices axis 0; `slice(t, axis, start, end)`
    /// slices any axis. Negative bounds count from the end of the axis.
    fn slice(&self, args: &[Val], nodes: &[Option<&Node>]) -> Val {
        let Some(dims) = args.first().and_then(|v| v.known()) else {
            return same_shape(args, 0);
        };
        let (axis, start_at, end_at) = match args.len() {
            3 => (0i64, 1usize, 2usize),
            4 => match self.arg_int(nodes, 1) {
                Some(axis) => (axis, 2usize, 3usize),
                None => return Val::Tensor(Shape::Unknown),
            },
            _ => return Val::Tensor(Shape::Unknown),
        };
        let rank = dims.len() as i64;
        let Some(axis) = axis_index(axis, rank) else {
            return Val::Tensor(Shape::Unknown);
        };
        let (Some(start), Some(end)) = (self.arg_int(nodes, start_at), self.arg_int(nodes, end_at)) else {
            return Val::Tensor(Shape::Unknown);
        };
        let size = dims[axis] as i64;
        let start = if start < 0 { start + size } else { start };
        let end = if end < 0 { end + size } else { end };
        // Out-of-bounds ranges are a run-time error; leave them alone here.
        if start < 0 || end > size || start > end {
            return Val::Tensor(Shape::Unknown);
        }
        let mut out = dims.clone();
        out[axis] = (end - start) as usize;
        Val::Tensor(Shape::Known(out))
    }

    /// `get(t, i)` drops axis 0; a full index (`get(t, i, j)` or
    /// `get(t, [i, j])`) yields a 0-d tensor.
    fn get(&self, args: &[Val], nodes: &[Option<&Node>]) -> Val {
        let Some(dims) = args.first().and_then(|v| v.known()) else {
            return same_shape(args, 0);
        };
        let count = if args.len() == 2 {
            match nodes.get(1).and_then(|n| *n).map(unwrap_paren) {
                Some(node) if node.kind == NodeKind::ExprArray => array_len(node),
                // A list variable is an index list of unknown length.
                _ if matches!(args.get(1), Some(Val::Scalar)) => 1,
                _ => return Val::Tensor(Shape::Unknown),
            }
        } else if args.len() > 2 {
            args.len() - 1
        } else {
            return Val::Tensor(Shape::Unknown);
        };
        if count == dims.len() {
            Val::Tensor(Shape::Known(Vec::new()))
        } else if count == 1 {
            Val::Tensor(Shape::Known(dims[1..].to_vec()))
        } else {
            Val::Tensor(Shape::Unknown)
        }
    }

    /// `index_select(t, dim, [..])`: `dim` is replaced by the index count.
    fn index_select(&self, args: &[Val], nodes: &[Option<&Node>]) -> Val {
        let Some(dims) = args.first().and_then(|v| v.known()) else {
            return same_shape(args, 0);
        };
        let Some(axis) = self.arg_int(nodes, 1).and_then(|a| axis_index(a, dims.len() as i64)) else {
            return Val::Tensor(Shape::Unknown);
        };
        let Some(len) = nodes
            .get(2)
            .and_then(|n| *n)
            .map(unwrap_paren)
            .filter(|n| n.kind == NodeKind::ExprArray)
            .map(array_len)
        else {
            return Val::Tensor(Shape::Unknown);
        };
        let mut out = dims.clone();
        out[axis] = len;
        Val::Tensor(Shape::Known(out))
    }

    /// `cat([a, b], axis)` concatenates along an axis, `stack([a, b])` adds
    /// a new leading axis. Only a list literal gives the element shapes.
    fn cat_or_stack(
        &mut self,
        args: &[Val],
        nodes: &[Option<&Node>],
        span: Span,
        stack: bool,
    ) -> Val {
        let Some(list) = nodes.first().and_then(|n| *n).map(unwrap_paren) else {
            return Val::Tensor(Shape::Unknown);
        };
        if list.kind != NodeKind::ExprArray {
            return Val::Tensor(Shape::Unknown);
        }
        let items: Vec<&Node> = child_nodes(list)
            .into_iter()
            .filter(|n| is_expr_node(n.kind))
            .collect();
        if items.is_empty() {
            return Val::Tensor(Shape::Unknown);
        }
        // Re-analysing an element is harmless: the analysis has no side
        // effects and a diagnostic is reported once per span.
        let mut shapes: Vec<Vec<usize>> = Vec::with_capacity(items.len());
        for item in &items {
            match self.expr(item) {
                Val::Tensor(Shape::Known(dims)) => shapes.push(dims),
                _ => return Val::Tensor(Shape::Unknown),
            }
        }
        if stack {
            for other in &shapes[1..] {
                if other != &shapes[0] {
                    self.shape_error(
                        span,
                        format!(
                            "`stack`: all tensors must have the same shape, found {} and {}",
                            fmt_shape(&shapes[0]),
                            fmt_shape(other)
                        ),
                        "the shapes differ",
                        "stack adds a new axis in front of tensors that all have the same shape",
                    );
                    return Val::Tensor(Shape::Unknown);
                }
            }
            let mut out = vec![items.len()];
            out.extend_from_slice(&shapes[0]);
            return Val::Tensor(Shape::Known(out));
        }
        let rank = shapes[0].len() as i64;
        let axis = if args.len() >= 2 {
            match self.arg_int(nodes, 1).and_then(|a| axis_index(a, rank)) {
                Some(axis) => axis,
                None => return Val::Tensor(Shape::Unknown),
            }
        } else if rank > 0 {
            0
        } else {
            return Val::Tensor(Shape::Unknown);
        };
        for other in &shapes[1..] {
            let compatible = other.len() == shapes[0].len()
                && (0..shapes[0].len()).all(|i| i == axis || other[i] == shapes[0][i]);
            if !compatible {
                self.shape_error(
                    span,
                    format!(
                        "`cat`: shapes {} and {} do not match along axis {}",
                        fmt_shape(&shapes[0]),
                        fmt_shape(other),
                        axis
                    ),
                    "the shapes differ outside the concatenated axis",
                    "every dimension except the concatenated one must be equal",
                );
                return Val::Tensor(Shape::Unknown);
            }
        }
        let mut out = shapes[0].clone();
        let mut total = 0usize;
        for shape in &shapes {
            match total.checked_add(shape[axis]) {
                Some(sum) => total = sum,
                None => return Val::Tensor(Shape::Unknown),
            }
        }
        out[axis] = total;
        Val::Tensor(Shape::Known(out))
    }

    /// `sum`, `mean`, `max`, `min`: without an axis the result is a 0-d
    /// tensor; with an axis that axis is removed (or kept as 1 with
    /// `keepdim`).
    fn reduction(&self, args: &[Val], nodes: &[Option<&Node>]) -> Val {
        let Some(dims) = args.first().and_then(|v| v.known()) else {
            return same_shape(args, 0);
        };
        if args.len() == 1 {
            return Val::Tensor(Shape::Known(Vec::new()));
        }
        let Some(axis) = self
            .arg_int(nodes, 1)
            .and_then(|a| axis_index(a, dims.len() as i64))
        else {
            return Val::Tensor(Shape::Unknown);
        };
        let keepdim = if args.len() >= 3 {
            match self.bool_literal(nodes, 2) {
                Some(b) => b,
                None => return Val::Tensor(Shape::Unknown),
            }
        } else {
            false
        };
        let mut out = dims.clone();
        if keepdim {
            out[axis] = 1;
        } else {
            out.remove(axis);
        }
        Val::Tensor(Shape::Known(out))
    }

    // ------------------------------------------------------ int folding --

    /// The constant value of an integer argument expression, if it can be
    /// folded (`2`, `N`, `N * 2`, `(3 - 1)`).
    fn arg_int(&self, nodes: &[Option<&Node>], index: usize) -> Option<i64> {
        self.int_expr(nodes.get(index).and_then(|n| *n)?)
    }

    /// The value of a boolean literal argument.
    fn bool_literal(&self, nodes: &[Option<&Node>], index: usize) -> Option<bool> {
        let node = nodes.get(index).and_then(|n| *n)?;
        if node.kind != NodeKind::LitBool {
            return None;
        }
        Some(self.src[node.span.start..node.span.end].trim() == "true")
    }

    /// Folds an integer constant expression.
    fn int_expr(&self, node: &Node) -> Option<i64> {
        let node = unwrap_paren(node);
        match node.kind {
            NodeKind::LitInt => parse_int_literal(&self.src[node.span.start..node.span.end]),
            NodeKind::ExprPath => {
                let names = path_seg_names(node, self.src);
                if names.len() == 1 {
                    self.consts.get(&names[0]).copied()
                } else {
                    None
                }
            }
            NodeKind::ExprUnary => {
                let op = tokens(node).first()?.text(self.src).to_string();
                let value = self.int_expr(first_node(node)?)?;
                match op.as_str() {
                    "-" => value.checked_neg(),
                    "+" => Some(value),
                    _ => None,
                }
            }
            NodeKind::ExprBinary => {
                let op = tokens(node).first()?.text(self.src).to_string();
                let mut operands = child_nodes(node).into_iter().filter(|n| is_expr_node(n.kind));
                let lhs = self.int_expr(operands.next()?)?;
                let rhs = self.int_expr(operands.next()?)?;
                match op.as_str() {
                    "+" => lhs.checked_add(rhs),
                    "-" => lhs.checked_sub(rhs),
                    "*" => lhs.checked_mul(rhs),
                    "/" if rhs != 0 => lhs.checked_div(rhs),
                    "%" if rhs != 0 => lhs.checked_rem(rhs),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Folds a shape literal such as `[2, 3]` or `[-1, 6]`. `-1` is kept as
    /// written so `reshape` can infer it.
    fn shape_literal(&self, node: &Node) -> Option<Vec<i64>> {
        let node = unwrap_paren(node);
        if node.kind != NodeKind::ExprArray {
            return None;
        }
        let mut dims = Vec::new();
        for item in child_nodes(node).into_iter().filter(|n| is_expr_node(n.kind)) {
            dims.push(self.int_expr(item)?);
        }
        Some(dims)
    }

    // ------------------------------------------------------ diagnostics --

    /// Reports an `E0501` error once per source span.
    fn shape_error(&mut self, span: Span, message: String, label: &str, help: &str) {
        if !self.reported.insert((span.start, span.end)) {
            return;
        }
        self.diags.push(
            Diagnostic::error(codes::SHAPE_MISMATCH, span, message)
                .with_label(label)
                .with_help(help),
        );
    }
}

// ---------------------------------------------------------- operations --

/// Maps a tensor operation alias to its canonical name.
fn canonical_op(name: &str) -> &str {
    match name {
        "mm" => "matmul",
        "t" => "transpose",
        "clip" => "clamp",
        "at" => "get",
        "copy" => "clone",
        "tolist" => "to_list",
        "str" => "to_string",
        "flatten" => "ravel",
        _ => name,
    }
}

/// The canonical operation name of a `std.tensor.*` path.
fn op_name(path: &str) -> &str {
    canonical_op(path.rsplit('.').next().unwrap_or(path))
}

/// True for the operation names `std.tensor` provides. Used to recognise
/// imported tensor operations (`use std.tensor.zeros`, `use std.tensor.*`).
fn is_tensor_op(op: &str) -> bool {
    matches!(
        op,
        "zeros"
            | "ones"
            | "full"
            | "arange"
            | "rand"
            | "randn"
            | "randint"
            | "randperm"
            | "manual_seed"
            | "from_list"
            | "one_hot"
            | "zeros_like"
            | "ones_like"
            | "shape"
            | "ndim"
            | "size"
            | "numel"
            | "to_list"
            | "to_int_list"
            | "to_string"
            | "item"
            | "is_leaf"
            | "requires_grad"
            | "detach"
            | "clone"
            | "equal"
            | "allclose"
            | "neg"
            | "abs"
            | "exp"
            | "log"
            | "sqrt"
            | "tanh"
            | "relu"
            | "sigmoid"
            | "gelu"
            | "clamp"
            | "pow"
            | "square"
            | "add"
            | "sub"
            | "mul"
            | "div"
            | "maximum"
            | "minimum"
            | "eq"
            | "ne"
            | "lt"
            | "le"
            | "gt"
            | "ge"
            | "matmul"
            | "transpose"
            | "swap_axes"
            | "sum"
            | "mean"
            | "max"
            | "min"
            | "argmax"
            | "softmax"
            | "cross_entropy"
            | "mse_loss"
            | "reshape"
            | "ravel"
            | "slice"
            | "get"
            | "set"
            | "set_at"
            | "assign"
            | "index_select"
            | "cat"
            | "stack"
            | "grad"
            | "backward"
            | "zero_grad"
            | "no_grad"
            | "is_grad_enabled"
    )
}

/// The value of an operation that keeps the shape of its operand at `index`.
fn same_shape(args: &[Val], index: usize) -> Val {
    match args.get(index) {
        Some(Val::Tensor(shape)) => Val::Tensor(shape.clone()),
        _ => Val::Other,
    }
}

// ------------------------------------------------------------- shapes --

/// Right-aligned NumPy broadcasting: each pair of dimensions must be equal,
/// or one of them must be 1. `None` when the shapes do not broadcast.
fn broadcast(a: &[usize], b: &[usize]) -> Option<Vec<usize>> {
    let rank = a.len().max(b.len());
    let mut out = vec![0usize; rank];
    for i in 0..rank {
        let da = if i < a.len() { a[a.len() - 1 - i] } else { 1 };
        let db = if i < b.len() { b[b.len() - 1 - i] } else { 1 };
        out[rank - 1 - i] = if da == db {
            da
        } else if da == 1 {
            db
        } else if db == 1 {
            da
        } else {
            return None;
        };
    }
    Some(out)
}

/// The first dimension (counted from the left of the result rank) where two
/// shapes do not broadcast, with the two sizes.
fn first_mismatch(a: &[usize], b: &[usize]) -> (usize, usize, usize) {
    let rank = a.len().max(b.len());
    for i in 0..rank {
        let da = if i < a.len() { a[a.len() - 1 - i] } else { 1 };
        let db = if i < b.len() { b[b.len() - 1 - i] } else { 1 };
        if da != db && da != 1 && db != 1 {
            return (rank - 1 - i, da, db);
        }
    }
    (0, 0, 0)
}

/// The result shape of `matmul` with NumPy rank rules: a 1-D left operand
/// is a row, a 1-D right operand is a column, and batch dimensions
/// broadcast.
fn matmul_shape(x: &[usize], y: &[usize]) -> Result<Vec<usize>, String> {
    if x.is_empty() || y.is_empty() {
        return Err("a 0-d tensor cannot be multiplied".to_string());
    }
    let x_row = x.len() == 1;
    let y_col = y.len() == 1;
    let (x_batch, m, k) = if x_row {
        (&x[..0], 1, x[0])
    } else {
        (&x[..x.len() - 2], x[x.len() - 2], x[x.len() - 1])
    };
    let (y_batch, k2, n) = if y_col {
        (&y[..0], y[0], 1)
    } else {
        (&y[..y.len() - 2], y[y.len() - 2], y[y.len() - 1])
    };
    if k != k2 {
        return Err(format!("inner dimensions do not match: {} and {}", k, k2));
    }
    let batch = match broadcast(x_batch, y_batch) {
        Some(batch) => batch,
        None => return Err("batch dimensions cannot be broadcast".to_string()),
    };
    let mut dims = batch;
    if !x_row {
        dims.push(m);
    }
    if !y_col {
        dims.push(n);
    }
    Ok(dims)
}

/// Resolves a `reshape` target against the element count. `-1` stands for
/// one inferred dimension.
fn resolve_reshape(target: &[i64], numel: usize) -> Result<Vec<usize>, String> {
    let mut inferred = None;
    let mut product = 1usize;
    for (i, &d) in target.iter().enumerate() {
        if d == -1 {
            if inferred.is_some() {
                return Err("only one dimension may be -1".to_string());
            }
            inferred = Some(i);
        } else if d < 0 {
            return Err(format!("dimension {} is negative ({})", i, d));
        } else {
            product = product
                .checked_mul(d as usize)
                .ok_or_else(|| "the new shape is too large".to_string())?;
        }
    }
    let mut dims: Vec<usize> = target
        .iter()
        .map(|&d| if d < 0 { 0 } else { d as usize })
        .collect();
    match inferred {
        Some(i) => {
            if product == 0 || numel % product != 0 {
                return Err(format!(
                    "the other dimensions multiply to {}, which does not divide {} element{}",
                    product,
                    numel,
                    if numel == 1 { "" } else { "s" }
                ));
            }
            dims[i] = numel / product;
        }
        None => {
            if product != numel {
                return Err(format!(
                    "the new shape has {} element{}, the tensor has {}",
                    product,
                    if product == 1 { "" } else { "s" },
                    numel
                ));
            }
        }
    }
    Ok(dims)
}

/// Formats a known shape for a diagnostic, e.g. `[2, 3]`.
fn fmt_shape(dims: &[usize]) -> String {
    let parts: Vec<String> = dims.iter().map(|d| d.to_string()).collect();
    format!("[{}]", parts.join(", "))
}

/// Formats a reshape target as written, e.g. `[-1, 6]`.
fn fmt_target(dims: &[i64]) -> String {
    let parts: Vec<String> = dims.iter().map(|d| d.to_string()).collect();
    format!("[{}]", parts.join(", "))
}

/// Converts folded dimensions to sizes; negative dimensions are rejected.
fn dims_usize(dims: &[i64]) -> Option<Vec<usize>> {
    dims.iter().map(|&d| usize::try_from(d).ok()).collect()
}

/// Normalises an axis (negative axes count from the end) and checks it
/// against the rank.
fn axis_index(axis: i64, rank: i64) -> Option<usize> {
    let axis = if axis < 0 { axis + rank } else { axis };
    if axis < 0 || axis >= rank {
        None
    } else {
        Some(axis as usize)
    }
}

/// Strips parentheses around an expression.
fn unwrap_paren<'n>(mut node: &'n Node) -> &'n Node {
    while node.kind == NodeKind::ExprParen {
        match first_node(node) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// The number of elements of an array literal.
fn array_len(node: &Node) -> usize {
    child_nodes(node)
        .into_iter()
        .filter(|n| is_expr_node(n.kind))
        .count()
}

/// Parses an integer literal, ignoring `_` separators and a type suffix.
fn parse_int_literal(text: &str) -> Option<i64> {
    let cleaned: String = text.chars().filter(|c| *c != '_').collect();
    let cleaned = cleaned.trim();
    for (prefix, radix) in [("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2), ("0o", 8), ("0O", 8)] {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            let digits: String = rest.chars().take_while(|c| c.is_digit(radix)).collect();
            return i64::from_str_radix(&digits, radix).ok();
        }
    }
    let digits: String = cleaned.chars().take_while(|c| c.is_ascii_digit()).collect();
    let rest = &cleaned[digits.len()..];
    if digits.is_empty() || !rest.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    digits.parse().ok()
}

// ---------------------------------------------------------- joins --

/// The value of an expression whose branches produce `a` or `b`.
fn join_values(a: &Val, b: &Val) -> Val {
    if a == b {
        return a.clone();
    }
    match (a, b) {
        (Val::Tensor(_), Val::Tensor(_)) => Val::Tensor(Shape::Unknown),
        (Val::Scalar, Val::Scalar) => Val::Scalar,
        _ => Val::Other,
    }
}

/// The binding that holds after either `a` or `b`: a known shape survives
/// only when both sides agree.
fn join_binding(a: &Binding, b: &Binding) -> Binding {
    if a == b {
        return a.clone();
    }
    match (a, b) {
        (Binding::Tensor(_), Binding::Tensor(_)) => Binding::Tensor(Shape::Unknown),
        (Binding::Scalar, Binding::Scalar) => Binding::Scalar,
        _ => Binding::NotTensor,
    }
}

/// Joins several branch environments scope by scope.
fn join_stacks(stacks: &[Vec<Scope>]) -> Vec<Scope> {
    let Some(first) = stacks.first() else {
        return vec![Scope::new()];
    };
    if stacks.iter().any(|s| s.len() != first.len()) {
        return first.clone();
    }
    first
        .iter()
        .enumerate()
        .map(|(level, scope)| {
            scope
                .iter()
                .map(|(name, binding)| {
                    let mut merged = binding.clone();
                    for other in &stacks[1..] {
                        let other_binding = other[level]
                            .get(name)
                            .unwrap_or(&Binding::NotTensor);
                        merged = join_binding(&merged, other_binding);
                    }
                    (name.clone(), merged)
                })
                .collect::<Scope>()
        })
        .collect()
}
