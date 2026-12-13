# 2. Installation & CLI Usage

### Prerequisites

`kryptc` compiles Krypt programs to C99 and invokes **`gcc`** to produce native executables. Make sure `gcc` is available in your `PATH`:

- **Ubuntu / Debian / WSL:** `sudo apt install gcc`
- **macOS:** `xcode-select --install`
- **Windows:** install MinGW `gcc` (or use WSL)

### Option A: Prebuilt Binary (No Rust Required)

Download the latest release archive from [GitHub Releases (`v0.3.0`)](https://github.com/syedaakibhossain-prog/KRYPT/releases/tag/v0.3.0):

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

### Option B: Install from Source with Cargo

```bash
# Install directly from GitHub
cargo install --git https://github.com/syedaakibhossain-prog/KRYPT.git --tag v0.3.0

# Or build from a local clone
cargo build --release
```

### CLI Commands

| Command | Description |
|---------|-------------|
| `kryptc init [name]` | Scaffolds a new Krypt project (`krypt.toml`, `src/main.kr`, `.gitignore`) |
| `kryptc check [file.kr]` | Type-checks and borrow-checks `<file.kr>` (or `krypt.toml` entry if omitted) |
| `kryptc emit-c [file.kr] [-o out.c]` | Prints or writes the generated C99 source code |
| `kryptc build [file.kr] [-o out]` | Compiles to a native executable via `gcc` (linking `krypt.toml` libs/flags) |
| `kryptc run [file.kr]` | Compiles to a temporary native binary and runs it immediately |

During compiler development you can also invoke commands directly through Cargo:

```bash
cargo run -- run examples/v02_showcase.kr
cargo run -- check examples/ownership.kr
cargo run -- emit-c examples/shapes.kr -o shapes.c
```
