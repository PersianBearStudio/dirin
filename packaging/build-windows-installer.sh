#!/usr/bin/env bash
# Build the offline Windows installer (dist/setup.exe) from packaging/windows.
# Run from anywhere:  bash packaging/build-windows-installer.sh
#
# Needs:
#   - Rust binaries for Windows in build/windows/ (dirin.exe, dirin-helper.exe,
#     dirin-mcp.exe). On Windows: cargo build --release -p dirin-app -p dirin-helper -p dirin-mcp
#     then this script copies them automatically. On Linux, build them with a
#     Windows Rust toolchain (or download the CI artifact) and set DIRIN_BIN_DIR.
#   - curl or wget (only when the pinned WireGuard MSI is not cached yet)
#   - NSIS 3.10: put `makensis` on PATH, or set
#       MAKENSIS=/path/to/makensis.exe   (run directly on Windows, through wine on Linux)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)}"
MSI_NAME="wireguard-amd64-1.1.1.msi"
MSI_URL="https://download.wireguard.com/windows-client/${MSI_NAME}"
MSI_SHA256="7bfed60ad61b785c914b38b61555a975488e1d3ec472dbfb2fcdf498fca75242"
MSI_DIR="$ROOT/build"
MSI="$MSI_DIR/$MSI_NAME"
WIN_BIN="$MSI_DIR/windows"

mkdir -p "$WIN_BIN"
if [ -n "${DIRIN_BIN_DIR:-}" ]; then
    for bin in dirin dirin-helper dirin-mcp; do
        src="$DIRIN_BIN_DIR/$bin.exe"
        [ -f "$src" ] || src="$DIRIN_BIN_DIR/$bin"
        if [ ! -f "$src" ]; then
            echo "error: $bin(.exe) not found in DIRIN_BIN_DIR=$DIRIN_BIN_DIR" >&2
            exit 1
        fi
        cp -f "$src" "$WIN_BIN/$bin.exe"
    done
elif [ ! -f "$WIN_BIN/dirin.exe" ] || [ ! -f "$WIN_BIN/dirin-helper.exe" ] || [ ! -f "$WIN_BIN/dirin-mcp.exe" ]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "error: cargo not found; set DIRIN_BIN_DIR to prebuilt Windows binaries" >&2
        exit 1
    fi
    echo "Building Windows binaries with cargo (target must be Windows)..."
    cargo build --release --locked -p dirin-app -p dirin-helper -p dirin-mcp
    for bin in dirin dirin-helper dirin-mcp; do
        src="target/release/$bin.exe"
        if [ ! -f "$src" ]; then
            echo "error: $src missing (build on Windows or set DIRIN_BIN_DIR)" >&2
            exit 1
        fi
        cp -f "$src" "$WIN_BIN/$bin.exe"
    done
fi

mkdir -p "$MSI_DIR"
if [ ! -f "$MSI" ]; then
    echo "downloading $MSI_NAME ..."
    if command -v curl >/dev/null 2>&1; then
        curl -fL --retry 3 -o "$MSI" "$MSI_URL"
    elif command -v wget >/dev/null 2>&1; then
        wget -O "$MSI" "$MSI_URL"
    else
        echo "error: need curl or wget to download $MSI_NAME" >&2
        exit 1
    fi
fi
echo "$MSI_SHA256  $MSI" | sha256sum -c -

if [ -z "${MAKENSIS:-}" ]; then
    if command -v makensis >/dev/null 2>&1; then
        MAKENSIS="$(command -v makensis)"
    else
        echo "error: NSIS 3.10 is required; install makensis or set MAKENSIS=/path/to/makensis[.exe]" >&2
        exit 1
    fi
fi

mkdir -p "$ROOT/dist"
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
        MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL="*" \
            "$MAKENSIS" /V2 "/DVERSION=$VERSION" packaging/windows/dirin.nsi
        ;;
    *)
        case "$MAKENSIS" in
            *.exe|*.EXE)
                if ! command -v wine >/dev/null 2>&1; then
                    echo "error: $MAKENSIS needs wine on this system" >&2
                    exit 1
                fi
                WINEDEBUG="${WINEDEBUG:--all}" wine "$MAKENSIS" /V2 "/DVERSION=$VERSION" packaging/windows/dirin.nsi
                ;;
            *)
                "$MAKENSIS" /V2 "/DVERSION=$VERSION" packaging/windows/dirin.nsi
                ;;
        esac
        ;;
esac

OUT="$ROOT/dist/setup.exe"
if [ ! -f "$OUT" ]; then
    echo "error: build finished without $OUT" >&2
    exit 1
fi
ls -l "$OUT"
sha256sum "$OUT"
