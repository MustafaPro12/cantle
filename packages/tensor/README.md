# tensor
Neural-network layers, optimizers and a small training loop written in Cantle on top of `std.tensor` and `std.grad`. The package re-exports every `std.tensor` builtin, so `use tensor.*` is all a program needs: tensors, autodiff and the layer stack in one import.

```cantle
use tensor.*
use std.io.println

fn main() {
    manual_seed(42)
    let inputs = from_list([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]])
    let targets = [0, 1, 1, 0]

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

## Layers
Every layer has `forward(x: Tensor) -> Tensor` and `parameters() -> List<Tensor>`; `Sequential` is a `List<Any>` of layers, so plain layers and nested blocks mix freely.

| Layer | Constructor | What it does |
| --- | --- | --- |
| `Linear(in, out)` | `Linear::new(in_features, out_features)` | `y = x @ w^T + b`. `w` is [out, in] with He-normal weights (`stddev = sqrt(2 / in)`), `b` is zeros [out]; both are leaf tensors with `requires_grad`. Accepts [batch, in] or [in]. |
| `ReLU` | `ReLU::new()`, `ReLU::leaky(slope)` | `max(0, x)`; the leaky variant uses `slope * x` below zero. |
| `Sigmoid` | `Sigmoid::new()` | `1 / (1 + exp(-x))`. |
| `Tanh` | `Tanh::new()` | `tanh(x)`. |
| `GELU` | `GELU::new()` | The tanh approximation `0.5 x (1 + tanh(sqrt(2/pi) (x + 0.044715 x^3)))`. |
| `Flatten` | `Flatten::new()` | Keeps the batch dimension and flattens the rest: [4, 3, 5, 5] -> [4, 75]. |
| `Sequential` | `Sequential::new()` | `add(layer)`, `num_layers()`, `forward(x)`, `parameters()` (all layers, in order). |

## Optimizers
Both optimizers update the tensors in `params` in place through `assign`, so a `let` binding is enough: `opt.step()` does not replace the optimizer. Parameters must be **leaf tensors with `requires_grad`** (as created by `Linear::new`); the constructors reject anything else, because gradients only accumulate into leaves.

| Optimizer | Constructor | Methods |
| --- | --- | --- |
| `SGD` | `SGD::new(params, lr)` | `with_momentum(m)` (0 <= m < 1), `with_weight_decay(wd)`, `zero_grad()`, `step()` — `p = p - lr * (g + wd * p)`, plus the momentum buffer. |
| `Adam` | `Adam::new(params, lr)` | `with_betas(beta1, beta2)` (defaults 0.9 / 0.999, `eps = 1e-8`), `with_weight_decay(wd)`, `zero_grad()`, `step()`, `steps()` — bias-corrected Adam; the step counter is a one-element tensor shared by copies. |

Parameters that received no gradient in the last backward pass are skipped, so a layer that is not used by the current batch does not break the step. `assign` clears the gradient of the updated tensor, which is why the usual order is `zero_grad`, `backward`, `step`.

## Data and training loop
| Item | API |
| --- | --- |
| `Dataset` | `Dataset::new(inputs: Tensor, targets: List<Int>)`; `len()`, `batch(indices) -> Batch`, `batches(batch_size, shuffle, seed) -> List<Batch>`, `filter_class(class_index) -> Dataset`, `split(test_fraction, seed) -> List<Dataset>` (returns `[train, test]`, both in original row order). |
| `Batch` | `inputs: Tensor`, `targets: List<Int>`; `len()`, `to_dataset()`. |
| `History` | `losses: List<Float>`, `accuracies: List<Float>` (one entry per epoch); `len()`, `final_loss()`, `final_accuracy()` (both 0.0 for an empty history). |
| `fit_classifier(model, data, opt, epochs, batch_size, seed) -> History` | Trains `model` (any value with `forward(Tensor) -> Tensor`) with cross entropy and `opt` (any value with `zero_grad()` and `step()`). Rows are shuffled with `seed + epoch`, so runs are reproducible. |
| `predict(model, inputs) -> List<Int>` | Predicted class per row, computed inside `no_grad`. |
| `predict_classes(logits) -> List<Int>` | `argmax` of each row; a 1-d row of logits gives a one-element list. |
| `accuracy(logits, targets) -> Float` | Fraction of rows whose argmax matches the target (0.0 for no rows). |
| `evaluate(model, data) -> Float` | `accuracy` of `model` on a whole dataset, inside `no_grad`. |
| `shuffled_indices(n, seed) -> List<Int>` | Seeded permutation of `0..<n`. |
| `num_parameters(params)`, `count_parameters(model)` | Total number of values in a parameter list / in `model.parameters()`. |

A full example with a train/test split and a confusion matrix is [`examples/ai/mlp_classifier`](../../examples/ai/mlp_classifier).

## Notes and limits
- **Parameters are leaves.** `randn([2], true) * 0.1` is the result of a multiplication and therefore *not* a leaf; it never receives a gradient. Build scaled parameters with `(randn([2]) * 0.1).detach().requires_grad(true)`. `SGD::new` / `Adam::new` check this and fail with a clear message.
- **Dependencies are not transitive.** A project that uses `tensor` lists `tensor = { path = "..." }` in its own `Cantle.toml` (the `ml` package lists `tensor` too).
- **Single-threaded, CPU only.** The layers are Cantle code over the native `std.tensor` kernels; there are no GPU kernels and no static `grad` effect yet.
- Test suite: 19 tests (`cantle test` in this directory) covering the layers, both optimizers, the dataset helpers and a full training run that must reach a low loss (this catches a parameter that silently stops training).
