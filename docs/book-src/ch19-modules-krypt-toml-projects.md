# 19. Modules & `krypt.toml` Projects

### Multi-file Imports

Split code across `.kr` files and import with `import`:

```krypt
import math          # Resolves math.kr or math/mod.kr
import utils.helpers # Resolves utils/helpers.kr

def main():
    println("{}", math.add(2, 3))
```

### `krypt.toml` Manifest

Run `kryptc init my_app` to scaffold a project:

```toml
[package]
name = "my_app"
version = "0.2.0"
entry = "src/main.kr"

[build]
libs = ["m"]
cc_flags = ["-O2"]
```

Inside a project directory, run `kryptc check`, `kryptc build`, or `kryptc run` without needing to pass a file path.
