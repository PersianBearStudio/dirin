# Dirin — your own network, from anywhere

Dirin is a small self-hosted app that lets one friend reach services running on
your home machine — a website you are developing, a Minecraft server, an admin
page — over a private WireGuard tunnel.

- **No cloud, no accounts, no relay.** There is no Dirin server anywhere. The
  tunnel goes straight from your machine to theirs.
- **No open ports on your apps.** Only one UDP port is exposed, and that is the
  WireGuard port.
- **One short code** (`D1-XXXX-XXXX-XXXX-XXXX`) carries the endpoint, so nobody
  has to read out an IP and a port over the phone.
- **Persian GUI (GTK 4 + libadwaita)** with two tabs, host and guest, plus a
  small PowerShell/WireGuard client bundle for Windows.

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
8. [Settings reference](#settings-reference)
9. [FAQ](#faq)
10. [Project layout](#project-layout)
11. [Roadmap](#roadmap)
12. [License](#license)
13. [فارسی](#فارسی)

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
3. It opens UDP `<port>` in firewalld, creates a dedicated `dirin` zone for the
   tunnel interface, enables IPv4 forwarding and, when `share_lan` is on, adds
   masquerading plus a rich rule so the peer can reach your whole home LAN.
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
| firewalld | Used when present. The root side does **not** drive ufw. |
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
sudo apt install ./dirin_1.0.0_amd64.deb    # pulls GTK4, libadwaita, WireGuard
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
- firewalld: a `dirin` zone bound to the tunnel interface, UDP `<port>` opened
  in `public`, and masquerading when `share_lan` or `route_all` needs it.
- `wg-quick@<interface>` enabled and (re)started.
- `/etc/systemd/system/dirin-watch.service` and `dirin-watch.timer`, built from
  the templates in `packaging/` (`@DIRIN_DIR@` and `@DIRIN_USER@` replaced).

To undo everything, stop and disable `wg-quick@<interface>`, the watcher units,
then remove the config, the sysctl drop-in and the firewalld zone/port rules.

---

## Client setup (Windows)

The bundle `~/Dirin/Dirin-Client.zip` unpacks to:

```
Dirin-Client/
  dirin.conf        WireGuard config (private key inside)
  share-code.txt    D1-XXXX-... for reference
  Dirin-Client.ps1  helper script (if present in your build)
  Dirin-Client.bat  double-click wrapper (if present in your build)
  README-fa.txt     short Persian instructions (if present in your build)
```

Manual path, always available:

1. Install WireGuard for Windows.
2. Open WireGuard, choose **Import tunnel(s) from file**, pick `dirin.conf`.
3. Activate the tunnel.
4. In `dirin.conf`, `Endpoint` must be `public-ip:51820`. If your friend's
   public IP changed, either import the new bundle or edit that one line and
   reactivate.

Check it works:

```powershell
ping 10.8.0.1
```

If you have the share code but no config yet, the GUI on the host can rebuild
the bundle; the code alone is not a replacement for the `.conf` file.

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

The firewalld `dirin` zone opens TCP 80 and 443 automatically. Other ports are
not opened by Dirin: tunnel traffic to `10.8.0.1` is normally already allowed,
but if you run extra filtering, allow that port in the `dirin` zone yourself.

---

## Firewall and port forwarding

Inbound WireGuard needs **UDP `<port>`** (default `51820`) to arrive at the
host from the internet.

1. **Host firewall** — handled by Dirin's apply step for firewalld. Check:

   ```bash
   firewall-cmd --zone=public --list-ports
   firewall-cmd --zone=dirin --list-all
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
| `tunnel` | `peer_ip` | `10.8.0.2` | Peer address inside the tunnel. |
| `tunnel` | `mtu` | `1380` | MTU for both sides. |
| `tunnel` | `keepalive` | `25` | `PersistentKeepalive` for the peer. |
| `access` | `share_lan` | `yes` | Give the peer the whole home LAN, not just this host. |
| `access` | `route_all` | `no` | Send the peer's entire internet traffic through the host. |
| `access` | `dns` | *(empty)* | DNS server pushed to the peer; empty means "do not touch". |
| `watch` | `interval` | `60` | Seconds between public-IP checks (minimum 15). |
| `peer` | `name` | `دوست` | Label of the peer in the config and the GUI. |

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
The current data model has exactly one peer per host. Multiple peers is on the
roadmap.

**My friend's IP changed. What now?**
The host is the side that accepts connections; the peer dials. If *your*
public IP changed, the watcher updates `dirin.conf` — send the new bundle. If
the peer's own IP changed, nothing on your side needs to change: WireGuard
remembers the last seen endpoint and accepts the new one.

**Does `route_all = yes` make me a VPN provider?**
It routes the peer's internet traffic through your connection. That is a real
cost and a real legal consideration in some places. It is off by default.

**Why does the tunnel go down after a reboot?**
`wg-quick@<interface>` is enabled by the apply step; the watcher timer repairs
it within a minute. If both are missing, re-run apply.

**Why does the GUI ask for a password every time?**
The root step is what writes `/etc/wireguard` and reloads firewalld. pkexec
caches the authorization for a while; a password-less rule is left to the
administrator on purpose.

**Is the share code a secret?**
No. It contains only the endpoint and a MAC that proves it came from someone
holding your public key. Never share `state.json`, `dirin.conf` or the zip.

**Does it work on macOS or phones?**
The host side is Linux only. The peer side is a standard WireGuard config, so
any WireGuard app that accepts a `.conf` works — the bundled scripts target
Windows.

**How do I start over with new keys?**
Delete `~/.config/dirin/state.json` (the window generates new keys), then apply
and deliver a new bundle. The old bundle stops working.

---

## Project layout

```
dirin/
  dirin/
    __init__.py    name, tagline, version
    paths.py       config dir, secret-safe writes, redaction
    keys.py        WireGuard keypair generation (wg or pure Python)
    wgconf.py      the .conf dialect reader/writer
    sharecode.py   D1-XXXX codes: encode, decode, validate
    netinfo.py     public IP by majority vote, CGNAT check, peer handshake
    settings.py    settings.ini + secrets.ini
    state.py       key pairs, endpoint, generated configs
    hostops.py     root side: config, firewall, forwarding, service, watcher
    engine.py      snapshot / apply / bundle, shared by GUI and watcher
    ini.py         comment-preserving ini helper
    ui.py          Persian GTK4/libadwaita window (host and guest tabs)
  host/
    dirin-root.py  the only process that runs as root (probe|fix)
    dirin-watch.py public-IP watcher, oneshot or --loop
  packaging/
    dirin-watch.service, dirin-watch.timer   systemd units with @DIRIN_DIR@ / @DIRIN_USER@
  client/          sources copied into the Windows bundle
  tests/           pytest suite
  dist/            generated bundles (git-ignored)
```

---

## Roadmap

These are planned, not implemented:

- Router automation (port forward and DHCP reservation from the app). Settings
  keys exist for it, no module does the work yet.
- Multiple peers, one config per friend.
- A relay/DERP-style fallback for CGNAT networks.
- A desktop entry (`dirin.desktop`) and packaging into a distro package.
- Automatic re-delivery of a changed endpoint to the peer (a new bundle has to
  be sent by hand today).

---

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Copyright (c) 2026 PersianBear Studio.

This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It comes with no warranty, to the extent permitted by law.

---

<div dir="rtl">

## فارسی

**دیرین** یعنی «شبکه‌ی خودت، از هر جا». یک برنامه‌ی ساده و خودمیزبان که به یک
دوست اجازه می‌دهد به سرویس‌هایی که روی کامپیوتر شما در شبکه‌ی خانه اجرا شده‌اند
دسترسی داشته باشد: یک سایت روی `localhost` که در حال ساختش هستید، یک سرور
مینکرفت، یک پنل مدیریت.

### چه چیزی هست و چه چیزی نیست

- **هیچ سرور واسطی وجود ندارد.** نه حساب کاربری، نه ابر، نه سرویس شخص ثالث.
  تونل مستقیم بین دو دستگاه برقرار می‌شود.
- **هیچ پورتی روی برنامه‌هایتان باز نمی‌شود.** تنها یک پورت UDP و آن هم پورت
  WireGuard است.
- **یک کد کوتاه** به شکل `D1-XXXX-XXXX-XXXX-XXXX` آدرس مقصد را حمل می‌کند،
  پس لازم نیست کسی IP و پورت را تلفنی دیکته کند.
- **رابط گرافیکی فارسی** روی سیستم میزبان؛ سمت دوست فقط یک بسته‌ی کوچک با
  WireGuard و اسکریپت ویندوز است.

این برنامه سرویس VPN نیست و ترافیک شما را از دید اپراتور پنهان نمی‌کند؛ فقط
دو شبکه‌ای را که خودتان دارید به هم وصل می‌کند.

### پیش‌نیازها

- میزبان: لینوکس با systemd، پایتون ۳٫۱۰ به بالا، `python3-tk` برای پنجره،
  `wireguard-tools`، firewalld، و `pkexec` یا `sudo`.
- دوست: ویندوز ۱۰ یا ۱۱ و نسخه‌ی رسمی WireGuard.

### راه‌اندازی میزبان

```bash
cd dirin
python3 -m dirin
```

در پنجره، ابتدا وضعیت بررسی می‌شود، بعد دکمه‌ی اعمال تنظیمات را بزنید. یک بار
رمز root پرسیده می‌شود تا فایل تونل در `/etc/wireguard/` نوشته شود، پورت UDP
در firewalld باز شود، `ip_forward` روشن شود و سرویس
`wg-quick@<interface>` و تایمر پس‌زمینه فعال شوند. در پایان، فایل
`~/Dirin/Dirin-Client.zip` ساخته می‌شود: همان را برای دوستتان بفرستید.

آن zip شامل کلید خصوصی دوست است؛ مثل رمز عبور با آن برخورد کنید.

### راه‌اندازی دوست

1. WireGuard را در ویندوز نصب کنید.
2. از منوی برنامه گزینه‌ی «Import tunnel from file» را بزنید و `dirin.conf`
   داخل بسته را انتخاب کنید.
3. تونل را فعال کنید. برای تست: `ping 10.8.0.1`.

اگر IP عمومی میزبان عوض شد، تایمر پس‌زمینه فایل تازه می‌سازد و باید بسته‌ی
جدید فرستاده شود. اگر تغییر نکند، همان بسته کار می‌کند.

### دسترسی به سرویس مقیم `localhost`

سرویسی که فقط روی `127.0.0.1` گوش می‌دهد از طریق تونل در دسترس نیست. آن را
روی `0.0.0.0` یا روی آدرس تونل (`10.8.0.1`) بالا بیاورید:

```bash
python3 -m http.server 8000 --bind 0.0.0.0
```

بعد دوستتان `http://10.8.0.1:8000/` را باز می‌کند و اگر اشتراک شبکه‌ی خانه
روشن باشد، آدرس‌های `192.168.1.x` هم در دسترس‌اند.

### فایروال و فوروارد پورت

پورت UDP پیش‌فرض `51820` باید از اینترنت به میزبان برسد. باز کردن آن در
firewalld کار برنامه است، اما فوروارد کردن پورت در مودم کار شماست: در صفحه‌ی
مدیریت مودم، UDP/PORT را به IP محلی میزبان هدایت کنید و به میزبان IP ثابت
بدهید.

### محدودیت CGNAT

اگر اپراتور شما را پشت CGNAT گذاشته باشد (آدرس عمومی مشترک و در محدوده‌ی
`100.64.0.0/10`)، ارتباط ورودی به شما نمی‌رسد. برنامه این وضعیت را تشخیص
می‌دهد و هشدار می‌دهد. راه‌حل: گرفتن IP عمومی واقعی از اپراتور، تغییر پورت،
یا در آینده حالت واسط که فعلاً پیاده نشده است.

### سؤال‌های رایج

- **حساب کاربری لازم است؟** نه. هیچ سرویسی از طرف دیرین وجود ندارد.
- **چند دوست؟** فعلاً تونل دقیقاً یک دوست دارد؛ پشتیبانی از چند دوست در
  نقشه‌ی راه است.
- **کد اشتراک رمز است؟** نه. فقط مقصد و یک اثر انگشت دارد. فایل `state.json`
  و `dirin.conf` را در هیچ گروهی نگذارید.
- **از صفر شروع کنم؟** فایل `~/.config/dirin/state.json` را پاک کنید تا کلیدها
  از نو ساخته شوند، بعد تنظیمات را اعمال و بسته‌ی تازه را بفرستید.

### تنظیمات

فایل `~/.config/dirin/settings.ini` قابل ویرایش با دست است. مهم‌ترین کلیدها:
`interface`، `port`، `subnet`، `host_ip`، `peer_ip`، `mtu`، `share_lan`،
`route_all`، `dns` و `interval`. کلیدهای خصوصی در همان پوشه در `state.json`
با دسترسی ۰۶۰۰ نگه‌داری می‌شوند و هرگز داخل این فایل نیستند.

### مجوز

GPL-3.0-or-later. فایل [LICENSE](LICENSE) را ببینید. حق نشر ۲۰۲۶، PersianBear Studio.

این برنامه نرم‌افزار آزاد است: می‌توانی آن را تحت شرایط پروانهٔ عمومی همگانی گنو
(GNU GPL) که بنیاد نرم‌افزار آزاد منتشر کرده، بازتوزیع یا تغییر دهی؛ نسخهٔ ۳ یا
هر نسخهٔ بالاتر. بدون هیچ ضمانتی، تا حدی که قانون اجازه دهد.

</div>
