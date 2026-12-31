# Changelog

All notable changes to Dirin are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.0.0] - 2026-12-30

The Rust rewrite: one codebase and one native Rust UI for Linux and Windows, a
full messenger over the tunnel, an MCP server, safer firewall rules and an
About page. **The Windows build is beta and has not been run on a real Windows
machine yet.**

### Added

- **Rust workspace**: `dirin-core` (library), `dirin-app` (native Rust iced
  desktop app), `dirin-helper` (privileged helper) and `dirin-mcp` (stdio MCP
  server).
- **Native Rust UI (iced + tiny-skia) with no WebView, browser engine or
  separate web page**: Dashboard, Hosting, Connect, People, Messenger,
  Diagnostics, Settings and About pages, custom vector canvas icons, the real
  packaged Dirin app icon in the sidebar, loading screen and About hero, window
  app id matched to the desktop entry so Dash to Panel shows the Dirin icon,
  English default with a one-click Persian RTL switch from the top bar or Settings,
  dark/light/system themes, toasts and modals. The same interface is used on
  Linux and Windows.
- **Public IP refresh and VPN warning**: the dashboard shows the real public
  IP with a Refresh IP button and states that it must not be a VPN IP; an
  active VPN/TUN interface or VPN default route shows a warning that the IP,
  UPnP and incoming connections can break. Refreshing updates the endpoint,
  WireGuard configs and D1/D2 codes.
- **Editable host address and codes**: the host IPv4/hostname can be edited on
  Hosting and the endpoint inside a D2 code can be changed before copying;
  configs and D1/D2 codes are rebuilt with the new address, and copy buttons
  sit next to codes, keys and guide values.
- **Complete one-code D2 profiles**: D2 codes now carry DNS, keepalive, host
  name, messenger port/enabled state and an IPv4 or hostname endpoint in a
  backward-compatible v3 format (old v2 codes still decode). Connect applies
  all of it automatically, including the messenger port and guest firewall
  rule, so the guest needs no manual Settings entry; D1 remains a short
  IPv4-only address-update code and D2 can also refresh a full profile.
- **D2 codes directly on Hosting**: a **Guest connection codes (D2)** card on
  Hosting lists every enabled person with **Show** and **Copy D2** buttons and
  an inline **Add person** field, so a code can be copied without opening
  People; each person still has their own code because it carries that
  device's private key and tunnel address.
- **Platform-specific About and sidebar**: the installed version and only the
  current platform label are shown (Linux builds do not show "Windows Beta",
  Windows builds do), and About documents the native Rust/iced UI.
- **Router settings check**: UPnP `GetSpecificPortMappingEntry` and NAT-PMP
  external-address checks report whether the port is mapped to this computer,
  where it points instead, and whether double NAT/CGNAT is present.
- **Verified manual router guide sources**: brand menu hints are backed by
  official TP-Link, ASUS, Huawei, NETGEAR, D-Link, MikroTik and FRITZ!Box
  documentation links, with an honest generic path for unknown firmware such
  as Realtron WebServer 1.1 (no official manual found).
- **About page** with version `2.0.0`, PersianBearStudio, repository and
  organization GitHub links, the website
  `https://pearsianbearstudio.persianbearstudio.workers.dev`, the
  GPL-3.0-or-later explanation and MCP/LAN information.
- **Full messenger over the tunnel**: group text chat, file transfer (32 KB
  chunks, SHA-256 verification, saved to `Downloads/Dirin`), voice calls
  (16 kHz mono s16le, 20 ms frames; PipeWire/PulseAudio/ALSA on Linux, cpal
  WASAPI on Windows), screen sharing (grim/ImageMagick on Linux, PowerShell
  `System.Drawing` on Windows) and host-relayed guest-to-guest messaging,
  files, calls and screen shares. Links authenticate with HMAC-SHA256; the
  listeners bind only to the tunnel address.
- **MCP server (`dirin-mcp`)** with 36 tools: `dirin_*` for the real tunnel and
  firewall/router, `messenger_*` for the real messenger, and `lan_*`
  (`lan_join_room`, `lan_list_rooms`, `lan_peers`, `lan_send`, `lan_receive`,
  `lan_send_file`, `lan_list_files`, `lan_read_file`) to simulate a LAN room
  between two AI agents through a shared local room directory.
- **Guest firewall access**: `dirin-helper guest-up/guest-down` opens only the
  messenger TCP port on the guest tunnel interface (`dirin-guest` rule on
  Linux, `Dirin guest messenger TCP <port>` on Windows).
- **Router automation** using UPnP IGD then NAT-PMP, with a manual forwarding
  guide when neither is available, plus gateway/local-IP detection.
- **Guided manual port forwarding**: when UPnP/NAT-PMP is unavailable or fails,
  Dirin opens a step-by-step guide (English or Persian) with the detected
  router model and login type, panel URL, this computer's LAN IP and MAC, exact
  values (`Dirin`, UDP, WAN/LAN port), copyable specs, an open-router-page
  button, brand menu hints, DHCP reservation advice, test steps, verified
  reference links and a CGNAT/double-NAT checklist. The Diagnostics router card
  and Hosting failure banner link to the same guide.
- **Linux packaging** for the Rust binaries (`build-deb.sh`), launcher, polkit
  policy for `/usr/lib/dirin/dirin-helper`, systemd watcher running
  `dirin-helper watch`, and desktop integration.
- **Windows installer (beta)** updated to package the Rust `.exe` files,
  WireGuard MSI check and NSIS build; `build-windows-installer.sh` detects
  MINGW/MSYS/CYGWIN and runs `makensis` directly there.
- **GitHub workflows**: Linux CI (tests, release build, `.deb` artifact) and
  Windows beta installer workflow (manual dispatch and `v*` tags).
- **Rust integration tests**: D2 fixtures, messenger (text, file, call
  signaling, screen capture, guest-to-guest relay) and MCP tools including the
  simulated LAN.

### Changed

- The main app and helper moved from Python/GTK and PowerShell to Rust; the
  Python 1.x implementation and PowerShell client were removed after the port.
- **Bundled Vazirmatn UI font**: the whole native UI now uses the bundled
  Vazirmatn font (Regular, SemiBold, Bold; SIL OFL 1.1) for Persian and Latin
  text, replacing iced's Fira Sans/system fallback that made Persian labels
  look thin and uneven.
- Host and guest flows are now the same screens on Linux and Windows, keeping
  the Windows beta label only on Windows.
- Settings use a sticky save bar so Save is always visible, and number inputs
  are plain text fields without native spinner buttons that turn white in dark
  mode; the sidebar order is Dashboard, Hosting, Connect, People, Messenger,
  Diagnostics, Settings, About.
- The UI is driven by worker messages through a subscription stream instead of
  constant redraw polling, so an idle window does not spin the CPU.
- Firewall rules were narrowed to what Dirin actually uses: only the WireGuard
  UDP port, the messenger TCP port on the tunnel interface, and forwarding/NAT
  only when LAN sharing or Route All is enabled. Stale `80/tcp` and `443/tcp`
  rules in the firewalld `dirin` zone are removed.
- D1 address-only codes are supported again for updating the host address of an
  existing guest profile without changing keys; D2 remains the full-profile
  code and can also update the whole profile.
- Public IP detection queries witnesses in parallel with short timeouts and a
  20 s cache; default-route parsing skips `0.0.0.0` gateways and sorts by
  metric.
- Firewall manager detection is cached for 30 s to keep dashboard loads fast.
- The systemd watcher now runs the Rust helper (`dirin-helper watch`) with the
  real user's home and config directory.
- `README.md`, `README.fa.md`, packaging docs and the Windows README were
  rewritten for 2.0 and the unified Linux/Windows behaviour.

### Fixed

- **D1 address updates**: D1 now uses the 1.x layout (no hidden peer count in
  the MAC), so a guest can decode the short address-update code again; old
  2.0.0 peer-signed D1 codes are still accepted. D2 codes with hostname
  endpoints also work now instead of failing IPv4 validation.
- **Firewall check works on GNOME/KDE**: privilege escalation now prefers
  `pkexec` when available instead of deciding from `pgrep polkit.*agent` (which
  missed GNOME's built-in polkit agent and fell back to `sudo -n`, failing with
  "sudo: a password is required"); it falls back to `sudo -n` only if `pkexec`
  fails before running the helper, and shows a clear polkit hint.
- Dashboard startup no longer blocks the UI thread; the initial load runs
  public-IP checks in the background and renders in a few seconds.
- Modal buttons work (removed event propagation that swallowed clicks), toasts
  no longer block clicks, select controls render consistently, and file
  bubbles wrap correctly.
- Router port opening reports UPnP/NAT-PMP results clearly and falls back to a
  manual guide instead of claiming success; a failed automatic attempt now
  opens the guide directly rather than only showing a toast, and the guide/MCP
  probe include the detected brand/model/login and MAC.
- **Windows build**: `audio.rs` no longer moves `on_error` into the stream
  error callback before using it on setup errors; the callback is shared
  safely through `Arc<Mutex<…>>`. The Windows beta workflow also invokes
  `makensis` with MSYS path conversion disabled so `/V2` is not rewritten to a
  Git path.
- Guest and host firewall cleanup removes stale rules and closes the guest rule
  when the tunnel stops.
- **PipeWire audio flags**: `pw-play`/`pw-record` now pass `--raw`, so playback
  actually starts on PipeWire instead of failing to parse `-` as a media file.
- **iptables cleanup and detection**: the FORWARD rules added for LAN/Route All
  are removed again on stop, the return rule uses conntrack
  `RELATED,ESTABLISHED`, and iptables-nft's built-in tables are no longer
  mistaken for a native nftables setup (which previously could make `down`
  delete the wrong rules and leave ports open).
- **nftables idempotency**: a second `fix` with the same plan reports
  `changed: false` instead of rebuilding the `inet dirin` table every time.
- **Sent file status**: the sender's own file bubble now changes to
  “ارسال شد ✓” when the transfer finishes instead of staying on
  “در حال انتقال…”.
- **Local LAN address detection**: Linux now reads the IPv4 address of the
  default-route interface (`ip -o addr`, stripping the `/prefix`) instead of
  asking a UDP connect first, which returned a VPN/TUN address (`198.18.0.1`)
  or, with CIDR tokens, the broadcast address. Windows resolves the interface
  alias first too. Router guides and UPnP internal clients now receive the real
  LAN IP (`192.168.1.5` on this machine).
- **Router identification behind HTTP auth**: `probe_router` now inspects
  `401` responses (Server, `WWW-Authenticate`, body), ignores error/login page
  titles as model names, and detects Basic-auth routers; Realtron was added to
  the vendor list. On this network it reports `Realtron WebServer 1.1` with
  `basic` login and falls back to the manual guide.
- **firewalld updates and idempotency**: `firewalld_fix` now checks the zone,
  interface, messenger port, rich rules, forward flag, masquerade and target
  before changing them and reloads whenever anything actually changed, so a
  second `fix` is idempotent and enabling Share LAN/Route All or changing the
  messenger port takes effect immediately.

### Removed

- Legacy Python/GTK app (`dirin/`), Python root helper (`host/`), PowerShell
  client (`client/`), pytest suites and the PowerShell D2 harness. The six D2
  fixtures in `tests/d2/` remain and are checked by the Rust test suite.

### Verification

- `cargo check --workspace` passes with no warnings.
- `xvfb-run -a cargo test --workspace --exclude dirin-app` passes (D2 fixtures,
  messenger integration including real screen capture, MCP and simulated LAN).
- Two-process MCP loopback checks passed: text, contacts, file transfer with
  SHA-256, call ringing → active → end, screen frames, and simulated LAN text
  and files between two agents.
- UI end-to-end under Xvfb: all pages rendered; messenger start; incoming
  text and file; typed reply delivered to an MCP guest; incoming call accepted
  and ended; screen share accepted, viewed and stopped; the real GTK file
  picker sent a file to an MCP guest with exact content and the sender bubble
  showed “ارسال شد ✓”.
- Privileged helper in an isolated user+network+mount namespace: real
  `wg-quick` interface and listening port, host `fix`/`probe`/idempotent second
  `fix`/`down`, LAN/Route All forwarding rules, guest `guest-up`/`guest-down`,
  and both iptables and native nftables branches with cleanup checks.
- Voice-call audio through the messenger with PipeWire virtual sink/source
  devices: a 440 Hz tone captured by `pw-record`, transmitted during an active
  call and recorded at the playback sink (~452 Hz, RMS ~9581).
- Live firewalld test on the real host with a temporary interface
  (`dirin-verify0`), temporary ports and a temporary guest interface:
  `fix`/`probe`/idempotent second `fix`/`down`, watcher unit, runtime update
  when enabling Share LAN, guest `guest-up`/`guest-down`, a real WireGuard
  handshake between host and guest interfaces over loopback, and full cleanup
  (interfaces, zones, ports, configs, masquerade and watcher restored) — all
  passed.
- Router check on this network: local address is `192.168.1.5` (fixed),
  router identified as `Realtron WebServer 1.1` with Basic login, and because
  it answered neither UPnP SSDP nor NAT-PMP, `open_port` correctly fell back to
  the manual guide with the right IP; no mapping was created.
- Manual router guide UI under Xvfb: the explicit **Manual guide** button and
  the automatic-failure flow both opened the modal with the detected
  `Realtron WebServer 1.1`, panel `192.168.1.1`, LAN IP `192.168.1.5`, UDP
  `51820` and MAC; copy-to-clipboard produced the exact specs; the Diagnostics
  router card showed the same values with the prominent guide button.
- Linux GitHub Actions CI workflow passed (tests, release build, `.deb` build
  and artifact upload).
- Windows beta workflow passed: Windows Rust binaries compiled, NSIS built
  the installer and the artifact uploaded (after the audio callback ownership
  and Git Bash path-conversion fixes).
- **Not verified**: runtime/firewall/audio/screen behaviour on a real Windows
  machine (the Windows binaries and beta installer build in CI but have not
  been run on real Windows), live ufw apply (this host runs firewalld),
  physical microphone/speaker sound quality, and a real router UPnP/NAT-PMP
  mapping (this router has neither UPnP nor NAT-PMP; the fallback path was
  verified).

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
