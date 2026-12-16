# 24. Built-In Machine Learning (`Tensor`, `Tape`/`Var`, `std.ml`)

The current runtime uses dense two-dimensional `f64` tensors. The scalar type `f32` exists in Krypt, but tensor storage remains `f64`. Use `Tensor` operations for a forward pass and a `Tape` when you need gradients. Import `std.ml` for the dataset, metric and optimizer functions below.

### One classification step

The following program uses two rows of class scores. The first example belongs to class zero and the second to class one. Both are classified correctly. The loss is about `0.126928` because the logits still assign some probability to the other class.

```krypt
import std.ml

def main() -> Result[(), str]:
    let scores = Tensor.from_vec(2, 2, [2.0, 0.0, 0.0, 2.0])?
    let labels = Tensor.from_vec(2, 1, [0.0, 1.0])?
    let mut tape = Tape.new()
    let logits = tape.param(&scores)
    let targets = tape.input(&labels)
    let loss = tape.cross_entropy_loss(logits, targets)
    tape.backward(loss)
    let gradient = tape.grad(logits)
    println("loss = {}", tape.value(loss).at(0, 0))
    println("accuracy = {}", std.ml.accuracy(&scores, &labels))
    println("gradient[0, 0] = {}", gradient.at(0, 0))
    return Ok(())
```

The gradient at `(0, 0)` is approximately `-0.0596015`. A gradient descent update would increase that correct class score.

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

A `Var` is a node index in a particular tape. Keep each handle with the tape that created it. An index from a different tape can refer to the wrong node even when the index is in range.

| Operation | Behavior |
|---|---|
| `tape.input(&x)`, `tape.param(&w)` | Copy the tensor into the graph. Use `param` to request derivatives for a trainable value and `input` for fixed data. |
| `add`, `sub`, `mul`, `matmul`, `add_bias` | Combine two handles and return a new `Var`. |
| `relu`, `sigmoid`, `tanh` | Record an activation on one handle. |
| `mse_loss`, `cross_entropy_loss` | Produce a scalar loss node. |
| `backward(loss)` | Clears old gradients, seeds the loss with ones and propagates derivatives in reverse order. Contributions from multiple paths add within this pass. |
| `zero_grad()` | Clears gradient buffers while retaining the graph. |
| `value(v)`, `grad(v)` | Return owned copies. Repeated calls allocate additional tensor buffers. |
| `sgd_step(&mut w, vw, lr)` | Applies the gradient from `vw` to the original parameter `w`. |

Create a fresh tape inside each training iteration. The tape stores values and gradient buffers until it is dropped. Reusing one tape and repeatedly recording operations grows the graph. For evaluation, use tensor methods directly, for example `x.matmul(&weights).add_bias(&bias).tanh()`.

The following training function uses Adam for the first weight matrix and SGD for the remaining parameters. Keep the Adam moment buffers outside the loop. Run [ml_training.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/ml_training.kr) for the complete program with progress output.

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

Use `tape.cross_entropy_loss(logits, targets)` with raw, finite logits of shape `N x C`, where `N > 0` and `C >= 2`. Pass targets through `tape.input`. Applying `softmax` before this loss changes the objective because the loss normalizes its input internally. Choose one of two layouts.

- An `N x 1` column contains integer class indices from `0` through `C - 1`.
- An `N x C` matrix contains finite probabilities in `[0, 1]`. Each row must sum to one within `1e-6`. Both one-hot and soft labels work.

The loss averages over rows. It uses shifted logits to keep large prediction errors visible. Invalid labels and shapes cause a runtime error before backpropagation. For example, logits `[1000, -1000]` with class index `1` give a loss of approximately `2000`.

### Dataset Loading & Preprocessing (`std.ml`)

Add `import std.ml` in the file that calls these functions.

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

### Data and model checks

- `load_csv` reads rectangular numeric rows and skips blank lines. With `has_header = true` it skips the first nonblank row. Quoted fields and categorical values require preprocessing.
- Use the same ratio and row order for features and labels. `slice_train` and `slice_test` split consecutive rows without shuffling. Use a finite ratio from `0.0` through `1.0`.
- `standardize` and `minmax_scale` compute statistics on the supplied tensor and mutate it. For reproducible evaluation, preserve the training transformation and apply it to test samples. Fitting the transformation separately to test data changes the feature scale.
- For one-column binary predictions, `accuracy` thresholds both predictions and targets at `0.5`. Use sigmoid probabilities. For multiple classes, it compares row maxima to the class index or the target row's maximum. Ties select the first maximum.
- Keep each Adam parameter, gradient and pair of moment buffers the same shape. Initialize both moments to zero and increment the step once per update.
- File I/O, `Tensor.from_vec` and `reshape` report errors through `Result`. Invalid matrix products, out-of-bounds indexing and invalid cross-entropy inputs terminate the generated program. The `?` operator only propagates `Result` or `Option` failures.

### Saving and restoring tensors

`weights.save("weights.ktensor")?` writes one tensor. Read it with `let weights = Tensor.load("weights.ktensor")?` inside a function returning a compatible `Result`. The current `KTENSOR1` format stores an eight-byte header, two native-order `i64` dimensions and row-major `f64` values. Use matching platforms and check shapes after loading.

To reproduce a model, keep the network definition, feature scaling and class order alongside all weight and bias files. To resume Adam training, also save the moment tensors and record the update count. A tensor file alone contains none of that additional state.
