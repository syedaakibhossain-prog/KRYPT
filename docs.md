# The Krypt Programming Language — Official Documentation (v0.3.5)

Welcome to **Krypt** (`.kr`) — a statically typed, compiled systems programming language that pairs **Python's clean, indentation-based syntax** with **Rust's ownership, simplified borrowing, algebraic data types, and zero-garbage-collector memory safety**.

---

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
17. [Traits & Generics](#17-traits--generics)
18. [Low-Level Systems & C FFI (`unsafe`, Raw Pointers, `extern "C"`)](#18-low-level-systems--c-ffi-unsafe-raw-pointers-extern-c)
19. [Modules & `krypt.toml` Projects](#19-modules--krypttoml-projects)
20. [Core Standard Library (`std.fs`, `std.io`, `std.env`) & `?` Operator](#20-core-standard-library-stdfs-stdio-stdenv---operator)
21. [Closures, Function Types & Higher-Order Methods](#21-closures-function-types--higher-order-methods)
22. [Complete Examples & Roadmap](#22-complete-examples--roadmap)

---

## 1. How Krypt Works

Krypt is an **Ahead-of-Time (AOT)** compiled language. Unlike Python, there is no interpreter or runtime garbage collector; unlike C, memory ownership and aliasing rules are verified at compile time before any machine code is generated.

### Compilation Pipeline

```text
  source.kr
     │
     ▼
  1. Lexer          Converts indentation into INDENT / DEDENT tokens
     │
     ▼
  2. Parser         Builds a strongly-typed Abstract Syntax Tree (AST)
     │
     ▼
  3. Type & Borrow  Infers types, checks Move semantics & & / &mut aliasing rules
     Checker
     │
     ▼
  4. C99 Codegen    Lowers AST into readable ISO C99 + deterministic RAII drops
     │
     ▼
  5. GCC Backend    Compiles C99 (-std=c99 -O2) into a native executable
```

### Key Architectural Guarantees

- **Zero Garbage Collector**: Heap values (such as `String`) are freed deterministically when their owning variable goes out of scope. The compiler emits companion ownership flags and `drop` calls automatically.
- **Compile-Time Memory Safety**: Use-after-move, mutating while borrowed, multiple simultaneous `&mut` borrows, and returning references to local stack variables are all rejected before code generation.
- **Inspectable Output**: Because `kryptc` compiles through standard C99, you can inspect the exact C code generated for any Krypt program using `kryptc emit-c`.

---

## 2. Installation & CLI Usage

### Prerequisites

`kryptc` compiles Krypt programs to C99 and invokes **`gcc`** to produce native executables. Make sure `gcc` is available in your `PATH`:

- **Ubuntu / Debian / WSL:** `sudo apt install gcc`
- **macOS:** `xcode-select --install`
- **Windows:** install MinGW `gcc` (or use WSL)

### Option A: One-Line Installer (Recommended — Only `gcc` Required)

The installer downloads the latest prebuilt binary from [GitHub Releases](https://github.com/syedaakibhossain-prog/KRYPT/releases), sets up your `PATH`, and checks for `gcc`:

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

Download the release archive for your OS from [GitHub Releases (`v0.3.5`)](https://github.com/syedaakibhossain-prog/KRYPT/releases/tag/v0.3.5):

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

```bash
# Install directly from GitHub
cargo install --git https://github.com/syedaakibhossain-prog/KRYPT.git --tag v0.3.5

# Or build from a local clone
cargo build --release
```

### CLI Commands

| Command | Description |
|---------|-------------|
| `kryptc init [name]` | Scaffolds a new Krypt project (`krypt.toml`, `src/main.kr`, `.gitignore`) |
| `kryptc check [file.kr]` | Type-checks and borrow-checks `<file.kr>` (or `krypt.toml` entry if omitted) |
| `kryptc emit-c [file.kr] [-o out.c]` | Prints or writes the generated C99 source code |
| `kryptc build [file.kr] [-o out]` | Compiles to a native executable via `gcc` (linking `krypt.toml` libs/flags) |
| `kryptc run [file.kr]` | Compiles to a temporary native binary and runs it immediately |
| `kryptc test [file.kr]` | Compiles and runs all `@test` functions |
| `kryptc fmt [file.kr] [--check]` | Formats `.kr` source files (or checks formatting in CI) |
| `kryptc lsp` | Runs the built-in Language Server Protocol server over stdio |
| `kryptc --version` (`-V`) | Prints the installed `kryptc` version |

During compiler development you can also invoke commands directly through Cargo:

```bash
cargo run -- run examples/v02_showcase.kr
cargo run -- check examples/ownership.kr
cargo run -- emit-c examples/shapes.kr -o shapes.c
```

---

## 3. Getting Started: Hello, World!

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

---

## 4. Syntax & Lexical Rules

### Indentation & Blocks

Krypt uses Python-style indentation rather than curly braces `{}`:

- Blocks start after a colon `:` and a newline.
- Use **spaces** (4 spaces per level is recommended). **Tabs are rejected** by the lexer to prevent mixed-indentation bugs.
- Every dedent must align with an enclosing block's indentation level.
- Blank lines and `#` comment-only lines are ignored for indentation.
- Inside parentheses `(...)` and brackets `[...]`, newlines and indentation are ignored so long signatures or calls can span multiple lines cleanly.

### Comments

Single-line comments start with `#`:

```krypt
# This is a comment
let x = 42  # Inline comment
```

### Literals

| Kind | Examples | Default Type |
|------|----------|--------------|
| Decimal integer | `0`, `42`, `1_000_000` | `i64` (or inferred from context) |
| Hex / Binary integer | `0xFF`, `0b1010_0101` | `i64` (or inferred from context) |
| Floating-point | `3.14`, `0.5`, `1_000.25` | `f64` (or inferred as `f32`) |
| Boolean | `true`, `false` | `bool` |
| String slice | `"hello\nworld"`, `"quote: \""` | `str` |
| Unit | `()` | `()` |

Supported string escape sequences: `\n`, `\r`, `\t`, `\\`, `\"`, `\0`.

### Reserved Keywords

```text
def     fn      let     mut     struct  enum    trait   impl
dyn     self    match   case    if      elif    else    while
for     in      break   continue return and     or      not
true    false   as      unsafe  extern  import
```

---

## 5. Variables, Mutability, and Types

### Bindings (`let` and `let mut`)

Variables are **immutable by default**, following Rust:

```krypt
def main():
    let x = 10            # Immutable, inferred as i64
    let pi: f64 = 3.14159 # Explicit type annotation

    let mut count = 0     # Mutable binding
    count += 1
    println("count = {}", count)
```

Attempting to reassign an immutable `let` variable produces a compile-time error:

```text
error: cannot assign to immutable variable 'x'
  help: declare it with 'let mut x'
```

### Primitive & Built-in Types

| Type | Description | Size / C99 Type | Copy? |
|------|-------------|-----------------|-------|
| `i8`, `i16`, `i32`, `i64`, `isize` | Signed integers | `int8_t` .. `int64_t`, `ptrdiff_t` | Yes |
| `u8`, `u16`, `u32`, `u64`, `usize` | Unsigned integers | `uint8_t` .. `uint64_t`, `size_t` | Yes |
| `f32`, `f64` | IEEE-754 floats | `float`, `double` | Yes |
| `bool` | Boolean (`true` / `false`) | `bool` | Yes |
| `str` | Immutable string slice | `const char*` | Yes |
| `String` | Owned, growable heap string | `KryptString` | **No** (Moves) |
| `()` | Unit (empty value / void) | `void` | Yes |
| `&T` | Shared immutable reference | `const T*` | Yes |
| `&mut T` | Exclusive mutable reference | `T*` | **No** (Moves) |
| `*T`, `*mut T` | Raw pointers (deref requires `unsafe:`) | `const T*`, `T*` | Yes |
| `Vec[T]` | Growable heap array | `Vec_T` | **No** (Moves) |
| `&[T]` | Borrowed contiguous slice | `Slice_T` | Yes |
| `Box[T]` | Owned heap allocation | `T*` (`Box_T`) | **No** (Moves) |
| `HashMap[K, V]` | Open-addressed hash table | `HashMap_K_V` | **No** (Moves) |
| `fn(T1, T2) -> R` | First-class function / closure | `Fn_...` (fat ptr) | Yes |
| `Option[T]` | Optional value (`Some(v)` / `None`) | Tagged struct | If `T` is `Copy` |
| `Result[T, E]` | Success or error (`Ok(v)` / `Err(e)`) | Tagged union | If `T` and `E` are `Copy` |

---

## 6. Operators & Type Casting

### Precedence (Lowest to Highest)

1. Logical OR: `or`
2. Logical AND: `and`
3. Comparisons: `==`, `!=`, `<`, `<=`, `>`, `>=`
4. Addition / Subtraction: `+`, `-`
5. Multiplication / Division / Remainder: `*`, `/`, `%`
6. Type Cast: `as`
7. Unary: `-`, `not`, `&`, `&mut`, `*` (dereference)
8. Postfix: calls `f(...)`, field access `x.y`, method calls `x.m(...)`

> **Note:** Krypt uses `and`, `or`, `not` (like Python) instead of `&&`, `||`, `!`.

### Explicit Casting (`as`)

Krypt performs **no implicit numeric conversions**. Use `as` to convert between numeric types (or `bool` to numeric):

```krypt
def main():
    let a: i32 = 10
    let b: i64 = a as i64
    let f: f64 = (b as f64) / 4.0
    println("f = {}", f)
```

### Compound Assignment

Mutable bindings (and `&mut` dereferences) support `=`, `+=`, `-=`, `*=`, `/=`:

```krypt
let mut total = 100
total -= 25
total *= 2
```

---

## 7. Functions

Functions are declared with `def`. Parameters always require explicit types, and return types use `-> Type` (omitted when returning `()`):

```krypt
def add(a: i64, b: i64) -> i64:
    return a + b

def log_value(label: str, val: i64):
    println("{}: {}", label, val)
```

### Mutable Parameters

Function parameters are immutable by default. Prefix a parameter with `mut` to allow reassigning it inside the function body:

```krypt
def clamp_positive(mut n: i64) -> i64:
    if n < 0:
        n = 0
    return n
```

Functions may be defined in any order inside a file; Krypt resolves all top-level definitions in a pre-pass before checking function bodies.

---

## 8. Control Flow

### `if` / `elif` / `else`

Conditions must evaluate to `bool` (there is no implicit truthiness on integers or strings):

```krypt
def classify(n: i64) -> str:
    if n < 0:
        return "negative"
    elif n == 0:
        return "zero"
    else:
        return "positive"
```

### `while` Loops

```krypt
let mut i = 1
while i <= 5:
    println("i = {}", i)
    i += 1
```

### `for` Range Loops

Iterate over integer (`i64`) ranges using `..` (exclusive end) or `..=` (inclusive end):

```krypt
# Prints 0, 1, 2, 3, 4
for i in 0..5:
    println("{}", i)

# Prints 1, 2, 3, 4, 5
for i in 1..=5:
    println("{}", i)
```

Both `break` and `continue` are supported inside `while` and `for` loops.

---

## 9. Structs & Enums

### Structs

Define product types with `struct` and construct them with **named fields**:

```krypt
struct Point:
    x: f64
    y: f64

def distance_sq(p: &Point) -> f64:
    return p.x * p.x + p.y * p.y

def main():
    let mut p = Point(x: 3.0, y: 4.0)
    p.x = 6.0
    println("dist^2 = {}", distance_sq(&p))
```

> **Note:** In v0.1, user-defined `struct` and `enum` values use **move semantics** by default. Pass `&Point` or `&mut Point` when you want to read or mutate without transferring ownership.

### Enums (Tagged Unions)

Enums support unit variants and tuple-data variants:

```krypt
enum Shape:
    Circle(f64)
    Rect(f64, f64)
    Dot
```

You can construct variants either directly or qualified by the enum name:

```krypt
let c = Circle(3.0)
let r = Shape.Rect(4.0, 5.0)
let d = Shape.Dot
```

---

## 10. Pattern Matching (`match`)

`match` inspects a value (or a `&` reference to one) across ordered `case` arms:

```krypt
def describe_shape(s: &Shape):
    match s:
        case Circle(radius):
            println("Circle with radius {}", radius)
        case Rect(w, h):
            println("Rectangle {} x {}", w, h)
        case Dot:
            println("A single point")
```

### Supported Patterns

| Pattern | Example | Matches |
|---------|---------|---------|
| Variant destructuring | `case Circle(r):`, `case Some(v):`, `case Err(e):` | Enum / `Option` / `Result` variants with payload |
| Unit variant | `case Dot:`, `case None:` | Payload-free variants |
| Literal | `case 0:`, `case true:`, `case "quit":` | Integers, booleans, strings |
| Variable binding | `case other:` | Binds scrutinee to `other` |
| Wildcard | `case _:` | Matches anything without binding |

Matching on a variable **borrows** it rather than moving it, so the value remains usable after `match`.

---

## 11. Error Handling & Nullability (`Option` & `Result`)

Krypt has **no `null` pointer** and **no exceptions**. Use `Option[T]` for optional values and `Result[T, E]` for recoverable errors.

### `Option[T]`

```krypt
def safe_div(a: i64, b: i64) -> Option[i64]:
    if b == 0:
        return None
    return Some(a / b)

def main():
    match safe_div(42, 6):
        case Some(val):
            println("Result = {}", val)
        case None:
            println("Cannot divide by zero")
```

> When using `None` in a `let` binding, include a type annotation so the compiler knows `T`:
> `let empty: Option[i64] = None`

### `Result[T, E]`

```krypt
def parse_positive(n: i64) -> Result[i64, str]:
    if n <= 0:
        return Err("number must be positive")
    return Ok(n)

def main():
    match parse_positive(-5):
        case Ok(v):
            println("Valid: {}", v)
        case Err(msg):
            println("Error: {}", msg)
```

---

## 12. Ownership, Borrowing & Memory Management

Krypt enforces Rust-inspired ownership and borrowing rules without requiring explicit lifetime parameters (`'a`) in v0.1.

### 1. Move Semantics vs. `Copy`

- **Copy types** (`i8`..`i64`, `u8`..`u64`, `f32`, `f64`, `bool`, `str`, `&T`) are copied implicitly on assignment or function calls.
- **Owned / Move types** (`String`, `&mut T`, `struct`, `enum`, and `Option`/`Result` containing non-Copy types) **transfer ownership** when assigned or passed by value:

```krypt
def consume(text: String):
    println("Consumed: {}", text)

def main():
    let s = String.from("hello")
    consume(s)
    # println("{}", s)  <-- COMPILE ERROR: use of moved value 's'
```

If you still need `s` afterward, either **borrow** it with `&s` or **clone** it with `s.clone()`:

```krypt
let s = String.from("hello")
let copy = s.clone()
consume(s)
println("Still owned: {}", copy)
```

If a `let mut` variable was moved, assigning a new value to it restores ownership.

### 2. Borrowing Rules (Aliasing XOR Mutability)

- **Shared Borrow (`&x`)**: Read-only access. Any number of `&x` borrows can exist simultaneously, but `x` cannot be mutated or moved while borrowed.
- **Mutable Borrow (`&mut x`)**: Exclusive read-write access. Requires `x` to be declared `let mut`. Only **one** `&mut x` can be active at a time, and no shared `&x` borrows or direct reads/writes to `x` are permitted while it is active.

```krypt
def increment(n: &mut i64):
    *n += 1

def main():
    let mut count = 10
    increment(&mut count)
    assert(count == 11, "count should be 11")
```

### 3. Branch-Aware Move Safety

If a variable is moved inside one branch of an `if` without being moved in all branches, the checker marks it as `MaybeMoved` afterward and prevents accidental use-after-move.

### 4. No Dangling References

Returning a reference (`&x` or `&mut x`) to a local variable from a function is rejected at compile time:

```krypt
def dangling() -> &i64:
    let x = 5
    return &x   # COMPILE ERROR: cannot return a reference to a local variable
```

### 5. Deterministic RAII Drop

At the end of every lexical block (or before `return`, `break`, or `continue`), Krypt automatically frees any still-owned heap values (`String`, or structs/enums containing `String`). Moved values are skipped automatically via compile-time-emitted ownership flags.

---

## 13. Strings & Built-in Functions

### `str` vs. `String`

| Type | Ownership | Allocation | Use Case |
|------|-----------|------------|----------|
| `str` | Borrowed / static slice (`Copy`) | Read-only literal or view | Function labels, literals, error messages |
| `String` | Owned (`Move`, auto-dropped) | Heap buffer (`KryptString`) | Dynamically built or mutated text |

### `String` & `str` Methods

| Call | Receiver | Return Type | Description |
|------|----------|-------------|-------------|
| `String.from(s: str)` | Static | `String` | Allocates an owned `String` from a `str` literal |
| `s.len()` | `str`, `&str`, `String`, `&String` | `i64` | Returns byte length |
| `s.as_str()` | `String`, `&String` | `str` | Borrows underlying C string view |
| `s.clone()` | `String`, `&String` | `String` | Allocates an independent deep copy |
| `s.push_str(suffix: str)` | `mut String`, `&mut String` | `()` | Appends `suffix` in place, reallocating if needed |
| `s.contains(sub)` | `str`, `String`, `&str`, `&String` | `bool` | Returns `true` if `sub` occurs in `s` |
| `s.starts_with(prefix)` | `str`, `String`, `&str`, `&String` | `bool` | Checks whether `s` starts with `prefix` |
| `s.ends_with(suffix)` | `str`, `String`, `&str`, `&String` | `bool` | Checks whether `s` ends with `suffix` |
| `s.trim()` | `str`, `String`, `&str`, `&String` | `String` | Trims leading/trailing ASCII whitespace |
| `s.split(delim)` | `str`, `String`, `&str`, `&String` | `Vec[String]` | Splits `s` by `delim` into a `Vec[String]` |

### Built-in Functions

- **`println(...)` / `print(...)`**:
  - No arguments: `println()` prints a newline.
  - One argument: prints any primitive, `str`, or `String` (e.g., `println(42)`).
  - Format string: first argument is a `str` literal with `{}` placeholders:
    ```krypt
    println("name={}, score={}", name, score)
    ```
- **`assert(cond: bool, msg: str)`**:
  Aborts with exit code `1` and prints `assertion failed: <msg>` to `stderr` if `cond` is `false`.

---

## 14. Compiler Diagnostics & Common Errors

`kryptc` prints source-annotated diagnostics showing the file, line, column, underlined source span, and a fix hint when applicable:

```text
error: use of moved value 's' (moved at line 7)
  --> examples/bad.kr:8:18
  |
8 |     println("{}", s)
  |                   ^
  help: borrow with '&s' or duplicate with 's.clone()'
```

Common error categories:
1. **Indentation errors**: Mixing tabs with spaces or dedenting to an unknown column.
2. **Type mismatches**: Passing `i32` where `i64` is expected (use `as` to cast explicitly).
3. **Immutability errors**: Assigning to a `let` variable or taking `&mut` on an immutable binding.
4. **Ownership / Borrow errors**: Use-after-move, mutating while shared-borrowed, or creating two active `&mut` references.
5. **Missing return path**: A function with `-> Type` that doesn't return on every branch.

---

## 15. Methods & `impl` Blocks

Attach associated functions and instance methods to any `struct`, `enum`, or primitive type using `impl`:

```krypt
struct Counter:
    value: i64

impl Counter:
    # Associated function (no self)
    def new(start: i64) -> Counter:
        return Counter(value: start)

    # Shared borrow receiver
    def get(&self) -> i64:
        return self.value

    # Mutable borrow receiver
    def add(&mut self, delta: i64):
        self.value += delta

    # By-value receiver (moves ownership if non-Copy)
    def into_value(self) -> i64:
        return self.value
```

Inside `impl` and `trait`, `Self` refers to the implementing type.

---

## 16. Collections & Memory Primitives (`Vec`, `&[T]`, `Box`, `HashMap`)

### `Vec[T]` (Dynamic Heap Array)

Create vectors with literals (`[1, 2, 3]`), `Vec[T].new()`, or `Vec.new()` (when annotated):

```krypt
let mut nums = [10, 20, 30]
nums.push(40)
nums[0] = 5               # Bounds-checked indexing
let last = nums.pop()     # Returns Option[i64]
let maybe = nums.get(2)   # Returns Option[i64]
let borrowed = nums.at(1) # Bounds-checked &T borrow (works for non-Copy elements too)
```

`Vec[T]` is owned and automatically frees its elements and buffer at scope exit.

### Slices (`&[T]`)

Borrow a read-only view of a `Vec[T]` via `.as_slice()` or `&vec` (when typed `&[T]`):

```krypt
def sum(xs: &[i64]) -> i64:
    let mut total = 0
    for x in xs:
        total += x
    return total
```

### `Box[T]` (Owned Heap Pointer)

Allocate a single value on the heap—ideal for recursive structs like linked lists and trees:

```krypt
struct Node:
    val: i64
    next: Option[Box[Node]]

let b = Box.new(42)
assert(*b == 42, "deref Box")
let val = b.into_inner()  # Moves value out and frees the Box
```

### `HashMap[K, V]` (Hash Table)

An owned hash map supporting integer, `bool`, `str`, and `String` keys:

```krypt
let mut scores: HashMap[str, i64] = HashMap.new()
scores.insert("alice", 10)
assert(scores.contains_key("alice"), "key present")

match scores.get("alice"):
    case Some(v):
        println("alice = {}", v)
    case None:
        println("not found")

let removed = scores.remove("alice")
```

For `HashMap[String, V]`, lookup methods (`.get()`, `.contains_key()`, `.remove()`) also accept `str` or `&String` without moving the key.

---

## 17. Traits & Generics

Define shared behavior with `trait` and implement it with `impl Trait for Type:`. Generic functions, structs, enums, and `impl` blocks are **monomorphized** at compile time with zero runtime overhead:

```krypt
trait Summarizable:
    def summary(&self) -> i64

struct Pair[A, B]:
    first: A
    second: B

impl[A, B] Pair[A, B]:
    def get_first(&self) -> A:
        return self.first

def print_summary[T: Summarizable](item: &T):
    println("Summary = {}", item.summary())
```

Multiple trait bounds can be combined with `+` (e.g., `[T: Printable + Clone]`).

### Dynamic Dispatch (`&dyn Trait` / `&mut dyn Trait`)

When you need heterogeneous collections or runtime polymorphism without monomorphizing per concrete type, borrow concrete values behind a trait object reference (`&dyn Trait` or `&mut dyn Trait`):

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
    println("{}", item.describe())

def main():
    let srv = Server(port: 8080)
    let wrk = Worker(id: 1)
    inspect(&srv)

    let items: Vec[&dyn Describable] = [&srv, &wrk]
    for it in items:
        println("{}", it.describe())
```

Under the hood, `&dyn Trait` lowers to a compact fat pointer (`{ data*, vtable* }`) in C99. Traits used with `dyn` require object-safe `&self` or `&mut self` methods (no `Self` in method parameters or return types).

---

## 18. Low-Level Systems & C FFI (`unsafe`, Raw Pointers, `extern "C"`)

Krypt isolates low-level memory operations inside `unsafe:` blocks (or `unsafe def` functions):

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
        let buf = malloc(16 as usize)
        free(buf)
```

Rules enforced by `kryptc`:
- Creating raw pointers (`&x as *T`) and calling `.is_null()` are safe.
- Dereferencing `*ptr`, writing `*ptr = val`, `.offset(n)`, and calling `extern "C"` or `unsafe def` functions require an `unsafe:` block.

---

## 19. Modules & `krypt.toml` Projects

### Multi-file Imports

Split code across `.kr` files and import with `import`:

```krypt
import math          # Resolves math.kr or math/mod.kr
import utils.helpers # Resolves utils/helpers.kr

def main():
    println("{}", math.add(2, 3))
```

### `krypt.toml` Manifest

Run `kryptc init my_app` to scaffold a project:

```toml
[package]
name = "my_app"
version = "0.3.0"
entry = "src/main.kr"

[build]
libs = ["m"]
cc_flags = ["-O2"]
```

Inside a project directory, run `kryptc check`, `kryptc build`, or `kryptc run` without needing to pass a file path.

---

## 20. Core Standard Library (`std.fs`, `std.io`, `std.env`) & `?` Operator

### The `?` Error Propagation Operator

Use `?` on `Result[T, E]` or `Option[T]` inside a function returning a compatible `Result` or `Option` to unwrap the success value or return early on `Err` / `None`:

```krypt
import std.fs

def load_config(path: str) -> Result[i64, str]:
    let text = std.fs.read_to_string(path)?
    return Ok(text.len())

def main() -> Result[(), str]:
    let bytes = load_config("krypt.toml")?
    println("Config bytes = {}", bytes)
    return Ok(())
```

### `std.fs` (Filesystem)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.fs.read_to_string(path)` | `(str \| &String) -> Result[String, str]` | Reads a file into an owned `String` |
| `std.fs.write_file(path, content)` | `(str \| &String, str \| &String) -> Result[(), str]` | Writes text to a file (creating or overwriting) |
| `std.fs.exists(path)` | `(str \| &String) -> bool` | Checks if a file exists and is readable |

### `std.io` (Standard Input & Error Output)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.io.read_line()` | `() -> Result[String, str]` | Reads a line from `stdin` (strips trailing `\n`/`\r\n`) |
| `std.io.eprintln(...)` | `(...) -> ()` | Prints formatted output with `{}` placeholders to `stderr` + newline |
| `std.io.eprint(...)` | `(...) -> ()` | Prints formatted output to `stderr` without a newline |

### `std.env` (Process Arguments & Environment)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.env.args()` | `() -> Vec[String]` | Returns command-line arguments (`args.at(0)` is the executable) |
| `std.env.var(name)` | `(str \| &String) -> Option[String]` | Reads an environment variable if present |

### Built-in `@test` Runner (`kryptc test`)

Mark zero-parameter functions (returning `()` or `Result[(), str/String]`) with `@test` and execute them with `kryptc test`:

```krypt
@test
def test_math():
    assert(2 + 2 == 4, "basic arithmetic")

@test
def test_fallible() -> Result[(), str]:
    let _text = std.fs.read_to_string("krypt.toml")?
    return Ok(())
```

---

## 21. Closures, Function Types & Higher-Order Methods

### Function Types (`fn(...) -> ...`) & Lambdas (`|...| ...`)

Pass named functions (`def`) or inline closures (`|x| expr`) as first-class values:

```krypt
def double(x: i64) -> i64:
    return x * 2

def apply(f: fn(i64) -> i64, val: i64) -> i64:
    return f(val)

def main():
    assert(apply(double, 21) == 42, "named fn")

    let factor = 3
    let scale: fn(i64) -> i64 = |x: i64| x * factor
    println("scaled = {}", scale(7))
```

Closures may capture outer `Copy` values (`i64`, `bool`, `str`, `&T`) by value on the stack with zero heap allocation. To guarantee memory safety without a GC, closures that capture local variables cannot be returned from their enclosing function.

### Higher-Order Methods on `Vec[T]` & `&[T]`

| Method | Signature | Description |
|--------|-----------|-------------|
| `.map(f)` | `fn(T) -> U` → `Vec[U]` | Transforms each element into a new `Vec[U]` |
| `.filter(pred)` | `fn(T) -> bool` → `Vec[T]` | Keeps elements where `pred` returns `true` |
| `.any(pred)` | `fn(T) -> bool` → `bool` | Short-circuiting check if any element matches |
| `.all(pred)` | `fn(T) -> bool` → `bool` | Short-circuiting check if all elements match |
| `.for_each(f)` | `fn(T) -> ()` → `()` | Calls `f` for every element |

```krypt
let nums = [1, 2, 3, 4, 5]
let evens = nums.filter(|x| x % 2 == 0).map(|x| x * 10)
```

---

## 22. Complete Examples & Roadmap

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
- [`examples/hashmap_and_tests.kr`](examples/hashmap_and_tests.kr) — `HashMap[K, V]`, string helpers, and `@test` functions
- [`examples/closures_and_hof.kr`](examples/closures_and_hof.kr) — `fn(...)` types, capturing closures, `.map()`, `.filter()`, `.any()`, `.all()`
- [`examples/dyn_traits.kr`](examples/dyn_traits.kr) — `dyn Trait` fat-pointer vtable dispatch and `Vec[&dyn Trait]`
- [`examples/modules_demo/`](examples/modules_demo/) — Multi-file `import` + `krypt.toml` project

### Formatting & Language Server (`kryptc fmt` & `kryptc lsp`)

- **Formatter (`kryptc fmt`)**: Normalizes indentation to 4 spaces, strips trailing whitespace, standardizes operator/comma/colon spacing, and preserves strings and `#` comments (`--check` exits non-zero if changes are needed):
  ```bash
  kryptc fmt src/main.kr
  kryptc fmt --check examples/dyn_traits.kr
  ```
- **Built-in LSP (`kryptc lsp`)**: Starts a zero-dependency Language Server over standard I/O (`textDocument/publishDiagnostics` and type/signature `textDocument/hover` for IDE integrations).

### Planned Roadmap (Beyond v0.3.5)

- **v0.4**: Direct native backend option (Cranelift / LLVM) alongside C99 output, macro system, and full VS Code LSP client wiring.
