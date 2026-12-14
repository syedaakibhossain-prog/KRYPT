# 19. Modules & `krypt.toml` Projects

### Organizing Multi-File Code (`import`)

Split larger programs across multiple `.kr` files and load them using `import`:

```text
my_app/
├── krypt.toml
└── src/
    ├── main.kr
    ├── math.kr
    └── utils/
        └── mod.kr
```

`import` resolves modules relative to the current file's directory or the entry directory, searching `<segment>.kr` or `<segment>/mod.kr`. The last segment of the import path acts as the namespace prefix when calling functions:

```krypt
# src/math.kr
def add(a: i64, b: i64) -> i64:
    return a + b
```

```krypt
# src/main.kr
import math
import utils   # Resolves src/utils/mod.kr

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

Generated `krypt.toml`:

```toml
[package]
name = "my_app"
version = "0.1.0"
entry = "src/main.kr"

[build]
libs = ["m"]
cc_flags = ["-O2"]
```

Inside any directory (or subdirectory) containing `krypt.toml`, you can run `kryptc check`, `kryptc build`, `kryptc run`, `kryptc test`, and `kryptc fmt` with no file argument—`kryptc` automatically finds your manifest and entry point.
