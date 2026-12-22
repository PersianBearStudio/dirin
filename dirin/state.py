"""Keys and remembered facts, in one private json file.

The file is the only copy of the tunnel identity, so it is written atomically
with 0600. If an older Lan Buddy state exists it can be imported once, so the
config already sitting on the other person's computer keeps working.
"""

from __future__ import annotations

import json
import time
from dataclasses import asdict, dataclass
from pathlib import Path

from . import keys, netinfo, paths
from .settings import Settings


@dataclass
class State:
    host_private: str = ""
    host_public: str = ""
    peer_private: str = ""
    peer_public: str = ""
    created: float = 0.0
    endpoint: str = ""            # last public IP we saw
    endpoint_changed_at: float = 0.0
    migrated_from: str = ""

    @property
    def complete(self) -> bool:
        return bool(
            keys.is_valid_key(self.host_private)
            and keys.is_valid_key(self.host_public)
            and keys.is_valid_key(self.peer_private)
            and keys.is_valid_key(self.peer_public)
        )

    # ------------------------------------------------------------------- io
    @classmethod
    def load(cls) -> "State":
        try:
            data = json.loads(paths.STATE_FILE.read_text(encoding="utf-8"))
            state = cls(**{k: v for k, v in data.items() if k in cls.__annotations__})
            if state.complete:
                return state
        except (OSError, ValueError, TypeError):
            pass
        state = cls._import_old()
        if state is None:
            state = cls.generate()
        state.save()
        return state

    def save(self) -> None:
        payload = json.dumps(asdict(self), indent=2, sort_keys=True) + "\n"
        paths.secure_write(paths.STATE_FILE, payload)

    @classmethod
    def generate(cls) -> "State":
        host_private, host_public = keys.gen_keypair()
        peer_private, peer_public = keys.gen_keypair()
        return cls(
            host_private=host_private,
            host_public=host_public,
            peer_private=peer_private,
            peer_public=peer_public,
            created=time.time(),
        )

    @classmethod
    def _import_old(cls) -> "State | None":
        """Read the Lan Buddy state once, so an existing tunnel is not broken."""
        legacy = Path.home() / ".config" / "lan-buddy" / "state.json"
        try:
            data = json.loads(legacy.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return None
        host_private = data.get("host_private", "")
        peer_private = data.get("client_private", "")
        if not (keys.is_valid_key(host_private) and keys.is_valid_key(peer_private)):
            return None
        if not (keys.is_valid_key(data.get("host_public", "")) and
                keys.is_valid_key(data.get("client_public", ""))):
            return None
        netinfo.log("state imported from Lan Buddy")
        return cls(
            host_private=host_private,
            host_public=data["host_public"],
            peer_private=peer_private,
            peer_public=data["client_public"],
            created=float(data.get("created") or time.time()),
            migrated_from=str(legacy),
        )

    # -------------------------------------------------------------- identity
    def rotate_peer(self) -> None:
        """New identity for the other person. Their old config stops working."""
        self.peer_private, self.peer_public = keys.gen_keypair()

    def rotate_all(self) -> None:
        self.host_private, self.host_public = keys.gen_keypair()
        self.peer_private, self.peer_public = keys.gen_keypair()
        self.created = time.time()
        self.migrated_from = ""

    def note_endpoint(self, ip: str) -> bool:
        """Remember a new public IP. True if it actually changed."""
        if not ip or ip == self.endpoint:
            return False
        self.endpoint = ip
        self.endpoint_changed_at = time.time()
        return True

    # ---------------------------------------------------------------- configs
    def host_conf_text(self, settings: Settings) -> str:
        """The file /etc/wireguard/<iface>.conf gets."""
        peer = f"{settings.peer_ip}/32"
        return (
            "[Interface]\n"
            f"# Managed by Dirin. Local edits are overwritten.\n"
            f"Address = {settings.host_cidr}\n"
            f"ListenPort = {settings.port}\n"
            f"MTU = {settings.mtu}\n"
            f"PrivateKey = {self.host_private}\n"
            "\n"
            "[Peer]\n"
            f"# {settings.peer_name}\n"
            f"PublicKey = {self.peer_public}\n"
            f"AllowedIPs = {peer}\n"
        )

    def peer_conf_text(self, settings: Settings, endpoint: str = "") -> str:
        """The file the other person imports."""
        host = endpoint or self.endpoint
        allowed = settings.peer_allowed_ips()
        lines = [
            "[Interface]",
            "# Dirin - ساخته شده روی سیستم میزبان",
            f"PrivateKey = {self.peer_private}",
            f"Address = {settings.peer_cidr}",
            f"MTU = {settings.mtu}",
        ]
        if settings.dns:
            lines.append(f"DNS = {settings.dns}")
        lines += [
            "",
            "[Peer]",
            "# Dirin host",
            f"PublicKey = {self.host_public}",
            f"Endpoint = {host}:{settings.port}" if host else "Endpoint =",
            f"AllowedIPs = {allowed}",
            f"PersistentKeepalive = {settings.keepalive}",
        ]
        return "\n".join(lines) + "\n"

    def write_configs(self, settings: Settings, endpoint: str = "") -> tuple[Path, Path]:
        paths.ensure_config_dir()
        host_path = paths.CONFIG_DIR / f"{settings.interface}.conf"
        peer_path = paths.CONFIG_DIR / "peer.conf"
        paths.secure_write(host_path, self.host_conf_text(settings))
        paths.secure_write(peer_path, self.peer_conf_text(settings, endpoint))
        return host_path, peer_path
