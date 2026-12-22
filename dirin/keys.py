"""WireGuard keys, with the `wg` tool or a pure-python fallback."""

from __future__ import annotations

import base64
import os
import secrets
import shutil
import subprocess

_KEY_LEN = 32


def is_valid_key(value: str) -> bool:
    try:
        raw = base64.b64decode(value, validate=True)
    except (ValueError, TypeError):
        return False
    return len(raw) == _KEY_LEN


def _pure_keypair() -> tuple[str, str]:
    """Curve25519 key pair without any dependency (RFC 7748)."""
    p = 2**255 - 19
    private = bytearray(secrets.token_bytes(_KEY_LEN))
    private[0] &= 248
    private[31] &= 127
    private[31] |= 64
    k = int.from_bytes(private, "little")

    def clamp(n: int) -> int:
        return n % p

    x1 = 9
    x2, z2, x3, z3 = 1, 0, x1, 1
    swap = 0
    for t in range(254, -1, -1):
        kt = (k >> t) & 1
        swap ^= kt
        if swap:
            x2, x3 = x3, x2
            z2, z3 = z3, z2
        swap = kt
        a = (x2 + z2) % p
        aa = (a * a) % p
        b = (x2 - z2) % p
        bb = (b * b) % p
        e = (aa - bb) % p
        c = (x3 + z3) % p
        d = (x3 - z3) % p
        da = (d * a) % p
        cb = (c * b) % p
        x3 = ((da + cb) ** 2) % p
        z3 = (x1 * ((da - cb) ** 2)) % p
        x2 = (aa * bb) % p
        z2 = (e * ((aa + 121665 * e) % p)) % p
    if swap:
        x2, x3 = x3, x2
        z2, z3 = z3, z2
    shared = (x2 * pow(z2, p - 2, p)) % p
    public = shared.to_bytes(_KEY_LEN, "little")
    return (
        base64.b64encode(bytes(private)).decode(),
        base64.b64encode(public).decode(),
    )


def _wg(args: list[str], data: str = "") -> str:
    res = subprocess.run(
        ["wg", *args], input=data, capture_output=True, text=True, timeout=15
    )
    if res.returncode != 0:
        raise RuntimeError((res.stderr or "wg failed").strip())
    return res.stdout.strip()


def gen_keypair() -> tuple[str, str]:
    """(private, public) as base64."""
    if shutil.which("wg"):
        try:
            private = _wg(["genkey"])
            public = _wg(["pubkey"], private + "\n")
            if is_valid_key(private) and is_valid_key(public):
                return private, public
        except (OSError, RuntimeError, subprocess.SubprocessError):
            pass
    return _pure_keypair()


def public_from_private(private: str) -> str:
    if shutil.which("wg"):
        try:
            return _wg(["pubkey"], private + "\n")
        except (OSError, RuntimeError, subprocess.SubprocessError):
            pass
    # The pure implementation only produces pairs, so derive by re-running it
    # is wrong; instead refuse rather than return a wrong key.
    raise RuntimeError("cannot derive the public key without the wg tool")


def random_secret(size: int = 16) -> str:
    """A URL-safe secret, used as the share-code key."""
    return base64.urlsafe_b64encode(os.urandom(size)).decode().rstrip("=")
