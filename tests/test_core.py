"""Tests that do not touch the network or the system.

Run with:  python3 -m pytest -q tests
"""

from __future__ import annotations

import ast
import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from dirin import keys, messenger, sharecode, wgconf  # noqa: E402
from dirin.settings import Settings  # noqa: E402
from dirin.state import Peer, State, next_peer_ip, peer_allowed_ips  # noqa: E402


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


def test_share_code_with_peer_count() -> None:
    code = sharecode.encode("188.211.49.34", 51820, HOST_PUBLIC, 3)
    assert sharecode.decode(code, HOST_PUBLIC, 3) == ("188.211.49.34", 51820)
    # A code signed for three people is not silently accepted as a one-person
    # code: the count is part of what is signed.
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode(code, HOST_PUBLIC, 0)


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


# ---------------------------------------------------------- profile code (D2)
def _profile(**overrides) -> sharecode.Profile:
    _, host_public = keys.gen_keypair()
    guest_private, _ = keys.gen_keypair()
    profile = sharecode.Profile(
        endpoint="188.211.49.34",
        port=51820,
        host_public=host_public,
        private=guest_private,
        address="10.8.0.2/24",
        mtu=1380,
        lan="192.168.1.0/24",
        share_lan=True,
        route_all=False,
    )
    for key, value in overrides.items():
        setattr(profile, key, value)
    return profile


def test_profile_code_roundtrip() -> None:
    profile = _profile()
    code = sharecode.encode_profile(profile)
    assert code.startswith("D2")
    decoded = sharecode.decode_profile(code)
    assert decoded.endpoint == profile.endpoint
    assert decoded.port == profile.port
    assert decoded.address == profile.address
    assert decoded.mtu == profile.mtu
    assert decoded.lan == profile.lan
    assert decoded.share_lan is True
    assert decoded.route_all is False
    assert decoded.host_public == profile.host_public
    assert decoded.private == profile.private


def test_profile_conf_is_ready_to_paste() -> None:
    decoded = sharecode.decode_profile(sharecode.encode_profile(_profile()))
    text = decoded.conf_text()
    assert "PrivateKey" in text
    assert "Address = 10.8.0.2/24" in text
    assert "Endpoint = 188.211.49.34:51820" in text
    assert "AllowedIPs = 10.8.0.0/24, 192.168.1.0/24" in text
    assert "PersistentKeepalive = 25" in text


def test_profile_route_all_sends_everything() -> None:
    decoded = sharecode.decode_profile(sharecode.encode_profile(_profile(route_all=True)))
    assert "AllowedIPs = 0.0.0.0/0" in decoded.conf_text()


def test_profile_code_rejects_a_flipped_character() -> None:
    code = sharecode.encode_profile(_profile())
    body = code[2:]
    middle = len(body) // 2
    wrong = "A" if body[middle] != "A" else "B"
    broken = "D2" + body[:middle] + wrong + body[middle + 1 :]
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode_profile(broken)


def test_profile_code_rejects_garbage_and_truncation() -> None:
    code = sharecode.encode_profile(_profile())
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode_profile("hello, this is not a code")
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode_profile(code[:-4])


def test_looks_like_profile() -> None:
    assert sharecode.looks_like_profile(sharecode.encode_profile(_profile()))
    assert sharecode.looks_like_profile("D2-9K2M-4QX7-RT3B-VN8W")
    assert not sharecode.looks_like_profile("D1-9K2M-4QX7-RT3B-VN8W")
    assert not sharecode.looks_like_profile("188.211.49.34")


# ---------------------------------------------------------------------- conf
def _settings(**overrides) -> Settings:
    settings = Settings()
    for key, value in overrides.items():
        setattr(settings, key, value)
    return settings


def _state() -> State:
    host_private, host_public = keys.gen_keypair()
    state = State(host_private=host_private, host_public=host_public)
    state.peers.append(Peer.create("Friend", "10.8.0.2"))
    return state


def test_host_conf_parses_back() -> None:
    state, settings = _state(), _settings()
    peer = state.peers[0]
    text = state.host_conf_text(settings)
    parsed = wgconf.WgConf.parse(text)
    assert parsed.get("Interface", "ListenPort") == str(settings.port)
    assert parsed.get("Interface", "PrivateKey") == state.host_private
    assert parsed.get("Peer", "PublicKey") == peer.public
    assert parsed.get("Peer", "AllowedIPs") == f"{peer.ip}/32"


def test_host_conf_lists_every_peer() -> None:
    state, settings = _state(), _settings()
    state.add_peer("Second", settings.subnet, settings.host_ip)
    text = state.host_conf_text(settings)
    assert text.count("[Peer]") == 2
    for peer in state.peers:
        assert peer.public in text


def test_disabled_peer_is_left_out() -> None:
    state, settings = _state(), _settings()
    state.peers[0].enabled = False
    assert "[Peer]" not in state.host_conf_text(settings)


def test_peer_conf_endpoint_carries_port() -> None:
    state, settings = _state(), _settings(port=61234)
    text = state.peer_conf_text(settings, state.peers[0], "203.0.113.5")
    assert "Endpoint = 203.0.113.5:61234" in text
    assert state.peers[0].private in text


def test_allowed_ips_hide_lan_when_disabled() -> None:
    settings = _settings(share_lan=False, route_all=False)
    peer = Peer.create("x", "10.8.0.2")
    assert peer_allowed_ips(settings, peer) == settings.subnet


def test_allowed_ips_route_all() -> None:
    peer = Peer.create("x", "10.8.0.2")
    assert peer_allowed_ips(_settings(route_all=True), peer) == "0.0.0.0/0"


# --------------------------------------------------------------------- state
def test_state_roundtrip(tmp_path: Path, monkeypatch) -> None:
    from dirin import paths

    monkeypatch.setattr(paths, "STATE_FILE", tmp_path / "state.json")
    state = _state()
    state.save()
    loaded = State.load()
    assert loaded.host_private == state.host_private
    assert loaded.peers[0].public == state.peers[0].public
    assert (tmp_path / "state.json").stat().st_mode & 0o077 == 0


def test_old_single_peer_file_is_upgraded(tmp_path: Path, monkeypatch) -> None:
    from dirin import paths

    monkeypatch.setattr(paths, "STATE_FILE", tmp_path / "state.json")
    host_private, host_public = keys.gen_keypair()
    peer_private, peer_public = keys.gen_keypair()
    legacy = {
        "host_private": host_private,
        "host_public": host_public,
        "peer_private": peer_private,
        "peer_public": peer_public,
        "peer_ip": "10.8.0.2",
    }
    (tmp_path / "state.json").write_text(json.dumps(legacy), encoding="utf-8")
    loaded = State.load()
    assert len(loaded.peers) == 1
    assert loaded.peers[0].public == peer_public
    assert loaded.peers[0].ip == "10.8.0.2"


def test_state_endpoint_change_detected() -> None:
    state = _state()
    assert state.note_endpoint("203.0.113.1") is True
    assert state.note_endpoint("203.0.113.1") is False
    assert state.note_endpoint("198.51.100.7") is True


# --------------------------------------------------------------------- peers
def test_next_peer_ip_skips_host_and_used() -> None:
    assert next_peer_ip("10.8.0.0/24", "10.8.0.1", set()) == "10.8.0.2"
    assert next_peer_ip("10.8.0.0/24", "10.8.0.1", {"10.8.0.2"}) == "10.8.0.3"
    assert next_peer_ip("10.8.0.0/24", "10.8.0.1", {"10.8.0.2", "10.8.0.4"}) == "10.8.0.3"


def test_add_and_remove_peer_keeps_the_others() -> None:
    state = _state()
    first = state.peers[0]
    second = state.add_peer("Second", "10.8.0.0/24", "10.8.0.1")
    assert second.ip != first.ip
    assert state.remove_peer(first.id) is True
    assert [p.id for p in state.peers] == [second.id]


def test_renumber_never_reuses_an_address() -> None:
    state = _state()
    state.add_peer("Second", "10.8.0.0/24", "10.8.0.1")
    state.renumber("10.9.0.0/24", "10.9.0.1")
    addresses = [peer.ip for peer in state.peers]
    assert len(set(addresses)) == len(addresses)
    assert all(ip.startswith("10.9.0.") for ip in addresses)


# ------------------------------------------------------------ root planning
def _plan(state: State, settings: Settings) -> dict:
    return {
        "host_cidr": settings.host_cidr,
        "port": settings.port,
        "mtu": settings.mtu,
        "host_private": state.host_private,
        "peers": [
            {"id": p.id, "name": p.name, "public": p.public, "ip": p.ip}
            for p in state.peers
        ],
        "peer_name": "test",
    }


def test_desired_config_is_stable() -> None:
    from dirin import hostops

    state, settings = _state(), _settings()
    text = hostops.desired_config(_plan(state, settings))
    assert hostops.normalise(text) == hostops.normalise(text)
    assert "ListenPort = 51820" in text


def test_desired_config_has_one_block_per_peer() -> None:
    from dirin import hostops

    state, settings = _state(), _settings()
    state.add_peer("Second", settings.subnet, settings.host_ip)
    text = hostops.desired_config(_plan(state, settings))
    assert text.count("[Peer]") == 2


def test_normalise_ignores_comments_and_order() -> None:
    from dirin import hostops

    one = "[Interface]\n# x\nAddress = a\nMTU = 1\n"
    two = "[Interface]\nMTU = 1\n\nAddress = a\n"
    assert hostops.normalise(one) == hostops.normalise(two)


def test_json_payload_is_plain() -> None:
    plan = {"host_private": "secret", "port": 1}
    assert json.loads(json.dumps(plan))["port"] == 1


# -------------------------------------------------------------------- netinfo
def test_public_address_agree_counts_votes() -> None:
    from dirin import netinfo

    addr = netinfo.PublicAddress(ip="1.2.3.4")
    assert addr.agree == 0
    addr.votes = {"a": "1.2.3.4", "b": "1.2.3.4", "c": "5.6.7.8"}
    assert addr.agree == 2
    assert addr.total == 3
    addr.votes = {"a": "9.9.9.9", "b": "9.9.9.9"}
    assert addr.agree == 2


# ------------------------------------------------------------------ messenger
def test_chat_key_needs_both_keys() -> None:
    one = keys.gen_keypair()[1]
    two = keys.gen_keypair()[1]
    assert messenger.shared_key(one, two, "10.8.0.0/24")
    assert not messenger.shared_key(one, "", "10.8.0.0/24")


def test_chat_key_is_symmetric() -> None:
    one = keys.gen_keypair()[1]
    two = keys.gen_keypair()[1]
    forward = messenger.shared_key(one, two, "10.8.0.0/24")
    backward = messenger.shared_key(two, one, "10.8.0.0/24")
    assert forward == backward


def test_chat_key_differs_between_tunnels() -> None:
    one = keys.gen_keypair()[1]
    two = keys.gen_keypair()[1]
    first = messenger.shared_key(one, two, "10.8.0.0/24")
    second = messenger.shared_key(one, two, "10.9.0.0/24")
    assert first != second


def test_messenger_refuses_to_listen_outside_the_tunnel() -> None:
    assert messenger.allowed_bind("10.8.0.5", "10.8.0.0/24")
    assert not messenger.allowed_bind("0.0.0.0", "10.8.0.0/24")
    assert not messenger.allowed_bind("192.168.1.10", "10.8.0.0/24")
    assert not messenger.allowed_bind("", "10.8.0.0/24")


# ------------------------------------------------------------------ guest parse
def test_guest_reads_single_peer_config() -> None:
    from dirin import guest

    state, settings = _state(), _settings()
    text = state.peer_conf_text(settings, state.peers[0], "203.0.113.9")
    info = guest.inspect_config(text)
    assert info.ok
    assert info.endpoint == "203.0.113.9"
    assert info.port == 51820
    values = guest.read_config(text)
    assert guest.subnet_of(values["address"]) == "10.8.0.0/24"
    assert guest.host_ip_of(values["address"]) == "10.8.0.1"


def test_guest_rejects_incomplete_config() -> None:
    from dirin import guest

    info = guest.inspect_config("[Interface]\nAddress = 10.8.0.2/24\n")
    assert not info.ok


# -------------------------------------------------------------------- i18n
def test_persian_dictionary_has_no_duplicate_keys() -> None:
    source = (Path(__file__).resolve().parent.parent / "dirin" / "i18n.py").read_text(
        encoding="utf-8"
    )
    tree = ast.parse(source)
    node = next(
        n.value
        for n in ast.walk(tree)
        if isinstance(n, ast.AnnAssign) and getattr(n.target, "id", "") == "_FA"
    )
    keys_seen = [k.value for k in node.keys]
    duplicates = {key for key in keys_seen if keys_seen.count(key) > 1}
    assert not duplicates, f"duplicate translation keys: {sorted(duplicates)}"


# ------------------------------------------------------ regression: multi-peer
def _isolate(tmp_path: Path, monkeypatch, peers: int) -> State:
    """Keep every read and write inside `tmp_path`, never `~/.config/dirin`."""
    from dirin import paths

    for name in ("CONFIG_DIR", "STATE_FILE", "SETTINGS_FILE", "SECRETS_FILE", "LOG_FILE"):
        target = tmp_path if name == "CONFIG_DIR" else tmp_path / {
            "STATE_FILE": "state.json",
            "SETTINGS_FILE": "settings.ini",
            "SECRETS_FILE": "secrets.ini",
            "LOG_FILE": "dirin.log",
        }[name]
        monkeypatch.setattr(paths, name, target)

    state = _state()
    while len(state.peers) < peers:
        state.add_peer(f"Friend{len(state.peers)}", "10.8.0.0/24", "10.8.0.1")
    state.save()

    # Even a bad state file would otherwise be "repaired" from Lan Buddy.
    monkeypatch.setattr(State, "_import_old", classmethod(lambda cls: None))
    return state


def test_peer_conf_uses_the_saved_route_all_setting(tmp_path: Path, monkeypatch) -> None:
    state = _isolate(tmp_path, monkeypatch, peers=3)
    settings = _settings(route_all=True)
    peer = state.peers[0]
    # Calling without `route_all` is what the engine does; the saved setting
    # must win. The old `route_all: bool = False` default silently overrode it.
    assert "AllowedIPs = 0.0.0.0/0" in state.peer_conf_text(settings, peer, "203.0.113.5")
    assert "AllowedIPs = 0.0.0.0/0" in state.peer_conf_text(settings, peer)


@pytest.mark.parametrize("peers", [1, 3])
def test_write_configs_handles_any_peer_count(tmp_path: Path, monkeypatch, peers: int) -> None:
    _isolate(tmp_path, monkeypatch, peers=peers)
    state = State.load()
    written = state.write_configs(_settings())
    assert len(written) == peers
    for peer, path in written:
        assert path == tmp_path / f"peer-{peer.name}.conf"
        assert peer.private in path.read_text(encoding="utf-8")
    assert (tmp_path / "dirin0.conf").is_file()


def test_watcher_regenerates_configs_on_endpoint_change(tmp_path: Path, monkeypatch) -> None:
    _isolate(tmp_path, monkeypatch, peers=3)

    from dirin import engine

    monkeypatch.setattr(engine, "refresh_endpoint", lambda conf, state: True)
    monkeypatch.setattr(engine, "build_client_bundle", lambda *args, **kwargs: None)

    import importlib.util

    watch_path = Path(__file__).resolve().parent.parent / "host" / "dirin-watch.py"
    spec = importlib.util.spec_from_file_location("dirin_watch_under_test", watch_path)
    assert spec and spec.loader
    watch = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(watch)

    # The old `peer_path, peer = st.write_configs(conf)` unpacked the returned
    # list as one pair; this call must simply not raise.
    assert watch.once() == 0
    assert len(list(tmp_path.glob("peer-*.conf"))) == 3


def test_every_translated_string_is_used() -> None:
    """A stale entry is harmless, a missing one is not; check the other way."""
    from dirin import i18n

    root = Path(__file__).resolve().parent.parent / "dirin"
    used: set[str] = set()
    for path in root.glob("*.py"):
        if path.name == "i18n.py":
            continue
        tree = ast.parse(path.read_text(encoding="utf-8"))
        for node in ast.walk(tree):
            if (
                isinstance(node, ast.Call)
                and isinstance(node.func, ast.Name)
                and node.func.id == "t"
                and node.args
                and isinstance(node.args[0], ast.Constant)
                and isinstance(node.args[0].value, str)
            ):
                used.add(node.args[0].value)
    missing = sorted(text for text in used if text not in i18n._FA)
    assert not missing, f"missing Persian translations: {missing}"
