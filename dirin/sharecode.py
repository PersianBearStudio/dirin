"""The share code: a short, typo-proof way to say "connect to this address".

A full `188.211.49.34:51820` is 19 characters and easy to garble when it is
read out over the phone or retyped from a screenshot. The code packs the same
information into 16 characters of base32 with a 4-byte MAC, so a single wrong
character is caught instead of silently sending the tunnel nowhere.

Layout (10 bytes before encoding):

    ip       4   IPv4, network order
    port     2   big endian
    mac      4   HMAC-SHA256(key, "v1"|ip|port)[:4]

The version lives in the D1 prefix, so the payload is exactly 10 bytes and
encodes to exactly 16 base32 characters: four groups of four.

The MAC key is the host's WireGuard *public* key. It is already in the config
the other person holds, so nothing secret is shipped, but a code can only be
produced by someone who knows this tunnel. A forged code would only change the
endpoint, and WireGuard would refuse the handshake anyway.

Examples (Latin input, Arabic/Persian digits and spaces are accepted too):

    D1-9K2M-4QX7-RT3B-VN8W
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import ipaddress
import re
import struct

from .i18n import t

PREFIX = "D1"
VERSION = 1

# Crockford base32: no I, L, O or U, so "1/l", "0/O" are impossible mistakes.
_ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
_DECODE = {ch: i for i, ch in enumerate(_ALPHABET)}
_DECODE.update({"O": 0, "I": 1, "L": 1})

_PERSIAN_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789")

CODE_PATTERN = re.compile(r"^D1(?:[-\s]?[0-9A-Z]){16}$", re.I)


class ShareCodeError(ValueError):
    pass


def _mac_key(host_public_key: str) -> bytes:
    key = host_public_key.strip().encode()
    if not key:
        raise ShareCodeError(t("The host public key is needed to build a code"))
    return hashlib.sha256(b"dirin-share-v1|" + key).digest()


def _b32_encode(data: bytes) -> str:
    number = int.from_bytes(data, "big")
    chars = []
    for _ in range((len(data) * 8 + 4) // 5):
        chars.append(_ALPHABET[number & 31])
        number >>= 5
    return "".join(reversed(chars))


def _b32_decode(text: str, size: int) -> bytes:
    number = 0
    for char in text:
        try:
            number = (number << 5) | _DECODE[char.upper()]
        except KeyError as exc:
            raise ShareCodeError(t("A wrong character was caught: {char}").format(char=char)) from exc
    return number.to_bytes(size, "big")


def normalise(text: str) -> str:
    """Upper case, Latin digits, no spaces or punctuation."""
    return (
        text.translate(_PERSIAN_DIGITS)
        .upper()
        .replace("-", "")
        .replace("٪", "")
        .strip()
        .replace(" ", "")
    )


def encode(endpoint: str, port: int, host_public_key: str) -> str:
    """Turn `ip` (or `ip:port`) plus the tunnel port into a share code."""
    host = endpoint.strip()
    if ":" in host:
        host, _, tail = host.partition(":")
        if tail.isdigit():
            port = int(tail)
    try:
        address = ipaddress.IPv4Address(host)
    except ipaddress.AddressValueError as exc:
        raise ShareCodeError(t("«{host}» is not a valid IPv4 address").format(host=host)) from exc
    if not 0 < port < 65536:
        raise ShareCodeError(t("port out of range"))

    body = address.packed + struct.pack(">H", port)
    mac = hmac.new(_mac_key(host_public_key), body, hashlib.sha256).digest()[:4]
    text = _b32_encode(body + mac)
    return f"{PREFIX}-" + "-".join(text[i : i + 4] for i in range(0, len(text), 4))


def decode(code: str, host_public_key: str) -> tuple[str, int]:
    """Return (ip, port). Raises ShareCodeError with a reason a human can act on."""
    raw = normalise(code)
    if not raw.upper().startswith(PREFIX):
        raise ShareCodeError(t("The code must start with D1"))
    payload = raw[len(PREFIX) :]
    if len(payload) != 16:
        raise ShareCodeError(
            t("The code must be 16 characters (it has {count})").format(count=len(payload))
        )
    data = _b32_decode(payload, 10)
    body, mac = data[:6], data[6:]
    packed = body[:4]
    port = struct.unpack(">H", body[4:6])[0]
    expected = hmac.new(_mac_key(host_public_key), body, hashlib.sha256).digest()[:4]
    if not hmac.compare_digest(mac, expected):
        raise ShareCodeError(
            t("The code does not match this tunnel: mistyped or from another machine")
        )
    return str(ipaddress.IPv4Address(packed)), port


def looks_like_code(text: str) -> bool:
    return bool(CODE_PATTERN.match(text.strip()))


def parse_endpoint(text: str, host_public_key: str) -> tuple[str, int | None]:
    """Accept a share code, a bare IP or `ip:port` and return (ip, port|None)."""
    value = text.strip()
    if not value:
        raise ShareCodeError(t("Nothing was entered"))
    if looks_like_code(value) or normalise(value).startswith(PREFIX):
        return decode(value, host_public_key)
    host, _, tail = value.partition(":")
    try:
        ipaddress.IPv4Address(host.strip())
    except ipaddress.AddressValueError as exc:
        raise ShareCodeError(
            t("Enter a D1-… code or an IPv4 address (like 188.211.49.34)")
        ) from exc
    port = int(tail) if tail.isdigit() and 0 < int(tail) < 65536 else None
    return host.strip(), port


def as_base64_payload(code: str) -> str:
    """For putting a code in a QR image without a library that renders text."""
    return base64.b32encode(normalise(code).encode()).decode().rstrip("=")
