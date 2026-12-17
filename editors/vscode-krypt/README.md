# Krypt VS Code Extension v1.0.0

Full IDE support for Krypt (`.kr`) files in Visual Studio Code:

- **Syntax Highlighting & Indentation**: Highlighting (`parallel:`, `spawn`, `Tensor`, `Tape`, `Var`, `Channel`, `Mutex`, `std.fs`/`std.io`/`std.env`/`std.ml`, `dyn Trait`, `unsafe`) and `#` comment / `:` indentation rules.
- **Live LSP Diagnostics & Hover**: Powered by `kryptc lsp` (live syntax, type, trait, borrow-checker, and concurrency errors as you type, plus type inspection on hover).
- **Document Formatting**: `Format Document` (`Shift+Alt+F`) via `kryptc lsp` / `kryptc fmt`.
- **Run, Test & Check Commands**: Built-in editor title buttons (**Run**, **Test**) and Command Palette commands (`Krypt: Run Current File`, `Krypt: Run Tests in Current File`, `Krypt: Check Current File`, `Krypt: Restart Language Server`).

## Install as `.vsix` (Recommended)

From the repository root, build the extension with Python 3 and install it with the VS Code CLI.

```bash
python3 editors/vscode-krypt/package_vsix.py
code --install-extension editors/vscode-krypt/krypt-lang-1.0.0.vsix
```

To install through VS Code or Antigravity, open **Extensions** (`Ctrl+Shift+X`), choose **Install from VSIX...** from the **...** menu and select `editors/vscode-krypt/krypt-lang-1.0.0.vsix`.

The extension runs the compiler separately. Run `kryptc --version` in your terminal to check for `kryptc 1.0.0`. If the editor uses a different installation, set `krypt.serverPath` to the intended executable and run **Krypt: Restart Language Server**.

## Configuration Settings

- `krypt.serverPath`: Custom path to `kryptc` (leave empty to auto-detect `PATH`, workspace `target/`, `~/.krypt/bin`, `~/.cargo/bin`, or WSL on Windows).
- `krypt.useWslFallback`: On Windows, automatically use WSL `kryptc` if no native `kryptc.exe` is installed.
- `krypt.lsp.enabled`: Toggle live diagnostics, hover, and formatting.
