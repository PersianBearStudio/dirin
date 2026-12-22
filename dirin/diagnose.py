"""Why can (or can't) the other person reach this machine?

The window shows one row per check with a plain sentence, so nobody has to read
a log to understand what is missing. The rules are pure data in, data out, so
they can be tested without a network or root.
"""

from __future__ import annotations

from dataclasses import dataclass, field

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
            "پورت روی مودم",
            "هنوز بررسی نشده",
            UNKNOWN,
            "دکمه‌ی «باز کردن پورت» را بزن",
        )
    if info.opened:
        return Check(
            "port",
            "پورت روی مودم",
            f"باز شد ({info.method or 'خودکار'})",
            OK,
        )
    return Check(
        "port",
        "پورت روی مودم",
        info.reason or "مودم اجازه نداد",
        BAD,
        "راهنمای پایین صفحه را ببین یا خودت در پنل مودم پورت را باز کن",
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
                "کلیدهای تونل",
                "ساخته نشده‌اند",
                BAD,
                "یک بار «راه‌اندازی» را بزن",
            )
        )
    else:
        items.append(Check("keys", "کلیدهای تونل", "آماده است", OK))

    if snap.tunnel_up:
        if snap.peer_online:
            items.append(
                Check("tunnel", "تونل", "بالاست و دوست وصل است", OK)
            )
        else:
            items.append(
                Check(
                    "tunnel",
                    "تونل",
                    "بالاست، منتظر اتصال دوست",
                    OK,
                )
            )
    else:
        items.append(
            Check(
                "tunnel",
                "تونل",
                "روشن نیست",
                WARN,
                "«راه‌اندازی» تونل را بالا می‌آورد",
            )
        )

    public = snap.public
    if public.error and not public.ip:
        items.append(
            Check(
                "public",
                "آدرس اینترنتی",
                "پیدا نشد",
                BAD,
                "اینترنت را بررسی کن؛ بدون IP عمومی دوستت راهی برای اتصال ندارد",
            )
        )
    elif snap.cgnat:
        items.append(
            Check(
                "public",
                "آدرس اینترنتی",
                f"{public.ip} متعلق به اپراتور است، نه خانه‌ی تو",
                BAD,
                "این نوع اینترنت (CGNAT) اجازه‌ی اتصال از بیرون نمی‌دهد",
            )
        )
    elif public.ip:
        extra = "" if public.agree >= 2 else " (با اختلاف منابع)"
        items.append(
            Check(
                "public",
                "آدرس اینترنتی",
                public.ip + extra,
                OK if public.agree >= 2 else WARN,
            )
        )
    else:
        items.append(
            Check("public", "آدرس اینترنتی", "در حال بررسی", UNKNOWN)
        )

    items.append(_port_check(info))

    root = snap.root or {}
    if not root:
        items.append(
            Check(
                "firewall",
                "فایروال سیستم",
                "بدون دسترسی مدیر بررسی نشد",
                UNKNOWN,
                "با «راه‌اندازی» تنظیم می‌شود",
            )
        )
    else:
        manager = root.get("firewall") or ""
        ttl = bool(root.get("firewall_ttl"))
        if not manager:
            items.append(
                Check("firewall", "فایروال سیستم", "مدیر فایروال پیدا نشد", WARN)
            )
        elif ttl:
            items.append(
                Check("firewall", "فایروال سیستم", f"{manager}: پورت باز است", OK)
            )
        else:
            items.append(
                Check(
                    "firewall",
                    "فایروال سیستم",
                    f"{manager}: پورت بسته است",
                    WARN,
                    "«راه‌اندازی» آن را باز می‌کند",
                )
            )

    if settings.share_lan:
        if snap.lan_cidr:
            items.append(
                Check(
                    "lan",
                    "شبکه‌ی خانه",
                    f"برای دوستت باز می‌شود: {snap.lan_cidr}",
                    OK,
                )
            )
        else:
            items.append(
                Check(
                    "lan",
                    "شبکه‌ی خانه",
                    "آدرس شبکه پیدا نشد",
                    WARN,
                    "اتصال وای‌فای یا کابلی را بررسی کن",
                )
            )

    order = {BAD: 0, WARN: 1, UNKNOWN: 2, OK: 3}
    return sorted(items, key=lambda item: order.get(item.level, 2))


def headline(items: list[Check]) -> tuple[str, str]:
    """A short state sentence for the top of the window."""
    bad = [c for c in items if c.level == BAD]
    if bad:
        return ("میزبانی فعلاً ممکن نیست", bad[0].detail)
    unknown = [c for c in items if c.level == UNKNOWN]
    if unknown:
        return ("چند مورد بررسی نشده", "برای اطمینان یک بار بررسی را اجرا کن")
    return ("همه چیز آماده است", "کد اشتراک را برای دوستت بفرست")
