# AI examples

Five small programs that use Cantle's tensor and autodiff support. Run any of them from the repository root with the built `cantle` binary:

```sh
cantle run examples/ai/linear_regression
cantle run examples/ai/xor
cantle run examples/ai/mlp_classifier
cantle run examples/ai/char_lm
cantle run examples/ai/benchmark
```

| Directory | Dependencies | What it shows |
| --- | --- | --- |
| `linear_regression` | none (`std.tensor` and `std.grad` only) | Fits `y = w * x + b` to six noisy points with a hand-written gradient-descent loop: `backward()`, `.grad()`, `assign`, `zero_grad`. Ends at `w = 2.0029`, `b = 1.0092`, MSE 0.018. |
| `xor` | `tensor` | Trains a 2 → 8 → 2 MLP (`Linear`, `Tanh`, `Linear`) with Adam on the XOR truth table and prints the learned probabilities. 42 parameters, accuracy 1.0, loss 0.0014 after 200 epochs. |
| `mlp_classifier` | `tensor` | A three-class spiral: `Dataset`, a 90/30 train/test split, `fit_classifier` with Adam, then `predict`, `evaluate` and a confusion matrix. 371 parameters, test accuracy 0.967 (29/30). |
| `char_lm` | `ml`, `tensor` | A character-level language model on a 239-character text: a smoothed bigram baseline (loss 3.367 → 1.449) against `MlpLM` with context 6 and hidden 64 (13 085 parameters, loss 3.412 → 0.108), with greedy and temperature-0.6 samples. |
| `benchmark` | `tensor` | Times the native kernels (`add`, `mul`, `exp`, `sum`, `matmul` 256 and 512, `softmax`, `cross_entropy`, `mse_loss`), the backward pass of a 512 × 512 matmul and one Adam training step of a 128 → 128 → 10 MLP. |

Each directory is a `Cantle.toml` project whose entry is `src/main.cnt`. The `tensor` and `ml` dependencies point at `packages/tensor` and `packages/ml` by relative path; dependencies are not transitive, so `char_lm` lists both `ml` and `tensor`.

The full API reference, the autograd rules, the measured numbers and the limits are in [docs/AI.md](../../docs/AI.md).
