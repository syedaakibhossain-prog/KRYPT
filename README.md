# Krypt (`kryptc` v0.2)

A systems programming language inspired by **Rust** (ownership, simplified borrowing, algebraic data types, traits, generics, unsafe FFI, zero GC) and **Python** (indentation-based blocks, `def`, clean syntax, readable types).

## Install `kryptc`

### Option A: From Git (requires Rust + `gcc`)

```bash
cargo install --git https://github.com/<your-username>/<your-repo>.git
```

Or from a local clone:

```bash
cargo install --path .
```

### Option B: Prebuilt Releases (requires `gcc` only)

Tagging a release (e.g., `git tag v0.2.0 && git push --tags`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to publish prebuilt `kryptc` binaries for Linux (`x86_64`), macOS (`arm64`), and Windows (`x86_64`) on GitHub Releases.

## Quickstart

```bash
# Run the compiler test suite
cargo test

# Create a new Krypt project with krypt.toml
kryptc init my_app
cd my_app
kryptc run

# Check, emit C99, build, or run a standalone file
kryptc check examples/v02_showcase.kr
kryptc emit-c examples/v02_showcase.kr
kryptc run examples/v02_showcase.kr

# Run a multi-file krypt.toml project
cd examples/modules_demo
cargo run --manifest-path ../../Cargo.toml -- run
```

## Editor Support (VS Code)

Install syntax highlighting and `.kr` indentation rules from [`editors/vscode-krypt/`](editors/vscode-krypt/README.md).

## Documentation & Layout

- [`docs.md`](docs.md) — Complete Krypt v0.2 Language Documentation
- [`docs/SPEC.md`](docs/SPEC.md) — Language specification & design notes
- [`src/`](src/) — Lexer, parser, module loader, `krypt.toml` manifest runner, type/trait/generic/borrow checker, and C99 codegen
- [`examples/`](examples/) — Single-file (`hello.kr`, `ownership.kr`, `shapes.kr`, `v02_showcase.kr`) and multi-file (`modules_demo/`) examples
- [`tests/`](tests/) — Compiler integration tests
- [`.github/workflows/`](.github/workflows/) — Cross-platform CI tests and release binary builds
