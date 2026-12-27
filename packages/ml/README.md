# ml
Character-level language models written in Cantle on top of the [`tensor`](../tensor/README.md) package: a character tokenizer, a smoothed bigram baseline and a small neural language model. The package re-exports the tensor package (`pub use tensor.*`), so `use ml.*` brings in `Tensor`, `Sequential`, `Linear`, `cross_entropy`, `Adam`, `Dataset`, `count_parameters` and the rest.

```cantle
use ml.*
use std.io.println

fn main() {
    let text = "the cat sat on the mat. the dog sat on the log."
    let tok = CharTokenizer::from_text(text)

    var bigram = BigramModel::new(tok)
    bigram.train(text)
    println("bigram loss: {bigram.loss(text)}")

    manual_seed(1)
    var lm = MlpLM::new(tok, 6, 64)          // context 6, hidden 64
    let losses = lm.train(text, 80, 0.05, 16, 1)
    println("neural loss: {lm.loss(text)}")
    let sample = lm.generate("the ", 40, 0.5, 2)
    println("sample: {sample}")
}
```

## `CharTokenizer`
A character vocabulary in order of first appearance in the text; every Unicode character (including multi-byte ones) is one token.

| Method | What it does |
| --- | --- |
| `CharTokenizer::from_text(text)` | Builds the vocabulary (fails on empty text). |
| `vocab_size()` | Number of distinct characters. |
| `id_of(ch)` | Token id of a one-character string, or `-1` when it is not in the vocabulary. |
| `char_at(id)` | The character string of a token id. |
| `encode(text)` / `decode(ids)` | Text -> `List<Int>` (unknown characters fail) and back. |
| `chars` | The vocabulary as a `List<String>`. |

## `BigramModel`
Counts adjacent character pairs and turns them into a probability table. Prediction is one table lookup, so training takes milliseconds; it is the baseline the neural model has to beat.

| Member | What it does |
| --- | --- |
| `BigramModel::new(tokenizer)` | Untrained model with uniform transition probabilities and `smoothing = 0.1`. |
| `with_smoothing(s)` | A copy with a different additive smoothing (`s > 0`). |
| `train(text)` | Counts the pairs of `text` and rebuilds the tables (`counts`, `probs`, `log_probs`). |
| `logits(context_id)` | A [vocab] row of log probabilities: the next-character logits after one character. |
| `loss(text)` | Mean negative log-likelihood in nats over the adjacent pairs of `text`; `ln(vocab)` before training. |
| `generate(start, length, temperature, seed)` | Appends `length` characters after `start`. `temperature` 0 picks the most likely character every step (greedy), values below 1 are more repetitive, above 1 more random; `seed` makes sampling reproducible. |

## `MlpLM`
A neural language model over a fixed context window: the last `context` characters are one-hot encoded and flattened into `context * vocab` inputs, then `Linear(context * vocab, hidden) -> ReLU -> Linear(hidden, vocab)` produces one logit per vocabulary character. It trains with Adam and cross entropy through the tensor package's `fit_classifier`.

| Member | What it does |
| --- | --- |
| `MlpLM::new(tokenizer, context, hidden)` | Untrained model (He-initialised from the current tensor RNG state, so `manual_seed` makes it reproducible). |
| `dataset(text)` | Every context window of `text` as a `Dataset`: `n - context` rows, one-hot inputs of shape [rows, context * vocab]. |
| `logits(context_ids)` | Logits ([vocab]) for a window of `context` token ids. |
| `loss(text)` | Mean negative log-likelihood of `text` (computed inside `no_grad`). |
| `train(text, epochs, lr, batch_size, seed) -> List<Float>` | Trains with Adam for `epochs` epochs; returns the per-epoch loss and appends it to `history`. Reproducible for a given seed. |
| `generate(start, length, temperature, seed)` | Same sampling rules as the bigram model; a prompt shorter than the context is padded with its first character. |
| `model`, `history` | The underlying `Sequential` (for `count_parameters`) and the per-epoch losses. |

## Notes and limits
- **`tensor` must be a dependency of the consuming project as well.** Dependencies are not transitive: a project that uses `ml` lists both `ml` and `tensor` in its `Cantle.toml` (see [`examples/ai/char_lm`](../../examples/ai/char_lm)).
- **A tiny-text model.** The vocabulary is exactly the characters of the training text, so `encode` and `generate` reject characters the text never used. There is no subword tokenizer, no embedding layer (inputs are one-hot vectors, which is why `context * vocab` grows quickly) and no batching across sequences beyond what `fit_classifier` does.
- **CPU, single-threaded, `f64`.** The model runs on the native `std.tensor` kernels; there are no GPU kernels yet.
- Test suite: 9 tests (`cantle test` in this directory) covering the tokenizer, both models, training reproducibility, generation and the dataset layout.
