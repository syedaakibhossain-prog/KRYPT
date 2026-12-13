# Krypt (`kryptc`)

A systems programming language inspired by **Rust** (ownership, simplified borrowing, algebraic data types, pattern matching, zero GC) and **Python** (indentation-based blocks, `def`, clean syntax, readable types).

> **Note**: This repository was scaffolded while the local `rustup` toolchain had an incomplete/offline state. Once `rustup` is repaired on your machine, you can build and run `kryptc` immediately using Cargo and MinGW `gcc`.

## Quickstart (once `rustc`/`cargo` are ready)

```powershell
# Run the compiler test suite
cargo test

# Type-check & borrow-check a Krypt program
cargo run -- check examples/hello.kr

# Inspect the generated C99 code
cargo run -- emit-c examples/shapes.kr

# Compile and run a Krypt program via gcc
cargo run -- run examples/hello.kr
cargo run -- run examples/shapes.kr
```

## Project Layout

- [`docs/SPEC.md`](docs/SPEC.md) — Krypt v0.1 language specification & roadmap
- [`src/lexer.rs`](src/lexer.rs) — Indentation-sensitive (`INDENT` / `DEDENT`) lexer
- [`src/parser.rs`](src/parser.rs) — Recursive-descent + Pratt expression parser
- [`src/checker.rs`](src/checker.rs) — Type inference, ADT validation, and ownership/borrow checker
- [`src/codegen.rs`](src/codegen.rs) — C99 transpiler with automatic RAII `drop` cleanup
- [`src/main.rs`](src/main.rs) — CLI (`check`, `emit-c`, `build`, `run`)
- [`examples/`](examples/) — Sample `.kr` programs
- [`tests/`](tests/) — Compiler integration tests
