#!/usr/bin/env python3
"""Build the six D2 round-trip fixtures with the real project encoder.

Run from anywhere:

    python3 tests/d2/gen_cases.py

It imports `dirin/sharecode.py` (the reference implementation), builds six
codes, checks the Python round-trip, and writes next to this script:

    cases.json          the codes plus every expected value, incl. the full
                        expected wg-quick text (LF newlines)
    case1-*.txt ...     the raw code of each sample, one file per sample
    README.md           what each sample covers
"""
from __future__ import annotations

import base64
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1]
OUT = HERE

sys.path.insert(0, str(PROJECT))
from dirin import sharecode as sc  # noqa: E402


def key(seed: int) -> str:
    """Deterministic 32-byte WireGuard key, base64 as the app expects."""
    return base64.b64encode(bytes((seed * 7 + i) % 256 for i in range(32))).decode()


# name, what it covers, profile fields
CASES = [
    (
        "plain",
        "Baseline: /24 tunnel, default port, no LAN share, no full-tunnel.",
        dict(endpoint="188.211.49.34", port=51820, address="10.8.0.2/24",
             mtu=1380, lan="", share_lan=False, route_all=False),
    ),
    (
        "lan-stored-not-shared",
        "A LAN exists in the code but ShareLan is off: AllowedIPs must stay "
        "the tunnel network only, and Lan must still decode.",
        dict(endpoint="84.241.7.19", port=51821, address="10.9.0.5/24",
             mtu=1420, lan="172.16.5.0/24", share_lan=False, route_all=False),
    ),
    (
        "share-lan",
        "ShareLan on: AllowedIPs must list the tunnel network and the LAN.",
        dict(endpoint="31.56.190.4", port=51900, address="10.10.0.3/24",
             mtu=1280, lan="192.168.1.0/24", share_lan=True, route_all=False),
    ),
    (
        "route-all",
        "RouteAll on without a LAN: AllowedIPs must be exactly 0.0.0.0/0.",
        dict(endpoint="5.144.130.87", port=51820, address="10.11.0.9/24",
             mtu=1400, lan="", share_lan=False, route_all=True),
    ),
    (
        "share-lan-and-route-all",
        "Both flags on: AllowedIPs must collapse to 0.0.0.0/0, while both "
        "flags still decode as true.",
        dict(endpoint="217.66.12.5", port=65535, address="10.12.0.2/24",
             mtu=1500, lan="172.16.5.0/24", share_lan=True, route_all=True),
    ),
    (
        "small-prefix",
        "Edge case: /30 network and the lowest legal port, so the netmask and "
        "the host address (.1) are exercised on a tiny network.",
        dict(endpoint="10.0.0.1", port=1, address="10.13.0.2/30",
             mtu=1280, lan="", share_lan=False, route_all=False),
    ),
]


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    rows = []
    failures = 0

    for index, (name, covers, fields) in enumerate(CASES, start=1):
        profile = sc.Profile(host_public=key(index), private=key(index + 10), **fields)
        code = sc.encode_profile(profile)
        back = sc.decode_profile(code)

        same = (
            back.endpoint == profile.endpoint
            and back.port == profile.port
            and back.address == profile.address
            and back.mtu == profile.mtu
            and back.host_public == profile.host_public
            and back.private == profile.private
            and back.lan == profile.lan
            and back.share_lan == profile.share_lan
            and back.route_all == profile.route_all
        )
        if not same:
            failures += 1

        # The expected wg-quick text, compared against PowerShell output after
        # replacing CRLF with LF.
        conf = back.conf_text()
        sample = f"case{index}-{name}.txt"
        with open(OUT / sample, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(code + "\n")

        rows.append(
            {
                "n": index,
                "name": name,
                "covers": covers,
                "sample_file": sample,
                "code": code,
                "code_length": len(code),
                "endpoint": back.endpoint,
                "port": back.port,
                "address": back.address,
                "mtu": back.mtu,
                "host_public": back.host_public,
                "private": back.private,
                "lan": back.lan,
                "share_lan": back.share_lan,
                "route_all": back.route_all,
                "allowed_ips": back.allowed_ips(),
                "conf": conf,
                "python_roundtrip": "OK" if same else "FAIL",
            }
        )

    payload = {
        "generator": "gen_cases.py",
        "reference": "dirin/sharecode.py::encode_profile",
        "profile_version": sc.PROFILE_VERSION,
        "compare_note": "Replace CRLF with LF in the PowerShell output before comparing conf.",
        "roundtrip": f"{len(rows) - failures}/{len(rows)}",
        "cases": rows,
    }
    with open(OUT / "cases.json", "w", encoding="utf-8", newline="\n") as handle:
        json.dump(payload, handle, ensure_ascii=False, indent=2)
        handle.write("\n")

    lines = [
        "# D2 round-trip fixtures",
        "",
        "Six D2 codes built by the real encoder in `dirin/sharecode.py`, with the",
        "exact wg-quick text each one must produce.",
        "",
        f"Python round-trip: **{payload['roundtrip']}**",
        "",
        "Regenerate with `python3 tests/d2/gen_cases.py`. The fixtures live in",
        "`tests/d2/` so they travel with the code they test.",
        "",
        "| # | Sample | Covers | AllowedIPs |",
        "|---|--------|--------|------------|",
    ]
    for row in rows:
        lines.append(
            f"| {row['n']} | `{row['sample_file']}` | {row['covers']} | `{row['allowed_ips']}` |"
        )
    lines += [
        "",
        "## How to compare",
        "",
        "For each case in `cases.json`:",
        "",
        "1. `ConvertFrom-ProfileCode -Code $c.code`",
        "2. compare each field with `endpoint`, `port`, `address`, `mtu`,",
        "   `host_public`, `private`, `lan`, `share_lan`, `route_all`",
        "3. `New-ProfileConfText -Profile $p`, then replace CRLF with LF",
        "4. the result must equal `$c.conf` byte for byte",
        "",
        "All six must pass, each with its own line in the report. A single",
        "mismatch means the installer must not be built.",
        "",
        "## Running the checks",
        "",
        "Python side (also covered by pytest):",
        "",
        "    python3 tests/d2/gen_cases.py",
        "    python3 -m pytest -q tests/d2",
        "",
        "Windows client side (PowerShell 7 or Windows PowerShell):",
        "",
        "    pwsh tests/d2/d2-roundtrip.ps1",
        "",
        "The PowerShell harness loads only the pure functions from",
        "`client/Dirin-Client.ps1` (it never runs the interactive main block),",
        "checks every field and the config text for all six cases, and confirms",
        "that a tampered code and a legacy `D1` code are refused.",
        "",
    ]
    with open(OUT / "README.md", "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines))

    print(f"wrote {len(rows)} cases to {OUT}")
    print(f"python round-trip: {payload['roundtrip']}")
    for row in rows:
        print(f"  {row['n']}. {row['name']:24s} len={row['code_length']} "
              f"allowed={row['allowed_ips']}")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
