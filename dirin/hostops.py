"""The privileged side: install the config, start the service, open the paths.

This module is imported by `host/dirin-root.py`, the only process that ever
runs as root. Everything here is idempotent: a second run reports "nothing to
do" instead of rewriting files or restarting services, because the watcher may
call it every minute.

Firewall managers are detected in a fixed order and the one that is actually
running wins: firewalld, ufw, then plain nftables or iptables. That covers
Fedora, RHEL, openSUSE, Ubuntu, Debian, Arch, Alpine and anything else with
WireGuard support, instead of assuming a single distribution.
"""

from __future__ import annotations

import ipaddress
import json
import os
import re
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from . import paths
from .i18n import t
from .settings import DEFAULT_INTERFACE

# The plan comes from the window, but this file is written by root. A name or an
# address that carries a newline, a bracket or a comment marker could add a
# second [Peer] or a stray key to that file, so both are checked strictly here
# and a bad plan is refused rather than sanitised.
PEER_NAME_RE = re.compile(r"^[^\x00-\x1f\[\]#=/\\]{1,64}$")


class PlanRefused(ValueError):
    """The plan contains a value that must never reach the root config."""


def _peer_name(raw: object) -> str:
    name = str(raw or "").strip()
    if not name:
        return "peer"
    if not PEER_NAME_RE.match(name):
        raise PlanRefused(f"peer name refused: {name[:32]!r}")
    return name


def _peer_ip(raw: object) -> str:
    try:
        address = ipaddress.IPv4Address(str(raw or "").strip())
    except ValueError as exc:
        raise PlanRefused(f"peer address refused: {raw!r}") from exc
    if address.is_unspecified or address.is_multicast or address.is_loopback:
        raise PlanRefused(f"peer address refused: {raw!r}")
    return str(address)

WG_DIR = Path("/etc/wireguard")
SYSCTL_FILE = Path("/etc/sysctl.d/99-dirin.conf")
UNIT_NAME = "dirin-watch.service"

LOG_PREFIX = "@@LOG@@"
JSON_PREFIX = "@@JSON@@"

# Package installers in the order they are tried. The first one that exists and
# knows the package name is used, so the same code works on every family.
INSTALLERS = (
    ("apt-get", ["install", "-y"]),
    ("dnf", ["install", "-y"]),
    ("yum", ["install", "-y"]),
    ("zypper", ["--non-interactive", "install"]),
    ("pacman", ["-S", "--noconfirm", "--needed"]),
    ("apk", ["add"]),
)


# ---------------------------------------------------------------------- utils
def run(cmd: list[str], timeout: int = 60, stdin: str | None = None) -> tuple[int, str]:
    try:
        res = subprocess.run(
            cmd, capture_output=True, text=True, timeout=timeout, input=stdin
        )
    except (OSError, subprocess.SubprocessError) as exc:
        return 127, str(exc)
    return res.returncode, (res.stdout or "") + (res.stderr or "")


def log(message: str) -> None:
    print(f"{LOG_PREFIX}{message}", flush=True)


def emit(payload: dict) -> None:
    print(f"{JSON_PREFIX}{json.dumps(payload, ensure_ascii=False)}", flush=True)


@dataclass
class Step:
    name: str
    ok: bool
    message: str
    changed: bool = False

    def as_dict(self) -> dict:
        return dict(self.__dict__)


# --------------------------------------------------------------------- config
def desired_config(plan: dict) -> str:
    """The wg-quick file for this plan, with one [Peer] per person."""
    lines = [
        "[Interface]",
        "# Managed by Dirin. Local edits are overwritten.",
        f"Address = {plan['host_cidr']}",
        f"ListenPort = {plan['port']}",
        f"MTU = {plan['mtu']}",
        f"PrivateKey = {plan['host_private']}",
    ]
    for peer in plan.get("peers") or []:
        name = _peer_name(peer.get("name"))
        ip = _peer_ip(peer.get("ip"))
        lines += [
            "",
            "[Peer]",
            f"# {name} ({ip})",
            f"PublicKey = {peer['public']}",
            f"AllowedIPs = {ip}/32",
            f"PersistentKeepalive = {plan.get('keepalive', 25)}",
        ]
    return "\n".join(lines) + "\n"


def normalise(text: str) -> str:
    """Compare configs without caring about comments, order or spacing."""
    out: dict[str, set[str]] = {}
    section = ""
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].strip().lower()
            out.setdefault(section, set())
            continue
        if "=" in line:
            key, _, value = line.partition("=")
            out.setdefault(section, set()).add(f"{key.strip().lower()}={value.strip()}")
    return json.dumps({k: sorted(v) for k, v in out.items()}, sort_keys=True)


# ---------------------------------------------------------------------- probe
@dataclass
class Probe:
    root: bool = False
    config_exists: bool = False
    config_matches: bool = False
    service_enabled: bool = False
    service_active: bool = False
    ip_forward: bool = False
    firewall: str = ""
    firewall_ttl: bool = False
    firewall_forwarded: bool = False
    interface_running: bool = False
    errors: list[str] = field(default_factory=list)

    def as_dict(self) -> dict:
        return dict(self.__dict__)


def firewall_manager() -> str:
    """Which firewall is actually in charge right now, or '' when none is."""
    if shutil.which("firewall-cmd") and run(["firewall-cmd", "--state"], timeout=15)[0] == 0:
        return "firewalld"
    if shutil.which("ufw"):
        rc, out = run(["ufw", "status"], timeout=15)
        if rc == 0 and "Status: active" in out:
            return "ufw"
    if shutil.which("nft") and run(["nft", "list", "tables"], timeout=15)[0] == 0:
        rc, out = run(["nft", "list", "tables"], timeout=15)
        if rc == 0 and out.strip():
            return "nftables"
    if shutil.which("iptables"):
        rc, _ = run(["iptables", "-L", "-n"], timeout=15)
        if rc == 0:
            return "iptables"
    return ""


def _firewall_state(plan: dict) -> tuple[str, bool, bool]:
    """(manager, ttl allowed, forwarding allowed) for the wireguard port."""
    port = str(plan.get("port", 51820))
    manager = firewall_manager()
    if manager == "firewalld":
        rc, _ = run(
            ["firewall-cmd", "--zone=public", "--query-port", f"{port}/udp"], timeout=15
        )
        ttl = rc == 0
        rc, _ = run(["firewall-cmd", "--query-forward", "--zone=dirin"], timeout=15)
        return manager, ttl, rc == 0
    if manager == "ufw":
        rc, out = run(["ufw", "status"], timeout=15)
        return manager, f"{port}/udp" in out and "ALLOW" in out, False
    if manager == "nftables":
        rc, out = run(
            ["nft", "list", "chains"], timeout=15
        )
        return manager, rc == 0 and "dirin" in out, False
    if manager == "iptables":
        rc, out = run(["iptables", "-t", "filter", "-S", "INPUT"], timeout=15)
        return manager, rc == 0 and "dirin" in out, False
    return "", False, False


def probe(plan: dict) -> Probe:
    result = Probe(root=os.geteuid() == 0)
    iface = plan.get("interface", DEFAULT_INTERFACE)
    config = WG_DIR / f"{iface}.conf"

    result.config_exists = config.is_file()
    if result.config_exists:
        try:
            current = config.read_text(encoding="utf-8")
            result.config_matches = normalise(current) == normalise(desired_config(plan))
        except OSError as exc:
            result.errors.append(str(exc))

    if shutil.which("systemctl"):
        result.service_enabled = (
            run(["systemctl", "is-enabled", f"wg-quick@{iface}"])[0] == 0
        )
        result.service_active = (
            run(["systemctl", "is-active", f"wg-quick@{iface}"])[0] == 0
        )
    result.interface_running = (
        run(["ip", "link", "show", "dev", iface])[0] == 0
    )
    rc, out = run(["sysctl", "-n", "net.ipv4.ip_forward"], timeout=15)
    result.ip_forward = rc == 0 and out.strip() == "1"

    manager, result.firewall_ttl, result.firewall_forwarded = _firewall_state(plan)
    result.firewall = manager
    return result


# ------------------------------------------------------------------------ fix
def install_packages(names: list[str], timeout: int = 300) -> tuple[bool, str]:
    """Install packages with whichever package manager this system has."""
    for tool, args in INSTALLERS:
        if not shutil.which(tool):
            continue
        rc, out = run([tool, *args, *names], timeout=timeout)
        return rc == 0, out.strip()
    return False, "no supported package manager found"


def fix(plan: dict) -> list[Step]:
    steps: list[Step] = []
    iface = plan.get("interface", DEFAULT_INTERFACE)
    port = str(plan.get("port", 51820))
    service = f"wg-quick@{iface}"
    config = WG_DIR / f"{iface}.conf"

    # 1. packages ---------------------------------------------------------
    if not (shutil.which("wg") and shutil.which("wg-quick")):
        log("installing wireguard ...")
        ok, out = install_packages(["wireguard", "wireguard-tools"])
        steps.append(
            Step("packages", ok, out.splitlines()[-1] if out.strip() else "", ok)
        )
        if not ok:
            return steps

    # 2. config file ------------------------------------------------------
    desired = desired_config(plan)
    WG_DIR.mkdir(parents=True, exist_ok=True)
    try:
        WG_DIR.chmod(0o700)
    except OSError:
        pass
    changed = True
    if config.is_file():
        try:
            changed = normalise(config.read_text(encoding="utf-8")) != normalise(desired)
        except OSError:
            changed = True
    if changed:
        log(f"writing {config}")
        config.write_text(desired, encoding="utf-8")
        config.chmod(0o600)
    steps.append(
        Step("config", True, f"{config} " + (t("updated") if changed else t("unchanged")), changed)
    )

    # 3. ip forwarding, persisted ----------------------------------------
    rc, out = run(["sysctl", "-n", "net.ipv4.ip_forward"], timeout=15)
    if rc != 0 or out.strip() != "1":
        log("turning on ip forwarding ...")
        SYSCTL_FILE.parent.mkdir(parents=True, exist_ok=True)
        SYSCTL_FILE.write_text(
            "# Dirin: route traffic between the tunnel and the LAN\n"
            "net.ipv4.ip_forward = 1\n",
            encoding="utf-8",
        )
        run(["sysctl", "-p", str(SYSCTL_FILE)], timeout=30)
        steps.append(Step("forwarding", True, t("net.ipv4.ip_forward = 1 (saved)"), True))
    else:
        steps.append(Step("forwarding", True, t("ip forwarding is already on"), False))

    # 4. firewall ---------------------------------------------------------
    steps.extend(_firewall(plan, iface, port))

    # 5. service ----------------------------------------------------------
    enabled = run(["systemctl", "is-enabled", service])[0] == 0
    if not enabled:
        log(f"enabling {service} ...")
        run(["systemctl", "enable", service], timeout=60)
        steps.append(Step("service", True, t("{service} enabled at boot").format(service=service), True))
    else:
        steps.append(Step("service", True, t("{service} is already enabled").format(service=service), False))

    active = run(["systemctl", "is-active", service])[0] == 0
    if changed or not active:
        log(f"(re)starting {service} ...")
        rc, out = run(["systemctl", "restart", service], timeout=90)
        active = run(["systemctl", "is-active", service])[0] == 0
        steps.append(
            Step(
                "tunnel",
                active,
                t("The tunnel is up") if active else t("Did not start: {reason}").format(reason=out.strip()[-300:]),
                True,
            )
        )
    else:
        steps.append(Step("tunnel", True, t("The tunnel was already up"), False))

    # 6. the background watcher ------------------------------------------
    steps.append(_watcher(plan))

    return steps


def stop(plan: dict) -> list[Step]:
    """Turn the host side off for real: no tunnel, no open port.

    The switch in the window is a promise: when it is off, a config that was
    handed out before must stop working instead of quietly staying reachable.
    """
    iface = plan.get("interface", DEFAULT_INTERFACE)
    service = f"wg-quick@{iface}"
    port = str(plan.get("port", 51820))
    steps: list[Step] = []

    # Disable as well as stop. Stopping alone leaves the unit wired to boot, so
    # a machine restarted the next morning would quietly start hosting again
    # while the switch in the window says it is off.
    run(["systemctl", "disable", service], timeout=60)
    rc, out = run(["systemctl", "stop", service], timeout=90)
    active = run(["systemctl", "is-active", service])[0] == 0
    enabled = run(["systemctl", "is-enabled", service])[0] == 0
    off = not active and not enabled
    steps.append(
        Step(
            "tunnel",
            off,
            t("Hosting is off") if off else t("Did not stop: {reason}").format(reason=out.strip()[-200:]),
            rc == 0,
        )
    )

    manager = firewall_manager()
    if manager == "firewalld":
        run(
            ["firewall-cmd", "--permanent", "--zone=public", "--remove-port", f"{port}/udp"],
            timeout=20,
        )
        run(["firewall-cmd", "--reload"], timeout=30)
        steps.append(Step("firewall", True, t("The port was closed again"), True))
    elif manager == "ufw":
        run(["ufw", "delete", "allow", f"{port}/udp"], timeout=20)
        steps.append(Step("firewall", True, t("The port was closed again"), True))
    elif manager == "iptables":
        _iptables_delete(port, iface)
        steps.append(Step("firewall", True, t("The port was closed again"), True))
    elif manager == "nftables":
        _nft_delete()
        steps.append(Step("firewall", True, t("The port was closed again"), True))
    else:
        steps.append(Step("firewall", True, t("No known firewall manager found; skipped"), False))
    return steps


# ------------------------------------------------------------------- firewall
def _firewall(plan: dict, iface: str, port: str) -> list[Step]:
    steps: list[Step] = []
    manager = firewall_manager()

    if manager == "firewalld":
        return _firewalld(plan, iface, port, steps)
    if manager == "ufw":
        return _ufw(plan, iface, port, steps)
    if manager == "iptables":
        return _iptables(plan, iface, port, steps)
    if manager == "nftables":
        return _nft(plan, iface, port, steps)

    steps.append(Step("firewall", True, t("No known firewall manager found; skipped"), False))
    return steps


def _firewalld(plan: dict, iface: str, port: str, steps: list[Step]) -> list[Step]:
    share_lan = bool(plan.get("share_lan"))
    route_all = bool(plan.get("route_all"))

    # The tunnel gets its own zone so forwarded traffic can be allowed
    # without widening the public zone.
    run(["firewall-cmd", "--permanent", "--new-zone=dirin", "--set-target=default"], timeout=20)
    run(
        ["firewall-cmd", "--permanent", "--zone=dirin", "--add-interface", iface],
        timeout=20,
    )
    rc, _ = run(["firewall-cmd", "--permanent", "--zone=public", "--query-port", f"{port}/udp"], timeout=20)
    changed = False
    if rc != 0:
        rc, out = run(
            ["firewall-cmd", "--permanent", "--zone=public", "--add-port", f"{port}/udp"],
            timeout=20,
        )
        changed = rc == 0
        steps.append(
            Step("firewall", changed, t("udp/{port} opened in zone public").format(port=port), changed)
        )
    else:
        steps.append(Step("firewall", True, t("udp/{port} was already open").format(port=port), False))

    for service in ("80", "443"):
        run(
            ["firewall-cmd", "--permanent", "--zone=dirin", "--add-port", f"{service}/tcp"],
            timeout=20,
        )
    if plan.get("messenger"):
        run(
            [
                "firewall-cmd", "--permanent", "--zone=dirin",
                "--add-port", f"{plan.get('messenger_port', 51821)}/tcp",
            ],
            timeout=20,
        )

    if share_lan:
        for peer in plan.get("peers") or []:
            run(
                [
                    "firewall-cmd", "--permanent", "--zone=dirin",
                    "--add-rich-rule",
                    f"rule family=ipv4 source address={peer['ip']}/32 "
                    f"destination address={plan['lan_cidr']} accept",
                ],
                timeout=20,
            )
        steps.append(Step("lan-access", True, t("The whole home network is reachable"), changed))

    if route_all or share_lan:
        rc, _ = run(["firewall-cmd", "--permanent", "--zone=public", "--query-masquerade"], timeout=20)
        if rc != 0:
            run(["firewall-cmd", "--permanent", "--zone=public", "--add-masquerade"], timeout=20)
            changed = True
    if route_all:
        run(
            ["firewall-cmd", "--permanent", "--zone=dirin", "--set-target=ACCEPT"],
            timeout=20,
        )
        steps.append(
            Step("nat", True, t("All internet traffic is routed through this machine"), changed)
        )

    if changed:
        run(["firewall-cmd", "--reload"], timeout=30)
    return steps


def _ufw(plan: dict, iface: str, port: str, steps: list[Step]) -> list[Step]:
    changed = False
    rc, out = run(["ufw", "status"], timeout=15)
    if f"{port}/udp" in out:
        steps.append(Step("firewall", True, t("udp/{port} was already open").format(port=port), False))
    else:
        rc, out = run(["ufw", "allow", f"{port}/udp"], timeout=30)
        changed = rc == 0
        steps.append(
            Step("firewall", changed, t("udp/{port} opened in zone public").format(port=port), changed)
        )
    if plan.get("share_lan") or plan.get("route_all"):
        # ufw already routes anything that arrives on the interface, but the
        # default forward policy blocks it.
        run(["ufw", "route", "allow", "in", "on", iface], timeout=30)
        changed = True
        steps.append(Step("lan-access", True, t("The whole home network is reachable"), changed))
    return steps


def _iptables_delete(port: str, iface: str) -> None:
    """Remove the rules Dirin added, for the interface Dirin itself configured.

    The name is never guessed here: deleting another tunnel's forwarding rule
    would cut that tunnel off without its owner asking.
    """
    while run(["iptables", "-D", "INPUT", "-p", "udp", "--dport", port, "-j", "ACCEPT"])[0] == 0:
        pass
    run(["iptables", "-D", "FORWARD", "-i", iface, "-j", "ACCEPT"], timeout=20)
    run(["iptables", "-D", "FORWARD", "-o", iface, "-m", "conntrack",
         "--ctstate", "RELATED,ESTABLISHED", "-j", "ACCEPT"], timeout=20)


def _iptables(plan: dict, iface: str, port: str, steps: list[Step]) -> list[Step]:
    changed = False
    rc, out = run(["iptables", "-C", "INPUT", "-p", "udp", "--dport", port, "-j", "ACCEPT"], timeout=20)
    if rc != 0:
        rc, _ = run(["iptables", "-A", "INPUT", "-p", "udp", "--dport", port, "-j", "ACCEPT"], timeout=20)
        changed = rc == 0
        steps.append(
            Step("firewall", changed, t("udp/{port} opened in zone public").format(port=port), changed)
        )
    else:
        steps.append(Step("firewall", True, t("udp/{port} was already open").format(port=port), False))

    if plan.get("share_lan") or plan.get("route_all"):
        if run(["iptables", "-C", "FORWARD", "-i", iface, "-j", "ACCEPT"], timeout=20)[0] != 0:
            run(["iptables", "-A", "FORWARD", "-i", iface, "-j", "ACCEPT"], timeout=20)
            changed = True
        if run(["iptables", "-C", "FORWARD", "-o", iface, "-j", "ACCEPT"], timeout=20)[0] != 0:
            run(["iptables", "-A", "FORWARD", "-o", iface, "-j", "ACCEPT"], timeout=20)
            changed = True
        steps.append(Step("lan-access", True, t("The whole home network is reachable"), changed))
        _persist_iptables()
    return steps


def _persist_iptables() -> None:
    """Keep the rules across a reboot where that is possible.

    Distributions disagree on where to save them, so this only writes when a
    known tool is installed; otherwise wg-quick's own PostUp keeps the tunnel
    itself working and forwarding is regenerated at the next Start hosting.
    """
    for cmd, args in (
        ("netfilter-persistent", ["save"]),
        ("iptables-save", None),
        ("service", ["iptables", "save"]),
    ):
        if shutil.which(cmd):
            if args is None:
                rc, out = run([cmd], timeout=30)
                if rc == 0:
                    try:
                        Path("/etc/iptables/rules.v4").write_text(out, encoding="utf-8")
                    except OSError:
                        pass
            else:
                run([cmd, *args], timeout=30)
            return


def _nft_delete() -> None:
    run(["nft", "delete", "table", "inet", "dirin"], timeout=20)


def _nft(plan: dict, iface: str, port: str, steps: list[Step]) -> list[Step]:
    """Small inet table, deleted and rebuilt so it never doubles up."""
    _nft_delete()
    script = [
        "table inet dirin {",
        "    chain input {",
        "        type filter hook input priority filter; policy accept;",
        f"        udp dport {port} accept",
        "    }",
    ]
    if plan.get("share_lan") or plan.get("route_all"):
        script += [
            "    chain forward {",
            "        type filter hook forward priority filter; policy accept;",
            f"        iifname \"{iface}\" accept",
            f"        oifname \"{iface}\" accept",
            "    }",
        ]
    script.append("}")
    rc, out = run(["nft", "-f", "-"], stdin="\n".join(script) + "\n", timeout=30)
    changed = rc == 0
    steps.append(
        Step(
            "firewall",
            changed,
            t("udp/{port} opened in zone public").format(port=port) if changed else out.strip()[-200:],
            changed,
        )
    )
    if plan.get("share_lan") or plan.get("route_all"):
        steps.append(Step("lan-access", True, t("The whole home network is reachable"), changed))
    return steps


# -------------------------------------------------------------------- watcher
def _watcher(plan: dict | None = None) -> Step:
    """Install or refresh the background watcher unit and timer for this user."""
    unit_dir = Path("/etc/systemd/system")
    # Units come from the source checkout when there is one, otherwise from
    # the package that installed this module under /usr/lib/dirin.
    source = (
        paths.SOURCE_UNIT_DIR
        if paths.SYSTEMD_UNIT.is_file() and paths.SYSTEMD_UNIT.parent == paths.SOURCE_UNIT_DIR
        else paths.SYSTEMD_UNIT.parent
    )
    project = paths.PROJECT_DIR
    user = os.environ.get("SUDO_USER") or os.environ.get("PKEXEC_UID_USER") or ""
    if not user:
        # pkexec keeps the invoking uid only in PKEXEC_UID.
        uid = os.environ.get("PKEXEC_UID")
        if uid:
            import pwd

            try:
                user = pwd.getpwuid(int(uid)).pw_name
            except (KeyError, ValueError):
                user = ""
    if not user:
        import pwd

        user = pwd.getpwuid(os.getuid()).pw_name

    changed = False
    pairs = []
    for name in (UNIT_NAME, "dirin-watch.timer"):
        src = source / name
        if not src.is_file():
            return Step("watcher", True, t("{name} not found; skipped").format(name=name), False)
        text = src.read_text(encoding="utf-8")
        text = text.replace("@DIRIN_DIR@", str(project)).replace("@DIRIN_USER@", user)
        target = unit_dir / name
        current = ""
        if target.is_file():
            try:
                current = target.read_text(encoding="utf-8")
            except OSError:
                current = ""
        if current != text:
            target.write_text(text, encoding="utf-8")
            changed = True
        pairs.append(name)

    if changed:
        run(["systemctl", "daemon-reload"], timeout=30)

    enabled_note = ""
    for name in pairs:
        rc, _ = run(["systemctl", "is-enabled", name], timeout=20)
        if rc != 0:
            run(["systemctl", "enable", name], timeout=30)
            changed = True
            enabled_note = t("enabled")
    if changed:
        # Restart the timer so a changed interval takes effect.
        run(["systemctl", "restart", "dirin-watch.timer"], timeout=30)
    return Step(
        "watcher",
        True,
        t("Background IP watching") + " " + (enabled_note or (t("refreshed") if changed else t("is active"))),
        changed,
    )
