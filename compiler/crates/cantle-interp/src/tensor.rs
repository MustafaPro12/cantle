//! `std.tensor`: dense `f64` tensors with broadcasting, native kernels and
//! reverse-mode automatic differentiation (`std.grad`).
//!
//! A tensor is a native handle ([`NativeObj::Tensor`]) holding a flat row-major
//! `Vec<f64>` and its shape. Operations allocate new tensors, so a tensor value
//! behaves like a value: `let b = a` shares the handle, `tensor.assign(b, a)`
//! copies data into an existing leaf. The elementwise, reduction and matrix
//! kernels are plain Rust loops over contiguous slices; the interpreter only
//! pays for one builtin call per operation.
//!
//! When an operation reads a tensor whose `requires_grad` is set (and no
//! `no_grad` scope is active) the result keeps a [`crate::grad::Node`] that
//! records the operation and its inputs. `std.grad.grad(loss, params)` and
//! `loss.backward()` then walk that graph backwards; see `grad.rs`.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::rc::Rc;

use cantle_diag::Span;

use crate::error::{EvalResult, Signal};
use crate::grad::{self, Node, Op};
use crate::interp::{Interpreter, MethodOut};
use crate::native::{arg_count, need_bool, need_float, need_int, need_list, NativeObj};
use crate::value::{format_float, Value};

/// Built-in functions provided by `std.tensor`.
pub const FNS: &[&str] = &[
    "std.tensor.zeros",
    "std.tensor.ones",
    "std.tensor.full",
    "std.tensor.arange",
    "std.tensor.rand",
    "std.tensor.randn",
    "std.tensor.randint",
    "std.tensor.randperm",
    "std.tensor.manual_seed",
    "std.tensor.from_list",
    "std.tensor.one_hot",
    "std.tensor.zeros_like",
    "std.tensor.ones_like",
    "std.tensor.shape",
    "std.tensor.ndim",
    "std.tensor.size",
    "std.tensor.numel",
    "std.tensor.to_list",
    "std.tensor.to_int_list",
    "std.tensor.to_string",
    "std.tensor.item",
    "std.tensor.is_leaf",
    "std.tensor.requires_grad",
    "std.tensor.detach",
    "std.tensor.clone",
    "std.tensor.equal",
    "std.tensor.allclose",
    "std.tensor.neg",
    "std.tensor.abs",
    "std.tensor.exp",
    "std.tensor.log",
    "std.tensor.sqrt",
    "std.tensor.tanh",
    "std.tensor.relu",
    "std.tensor.sigmoid",
    "std.tensor.gelu",
    "std.tensor.clamp",
    "std.tensor.pow",
    "std.tensor.square",
    "std.tensor.add",
    "std.tensor.sub",
    "std.tensor.mul",
    "std.tensor.div",
    "std.tensor.maximum",
    "std.tensor.minimum",
    "std.tensor.eq",
    "std.tensor.ne",
    "std.tensor.lt",
    "std.tensor.le",
    "std.tensor.gt",
    "std.tensor.ge",
    "std.tensor.matmul",
    "std.tensor.transpose",
    "std.tensor.swap_axes",
    "std.tensor.sum",
    "std.tensor.mean",
    "std.tensor.max",
    "std.tensor.min",
    "std.tensor.argmax",
    "std.tensor.softmax",
    "std.tensor.cross_entropy",
    "std.tensor.mse_loss",
    "std.tensor.reshape",
    "std.tensor.ravel",
    "std.tensor.flatten",
    "std.tensor.slice",
    "std.tensor.get",
    "std.tensor.set",
    "std.tensor.set_at",
    "std.tensor.assign",
    "std.tensor.index_select",
    "std.tensor.cat",
    "std.tensor.stack",
    "std.tensor.grad",
    "std.tensor.backward",
    "std.tensor.zero_grad",
    "std.tensor.no_grad",
    "std.tensor.is_grad_enabled",
];

/// Built-in functions provided by `std.grad` (aliases of the `std.tensor`
/// functions of the same name).
pub const GRAD_FNS: &[&str] = &[
    "std.grad.grad",
    "std.grad.backward",
    "std.grad.zero_grad",
    "std.grad.no_grad",
    "std.grad.detach",
    "std.grad.is_grad_enabled",
];

/// A dense row-major tensor of `f64`.
///
/// Tensors are shared by reference count (`Rc<Tensor>`): copying a tensor
/// value copies the handle. Operations never mutate their inputs; the only
/// in-place mutations are `set`, `set_at` and `assign`, which are refused on
/// tensors that take part in a gradient graph (`grad_fn` is set).
pub struct Tensor {
    pub data: RefCell<Vec<f64>>,
    pub shape: Vec<usize>,
    pub requires_grad: Cell<bool>,
    pub grad_fn: Option<Rc<Node>>,
    /// Gradient accumulated by `backward()`, flat in `shape` order.
    pub grad: RefCell<Option<Vec<f64>>>,
}

impl std::fmt::Debug for Tensor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Tensor(shape={}, requires_grad={})",
            fmt_shape(&self.shape),
            self.requires_grad.get()
        )
    }
}

impl Tensor {
    /// A leaf tensor (no `grad_fn`) with the given data, shape and grad flag.
    pub fn leaf(data: Vec<f64>, shape: Vec<usize>, requires_grad: bool) -> Rc<Tensor> {
        Rc::new(Tensor {
            data: RefCell::new(data),
            shape,
            requires_grad: Cell::new(requires_grad),
            grad_fn: None,
            grad: RefCell::new(None),
        })
    }

    /// Number of elements.
    pub fn numel(&self) -> usize {
        numel_of(&self.shape).unwrap_or(0)
    }

    /// True when the tensor has no recorded operation (a leaf of the graph).
    pub fn is_leaf(&self) -> bool {
        self.grad_fn.is_none()
    }
}

// ---------------------------------------------------------------------------
// shapes, strides and broadcasting
// ---------------------------------------------------------------------------

/// Product of `shape`, or `None` on overflow.
pub fn numel_of(shape: &[usize]) -> Option<usize> {
    shape.iter().try_fold(1usize, |acc, &d| acc.checked_mul(d))
}

/// Formats a shape as `[2, 3]`.
pub fn fmt_shape(shape: &[usize]) -> String {
    let mut s = String::from("[");
    for (i, d) in shape.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let _ = write!(s, "{}", d);
    }
    s.push(']');
    s
}

/// Row-major strides of `shape`.
pub fn strides_of(shape: &[usize]) -> Vec<usize> {
    let mut st = vec![1usize; shape.len()];
    let mut i = shape.len();
    while i > 1 {
        i -= 1;
        st[i - 1] = st[i] * shape[i];
    }
    st
}

/// NumPy-style broadcast of two shapes.
pub fn broadcast_shape(a: &[usize], b: &[usize]) -> Result<Vec<usize>, String> {
    let nd = a.len().max(b.len());
    let mut out = vec![0usize; nd];
    for i in 0..nd {
        let da = if i + a.len() < nd { 1 } else { a[i + a.len() - nd] };
        let db = if i + b.len() < nd { 1 } else { b[i + b.len() - nd] };
        out[i] = if da == db {
            da
        } else if da == 1 {
            db
        } else if db == 1 {
            da
        } else {
            return Err(format!(
                "cannot broadcast shapes {} and {}",
                fmt_shape(a),
                fmt_shape(b)
            ));
        };
    }
    Ok(out)
}

/// Strides of `shape` after broadcasting it to `out_shape` (0 for new or
/// stretched dimensions).
fn broadcast_strides(shape: &[usize], out_shape: &[usize]) -> Vec<usize> {
    let nd = out_shape.len();
    let pad = nd - shape.len();
    let st = strides_of(shape);
    let mut out = vec![0usize; nd];
    for i in pad..nd {
        let d = shape[i - pad];
        out[i] = if d == 1 && out_shape[i] != 1 { 0 } else { st[i - pad] };
    }
    out
}

/// Elementwise `f(a, b)` with broadcasting, appending `numel(out_shape)`
/// values to `out`.
pub(crate) fn broadcast_binary_into(
    ad: &[f64],
    ash: &[usize],
    bd: &[f64],
    bsh: &[usize],
    out_shape: &[usize],
    out: &mut Vec<f64>,
    f: impl Fn(f64, f64) -> f64,
) {
    let n = numel_of(out_shape).unwrap_or(0);
    if ash == bsh {
        for i in 0..n.min(ad.len()).min(bd.len()) {
            out.push(f(ad[i], bd[i]));
        }
        return;
    }
    if bsh.is_empty() {
        let b = bd.first().copied().unwrap_or(0.0);
        for i in 0..n.min(ad.len()) {
            out.push(f(ad[i], b));
        }
        return;
    }
    if ash.is_empty() {
        let a = ad.first().copied().unwrap_or(0.0);
        for i in 0..n.min(bd.len()) {
            out.push(f(a, bd[i]));
        }
        return;
    }
    let nd = out_shape.len();
    let ast = broadcast_strides(ash, out_shape);
    let bst = broadcast_strides(bsh, out_shape);
    let mut idx = vec![0usize; nd];
    let mut ao = 0usize;
    let mut bo = 0usize;
    for _ in 0..n {
        out.push(f(ad[ao], bd[bo]));
        let mut d = nd;
        while d > 0 {
            d -= 1;
            idx[d] += 1;
            ao += ast[d];
            bo += bst[d];
            if idx[d] < out_shape[d] {
                break;
            }
            idx[d] = 0;
            ao -= ast[d] * out_shape[d];
            bo -= bst[d] * out_shape[d];
        }
    }
}

/// Elementwise `f(a, b)` with broadcasting into a fresh vector.
pub(crate) fn broadcast_binary(
    ad: &[f64],
    ash: &[usize],
    bd: &[f64],
    bsh: &[usize],
    out_shape: &[usize],
    f: impl Fn(f64, f64) -> f64,
) -> Vec<f64> {
    let mut out = Vec::new();
    broadcast_binary_into(ad, ash, bd, bsh, out_shape, &mut out, f);
    out
}

/// Copies `data` (of shape `shape`) into a tensor of shape `out_shape`.
pub(crate) fn broadcast_to(data: &[f64], shape: &[usize], out_shape: &[usize]) -> Vec<f64> {
    if shape == out_shape {
        return data.to_vec();
    }
    let n = numel_of(out_shape).unwrap_or(0);
    if n == 0 || data.is_empty() {
        return Vec::new();
    }
    if shape.is_empty() {
        // a 0-d tensor is one value repeated over the output
        return vec![data[0]; n];
    }
    if shape.len() > out_shape.len() {
        return data.to_vec();
    }
    let nd = out_shape.len();
    let st = broadcast_strides(shape, out_shape);
    let mut out = Vec::with_capacity(n);
    let mut idx = vec![0usize; nd];
    let mut off = 0usize;
    for _ in 0..n {
        out.push(data[off]);
        let mut d = nd;
        while d > 0 {
            d -= 1;
            idx[d] += 1;
            off += st[d];
            if idx[d] < out_shape[d] {
                break;
            }
            idx[d] = 0;
            off -= st[d] * out_shape[d];
        }
    }
    out
}

/// Sums a gradient of shape `gshape` down to `tshape` (the inverse of
/// broadcasting).
pub(crate) fn reduce_grad(g: &[f64], gshape: &[usize], tshape: &[usize]) -> Vec<f64> {
    if gshape == tshape {
        return g.to_vec();
    }
    let Some(t_numel) = numel_of(tshape) else {
        return Vec::new();
    };
    if tshape.is_empty() {
        return vec![g.iter().sum()];
    }
    let nd = gshape.len();
    if nd < tshape.len() {
        return vec![0.0; t_numel];
    }
    let pad = nd - tshape.len();
    let tst = strides_of(tshape);
    let mut ts = vec![0usize; nd];
    for i in pad..nd {
        let d = tshape[i - pad];
        ts[i] = if d == 1 && gshape[i] != 1 { 0 } else { tst[i - pad] };
    }
    let mut out = vec![0.0; t_numel];
    let mut idx = vec![0usize; nd];
    let mut t_off = 0usize;
    for &gv in g {
        out[t_off] += gv;
        let mut d = nd;
        while d > 0 {
            d -= 1;
            idx[d] += 1;
            t_off += ts[d];
            if idx[d] < gshape[d] {
                break;
            }
            idx[d] = 0;
            t_off -= ts[d] * gshape[d];
        }
    }
    out
}

/// Expands a reduction gradient (`g` of length `numel(in_shape)` divided by
/// the reduced axis) back to `in_shape`, scaled by `scale`.
pub(crate) fn expand_reduce_grad(
    g: &[f64],
    in_shape: &[usize],
    axis: Option<usize>,
    scale: f64,
) -> Vec<f64> {
    let n = numel_of(in_shape).unwrap_or(0);
    let mut out = vec![0.0; n];
    match axis {
        None => {
            let v = g.first().copied().unwrap_or(0.0) * scale;
            for o in out.iter_mut() {
                *o = v;
            }
        }
        Some(ax) => {
            let dim = in_shape[ax];
            let inner = in_shape[ax + 1..].iter().product::<usize>().max(1);
            if dim == 0 || inner == 0 {
                return out;
            }
            let outer = n / (dim * inner);
            for o in 0..outer {
                for j in 0..dim {
                    let base_in = (o * dim + j) * inner;
                    let base_out = o * inner;
                    for inn in 0..inner {
                        let gi = base_out + inn;
                        let gv = if gi < g.len() { g[gi] } else { 0.0 };
                        out[base_in + inn] = gv * scale;
                    }
                }
            }
        }
    }
    out
}

/// Reverse-axes transpose of `data` (flat) with `shape`.
pub(crate) fn transpose_data(data: &[f64], shape: &[usize]) -> (Vec<f64>, Vec<usize>) {
    let nd = shape.len();
    let out_shape: Vec<usize> = shape.iter().rev().copied().collect();
    if nd <= 1 {
        return (data.to_vec(), out_shape);
    }
    let n = data.len();
    let ost = strides_of(&out_shape);
    let mut out = vec![0.0; n];
    let mut idx = vec![0usize; nd];
    for &v in data.iter() {
        let mut o = 0usize;
        for d in 0..nd {
            o += idx[d] * ost[nd - 1 - d];
        }
        if o < n {
            out[o] = v;
        }
        let mut d = nd;
        while d > 0 {
            d -= 1;
            idx[d] += 1;
            if idx[d] < shape[d] {
                break;
            }
            idx[d] = 0;
        }
    }
    (out, out_shape)
}

/// Swaps axes `a` and `b` of `data` (flat) with `shape`.
pub(crate) fn swap_axes_data(data: &[f64], shape: &[usize], a: usize, b: usize) -> (Vec<f64>, Vec<usize>) {
    let mut out_shape = shape.to_vec();
    out_shape.swap(a, b);
    if a == b || shape.len() <= 1 {
        return (data.to_vec(), out_shape);
    }
    let n = data.len();
    let nd = shape.len();
    let ost = strides_of(&out_shape);
    let mut out = vec![0.0; n];
    let mut idx = vec![0usize; nd];
    for &v in data.iter() {
        let mut o = 0usize;
        for d in 0..nd {
            let od = if d == a {
                b
            } else if d == b {
                a
            } else {
                d
            };
            o += idx[d] * ost[od];
        }
        if o < n {
            out[o] = v;
        }
        let mut d = nd;
        while d > 0 {
            d -= 1;
            idx[d] += 1;
            if idx[d] < shape[d] {
                break;
            }
            idx[d] = 0;
        }
    }
    (out, out_shape)
}

/// Gradient of `slice(dim, start, end)`: scatters `g` into zeros of `in_shape`.
pub(crate) fn slice_grad(g: &[f64], in_shape: &[usize], dim: usize, start: usize, end: usize) -> Vec<f64> {
    let n = numel_of(in_shape).unwrap_or(0);
    let mut out = vec![0.0; n];
    let d = in_shape[dim];
    let inner = in_shape[dim + 1..].iter().product::<usize>().max(1);
    let len = end.saturating_sub(start);
    if inner == 0 || len == 0 || d == 0 {
        return out;
    }
    let outer = n / (d * inner);
    for o in 0..outer {
        for j in start..end {
            let src = (o * len + (j - start)) * inner;
            let dst = (o * d + j) * inner;
            if src + inner <= g.len() && dst + inner <= out.len() {
                out[dst..dst + inner].copy_from_slice(&g[src..src + inner]);
            }
        }
    }
    out
}

/// Gradient of `index_select(dim, indices)`: scatter-add along `dim`.
pub(crate) fn scatter_index_select_grad(
    g: &[f64],
    in_shape: &[usize],
    dim: usize,
    indices: &[usize],
) -> Vec<f64> {
    let n = numel_of(in_shape).unwrap_or(0);
    let mut out = vec![0.0; n];
    let d = in_shape[dim];
    let inner = in_shape[dim + 1..].iter().product::<usize>().max(1);
    if inner == 0 || d == 0 {
        return out;
    }
    let len = indices.len();
    let outer = n / (d * inner);
    for o in 0..outer {
        for (ii, &src) in indices.iter().enumerate() {
            if src >= d {
                continue;
            }
            let gs = (o * len + ii) * inner;
            let ds = (o * d + src) * inner;
            if gs + inner <= g.len() && ds + inner <= out.len() {
                for k in 0..inner {
                    out[ds + k] += g[gs + k];
                }
            }
        }
    }
    out
}

/// Gradient of `cat(axis, sizes)`: splits `g` along `axis` into the inputs.
pub(crate) fn split_cat_grad(g: &[f64], out_shape: &[usize], axis: usize, sizes: &[usize]) -> Vec<Vec<f64>> {
    let n = numel_of(out_shape).unwrap_or(0);
    let d = out_shape[axis];
    let inner = out_shape[axis + 1..].iter().product::<usize>().max(1);
    let outer = if d * inner == 0 { 0 } else { n / (d * inner) };
    let mut outs: Vec<Vec<f64>> = sizes.iter().map(|&s| vec![0.0; outer * s * inner]).collect();
    if inner == 0 || d == 0 || outer == 0 {
        return outs;
    }
    let mut offset = 0usize;
    for (t, &s) in sizes.iter().enumerate() {
        for o in 0..outer {
            let src = (o * d + offset) * inner;
            let dst = o * s * inner;
            if src + s * inner <= g.len() && dst + s * inner <= outs[t].len() {
                outs[t][dst..dst + s * inner].copy_from_slice(&g[src..src + s * inner]);
            }
        }
        offset += s;
    }
    outs
}

// ---------------------------------------------------------------------------
// matrix multiplication
// ---------------------------------------------------------------------------

/// Shapes and flags of one batched matrix product.
pub(crate) struct MmPlan {
    pub m: usize,
    pub k: usize,
    pub n: usize,
    pub a_batch: Vec<usize>,
    pub b_batch: Vec<usize>,
    pub batch: Vec<usize>,
    pub a_1d: bool,
    pub b_1d: bool,
}

impl MmPlan {
    /// Shape of the result.
    pub fn out_shape(&self) -> Vec<usize> {
        let mut s = self.batch.clone();
        if !self.a_1d {
            s.push(self.m);
        }
        if !self.b_1d {
            s.push(self.n);
        }
        s
    }

    /// Shape of `a` with its batch and matrix dimensions laid out for the
    /// kernels (`[batch..., m, k]`).
    pub fn a_mat_shape(&self) -> Vec<usize> {
        let mut s = self.batch.clone();
        s.push(self.m);
        s.push(self.k);
        s
    }

    /// Shape of `b` laid out as `[batch..., k, n]`.
    pub fn b_mat_shape(&self) -> Vec<usize> {
        let mut s = self.batch.clone();
        s.push(self.k);
        s.push(self.n);
        s
    }
}

/// Validates two shapes for `matmul` and computes the batch layout.
/// 1-D operands are promoted to a row or column and their dimension is
/// removed from the result.
pub(crate) fn mm_plan(ash: &[usize], bsh: &[usize]) -> Result<MmPlan, String> {
    if ash.is_empty() || bsh.is_empty() {
        return Err(format!(
            "matmul needs tensors with at least one dimension, found shapes {} and {}",
            fmt_shape(ash),
            fmt_shape(bsh)
        ));
    }
    let a_1d = ash.len() == 1;
    let b_1d = bsh.len() == 1;
    let (m, ak) = if a_1d {
        (1, ash[0])
    } else {
        (ash[ash.len() - 2], ash[ash.len() - 1])
    };
    let (bk, n) = if b_1d {
        (bsh[0], 1)
    } else {
        (bsh[bsh.len() - 2], bsh[bsh.len() - 1])
    };
    if ak != bk {
        return Err(format!(
            "cannot multiply shapes {} and {}: inner dimensions {} and {} do not match",
            fmt_shape(ash),
            fmt_shape(bsh),
            ak,
            bk
        ));
    }
    let a_batch = if a_1d { Vec::new() } else { ash[..ash.len() - 2].to_vec() };
    let b_batch = if b_1d { Vec::new() } else { bsh[..bsh.len() - 2].to_vec() };
    let batch = broadcast_shape(&a_batch, &b_batch)?;
    Ok(MmPlan {
        m,
        k: ak,
        n,
        a_batch,
        b_batch,
        batch,
        a_1d,
        b_1d,
    })
}

/// Calls `f(result_batch_index, a_matrix_index, b_matrix_index)` for every
/// matrix of a batched product, in row-major order of the result batch.
pub(crate) fn each_batch(plan: &MmPlan, mut f: impl FnMut(usize, usize, usize)) {
    let batch_n = numel_of(&plan.batch).unwrap_or(1);
    if batch_n == 0 {
        return;
    }
    let nd = plan.batch.len();
    let ast = broadcast_strides(&plan.a_batch, &plan.batch);
    let bst = broadcast_strides(&plan.b_batch, &plan.batch);
    let mut idx = vec![0usize; nd];
    let mut ai = 0usize;
    let mut bi = 0usize;
    for b in 0..batch_n {
        f(b, ai, bi);
        let mut d = nd;
        while d > 0 {
            d -= 1;
            idx[d] += 1;
            ai += ast[d];
            bi += bst[d];
            if idx[d] < plan.batch[d] {
                break;
            }
            idx[d] = 0;
            ai -= ast[d] * plan.batch[d];
            bi -= bst[d] * plan.batch[d];
        }
    }
}

/// `c += a * b` for row-major `[m, k] * [k, n]` matrices; `c` is `[m, n]`.
pub(crate) fn matmul_2d(a: &[f64], b: &[f64], c: &mut [f64], m: usize, k: usize, n: usize) {
    for i in 0..m {
        let c_row = &mut c[i * n..(i + 1) * n];
        let a_row = &a[i * k..(i + 1) * k];
        for kk in 0..k {
            let av = a_row[kk];
            let b_row = &b[kk * n..(kk + 1) * n];
            for (cj, &bj) in c_row.iter_mut().zip(b_row.iter()) {
                *cj += av * bj;
            }
        }
    }
}

/// `da = g * b^T` for row-major `g: [m, n]`, `b: [k, n]`, `da: [m, k]`.
pub(crate) fn matmul_bt_2d(g: &[f64], b: &[f64], da: &mut [f64], m: usize, k: usize, n: usize) {
    for i in 0..m {
        let g_row = &g[i * n..(i + 1) * n];
        for kk in 0..k {
            let b_row = &b[kk * n..(kk + 1) * n];
            let mut s = 0.0;
            for j in 0..n {
                s += g_row[j] * b_row[j];
            }
            da[i * k + kk] = s;
        }
    }
}

/// `db = a^T * g` for row-major `a: [m, k]`, `g: [m, n]`, `db: [k, n]`.
pub(crate) fn matmul_at_2d(a: &[f64], g: &[f64], db: &mut [f64], m: usize, k: usize, n: usize) {
    for i in 0..m {
        let a_row = &a[i * k..(i + 1) * k];
        let g_row = &g[i * n..(i + 1) * n];
        for kk in 0..k {
            let av = a_row[kk];
            let d_row = &mut db[kk * n..(kk + 1) * n];
            for (dj, &gj) in d_row.iter_mut().zip(g_row.iter()) {
                *dj += av * gj;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// pseudo random numbers (xorshift64* with a fixed default seed)
// ---------------------------------------------------------------------------

thread_local! {
    static RNG_STATE: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
    static RNG_SPARE: Cell<Option<f64>> = const { Cell::new(None) };
}

fn next_u64() -> u64 {
    RNG_STATE.with(|c| {
        let mut x = c.get();
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        c.set(x);
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    })
}

/// Uniform float in `[0, 1)`.
fn next_f64() -> f64 {
    ((next_u64() >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
}

/// Standard normal via the Box-Muller transform (spare value cached).
fn next_normal() -> f64 {
    if let Some(v) = RNG_SPARE.with(|s| s.replace(None)) {
        return v;
    }
    loop {
        let u1 = next_f64();
        let u2 = next_f64();
        if u1 > 1e-300 {
            let r = (-2.0 * u1.ln()).sqrt();
            let th = std::f64::consts::TAU * u2;
            RNG_SPARE.with(|s| s.set(Some(r * th.sin())));
            return r * th.cos();
        }
    }
}

/// Resets the thread's generator; the same seed always yields the same
/// sequence. `0` is remapped so the state is never zero.
fn seed_rng(seed: i64) {
    let mixed = (seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    RNG_STATE.with(|c| c.set(mixed | 1));
    RNG_SPARE.with(|s| s.set(None));
}

/// Uniform integer in `[0, n)`; `n` must be positive.
fn next_below(n: u64) -> u64 {
    if n <= 1 {
        return 0;
    }
    // Rejection sampling for an unbiased result.
    let zone = (u64::MAX / n) * n;
    loop {
        let x = next_u64();
        if x < zone {
            return x % n;
        }
    }
}

// ---------------------------------------------------------------------------
// values <-> tensors
// ---------------------------------------------------------------------------

/// Wraps a tensor as a `Value`.
pub fn tensor_value(t: Rc<Tensor>) -> Value {
    Value::Native(Rc::new(NativeObj::Tensor(t)))
}

/// Returns the tensor inside `v` (seeing through `Box`/`Shared`).
pub fn as_tensor_opt(v: &Value) -> Option<Rc<Tensor>> {
    if let Value::Native(obj) = v.deref_ref() {
        if let NativeObj::Tensor(t) = &**obj {
            return Some(t.clone());
        }
    }
    None
}

/// Requires a `Tensor` argument.
pub fn as_tensor(v: &Value, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    match v.deref_ref() {
        Value::Native(obj) => match &**obj {
            NativeObj::Tensor(t) => Ok(t.clone()),
            other => Err(Signal::error(
                format!(
                    "`{}` expects a Tensor argument, found `{}`",
                    name,
                    crate::native::type_name(other)
                ),
                Some(span),
            )),
        },
        other => Err(Signal::error(
            format!(
                "`{}` expects a Tensor argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// A tensor or a number promoted to a 0-d tensor.
fn operand(v: &Value, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    if let Some(t) = as_tensor_opt(v) {
        return Ok(t);
    }
    match v.deref_ref() {
        Value::Float(f) => Ok(Tensor::leaf(vec![*f], Vec::new(), false)),
        Value::Int(i) => Ok(Tensor::leaf(vec![*i as f64], Vec::new(), false)),
        other => Err(Signal::error(
            format!(
                "`{}` expects a Tensor or a number, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Allocates room for `n` floats, reporting a clean error instead of
/// aborting when the request cannot be satisfied.
fn alloc_f64(buf: &mut Vec<f64>, n: usize, name: &str, span: Span) -> Result<(), Signal> {
    buf.try_reserve_exact(n).map_err(|_| {
        Signal::error(
            format!("`{}`: cannot allocate a tensor with {} elements", name, n),
            Some(span),
        )
    })
}

fn checked_numel(shape: &[usize], name: &str, span: Span) -> Result<usize, Signal> {
    numel_of(shape).ok_or_else(|| {
        Signal::error(
            format!("`{}`: shape {} is too large", name, fmt_shape(shape)),
            Some(span),
        )
    })
}

fn zeros_vec(n: usize, name: &str, span: Span) -> Result<Vec<f64>, Signal> {
    let mut v = Vec::new();
    alloc_f64(&mut v, n, name, span)?;
    v.resize(n, 0.0);
    Ok(v)
}

fn filled_vec(n: usize, value: f64, name: &str, span: Span) -> Result<Vec<f64>, Signal> {
    let mut v = Vec::new();
    alloc_f64(&mut v, n, name, span)?;
    v.resize(n, value);
    Ok(v)
}

/// Builds the output of an operation: records a graph node when autograd is
/// active and at least one input requires grad.
pub(crate) fn finish(op: Op, inputs: Vec<Rc<Tensor>>, data: Vec<f64>, shape: Vec<usize>) -> Rc<Tensor> {
    if grad::is_enabled() && inputs.iter().any(|t| t.requires_grad.get()) {
        let node = Rc::new(Node { op, inputs });
        Rc::new(Tensor {
            data: RefCell::new(data),
            shape,
            requires_grad: Cell::new(true),
            grad_fn: Some(node),
            grad: RefCell::new(None),
        })
    } else {
        Tensor::leaf(data, shape, false)
    }
}

// ---------------------------------------------------------------------------
// forward operations
// ---------------------------------------------------------------------------

fn unary_forward(
    a: &Rc<Tensor>,
    op: Op,
    name: &str,
    span: Span,
    f: impl Fn(f64) -> f64,
) -> Result<Rc<Tensor>, Signal> {
    let ad = a.data.borrow();
    let mut out = Vec::new();
    alloc_f64(&mut out, ad.len(), name, span)?;
    for &x in ad.iter() {
        out.push(f(x));
    }
    drop(ad);
    Ok(finish(op, vec![a.clone()], out, a.shape.clone()))
}

fn binary_forward(
    a: &Rc<Tensor>,
    b: &Rc<Tensor>,
    op: Op,
    name: &str,
    span: Span,
    f: impl Fn(f64, f64) -> f64,
) -> Result<Rc<Tensor>, Signal> {
    let out_shape = broadcast_shape(&a.shape, &b.shape)
        .map_err(|e| Signal::error(format!("`{}`: {}", name, e), Some(span)))?;
    let n = checked_numel(&out_shape, name, span)?;
    let mut out = Vec::new();
    alloc_f64(&mut out, n, name, span)?;
    {
        let ad = a.data.borrow();
        let bd = b.data.borrow();
        broadcast_binary_into(&ad, &a.shape, &bd, &b.shape, &out_shape, &mut out, f);
    }
    Ok(finish(op, vec![a.clone(), b.clone()], out, out_shape))
}

/// `gelu(x)` with the tanh approximation (`0.5 x (1 + tanh(sqrt(2/pi) (x +
/// 0.044715 x^3)))`).
fn gelu_f(x: f64) -> f64 {
    const C: f64 = 0.797_884_560_802_865_4;
    0.5 * x * (1.0 + (C * (x + 0.044_715 * x * x * x)).tanh())
}

pub(crate) fn add(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::Add, name, span, |x, y| x + y)
}

pub(crate) fn sub(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::Sub, name, span, |x, y| x - y)
}

pub(crate) fn mul(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::Mul, name, span, |x, y| x * y)
}

pub(crate) fn div(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::Div, name, span, |x, y| x / y)
}

pub(crate) fn neg_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Neg, name, span, |x| -x)
}

fn pow_forward(a: &Rc<Tensor>, p: f64, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Pow(p), name, span, |x| x.powf(p))
}

fn pow_tensor_forward(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::PowTensor, name, span, |x, y| x.powf(y))
}

fn exp_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Exp, name, span, f64::exp)
}

fn log_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Log, name, span, f64::ln)
}

fn sqrt_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Sqrt, name, span, f64::sqrt)
}

fn tanh_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Tanh, name, span, f64::tanh)
}

fn relu_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Relu, name, span, |x| if x > 0.0 { x } else { 0.0 })
}

fn sigmoid_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Sigmoid, name, span, |x| {
        if x >= 0.0 {
            1.0 / (1.0 + (-x).exp())
        } else {
            let e = x.exp();
            e / (1.0 + e)
        }
    })
}

fn gelu_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Gelu, name, span, gelu_f)
}

fn abs_forward(a: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    unary_forward(a, Op::Abs, name, span, f64::abs)
}

fn clamp_forward(a: &Rc<Tensor>, lo: f64, hi: f64, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    if lo > hi {
        return Err(Signal::error(
            format!("`{}`: minimum {} is greater than maximum {}", name, format_float(lo), format_float(hi)),
            Some(span),
        ));
    }
    unary_forward(a, Op::Clamp(lo, hi), name, span, |x| {
        if x < lo {
            lo
        } else if x > hi {
            hi
        } else {
            x
        }
    })
}

fn maximum_forward(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::Maximum, name, span, f64::max)
}

fn minimum_forward(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    binary_forward(a, b, Op::Minimum, name, span, f64::min)
}

pub(crate) fn matmul_forward(a: &Rc<Tensor>, b: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let plan = mm_plan(&a.shape, &b.shape).map_err(|e| Signal::error(format!("`{}`: {}", name, e), Some(span)))?;
    let out_shape = plan.out_shape();
    let batch_n = numel_of(&plan.batch).unwrap_or(1);
    let total = batch_n
        .checked_mul(plan.m)
        .and_then(|x| x.checked_mul(plan.n))
        .ok_or_else(|| Signal::error(format!("`{}`: result shape {} is too large", name, fmt_shape(&out_shape)), Some(span)))?;
    let mut out = zeros_vec(total, name, span)?;
    let (m, k, n) = (plan.m, plan.k, plan.n);
    if m > 0 && k > 0 && n > 0 && total > 0 {
        let ad = a.data.borrow();
        let bd = b.data.borrow();
        each_batch(&plan, |bi, ai, bj| {
            matmul_2d(
                &ad[ai * m * k..(ai + 1) * m * k],
                &bd[bj * k * n..(bj + 1) * k * n],
                &mut out[bi * m * n..(bi + 1) * m * n],
                m,
                k,
                n,
            );
        });
    }
    Ok(finish(Op::MatMul, vec![a.clone(), b.clone()], out, out_shape))
}

/// Shape of a reduction of `shape` over `axis`.
fn reduced_shape(shape: &[usize], axis: Option<usize>, keepdim: bool) -> Vec<usize> {
    match axis {
        None => {
            if keepdim {
                vec![1; shape.len()]
            } else {
                Vec::new()
            }
        }
        Some(ax) => {
            let mut s = shape.to_vec();
            if keepdim {
                s[ax] = 1;
            } else {
                s.remove(ax);
            }
            s
        }
    }
}

fn reduce_sum_into(data: &[f64], shape: &[usize], axis: Option<usize>, out: &mut [f64]) {
    match axis {
        None => {
            let mut s = 0.0;
            for &x in data {
                s += x;
            }
            if !out.is_empty() {
                out[0] = s;
            }
        }
        Some(ax) => {
            let dim = shape[ax];
            let inner = shape[ax + 1..].iter().product::<usize>().max(1);
            if dim == 0 || inner == 0 {
                return;
            }
            let outer = data.len() / (dim * inner);
            for o in 0..outer {
                for j in 0..dim {
                    let base = (o * dim + j) * inner;
                    let ob = o * inner;
                    for inn in 0..inner {
                        out[ob + inn] += data[base + inn];
                    }
                }
            }
        }
    }
}

fn reduce_max_into(data: &[f64], shape: &[usize], axis: Option<usize>, out: &mut [f64]) {
    match axis {
        None => {
            let mut m = f64::NEG_INFINITY;
            for &x in data {
                if x > m {
                    m = x;
                }
            }
            if !out.is_empty() {
                out[0] = m;
            }
        }
        Some(ax) => {
            let dim = shape[ax];
            let inner = shape[ax + 1..].iter().product::<usize>().max(1);
            for v in out.iter_mut() {
                *v = f64::NEG_INFINITY;
            }
            if dim == 0 || inner == 0 {
                return;
            }
            let outer = data.len() / (dim * inner);
            for o in 0..outer {
                for j in 0..dim {
                    let base = (o * dim + j) * inner;
                    let ob = o * inner;
                    for inn in 0..inner {
                        let x = data[base + inn];
                        if x > out[ob + inn] {
                            out[ob + inn] = x;
                        }
                    }
                }
            }
        }
    }
}

fn sum_forward(a: &Rc<Tensor>, axis: Option<usize>, keepdim: bool, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let shape = reduced_shape(&a.shape, axis, keepdim);
    let n = checked_numel(&shape, name, span)?;
    let mut out = zeros_vec(n, name, span)?;
    let ad = a.data.borrow();
    reduce_sum_into(&ad, &a.shape, axis, &mut out);
    drop(ad);
    Ok(finish(Op::Sum { axis, keepdim }, vec![a.clone()], out, shape))
}

fn mean_forward(a: &Rc<Tensor>, axis: Option<usize>, keepdim: bool, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let shape = reduced_shape(&a.shape, axis, keepdim);
    let n = checked_numel(&shape, name, span)?;
    let mut out = zeros_vec(n, name, span)?;
    let count = match axis {
        None => a.numel(),
        Some(ax) => a.shape[ax],
    };
    let ad = a.data.borrow();
    reduce_sum_into(&ad, &a.shape, axis, &mut out);
    drop(ad);
    if count > 0 {
        let inv = 1.0 / count as f64;
        for v in out.iter_mut() {
            *v *= inv;
        }
    } else {
        for v in out.iter_mut() {
            *v = f64::NAN;
        }
    }
    Ok(finish(Op::Mean { axis, keepdim }, vec![a.clone()], out, shape))
}

fn max_forward(a: &Rc<Tensor>, axis: Option<usize>, keepdim: bool, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let shape = reduced_shape(&a.shape, axis, keepdim);
    let n = checked_numel(&shape, name, span)?;
    let mut out = zeros_vec(n, name, span)?;
    let ad = a.data.borrow();
    reduce_max_into(&ad, &a.shape, axis, &mut out);
    drop(ad);
    Ok(finish(Op::Max { axis, keepdim }, vec![a.clone()], out, shape))
}

/// `argmax` returns the flat index of the first maximum (no axis) or a tensor
/// of indices along `axis` (no gradient).
fn argmax_forward(a: &Rc<Tensor>, axis: Option<usize>, name: &str, span: Span) -> Result<Value, Signal> {
    let ad = a.data.borrow();
    match axis {
        None => {
            if ad.is_empty() {
                return Err(Signal::error(format!("`{}`: cannot take argmax of an empty tensor", name), Some(span)));
            }
            let mut best = ad[0];
            let mut arg = 0usize;
            for (i, &v) in ad.iter().enumerate() {
                if v > best {
                    best = v;
                    arg = i;
                }
            }
            Ok(Value::Int(arg as i64))
        }
        Some(ax) => {
            let dim = a.shape[ax];
            let inner = a.shape[ax + 1..].iter().product::<usize>().max(1);
            let mut shape = a.shape.clone();
            shape.remove(ax);
            let n = checked_numel(&shape, name, span)?;
            let mut out = zeros_vec(n, name, span)?;
            if dim > 0 {
                let outer = ad.len() / (dim * inner);
                for o in 0..outer {
                    for inn in 0..inner {
                        let mut best = f64::NEG_INFINITY;
                        let mut arg = 0usize;
                        for j in 0..dim {
                            let v = ad[(o * dim + j) * inner + inn];
                            if v > best {
                                best = v;
                                arg = j;
                            }
                        }
                        out[o * inner + inn] = arg as f64;
                    }
                }
            }
            Ok(tensor_value(Tensor::leaf(out, shape, false)))
        }
    }
}

fn softmax_forward(a: &Rc<Tensor>, axis: usize, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let ad = a.data.borrow();
    let n = ad.len();
    let mut out = zeros_vec(n, name, span)?;
    let dim = a.shape[axis];
    let inner = a.shape[axis + 1..].iter().product::<usize>().max(1);
    if dim > 0 && inner > 0 {
        let outer = n / (dim * inner);
        for o in 0..outer {
            for inn in 0..inner {
                let mut m = f64::NEG_INFINITY;
                for j in 0..dim {
                    let x = ad[(o * dim + j) * inner + inn];
                    if x > m {
                        m = x;
                    }
                }
                let mut s = 0.0;
                for j in 0..dim {
                    let e = (ad[(o * dim + j) * inner + inn] - m).exp();
                    out[(o * dim + j) * inner + inn] = e;
                    s += e;
                }
                if s > 0.0 {
                    for j in 0..dim {
                        out[(o * dim + j) * inner + inn] /= s;
                    }
                }
            }
        }
    }
    drop(ad);
    Ok(finish(Op::Softmax(axis), vec![a.clone()], out, a.shape.clone()))
}

fn cross_entropy_forward(logits: &Rc<Tensor>, targets: Vec<usize>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let ld = logits.data.borrow();
    let (n, c) = match logits.shape.len() {
        1 => (1usize, logits.shape[0]),
        2 => (logits.shape[0], logits.shape[1]),
        _ => {
            return Err(Signal::error(
                format!(
                    "`{}` expects logits of shape [n, classes] or [classes], found {}",
                    name,
                    fmt_shape(&logits.shape)
                ),
                Some(span),
            ))
        }
    };
    if c == 0 {
        return Err(Signal::error(format!("`{}`: logits have no classes (shape {})", name, fmt_shape(&logits.shape)), Some(span)));
    }
    if targets.len() != n {
        return Err(Signal::error(
            format!("`{}`: got {} target(s) for {} row(s) of logits", name, targets.len(), n),
            Some(span),
        ));
    }
    let mut loss = 0.0;
    for i in 0..n {
        let row = &ld[i * c..(i + 1) * c];
        let mut m = f64::NEG_INFINITY;
        for &x in row {
            if x > m {
                m = x;
            }
        }
        let mut s = 0.0;
        for &x in row {
            s += (x - m).exp();
        }
        let t = targets[i];
        if t >= c {
            return Err(Signal::error(
                format!("`{}`: target {} is out of range for {} classes (valid: 0..{})", name, t, c, c),
                Some(span),
            ));
        }
        loss += m + s.ln() - row[t];
    }
    let loss = if n == 0 { 0.0 } else { loss / n as f64 };
    drop(ld);
    Ok(finish(
        Op::CrossEntropy { targets, n, classes: c },
        vec![logits.clone()],
        vec![loss],
        Vec::new(),
    ))
}

fn mse_forward(pred: &Rc<Tensor>, target: &Rc<Tensor>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let out_shape = broadcast_shape(&pred.shape, &target.shape)
        .map_err(|e| Signal::error(format!("`{}`: {}", name, e), Some(span)))?;
    let n = checked_numel(&out_shape, name, span)?;
    let mut s = 0.0;
    {
        let pd = pred.data.borrow();
        let td = target.data.borrow();
        if n > 0 {
            let diff = broadcast_binary(&pd, &pred.shape, &td, &target.shape, &out_shape, |a, b| a - b);
            for d in &diff {
                s += d * d;
            }
        }
    }
    let loss = if n == 0 { 0.0 } else { s / n as f64 };
    Ok(finish(Op::MseLoss { n }, vec![pred.clone(), target.clone()], vec![loss], Vec::new()))
}

fn reshape_forward(a: &Rc<Tensor>, new_shape: Vec<usize>, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let want = checked_numel(&new_shape, name, span)?;
    let have = a.numel();
    if want != have {
        return Err(Signal::error(
            format!(
                "`{}`: cannot reshape a tensor of shape {} ({} elements) into {} ({} elements)",
                name,
                fmt_shape(&a.shape),
                have,
                fmt_shape(&new_shape),
                want
            ),
            Some(span),
        ));
    }
    let data = a.data.borrow().clone();
    Ok(finish(Op::Reshape, vec![a.clone()], data, new_shape))
}

fn slice_forward(a: &Rc<Tensor>, dim: usize, start: usize, end: usize, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let d = a.shape[dim];
    if start > end || end > d {
        return Err(Signal::error(
            format!(
                "`{}`: range {}..{} is out of bounds for axis {} with size {}",
                name, start, end, dim, d
            ),
            Some(span),
        ));
    }
    let mut shape = a.shape.clone();
    shape[dim] = end - start;
    let n = checked_numel(&shape, name, span)?;
    let mut out = zeros_vec(n, name, span)?;
    let inner = a.shape[dim + 1..].iter().product::<usize>().max(1);
    let len = end - start;
    if inner > 0 && len > 0 && d > 0 {
        let ad = a.data.borrow();
        let outer = ad.len() / (d * inner);
        for o in 0..outer {
            let src = (o * d + start) * inner;
            let dst = o * len * inner;
            if src + len * inner <= ad.len() && dst + len * inner <= out.len() {
                out[dst..dst + len * inner].copy_from_slice(&ad[src..src + len * inner]);
            }
        }
    }
    Ok(finish(Op::Slice { dim, start, end }, vec![a.clone()], out, shape))
}

fn index_row_forward(a: &Rc<Tensor>, idx: usize, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    if a.shape.is_empty() {
        return Err(Signal::error(format!("`{}`: cannot index a 0-d tensor", name), Some(span)));
    }
    let d = a.shape[0];
    if idx >= d {
        return Err(Signal::error(
            format!("`{}`: index {} is out of bounds for axis 0 with size {}", name, idx, d),
            Some(span),
        ));
    }
    let ad = a.data.borrow();
    if a.shape.len() == 1 {
        let v = ad[idx];
        drop(ad);
        return Ok(finish(Op::IndexAt(idx), vec![a.clone()], vec![v], Vec::new()));
    }
    let row: usize = a.shape[1..].iter().product();
    let start = idx * row;
    let data = ad[start..start + row].to_vec();
    drop(ad);
    Ok(finish(Op::IndexRow(idx), vec![a.clone()], data, a.shape[1..].to_vec()))
}

fn index_at_forward(a: &Rc<Tensor>, indices: &[usize], name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    if indices.len() != a.shape.len() {
        return Err(Signal::error(
            format!(
                "`{}`: got {} index(es) for a tensor with {} dimension(s)",
                name,
                indices.len(),
                a.shape.len()
            ),
            Some(span),
        ));
    }
    let st = strides_of(&a.shape);
    let mut flat = 0usize;
    for (d, &i) in indices.iter().enumerate() {
        if i >= a.shape[d] {
            return Err(Signal::error(
                format!(
                    "`{}`: index {} is out of bounds for axis {} with size {}",
                    name, i, d, a.shape[d]
                ),
                Some(span),
            ));
        }
        flat += i * st[d];
    }
    let v = a.data.borrow()[flat];
    Ok(finish(Op::IndexAt(flat), vec![a.clone()], vec![v], Vec::new()))
}

fn index_select_forward(a: &Rc<Tensor>, dim: usize, indices: &[usize], name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let d = a.shape[dim];
    for (i, &ix) in indices.iter().enumerate() {
        if ix >= d {
            return Err(Signal::error(
                format!(
                    "`{}`: index {} (at position {}) is out of bounds for axis {} with size {}",
                    name, ix, i, dim, d
                ),
                Some(span),
            ));
        }
    }
    let mut shape = a.shape.clone();
    shape[dim] = indices.len();
    let n = checked_numel(&shape, name, span)?;
    let mut out = zeros_vec(n, name, span)?;
    let inner = a.shape[dim + 1..].iter().product::<usize>().max(1);
    let len = indices.len();
    if inner > 0 && len > 0 && d > 0 {
        let ad = a.data.borrow();
        let outer = ad.len() / (d * inner);
        for o in 0..outer {
            for (ii, &src) in indices.iter().enumerate() {
                let s = (o * d + src) * inner;
                let t = (o * len + ii) * inner;
                if s + inner <= ad.len() && t + inner <= out.len() {
                    out[t..t + inner].copy_from_slice(&ad[s..s + inner]);
                }
            }
        }
    }
    Ok(finish(
        Op::IndexSelect { dim, indices: indices.to_vec() },
        vec![a.clone()],
        out,
        shape,
    ))
}

fn cat_forward(tensors: &[Rc<Tensor>], axis: usize, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    if tensors.is_empty() {
        return Err(Signal::error(format!("`{}` needs at least one tensor", name), Some(span)));
    }
    let nd = tensors[0].shape.len();
    if nd == 0 {
        return Err(Signal::error(format!("`{}`: cannot concatenate 0-d tensors", name), Some(span)));
    }
    let mut shape = tensors[0].shape.clone();
    let mut total_axis = 0usize;
    let mut sizes = Vec::with_capacity(tensors.len());
    for (i, t) in tensors.iter().enumerate() {
        if t.shape.len() != nd {
            return Err(Signal::error(
                format!(
                    "`{}`: tensor {} has shape {} but tensor 0 has shape {} (all tensors must have the same number of dimensions)",
                    name, i, fmt_shape(&t.shape), fmt_shape(&tensors[0].shape)
                ),
                Some(span),
            ));
        }
        for d in 0..nd {
            if d != axis && t.shape[d] != tensors[0].shape[d] {
                return Err(Signal::error(
                    format!(
                        "`{}`: tensor {} has shape {} but tensor 0 has shape {}; shapes must match except on axis {}",
                        name, i, fmt_shape(&t.shape), fmt_shape(&tensors[0].shape), axis
                    ),
                    Some(span),
                ));
            }
        }
        total_axis += t.shape[axis];
        sizes.push(t.shape[axis]);
    }
    shape[axis] = total_axis;
    let n = checked_numel(&shape, name, span)?;
    let mut out = zeros_vec(n, name, span)?;
    let inner = shape[axis + 1..].iter().product::<usize>().max(1);
    if inner > 0 && total_axis > 0 {
        let outer = n / (total_axis * inner);
        let mut offset = 0usize;
        for t in tensors {
            let td = t.data.borrow();
            let s = t.shape[axis];
            for o in 0..outer {
                let src = o * s * inner;
                let dst = (o * total_axis + offset) * inner;
                if src + s * inner <= td.len() && dst + s * inner <= out.len() {
                    out[dst..dst + s * inner].copy_from_slice(&td[src..src + s * inner]);
                }
            }
            offset += s;
        }
    }
    Ok(finish(Op::Cat { axis, sizes }, tensors.to_vec(), out, shape))
}

fn stack_forward(tensors: &[Rc<Tensor>], name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    if tensors.is_empty() {
        return Err(Signal::error(format!("`{}` needs at least one tensor", name), Some(span)));
    }
    let first = &tensors[0].shape;
    for (i, t) in tensors.iter().enumerate() {
        if &t.shape != first {
            return Err(Signal::error(
                format!(
                    "`{}`: tensor {} has shape {} but tensor 0 has shape {} (all tensors must have the same shape)",
                    name, i, fmt_shape(&t.shape), fmt_shape(first)
                ),
                Some(span),
            ));
        }
    }
    let mut shape = Vec::with_capacity(first.len() + 1);
    shape.push(tensors.len());
    shape.extend_from_slice(first);
    let n = checked_numel(&shape, name, span)?;
    let mut out = Vec::new();
    alloc_f64(&mut out, n, name, span)?;
    for t in tensors {
        let td = t.data.borrow();
        out.extend_from_slice(&td);
    }
    Ok(finish(Op::Stack, tensors.to_vec(), out, shape))
}

// ---------------------------------------------------------------------------
// display, equality, conversions
// ---------------------------------------------------------------------------

fn write_nested(data: &[f64], shape: &[usize], offset: usize, out: &mut String) -> usize {
    if shape.is_empty() {
        out.push_str(&format_float(data[offset]));
        return offset + 1;
    }
    out.push('[');
    let n = shape[0];
    let mut off = offset;
    for i in 0..n {
        if i > 0 {
            out.push_str(", ");
        }
        off = write_nested(data, &shape[1..], off, out);
    }
    out.push(']');
    off
}

/// `Tensor(shape=[2, 2], data=[[1.0, 2.0], [3.0, 4.0]])`, with
/// `requires_grad=true` appended when set. Tensors with more than 64
/// elements show a short preview of the first values instead.
pub fn tensor_to_string(t: &Tensor) -> String {
    let d = t.data.borrow();
    let mut s = format!("Tensor(shape={}, data=", fmt_shape(&t.shape));
    if d.len() > 64 {
        s.push('[');
        for (i, v) in d.iter().take(6).enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            s.push_str(&format_float(*v));
        }
        let _ = write!(s, ", ... ({} elements)]", d.len());
    } else {
        write_nested(&d, &t.shape, 0, &mut s);
    }
    if t.requires_grad.get() {
        s.push_str(", requires_grad=true");
    }
    s.push(')');
    s
}

/// Structural equality: same shape and same element values.
pub fn tensor_eq(a: &Tensor, b: &Tensor) -> bool {
    if a.shape != b.shape {
        return false;
    }
    let ad = a.data.borrow();
    let bd = b.data.borrow();
    ad.len() == bd.len() && ad.iter().zip(bd.iter()).all(|(x, y)| x == y)
}

/// `|a - b| <= tol` for every element and identical shapes.
pub fn allclose(a: &Tensor, b: &Tensor, tol: f64) -> bool {
    if a.shape != b.shape {
        return false;
    }
    let ad = a.data.borrow();
    let bd = b.data.borrow();
    ad.len() == bd.len() && ad.iter().zip(bd.iter()).all(|(x, y)| (x - y).abs() <= tol)
}

fn to_value_nested(data: &[f64], shape: &[usize], offset: &mut usize) -> Value {
    if shape.is_empty() {
        let v = Value::Float(data.get(*offset).copied().unwrap_or(f64::NAN));
        *offset += 1;
        return v;
    }
    let mut items = Vec::with_capacity(shape[0]);
    for _ in 0..shape[0] {
        items.push(to_value_nested(data, &shape[1..], offset));
    }
    Value::list(items)
}

/// Text shown for a native handle (`Value::show` and `println`).
pub fn show(obj: &NativeObj) -> String {
    match obj {
        NativeObj::Tensor(t) => tensor_to_string(t),
        other => format!("<{}>", crate::native::type_name(other)),
    }
}

/// Equality of two native handles: tensors compare by shape and data, other
/// handles compare by identity.
pub fn value_eq(a: &Rc<NativeObj>, b: &Rc<NativeObj>) -> bool {
    if Rc::ptr_eq(a, b) {
        return true;
    }
    match (&**a, &**b) {
        (NativeObj::Tensor(x), NativeObj::Tensor(y)) => tensor_eq(x, y),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// argument parsing
// ---------------------------------------------------------------------------

/// A shape argument: an `Int` (one dimension) or a `List<Int>`.
fn need_shape(name: &str, v: &Value, span: Span) -> Result<Vec<usize>, Signal> {
    match v.deref_ref() {
        Value::Int(n) => {
            if *n < 0 {
                return Err(Signal::error(
                    format!("`{}`: shape dimensions must be non-negative, got {}", name, n),
                    Some(span),
                ));
            }
            Ok(vec![*n as usize])
        }
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, it) in items.iter().enumerate() {
                match it.deref_ref() {
                    Value::Int(n) if *n >= 0 => out.push(*n as usize),
                    Value::Int(n) => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: shape dimension {} is {}, but dimensions must be non-negative",
                                name, i, n
                            ),
                            Some(span),
                        ))
                    }
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: shape must be a List<Int>, found `{}` at index {}",
                                name,
                                other.type_name(),
                                i
                            ),
                            Some(span),
                        ))
                    }
                }
            }
            Ok(out)
        }
        other => Err(Signal::error(
            format!(
                "`{}` expects a shape (an Int or a List<Int>), found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Optional trailing `requires_grad` Bool argument at `args[idx]`.
fn opt_rg(name: &str, args: &[Value], idx: usize, span: Span) -> Result<bool, Signal> {
    if args.len() > idx {
        need_bool(name, &args[idx], span)
    } else {
        Ok(false)
    }
}

fn int_list(name: &str, v: &Value, span: Span) -> Result<Vec<i64>, Signal> {
    let items = need_list(name, v, span)?;
    let mut out = Vec::with_capacity(items.len());
    for (i, it) in items.iter().enumerate() {
        match it.deref_ref() {
            Value::Int(n) => out.push(*n),
            other => {
                return Err(Signal::error(
                    format!(
                        "`{}`: element {} must be an Int, found `{}`",
                        name,
                        i,
                        other.type_name()
                    ),
                    Some(span),
                ))
            }
        }
    }
    Ok(out)
}

/// Normalises an axis argument (`Int`, negative counts from the end).
fn axis_arg(name: &str, v: &Value, ndim: usize, span: Span) -> Result<usize, Signal> {
    let a = need_int(name, v, span)?;
    if ndim == 0 {
        return Err(Signal::error(
            format!("`{}`: a 0-d tensor has no axes", name),
            Some(span),
        ));
    }
    let ax = if a < 0 { a + ndim as i64 } else { a };
    if ax < 0 || ax >= ndim as i64 {
        return Err(Signal::error(
            format!(
                "`{}`: axis {} is out of range for a tensor with {} dimension(s)",
                name, a, ndim
            ),
            Some(span),
        ));
    }
    Ok(ax as usize)
}

/// Normalises a list of indices against `shape` (negative counts from the
/// end) and checks their count and bounds.
fn check_indices(name: &str, idx: &[i64], shape: &[usize], span: Span) -> Result<Vec<usize>, Signal> {
    if idx.len() != shape.len() {
        return Err(Signal::error(
            format!(
                "`{}`: got {} index(es) for a tensor with {} dimension(s)",
                name,
                idx.len(),
                shape.len()
            ),
            Some(span),
        ));
    }
    let mut out = Vec::with_capacity(idx.len());
    for (d, &i) in idx.iter().enumerate() {
        let n = shape[d] as i64;
        let i = if i < 0 { i + n } else { i };
        if i < 0 || i >= n {
            return Err(Signal::error(
                format!(
                    "`{}`: index {} is out of bounds for axis {} with size {}",
                    name,
                    idx[d],
                    d,
                    shape[d]
                ),
                Some(span),
            ));
        }
        out.push(i as usize);
    }
    Ok(out)
}

fn two_operands(name: &str, args: &[Value], span: Span) -> Result<(Rc<Tensor>, Rc<Tensor>), Signal> {
    arg_count(name, args, 2, 2, span)?;
    Ok((operand(&args[0], name, span)?, operand(&args[1], name, span)?))
}

/// Class indices for `cross_entropy`: an `Int`, a `List<Int>` or a 1-D
/// tensor of whole numbers.
fn target_list(name: &str, v: &Value, span: Span) -> Result<Vec<usize>, Signal> {
    let ints: Vec<i64> = match v.deref_ref() {
        Value::Int(i) => vec![*i],
        Value::List(_) => int_list(name, v, span)?,
        Value::Native(obj) => match &**obj {
            NativeObj::Tensor(t) => {
                let d = t.data.borrow();
                let mut out = Vec::with_capacity(d.len());
                for (i, &x) in d.iter().enumerate() {
                    let r = x.round();
                    if !x.is_finite() || (x - r).abs() > 1e-9 {
                        return Err(Signal::error(
                            format!(
                                "`{}`: target value {} (at flat index {}) is not a whole number",
                                name,
                                format_float(x),
                                i
                            ),
                            Some(span),
                        ));
                    }
                    out.push(r as i64);
                }
                out
            }
            other => {
                return Err(Signal::error(
                    format!(
                        "`{}` expects class indices (an Int, a List<Int> or an Int tensor), found `{}`",
                        name,
                        crate::native::type_name(other)
                    ),
                    Some(span),
                ))
            }
        },
        other => {
            return Err(Signal::error(
                format!(
                    "`{}` expects class indices (an Int, a List<Int> or an Int tensor), found `{}`",
                    name,
                    other.type_name()
                ),
                Some(span),
            ))
        }
    };
    let mut out = Vec::with_capacity(ints.len());
    for (i, &k) in ints.iter().enumerate() {
        if k < 0 {
            return Err(Signal::error(
                format!("`{}`: target {} (at position {}) is negative", name, k, i),
                Some(span),
            ));
        }
        out.push(k as usize);
    }
    Ok(out)
}

/// Resolves a `reshape` target that may contain one `-1`.
fn shape_with_infer(name: &str, v: &Value, numel: usize, span: Span) -> Result<Vec<usize>, Signal> {
    let dims: Vec<i64> = match v.deref_ref() {
        Value::Int(n) => vec![*n],
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, it) in items.iter().enumerate() {
                match it.deref_ref() {
                    Value::Int(n) => out.push(*n),
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: shape must be a List<Int>, found `{}` at index {}",
                                name,
                                other.type_name(),
                                i
                            ),
                            Some(span),
                        ))
                    }
                }
            }
            out
        }
        other => {
            return Err(Signal::error(
                format!(
                    "`{}` expects a shape (an Int or a List<Int>), found `{}`",
                    name,
                    other.type_name()
                ),
                Some(span),
            ))
        }
    };
    let mut infer: Option<usize> = None;
    let mut known: usize = 1;
    for (i, &d) in dims.iter().enumerate() {
        if d == -1 {
            if infer.is_some() {
                return Err(Signal::error(
                    format!("`{}`: shape {} has more than one -1 dimension", name, fmt_shape_i64(&dims)),
                    Some(span),
                ));
            }
            infer = Some(i);
        } else if d < 0 {
            return Err(Signal::error(
                format!(
                    "`{}`: shape dimension {} is {}, but dimensions must be non-negative (only -1 is allowed, to infer a dimension)",
                    name, i, d
                ),
                Some(span),
            ));
        } else {
            known = known.checked_mul(d as usize).ok_or_else(|| {
                Signal::error(format!("`{}`: shape {} is too large", name, fmt_shape_i64(&dims)), Some(span))
            })?;
        }
    }
    let mut out = Vec::with_capacity(dims.len());
    match infer {
        Some(pos) => {
            if known == 0 || numel % known != 0 {
                return Err(Signal::error(
                    format!(
                        "`{}`: cannot infer the -1 dimension of shape {} from {} element(s)",
                        name,
                        fmt_shape_i64(&dims),
                        numel
                    ),
                    Some(span),
                ));
            }
            for (i, &d) in dims.iter().enumerate() {
                out.push(if i == pos { numel / known } else { d as usize });
            }
        }
        None => {
            if known != numel {
                return Err(Signal::error(
                    format!(
                        "`{}`: cannot reshape {} element(s) into shape {} ({} element(s))",
                        name,
                        numel,
                        fmt_shape_i64(&dims),
                        known
                    ),
                    Some(span),
                ));
            }
            for &d in &dims {
                out.push(d as usize);
            }
        }
    }
    Ok(out)
}

fn fmt_shape_i64(dims: &[i64]) -> String {
    let mut s = String::from("[");
    for (i, d) in dims.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let _ = write!(s, "{}", d);
    }
    s.push(']');
    s
}

// ---------------------------------------------------------------------------
// std.tensor / std.grad dispatch
// ---------------------------------------------------------------------------

/// Dispatches a `std.tensor.*` or `std.grad.*` builtin call.
pub fn call(interp: &mut Interpreter, full_name: &str, args: &[Value], span: Span) -> EvalResult {
    let op = if let Some(rest) = full_name.strip_prefix("std.tensor.") {
        rest
    } else if let Some(rest) = full_name.strip_prefix("std.grad.") {
        rest
    } else {
        return Err(Signal::error(
            format!("`{}` is not a std.tensor function", full_name),
            Some(span),
        ));
    };
    call_op(interp, full_name, op, args, span)
}

fn call_op(interp: &mut Interpreter, name: &str, op: &str, args: &[Value], span: Span) -> EvalResult {
    match op {
        // ---- constructors -------------------------------------------------
        "zeros" | "ones" => {
            arg_count(name, args, 1, 2, span)?;
            let shape = need_shape(name, &args[0], span)?;
            let rg = opt_rg(name, args, 1, span)?;
            let n = checked_numel(&shape, name, span)?;
            let v = if op == "zeros" { 0.0 } else { 1.0 };
            Ok(tensor_value(Tensor::leaf(filled_vec(n, v, name, span)?, shape, rg)))
        }
        "full" => {
            arg_count(name, args, 2, 3, span)?;
            let shape = need_shape(name, &args[0], span)?;
            let value = need_float(name, &args[1], span)?;
            let rg = opt_rg(name, args, 2, span)?;
            let n = checked_numel(&shape, name, span)?;
            Ok(tensor_value(Tensor::leaf(filled_vec(n, value, name, span)?, shape, rg)))
        }
        "arange" => {
            arg_count(name, args, 1, 3, span)?;
            let (start, end, step) = if args.len() == 1 {
                (0.0, need_float(name, &args[0], span)?, 1.0)
            } else if args.len() == 2 {
                (
                    need_float(name, &args[0], span)?,
                    need_float(name, &args[1], span)?,
                    1.0,
                )
            } else {
                (
                    need_float(name, &args[0], span)?,
                    need_float(name, &args[1], span)?,
                    need_float(name, &args[2], span)?,
                )
            };
            if step == 0.0 || step.is_nan() {
                return Err(Signal::error(format!("`{}`: step must not be zero", name), Some(span)));
            }
            let count_f = ((end - start) / step).ceil();
            if count_f.is_nan() {
                return Err(Signal::error(format!("`{}`: start, end and step must be numbers", name), Some(span)));
            }
            let count = if count_f <= 0.0 { 0usize } else { count_f as usize };
            let mut data = Vec::new();
            alloc_f64(&mut data, count, name, span)?;
            for i in 0..count {
                data.push(start + i as f64 * step);
            }
            Ok(tensor_value(Tensor::leaf(data, vec![count], false)))
        }
        "rand" | "randn" => {
            arg_count(name, args, 1, 2, span)?;
            let shape = need_shape(name, &args[0], span)?;
            let rg = opt_rg(name, args, 1, span)?;
            let n = checked_numel(&shape, name, span)?;
            let mut data = Vec::new();
            alloc_f64(&mut data, n, name, span)?;
            if op == "rand" {
                for _ in 0..n {
                    data.push(next_f64());
                }
            } else {
                for _ in 0..n {
                    data.push(next_normal());
                }
            }
            Ok(tensor_value(Tensor::leaf(data, shape, rg)))
        }
        "randint" => {
            arg_count(name, args, 3, 3, span)?;
            let low = need_int(name, &args[0], span)?;
            let high = need_int(name, &args[1], span)?;
            if high <= low {
                return Err(Signal::error(
                    format!("`{}`: high ({}) must be greater than low ({})", name, high, low),
                    Some(span),
                ));
            }
            let shape = need_shape(name, &args[2], span)?;
            let n = checked_numel(&shape, name, span)?;
            let range = (high as i128 - low as i128) as u64;
            let mut data = Vec::new();
            alloc_f64(&mut data, n, name, span)?;
            for _ in 0..n {
                data.push((low as i128 + next_below(range) as i128) as f64);
            }
            Ok(tensor_value(Tensor::leaf(data, shape, false)))
        }
        "randperm" => {
            arg_count(name, args, 1, 1, span)?;
            let n = need_int(name, &args[0], span)?;
            if n < 0 {
                return Err(Signal::error(
                    format!("`{}`: n must be non-negative, got {}", name, n),
                    Some(span),
                ));
            }
            if n > 10_000_000 {
                return Err(Signal::error(
                    format!("`{}`: n is too large ({})", name, n),
                    Some(span),
                ));
            }
            let n = n as usize;
            let mut v: Vec<i64> = (0..n as i64).collect();
            for i in (1..n).rev() {
                let j = next_below(i as u64 + 1) as usize;
                v.swap(i, j);
            }
            Ok(Value::list(v.into_iter().map(Value::Int).collect()))
        }
        "manual_seed" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_int(name, &args[0], span)?;
            seed_rng(s);
            Ok(Value::Unit)
        }
        "from_list" => {
            arg_count(name, args, 1, 2, span)?;
            let rg = opt_rg(name, args, 1, span)?;
            let mut shape = Vec::new();
            list_shape(name, &args[0], span, &mut shape)?;
            let n = checked_numel(&shape, name, span)?;
            let mut data = Vec::new();
            alloc_f64(&mut data, n, name, span)?;
            list_collect(name, &args[0], span, &mut data)?;
            Ok(tensor_value(Tensor::leaf(data, shape, rg)))
        }
        "one_hot" => {
            arg_count(name, args, 2, 2, span)?;
            let idx = int_list(name, &args[0], span)?;
            let classes = need_int(name, &args[1], span)?;
            if classes <= 0 {
                return Err(Signal::error(
                    format!("`{}`: classes must be positive, got {}", name, classes),
                    Some(span),
                ));
            }
            let c = classes as usize;
            let n = idx
                .len()
                .checked_mul(c)
                .ok_or_else(|| Signal::error(format!("`{}`: result is too large", name), Some(span)))?;
            let mut data = zeros_vec(n, name, span)?;
            for (i, &k) in idx.iter().enumerate() {
                if k < 0 || k as usize >= c {
                    return Err(Signal::error(
                        format!(
                            "`{}`: index {} (at position {}) is out of range for {} classes",
                            name, k, i, c
                        ),
                        Some(span),
                    ));
                }
                data[i * c + k as usize] = 1.0;
            }
            Ok(tensor_value(Tensor::leaf(data, vec![idx.len(), c], false)))
        }
        "zeros_like" | "ones_like" => {
            arg_count(name, args, 1, 2, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let rg = opt_rg(name, args, 1, span)?;
            let v = if op == "zeros_like" { 0.0 } else { 1.0 };
            Ok(tensor_value(Tensor::leaf(
                filled_vec(t.numel(), v, name, span)?,
                t.shape.clone(),
                rg,
            )))
        }
        // ---- inspection ---------------------------------------------------
        "shape" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(Value::list(t.shape.iter().map(|&d| Value::Int(d as i64)).collect()))
        }
        "ndim" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(Value::Int(t.shape.len() as i64))
        }
        "numel" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(Value::Int(t.numel() as i64))
        }
        "size" => {
            arg_count(name, args, 1, 2, span)?;
            let t = as_tensor(&args[0], name, span)?;
            if args.len() == 2 {
                let ax = axis_arg(name, &args[1], t.shape.len(), span)?;
                Ok(Value::Int(t.shape[ax] as i64))
            } else {
                Ok(Value::Int(t.numel() as i64))
            }
        }
        "to_list" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let d = t.data.borrow();
            let mut off = 0usize;
            Ok(to_value_nested(&d, &t.shape, &mut off))
        }
        "to_int_list" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let d = t.data.borrow();
            let mut out = Vec::with_capacity(d.len());
            for (i, &x) in d.iter().enumerate() {
                let r = x.round();
                if !x.is_finite() || (x - r).abs() > 1e-9 {
                    return Err(Signal::error(
                        format!(
                            "`{}`: value {} at flat index {} is not a whole number",
                            name,
                            format_float(x),
                            i
                        ),
                        Some(span),
                    ));
                }
                out.push(Value::Int(r as i64));
            }
            Ok(Value::list(out))
        }
        "to_string" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(Value::string(tensor_to_string(&t)))
        }
        "item" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            if t.numel() != 1 {
                return Err(Signal::error(
                    format!(
                        "`{}`: only a tensor with one element can be converted to a Float, found shape {}",
                        name,
                        fmt_shape(&t.shape)
                    ),
                    Some(span),
                ));
            }
            let v = t.data.borrow().first().copied().unwrap_or(f64::NAN);
            Ok(Value::Float(v))
        }
        "is_leaf" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(Value::Bool(t.is_leaf()))
        }
        "requires_grad" => {
            arg_count(name, args, 1, 2, span)?;
            let t = as_tensor(&args[0], name, span)?;
            if args.len() == 2 {
                let flag = need_bool(name, &args[1], span)?;
                if flag && t.grad_fn.is_some() {
                    return Err(Signal::error(
                        format!(
                            "`{}`: cannot turn on requires_grad for a tensor produced by an operation; only leaf tensors collect gradients, so call detach() first and then requires_grad(true)",
                            name
                        ),
                        Some(span),
                    ));
                }
                if !flag && t.grad_fn.is_some() {
                    return Err(Signal::error(
                        format!(
                            "`{}`: cannot turn off requires_grad on a tensor produced by an operation; use detach() to get a copy without a graph",
                            name
                        ),
                        Some(span),
                    ));
                }
                t.requires_grad.set(flag);
                Ok(args[0].clone())
            } else {
                Ok(Value::Bool(t.requires_grad.get()))
            }
        }
        "detach" | "clone" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let data = t.data.borrow().clone();
            Ok(tensor_value(Tensor::leaf(data, t.shape.clone(), false)))
        }
        "equal" => {
            arg_count(name, args, 2, 2, span)?;
            let a = as_tensor(&args[0], name, span)?;
            let b = as_tensor(&args[1], name, span)?;
            Ok(Value::Bool(tensor_eq(&a, &b)))
        }
        "allclose" => {
            arg_count(name, args, 2, 3, span)?;
            let a = as_tensor(&args[0], name, span)?;
            let b = as_tensor(&args[1], name, span)?;
            let tol = if args.len() == 3 {
                need_float(name, &args[2], span)?
            } else {
                1e-6
            };
            Ok(Value::Bool(allclose(&a, &b, tol)))
        }
        // ---- elementwise unary -------------------------------------------
        "neg" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(neg_forward(&t, name, span)?))
        }
        "abs" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(abs_forward(&t, name, span)?))
        }
        "exp" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(exp_forward(&t, name, span)?))
        }
        "log" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(log_forward(&t, name, span)?))
        }
        "sqrt" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(sqrt_forward(&t, name, span)?))
        }
        "tanh" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(tanh_forward(&t, name, span)?))
        }
        "relu" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(relu_forward(&t, name, span)?))
        }
        "sigmoid" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(sigmoid_forward(&t, name, span)?))
        }
        "gelu" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(gelu_forward(&t, name, span)?))
        }
        "clamp" => {
            arg_count(name, args, 3, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let lo = need_float(name, &args[1], span)?;
            let hi = need_float(name, &args[2], span)?;
            Ok(tensor_value(clamp_forward(&t, lo, hi, name, span)?))
        }
        "pow" => {
            arg_count(name, args, 2, 2, span)?;
            let a = as_tensor(&args[0], name, span)?;
            if let Some(b) = as_tensor_opt(&args[1]) {
                Ok(tensor_value(pow_tensor_forward(&a, &b, name, span)?))
            } else {
                let p = need_float(name, &args[1], span)?;
                Ok(tensor_value(pow_forward(&a, p, name, span)?))
            }
        }
        "square" => {
            arg_count(name, args, 1, 1, span)?;
            let a = as_tensor(&args[0], name, span)?;
            Ok(tensor_value(pow_forward(&a, 2.0, name, span)?))
        }
        // ---- elementwise binary ------------------------------------------
        "add" | "sub" | "mul" | "div" | "maximum" | "minimum" => {
            let (a, b) = two_operands(name, args, span)?;
            let t = match op {
                "add" => add(&a, &b, name, span)?,
                "sub" => sub(&a, &b, name, span)?,
                "mul" => mul(&a, &b, name, span)?,
                "div" => div(&a, &b, name, span)?,
                "maximum" => maximum_forward(&a, &b, name, span)?,
                _ => minimum_forward(&a, &b, name, span)?,
            };
            Ok(tensor_value(t))
        }
        "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
            let (a, b) = two_operands(name, args, span)?;
            let out_shape = broadcast_shape(&a.shape, &b.shape)
                .map_err(|e| Signal::error(format!("`{}`: {}", name, e), Some(span)))?;
            let n = checked_numel(&out_shape, name, span)?;
            let mut out = Vec::new();
            alloc_f64(&mut out, n, name, span)?;
            {
                let ad = a.data.borrow();
                let bd = b.data.borrow();
                broadcast_binary_into(&ad, &a.shape, &bd, &b.shape, &out_shape, &mut out, |x, y| {
                    let c = match op {
                        "eq" => x == y,
                        "ne" => x != y,
                        "lt" => x < y,
                        "le" => x <= y,
                        "gt" => x > y,
                        _ => x >= y,
                    };
                    if c {
                        1.0
                    } else {
                        0.0
                    }
                });
            }
            Ok(tensor_value(Tensor::leaf(out, out_shape, false)))
        }
        // ---- matrix and shape operations ---------------------------------
        "matmul" => {
            let (a, b) = two_operands(name, args, span)?;
            Ok(tensor_value(matmul_forward(&a, &b, name, span)?))
        }
        "transpose" => {
            arg_count(name, args, 1, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            if args.len() == 3 {
                let a = axis_arg(name, &args[1], t.shape.len(), span)?;
                let b = axis_arg(name, &args[2], t.shape.len(), span)?;
                Ok(tensor_value(swap_axes_forward(&t, a, b, name, span)?))
            } else if args.len() == 2 {
                return Err(Signal::error(
                    format!(
                        "`{}` expects 1 argument (reverse all axes) or 3 arguments (swap two axes), got 2; use `swap_axes(t, a, b)`",
                        name
                    ),
                    Some(span),
                ));
            } else {
                let (data, shape) = transpose_data(&t.data.borrow(), &t.shape);
                Ok(tensor_value(finish(Op::Transpose, vec![t.clone()], data, shape)))
            }
        }
        "swap_axes" => {
            arg_count(name, args, 3, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let a = axis_arg(name, &args[1], t.shape.len(), span)?;
            let b = axis_arg(name, &args[2], t.shape.len(), span)?;
            Ok(tensor_value(swap_axes_forward(&t, a, b, name, span)?))
        }
        "sum" | "mean" | "max" | "min" => {
            arg_count(name, args, 1, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let axis = if args.len() >= 2 {
                Some(axis_arg(name, &args[1], t.shape.len(), span)?)
            } else {
                None
            };
            let keepdim = if args.len() == 3 {
                need_bool(name, &args[2], span)?
            } else {
                false
            };
            let r = match op {
                "sum" => sum_forward(&t, axis, keepdim, name, span)?,
                "mean" => mean_forward(&t, axis, keepdim, name, span)?,
                "max" => max_forward(&t, axis, keepdim, name, span)?,
                // min(t) = -max(-t), built from differentiable operations so
                // that `min` takes part in the gradient graph like `max`.
                _ => neg_forward(&max_forward(&neg_forward(&t, name, span)?, axis, keepdim, name, span)?, name, span)?,
            };
            Ok(tensor_value(r))
        }
        "argmax" => {
            arg_count(name, args, 1, 2, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let axis = if args.len() == 2 {
                Some(axis_arg(name, &args[1], t.shape.len(), span)?)
            } else {
                None
            };
            argmax_forward(&t, axis, name, span)
        }
        "softmax" => {
            arg_count(name, args, 1, 2, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let axis = if args.len() == 2 {
                axis_arg(name, &args[1], t.shape.len(), span)?
            } else if t.shape.is_empty() {
                return Err(Signal::error(
                    format!("`{}`: a 0-d tensor has no axes", name),
                    Some(span),
                ));
            } else {
                t.shape.len() - 1
            };
            Ok(tensor_value(softmax_forward(&t, axis, name, span)?))
        }
        "cross_entropy" => {
            arg_count(name, args, 2, 2, span)?;
            let logits = as_tensor(&args[0], name, span)?;
            let targets = target_list(name, &args[1], span)?;
            Ok(tensor_value(cross_entropy_forward(&logits, targets, name, span)?))
        }
        "mse_loss" => {
            let (pred, target) = two_operands(name, args, span)?;
            Ok(tensor_value(mse_forward(&pred, &target, name, span)?))
        }
        "reshape" => {
            arg_count(name, args, 2, 2, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let new_shape = shape_with_infer(name, &args[1], t.numel(), span)?;
            Ok(tensor_value(reshape_forward(&t, new_shape, name, span)?))
        }
        "ravel" | "flatten" => {
            arg_count(name, args, 1, 1, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let n = t.numel();
            Ok(tensor_value(reshape_forward(&t, vec![n], name, span)?))
        }
        "slice" => {
            arg_count(name, args, 3, 4, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let (dim, s_v, e_v) = if args.len() == 4 {
                (axis_arg(name, &args[1], t.shape.len(), span)?, &args[2], &args[3])
            } else {
                if t.shape.is_empty() {
                    return Err(Signal::error(
                        format!("`{}`: cannot slice a 0-d tensor", name),
                        Some(span),
                    ));
                }
                (0usize, &args[1], &args[2])
            };
            let d = t.shape[dim] as i64;
            let s_raw = need_int(name, s_v, span)?;
            let e_raw = need_int(name, e_v, span)?;
            let s = if s_raw < 0 { s_raw + d } else { s_raw };
            let e = if e_raw < 0 { e_raw + d } else { e_raw };
            if s < 0 || e > d || s > e {
                return Err(Signal::error(
                    format!(
                        "`{}`: range {}..{} is out of bounds for axis {} with size {}",
                        name, s_raw, e_raw, dim, d
                    ),
                    Some(span),
                ));
            }
            Ok(tensor_value(slice_forward(&t, dim, s as usize, e as usize, name, span)?))
        }
        "get" => {
            arg_count(name, args, 2, 9, span)?;
            let t = as_tensor(&args[0], name, span)?;
            if t.shape.is_empty() {
                return Err(Signal::error(
                    format!("`{}`: cannot index a 0-d tensor", name),
                    Some(span),
                ));
            }
            if args.len() == 2 {
                match args[1].deref_ref() {
                    Value::List(_) => {
                        let idx = int_list(name, &args[1], span)?;
                        let u = check_indices(name, &idx, &t.shape, span)?;
                        Ok(tensor_value(index_at_forward(&t, &u, name, span)?))
                    }
                    Value::Int(_) => {
                        let raw = need_int(name, &args[1], span)?;
                        let d = t.shape[0] as i64;
                        let i = if raw < 0 { raw + d } else { raw };
                        if i < 0 || i >= d {
                            return Err(Signal::error(
                                format!(
                                    "`{}`: index {} is out of bounds for axis 0 with size {}",
                                    name, raw, d
                                ),
                                Some(span),
                            ));
                        }
                        Ok(tensor_value(index_row_forward(&t, i as usize, name, span)?))
                    }
                    other => Err(Signal::error(
                        format!(
                            "`{}` expects an Int or a List<Int> index, found `{}`",
                            name,
                            other.type_name()
                        ),
                        Some(span),
                    )),
                }
            } else {
                let mut idx = Vec::with_capacity(args.len() - 1);
                for a in &args[1..] {
                    idx.push(need_int(name, a, span)?);
                }
                let u = check_indices(name, &idx, &t.shape, span)?;
                Ok(tensor_value(index_at_forward(&t, &u, name, span)?))
            }
        }
        "set" => {
            arg_count(name, args, 3, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            check_mutable(name, &t, span)?;
            if t.shape.is_empty() {
                return Err(Signal::error(
                    format!("`{}`: cannot index a 0-d tensor", name),
                    Some(span),
                ));
            }
            let raw = need_int(name, &args[1], span)?;
            let d = t.shape[0] as i64;
            let i = if raw < 0 { raw + d } else { raw };
            if i < 0 || i >= d {
                return Err(Signal::error(
                    format!(
                        "`{}`: index {} is out of bounds for axis 0 with size {}",
                        name, raw, d
                    ),
                    Some(span),
                ));
            }
            let i = i as usize;
            if t.shape.len() == 1 {
                let v = need_float(name, &args[2], span)?;
                t.data.borrow_mut()[i] = v;
            } else {
                let v = as_tensor(&args[2], name, span)?;
                if v.shape != t.shape[1..] {
                    return Err(Signal::error(
                        format!(
                            "`{}`: value has shape {} but a row of this tensor has shape {}",
                            name,
                            fmt_shape(&v.shape),
                            fmt_shape(&t.shape[1..])
                        ),
                        Some(span),
                    ));
                }
                let vd = v.data.borrow().clone();
                let row: usize = t.shape[1..].iter().product();
                let start = i * row;
                t.data.borrow_mut()[start..start + row].copy_from_slice(&vd);
            }
            Ok(Value::Unit)
        }
        "set_at" => {
            arg_count(name, args, 3, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            check_mutable(name, &t, span)?;
            let idx = int_list(name, &args[1], span)?;
            let u = check_indices(name, &idx, &t.shape, span)?;
            let v = need_float(name, &args[2], span)?;
            let st = strides_of(&t.shape);
            let mut flat = 0usize;
            for (d, &i) in u.iter().enumerate() {
                flat += i * st[d];
            }
            t.data.borrow_mut()[flat] = v;
            Ok(Value::Unit)
        }
        "assign" => {
            arg_count(name, args, 2, 2, span)?;
            let dst = as_tensor(&args[0], name, span)?;
            let src = as_tensor(&args[1], name, span)?;
            if dst.grad_fn.is_some() {
                return Err(Signal::error(
                    format!(
                        "`{}`: the destination is the result of an operation; only leaf tensors can be updated in place",
                        name
                    ),
                    Some(span),
                ));
            }
            if dst.shape != src.shape {
                return Err(Signal::error(
                    format!(
                        "`{}`: destination has shape {} but source has shape {}",
                        name,
                        fmt_shape(&dst.shape),
                        fmt_shape(&src.shape)
                    ),
                    Some(span),
                ));
            }
            if Rc::ptr_eq(&dst, &src) {
                return Ok(Value::Unit);
            }
            let sd = src.data.borrow().clone();
            let mut dd = dst.data.borrow_mut();
            dd.copy_from_slice(&sd);
            Ok(Value::Unit)
        }
        "index_select" => {
            arg_count(name, args, 3, 3, span)?;
            let t = as_tensor(&args[0], name, span)?;
            let dim = axis_arg(name, &args[1], t.shape.len(), span)?;
            let idx = int_list(name, &args[2], span)?;
            let d = t.shape[dim] as i64;
            let mut u = Vec::with_capacity(idx.len());
            for (i, &k) in idx.iter().enumerate() {
                let k2 = if k < 0 { k + d } else { k };
                if k2 < 0 || k2 >= d {
                    return Err(Signal::error(
                        format!(
                            "`{}`: index {} (at position {}) is out of bounds for axis {} with size {}",
                            name, k, i, dim, d
                        ),
                        Some(span),
                    ));
                }
                u.push(k2 as usize);
            }
            Ok(tensor_value(index_select_forward(&t, dim, &u, name, span)?))
        }
        "cat" => {
            arg_count(name, args, 1, 2, span)?;
            let items = need_list(name, &args[0], span)?;
            let mut tensors = Vec::with_capacity(items.len());
            for (i, it) in items.iter().enumerate() {
                let t = as_tensor(it, name, span).map_err(|_| {
                    Signal::error(
                        format!("`{}`: element {} of the list is not a Tensor", name, i),
                        Some(span),
                    )
                })?;
                tensors.push(t);
            }
            if tensors.is_empty() {
                return Err(Signal::error(
                    format!("`{}` needs at least one tensor", name),
                    Some(span),
                ));
            }
            let axis = if args.len() == 2 {
                axis_arg(name, &args[1], tensors[0].shape.len(), span)?
            } else {
                0
            };
            Ok(tensor_value(cat_forward(&tensors, axis, name, span)?))
        }
        "stack" => {
            arg_count(name, args, 1, 1, span)?;
            let items = need_list(name, &args[0], span)?;
            let mut tensors = Vec::with_capacity(items.len());
            for (i, it) in items.iter().enumerate() {
                let t = as_tensor(it, name, span).map_err(|_| {
                    Signal::error(
                        format!("`{}`: element {} of the list is not a Tensor", name, i),
                        Some(span),
                    )
                })?;
                tensors.push(t);
            }
            Ok(tensor_value(stack_forward(&tensors, name, span)?))
        }
        // ---- autograd -----------------------------------------------------
        "grad" => {
            arg_count(name, args, 1, 2, span)?;
            let loss = as_tensor(&args[0], name, span)?;
            let g = grad::compute(&loss, name, span)?;
            let mut out = Vec::new();
            if args.len() == 2 {
                let params = need_list(name, &args[1], span)?;
                for (i, p) in params.iter().enumerate() {
                    let pt = as_tensor(p, name, span).map_err(|_| {
                        Signal::error(
                            format!("`{}`: parameter {} of the list is not a Tensor", name, i),
                            Some(span),
                        )
                    })?;
                    if !pt.requires_grad.get() {
                        return Err(Signal::error(
                            format!(
                                "`{}`: parameter {} (shape {}) does not require grad",
                                name,
                                i,
                                fmt_shape(&pt.shape)
                            ),
                            Some(span),
                        ));
                    }
                    let data = match g.get(&pt) {
                        Some(v) => v.clone(),
                        None => vec![0.0; pt.numel()],
                    };
                    out.push(tensor_value(Tensor::leaf(data, pt.shape.clone(), false)));
                }
            } else {
                for leaf in g.leaves() {
                    let data = match g.get(leaf) {
                        Some(v) => v.clone(),
                        None => vec![0.0; leaf.numel()],
                    };
                    out.push(tensor_value(Tensor::leaf(data, leaf.shape.clone(), false)));
                }
            }
            Ok(Value::list(out))
        }
        "backward" => {
            arg_count(name, args, 1, 1, span)?;
            let loss = as_tensor(&args[0], name, span)?;
            let g = grad::compute(&loss, name, span)?;
            for leaf in g.leaves() {
                if let Some(v) = g.get(leaf) {
                    grad::accumulate_leaf_grad(leaf, v);
                }
            }
            Ok(Value::Unit)
        }
        "zero_grad" => {
            arg_count(name, args, 1, 1, span)?;
            if let Some(t) = as_tensor_opt(&args[0]) {
                *t.grad.borrow_mut() = None;
                return Ok(Value::Unit);
            }
            let items = need_list(name, &args[0], span)?;
            for (i, it) in items.iter().enumerate() {
                let t = as_tensor(it, name, span).map_err(|_| {
                    Signal::error(
                        format!("`{}`: element {} of the list is not a Tensor", name, i),
                        Some(span),
                    )
                })?;
                *t.grad.borrow_mut() = None;
            }
            Ok(Value::Unit)
        }
        "no_grad" => {
            arg_count(name, args, 1, 1, span)?;
            let f = args[0].clone();
            grad::enter_no_grad();
            let res = interp.call_callable(f, Vec::new(), span);
            grad::exit_no_grad();
            res
        }
        "is_grad_enabled" => {
            arg_count(name, args, 0, 0, span)?;
            Ok(Value::Bool(grad::is_enabled()))
        }
        other => Err(Signal::error(
            format!("`std.tensor.{}` is not implemented", other),
            Some(span),
        )),
    }
}

/// Refuses in-place element writes on tensors that take part in a gradient
/// graph.
fn check_mutable(name: &str, t: &Rc<Tensor>, span: Span) -> Result<(), Signal> {
    if t.grad_fn.is_some() {
        return Err(Signal::error(
            format!(
                "`{}`: cannot modify a tensor that is the result of an operation; use tensor.assign() on a leaf tensor or build a new tensor",
                name
            ),
            Some(span),
        ));
    }
    if t.requires_grad.get() && grad::is_enabled() {
        return Err(Signal::error(
            format!(
                "`{}`: cannot modify a tensor that requires grad in place; wrap the update in std.grad.no_grad or use tensor.assign()",
                name
            ),
            Some(span),
        ));
    }
    Ok(())
}

fn swap_axes_forward(t: &Rc<Tensor>, a: usize, b: usize, name: &str, span: Span) -> Result<Rc<Tensor>, Signal> {
    let (data, shape) = swap_axes_data(&t.data.borrow(), &t.shape, a, b);
    let _ = (name, span);
    Ok(finish(Op::SwapAxes(a, b), vec![t.clone()], data, shape))
}

fn list_shape(name: &str, v: &Value, span: Span, shape: &mut Vec<usize>) -> Result<(), Signal> {
    match v.deref_ref() {
        Value::List(items) => {
            shape.push(items.len());
            if let Some(first) = items.first() {
                if matches!(first.deref_ref(), Value::List(_)) {
                    let mut inner = Vec::new();
                    list_shape(name, first, span, &mut inner)?;
                    for (i, it) in items.iter().enumerate().skip(1) {
                        let mut s2 = Vec::new();
                        list_shape(name, it, span, &mut s2)?;
                        if s2 != inner {
                            return Err(Signal::error(
                                format!(
                                    "`{}`: ragged list: element {} has shape {} but element 0 has shape {}",
                                    name,
                                    i,
                                    fmt_shape(&s2),
                                    fmt_shape(&inner)
                                ),
                                Some(span),
                            ));
                        }
                    }
                    shape.extend(inner);
                } else {
                    for (i, it) in items.iter().enumerate().skip(1) {
                        match it.deref_ref() {
                            Value::Int(_) | Value::Float(_) => {}
                            Value::List(_) => {
                                return Err(Signal::error(
                                    format!(
                                        "`{}`: ragged list: element {} is a List but element 0 is a number",
                                        name, i
                                    ),
                                    Some(span),
                                ))
                            }
                            other => {
                                return Err(Signal::error(
                                    format!(
                                        "`{}`: expected a number, found `{}` at index {}",
                                        name,
                                        other.type_name(),
                                        i
                                    ),
                                    Some(span),
                                ))
                            }
                        }
                    }
                }
            }
            Ok(())
        }
        Value::Int(_) | Value::Float(_) => Ok(()),
        other => Err(Signal::error(
            format!(
                "`{}`: expected a number or a list, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

fn list_collect(name: &str, v: &Value, span: Span, data: &mut Vec<f64>) -> Result<(), Signal> {
    match v.deref_ref() {
        Value::List(items) => {
            for (i, it) in items.iter().enumerate() {
                match it.deref_ref() {
                    Value::List(_) => list_collect(name, it, span, data)?,
                    Value::Int(n) => data.push(*n as f64),
                    Value::Float(f) => data.push(*f),
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: expected a number, found `{}` at index {}",
                                name,
                                other.type_name(),
                                i
                            ),
                            Some(span),
                        ))
                    }
                }
            }
            Ok(())
        }
        Value::Int(n) => {
            data.push(*n as f64);
            Ok(())
        }
        Value::Float(f) => {
            data.push(*f);
            Ok(())
        }
        other => Err(Signal::error(
            format!(
                "`{}`: expected a number or a list, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

// ---------------------------------------------------------------------------
// methods on Tensor values
// ---------------------------------------------------------------------------

/// Dispatches `value.method(args...)` for a `Tensor` receiver. Mutating
/// methods (`set`, `set_at`, `assign`, `zero_grad`, `requires_grad(flag)`)
/// act through the shared handle, so the receiver does not change.
pub fn method(
    interp: &mut Interpreter,
    t: &Rc<Tensor>,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<MethodOut, Signal> {
    let plain = |value: Value| MethodOut {
        value,
        updated_recv: None,
    };
    if name == "grad" && args.is_empty() {
        let g = t.grad.borrow().clone();
        return Ok(plain(match g {
            Some(v) => Value::some(tensor_value(Tensor::leaf(v, t.shape.clone(), false))),
            None => Value::none(),
        }));
    }
    let op = match name {
        "add" => "add",
        "sub" => "sub",
        "mul" => "mul",
        "div" => "div",
        "matmul" | "mm" => "matmul",
        "maximum" => "maximum",
        "minimum" => "minimum",
        "pow" => "pow",
        "square" => "square",
        "neg" => "neg",
        "abs" => "abs",
        "exp" => "exp",
        "log" => "log",
        "sqrt" => "sqrt",
        "tanh" => "tanh",
        "relu" => "relu",
        "sigmoid" => "sigmoid",
        "gelu" => "gelu",
        "clamp" | "clip" => "clamp",
        "sum" => "sum",
        "mean" => "mean",
        "max" => "max",
        "min" => "min",
        "argmax" => "argmax",
        "softmax" => "softmax",
        "cross_entropy" => "cross_entropy",
        "mse_loss" => "mse_loss",
        "t" | "transpose" => "transpose",
        "swap_axes" => "swap_axes",
        "reshape" => "reshape",
        "ravel" | "flatten" => "ravel",
        "slice" => "slice",
        "get" | "at" => "get",
        "set" => "set",
        "set_at" => "set_at",
        "assign" => "assign",
        "index_select" => "index_select",
        "backward" => "backward",
        "zero_grad" => "zero_grad",
        "detach" => "detach",
        "clone" | "copy" => "clone",
        "requires_grad" => "requires_grad",
        "is_leaf" => "is_leaf",
        "item" => "item",
        "to_list" | "tolist" => "to_list",
        "to_int_list" => "to_int_list",
        "to_string" | "str" => "to_string",
        "shape" => "shape",
        "ndim" => "ndim",
        "size" => "size",
        "numel" => "numel",
        "eq" => "eq",
        "ne" => "ne",
        "lt" => "lt",
        "le" => "le",
        "gt" => "gt",
        "ge" => "ge",
        "equal" => "equal",
        "allclose" => "allclose",
        other => {
            return Err(Signal::error(
                format!("Tensor has no method `{}`", other),
                Some(span),
            ))
        }
    };
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push(tensor_value(t.clone()));
    full.extend_from_slice(args);
    let builtin = format!("std.tensor.{}", op);
    let value = call_op(interp, &builtin, op, &full, span)?;
    Ok(plain(value))
}

// ---------------------------------------------------------------------------
// operator overloading (`+ - * /` and unary `-`)
// ---------------------------------------------------------------------------

/// Implements `+ - * /` when at least one operand is a `Tensor`; numbers on
/// the other side are promoted to 0-d tensors. Returns `Ok(None)` when neither
/// operand is a tensor.
pub fn try_binop(op: &str, lhs: &Value, rhs: &Value, span: Span) -> Result<Option<Value>, Signal> {
    let lt = as_tensor_opt(lhs);
    let rt = as_tensor_opt(rhs);
    if lt.is_none() && rt.is_none() {
        return Ok(None);
    }
    let name = match op {
        "+" => "std.tensor.add",
        "-" => "std.tensor.sub",
        "*" => "std.tensor.mul",
        "/" => "std.tensor.div",
        _ => {
            return Err(Signal::error(
                format!(
                    "operator `{}` is not defined for Tensor; use a method such as `.eq()` or a `std.tensor.*` function",
                    op
                ),
                Some(span),
            ))
        }
    };
    let a = operand(lhs, name, span)?;
    let b = operand(rhs, name, span)?;
    let t = match op {
        "+" => add(&a, &b, name, span)?,
        "-" => sub(&a, &b, name, span)?,
        "*" => mul(&a, &b, name, span)?,
        _ => div(&a, &b, name, span)?,
    };
    Ok(Some(tensor_value(t)))
}

/// Implements unary `-` on a `Tensor`; returns `Ok(None)` for other values.
pub fn try_neg(v: &Value, span: Span) -> Result<Option<Value>, Signal> {
    match as_tensor_opt(v) {
        Some(t) => Ok(Some(tensor_value(neg_forward(&t, "std.tensor.neg", span)?))),
        None => Ok(None),
    }
}
