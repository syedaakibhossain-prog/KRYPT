# 5. Variables, Mutability, and Types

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
| `Option[T]` | Optional value (`Some(v)` / `None`) | Tagged struct | If `T` is `Copy` |
| `Result[T, E]` | Success or error (`Ok(v)` / `Err(e)`) | Tagged union | If `T` and `E` are `Copy` |
