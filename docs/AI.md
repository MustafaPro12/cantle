# AI in Cantle: tensors, automatic differentiation and neural networks

Cantle ships its AI building blocks in three layers:

1. **`std.tensor` and `std.grad`** — native builtins of the interpreter. `std.tensor` provides dense `f64` tensors with broadcasting, matrix multiplication, reductions, softmax, losses and indexing. `std.grad` records every operation on tensors that require a gradient and computes reverse-mode derivatives of any expression. The type checker follows the shapes of `std.tensor` values at compile time and reports a mismatch as `E0501` (see [Compile-time shape checking](#compile-time-shape-checking-e0501)).
2. **Packages `tensor` and `ml`** — written in Cantle on top of those builtins: layers (`Linear`, `ReLU`, `Tanh`, `GELU`, `Flatten`, `Sequential`), optimizers (`SGD`, `Adam`), a `Dataset` / `fit_classifier` training loop, and character-level language models. See [packages/tensor/README.md](../packages/tensor/README.md) and [packages/ml/README.md](../packages/ml/README.md).
3. **Examples in `examples/ai/`** — a dependency-free linear regression, XOR, an MLP classifier on a three-class spiral, a character language model and a benchmark.

Everything is single-threaded, CPU-only, `f64` and written in plain Rust (no external crates, no `unsafe`). GPU kernels are **not** implemented yet; the type checker already enforces `with grad` (`E0503`) and checks tensor shapes at compile time (`E0501`), while `grad` itself is still a run-time graph. For the Python ecosystem there is a fourth door: **`std.py`**, the Python bridge, runs Python code — including NumPy — in one persistent `python3` session and converts values and tensors in both directions (see [Python libraries: `std.py`](#python-libraries-stdpy)). See [Limits and future work](#limits-and-future-work).

## Quick start

### Without any package: `std.tensor` and `std.grad` directly

```cantle
use std.tensor.*
use std.io.println

fn main() {
    // Six points from y = 2x + 1 with a little noise.
    let xs = from_list([[0.0], [1.0], [2.0], [3.0], [4.0], [5.0]])
    let ys = from_list([[1.1], [2.9], [5.1], [6.8], [9.2], [11.0]])

    let w = zeros([1, 1], true)     // true = requires_grad
    let b = zeros([1], true)
    let lr = 0.03
    for epoch in 0..<401 {
        let loss = mse_loss(xs.matmul(w) + b, ys)
        loss.backward()             // accumulates into w.grad() and b.grad()
        w.assign(w - w.grad().unwrap() * lr)
        b.assign(b - b.grad().unwrap() * lr)
        w.zero_grad()
        b.zero_grad()
    }
    println("w = {w.item()}, b = {b.item()}")          // w = 2.0029..., b = 1.0092...
    println("mse = {mse_loss(xs.matmul(w) + b, ys).item()}")
}
```

`+ - * /` and unary `-` work on tensors (numbers are promoted to 0-d tensors), and the operations are also methods on a tensor: `t.exp()`, `t.sum()`, `t.softmax()`, `t.matmul(other)`. The constructors (`zeros`, `from_list`, ...) stay functions.

### With the `tensor` package: a neural network in 20 lines

`Cantle.toml`:

```toml
[package]
name = "xor"
version = "1.0.0"
entry = "src/main.cnt"

[dependencies]
tensor = { path = "../../../packages/tensor" }
```

```cantle
use tensor.*
use std.io.println

fn main() {
    let inputs = from_list([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]])
    let targets = [0, 1, 1, 0]
    manual_seed(1)
    var model = Sequential::new()
    model.add(Linear::new(2, 8))
    model.add(Tanh::new())
    model.add(Linear::new(8, 2))
    let opt = Adam::new(model.parameters(), 0.05)
    for epoch in 1..<201 {
        let logits = model.forward(inputs)
        let loss = cross_entropy(logits, targets)
        opt.zero_grad()
        loss.backward()
        opt.step()
    }
    println("accuracy: {accuracy(model.forward(inputs), targets)}")   // accuracy: 1.0
}
```

## Tensors

A tensor is a shape (a list of non-negative dimensions, possibly empty for a scalar) plus a flat row-major buffer of `f64`. Values behave like handles: `let b = a` shares the same tensor, operations allocate new tensors, and `tensor.assign(dst, src)` copies data into an existing leaf in place.

```
let t = from_list([[1.0, 2.0], [3.0, 4.0]])
println("{t}")               // Tensor(shape=[2, 2], data=[[1.0, 2.0], [3.0, 4.0]])
println("{t.shape()}")       // [2, 2]
println("{t.numel()}")       // 4
println("{t.sum().item()}")  // 10.0
```

Tensors with more than 64 elements print their first values followed by `... (N elements)`. A tensor with `requires_grad` set shows `requires_grad=true` in its printed form.

### Creation and random numbers

| Function | Result |
| --- | --- |
| `zeros(shape[, rg])`, `ones(shape[, rg])` | Filled tensor; `rg` (Bool, default false) sets `requires_grad`. |
| `full(shape, value[, rg])` | Every element is `value`. |
| `arange(end)`, `arange(start, end)`, `arange(start, end, step)` | 1-D tensor of evenly spaced values; the count is `ceil((end - start) / step)`. |
| `rand(shape[, rg])` | Uniform values in [0, 1). |
| `randn(shape[, rg])` | Standard normal values. |
| `randint(low, high, shape)` | Integer values in [low, high), stored as `f64`. |
| `randperm(n)` | A `List<Int>`: a random permutation of `0..<n`. |
| `manual_seed(seed)` | Seeds the tensor RNG used by `rand`, `randn`, `randint`, `randperm` (and the `tensor` package's layers). |
| `from_list(nested_list[, rg])` | Builds a tensor from nested `List<Float>` / `List<Int>`; ragged lists fail. |
| `one_hot(indices, classes)` | [n, classes] tensor from a `List<Int>` of class indices. |
| `zeros_like(t[, rg])`, `ones_like(t[, rg])` | Same shape as `t`. |

### Shape, inspection and conversion

| Function | Result |
| --- | --- |
| `shape(t)` | `List<Int>` of dimensions. |
| `ndim(t)`, `numel(t)`, `size(t)`, `size(t, axis)` | Number of dimensions, total elements, total elements, length of one axis. |
| `to_list(t)` | Nested `List` of `Float` mirroring the shape; a 0-d tensor gives its single value as a `Float`. |
| `to_int_list(t)` | Flat `List<Int>`; fails on a value that is not a whole number. |
| `to_string(t)` | The printed form, e.g. `Tensor(shape=[2], data=[1.0, 2.0])`. |
| `item(t)` | The `Float` of a one-element tensor (any shape with one element); fails otherwise. |
| `equal(a, b)` | True when shapes and elements are exactly equal. |
| `allclose(a, b[, tol])` | True when shapes match and every element differs by at most `tol` (default `1e-6`). |

### Elementwise operations and broadcasting

`add`, `sub`, `mul`, `div`, `maximum`, `minimum` (or the operators `+ - * /`) and the unary `neg`, `abs`, `exp`, `log`, `sqrt`, `tanh`, `relu`, `sigmoid`, `gelu`, `clamp(t, lo, hi)`, `pow(t, p)` (a number or a tensor), `square(t)`. `log` and `sqrt` of a negative number produce `NaN` rather than an error.

Binary operations broadcast with the usual NumPy rules: shapes are aligned on the right, and a dimension of size 1 stretches to the other operand's size.

```
let x = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])   // [2, 3]
let bias = from_list([10.0, 20.0, 30.0])                 // [3] -> [1, 3]
let y = x + bias                                         // [[11, 22, 33], [14, 25, 36]]
let z = x * 2.0                                          // a number is a 0-d tensor
```

### Comparisons

`eq`, `ne`, `lt`, `le`, `gt`, `ge` broadcast like the arithmetic operations and return a **detached** tensor of `0.0` / `1.0`. `==` is not defined for tensors; use `equal` / `allclose` for a Bool or `eq` for a mask.

### Matrix multiplication and shape operations

| Function | Result |
| --- | --- |
| `matmul(a, b)` | Matrix product with NumPy semantics: 1-D operands are promoted to a row / column, batch dimensions broadcast, `[k] @ [k]` gives a scalar, `[m, k] @ [k]` gives `[m]`. Mismatched inner dimensions fail with both shapes in the message. |
| `transpose(t)` | Reverse all axes (`t.t()`). |
| `transpose(t, a, b)`, `swap_axes(t, a, b)` | Exchange two axes. |
| `reshape(t, shape)` | Same data with a new shape; one entry may be `-1` to infer its size. |
| `ravel(t)`, `flatten(t)` | 1-D view of all elements (a new tensor with one row). |
| `cat(list[, axis])`, `stack(list)` | Concatenate along an axis (default 0), or stack along a new leading axis. |
| `slice(t, start, end)`, `slice(t, axis, start, end)` | Rows `start..<end` of axis 0, or of any axis; negative indices count from the end. |
| `index_select(t, dim, indices)` | Gather entries along one axis; negative indices allowed. |

### Reductions, softmax and losses

| Function | Result |
| --- | --- |
| `sum(t[, axis[, keepdim]])`, `mean`, `max`, `min` | Without an axis: a 0-d scalar. With an axis: that axis is removed (or kept with size 1 when `keepdim` is true). The empty reduction gives `0.0` for `sum` and `NaN` for `mean` / `max` / `min`. `max` / `min` return the value, not the index, and resolve ties to the first element. |
| `argmax(t)` | Flat index (`Int`) of the largest element. |
| `argmax(t, axis)` | `List<Int>` of indices along `axis`, shape without that axis. Fails on an empty axis. |
| `softmax(t[, axis])` | Softmax along `axis` (default: the last axis), computed with the max subtracted for stability. |
| `cross_entropy(logits, targets)` | Mean negative log-likelihood. `logits` is [n, classes] or [classes]; `targets` is a `List<Int>`, a single `Int` or an integer tensor. |
| `mse_loss(a, b)` | Mean of `(a - b)^2`, with broadcasting. |

### Indexing and in-place updates

| Function | Result |
| --- | --- |
| `get(t, i)` | Row `i` of axis 0: for a 1-D tensor a 0-d tensor with that element, otherwise shape `t.shape[1..]`. Negative indices count from the end. |
| `get(t, [i, j, ...])`, `get(t, i, j, ...)` | One element (a 0-d tensor) at a full index. |
| `set(t, i, value)` | Writes row `i` in place (`value` is a Float for 1-D tensors, a tensor of shape `t.shape[1..]` otherwise). |
| `set_at(t, [i, j], value)` | Writes one element in place. |
| `assign(dst, src)` | Copies `src`'s data into the leaf `dst` (same shape); clears `dst`'s gradient. This is how optimizers update parameters. |
| `clone(t)` / `detach(t)` | A new leaf with copied data and `requires_grad = false`. |

`set` and `set_at` refuse to modify a tensor that is the result of an operation, or a tensor with `requires_grad` while gradients are enabled. Use `assign` (for leaf parameters) or wrap the update in `no_grad`.

## Automatic differentiation (`std.grad`)

Gradients are computed by reverse-mode autodiff over a graph that is built at run time. When an operation reads a tensor with `requires_grad` set, the result records the operation and its inputs. Only **leaf** tensors — tensors created directly by `zeros(..., true)`, `randn(..., true)`, `from_list(..., true)` or `requires_grad(t, true)` — keep a `.grad()` slot.

```cantle
let x = from_list([2.0, 3.0], true)       // leaf, requires_grad
let y = (x * x).sum()                     // y = x1^2 + x2^2, non-leaf
y.backward()
println("{x.grad().unwrap()}")            // Tensor(shape=[2], data=[4.0, 6.0])
println("{y.grad().is_none()}")           // true: y is not a leaf
```

| Function | Result |
| --- | --- |
| `backward(loss)` | Walks the graph from `loss` and **accumulates** each leaf's gradient into its `.grad()` (adds to the existing value; call `zero_grad` to clear). |
| `grad(loss)` | `List<Tensor>` of detached gradients for every leaf that took part in `loss`, in creation order. Does not touch `.grad()`. |
| `grad(loss, params)` | The same for the given parameter list, in the same order; a parameter that did not take part gets zeros, and a parameter without `requires_grad` is an error. |
| `zero_grad(t)` / `zero_grad(list)` | Clears `.grad()` (sets it to `None`) on a tensor or every tensor in a list. |
| `detach(t)`, `clone(t)` | A new leaf without a graph. |
| `no_grad(closure)` | Runs the closure with graph recording switched off; returns its result. |
| `is_grad_enabled()` | Whether recording is on. |

`std.grad.grad`, `std.grad.backward`, `std.grad.zero_grad`, `std.grad.no_grad`, `std.grad.detach` and `std.grad.is_grad_enabled` are aliases of the `std.tensor` versions, so `use std.grad.*` works on its own.

Rules worth knowing:

- **A loss must be a single value.** A tensor with more than one element is accepted and seeded with ones, so `loss.backward()` on `y.sum()` and on `y` itself both differentiate the sum of `y`. In practice reduce first (`sum`, `mean`, `mse_loss`, `cross_entropy`).
- **Only leaves collect gradients.** `requires_grad(t, true)` on the result of an operation is an error that tells you to `detach()` first; `requires_grad(t, false)` on a non-leaf points to `detach()`. `assign` also clears the destination's gradient.
- **Accumulation.** Two `backward()` calls without `zero_grad` add up; the usual loop is `zero_grad` → `backward` → `step`.
- **In-place writes are guarded.** `set`, `set_at` and `assign` reject non-leaf destinations, and `set` / `set_at` reject tensors with `requires_grad` while gradients are enabled. Optimizers therefore update parameters with `assign` (which does not record a graph).
- **What is differentiable:** `+ - * /`, unary `-`, `pow`, `square`, `exp`, `log`, `sqrt`, `abs`, `tanh`, `relu`, `sigmoid`, `gelu`, `clamp`, `maximum`, `minimum`, `matmul`, `transpose` / `swap_axes`, `reshape`, `ravel`, `slice`, `get` (row, element and `index_select`), `cat`, `stack`, `sum`, `mean`, `max`, `min` (`min(t) = -max(-t)`, so it goes through the same path as `max`), `softmax`, `cross_entropy`, `mse_loss`. Comparisons and `argmax` are not differentiable and return detached values.
- **Ties and non-smooth points:** `max` / `min` / `relu` send the gradient to the first maximal element and take a subgradient at the kink.

## Packages

### `tensor` — layers, optimizers, training loop

```cantle
use tensor.*
```

Re-exports all of `std.tensor` (including autodiff) and adds:

- **Layers:** `Linear(in, out)` (He-normal weights, zero bias, both trainable leaf tensors), `ReLU` (`ReLU::leaky(slope)`), `Sigmoid`, `Tanh`, `GELU`, `Flatten`, and `Sequential` (`add`, `forward`, `parameters`, `num_layers`).
- **Optimizers:** `SGD::new(params, lr)` with `.with_momentum(m)` and `.with_weight_decay(wd)`; `Adam::new(params, lr)` with `.with_betas(b1, b2)`, `.with_weight_decay(wd)` and `.steps()`. Both have `zero_grad()` and `step()`, and both validate that every parameter is a leaf with `requires_grad` — a parameter built as `randn(...) * scale` would silently never train, so it is rejected up front.
- **Data:** `Dataset::new(inputs, targets)`, `.len()`, `.batch(indices)`, `.batches(batch_size, shuffle, seed)`, `.filter_class(c)`, `.split(test_fraction, seed)`; `Batch` with `inputs`, `targets`.
- **Training:** `fit_classifier(model, data, opt, epochs, batch_size, seed) -> History` (per-epoch loss and accuracy, `.final_loss()`, `.final_accuracy()`), `predict`, `predict_classes`, `accuracy`, `evaluate`, `shuffled_indices`, `num_parameters`, `count_parameters`.

Full reference: [packages/tensor/README.md](../packages/tensor/README.md).

### `ml` — character language models

```cantle
use ml.*
```

Re-exports the `tensor` package and adds `CharTokenizer` (character vocabulary in order of first appearance, `encode` / `decode`), `BigramModel` (smoothed bigram counts with `train`, `logits`, `loss`, `generate`) and `MlpLM(tokenizer, context, hidden)` — a `Linear -> ReLU -> Linear` network over the one-hot last `context` characters, trained with Adam and cross entropy through `fit_classifier`. Dependencies are not transitive, so a project using `ml` lists both `ml` and `tensor` in its `Cantle.toml`.

Full reference: [packages/ml/README.md](../packages/ml/README.md).

## Examples

Run any of them from the repository root with `cantle run examples/ai/<name>`.

| Example | Shows | Result |
| --- | --- | --- |
| `linear_regression` | `std.tensor` + `std.grad` only, manual SGD loop | loss 47.92 → 0.018 in 400 epochs; learned `w = 2.0029`, `b = 1.0092`; prediction for x = 6 is 13.0269 |
| `xor` | `tensor` package: `Sequential`, `Adam`, `cross_entropy` | 42 parameters; loss 0.0014 at epoch 200, accuracy 1.0; the four inputs classified 0, 1, 1, 0 with probabilities 0.0009 / 0.9985 / 0.9987 / 0.0020 |
| `mlp_classifier` | `Dataset`, train/test split, `fit_classifier`, confusion matrix | 2 → 16 → 16 → 3 = 371 parameters on a three-class spiral (120 points, 90/30 split), Adam lr 0.005, 60 epochs: loss 0.0999 at epoch 5 → 0.0027 at epoch 60; train accuracy 1.0, test accuracy 0.967 (29/30) |
| `char_lm` | `ml` package: bigram baseline vs `MlpLM`, sampling | 239-character text, vocabulary 29. Bigram loss 3.367 (= ln 29) → 1.449. `MlpLM` context 6, hidden 64, 13 085 parameters: loss 3.412 → 0.108; greedy sample `the cat and the dog sees the cat and the dog sees ...`; at temperature 0.6 `the cat and runs. the fox and runs after it. a cat sits on the m...` |
| `benchmark` | native kernel and training-step timings | see below |

## Benchmarks

`examples/ai/benchmark` times the native kernels and one Adam step of a 128 → 128 → 10 MLP on 784-feature inputs (101 770 parameters) with `std.time.now_ns()`. Measured on an aarch64 Linux virtual machine, single-threaded, `--release` build, across six runs on a shared machine (both a typical value and the observed range are shown; the machine is noisy, so rerun the example for numbers on your own hardware):

| Operation | Typical | Range |
| --- | --- | --- |
| `add` [1000, 1000] | 2.7 ms | 2.5 – 6.1 ms |
| `mul` [1000, 1000] | 2.9 ms | 2.5 – 4.3 ms |
| `exp` [1000, 1000] | 7.9 ms | 7.5 – 15.4 ms |
| `sum` [1000, 1000] → scalar | 1.8 ms | 0.8 – 3.8 ms |
| `matmul` 512 × 512 | 62 ms (~4.3 GFLOPS) | 51 – 105 ms (first call 49 – 113 ms) |
| `matmul` 256 × 256 | 7.1 ms | 6.1 – 12.5 ms |
| `matmul` [128, 784] × [784, 128] | 11.4 ms | 10.1 – 17.0 ms |
| `softmax` [256, 10] | 0.033 ms | 0.033 – 0.034 ms |
| `cross_entropy` [256, 10] | 0.029 ms | 0.029 – 0.109 ms |
| `mse_loss` [256, 10] | 0.023 ms | 0.022 – 0.073 ms |
| `matmul` 512 × 512 forward + backward | ~300 ms | 218 – 445 ms |
| MLP training step (batch 128, Adam) | ~43 ms | 28 – 75 ms |
| MLP forward only (batch 128) | ~11 ms | 6.8 – 22 ms |

The matrix product is the `i-k-j` loop over row-major slices, which keeps the inner loop contiguous and reaches a few GFLOPS without SIMD intrinsics or threads. The gap between forward and forward + backward is mostly the transposed matrix product in the backward pass. Each tensor operation is one interpreter builtin call, so a layer written in Cantle costs a handful of calls per forward pass; the kernels, not the interpreter, dominate the large cases.

## Tests

- `compiler/crates/cantle-interp/tests/tensor.rs`: 23 Rust integration tests covering construction, broadcasting, every math function and its gradient (checked against finite differences), matmul shapes, reductions, softmax, losses, indexing, in-place rules and error messages. Run with `cargo test -p cantle-interp --test tensor` in `compiler/`.
- `packages/tensor/tests/tensor_test.cnt`: 19 Cantle tests (layers, optimizers, dataset helpers, and a full training run that must reach a low loss). Run with `cantle test packages/tensor`.
- `packages/ml/tests/ml_test.cnt`: 9 Cantle tests (tokenizer, bigram model, `MlpLM` dataset/training/generation, reproducibility). Run with `cantle test packages/ml`.
- `compiler/crates/cantle-typeck/tests/shapes.rs`: 88 Rust tests for compile-time shape checking (`E0501`): every operation family, broadcasting, `reshape` with `-1`, branch and `match` joins, loops, `const` folding, import forms and shadowing, and programs that must stay silent. Run with `cargo test -p cantle-typeck --test shapes` in `compiler/`.

## Compile-time shape checking (`E0501`)

`cantle check` follows the shape of every `std.tensor` value it can see and reports a mismatch where it happens, before the program runs:

```text
error[E0501]: `matmul`: inner dimensions do not match: 3 and 4 (shapes [2, 3] and [4, 5])
  --> model.cnt:6:13
   |
 6 |     let c = a.matmul(b)
   |             ^^^^^^^^^^^ the operands cannot be multiplied
   |
help: the inner dimensions must agree: a [m, k] tensor multiplies a [k, n] tensor; 1-D operands are treated as a row on the left and a column on the right
```

The checker covers the `std.tensor` surface in function and method form: constructors (`zeros`, `ones`, `full`, `rand`, `randn`, `randint`, `arange`, `from_list`, `one_hot`, `zeros_like`, `ones_like`), elementwise and comparison operations with NumPy broadcasting, `matmul` with batched operands, `transpose`, `swap_axes`, `reshape` (including a single `-1` that is inferred), `ravel`, `slice`, `get`, `index_select`, `cat`, `stack`, reductions (`sum`, `mean`, `max`, `min` with an optional axis and `keepdim`), `cross_entropy` and `mse_loss`. Non-tensor results (`shape`, `ndim`, `numel`, `item`, `argmax`, `to_list`) are tracked as such, so using one where a tensor is expected is reported too.

What is reported: inner dimensions that do not agree, shapes that cannot broadcast, a rank too small for a reduction or `get`, an axis that does not exist, a `reshape` whose dimensions do not multiply out, and `cat`/`stack` inputs whose other dimensions differ. Each message names the operation, shows both shapes and ends with the rule that fixes it.

The analysis is gradual. A shape that is unknown — a function result or parameter, the result of `to_list`, or a dimension computed at run time — stays unknown and silent; only a definite contradiction is an error. `if`/`else` and `match` arms are joined (a result keeps a shape only when the arms agree), loops widen every tensor that is reassigned inside them, and `const` dimensions are folded, so `const B: Int = 32` makes `zeros([B, 784])` a known `[32, 784]` tensor. Shapes are tracked per binding, so `let` and `var` locals, shadowing and assignments in nested blocks follow the way the program runs.

## Python libraries: `std.py`

`std.py` is the Python bridge (0.4.2). One `python3` process per program is started on the first call and kept alive; `py.import`, `py.call`, `py.exec` and `py.eval` talk to it, and `py.close()` ends it.

```cantle
use std.io.println
use std.tensor.*
use std.py

fn main() {
    py.import("numpy")
    py.exec("def total(values):\n    return float(numpy.asarray(values).sum())")
    let t = ones([2, 2])
    println("sum in numpy = {py.call("total", [t])}")      // sum in numpy = 4.0

    py.exec("a = numpy.arange(6).reshape(2, 3)")
    let rows = py.eval("a")                               // [[0, 1, 2], [3, 4, 5]]
    println("{rows[1][2]} {py.eval("a.sum()")}")          // 5 15
    py.close()
}
```

A Cantle tensor reaches Python as nested lists, and a NumPy array or scalar comes back through its `tolist()` method; both are copies, not shared buffers. Python objects that have no `tolist()` stay in the session and are reached by name. `docs/PYTHON.md` documents the API, the conversion table, the protocol and the limits.

## Limits and future work

- **No GPU kernels.** All kernels are CPU loops in the interpreter crate; there is no `cantle-codegen-gpu` or CUDA/Metal backend yet.
- **`with grad` is checked, differentiation itself is a run-time graph.** A function marked `with grad` may contain only differentiable operations (`E0503`), but a signature cannot yet say that a function returns a differentiable tensor, and a non-differentiable operation outside such a function simply produces a tensor without a graph node.
- **Shape checking is gradual.** Only `std.tensor` calls are checked: a tensor that comes back from a user function or a package, or whose shape is computed at run time, is unknown and passes unchecked. Dtypes and devices are not tracked yet (`E0502` device mismatch and `E0504` dynamic-shape checks are reserved codes).
- **`f64` only, dense, row-major, single-threaded.** No `f32` / `bf16`, no sparse or strided views (`transpose` and `slice` copy), no multithreading, no SIMD intrinsics. Elementwise and matrix kernels are plain loops over contiguous slices.
- **Interpreter overhead per operation.** Each builtin call has a fixed cost, which shows on tiny tensors (hundreds of elements); the `ml` package's one-hot inputs and per-batch loops are Cantle code.
- **No fused operations and no convolution or attention kernels.** `Linear`, `ReLU` and friends are composed from `matmul`, broadcasting and elementwise ops; there is no `conv2d`, `layernorm`, `dropout` or `embedding` builtin yet.
- **Gradient subtleties.** `max` / `min` send the gradient to the first maximal element; comparisons and `argmax` are detached; a non-leaf tensor has no `.grad()`; `assign` clears the destination's gradient; `log` / `sqrt` of negative values give `NaN` instead of an error.
- **Package dependencies are not transitive.** A project that uses `ml` must list both `ml` and `tensor` in its `Cantle.toml`.
- **Python tensors are copied, not shared.** `std.py` runs Python in a subprocess and sends values as JSON, so a tensor crosses as nested lists (a copy, with JSON overhead). There is no embedded CPython, no DLPack zero-copy buffer and no typed handle for Python objects yet; `py` is an accepted effect name, but the checker does not require `with py`. See [docs/PYTHON.md](PYTHON.md).
- **Text models are small.** `MlpLM` uses one-hot windows of a character vocabulary and has no embedding layer, so `context * vocab` grows with the vocabulary; it is meant as a readable example, not a general language-model toolkit.
