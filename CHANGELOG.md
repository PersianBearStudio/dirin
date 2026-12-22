# Changelog

All notable changes to Dirin are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-22

First release. Everything below works without an account, a relay or any
third-party server.

### Added

- **WireGuard tunnel between two home computers.** The host runs Linux with
  `wg-quick`; the guest imports a ready-to-use config.
- **Share codes** (`D1-XXXX-XXXX-XXXX-XXXX`): 10 bytes of address and port plus
  a 4-byte HMAC-SHA256 checksum keyed by the host public key, encoded in
  Crockford base32. Persian and Arabic digits, lower case and stray spaces are
  accepted; a single wrong character is rejected with a readable message.
- **Multi-witness public IP detection.** Six independent HTTP and DNS witnesses
  are asked through the real default interface, and the majority answer wins,
  so one filtered or proxying service cannot plant a wrong address.
- **Automatic endpoint following.** A systemd timer checks the public address,
  rewrites the client config and rebuilds the client bundle when it moves.
- **Root helper** (`host/dirin-root.py`) driven by `pkexec` or `sudo`, taking the
  plan on a `0600` file so private keys never appear in `ps`.
- **firewalld automation**: dedicated zone, the WireGuard UDP port, optional
  access to the whole home LAN, optional NAT for routing the guest's traffic.
- **Idempotent repair**: the same `fix` action reports "nothing changed" when
  the system already matches, so it is safe to call every minute.
- **Bilingual GUI** with live status (public IP, tunnel, last handshake), a
  one-click copy of the share code, settings for port, MTU, DNS and LAN sharing.
  English is the default; Persian is one switch away and turns the window right
  to left. The whole window is rebuilt in place, so nothing needs a restart.
- **Windows client** (`Dirin-Client.ps1`) that accepts a share code or a plain
  address, installs WireGuard via winget when missing, updates a running tunnel
  in place with `wg set`, and reports the first handshake. Includes `-Status`
  and `-Remove`.
- **One-command published release**: GPL-3.0-or-later licence, CI running the
  test suite on Python 3.11 and 3.12.

### Known limitations

- One guest peer. Several friends need several configs, which is planned.
- No built-in port forwarding. The forward on the router is still manual,
  because router firmware in the wild is too varied to automate safely.
- Behind CGNAT no inbound connection is possible; Dirin says so instead of
  pretending, and a relay or reverse tunnel is on the roadmap.
