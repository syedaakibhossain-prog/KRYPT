# 20. Core Standard Library (`std.fs`, `std.io`, `std.env`) & `?` Operator

### The `?` Error Propagation Operator

Writing `match` around every fallible `Result` or `Option` call gets repetitive quickly. Appending `?` automatically:
- **Unwraps `Ok(val)` / `Some(val)`** and yields `val`, OR
- **Early-returns `Err(e)` / `None`** from the enclosing function (cleaning up all owned locals before returning!).

```krypt
import std.fs
import std.env
import std.io

def count_lines(path: &String) -> Result[i64, str]:
    let content = std.fs.read_to_string(path)?
    let lines = content.split("\n")
    return Ok(lines.len())

def main() -> Result[(), str]:
    let args = std.env.args()
    if args.len() < 2:
        std.io.eprintln("usage: count_lines <file>")
        return Err("missing file argument")

    let path = args.at(1)
    if not std.fs.exists(path):
        return Err("file does not exist")

    let n = count_lines(path)?
    println("lines = {}", n)
    return Ok(())
```

### Standard Library Modules

Import standard modules explicitly at the top of your file (e.g. `import std.fs`). Calls work both qualified (`std.fs.exists(...)`) and by short module name (`fs.exists(...)`).

#### `std.fs` (Filesystem)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.fs.read_to_string(path)` | `(str \| &String) -> Result[String, str]` | Reads entire file contents into an owned `String` |
| `std.fs.write_file(path, text)` | `(str \| &String, str \| &String) -> Result[(), str]` | Creates or overwrites a file |
| `std.fs.exists(path)` | `(str \| &String) -> bool` | Checks whether `path` exists and is readable |

#### `std.io` (Standard Input & Error Output)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.io.read_line()` | `() -> Result[String, str]` | Reads one line from `stdin` (strips trailing `\n`/`\r\n`) |
| `std.io.eprintln(...)` | `(...) -> ()` | Prints formatted output with `{}` placeholders to `stderr` + newline |
| `std.io.eprint(...)` | `(...) -> ()` | Prints formatted output to `stderr` without a newline |

#### `std.env` (CLI Arguments & Environment Variables)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.env.args()` | `() -> Vec[String]` | Returns CLI arguments (`args.at(0)` is the executable path) |
| `std.env.var(name)` | `(str \| &String) -> Option[String]` | Reads an environment variable if set |

### Built-in `@test` Runner (`kryptc test`)

Mark zero-parameter functions returning `()` or `Result[(), str/String]` with `@test` and execute them with `kryptc test`:

```krypt
import std.fs

@test
def test_arithmetic():
    assert(2 + 2 == 4, "addition works")

@test
def test_read_manifest() -> Result[(), str]:
    let _txt = std.fs.read_to_string("krypt.toml")?
    return Ok(())
```
