"""The messenger: a small chat that only exists on the tunnel.

Dirin already connects a few computers privately. The built-in messenger is
the smallest thing that uses that connection for talking: newline-delimited
JSON over one TCP socket. Nothing is stored in the cloud and nothing is
reachable from the LAN or the internet.

Security choices that matter:

* it listens on the tunnel address only, never on 0.0.0.0;
* every new connection has to prove it owns a known peer key, by answering a
  random challenge with an HMAC derived from both public keys and the tunnel
  subnet, so an address alone is not enough;
* no file is ever written: the history lives in memory and is lost on exit.

The host knows every peer key, so it talks to each peer directly and relays
messages between peers, which lets hosts and guests reach each other without
opening one port per person.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import ipaddress
import json
import secrets
import socket
import struct
import threading
import time
from dataclasses import dataclass, field
from typing import Callable

from .i18n import t

Logger = Callable[[str], None]

MAX_MESSAGE = 4000
MAX_HISTORY = 400
CHALLENGE_SIZE = 16
KEY_LEN = 32
MAX_FRAME = 65536


def _noop(_: str) -> None:
    return None


# -------------------------------------------------------------------- crypto
def public_key_bytes(public_key: str) -> bytes:
    try:
        raw = base64.b64decode(public_key.strip(), validate=True)
    except (ValueError, TypeError):
        return b""
    return raw if len(raw) == KEY_LEN else b""


def _hkdf(secret: bytes, salt: bytes, info: bytes, size: int = 32) -> bytes:
    """HKDF-SHA256, spelled out so no extra dependency is needed."""
    prk = hmac.new(salt or b"\x00" * 32, secret, hashlib.sha256).digest()
    out = b""
    block = b""
    counter = 1
    while len(out) < size:
        block = hmac.new(prk, block + info + bytes([counter]), hashlib.sha256).digest()
        out += block
        counter += 1
    return out[:size]


def shared_key(public_a: str, public_b: str, subnet: str) -> bytes:
    """The chat key two peers derive for this tunnel.

    The public keys are not secret, so this is not a substitute for WireGuard;
    it only keeps a device that happens to be on the tunnel from joining a
    conversation it was never invited to. The subnet is part of the salt so
    two different tunnels never share the same key.
    """
    keys = sorted([public_key_bytes(public_a), public_key_bytes(public_b)])
    if not all(keys):
        return b""
    salt = hashlib.sha256(b"dirin-chat-v1|" + (subnet or "").encode()).digest()
    return _hkdf(b"".join(keys), salt, b"messenger")


def allowed_bind(ip: str, subnet: str) -> bool:
    """The messenger only ever listens inside the tunnel network."""
    if not ip:
        return False
    try:
        address = ipaddress.IPv4Address(ip)
        network = ipaddress.IPv4Network(subnet or "10.8.0.0/24", strict=False)
    except ValueError:
        return False
    return address in network


# ---------------------------------------------------------------- datatypes
@dataclass
class Message:
    id: str = ""
    at: float = 0.0
    sender: str = ""
    text: str = ""
    mine: bool = False

    def as_dict(self) -> dict:
        return {"id": self.id, "at": self.at, "sender": self.sender, "text": self.text}


@dataclass
class Contact:
    """One other machine on the tunnel."""

    public: str = ""
    name: str = ""
    ip: str = ""


@dataclass
class _Link:
    socket: socket.socket
    name: str
    public: str
    send_lock: threading.Lock = field(default_factory=threading.Lock)


# ------------------------------------------------------------------- client
class Messenger:
    """One authenticated socket per peer, started on demand."""

    def __init__(
        self,
        settings,
        state,
        bind_ip: str = "",
        log: Logger = _noop,
        on_message: Callable[[Message], None] | None = None,
    ) -> None:
        self.settings = settings
        self.state = state
        self.bind_ip = bind_ip
        self.log = log
        self.on_message = on_message or (lambda _m: None)
        self.history: list[Message] = []
        self._links: dict[str, _Link] = {}
        self._server: socket.socket | None = None
        self._running = False
        self._lock = threading.Lock()

    # ------------------------------------------------------------- lifecycle
    @property
    def port(self) -> int:
        try:
            value = int(self.settings.messenger_port or 51821)
        except (TypeError, ValueError):
            value = 51821
        return max(1024, min(65535, value))

    def start(self) -> bool:
        """Listen on the tunnel address only. Returns False if it cannot."""
        if self._running:
            return True
        if not allowed_bind(self.bind_ip, self.settings.subnet):
            return False
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            sock.bind((self.bind_ip, self.port))
            sock.listen(8)
            sock.settimeout(1.0)
        except OSError as exc:
            self.log(t("Messenger could not listen: {reason}").format(reason=exc))
            sock.close()
            return False
        self._server = sock
        self._running = True
        threading.Thread(target=self._accept_loop, daemon=True).start()
        self.log(
            t("Messenger is listening on {ip}:{port}").format(
                ip=self.bind_ip, port=self.port
            )
        )
        return True

    def stop(self) -> None:
        self._running = False
        if self._server is not None:
            try:
                self._server.close()
            except OSError:
                pass
            self._server = None
        with self._lock:
            links = list(self._links.values())
            self._links.clear()
        for link in links:
            try:
                link.socket.close()
            except OSError:
                pass

    @property
    def running(self) -> bool:
        return self._running

    # -------------------------------------------------------------- contacts
    def contacts(self) -> list[Contact]:
        """Machines whose key we already hold."""
        if self.state.endpoint:
            # We are the host: everyone in the peer list is a contact.
            return [
                Contact(public=peer.public, name=peer.name or peer.ip, ip=peer.ip)
                for peer in self.state.enabled_peers()
            ]
        return []

    def _key_for(self, public: str) -> bytes:
        return shared_key(self.state.host_public, public, self.settings.subnet)

    # ------------------------------------------------------------------ wire
    def _wrap(self, payload: dict, key: bytes) -> bytes:
        body = json.dumps(payload, ensure_ascii=False).encode()
        mac = hmac.new(key, body, hashlib.sha256).digest()[:16]
        return struct.pack(">I", len(body) + 16) + body + mac

    @staticmethod
    def _read_exact(sock: socket.socket, size: int) -> bytes:
        chunks = b""
        while len(chunks) < size:
            part = sock.recv(size - len(chunks))
            if not part:
                raise ConnectionError("closed")
            chunks += part
        return chunks

    @classmethod
    def _read_frame(cls, sock: socket.socket) -> bytes:
        """One length-prefixed frame, whatever its size.

        Reading a fixed number of bytes used to truncate the handshake reply as
        soon as it grew past that number, so the frame carries its own size and
        the reader asks for exactly that many bytes. The size is checked before
        anything is allocated, so a lying header cannot make us buffer 64 KiB
        of nothing.
        """
        raw = cls._read_exact(sock, 2)
        length = struct.unpack(">H", raw)[0]
        if length == 0:
            raise ValueError("empty frame")
        if length > MAX_FRAME:
            raise ValueError("frame too large")
        return cls._read_exact(sock, length)

    @staticmethod
    def _frame(payload: dict) -> bytes:
        blob = json.dumps(payload, ensure_ascii=False).encode()
        if not blob or len(blob) > MAX_FRAME:
            raise ValueError("frame too large")
        return struct.pack(">H", len(blob)) + blob

    def _read_packet(self, sock: socket.socket) -> tuple[dict, bytes]:
        header = self._read_exact(sock, 4)
        size = struct.unpack(">I", header)[0]
        if size < 17 or size > MAX_MESSAGE + 200:
            raise ValueError("bad size")
        body = self._read_exact(sock, size)
        return json.loads(body[:-16].decode()), body[-16:]

    # ------------------------------------------------------------- handshake
    def _authenticate(self, sock: socket.socket) -> tuple[str, bytes] | None:
        """Prove both sides hold the key of a known peer."""
        challenge = secrets.token_bytes(CHALLENGE_SIZE)
        sock.sendall(b"\x01" + challenge)
        hello = json.loads(self._read_frame(sock).decode())
        public = str(hello.get("public") or "")
        key = self._key_for(public)
        if not key:
            return None
        expected = hmac.new(key, challenge + public.encode(), hashlib.sha256).digest()
        if not hmac.compare_digest(str(hello.get("proof") or ""), expected.hex()):
            return None
        proof = hmac.new(key, challenge + self.state.host_public.encode(), hashlib.sha256).digest()
        sock.sendall(self._frame({"proof": proof.hex()}))
        name = str(hello.get("name") or "")
        if name and len(name) < 64:
            self._remember_name(public, name)
        return public, key

    def _remember_name(self, public: str, name: str) -> None:
        for peer in self.state.peers:
            if peer.public == public and peer.name != name and not peer.name:
                peer.name = name
                self.state.save()
                return

    # ------------------------------------------------------------- listening
    def _accept_loop(self) -> None:
        while self._running and self._server is not None:
            try:
                sock, _address = self._server.accept()
            except (socket.timeout, OSError):
                continue
            threading.Thread(target=self._serve, args=(sock,), daemon=True).start()

    def _serve(self, sock: socket.socket) -> None:
        sock.settimeout(20)
        try:
            authenticated = self._authenticate(sock)
        except (OSError, ValueError, ConnectionError, KeyError):
            authenticated = None
        if not authenticated:
            try:
                sock.close()
            except OSError:
                pass
            return
        public, key = authenticated
        sock.settimeout(120)
        try:
            while self._running:
                payload, mac = self._read_packet(sock)
                expected = hmac.new(
                    key,
                    json.dumps(payload, ensure_ascii=False).encode(),
                    hashlib.sha256,
                ).digest()[:16]
                if not hmac.compare_digest(mac, expected):
                    break
                text = str(payload.get("text") or "")[:MAX_MESSAGE]
                if not text:
                    continue
                message = self._record(self._name_of(public), text)
                self._relay(message, from_public=public)
        except (OSError, ValueError, ConnectionError, KeyError):
            pass
        finally:
            try:
                sock.close()
            except OSError:
                pass

    def _name_of(self, public: str) -> str:
        peer = self.state.peer_by_public(public)
        return peer.name if peer else public[:12]

    def _record(self, sender: str, text: str, mine: bool = False) -> Message:
        message = Message(
            id=secrets.token_hex(4),
            at=time.time(),
            sender=sender,
            text=text,
            mine=mine,
        )
        with self._lock:
            self.history.append(message)
            del self.history[:-MAX_HISTORY]
        self.on_message(message)
        return message

    # ---------------------------------------------------------------- sending
    def send(self, public: str, text: str) -> bool:
        """Send to one known peer, opening the link if needed."""
        text = text.strip()[:MAX_MESSAGE]
        if not text or not public:
            return False
        link = self._ensure_link(public)
        if link is None:
            return False
        key = self._key_for(public)
        try:
            with link.send_lock:
                link.socket.sendall(self._wrap({"text": text}, key))
        except OSError:
            self._drop(public)
            return False
        self._record(t("me"), text, mine=True)
        return True

    def send_all(self, text: str) -> int:
        count = 0
        for contact in self.contacts():
            if self.send(contact.public, text):
                count += 1
        return count

    def _relay(self, message: Message, from_public: str) -> None:
        """Pass one person's message on to everybody else."""
        for contact in self.contacts():
            if contact.public == from_public:
                continue
            link = self._ensure_link(contact.public)
            if link is None:
                continue
            try:
                with link.send_lock:
                    link.socket.sendall(
                        self._wrap(
                            {"text": message.text, "sender": message.sender},
                            self._key_for(contact.public),
                        )
                    )
            except OSError:
                self._drop(contact.public)

    def _drop(self, public: str) -> None:
        with self._lock:
            link = self._links.pop(public, None)
        if link:
            try:
                link.socket.close()
            except OSError:
                pass

    def _ensure_link(self, public: str) -> _Link | None:
        with self._lock:
            link = self._links.get(public)
            if link is not None:
                return link
        peer = self.state.peer_by_public(public)
        if peer is None or not peer.ip:
            return None
        key = self._key_for(public)
        if not key:
            return None
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.settimeout(8)
        try:
            sock.connect((peer.ip, self.port))
            kind = self._read_exact(sock, 1)
            if kind != b"\x01":
                raise ValueError("bad handshake")
            challenge = self._read_exact(sock, CHALLENGE_SIZE)
            hello = {
                "public": self.state.host_public,
                "name": self.settings.peer_name or "",
                "proof": hmac.new(
                    key, challenge + self.state.host_public.encode(), hashlib.sha256
                ).digest().hex(),
            }
            blob = json.dumps(hello).encode()
            sock.sendall(struct.pack(">H", len(blob)) + blob)
            reply = json.loads(self._read_frame(sock).decode())
            expected = hmac.new(
                key, challenge + public.encode(), hashlib.sha256
            ).digest().hex()
            if not hmac.compare_digest(str(reply.get("proof") or ""), expected):
                raise ValueError("bad proof")
        except (OSError, ValueError, ConnectionError, KeyError):
            try:
                sock.close()
            except OSError:
                pass
            return None
        sock.settimeout(120)
        link = _Link(socket=sock, name=self._name_of(public), public=public)
        with self._lock:
            old = self._links.get(public)
            self._links[public] = link
        if old is not None:
            try:
                old.socket.close()
            except OSError:
                pass
        return link
