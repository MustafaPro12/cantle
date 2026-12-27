//! Reverse-mode automatic differentiation for `std.tensor`.
//!
//! Every tensor produced by an operation on a tensor that requires grad keeps
//! an [`Rc`] to a [`Node`] that records the operation and its input tensors.
//! The graph is a plain reference-counted DAG: it lives exactly as long as the
//! tensors that reference it, so dropping the loss frees the whole graph and
//! there is no global tape to clear.
//!
//! `grad(loss, params)` and `loss.backward()` walk the graph once in reverse
//! topological order, accumulate the gradient of every node in a map keyed by
//! the node's address, and either return the requested gradients or add them
//! into the `.grad` buffer of every leaf tensor. Calling either of them again
//! on the same loss recomputes the gradients, so a graph can be reused.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cantle_diag::Span;

use crate::error::Signal;
use crate::tensor::{
    broadcast_binary, broadcast_shape, expand_reduce_grad, numel_of, reduce_grad,
    scatter_index_select_grad, split_cat_grad, slice_grad, swap_axes_data, transpose_data, Tensor,
};

/// One recorded operation of the autograd graph.
#[derive(Clone, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Neg,
    /// `x ^ p` with a constant exponent `p`.
    Pow(f64),
    /// `x ^ y` with a tensor exponent.
    PowTensor,
    Exp,
    Log,
    Sqrt,
    Tanh,
    Relu,
    Sigmoid,
    Gelu,
    Abs,
    Clamp(f64, f64),
    Maximum,
    Minimum,
    MatMul,
    /// Reverse every axis.
    Transpose,
    /// Swap two axes.
    SwapAxes(usize, usize),
    Sum {
        axis: Option<usize>,
        keepdim: bool,
    },
    Mean {
        axis: Option<usize>,
        keepdim: bool,
    },
    Max {
        axis: Option<usize>,
        keepdim: bool,
    },
    Softmax(usize),
    CrossEntropy {
        targets: Vec<usize>,
        n: usize,
        classes: usize,
    },
    MseLoss {
        n: usize,
    },
    Reshape,
    Slice {
        dim: usize,
        start: usize,
        end: usize,
    },
    /// `get` along axis 0 that produced a lower-rank tensor.
    IndexRow(usize),
    /// `get` with a full index that produced a scalar.
    IndexAt(usize),
    IndexSelect {
        dim: usize,
        indices: Vec<usize>,
    },
    Cat {
        axis: usize,
        sizes: Vec<usize>,
    },
    Stack,
}

/// A node of the autograd graph: the operation that produced a tensor and
/// the input tensors it consumed.
pub struct Node {
    pub op: Op,
    pub inputs: Vec<Rc<Tensor>>,
}

thread_local! {
    /// Nesting depth of `no_grad` scopes on this thread.
    static NO_GRAD: Cell<u32> = const { Cell::new(0) };
}

/// True when operations on grad-requiring tensors should be recorded.
pub fn is_enabled() -> bool {
    NO_GRAD.with(|d| d.get() == 0)
}

/// Enters a `no_grad` scope; every call must be paired with [`exit_no_grad`].
pub fn enter_no_grad() {
    NO_GRAD.with(|d| d.set(d.get().saturating_add(1)));
}

/// Leaves a `no_grad` scope.
pub fn exit_no_grad() {
    NO_GRAD.with(|d| d.set(d.get().saturating_sub(1)));
}

/// Gradient of `gelu(x)` with the tanh approximation used by the forward pass.
fn gelu_grad(x: f64) -> f64 {
    const C: f64 = 0.797_884_560_802_865_4; // sqrt(2 / pi)
    const A: f64 = 0.044_715;
    let u = C * (x + A * x * x * x);
    let t = u.tanh();
    let du = C * (1.0 + 3.0 * A * x * x);
    0.5 * (1.0 + t) + 0.5 * x * (1.0 - t * t) * du
}

/// Gradients computed for one loss tensor.
pub struct Gradients {
    /// Gradient of the loss for every visited tensor, keyed by tensor address.
    grads: HashMap<usize, Vec<f64>>,
    /// Leaf tensors (no `grad_fn`) that received a gradient, in visit order.
    leaves: Vec<Rc<Tensor>>,
}

impl Gradients {
    /// Gradient for `t`, if `t` took part in the graph.
    pub fn get(&self, t: &Rc<Tensor>) -> Option<&Vec<f64>> {
        self.grads.get(&addr(t))
    }

    /// Every leaf tensor that received a gradient.
    pub fn leaves(&self) -> &[Rc<Tensor>] {
        &self.leaves
    }
}

fn addr(t: &Rc<Tensor>) -> usize {
    Rc::as_ptr(t) as usize
}

/// Computes the gradient of `loss` (seeded with ones, so a scalar loss gets
/// gradient `1.0`) with respect to every tensor in its graph.
pub fn compute(loss: &Rc<Tensor>, name: &str, span: Span) -> Result<Gradients, Signal> {
    if !loss.requires_grad.get() {
        return Err(Signal::error(
            format!(
                "`{}`: this tensor does not require grad (create it with requires_grad: true, or compute the loss from tensors that do)",
                name
            ),
            Some(span),
        ));
    }
    // Post-order DFS: every node is listed after all of its inputs.
    let mut order: Vec<Rc<Tensor>> = Vec::new();
    let mut state: HashMap<usize, u8> = HashMap::new();
    let mut stack: Vec<(Rc<Tensor>, bool)> = vec![(loss.clone(), false)];
    while let Some((t, expanded)) = stack.pop() {
        let key = addr(&t);
        if expanded {
            order.push(t);
            continue;
        }
        if state.contains_key(&key) {
            continue;
        }
        state.insert(key, 1);
        if let Some(node) = &t.grad_fn {
            stack.push((t.clone(), true));
            for inp in node.inputs.iter().rev() {
                if inp.requires_grad.get() && inp.grad_fn.is_some() && !state.contains_key(&addr(inp)) {
                    stack.push((inp.clone(), false));
                }
            }
        }
    }
    let mut grads: HashMap<usize, Vec<f64>> = HashMap::new();
    grads.insert(addr(loss), vec![1.0; loss.numel()]);
    let mut leaves: Vec<Rc<Tensor>> = Vec::new();
    let mut leaf_seen: HashSet<usize> = HashSet::new();
    if loss.grad_fn.is_none() {
        leaves.push(loss.clone());
        leaf_seen.insert(addr(loss));
    }
    // Reverse the post-order: consumers come before their inputs, so every
    // node has its full gradient by the time it is expanded.
    for t in order.iter().rev() {
        let key = addr(t);
        let g = match grads.get(&key) {
            Some(g) => g.clone(),
            None => continue,
        };
        let Some(node) = &t.grad_fn else { continue };
        let input_grads = backward_op(&node.op, &g, &node.inputs, t);
        for (i, inp) in node.inputs.iter().enumerate() {
            if !inp.requires_grad.get() {
                continue;
            }
            let Some(gi) = input_grads.get(i) else { continue };
            if gi.len() != inp.numel() {
                continue;
            }
            let ik = addr(inp);
            match grads.get_mut(&ik) {
                Some(acc) => {
                    for (a, b) in acc.iter_mut().zip(gi.iter()) {
                        *a += *b;
                    }
                }
                None => {
                    grads.insert(ik, gi.clone());
                }
            }
            if inp.grad_fn.is_none() && leaf_seen.insert(ik) {
                leaves.push(inp.clone());
            }
        }
    }
    Ok(Gradients { grads, leaves })
}

/// Adds `g` into the accumulated `.grad` buffer of a leaf tensor.
pub fn accumulate_leaf_grad(leaf: &Rc<Tensor>, g: &[f64]) {
    let mut slot = leaf.grad.borrow_mut();
    match &mut *slot {
        Some(acc) => {
            for (a, b) in acc.iter_mut().zip(g.iter()) {
                *a += *b;
            }
        }
        None => {
            *slot = Some(g.to_vec());
        }
    }
}

/// Backward pass of one operation. Returns one gradient per input tensor (in
/// the same order as `inputs`), each shaped like its input.
pub fn backward_op(op: &Op, g: &[f64], inputs: &[Rc<Tensor>], out: &Tensor) -> Vec<Vec<f64>> {
    match op {
        Op::Add => {
            let a = &inputs[0];
            let b = &inputs[1];
            vec![reduce_grad(g, &out.shape, &a.shape), reduce_grad(g, &out.shape, &b.shape)]
        }
        Op::Sub => {
            let a = &inputs[0];
            let b = &inputs[1];
            let ga = reduce_grad(g, &out.shape, &a.shape);
            let mut gb = reduce_grad(g, &out.shape, &b.shape);
            for v in gb.iter_mut() {
                *v = -*v;
            }
            vec![ga, gb]
        }
        Op::Mul => {
            let a = &inputs[0];
            let b = &inputs[1];
            let ad = a.data.borrow();
            let bd = b.data.borrow();
            let gs = out.shape.clone();
            let with_b = broadcast_binary(g, &gs, &bd, &b.shape, &gs, |x, y| x * y);
            let ga = reduce_grad(&with_b, &gs, &a.shape);
            let with_a = broadcast_binary(g, &gs, &ad, &a.shape, &gs, |x, y| x * y);
            let gb = reduce_grad(&with_a, &gs, &b.shape);
            vec![ga, gb]
        }
        Op::Div => {
            let a = &inputs[0];
            let b = &inputs[1];
            let ad = a.data.borrow();
            let bd = b.data.borrow();
            let gs = out.shape.clone();
            let over_b = broadcast_binary(g, &gs, &bd, &b.shape, &gs, |x, y| x / y);
            let ga = reduce_grad(&over_b, &gs, &a.shape);
            let times_a = broadcast_binary(g, &gs, &ad, &a.shape, &gs, |x, y| x * y);
            let neg_over_b2 = broadcast_binary(&times_a, &gs, &bd, &b.shape, &gs, |x, y| -x / (y * y));
            let gb = reduce_grad(&neg_over_b2, &gs, &b.shape);
            vec![ga, gb]
        }
        Op::Neg => vec![g.iter().map(|x| -x).collect()],
        Op::Pow(p) => {
            let x = &inputs[0];
            let xd = x.data.borrow();
            let gp: Vec<f64> = if *p == 1.0 {
                g.to_vec()
            } else if *p == 2.0 {
                g.iter().zip(xd.iter()).map(|(gi, xi)| gi * 2.0 * xi).collect()
            } else {
                g.iter()
                    .zip(xd.iter())
                    .map(|(gi, xi)| gi * p * xi.powf(p - 1.0))
                    .collect()
            };
            vec![gp]
        }
        Op::PowTensor => {
            let x = &inputs[0];
            let y = &inputs[1];
            let xd = x.data.borrow();
            let yd = y.data.borrow();
            let od = out.data.borrow();
            let gs = out.shape.clone();
            // dx = g * y * x^(y-1)
            let xp = broadcast_binary(&xd, &x.shape, &yd, &y.shape, &gs, |a, b| a.powf(b - 1.0));
            let gy_t = broadcast_binary(g, &gs, &xp, &gs, &gs, |a, b| a * b);
            let gy_t = broadcast_binary(&gy_t, &gs, &yd, &y.shape, &gs, |a, b| a * b);
            let gx = reduce_grad(&gy_t, &gs, &x.shape);
            // dy = g * out * ln(x)
            let t = broadcast_binary(g, &gs, &od, &gs, &gs, |a, b| a * b);
            let t = broadcast_binary(&t, &gs, &xd, &x.shape, &gs, |a, b| a * b.ln());
            let gy = reduce_grad(&t, &gs, &y.shape);
            vec![gx, gy]
        }
        Op::Exp => {
            let od = out.data.borrow();
            vec![g.iter().zip(od.iter()).map(|(a, y)| a * y).collect()]
        }
        Op::Log => {
            let xd = inputs[0].data.borrow();
            vec![g.iter().zip(xd.iter()).map(|(a, x)| a / x).collect()]
        }
        Op::Sqrt => {
            let od = out.data.borrow();
            vec![g.iter().zip(od.iter()).map(|(a, y)| a / (2.0 * y)).collect()]
        }
        Op::Tanh => {
            let od = out.data.borrow();
            vec![g.iter().zip(od.iter()).map(|(a, y)| a * (1.0 - y * y)).collect()]
        }
        Op::Relu => {
            let xd = inputs[0].data.borrow();
            vec![g
                .iter()
                .zip(xd.iter())
                .map(|(a, x)| if *x > 0.0 { *a } else { 0.0 })
                .collect()]
        }
        Op::Sigmoid => {
            let od = out.data.borrow();
            vec![g.iter().zip(od.iter()).map(|(a, y)| a * y * (1.0 - y)).collect()]
        }
        Op::Gelu => {
            let xd = inputs[0].data.borrow();
            vec![g.iter().zip(xd.iter()).map(|(a, x)| a * gelu_grad(*x)).collect()]
        }
        Op::Abs => {
            let xd = inputs[0].data.borrow();
            vec![g
                .iter()
                .zip(xd.iter())
                .map(|(a, x)| if *x > 0.0 { *a } else if *x < 0.0 { -*a } else { 0.0 })
                .collect()]
        }
        Op::Clamp(lo, hi) => {
            let xd = inputs[0].data.borrow();
            vec![g
                .iter()
                .zip(xd.iter())
                .map(|(a, x)| if *x >= *lo && *x <= *hi { *a } else { 0.0 })
                .collect()]
        }
        Op::Maximum | Op::Minimum => {
            let a = &inputs[0];
            let b = &inputs[1];
            let ad = a.data.borrow();
            let bd = b.data.borrow();
            let gs = out.shape.clone();
            let n = g.len();
            let mut ga_full = vec![0.0; n];
            let mut gb_full = vec![0.0; n];
            let is_max = matches!(op, Op::Maximum);
            if a.shape == gs && b.shape == gs {
                for i in 0..n {
                    let (x, y) = (ad[i], bd[i]);
                    let a_wins = if is_max { x > y } else { x < y };
                    let b_wins = if is_max { x < y } else { x > y };
                    if a_wins {
                        ga_full[i] = g[i];
                    } else if b_wins {
                        gb_full[i] = g[i];
                    } else {
                        ga_full[i] = 0.5 * g[i];
                        gb_full[i] = 0.5 * g[i];
                    }
                }
            } else {
                let a_b = crate::tensor::broadcast_to(&ad, &a.shape, &gs);
                let b_b = crate::tensor::broadcast_to(&bd, &b.shape, &gs);
                for i in 0..n {
                    let (x, y) = (a_b[i], b_b[i]);
                    let a_wins = if is_max { x > y } else { x < y };
                    let b_wins = if is_max { x < y } else { x > y };
                    if a_wins {
                        ga_full[i] = g[i];
                    } else if b_wins {
                        gb_full[i] = g[i];
                    } else {
                        ga_full[i] = 0.5 * g[i];
                        gb_full[i] = 0.5 * g[i];
                    }
                }
            }
            vec![
                reduce_grad(&ga_full, &gs, &a.shape),
                reduce_grad(&gb_full, &gs, &b.shape),
            ]
        }
        Op::MatMul => {
            let a = &inputs[0];
            let b = &inputs[1];
            let Ok(plan) = crate::tensor::mm_plan(&a.shape, &b.shape) else {
                return vec![Vec::new(), Vec::new()];
            };
            let (m, k, n) = (plan.m, plan.k, plan.n);
            let batch_n = numel_of(&plan.batch).unwrap_or(1);
            let ad = a.data.borrow();
            let bd = b.data.borrow();
            let mut da_full = vec![0.0; batch_n * m * k];
            let mut db_full = vec![0.0; batch_n * k * n];
            crate::tensor::each_batch(&plan, |bi, ai, bj| {
                let gs = &g[bi * m * n..(bi + 1) * m * n];
                let asl = &ad[ai * m * k..(ai + 1) * m * k];
                let bsl = &bd[bj * k * n..(bj + 1) * k * n];
                crate::tensor::matmul_bt_2d(gs, bsl, &mut da_full[bi * m * k..(bi + 1) * m * k], m, k, n);
                crate::tensor::matmul_at_2d(asl, gs, &mut db_full[bi * k * n..(bi + 1) * k * n], m, k, n);
            });
            let ga = reduce_grad(&da_full, &plan.a_mat_shape(), &a.shape);
            let gb = reduce_grad(&db_full, &plan.b_mat_shape(), &b.shape);
            vec![ga, gb]
        }
        Op::Transpose => {
            let (data, _) = transpose_data(g, &out.shape);
            vec![data]
        }
        Op::SwapAxes(a, b) => {
            let (data, _) = swap_axes_data(g, &out.shape, *a, *b);
            vec![data]
        }
        Op::Sum { axis, .. } => {
            let x = &inputs[0];
            vec![expand_reduce_grad(g, &x.shape, *axis, 1.0)]
        }
        Op::Mean { axis, .. } => {
            let x = &inputs[0];
            let count = match axis {
                None => x.numel(),
                Some(ax) => x.shape[*ax],
            };
            let scale = if count == 0 { 0.0 } else { 1.0 / count as f64 };
            vec![expand_reduce_grad(g, &x.shape, *axis, scale)]
        }
        Op::Max { axis, .. } => {
            let x = &inputs[0];
            let xd = x.data.borrow();
            let n = xd.len();
            let mut dx = vec![0.0; n];
            match axis {
                None => {
                    if n > 0 {
                        let mut best = xd[0];
                        let mut arg = 0usize;
                        for (i, v) in xd.iter().enumerate() {
                            if *v > best {
                                best = *v;
                                arg = i;
                            }
                        }
                        dx[arg] = g[0];
                    }
                }
                Some(ax) => {
                    let inner = x.shape[ax + 1..].iter().product::<usize>().max(1);
                    let dim = x.shape[*ax];
                    let nout = g.len();
                    let mut best = vec![f64::NEG_INFINITY; nout];
                    let mut arg = vec![0usize; nout];
                    for i in 0..n {
                        let o = (i / (dim * inner)) * inner + (i % inner);
                        if xd[i] > best[o] {
                            best[o] = xd[i];
                            arg[o] = i;
                        }
                    }
                    for o in 0..nout.min(arg.len()) {
                        dx[arg[o]] = g[o];
                    }
                }
            }
            vec![dx]
        }
        Op::Softmax(axis) => {
            let shape = &inputs[0].shape;
            let od = out.data.borrow();
            let inner = shape[*axis + 1..].iter().product::<usize>().max(1);
            let dim = shape[*axis];
            let n = od.len();
            let mut dx = vec![0.0; n];
            let outer = if dim * inner == 0 { 0 } else { n / (dim * inner) };
            for o in 0..outer {
                for inn in 0..inner {
                    let mut s = 0.0;
                    for j in 0..dim {
                        let i = (o * dim + j) * inner + inn;
                        s += g[i] * od[i];
                    }
                    for j in 0..dim {
                        let i = (o * dim + j) * inner + inn;
                        dx[i] = od[i] * (g[i] - s);
                    }
                }
            }
            vec![dx]
        }
        Op::CrossEntropy {
            targets,
            n,
            classes,
        } => {
            let logits = &inputs[0];
            let ld = logits.data.borrow();
            let mut dx = vec![0.0; ld.len()];
            let scale = if *n == 0 { 0.0 } else { g[0] / *n as f64 };
            let c = (*classes).max(1);
            for i in 0..*n {
                if (i + 1) * c > ld.len() {
                    break;
                }
                let row = &ld[i * c..(i + 1) * c];
                let m = row.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                let mut s = 0.0;
                let mut ex = vec![0.0; c];
                for j in 0..c {
                    ex[j] = (row[j] - m).exp();
                    s += ex[j];
                }
                let target = targets.get(i).copied().unwrap_or(0);
                for j in 0..c {
                    let mut v = ex[j] / s;
                    if j == target {
                        v -= 1.0;
                    }
                    dx[i * c + j] = scale * v;
                }
            }
            vec![dx]
        }
        Op::MseLoss { n } => {
            let pred = &inputs[0];
            let target = &inputs[1];
            let pd = pred.data.borrow();
            let td = target.data.borrow();
            let bs = broadcast_shape(&pred.shape, &target.shape)
                .unwrap_or_else(|_| pred.shape.clone());
            let nb = (*n).max(1) as f64;
            let diff = broadcast_binary(&pd, &pred.shape, &td, &target.shape, &bs, |a, b| a - b);
            let factor = 2.0 * g[0] / nb;
            let gp_full: Vec<f64> = diff.iter().map(|d| factor * d).collect();
            let gp = reduce_grad(&gp_full, &bs, &pred.shape);
            let gt: Vec<f64> = reduce_grad(&gp_full, &bs, &target.shape)
                .into_iter()
                .map(|v| -v)
                .collect();
            vec![gp, gt]
        }
        Op::Reshape => vec![g.to_vec()],
        Op::Slice { dim, start, end } => vec![slice_grad(g, &inputs[0].shape, *dim, *start, *end)],
        Op::IndexRow(idx) => {
            let x = &inputs[0];
            let mut dx = vec![0.0; x.numel()];
            let row = x.numel() / x.shape[0].max(1);
            let start = idx * row;
            if start + row <= dx.len() && g.len() == row {
                dx[start..start + row].copy_from_slice(g);
            }
            vec![dx]
        }
        Op::IndexAt(flat) => {
            let mut dx = vec![0.0; inputs[0].numel()];
            if *flat < dx.len() {
                dx[*flat] = g.first().copied().unwrap_or(0.0);
            }
            vec![dx]
        }
        Op::IndexSelect { dim, indices } => {
            vec![scatter_index_select_grad(g, &inputs[0].shape, *dim, indices)]
        }
        Op::Cat { axis, sizes } => split_cat_grad(g, &out.shape, *axis, sizes),
        Op::Stack => {
            let n = inputs.len();
            if n == 0 {
                return Vec::new();
            }
            let chunk = inputs[0].numel();
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let start = i * chunk;
                let end = start + chunk;
                if end <= g.len() {
                    out.push(g[start..end].to_vec());
                } else {
                    out.push(vec![0.0; chunk]);
                }
            }
            out
        }
    }
}
