# 22. Tooling (`kryptc fmt` & `kryptc lsp`), Examples & Roadmap

### Source Formatter (`kryptc fmt`)

Keep your codebase clean and CI-verified with Krypt's zero-config formatter:

- Normalizes CRLF to LF and strips trailing whitespace
- Enforces 4-space indentation levels
- Standardizes spacing around operators (`->`, `=>`, `=`, `+=`), commas, and colons while preserving strings and `#` comments verbatim
- Compares the original and formatted tokens, including block indentation

A comment by itself cannot close an `if` block. Likewise, the indentation of an argument inside parentheses cannot open a block. The CLI and language server use the same formatter. If a proposed edit changes the token sequence, the formatter rejects the edit for that file. Check the surrounding statement indentation and delimiters, then retry on the single file.

```bash
# Format one file or directory in place
kryptc fmt src/main.kr
kryptc fmt examples/

# Format all .kr files in a krypt.toml project
kryptc fmt

# CI check mode (prints files needing formatting and exits with status 1)
kryptc fmt --check examples/dyn_traits.kr
```

### Reading diagnostics

For a misspelled local variable, `kryptc check` reports `K0201` and suggests a nearby binding when the best match is unique. Unknown functions use `K0202`, type mismatches use `K0203` and use after move uses `K0301`. The [specification](spec.md) lists the complete set of code categories. For a malformed manifest, read the file name and line number first. The compiler stops at the closest manifest.

### Built-in Language Server (`kryptc lsp`)

`kryptc lsp` starts a zero-dependency Language Server Protocol server speaking JSON-RPC 2.0 (`Content-Length` framing) over standard I/O:

- **`textDocument/publishDiagnostics`**: Real-time lexing, parsing, type checking, and borrow checking errors with spans and `help:` hints on `didOpen`, `didChange`, and `didSave` (including resolving local sibling module `import`s for `file://` workspaces).
- `textDocument/documentSymbol` lists top-level functions, structs, enums and traits in the open buffer.
- `textDocument/definition` locates a unique top-level declaration by name in the same file. It does not resolve methods or imported definitions.
- `textDocument/completion` offers language keywords and detected top-level names. A document with lexical errors still receives keywords.
- Positions use zero-based UTF-16 code units. An open file uses full-text synchronization. Closing the file clears editor diagnostics.
- **`textDocument/hover`**: Inspects inferred types of expressions, `let` bindings, function signatures, structs, enums, and traits under the cursor.
- **`textDocument/formatting`**: Formats `.kr` documents in memory using `kryptc fmt`.
- **VS Code Extension ([`editors/vscode-krypt/`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/editors/vscode-krypt/README.md))**: Packages syntax highlighting, indentation rules, `kryptc lsp` diagnostics/hover/formatting, and Run/Test commands into an installable `.vsix`.

### Complete Runnable Example

Putting ownership, structs, enums, `match`, methods, and formatting together:

```krypt
struct User:
    name: str
    score: i64

enum Status:
    Active(i64)
    Banned(str)

impl User:
    def give_bonus(&mut self, amount: i64):
        self.score += amount

def report(st: &Status):
    match st:
        case Active(pts):
            println("Active user with {} pts", pts)
        case Banned(reason):
            println("Banned: {}", reason)

def main() -> i64:
    let mut greeting = String.from("Welcome")
    greeting.push_str(", Krypt developer!")
    println("{}", greeting)

    let mut user = User(name: "Aakib", score: 100)
    user.give_bonus(50)
    println("{} now has {} points", user.name, user.score)

    let st = Status.Active(user.score)
    report(&st)
    return 0
```

### Official Examples Index ([`examples/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/examples))

- [`examples/hello.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/hello.kr) — Recursion, `for` ranges, `Option[i64]`, `match`
- [`examples/ownership.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/ownership.kr) — `String`, `&String`, `&mut String`, `.clone()`, move semantics
- [`examples/shapes.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/shapes.kr) — `struct`, `enum`, `Result[f64, str]`, pattern destructuring
- [`examples/v02_showcase.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/v02_showcase.kr) — Methods/`impl`, traits, generics, `Vec`, slices, `Box`, `unsafe` & C FFI
- [`examples/std_packages.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/std_packages.kr) - Borrow a vector, compute its mean and clamp the result in Krypt
- [`examples/file_tool.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/file_tool.kr) — `std.fs`, `std.io`, `std.env`, `?` error propagation, and `Result` `main()`
- [`examples/hashmap_and_tests.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/hashmap_and_tests.kr) — `HashMap[K, V]`, string helpers, and `@test` functions
- [`examples/closures_and_hof.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/closures_and_hof.kr) — `fn(...)` types, capturing closures, `.map()`, `.filter()`, `.any()`, `.all()`
- [`examples/dyn_traits.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/dyn_traits.kr) — `&dyn Trait` fat-pointer vtable dispatch and `Vec[&dyn Trait]`
- [`examples/parallel_demo.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/parallel_demo.kr) — Structured concurrency with `parallel:`, `spawn`, `Channel[T]`, and `Mutex[T]`
- [`examples/ml_training.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/ml_training.kr) — Built-in `Tensor`, reverse-mode autograd `Tape`, Adam/SGD training, and `std.ml.accuracy`
- [`examples/ml_float32.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/ml_float32.kr) - Train a classifier with Float32 parameters and Adam
- [`examples/ml_minibatch.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/ml_minibatch.kr) - Train on batches including a short final batch
- [`examples/ml_model.kr`](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/ml_model.kr) - Save a dense model and compare predictions after reloading
- [`examples/modules_demo/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/examples/modules_demo) — Multi-file `import` + `krypt.toml` project
- [`examples/packages/`](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/examples/packages) - Resolve a local dependency and verify its lockfile

### Compatibility and performance

Run `cargo test --locked --test compatibility` for CLI behavior, v0.8 programs and tensor files, package resolution, editor messages and diagnostic codes. Run `python benchmarks/run.py` with GCC installed to produce CSV, JSON and Markdown under `target/benchmarks/`. The [standalone benchmark snapshot](https://github.com/syedaakibhossain-prog/KRYPT/tree/benchmarks-v0.9.0/v0.9.0-benchmarks) includes the exact comparison kernels. Performance varies by workload and machine.

### Compiler roadmap

| Version | Scope |
|---|---|
| v0.4.1 | Stabilized loop moves, reference returns, cross-entropy and input validation. |
| v0.5.0 | Added source tracking, typed statements and control flow for checking returns. |
| v0.6.0 | Extended move analysis across loops and branches, tracked borrow origins and planned cleanup. |
| v0.7.0 | Bundled source packages, shared native signatures and the versioned C99 interface. |
| v0.8.0 | Float32 tensors, row mini-batches, on-demand gradients, numerical gradient testing, paired-row matrix multiplication, dense model serialization and inference. |
| v0.9.0 | Coded diagnostics, editor navigation, compatibility tests, offline packages and lockfiles, reproducible matrix benchmarks and the v0.9 specification. |
| v1.0.0 | Source output protection, token-preserving formatting, Unicode diagnostics, lock verification and string self-append. See the [stabilization report](stabilization.md) for test coverage and open work. |
