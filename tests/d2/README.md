# D2 round-trip fixtures

Six D2 codes originally produced by the 1.x encoder, with the exact wg-quick
text each one must produce. The fixtures live in `tests/d2/` so they travel with
the code they test.

Rust round-trip: **6/6** (`crates/dirin-core/tests/d2_test.rs`, case data in
`cases.json`).

| # | Sample | Covers | AllowedIPs |
|---|--------|--------|------------|
| 1 | `case1-plain.txt` | Baseline: /24 tunnel, default port, no LAN share, no full-tunnel. | `10.8.0.0/24` |
| 2 | `case2-lan-stored-not-shared.txt` | A LAN exists in the code but ShareLan is off: AllowedIPs must stay the tunnel network only, and Lan must still decode. | `10.9.0.0/24` |
| 3 | `case3-share-lan.txt` | ShareLan on: AllowedIPs must list the tunnel network and the LAN. | `10.10.0.0/24, 192.168.1.0/24` |
| 4 | `case4-route-all.txt` | RouteAll on without a LAN: AllowedIPs must be exactly 0.0.0.0/0. | `0.0.0.0/0` |
| 5 | `case5-share-lan-and-route-all.txt` | Both flags on: AllowedIPs must collapse to 0.0.0.0/0, while both flags still decode as true. | `0.0.0.0/0` |
| 6 | `case6-small-prefix.txt` | Edge case: /30 network and the lowest legal port, so the netmask and the host address (.1) are exercised on a tiny network. | `10.13.0.0/30` |

## How the Rust test compares

`crates/dirin-core/tests/d2_test.rs` loads `cases.json` and, for every case:

1. decodes the code with `sharecode::decode_profile`;
2. compares `endpoint`, `port`, `address`, `mtu`, `host_public`, `private`,
   `lan`, `share_lan`, `route_all` and `allowed_ips`;
3. rebuilds the config with `profile.conf_text()` and compares it with `conf`
   byte for byte;
4. re-encodes the profile and checks that it matches the fixture code.

A second test checks that the D1 address-only codec still encodes and decodes
an endpoint and port, matches the 1.x layout, accepts the brief 2.0.0
peer-signed variant, and is distinguished from D2 profiles. Additional tests
cover the extended D2 v3 profile (IPv4 or hostname endpoint, DNS, keepalive,
host name and messenger port/state), engine export of all settings, and guest
`prepare_join` reading everything from one code.

## Running the checks

```bash
cargo test -p dirin-core --test d2_test
```

or as part of the workspace suite:

```bash
xvfb-run -a cargo test --workspace --exclude dirin-app
```

The fixtures were not regenerated for 2.0: they are the compatibility anchor
between the 1.x codec and the Rust codec, and all six must keep passing before a
release is built.
