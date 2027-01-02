#!/bin/sh
# Cantle installer — puts the `cantle` command on your PATH.
#
# One-line install (downloads a prebuilt release when one exists, otherwise
# builds the compiler from source with Cargo):
#
#   curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh
#
# Works on Linux (x86_64, aarch64), macOS (builds from source) and Termux on
# Android (aarch64; prebuilt Android binary). Windows users run install.ps1 in
# PowerShell or install.cmd in CMD.
#
# Options:
#   --version <v>       Install release v<v> (default: the latest release)
#   --from <dir>        Build from a local Cantle checkout instead of downloading
#   --no-modify-path    Do not add the install directory to your shell config
#   -h, --help          Show this help
#
# Environment:
#   CANTLE_HOME         Where to install (default: $HOME/.cantle); the binary
#                       lands in $CANTLE_HOME/bin/cantle
#
# The script only needs a POSIX shell. `curl` (or `wget`) is used for
# downloads; `cargo` is needed only when no prebuilt release is available.

set -eu

REPO="UltraStudios-Company/cantle"
BRANCH="main"
MARKER="# >>> cantle >>>"
MARKER_END="# <<< cantle <<<"

VERSION=""
FROM=""
MODIFY_PATH=1
CANTLE_HOME="${CANTLE_HOME:-$HOME/.cantle}"
BIN_DIR="$CANTLE_HOME/bin"

say() {
    printf '%s\n' "$*"
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

# Progress notes for functions whose standard output is captured.
note() {
    printf '%s\n' "$*" >&2
}

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

usage() {
    cat <<'EOF'
Install the Cantle language toolchain.

Usage:
  install.sh [options]

Options:
  --version <v>       Install release v<v> (default: the latest release)
  --from <dir>        Build from a local Cantle checkout instead of downloading
  --no-modify-path    Do not add the install directory to your shell config
  -h, --help          Show this help

Environment:
  CANTLE_HOME         Install root (default: $HOME/.cantle).
                      The `cantle` binary is placed in $CANTLE_HOME/bin.
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --version)
            [ $# -ge 2 ] || die "--version needs a value"
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#--version=}"
            shift
            ;;
        --from)
            [ $# -ge 2 ] || die "--from needs a directory"
            FROM="$2"
            shift 2
            ;;
        --from=*)
            FROM="${1#--from=}"
            shift
            ;;
        --no-modify-path)
            MODIFY_PATH=0
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown option \`$1\` (try --help)"
            ;;
    esac
done

# --- platform detection -----------------------------------------------------

detect_target() {
    os="$(uname -s 2>/dev/null || echo unknown)"
    arch="$(uname -m 2>/dev/null || echo unknown)"
    case "$os" in
        Linux)
            if [ -n "${TERMUX_VERSION:-}" ] || [ -d /data/data/com.termux/files/usr ] || [ "${PREFIX:-}" = "/data/data/com.termux/files/usr" ]; then
                # Termux on Android: bionic libc, so the Android build is used.
                os_part="linux-android"
            else
                os_part="unknown-linux-gnu"
            fi
            ;;
        Darwin) os_part="apple-darwin" ;;
        *) die "unsupported operating system \`$os\`; on Windows use install.ps1 (PowerShell) or install.cmd (CMD); elsewhere build from source with --from <dir>" ;;
    esac
    case "$arch" in
        x86_64|amd64) arch_part="x86_64" ;;
        arm64|aarch64) arch_part="aarch64" ;;
        *) die "unsupported processor \`$arch\`; build from source with --from <dir>" ;;
    esac
    if [ "$os_part" = "linux-android" ] && [ "$arch_part" != "aarch64" ]; then
        die "Termux builds are published for arm64 (aarch64) only; this device reports \`$arch\`. Build from source with --from <dir>"
    fi
    printf '%s-%s' "$arch_part" "$os_part"
}

TARGET="$(detect_target)"
# detect_target runs in a subshell (command substitution); remember whether
# this is Termux here so the PATH section below can branch on it.
case "$TARGET" in
    *-linux-android) IS_TERMUX=1 ;;
    *) IS_TERMUX=0 ;;
esac
say "Cantle installer: $(uname -s) $(uname -m) -> $TARGET"

TMP_DIR="$(mktemp -d 2>/dev/null || mktemp -d -t cantle-install)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

# --- download helpers -------------------------------------------------------

have() {
    command -v "$1" >/dev/null 2>&1
}

fetch() {
    # fetch <url> <output-file>
    if have curl; then
        curl -fsSL "$1" -o "$2"
    elif have wget; then
        wget -qO "$2" "$1"
    else
        return 1
    fi
}

# --- prebuilt release -------------------------------------------------------

download_release() {
    asset="cantle-$TARGET.tar.gz"
    if [ -n "$VERSION" ]; then
        url="https://github.com/$REPO/releases/download/v$VERSION/$asset"
    else
        url="https://github.com/$REPO/releases/latest/download/$asset"
    fi
    note "Looking for a prebuilt binary: $url"
    archive="$TMP_DIR/$asset"
    if ! fetch "$url" "$archive" 2>/dev/null; then
        return 1
    fi
    if [ ! -s "$archive" ]; then
        return 1
    fi
    mkdir -p "$TMP_DIR/unpack"
    if ! tar -xzf "$archive" -C "$TMP_DIR/unpack" 2>/dev/null; then
        return 1
    fi
    bin="$TMP_DIR/unpack/cantle"
    if [ ! -f "$bin" ]; then
        bin="$(find "$TMP_DIR/unpack" -type f -name cantle | head -n 1 || true)"
    fi
    [ -n "$bin" ] && [ -f "$bin" ] || return 1
    chmod +x "$bin"
    printf '%s' "$bin"
    return 0
}

# --- build from source ------------------------------------------------------

ensure_cargo() {
    if have cargo; then
        printf '%s' "cargo"
        return 0
    fi
    if [ -x "${CARGO_HOME:-$HOME/.cargo}/bin/cargo" ]; then
        printf '%s' "${CARGO_HOME:-$HOME/.cargo}/bin/cargo"
        return 0
    fi
    note "Cargo was not found; installing the Rust toolchain with rustup (minimal profile)..."
    have curl || die "curl is required to install Rust; install curl or install Cargo yourself"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path >/dev/null
    cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin/cargo"
    [ -x "$cargo_bin" ] || die "rustup finished but $cargo_bin is missing"
    printf '%s' "$cargo_bin"
}

build_from_source() {
    if [ -n "$FROM" ]; then
        src="$FROM"
        [ -d "$src" ] || die "--from directory \`$FROM\` does not exist"
        [ -f "$src/compiler/Cargo.toml" ] || die "\`$FROM\` does not look like a Cantle checkout (no compiler/Cargo.toml)"
    else
        have git || die "git is required to fetch the source; install git or use --from <dir>"
        src="$TMP_DIR/src"
        note "Fetching the source from https://github.com/$REPO ($BRANCH)..."
        git clone --depth 1 --branch "$BRANCH" "https://github.com/$REPO.git" "$src" >/dev/null 2>&1 \
            || die "could not clone https://github.com/$REPO.git"
    fi
    cargo_cmd="$(ensure_cargo)"
    note "Building the compiler in release mode (this takes a minute)..."
    ( cd "$src/compiler" && "$cargo_cmd" build --release --quiet ) || die "cargo build failed"
    bin="$src/compiler/target/release/cantle"
    [ -f "$bin" ] || die "the build finished but $bin is missing"
    printf '%s' "$bin"
}

# --- install ----------------------------------------------------------------

BIN=""
if [ -n "$FROM" ]; then
    say "Installing from the local checkout $FROM"
    BIN="$(build_from_source)"
else
    if BIN="$(download_release)" && [ -n "$BIN" ]; then
        say "Downloaded the prebuilt binary."
    else
        say "No prebuilt binary is available for $TARGET; building from source instead."
        BIN="$(build_from_source)"
    fi
fi

mkdir -p "$BIN_DIR"
tmp_bin="$BIN_DIR/cantle.new.$$"
cp "$BIN" "$tmp_bin"
chmod 755 "$tmp_bin"
mv -f "$tmp_bin" "$BIN_DIR/cantle"
say "Installed $BIN_DIR/cantle"

# --- PATH -------------------------------------------------------------------

add_block() {
    # add_block <file> <line> <comment>
    file="$1"
    line="$2"
    comment="$3"
    if grep -F "$MARKER" "$file" >/dev/null 2>&1; then
        return 0
    fi
    {
        printf '\n%s\n# %s\n%s\n%s\n' "$MARKER" "$comment" "$line" "$MARKER_END"
    } >> "$file"
    say "Added $BIN_DIR to PATH in $file"
}

if [ "$MODIFY_PATH" -eq 1 ]; then
    # A minimal container may run with a HOME that does not exist yet.
    [ -d "$HOME" ] || mkdir -p "$HOME" 2>/dev/null || true
    shell_name="$(basename "${SHELL:-sh}")"
    case "$shell_name" in
        bash) primary="$HOME/.bashrc" ;;
        zsh) primary="$HOME/.zshrc" ;;
        fish) primary="$HOME/.config/fish/config.fish" ;;
        *) primary="$HOME/.profile" ;;
    esac
    if [ "$IS_TERMUX" -eq 1 ]; then
        # Termux reads ~/.bashrc for interactive bash and ~/.profile for login shells.
        [ -f "$HOME/.bashrc" ] || : > "$HOME/.bashrc"
        add_block "$HOME/.bashrc" "export PATH=\"$BIN_DIR:\$PATH\"" "Added by the Cantle installer"
        if [ "$shell_name" = "fish" ] && [ -d "$HOME/.config/fish" ]; then
            add_block "$HOME/.config/fish/config.fish" "set -gx PATH \"$BIN_DIR\" \$PATH" "Added by the Cantle installer"
        elif [ -f "$HOME/.profile" ]; then
            add_block "$HOME/.profile" "export PATH=\"$BIN_DIR:\$PATH\"" "Added by the Cantle installer"
        fi
    elif [ "$shell_name" = "fish" ]; then
        mkdir -p "$HOME/.config/fish"
        [ -f "$primary" ] || : > "$primary"
        add_block "$primary" "set -gx PATH \"$BIN_DIR\" \$PATH" "Added by the Cantle installer"
    else
        if [ -f "$primary" ] || : >> "$primary" 2>/dev/null; then
            add_block "$primary" "export PATH=\"$BIN_DIR:\$PATH\"" "Added by the Cantle installer"
        else
            warn "cannot update $primary; add $BIN_DIR to PATH yourself"
        fi
        # Login shells read ~/.profile, so keep it in sync when it already exists.
        if [ "$primary" != "$HOME/.profile" ] && [ -f "$HOME/.profile" ]; then
            add_block "$HOME/.profile" "export PATH=\"$BIN_DIR:\$PATH\"" "Added by the Cantle installer"
        fi
    fi
fi

# --- verify -----------------------------------------------------------------

"$BIN_DIR/cantle" --version || die "the installed binary did not start; please report this"

say ""
say "Cantle is installed. Open a new terminal, or run:"
if [ "$(basename "${SHELL:-sh}")" = "fish" ]; then
    say "    set -gx PATH \"$BIN_DIR\" \$PATH"
else
    say "    export PATH=\"$BIN_DIR:\$PATH\""
fi
say "Then try:"
say "    cantle new hello && cd hello && cantle run"
say "    cantle repl"
