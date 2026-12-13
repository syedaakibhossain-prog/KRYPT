# Krypt Language Specification (v0.1 Draft)

**Krypt** (`.kr`) is a statically typed, compiled systems programming language combining **Pythonic readability** (significant indentation, `def`, `:`, concise type inference) with **Rust-inspired safety and zero-cost abstractions** (value semantics, ownership, simplified borrowing, algebraic data types, and pattern matching), compiling via C99 + GCC to native binaries.

---

## 1. Design Philosophy

1. **Readable by default**: Indentation-delimited blocks, minimal punctuation, Python-style `def`, `elif`, `and`/`or`/`not`, and `[]` for generic type arguments (`Option[i64]`, `Result[T, E]`).
2. **No garbage collector**: Memory is managed deterministically at compile time through **ownership** and **RAII (`drop`)**.
3. **Ergonomic borrowing**: Values move by default unless `Copy`. References (`&T`, `&mut T`) enforce aliasing XOR mutability within lexical scopes without requiring explicit lifetime annotations (`'a`) in v0.1.
4. **Explicit failure & nullability**: No `null` pointers or unchecked exceptions—use `Option[T]` and `Result[T, E]` with `match`.
5. **Inspectable native output**: Compiles to clean, human-readable C99 compiled with `gcc`.

---

## 2. Lexical Structure

- **Comments**: `#` to end of line.
- **Blocks**: Introduced by `:` followed by `NEWLINE` and increased indentation (`INDENT`). Consistent spaces (4 recommended; tabs are rejected to prevent ambiguity).
- **Line continuation**: Newlines and indentation are ignored inside `(...)`, `[...]`, and `{...}`.
- **Identifiers**: `[A-Za-z_][A-Za-z0-9_]*`.
- **Keywords**:
  `def`, `let`, `mut`, `struct`, `enum`, `match`, `case`, `if`, `elif`, `else`,
  `while`, `for`, `in`, `break`, `continue`, `return`, `and`, `or`, `not`,
  `true`, `false`, `as`, `unsafe`, `extern`

---

## 3. Type System

### 3.1 Primitive Types
| Type | C99 Representation | Copy? | Notes |
|------|--------------------|-------|-------|
| `i8`, `i16`, `i32`, `i64` | `int8_t` .. `int64_t` | Yes | Integer literals default to `i64` |
| `u8`, `u16`, `u32`, `u64` | `uint8_t` .. `uint64_t` | Yes | Unsigned integers |
| `f32`, `f64` | `float`, `double` | Yes | Float literals default to `f64` |
| `bool` | `bool` | Yes | `true` / `false` |
| `str` | `const char*` | Yes | Immutable string slice/literal |
| `String` | `KryptString` | **No** | Owned heap-allocated UTF-8 buffer, auto-dropped |
| `()` | `void` | Yes | Unit type (implicit default return type) |

### 3.2 Composite & Built-in Generic Types
- **References**: `&T` (shared immutable reference, `Copy`), `&mut T` (exclusive mutable reference, non-`Copy` / linear).
- **Structs**: Product types. A `struct` is `Copy` only if explicitly trivial or all its fields are `Copy` (in v0.1, structs without owned heap fields like `String` are `Copy` only if all fields are `Copy`? **Rule in v0.1**: primitive types and `&T` are `Copy`; `struct` and `enum` move by default to teach explicit ownership, unless cloned/borrowed, or `Copy` if all fields are primitive — let's make user `struct`/`enum` **move by default** so ownership semantics are consistent and predictable, and `&T` borrows are effortless!).
- **Enums**: Tagged unions with unit or payload variants:
  ```krypt
  enum Shape:
      Circle(f64)
      Rect(f64, f64)
      Point
  ```
- **Built-in ADTs**:
  - `Option[T]` with constructors `Some(value)` and `None`
  - `Result[T, E]` with constructors `Ok(value)` and `Err(error)`

---

## 4. Ownership & Simplified Borrowing (v0.1)

1. **Single Owner**: Every non-`Copy` value has a single owner variable.
2. **Move Semantics**: Assigning `let b = a` or passing `consume(a)` transfers ownership out of `a`. Reading or borrowing `a` afterward is a compile-time **Use-After-Move** error.
3. **Reassignment**: Assigning a new value to a moved `mut` variable (`a = String.from("new")`) restores ownership.
4. **Shared Borrows (`&x`)**:
   - Multiple `&x` borrows may coexist.
   - While `&x` is active in scope, `x` cannot be mutated or moved.
5. **Mutable Borrows (`&mut x`)**:
   - Requires `x` to be declared `let mut`.
   - At most one `&mut x` may be active at a time.
   - While `&mut x` is active, `x` cannot be read, mutated directly, moved, or borrowed again.
6. **Deterministic Drop**: Owned values (`String`, structs/enums containing `String`) still in an `Owned` state at scope exit automatically emit cleanup calls before `return` / block exit.

---

## 5. Syntax Tour

```krypt
struct Point:
    x: i64
    y: i64

enum Eval:
    Value(i64)
    Missing

def manhattan(p: &Point) -> i64:
    return p.x + p.y

def safe_div(a: i64, b: i64) -> Option[i64]:
    if b == 0:
        return None
    return Some(a / b)

def main() -> i64:
    let origin = Point(x: 3, y: 4)
    let dist = manhattan(&origin)
    println("Manhattan distance: {}", dist)

    let res = safe_div(42, 6)
    match res:
        case Some(val):
            println("Result = {}", val)
        case None:
            println("Division by zero")

    return 0
```

---

## 6. Roadmap

- **v0.1 (Current)**: Indentation-aware lexer, recursive-descent/Pratt parser, type checker + ownership/borrow checker, `Option`/`Result`/`String` runtime, C99 codegen + `gcc` driver.
- **v0.2**: `impl` blocks & `self`/`&self`/`&mut self` methods, user-defined generics & traits/protocols, slices `&[T]` and `Vec[T]`.
- **v0.3**: `unsafe:` blocks, raw pointers `*T` / `*mut T`, `extern "C"` FFI, module system (`import`), and `krypt.toml` build tool.
- **v0.4**: Optional Cranelift/LLVM native backend alongside C99 output.
