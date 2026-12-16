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

1. **`()`** is the default. A normal return exits with code `0`.
2. **`i32` or `i64`** (used directly as the process exit status)
3. **`Result[T, E]`** accepts `()`, `i32` or `i64` for `T` and `str` or `String` for `E`. An `Ok` result uses the success value as above. An `Err` prints the message to standard error and exits with code `1`.

```krypt
def main() -> i64:
    println("Everything succeeded!")
    return 0
```
