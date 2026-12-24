"""Share codes: what to paste so the other side can connect.

There are two codes and they solve two different problems.

**D1 - the address** (16 characters, 10 bytes packed). It only says *where* to
connect, signed with the host's public key so a typo is caught instead of
quietly pointing the tunnel at the wrong machine. It is used to *update* an
existing tunnel when the host's public IP moved.

**D2 - the whole profile.** It carries the endpoint, the host's public key, the
guest's private key, the guest's tunnel address, the MTU and the routes, all
inside one text. The guest pastes it and Dirin builds the config locally: no
file is ever sent and nothing has to be edited by hand. Both systems are equal
here; a Linux guest pastes the same code a Windows guest does.

A whole-profile code is long on purpose: everything the tunnel needs has to
travel in it. It is meant for copy and paste (a chat message, a QR image), not
for reading aloud.

Layout of the D2 body (86 bytes), big endian:

    0   1   ord("D")
    1   1   version, 2
    2   4   IPv4 endpoint
    6   2   UDP port
    8   4   guest tunnel address
    12  1   tunnel prefix length
    13  2   MTU
    15  32  host WireGuard public key, raw
    47  32  guest private key, raw
    79  4   home LAN network, 0.0.0.0 when not shared
    83  1   home LAN prefix length
    84  1   flags: bit0 share the LAN, bit1 route all traffic
    85  1   reserved, zero

followed by a 5-byte HMAC-SHA256 over all of it, keyed with the host's public
key. Any character damage changes the signature, so a broken paste is refused
instead of producing a tunnel that never connects.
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

PROFILE_PREFIX = "D2"
PROFILE_VERSION = 2
PROFILE_BODY = 86

# Crockford base32: no I, L, O or U, so "1/l", "0/O" are impossible mistakes.
_ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
_DECODE = {ch: i for i, ch in enumerate(_ALPHABET)}
_DECODE.update({"O": 0, "I": 1, "L": 1})

_PERSIAN_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789")

CODE_PATTERN = re.compile(r"^D1(?:[-\s]?[0-9A-Z]){16}$", re.I)
PROFILE_PATTERN = re.compile(r"^D2(?:[-\s]?[0-9A-Z])+$", re.I)

# 86 body bytes + 5 signature bytes = 91 bytes, which needs 146 base32 chars.
_PROFILE_BYTES = PROFILE_BODY + 5
_PROFILE_CHARS = (_PROFILE_BYTES * 8 + 4) // 5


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
            raise ShareCodeError(
                t("A wrong character was caught: {char}").format(char=char)
            ) from exc
    try:
        return number.to_bytes(size, "big")
    except OverflowError as exc:
        raise ShareCodeError(t("The code is too long; copy it again")) from exc


def _body(endpoint: str, port: int) -> bytes:
    try:
        address = ipaddress.IPv4Address(endpoint.strip())
    except ipaddress.AddressValueError as exc:
        raise ShareCodeError(
            t("«{host}» is not a valid IPv4 address").format(host=endpoint)
        ) from exc
    if not 0 < port < 65536:
        raise ShareCodeError(t("port out of range"))
    return address.packed + struct.pack(">H", port)


def _sign(host_public_key: str, body: bytes, peers: int = 0) -> bytes:
    message = body + struct.pack(">B", max(0, min(peers, 255)))
    return hmac.new(_mac_key(host_public_key), message, hashlib.sha256).digest()[:4]


def normalise(text: str) -> str:
    """Upper case, Latin digits, no spaces or punctuation."""
    return (
        text.translate(_PERSIAN_DIGITS)
        .upper()
        .replace("-", "")
        .replace("٪", "")
        .strip()
        .replace(" ", "")
        .replace("\n", "")
        .replace("\r", "")
    )


def encode(endpoint: str, port: int, host_public_key: str, peers: int = 0) -> str:
    """Turn `ip` (or `ip:port`) plus the tunnel port into an address-only code."""
    host = endpoint.strip()
    if ":" in host:
        host, _, tail = host.partition(":")
        if tail.isdigit():
            port = int(tail)
    body = _body(host, port)
    mac = _sign(host_public_key, body, peers)
    text = _b32_encode(body + mac)
    return f"{PREFIX}-" + "-".join(text[i : i + 4] for i in range(0, len(text), 4))


def decode(code: str, host_public_key: str, peers: int = 0) -> tuple[str, int]:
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
    expected = _sign(host_public_key, body, peers)
    if not hmac.compare_digest(mac, expected):
        raise ShareCodeError(
            t("The code does not match this tunnel: mistyped or from another machine")
        )
    return str(ipaddress.IPv4Address(body[:4])), struct.unpack(">H", body[4:6])[0]


# --------------------------------------------------------------- whole profile
class Profile:
    """Everything a guest needs, carried inside one D2 code."""

    def __init__(
        self,
        endpoint: str = "",
        port: int = 51820,
        host_public: str = "",
        private: str = "",
        address: str = "",
        mtu: int = 1380,
        lan: str = "",
        share_lan: bool = False,
        route_all: bool = False,
    ) -> None:
        self.endpoint = endpoint
        self.port = port
        self.host_public = host_public
        self.private = private
        self.address = address  # full cidr, e.g. 10.8.0.2/24
        self.mtu = mtu
        self.lan = lan  # e.g. 192.168.1.0/24, empty when not shared
        self.share_lan = share_lan
        self.route_all = route_all

    def allowed_ips(self) -> str:
        if self.route_all:
            return "0.0.0.0/0"
        network = ipaddress.IPv4Interface(self.address).network
        items = [str(network)]
        if self.share_lan and self.lan and self.lan not in items:
            items.append(self.lan)
        return ", ".join(items)

    def conf_text(self) -> str:
        """The wg-quick file built locally, never received from the host."""
        network = ipaddress.IPv4Interface(self.address).network
        host_ip = network.network_address + 1
        lines = [
            "[Interface]",
            "# Dirin: built from a code, no file needed",
            f"PrivateKey = {self.private}",
            f"Address = {self.address}",
            f"MTU = {self.mtu}",
            "",
            "[Peer]",
            f"# Dirin host {host_ip}",
            f"PublicKey = {self.host_public}",
            f"Endpoint = {self.endpoint}:{self.port}",
            f"AllowedIPs = {self.allowed_ips()}",
            "PersistentKeepalive = 25",
        ]
        return "\n".join(lines) + "\n"


def _raw_key(key: str) -> bytes:
    try:
        raw = base64.b64decode(key.strip(), validate=True)
    except (ValueError, TypeError) as exc:
        raise ShareCodeError(t("That is not a WireGuard key")) from exc
    if len(raw) != 32:
        raise ShareCodeError(t("That is not a WireGuard key"))
    return raw


def _network_or_zero(value: str) -> tuple[bytes, int]:
    if not value:
        return b"\x00\x00\x00\x00", 0
    try:
        network = ipaddress.IPv4Network(value, strict=False)
    except ValueError:
        return b"\x00\x00\x00\x00", 0
    return network.network_address.packed, network.prefixlen


def encode_profile(profile: Profile) -> str:
    """The whole-profile code, one string."""
    try:
        endpoint = ipaddress.IPv4Address(profile.endpoint.strip())
    except ipaddress.AddressValueError as exc:
        raise ShareCodeError(
            t("«{host}» is not a valid IPv4 address").format(host=profile.endpoint)
        ) from exc
    if not 0 < profile.port < 65536:
        raise ShareCodeError(t("port out of range"))
    iface = ipaddress.IPv4Interface(profile.address)
    lan_raw, lan_prefix = _network_or_zero(profile.lan)
    flags = (1 if profile.share_lan else 0) | (2 if profile.route_all else 0)
    body = b"".join(
        (
            b"D",
            bytes([PROFILE_VERSION]),
            endpoint.packed,
            struct.pack(">H", profile.port),
            iface.ip.packed,
            bytes([iface.network.prefixlen]),
            struct.pack(">H", max(1280, min(profile.mtu, 65535))),
            _raw_key(profile.host_public),
            _raw_key(profile.private),
            lan_raw,
            bytes([lan_prefix, flags, 0]),
        )
    )
    if len(body) != PROFILE_BODY:  # a layout mistake must never ship silently
        raise ShareCodeError(t("The code could not be built"))
    mac = hmac.new(_raw_key(profile.host_public), body, hashlib.sha256).digest()[:5]
    return PROFILE_PREFIX + _b32_encode(body + mac)


def decode_profile(code: str) -> Profile:
    """Read a whole-profile code and return the profile it carries."""
    raw = normalise(code)
    if not raw.upper().startswith(PROFILE_PREFIX):
        raise ShareCodeError(t("This is not a profile code"))
    payload = raw[len(PROFILE_PREFIX) :]
    if len(payload) != _PROFILE_CHARS:
        raise ShareCodeError(
            t("The code is incomplete: copy the whole thing without a line break")
        )
    data = _b32_decode(payload, _PROFILE_BYTES)
    body, mac = data[:PROFILE_BODY], data[PROFILE_BODY:]
    if body[:1] != b"D" or body[1] != PROFILE_VERSION:
        raise ShareCodeError(t("This code was made by a different Dirin version"))
    host_raw = body[15:47]
    expected = hmac.new(host_raw, body, hashlib.sha256).digest()[:5]
    if not hmac.compare_digest(mac, expected):
        raise ShareCodeError(
            t("The code does not match: mistyped, shortened or from another machine")
        )
    endpoint = str(ipaddress.IPv4Address(body[2:6]))
    port = struct.unpack(">H", body[6:8])[0]
    address = str(ipaddress.IPv4Address(body[8:12])) + f"/{body[12]}"
    mtu = struct.unpack(">H", body[13:15])[0]
    private = base64.b64encode(body[47:79]).decode()
    lan_raw, lan_prefix, flags = body[79:83], body[83], body[84]
    lan = ""
    if lan_prefix:
        lan = str(ipaddress.IPv4Network((ipaddress.IPv4Address(lan_raw), lan_prefix), strict=False))
    return Profile(
        endpoint=endpoint,
        port=port,
        host_public=base64.b64encode(host_raw).decode(),
        private=private,
        address=address,
        mtu=mtu or 1380,
        lan=lan,
        share_lan=bool(flags & 1),
        route_all=bool(flags & 2),
    )


def looks_like_code(text: str) -> bool:
    return bool(CODE_PATTERN.match(text.strip()))


def looks_like_profile(text: str) -> bool:
    return normalise(text).startswith(PROFILE_PREFIX)


def parse_endpoint(text: str, host_public_key: str, peers: int = 0) -> tuple[str, int | None]:
    """Accept a share code, a bare IP or `ip:port` and return (ip, port|None)."""
    value = text.strip()
    if not value:
        raise ShareCodeError(t("Nothing was entered"))
    if looks_like_code(value) or normalise(value).startswith(PREFIX):
        return decode(value, host_public_key, peers)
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
