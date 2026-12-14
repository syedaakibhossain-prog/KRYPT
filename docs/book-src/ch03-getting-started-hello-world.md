# 3. Getting Started: Hello, World!

Let's write, check, compile, and run your first Krypt program.

### Step 1: Write `hello.kr`

```krypt
def main():
    println("Hello, Krypt!")
```

### Step 2: Run It

```bash
kryptc run hello.kr
```

Output:

```text
Hello, Krypt!
```

### Step 3: Build a Standalone Binary or Inspect the C Output

```bash
# Type-check and borrow-check only (fast feedback)
kryptc check hello.kr

# Build a native executable named 'hello' (or 'hello.exe' on Windows)
kryptc build hello.kr -o hello
./hello

# Inspect the generated ISO C99
kryptc emit-c hello.kr
```

### Entry Point (`main`) Rules

Every executable program must define a `main` function taking zero parameters. It may return:

1. **`()`** (unit — simply omit `-> Type`; exits with code `0`)
2. **`i32` or `i64`** (used directly as the process exit status)
3. **`Result[(), str]`, `Result[(), String]`, `Result[i32/i64, str/String]`** — on `Ok(...)` exits with `0` (or the integer code); on `Err(msg)` prints `Error: <msg>` to `stderr` and exits with `1`

```krypt
def main() -> i64:
    println("Everything succeeded!")
    return 0
```
