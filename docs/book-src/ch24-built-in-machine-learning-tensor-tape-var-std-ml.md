# 24. Built-In Machine Learning (`Tensor`, `Tape`/`Var`, `std.ml`)

Krypt v0.4.0 includes a zero-dependency C99 tensor, data-pipeline, and reverse-mode automatic differentiation engine—no Python runtime or external C libraries needed.

### Dense 2D Matrices (`Tensor`)

`Tensor` is an owned, contiguous heap-allocated `f64` matrix (`Send + Sync`, RAII auto-dropped):

| Category | API | Return | Notes |
|----------|-----|--------|-------|
| **Constructors** | `Tensor.zeros(r, c)`, `Tensor.ones(r, c)`, `Tensor.eye(n)` | `Tensor` | Zero-, one-, and identity-initialized matrices |
| **Random & Data** | `Tensor.uniform(r, c, lo, hi, seed)`, `Tensor.randn(r, c, seed)`, `Tensor.from_vec(r, c, data)` | `Tensor` / `Result[Tensor, str]` | Deterministic seeded LCG / Box-Muller normal or `Vec[f64]` |
| **Inspect & Index** | `.rows()`, `.cols()`, `.len()`, `.at(r, c)`, `.set(r, c, val)` | `i64`, `f64`, `()` | Bounds-checked indexing; `.set` requires `&mut` |
| **Shape & Clone** | `.clone()`, `.transpose()`, `.slice_rows(start, end)`, `.reshape(r, c)` | `Tensor` / `Result[Tensor, str]` | Zero-aliasing value duplication and slicing |
| **Algebra** | `.add(&b)`, `.sub(&b)`, `.mul(&b)`, `.div(&b)`, `.scale(s)`, `.add_bias(&b)`, `.matmul(&b)` | `Tensor` | Elementwise ops, row bias `(1, C)`, and matrix multiplication |
| **Activations** | `.relu()`, `.sigmoid()`, `.tanh()`, `.softmax()` | `Tensor` | Numerically stable row-wise `softmax` |
| **Reductions** | `.sum()`, `.mean()`, `.min()`, `.max()`, `.argmax_rows()` | `f64` / `Vec[i64]` | Scalar reductions and per-row argmax class IDs |
| **Updates & I/O** | `.sub_scaled_mut(&grad, lr)`, `.save(path)`, `Tensor.load(path)` | `()`, `Result[..., str]` | In-place SGD update and binary `.ktensor` persistence |

### Reverse-Mode Autograd (`Tape` & `Var`)

Build dynamic computation graphs inside a `Tape`, call `.backward(loss)` to accumulate reverse-mode gradients, inspect tensors with `.value(v)` / `.grad(v)`, and update model weights with `.sgd_step(...)` or `std.ml.adam_step(...)`:

```krypt
import std.ml

def train_xor() -> Result[(), str]:
    let x = Tensor.from_vec(4, 2, [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0])?
    let y = Tensor.from_vec(4, 1, [0.0, 1.0, 1.0, 0.0])?

    let mut w1 = Tensor.from_vec(2, 4, [0.8, -0.7, 0.5, -0.9, 0.7, 0.8, -0.6, 0.4])?
    let mut b1 = Tensor.zeros(1, 4)
    let mut w2 = Tensor.from_vec(4, 1, [0.9, -0.8, 0.7, -0.6])?
    let mut b2 = Tensor.zeros(1, 1)

    let mut m_w1 = Tensor.zeros(2, 4)
    let mut v_w1 = Tensor.zeros(2, 4)

    for epoch in 1..401:
        let mut tape = Tape.new()
        let vx = tape.input(&x)
        let vy = tape.input(&y)
        let vw1 = tape.param(&w1)
        let vb1 = tape.param(&b1)
        let vw2 = tape.param(&w2)
        let vb2 = tape.param(&b2)

        let h = tape.tanh(tape.add_bias(tape.matmul(vx, vw1), vb1))
        let out = tape.sigmoid(tape.add_bias(tape.matmul(h, vw2), vb2))
        let loss = tape.mse_loss(out, vy)

        tape.backward(loss)
        let gw1 = tape.grad(vw1)
        std.ml.adam_step(&mut w1, &gw1, &mut m_w1, &mut v_w1, 0.05, epoch)
        tape.sgd_step(&mut b1, vb1, 0.2)
        tape.sgd_step(&mut w2, vw2, 0.2)
        tape.sgd_step(&mut b2, vb2, 0.2)

    return Ok(())
```

### Cross-entropy loss

Use `tape.cross_entropy_loss(logits, targets)` with raw, finite logits of shape `N x C`, where `N > 0` and `C >= 2`. Pass targets through `tape.input`. Choose one of two layouts.

- An `N x 1` column contains integer class indices from `0` through `C - 1`.
- An `N x C` matrix contains finite probabilities in `[0, 1]`. Each row must sum to one within `1e-6`. Both one-hot and soft labels work.

The loss averages over rows. It uses shifted logits to keep large prediction errors visible. Invalid labels and shapes cause a runtime error before backpropagation. For example, logits `[1000, -1000]` with class index `1` give a loss of approximately `2000`.

### Dataset Loading & Preprocessing (`std.ml`)

Import `import std.ml` to access CSV dataset ingestion, normalization, evaluation metrics, and Adam optimization:

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.ml.load_csv(path, has_header)` | `(str \| &String, bool) -> Result[Tensor, str]` | Parses numeric CSV into an `(R, C)` `Tensor` (optionally skipping header row) |
| `std.ml.slice_train(data, ratio)` | `(&Tensor, f64) -> Tensor` | Returns top `floor(rows * ratio)` rows for training |
| `std.ml.slice_test(data, ratio)` | `(&Tensor, f64) -> Tensor` | Returns remaining rows `[split .. rows)` for evaluation |
| `std.ml.standardize(&mut data)` | `(&mut Tensor)` | Z-score normalizes each column in place (`(x - mean) / std`) |
| `std.ml.minmax_scale(&mut data)` | `(&mut Tensor)` | Scales each column in place to `[0, 1]` |
| `std.ml.mse(pred, target)` | `(&Tensor, &Tensor) -> f64` | Computes Mean Squared Error |
| `std.ml.accuracy(logits, targets)` | `(&Tensor, &Tensor) -> f64` | Computes classification accuracy (supports binary `Nx1`, class-index `Nx1`, or one-hot `NxC`) |
| `std.ml.adam_step(&mut param, grad, &mut m, &mut v, lr, step)` | `(&mut Tensor, &Tensor, &mut Tensor, &mut Tensor, f64, i64)` | Bias-corrected Adam update. Start step at 1 and use a finite nonnegative learning rate. |
