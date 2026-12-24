"""Keys, peers and remembered facts, in one private json file.

Dirin does not have a fixed "host" and a fixed "guest". Any machine can share
its network with several people at once, and the same machine can also join
someone else's network. This file keeps the host identity plus one entry per
person allowed in.

The file is the only copy of the tunnel identity, so it is written atomically
with 0600. A file from the older single-peer version is upgraded in place: the
one peer it knew becomes the first entry in the list, so an already shared
config keeps working.
"""

from __future__ import annotations

import ipaddress
import json
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

from . import keys, netinfo, paths

DEFAULT_SUBNET = "10.8.0.0/24"


@dataclass
class Peer:
    """One person who may reach this network."""

    id: str = ""
    name: str = ""
    private: str = ""
    public: str = ""
    ip: str = ""
    created: float = 0.0
    enabled: bool = True
    note: str = ""

    @property
    def ready(self) -> bool:
        return keys.is_valid_key(self.public) and bool(self.ip)

    @classmethod
    def create(cls, name: str, ip: str) -> "Peer":
        private, public = keys.gen_keypair()
        return cls(
            id=keys.random_secret(6),
            name=name.strip() or "Guest",
            private=private,
            public=public,
            ip=ip,
            created=time.time(),
        )

    def rotate(self) -> None:
        """A new identity; the old config stops working immediately."""
        self.private, self.public = keys.gen_keypair()

    def as_public(self) -> dict:
        """Everything about the peer except the secret."""
        data = asdict(self)
        data.pop("private", None)
        return data


def _network(subnet: str) -> ipaddress.IPv4Network:
    try:
        return ipaddress.IPv4Network(subnet or DEFAULT_SUBNET, strict=False)
    except ValueError:
        return ipaddress.IPv4Network(DEFAULT_SUBNET)


def _host_address(subnet: str, host_ip: str) -> ipaddress.IPv4Address:
    network = _network(subnet)
    try:
        address = ipaddress.IPv4Address(host_ip)
    except (ipaddress.AddressValueError, ValueError):
        return network.network_address + 1
    return address if address in network else network.network_address + 1


def next_peer_ip(subnet: str, host_ip: str, used: set[str]) -> str:
    """The first address in the tunnel network nobody is using."""
    network = _network(subnet)
    host = _host_address(subnet, host_ip)
    for address in network.hosts():
        if address == host:
            continue
        if str(address) in used:
            continue
        return str(address)
    raise ValueError("the tunnel network is full")


def _free_ip(peers: list[Peer]) -> str:
    """A tunnel address for a peer being merged in, never one already taken."""
    used = {peer.ip for peer in peers if peer.ip}
    try:
        return next_peer_ip(DEFAULT_SUBNET, "", used)
    except ValueError:
        return "10.8.0.2"


@dataclass
class State:
    host_private: str = ""
    host_public: str = ""
    peers: list[Peer] = field(default_factory=list)
    created: float = 0.0
    endpoint: str = ""            # last public IP we saw
    endpoint_changed_at: float = 0.0
    migrated_from: str = ""

    @property
    def complete(self) -> bool:
        return keys.is_valid_key(self.host_private) and keys.is_valid_key(self.host_public)

    @property
    def shared(self) -> bool:
        """True when at least one enabled peer exists."""
        return any(peer.enabled and peer.ready for peer in self.peers)

    def enabled_peers(self) -> list[Peer]:
        return [peer for peer in self.peers if peer.enabled and peer.ready]

    # ------------------------------------------------------------------- io
    @classmethod
    def load(cls) -> "State":
        try:
            data = json.loads(paths.STATE_FILE.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            data = {}
        state = cls._from_dict(data) if isinstance(data, dict) else None
        if state is None or not state.complete:
            state = cls._import_old()
            if state is None:
                state = cls.generate()
        state.save()
        return state

    @classmethod
    def _from_dict(cls, data: dict) -> "State | None":
        if not data:
            return None
        state = cls(
            host_private=str(data.get("host_private") or ""),
            host_public=str(data.get("host_public") or ""),
            created=float(data.get("created") or 0.0),
            endpoint=str(data.get("endpoint") or ""),
            endpoint_changed_at=float(data.get("endpoint_changed_at") or 0.0),
            migrated_from=str(data.get("migrated_from") or ""),
        )
        peers: list[Peer] = []
        for item in data.get("peers") or []:
            if not isinstance(item, dict):
                continue
            peers.append(
                Peer(
                    id=str(item.get("id") or keys.random_secret(6)),
                    name=str(item.get("name") or "Guest"),
                    private=str(item.get("private") or ""),
                    public=str(item.get("public") or ""),
                    ip=str(item.get("ip") or ""),
                    created=float(item.get("created") or 0.0),
                    enabled=bool(item.get("enabled", True)),
                    note=str(item.get("note") or ""),
                )
            )
        # The single-peer era stored the other side in two flat fields. A file
        # written during the upgrade can carry both shapes at once, and the old
        # peer is a real person whose key exists nowhere else, so it is merged
        # into the list instead of being dropped.
        legacy_public = str(data.get("peer_public") or "")
        legacy_private = str(data.get("peer_private") or "")
        if legacy_public and not any(peer.public == legacy_public for peer in peers):
            peers.append(
                Peer(
                    id=keys.random_secret(6),
                    name=str(data.get("peer_name") or "Friend"),
                    private=legacy_private,
                    public=legacy_public,
                    ip=str(data.get("peer_ip") or _free_ip(peers)),
                    created=float(data.get("created") or time.time()),
                )
            )
        state.peers = peers
        return state

    def save(self) -> None:
        payload = json.dumps(
            {
                "host_private": self.host_private,
                "host_public": self.host_public,
                "peers": [asdict(peer) for peer in self.peers],
                "created": self.created,
                "endpoint": self.endpoint,
                "endpoint_changed_at": self.endpoint_changed_at,
                "migrated_from": self.migrated_from,
            },
            indent=2,
            sort_keys=True,
        ) + "\n"
        paths.secure_write(paths.STATE_FILE, payload)

    @classmethod
    def generate(cls) -> "State":
        host_private, host_public = keys.gen_keypair()
        return cls(
            host_private=host_private,
            host_public=host_public,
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
            peers=[
                Peer(
                    id=keys.random_secret(6),
                    name="Friend",
                    private=peer_private,
                    public=data["client_public"],
                    ip="10.8.0.2",
                    created=float(data.get("created") or time.time()),
                )
            ],
            created=float(data.get("created") or time.time()),
            migrated_from=str(legacy),
        )

    # -------------------------------------------------------------- identity
    def rotate_peer(self, peer_id: str) -> None:
        """New identity for one person. Their old config stops working."""
        for peer in self.peers:
            if peer.id == peer_id:
                peer.rotate()
                return

    def rotate_all(self) -> None:
        self.host_private, self.host_public = keys.gen_keypair()
        for peer in self.peers:
            peer.rotate()
        self.created = time.time()
        self.migrated_from = ""

    def note_endpoint(self, ip: str) -> bool:
        """Remember a new public IP. True if it actually changed."""
        if not ip or ip == self.endpoint:
            return False
        self.endpoint = ip
        self.endpoint_changed_at = time.time()
        return True

    # ----------------------------------------------------------------- peers
    def used_ips(self) -> set[str]:
        return {peer.ip for peer in self.peers if peer.ip}

    def add_peer(self, name: str, subnet: str, host_ip: str, ip: str = "") -> Peer:
        address = ip or next_peer_ip(subnet, host_ip, self.used_ips())
        peer = Peer.create(name, address)
        self.peers.append(peer)
        return peer

    def remove_peer(self, peer_id: str) -> bool:
        before = len(self.peers)
        self.peers = [peer for peer in self.peers if peer.id != peer_id]
        return len(self.peers) != before

    def peer(self, peer_id: str) -> Peer | None:
        return next((p for p in self.peers if p.id == peer_id), None)

    def peer_by_ip(self, ip: str) -> Peer | None:
        return next((p for p in self.peers if p.ip == ip), None)

    def peer_by_public(self, public: str) -> Peer | None:
        return next((p for p in self.peers if p.public == public), None)

    def renumber(self, subnet: str, host_ip: str) -> None:
        """Give every peer a fresh address in the tunnel network."""
        used = {host_ip}
        for peer in self.peers:
            if peer.ip and peer.ip not in used:
                used.add(peer.ip)
        for peer in self.peers:
            if not peer.ip or peer.ip in used:
                peer.ip = next_peer_ip(subnet, host_ip, used)
                used.add(peer.ip)

    # ---------------------------------------------------------------- configs
    def host_conf_text(self, settings) -> str:
        """The file /etc/wireguard/<iface>.conf gets on the host."""
        lines = [
            "[Interface]",
            "# Managed by Dirin. Local edits are overwritten.",
            f"Address = {settings.host_cidr}",
            f"ListenPort = {settings.port}",
            f"MTU = {settings.mtu}",
            f"PrivateKey = {self.host_private}",
        ]
        for peer in self.enabled_peers():
            lines += [
                "",
                "[Peer]",
                f"# {peer.name} ({peer.ip})",
                f"PublicKey = {peer.public}",
                f"AllowedIPs = {peer.ip}/32",
                f"PersistentKeepalive = {settings.keepalive}",
            ]
        return "\n".join(lines) + "\n"

    def peer_conf_text(self, settings, peer: Peer, endpoint: str = "", route_all: bool | None = None) -> str:
        """The file one person imports on their side."""
        host = endpoint or self.endpoint
        allowed = peer_allowed_ips(settings, peer, route_all)
        lines = [
            "[Interface]",
            "# Dirin",
            f"PrivateKey = {peer.private}",
            f"Address = {peer.ip}/{settings.prefix}",
            f"MTU = {settings.mtu}",
        ]
        if settings.dns:
            lines.append(f"DNS = {settings.dns}")
        lines += [
            "",
            "[Peer]",
            f"# Dirin host ({settings.peer_name or 'host'})",
            f"PublicKey = {self.host_public}",
            f"Endpoint = {host}:{settings.port}" if host else "Endpoint =",
            f"AllowedIPs = {allowed}",
            f"PersistentKeepalive = {settings.keepalive}",
        ]
        return "\n".join(lines) + "\n"

    def write_configs(self, settings, endpoint: str = "") -> list[tuple[Peer, Path]]:
        """Write the host file plus one `peer-<name>.conf` per person."""
        paths.ensure_config_dir()
        out: list[tuple[Peer, Path]] = []
        host_path = paths.CONFIG_DIR / f"{settings.interface}.conf"
        paths.secure_write(host_path, self.host_conf_text(settings))
        for peer in self.enabled_peers():
            safe = "".join(ch for ch in peer.name if ch.isalnum() or ch in "-_") or peer.id
            peer_path = paths.CONFIG_DIR / f"peer-{safe}.conf"
            paths.secure_write(peer_path, self.peer_conf_text(settings, peer, endpoint))
            out.append((peer, peer_path))
        return out


def peer_allowed_ips(settings, peer: Peer, route_all: bool | None = None) -> str:
    """What one person's app puts in AllowedIPs.

    The explicit argument wins when it is given, so a caller can preview a
    change; otherwise the saved setting decides. The default used to be
    `False`, which silently shadowed `settings.route_all` and left "route all
    internet through here" doing nothing at all.
    """
    if route_all is None:
        route_all = bool(settings.route_all)
    if route_all:
        return "0.0.0.0/0"
    items = [settings.subnet]
    if settings.share_lan:
        lan = settings.lan_cidr
        if lan and lan not in items:
            items.append(lan)
    return ", ".join(items)
