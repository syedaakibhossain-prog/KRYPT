# Krypt v1.0.0

Krypt is a statically typed systems language with indentation-based syntax, ownership and lexical borrowing. The compiler generates a single C99 file and uses GCC to build a native executable. Programs can use collections, structured concurrency and tensor operations without a garbage collector.

[Language guide](ch01-how-krypt-works.md) | [Specification](spec.md) | [Online book](https://syedaakibhossain-prog.github.io/KRYPT/)

**Version status.** This guide covers the v1.0.0 source tree. Run `kryptc --version` to identify your installed compiler. The [stabilization report](stabilization.md) records which builds were tested and which platform checks remain open.

## Compiler architecture

[![Architecture diagram of syedaakibhossain-prog/krypt](https://gitdiagram.com/syedaakibhossain-prog/krypt/diagram.png)](https://gitdiagram.com/syedaakibhossain-prog/krypt?utm_source=readme&utm_medium=picture)

Open the diagram to explore the repository. To trace a program, start at [the command-line driver](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/src/main.rs), follow [the compiler pipeline](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/src/lib.rs) through [type and borrow checking](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/src/checker), then inspect [C emission](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/src/codegen) and the [native runtime](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/runtime).

## Learn by running examples

With `kryptc` and GCC on your path, run these commands from the repository root.

```sh
kryptc run examples/guide/tickets.kr
kryptc test examples/guide/tickets.kr
```

The first command prints `Seats left = 5`. The second checks the calculation for available, sold-out and overbooked events. To run from source, replace `kryptc` with `cargo run --locked --`.

| Guide chapter | Example | What to try |
|---|---|---|
| 3 | [Seat availability](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/tickets.kr) | Run an application and its tests from one file. |
| 8 | [Sensor readings](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/readings.kr) | Skip invalid readings and stop at a marker. |
| 10 | [Message delivery](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/delivery.kr) | Match states that carry different data. |
| 11 | [Pagination](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/pages.kr) | Handle invalid input before division. |
| 12 | [Task queue](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/task_queue.kr) | Find a task while keeping ownership of the queue. |
| 16 | [Bubble sort](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/bubble_sort.kr) | Sort a vector through an exclusive borrow. |
| 23 | [Channel producers](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/channels.kr) | Collect results from two threads. |
| 24 | [One trainable weight](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/one_weight.kr) | Check a gradient and an optimizer update by hand. |

## Moving from v0.9.0 to v1.0.0

| Area | What changed | What to do |
|---|---|---|
| Build scripts | `build` and `emit-c` reject output paths that resolve to a loaded source file. | Send generated files to a separate build directory. |
| Format on save | The formatter checks that tokens and block boundaries survive the edit. | Check the indentation around comments and multiline calls if formatting fails. |
| Local packages | Package graph and lock verification errors carry `K0401`. | Inspect `kryptc tree` before refreshing a lockfile. |
| Text processing | `String.push_str` can append the string's own view, even when the buffer grows. | Read the updated text through a fresh `.as_str()` call. |

### Check an offline package

From the repository root, run the bundled application against its recorded dependency graph.

```bash
cargo run --locked -- run examples/packages/src/main.kr --locked
cargo test --locked --test compatibility
```

The example prints `42`. The first `--locked` checks Cargo's lockfile. The last checks Krypt's package graph. The [published matrix benchmark](https://github.com/syedaakibhossain-prog/KRYPT/tree/benchmarks-v0.9.0/v0.9.0-benchmarks) includes a runnable snapshot, raw timings, compiler flags and source hashes.

## Numerical computing

Store weights and gradients in four bytes per element with `Tensor.randn_f32(64, 128, 42)` or convert an existing tensor with `.to_f32()`. Existing constructors still produce `f64`. Run `cargo run --locked -- run examples/ml_float32.kr` to train a small classifier with Adam.

Use `x.batch_count(size)` and `x.batch(index, size)` to train on consecutive rows, including the last partial batch. The tape now allocates gradients as the backward pass reaches each node. Try the linear regression example with `cargo run --locked -- run examples/ml_minibatch.kr`.

Use `DenseModel` to save a sequence of trained dense layers and run predictions without a tape. The example `cargo run --locked -- run examples/ml_model.kr` writes `classifier.kmodel` in the working directory and checks the predictions after reloading. The matrix multiplication benchmark and measured results are in `benchmarks/`.

## Try the compiler

This checkout includes `std.math` and `std.stats`, two packages written in Krypt. The installer downloads a published release, which may be older. Run these commands from the repository root with Rust, Cargo and GCC on your path.

```bash
cargo run --locked -- --version
cargo run --locked -- check examples/std_packages.kr
cargo run --locked -- run examples/std_packages.kr
```

```krypt
import std.math
import std.stats

def main():
    let samples = [1.0, 2.0, 3.0, 4.0]
    let average = std.stats.mean(&samples).unwrap_or(0.0)
    let bounded = math.clamp(average, 0.0, 2.0)
    println("mean = {}, bounded = {}", average, bounded)
```

Expected output is `mean = 2.5, bounded = 2`. The function borrows the samples. You can keep using the vector after the call.

## Upgrading an existing program

| Change | What to check |
|---|---|
| Imports | Each file must import the standard modules it calls. After `import std.stats`, both `stats.mean` and `std.stats.mean` work. |
| Ownership | A move can reach the next iteration through `continue` or normal fallthrough. Borrow the value or restore ownership before its next use. |
| Borrowed results | Return owned data when a view refers to local storage. Keep the owner of a borrowed parameter alive for as long as its view is used. |
| Classification | Pass raw logits to `Tape.cross_entropy_loss`. Use integer class IDs or probability rows summing to one. |
| Native integration | Rebuild `kryptc` after editing the [source packages](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/stdlib) or [runtime](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/runtime). The [v1 C99 interface](native-runtime.md) documents buffer ownership and error handling. |

## Install `kryptc`

### Option A: One-Line Installer (Recommended — Only `gcc` Required)

The installer downloads the latest prebuilt binary, sets up your `PATH`, and checks for `gcc`:

**Linux / macOS / WSL:**
```bash
curl -fsSL https://raw.githubusercontent.com/syedaakibhossain-prog/KRYPT/main/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/syedaakibhossain-prog/KRYPT/main/install.ps1 | iex
```

Verify your installation:
```bash
kryptc --help
kryptc --version
```

> `kryptc` uses **`gcc`** as its C99 native backend:
> - **Ubuntu / Debian / WSL:** `sudo apt install gcc`
> - **macOS:** `xcode-select --install`
> - **Windows:** `winget install -e --id BrechtSanders.WinLibs.POSIX.UCRT` or `scoop install gcc` (or use WSL)

### Option B: Manual Archive Download

Download the archive for your OS from [**GitHub Releases**](https://github.com/syedaakibhossain-prog/KRYPT/releases):
- **Linux (`x86_64`):** `kryptc-linux-x86_64.tar.gz`
- **macOS (`arm64`):** `kryptc-macos-arm64.tar.gz`
- **Windows (`x86_64`):** `kryptc-windows-x86_64.zip`

### Option C - Install from this checkout

```bash
cargo install --locked --path .
kryptc --version
```

## Start a project

```bash
kryptc init my_app
cd my_app
kryptc run
```

## Work with the repository examples

Run these commands from the KRYPT repository root. Using `cargo run --locked --` selects the compiler built from this checkout.

```bash
cargo run --locked -- check examples/ownership.kr
cargo run --locked -- emit-c examples/hello.kr -o target/hello.c
cargo run --locked -- build examples/hello.kr -o target/hello
cargo run --locked -- test examples/hashmap_and_tests.kr
cargo run --locked -- run examples/parallel_demo.kr
cargo run --locked -- run examples/ml_training.kr
cargo run --locked -- fmt --check examples/std_packages.kr
cargo test --locked
```

The test suite compiles generated C and requires GCC. For a tour of the compiler, start with chapter 1 of the [language guide](ch01-how-krypt-works.md). Chapters 12, 20 and 24 cover ownership, the standard library and machine learning.

## Editor Support (VS Code)

Follow the [VS Code installation guide](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/editors/vscode-krypt/README.md) to build and install `krypt-lang-1.0.0.vsix`. It provides syntax highlighting, diagnostics, hover, formatting and commands to run and test Krypt programs.

## Repository layout

| Directory | Contents |
|---|---|
| [`src/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/src) | Front end, semantic checks, typed representation, control flow, drop planning, C emission and developer tools |
| [`stdlib/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/stdlib) | Krypt implementations of `std.math` and `std.stats` |
| [`runtime/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/runtime) | C99 runtime, threading, tensor math and I/O |
| [`examples/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/examples) | Runnable examples and a multi-file project |
| [`tests/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/tests) | Compiler, ownership, runtime and integration tests |
| [`.github/workflows/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/.github/workflows) | Tests, documentation and release builds |

## Build the documentation

Edit the introduction in `README.md`, the chapters in `docs.md` and the reference pages in `docs/SPEC.md`, `docs/STABILIZATION.md`, `runtime/README.md` or `benchmarks/results/report.md`. The Pages workflow regenerates `docs/book-src/` from these sources. To preview the book locally, install Python 3 and mdBook 0.4.40, then run the following from the repository root.

```bash
python3 .github/scripts/generate_mdbook.py
mdbook serve
```

On Windows, use `python` or `py -3` if `python3` is unavailable.
