# Krypt (`kryptc` v0.2)

A systems programming language inspired by **Rust** (ownership, simplified borrowing, algebraic data types, traits, generics, unsafe FFI, zero GC) and **Python** (indentation-based blocks, `def`, clean syntax, readable types).

## Quickstart

```bash
# Run the compiler test suite
cargo test

# Create a new Krypt project with krypt.toml
cargo run -- init my_app

# Check, emit C99, build, or run a single file
cargo run -- check examples/v02_showcase.kr
cargo run -- emit-c examples/v02_showcase.kr
cargo run -- run examples/v02_showcase.kr

# Run a krypt.toml multi-file project
cd examples/modules_demo
cargo run --manifest-path ../../Cargo.toml -- run
```

## Documentation & Layout

- [`docs.md`](docs.md) — Complete Krypt v0.2 Language Documentation
- [`docs/SPEC.md`](docs/SPEC.md) — Language specification & design notes
- [`src/`](src/) — Lexer, parser, module loader, `krypt.toml` manifest runner, type/trait/generic/borrow checker, and C99 codegen
- [`examples/`](examples/) — Single-file (`hello.kr`, `ownership.kr`, `shapes.kr`, `v02_showcase.kr`) and multi-file (`modules_demo/`) examples
- [`tests/`](tests/) — Compiler integration tests
