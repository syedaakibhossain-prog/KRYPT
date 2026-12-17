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

### From a first program to a tested function

A booking screen needs to show how many seats are left. Assume both inputs are nonnegative. A sold-out or overbooked event should show zero seats. Put that rule in a function so the application and the tests exercise the same calculation.

Run [tickets.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/tickets.kr) with `kryptc run examples/guide/tickets.kr` from the repository root.

```krypt
def remaining(capacity: i64, booked: i64) -> i64:
    if booked >= capacity:
        return 0
    return capacity - booked

@test
def test_remaining():
    assert(remaining(12, 7) == 5, "five seats left")
    assert(remaining(12, 12) == 0, "sold out")
    assert(remaining(12, 15) == 0, "overbooked")

def main():
    println("Seats left = {}", remaining(12, 7))
```

Expected output

```text
Seats left = 5
```

The two numbers in `remaining(12, 7)` become the parameters `capacity` and `booked`. The arrow in `-> i64` tells the compiler what each return path must produce. When the event is full, the early return skips the subtraction. Otherwise, the result is `12 - 7`.

Run the same file in three modes from the repository root.

```sh
kryptc check examples/guide/tickets.kr
kryptc run examples/guide/tickets.kr
kryptc test examples/guide/tickets.kr
```

`check` verifies the program without executing it. `run` starts at `main`. `test` runs the function marked `@test`. Change the final return to `return capacity - booked + 1` in a copy. The program still type-checks, but the first assertion catches the extra seat.
