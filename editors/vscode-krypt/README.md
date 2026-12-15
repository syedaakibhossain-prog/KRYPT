# Krypt VS Code Extension

Full IDE support for Krypt (`.kr`) files in Visual Studio Code:

- **Syntax Highlighting & Indentation**: Full v0.4.0 highlighting (`parallel:`, `spawn`, `Tensor`, `Tape`, `Var`, `Channel`, `Mutex`, `std.fs`/`std.io`/`std.env`/`std.ml`, `dyn Trait`, `unsafe`) and `#` comment / `:` indentation rules.
- **Live LSP Diagnostics & Hover**: Powered by `kryptc lsp` (live syntax, type, trait, borrow-checker, and concurrency errors as you type, plus type inspection on hover).
- **Document Formatting**: `Format Document` (`Shift+Alt+F`) via `kryptc lsp` / `kryptc fmt`.
- **Run, Test & Check Commands**: Built-in editor title buttons (**Run**, **Test**) and Command Palette commands (`Krypt: Run Current File`, `Krypt: Run Tests in Current File`, `Krypt: Check Current File`, `Krypt: Restart Language Server`).

## Install as `.vsix` (Recommended)

Build the `.vsix` package (requires Python 3 or Node `vsce`):

```bash
python3 editors/vscode-krypt/package_vsix.py
code --install-extension editors/vscode-krypt/krypt-lang-0.4.0.vsix
```

Or in VS Code / Antigravity: open the **Extensions** view (`Ctrl+Shift+X`) → **`...`** menu → **Install from VSIX...** → select `editors/vscode-krypt/krypt-lang-0.4.0.vsix`.

## Configuration Settings

- `krypt.serverPath`: Custom path to `kryptc` (leave empty to auto-detect `PATH`, workspace `target/`, `~/.krypt/bin`, `~/.cargo/bin`, or WSL on Windows).
- `krypt.useWslFallback`: On Windows, automatically use WSL `kryptc` if no native `kryptc.exe` is installed.
- `krypt.lsp.enabled`: Toggle live diagnostics, hover, and formatting.
