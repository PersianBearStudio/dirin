"""Regression tests for two review findings.

Neither test touches GTK, the network or the system: they only read source
and call pure functions.
"""

from __future__ import annotations

import ast
import hashlib
import hmac
import ipaddress
import struct
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from dirin import guest, keys, sharecode  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent


def test_d1_code_from_the_previous_version_is_refused() -> None:
    """Only the current signature (body plus peer-count byte) is accepted.

    A code built the old way signs the body alone. That is no longer a valid
    D1 code, so it must be refused for every peer count instead of silently
    reaching the tunnel.
    """
    _private, public = keys.gen_keypair()
    body = ipaddress.IPv4Address("188.211.49.34").packed + struct.pack(">H", 51820)
    old_mac = hmac.new(sharecode._mac_key(public), body, hashlib.sha256).digest()[:4]
    text = sharecode._b32_encode(body + old_mac)
    old_code = "D1-" + "-".join(text[i : i + 4] for i in range(0, len(text), 4))

    for count in (0, 1, 3):
        with pytest.raises(sharecode.ShareCodeError):
            sharecode.decode(old_code, public, count)


def test_a_wrong_d1_code_is_still_refused() -> None:
    """Accepting old codes must not accept a code for another tunnel."""
    _private, public = keys.gen_keypair()
    other = keys.gen_keypair()[1]
    body = ipaddress.IPv4Address("188.211.49.34").packed + struct.pack(">H", 51820)
    mac = hmac.new(sharecode._mac_key(public), body, hashlib.sha256).digest()[:4]
    text = sharecode._b32_encode(body + mac)
    code = "D1-" + "-".join(text[i : i + 4] for i in range(0, len(text), 4))
    with pytest.raises(sharecode.ShareCodeError):
        sharecode.decode(code, other, 1)


def test_every_guest_attribute_used_by_the_window_exists() -> None:
    """Catch a typo such as `guest.read_profile_from_code` without GTK.

    The window is not imported here (it needs gir/GTK); the source is parsed
    instead, so this runs in the same bare environment as the rest of tests.
    """
    tree = ast.parse((ROOT / "dirin" / "ui.py").read_text(encoding="utf-8"))
    missing = sorted(
        {
            node.attr
            for node in ast.walk(tree)
            if isinstance(node, ast.Attribute)
            and isinstance(node.value, ast.Name)
            and node.value.id == "guest"
            and not hasattr(guest, node.attr)
        }
    )
    assert missing == [], f"ui.py uses guest.{missing} which guest.py does not define"
