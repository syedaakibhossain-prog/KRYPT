# The Krypt Programming Language (v1.0.0)

Krypt uses indentation, static types and ownership to compile `.kr` programs to native executables through C99. This guide describes the compiler in this checkout. Run `kryptc --version` before trying a newer feature with an installed binary.

Start with chapters 2 and 3 for installation and a first program. If you are upgrading from v0.9.0, see chapter 13 for string views, chapter 19 for lockfiles and chapter 22 for formatting. The [specification](docs/SPEC.md) describes the language rules. The [stabilization report](docs/STABILIZATION.md) lists the builds and platforms tested.

## Table of Contents

1. [How Krypt Works](#1-how-krypt-works)
2. [Installation & CLI Usage](#2-installation--cli-usage)
3. [Getting Started: Hello, World!](#3-getting-started-hello-world)
4. [Syntax & Lexical Rules](#4-syntax--lexical-rules)
5. [Variables, Mutability, and Types](#5-variables-mutability-and-types)
6. [Operators & Type Casting](#6-operators--type-casting)
7. [Functions](#7-functions)
8. [Control Flow](#8-control-flow)
9. [Structs & Enums](#9-structs--enums)
10. [Pattern Matching (`match`)](#10-pattern-matching-match)
11. [Error Handling & Nullability (`Option` & `Result`)](#11-error-handling--nullability-option--result)
12. [Ownership, Borrowing & Memory Management](#12-ownership-borrowing--memory-management)
13. [Strings & Built-in Functions](#13-strings--built-in-functions)
14. [Compiler Diagnostics & Common Errors](#14-compiler-diagnostics--common-errors)
15. [Methods & `impl` Blocks](#15-methods--impl-blocks)
16. [Collections & Memory Primitives (`Vec`, `&[T]`, `Box`, `HashMap`)](#16-collections--memory-primitives-vec-t-box-hashmap)
17. [Traits, Generics & Dynamic Dispatch (`dyn Trait`)](#17-traits-generics--dynamic-dispatch-dyn-trait)
18. [Low-Level Systems & C FFI (`unsafe`, Raw Pointers, `extern "C"`)](#18-low-level-systems--c-ffi-unsafe-raw-pointers-extern-c)
19. [Modules & `krypt.toml` Projects](#19-modules--krypttoml-projects)
20. [Standard Library and Error Propagation](#20-standard-library-and-error-propagation)
21. [Closures, Function Types & Higher-Order Methods](#21-closures-function-types--higher-order-methods)
22. [Tooling (`kryptc fmt` & `kryptc lsp`), Examples & Roadmap](#22-tooling-kryptc-fmt--kryptc-lsp-examples--roadmap)
23. [Structured Concurrency (`parallel:`, `spawn`, `Channel[T]`, `Mutex[T]`)](#23-structured-concurrency-parallel-spawn-channelt-mutext)
24. [Built-In Machine Learning (`Tensor`, `Tape`/`Var`, `std.ml`)](#24-built-in-machine-learning-tensor-tapevar-stdml)

---

## 1. How Krypt Works

The compiler reads the entry file, follows its imports and checks each concrete function. Use `kryptc check` for fast feedback, `kryptc emit-c` to inspect the generated code, and `kryptc run` to execute a program.

### Explore the compiler architecture

[![Architecture diagram of syedaakibhossain-prog/krypt](https://gitdiagram.com/syedaakibhossain-prog/krypt/diagram.png)](https://gitdiagram.com/syedaakibhossain-prog/krypt?utm_source=readme&utm_medium=picture)

The diagram links to a repository map. To follow one program through the compiler, use [tickets.kr](examples/guide/tickets.kr) from the repository root.

```sh
kryptc check examples/guide/tickets.kr
kryptc emit-c examples/guide/tickets.kr -o tickets.c
kryptc run examples/guide/tickets.kr
kryptc test examples/guide/tickets.kr
```

| Command | Where to look in the source | What to observe |
|---|---|---|
| `check` | [`check_file`](src/lib.rs) and the [loader](src/loader.rs) | The compiler resolves imports, parses the files and checks the program. It can catch a type error before GCC runs. |
| `emit-c` | [C backend](src/codegen/) | Open the generated `tickets.c` and search for `Seats left`. This connects the Krypt print call to the emitted program. |
| `run` | [CLI driver](src/main.rs) | The driver builds a temporary executable with GCC and runs the application entry point. |
| `test` | [Compiler entry points](src/lib.rs) | The compiler selects the test runner, which executes the functions marked `@test`. |

If `check` passes but the native build fails, try `emit-c` and keep the first GCC diagnostic. An error about a missing external symbol calls for inspecting the linked libraries. A failed assertion after the program starts means execution reached a test or a runtime check.

### Compilation pipeline

| Stage | What the compiler does | Implementation |
|---|---|---|
| Load and parse | Assigns each source snapshot a file ID, tokenizes indentation, builds an abstract syntax tree and resolves imports. Each syntax node has a file-local identity. | `source.rs`, `loader.rs`, `lexer.rs`, `parser.rs` |
| Resolve and type-check | Collects definitions, resolves calls, specializes generics and checks types, borrows and captures. The checker records types and call targets for each concrete function. | `checker/`, `stdlib.rs` |
| Analyze control flow | Builds a typed high-level representation (HIR) and a control-flow graph. The graph tracks return coverage and moves through branches, loop back edges, `break` and `continue`. | `hir.rs`, `cfg.rs`, `checker/moves.rs` |
| Plan cleanup | Determines which owned locals need cleanup at each exit. Live flags distinguish values still owned from values already moved. | `drops.rs` |
| Emit C99 | Uses the checked program, specialized functions and cleanup plan to generate one C file. It embeds the required runtime fragments and adapters for concrete types. | `codegen/` and `runtime/` |
| Build and execute | Invokes GCC for `build`, `run` and `test`. On non-Windows targets the driver adds `-lm` or `-pthread` when needed. | `main.rs` |

The source and node IDs belong to one compilation. The compiler rebuilds them when it parses a new snapshot. Diagnostics for imported code use that file's source. Editor diagnostics can point to the import in the open buffer and include the dependency location.

### Where standard-library code runs

`import std.stats` loads the bundled `stdlib/stats.kr` once. Its functions go through ordinary type and ownership checking. Native calls such as `std.fs.read_to_string` use a shared signature table in `src/stdlib.rs`. The C backend converts native results to Krypt types. The generated program needs no separate installation of the `stdlib/` or `runtime/` directories.

### Krypt Compared to Python, Rust, and C

| Concept | Python | C | Rust | **Krypt** |
|---------|--------|---|------|-----------|
| Blocks | Indentation (`:`) | `{ ... }` | `{ ... }` | **Indentation (`:`)** |
| Memory Model | Tracing GC / Refcounting | Manual `malloc`/`free` | Ownership + Lifetimes | **Ownership + Simplified Borrowing (no `'a` annotations)** |
| Typing | Dynamic (runtime) | Static (weak) | Static (strong) | **Static (strong, type-inferred locals)** |
| Null / Errors | `None` / Exceptions | `NULL` / error codes | `Option` / `Result` / `?` | **`Option[T]` / `Result[T, E]` / `?`** |
| Generics Syntax | `list[int]` | Macros / `void*` | `Vec<T>` | **`Vec[T]` (square brackets)** |
| Backend | Bytecode VM | Machine code | LLVM | **ISO C99 + `gcc` (native binary)** |

### Memory management and its limits

The compiler inserts cleanup for owned values as scopes exit. It checks moves across reachable statement paths and tracks lexical borrows. It can reject a borrowed result when it cannot prove where the reference came from. Raw pointer operations and foreign calls still require the programmer to uphold their contracts. Checks such as index bounds and tensor shape compatibility run in the generated program.

---

## 2. Installation & CLI Usage

### Choose a compiler version

The installer fetches a published build. A source checkout can be ahead of that build. Compare the two versions from the repository root.

```bash
kryptc --version
cargo run --locked -- --version
```

The first command looks up the compiler on your `PATH`. The second builds and runs the checkout with Cargo. A compiler built from the v1.0.0 manifest prints `kryptc 1.0.0`. A `-dev` suffix identifies a development build. If you only have a checkout, skip the first command.

To try an example without changing your installation, use `cargo run --locked -- run examples/hello.kr` from the repository root. For a standalone project outside the repository, install the compiler using one of the options below.

If Cargo reports that `Cargo.lock` needs updating, compare the `kryptc` package version there with `Cargo.toml`. After an intentional version change, run `cargo check` in the compiler repository, review the lockfile diff and retry with `--locked`. A Krypt application's `krypt.lock` tracks a separate set of packages.

### Prerequisites

`kryptc` compiles Krypt source to ISO C99 and invokes **`gcc`** to build native executables. Make sure `gcc` is installed and available on your `PATH`:

- **Ubuntu / Debian / WSL:** `sudo apt update && sudo apt install gcc`
- **macOS:** `xcode-select --install`
- **Windows:** `winget install -e --id BrechtSanders.WinLibs.POSIX.UCRT` or `scoop install gcc` (or run inside WSL)

### Option A: One-Line Installer (Recommended — Only `gcc` Required)

The installer downloads the latest prebuilt binary from [GitHub Releases](https://github.com/syedaakibhossain-prog/KRYPT/releases), adds it to your `PATH`, and verifies `gcc`:

**Linux / macOS / WSL:**
```bash
curl -fsSL https://raw.githubusercontent.com/syedaakibhossain-prog/KRYPT/main/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/syedaakibhossain-prog/KRYPT/main/install.ps1 | iex
```

Verify your installation:
```bash
kryptc --help
kryptc --version
```

### Option B: Manual Archive Download (No Rust Required)

Download the prebuilt archive for your platform from [GitHub Releases](https://github.com/syedaakibhossain-prog/KRYPT/releases):

| Platform | Archive |
|----------|---------|
| Linux (`x86_64`) | `kryptc-linux-x86_64.tar.gz` |
| macOS (`arm64`) | `kryptc-macos-arm64.tar.gz` |
| Windows (`x86_64`) | `kryptc-windows-x86_64.zip` |

Extract the binary into a directory on your `PATH`:

```bash
# Linux / macOS
mkdir -p ~/.local/bin
tar -xzf kryptc-*.tar.gz -C ~/.local/bin
kryptc --help
```

```powershell
# Windows (PowerShell) — then add $env:LOCALAPPDATA\kryptc to your User PATH
Expand-Archive .\kryptc-windows-x86_64.zip -DestinationPath "$env:LOCALAPPDATA\kryptc"
kryptc.exe --help
```

### Option C: Install from Source with Cargo

From the root of the checkout you want to install, use Cargo and the checked-in lockfile.

```bash
cargo install --locked --path .
kryptc --version
```

Rebuild the compiler after changing a bundled package or a runtime header. Their contents are embedded when Cargo builds `kryptc`.

### CLI Commands Reference

| Command | Description |
|---------|-------------|
| `kryptc init [name]` | Scaffolds a new project (`krypt.toml`, `src/main.kr`, `.gitignore`) |
| `kryptc tree` | Print the resolved local package graph |
| `kryptc lock` | Record the graph in `krypt.lock` |
| `kryptc <command> [file.kr] --locked` | Require a matching package graph for `check`, `emit-c`, `build`, `run` or `test` |
| `kryptc check [file.kr]` | Type-checks and borrow-checks `<file.kr>` (or `krypt.toml` entry if omitted) |
| `kryptc emit-c [file.kr] [-o out.c]` | Prints or writes the generated ISO C99 source code |
| `kryptc build [file.kr] [-o out]` | Compiles to a native executable via `gcc` (linking `krypt.toml` libs/flags) |
| `kryptc run [file.kr]` | Compiles to a temporary native binary and runs it immediately |
| `kryptc test [file.kr]` | Compiles and runs all `@test` functions in the file/project |
| `kryptc fmt [file.kr] [--check]` | Formats `.kr` files (4-space indent + spacing); `--check` exits `1` if unformatted |
| `kryptc lsp` | Starts the built-in Language Server Protocol server over `stdin`/`stdout` |
| `kryptc --version` (`-V`) | Prints the installed `kryptc` version |

During compiler development inside the repository, invoke commands through Cargo with `--`:

```bash
cargo run --locked -- run examples/v02_showcase.kr
cargo run --locked -- check examples/ownership.kr
cargo run --locked -- test examples/hashmap_and_tests.kr
cargo run --locked -- fmt --check examples/dyn_traits.kr
```

---

## 3. Getting Started: Hello, World!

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

Run [tickets.kr](examples/guide/tickets.kr) with `kryptc run examples/guide/tickets.kr` from the repository root.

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

---

## 4. Syntax & Lexical Rules

### Indentation & Blocks

Krypt uses Python-style significant indentation rather than curly braces `{}`:

- **Colons start blocks**: Any `def`, `struct`, `enum`, `trait`, `impl`, `if`, `elif`, `else`, `while`, `for`, `match`, `case`, `extern "C"`, or `unsafe` header ends with `:` followed by a newline and an indented body.
- **Spaces only**: Use spaces consistently (**4 spaces** per level is standard, and enforced by `kryptc fmt`). **Tab characters are rejected** by the lexer to eliminate hidden indentation mismatches.
- **Matching dedents**: Every dedent must return to an exact enclosing indentation level.
- **Comments and blank lines**: Ignored by indentation tracking.
- **Implicit line continuation**: Inside `(...)` and `[...]`, newlines and indentation are ignored so long function signatures, vector literals, or chained calls can span multiple lines cleanly:

```krypt
def create_point(
    x: f64,
    y: f64,
) -> Point:
    return Point(
        x: x,
        y: y,
    )
```

### Comments

Single-line comments begin with `#` and run until the end of the line:

```krypt
# Top-level comment
let port = 8080  # Inline comment
```

### Literals & String Escapes

| Kind | Examples | Default Inferred Type |
|------|----------|-----------------------|
| Decimal integer | `0`, `42`, `1_000_000` | `i64` (or adapts to annotated integer type) |
| Hex / Binary integer | `0xFF`, `0xDEAD_BEEF`, `0b1010_0101` | `i64` (or adapts to annotated integer type) |
| Floating-point | `3.14`, `0.5`, `1_000.25` | `f64` (or adapts to `f32` when annotated) |
| Boolean | `true`, `false` | `bool` |
| String slice | `"hello\nworld"`, `"quote: \""` | `str` |
| Unit | `()` | `()` |

Supported escape sequences inside `"..."` string literals: `\n` (newline), `\r` (carriage return), `\t` (tab), `\\` (backslash), `\"` (double quote), and `\0` (null byte).

### Reserved Keywords

```text
def     fn      let     mut     struct  enum    trait   impl
dyn     self    match   case    if      elif    else    while
for     in      break   continue return and     or      not
true    false   as      unsafe  extern  import
```

---

## 5. Variables, Mutability, and Types

### Variables: `let` (Immutable) vs `let mut` (Mutable)

Bindings are **immutable by default**. This prevents accidental state modification and makes code easier to reason about:

```krypt
def main():
    let max_retries = 3          # Immutable i64 (inferred)
    let timeout: f64 = 2.5       # Explicit type annotation
    let small: i32 = 100         # Adapts literal 100 to i32

    let mut attempts = 0         # Mutable binding
    attempts += 1
    println("attempts = {}/{}", attempts, max_retries)
```

Trying to assign to an immutable `let` binding fails at compile time with an actionable hint:

```text
error: cannot assign to immutable variable 'max_retries'
  help: declare it with 'let mut max_retries'
```

### Type Inference

- Local `let` variables infer their type from their initializer (`let count = 10` -> `i64`, `let name = String.from("Krypt")` -> `String`).
- Type annotations are **required** on function parameters (`x: i64`), struct/enum fields, and whenever an initializer is ambiguous on its own (such as empty `Vec`: `let mut xs: Vec[i64] = []`, `HashMap.new()`, or `None` outside a `-> Option[T]` return).

### Complete Type Reference

Every type in Krypt falls into one of two ownership categories: **`Copy`** (duplicating the value is a cheap bitwise copy) or **`Move`** (assigning or passing by value transfers ownership).

| Type | Meaning | C99 Representation | Copy? |
|------|---------|--------------------|-------|
| `i8`, `i16`, `i32`, `i64`, `isize` | Signed integers (`i64` = default) | `int8_t` .. `int64_t`, `ptrdiff_t` | Yes |
| `u8`, `u16`, `u32`, `u64`, `usize` | Unsigned integers | `uint8_t` .. `uint64_t`, `size_t` | Yes |
| `f32`, `f64` | IEEE-754 floats (`f64` = default) | `float`, `double` | Yes |
| `bool` | Boolean (`true` / `false`) | `bool` | Yes |
| `str` | Immutable string slice/literal | `const char*` | Yes |
| `String` | Owned heap-allocated UTF-8 string | `KryptString` | **No** (Moves) |
| `()` | Unit (void / empty tuple) | `void` | Yes |
| `&T` | Shared immutable reference | `const T*` | Yes |
| `&mut T` | Exclusive mutable reference | `T*` | **No** (Moves) |
| `*T`, `*mut T` | Raw pointers (deref requires `unsafe:`) | `const T*`, `T*` | Yes |
| `Vec[T]` | Growable heap-allocated array | `Vec_...` | **No** (Moves) |
| `&[T]` | Borrowed read-only slice view | `Slice_...` | Yes |
| `Box[T]` | Owned single-value heap pointer | `T*` | **No** (Moves) |
| `HashMap[K, V]` | Open-addressed hash table | `HashMap_...` | **No** (Moves) |
| `fn(A, B) -> R` | First-class function / closure | `{ call, env }` fat struct | Yes |
| `&dyn Trait`, `&mut dyn Trait` | Trait object fat pointer | `{ data*, vtable* }` | Yes (`&`) / No (`&mut`) |
| `Option[T]` | Optional (`Some(v)` / `None`) | Tagged struct | If `T` is `Copy` |
| `Result[T, E]` | Outcome (`Ok(v)` / `Err(e)`) | Tagged union | If `T` and `E` are `Copy` |
| `struct` / `enum` | User-defined product/sum types | C `struct` / tagged `struct` | **No** (Moves) |

---

## 6. Operators & Type Casting

### Operator Precedence (Lowest to Highest)

| Precedence | Operators | Description |
|------------|-----------|-------------|
| 1 (lowest) | `or` | Short-circuiting logical OR |
| 2 | `and` | Short-circuiting logical AND |
| 3 | `==`, `!=`, `<`, `<=`, `>`, `>=` | Equality & ordering comparisons |
| 4 | `+`, `-` | Addition, subtraction |
| 5 | `*`, `/`, `%` | Multiplication, division, remainder |
| 6 | `as` | Explicit type conversion |
| 7 | `-x`, `not x`, `&x`, `&mut x`, `*x` | Unary negation, logical NOT, borrow, deref |
| 8 (highest) | `f(...)`, `a.b`, `a.m(...)`, `arr[i]`, `expr?` | Calls, fields, methods, indexing, `?` |

> **Python-style logic:** Use `and`, `or`, and `not` instead of `&&`, `||`, and `!`. Logical operators require `bool` operands.

Precedence controls grouping. If two function arguments have side effects that must happen in order, evaluate them in separate `let` statements before the call. The C backend does not guarantee left-to-right argument evaluation. Boolean `and` and `or` do short-circuit, so `count != 0 and total / count > 2` skips the division when `count` is zero.

### Explicit Type Casting (`as`)

Krypt **never** silently converts between numeric types (like `i32` -> `i64` or `i64` -> `f64`). Always make conversions explicit with `as`:

```krypt
def average(sum: i64, count: i64) -> f64:
    return (sum as f64) / (count as f64)

def main():
    let a: i32 = 25
    let b: i64 = a as i64
    let flag: i64 = true as i64  # bool -> integer (1 or 0)
    println("avg = {}, flag = {}", average(b, 4), flag)
```

### Compound Assignment

Mutable variables, struct fields, indexed `Vec` slots, and dereferenced `&mut` / `*mut` pointers support `=`, `+=`, `-=`, `*=`, and `/=`:

```krypt
let mut score = 10
score += 5
score *= 2
```

---

## 7. Functions

Declare functions with `def`. Parameters require explicit types; return types follow `->` (omit `-> Type` when the function returns `()`).

```krypt
def square(n: i64) -> i64:
    return n * n

def greet(name: str):
    println("Hello, {}!", name)
```

### Recursion & Definition Order

Functions can be defined in any order inside a file and can call each other recursively. Krypt scans all top-level `struct`, `enum`, `trait`, `impl`, and `def` signatures before checking function bodies.

```krypt
def main():
    println("fib(8) = {}", fib(8))

def fib(n: i64) -> i64:
    if n <= 1:
        return n
    return fib(n - 1) + fib(n - 2)
```

### Mutable Parameters

Parameters are immutable bindings inside the function body unless prefixed with `mut`. Note that `mut x: i64` mutates the local copy inside the function—to mutate a caller's variable in place, pass `&mut T` (covered in Chapter 12).

```krypt
def clamp_non_neg(mut n: i64) -> i64:
    if n < 0:
        n = 0
    return n
```

### Return Path Checking

If a function declares `-> Type` (anything other than `()`), Krypt verifies that **every** control-flow path ends in a `return` (or diverges). Missing a return in an `else` branch produces a compile-time error.

---

## 8. Control Flow

### `if` / `elif` / `else`

Conditions must evaluate strictly to `bool` (integers and strings are **not** implicitly truthy):

```krypt
def grade(score: i64) -> str:
    if score >= 90:
        return "A"
    elif score >= 80:
        return "B"
    elif score >= 70:
        return "C"
    else:
        return "F"
```

### `while` Loops

Repeat a block while a `bool` condition holds:

```krypt
let mut n = 1
while n < 100:
    n *= 2
println("first power >= 100 is {}", n)
```

### `for` Loops (Ranges & Collections)

Iterate over integer ranges (`start..end` exclusive, `start..=end` inclusive) or directly over `Vec[T]` and `&[T]` elements:

```krypt
# Exclusive range: 0, 1, 2, 3, 4
for i in 0..5:
    println("index = {}", i)

# Inclusive range: 1, 2, 3, 4, 5
for i in 1..=5:
    println("step = {}", i)

# Collection iteration
let primes = [2, 3, 5, 7]
for p in primes:
    println("prime = {}", p)
```

### `break` and `continue`

Both `while` and `for` loops support `break` (exit loop immediately) and `continue` (skip to next iteration). Krypt automatically cleans up any loop-local owned values before jumping.

### Skipping bad readings and stopping at a marker

Suppose a device sends positive measurements, a negative number for a failed reading and zero to end the sample. The value after zero belongs to the next sample. Here is how to process only the first sample.

Run [readings.kr](examples/guide/readings.kr) with `kryptc run examples/guide/readings.kr` from the repository root.

```krypt
def main():
    let readings = [12, -1, 18, 0, 99]
    let mut total = 0
    let mut count = 0

    for value in readings:
        if value == 0:
            break
        if value < 0:
            continue
        total += value
        count += 1

    if count == 0:
        println("No readings")
    else:
        println("count = {}, mean = {}", count, (total as f64) / (count as f64))
```

Expected output

```text
count = 2, mean = 15
```

| Value | Action | Running total | Accepted readings |
|---|---|---:|---:|
| 12 | Add the first reading | 12 | 1 |
| -1 | Skip the rest of this iteration | 12 | 1 |
| 18 | Add the next reading | 30 | 2 |
| 0 | Exit the loop | 30 | 2 |
| 99 | Never visited | 30 | 2 |

The guard keeps the denominator nonzero. Converting the operands to `f64` before division preserves a fractional mean. Try `[12, 19, 0]` for a mean of `15.5`, then `[-1, 0]` for the empty case.

---

## 9. Structs & Enums

### Structs (Product Types)

Define a `struct` to group related fields. Construct instances using **parentheses with named field arguments**: `StructName(field: val, ...)`:

```krypt
struct User:
    name: String
    age: i64
    active: bool

def birthday(u: &mut User):
    u.age += 1

def main():
    let mut alice = User(name: String.from("Alice"), age: 29, active: true)
    birthday(&mut alice)
    println("age = {}", alice.age)
```

> **Note:** Structs are **move types** by default. Pass `&User` when reading or `&mut User` when modifying fields so the caller keeps ownership. Accessing fields through `&User` or `&mut User` (`u.age`, `u.name.as_str()`) auto-dereferences cleanly without moving owned fields—moving a non-`Copy` field directly by value (`return u.name`) is rejected at compile time.

### Enums (Tagged Unions / Algebraic Data Types)

Enums let a value be one of several distinct variants, optionally carrying typed payload fields:

```krypt
enum Event:
    Start
    Resize(i64, i64)
    Message(String)

def main():
    let e1 = Event.Start
    let e2 = Resize(1920, 1080)          # Unqualified variant constructor
    let e3 = Event.Message(String.from("ready"))
```

Payload-free variants can be written as `Event.Start` (or unqualified inside `match`), and tuple variants can be constructed either as `Event.Resize(w, h)` or `Resize(w, h)`.

---

## 10. Pattern Matching (`match`)

`match` branches cleanly on enum variants, `Option[T]`, `Result[T, E]`, integers, booleans, and strings:

```krypt
enum Command:
    Quit
    Move(i64, i64)
    Echo(str)

def run_cmd(cmd: &Command):
    match cmd:
        case Quit:
            println("Shutting down")
        case Move(x, y):
            println("Moving to ({}, {})", x, y)
        case Echo(text):
            println("Echo: {}", text)
```

### Supported `case` Patterns

| Pattern Kind | Syntax Example | Matches |
|--------------|----------------|---------|
| Variant destructuring | `case Move(x, y):`, `case Some(v):`, `case Err(e):` | Variants carrying payloads |
| Unit variant | `case Quit:`, `case None:` | Payload-free variants |
| Literal | `case 0:`, `case true:`, `case "help":` | Exact integer, bool, or `str` values |
| Variable binding | `case code:` | Matches anything and binds value to `code` |
| Wildcard | `case _:` | Matches anything without binding |

### Key Behavior: `match` Borrows Variables

Matching on a variable **borrows** it rather than moving it, so non-`Copy` structs or enums remain valid after the `match` block (if payload bindings are copied or borrowed as references):

```krypt
let msg: Result[i64, str] = Ok(42)
match msg:
    case Ok(n):
        println("Got {}", n)
    case Err(e):
        println("Failed: {}", e)
```

### Following a message through a retry

A queued message has no server ID yet. A successful send has an ID, and a failed send has a reason. An enum lets each state carry exactly the information the display function needs.

Run [delivery.kr](examples/guide/delivery.kr) with `kryptc run examples/guide/delivery.kr` from the repository root.

```krypt
enum Delivery:
    Queued
    Sent(i64)
    Failed(str)

def describe(state: &Delivery):
    match state:
        case Queued:
            println("Waiting to send")
        case Sent(id):
            println("Sent message {}", id)
        case Failed(reason):
            println("Retry because {}", reason)

def main():
    let mut state = Delivery.Queued
    describe(&state)
    state = Delivery.Failed("offline")
    describe(&state)
    state = Delivery.Sent(42)
    describe(&state)
```

Expected output

```text
Waiting to send
Retry because offline
Sent message 42
```

`case Sent(id)` introduces an integer for that arm. `case Failed(reason)` introduces a string view. Neither binding is available in the other arm. This keeps the display code from reading a server ID while a message is still queued.

`describe` accepts a shared reference. The caller keeps ownership and can replace the state after each call because the temporary borrow ends when the call returns. The three assignments simulate a retry without a network connection.

---

## 11. Error Handling & Nullability (`Option` & `Result`)

Krypt has **no `null` pointer** and **no exceptions**. Absence of a value and recoverable errors are modeled directly in the type system:

- **`Option[T]`**: Either `Some(value)` or `None`.
- **`Result[T, E]`**: Either `Ok(value)` or `Err(error)`.

### Using `Option[T]`

```krypt
def find_even(nums: &[i64]) -> Option[i64]:
    for n in nums:
        if n % 2 == 0:
            return Some(n)
    return None

def main():
    let data = [1, 3, 7, 8, 9]
    match find_even(&data):
        case Some(val):
            println("First even = {}", val)
        case None:
            println("No even number found")
```

> **Tip:** If you assign `None` directly to a variable without context, add a type annotation so Krypt knows `T`:
> `let mut cached: Option[i64] = None`

### Using `Result[T, E]`

```krypt
def parse_port(n: i64) -> Result[i64, str]:
    if n < 1 or n > 65535:
        return Err("port must be between 1 and 65535")
    return Ok(n)

def main():
    match parse_port(8080):
        case Ok(port):
            println("Listening on {}", port)
        case Err(msg):
            println("Invalid port: {}", msg)
```

> **Shortcut:** Inside functions returning `Result` or `Option`, use the postfix `?` operator (Chapter 20) instead of writing verbose `match` boilerplate for every step.

### Convenience Methods (`Option` & `Result`)

For quick branching or Copy fallbacks without a full `match`:

- On `Option[T]`: `.is_some() -> bool`, `.is_none() -> bool`, `.unwrap_or(default: T) -> T` (for `Copy` inner types)
- On `Result[T, E]`: `.is_ok() -> bool`, `.is_err() -> bool`, `.unwrap_or(default: T) -> T` (for `Copy` `Ok` types)
- String equality (`==` / `!=`) works directly across `str`, `String`, `&String`, and `&str`, and unit-only enums also compare directly with `==` / `!=`.

### Propagating a failure and handling it at the call site

A list with 21 items and a page size of 10 needs three pages. An empty list needs zero pages. A page size of zero makes the request invalid. Returning `Result[i64, str]` keeps a valid count of zero distinct from an error.

Run [pages.kr](examples/guide/pages.kr) with `kryptc run examples/guide/pages.kr` from the repository root.

```krypt
def positive(n: i64) -> Result[i64, str]:
    if n <= 0:
        return Err("page size must be positive")
    return Ok(n)

def page_count(items: i64, size: i64) -> Result[i64, str]:
    let width = positive(size)?
    if items < 0:
        return Err("item count cannot be negative")
    let full = items / width
    if items % width == 0:
        return Ok(full)
    return Ok(full + 1)

@test
def test_pages():
    assert(page_count(0, 10).unwrap_or(-1) == 0, "empty")
    assert(page_count(20, 10).unwrap_or(-1) == 2, "exact")
    assert(page_count(21, 10).unwrap_or(-1) == 3, "partial")
    assert(page_count(21, 0).is_err(), "zero width")
    assert(page_count(-1, 10).is_err(), "negative count")

def main():
    for size in [10, 0]:
        match page_count(21, size):
            case Ok(n):
                println("{} pages", n)
            case Err(msg):
                println("{}", msg)
```

Expected output

```text
3 pages
page size must be positive
```

For `size = 10`, the `?` extracts the value from `Ok(10)`. Integer division gives two full pages and the remainder adds one more. For `size = 0`, `positive` returns `Err`. The `?` returns that error from `page_count` before either division or remainder runs.

The caller chooses how to respond. Here `main` prints the error and continues. Run `kryptc test examples/guide/pages.kr` to check empty input, exact and partial pages, and two invalid requests. The tests use `-1` as a fallback because a successful page count can never be negative.

---

## 12. Ownership, Borrowing & Memory Management

Use three rules to decide when a value can be read, changed or passed to another function.


1. **Every owned value has one owner.** Assigning or passing a non-`Copy` value moves ownership to the new binding, and the old binding can no longer be used.
2. **You can have either many immutable readers (`&T`) OR one mutable writer (`&mut T`), never both at the same time.**
3. **References cannot outlive the value they point to** (you cannot return `&local` from a function).

### 1. Move Semantics vs `Copy`

Numbers, `bool`, `str`, shared references, slices, raw pointers and `Var` handles are `Copy`. Assigning `let y = x` leaves `x` usable. Copying a view still borrows the same storage. `Option[T]` is `Copy` when `T` is `Copy`. `Result[T, E]` requires both payload types to be `Copy`.

Owned containers, `String`, `Tensor`, `Tape`, user-defined structs and enums, and `&mut T` move when assigned or passed by value.

```krypt
# BROKEN: 's' is moved into 'consume', then used afterward
def consume(s: String):
    println("{}", s)

def bad():
    let s = String.from("hello")
    consume(s)
    # println("{}", s)  # ERROR: use of moved value 's'
```

There are **two ways to fix** this depending on what you want:

- **Option 1 — Borrow with `&s` (Zero copy, preferred):**
  ```krypt
  def inspect(s: &String):
      println("{}", s)

  def good_borrow():
      let s = String.from("hello")
      inspect(&s)       # Borrows s without moving it
      println("{}", s)  # Still valid!
  ```
- **Option 2 — Duplicate with `.clone()` (Independent copy):**
  ```krypt
  def good_clone():
      let s = String.from("hello")
      let copy = s.clone()
      consume(s)
      println("{}", copy)  # Independent owner, still valid!
  ```

If a `let mut` variable has been moved, assigning a brand-new value to it restores ownership:

```krypt
let mut name = String.from("first")
consume(name)
name = String.from("second")  # Ownership restored!
println("{}", name)
```

### 2. Borrowing: Shared (`&T`) vs Exclusive (`&mut T`)

Think of `&T` like a **read lock** and `&mut T` like an **exclusive write lock**:

- **Multiple `&T` allowed**: Any number of shared borrows can exist simultaneously while the owner is read-only.
- **Exclusive `&mut T`**: Requires `let mut`. Only one `&mut T` borrow can exist at a time, and you cannot read, write, move, or take `&T` on the owner while that `&mut` binding is alive.

```krypt
# BROKEN: conflicting &mut and & borrows active in the same scope
def bad_alias():
    let mut s = String.from("hi")
    let r1 = &s
    # let r2 = &mut s   # ERROR: cannot borrow 's' as mutable while borrowed
    println("{}", r1)
```

Scope-based borrowing resolves cleanly when borrows are in sequential scopes or temporary call arguments:

```krypt
def push_bang(s: &mut String):
    s.push_str("!")

def main():
    let mut s = String.from("Krypt")
    push_bang(&mut s)     # Temporary &mut borrow ends right after the call!
    println("{}", s)      # Safe to read again
    push_bang(&mut s)     # Safe to mutably borrow again
```

### 3. Borrowing & Mutating Struct Fields

When you hold a reference (`&User`, `&mut User`) or an owned struct, **calling methods on a non-`Copy` field** (such as `.as_str()`, `.len()`, `.clone()`) or passing **`&user.name`** borrows the field in place without moving it:

```krypt
struct User:
    name: String

impl User:
    def display(&self):
        println("{}", self.name.as_str())  # Borrowed read: does NOT move self.name

    def duplicate_name(&self) -> String:
        return self.name.clone()           # Clones out of &self without moving

    def shout(&mut self):
        self.name.push_str("!")            # Allowed because &mut self is mutable
```

Krypt enforces two strict rules on struct fields:

- **No moving non-`Copy` fields out by value**: Writing `return user.name` or `let s = user.name` fails with `cannot move non-Copy field 'name' out of struct 'User'`. Use `user.name.clone()` or borrow with `&user.name` / `.as_str()`.
- **Mutability propagates from the root**: Calling a mutable method like `user.name.push_str("!")` (or taking `&mut user.name`) is allowed only when `user` is `&mut User` or an unborrowed `let mut user`—attempting it through `user: &User` or an immutable `let user` is rejected at compile time.

### 4. Moves in branches and loops

A binding must be available on every path that reaches its next use. If one branch consumes a string and the other keeps it, a later read fails. A branch that returns immediately has no path to the later read.

A loop can reach the same call twice. In this example, the first iteration consumes `message`. The second iteration needs a fresh value. Assign the replacement before `continue` so every path back to the call restores ownership.

```krypt
def consume(message: String):
    println("{}", message)

def main():
    let mut message = String.from("first")
    for i in 0..2:
        consume(message)
        message = String.from("next")
        if i == 0:
            continue
    println("remaining = {}", message)
```

This prints `first`, `next` and `remaining = next`. Remove the assignment to reproduce the move error. If `consume` only needs to inspect the text, accept `&String` and call `consume(&message)` instead.

| Path | Ownership consequence |
|---|---|
| Fallthrough or `continue` | The next iteration sees the current move state. |
| `break` | A move before the break reaches code after the loop. |
| Zero iterations | A replacement inside the body alone cannot restore a value moved before the loop. |
| `return` or failed `?` | The function exits and drops its remaining owned values. |

### 5. Returning references

A function cannot return a reference to its local stack storage. For example, this fails to compile.

```krypt
def bad_ref() -> &i64:
    let x = 42
    return &x   # ERROR: cannot return a reference that may borrow a local variable
```

Instead, return the owned value directly (`def good() -> i64: return 42`).

A shared reference or slice passed by the caller can be forwarded through local aliases. A borrow of a local value still expires on return. For example, `let view = name.as_str()` cannot be returned when `name` is a local owned string. When the checker cannot establish a return origin, it may reject the program. Use an owned value for such results.

```krypt
def forward(x: &i64) -> &i64:
    let alias = x
    return alias
```

Borrowing a vector through `.at()` or `.as_slice()` keeps it borrowed in the binding's scope. Shadowing a reference does not release that scope's loan. This protects aliases that still refer to the original value.

A slice declared with `let view: &[i64] = &xs` keeps `xs` borrowed until the binding leaves scope. Use a nested block when you need to modify the vector afterward.

### 6. Deterministic RAII Drop

When any block exits (normally, or via `return`, `break`, `continue`, or `?`), Krypt emits `drop` calls in reverse declaration order for all still-owned variables (`String`, `Vec[T]`, `Box[T]`, `HashMap[K, V]`, and structs/enums containing them). Generated C uses live flags to skip bindings whose values have moved. An immediate process exit after a runtime panic can bypass normal scope cleanup.

### 7. Finding the next task without moving its title

A task owns its title. To pick the highest priority task and keep the whole queue, pass a read-only slice to a search function. Returning an optional index lets the caller decide how long to borrow the selected task.

Run [task_queue.kr](examples/guide/task_queue.kr) with `kryptc run examples/guide/task_queue.kr` from the repository root.

```krypt
struct Task:
    title: String
    priority: i64

def next_task(tasks: &[Task]) -> Option[i64]:
    if tasks.len() == 0:
        return None
    let mut best = 0
    for i in 1..tasks.len():
        let candidate = tasks.at(i)
        let current = tasks.at(best)
        if candidate.priority > current.priority:
            best = i
    return Some(best)

def main():
    let mut tasks: Vec[Task] = Vec.new()
    tasks.push(Task(title: String.from("Write docs"), priority: 2))
    tasks.push(Task(title: String.from("Fix build"), priority: 5))
    match next_task(&tasks):
        case Some(index):
            let task = tasks.at(index)
            println("Next = {}", task.title.as_str())
        case None:
            println("Queue empty")
    tasks.push(Task(title: String.from("Run tests"), priority: 5))
    println("Queued = {}", tasks.len())
```

Expected output

```text
Next = Fix build
Queued = 3
```

1. The empty check returns `None` before the first access. For a nonempty queue, index zero is a valid starting choice.
2. Each call to `.at()` borrows a task. Comparing the integer priorities leaves both owned titles in the vector. Using `>` keeps the earlier task when priorities tie.
3. The `Some` arm borrows the winning task long enough to print its title. That borrow ends at the end of the arm. The following `push` can then grow the vector.

An index is a position. Removing or reordering tasks can change which task occupies it. If the queue changes before you use the result, search again or store a persistent task ID. To test the empty case, remove the first two calls to `push` and leave the final one in place.

---

## 13. Strings & Built-in Functions

### Choosing Between `str` and `String`

| Type | Ownership | Backing Memory | Best For |
|------|-----------|----------------|----------|
| `str` | `Copy` (immutable slice) | Static literal or borrowed C string | String constants, function params that only inspect text, error messages |
| `String` | Owned (`Move`, heap-allocated) | Growable `KryptString` buffer | Building/concatenating strings, returning newly allocated text from functions, file contents |

**Rule of thumb:** Take `str` or `&String` in read-only functions (`def log(msg: str):`), and construct or return `String` when text is loaded at runtime or mutated.

### Converting Between `str` and `String`

```krypt
let literal: str = "Krypt"
let mut owned: String = String.from(literal)  # str -> String (heap copy)
owned.push_str(" Language")

let view: str = owned.as_str()                # String -> str (borrowed view)
println("{} (len={})", view, owned.len())
```

### Appending a string to itself

In v1.0.0, the suffix passed to `push_str` can come from the destination itself. Save this program as `repeat.kr` and run `kryptc run repeat.kr`.

```krypt
def main():
    let mut word = String.from("kr")
    word.push_str(word.as_str())
    println("{} ({} bytes)", word.as_str(), word.len())
```

The output is `krkr (4 bytes)`. The first `as_str()` supplies the text to append. If the buffer needs to grow, the runtime copies both parts before releasing the old storage. If the buffer has room, it handles the overlapping copy in place.

The second `as_str()` reads the updated buffer. A view does not own a snapshot. To preserve the original text across a mutation, make an independent copy with `let original = word.clone()` before appending. Lengths count bytes, so a UTF-8 character can contribute more than one byte.

### Complete `String` & `str` Method Reference

| Call | Receiver | Return Type | Description |
|------|----------|-------------|-------------|
| `String.from(s: str)` | Static | `String` | Allocates an owned `String` from a `str` literal |
| `s.len()` | `str`, `&str`, `String`, `&String` | `i64` | Returns byte length |
| `s.as_str()` | `String`, `&String` | `str` | Returns a read-only `str` view |
| `s.clone()` | `String`, `&String` | `String` | Allocates an independent deep copy |
| `s.push_str(suffix: str)` | `mut String`, `&mut String` | `()` | Appends `suffix` in place |
| `s.contains(sub)` | `str`, `String`, `&str`, `&String` | `bool` | Checks if substring `sub` is present |
| `s.starts_with(prefix)` | `str`, `String`, `&str`, `&String` | `bool` | Checks leading prefix |
| `s.ends_with(suffix)` | `str`, `String`, `&str`, `&String` | `bool` | Checks trailing suffix |
| `s.trim()` | `str`, `String`, `&str`, `&String` | `String` | Returns a new `String` with ASCII whitespace trimmed |
| `s.split(delim)` | `str`, `String`, `&str`, `&String` | `Vec[String]` | Splits `s` by non-empty delimiter into owned strings |

### Built-in Console & Assertion Functions

- **`print(...)` / `println(...)`**:
  - `println()` prints an empty newline.
  - `println(val)` prints any primitive, `str`, or `String`.
  - `println("x={}, y={}", x, y)` substitutes `{}` placeholders left-to-right.
- **`assert(cond: bool, msg: str)`**:
  Checks `cond` at runtime; if `false`, prints `assertion failed: <msg>` to `stderr` and aborts with exit status `1`. Used both in normal code and inside `@test` functions.

---

## 14. Compiler Diagnostics & Common Errors

Source diagnostics include a file, line, column and source span. The CLI counts lines and Unicode scalar values from one. Editors using `kryptc lsp` count lines and UTF-16 code units from zero. An emoji can occupy one CLI column and two editor units. For a lexical error (`K0100`), v1.0.0 highlights the complete unexpected character or escape, including an invalid escape such as `\λ`.

In a loop the move and its later use can point to the same line. For example, this call consumes `s` during the first iteration.

```krypt
def consume(s: String):
    println("{}", s)

def demonstrate_error():
    let s = String.from("owned")
    for i in 0..2:
        consume(s)
```

Running `kryptc check bad.kr` on that file produces the following diagnostic.

```text
error: use of moved value 's' (moved on a reachable path at line 7) [K0301]
  --> bad.kr:7:17
  |
7 |         consume(s)
  |                 ^
  help: borrow the value or reinitialize it before this use on every path, including later iterations
```

For read-only access, change the parameter to `s: &String` and pass `&s`. For a consuming function, create a new `String` on each iteration.

### Troubleshooting Guide

| Error Message Pattern | Cause | How to Fix |
|-----------------------|-------|------------|
| `standard module 'std.stats' is not imported` | Another file imported the package | Add `import std.stats` in the file containing the call |
| `cannot return a reference that may borrow a local variable` | A result might outlive the owner | Return the owned value or a view derived from a borrowed parameter |
| `cannot assign a capturing closure` | The destination may outlive the captured environment | Keep the closure in its original binding or pass a named function |
| `tabs are not allowed in indentation` | Mixed tab and space indentation | Replace tabs with 4 spaces (or configure your editor to insert spaces) |
| `type mismatch: expected 'i64', found 'i32'` | Implicit numeric widening is disallowed | Cast explicitly with `val as i64` |
| `cannot assign to immutable variable 'x'` | Reassigning or mutating a `let` variable | Declare `let mut x = ...` |
| `use of moved value 'x'` | Using a non-`Copy` variable after moving it | Borrow with `&x`, clone with `x.clone()`, or take `&T` in the callee |
| `cannot borrow 'x' as mutable because it is already borrowed` | Active `&x` and `&mut x` overlap | End the scope of the shared binding before taking `&mut x` |
| `cannot move non-Copy field 'f' out of struct 'S'` | Tried to move/copy a non-`Copy` field (`String`, `Vec`, `struct`) by value | Call `.clone()`, borrow `&s.f`, or call borrowing methods like `.as_str()` |
| `cannot mutate '...' through immutable reference` | Called a `&mut` method on a `&T` parameter or immutable variable | Accept `&mut T` or declare the owner with `let mut` |
| `function '...' must return '...' on all control-flow paths` | One `if`/`match` branch omits `return` | Ensure every path returns a matching value |
| `requires an 'unsafe:' block` | Dereferencing `*T`/`*mut T` or calling `extern "C"` | Wrap the low-level operation inside `unsafe:` |

---

## 15. Methods & `impl` Blocks

Use `impl TypeName:` to attach **associated functions** (constructors/factories) and **methods** to any `struct`, `enum`, or primitive type.

### The Four Method Forms

```krypt
struct BankAccount:
    owner: str
    balance: i64

impl BankAccount:
    # 1. Associated function (called as BankAccount.open(...))
    def open(owner: str, deposit: i64) -> BankAccount:
        return BankAccount(owner: owner, balance: deposit)

    # 2. Shared borrow receiver (read-only)
    def balance(&self) -> i64:
        return self.balance

    # 3. Mutable borrow receiver (mutates in place)
    def deposit(&mut self, amount: i64):
        self.balance += amount

    # 4. By-value receiver (consumes / moves self if non-Copy)
    def close(self) -> i64:
        return self.balance

def main():
    let mut acct = BankAccount.open("Aakib", 500)
    acct.deposit(250)
    println("balance = {}", acct.balance())
    let final_cash = acct.close()
    println("closed with {}", final_cash)
```

Inside `impl` and `trait`, the keyword `Self` refers to the implementing type (for example `def clone(&self) -> Self`).

---

## 16. Collections & Memory Primitives (`Vec`, `&[T]`, `Box`, `HashMap`)

### `Vec[T]` — Growable Dynamic Arrays

Create vectors using literals `[1, 2, 3]`, explicit `Vec[T].new()`, or `Vec.new()` (with an annotation):

```krypt
def main():
    let mut nums = [10, 20, 30]
    nums.push(40)
    nums[0] = 5                  # Bounds-checked index write
    println("len = {}, first = {}", nums.len(), nums[0])

    match nums.pop():            # Removes and returns Option[i64]
        case Some(last):
            println("popped {}", last)
        case None:
            println("empty")

    let maybe = nums.get(1)      # Safe bounds-checked lookup -> Option[i64]
    let borrowed = nums.at(1)    # Returns &T (works even when T is non-Copy like String!)
```

### Sorting a vector in place

Bubble sort is a small example of why a function might need `&mut Vec[i64]`. The caller owns the vector. During the call, the sorter has exclusive access to swap neighboring values. After the call, the caller reads the same vector in sorted order.

Run [bubble_sort.kr](examples/guide/bubble_sort.kr) with `kryptc run examples/guide/bubble_sort.kr` from the repository root.

```krypt
def bubble_sort(values: &mut Vec[i64]):
    let mut end = values.len()
    while end > 1:
        let mut changed = false
        for i in 1..end:
            let left = values[i - 1]
            let right = values[i]
            if left > right:
                values[i - 1] = right
                values[i] = left
                changed = true
        if not changed:
            break
        end -= 1

@test
def test_sort():
    let mut empty: Vec[i64] = Vec.new()
    bubble_sort(&mut empty)
    assert(empty.len() == 0, "empty input")
    let mut data = [3, -1, 3, 0]
    bubble_sort(&mut data)
    assert(data[0] == -1 and data[1] == 0, "smallest first")
    assert(data[2] == 3 and data[3] == 3, "keep duplicates")

def main():
    let mut data = [4, 1, 3, 2]
    bubble_sort(&mut data)
    println("{} {} {} {}", data[0], data[1], data[2], data[3])
```

Expected output

```text
1 2 3 4
```

The upper bound of `1..end` is excluded. Starting at one makes `i - 1` a valid left index. Reading both integers into locals before writing either slot preserves the original pair.

| Pass | Values after the pass | What changed |
|---|---|---|
| 1 | `1 3 2 4` | The largest value reached the last slot. |
| 2 | `1 2 3 4` | The next largest reached the slot before it. |
| 3 | `1 2 3 4` | No swaps were needed, so the loop stopped. |

Each pass shortens the unsorted prefix by one. The algorithm needs constant extra storage. The worst case takes quadratic time, while an already sorted vector needs only one scan. The `end > 1` guard skips both empty and single-element inputs. Run `kryptc test examples/guide/bubble_sort.kr` to check empty input, negative values and duplicates.

### Choosing an element access method

| Expression | Result | Element requirement | Out of bounds |
|---|---|---|---|
| `items[i]` as a value | `T` | `Copy` | Runtime error |
| `items.get(i)` | `Option[T]` | `Copy` | `None` |
| `items.at(i)` | `&T` | Any element type | Runtime error |

A `Task` with an owned `String` moves by default. Borrow it with `at` to read the title. If the index comes from user input, check it against `0` and `items.len()` before calling `at`.

```krypt
struct Task:
    title: String

def print_tasks(items: &[Task]):
    for i in 0..items.len():
        let task = items.at(i)
        println("{}", task.title.as_str())

def main():
    let mut tasks: Vec[Task] = Vec.new()
    tasks.push(Task(title: String.from("Check the compiler")))
    print_tasks(&tasks)
    tasks.push(Task(title: String.from("Run the tests")))
    println("tasks = {}", tasks.len())
```

The loan ends when `print_tasks` returns, so the caller can push another task. Borrowing an indexed expression with `&items[i]` can still trigger an index-move diagnostic for a non-`Copy` element. Use `items.at(i)` directly.

### `&[T]` borrowed slices

A slice `&[T]` is a lightweight, non-owning `{ ptr, len }` view over contiguous elements in a `Vec[T]`. Functions taking `&[T]` can read any vector without copying or taking ownership:

```krypt
def sum_slice(xs: &[i64]) -> i64:
    let mut total = 0
    for x in xs:
        total += x
    return total

def main():
    let nums = [1, 2, 3, 4]
    println("sum via & = {}", sum_slice(&nums))
    println("sum via method = {}", sum_slice(nums.as_slice()))
```

### `Box[T]` — Single-Value Heap Allocation

`Box[T]` places a single value on the heap behind a deterministic owned pointer. Its main use case is **recursive data structures** (like linked lists and trees) whose size wouldn't otherwise be finite on the stack:

```krypt
enum List:
    Nil
    Cons(i64, Box[List])

def sum_list(node: &List) -> i64:
    match node:
        case Nil:
            return 0
        case Cons(head, tail):
            return head + sum_list(&*tail)

def main():
    let b = Box.new(99)
    assert(*b == 99, "deref Copy Box value")
    let inner = b.into_inner()   # Unboxes value and frees Box immediately
    println("unboxed = {}", inner)
```

### `HashMap[K, V]` — Fast Key-Value Lookup

`HashMap[K, V]` is an owned open-addressed hash table supporting **integer, `bool`, `str`, and `String`** keys:

```krypt
def main():
    let mut counts: HashMap[String, i64] = HashMap.new()
    counts.insert(String.from("krypt"), 1)
    counts.insert(String.from("rust"), 2)

    # Note: Lookup methods on HashMap[String, V] accept str literals or &String!
    assert(counts.contains_key("krypt"), "has krypt")

    match counts.get("krypt"):
        case Some(n):
            println("krypt count = {}", n)
        case None:
            println("missing")

    let removed = counts.remove("rust")  # Returns Option[V]
    println("remaining len = {}", counts.len())
```

| Method | Signature | Notes |
|--------|-----------|-------|
| `HashMap[K, V].new()` | `() -> HashMap[K, V]` | Creates an empty map (`let mut m: HashMap[K, V] = HashMap.new()` also works) |
| `.insert(k, v)` | `(&mut self, K, V) -> ()` | Inserts or overwrites a key-value pair |
| `.get(k)` | `(&self, K \| str \| &String) -> Option[V]` | Requires `V` to be `Copy` |
| `.contains_key(k)` | `(&self, K \| str \| &String) -> bool` | Checks key membership |
| `.remove(k)` | `(&mut self, K \| str \| &String) -> Option[V]` | Removes key and returns old value if present |
| `.len()` / `.is_empty()` | `(&self) -> i64` / `bool` | Entry count check |

---

## 17. Traits, Generics & Dynamic Dispatch (`dyn Trait`)

### Traits & Static Polymorphism (Generics)

Define shared interfaces with `trait` and implement them for types using `impl TraitName for TypeName:`.

Generic functions (`def f[T: Trait](...)`), structs (`struct Pair[A, B]:`), enums (`enum Either[L, R]:`), and `impl[T]` blocks are **monomorphized** at compile time—`kryptc` generates specialized C code for each concrete type you use, giving zero-overhead static dispatch:

```krypt
trait Summarizable:
    def summary(&self) -> str

struct Article:
    title: str

struct Note:
    body: str

impl Summarizable for Article:
    def summary(&self) -> str:
        return self.title

impl Summarizable for Note:
    def summary(&self) -> str:
        return self.body

def print_item[T: Summarizable](item: &T):
    println("Summary: {}", item.summary())
```

Multiple bounds on one type parameter are joined with `+`, e.g. `def log_pair[T: Printable + Hashable](x: &T):`.

### Generic Structs & Type Inference

```krypt
struct Pair[A, B]:
    first: A
    second: B

impl[A, B] Pair[A, B]:
    def get_first(&self) -> A:
        return self.first

def main():
    let p = Pair(first: 42, second: "answer")
    println("first = {}, second = {}", p.get_first(), p.second)
```

### Dynamic Dispatch (`&dyn Trait` / `&mut dyn Trait`)

Monomorphized `[T: Trait]` works great when every call site knows a single concrete `T`, **but** you cannot store two different struct types (`Server` and `Worker`) in the same `Vec` using static generics alone.

Use a **trait object reference** (`&dyn Trait` or `&mut dyn Trait`) when you want **runtime polymorphism** and heterogeneous collections:

```krypt
trait Describable:
    def describe(&self) -> str

struct Server:
    port: i64

struct Worker:
    id: i64

impl Describable for Server:
    def describe(&self) -> str:
        return "http-server"

impl Describable for Worker:
    def describe(&self) -> str:
        return "bg-worker"

def inspect(item: &dyn Describable):
    println("component: {}", item.describe())

def main():
    let srv = Server(port: 8080)
    let wrk = Worker(id: 1)

    # Coerces &Server and &Worker automatically to &dyn Describable
    inspect(&srv)
    inspect(&wrk)

    # Store mixed concrete types in one Vec!
    let components: Vec[&dyn Describable] = [&srv, &wrk]
    for c in components:
        println("list: {}", c.describe())
```

#### Rules for `dyn Trait`

1. **Always behind a reference**: Write `&dyn Trait` (shared) or `&mut dyn Trait` (exclusive mutable). Bare `dyn Trait` values are rejected at compile time.
2. **Object safety**: Every method in a trait used with `dyn Trait` must take `&self` or `&mut self` and cannot use `Self` in its parameters or return type.
3. **Mutability respected**: You cannot call an `&mut self` trait method on an immutable `&dyn Trait`, and `&T` cannot coerce to `&mut dyn Trait`.
4. **Under the hood**: `&dyn Trait` lowers in C99 to a 2-pointer fat pointer `{ void* data; const VTable_Trait* vtable; }` with zero heap allocation.

---

## 18. Low-Level Systems & C FFI (`unsafe`, Raw Pointers, `extern "C"`)

Krypt gives you full C-level control when writing allocators, OS bindings, or hardware drivers, while keeping unsafe operations explicitly isolated inside **`unsafe:`** blocks (or `unsafe def` functions).

### Safe vs Unsafe Operations

- **Safe**: Creating raw pointers (`&x as *T`, `&mut x as *mut T`) and calling `.is_null()`.
- **Requires `unsafe:`**: Dereferencing `*ptr`, writing `*ptr = value`, pointer arithmetic `ptr.offset(n)`, calling `extern "C"` functions, and calling `unsafe def` functions.

```krypt
extern "C":
    def abs(x: i32) -> i32
    def malloc(size: usize) -> *mut u8
    def free(ptr: *mut u8)

def main():
    let mut n: i32 = -42
    let p: *mut i32 = &mut n as *mut i32

    unsafe:
        *p = abs(*p)
        println("abs = {}", *p)

        let buf: *mut u8 = malloc(16 as usize)
        if not buf.is_null():
            *buf = 65 as u8
            let next_byte: *mut u8 = buf.offset(1)
            *next_byte = 0 as u8
            free(buf)
```

### Writing Safe Abstractions Over `unsafe`

Keep the unsafe block small enough to review. In the example above, the null check handles allocation failure. The 16-byte allocation makes offsets 0 and 1 valid. Both writes happen before the single call to `free`, which receives the original pointer. Neither pointer can be used after that call.

When wrapping a C function, match the target's parameter types and calling convention. Document who owns each buffer and how long the callee may keep it. If a wrapper cannot enforce a precondition, expose that obligation to its caller through an `unsafe def`. The [native interface](runtime/README.md) gives a worked example of returning and releasing a file buffer.

### Linking External C Libraries in `krypt.toml`

If you declare functions from `libm`, `sqlite3`, `SDL2`, or your own `.c`/`.a` library in `extern "C":`, configure `[build]` in `krypt.toml` (`libs = ["m"]`, `cc_flags = ["-O2"]`) and `kryptc build` / `kryptc run` passes `-lm` to `gcc` automatically.

---

## 19. Modules & `krypt.toml` Projects

### Organizing Multi-File Code (`import`)

The following layout illustrates a project with two local modules.

| Path | Purpose |
|---|---|
| `my_app/krypt.toml` | Project manifest |
| `my_app/src/main.kr` | Program entry point |
| `my_app/src/math.kr` | A local module imported as `math` |
| `my_app/src/utils/mod.kr` | A directory module imported as `utils` |

`import` resolves modules relative to the current file's directory or the entry directory, searching `<segment>.kr` or `<segment>/mod.kr`. The last segment of the import path acts as the namespace prefix when calling functions:

```krypt
# src/math.kr
def add(a: i64, b: i64) -> i64:
    return a + b
```

```krypt
# src/main.kr
import math

def main():
    println("sum = {}", math.add(10, 32))
```

### Scaffolding & Configuring a Package (`krypt.toml`)

Create a new project anywhere:

```bash
kryptc init my_app
cd my_app
kryptc run
```

The generated `krypt.toml` has empty build settings. Add libraries and compiler flags here when a project needs them.

```toml
[package]
name = "my_app"
version = "0.1.0"
entry = "src/main.kr"

[build]
libs = []
cc_flags = []
```

Run `kryptc check`, `kryptc build`, `kryptc run` or `kryptc test` from the project directory to use the manifest entry point. Use `kryptc fmt` to format the project.

---

### Local dependencies and reproducible builds

The [packages example](examples/packages/) contains an application and a source library. The application declares the directory of the library relative to its own manifest.

```toml
[dependencies]
calc = "lib/calc"
```

The library's `krypt.toml` declares `name = "calc"` and `entry = "src/lib.kr"` in `[package]`. Its entry exports a function called `twice`.

```krypt
import calc

def main():
    println("{}", calc.twice(21))
```

From the application directory, inspect the resolved dependencies and record them before running.

```bash
kryptc tree
kryptc lock
kryptc run --locked
```

The sample prints `42`. Commit the lockfile and the source directories together. A changed version, path, entry, dependency edge or root build setting requires an explicit lock refresh. The lock records the graph without hashing source files. Pin the source revision separately. Only the root manifest can supply native compiler flags.

### Diagnosing a failed locked build

`check`, `emit-c`, `build`, `run` and `test` accept `--locked`. They leave `krypt.lock` untouched and accept both LF and CRLF line endings. If a build fails with `K0401`, start in the directory containing the application's `krypt.toml`.

1. Run `kryptc tree`. If resolution fails, fix the reported manifest, missing entry, conflicting package name or dependency cycle first.
2. Compare the printed graph with `krypt.lock`. For example, changing `calc` from `1.0.0` to `1.0.1` changes its package record even if the source is identical.
3. If the change was intentional, run `kryptc lock` and review the diff. Otherwise restore the expected dependency or manifest.
4. Run `kryptc check --locked` and `kryptc run --locked`. If you now see `K0402`, check the source import and module path.

---

## 20. Standard Library and Error Propagation

### The `?` Error Propagation Operator

Apply `?` to a `Result` or `Option` inside a function that returns the corresponding type. Success yields the inner value. Failure returns `Err(e)` or `None` immediately and cleans up the remaining owned locals.

Save this example as `file_size.kr`. Build it with `kryptc build file_size.kr -o file_size`, then run `./file_size file_size.kr` on Unix or `.\file_size.exe file_size.kr` on Windows. Passing the path to the compiled executable makes it available through `std.env.args()`.

```krypt
import std.fs
import std.env
import std.io

def file_size(path: &String) -> Result[i64, str]:
    let content = std.fs.read_to_string(path)?
    return Ok(content.len())

def main() -> Result[(), str]:
    let args = std.env.args()
    if args.len() < 2:
        std.io.eprintln("usage: file_size <file>")
        return Err("missing file argument")

    let path = args.at(1)
    if not std.fs.exists(path):
        return Err("file does not exist")

    let n = file_size(path)?
    println("bytes = {}", n)
    return Ok(())
```

### Standard Library Modules

Import each standard module in every file that calls it. With `import std.fs`, you can write `std.fs.exists(path)` or `fs.exists(path)`. Use the qualified form if a local variable is named `fs`. A standard-library import does not introduce the bare function name `exists`.

| Module | Use it for | Implementation |
|---|---|---|
| `std.fs` | Checking, reading and writing files | Native I/O |
| `std.io` | Reading a line and printing to standard error | Native I/O and compiler formatting |
| `std.env` | Process arguments and environment variables | Native process access |
| `std.math` | Scalar operations on `f64` | [Krypt source](stdlib/math.kr) |
| `std.stats` | Summaries of borrowed `f64` slices | [Krypt source](stdlib/stats.kr) |
| `std.ml` | Loading data, preprocessing, metrics and Adam | Tensor runtime, covered in chapter 24 |

The compiler embeds these packages. Adding a project directory named `stdlib` does not override the bundled functions. The [native interface](runtime/README.md) describes the C99 contract for files, input buffers and environment variables.

#### `std.fs` (Filesystem)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.fs.read_to_string(path)` | `(str \| &String) -> Result[String, str]` | Reads entire file contents into an owned `String` |
| `std.fs.write_file(path, text)` | `(str \| &String, str \| &String) -> Result[(), str]` | Creates or overwrites a file |
| `std.fs.exists(path)` | `(str \| &String) -> bool` | Checks whether `path` exists and is readable |

`read_to_string` expects a seekable file. `write_file` truncates an existing file and can leave partial output on failure. Use these functions for text. Embedded NUL bytes can truncate text passed to C string operations.

#### `std.io` (Standard Input & Error Output)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.io.read_line()` | `() -> Result[String, str]` | Reads one line from `stdin` (strips trailing `\n`/`\r\n`) |
| `std.io.eprintln(...)` | `(...) -> ()` | Prints formatted output with `{}` placeholders to `stderr` + newline |
| `std.io.eprint(...)` | `(...) -> ()` | Prints formatted output to `stderr` without a newline |

`read_line()` returns `Ok` with an empty string for a blank line. A final line without a newline also succeeds. Reading again at end of input returns `Err`.

#### `std.env` (CLI Arguments & Environment Variables)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.env.args()` | `() -> Vec[String]` | Returns CLI arguments (`args.at(0)` is the executable path) |
| `std.env.var(name)` | `(str \| &String) -> Option[String]` | Reads an environment variable if set |

#### Bundled KRYPT packages

The next example prints `2`. The samples have a mean of `2.5`, and `clamp` limits that result to the interval from `0.0` through `2.0`.

```krypt
import std.math
import std.stats

def main():
    let samples = [1.0, 2.0, 3.0, 4.0]
    let average = std.stats.mean(&samples).unwrap_or(0.0)
    println("{}", math.clamp(average, 0.0, 2.0))
```

| Function | Input | Result |
|---|---|---|
| `math.abs(value)` | `f64` | Absolute value as `f64` |
| `math.clamp(value, low, high)` | Three `f64` values | Bounds the value to the inclusive interval. Requires `low <= high`. |
| `math.lerp(start, end, weight)` | Three `f64` values | Weighted interpolation as `f64`. Weights outside 0 to 1 extrapolate. |
| `stats.sum(values)` | `&[f64]` | `f64`, zero for empty input |
| `stats.mean(values)` | `&[f64]` | `Option[f64]`, `None` for empty input |
| `stats.variance(values)` | `&[f64]` | Population variance (mean squared deviation), returned as `Option[f64]`. Empty input gives `None`. |

`stats.mean` and `stats.variance` return `Option[f64]` so an empty dataset can be distinguished from one whose result is zero. For `[1.0, 2.0, 3.0, 4.0]`, the population variance is `1.25`. The functions borrow their inputs and leave the vector available for reuse. `math.clamp` triggers a runtime assertion if the lower bound exceeds the upper bound.

### Built-in `@test` Runner (`kryptc test`)

Add `@test` to a zero-parameter function that returns `()`, `Result[(), str]` or `Result[(), String]`. Save the following as `stats_tests.kr` and run `kryptc test stats_tests.kr`.

```krypt
import std.stats

@test
def test_population_variance():
    let values = [1.0, 2.0, 3.0, 4.0]
    assert(stats.variance(&values).unwrap_or(-1.0) == 1.25, "variance")

@test
def test_empty_mean() -> Result[(), str]:
    let values: Vec[f64] = Vec.new()
    if stats.mean(&values).is_some():
        return Err("an empty vector has no mean")
    return Ok(())
```

---

## 21. Closures, Function Types & Higher-Order Methods

### First-Class Functions (`fn(...) -> ...`) & Closures (`|...| ...`)

Pass named functions (`def`) or inline anonymous closures (`|args| expr`) as values:

```krypt
def double(x: i64) -> i64:
    return x * 2

def apply(f: fn(i64) -> i64, val: i64) -> i64:
    return f(val)

def main():
    # Named function passed directly as fn(i64) -> i64
    assert(apply(double, 21) == 42, "named fn")

    # Inline closure capturing an outer variable
    let factor = 3
    let scale: fn(i64) -> i64 = |x: i64| x * factor
    println("scaled = {}", scale(7))
```

Closure parameter and return types can often be omitted when passed directly to `apply`, `.map()`, or `.filter()`.

### Capture Safety Rules

- Closures capture outer **`Copy`** variables (`i64`, `f64`, `bool`, `str`, `&T`) by value on the stack with **zero heap allocation**.
- Capturing non-`Copy` values (`String`, `Vec[T]`, `struct`) by move into a closure is disallowed at compile time (`cannot capture non-Copy variable`).
- A closure that captures locals cannot be returned. The checker also rejects assigning a capturing closure to storage that may outlive its environment. Keep the closure in a local binding or pass it directly to a higher-order function.

### Higher-Order Methods on `Vec[T]` & `&[T]`

| Method | Callback Type | Return Type | Description |
|--------|---------------|-------------|-------------|
| `.map(f)` | `fn(T) -> U` | `Vec[U]` | Transforms every element into a new `Vec[U]` |
| `.filter(pred)` | `fn(T) -> bool` | `Vec[T]` | Keeps elements where `pred` returns `true` |
| `.any(pred)` | `fn(T) -> bool` | `bool` | Returns `true` on the first element matching `pred` |
| `.all(pred)` | `fn(T) -> bool` | `bool` | Returns `true` if every element matches `pred` |
| `.for_each(f)` | `fn(T) -> ()` | `()` | Executes `f` once per element |

```krypt
def main():
    let nums = [1, 2, 3, 4, 5, 6]
    let offset = 10
    let result = nums
        .filter(|x| x % 2 == 0)
        .map(|x| x + offset)

    assert(result.len() == 3, "3 even elements")
    assert(result.any(|x| x == 14), "contains 14")
    assert(result.all(|x| x > 10), "all > 10")
    result.for_each(|x| println("{}", x))
```

---

## 22. Tooling (`kryptc fmt` & `kryptc lsp`), Examples & Roadmap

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

For a misspelled local variable, `kryptc check` reports `K0201` and suggests a nearby binding when the best match is unique. Unknown functions use `K0202`, type mismatches use `K0203` and use after move uses `K0301`. The [specification](docs/SPEC.md) lists the complete set of code categories. For a malformed manifest, read the file name and line number first. The compiler stops at the closest manifest.

### Built-in Language Server (`kryptc lsp`)

`kryptc lsp` starts a zero-dependency Language Server Protocol server speaking JSON-RPC 2.0 (`Content-Length` framing) over standard I/O:

- **`textDocument/publishDiagnostics`**: Real-time lexing, parsing, type checking, and borrow checking errors with spans and `help:` hints on `didOpen`, `didChange`, and `didSave` (including resolving local sibling module `import`s for `file://` workspaces).
- `textDocument/documentSymbol` lists top-level functions, structs, enums and traits in the open buffer.
- `textDocument/definition` locates a unique top-level declaration by name in the same file. It does not resolve methods or imported definitions.
- `textDocument/completion` offers language keywords and detected top-level names. A document with lexical errors still receives keywords.
- Positions use zero-based UTF-16 code units. An open file uses full-text synchronization. Closing the file clears editor diagnostics.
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
- [`examples/std_packages.kr`](examples/std_packages.kr) - Borrow a vector, compute its mean and clamp the result in Krypt
- [`examples/file_tool.kr`](examples/file_tool.kr) — `std.fs`, `std.io`, `std.env`, `?` error propagation, and `Result` `main()`
- [`examples/hashmap_and_tests.kr`](examples/hashmap_and_tests.kr) — `HashMap[K, V]`, string helpers, and `@test` functions
- [`examples/closures_and_hof.kr`](examples/closures_and_hof.kr) — `fn(...)` types, capturing closures, `.map()`, `.filter()`, `.any()`, `.all()`
- [`examples/dyn_traits.kr`](examples/dyn_traits.kr) — `&dyn Trait` fat-pointer vtable dispatch and `Vec[&dyn Trait]`
- [`examples/parallel_demo.kr`](examples/parallel_demo.kr) — Structured concurrency with `parallel:`, `spawn`, `Channel[T]`, and `Mutex[T]`
- [`examples/ml_training.kr`](examples/ml_training.kr) — Built-in `Tensor`, reverse-mode autograd `Tape`, Adam/SGD training, and `std.ml.accuracy`
- [`examples/ml_float32.kr`](examples/ml_float32.kr) - Train a classifier with Float32 parameters and Adam
- [`examples/ml_minibatch.kr`](examples/ml_minibatch.kr) - Train on batches including a short final batch
- [`examples/ml_model.kr`](examples/ml_model.kr) - Save a dense model and compare predictions after reloading
- [`examples/modules_demo/`](examples/modules_demo/) — Multi-file `import` + `krypt.toml` project
- [`examples/packages/`](examples/packages/) - Resolve a local dependency and verify its lockfile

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
| v1.0.0 | Source output protection, token-preserving formatting, Unicode diagnostics, lock verification and string self-append. See the [stabilization report](docs/STABILIZATION.md) for test coverage and open work. |

---

## 23. Structured Concurrency (`parallel:`, `spawn`, `Channel[T]`, `Mutex[T]`)

Krypt groups spawned tasks in a `parallel:` block. The checker tracks borrowed captures and restricts which values may cross thread boundaries. Code using raw pointers or foreign functions must also follow the synchronization rules of that code.

### Scoped `parallel:` Blocks & `spawn`

Every `spawn` expression must live inside a `parallel:` block and immediately launches an OS thread (`pthread` on POSIX, `CreateThread` on Windows), returning a `JoinHandle[T]`:

```krypt
def partial_sum(xs: &[i64], start: i64, end: i64) -> i64:
    let mut sum = 0
    for i in start..end:
        sum += xs[i]
    return sum

def main():
    let mut data = [1, 2, 3, 4, 5, 6]
    let mut s1 = 0
    let mut s2 = 0

    parallel:
        let h1 = spawn partial_sum(&data, 0, 3)
        let h2 = spawn partial_sum(&data, 3, 6)
        s1 = h1.join()
        s2 = h2.join()

    # Outer borrows end when `parallel:` finishes:
    data.push(7)
    println("sum = {}", s1 + s2)
```

- **Mandatory Join Guarantee**: Any `JoinHandle[T]` not explicitly consumed by `.join()` is **automatically joined and freed** before the `parallel:` block (or inner scope) exits—even on early `return` or `?`.
- **Non-Escaping Handles**: `JoinHandle[T]` cannot be returned out of a function, assigned to variables declared outside `parallel:`, pushed into an outer `Vec`, or sent into another `spawn`.
- Declare borrowed inputs outside `parallel:`. A spawned task cannot borrow a binding created inside that region, even if the task is joined immediately.
- **Persistent Borrow Locking**: Variables captured by `&` or `&mut` in a `spawn` stay borrowed for the entire `parallel:` region so sibling threads and the parent block obey shared-XOR-mutable exclusivity.

### Thread Safety Rules (`Send` / `Sync`)

| Type | `Send` (Move Across Threads) | `Sync` (Share `&T` Across Threads) | Notes |
|------|------------------------------|------------------------------------|-------|
| Numbers, `bool`, `str`, `String`, `Vec[T]`, `Box[T]`, `Tensor` | Yes (if fields are `Send`) | Yes (if fields are `Sync`) | Safe to own or read-share |
| `Channel[T]`, `Mutex[T]` | Yes (`T: Send`, no `&` refs) | Yes (`T: Send`, no `&` refs) | Designed for `&Channel` / `&Mutex` sharing |
| `*T`, `*mut T`, `fn(...)`, `&dyn Trait` | No | No | Rejected at compile time |
| `Tape`, `Var` | No | No | Autograd arena is thread-local |
| `&T` | Yes if `T: Sync` (must outlive `parallel:`) | Yes if `T: Sync` | Must borrow from outside `parallel:` |
| `&mut T` | Yes if `T: Send` (must outlive `parallel:`) | No | Exclusive to a single `spawn` |

### Message Passing with `Channel[T]`

`Channel[T]` is an unbounded, mutex-and-condition-variable synchronized queue:

```krypt
def producer(ch: &Channel[String]):
    ch.send(String.from("alpha"))
    ch.send(String.from("beta"))
    ch.close()

def consumer(ch: &Channel[String]) -> i64:
    let mut count = 0
    while true:
        match ch.recv():
            case Some(_msg):
                count += 1
            case None:
                break
    return count
```

| Method | Signature | Behavior |
|--------|-----------|----------|
| `Channel.new()` / `Channel[T].new()` | `() -> Channel[T]` | Creates a new synchronized FIFO channel (`T: Send`, no `&` refs) |
| `.send(val)` | `(&self, val: T)` | Moves `val` into the channel and wakes a waiting receiver |
| `.recv()` | `(&self) -> Option[T]` | Blocks until a value arrives or channel closes (`None` when drained & closed) |
| `.close()` | `(&self)` | Closes the channel and wakes all waiting receivers |

### Collecting results from two producers

Two workers each send two integers. Either worker can send first. The main thread needs a count and a sum, so it can process the messages in any order.

Run [channels.kr](examples/guide/channels.kr) with `kryptc run examples/guide/channels.kr` from the repository root.

```krypt
def produce(ch: &Channel[i64], value: i64):
    ch.send(value)
    ch.send(value + 1)

def main():
    let ch: Channel[i64] = Channel.new()
    parallel:
        let first = spawn produce(&ch, 10)
        let second = spawn produce(&ch, 20)

    ch.close()
    let mut total = 0
    let mut count = 0
    while true:
        match ch.recv():
            case Some(n):
                total += n
                count += 1
            case None:
                break
    println("received = {}, total = {}", count, total)
```

Expected output

```text
received = 4, total = 62
```

The first worker sends 10 and 11. The second sends 20 and 21. The total stays at 62 even if their sends interleave.

The order of the three steps matters.

1. Leaving `parallel:` joins both workers. The unbounded queue can hold all four messages while the main thread waits.
2. The main thread closes the channel after both producers finish. Closing wakes receivers and leaves queued messages available.
3. The loop drains the queue. Only a closed, empty channel returns `None`.

If you omit `close()`, the receiver can wait forever for a fifth message. If each worker closes the channel on its own, one worker may close it while the other still has work. Let the code that knows all producers have finished close it.

### Shared State with `Mutex[T]`

`Mutex[T]` pairs a heap-allocated `T` with an OS mutex and provides scoped locked access:

```krypt
def add_one(v: &mut i64) -> i64:
    *v += 1
    return *v

def main():
    let mtx = Mutex.new(0)
    parallel:
        spawn mtx.with(add_one)
        spawn mtx.with(add_one)
    assert(mtx.get() == 2, "safe atomic increments")
```

| Method | Signature | Behavior |
|--------|-----------|----------|
| `Mutex.new(val)` | `(T) -> Mutex[T]` | Wraps an owned `Send` value in a heap mutex |
| `.with(f)` | `(&self, f: fn(&mut T) -> R) -> R` | Locks mutex, runs `f(&mut val)`, unlocks (`R: Send`, no escaping refs) |
| `.get()` | `(&self) -> T` | Locks and copies `val` (for `Copy` inner types) |
| `.set(val)` | `(&self, val: T)` | Locks, drops previous value if needed, and stores `val` |

---

## 24. Built-In Machine Learning (`Tensor`, `Tape`/`Var`, `std.ml`)

Krypt supports dense two-dimensional tensors with `f64` or `f32` storage. Use `Tensor` operations for a forward pass and a `Tape` when you need gradients. Import `std.ml` for the dataset, metric and optimizer functions below.

### Choosing tensor precision

Existing constructors and CSV imports use `f64`. Append `_f32` to `zeros`, `ones`, `eye`, `uniform`, `randn` or `from_vec` to allocate four bytes per element instead of eight. `Tensor.from_vec_f32` accepts a `Vec[f32]` or a borrow of one. An inline vector of float literals gets the expected type automatically.

```krypt
def main() -> Result[(), str]:
    let x = Tensor.from_vec_f32(1, 2, [0.25, 0.75])?
    let weights = Tensor.randn_f32(2, 10, 42).scale(0.05)
    let scores = x.matmul(&weights)
    assert(scores.is_f32(), "both inputs use f32")
    return Ok(())
```

Use `to_f32()` and `to_f64()` to convert a tensor. Each returns an independent copy. Converting to `f32` can round values. Widening the result cannot restore discarded precision.

Batches, activations and shape operations preserve storage precision. Mixing precisions in tensor arithmetic, bias addition or matrix multiplication gives an `f64` result. Matrix multiplication accumulates in `f64` and rounds once per output element. Scalar reads, reductions and loss values use `f64`. Each gradient matches the storage precision of its node. Optimizers keep the existing precision of each parameter and moment buffer.

Run `cargo run --locked -- run examples/ml_float32.kr` to train a classifier with Float32 weights and Adam moments.

### Check one gradient by hand

Before training a classifier, try a model with a single weight and no bias. The model multiplies its input by the weight. With input 2, target 6 and initial weight 1, every tensor is a one-row, one-column matrix. You can predict each value before running the program.

Run [one_weight.kr](examples/guide/one_weight.kr) with `kryptc run examples/guide/one_weight.kr` from the repository root.

```krypt
def main() -> Result[(), str]:
    let x = Tensor.from_vec(1, 1, [2.0])?
    let y = Tensor.from_vec(1, 1, [6.0])?
    let mut weight = Tensor.ones(1, 1)
    let mut tape = Tape.new()
    let input = tape.input(&x)
    let target = tape.input(&y)
    let w = tape.param(&weight)
    let prediction = tape.matmul(input, w)
    let loss = tape.mse_loss(prediction, target)
    tape.backward(loss)

    println("loss = {}", tape.value(loss).at(0, 0))
    println("gradient = {}", tape.grad(w).at(0, 0))
    tape.sgd_step(&mut weight, w, 0.125)
    let updated = x.matmul(&weight)
    println("weight = {}, prediction = {}", weight.at(0, 0), updated.at(0, 0))
    return Ok(())
```

Expected output

```text
loss = 16
gradient = -16
weight = 3, prediction = 6
```

| Step | Calculation | Value |
|---|---|---:|
| Forward pass | `2 * 1` | 2 |
| Prediction error | `2 - 6` | -4 |
| Mean squared error for one value | `(-4) * (-4)` | 16 |
| Gradient with respect to the weight | `2 * (-4) * 2` | -16 |
| Gradient descent update | `1 - 0.125 * (-16)` | 3 |
| New prediction | `2 * 3` | 6 |

The first factor of two in the gradient comes from differentiating the square. The last factor is the input. The negative sign tells gradient descent to increase the weight.

`w` is a handle into the tape. `weight` is the tensor the optimizer updates. The final `matmul` recomputes the prediction with the updated tensor. The learning rate was chosen to reach the answer in one step for this specific problem. Try `0.0625` instead. The new weight should be 2 and the prediction should be 4.

### One classification step

The following program uses two rows of class scores. The first example belongs to class zero and the second to class one. Both are classified correctly. The loss is about `0.126928` because the logits still assign some probability to the other class.

```krypt
import std.ml

def main() -> Result[(), str]:
    let scores = Tensor.from_vec(2, 2, [2.0, 0.0, 0.0, 2.0])?
    let labels = Tensor.from_vec(2, 1, [0.0, 1.0])?
    let mut tape = Tape.new()
    let logits = tape.param(&scores)
    let targets = tape.input(&labels)
    let loss = tape.cross_entropy_loss(logits, targets)
    tape.backward(loss)
    let gradient = tape.grad(logits)
    println("loss = {}", tape.value(loss).at(0, 0))
    println("accuracy = {}", std.ml.accuracy(&scores, &labels))
    println("gradient[0, 0] = {}", gradient.at(0, 0))
    return Ok(())
```

The gradient at `(0, 0)` is approximately `-0.0596015`. A gradient descent update would increase that correct class score.

### Dense 2D Matrices (`Tensor`)

`Tensor` owns a contiguous heap allocation for its matrix and supports `Send + Sync`. Krypt releases the allocation when it drops the tensor.

| Category | API | Return | Notes |
|----------|-----|--------|-------|
| **Constructors** | `Tensor.zeros(r, c)`, `Tensor.ones(r, c)`, `Tensor.eye(n)` | `Tensor` | Zero-, one-, and identity-initialized matrices |
| **Random & Data** | `Tensor.uniform(r, c, lo, hi, seed)`, `Tensor.randn(r, c, seed)`, `Tensor.from_vec(r, c, data)` | `Tensor` / `Result[Tensor, str]` | Deterministic seeded LCG / Box-Muller normal or `Vec[f64]` |
| **Inspect & Index** | `.rows()`, `.cols()`, `.len()`, `.at(r, c)`, `.set(r, c, val)` | `i64`, `f64`, `()` | Bounds-checked indexing; `.set` requires `&mut` |
| **Shape & Clone** | `.clone()`, `.transpose()`, `.slice_rows(start, end)`, `.reshape(r, c)` | `Tensor` / `Result[Tensor, str]` | Zero-aliasing value duplication and slicing |
| **Algebra** | `.add(&b)`, `.sub(&b)`, `.mul(&b)`, `.div(&b)`, `.scale(s)`, `.add_bias(&b)`, `.matmul(&b)` | `Tensor` | Elementwise ops, row bias `(1, C)`, and matrix multiplication |
| **Activations** | `.relu()`, `.sigmoid()`, `.tanh()`, `.softmax()` | `Tensor` | Numerically stable row-wise `softmax` |
| **Reductions** | `.sum()`, `.mean()`, `.min()`, `.max()`, `.argmax_rows()` | `f64` / `Vec[i64]` | Scalar reductions and per-row argmax class IDs |
| **Updates & I/O** | `.sub_scaled_mut(&grad, lr)`, `.save(path)`, `Tensor.load(path)` | `()`, `Result[..., str]` | In-place SGD update and binary `.ktensor` persistence |

### Training in mini-batches

`batch_count(size)` returns an `i64` count. Each call to `batch(index, size)` copies a consecutive group of rows into an independent tensor. With five rows and a batch size of two, the three batches contain two, two and one row. Zero rows yield zero batches. Sizes must be positive and indices start at zero. Invalid sizes or indices cause a runtime error.

Keep features and labels in the same order. Use the same index and size for both tensors, and create a fresh tape per batch. For Adam, increment the step once per optimizer update.

```krypt
assert(x.rows() == y.rows(), "one label per sample")
let size = 32
let batches = x.batch_count(size)
for i in 0..batches:
    let xb = x.batch(i, size)
    let yb = y.batch(i, size)
    println("features = {}, labels = {}", xb.rows(), yb.rows())
```

Run `cargo run --locked -- run examples/ml_minibatch.kr` from the repository root for a complete training loop.

### Reverse-Mode Autograd (`Tape` & `Var`)

A `Var` is a node index in a particular tape. Keep each handle with the tape that created it. An index from a different tape can refer to the wrong node even when the index is in range.

| Operation | Behavior |
|---|---|
| `tape.input(&x)`, `tape.param(&w)` | Copy the tensor into the graph. Use `param` to request derivatives for a trainable value and `input` for fixed data. |
| `add`, `sub`, `mul`, `matmul`, `add_bias` | Combine two handles and return a new `Var`. |
| `relu`, `sigmoid`, `tanh` | Record an activation on one handle. |
| `mse_loss`, `cross_entropy_loss` | Produce a scalar loss node. |
| `backward(loss)` | Clears old gradients, seeds the loss with ones and propagates derivatives in reverse order. Contributions from multiple paths add within this pass. |
| `zero_grad()` | Clears gradient buffers while retaining the graph. |
| `value(v)`, `grad(v)` | Return owned copies. Repeated calls allocate additional tensor buffers. |
| `sgd_step(&mut w, vw, lr)` | Applies the gradient from `vw` to the original parameter `w`. |

The tape retains recorded values until it is dropped. It allocates gradient buffers only as the reverse pass reaches each node. `zero_grad()` releases these buffers and keeps the graph. Reading an unallocated gradient returns a zero tensor with the original shape. For evaluation, use tensor methods directly, for example `x.matmul(&weights).add_bias(&bias).tanh()`.

The following training function uses Adam for the first weight matrix and SGD for the remaining parameters. Keep the Adam moment buffers outside the loop. Run [ml_training.kr](examples/ml_training.kr) for the complete program with progress output.

```krypt
import std.ml

def train_xor() -> Result[(), str]:

    # XOR dataset
    let x = Tensor.from_vec(4, 2, [
        0.0, 0.0,
        0.0, 1.0,
        1.0, 0.0,
        1.0, 1.0
    ])?

    let y = Tensor.from_vec(4, 1, [
        0.0,
        1.0,
        1.0,
        0.0
    ])?

    # Initialize weights and biases
    let mut w1 = Tensor.from_vec(2, 4, [
        0.8, -0.7, 0.5, -0.9,
        0.7, 0.8, -0.6, 0.4
    ])?

    let mut b1 = Tensor.zeros(1, 4)

    let mut w2 = Tensor.from_vec(4, 1, [
        0.9, -0.8, 0.7, -0.6
    ])?

    let mut b2 = Tensor.zeros(1, 1)

    # Adam optimizer state
    let mut m_w1 = Tensor.zeros(2, 4)
    let mut v_w1 = Tensor.zeros(2, 4)

    # Training loop
    for epoch in 1..401:
        let mut tape = Tape.new()

        let vx = tape.input(&x)
        let vy = tape.input(&y)

        let vw1 = tape.param(&w1)
        let vb1 = tape.param(&b1)
        let vw2 = tape.param(&w2)
        let vb2 = tape.param(&b2)

        # Forward propagation
        let h = tape.tanh(tape.add_bias(tape.matmul(vx, vw1), vb1))
        let out = tape.sigmoid(tape.add_bias(tape.matmul(h, vw2), vb2))

        # Calculate loss
        let loss = tape.mse_loss(out, vy)

        # Backpropagation
        tape.backward(loss)

        # Adam update
        let gw1 = tape.grad(vw1)
        std.ml.adam_step(&mut w1, &gw1, &mut m_w1, &mut v_w1, 0.05, epoch)

        # SGD updates
        tape.sgd_step(&mut b1, vb1, 0.2)
        tape.sgd_step(&mut w2, vw2, 0.2)
        tape.sgd_step(&mut b2, vb2, 0.2)

    # Final evaluation
    let hidden = x.matmul(&w1).add_bias(&b1).tanh()
    let predictions = hidden.matmul(&w2).add_bias(&b2).sigmoid()

    println("MSE = {}", std.ml.mse(&predictions, &y))
    println("Accuracy = {}", std.ml.accuracy(&predictions, &y))

    # Display predictions
    for i in 0..4:
        println("{} XOR {} = {}", x.at(i, 0), x.at(i, 1), predictions.at(i, 0))

    return Ok(())


# Program entry point
def main() -> Result[(), str]:
    return train_xor()
```

### Cross-entropy loss

Use `tape.cross_entropy_loss(logits, targets)` with raw, finite logits of shape `N x C`, where `N > 0` and `C >= 2`. Pass targets through `tape.input`. Applying `softmax` before this loss changes the objective because the loss normalizes its input internally. Choose one of two layouts.

- An `N x 1` column contains integer class indices from `0` through `C - 1`.
- An `N x C` matrix contains finite probabilities in `[0, 1]`. Each row must sum to one within `1e-6`. Both one-hot and soft labels work.

The loss averages over rows. It uses shifted logits to keep large prediction errors visible. Invalid labels and shapes cause a runtime error before backpropagation. For example, logits `[1000, -1000]` with class index `1` give a loss of approximately `2000`.

### Dataset Loading & Preprocessing (`std.ml`)

Add `import std.ml` in the file that calls these functions.

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.ml.load_csv(path, has_header)` | `(str \| &String, bool) -> Result[Tensor, str]` | Parses numeric CSV into an `(R, C)` `Tensor` (optionally skipping header row) |
| `std.ml.slice_train(data, ratio)` | `(&Tensor, f64) -> Tensor` | Returns top `floor(rows * ratio)` rows for training |
| `std.ml.slice_test(data, ratio)` | `(&Tensor, f64) -> Tensor` | Returns remaining rows `[split .. rows)` for evaluation |
| `std.ml.standardize(&mut data)` | `(&mut Tensor)` | Z-score normalizes each column in place (`(x - mean) / std`) |
| `std.ml.minmax_scale(&mut data)` | `(&mut Tensor)` | Scales each column in place to `[0, 1]` |
| `std.ml.mse(pred, target)` | `(&Tensor, &Tensor) -> f64` | Computes Mean Squared Error |
| `std.ml.accuracy(logits, targets)` | `(&Tensor, &Tensor) -> f64` | Computes classification accuracy (supports binary `Nx1`, class-index `Nx1`, or one-hot `NxC`) |
| `std.ml.adam_step(&mut param, grad, &mut m, &mut v, lr, step)` | `(&mut Tensor, &Tensor, &mut Tensor, &mut Tensor, f64, i64)` | Bias-corrected Adam update. Start step at 1 and use a finite nonnegative learning rate. |

### Data and model checks

- `load_csv` reads rectangular numeric rows and skips blank lines. With `has_header = true` it skips the first nonblank row. Quoted fields and categorical values require preprocessing.
- Use the same ratio and row order for features and labels. `slice_train` and `slice_test` split consecutive rows without shuffling. Use a finite ratio from `0.0` through `1.0`.
- `standardize` and `minmax_scale` compute statistics on the supplied tensor and mutate it. For reproducible evaluation, preserve the training transformation and apply it to test samples. Fitting the transformation separately to test data changes the feature scale.
- For one-column binary predictions, `accuracy` thresholds both predictions and targets at `0.5`. Use sigmoid probabilities. For multiple classes, it compares row maxima to the class index or the target row's maximum. Ties select the first maximum.
- Keep each Adam parameter, gradient and pair of moment buffers the same shape. Initialize both moments to zero and increment the step once per update.
- File I/O, `Tensor.from_vec` and `reshape` report errors through `Result`. Invalid matrix products, out-of-bounds indexing and invalid cross-entropy inputs terminate the generated program. The `?` operator only propagates `Result` or `Option` failures.

### Saving and restoring tensors

`weights.save("weights.ktensor")?` writes one tensor. Read it with `let weights = Tensor.load("weights.ktensor")?` inside a function returning a compatible `Result`. The eight-byte header identifies `KTENSOR1` for `f64` or `KTENSOR2` for `f32`. It precedes two native-order `i64` dimensions and the row-major payload. Use matching platforms and check shapes after loading. For older readers, convert to `f64` before saving.

To reproduce a model, keep the network definition, feature scaling and class order alongside all weight and bias files. To resume Adam training, also save the moment tensors and record the update count. A tensor file alone contains none of that additional state.

### Saving a dense network and predicting

A `DenseModel` stores an ordered sequence of fully connected layers. For example, a trained digit classifier with a tanh hidden layer and sigmoid outputs can bundle its existing parameters in one file.

```krypt
def export_classifier() -> Result[(), str]:
    let w1 = Tensor.load("w1.ktensor")?
    let b1 = Tensor.load("b1.ktensor")?
    let w2 = Tensor.load("w2.ktensor")?
    let b2 = Tensor.load("b2.ktensor")?
    let mut model = DenseModel.new()
    model.add(&w1, &b1, "tanh")?
    model.add(&w2, &b2, "sigmoid")?
    model.save("digits.kmodel")?
    return Ok(())

def classify(input: &Tensor) -> Result[Tensor, str]:
    let model = DenseModel.load("digits.kmodel")?
    return model.predict(input)
```

Each `add` copies the current weights and bias, so later training updates leave the model unchanged. Supply a weight matrix of shape `inputs × outputs`, a bias of shape `1 × outputs` and one of `"linear"`, `"relu"`, `"tanh"`, `"sigmoid"` or `"softmax"`. Match the activations used during training. For raw logits, choose `"linear"`.

For repeated predictions, load once outside the loop. Pass one row per sample with the same scaling and feature order used for training. For multiclass output, call `argmax_rows()` on the returned tensor to obtain column indices. The file contains the layers and their precision. Keep feature scaling, class labels and optimizer state separately.

Run `cargo run --locked -- run examples/ml_model.kr` for a self-contained example. It writes or replaces `classifier.kmodel` in the working directory and checks that the loaded model produces the same scores as the original tensor operations.

### Checking a model after a compiler upgrade

Keep the original model and a fixed input batch. Record the old compiler's output shape, precision, class scores and predicted classes. Load the same file with the new compiler, apply the same preprocessing and compare the scores before checking the winning class. Two different score vectors can produce the same class.

The compatibility test `v09_dense_model_wire_format` uses a one-layer Float32 model with weight 2 and bias 1. For input 1 it expects 3. It also checks that saving preserves the file bytes on the same host and that a file missing its final terminator returns an error. The [KRYPT Vision comparison](docs/STABILIZATION.md) exercises a larger network and fresh training runs.
