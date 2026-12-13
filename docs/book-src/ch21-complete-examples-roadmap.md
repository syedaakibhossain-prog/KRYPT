# 21. Complete Examples & Roadmap

### Complete Example: Ownership, Borrowing & ADTs

```krypt
struct User:
    name: str
    score: i64

enum Status:
    Active(i64)
    Banned(str)

def bonus(u: &mut User, amount: i64):
    u.score += amount

def report(st: &Status):
    match st:
        case Active(pts):
            println("Active user with {} pts", pts)
        case Banned(reason):
            println("Banned: {}", reason)

def main() -> i64:
    let mut greeting = String.from("Welcome")
    greeting.push_str(", Aakib!")
    println("{}", greeting)

    let mut user = User(name: "Aakib", score: 100)
    bonus(&mut user, 50)
    println("{} now has {} points", user.name, user.score)

    let st = Status.Active(user.score)
    report(&st)
    return 0
```

Look at the other runnable examples in [`examples/`](examples/):
- [`examples/hello.kr`](examples/hello.kr) — Recursion, `for` ranges, `Option[i64]`, `match`
- [`examples/ownership.kr`](examples/ownership.kr) — `String`, `&String`, `&mut String`, `.clone()`, move semantics
- [`examples/shapes.kr`](examples/shapes.kr) — `struct`, `enum`, `Result[f64, str]`, pattern destructuring
- [`examples/v02_showcase.kr`](examples/v02_showcase.kr) — Methods/`impl`, traits, generics, `Vec`, slices, `Box`, `unsafe` & C FFI
- [`examples/file_tool.kr`](examples/file_tool.kr) — `std.fs`, `std.io`, `std.env`, `?` error propagation, and `Result` `main()`
- [`examples/modules_demo/`](examples/modules_demo/) — Multi-file `import` + `krypt.toml` project

### Planned Roadmap (Beyond v0.3)

- **v0.3+**: Closures & lambdas, `kryptc test` runner, `kryptc fmt`, `HashMap[K, V]`, `dyn Trait`, and VS Code LSP (`kryptc lsp`).
- **v0.4**: Direct native backend option (Cranelift / LLVM) alongside C99 output.
