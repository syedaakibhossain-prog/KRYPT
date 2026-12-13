# 3. Getting Started: Hello, World!

Create a file named `hello.kr`:

```krypt
def main():
    println("Hello, Krypt!")
```

Run it:

```bash
kryptc run hello.kr
```

Output:

```text
Hello, Krypt!
```

### Entry Point Rules

- Every runnable executable must define a `main` function with no parameters.
- `main` may return `()` (implicit when `-> Type` is omitted), `i32`, `i64`, or `Result[()/i32/i64, str/String]` (which prints `Error: ...` to `stderr` and exits with status `1` on `Err`):

```krypt
def main() -> i64:
    println("Exiting with status 0")
    return 0
```
