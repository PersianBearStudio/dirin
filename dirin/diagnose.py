"""Why can (or can't) the other person reach this machine?

The window shows one row per check with a plain sentence, so nobody has to read
a log to understand what is missing. The rules are pure data in, data out, so
they can be tested without a network or root.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .i18n import n, t

OK = "ok"
WARN = "warn"
BAD = "bad"
UNKNOWN = "unknown"


@dataclass
class Check:
    key: str
    title: str
    detail: str
    level: str = UNKNOWN
    hint: str = ""
    # A stable machine readable state (e.g. "peer_online"), because deciding on
    # the translated detail text breaks as soon as the language changes.
    state: str = ""

    @property
    def ok(self) -> bool:
        return self.level == OK

    def as_dict(self) -> dict:
        return dict(self.__dict__)


@dataclass
class PortInfo:
    """What the router automation managed to do."""

    tried: bool = False
    opened: bool = False
    method: str = ""
    router: str = ""
    reason: str = ""
    detail: str = ""
    steps: list[str] = field(default_factory=list)


def _port_check(info: PortInfo) -> Check:
    if not info.tried:
        return Check(
            "port",
            t("Port on the router"),
            t("not checked yet"),
            UNKNOWN,
            t("Press “Open the port” below"),
        )
    if info.opened:
        return Check(
            "port",
            t("Port on the router"),
            t("opened ({method})").format(method=info.method or t("Automatic")),
            OK,
        )
    return Check(
        "port",
        t("Port on the router"),
        info.reason or t("The router refused"),
        BAD,
        t("See the guide below, or forward the port in the router panel yourself"),
    )


def checks(
    settings,
    state,
    snap,
    port: PortInfo | None = None,
) -> list[Check]:
    """Every reason the tunnel might not work, worst first."""
    items: list[Check] = []
    info = port or PortInfo()

    if not state.complete:
        items.append(
            Check(
                "keys",
                t("Tunnel keys"),
                t("are not created yet"),
                BAD,
                t("Press Start hosting once"),
            )
        )
    else:
        items.append(Check("keys", t("Tunnel keys"), t("are ready"), OK))

    if snap.tunnel_up:
        if snap.peer_online:
            items.append(
                Check(
                    "tunnel",
                    t("Tunnel"),
                    t("is up and your friend is connected"),
                    OK,
                    state="peer_online",
                )
            )
        else:
            items.append(
                Check(
                    "tunnel",
                    t("Tunnel"),
                    t("is up, waiting for your friend"),
                    OK,
                    state="waiting",
                )
            )
    else:
        items.append(
            Check(
                "tunnel",
                t("Tunnel"),
                t("Tunnel is not running"),
                WARN,
                t("Start hosting turns the tunnel on"),
                state="down",
            )
        )

    public = snap.public
    if public.error and not public.ip:
        items.append(
            Check(
                "public",
                t("Internet address"),
                t("was not found"),
                BAD,
                t("Check your internet; without a public IP there is no way in for your friend"),
            )
        )
    elif snap.cgnat:
        items.append(
            Check(
                "public",
                t("Internet address"),
                t("{ip} belongs to your provider, not to your home").format(ip=public.ip),
                BAD,
                t("This kind of connection (CGNAT) does not allow incoming connections"),
            )
        )
    elif public.ip:
        extra = "" if public.agree >= 2 else t(" (sources disagree)")
        items.append(
            Check(
                "public",
                t("Internet address"),
                public.ip + extra,
                OK if public.agree >= 2 else WARN,
            )
        )
    else:
        items.append(Check("public", t("Internet address"), t("still checking"), UNKNOWN))

    items.append(_port_check(info))

    root = snap.root or {}
    if not root:
        items.append(
            Check(
                "firewall",
                t("System firewall"),
                t("not checked without administrator access"),
                UNKNOWN,
                t("Start hosting sets it up"),
            )
        )
    else:
        manager = root.get("firewall") or ""
        ttl = bool(root.get("firewall_ttl"))
        if not manager:
            items.append(
                Check("firewall", t("System firewall"), t("no firewall manager found"), WARN)
            )
        elif ttl:
            items.append(
                Check(
                    "firewall",
                    t("System firewall"),
                    t("{manager}: port is open").format(manager=manager),
                    OK,
                )
            )
        else:
            items.append(
                Check(
                    "firewall",
                    t("System firewall"),
                    t("{manager}: port is closed").format(manager=manager),
                    WARN,
                    t("Start hosting opens it"),
                )
            )

    if settings.share_lan:
        if snap.lan_cidr:
            items.append(
                Check(
                    "lan",
                    t("Home network"),
                    t("shared with your friend: {cidr}").format(cidr=snap.lan_cidr),
                    OK,
                )
            )
        else:
            items.append(
                Check(
                    "lan",
                    t("Home network"),
                    t("network address not found"),
                    WARN,
                    t("Check the Wi-Fi or cable connection"),
                )
            )

    order = {BAD: 0, WARN: 1, UNKNOWN: 2, OK: 3}
    return sorted(items, key=lambda item: order.get(item.level, 2))


def headline(items: list[Check]) -> tuple[str, str]:
    """A short state sentence for the top of the window."""
    bad = [c for c in items if c.level == BAD]
    if bad:
        return (t("Hosting is not possible right now"), bad[0].detail)
    unknown = [c for c in items if c.level == UNKNOWN]
    if unknown:
        return (
            t("A few things were not checked"),
            t("Run the check once to be sure"),
        )
    if not any(c.key == "tunnel" for c in items):
        return (t("Preparing…"), "")
    tunnel = next((c for c in items if c.key == "tunnel"), None)
    if tunnel is not None and tunnel.state == "peer_online":
        return (t("Your friend is connected"), t("The tunnel is up"))
    return (t("Everything is ready"), t("Send the share code to your friend"))


def summary(items: list[Check]) -> tuple[int, int, int]:
    """(ok, warn, bad) counts, used by the status pills."""
    ok = sum(1 for c in items if c.level == OK)
    warn = sum(1 for c in items if c.level == WARN)
    bad = sum(1 for c in items if c.level == BAD)
    return ok, warn, bad


def count_text(ok: int, warn: int, bad: int) -> str:
    return t("{ok} ready, {warn} to check, {bad} blocked").format(
        ok=n(ok), warn=n(warn), bad=n(bad)
    )
