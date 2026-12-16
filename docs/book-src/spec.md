# Krypt Language Specification (v0.7.0 development)

This document describes the behavior of the development compiler in this checkout. It distinguishes compile-time rules from runtime checks. The roadmap describes future work and makes no compatibility commitment for those versions.

---

## 1. Design Philosophy

1. Krypt uses indentation, typed functions and inferred local bindings. Generic arguments use square brackets.
2. Ownership determines which binding is responsible for a value. The compiler plans cleanup and the generated program releases owned storage at scope exits.
3. Borrowing uses lexical scopes without explicit lifetime parameters. A value can have several shared readers or one exclusive writer.
4. Use `Option[T]` for absence and `Result[T, E]` for recoverable failure. Failed runtime assertions and invalid bounds can terminate execution.
5. Raw pointer dereferences and calls to foreign functions require an unsafe context. The caller is responsible for pointer validity and the foreign contract.
6. The compiler emits C99 and invokes GCC to build native executables.

---

## 2. Lexical Structure

- **Comments**: `#` to end of line.
- **Blocks**: Introduced by `:` followed by `NEWLINE` and increased indentation (`INDENT`). Consistent spaces (4 recommended; tabs are rejected to prevent ambiguity).
- **Line continuation**: Newlines and indentation are ignored inside `(...)` and `[...]`.
- **Identifiers**: `[A-Za-z_][A-Za-z0-9_]*`.
- **Keywords**:
  `def`, `fn`, `let`, `mut`, `struct`, `enum`, `trait`, `impl`, `dyn`, `self`, `match`, `case`,
  `if`, `elif`, `else`, `while`, `for`, `in`, `break`, `continue`, `return`,
  `and`, `or`, `not`, `true`, `false`, `as`, `unsafe`, `extern`, `import`, `parallel`, `spawn`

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
| `String` | `KryptString` | **No** | Owned heap buffer with a byte length and automatic cleanup |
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
- `str` is a borrowed or static string view. Both `str` and `String` support `len`, `contains`, `starts_with`, `ends_with`, `trim` and `split`. A `String` also supports `clone` and `as_str`. Appending with `push_str` requires mutable access. Lengths count bytes. The C string interface depends on NUL termination.
- **Built-in Machine Learning Types**: `Tensor` (owned heap 2D `f64` matrix with RAII drop, `Send + Sync`), `Tape` (owned reverse-mode autograd graph arena, `!Send + !Sync`), and `Var` (`Copy` node handle, `!Send + !Sync`).
- **Concurrency Types**: `JoinHandle[T]` (scoped, non-escaping linear thread handle auto-joined at `parallel:` exit or scope drop), `Channel[T]` (thread-safe MPMC blocking queue), and `Mutex[T]` (mutual-exclusion guard with `.with(|v| ...)` / `.get()` / `.set()`).
- **Structs & Enums**: User-defined product types (`struct`) and tagged unions (`enum`), supporting generic parameters (`struct Pair[A, B]:`) and `impl` / `trait` methods. Both move by default unless borrowed via `&` / `&mut`.
- **Built-in ADTs**:
  - `Option[T]` (`Some(value)`, `None`), supporting `.is_some()`, `.is_none()`, `.unwrap_or(default)`
  - `Result[T, E]` (`Ok(value)`, `Err(error)`), supporting `.is_ok()`, `.is_err()`, `.unwrap_or(default)`
  - Both support `?` early-return error propagation. `Option[T]` is `Copy` if `T` is `Copy`. `Result[T, E]` is `Copy` if both `T` and `E` are `Copy`.

---

## 4. Ownership & Simplified Borrowing

1. **Single Owner**: Every non-`Copy` value has a single owner variable.
2. For a non-`Copy` binding, assigning `let b = a` or passing `consume(a)` transfers ownership out of `a`. Reading or borrowing `a` afterward is a compile-time **Use-After-Move** error.
3. **Reassignment**: Assigning a new value to a moved `mut` variable (`a = String.from("new")`) restores ownership.
4. **Shared Borrows (`&x`)**: Multiple `&x` borrows may coexist; while active, `x` cannot be mutated or moved.
5. **Mutable Borrows (`&mut x`)**: Requires `let mut`; at most one `&mut x` may be active, blocking reads, writes, and moves of `x`.
6. **No Dangling References**: Returning `&local` from a function is rejected at compile time.
7. **Deterministic Drop**: Owned values (`String`, `Vec[T]`, `Box[T]`, structs/enums with owned fields) still in an `Owned` state at scope exit emit automatic cleanup calls before block exit, `break`, `continue`, `return`, or `?`.
8. **Borrow-Aware Field Access**: Reading/borrowing fields or invoking non-mutating methods on non-`Copy` struct fields (`&s.field`, `s.field.as_str()`, `s.field.clone()`) does not move ownership; moving a non-`Copy` field out by value remains rejected, and `&mut` method/borrow validation traces nested field chains back to the root owner/reference.

### Control flow and return coverage

A function with a non-unit return type must return a compatible value on every path that reaches its end. The compiler checks this after resolving types and patterns.

- Conditions run in source order. An `if` without an `else` has a path that skips the body.
- A `match` without complete coverage has a path that skips every arm. In an exhaustive match, only the arm paths count. The checker and C backend use the same coverage decision.
- A `for` loop evaluates its iterator once. A `continue` advances that iterator or reevaluates the nearest `while` condition. A `break` exits only the innermost loop.
- Return checking conservatively allows zero iterations, even for a constant condition. A return inside a loop alone cannot establish coverage. A trailing `return` covers the remaining path.
- Move analysis follows reachable edges until the incoming set of possibly moved bindings stops changing. Both fallthrough and `continue` feed the loop header. Reinitialization before the next use is sufficient. A move before `break` reaches the loop exit.
- The graph models whole statements and branch conditions. Move checks within a single expression remain conservative. The generated program evaluates the right operand of `and` or `or` only when needed.
- Loans are lexical. The compiler follows direct aliases of borrowed parameters, keeps local views tied to their owners and can reject assignments or returns with an unknown origin. It conservatively rejects assignment of capturing closure environments and borrowing parallel-local storage from a spawned task.
- Cleanup uses reverse declaration order and live flags. A loop exit unwinds the active iteration scopes. A function exit, including propagation through `?`, unwinds all live scopes.

For example, the two cases below cover every Boolean input.

```krypt
def choose(flag: bool) -> i64:
    match flag:
        case true:
            return 1
        case false:
            return 0
```

---

## 5. Modules, Standard Library & FFI

- **Modules & Manifest**: `import foo.bar` loads `.kr` / `mod.kr` files; `krypt.toml` configures `[package]` (`name`, `version`, `entry`) and `[build]` (`libs`, `cc_flags`).
- **Core Standard Library**:
  - `std.math` (`abs`, `clamp`, `lerp`)
  - `std.stats` (`sum`, `mean`, `variance`)
  - `std.fs` (`read_to_string`, `write_file`, `exists`)
  - `std.io` (`read_line`, `eprintln`, `eprint`)
  - `std.env` (`args`, `var`)
  - `std.ml` (`load_csv`, `slice_train`, `slice_test`, `standardize`, `minmax_scale`, `mse`, `accuracy`, `adam_step`)
- Each file imports the standard modules it uses. A source package is loaded once per compilation. Its functions require the module prefix, either `std.stats.sum` or `stats.sum`. A local variable shadows the short module name.
- The public C99 runtime interface is `runtime/krypt_rt_v1.h`. Code outside the compiler must avoid depending on generated layouts for containers, results, tensors and closures.
- **C FFI & Auto-Linking**: `extern "C":` declarations callable inside `unsafe:` blocks. On non-Windows targets, `kryptc` links `-lm` for math and `-pthread` for threads as needed.

### Source packages and native calls

Source packages contain top-level functions. Imports do not inject bare function names into user code. Module-qualified calls resolve to the package function even if the caller defines a function with the same short name. Compiler builds embed the package source and the native runtime.

| Function | Signature | Contract |
|---|---|---|
| `std.math.abs` | `(f64) -> f64` | Returns the absolute value. Both signed zeros yield positive zero. |
| `std.math.clamp` | `(f64, f64, f64) -> f64` | Takes a value and inclusive lower and upper bounds. Asserts `low <= high`. |
| `std.math.lerp` | `(f64, f64, f64) -> f64` | Computes `start * (1.0 - weight) + end * weight`. |
| `std.stats.sum` | `(&[f64]) -> f64` | Adds in iteration order, beginning at `0.0`. |
| `std.stats.mean` | `(&[f64]) -> Option[f64]` | Returns `None` on empty input and the arithmetic mean otherwise. |
| `std.stats.variance` | `(&[f64]) -> Option[f64]` | Returns `None` on empty input. Uses the mean squared deviation with divisor `N`. |

The native v1 header exposes a C99 source interface for file operations, line input and environment lookup. On success, reads return a NUL-terminated buffer and its byte length excluding the terminator. The caller owns this buffer and releases it once with `krypt_rt_v1_free`. Failure returns a static message and clears the output pointer and count. The environment owns the value returned by `krypt_rt_v1_env`. Generated layouts are private implementation details.

---

## 6. Structured Concurrency (`parallel:` / `spawn`)

1. **Structured Region**: `spawn <expr>` is only valid inside a lexical `parallel:` block and yields a `JoinHandle[T]`.
2. **Non-Escaping Handles**: `JoinHandle[T]` values cannot be returned, stored in outer variables/collections, or transferred into another `spawn`. Any unjoined handle in scope is automatically joined at the end of its `parallel:` block (in reverse declaration order).
3. **`Send` / `Sync` & Borrow Locking**: Moving values into `spawn` or sharing them via `Channel[T]`/`Mutex[T]` requires `Send`; sharing `&T` across `spawn` requires `Sync` and excludes borrowed references from escaping their `parallel:` stack frame. Active `spawn` borrows remain locked across the entire `parallel:` region until all tasks finish.

---

## 7. Numerical computing

- `Tensor` stores a dense, row-major matrix of `f64` values. Matrix multiplication requires matching inner dimensions. Row bias addition requires a `1 x C` bias for an `N x C` input. Invalid indexing and incompatible arithmetic shapes cause runtime errors.
- A `Var` indexes one `Tape`. Use handles only on the tape that created them. Registering an input or parameter stores a copy. `value` and `grad` also return owned copies.
- `backward` resets the tape's gradient buffers, seeds the supplied node with ones and adds contributions along the reverse paths. Use a fresh tape for each new graph.
- `cross_entropy_loss` consumes raw finite logits of shape `N x C` with `N > 0` and `C >= 2`. Targets are either `N x 1` integral class indices in `[0, C)` or `N x C` probabilities in `[0, 1]` with each row summing to one within `1e-6`. The loss is averaged over rows.
- `std.ml.accuracy` uses a threshold of `0.5` for one-column predictions and targets. For multiclass data it uses the first maximum in each row and accepts class indices or dense targets. Empty predictions and incompatible target shapes are runtime errors.
- `std.ml.adam_step` requires matching parameter, gradient and moment shapes, a positive step and a finite nonnegative learning rate.
- `Tensor.save` and `Tensor.load` use the `KTENSOR1` format for one matrix. Dimensions are two native-order `i64` values followed by row-major `f64` data. This format contains no network topology, optimizer configuration or training history.

---

## 8. Roadmap

| Version | Scope |
|---|---|
| v0.4.1 | Stabilized loop moves, reference returns, cross-entropy and input validation. |
| v0.5.0 | Added source tracking, typed statements and control flow for checking returns. |
| v0.6.0 | Extended move analysis across loops and branches, tracked borrow origins and planned cleanup. |
| v0.7.0 development | Bundled source packages, shared native signatures and the versioned C99 interface. |
| v0.8.0 planned | Float32 tensors, lower autograd memory use, gradient checks, mini-batches, faster matrix multiplication, model serialization and inference. |
| v0.9.0 planned | Diagnostics, editor tooling, compatibility tests, package management, benchmarks and the language specification. |
| v1.0.0 goal | Defined language semantics, compatibility commitments and documented memory safety boundaries. |
