#!/usr/bin/env python3
"""Root helper for guest mode: bring one WireGuard config up or down.

    dirin-guest-root.py up <file.conf>
    dirin-guest-root.py down [interface]

The file comes from a temporary 0600 path, is copied to /etc/wireguard once and
is removed again on `down`. It never prints a private key.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

WG_DIR = Path("/etc/wireguard")
DEFAULT_IFACE = "dirin0"


def run(cmd: list[str], timeout: int = 90) -> tuple[int, str]:
    try:
        result = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    except (OSError, subprocess.SubprocessError) as exc:
        return 1, str(exc)
    return result.returncode, (result.stdout or "") + (result.stderr or "")


def interface_of(text: str) -> str:
    match = re.search(r"^\s*#\s*dirin-iface:\s*(\S+)", text, re.M)
    return match.group(1) if match else DEFAULT_IFACE


def up(source: str) -> int:
    if os.geteuid() != 0:
        print("این دستور باید با دسترسی مدیر اجرا شود", file=sys.stderr)
        return 1
    if not shutil.which("wg-quick"):
        print("wg-quick نصب نیست؛ بستهٔ wireguard را نصب کن", file=sys.stderr)
        return 1
    try:
        text = Path(source).read_text(encoding="utf-8")
    except OSError as exc:
        print(f"خواندن کانفیگ ممکن نشد: {exc}", file=sys.stderr)
        return 1
    iface = interface_of(text)
    WG_DIR.mkdir(parents=True, exist_ok=True)
    try:
        WG_DIR.chmod(0o700)
    except OSError:
        pass
    target = WG_DIR / f"{iface}.conf"
    if target.exists():
        run(["wg-quick", "down", iface], timeout=60)
    tmp = target.with_suffix(".conf.tmp")
    tmp.write_text(text, encoding="utf-8")
    try:
        tmp.chmod(0o600)
    except OSError:
        pass
    tmp.replace(target)
    code, out = run(["wg-quick", "up", iface])
    if code != 0:
        print(out.strip()[-400:], file=sys.stderr)
    else:
        print(f"dirin: {iface} up")
    return code


def down(iface: str = DEFAULT_IFACE) -> int:
    if os.geteuid() != 0:
        print("این دستور باید با دسترسی مدیر اجرا شود", file=sys.stderr)
        return 1
    code, out = run(["wg-quick", "down", iface], timeout=60)
    target = WG_DIR / f"{iface}.conf"
    try:
        if target.is_file():
            target.unlink()
    except OSError:
        pass
    print(f"dirin: {iface} down" if code == 0 else out.strip()[-300:])
    return 0 if code == 0 else 1


def main(argv: list[str]) -> int:
    if len(argv) >= 2 and argv[1] == "up" and len(argv) == 3:
        return up(argv[2])
    if len(argv) == 2 and argv[1] == "down":
        return down()
    if len(argv) == 3 and argv[1] == "down":
        return down(argv[2])
    print("usage: dirin-guest-root.py up <conf> | down [iface]", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
