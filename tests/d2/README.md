# D2 round-trip fixtures

Six D2 codes built by the real encoder in `dirin/sharecode.py`, with the
exact wg-quick text each one must produce.

Python round-trip: **6/6**

Regenerate with `python3 tests/d2/gen_cases.py`. The fixtures live in
`tests/d2/` so they travel with the code they test.

| # | Sample | Covers | AllowedIPs |
|---|--------|--------|------------|
| 1 | `case1-plain.txt` | Baseline: /24 tunnel, default port, no LAN share, no full-tunnel. | `10.8.0.0/24` |
| 2 | `case2-lan-stored-not-shared.txt` | A LAN exists in the code but ShareLan is off: AllowedIPs must stay the tunnel network only, and Lan must still decode. | `10.9.0.0/24` |
| 3 | `case3-share-lan.txt` | ShareLan on: AllowedIPs must list the tunnel network and the LAN. | `10.10.0.0/24, 192.168.1.0/24` |
| 4 | `case4-route-all.txt` | RouteAll on without a LAN: AllowedIPs must be exactly 0.0.0.0/0. | `0.0.0.0/0` |
| 5 | `case5-share-lan-and-route-all.txt` | Both flags on: AllowedIPs must collapse to 0.0.0.0/0, while both flags still decode as true. | `0.0.0.0/0` |
| 6 | `case6-small-prefix.txt` | Edge case: /30 network and the lowest legal port, so the netmask and the host address (.1) are exercised on a tiny network. | `10.13.0.0/30` |

## How to compare

For each case in `cases.json`:

1. `ConvertFrom-ProfileCode -Code $c.code`
2. compare each field with `endpoint`, `port`, `address`, `mtu`,
   `host_public`, `private`, `lan`, `share_lan`, `route_all`
3. `New-ProfileConfText -Profile $p`, then replace CRLF with LF
4. the result must equal `$c.conf` byte for byte

All six must pass, each with its own line in the report. A single
mismatch means the installer must not be built.

## Running the checks

Python side (also covered by pytest):

    python3 tests/d2/gen_cases.py
    python3 -m pytest -q tests/d2

Windows client side (PowerShell 7 or Windows PowerShell):

    pwsh tests/d2/d2-roundtrip.ps1

The PowerShell harness loads only the pure functions from
`client/Dirin-Client.ps1` (it never runs the interactive main block),
checks every field and the config text for all six cases, and confirms
that a tampered code and a legacy `D1` code are refused.
