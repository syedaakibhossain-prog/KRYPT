# Krypt VS Code Extension

Provides syntax highlighting, `#` comment toggling, bracket matching, and indentation rules for `.kr` files.

## Install Locally

Copy or symlink `editors/vscode-krypt` into your VS Code extensions folder:

**Windows (PowerShell):**
```powershell
Copy-Item -Recurse editors/vscode-krypt "$env:USERPROFILE\.vscode\extensions\krypt-lang"
```

**Linux / macOS / WSL:**
```bash
cp -r editors/vscode-krypt ~/.vscode/extensions/krypt-lang
```

Then reload VS Code (`Ctrl+Shift+P` → **Developer: Reload Window**).

## Package as `.vsix` (Optional)

```bash
cd editors/vscode-krypt
npx @vscode/vsce package
code --install-extension krypt-lang-0.3.5.vsix
```
