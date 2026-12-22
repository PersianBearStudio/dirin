"""The workflow both the window and the background watcher use.

Nothing here touches Tk. Every function returns plain data, so the watcher can
run headless and the window can run the same code on a thread.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

from . import netinfo, paths, sharecode
from .i18n import t
from .settings import Settings
from .state import State

Logger = Callable[[str], None]


def _noop(_: str) -> None:
    return None


class RootUnavailable(RuntimeError):
    """No way to run the root helper without a human in front of the screen."""


# ---------------------------------------------------------------------- plan
def plan_for(settings: Settings, state: State, lan_cidr: str) -> dict:
    return {
        "interface": settings.interface,
        "port": settings.port,
        "host_cidr": settings.host_cidr,
        "host_private": state.host_private,
        "peer_public": state.peer_public,
        "peer_ip": settings.peer_ip,
        "peer_name": settings.peer_name,
        "mtu": settings.mtu,
        "share_lan": settings.share_lan,
        "route_all": settings.route_all,
        "lan_cidr": lan_cidr or "192.168.1.0/24",
    }


# ---------------------------------------------------------------- root helper
@dataclass
class RootResult:
    returncode: int
    payload: dict
    log: list[str]

    @property
    def ok(self) -> bool:
        return self.returncode == 0 and bool(self.payload.get("ok"))

    @property
    def error(self) -> str:
        return str(self.payload.get("error") or (self.log[-1] if self.log else "failed"))


def _has_polkit_agent() -> bool:
    try:
        res = subprocess.run(
            ["pgrep", "-f", "polkit.*agent"], capture_output=True, timeout=5
        )
        return res.returncode == 0 and bool(res.stdout.strip())
    except (OSError, subprocess.SubprocessError):
        return False


_METHOD: str | None = None


def escalation_method() -> str:
    """`root`, `pkexec` or `sudo` when it can really work, else ''."""
    global _METHOD
    if _METHOD is not None:
        return _METHOD
    if os.geteuid() == 0:
        _METHOD = "root"
    elif shutil.which("pkexec") and _has_polkit_agent():
        _METHOD = "pkexec"
    elif shutil.which("sudo"):
        _METHOD = "sudo"
    else:
        _METHOD = ""
    return _METHOD


def run_root(
    action: str,
    plan: dict,
    password: str | None = None,
    on_log: Logger | None = None,
) -> RootResult:
    """Run `host/dirin-root.py <action> <plan-file>` and parse its output."""
    helper = paths.ROOT_HELPER
    if not helper.is_file():
        raise RootUnavailable(f"the root helper is missing: {helper}")
    method = escalation_method()
    if method == "":
        raise RootUnavailable(t("Neither pkexec nor sudo is available"))

    fd, plan_path = tempfile.mkstemp(prefix="dirin-plan-", suffix=".json")
    os.close(fd)
    try:
        Path(plan_path).write_text(json.dumps(plan), encoding="utf-8")
        os.chmod(plan_path, 0o600)
        base = [sys.executable or "python3", str(helper), action, plan_path]
        if method == "root":
            argv, stdin = base, None
        elif method == "pkexec":
            argv, stdin = ["pkexec", *base], None
        else:
            if password is None:
                raise RootUnavailable(t("A sudo password is required"))
            argv, stdin = ["sudo", "-S", "-p", "", *base], password + "\n"

        try:
            proc = subprocess.run(
                argv,
                input=stdin,
                capture_output=True,
                text=True,
                timeout=600,
                cwd=str(paths.PROJECT_DIR),
            )
        except subprocess.SubprocessError as exc:
            raise RootUnavailable(str(exc)) from exc

        payload: dict = {}
        lines: list[str] = []
        for line in (proc.stdout or "").splitlines():
            if line.startswith("@@JSON@@"):
                try:
                    payload = json.loads(line[len("@@JSON@@") :])
                except ValueError:
                    payload = {}
            elif line.startswith("@@LOG@@"):
                text = line[len("@@LOG@@") :]
                lines.append(text)
                if on_log:
                    on_log(text)
            elif line.strip():
                lines.append(line)
        for line in (proc.stderr or "").splitlines():
            if line.strip():
                lines.append(line)
                if on_log:
                    on_log(line)
        if proc.returncode != 0 and not payload:
            payload = {"ok": False, "error": (lines[-1] if lines else "root step failed")}
        return RootResult(returncode=proc.returncode, payload=payload, log=lines)
    finally:
        try:
            os.unlink(plan_path)
        except OSError:
            pass


# ------------------------------------------------------------------- reading
@dataclass
class Snapshot:
    """Everything the window needs to draw itself."""

    local: netinfo.LocalNet = field(default_factory=netinfo.LocalNet)
    public: netinfo.PublicAddress = field(default_factory=netinfo.PublicAddress)
    lan_cidr: str = ""
    cgnat: bool = False
    tunnel_up: bool = False
    peer_online: bool = False
    peer_seen: int | None = None
    code: str = ""
    root: dict = field(default_factory=dict)
    root_error: str = ""
    endpoint_changed: bool = False


def public_ip(iface: str = "") -> netinfo.PublicAddress:
    return netinfo.public_address(iface)


def refresh_endpoint(settings: Settings, state: State, log: Logger = _noop) -> bool:
    """Check the public IP and remember it when it moved."""
    local = netinfo.local_net()
    result = public_ip(local.iface)
    if not result.ip:
        log(t("Public IP not found: {reason}").format(reason=result.error))
        return False
    if result.error:
        log(t("Warning: {reason} ({votes})").format(reason=result.error, votes=result.votes))
    if state.note_endpoint(result.ip):
        state.save()
        log(t("Public IP changed: {ip}").format(ip=result.ip))
        return True
    return False


def snapshot(
    settings: Settings,
    state: State,
    log: Logger = _noop,
    want_root: bool = True,
    password: str | None = None,
) -> Snapshot:
    snap = Snapshot()
    snap.local = netinfo.local_net()
    snap.lan_cidr = settings.lan_cidr
    snap.public = public_ip(snap.local.iface)
    if snap.public.ip:
        snap.cgnat = netinfo.is_private_wan(snap.public.ip)

    if state.endpoint and snap.public.ip and state.endpoint != snap.public.ip:
        snap.endpoint_changed = True
        if snap.public.error:
            snap.public.ip = state.endpoint
        else:
            state.note_endpoint(snap.public.ip)
            state.save()
    elif not state.endpoint and snap.public.ip:
        state.note_endpoint(snap.public.ip)
        state.save()

    host = state.endpoint or snap.public.ip
    if host:
        try:
            snap.code = sharecode.encode(host, settings.port, state.host_public)
        except sharecode.ShareCodeError as exc:
            log(t("Could not build the share code: {reason}").format(reason=exc))

    snap.tunnel_up = netinfo.tunnel_running(settings.interface)
    for peer in netinfo.peer_handshake(settings.interface):
        if peer["public_key"] == state.peer_public:
            snap.peer_seen = peer["seconds_ago"]
            snap.peer_online = peer["seconds_ago"] is not None and peer["seconds_ago"] < 180

    if want_root and escalation_method():
        try:
            result = run_root("probe", plan_for(settings, state, snap.lan_cidr))
            if result.payload.get("ok"):
                snap.root = result.payload.get("probe") or {}
            else:
                snap.root_error = result.error
        except RootUnavailable as exc:
            snap.root_error = str(exc)
    else:
        snap.root_error = "not requested"
    return snap


# --------------------------------------------------------------------- apply
@dataclass
class ApplyResult:
    ok: bool = True
    error: str = ""
    steps: list[dict] = field(default_factory=list)
    changed: bool = False
    code: str = ""
    bundle: Path | None = None


def apply(
    settings: Settings,
    state: State,
    log: Logger = _noop,
    password: str | None = None,
    build_bundle: bool = True,
) -> ApplyResult:
    """Write the config, fix the firewall and service, refresh the peer file."""
    result = ApplyResult()
    lan_cidr = settings.lan_cidr
    settings.save()
    state.save()

    if escalation_method():
        try:
            root = run_root(
                "fix", plan_for(settings, state, lan_cidr), password=password, on_log=log
            )
        except RootUnavailable as exc:
            result.ok = False
            result.error = str(exc)
            log(t("No root access: {reason}").format(reason=exc))
            root = None
        if root is not None:
            result.ok = result.ok and root.ok
            result.steps = root.payload.get("steps") or []
            result.changed = bool(root.payload.get("changed"))
            if not root.ok:
                result.error = result.error or root.error
    else:
        result.ok = False
        result.error = t("No way to run as root on this system")
        log(result.error)

    host_path, peer_path = state.write_configs(settings)
    log(t("Host config: {path}").format(path=host_path))
    log(t("Friend config: {path}").format(path=peer_path))

    if state.endpoint:
        try:
            result.code = sharecode.encode(state.endpoint, settings.port, state.host_public)
        except sharecode.ShareCodeError as exc:
            log(t("Could not create the code: {reason}").format(reason=exc))

    if build_bundle and state.endpoint:
        try:
            result.bundle = build_client_bundle(settings, state, log=log)
        except (OSError, ValueError) as exc:
            log(t("Building the Windows package failed: {reason}").format(reason=exc))
    return result


def change_endpoint(
    settings: Settings, state: State, new_ip: str, log: Logger = _noop
) -> str:
    """Force a different public address (e.g. the router reports another one)."""
    if new_ip == state.endpoint:
        return state.peer_conf_text(settings)
    state.note_endpoint(new_ip)
    state.save()
    state.write_configs(settings)
    log(t("Endpoint set by hand to {ip}").format(ip=new_ip))
    return state.peer_conf_text(settings)


# -------------------------------------------------------------------- bundle
def build_client_bundle(
    settings: Settings, state: State, log: Logger = _noop
) -> Path:
    """Create `dist/Dirin-Client/` and its zip, ready to hand over."""
    if not state.endpoint:
        raise ValueError(t("There is no public IP yet"))
    paths.ensure_config_dir()
    out = paths.CLIENT_DIR
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True, exist_ok=True)

    (out / "dirin.conf").write_text(
        state.peer_conf_text(settings), encoding="utf-8"
    )
    for name in ("Dirin-Client.ps1", "Dirin-Client.bat", "README-fa.txt"):
        source = paths.PROJECT_DIR / "client" / name
        if source.is_file():
            shutil.copy2(source, out / name)

    (out / "share-code.txt").write_text(
        sharecode.encode(state.endpoint, settings.port, state.host_public) + "\n",
        encoding="utf-8",
    )

    zip_path = paths.CLIENT_ZIP
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for item in sorted(out.rglob("*")):
            zf.write(item, item.relative_to(out.parent))
    log(t("The friend package is ready: {path}").format(path=zip_path))
    return zip_path


def open_folder(path: Path) -> bool:
    for candidate in ("xdg-open", "gio"):
        if shutil.which(candidate):
            cmd = [candidate, "open" if candidate == "gio" else str(path)]
            try:
                subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                return True
            except OSError:
                continue
    return False
