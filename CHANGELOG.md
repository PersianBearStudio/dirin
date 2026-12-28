# Changelog

All notable changes to Dirin are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.2] - 2026-12-27

Two crashes out of the way: the People page builds again and the status panel
no longer logs an internal error.

### Fixed

- **The People page crashed while the window was built.** The sharing-settings
  block was added straight to the page instead of to a preferences group, so
  opening Dirin raised a `TypeError` and no window appeared. It now sits in its
  own group, like every other block.
- **The log panel reported a missing function.** The engine asked for
  `netinfo.peer_handshake_all()`, which did not exist, so every refresh wrote an
  internal error into the log panel. The function is there now and reads the
  newest handshake from both tunnel interfaces.

## [1.0.1] - 2026-12-24

Whole-profile codes and a tidier host. The old `D1` code format is gone; only
`D2` is accepted now, so a code carries everything a guest needs.

### Added

- **Whole-profile codes (`D2…`)**: one pasted string carries the endpoint, both
  keys, the tunnel address, the MTU and the routes. The guest no longer moves a
  `dirin.conf` file around, and the window builds the config itself.
- **Several peers per host**: the host config keeps one `[Peer]` block per
  person, can add and remove them, and never reuses an address that was handed
  out before.
- **Built-in messenger** over the tunnel. It derives one shared key from both
  sides, listens only inside the tunnel range, and never writes messages to disk.
- **Chat and settings screens**: the settings dialog now has a real Save and
  Cancel, so closing it no longer stores whatever was typed.
- **Hosting stop**: the root helper takes a `down` action, so hosting can be
  turned off without editing the config by hand.
- **Linux guest note** (`README-linux.txt`) for bringing the config up with
  `wg-quick` when the app is not installed.

### Changed

- The share code signature now covers the peer count, and the interface name in
  a guest config is normalised before it is written.
- The guest root helper checks the interface name against a closed pattern and
  keeps the config path under `/etc/wireguard`; a bad name is reported in
  Persian instead of raising a traceback.
- Every string and both READMEs were refreshed for the new screens.

### Fixed

- `route_all` left the host's own tunnel address out when it was not set
  explicitly.
- The watcher passed the wrong argument to `write_configs()`, so it could not
  rewrite a changed config.
- The guest window called a function that did not exist when a `D2` code was
  pasted, so Connect never became enabled.
- Old `D1` codes were accepted on some paths after the signature change; they
  are refused everywhere now.

### Removed

- Support for the old `D1` share code. Nothing was released with enough reach
  to leave a code in anyone's hands.

### Known limitations

- The Windows client is a **beta**: it still speaks the old `D1` format and
  cannot read a `D2` code yet. Its behaviour may change in a later release.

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
