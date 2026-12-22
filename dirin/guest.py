"""Guest mode: the other side of Dirin.

A guest is the person on the outside who wants to reach the host's network.
There are two ways in, and both end at the same place:

1. **A config file** - `dirin.conf` from the host's bundle. It already holds the
   private key, the host's public key and the endpoint, so nothing is typed and
   nothing can be mistyped. This is the normal path.
2. **A short code** - `D1-XXXX-...` - only carries the address, so it is used to
   *update* the endpoint when the host's public IP moved. It cannot build a
   tunnel on its own, and the window says so instead of pretending.

Nothing here needs root at install time and nothing is written to /etc by the
unprivileged user, so Dirin runs from a normal desktop account.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

from . import netinfo, paths, sharecode
from .i18n import t
from .settings import Settings

Logger = Callable[[str], None]


def _noop(_: str) -> None:
    return None


GUEST_DIR = paths.CONFIG_DIR / "guest"
GUEST_CONF = GUEST_DIR / "dirin-guest.conf"
GUEST_IFACE = "dirin0"
HANDSHAKE_MAX_AGE = 180


@dataclass
class GuestProfile:
    """What the guest is currently pointed at."""

    endpoint: str = ""
    port: int = 0
    host_public: str = ""
    allowed: str = ""
    interface: str = GUEST_IFACE
    code: str = ""
    saved_at: float = 0.0
    source: str = ""  # "file" or "code"

    @property
    def ready(self) -> bool:
        return bool(self.endpoint and self.host_public)


# ------------------------------------------------------------------ profile io
def _profile_path() -> Path:
    return GUEST_DIR / "profile.json"


def load_profile() -> GuestProfile:
    import json

    try:
        data = json.loads(_profile_path().read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return GuestProfile()
    known = {name for name in GuestProfile.__annotations__}
    return GuestProfile(**{k: v for k, v in data.items() if k in known})


def load_saved_config() -> str:
    """The config last used, so the guest can reconnect without the file."""
    try:
        return GUEST_CONF.read_text(encoding="utf-8")
    except OSError:
        return ""


def save_profile(profile: GuestProfile) -> None:
    import json

    GUEST_DIR.mkdir(parents=True, exist_ok=True)
    profile.saved_at = time.time()
    paths.secure_write(_profile_path(), json.dumps(profile.__dict__, indent=2) + "\n")


# --------------------------------------------------------------- the .conf file
CONF_KEYS = ("privatekey", "address", "mtu", "dns", "publickey", "endpoint", "allowedips")


def read_config(text: str) -> dict[str, str]:
    """Flatten a wg-quick file into lower-case keys. Never logs a key."""
    out: dict[str, str] = {}
    section = ""
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line.strip("[]").strip().lower()
            continue
        if "=" not in line:
            continue
        key, _, value = line.partition("=")
        key = key.strip().lower()
        if key == "allowedips":
            key = "allowedips"
        out[key] = value.strip()
        if key == "endpoint":
            out["_endpoint_section"] = section
    return out


@dataclass
class ImportResult:
    ok: bool = False
    endpoint: str = ""
    port: int = 0
    reason: str = ""
    used_code: bool = False
    text: str = ""

    @property
    def summary(self) -> str:
        if not self.ok:
            return self.reason
        return f"{self.endpoint}:{self.port}"


def inspect_config(text: str) -> ImportResult:
    """Check that a pasted/loaded config can actually build a tunnel."""
    values = read_config(text)
    missing = [key for key in ("privatekey", "address", "publickey") if not values.get(key)]
    if missing:
        names = "، ".join(missing)
        return ImportResult(reason=t("This file is incomplete; missing: {names}").format(names=names))
    endpoint = values.get("endpoint", "")
    if not endpoint:
        return ImportResult(reason=t("The file has no endpoint; enter the host address with a code"))
    host, _, tail = endpoint.rpartition(":")
    if not host:
        host, tail = endpoint, ""
    port = int(tail) if tail.isdigit() and 0 < int(tail) < 65536 else 51820
    return ImportResult(
        ok=True,
        endpoint=host,
        port=port,
        text=text,
    )


def load_config_file(path: Path) -> ImportResult:
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        return ImportResult(reason=t("Could not read the file: {reason}").format(reason=exc))
    return inspect_config(text)


def update_endpoint(text: str, endpoint: str, port: int) -> str:
    """Point an existing config at a new address, keeping every key."""
    lines: list[str] = []
    section = ""
    seen = False
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("[") and line.endswith("]"):
            section = line.strip("[]").strip().lower()
            lines.append(raw)
            continue
        if section == "peer" and line.lower().startswith("endpoint") and "=" in line:
            lines.append(f"Endpoint = {endpoint}:{port}")
            seen = True
            continue
        lines.append(raw)
    if not seen:
        lines.append("")
        lines.append("[Peer]")
        lines.append(f"Endpoint = {endpoint}:{port}")
    return "\n".join(lines).rstrip() + "\n"


def parse_input(text: str, expected_host_public: str = "") -> ImportResult:
    """Turn a pasted code, a whole config, or `ip[:port]` into an endpoint.

    A full config wins because it carries the keys. A code alone only learns the
    address; it cannot verify itself without the host's public key, so that case
    answers with the reason instead of a half-built tunnel.
    """
    value = (text or "").strip()
    if not value:
        return ImportResult(reason=t("Nothing was entered"))
    if "[interface]" in value.lower():
        return inspect_config(value)

    need_key = sharecode.normalise(value).startswith(sharecode.PREFIX)
    if need_key:
        if not expected_host_public:
            return ImportResult(
                reason=(
                    t("The code only carries the address. You also need the host public key or their config file.")
                )
            )
        try:
            endpoint, port = sharecode.decode(value, expected_host_public)
        except sharecode.ShareCodeError as exc:
            return ImportResult(reason=str(exc))
        return ImportResult(ok=True, endpoint=endpoint, port=port, used_code=True)

    try:
        endpoint, port = sharecode.parse_endpoint(value, expected_host_public)
    except sharecode.ShareCodeError as exc:
        return ImportResult(reason=str(exc))
    return ImportResult(ok=True, endpoint=endpoint, port=port or 51820)


# ------------------------------------------------------------------ the tunnel
def _pkexec(args: list[str], timeout: int = 150) -> tuple[int, str]:
    try:
        result = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    except (OSError, subprocess.SubprocessError) as exc:
        return 127, str(exc)
    return result.returncode, (result.stdout or "") + (result.stderr or "")


def _helper_path() -> Path | None:
    """The small root helper installed by the package, or next to the source."""
    candidates = (
        paths.PROJECT_DIR / "host" / "dirin-guest-root.py",
        Path("/usr/lib/dirin/dirin-guest-root.py"),
    )
    for path in candidates:
        if path.is_file():
            return path
    return None


def _write_temp(text: str) -> Path:
    fd, tmp = tempfile.mkstemp(prefix="dirin-guest-", suffix=".conf")
    os.close(fd)
    path = Path(tmp)
    path.write_text(text, encoding="utf-8")
    path.chmod(0o600)
    return path


def install_config(text: str, log: Logger = _noop) -> bool:
    """Bring the given wg-quick config up through the root helper."""
    if not shutil.which("wg-quick"):
        log(t("wg-quick is not installed; install WireGuard with sudo apt install wireguard"))
        return False
    checked = inspect_config(text)
    if not checked.ok:
        log(checked.reason)
        return False

    GUEST_DIR.mkdir(parents=True, exist_ok=True)
    paths.secure_write(GUEST_CONF, text)

    tmp_path = _write_temp(text)
    try:
        helper = _helper_path()
        if helper and shutil.which("pkexec"):
            code, out = _pkexec(
                ["pkexec", sys.executable or "python3", str(helper), "up", str(tmp_path)]
            )
        else:
            code, out = _pkexec(
                [
                    "pkexec",
                    "install",
                    "-m",
                    "600",
                    "-D",
                    str(tmp_path),
                    f"/etc/wireguard/{GUEST_IFACE}.conf",
                ]
            )
            if code == 0:
                code, out = _pkexec(["pkexec", "wg-quick", "up", GUEST_IFACE])
    finally:
        try:
            tmp_path.unlink()
        except OSError:
            pass
    if code != 0:
        log(t("Could not bring the tunnel up: {reason}").format(reason=out.strip()[-300:]))
        return False
    log(t("The guest tunnel is up"))
    return True


def stop_tunnel(log: Logger = _noop) -> bool:
    helper = _helper_path()
    if helper and shutil.which("pkexec"):
        code, _ = _pkexec(["pkexec", sys.executable or "python3", str(helper), "down"])
    else:
        code, _ = _pkexec(["pkexec", "wg-quick", "down", GUEST_IFACE])
    log(t("The guest tunnel came down") if code == 0 else t("The guest tunnel was not running"))
    return code == 0


def tunnel_state() -> dict:
    """What the guest tunnel is doing right now, without root."""
    rc, _ = netinfo.run(["ip", "link", "show", "dev", GUEST_IFACE])
    up = rc == 0
    handshake: int | None = None
    if up:
        for peer in netinfo.peer_handshake(GUEST_IFACE):
            age = peer.get("seconds_ago")
            if age is not None and (handshake is None or age < handshake):
                handshake = age
    return {
        "interface": GUEST_IFACE,
        "up": up,
        "handshake": handshake,
        "online": handshake is not None and handshake < HANDSHAKE_MAX_AGE,
    }
