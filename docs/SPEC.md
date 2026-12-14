# Krypt Language Specification (v0.3.6)

**Krypt** (`.kr`) is a statically typed, compiled systems programming language combining **Pythonic readability** (significant indentation, `def`, `:`, concise type inference) with **Rust-inspired safety and zero-cost abstractions** (value semantics, ownership, simplified borrowing, algebraic data types, traits, monomorphized generics, pattern matching, and isolated `unsafe` FFI), compiling via C99 + GCC to native binaries.

---

## 1. Design Philosophy

1. **Readable by default**: Indentation-delimited blocks, minimal punctuation, Python-style `def`, `elif`, `and`/`or`/`not`, and `[]` for generic type arguments (`Option[i64]`, `Result[T, E]`, `Vec[T]`, `Box[T]`).
2. **No garbage collector**: Memory is managed deterministically at compile time through **ownership** and **RAII (`drop`)**.
3. **Ergonomic borrowing**: Values move by default unless `Copy`. References (`&T`, `&mut T`) enforce aliasing XOR mutability within lexical scopes without requiring explicit lifetime annotations (`'a`).
4. **Explicit failure & nullability**: No `null` pointers or unchecked exceptions—use `Option[T]` and `Result[T, E]` with `match` and `?` error propagation.
5. **Isolated unsafe & C FFI**: Raw pointers (`*T`, `*mut T`) and `extern "C"` calls are explicitly gated behind `unsafe:` blocks and `unsafe def` functions.
6. **Inspectable native output**: Compiles to clean, human-readable ISO C99 compiled with `gcc`.

---

## 2. Lexical Structure

- **Comments**: `#` to end of line.
- **Blocks**: Introduced by `:` followed by `NEWLINE` and increased indentation (`INDENT`). Consistent spaces (4 recommended; tabs are rejected to prevent ambiguity).
- **Line continuation**: Newlines and indentation are ignored inside `(...)` and `[...]`.
- **Identifiers**: `[A-Za-z_][A-Za-z0-9_]*`.
- **Keywords**:
  `def`, `fn`, `let`, `mut`, `struct`, `enum`, `trait`, `impl`, `dyn`, `self`, `match`, `case`,
  `if`, `elif`, `else`, `while`, `for`, `in`, `break`, `continue`, `return`,
  `and`, `or`, `not`, `true`, `false`, `as`, `unsafe`, `extern`, `import`

---

## 3. Type System

### 3.1 Primitive Types
| Type | C99 Representation | Copy? | Notes |
|------|--------------------|-------|-------|
| `i8`, `i16`, `i32`, `i64`, `isize` | `int8_t` .. `int64_t`, `ptrdiff_t` | Yes | Integer literals default to `i64` |
| `u8`, `u16`, `u32`, `u64`, `usize` | `uint8_t` .. `uint64_t`, `size_t` | Yes | Unsigned integers |
| `f32`, `f64` | `float`, `double` | Yes | Float literals default to `f64` |
| `bool` | `bool` | Yes | `true` / `false` |
| `str` | `const char*` | Yes | Immutable string slice/literal |
| `String` | `KryptString` | **No** | Owned heap-allocated UTF-8 buffer, auto-dropped |
| `()` | `void` | Yes | Unit type (implicit default return type) |

### 3.2 References, Pointers, Collections & ADTs
- **References**: `&T` (shared immutable reference, `Copy`), `&mut T` (exclusive mutable reference, non-`Copy` / linear).
- **Raw Pointers**: `*T` (`const T*`, `Copy`), `*mut T` (`T*`, `Copy`). Dereferencing requires `unsafe:`.
- **Collections & Heap Primitives**:
  - `Vec[T]` — Growable owned heap array (`[1, 2, 3]`, `Vec.new()`, `.push()`, `.pop()`, `.get()`, `.at()`, bounds-checked `[i]`).
  - `HashMap[K, V]` — Owned open-addressed hash map for integer, `bool`, `str`, and `String` keys (`HashMap.new()`, `.insert()`, `.get()`, `.contains_key()`, `.remove()`, `.len()`).
  - `&[T]` — Read-only borrowed slice (`Copy`).
  - `Box[T]` — Owned single-value heap allocation (`Box.new(v)`, `*b`, `.into_inner()`), enabling recursive data structures.
- **Functions & Closures**: `fn(T1, T2) -> R` first-class function values, `|x| expr` closures (with stack capture of `Copy` variables and escape checks), and higher-order `.map()`, `.filter()`, `.any()`, `.all()`, `.for_each()` on `Vec[T]` and `&[T]`.
- **Dynamic Dispatch (`dyn Trait`)**: `&dyn Trait` and `&mut dyn Trait` fat-pointer vtable objects (`{ void* data; const VTable_Trait* vtable; }`) for object-safe `&self`/`&mut self` traits, supporting coercions from `&Concrete` / `&mut Concrete` and `Vec[&dyn Trait]`.
- **Strings**: `str` and `String` provide `.len()`, `.contains()`, `.starts_with()`, `.ends_with()`, `.trim()`, `.split()`, `.clone()`, `.as_str()`, and `.push_str()`.
- **Structs & Enums**: User-defined product types (`struct`) and tagged unions (`enum`), supporting generic parameters (`struct Pair[A, B]:`) and `impl` / `trait` methods. Both move by default unless borrowed via `&` / `&mut`.
- **Built-in ADTs**:
  - `Option[T]` (`Some(value)`, `None`)
  - `Result[T, E]` (`Ok(value)`, `Err(error)`)
  - Both support `?` early-return error propagation.

---

## 4. Ownership & Simplified Borrowing

1. **Single Owner**: Every non-`Copy` value has a single owner variable.
2. **Move Semantics**: Assigning `let b = a` or passing `consume(a)` transfers ownership out of `a`. Reading or borrowing `a` afterward is a compile-time **Use-After-Move** error.
3. **Reassignment**: Assigning a new value to a moved `mut` variable (`a = String.from("new")`) restores ownership.
4. **Shared Borrows (`&x`)**: Multiple `&x` borrows may coexist; while active, `x` cannot be mutated or moved.
5. **Mutable Borrows (`&mut x`)**: Requires `let mut`; at most one `&mut x` may be active, blocking reads, writes, and moves of `x`.
6. **No Dangling References**: Returning `&local` from a function is rejected at compile time.
7. **Deterministic Drop**: Owned values (`String`, `Vec[T]`, `Box[T]`, structs/enums with owned fields) still in an `Owned` state at scope exit emit automatic cleanup calls before block exit, `break`, `continue`, `return`, or `?`.
8. **Borrow-Aware Field Access**: Reading/borrowing fields or invoking non-mutating methods on non-`Copy` struct fields (`&s.field`, `s.field.as_str()`, `s.field.clone()`) does not move ownership; moving a non-`Copy` field out by value remains rejected, and `&mut` method/borrow validation traces nested field chains back to the root owner/reference.

---

## 5. Modules, Standard Library & FFI

- **Modules & Manifest**: `import foo.bar` loads `.kr` / `mod.kr` files; `krypt.toml` configures `[package]` (`name`, `version`, `entry`) and `[build]` (`libs`, `cc_flags`).
- **Core Standard Library**:
  - `std.fs` (`read_to_string`, `write_file`, `exists`)
  - `std.io` (`read_line`, `eprintln`, `eprint`)
  - `std.env` (`args`, `var`)
- **C FFI**: `extern "C":` declarations callable inside `unsafe:` blocks.

---

## 6. Roadmap

- **v0.1 – v0.3.6 (Implemented)**: Indentation-aware lexer, recursive-descent/Pratt parser, ownership & borrow checker (including borrow-aware struct field reads and root mutability tracing), C99 RAII codegen, `impl` methods, traits, `&dyn Trait` vtable dispatch, monomorphized generics, `Vec[T]`/`&[T]`/`Box[T]`/`HashMap[K, V]`, string helpers, closures (`fn(T) -> U`) & higher-order collection methods, `unsafe:`/`*T`/`extern "C"`, multi-file `import` + `krypt.toml`, `?` operator, `std.fs`/`std.io`/`std.env`, `@test` runner (`kryptc test`), formatter (`kryptc fmt`), and built-in LSP server (`kryptc lsp`).
- **v0.4 (Next)**: Optional Cranelift/LLVM direct native backend alongside C99 output.
