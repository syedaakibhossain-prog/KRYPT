# Krypt (`kryptc` v0.4.0)

A systems programming language inspired by **Rust** (ownership, simplified borrowing, algebraic data types, traits, generics, structured concurrency, unsafe FFI, zero GC) and **Python** (indentation-based blocks, `def`, clean syntax, readable types, built-in machine learning & tensors).

> **Documentation Website:** [syedaakibhossain-prog.github.io/KRYPT](https://syedaakibhossain-prog.github.io/KRYPT/)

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

### Option C: Install via Cargo (Requires Rust + `gcc`)

```bash
cargo install --git https://github.com/syedaakibhossain-prog/KRYPT.git --tag v0.4.0
```

Or from a local clone:

```bash
git clone https://github.com/syedaakibhossain-prog/KRYPT.git
cd KRYPT
cargo install --path .
```

## Quickstart

```bash
# Create a new Krypt project with krypt.toml
kryptc init my_app
cd my_app
kryptc run

# Check, emit C99, build, or run a standalone file
kryptc check examples/v02_showcase.kr
kryptc emit-c examples/v02_showcase.kr
kryptc build examples/v02_showcase.kr -o showcase
kryptc run examples/v02_showcase.kr
kryptc test examples/hashmap_and_tests.kr
kryptc run examples/parallel_demo.kr
kryptc run examples/ml_training.kr
kryptc fmt --check examples/dyn_traits.kr
kryptc lsp   # stdio Language Server Protocol endpoint (multi-file diagnostics + hover)

# Run the compiler test suite (from repo root)
cargo test
```

## Editor Support (VS Code)

Install the `.vsix` extension (syntax highlighting, live `kryptc lsp` diagnostics & hover, `kryptc fmt` formatting, and Run/Test commands) from [`editors/vscode-krypt/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/editors/vscode-krypt/README.md).

## Documentation & Layout

- [`docs.md`](ch01-how-krypt-works.md) — Complete Krypt v0.4.0 Language Documentation
- [`docs/SPEC.md`](spec.md) — Language specification & design notes
- [`src/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/src) — Lexer, parser, formatter (`fmt`), LSP server (`lsp`), module loader, `krypt.toml` manifest runner, type/trait/`dyn Trait`/generic/borrow/concurrency/ML checker, and C99 codegen
- [`examples/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/examples) — Single-file (`hello.kr`, `ownership.kr`, `shapes.kr`, `v02_showcase.kr`, `file_tool.kr`, `hashmap_and_tests.kr`, `closures_and_hof.kr`, `dyn_traits.kr`, `parallel_demo.kr`, `ml_training.kr`) and multi-file (`modules_demo/`) examples
- [`tests/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/tests) — Compiler integration tests
- [`.github/workflows/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/.github/workflows) — Cross-platform CI tests and release binary builds
