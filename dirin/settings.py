"""User settings: a safe-to-share ini plus a private secrets file."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

from . import paths
from .i18n import t
from .ini import Ini

# The tunnel interface name ends up in a file path and a systemd unit name that
# are handled by the root helper, so it must never carry "/", ".." or dashes
# that systemd would read as option separators.
INTERFACE_RE = re.compile(r"^[A-Za-z0-9_]{1,15}$")

# Dirin always owns its own interface. `wg0` is the name every other WireGuard
# setup picks first, so using it here would let a Stop or an uninstall take down
# a tunnel that belongs to somebody else. Never default to it and never accept
# it from a settings file that predates this rule.
DEFAULT_INTERFACE = "dirin0"
FOREIGN_INTERFACES = frozenset({"wg0"})


class InterfaceRefused(RuntimeError):
    """The configured interface is not one Dirin may act on."""


def interface_is_owned(name: str | None) -> bool:
    """True only for a plain name that is not a well-known foreign tunnel."""
    candidate = (name or "").strip()
    return bool(INTERFACE_RE.match(candidate)) and candidate.lower() not in FOREIGN_INTERFACES


def safe_interface(name: str | None) -> str:
    """A name Dirin may act on, falling back to `dirin0`.

    An unsafe, empty, or foreign name (like `wg0`) is never returned, so a
    caller that follows the result can never stop a tunnel Dirin did not make.
    """
    candidate = (name or "").strip()
    if INTERFACE_RE.match(candidate) and candidate.lower() not in FOREIGN_INTERFACES:
        return candidate
    return DEFAULT_INTERFACE


def require_owned_interface(name: str | None) -> str:
    """Like `safe_interface`, but refuses instead of quietly substituting.

    Used by the paths that stop something: silently swapping the name there
    would leave the person believing the tunnel they asked about is down.
    """
    candidate = (name or "").strip()
    if not interface_is_owned(candidate):
        raise InterfaceRefused(
            t(
                "“{name}” is not an interface Dirin created. Dirin only touches "
                "its own tunnel and never {foreign}."
            ).format(name=candidate or "—", foreign="wg0")
        )
    return candidate

DEFAULTS: dict[str, dict[str, str]] = {
    "tunnel": {
        "interface": DEFAULT_INTERFACE,
        "port": "51820",
        "subnet": "10.8.0.0/24",
        "host_ip": "10.8.0.1",
        "mtu": "1380",
        "keepalive": "25",
    },
    "access": {
        # Give the other person the whole home LAN too, not just this machine.
        "share_lan": "yes",
        # Send their internet traffic through here. Off by default: slower and
        # easy to get wrong.
        "route_all": "no",
        "dns": "",
    },
    "host": {
        # The on/off switch. When it is off the tunnel is down and nobody can
        # reach this computer, even with a valid config.
        "enabled": "no",
    },
    "router": {
        "address": "192.168.1.1",
        "username": "admin",
        "wan_interface": "auto",
        # Optional: let the app keep the port forward and reservation right.
        "manage": "yes",
    },
    "watch": {
        # Seconds between public-IP checks in the background watcher.
        "interval": "60",
    },
    "peer": {
        # Default name for a newly added person; the window asks for a real one.
        "name": "",
    },
    "messenger": {
        # The small chat built on the same tunnel. It listens only on the
        # tunnel address, never on the LAN or the internet.
        "enabled": "yes",
        "port": "51821",
        "notify": "yes",
    },
    "ui": {
        # English is the default; Persian is one switch away in Settings.
        "language": "en",
    },
}


@dataclass
class Settings:
    # tunnel
    interface: str = DEFAULT_INTERFACE
    port: int = 51820
    subnet: str = "10.8.0.0/24"
    host_ip: str = "10.8.0.1"
    mtu: int = 1380
    keepalive: int = 25
    # access
    share_lan: bool = True
    route_all: bool = False
    dns: str = ""
    # host switch
    host_enabled: bool = False
    # router
    router_address: str = "192.168.1.1"
    router_username: str = "admin"
    router_wan_interface: str = "auto"
    manage_router: bool = True
    # watch
    interval: int = 60
    # peer
    peer_name: str = ""
    # messenger
    messenger_enabled: bool = True
    messenger_port: int = 51821
    messenger_notify: bool = True
    # interface
    language: str = "en"
    router_password: str = field(default="", repr=False)

    # ------------------------------------------------------------------ load
    @classmethod
    def load(cls, path: Path | None = None) -> "Settings":
        ini = Ini.load(path or paths.SETTINGS_FILE)

        def text(section: str, key: str) -> str:
            return ini.get(section, key, DEFAULTS[section][key])

        def number(section: str, key: str, fallback: int) -> int:
            return ini.get_int(section, key, fallback)

        def flag(section: str, key: str) -> bool:
            return ini.get(section, key, DEFAULTS[section][key]).strip().lower() in (
                "1", "yes", "true", "on", "بله",
            )

        settings = cls(
            interface=safe_interface(text("tunnel", "interface")),
            port=number("tunnel", "port", 51820),
            subnet=text("tunnel", "subnet"),
            host_ip=text("tunnel", "host_ip"),
            mtu=number("tunnel", "mtu", 1380),
            keepalive=number("tunnel", "keepalive", 25),
            share_lan=flag("access", "share_lan"),
            route_all=flag("access", "route_all"),
            dns=ini.get("access", "dns", ""),
            host_enabled=flag("host", "enabled"),
            router_address=text("router", "address"),
            router_username=text("router", "username"),
            router_wan_interface=text("router", "wan_interface"),
            manage_router=flag("router", "manage"),
            interval=max(15, number("watch", "interval", 60)),
            peer_name=ini.get("peer", "name", ""),
            messenger_enabled=flag("messenger", "enabled"),
            messenger_port=number("messenger", "port", 51821),
            messenger_notify=flag("messenger", "notify"),
            language=ini.get("ui", "language", DEFAULTS["ui"]["language"]),
        )
        settings.router_password = Ini.load(paths.SECRETS_FILE).get(
            "router", "password", ""
        )
        return settings

    def save(self) -> None:
        ini = Ini.load(paths.SETTINGS_FILE)
        ini.update(
            "tunnel",
            {
                "interface": self.interface,
                "port": str(self.port),
                "subnet": self.subnet,
                "host_ip": self.host_ip,
                "mtu": str(self.mtu),
                "keepalive": str(self.keepalive),
            },
        )
        ini.update(
            "access",
            {
                "share_lan": "yes" if self.share_lan else "no",
                "route_all": "yes" if self.route_all else "no",
                "dns": self.dns,
            },
        )
        ini.update("host", {"enabled": "yes" if self.host_enabled else "no"})
        ini.update(
            "router",
            {
                "address": self.router_address,
                "username": self.router_username,
                "wan_interface": self.router_wan_interface,
                "manage": "yes" if self.manage_router else "no",
            },
        )
        ini.update("watch", {"interval": str(self.interval)})
        ini.update("peer", {"name": self.peer_name})
        ini.update(
            "messenger",
            {
                "enabled": "yes" if self.messenger_enabled else "no",
                "port": str(self.messenger_port),
                "notify": "yes" if self.messenger_notify else "no",
            },
        )
        ini.update("ui", {"language": self.language})
        paths.ensure_config_dir()
        ini.save(paths.SETTINGS_FILE)

        if self.router_password:
            secrets = Ini.load(paths.SECRETS_FILE)
            secrets.set("router", "password", self.router_password)
            secrets.save(paths.SECRETS_FILE)
            try:
                paths.SECRETS_FILE.chmod(0o600)
            except OSError:
                pass
        else:
            # Clearing the field in the window must also clear the stored one,
            # otherwise the old password comes back on the next start.
            secrets = Ini.load(paths.SECRETS_FILE)
            if secrets.get("router", "password", ""):
                secrets.set("router", "password", "")
                secrets.save(paths.SECRETS_FILE)

    # ----------------------------------------------------------------- handy
    @property
    def prefix(self) -> int:
        return int(self.subnet.split("/")[1]) if "/" in self.subnet else 24

    @property
    def host_cidr(self) -> str:
        return f"{self.host_ip}/{self.prefix}"

    @property
    def lan_cidr(self) -> str:
        """The home LAN as seen from this machine, if it is known."""
        from . import netinfo

        local = netinfo.local_net()
        if not local.ip:
            return ""
        parts = local.ip.split(".")
        return ".".join(parts[:3]) + ".0/24"
