#!/usr/bin/env bash
# Build the offline Windows installer (dist/setup.exe) from packaging/windows.
# Run from anywhere:  bash packaging/build-windows-installer.sh
#
# Needs:
#   - curl or wget (only when the pinned WireGuard MSI is not cached yet)
#   - NSIS 3.10: put `makensis` on PATH, or set
#       MAKENSIS=/path/to/makensis.exe   (run through wine)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-$(python3 -c 'import sys; sys.path.insert(0,"."); from dirin import __version__; print(__version__)')}"
MSI_NAME="wireguard-amd64-1.1.1.msi"
MSI_URL="https://download.wireguard.com/windows-client/${MSI_NAME}"
MSI_SHA256="7bfed60ad61b785c914b38b61555a975488e1d3ec472dbfb2fcdf498fca75242"
MSI_DIR="$ROOT/build"
MSI="$MSI_DIR/$MSI_NAME"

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

case "$MAKENSIS" in
    *.exe|*.EXE)
        if ! command -v wine >/dev/null 2>&1; then
            echo "error: $MAKENSIS needs wine" >&2
            exit 1
        fi
        WINEDEBUG="${WINEDEBUG:--all}" wine "$MAKENSIS" /V2 "/DVERSION=$VERSION" packaging/windows/dirin.nsi
        ;;
    *)
        "$MAKENSIS" /V2 "/DVERSION=$VERSION" packaging/windows/dirin.nsi
        ;;
esac

OUT="$ROOT/dist/setup.exe"
if [ ! -f "$OUT" ]; then
    echo "error: build finished without $OUT" >&2
    exit 1
fi
ls -l "$OUT"
sha256sum "$OUT"
