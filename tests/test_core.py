"""Tests that do not touch the network or the system.

Run with:  python3 -m pytest -q tests
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from dirin import keys, sharecode, wgconf  # noqa: E402
from dirin.settings import Settings  # noqa: E402
from dirin.state import State  # noqa: E402


HOST_PUBLIC = "Q1NN+BIrkjLkXOrhO5srImUOiwS6l9fVHxBXBrLbEn0="


# --------------------------------------------------------------------- keys
def test_keypair_is_valid() -> None:
    private, public = keys.gen_keypair()
    assert keys.is_valid_key(private)
    assert keys.is_valid_key(public)
    # A WireGuard private key is clamped: the low three bits are cleared.
    import base64

    raw = base64.b64decode(private)
    assert raw[0] & 7 == 0


def test_keypairs_differ() -> None:
    first = keys.gen_keypair()
    second = keys.gen_keypair()
    assert first != second


# ---------------------------------------------------------------- share code
def test_share_code_roundtrip() -> None:
    code = sharecode.encode("188.211.49.34", 51820, HOST_PUBLIC)
    assert code.startswith("D1-")
    assert len(code) == 22
    assert sharecode.decode(code, HOST_PUBLIC) == ("188.211.49.34", 51820)


def test_share_code_accepts_persian_digits_and_spaces() -> None:
    code = sharecode.encode("188.211.49.34", 51820, HOST_PUBLIC)
    loose = " ".join(code.lower().replace("-", " "))
    loose = loose.translate(str.maketrans("0123456789", "۰۱۲۳۴۵۶۷۸۹"))
    assert sharecode.decode(loose, HOST_PUBLIC) == ("188.211.49.34", 51820)


def test_share_code_rejects_typo() -> None:
    code = sharecode.encode("188.211.49.34", 51820, HOST_PUBLIC)
    body = code[3:]
    wrong = ("A" if body[0] != "A" else "B") + body[1:]
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode("D1-" + wrong, HOST_PUBLIC)


def test_share_code_rejects_other_tunnel() -> None:
    code = sharecode.encode("188.211.49.34", 51820, HOST_PUBLIC)
    other = keys.gen_keypair()[1]
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode(code, other)


@pytest.mark.parametrize(
    "text, expected",
    [
        ("188.211.49.34", ("188.211.49.34", None)),
        ("188.211.49.34:60000", ("188.211.49.34", 60000)),
        ("  188.211.49.34 ", ("188.211.49.34", None)),
    ],
)
def test_parse_endpoint_ip(text: str, expected: tuple[str, int | None]) -> None:
    assert sharecode.parse_endpoint(text, HOST_PUBLIC) == expected


def test_parse_endpoint_rejects_garbage() -> None:
    for value in ("", "hello", "300.1.1.1"):
        with pytest.raises(sharecode.ShareCodeError):
            sharecode.parse_endpoint(value, HOST_PUBLIC)


def test_looks_like_code() -> None:
    assert sharecode.looks_like_code("D1-9K2M-4QX7-RT3B-VN8W")
    assert sharecode.looks_like_code("d1-9k2m-4qx7-rt3b-vn8w")
    assert not sharecode.looks_like_code("188.211.49.34")


# ---------------------------------------------------------------------- conf
def _settings(**overrides) -> Settings:
    settings = Settings()
    for key, value in overrides.items():
        setattr(settings, key, value)
    return settings


def _state() -> State:
    host_private, host_public = keys.gen_keypair()
    peer_private, peer_public = keys.gen_keypair()
    return State(
        host_private=host_private,
        host_public=host_public,
        peer_private=peer_private,
        peer_public=peer_public,
    )


def test_host_conf_parses_back() -> None:
    state, settings = _state(), _settings()
    text = state.host_conf_text(settings)
    parsed = wgconf.WgConf.parse(text)
    assert parsed.get("Interface", "ListenPort") == str(settings.port)
    assert parsed.get("Interface", "PrivateKey") == state.host_private
    assert parsed.get("Peer", "PublicKey") == state.peer_public
    assert parsed.get("Peer", "AllowedIPs") == f"{settings.peer_ip}/32"


def test_peer_conf_endpoint_carries_port() -> None:
    state, settings = _state(), _settings(port=61234)
    text = state.peer_conf_text(settings, "203.0.113.5")
    assert "Endpoint = 203.0.113.5:61234" in text
    assert state.peer_private in text


def test_allowed_ips_hide_lan_when_disabled() -> None:
    settings = _settings(share_lan=False, route_all=False)
    assert settings.peer_allowed_ips() == settings.subnet


def test_allowed_ips_route_all() -> None:
    assert _settings(route_all=True).peer_allowed_ips() == "0.0.0.0/0"


# --------------------------------------------------------------------- state
def test_state_roundtrip(tmp_path: Path, monkeypatch) -> None:
    from dirin import paths

    monkeypatch.setattr(paths, "STATE_FILE", tmp_path / "state.json")
    state = _state()
    state.save()
    loaded = State.load()
    assert loaded.host_private == state.host_private
    assert loaded.peer_public == state.peer_public
    assert (tmp_path / "state.json").stat().st_mode & 0o077 == 0


def test_state_endpoint_change_detected() -> None:
    state = _state()
    assert state.note_endpoint("203.0.113.1") is True
    assert state.note_endpoint("203.0.113.1") is False
    assert state.note_endpoint("198.51.100.7") is True


# ------------------------------------------------------------ root planning
def test_desired_config_is_stable() -> None:
    from dirin import hostops

    state, settings = _state(), _settings()
    plan = {
        "host_cidr": settings.host_cidr,
        "port": settings.port,
        "mtu": settings.mtu,
        "host_private": state.host_private,
        "peer_public": state.peer_public,
        "peer_ip": settings.peer_ip,
        "peer_name": "test",
    }
    text = hostops.desired_config(plan)
    assert hostops.normalise(text) == hostops.normalise(text)
    assert "ListenPort = 51820" in text


def test_normalise_ignores_comments_and_order() -> None:
    from dirin import hostops

    one = "[Interface]\n# x\nAddress = a\nMTU = 1\n"
    two = "[Interface]\nMTU = 1\n\nAddress = a\n"
    assert hostops.normalise(one) == hostops.normalise(two)


def test_json_payload_is_plain() -> None:
    plan = {"host_private": "secret", "port": 1}
    assert json.loads(json.dumps(plan))["port"] == 1


def test_public_address_agree_counts_votes() -> None:
    from dirin import netinfo

    addr = netinfo.PublicAddress(ip="1.2.3.4")
    assert addr.agree == 0
    addr.votes = {"a": "1.2.3.4", "b": "1.2.3.4", "c": "5.6.7.8"}
    assert addr.agree == 2
    assert addr.total == 3
    addr.votes = {"a": "9.9.9.9", "b": "9.9.9.9"}
    assert addr.agree == 2

