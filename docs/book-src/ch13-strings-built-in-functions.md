# 13. Strings & Built-in Functions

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
