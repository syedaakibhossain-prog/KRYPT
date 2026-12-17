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

# Build and run on Linux or macOS
kryptc build hello.kr -o hello
./hello

# Save the generated ISO C99 for inspection
kryptc emit-c hello.kr -o hello.c
```

In Windows PowerShell, use `kryptc build hello.kr -o hello.exe` and run `.\hello.exe`.

### Choosing an output path

In v1.0.0, `build` and `emit-c` compare an existing output path with the canonical paths of the entry file and its imports. For example, if `src/main.kr` imports `src/math.kr`, an output of `src/../src/math.kr` triggers `refusing to overwrite source file`. Give the output a distinct name such as `build/main.c` and create the directory first.

This check covers the sources loaded for this compilation. A different hard link to the same file can have a different canonical path. Other existing files can still be overwritten. Omit `-o` from `emit-c` to print the C source directly.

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
