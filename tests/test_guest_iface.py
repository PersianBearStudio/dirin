"""The non-root guard in `inspect_config()`: a bad interface name is refused
before the text ever reaches the root helper.

Companion to `test_iface_validation.py`, which covers the helper's own check.
Nothing here needs root, runs wg-quick, or writes outside tmp_path.
"""

from __future__ import annotations

import pytest

from dirin import guest


def _conf(iface: str | None) -> str:
    header = f"# dirin-iface: {iface}\n" if iface is not None else ""
    return (
        header
        + "[Interface]\n"
        "PrivateKey = fake\n"
        "Address = 10.8.0.2/32\n"
        "[Peer]\n"
        "PublicKey = fake\n"
        "Endpoint = 203.0.113.9:51820\n"
    )


def _is_allowed(reason: str) -> bool:
    return "interface" not in reason.lower() and "اینترفیس" not in reason


@pytest.mark.parametrize("iface", ["dirin0", "wg0", "a" * 15])
def test_valid_name_is_accepted(iface: str) -> None:
    info = guest.inspect_config(_conf(iface))
    assert info.ok, info.reason
    assert info.endpoint == "203.0.113.9"


def test_missing_header_is_accepted() -> None:
    info = guest.inspect_config(_conf(None))
    assert info.ok, info.reason


def test_no_header_at_all_is_accepted() -> None:
    info = guest.inspect_config("[Interface]\nPrivateKey = fake\nAddress = 10.8.0.2/32\n"
                                "[Peer]\nPublicKey = fake\nEndpoint = 203.0.113.9:51820\n")
    assert info.ok, info.reason


@pytest.mark.parametrize(
    "iface",
    ["../../../../etc/cron.d/payload", "../../tmp/evil", "--help", "dirin/0", "a" * 16, ""],
)
def test_bad_name_is_rejected(iface: str) -> None:
    info = guest.inspect_config(_conf(iface))
    assert not info.ok
    assert info.reason


def test_other_name_is_rewritten_to_the_managed_one() -> None:
    """A config made elsewhere still lands on the interface Dirin owns."""
    out = guest.normalised_config(_conf("wg0"))
    assert f"# dirin-iface: {guest.GUEST_IFACE}\n" in out
    assert "dirin-iface: wg0" not in out


def test_config_without_the_header_comes_back_untouched() -> None:
    original = _conf(None)
    assert guest.normalised_config(original) == original


def test_managed_name_is_left_alone() -> None:
    original = _conf(guest.GUEST_IFACE)
    assert guest.normalised_config(original) == original


def test_every_header_is_rewritten_and_the_body_is_kept() -> None:
    """Keys and the endpoint are never touched; all interface lines agree."""
    text = (
        "# dirin-iface: wg0\n"
        + _conf("wg7")
    )
    out = guest.normalised_config(text)
    assert out.count(f"# dirin-iface: {guest.GUEST_IFACE}") == 2
    assert "wg0" not in out and "wg7" not in out
    body = text.split("[Interface]", 1)[1]
    assert out.endswith(body)
