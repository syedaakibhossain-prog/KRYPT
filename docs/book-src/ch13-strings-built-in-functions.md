# 13. Strings & Built-in Functions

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
