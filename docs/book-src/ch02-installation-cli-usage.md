# 2. Installation & CLI Usage

### Choose a compiler version

For the exact behavior in this guide, run `cargo run --locked -- --version` from this checkout. Replace `kryptc` in any command below with `cargo run --locked --` to use that compiler without changing your installation. The release downloads may contain an earlier version.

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
cargo run -- run examples/v02_showcase.kr
cargo run -- check examples/ownership.kr
cargo run -- test examples/hashmap_and_tests.kr
cargo run -- fmt --check examples/dyn_traits.kr
```
