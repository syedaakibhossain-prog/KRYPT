# 22. Tooling (`kryptc fmt` & `kryptc lsp`), Examples & Roadmap

### Source Formatter (`kryptc fmt`)

Keep your codebase clean and CI-verified with Krypt's zero-config formatter:

- Normalizes CRLF to LF and strips trailing whitespace
- Enforces 4-space indentation levels
- Standardizes spacing around operators (`->`, `=>`, `=`, `+=`), commas, and colons while preserving strings and `#` comments verbatim
- Verifies lexical validity before and after formatting

```bash
# Format one file or directory in place
kryptc fmt src/main.kr
kryptc fmt examples/

# Format all .kr files in a krypt.toml project
kryptc fmt

# CI check mode (prints files needing formatting and exits with status 1)
kryptc fmt --check examples/dyn_traits.kr
```

### Built-in Language Server (`kryptc lsp`)

`kryptc lsp` starts a zero-dependency Language Server Protocol server speaking JSON-RPC 2.0 (`Content-Length` framing) over standard I/O:

- `kryptc` automatically detects math (`std.ml`, `Tensor`, `Tape`) and thread (`parallel:` / `spawn` / `Channel` / `Mutex`) usage and links `-lm` and `-pthread` when invoking `gcc`.
- **`textDocument/publishDiagnostics`**: Real-time lexing, parsing, type checking, and borrow checking errors with spans and `help:` hints on `didOpen`, `didChange`, and `didSave` (including resolving local sibling module `import`s for `file://` workspaces).
- **`textDocument/hover`**: Inspects inferred types of expressions, `let` bindings, function signatures, structs, enums, and traits under the cursor.
- **`textDocument/formatting`**: Formats `.kr` documents in memory using `kryptc fmt`.
- **VS Code Extension ([`editors/vscode-krypt/`](editors/vscode-krypt/README.md))**: Packages syntax highlighting, indentation rules, `kryptc lsp` diagnostics/hover/formatting, and Run/Test commands into an installable `.vsix`.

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

### Official Examples Index ([`examples/`](examples/))

- [`examples/hello.kr`](examples/hello.kr) — Recursion, `for` ranges, `Option[i64]`, `match`
- [`examples/ownership.kr`](examples/ownership.kr) — `String`, `&String`, `&mut String`, `.clone()`, move semantics
- [`examples/shapes.kr`](examples/shapes.kr) — `struct`, `enum`, `Result[f64, str]`, pattern destructuring
- [`examples/v02_showcase.kr`](examples/v02_showcase.kr) — Methods/`impl`, traits, generics, `Vec`, slices, `Box`, `unsafe` & C FFI
- [`examples/file_tool.kr`](examples/file_tool.kr) — `std.fs`, `std.io`, `std.env`, `?` error propagation, and `Result` `main()`
- [`examples/hashmap_and_tests.kr`](examples/hashmap_and_tests.kr) — `HashMap[K, V]`, string helpers, and `@test` functions
- [`examples/closures_and_hof.kr`](examples/closures_and_hof.kr) — `fn(...)` types, capturing closures, `.map()`, `.filter()`, `.any()`, `.all()`
- [`examples/dyn_traits.kr`](examples/dyn_traits.kr) — `&dyn Trait` fat-pointer vtable dispatch and `Vec[&dyn Trait]`
- [`examples/parallel_demo.kr`](examples/parallel_demo.kr) — Structured concurrency with `parallel:`, `spawn`, `Channel[T]`, and `Mutex[T]`
- [`examples/ml_training.kr`](examples/ml_training.kr) — Built-in `Tensor`, reverse-mode autograd `Tape`, Adam/SGD training, and `.accuracy()`
- [`examples/modules_demo/`](examples/modules_demo/) — Multi-file `import` + `krypt.toml` project

### Compiler roadmap

- **v0.4.1** tightened loop ownership checks, reference returns and ML input validation.
- **v0.5.0** introduces file and node IDs, typed statements and control-flow graphs for return checking. The compiler still emits C99.
- **v0.6.0** will focus on ownership across control-flow edges, reference origins and explicit cleanup.
