# Dirin — your own network, from anywhere

Dirin is a self-hosted WireGuard network and full messenger. One machine hosts
the tunnel, friends and devices join with a single code, and everyone can talk,
send files, make voice calls and share screens over the private tunnel. The
whole app was rewritten in Rust with a native Rust UI (iced) that is the same
on Linux and Windows — no WebView, no browser engine and no separate web page
to drift from the core.

> **Windows build is beta.** The Rust code, firewall helper and installer are
> shared with Linux, and CI builds the Windows installer, but this release has
> not been run on a real Windows machine yet. Treat Windows as a beta preview
> and report anything that misbehaves.

- **Maker:** PersianBearStudio
- **Repository:** <https://github.com/PersianBearStudio/dirin>
- **Organization:** <https://github.com/PersianBearStudio>
- **Website:** <https://pearsianbearstudio.persianbearstudio.workers.dev>
- **License:** GPL-3.0-or-later (free software, no warranty)

## What is in 2.0

- **Rust core (`dirin-core`)** for keys, share codes, WireGuard configs, state,
  settings, network detection, router/UPnP, firewall helpers, diagnostics and
  the messenger protocol.
- **One native UI (`dirin-app`)** built with iced and tiny-skia in pure Rust:
  English by default with a one-click Persian RTL switch from the top bar or
  Settings, dark/light/system themes, and Dashboard, Hosting, Connect, People,
  Messenger, Diagnostics, Settings and About pages. The bundled **Vazirmatn**
  font (SIL OFL 1.1) is used across the whole UI for both Persian and Latin
  text, so it does not depend on system fallback fonts. The same window runs on
  Linux and Windows (Windows is beta) and talks to `dirin-core` directly.
- **Public IP refresh and VPN warning**: the dashboard shows the public IP with
  a Refresh IP button and says clearly that it must be the real home IP, not a
  VPN IP. When a VPN/TUN interface is active (or the default route goes through
  one) the app warns that the IP, UPnP and incoming connections can break.
  Refreshing updates the endpoint, WireGuard configs and D1/D2 codes.
- **Editable host address and codes**: the host address (IPv4 or hostname) can
  be edited on Hosting, and the endpoint inside a D2 code can be changed before
  copying it; D1 and D2 codes and configs are rebuilt with the new address.
  Copy buttons sit next to every code, key and guide value.
- **One-code onboarding (D2)**: a D2 code carries everything a guest needs —
  host address (IPv4 or hostname), tunnel port, host key, the guest's private
  key, tunnel address, MTU, LAN/Route All, DNS, keepalive, host name and the
  messenger port/state. Pasting it in Connect sets up the tunnel, DNS,
  messenger port and firewall with no manual Settings work. Hosting has a
  **Guest connection codes (D2)** card with Add person, Show and Copy D2 for
  every person, so you do not need to open People to copy a code. D1 remains a
  short IPv4-only address-update code; D2 can also update an existing profile.
- **Router and firewall help**: automatic UPnP/NAT-PMP port opening, a router
  settings check (mapping target, external IP, double NAT), a verified manual
  guide with official vendor sources (and an honest generic path when no
  manual exists, e.g. Realtron WebServer 1.1), and a firewall check that uses
  `pkexec` when available so the GNOME/KDE password prompt appears instead of
  failing on `sudo -n`.
- **Full messenger over the tunnel**:
  - group text chat for every connected device;
  - file transfer in both directions (saved to `Downloads/Dirin`);
  - voice calls (16 kHz mono PCM, PipeWire/PulseAudio/ALSA on Linux, WASAPI via
    cpal on Windows);
  - screen sharing (grim/ImageMagick on Linux, PowerShell `System.Drawing` on
    Windows);
  - host-relayed guest-to-guest messaging, files, calls and screen shares;
  - HMAC-authenticated links; listeners bind only to the tunnel address.
- **Privileged helper (`dirin-helper`)** shared by the app and the systemd
  watcher. It configures WireGuard, forwarding, the minimal firewall rules,
  guest firewall access and the public-IP watcher.
- **MCP server (`dirin-mcp`)** over stdio with `dirin_*` tools for the real
  tunnel, `messenger_*` tools for the real messenger, and `lan_*` tools that
  simulate a LAN room so two AI agents can exchange messages and files even
  outside the same network.
- **About page** with the installed version, platform-specific label (Linux,
  or Windows Beta only on Windows), PersianBearStudio, GitHub links, the
  website, the native-Rust technology note and the GPL-3.0-or-later
  explanation.
- **Router and firewall fixes**: automatic port opening uses UPnP IGD or
  NAT-PMP, falls back to a clear manual guide, only opens the rules Dirin needs
  (no 80/443), removes stale web ports, and adds the messenger TCP rule on the
  tunnel interface for both host and guest.

## How it works

```mermaid
flowchart LR
  subgraph Home["Host machine (Linux or Windows)"]
    App[Dirin UI + dirin-helper]
    WG[(WireGuard dirin0)]
    M[TCP messenger :51821 on tunnel IP]
    App --- WG --- M
  end
  G1[Guest 1] <-->|WireGuard UDP + messenger TCP| WG
  G2[Guest 2] <-->|WireGuard UDP + messenger TCP| WG
  G1 <-->|relayed text/files/calls/screen| M <--> G2
  MCP[dirin-mcp] --- App
```

- The **host** owns the WireGuard keys and config, assigns each person an
  address in the tunnel subnet, and runs the messenger listener on its tunnel
  IP. The host relays frames between guests so every enabled device can reach
  every other device.
- A **guest** joins with a D2 profile code (or a `dirin.conf`), which carries
  the endpoint, both keys, the tunnel address, MTU, routes, DNS, keepalive,
  host name and the messenger port/state. The guest listener also binds only
  to its tunnel address.
- **D1 codes** carry only the IPv4 endpoint and port; they need the host public
  key (or a config file) and are a short way to update the address of an
  existing guest profile without changing keys. They cannot onboard a new
  guest.
- **D2 codes** are complete profiles for one person. They contain that
  person's private key, so send them only to that person. D2 can also replace
  D1 for updates by refreshing the whole profile, but it is longer.

## Requirements

### Linux

- An X11 or Wayland desktop. The UI renders with tiny-skia in pure Rust; no
  WebKitGTK, GTK, libsoup or WebView is needed.
- `wireguard-tools` and `iproute2`.
- `pkexec` (polkit) or `sudo` for the privileged helper.
- A firewall manager is optional; Dirin knows firewalld, ufw, nftables and
  iptables.
- Optional for messenger media: `pipewire-bin` / `pulseaudio-utils` /
  `alsa-utils` for voice, and `grim` (Wayland) or ImageMagick `import` (X11)
  for screen sharing. `wl-clipboard` or `xclip` enables copy buttons.
- `xdg-utils` opens links and folders; `zenity` or `kdialog` provides the
  file picker (the xdg-desktop-portal fallback is used when neither is
  installed).

The `.deb` declares these dependencies and recommends.

### Windows (beta)

- 64-bit Windows 10/11. The native UI needs no WebView2 runtime.
- WireGuard for Windows; the installer bundles the pinned 1.1.1 MSI and leaves
  an existing install untouched.
- Administrator approval (UAC) for WireGuard, firewall rules and the guest
  tunnel.
- For voice calls the Windows build uses WASAPI through `cpal`.

## Build and run

```bash
# from the repository root
cargo build --release --locked -p dirin-app -p dirin-helper -p dirin-mcp
./target/release/dirin                 # GUI
./target/release/dirin-mcp             # MCP stdio server
./target/release/dirin-helper          # privileged helper (called by the app)
```

On a development machine with a display:

```bash
cargo run --release -p dirin-app
```

Headless checks (used in this repository):

```bash
xvfb-run -a cargo test --workspace --exclude dirin-app
```

### Linux package

```bash
bash packaging/build-deb.sh
```

This builds the Rust binaries, installs them under `/usr/lib/dirin/`, adds the
`dirin` launcher and `dirin-mcp` symlink in `/usr/bin/`, installs the desktop
entry, icons, polkit policy, systemd watcher units and documentation, and writes
`dist/dirin_<version>_amd64.deb`.

### Windows installer (beta)

On a Windows machine (or in the `Windows beta installer` GitHub workflow):

```bash
cargo build --release --locked -p dirin-app -p dirin-helper -p dirin-mcp
bash packaging/build-windows-installer.sh
```

The script copies the three `.exe` files, verifies the bundled WireGuard MSI,
runs NSIS and writes `dist/setup.exe`. On Linux you can compile the NSIS
installer with Wine if the Windows binaries were produced elsewhere (for
example by the workflow) and placed in `build/windows/`. See
[packaging/windows/README.md](packaging/windows/README.md).

## Using Dirin

### Host (Linux or Windows — same steps)

1. Turn off any VPN/TUN interface. On the Dashboard, check the public IP and
   press **Refresh IP** if needed; it must be your real home IP, and configs and
   codes are rebuilt with it.
2. Open **People**, enter a name and press **Add person**. Repeat for every
   device or person.
3. Copy each person's D2 code directly from the **Guest connection codes (D2)**
   card on **Hosting** (you can also add a person and press **Show**/**Copy D2**
   there), or press **D2 code** next to a person in **People**. In the code
   window you can edit the host address inside the code, then press **Copy D2
   code** and send it privately.
4. Open **Hosting** and press **Start hosting** (or **Re-apply / repair
   firewall**). Approve the administrator prompt.
5. Press **Open port automatically**; if automatic UPnP/NAT-PMP opening fails,
   Dirin opens the manual guide automatically. **Manual guide** is always
   available and includes exact values, copy buttons and verified vendor
   reference links. Use **Check router settings** to see whether the port is
   mapped to this computer, where it points instead, and whether double
   NAT/CGNAT is present.
6. If the host IP changes, edit the host address on **Hosting** and press
   **Update address**; D1/D2 codes and configs are rebuilt with the new
   address (D2 accepts an IPv4 address or hostname; D1 is IPv4-only).
7. Optionally press **Client bundle** to create `~/Dirin/Dirin-Client/` with the
   host config, one config per person and their D2 codes.

### Guest (Linux or Windows — same steps)

1. Open **Connect** and paste a D2 code, or load a `dirin.conf` file, then press
   **Connect**. Approve the administrator prompt. A D2 code imports every
   setting automatically (endpoint, keys, tunnel address, MTU, LAN/Route All,
   DNS, keepalive, host name and messenger port/state); there is nothing else
   to fill in by hand.
2. The tunnel comes up and the messenger starts automatically.
3. To reconnect later, press **Reconnect saved**.
4. If the host's public IP changes, enter a new D1 code or `IP:port` under
   **Change host address without changing keys** to update only the address
   (keys stay), or paste a new D2 code to refresh the whole profile including
   DNS and messenger settings.

### Messenger

- **Text** is group chat to every connected device. The host relays messages
  between guests.
- **Files**: press the paperclip and choose a file (up to 150 MB in the UI).
  Received files are verified with SHA-256 and saved to `Downloads/Dirin`
  (duplicate names get ` (1)`, ` (2)`, …). The **Received folder** button opens
  it.
- **Voice calls**: select a device in the contacts pane (or the target
  selector), then press **Voice call**. The other side accepts or declines.
  Audio is 16 kHz mono signed 16-bit PCM, 20 ms frames over the tunnel. Incoming
  calls show a modal with Answer/Decline.
- **Screen sharing**: select a device and press **Share screen**. The other side
  accepts and sees live JPEG frames (about 2.5 fps). Both sides can end the
  share.
- The target selector at the top of the chat chooses the call/screen target and
  the file recipient; text stays group-wide.
- If no audio device is available, the call ends with a clear error instead of
  hanging.

#### Diagnostics and Settings

- **Diagnostics** shows every check, the VPN warning, **Check firewall
  (admin)** (approve the polkit or UAC prompt) and the router card with **Try
  automatic (UPnP/NAT-PMP)**, **Manual guide** and **Check router settings**.
- **Settings** has a sticky save bar, so **Save settings** stays visible while
  scrolling. Language (English/فارسی) and theme (System/Dark/Light) also switch
  immediately from the top bar; numeric fields are plain text inputs with no
  spinner buttons.
- **About** shows the installed version, the current platform label (Linux, or
  Windows Beta only on Windows), PersianBearStudio, links, the native Rust/iced
  technology note and the GPL-3.0-or-later license.

## Firewall and router rules

Dirin only touches the rules it needs:

| System | What is opened |
| --- | --- |
| firewalld | `udp/<tunnel port>` in zone `public`; zone `dirin` on the tunnel interface with `tcp/<messenger port>`; forwarding/masquerade only when LAN sharing or Route All is on; stale `80/tcp` and `443/tcp` rules in zone `dirin` are removed; stopping deletes zone `dirin` and the UDP port. |
| ufw | `allow <port>/udp`; `allow in on <tunnel iface> to any port <messenger port> proto tcp`; route allow only for LAN sharing/Route All. |
| nftables | Table `inet dirin`: UDP tunnel port in input, TCP messenger port only on the tunnel interface (`iifname`), forward chain only for LAN sharing/Route All. |
| iptables | INPUT accept for UDP tunnel port and TCP messenger port on the tunnel interface; FORWARD accepts the tunnel interface plus established return traffic only for LAN sharing/Route All. |
| Windows Firewall | `Dirin tunnel UDP <port>`; `Dirin messenger TCP <port>` limited to the tunnel subnet; forward rule only for LAN sharing/Route All. |
| Guest tunnel | A `dirin-guest` firewall rule allowing only the messenger TCP port on the guest tunnel interface (Windows: `Dirin guest messenger TCP <port>` limited to the tunnel subnet). |

**Router:** automatic opening uses UPnP IGD first, then NAT-PMP. If neither
works or the router refuses the request, Dirin opens a Persian step-by-step
manual guide and identifies the router as far as it can (model/vendor, panel
URL, login type, this computer's LAN IP and MAC). The guide contains the exact
values to enter (rule name `Dirin`, `UDP`, WAN/LAN port, LAN IP, MAC), a
copy-specs button, an open-router-page button, brand-specific menu hints
(including Realtron), a DHCP reservation tip, test steps and a CGNAT/double-NAT
checklist. The router address/username/password fields in Settings are stored
locally (password in `secrets.ini`, mode 0600) but brand-specific router login
APIs are not implemented; the manual guide remains the fallback for routers
without UPnP/NAT-PMP. CGNAT or a double NAT cannot be solved by port forwarding;
the Diagnostics page flags it.

### Diagnostics

The Diagnostics page checks keys, tunnel state, public IP agreement, CGNAT,
router port status and firewall state. **Check firewall (admin)** runs the
privileged probe and shows IP forwarding, firewall manager, service state,
config match and the exact rules Dirin would add. **Open port automatically** tries
UPnP/NAT-PMP, records the result and opens the manual guide automatically on
failure. The Diagnostics router card shows the detected router/panel address,
this computer's LAN IP and the tunnel port, with a prominent **Manual
port-forwarding guide** button. **Re-apply / repair firewall** on the Hosting
page re-runs the full apply step.

### Settings

| Setting | Meaning |
| --- | --- |
| Interface | WireGuard interface name (default `dirin0`). |
| UDP port | Tunnel port (default `51820`). |
| Subnet / host address | Tunnel network (default `10.8.0.0/24`) and host IP (`.1`). |
| MTU / keepalive | WireGuard MTU (default 1380) and persistent keepalive (default 25 s). |
| Share LAN / Route All / DNS | What guests can reach and whether all traffic goes through the tunnel. |
| Peer name | Display name in the messenger. |
| Messenger enabled / port / notifications | Messenger switch, TCP port (default `51821`, must match on both sides) and desktop toasts. |
| Router management | Enables automatic UPnP/NAT-PMP attempts; stores router address, username and password. |
| Theme / language / interval | UI theme, language preference and watcher interval. |

Changing settings stops the messenger; it restarts automatically after saving
if the tunnel is still active.

## MCP server and simulated LAN

`dirin-mcp` speaks newline-delimited JSON-RPC (MCP 2024-11-05) on stdio. It
exposes 36 tools:

- `dirin_*`: about, status, host start/stop, peer add/remove/list/code, guest
  join/leave/status, diagnose, firewall status, router open port/guide.
- `messenger_*`: start/stop/status, send text, send file, inbox, call
  start/accept/decline/end, screen start/accept/stop.
- `lan_*`: `lan_join_room`, `lan_list_rooms`, `lan_peers`, `lan_send`,
  `lan_receive` (with optional `wait_seconds`), `lan_send_file`,
  `lan_list_files`, `lan_read_file`.

Example MCP client configuration (stdio):

```json
{
  "mcpServers": {
    "dirin": {
      "command": "/usr/bin/dirin-mcp",
      "env": { "DIRIN_MCP_NAME": "alpha" }
    }
  }
}
```

Two AI agents on the same machine can talk without a tunnel:

```text
Agent A (DIRIN_MCP_NAME=alpha): lan_join_room {room:"ai-room"} -> lan_send {room:"ai-room", text:"hello"}
Agent B (DIRIN_MCP_NAME=beta):  lan_join_room {room:"ai-room"} -> lan_receive {room:"ai-room", wait_seconds:5}
```

The simulated LAN bus is a local room directory under the Dirin config
directory (`~/.config/dirin/mcp_lan`, override with `DIRIN_MCP_LAN_DIR`). It
contains JSONL message logs, presence files and shared files, so separate MCP
processes can exchange text and files without a daemon. `lan_receive` returns
messages after the saved cursor, skips the caller's own messages unless
`include_own` is set, and supports direct `to` recipients. For two machines,
run `dirin-mcp` on each side and use `messenger_*` over the real Dirin tunnel.

## Files, privacy and security

- Everything Dirin stores lives in the config directory: Linux
  `~/.config/dirin` (or `$XDG_CONFIG_HOME/dirin`), Windows `%APPDATA%\dirin`.
  Override with `DIRIN_CONFIG_DIR`.
- `settings.ini` holds non-secret settings; `secrets.ini` (mode 0600) holds the
  router password; `state.json` holds host keys and peers; `guest/` holds the
  guest profile and `dirin-guest.conf`.
- Received files go to `~/Downloads/Dirin` (`DIRIN_RECEIVED_DIR` overrides).
- No account, no cloud relay, no telemetry. WireGuard encrypts the tunnel.
- Messenger links authenticate with an HMAC-SHA256 proof derived from both
  WireGuard public keys and the subnet. Messages are kept in memory for the
  session (up to 500 entries) and are not written to disk; received files are
  written to the received folder.
- D2 codes contain a private key. Share them privately and never paste them in
  a public issue. Redact `PrivateKey =` lines before sharing logs/configs.
- MCP LAN rooms are readable by anything that can read the config directory;
  treat them as local-only.

## Project layout

```text
crates/
  dirin-core/     Rust library: keys, sharecode, wgconf, state, settings,
                  netinfo, router, hostops, engine, diagnose, guest,
                  messenger (text/files/calls/screen/relay), audio, capture, mcp
  dirin-app/      native Rust desktop app (iced): main.rs, views.rs,
                  theme.rs, icons.rs, i18n.rs
  dirin-helper/   privileged helper (probe/fix/down/guest-up/guest-down/watch)
  dirin-mcp/      stdio MCP server binary
packaging/        deb builder, launcher, desktop entry, icons, polkit policy,
                  systemd units, Windows NSIS installer
tests/d2/         six D2 fixtures with expected fields and exact wg-quick text
.github/          Linux CI and Windows beta installer workflows
```

The Python/GTK implementation and PowerShell client from 1.x were retired once
the Rust rewrite passed the ported tests and end-to-end checks.

## Testing

- `xvfb-run -a cargo test --workspace --exclude dirin-app` runs:
  - D1/D2 fixture tests (all 6 cases, bit-for-bit `conf_text` and round-trip);
  - messenger integration tests: host/guest text, file transfer with SHA-256,
    call signaling, screen sharing with real capture, and guest-to-guest relay
    through the host;
  - MCP tool tests (initialize, tools/list, about, simulated LAN text and
    files).
- Linux app verification in this workspace: native iced debug/release builds,
  all pages rendered and inspected via Xvfb screenshots (including the
  980x660 minimum window), English default and Persian RTL switch persisted in
  settings, dark/light themes, sticky Settings save bar saving to
  `settings.ini`, editable D2 endpoint and copy-to-clipboard, host address edit
  rewriting peer configs, Refresh IP updating the endpoint and configs, VPN
  warning, the verified manual router guide (Realtron WebServer 1.1 with the
  honest generic path and official vendor links), router settings check
  fallback, and a real firewall probe completing through `pkexec` and the
  release helper on this host; plus two-process MCP messenger over loopback
  (text, file, call active, screen frames) from the earlier verification.
- Privileged helper verification in an isolated user+network+mount namespace
  (no host changes): real `wg-quick` and WireGuard interface/listen port,
  host `fix`/`probe`/idempotent second `fix`/`down`, LAN and Route All
  forwarding rules, guest `guest-up`/`guest-down`, and both the iptables and
  native nftables branches, including cleanup checks.
- Voice-call audio verification through the messenger using PipeWire virtual
  sink/source devices: a 440 Hz tone was captured by the real
  `pw-record`/`pw-play` pipeline, transmitted during an active call and
  recorded at the playback sink (measured ~452 Hz, RMS ~9581).
- Live firewalld test on the real host with a temporary interface
  (`dirin-verify0`), temporary ports and a temporary guest interface:
  `fix`/`probe`/idempotent second `fix`/`down`, the watcher unit, runtime
  update when enabling Share LAN, guest `guest-up`/`guest-down`, a real
  WireGuard handshake between host and guest interfaces over loopback, and
  full cleanup (interfaces, zones, ports, configs, masquerade and watcher
  restored) all passed.
- Router check on this network: local-address detection now reports the real
  LAN address (`192.168.1.5`, not a VPN/TUN address or broadcast), the router
  is identified as `Realtron WebServer 1.1` with Basic login, and since it
  answered neither UPnP SSDP nor NAT-PMP the automatic action correctly fell
  back to the manual guide with the right IP. No mapping was created.
- The Linux GitHub CI workflow (tests, release build, `.deb` build and
  artifact upload) and the Windows beta workflow (Windows Rust binaries, NSIS
  installer and artifact upload) ran successfully on the repository.
- Not verified here: runtime/firewall/audio/screen behaviour on a real Windows
  machine (the Windows binaries and beta installer build in CI, but have not
  been run on real Windows), live ufw apply (this host runs firewalld),
  physical microphone/speaker sound quality, and a real router UPnP/NAT-PMP
  mapping (this router has neither UPnP nor NAT-PMP; the fallback path was
  verified).

## Troubleshooting

- **The dashboard takes a few seconds on first load:** it checks public IP
  witnesses (in parallel with a short timeout), detects the firewall and caches
  the result briefly.
- **Public IP is wrong or changes:** turn off any VPN/TUN interface (the app
  shows a warning when one is active), then press Refresh IP. If you use DDNS
  or a fixed hostname, edit the host address on Hosting; configs and codes are
  rebuilt with it.
- **Firewall check says it needs a password or fails:** the check asks polkit
  via `pkexec`; approve the password prompt. If no prompt appears, install a
  polkit agent (for example `polkit-gnome` or the KDE one) and try again. On
  Windows approve the UAC prompt.
- **No public IP / CGNAT:** Diagnostics explains whether sources answered or
  agreed. CGNAT needs a different network path; port forwarding on the home
  router is not enough.
- **Router refuses automatic port opening:** use Manual guide; the diagnostics
  page shows gateway, local IP and the exact port.
- **Messenger does not start:** it listens on the tunnel address only, so the
  tunnel must be up. Start hosting or join a host first.
- **Guest-to-guest traffic fails:** the host must be online (it relays frames)
  and both guests need the host's roster (automatic after connecting).
- **No microphone/speaker:** the call returns an error and ends cleanly; install
  PipeWire/PulseAudio/ALSA tools or check the Windows audio device.
- **Screen sharing fails on Linux:** install `grim` for Wayland or ImageMagick
  (`import`) for X11.

## Roadmap

- Run and test the Windows beta on real Windows machines (audio, firewall,
  installer).
- Optional brand-specific router login APIs alongside UPnP/NAT-PMP.
- More UI languages (the 2.0 UI is English by default with a Persian RTL
  switch; the core keeps English keys).
- Multi-host mesh and group calls.

## License

Dirin is free software under the **GNU General Public License v3.0 or later**
(`GPL-3.0-or-later`). You may use, study, share and modify it; if you distribute
a modified version, you must make its source available under the same license.
It is provided “as is”, without warranty of any kind. See [LICENSE](LICENSE).
The bundled Vazirmatn font is licensed under the SIL Open Font License 1.1;
see [crates/dirin-app/assets/fonts/OFL.txt](crates/dirin-app/assets/fonts/OFL.txt).

Made with ♥ by **PersianBearStudio** ·
[GitHub](https://github.com/PersianBearStudio/dirin) ·
[Organization](https://github.com/PersianBearStudio) ·
[Website](https://pearsianbearstudio.persianbearstudio.workers.dev)
