# 19. Modules & `krypt.toml` Projects

### Organizing Multi-File Code (`import`)

The following layout illustrates a project with two local modules.

| Path | Purpose |
|---|---|
| `my_app/krypt.toml` | Project manifest |
| `my_app/src/main.kr` | Program entry point |
| `my_app/src/math.kr` | A local module imported as `math` |
| `my_app/src/utils/mod.kr` | A directory module imported as `utils` |

`import` resolves modules relative to the current file's directory or the entry directory, searching `<segment>.kr` or `<segment>/mod.kr`. The last segment of the import path acts as the namespace prefix when calling functions:

```krypt
# src/math.kr
def add(a: i64, b: i64) -> i64:
    return a + b
```

```krypt
# src/main.kr
import math

def main():
    println("sum = {}", math.add(10, 32))
```

### Scaffolding & Configuring a Package (`krypt.toml`)

Create a new project anywhere:

```bash
kryptc init my_app
cd my_app
kryptc run
```

The generated `krypt.toml` has empty build settings. Add libraries and compiler flags here when a project needs them.

```toml
[package]
name = "my_app"
version = "0.1.0"
entry = "src/main.kr"

[build]
libs = []
cc_flags = []
```

Run `kryptc check`, `kryptc build`, `kryptc run` or `kryptc test` from the project directory to use the manifest entry point. Use `kryptc fmt` to format the project.

---

### Local dependencies and reproducible builds

The [packages example](https://github.com/syedaakibhossain-prog/KRYPT/tree/main/examples/packages) contains an application and a source library. The application declares the directory of the library relative to its own manifest.

```toml
[dependencies]
calc = "lib/calc"
```

The library's `krypt.toml` declares `name = "calc"` and `entry = "src/lib.kr"` in `[package]`. Its entry exports a function called `twice`.

```krypt
import calc

def main():
    println("{}", calc.twice(21))
```

From the application directory, inspect the resolved dependencies and record them before running.

```bash
kryptc tree
kryptc lock
kryptc run --locked
```

Commit the lockfile and the source directories together. A changed version, path, entry or dependency edge requires an explicit lock refresh. Local source edits alone leave the graph unchanged. The same `--locked` check works with `check`, `build`, `emit-c` and `test`. Dependency manifests cannot add native compiler flags. Put required build settings in the root. The resolver reports cycles and conflicting package names without fetching anything from a network.
