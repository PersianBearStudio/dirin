"""User settings: a safe-to-share ini plus a private secrets file."""

from __future__ import annotations

from dataclasses import dataclass, field, replace
from pathlib import Path

from . import paths
from .ini import Ini

DEFAULTS: dict[str, dict[str, str]] = {
    "tunnel": {
        "interface": "wg0",
        "port": "51820",
        "subnet": "10.8.0.0/24",
        "host_ip": "10.8.0.1",
        "peer_ip": "10.8.0.2",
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
        "name": "Friend",
    },
    "ui": {
        # English is the default; Persian is one switch away in Settings.
        "language": "en",
    },
}


@dataclass
class Settings:
    # tunnel
    interface: str = "wg0"
    port: int = 51820
    subnet: str = "10.8.0.0/24"
    host_ip: str = "10.8.0.1"
    peer_ip: str = "10.8.0.2"
    mtu: int = 1380
    keepalive: int = 25
    # access
    share_lan: bool = True
    route_all: bool = False
    dns: str = ""
    # router
    router_address: str = "192.168.1.1"
    router_username: str = "admin"
    router_wan_interface: str = "auto"
    manage_router: bool = True
    # watch
    interval: int = 60
    # peer
    peer_name: str = "Friend"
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
            interface=text("tunnel", "interface"),
            port=number("tunnel", "port", 51820),
            subnet=text("tunnel", "subnet"),
            host_ip=text("tunnel", "host_ip"),
            peer_ip=text("tunnel", "peer_ip"),
            mtu=number("tunnel", "mtu", 1380),
            keepalive=number("tunnel", "keepalive", 25),
            share_lan=flag("access", "share_lan"),
            route_all=flag("access", "route_all"),
            dns=ini.get("access", "dns", ""),
            router_address=text("router", "address"),
            router_username=text("router", "username"),
            router_wan_interface=text("router", "wan_interface"),
            manage_router=flag("router", "manage"),
            interval=max(15, number("watch", "interval", 60)),
            peer_name=ini.get("peer", "name", "Friend"),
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
                "peer_ip": self.peer_ip,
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

    # ----------------------------------------------------------------- handy
    @property
    def prefix(self) -> int:
        return int(self.subnet.split("/")[1]) if "/" in self.subnet else 24

    @property
    def host_cidr(self) -> str:
        return f"{self.host_ip}/{self.prefix}"

    @property
    def peer_cidr(self) -> str:
        return f"{self.peer_ip}/{self.prefix}"

    @property
    def lan_cidr(self) -> str:
        """The home LAN as seen from this machine, if it is known."""
        from . import netinfo

        local = netinfo.local_net()
        if not local.ip:
            return ""
        parts = local.ip.split(".")
        return ".".join(parts[:3]) + ".0/24"

    def peer_allowed_ips(self) -> str:
        """What the other person's app puts in AllowedIPs."""
        if self.route_all:
            return "0.0.0.0/0"
        items = [self.subnet]
        if self.share_lan:
            lan = self.lan_cidr
            if lan and lan not in items:
                items.append(lan)
        return ", ".join(items)
