"""What is our public address, and can anyone actually reach it?

Two jobs:

* find the public IPv4 (the number the other person has to dial), and
* decide whether inbound traffic can arrive at all (CGNAT check).

Both are done without any account and without any Dirin server. Echo services
are only used as witnesses: the majority answer wins, because a single service
in a filtered network can answer with the proxy's address instead of ours.
"""

from __future__ import annotations

import ipaddress
import re
import shutil
import subprocess
import time
import urllib.request
from dataclasses import dataclass, field

from . import paths
from .i18n import t

_IPV4 = re.compile(r"^\d{1,3}(\.\d{1,3}){3}$")

# (name, url, response-kind). They belong to different networks on purpose.
# `trace` pages answer with a small key=value text; the rest answer with the IP.
_ECHO_SOURCES = (
    ("icanhazip", "https://icanhazip.com", "plain"),
    ("cloudflare", "https://www.cloudflare.com/cdn-cgi/trace", "trace"),
    ("aws", "https://checkip.amazonaws.com", "plain"),
    ("myip.wtf", "https://myip.wtf/text", "plain"),
    ("ipify", "https://api.ipify.org", "plain"),
    ("ipinfo", "https://ipinfo.io/ip", "plain"),
)

# DNS witnesses: no HTTP involved, so they survive a broken web filter.
_DNS_ECHO = (
    ("opendns", "myip.opendns.com", "resolver1.opendns.com"),
    ("akamai", "whoami.akamai.net", "ns1-1.akamaitech.net"),
)


@dataclass
class LocalNet:
    iface: str = ""
    ip: str = ""
    mac: str = ""
    gateway: str = ""

    @property
    def prefix(self) -> int:
        return 24


@dataclass
class PublicAddress:
    """The result of asking several witnesses."""

    ip: str = ""
    votes: dict[str, str] = field(default_factory=dict)
    checked_at: float = 0.0
    error: str = ""

    @property
    def agree(self) -> int:
        """How many witnesses picked the same address, i.e. the winning count."""
        if not self.votes:
            return 0
        counts: dict[str, int] = {}
        for value in self.votes.values():
            counts[value] = counts.get(value, 0) + 1
        return max(counts.values())

    @property
    def total(self) -> int:
        return len(self.votes)


def run(cmd: list[str], timeout: int = 8) -> tuple[int, str]:
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return res.returncode, (res.stdout or "") + (res.stderr or "")
    except (OSError, subprocess.SubprocessError) as exc:
        return 1, str(exc)


def default_route() -> tuple[str, str]:
    """(interface, gateway) of the default route."""
    rc, out = run(["ip", "route", "show", "default"])
    if rc == 0:
        for line in out.splitlines():
            parts = line.split()
            if "dev" in parts:
                gw = parts[parts.index("via") + 1] if "via" in parts else ""
                return parts[parts.index("dev") + 1], gw
    return "", ""


def local_net() -> LocalNet:
    iface, gateway = default_route()
    ip = mac = ""
    if iface:
        rc, out = run(["ip", "-4", "-o", "addr", "show", "dev", iface])
        if rc == 0:
            found = re.search(r"inet\s+(\d+\.\d+\.\d+\.\d+)", out)
            if found:
                ip = found.group(1)
        rc, out = run(["ip", "-o", "link", "show", "dev", iface])
        if rc == 0:
            found = re.search(r"link/\S+\s+([0-9a-f:]{17})", out)
            if found:
                mac = found.group(1).upper()
    return LocalNet(iface=iface, ip=ip, mac=mac, gateway=gateway)


def _clean(value: str) -> str:
    value = value.strip().strip('"').strip("'")
    return value if _IPV4.match(value) and _public_ipv4(value) else ""


def _public_ipv4(value: str) -> bool:
    try:
        address = ipaddress.IPv4Address(value)
    except ipaddress.AddressValueError:
        return False
    return not (
        address.is_private
        or address.is_loopback
        or address.is_link_local
        or address.is_reserved
        or address.is_multicast
    )


def _env_without_proxy() -> dict[str, str]:
    import os

    return {k: v for k, v in os.environ.items() if "proxy" not in k.lower()}


def _fetch(url: str, kind: str, iface: str, timeout: int) -> str:
    cmd = ["curl", "-4", "-fsS", "--max-time", str(timeout)]
    if iface:
        cmd += ["--interface", iface]
    cmd.append(url)
    try:
        res = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout + 3,
            env=_env_without_proxy(),
        )
    except (OSError, subprocess.SubprocessError):
        return ""
    if res.returncode != 0:
        return ""
    text = res.stdout.strip()
    if kind == "trace":
        for line in text.splitlines():
            key, _, value = line.partition("=")
            if key.strip() == "ip":
                return _clean(value)
        return ""
    # Some services put the address on the first line only.
    return _clean(text.splitlines()[0] if text else "")


def _dns_echo(name: str, server: str) -> str:
    """Ask a resolver what it sees us as. Works even when HTTP is filtered."""
    if not shutil.which("dig"):
        return ""
    rc, out = run(["dig", "+short", "+time=3", "+tries=1", name, f"@{server}"], timeout=8)
    if rc != 0:
        return ""
    for line in out.splitlines():
        candidate = _clean(line)
        if candidate:
            return candidate
    return ""


def public_address(iface: str = "", timeout: int = 6) -> PublicAddress:
    """Majority vote over independent witnesses."""
    result = PublicAddress(checked_at=time.time())
    counts: dict[str, int] = {}
    for name, url, kind in _ECHO_SOURCES:
        value = _fetch(url, kind, iface, timeout)
        if value:
            result.votes[name] = value
            counts[value] = counts.get(value, 0) + 1
    for name, question, server in _DNS_ECHO:
        value = _dns_echo(question, server)
        if value:
            result.votes[name] = value
            counts[value] = counts.get(value, 0) + 1

    if not counts:
        result.error = t("No source answered (internet or DNS is unavailable)")
        return result
    # Highest vote count; on a tie keep the address more witnesses agree on,
    # which is the same thing, so sort deterministically.
    result.ip = max(counts, key=lambda ip: (counts[ip], ip))
    if counts[result.ip] < max(2, (len(result.votes) + 1) // 2):
        result.error = t("Sources disagreed; the result is not reliable")
    return result


def is_private_wan(ip: str) -> bool:
    """True if the router's WAN address belongs to a CGNAT/shared range."""
    try:
        address = ipaddress.IPv4Address(ip)
    except ipaddress.AddressValueError:
        return False
    cgnat = ipaddress.IPv4Network("100.64.0.0/10")
    return address in cgnat or address.is_private


def ports_free() -> dict:
    """A quick check of what else is listening, for the settings screen."""
    rc, out = run(["ss", "-tlnH"])
    listening = set()
    if rc == 0:
        for line in out.splitlines():
            parts = line.split()
            if len(parts) > 3:
                listening.add(parts[3])
    return {"raw": sorted(listening)}


def interface_up(iface: str) -> bool:
    rc, _ = run(["ip", "link", "show", "dev", iface])
    return rc == 0


def tunnel_running(iface: str) -> bool:
    rc, out = run(["wg", "show", iface])
    return rc == 0 and bool(out.strip())


def peer_handshake(iface: str) -> list[dict]:
    """Peers with a recent handshake, without needing root."""
    rc, out = run(["wg", "show", iface, "latest-handshakes"])
    if rc != 0:
        return []
    now = time.time()
    peers = []
    for line in out.splitlines():
        bits = line.split()
        if len(bits) != 2:
            continue
        try:
            stamp = int(bits[1])
        except ValueError:
            continue
        peers.append(
            {
                "public_key": bits[0],
                "seconds_ago": int(now - stamp) if stamp else None,
            }
        )
    return peers


def peer_handshake_all(ifaces: tuple[str, ...] = ("dirin", "dirin-guest")) -> dict[str, int | None]:
    """Newest handshake for every peer key, across the interfaces we own.

    Values are seconds since the handshake, or None when the peer never
    completed one. A peer seen on more than one interface keeps the newest.
    """
    seen: dict[str, int | None] = {}
    for iface in ifaces:
        for row in peer_handshake(iface):
            key = row["public_key"]
            age = row["seconds_ago"]
            previous = seen.get(key)
            if key not in seen or (age is not None and (previous is None or age < previous)):
                seen[key] = age
    return seen


def log(message: str, level: str = "info") -> None:
    """Append a line to the private log. Never raises."""
    try:
        paths.ensure_config_dir()
        stamp = time.strftime("%Y-%m-%d %H:%M:%S")
        with open(paths.LOG_FILE, "a", encoding="utf-8") as fh:
            fh.write(f"{stamp} {level:<5} {message}\n")
        if paths.LOG_FILE.stat().st_size > 512_000:
            paths.LOG_FILE.write_text("", encoding="utf-8")
    except OSError:
        pass
