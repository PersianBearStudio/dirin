"""Check the checked-in D2 fixtures against the Python reference encoder.

The Windows client side is checked by tests/d2/d2-roundtrip.ps1; this keeps
the fixtures themselves honest so a stale sample cannot pass silently.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from dirin import sharecode  # noqa: E402

D2 = Path(__file__).resolve().parent
CASES = json.loads((D2 / "cases.json").read_text(encoding="utf-8"))["cases"]


def test_every_fixture_roundtrips_through_the_reference_decoder() -> None:
    assert len(CASES) == 6
    for case in CASES:
        profile = sharecode.decode_profile(case["code"])
        assert profile.endpoint == case["endpoint"]
        assert profile.port == case["port"]
        assert profile.address == case["address"]
        assert profile.mtu == case["mtu"]
        assert profile.host_public == case["host_public"]
        assert profile.private == case["private"]
        assert profile.lan == case["lan"]
        assert profile.share_lan == case["share_lan"]
        assert profile.route_all == case["route_all"]
        assert profile.allowed_ips() == case["allowed_ips"]
        assert profile.conf_text() == case["conf"]
        assert sharecode.encode_profile(profile) == case["code"]


def test_each_sample_file_holds_its_code() -> None:
    for case in CASES:
        text = (D2 / case["sample_file"]).read_text(encoding="utf-8")
        assert text == case["code"] + "\n"
