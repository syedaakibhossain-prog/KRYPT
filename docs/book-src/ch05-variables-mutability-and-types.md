# 5. Variables, Mutability, and Types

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
