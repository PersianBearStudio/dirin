"""The privileged side: install the config, start the service, open the paths.

This module is imported by `host/dirin-root.py`, the only process that ever
runs as root. Everything here is idempotent: a second run reports "nothing to
do" instead of rewriting files or restarting services, because the watcher may
call it every minute.

Firewall: this machine runs firewalld. ufw is not used even when installed.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from .i18n import t

WG_DIR = Path("/etc/wireguard")
SYSCTL_FILE = Path("/etc/sysctl.d/99-dirin.conf")
UNIT_NAME = "dirin-watch.service"

LOG_PREFIX = "@@LOG@@"
JSON_PREFIX = "@@JSON@@"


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
    peer_line = f"# {plan.get('peer_name', 'peer')}"
    return (
        "[Interface]\n"
        "# Managed by Dirin. Local edits are overwritten.\n"
        f"Address = {plan['host_cidr']}\n"
        f"ListenPort = {plan['port']}\n"
        f"MTU = {plan['mtu']}\n"
        f"PrivateKey = {plan['host_private']}\n"
        "\n"
        "[Peer]\n"
        f"{peer_line}\n"
        f"PublicKey = {plan['peer_public']}\n"
        f"AllowedIPs = {plan['peer_ip']}/32\n"
    )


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


def _firewall_state(plan: dict) -> tuple[str, bool, bool]:
    """(manager, ttl allowed, forwarding allowed) for the wireguard port."""
    port = str(plan.get("port", 51820))
    if shutil.which("firewall-cmd"):
        rc, _ = run(["firewall-cmd", "--state"], timeout=15)
        if rc == 0:
            rc, out = run(["firewall-cmd", "--zone=public", "--query-port", f"{port}/udp"], timeout=15)
            ttl = rc == 0 or "yes" in out
            rc, _ = run(
                ["firewall-cmd", "--query-forward", "--zone=wg-lan"],
                timeout=15,
            )
            forwarded = rc == 0
            if not forwarded:
                # A rich rule or a forward-port entry also counts.
                _rc, rules = run(["firewall-cmd", "--zone=public", "--list-forward-ports"], timeout=15)
                forwarded = f"{port}" in rules
            return "firewalld", ttl, forwarded
    if shutil.which("ufw"):
        rc, out = run(["ufw", "status"], timeout=15)
        if rc == 0 and "Status: active" in out:
            return "ufw", f"{port}/udp" in out and "ALLOW" in out, False
    return "", False, False


def probe(plan: dict) -> Probe:
    result = Probe(root=os.geteuid() == 0)
    iface = plan.get("interface", "wg0")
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
def fix(plan: dict) -> list[Step]:
    steps: list[Step] = []
    iface = plan.get("interface", "wg0")
    port = str(plan.get("port", 51820))
    service = f"wg-quick@{iface}"
    config = WG_DIR / f"{iface}.conf"

    # 1. packages ---------------------------------------------------------
    if not (shutil.which("wg") and shutil.which("wg-quick")):
        log("installing wireguard ...")
        rc, out = run(["apt-get", "install", "-y", "wireguard", "wireguard-tools"], timeout=300)
        steps.append(
            Step("packages", rc == 0, out.strip().splitlines()[-1] if out.strip() else "", rc == 0)
        )
        if rc != 0:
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
        SYSCTL_FILE.write_text(
            "# Dirin: route traffic between the tunnel and the LAN\n"
            "net.ipv4.ip_forward = 1\n",
            encoding="utf-8",
        )
        run(["sysctl", "--system"], timeout=30)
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
    steps.append(_watcher())

    return steps


def _firewall(plan: dict, iface: str, port: str) -> list[Step]:
    steps: list[Step] = []
    share_lan = bool(plan.get("share_lan"))
    route_all = bool(plan.get("route_all"))

    if shutil.which("firewall-cmd") and run(["firewall-cmd", "--state"], timeout=15)[0] == 0:
        # The tunnel gets its own zone so forwarded traffic can be allowed
        # without widening the public zone.
        run(["firewall-cmd", "--permanent", "--new-zone=dirin", "--set-target=default"], timeout=20)
        run(
            [
                "firewall-cmd", "--permanent", "--zone=dirin",
                "--add-interface", iface,
            ],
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

        # Services on this machine (localhost sites), reached through the tunnel.
        run(
            [
                "firewall-cmd", "--permanent", "--zone=dirin", "--add-port", "80/tcp",
            ],
            timeout=20,
        )
        run(
            [
                "firewall-cmd", "--permanent", "--zone=dirin", "--add-port", "443/tcp",
            ],
            timeout=20,
        )

        if share_lan:
            # The other person may reach the whole home LAN, not only this box.
            run(
                [
                    "firewall-cmd", "--permanent", "--zone=dirin",
                    "--add-rich-rule",
                    f"rule family=ipv4 source address={plan['peer_ip']}/32 "
                    f"destination address={plan['lan_cidr']} accept",
                ],
                timeout=20,
            )
            rc, _ = run(
                ["firewall-cmd", "--permanent", "--zone=public", "--query-masquerade"],
                timeout=20,
            )
            if rc != 0:
                run(
                    ["firewall-cmd", "--permanent", "--zone=public", "--add-masquerade"],
                    timeout=20,
                )
                changed = True
            steps.append(
                Step("lan-access", True, t("The whole home network is reachable"), changed)
            )

        if route_all:
            # The other person's internet traffic leaves through this machine.
            rc, _ = run(
                [
                    "firewall-cmd", "--permanent", "--zone=public", "--query-masquerade",
                ],
                timeout=20,
            )
            if rc != 0:
                run(
                    ["firewall-cmd", "--permanent", "--zone=public", "--add-masquerade"],
                    timeout=20,
                )
                changed = True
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

    # No firewalld: fall back to plain nft/iptables only if nothing manages it.
    steps.append(Step("firewall", True, t("No known firewall manager found; skipped"), False))
    return steps


def _watcher() -> Step:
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
        t("Background IP watching ") + (enabled_note or (t("refreshed") if changed else t("is active"))),
        changed,
    )
