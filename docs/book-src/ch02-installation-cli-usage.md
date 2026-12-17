# 2. Installation & CLI Usage

### Choose a compiler version

The installer fetches a published build. A source checkout can be ahead of that build. Compare the two versions from the repository root.

```bash
kryptc --version
cargo run --locked -- --version
```

The first command looks up the compiler on your `PATH`. The second builds and runs the checkout with Cargo. A compiler built from the v1.0.0 manifest prints `kryptc 1.0.0`. A `-dev` suffix identifies a development build. If you only have a checkout, skip the first command.

To try an example without changing your installation, use `cargo run --locked -- run examples/hello.kr` from the repository root. For a standalone project outside the repository, install the compiler using one of the options below.

If Cargo reports that `Cargo.lock` needs updating, compare the `kryptc` package version there with `Cargo.toml`. After an intentional version change, run `cargo check` in the compiler repository, review the lockfile diff and retry with `--locked`. A Krypt application's `krypt.lock` tracks a separate set of packages.

### Prerequisites

`kryptc` compiles Krypt source to ISO C99 and invokes **`gcc`** to build native executables. Make sure `gcc` is installed and available on your `PATH`:

- **Ubuntu / Debian / WSL:** `sudo apt update && sudo apt install gcc`
- **macOS:** `xcode-select --install`
- **Windows:** `winget install -e --id BrechtSanders.WinLibs.POSIX.UCRT` or `scoop install gcc` (or run inside WSL)

### Option A: One-Line Installer (Recommended — Only `gcc` Required)

The installer downloads the latest prebuilt binary from [GitHub Releases](https://github.com/syedaakibhossain-prog/KRYPT/releases), adds it to your `PATH`, and verifies `gcc`:

**Linux / macOS / WSL:**
```bash
curl -fsSL https://raw.githubusercontent.com/syedaakibhossain-prog/KRYPT/main/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/syedaakibhossain-prog/KRYPT/main/install.ps1 | iex
```

Verify your installation:
```bash
kryptc --help
kryptc --version
```

### Option B: Manual Archive Download (No Rust Required)

Download the prebuilt archive for your platform from [GitHub Releases](https://github.com/syedaakibhossain-prog/KRYPT/releases):

| Platform | Archive |
|----------|---------|
| Linux (`x86_64`) | `kryptc-linux-x86_64.tar.gz` |
| macOS (`arm64`) | `kryptc-macos-arm64.tar.gz` |
| Windows (`x86_64`) | `kryptc-windows-x86_64.zip` |

Extract the binary into a directory on your `PATH`:

```bash
# Linux / macOS
mkdir -p ~/.local/bin
tar -xzf kryptc-*.tar.gz -C ~/.local/bin
kryptc --help
```

```powershell
# Windows (PowerShell) — then add $env:LOCALAPPDATA\kryptc to your User PATH
Expand-Archive .\kryptc-windows-x86_64.zip -DestinationPath "$env:LOCALAPPDATA\kryptc"
kryptc.exe --help
```

### Option C: Install from Source with Cargo

From the root of the checkout you want to install, use Cargo and the checked-in lockfile.

```bash
cargo install --locked --path .
kryptc --version
```

Rebuild the compiler after changing a bundled package or a runtime header. Their contents are embedded when Cargo builds `kryptc`.

### CLI Commands Reference

| Command | Description |
|---------|-------------|
| `kryptc init [name]` | Scaffolds a new project (`krypt.toml`, `src/main.kr`, `.gitignore`) |
| `kryptc tree` | Print the resolved local package graph |
| `kryptc lock` | Record the graph in `krypt.lock` |
| `kryptc <command> [file.kr] --locked` | Require a matching package graph for `check`, `emit-c`, `build`, `run` or `test` |
| `kryptc check [file.kr]` | Type-checks and borrow-checks `<file.kr>` (or `krypt.toml` entry if omitted) |
| `kryptc emit-c [file.kr] [-o out.c]` | Prints or writes the generated ISO C99 source code |
| `kryptc build [file.kr] [-o out]` | Compiles to a native executable via `gcc` (linking `krypt.toml` libs/flags) |
| `kryptc run [file.kr]` | Compiles to a temporary native binary and runs it immediately |
| `kryptc test [file.kr]` | Compiles and runs all `@test` functions in the file/project |
| `kryptc fmt [file.kr] [--check]` | Formats `.kr` files (4-space indent + spacing); `--check` exits `1` if unformatted |
| `kryptc lsp` | Starts the built-in Language Server Protocol server over `stdin`/`stdout` |
| `kryptc --version` (`-V`) | Prints the installed `kryptc` version |

During compiler development inside the repository, invoke commands through Cargo with `--`:

```bash
cargo run --locked -- run examples/v02_showcase.kr
cargo run --locked -- check examples/ownership.kr
cargo run --locked -- test examples/hashmap_and_tests.kr
cargo run --locked -- fmt --check examples/dyn_traits.kr
```
