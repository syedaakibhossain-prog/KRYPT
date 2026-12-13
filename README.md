# Krypt (`kryptc` v0.3)

A systems programming language inspired by **Rust** (ownership, simplified borrowing, algebraic data types, traits, generics, unsafe FFI, zero GC) and **Python** (indentation-based blocks, `def`, clean syntax, readable types).

## Install `kryptc`

### Option A: Download Prebuilt Binary (Recommended — Only `gcc` Required)

1. Ensure **`gcc`** is installed (used by `kryptc` as its C99 native backend):
   - **Ubuntu / Debian / WSL:** `sudo apt install gcc`
   - **macOS:** `xcode-select --install`
   - **Windows:** install MinGW `gcc` (or use WSL)

2. Download the archive for your OS from the [**v0.3.0 Release**](https://github.com/syedaakibhossain-prog/KRYPT/releases/tag/v0.3.0):
   - **Linux (`x86_64`):** `kryptc-linux-x86_64.tar.gz`
   - **macOS (`arm64`):** `kryptc-macos-arm64.tar.gz`
   - **Windows (`x86_64`):** `kryptc-windows-x86_64.zip`

3. Extract and add to your `PATH`:

   **Linux / macOS:**
   ```bash
   mkdir -p ~/.local/bin
   tar -xzf kryptc-*.tar.gz -C ~/.local/bin
   kryptc --help
   ```

   **Windows (PowerShell):**
   ```powershell
   Expand-Archive .\kryptc-windows-x86_64.zip -DestinationPath "$env:LOCALAPPDATA\kryptc"
   # Add "$env:LOCALAPPDATA\kryptc" to your User PATH, then verify:
   kryptc.exe --help
   ```

### Option B: Install via Cargo (Requires Rust + `gcc`)

```bash
cargo install --git https://github.com/syedaakibhossain-prog/KRYPT.git --tag v0.3.0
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

# Run the compiler test suite (from repo root)
cargo test
```

## Editor Support (VS Code)

Install syntax highlighting and `.kr` indentation rules from [`editors/vscode-krypt/`](editors/vscode-krypt/README.md).

## Documentation & Layout

- [`docs.md`](docs.md) — Complete Krypt v0.3 Language Documentation
- [`docs/SPEC.md`](docs/SPEC.md) — Language specification & design notes
- [`src/`](src/) — Lexer, parser, module loader, `krypt.toml` manifest runner, type/trait/generic/borrow checker, and C99 codegen
- [`examples/`](examples/) — Single-file (`hello.kr`, `ownership.kr`, `shapes.kr`, `v02_showcase.kr`) and multi-file (`modules_demo/`) examples
- [`tests/`](tests/) — Compiler integration tests
- [`.github/workflows/`](.github/workflows/) — Cross-platform CI tests and release binary builds
