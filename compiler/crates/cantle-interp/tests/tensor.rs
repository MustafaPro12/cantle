//! Tests for `std.tensor` and `std.grad`: dense tensors, broadcasting,
//! reverse-mode autodiff, and the runtime errors reported for bad shapes,
//! indices and arguments.
//!
//! Every case is a small Cantle program run through the same path as
//! `cantle run`: numeric expectations are checked with `assert`/`assert_eq`
//! (a wrong value is a normal runtime failure), gradient checks compare
//! `std.grad.grad` with central finite differences computed inside `no_grad`,
//! and error tests assert that the message is a clean runtime error that names
//! the operation.

use std::rc::Rc;

use cantle_interp::{Interpreter, Program, RunError};
use cantle_parser::parse;

/// Helpers shared by the gradient tests.
///
/// `numeric_grad` evaluates `f` twice per input element inside `no_grad` and
/// returns the central difference `(f(x + eps) - f(x - eps)) / (2 eps)`.
/// `check_grad` compares those numbers with `std.grad.grad`.
const PRELUDE: &str = r#"
use std.test.assert_eq
use std.tensor.*

fn numeric_grad(f: Any, x: Tensor) -> List<Float> {
    let eps = 0.000001
    let flat = x.ravel().to_list()
    let target = if x.ndim() == 0 { [1] } else { x.shape() }
    var out = List::new()
    for i in 0..<flat.len() {
        var plus = List::new()
        var minus = List::new()
        for j in 0..<flat.len() {
            plus.push(flat[j])
            minus.push(flat[j])
        }
        plus[i] = flat[i] + eps
        minus[i] = flat[i] - eps
        let fp = no_grad(|| f(from_list(plus).reshape(target))).item()
        let fm = no_grad(|| f(from_list(minus).reshape(target))).item()
        out.push((fp - fm) / (2.0 * eps))
    }
    return out
}

fn check_grad(name: String, f: Any, x: Tensor) {
    let loss = f(x)
    let g = grad(loss, [x])[0]
    let numeric = from_list(numeric_grad(f, x))
    assert(
        allclose(g.ravel(), numeric, 0.0001),
        "gradient mismatch for {name}: analytic {g.ravel()} vs numeric {numeric}"
    )
    assert_eq(g.shape(), x.shape())
}
"#;

fn describe(interp: &Interpreter, err: RunError) -> String {
    match err {
        RunError::Runtime(e) => interp.render_error(&e),
        RunError::Exit(code) => format!("exit({})", code),
    }
}

fn build(src: &str) -> Interpreter {
    let parsed = parse(src, "test.cnt");
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.message.clone())
        .collect();
    assert!(errors.is_empty(), "unexpected syntax errors: {:?}", errors);
    let program = Program::build(&parsed.tree.root, src);
    Interpreter::new(Rc::new(program), "test.cnt", Rc::from(src), Vec::new())
}

fn program(body: &str) -> String {
    format!("{}\n{}", PRELUDE, body)
}

/// Runs a test program that is expected to succeed.
fn ok(body: &str) {
    let src = program(body);
    let mut interp = build(&src);
    if let Err(e) = interp.run_main() {
        panic!("program failed unexpectedly: {}", describe(&interp, e));
    }
}

/// Runs a test program that is expected to fail and returns the rendered
/// error.
fn err(body: &str) -> String {
    let src = program(body);
    let mut interp = build(&src);
    match interp.run_main() {
        Ok(()) => panic!("expected the program to fail, but it succeeded"),
        Err(e) => describe(&interp, e),
    }
}

/// Asserts that `body` fails with a runtime error that mentions `needle`.
fn err_contains(body: &str, needle: &str) {
    let msg = err(body);
    assert!(
        msg.contains(needle),
        "expected the error to mention {:?}, got:\n{}",
        needle,
        msg
    );
}

// ---------------------------------------------------------------------------
// creation, display and conversion
// ---------------------------------------------------------------------------

#[test]
fn creation_and_display() {
    ok(r#"
fn main() {
    let z = zeros([2, 3])
    assert_eq(z.shape(), [2, 3])
    assert_eq(z.ndim(), 2)
    assert_eq(z.numel(), 6)
    assert_eq(z.sum().item(), 0.0)
    assert_eq(z.to_list(), [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]])
    assert_eq(z.to_string(), "Tensor(shape=[2, 3], data=[[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]])")

    assert_eq(ones([2, 2]).to_list(), [[1.0, 1.0], [1.0, 1.0]])
    assert_eq(full([3], 2.5).to_list(), [2.5, 2.5, 2.5])
    assert_eq(full([2, 2], -1.0).sum().item(), -4.0)

    assert_eq(arange(4).to_list(), [0.0, 1.0, 2.0, 3.0])
    assert_eq(arange(1.0, 4.0).to_list(), [1.0, 2.0, 3.0])
    assert_eq(arange(0.0, 1.0, 0.25).to_list(), [0.0, 0.25, 0.5, 0.75])
    assert_eq(arange(5.0, 0.0, -2.0).to_list(), [5.0, 3.0, 1.0])
    assert_eq(arange(3, 3).numel(), 0)

    assert_eq(from_list([[1, 2], [3, 4]]).to_list(), [[1.0, 2.0], [3.0, 4.0]])
    assert_eq(from_list([1.5, -2.5]).to_string(), "Tensor(shape=[2], data=[1.5, -2.5])")
    assert_eq(from_list([[[1.0], [2.0]]]).shape(), [1, 2, 1])
    assert_eq(from_list(7).shape(), [])
    assert_eq(from_list(7).item(), 7.0)
    assert_eq(from_list([42.0]).item(), 42.0)
    assert_eq(zeros([]).item(), 0.0)
    assert_eq(zeros([0, 3]).numel(), 0)

    let g = from_list([1.0, 2.0], true)
    assert_eq(g.to_string(), "Tensor(shape=[2], data=[1.0, 2.0], requires_grad=true)")
    assert_eq(zeros([2], true).requires_grad(), true)
    assert_eq(ones([2], true).requires_grad(), true)
    assert_eq(full([2], 3.0, true).requires_grad(), true)

    let s = from_list([1.5, -2.5])
    assert_eq(zeros_like(s).to_list(), [0.0, 0.0])
    assert_eq(ones_like(s).to_list(), [1.0, 1.0])
    assert_eq(zeros_like(s).shape(), [2])
    assert_eq(ones_like(from_list([[1.0, 2.0]])).shape(), [1, 2])

    assert_eq(
        one_hot([0, 2, 1], 3).to_list(),
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]
    )
    assert_eq(one_hot([1], 2).shape(), [1, 2])

    // long tensors are abbreviated in their printed form
    let big = arange(100)
    assert_eq(big.to_string(), "Tensor(shape=[100], data=[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, ... (100 elements)])")
    assert_eq(big.to_list().len(), 100)
    assert_eq(arange(64).to_string().contains("..."), false)
    assert_eq(arange(65).to_string().contains("... (65 elements)"), true)

    // to_int_list needs whole numbers
    assert_eq(from_list([1.0, -2.0, 3.0]).to_int_list(), [1, -2, 3])
    assert_eq(from_list([[1.0, 2.0], [3.0, 4.0]]).to_int_list(), [1, 2, 3, 4])
}
"#);
}

#[test]
fn shapes_and_conversions() {
    ok(r#"
fn main() {
    let t = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
    assert_eq(t.shape(), [2, 3])
    assert_eq(t.size(0), 2)
    assert_eq(t.size(1), 3)
    assert_eq(t.size(-1), 3)
    assert_eq(t.size(), 6)
    assert_eq(t.ravel().to_list(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
    assert_eq(t.flatten().shape(), [6])
    assert_eq(t.reshape([3, 2]).to_list(), [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]])
    assert_eq(t.reshape([-1]).shape(), [6])
    assert_eq(t.reshape([3, -1]).shape(), [3, 2])
    assert_eq(t.reshape([-1, 2]).shape(), [3, 2])
    assert_eq(t.reshape([2, 3, 1]).shape(), [2, 3, 1])
    assert_eq(t.reshape([2, 3, 1]).ravel().equal(t.ravel()), true)
    assert_eq(from_list([2.0]).reshape([]).item(), 2.0)

    assert_eq(t.transpose().to_list(), [[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]])
    assert_eq(t.t().shape(), [3, 2])
    assert_eq(t.transpose().transpose().equal(t), true)
    let b = arange(24).reshape([2, 3, 4])
    assert_eq(b.transpose().shape(), [4, 3, 2])
    assert_eq(b.transpose().transpose().equal(b), true)
    assert_eq(b.swap_axes(0, 2).shape(), [4, 3, 2])
    assert_eq(b.swap_axes(0, 2).swap_axes(0, 2).equal(b), true)
    assert_eq(b.swap_axes(0, 1).equal(b.transpose(0, 1)), true)
    assert_eq(b.swap_axes(-1, -3).equal(b.swap_axes(0, 2)), true)
    assert_eq(from_list([1.0, 2.0, 3.0]).transpose().to_list(), [1.0, 2.0, 3.0])

    // 0-d tensors have no axes but still one element
    let s = from_list(5.0)
    assert_eq(s.shape(), [])
    assert_eq(s.ndim(), 0)
    assert_eq(s.numel(), 1)
    assert_eq(s.ravel().to_list(), [5.0])
    assert_eq(s.reshape([1, 1]).shape(), [1, 1])
    assert_eq(s.sum().item(), 5.0)
}
"#);
}

// ---------------------------------------------------------------------------
// arithmetic, broadcasting and elementwise math
// ---------------------------------------------------------------------------

#[test]
fn elementwise_arithmetic_and_broadcasting() {
    ok(r#"
fn main() {
    let a = from_list([1.0, 2.0, 3.0])
    let b = from_list([10.0, 20.0, 30.0])
    assert_eq((a + b).to_list(), [11.0, 22.0, 33.0])
    assert_eq((b - a).to_list(), [9.0, 18.0, 27.0])
    assert_eq((a * b).to_list(), [10.0, 40.0, 90.0])
    assert_eq((b / a).to_list(), [10.0, 10.0, 10.0])
    assert_eq((-a).to_list(), [-1.0, -2.0, -3.0])
    assert_eq(a.neg().to_list(), [-1.0, -2.0, -3.0])

    // scalars on either side are promoted to 0-d tensors
    assert_eq((a + 1.0).to_list(), [2.0, 3.0, 4.0])
    assert_eq((1.0 + a).to_list(), [2.0, 3.0, 4.0])
    assert_eq((2.0 * a).to_list(), [2.0, 4.0, 6.0])
    assert_eq((a * 2).to_list(), [2.0, 4.0, 6.0])
    assert_eq((a - 1).to_list(), [0.0, 1.0, 2.0])
    assert_eq((1 - a).to_list(), [0.0, -1.0, -2.0])
    assert_eq((6.0 / a).to_list(), [6.0, 3.0, 2.0])
    assert_eq((a / 2).to_list(), [0.5, 1.0, 1.5])

    // row, column and 0-d broadcasting
    let m = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
    assert_eq((m + a).to_list(), [[2.0, 4.0, 6.0], [5.0, 7.0, 9.0]])
    let col = from_list([[1.0], [2.0]])
    assert_eq((m + col).to_list(), [[2.0, 3.0, 4.0], [6.0, 7.0, 8.0]])
    assert_eq((m * col).to_list(), [[1.0, 2.0, 3.0], [8.0, 10.0, 12.0]])
    assert_eq(mul(col, 2.0).shape(), [2, 1])
    assert_eq((m * from_list(2.0)).to_list(), [[2.0, 4.0, 6.0], [8.0, 10.0, 12.0]])
    let t3 = ones([2, 1, 3]) + ones([4, 1])
    assert_eq(t3.shape(), [2, 4, 3])
    assert_eq(t3.sum().item(), 48.0)
    let outer = from_list([[1.0], [2.0]]) * from_list([10.0, 20.0, 30.0])
    assert_eq(outer.to_list(), [[10.0, 20.0, 30.0], [20.0, 40.0, 60.0]])
    assert_eq(outer.shape(), [2, 3])

    // functions mirror the operators
    assert_eq(add(a, b).equal(a + b), true)
    assert_eq(sub(a, b).equal(a - b), true)
    assert_eq(mul(a, b).equal(a * b), true)
    assert_eq(div(a, b).equal(a / b), true)
    assert_eq(neg(a).equal(-a), true)
    assert_eq(m.add(col).equal(m + col), true)
    assert_eq(m.div(2.0).equal(m / 2.0), true)

    // maximum, minimum, clamp, abs, square, pow
    assert_eq(maximum(from_list([1.0, 5.0]), from_list([3.0, 2.0])).to_list(), [3.0, 5.0])
    assert_eq(minimum(from_list([1.0, 5.0]), from_list([3.0, 2.0])).to_list(), [1.0, 2.0])
    assert_eq(maximum(from_list([-1.0, 4.0]), 0.0).to_list(), [0.0, 4.0])
    assert_eq(minimum(from_list([-1.0, 4.0]), 0.0).to_list(), [-1.0, 0.0])
    assert_eq(clamp(from_list([-2.0, 0.5, 3.0]), -1.0, 1.0).to_list(), [-1.0, 0.5, 1.0])
    assert_eq(from_list([-2.0, 0.5, 3.0]).clamp(-1.0, 1.0).to_list(), [-1.0, 0.5, 1.0])
    assert_eq(from_list([-2.0, 0.5, 3.0]).clip(-1.0, 1.0).to_list(), [-1.0, 0.5, 1.0])
    assert_eq(abs(from_list([-2.0, 3.0])).to_list(), [2.0, 3.0])
    assert_eq(from_list([-2.0, 3.0]).abs().to_list(), [2.0, 3.0])
    assert_eq(square(from_list([-2.0, 3.0])).to_list(), [4.0, 9.0])
    assert_eq(pow(from_list([2.0, 3.0]), 2.0).to_list(), [4.0, 9.0])
    assert_eq(pow(from_list([2.0, 4.0]), from_list([3.0, 0.5])).to_list(), [8.0, 2.0])
    assert_eq(from_list([2.0, 3.0]).pow(3.0).to_list(), [8.0, 27.0])
    assert_eq(pow(from_list([[2.0], [3.0]]), from_list([1.0, 2.0, 3.0])).to_list(), [[2.0, 4.0, 8.0], [3.0, 9.0, 27.0]])

    // the result of an operation is always a fresh tensor
    let x = from_list([1.0, 2.0])
    let y = x + 1.0
    assert_eq(x.to_list(), [1.0, 2.0])
    assert_eq(y.to_list(), [2.0, 3.0])
}
"#);
}

#[test]
fn unary_math_values() {
    ok(r#"
fn main() {
    let x = from_list([-1.0, 0.0, 1.0])
    assert(allclose(exp(x), from_list([0.36787944117144233, 1.0, 2.718281828459045]), 1e-12), "exp")
    assert(allclose(log(exp(x)), x, 1e-12), "log(exp(x))")
    assert(allclose(sqrt(from_list([4.0, 9.0, 16.0])), from_list([2.0, 3.0, 4.0]), 1e-12), "sqrt")
    assert(allclose(tanh(x), from_list([-0.7615941559557649, 0.0, 0.7615941559557649]), 1e-12), "tanh")
    assert_eq(relu(x).to_list(), [0.0, 0.0, 1.0])
    assert(allclose(sigmoid(x), from_list([0.2689414213699951, 0.5, 0.7310585786300049]), 1e-12), "sigmoid")

    // GELU uses the tanh approximation 0.5 x (1 + tanh(sqrt(2/pi) (x + 0.044715 x^3)))
    let c = 0.7978845608028654
    let minus = 0.5 * -1.0 * (1.0 + tanh(from_list([c * (-1.0 + 0.044715 * -1.0)])).item())
    let plus = 0.5 * 1.0 * (1.0 + tanh(from_list([c * (1.0 + 0.044715)])).item())
    assert(allclose(gelu(x), from_list([minus, 0.0, plus]), 1e-12), "gelu")
    assert_eq(gelu(from_list([0.0])).item(), 0.0)
    assert_eq(gelu(from_list([10.0])).item() > 9.99, true)

    // method form matches the function form
    assert_eq(x.exp().equal(exp(x)), true)
    assert_eq(from_list([1.0, 2.0]).log().equal(log(from_list([1.0, 2.0]))), true)
    assert_eq(from_list([4.0]).sqrt().item(), 2.0)
    assert_eq(x.tanh().equal(tanh(x)), true)
    assert_eq(x.relu().equal(relu(x)), true)
    assert_eq(x.sigmoid().equal(sigmoid(x)), true)
    assert_eq(x.gelu().equal(gelu(x)), true)

    // extreme inputs follow IEEE doubles instead of trapping
    assert_eq(exp(from_list([1000.0])).item().is_infinite(), true)
    assert_eq(log(from_list([-1.0])).item().is_nan(), true)
    assert_eq(sqrt(from_list([-1.0])).item().is_nan(), true)
    assert_eq(sigmoid(from_list([-1000.0])).item(), 0.0)
    assert_eq(sigmoid(from_list([1000.0])).item(), 1.0)
    assert_eq(tanh(from_list([1000.0])).item(), 1.0)
    assert_eq(log(from_list([0.0])).item().is_infinite(), true)
    assert_eq(exp(from_list([-1000.0])).item(), 0.0)

    // broadcasting unary functions over matrices
    let m = from_list([[0.0, 1.0], [2.0, 3.0]])
    assert_eq(exp(m).shape(), [2, 2])
    assert(allclose(log(exp(m)), m, 1e-12), "exp then log")
}
"#);
}

#[test]
fn reductions_and_argmax() {
    ok(r#"
fn main() {
    let m = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
    assert_eq(m.sum().item(), 21.0)
    assert_eq(m.sum().shape(), [])
    assert_eq(m.mean().item(), 3.5)
    assert_eq(m.max().item(), 6.0)
    assert_eq(m.min().item(), 1.0)
    assert_eq(m.argmax(), 5)

    assert_eq(m.sum(0).to_list(), [5.0, 7.0, 9.0])
    assert_eq(m.sum(1).to_list(), [6.0, 15.0])
    assert_eq(m.sum(1, true).to_list(), [[6.0], [15.0]])
    assert_eq(m.sum(1, true).shape(), [2, 1])
    assert_eq(m.sum(0, true).shape(), [1, 3])
    assert_eq(m.sum(-1).to_list(), [6.0, 15.0])
    assert_eq(m.sum(-2).to_list(), [5.0, 7.0, 9.0])
    assert_eq(m.mean(0).to_list(), [2.5, 3.5, 4.5])
    assert_eq(m.mean(1, true).to_list(), [[2.0], [5.0]])
    assert_eq(m.max(1).to_list(), [3.0, 6.0])
    assert_eq(m.min(0).to_list(), [1.0, 2.0, 3.0])
    assert_eq(m.max(0, true).to_list(), [[4.0, 5.0, 6.0]])
    assert_eq(m.min(1, true).shape(), [2, 1])
    assert_eq(m.argmax(0).to_list(), [1, 1, 1])
    assert_eq(m.argmax(1).to_list(), [2, 2])
    assert_eq(m.argmax(-1).to_list(), [2, 2])

    let v = from_list([2.0, -1.0, 4.0])
    assert_eq(v.sum().item(), 5.0)
    assert(allclose(v.mean(), from_list(5.0 / 3.0), 1e-12), "mean of a vector: {v.mean()}")
    assert_eq(v.max().item(), 4.0)
    assert_eq(v.min().item(), -1.0)
    assert_eq(v.argmax(), 2)
    assert_eq(from_list([1.0, 9.0, 3.0]).argmax(), 1)
    assert_eq(v.max(0).item(), 4.0)

    let t3 = arange(24).reshape([2, 3, 4])
    assert_eq(t3.sum().item(), 276.0)
    assert_eq(t3.sum(1).shape(), [2, 4])
    assert_eq(t3.sum(2).shape(), [2, 3])
    assert_eq(t3.sum(0, true).shape(), [1, 3, 4])
    assert_eq(t3.max(2).to_list(), [[3.0, 7.0, 11.0], [15.0, 19.0, 23.0]])
    assert_eq(t3.argmax(2).shape(), [2, 3])

    // ties in max resolve to the first element, argmax to the first index
    let ties = from_list([3.0, 1.0, 3.0])
    assert_eq(ties.max().item(), 3.0)
    assert_eq(ties.argmax(), 0)

    // empty reductions: sum is zero, mean is NaN, max errors (tested below)
    assert_eq(zeros([0, 3]).sum().item(), 0.0)
    assert_eq(zeros([0, 3]).sum(0).to_list(), [0.0, 0.0, 0.0])
    assert_eq(zeros([0, 3]).mean().item().is_nan(), true)
    assert_eq(zeros([2, 0]).sum(1).to_list(), [0.0, 0.0])
}
"#);
}

#[test]
fn softmax_and_losses() {
    ok(r#"
fn main() {
    let logits = from_list([[1.0, 2.0, 3.0], [0.0, 0.0, 0.0]])
    let p = softmax(logits)
    assert_eq(p.shape(), [2, 3])
    assert(allclose(p.sum(1), from_list([1.0, 1.0]), 1e-12), "softmax rows must sum to one: {p.sum(1)}")
    let first = from_list([0.09003057317038046, 0.24472847105479764, 0.6652409557748218])
    assert(allclose(p.get(0), first, 1e-12), "softmax row 0: {p.get(0)}")
    assert(allclose(p.get(1), from_list([1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0]), 1e-12), "softmax row 1: {p.get(1)}")
    assert(allclose(softmax(from_list([1.0, 2.0, 3.0])), first, 1e-12), "softmax vector")
    assert(allclose(logits.softmax(0).sum(0), from_list([1.0, 1.0, 1.0]), 1e-12), "softmax along axis 0")

    // numerically stable: huge and tiny logits do not overflow
    assert(allclose(softmax(from_list([1000.0, 1000.0])), from_list([0.5, 0.5]), 1e-12), "stable softmax")
    assert(allclose(softmax(from_list([-1000.0, -1000.0])), from_list([0.5, 0.5]), 1e-12), "stable softmax (negative)")
    assert(allclose(softmax(from_list([1000.0, 0.0])), from_list([1.0, 0.0]), 1e-12), "saturated softmax")
    assert(softmax(from_list([1.0, 2.0, 3.0])).to_list()[2] > softmax(from_list([1.0, 2.0, 3.0])).to_list()[0], "softmax order")

    // cross entropy: mean of -log softmax(target) over rows
    let ce = cross_entropy(logits, [2, 0])
    let expected = (-log(from_list([first.get(2).item()])).item() - log(from_list([1.0 / 3.0])).item()) / 2.0
    assert(allclose(ce, from_list(expected), 1e-10), "cross entropy: {ce} vs {expected}")
    assert_eq(ce.shape(), [])
    // targets may be an Int, a List<Int> or an Int tensor
    assert(allclose(cross_entropy(from_list([1.0, 2.0, 3.0]), 0), from_list(-log(from_list([first.get(0).item()])).item()), 1e-10), "cross entropy vector")
    assert(allclose(cross_entropy(logits, from_list([2.0, 0.0])), ce, 1e-12), "cross entropy tensor targets")
    assert(allclose(logits.cross_entropy([2, 0]), ce, 1e-12), "cross entropy method")
    // confident and wrong predictions
    let confident = cross_entropy(from_list([[0.0, 100.0]]), [1])
    assert(confident.item() < 1e-6, "confident prediction should have ~0 loss: {confident}")
    let wrong = cross_entropy(from_list([[0.0, 100.0]]), [0])
    assert(allclose(wrong, from_list(100.0), 1e-6), "very wrong prediction: {wrong}")

    // mean squared error, including broadcasting between prediction and target
    assert(allclose(mse_loss(from_list([1.0, 2.0, 3.0]), from_list([1.0, 1.0, 1.0])), from_list(5.0 / 3.0), 1e-12), "mse")
    assert_eq(mse_loss(from_list([[1.0, 2.0]]), from_list([[1.0, 4.0]])).item(), 2.0)
    let bcast = mse_loss(from_list([[1.0], [2.0]]), from_list([1.0, 3.0]))
    assert(allclose(bcast, from_list(1.5), 1e-12), "broadcast mse: {bcast}")
    assert_eq(mse_loss(from_list([1.0, 2.0]), from_list([1.0, 2.0])).item(), 0.0)
    assert_eq(from_list([1.0, 2.0]).mse_loss(from_list([2.0, 4.0])).item(), 2.5)
}
"#);
}

#[test]
fn matrix_multiplication() {
    ok(r#"
fn main() {
    let a = from_list([[1.0, 2.0], [3.0, 4.0]])
    let b = from_list([[5.0, 6.0], [7.0, 8.0]])
    assert_eq(matmul(a, b).to_list(), [[19.0, 22.0], [43.0, 50.0]])
    assert_eq(a.matmul(b).to_list(), [[19.0, 22.0], [43.0, 50.0]])
    assert_eq(a.mm(b).equal(a.matmul(b)), true)
    let i2 = from_list([[1.0, 0.0], [0.0, 1.0]])
    assert_eq(a.matmul(i2).equal(a), true)
    assert_eq(a.matmul(a.transpose()).to_list(), [[5.0, 11.0], [11.0, 25.0]])

    // rectangular [2,3] @ [3,2]
    let x = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
    let y = from_list([[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]])
    assert_eq(x.matmul(y).to_list(), [[4.0, 5.0], [10.0, 11.0]])

    // vector @ matrix, matrix @ vector, vector dot vector
    let v = from_list([1.0, 1.0, 1.0])
    assert_eq(x.matmul(v).to_list(), [6.0, 15.0])
    assert_eq(v.matmul(y).to_list(), [2.0, 2.0])
    assert_eq(from_list([1.0, 2.0]).matmul(from_list([3.0, 4.0])).item(), 11.0)
    assert_eq(from_list([1.0, 2.0, 3.0]).matmul(from_list([4.0, 5.0, 6.0])).item(), 32.0)

    // batched [2,2,3] @ [2,3,2]
    let ba = ones([2, 2, 3])
    let bb = full([2, 3, 2], 2.0)
    let bc = ba.matmul(bb)
    assert_eq(bc.shape(), [2, 2, 2])
    assert_eq(bc.sum().item(), 48.0)
    // the batch is independent per slice
    let b1 = from_list([[[1.0, 2.0]], [[3.0, 4.0]]])
    let b2 = from_list([[[1.0], [1.0]], [[2.0], [2.0]]])
    assert_eq(b1.matmul(b2).to_list(), [[[3.0]], [[14.0]]])

    // broadcast batch dimension: [2,2,3] @ [3,2] and [2,3] @ [2,3,2]
    let bm = ones([2, 2, 3]).matmul(full([3, 2], 1.0))
    assert_eq(bm.shape(), [2, 2, 2])
    assert_eq(bm.sum().item(), 24.0)
    let bn = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]).matmul(from_list([[[1.0], [1.0], [1.0]], [[2.0], [2.0], [2.0]]]))
    assert_eq(bn.shape(), [2, 2, 1])
    assert_eq(bn.to_list(), [[[6.0], [15.0]], [[12.0], [30.0]]])
    // leading broadcast: [1,2,2] @ [2,2,2]
    let lead = ones([1, 2, 2]).matmul(full([2, 2, 2], 3.0))
    assert_eq(lead.shape(), [2, 2, 2])
    assert_eq(lead.sum().item(), 48.0)

    // 0-d and mismatched shapes are rejected (tested in errors_shapes)
    assert_eq(matmul(from_list([2.0, 3.0]).reshape([2, 1]), from_list([4.0, 5.0]).reshape([1, 2])).to_list(), [[8.0, 10.0], [12.0, 15.0]])
}
"#);
}

#[test]
fn shape_manipulation() {
    ok(r#"
fn main() {
    let a = from_list([[1.0, 2.0], [3.0, 4.0]])
    let b = from_list([[5.0, 6.0]])
    assert_eq(cat([a, b], 0).to_list(), [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]])
    let c = from_list([[5.0], [6.0]])
    assert_eq(cat([a, c], 1).to_list(), [[1.0, 2.0, 5.0], [3.0, 4.0, 6.0]])
    assert_eq(cat([a, a]).shape(), [4, 2])
    assert_eq(cat([a, b, b], 0).shape(), [4, 2])
    assert_eq(cat([from_list([1.0, 2.0]), from_list([3.0])]).to_list(), [1.0, 2.0, 3.0])
    assert_eq(cat([a], 0).equal(a), true)
    let t3 = cat([ones([2, 2, 2]), zeros([1, 2, 2])], 0)
    assert_eq(t3.shape(), [3, 2, 2])
    assert_eq(cat([ones([2, 2, 2]), zeros([2, 2, 2])], 2).shape(), [2, 2, 4])

    let s = stack([from_list([1.0, 2.0]), from_list([3.0, 4.0])])
    assert_eq(s.shape(), [2, 2])
    assert_eq(s.to_list(), [[1.0, 2.0], [3.0, 4.0]])
    assert_eq(stack([from_list(1.0), from_list(2.0)]).to_list(), [1.0, 2.0])
    assert_eq(stack([ones([2, 2]), ones([2, 2])]).shape(), [2, 2, 2])
    assert_eq(stack([from_list([1.0, 2.0])]).shape(), [1, 2])

    let m = arange(12).reshape([3, 4])
    assert_eq(m.slice(0, 1, 3).shape(), [2, 4])
    assert_eq(m.slice(0, 1, 3).get(0, 0).item(), 4.0)
    assert_eq(m.slice(1, 1, 3).to_list(), [[1.0, 2.0], [5.0, 6.0], [9.0, 10.0]])
    assert_eq(m.slice(1, 2, 2).shape(), [3, 0])
    assert_eq(m.slice(1, 0, 4).equal(m), true)
    assert_eq(m.slice(1, -2, -1).to_list(), [[2.0], [6.0], [10.0]])
    assert_eq(m.slice(1, -2, 4).to_list(), [[2.0, 3.0], [6.0, 7.0], [10.0, 11.0]])
    assert_eq(m.slice(0, 0, 1).shape(), [1, 4])
    let v = from_list([1.0, 2.0, 3.0, 4.0])
    assert_eq(v.slice(1, 3).to_list(), [2.0, 3.0])
    assert_eq(v.slice(0, 4).equal(v), true)
    let t3b = arange(24).reshape([2, 3, 4])
    assert_eq(t3b.slice(2, 1, 3).shape(), [2, 3, 2])
    assert_eq(t3b.slice(1, 1, 2).shape(), [2, 1, 4])
}
"#);
}

#[test]
fn indexing_and_mutation() {
    ok(r#"
fn main() {
    let m = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
    assert_eq(m.get(0), from_list([1.0, 2.0, 3.0]))
    assert_eq(m.get(1), from_list([4.0, 5.0, 6.0]))
    assert_eq(m.get(-1), from_list([4.0, 5.0, 6.0]))
    assert_eq(m.get(1, 2).item(), 6.0)
    assert_eq(m.get(-1, -3).item(), 4.0)
    assert_eq(m.get([0, 1]).item(), 2.0)
    assert_eq(m.get([1, 2]).item(), 6.0)
    assert_eq(m.at(0, 0).item(), 1.0)
    assert_eq(m.get([0, 1]).shape(), [])

    let v = from_list([10.0, 20.0, 30.0])
    assert_eq(v.get(1).item(), 20.0)
    assert_eq(v.get(-1).item(), 30.0)
    assert_eq(v.get([2]).item(), 30.0)
    assert_eq(v.at(0).item(), 10.0)

    assert_eq(v.index_select(0, [2, 0, 2]).to_list(), [30.0, 10.0, 30.0])
    assert_eq(m.index_select(0, [1]).to_list(), [[4.0, 5.0, 6.0]])
    assert_eq(m.index_select(1, [2, 0]).to_list(), [[3.0, 1.0], [6.0, 4.0]])
    assert_eq(m.index_select(1, [-1]).to_list(), [[3.0], [6.0]])
    assert_eq(m.index_select(0, []).shape(), [0, 3])
    let t3 = arange(24).reshape([2, 3, 4])
    assert_eq(t3.index_select(1, [2, 0]).shape(), [2, 2, 4])
    assert_eq(t3.index_select(1, [2, 0]).get(0).get(0).equal(t3.get(0).get(2)), true)
    assert_eq(t3.get(0, 0, 1).item(), 1.0)

    // in-place updates: set (row or element), set_at (multi-index), assign (copy)
    let w = zeros([2, 3])
    w.set(0, from_list([1.0, 2.0, 3.0]))
    w.set(1, from_list([4.0, 5.0, 6.0]))
    assert_eq(w.equal(m), true)
    w.set(-1, zeros([3]))
    assert_eq(w.get(1), from_list([0.0, 0.0, 0.0]))
    w.set(1, from_list([4.0, 5.0, 6.0]))
    let u = zeros([3])
    u.set(0, 1.5)
    u.set(-1, 2.5)
    assert_eq(u.to_list(), [1.5, 0.0, 2.5])
    w.set_at([1, 1], 9.0)
    assert_eq(w.get(1, 1).item(), 9.0)
    w.set_at([-1, -2], 7.0)
    assert_eq(w.get(1, 1).item(), 7.0)
    w.set_at([0, 2], -3.0)
    assert_eq(w.get(0, 2).item(), -3.0)
    assign(w, m)
    assert_eq(w.equal(m), true)

    // tensors are handles: an alias sees the same data
    let alias = w
    w.set_at([0, 0], -1.0)
    assert_eq(alias.get(0, 0).item(), -1.0)
    assign(w, w)
    assert_eq(w.get(0, 0).item(), -1.0)

    // 3-D tensors
    let t = zeros([2, 2, 2])
    t.set_at([1, 0, 1], 3.0)
    assert_eq(t.get([1, 0, 1]).item(), 3.0)
    assert_eq(t.get(1).shape(), [2, 2])
    assert_eq(t.get(1, 0, 1).item(), 3.0)
    assert_eq(t.sum().item(), 3.0)
    t.set(1, ones([2, 2]))
    assert_eq(t.sum().item(), 4.0)
    let f = ones([2, 2])
    f.set(0, zeros([2]))
    assert_eq(f.to_list(), [[0.0, 0.0], [1.0, 1.0]])
    assert_eq(f.sum().item(), 2.0)
}
"#);
}

#[test]
fn comparisons_and_equality() {
    ok(r#"
fn main() {
    let a = from_list([1.0, 2.0, 3.0])
    let b = from_list([2.0, 2.0, 1.0])
    assert_eq(eq(a, b).to_list(), [0.0, 1.0, 0.0])
    assert_eq(ne(a, b).to_list(), [1.0, 0.0, 1.0])
    assert_eq(lt(a, b).to_list(), [1.0, 0.0, 0.0])
    assert_eq(le(a, b).to_list(), [1.0, 1.0, 0.0])
    assert_eq(gt(a, b).to_list(), [0.0, 0.0, 1.0])
    assert_eq(ge(a, b).to_list(), [0.0, 1.0, 1.0])
    assert_eq(a.lt(b).to_list(), [1.0, 0.0, 0.0])
    assert_eq(a.gt(1.0).to_list(), [0.0, 1.0, 1.0])
    assert_eq(a.eq(2.0).to_list(), [0.0, 1.0, 0.0])
    // comparisons broadcast and their results do not take part in a graph
    let m = from_list([[1.0, 5.0], [3.0, 2.0]])
    assert_eq(m.gt(from_list([2.0, 3.0])).to_list(), [[0.0, 1.0], [1.0, 0.0]])
    let g = from_list([1.0, 2.0], true)
    assert_eq(g.gt(1.5).requires_grad(), false)
    assert_eq(g.gt(1.5).is_leaf(), true)

    // equal is structural, allclose uses a tolerance
    assert_eq(equal(a, from_list([1.0, 2.0, 3.0])), true)
    assert_eq(equal(a, from_list([1.0, 2.0])), false)
    assert_eq(equal(a, from_list([1.0, 2.0, 3.5])), false)
    assert_eq(equal(a, from_list([[1.0, 2.0, 3.0]])), false)
    assert_eq(allclose(from_list([1.0]), from_list([1.0 + 1e-9])), true)
    assert_eq(allclose(from_list([1.0]), from_list([1.1]), 0.2), true)
    assert_eq(allclose(from_list([1.0]), from_list([1.3]), 0.2), false)
    assert_eq(allclose(from_list([1.0]), from_list([1.0, 2.0])), false)

    // == and != on tensors are structural equality
    assert_eq(a == from_list([1.0, 2.0, 3.0]), true)
    assert_eq(a == from_list([3.0, 2.0, 1.0]), false)
    assert_eq(a != from_list([3.0, 2.0, 1.0]), true)
    assert_eq(a == from_list([1.0, 2.0, 3.0], true), true)
    assert_eq([a, a] == [a, from_list([1.0, 2.0, 3.0])], true)
    assert_eq(a.equal(a.clone()), true)

    // NaN is not equal to anything, not even itself
    let nan = from_list([0.0 / 0.0])
    assert_eq(equal(nan, nan), false)
    assert_eq(nan.eq(nan).item(), 0.0)
    assert_eq(nan.ne(nan).item(), 1.0)
    assert_eq(allclose(nan, nan), false)
}
"#);
}

#[test]
fn random_numbers() {
    ok(r#"
fn main() {
    // the same seed replays the same stream
    manual_seed(42)
    let a = rand([4])
    manual_seed(42)
    let b = rand([4])
    assert_eq(a.equal(b), true)
    manual_seed(43)
    let c = rand([4])
    assert_eq(a.equal(c), false)
    manual_seed(7)
    let x1 = randn([3, 3])
    manual_seed(7)
    let x2 = randn([3, 3])
    assert_eq(x1.equal(x2), true)
    assert_eq(x1.shape(), [3, 3])

    // uniform values lie in [0, 1) with a mean near 0.5
    manual_seed(11)
    let u = rand([1000])
    assert(u.min().item() >= 0.0, "rand produced a negative value")
    assert(u.max().item() < 1.0, "rand produced a value >= 1")
    assert(u.mean().item() > 0.45 && u.mean().item() < 0.55, "rand mean off: {u.mean().item()}")
    let u2 = rand([500])
    assert_eq(u2.shape(), [500])
    assert_eq(rand([2, 2]).shape(), [2, 2])
    assert_eq(rand([2], true).requires_grad(), true)
    assert_eq(rand([0]).numel(), 0)

    // normal samples have mean ~ 0 and variance ~ 1
    manual_seed(2024)
    let n = randn([20000])
    let mean = n.mean().item()
    let centered = n - n.mean()
    let variance = (centered * centered).mean().item()
    assert(mean > -0.05 && mean < 0.05, "randn mean off: {mean}")
    assert(variance > 0.9 && variance < 1.1, "randn variance off: {variance}")
    assert(n.min().item() < -2.5, "randn has no tail")
    assert(n.max().item() > 2.5, "randn has no tail")
    assert_eq(randn([2], true).requires_grad(), true)

    // randint returns whole numbers in [low, high)
    manual_seed(5)
    let ri = randint(0, 10, [500])
    assert_eq(ri.shape(), [500])
    assert(ri.min().item() >= 0.0 && ri.max().item() <= 9.0, "randint out of range: {ri.min()}..{ri.max()}")
    assert_eq(ri.to_int_list().len(), 500)
    let neg = randint(-5, 5, [200])
    assert(neg.min().item() >= -5.0 && neg.max().item() <= 4.0, "randint out of range")
    assert(neg.min().item() < 0.0, "randint(-5, 5) produced no negative value")
    assert_eq(randint(3, 4, [10]).to_list(), [3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0])

    // randperm returns a permutation of 0..n
    manual_seed(9)
    let p = randperm(8)
    assert_eq(p.len(), 8)
    var seen = zeros([8])
    var total = 0
    for i in 0..<p.len() {
        let k = p[i]
        assert(k >= 0 && k < 8, "randperm value out of range: {k}")
        seen.set_at([k], 1.0)
        total = total + k
    }
    assert_eq(seen.sum().item(), 8.0)
    assert_eq(total, 28)
    assert_eq(randperm(0).len(), 0)
    assert_eq(randperm(1), [0])
    manual_seed(9)
    assert_eq(randperm(8), p)
}
"#);
}

// ---------------------------------------------------------------------------
// autograd: graph bookkeeping, backward, grad, no_grad
// ---------------------------------------------------------------------------

#[test]
fn autograd_graph_and_backward() {
    ok(r#"
fn main() {
    // leaves, graph flags and accumulated gradients
    let w = from_list([2.0, -3.0], true)
    assert_eq(w.is_leaf(), true)
    assert_eq(w.requires_grad(), true)
    assert_eq(w.grad().is_none(), true)
    let c = w * 2.0
    assert_eq(c.is_leaf(), false)
    assert_eq(c.requires_grad(), true)
    assert_eq(c.grad().is_none(), true)
    assert_eq(from_list([1.0, 2.0]).requires_grad(), false)
    assert_eq((from_list([1.0, 2.0]) * 2.0).requires_grad(), false)
    assert_eq((from_list([1.0, 2.0], true) + from_list([1.0, 2.0])).requires_grad(), true)
    assert_eq((from_list([1.0, 2.0]) + from_list([1.0, 2.0], true)).requires_grad(), true)

    // backward accumulates into leaves and can be called repeatedly
    let p = from_list([2.0], true)
    let l1 = (p * p).sum()
    assert_eq(l1.item(), 4.0)
    l1.backward()
    assert_eq(p.grad().unwrap().to_list(), [4.0])
    l1.backward()
    assert_eq(p.grad().unwrap().to_list(), [8.0])
    let l2 = (p * 3.0).sum()
    l2.backward()
    assert_eq(p.grad().unwrap().to_list(), [11.0])
    zero_grad(p)
    assert_eq(p.grad().is_none(), true)
    let l3 = (p * 3.0).sum()
    l3.backward()
    assert_eq(p.grad().unwrap().to_list(), [3.0])
    assert_eq(std.grad.backward(l3), ())

    // grad(loss, params) returns gradients for any tensor in the graph
    let a = from_list([[1.0, 2.0], [3.0, 4.0]], true)
    let b = from_list([1.0, 1.0], true)
    let loss = ((a * a) + b).sum()
    let grads = grad(loss, [a, b])
    assert_eq(grads.len(), 2)
    assert_eq(grads[0].to_list(), [[2.0, 4.0], [6.0, 8.0]])
    assert_eq(grads[1].to_list(), [2.0, 2.0])
    assert_eq(grads[0].requires_grad(), false)
    assert_eq(a.grad().is_none(), true)

    // the one-argument form returns the gradient of every leaf in the graph
    let all = grad(loss)
    assert_eq(all.len(), 2)
    var total = 0.0
    for g in all {
        total = total + g.sum().item()
    }
    // d/da = 2a sums to 20; b is broadcast over the rows, so d/db = 2 per entry
    assert(allclose(from_list(total), from_list(24.0), 1e-12), "sum of all leaf gradients: {total}")

    // non-leaf tensors are differentiable too
    let inner = a * 2.0
    let loss2 = (inner * inner).sum()
    assert_eq(grad(loss2, [inner])[0].to_list(), [[4.0, 8.0], [12.0, 16.0]])
    assert_eq(grad(loss2, [a])[0].to_list(), [[8.0, 16.0], [24.0, 32.0]])

    // a tensor that is not in the graph gets zeros, not an error
    let unrelated = from_list([1.0, 2.0], true)
    assert_eq(grad(loss, [unrelated])[0].to_list(), [0.0, 0.0])

    // non-scalar outputs are seeded with ones (the derivative of their sum)
    let v = from_list([1.0, 2.0, 3.0], true)
    let y = v * v
    y.backward()
    assert_eq(v.grad().unwrap().to_list(), [2.0, 4.0, 6.0])
    zero_grad(v)
    assert_eq(grad(y, [v])[0].to_list(), [2.0, 4.0, 6.0])
    assert_eq(grad(v)[0].to_list(), [1.0, 1.0, 1.0])

    // detach and clone produce copies with no history
    let d = y.detach()
    assert_eq(d.requires_grad(), false)
    assert_eq(d.is_leaf(), true)
    assert_eq(d.equal(y), true)
    let k = y.clone()
    assert_eq(k.requires_grad(), false)
    assert_eq(k.is_leaf(), true)
    k.set_at([0], 100.0)
    assert_eq(y.to_list(), [1.0, 4.0, 9.0])
    assert_eq(std.grad.detach(y).requires_grad(), false)
    assert_eq(std.tensor.detach(y).equal(y), true)

    // a leaf can be frozen or promoted
    let f = from_list([1.0, 2.0], true)
    requires_grad(f, false)
    assert_eq(f.requires_grad(), false)
    assert_eq((f * 2.0).requires_grad(), false)
    let q = from_list([1.0, 2.0])
    requires_grad(q, true)
    assert_eq(q.requires_grad(), true)
    assert_eq((q * 2.0).requires_grad(), true)
    assert_eq(q.is_leaf(), true)

    // operations drop the graph when no input needs it
    let plain = from_list([1.0, 2.0])
    assert_eq((plain * plain).requires_grad(), false)
    assert_eq(plain.matmul(from_list([[1.0], [1.0]])).requires_grad(), false)
    assert_eq(plain.exp().requires_grad(), false)
    assert_eq(plain.sum().requires_grad(), false)
    assert_eq(plain.softmax().requires_grad(), false)
    assert_eq(plain.eq(1.0).requires_grad(), false)
    assert_eq(plain.to_int_list(), [1, 2])
}
"#);
}

#[test]
fn autograd_no_grad_scopes() {
    ok(r#"
fn main() {
    assert_eq(is_grad_enabled(), true)
    assert_eq(std.grad.is_grad_enabled(), true)
    let x = from_list([1.0, 2.0], true)
    let inside = no_grad(|| {
        assert_eq(is_grad_enabled(), false)
        let y = x * 3.0
        y
    })
    assert_eq(inside.requires_grad(), false)
    assert_eq(inside.is_leaf(), true)
    assert_eq(inside.to_list(), [3.0, 6.0])
    assert_eq(is_grad_enabled(), true)

    // no_grad returns whatever the closure returns
    let s = no_grad(|| (x * x).sum().item())
    assert_eq(s, 5.0)
    let nothing = no_grad(|| {
        let z = x + 1.0
        assert_eq(z.requires_grad(), false)
    })
    assert_eq(nothing, ())

    // nested scopes restore the outer state
    let nested = no_grad(|| {
        let inner = no_grad(|| x + 1.0)
        assert_eq(is_grad_enabled(), false)
        inner
    })
    assert_eq(nested.requires_grad(), false)
    assert_eq(nested.to_list(), [2.0, 3.0])
    assert_eq(is_grad_enabled(), true)

    // both module paths work and are the same scope
    assert_eq(std.grad.no_grad(|| x * 2.0).requires_grad(), false)
    assert_eq(std.tensor.no_grad(|| x * 2.0).requires_grad(), false)
    assert_eq((x * 2.0).requires_grad(), true)

    // a constant produced under no_grad still shapes the gradient of the rest
    let y = no_grad(|| x.detach() * 2.0)
    let loss = (x * y).sum()
    assert_eq(grad(loss, [x])[0].to_list(), [2.0, 4.0])

    // no_grad also skips the bookkeeping of multi-input operations
    let m = no_grad(|| x.matmul(from_list([[1.0, 1.0], [1.0, 1.0]])))
    assert_eq(m.requires_grad(), false)
    assert_eq(m.is_leaf(), true)
    assert_eq(m.to_list(), [3.0, 3.0])
    assert_eq(m.grad().is_none(), true)
}
"#);
}

#[test]
fn gradient_checks_elementwise() {
    ok(r#"
fn main() {
    let x = from_list([0.3, -1.2, 2.5], true)
    let pos = from_list([0.4, 1.7, 3.2], true)
    check_grad("neg", |t: Tensor| (-t).sum(), x)
    check_grad("abs", |t: Tensor| t.abs().sum(), x)
    check_grad("square", |t: Tensor| t.square().sum(), x)
    check_grad("exp", |t: Tensor| t.exp().sum(), x)
    check_grad("log", |t: Tensor| t.log().sum(), pos)
    check_grad("sqrt", |t: Tensor| t.sqrt().sum(), pos)
    check_grad("tanh", |t: Tensor| t.tanh().sum(), x)
    check_grad("relu", |t: Tensor| t.relu().sum(), from_list([-1.5, 0.5, 2.0], true))
    check_grad("sigmoid", |t: Tensor| t.sigmoid().sum(), x)
    check_grad("gelu", |t: Tensor| t.gelu().sum(), x)
    check_grad("clamp", |t: Tensor| t.clamp(-1.0, 1.0).sum(), from_list([-2.0, 0.3, 2.0], true))
    check_grad("pow scalar", |t: Tensor| t.pow(3.0).sum(), from_list([1.5, 0.5], true))
    check_grad("pow tensor", |t: Tensor| pow(t, from_list([2.0, 3.0])).sum(), from_list([1.5, 0.5], true))
    check_grad("pow base tensor", |t: Tensor| pow(from_list([2.0, 3.0]), t).sum(), from_list([1.5, 0.5], true))
    check_grad("add scalar", |t: Tensor| (t + 2.5).sum(), x)
    check_grad("sub scalar", |t: Tensor| (t - 2.5).sum(), x)
    check_grad("rsub scalar", |t: Tensor| (2.5 - t).sum(), x)
    check_grad("div scalar", |t: Tensor| (t / 2.0).sum(), x)
    check_grad("rdiv scalar", |t: Tensor| (2.0 / t).sum(), pos)
    check_grad("mul tensor", |t: Tensor| (t * from_list([2.0, -1.0, 0.5])).sum(), x)
    check_grad("div tensor", |t: Tensor| (t / from_list([2.0, -1.0, 0.5])).sum(), x)
    check_grad("sub broadcast", |t: Tensor| (from_list([1.0, 2.0, 3.0]) - t).sum(), x)
    check_grad("mul broadcast", |t: Tensor| (t * from_list([[1.0, 2.0, 3.0], [-1.0, 0.5, 2.0]])).sum(), from_list([[0.3, -0.2, 0.7], [1.1, 0.4, -0.9]], true))
    check_grad("maximum", |t: Tensor| maximum(t, from_list([0.0, 0.0, 0.0])).sum(), x)
    check_grad("minimum", |t: Tensor| minimum(t, 0.0).sum(), x)
    check_grad("maximum broadcast", |t: Tensor| maximum(t, from_list([0.5, -1.0, 0.5])).sum(), x)
    check_grad("mse", |t: Tensor| mse_loss(t, from_list([1.0, 2.0, 3.0])), x)
    check_grad("composite", |t: Tensor| ((t * t).exp() + t.log()).mean(), from_list([0.4, 0.8, 1.2], true))
    check_grad("scalar input", |t: Tensor| (t * t).exp().sum(), from_list(1.3, true))
    check_grad("reused subexpression", |t: Tensor| {
        let s = t.sum()
        s * s + s
    }, x)
}
"#);
}

#[test]
fn gradient_checks_matmul_and_shape_ops() {
    ok(r#"
fn main() {
    let w = from_list([[1.0, -2.0], [0.5, 3.0]], true)
    let a = from_list([[0.3, 0.7], [-0.2, 0.9]], true)
    check_grad("matmul lhs", |t: Tensor| t.matmul(w).sum(), a)
    check_grad("matmul rhs", |t: Tensor| a.matmul(t).sum(), w)
    check_grad("matmul quadratic", |t: Tensor| t.matmul(t.transpose()).sum(), a)
    check_grad("matmul with vector", |t: Tensor| t.matmul(from_list([1.0, -1.0])).sum(), a)
    check_grad("vector matmul", |t: Tensor| from_list([1.0, -1.0]).matmul(t).sum(), a)

    let b3 = from_list([[[0.1, 0.2, 0.3], [0.4, 0.5, 0.6]], [[0.7, 0.8, 0.9], [-0.1, -0.2, -0.3]]], true)
    let c3 = from_list([[[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]], [[-1.0, 0.5], [0.25, 2.0], [1.5, -0.5]]], true)
    check_grad("batched matmul lhs", |t: Tensor| t.matmul(c3).sum(), b3)
    check_grad("batched matmul rhs", |t: Tensor| b3.matmul(t).sum(), c3)
    let w3 = from_list([[1.0, -2.0], [0.5, 3.0], [2.0, 1.0]], true)
    check_grad("batched matmul broadcast", |t: Tensor| t.matmul(w3).sum(), b3)

    check_grad("transpose", |t: Tensor| (t.transpose() * from_list([[1.0, 2.0], [3.0, 4.0]])).sum(), a)
    check_grad("swap_axes", |t: Tensor| (t.swap_axes(0, 2) * arange(12).reshape([3, 2, 2])).sum(), b3)

    let big = from_list([[1.0, 2.0, 3.0, 4.0], [5.0, 6.0, 7.0, 8.0], [9.0, 10.0, 11.0, 12.0]], true)
    check_grad("reshape", |t: Tensor| (t.reshape([4, 3]) * arange(12).reshape([4, 3])).sum(), big)
    check_grad("ravel", |t: Tensor| (t.ravel() * arange(12)).sum(), big)
    check_grad("slice rows", |t: Tensor| (t.slice(0, 1, 3) * t.slice(0, 1, 3)).sum(), big)
    check_grad("slice cols", |t: Tensor| (t.slice(1, 1, 3) * arange(6).reshape([3, 2])).sum(), big)
    check_grad("slice to empty", |t: Tensor| (t.slice(1, 2, 2).sum() + t.sum()), big)
    check_grad("get row", |t: Tensor| (t.get(1) * from_list([1.0, -1.0, 2.0, 0.5])).sum(), big)
    check_grad("get element", |t: Tensor| t.get(0, 2) * t.get(0, 2), big)
    check_grad("get negative", |t: Tensor| t.get(-1, -1), big)
    check_grad("index_select rows", |t: Tensor| (t.index_select(0, [2, 0, 2]) * arange(12).reshape([3, 4])).sum(), big)
    check_grad("index_select cols", |t: Tensor| (t.index_select(1, [3, 1]) * arange(6).reshape([3, 2])).sum(), big)
    check_grad("cat axis 0", |t: Tensor| (cat([t, t], 0) * arange(24).reshape([6, 4])).sum(), big)
    check_grad("cat axis 1", |t: Tensor| (cat([t, t], 1) * arange(24).reshape([3, 8])).sum(), big)
    check_grad("cat with constant", |t: Tensor| (cat([t, ones([1, 4])], 0) * arange(16).reshape([4, 4])).sum(), big)
    check_grad("stack", |t: Tensor| (stack([t, t * 2.0]) * arange(24).reshape([2, 3, 4])).sum(), big)
    check_grad("chain of shapes", |t: Tensor| t.reshape([2, 6]).transpose().slice(1, 0, 2).reshape([4, 3]).sum(), big)
}
"#);
}

#[test]
fn gradient_checks_reductions_and_losses() {
    ok(r#"
fn main() {
    let m = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]], true)
    check_grad("sum", |t: Tensor| t.sum(), m)
    check_grad("mean", |t: Tensor| t.mean(), m)
    check_grad("sum axis 0", |t: Tensor| (t.sum(0) * from_list([1.0, -1.0, 2.0])).sum(), m)
    check_grad("sum axis 1", |t: Tensor| (t.sum(1) * from_list([2.0, -3.0])).sum(), m)
    check_grad("sum keepdim", |t: Tensor| (t.sum(1, true) * from_list([[2.0], [-3.0]])).sum(), m)
    check_grad("mean axis 0", |t: Tensor| (t.mean(0) * from_list([1.0, 2.0, 3.0])).sum(), m)
    check_grad("mean axis 1", |t: Tensor| (t.mean(1) * from_list([2.0, -3.0])).sum(), m)
    check_grad("max", |t: Tensor| t.max(), m)
    check_grad("max axis 0", |t: Tensor| (t.max(0) * from_list([1.0, 2.0, 3.0])).sum(), m)
    check_grad("max axis 1", |t: Tensor| (t.max(1) * from_list([2.0, -1.0])).sum(), m)
    check_grad("max keepdim", |t: Tensor| (t.max(1, true) * from_list([[2.0], [-1.0]])).sum(), m)
    check_grad("min axis 1", |t: Tensor| (t.min(1) * from_list([2.0, -1.0])).sum(), m)
    check_grad("min", |t: Tensor| t.min(), m)

    // max routes the gradient to the winning element only
    let g = grad(m.max(1).sum(), [m])[0]
    assert_eq(g.to_list(), [[0.0, 0.0, 1.0], [0.0, 0.0, 1.0]])
    let g2 = grad(m.max(), [m])[0]
    assert_eq(g2.to_list(), [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]])
    let g3 = grad(m.min(0).sum(), [m])[0]
    assert_eq(g3.to_list(), [[1.0, 1.0, 1.0], [0.0, 0.0, 0.0]])
    // ties send the whole gradient to the first maximum, like argmax
    let ties = from_list([[2.0, 2.0], [1.0, 0.5]], true)
    let gt = grad(ties.max(1).sum(), [ties])[0]
    assert_eq(gt.to_list(), [[1.0, 0.0], [1.0, 0.0]])

    // softmax with a weighted downstream loss
    let weights = from_list([[1.0, 2.0, 3.0], [-1.0, 0.5, 0.25]])
    check_grad("softmax rows", |t: Tensor| (softmax(t) * weights).sum(), m)
    check_grad("softmax axis 0", |t: Tensor| (softmax(t, 0) * weights).sum(), m)
    check_grad("softmax vector", |t: Tensor| (softmax(t) * from_list([1.0, 2.0, 3.0])).sum(), from_list([0.5, -1.0, 2.0], true))
    check_grad("log softmax", |t: Tensor| (log(softmax(t)) * weights).sum(), m)

    // losses
    let logits = from_list([[1.0, 0.5, -1.0], [0.2, 0.1, 0.3], [-0.4, 1.2, 0.0]], true)
    check_grad("cross_entropy", |t: Tensor| cross_entropy(t, [0, 2, 1]), logits)
    check_grad("cross_entropy single", |t: Tensor| cross_entropy(t, 1), from_list([0.5, -1.0, 2.0], true))
    check_grad("softmax then cross_entropy", |t: Tensor| cross_entropy(softmax(t), [0, 2, 1]), logits)
    let targets = from_list([[0.0, 1.0, 0.0], [1.0, 0.0, 1.0], [0.5, 0.5, 0.5]])
    check_grad("mse", |t: Tensor| mse_loss(t, targets), logits)

    // the cross entropy gradient is softmax(logits) - one_hot(target), averaged
    let probs = softmax(logits)
    let onehot = one_hot([0, 2, 1], 3)
    let expected = (probs - onehot) / 3.0
    let actual = grad(cross_entropy(logits, [0, 2, 1]), [logits])[0]
    assert(allclose(actual, expected, 1e-9), "cross entropy gradient: {actual} vs {expected}")
    // the softmax gradient of its own sum is zero
    let zero = grad(softmax(logits).sum(), [logits])[0]
    assert(allclose(zero, zeros([3, 3]), 1e-9), "softmax rows sum to a constant: {zero}")

    // a linear model: gradients w.r.t. weights and bias
    let x = from_list([[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]])
    let y = from_list([[1.0], [2.0], [3.0]])
    let w = from_list([[0.5], [-0.25]], true)
    let b = from_list([0.1], true)
    let loss = mse_loss(x.matmul(w) + b, y)
    let gs = grad(loss, [w, b])
    let gw = gs[0]
    let gb = gs[1]
    let num_w = numeric_grad(|t: Tensor| mse_loss(x.matmul(t) + b, y), w)
    let num_b = numeric_grad(|t: Tensor| mse_loss(x.matmul(w) + t, y), b)
    assert(allclose(gw.ravel(), from_list(num_w), 0.0001), "gw: {gw.ravel()} vs {num_w}")
    assert(allclose(gb.ravel(), from_list(num_b), 0.0001), "gb: {gb.ravel()} vs {num_b}")

    // a two-layer network with a non-linearity, checked end to end
    let x2 = from_list([[0.5, -0.3], [1.0, 0.8], [-0.6, 0.2], [0.1, 0.9]])
    let w1 = from_list([[0.4, -0.7, 0.2], [0.9, 0.1, -0.5]], true)
    let b1 = from_list([0.1, -0.2, 0.3], true)
    let w2 = from_list([[0.6], [-0.4], [0.8]], true)
    let b2 = from_list([0.05], true)
    let y2 = from_list([[1.0], [0.0], [0.5], [0.2]])
    let net_loss = |t: Tensor| mse_loss(tanh(x2.matmul(w1) + b1).matmul(w2) + b2, y2)
    let _ = net_loss
    let w1_f = |t: Tensor| mse_loss(tanh(x2.matmul(t) + b1).matmul(w2) + b2, y2)
    let b1_f = |t: Tensor| mse_loss(tanh(x2.matmul(w1) + t).matmul(w2) + b2, y2)
    let w2_f = |t: Tensor| mse_loss(tanh(x2.matmul(w1) + b1).matmul(t) + b2, y2)
    let b2_f = |t: Tensor| mse_loss(tanh(x2.matmul(w1) + b1).matmul(w2) + t, y2)
    check_grad("net w1", w1_f, w1)
    check_grad("net b1", b1_f, b1)
    check_grad("net w2", w2_f, w2)
    check_grad("net b2", b2_f, b2)
    let net = mse_loss(tanh(x2.matmul(w1) + b1).matmul(w2) + b2, y2)
    let net_grads = grad(net, [w1, b1, w2, b2])
    assert(allclose(net_grads[0], from_list(numeric_grad(w1_f, w1)).reshape([2, 3]), 0.0001), "net w1 gradient")
    assert(allclose(net_grads[1], from_list(numeric_grad(b1_f, b1)), 0.0001), "net b1 gradient")
    assert(allclose(net_grads[2], from_list(numeric_grad(w2_f, w2)).reshape([3, 1]), 0.0001), "net w2 gradient")
    assert(allclose(net_grads[3], from_list(numeric_grad(b2_f, b2)), 0.0001), "net b2 gradient")
}
"#);
}

#[test]
fn training_loop_updates_leaves() {
    ok(r#"
fn main() {
    // fit y = 2x + 1 with plain SGD written directly on tensors
    let xs = from_list([[0.0], [1.0], [2.0], [3.0]])
    let ys = from_list([[1.0], [3.0], [5.0], [7.0]])
    let w = from_list([[0.0]], true)
    let b = from_list([0.0], true)
    var first = 0.0
    var last = 0.0
    for step in 0..<400 {
        let pred = xs.matmul(w) + b
        let loss = mse_loss(pred, ys)
        if step == 0 {
            first = loss.item()
        }
        last = loss.item()
        zero_grad([w, b])
        loss.backward()
        let gw = w.grad().unwrap()
        let gb = b.grad().unwrap()
        assign(w, w - gw * 0.05)
        assign(b, b - gb * 0.05)
    }
    assert(allclose(from_list(first), from_list(21.0), 1e-9), "initial loss should be 21: {first}")
    assert(last < 0.001, "final loss should be tiny: {last}")
    assert(allclose(w, from_list([[2.0]]), 0.01), "learned w: {w}")
    assert(allclose(b, from_list([1.0]), 0.01), "learned b: {b}")
    assert_eq(w.is_leaf(), true)
    assert_eq(w.requires_grad(), true)

    // gradients are recomputed from the updated weights
    let loss = mse_loss(xs.matmul(w) + b, ys)
    assert(loss.item() < 0.001, "loss after training: {loss}")

    // a parameter tensor stays a leaf across manual updates
    let v = from_list([1.0, -2.0], true)
    let l = (v * v).sum()
    l.backward()
    let g = v.grad().unwrap()
    assert_eq(g.to_list(), [2.0, -4.0])
    assign(v, v - g * 0.1)
    assert(allclose(v, from_list([0.8, -1.6]), 1e-12), "updated v: {v}")
    zero_grad(v)
    assert_eq(v.grad().is_none(), true)
    let l2 = (v * v).sum()
    l2.backward()
    assert(allclose(v.grad().unwrap(), from_list([1.6, -3.2]), 1e-12), "second gradient: {v.grad().unwrap()}")
    assert_eq(l2.item() < l.item(), true)
}
"#);
}

#[test]
fn grad_module_is_usable_on_its_own() {
    let src = r#"
use std.grad.*
use std.tensor.from_list
use std.test.assert_eq

fn main() {
    assert_eq(is_grad_enabled(), true)
    let w = from_list([1.0, 2.0, 3.0], true)
    let loss = (w * w).sum()
    let g = grad(loss, [w])
    assert_eq(g[0].to_list(), [2.0, 4.0, 6.0])
    backward(loss)
    assert_eq(w.grad().unwrap().to_list(), [2.0, 4.0, 6.0])
    zero_grad(w)
    assert_eq(w.grad().is_none(), true)
    assert_eq(detach(w).requires_grad(), false)
    let z = no_grad(|| w * 2.0)
    assert_eq(z.requires_grad(), false)
    assert_eq(is_grad_enabled(), true)
    // std.grad and std.tensor expose the same functions
    assert_eq(std.grad.grad(loss, [w])[0].to_list(), [2.0, 4.0, 6.0])
    assert_eq(std.tensor.grad(loss, [w])[0].to_list(), [2.0, 4.0, 6.0])
    assert_eq(std.grad.zero_grad(w), ())
    assert_eq(std.grad.detach(w).is_leaf(), true)
}
"#;
    let mut interp = build(src);
    if let Err(e) = interp.run_main() {
        panic!("program failed unexpectedly: {}", describe(&interp, e));
    }
}

// ---------------------------------------------------------------------------
// errors: every misuse is a runtime error that names the operation
// ---------------------------------------------------------------------------

#[test]
fn errors_shapes_and_broadcast() {
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]) + from_list([1.0, 2.0, 3.0])
}
"#,
        "`std.tensor.add`: cannot broadcast shapes [2] and [3]",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0], [3.0, 4.0]]) + from_list([[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]])
}
"#,
        "`std.tensor.add`: cannot broadcast shapes [2, 2] and [3, 2]",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).mul(from_list([1.0, 2.0, 3.0]))
}
"#,
        "`std.tensor.mul`: cannot broadcast shapes [1, 2] and [3]",
    );
    err_contains(
        r#"
fn main() {
    let _ = matmul(from_list([[1.0, 2.0]]), from_list([[1.0, 2.0]]))
}
"#,
        "`std.tensor.matmul`: cannot multiply shapes [1, 2] and [1, 2]: inner dimensions 2 and 1 do not match",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).matmul(from_list([1.0, 2.0, 3.0]))
}
"#,
        "inner dimensions 2 and 3 do not match",
    );
    err_contains(
        r#"
fn main() {
    let _ = matmul(from_list(1.0), from_list(1.0))
}
"#,
        "`std.tensor.matmul`: matmul needs tensors with at least one dimension, found shapes [] and []",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).reshape([3, 1])
}
"#,
        "`std.tensor.reshape`: cannot reshape 2 element(s) into shape [3, 1] (3 element(s))",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).reshape([-1, -1])
}
"#,
        "shape [-1, -1] has more than one -1 dimension",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).reshape([-1, 3])
}
"#,
        "cannot infer the -1 dimension of shape [-1, 3] from 2 element(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).reshape([2, -3])
}
"#,
        "shape dimension 1 is -3, but dimensions must be non-negative",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).reshape("a")
}
"#,
        "`std.tensor.reshape` expects a shape (an Int or a List<Int>), found `String`",
    );
    err_contains(
        r#"
fn main() {
    let _ = zeros([-1])
}
"#,
        "`std.tensor.zeros`: shape dimension 0 is -1, but dimensions must be non-negative",
    );
    err_contains(
        r#"
fn main() {
    let _ = zeros([100000000000, 100000000000])
}
"#,
        "`std.tensor.zeros`: shape [100000000000, 100000000000] is too large",
    );
    err_contains(
        r#"
fn main() {
    let _ = zeros("a")
}
"#,
        "`std.tensor.zeros` expects a shape (an Int or a List<Int>), found `String`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0], [3.0]])
}
"#,
        "ragged list: element 1 has shape [1] but element 0 has shape [2]",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, "a"])
}
"#,
        "`std.tensor.from_list`: expected a number, found `String` at index 1",
    );
    err_contains(
        r#"
fn main() {
    let _ = cat([from_list([[1.0, 2.0]]), from_list([[1.0, 2.0, 3.0]])], 0)
}
"#,
        "`std.tensor.cat`: tensor 1 has shape [1, 3] but tensor 0 has shape [1, 2]; shapes must match except on axis 0",
    );
    err_contains(
        r#"
fn main() {
    let _ = cat([from_list([[1.0, 2.0]]), from_list([1.0, 2.0])], 0)
}
"#,
        "all tensors must have the same number of dimensions",
    );
    err_contains(
        r#"
fn main() {
    let _ = cat([from_list(1.0), from_list(2.0)], 0)
}
"#,
        "`std.tensor.cat`: a 0-d tensor has no axes",
    );
    err_contains(
        r#"
fn main() {
    let _ = cat([], 0)
}
"#,
        "`std.tensor.cat` needs at least one tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = stack([])
}
"#,
        "`std.tensor.stack` needs at least one tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = stack([from_list([1.0]), from_list([1.0, 2.0])])
}
"#,
        "`std.tensor.stack`: tensor 1 has shape [2] but tensor 0 has shape [1] (all tensors must have the same shape)",
    );
    err_contains(
        r#"
fn main() {
    let _ = cat([from_list([1.0]), 2.0], 0)
}
"#,
        "`std.tensor.cat`: element 1 of the list is not a Tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = stack([from_list([1.0]), "b"])
}
"#,
        "`std.tensor.stack`: element 1 of the list is not a Tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = mse_loss(from_list([1.0, 2.0]), from_list([1.0, 2.0, 3.0]))
}
"#,
        "`std.tensor.mse_loss`: cannot broadcast shapes [2] and [3]",
    );
    err_contains(
        r#"
fn main() {
    let _ = cross_entropy(ones([2, 2, 2]), [0])
}
"#,
        "`std.tensor.cross_entropy` expects logits of shape [n, classes] or [classes], found [2, 2, 2]",
    );
    err_contains(
        r#"
fn main() {
    let _ = cross_entropy(from_list([[1.0, 2.0]]), [2])
}
"#,
        "`std.tensor.cross_entropy`: target 2 is out of range for 2 classes (valid: 0..2)",
    );
    err_contains(
        r#"
fn main() {
    let _ = cross_entropy(from_list([[1.0, 2.0]]), [0, 1])
}
"#,
        "`std.tensor.cross_entropy`: got 2 target(s) for 1 row(s) of logits",
    );
    err_contains(
        r#"
fn main() {
    let _ = cross_entropy(from_list([[1.0, 2.0]]), [1.5])
}
"#,
        "`std.tensor.cross_entropy`: element 0 must be an Int, found `Float`",
    );
}

#[test]
fn errors_axes_and_slices() {
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).sum(2)
}
"#,
        "`std.tensor.sum`: axis 2 is out of range for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).mean(1)
}
"#,
        "`std.tensor.mean`: axis 1 is out of range for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).max(1)
}
"#,
        "`std.tensor.max`: axis 1 is out of range for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).min(-2)
}
"#,
        "`std.tensor.min`: axis -2 is out of range for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = zeros([2, 2]).slice(2, 0, 1)
}
"#,
        "`std.tensor.slice`: axis 2 is out of range for a tensor with 2 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).slice(0, 5)
}
"#,
        "`std.tensor.slice`: range 0..5 is out of bounds for axis 0 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).slice(0, 2, 1)
}
"#,
        "`std.tensor.slice`: range 2..1 is out of bounds for axis 0 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list(1.0).slice(0, 1)
}
"#,
        "`std.tensor.slice`: cannot slice a 0-d tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).softmax(2)
}
"#,
        "`std.tensor.softmax`: axis 2 is out of range for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = softmax(from_list(1.0))
}
"#,
        "`std.tensor.softmax`: a 0-d tensor has no axes",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).sum(true)
}
"#,
        "`std.tensor.sum` expects an Int argument, found `Bool`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0], [2.0]]).sum(1, "yes")
}
"#,
        "`std.tensor.sum` expects a Bool argument, found `String`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).transpose(0)
}
"#,
        "`std.tensor.transpose` expects 1 argument (reverse all axes) or 3 arguments (swap two axes), got 2; use `swap_axes(t, a, b)`",
    );
    err_contains(
        r#"
fn main() {
    let _ = zeros([0]).argmax()
}
"#,
        "`std.tensor.argmax`: cannot take argmax of an empty tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]).argmax(0, 1)
}
"#,
        "`std.tensor.argmax` expects 1 to 2 argument(s), got 3",
    );
}

#[test]
fn errors_indexing_and_mutation() {
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).get(5)
}
"#,
        "`std.tensor.get`: index 5 is out of bounds for axis 0 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).get(0, 5)
}
"#,
        "`std.tensor.get`: index 5 is out of bounds for axis 1 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).get(-3)
}
"#,
        "`std.tensor.get`: index -3 is out of bounds for axis 0 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).get(1.5)
}
"#,
        "`std.tensor.get` expects an Int or a List<Int> index, found `Float`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).get([0, 1])
}
"#,
        "`std.tensor.get`: got 2 index(es) for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).get(0, 1, 2)
}
"#,
        "`std.tensor.get`: got 3 index(es) for a tensor with 2 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list(1.0).get(0)
}
"#,
        "`std.tensor.get`: cannot index a 0-d tensor",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).get([0, 5])
}
"#,
        "`std.tensor.get`: index 5 is out of bounds for axis 1 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).set(5, from_list([1.0, 2.0]))
}
"#,
        "`std.tensor.set`: index 5 is out of bounds for axis 0 with size 1",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).set(0, from_list([1.0]))
}
"#,
        "`std.tensor.set`: value has shape [1] but a row of this tensor has shape [2]",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0, 2.0]]).set(0, 3.0)
}
"#,
        "`std.tensor.set` expects a Tensor argument, found `Float`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).set_at([0, 1], 1.0)
}
"#,
        "`std.tensor.set_at`: got 2 index(es) for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).set_at([5], 1.0)
}
"#,
        "`std.tensor.set_at`: index 5 is out of bounds for axis 0 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).index_select(0, [5])
}
"#,
        "`std.tensor.index_select`: index 5 (at position 0) is out of bounds for axis 0 with size 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).index_select(1, [0])
}
"#,
        "`std.tensor.index_select`: axis 1 is out of range for a tensor with 1 dimension(s)",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0, 2.0]).index_select(0, [0.5])
}
"#,
        "must be an Int",
    );
    err_contains(
        r#"
fn main() {
    let _ = assign(zeros([2]), zeros([3]))
}
"#,
        "`std.tensor.assign`: destination has shape [2] but source has shape [3]",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let y = x * 2.0
    y.assign(x)
}
"#,
        "`std.tensor.assign`: the destination is the result of an operation; only leaf tensors can be updated in place",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let y = x * 2.0
    y.set(0, 1.0)
}
"#,
        "`std.tensor.set`: cannot modify a tensor that is the result of an operation; use tensor.assign() on a leaf tensor or build a new tensor",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let y = x * 2.0
    y.set_at([0], 1.0)
}
"#,
        "`std.tensor.set_at`: cannot modify a tensor that is the result of an operation; use tensor.assign() on a leaf tensor or build a new tensor",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0, 2.0], true)
    let y = x * 2.0
    requires_grad(y, false)
}
"#,
        "`std.tensor.requires_grad`: cannot turn off requires_grad on a tensor produced by an operation; use detach() to get a copy without a graph",
    );
}

#[test]
fn errors_autograd() {
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0, 2.0])
    let _ = grad(x.sum(), [x])
}
"#,
        "`std.tensor.grad`: this tensor does not require grad (create it with requires_grad: true, or compute the loss from tensors that do)",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0, 2.0])
    let _ = grad(x.sum())
}
"#,
        "`std.tensor.grad`: this tensor does not require grad",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0, 2.0])
    x.sum().backward()
}
"#,
        "`std.tensor.backward`: this tensor does not require grad",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0, 2.0])
    let _ = no_grad(|| x * 2.0).backward()
}
"#,
        "this tensor does not require grad",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let _ = grad(x.sum(), [x, 3.0])
}
"#,
        "`std.tensor.grad`: parameter 1 of the list is not a Tensor",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let _ = grad(x.sum(), [x, from_list([2.0])])
}
"#,
        "`std.tensor.grad`: parameter 1 (shape [1]) does not require grad",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let _ = grad(x.sum(), 3.0)
}
"#,
        "`std.tensor.grad` expects a List argument, found `Float`",
    );
    err_contains(
        r#"
fn main() {
    let _ = grad(3.0)
}
"#,
        "`std.tensor.grad` expects a Tensor argument, found `Float`",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let _ = grad(x.sum(), [x, "w"])
}
"#,
        "`std.tensor.grad`: parameter 1 of the list is not a Tensor",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    no_grad(3.0)
}
"#,
        "value of type `Float` is not callable",
    );
    err_contains(
        r#"
fn main() {
    let x = from_list([1.0], true)
    let _ = zero_grad([x, 1.0])
}
"#,
        "`std.tensor.zero_grad`: element 1 of the list is not a Tensor",
    );
}

#[test]
fn errors_arguments_and_domains() {
    err_contains(
        r#"
fn main() {
    let _ = ones([2]).item()
}
"#,
        "`std.tensor.item`: only a tensor with one element can be converted to a Float, found shape [2]",
    );
    err_contains(
        r#"
fn main() {
    let _ = to_int_list(from_list([1.5]))
}
"#,
        "`std.tensor.to_int_list`: value 1.5 at flat index 0 is not a whole number",
    );
    err_contains(
        r#"
fn main() {
    let _ = one_hot([3], 2)
}
"#,
        "`std.tensor.one_hot`: index 3 (at position 0) is out of range for 2 classes",
    );
    err_contains(
        r#"
fn main() {
    let _ = one_hot([0], 0)
}
"#,
        "`std.tensor.one_hot`: classes must be positive, got 0",
    );
    err_contains(
        r#"
fn main() {
    let _ = randint(5, 5, [2])
}
"#,
        "`std.tensor.randint`: high (5) must be greater than low (5)",
    );
    err_contains(
        r#"
fn main() {
    let _ = arange(0.0, 1.0, 0.0)
}
"#,
        "`std.tensor.arange`: step must not be zero",
    );
    err_contains(
        r#"
fn main() {
    let _ = randperm(-1)
}
"#,
        "`std.tensor.randperm`: n must be non-negative, got -1",
    );
    err_contains(
        r#"
fn main() {
    let _ = clamp(from_list([1.0]), 2.0, 1.0)
}
"#,
        "`std.tensor.clamp`: minimum 2.0 is greater than maximum 1.0",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]).add("a")
}
"#,
        "`std.tensor.add` expects a Tensor or a number, found `String`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]).clamp(1.0, 2.0, 3.0)
}
"#,
        "`std.tensor.clamp` expects 3 argument(s), got 4",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([[1.0], [2.0]]).sum(1, true, 3)
}
"#,
        "`std.tensor.sum` expects 1 to 3 argument(s), got 4",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]).backward(1.0)
}
"#,
        "`std.tensor.backward` expects 1 argument(s), got 2",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]).frobnicate()
}
"#,
        "Tensor has no method `frobnicate`",
    );
    err_contains(
        r#"
fn main() {
    let _ = std.tensor.foo(1.0)
}
"#,
        "unknown standard library function `std.tensor.foo`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]) < from_list([2.0])
}
"#,
        "cannot compare values of type `Tensor` and `Tensor` with `<`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0]) && true
}
"#,
        "`&&`",
    );
    err_contains(
        r#"
fn main() {
    let _ = from_list([1.0])[0]
}
"#,
        "",
    );
}
