# 20. Core Standard Library (`std.fs`, `std.io`, `std.env`) & `?` Operator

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
