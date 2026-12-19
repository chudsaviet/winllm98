#!/usr/bin/env bash
# tools/setup.sh — install everything needed to build and test WinLLM98.
#
# Debian/Ubuntu only. Run as your normal user (NOT with sudo); the script calls
# sudo itself for apt. Safe to run again: already-installed parts are skipped.
#
#   bash tools/setup.sh
#
# Installs:
#   apt:    MinGW-w64 i686 cross toolchain (linker, windres, objdump), make,
#           python3, xvfb, wine (+ 32-bit wine), imagemagick + xclip (screenshots
#           and clipboard checks in later steps), rustup
#   rustup: the nightly pinned in rust-toolchain.toml, with rust-src (needed for
#           -Zbuild-std) and clippy
set -euo pipefail

say()  { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }
warn() { printf '\033[1;33mWARNING: %s\033[0m\n' "$*" >&2; }
die()  { printf '\033[1;31mERROR: %s\033[0m\n' "$*" >&2; exit 1; }

[ "$(id -u)" -ne 0 ] || die "run this as your normal user, not root/sudo (rustup installs per user)"
command -v apt-get >/dev/null || die "apt-get not found: this script supports Debian/Ubuntu only"
command -v sudo >/dev/null || die "sudo not found"

pkg_installed() { dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q 'install ok installed'; }

# --- 1. Distro rustc/cargo conflict with rustup -----------------------------
for p in rustc cargo; do
    if pkg_installed "$p"; then
        die "apt package '$p' is installed and conflicts with rustup.
       Remove it first:  sudo apt remove rustc cargo
       (this project needs a rustup-managed nightly toolchain)"
    fi
done

# --- 2. apt packages ---------------------------------------------------------
say "Enabling i386 architecture (for 32-bit Wine)"
if ! dpkg --print-foreign-architectures | grep -qx i386; then
    sudo dpkg --add-architecture i386
fi

say "Updating package lists"
sudo apt-get update

say "Installing build tools"
sudo apt-get install -y \
    gcc-mingw-w64-i686 binutils-mingw-w64-i686 \
    make python3 xvfb curl ca-certificates \
    imagemagick xclip

say "Installing Wine"
sudo apt-get install -y wine
# 32-bit Wine support. Newer Wine builds can run 32-bit EXEs in WoW64 mode
# without it, so failure here is only a warning; the check at the end decides.
if ! sudo apt-get install -y wine32:i386; then
    warn "could not install wine32:i386 — continuing (newer Wine may not need it)"
fi

# --- 3. rustup ---------------------------------------------------------------
say "Installing rustup"
if command -v rustup >/dev/null; then
    echo "rustup already present: $(command -v rustup)"
elif apt-cache show rustup >/dev/null 2>&1; then
    sudo apt-get install -y rustup
else
    echo "rustup not packaged for this distro; using the official installer"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain none
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
fi

# The exact nightly comes from rust-toolchain.toml (never a floating "nightly":
# -Zbuild-std and JSON target specs change between nightlies).
cd "$(dirname "$0")/.."
export TOOLCHAIN; TOOLCHAIN=$(sed -n 's/^channel *= *"\(nightly-[0-9-]*\)".*/\1/p' rust-toolchain.toml)
[ -n "$TOOLCHAIN" ] || die "no pinned nightly-YYYY-MM-DD channel in rust-toolchain.toml"
say "Installing Rust $TOOLCHAIN + rust-src + clippy"
rustup toolchain install "$TOOLCHAIN" --profile minimal --component rust-src,clippy

# --- 4. Verify ---------------------------------------------------------------
say "Verifying"
fail=0
check() {  # check <label> <command...>
    local label=$1; shift
    local out
    if out=$("$@" 2>&1 | head -n1); then
        printf '  %-14s OK   %s\n' "$label" "$out"
    else
        printf '  %-14s FAIL %s\n' "$label" "$out"; fail=1
    fi
}
check "mingw gcc"   i686-w64-mingw32-gcc --version
check "windres"     i686-w64-mingw32-windres --version
check "objdump"     i686-w64-mingw32-objdump --version
check "make"        make --version
check "python3"     python3 --version
check "xvfb-run"    sh -c 'command -v xvfb-run'
check "wine"        wine --version
check "rustc"       rustc +"$TOOLCHAIN" -V
check "cargo"       cargo +"$TOOLCHAIN" -V
check "rust-src"    sh -c 'rustup component list --toolchain $TOOLCHAIN --installed | grep -x "rust-src"'
check "clippy"      sh -c 'rustup component list --toolchain $TOOLCHAIN --installed | grep "^clippy"'

# Wine must actually start a 32-bit Windows program. Build a 2 KB test EXE with
# the cross compiler and run it headless in a throwaway prefix.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp" || true' EXIT
cat > "$tmp/t.c" <<'EOF'
#include <windows.h>
void __cdecl start(void) { ExitProcess(42); }
EOF
if i686-w64-mingw32-gcc -nostdlib -Wl,-e,_start -o "$tmp/t.exe" "$tmp/t.c" -lkernel32 2>"$tmp/cc.log"; then
    set +e
    # stdin from /dev/null: `timeout` puts itself in a background process
    # group, and Wine touching an interactive terminal on stdin then gets
    # SIGTTOU and stops until the timeout fires (looks like a freeze).
    WINEPREFIX="$tmp/prefix" WINEDEBUG=-all timeout 120 xvfb-run -a wine "$tmp/t.exe" </dev/null >/dev/null 2>&1
    rc=$?
    # wineserver lingers a few seconds and keeps writing to the prefix; wait
    # for it so the EXIT trap can delete $tmp. Not on PATH on Debian/Ubuntu.
    ws=$(command -v wineserver || ls /usr/lib/wine/wineserver /usr/lib/*/wine/wineserver 2>/dev/null | head -n1)
    if [ -n "$ws" ]; then
        WINEPREFIX="$tmp/prefix" timeout 30 "$ws" -w </dev/null >/dev/null 2>&1
    fi
    set -e
    if [ "$rc" -eq 42 ]; then
        printf '  %-14s OK   32-bit EXE runs under Wine\n' "wine 32-bit"
    else
        printf '  %-14s FAIL exit code %s (expected 42) — 32-bit Wine support missing?\n' "wine 32-bit" "$rc"
        fail=1
    fi
else
    printf '  %-14s FAIL could not build test EXE:\n' "wine 32-bit"; cat "$tmp/cc.log"; fail=1
fi

echo
if [ "$fail" -ne 0 ]; then
    die "some checks failed (see above)"
fi
if [ -f "$HOME/.cargo/env" ] && ! command -v cargo >/dev/null 2>&1; then
    echo "Note: open a new terminal (or run '. \"\$HOME/.cargo/env\"') so cargo is on PATH."
fi
printf '\033[1;32mAll set.\033[0m Toolchain for WinLLM98 is installed.\n'
