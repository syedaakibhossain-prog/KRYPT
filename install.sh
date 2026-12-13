#!/usr/bin/env sh
set -eu

REPO="syedaakibhossain-prog/KRYPT"
INSTALL_DIR="${KRYPT_INSTALL_DIR:-${HOME}/.local/bin}"
VERSION="${KRYPT_VERSION:-latest}"

info() {
    printf '%s\n' "$*"
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

err() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

need_cmd() {
    command -v "$1" >/dev/null 2>&1
}

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
    Linux)
        case "$ARCH" in
            x86_64|amd64)
                ASSET="kryptc-linux-x86_64.tar.gz"
                ;;
            *)
                err "No prebuilt binary for Linux ($ARCH). Build from source with: cargo install --git https://github.com/${REPO}.git"
                ;;
        esac
        ;;
    Darwin)
        case "$ARCH" in
            arm64|aarch64)
                ASSET="kryptc-macos-arm64.tar.gz"
                ;;
            *)
                err "No prebuilt binary for macOS ($ARCH). Build from source with: cargo install --git https://github.com/${REPO}.git"
                ;;
        esac
        ;;
    *)
        err "Unsupported OS '$OS'. On Windows PowerShell, run: irm https://raw.githubusercontent.com/${REPO}/main/install.ps1 | iex"
        ;;
esac

if [ "$VERSION" = "latest" ]; then
    URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
else
    case "$VERSION" in
        v*) TAG="$VERSION" ;;
        *) TAG="v${VERSION}" ;;
    esac
    URL="https://github.com/${REPO}/releases/download/${TAG}/${ASSET}"
fi

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

ARCHIVE_PATH="${TMP_DIR}/${ASSET}"

info "Downloading ${ASSET} (${VERSION})..."
if need_cmd curl; then
    curl -fLsS "$URL" -o "$ARCHIVE_PATH" || err "Failed to download from $URL"
elif need_cmd wget; then
    wget -qO "$ARCHIVE_PATH" "$URL" || err "Failed to download from $URL"
else
    err "Neither 'curl' nor 'wget' is installed. Please install one and try again."
fi

need_cmd tar || err "'tar' is required to extract ${ASSET}."

mkdir -p "$INSTALL_DIR"
tar -xzf "$ARCHIVE_PATH" -C "$TMP_DIR"
[ -f "${TMP_DIR}/kryptc" ] || err "Expected 'kryptc' binary inside archive."
cp "${TMP_DIR}/kryptc" "${INSTALL_DIR}/kryptc"
chmod +x "${INSTALL_DIR}/kryptc"

info "Installed kryptc to ${INSTALL_DIR}/kryptc"

# Ensure INSTALL_DIR is on PATH for future shells
case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
        PATH_UPDATED="no"
        ;;
    *)
        PATH_LINE="export PATH=\"${INSTALL_DIR}:\$PATH\""
        SHELL_NAME="$(basename "${SHELL:-sh}")"
        PROFILE=""
        case "$SHELL_NAME" in
            zsh)  PROFILE="${HOME}/.zshrc" ;;
            bash)
                if [ -f "${HOME}/.bashrc" ]; then
                    PROFILE="${HOME}/.bashrc"
                else
                    PROFILE="${HOME}/.profile"
                fi
                ;;
            *)    PROFILE="${HOME}/.profile" ;;
        esac

        PATH_UPDATED="manual"
        if [ -n "$PROFILE" ]; then
            if [ -f "$PROFILE" ] && grep -Fqs "$INSTALL_DIR" "$PROFILE"; then
                PATH_UPDATED="profile_exists"
            elif (printf '\n# Krypt (kryptc)\n%s\n' "$PATH_LINE" >> "$PROFILE") 2>/dev/null; then
                PATH_UPDATED="added:${PROFILE}"
            fi
        fi
        ;;
esac

# Check for gcc (required by kryptc C99 backend)
if ! need_cmd gcc; then
    echo ""
    warn "'gcc' was not found on your PATH. kryptc requires gcc as its C99 backend."
    case "$OS" in
        Linux)
            info "  Ubuntu / Debian / WSL: sudo apt update && sudo apt install -y gcc"
            info "  Fedora / RHEL:         sudo dnf install -y gcc"
            info "  Arch Linux:            sudo pacman -S gcc"
            ;;
        Darwin)
            info "  macOS: xcode-select --install"
            ;;
    esac
fi

echo ""
case "$PATH_UPDATED" in
    no)
        info "Run 'kryptc --help' to get started!"
        ;;
    added:*)
        PROFILE_PATH="${PATH_UPDATED#added:}"
        info "Added ${INSTALL_DIR} to PATH in ${PROFILE_PATH}."
        info "Restart your shell or run:"
        info "  export PATH=\"${INSTALL_DIR}:\$PATH\""
        info "Then verify with: kryptc --help"
        ;;
    profile_exists)
        info "${INSTALL_DIR} is already configured in your shell profile."
        info "Restart your shell or run:"
        info "  export PATH=\"${INSTALL_DIR}:\$PATH\""
        ;;
    manual)
        info "Add ${INSTALL_DIR} to your PATH:"
        info "  export PATH=\"${INSTALL_DIR}:\$PATH\""
        ;;
esac
