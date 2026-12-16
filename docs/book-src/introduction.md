# Krypt (`kryptc` v0.7.0 development)

Krypt is a statically typed systems language with indentation-based syntax, ownership and lexical borrowing. The compiler generates a single C99 file and uses GCC to build a native executable. Programs can use collections, structured concurrency and tensor operations without a garbage collector.

[Language guide](ch01-how-krypt-works.md) | [Specification](spec.md) | [Online book](https://syedaakibhossain-prog.github.io/KRYPT/)

## Try the development compiler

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

Install the `.vsix` extension (syntax highlighting, live `kryptc lsp` diagnostics & hover, `kryptc fmt` formatting, and Run/Test commands) from [`editors/vscode-krypt/`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/editors/vscode-krypt/README.md).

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

Edit `README.md`, `docs.md`, `docs/SPEC.md` or `runtime/README.md`. The Pages workflow generates `docs/book-src/` from those files. To preview the book locally, install Python 3 and mdBook 0.4.40, then run the following from the repository root.

```bash
python3 .github/scripts/generate_mdbook.py
mdbook serve
```

On Windows, use `python` or `py -3` if `python3` is unavailable.
