# Dirin — your own network, from anywhere

**English** · [فارسی](README.fa.md)

Dirin is a small self-hosted app that lets the people you trust reach services
running on your home machine — a website you are developing, a Minecraft
server, an admin page — over a private WireGuard tunnel.

- **No cloud, no accounts, no relay.** There is no Dirin server anywhere. The
  tunnel goes straight from your machine to theirs.
- **No open ports on your apps.** Only one UDP port is exposed, and that is the
  WireGuard port.
- **Several people at once**, each with their own config and their own address.
  Adding or removing one never touches anybody else's file.
- **One short code** (`D1-XXXX-XXXX-XXXX-XXXX`) carries the endpoint, so nobody
  has to read out an IP and a port over the phone.
- **One switch for hosting.** Off means the tunnel is down and even a valid
  config cannot get in.
- **A small chat that only lives on the tunnel.** Nothing is stored on disk and
  nothing leaves the private network.
- **Both roles on both systems.** A Linux desktop and a Windows PC can each
  host or join; nobody is "the guest side".
- **Bilingual GUI (GTK 4 + libadwaita)** with four pages: Host, People, Guest
  and Chat. English is the default and Persian is a click away.

> Dirin is a personal project by PersianBear Studio. It is not a VPN service and
> it does not hide your traffic from your ISP; it just closes the gap between
> two networks you both own.

---

## Table of contents

1. [How it works](#how-it-works)
2. [Requirements](#requirements)
3. [Host setup (Linux)](#host-setup-linux)
4. [Client setup (Windows)](#client-setup-windows)
5. [Reaching a localhost service](#reaching-a-localhost-service)
6. [Firewall and port forwarding](#firewall-and-port-forwarding)
7. [CGNAT and other dead ends](#cgnat-and-other-dead-ends)
8. [VPNs and other tunnels](#vpns-and-other-tunnels-on-the-same-machine)
9. [Settings reference](#settings-reference)
10. [FAQ](#faq)
11. [Project layout](#project-layout)
12. [Roadmap](#roadmap)
13. [License](#license)

---

## How it works

```
your home LAN                                    your friend
+-------------------+       WireGuard (UDP)     +---------------+
|  10.8.0.1  host   |<------------------------->| 10.8.0.2 peer |
|  192.168.1.0/24   |  10.8.0.0/24 tunnel        | Windows + wg  |
+-------------------+                            +---------------+
```

1. Dirin generates two WireGuard key pairs: one for your machine (the host),
   one for your friend (the peer). The peer's private key is only inside the
   bundle you hand over.
2. It writes `/etc/wireguard/<interface>.conf` through a small root helper
   (`host/dirin-root.py`, invoked with `pkexec` or `sudo`) and starts
   `wg-quick@<interface>`.
3. It opens UDP `<port>` in whichever firewall is running (firewalld, ufw,
   nftables or iptables), creates a dedicated `dirin` zone under firewalld,
   enables IPv4 forwarding and, when `share_lan` is on, adds masquerading plus
   a rich rule so a guest can reach your whole home LAN.
4. It asks several independent echo services (and two DNS resolvers) what your
   public IPv4 is, takes the majority answer, and packs `ip:port` into a
   `D1-XXXX-XXXX-XXXX-XXXX` share code.
5. It builds `~/Dirin/Dirin-Client.zip`: a WireGuard config plus the Windows
   scripts and the share code. Send that file to your friend once.
6. A systemd timer (`dirin-watch.timer`, oneshot service) re-checks the public
   IP on the configured interval. If it moved, it updates the stored endpoint
   and rebuilds the bundle. Your friend only needs a new code/config if their
   `Endpoint` line has to change.

### The share code

`D1-9K2M-4QX7-RT3B-VN8W` — 16 characters of Crockford base32 in four groups.
It encodes the IPv4 address, the UDP port and a 4-byte HMAC keyed with the
host's WireGuard **public** key. A single wrong character is rejected instead of
silently pointing the tunnel at the wrong place. Persian and Arabic-Indic
digits, spaces and dashes are accepted when pasting.

The code only describes where to connect. WireGuard's own handshake is what
actually proves the other side is the right machine, so a forged code is
useless.

---

## Requirements

### Host (the machine with the services)

| Item | Notes |
| --- | --- |
| Linux | Developed and tested on a modern systemd distro (Debian/Ubuntu family, Fedora). |
| Python | 3.10 or newer with PyGObject. |
| GTK 4 + libadwaita | `gir1.2-gtk-4.0` and `gir1.2-adw-1` (installed automatically by the `.deb`). |
| WireGuard | `wireguard` / `wireguard-tools`; the app installs it via `apt-get` if it is missing and you allow the root step. |
| firewalld, ufw, nftables or iptables | Detected in that order; whichever is actually running is used. |
| polkit or sudo | `pkexec` with a running polkit agent, or `sudo`. |
| Desktop session | Not strictly required for the watcher; required for the GUI. |

### Client (the friend)

| Item | Notes |
| --- | --- |
| Windows 10/11 | PowerShell and the official WireGuard client (`wg.exe`) or `wireguard-windows`, or `wireguard-tools` from `winget`/the MSI. |
| Admin once | Installing the tunnel service needs an elevated prompt. |

Nothing else is installed. No Dirin client is required: the bundle is a normal
`.conf` file plus scripts around `wg`.

---

## Host setup (Linux)

### From the package (recommended)

```bash
sudo apt install ./dirin_1.0.1_amd64.deb    # pulls GTK4, libadwaita, WireGuard
dirin                                       # or start "Dirin" from the menu
```

The package installs the window, both root helpers, the desktop entry, the
icons and the `dirin-watch` systemd units. The background watcher is installed
but only enabled when you press apply in the window.

### From the source tree

```bash
git clone https://github.com/PersianBearStudio/dirin
cd dirin

# the window needs PyGObject, GTK 4 and libadwaita
sudo apt-get install -y python3-gi gir1.2-gtk-4.0 gir1.2-adw-1 wireguard-tools

# start the window
python3 -m dirin

# or build an installable .deb
bash packaging/build-deb.sh
```

In the window:

1. Let it check the connection. It asks several witnesses for your public IPv4.
2. Press apply. You will be asked for privilege escalation (`pkexec` dialog or
   sudo password). That one step writes the config, opens the firewall port,
   turns on forwarding, enables `wg-quick@<interface>` and installs the watcher.
3. Wait for the share code and `~/Dirin/Dirin-Client.zip`.
4. Send the zip to your friend (Telegram, email, a USB stick — anything). It
   contains private keys, so treat it like a password and do not post it in a
   group chat.

Headless / no window:

```bash
python3 host/dirin-watch.py          # one check now
python3 host/dirin-watch.py --loop   # keep checking (foreground)
systemctl status dirin-watch.timer   # installed by the apply step
```

The root helper can be called directly for diagnostics:

```bash
python3 host/dirin-root.py probe <plan.json>   # read-only status
python3 host/dirin-root.py fix   <plan.json>   # write config, firewall, service
```

Both actions take a JSON plan file (created by the app with mode 0600), never
keys on the command line.

### What the apply step changes on your system

- `/etc/wireguard/<interface>.conf` — written with mode 0600; local edits are
  overwritten on the next run.
- `/etc/sysctl.d/99-dirin.conf` — `net.ipv4.ip_forward = 1`, only if it was off.
- Firewall: whichever manager is actually running (firewalld, ufw, nftables or
  iptables), and only that one is touched. Under firewalld a `dirin` zone is
  bound to the tunnel interface, UDP `<port>` is opened in `public`, and
  masquerading is added when `share_lan` or `route_all` needs it. Under ufw,
  nftables and iptables only the WireGuard port and the tunnel interface are
  opened.
- `wg-quick@<interface>` enabled and (re)started.
- `/etc/systemd/system/dirin-watch.service` and `dirin-watch.timer`, built from
  the templates in `packaging/` (`@DIRIN_DIR@` and `@DIRIN_USER@` replaced).

To undo everything, stop and disable `wg-quick@<interface>`, the watcher units,
then remove the config, the sysctl drop-in and the firewalld zone/port rules.

---

## Client setup (Windows)

Windows is not the guest-only side. The same bundle works both ways: one
person's zip contains their config and the script, and the script can host as
well as join.

The bundle `~/Dirin/Dirin-<name>.zip` unpacks to:

```
Dirin-Client/
  dirin.conf        WireGuard config for that one person (private key inside)
  share-code.txt    D1-XXXX-... for reference
  Dirin-Client.ps1  the Windows helper
  Dirin-Client.bat  double-click wrapper
  README-fa.txt     short Persian instructions
```

**Joining someone else's network.** Run `Dirin-Client.bat` and paste the share
code or the IPv4 address. Or from PowerShell:

```powershell
.\Dirin-Client.ps1 -Connect D1-9K2M-4QX7-RT3B-VN8W
.\Dirin-Client.ps1 -Status
.\Dirin-Client.ps1 -Disconnect
```

The script installs WireGuard with `winget` if it is missing, imports the
config as the `dirin` tunnel and activates it. Nobody has to open the WireGuard
window.

**Hosting from Windows.** Give the script a name for each person you invite:

```powershell
.\Dirin-Client.ps1 -Host -Add "Sara"
.\Dirin-Client.ps1 -List
.\Dirin-Client.ps1 -Stop
```

`-Host -Add` creates the tunnel, adds that person and prints their share code
plus the path of the zip to send them. `-List` shows who may connect and when
each one last shook hands. `-Stop` tears the tunnel down, so a config handed
out earlier stops working immediately. `-Remove "Sara"` deletes one person
without touching the rest.

Host config, keys and state live in `C:\ProgramData\Dirin\`, readable by
administrators only. Keep `host.conf` and `state.json` off any shared folder.

Manual path, always available:

1. Install WireGuard for Windows.
2. Open WireGuard, choose **Import tunnel(s) from file**, pick `dirin.conf`.
3. Activate the tunnel.
4. In `dirin.conf`, `Endpoint` must be `public-ip:51820`. If the host's public
   IP changed, either import the new bundle or edit that one line and
   reactivate.

Check it works:

```powershell
ping 10.8.0.1
```

The share code alone is not a replacement for the `.conf` file; the host has to
send the zip.

---

## Reaching a localhost service

**A service bound to `127.0.0.1` cannot be reached through the tunnel.** The
tunnel delivers packets to the host's network stack, but `127.0.0.1` is only
reachable from the host itself.

Bind the service to all interfaces, or at least to the tunnel address:

```
0.0.0.0:8000          # all interfaces
10.8.0.1:8000         # only the tunnel (preferred if supported)
```

Examples:

```bash
python3 -m http.server 8000 --bind 0.0.0.0
uvicorn app:app --host 0.0.0.0 --port 8000
# Minecraft: set server-ip= in server.properties, or leave it empty
```

Your friend then opens `http://10.8.0.1:8000/`, and if `share_lan` is on,
`http://192.168.1.<your-lan-ip>:8000/` for any machine on the LAN.

The firewall is whichever manager is actually running — firewalld, ufw,
nftables or iptables, in that order of preference. In firewalld the `dirin`
zone opens TCP 80 and 443 automatically. Under the other managers Dirin only
opens the WireGuard port and allows the tunnel interface; other ports are not
opened for you. Tunnel traffic to `10.8.0.1` is normally already allowed, but
if you run extra filtering, allow that port yourself.

---

## Firewall and port forwarding

Inbound WireGuard needs **UDP `<port>`** (default `51820`) to arrive at the
host from the internet.

1. **Host firewall** — handled by Dirin's apply step. It detects the running
   manager and only touches that one. Check with the command for yours:

   ```bash
   firewall-cmd --zone=public --list-ports   # firewalld
   firewall-cmd --zone=dirin --list-all
   ufw status verbose                        # ufw
   nft list table inet dirin                 # nftables
   iptables -S INPUT | grep <port>           # iptables
   ```

2. **Router port forward** — not automatic. In the router's admin page, forward
   UDP `<port>` to the host's LAN IP. Give the host a static IP (DHCP
   reservation) so the rule keeps working after reboots.

3. **Two routers / ISP router + your own** — forward on both, or put your
   router in the ISP router's DMZ.

Dirin detects *some* problems but it cannot configure routers; the settings
section for router automation exists, but see [Roadmap](#roadmap) — it is not
implemented yet.

---

## CGNAT and other dead ends

If your ISP puts you behind CGNAT, your public IPv4 is shared and inbound
connections do not reach you, no matter what the firewall says. Dirin flags
this when the address it learns is in the carrier-grade NAT range
(`100.64.0.0/10`).

Options:

- Ask the ISP for a real public IPv4 (sometimes a cheap add-on).
- Change the tunnel port to something the network forwards, if you have any
  inbound path at all (some mobile carriers do not).
- Until a relay/DERP-style mode exists (see roadmap), CGNAT without a public
  address means Dirin cannot work from that network.

Also check IPv6: Dirin talks IPv4 only. `Endpoint` is an IPv4 literal.

---

## VPNs and other tunnels on the same machine

Dirin is **not** a VPN service. It does not move your traffic through a third
party and it does not hide you from your ISP. It is a private cable between two
machines you already own, and the other side sees exactly the services you
expose.

**A commercial VPN running at the same time.** NordVPN, ProtonVPN, Mullvad and
similar tools install their own routes, and most of them add a firewall rule
that drops anything that is not their tunnel. Two things break:

- Their kill switch drops Dirin's UDP traffic, so the handshake never arrives.
  Allow UDP `<port>` in that app, or turn the VPN off while you host.
- Their default route swallows the tunnel subnet. With `route_all = yes` on
  your side and a VPN on theirs, packets go to the wrong device.

The safe order is: start Dirin first, check `wg show` shows a handshake, then
turn the other VPN on. If the handshake stops after that, the other app is the
one to configure.

**Another WireGuard tunnel already using `wg0`.** Interface names are global.
If another tool already owns `wg0`, Dirin's apply step rewrites that file. Change
`tunnel.interface` to something unused (`wg7`, `dirin`) in
[Settings reference](#settings-reference) before you press apply.

**The tunnel subnet clashes with a network you use.** The default
`10.8.0.0/24` is a popular choice, and some routers, offices and other VPNs also
use `10.8.0.0/24`. The symptom is "connected, but nothing answers". Pick a subnet
that nothing else on either side uses, for example `10.77.0.0/24`, and send the
person a new bundle afterwards. `host_ip` must stay inside that subnet.

**MTU problems.** If ping works but large transfers stall or SSH hangs after
login, the path MTU is smaller than the tunnel's. Lower `tunnel.mtu` from `1380`
to `1280` on both sides and reconnect. `1280` is the safe floor for IPv4.

---

## Settings reference

The window writes `~/.config/dirin/settings.ini` (or
`$XDG_CONFIG_HOME/dirin/settings.ini`, or `DIRIN_CONFIG_DIR` if set). The file
is plain ini and meant to be editable by hand.

| Section | Key | Default | Meaning |
| --- | --- | --- | --- |
| `tunnel` | `interface` | `wg0` | WireGuard interface and config file name. |
| `tunnel` | `port` | `51820` | UDP listen port; must match the router forward. |
| `tunnel` | `subnet` | `10.8.0.0/24` | Tunnel network. |
| `tunnel` | `host_ip` | `10.8.0.1` | Host address inside the tunnel. |
| `tunnel` | `mtu` | `1380` | MTU for both sides. |
| `tunnel` | `keepalive` | `25` | `PersistentKeepalive` for every guest. |
| `access` | `share_lan` | `yes` | Give the guests the whole home LAN, not just this host. |
| `access` | `route_all` | `no` | Send a guest's entire internet traffic through the host. |
| `access` | `dns` | *(empty)* | DNS server pushed to the guests; empty means "do not touch". |
| `host` | `enabled` | `no` | The hosting switch. Off means the tunnel is down. |
| `watch` | `interval` | `60` | Seconds between public-IP checks (minimum 15). |
| `peer` | `name` | *(empty)* | Your own name, shown to the people you invite. |
| `messenger` | `enabled` | `yes` | Run the built-in chat on the tunnel. |
| `messenger` | `port` | `51821` | Chat TCP port, bound to the tunnel address only. |
| `ui` | `language` | `en` | Interface language, `en` or `fa`. |

Each guest gets their own address from the `subnet`, starting at `.2` and
skipped if it is already taken. There is no fixed `peer_ip` any more: that key
from older versions is read once and turned into the first person in the list.

Secrets are **not** in `settings.ini`:

- `~/.config/dirin/state.json` — both key pairs, last endpoint (0600).
- `~/.config/dirin/secrets.ini` — optional router password (0600).
- `~/.config/dirin/<interface>.conf` and `peer.conf` — generated copies.
- `~/.config/dirin/dirin.log` — private log, keys redacted.

---

## FAQ

**Do I need an account or a server somewhere?**
No. There is no Dirin service. The only third parties involved are public
echo services used to learn your IP address.

**Can I connect two friends at once?**
Yes. Every person in the People page gets their own key, their own tunnel
address and their own bundle. Adding or removing one does not touch the others,
and the switch next to the name turns one person off without deleting them.

**My friend's IP changed. What now?**
The host is the side that accepts connections; the guest dials. If *your*
public IP changed, the watcher updates the bundles — send the new one to
whoever needs it. If a guest's own IP changed, nothing on your side needs to
change: WireGuard remembers the last seen endpoint and accepts the new one. A
guest can also paste a new share code to move to a new endpoint.

**Does `route_all = yes` make me a VPN provider?**
It routes a guest's internet traffic through your connection. That is a real
cost and a real legal consideration in some places. It is off by default and
you can leave it off per person by not enabling it.

**Why does the tunnel go down after a reboot?**
`wg-quick@<interface>` is enabled by the apply step; the watcher timer repairs
it within a minute. If both are missing, re-run apply. Remember that hosting is
off by default after a restart only if you turned the switch off yourself.

**Why does the GUI ask for a password every time?**
The root step is what writes `/etc/wireguard` and reloads the firewall. pkexec
caches the authorization for a while; a password-less rule is left to the
administrator on purpose.

**Is the share code a secret?**
No. It contains only the endpoint and a MAC that proves it came from someone
holding your public key. Never share `state.json`, the per-person `.conf` files
or the zip with anyone but that person.

**Does it work on macOS or phones?**
Either side can be Linux or Windows today. A guest on macOS or a phone works
too, because the config is standard WireGuard: import `dirin-<name>.conf` and
the tunnel comes up. Only the bundled helper scripts are Windows and Linux.

**Is the chat stored anywhere?**
No. Messages live in memory on the two machines and disappear when the window
closes. Nothing is written to disk and nothing goes through a server.

**How do I start over with new keys?**
Delete `~/.config/dirin/state.json` (the window generates new keys), then apply
and deliver new bundles. Every old bundle stops working.

---

## Project layout

```
dirin/
  dirin/
    __init__.py    name, tagline, version
    paths.py       config dir, secret-safe writes, redaction
    keys.py        WireGuard keypair generation (wg or pure Python)
    wgconf.py      the .conf dialect reader/writer
    sharecode.py   D1 address codes and D2 whole-profile codes
    netinfo.py     public IP by majority vote, CGNAT check, peer handshake
    settings.py    settings.ini + secrets.ini
    state.py       key pairs, endpoint, generated configs
    hostops.py     root side: config, firewall, forwarding, service, watcher
    engine.py      snapshot / apply / bundle, shared by GUI and watcher
    ini.py         comment-preserving ini helper
    ui.py          bilingual GTK4/libadwaita window (host and guest tabs)
  host/
    dirin-root.py  the only process that runs as root (probe|fix)
    dirin-watch.py public-IP watcher, oneshot or --loop
  packaging/
    dirin-watch.service, dirin-watch.timer   systemd units with @DIRIN_DIR@ / @DIRIN_USER@
    build-deb.sh                             builds dist/dirin_<version>_amd64.deb
    windows/                                 NSIS script, icon and notes for the Windows installer
    build-windows-installer.sh               builds dist/setup.exe with NSIS (native or Wine)
  client/          sources copied into the Windows bundle
  tests/           pytest suite
    d2/                                      D2 fixtures, generator and PowerShell round-trip check
  dist/            generated bundles (git-ignored)
```

---

## Roadmap

These are planned, not implemented:

- Router automation (port forward and DHCP reservation from the app). Settings
  keys exist for it, no module does the work yet.
- Automatic re-delivery of a changed endpoint: today a new bundle has to be
  sent by hand, or the guest pastes the new share code.
- A relay/DERP-style fallback for CGNAT networks.
- A native macOS and Android client; the standard `.conf` works there today,
  but the helper scripts do not.

---

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Copyright (c) 2026 PersianBear Studio.

This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It comes with no warranty, to the extent permitted by law.

