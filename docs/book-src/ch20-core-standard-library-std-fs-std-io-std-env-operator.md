# 20. Standard Library and Error Propagation

### The `?` Error Propagation Operator

Apply `?` to a `Result` or `Option` inside a function that returns the corresponding type. Success yields the inner value. Failure returns `Err(e)` or `None` immediately and cleans up the remaining owned locals.

Save this example as `file_size.kr`. Build it with `kryptc build file_size.kr -o file_size`, then run `./file_size file_size.kr` on Unix or `.\file_size.exe file_size.kr` on Windows. Passing the path to the compiled executable makes it available through `std.env.args()`.

```krypt
import std.fs
import std.env
import std.io

def file_size(path: &String) -> Result[i64, str]:
    let content = std.fs.read_to_string(path)?
    return Ok(content.len())

def main() -> Result[(), str]:
    let args = std.env.args()
    if args.len() < 2:
        std.io.eprintln("usage: file_size <file>")
        return Err("missing file argument")

    let path = args.at(1)
    if not std.fs.exists(path):
        return Err("file does not exist")

    let n = file_size(path)?
    println("bytes = {}", n)
    return Ok(())
```

### Standard Library Modules

Import each standard module in every file that calls it. With `import std.fs`, you can write `std.fs.exists(path)` or `fs.exists(path)`. Use the qualified form if a local variable is named `fs`. A standard-library import does not introduce the bare function name `exists`.

| Module | Use it for | Implementation |
|---|---|---|
| `std.fs` | Checking, reading and writing files | Native I/O |
| `std.io` | Reading a line and printing to standard error | Native I/O and compiler formatting |
| `std.env` | Process arguments and environment variables | Native process access |
| `std.math` | Scalar operations on `f64` | [Krypt source](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/stdlib/math.kr) |
| `std.stats` | Summaries of borrowed `f64` slices | [Krypt source](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/stdlib/stats.kr) |
| `std.ml` | Loading data, preprocessing, metrics and Adam | Tensor runtime, covered in chapter 24 |

The compiler embeds these packages. Adding a project directory named `stdlib` does not override the bundled functions. The [native interface](native-runtime.md) describes the C99 contract for files, input buffers and environment variables.

#### `std.fs` (Filesystem)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.fs.read_to_string(path)` | `(str \| &String) -> Result[String, str]` | Reads entire file contents into an owned `String` |
| `std.fs.write_file(path, text)` | `(str \| &String, str \| &String) -> Result[(), str]` | Creates or overwrites a file |
| `std.fs.exists(path)` | `(str \| &String) -> bool` | Checks whether `path` exists and is readable |

`read_to_string` expects a seekable file. `write_file` truncates an existing file and can leave partial output on failure. Use these functions for text. Embedded NUL bytes can truncate text passed to C string operations.

#### `std.io` (Standard Input & Error Output)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.io.read_line()` | `() -> Result[String, str]` | Reads one line from `stdin` (strips trailing `\n`/`\r\n`) |
| `std.io.eprintln(...)` | `(...) -> ()` | Prints formatted output with `{}` placeholders to `stderr` + newline |
| `std.io.eprint(...)` | `(...) -> ()` | Prints formatted output to `stderr` without a newline |

`read_line()` returns `Ok` with an empty string for a blank line. A final line without a newline also succeeds. Reading again at end of input returns `Err`.

#### `std.env` (CLI Arguments & Environment Variables)

| Function | Signature | Description |
|----------|-----------|-------------|
| `std.env.args()` | `() -> Vec[String]` | Returns CLI arguments (`args.at(0)` is the executable path) |
| `std.env.var(name)` | `(str \| &String) -> Option[String]` | Reads an environment variable if set |

#### Bundled KRYPT packages

The next example prints `2`. The samples have a mean of `2.5`, and `clamp` limits that result to the interval from `0.0` through `2.0`.

```krypt
import std.math
import std.stats

def main():
    let samples = [1.0, 2.0, 3.0, 4.0]
    let average = std.stats.mean(&samples).unwrap_or(0.0)
    println("{}", math.clamp(average, 0.0, 2.0))
```

| Function | Input | Result |
|---|---|---|
| `math.abs(value)` | `f64` | Absolute value as `f64` |
| `math.clamp(value, low, high)` | Three `f64` values | Bounds the value to the inclusive interval. Requires `low <= high`. |
| `math.lerp(start, end, weight)` | Three `f64` values | Weighted interpolation as `f64`. Weights outside 0 to 1 extrapolate. |
| `stats.sum(values)` | `&[f64]` | `f64`, zero for empty input |
| `stats.mean(values)` | `&[f64]` | `Option[f64]`, `None` for empty input |
| `stats.variance(values)` | `&[f64]` | Population variance (mean squared deviation), returned as `Option[f64]`. Empty input gives `None`. |

`stats.mean` and `stats.variance` return `Option[f64]` so an empty dataset can be distinguished from one whose result is zero. For `[1.0, 2.0, 3.0, 4.0]`, the population variance is `1.25`. The functions borrow their inputs and leave the vector available for reuse. `math.clamp` triggers a runtime assertion if the lower bound exceeds the upper bound.

### Built-in `@test` Runner (`kryptc test`)

Add `@test` to a zero-parameter function that returns `()`, `Result[(), str]` or `Result[(), String]`. Save the following as `stats_tests.kr` and run `kryptc test stats_tests.kr`.

```krypt
import std.stats

@test
def test_population_variance():
    let values = [1.0, 2.0, 3.0, 4.0]
    assert(stats.variance(&values).unwrap_or(-1.0) == 1.25, "variance")

@test
def test_empty_mean() -> Result[(), str]:
    let values: Vec[f64] = Vec.new()
    if stats.mean(&values).is_some():
        return Err("an empty vector has no mean")
    return Ok(())
```
