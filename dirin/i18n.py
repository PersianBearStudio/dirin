"""Interface strings in English and Persian.

The English text is the source: every label is written in English in the code
and Persian is looked up in `_FA`. That keeps one language in the source, makes
a missing translation obvious (it falls back to English) and needs no build
step, no `.mo` files and no external dependency.

Usage:

    from .i18n import t, n, is_rtl, set_language

    label.set_label(t("Your own network, from anywhere"))
    port_row.set_title(t("UDP port"))
    print(t("Port {port}/udp is open").format(port=n(51820)))

`n()` writes numbers in the digits of the current language: plain Latin for
English, Persian digits for Persian.
"""

from __future__ import annotations

from typing import Final

ENGLISH: Final = "en"
PERSIAN: Final = "fa"

_LANGUAGE: str = ENGLISH

_PERSIAN_DIGITS = str.maketrans("0123456789", "۰۱۲۳۴۵۶۷۸۹")
_LATIN_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789")

# Persian text for every English source string. Missing entries fall back to
# English, so a forgotten line shows up in the window instead of crashing.
_FA: dict[str, str] = {
    # ---- app
    "Dirin": "دیرین",
    "Your own network, from anywhere": "شبکه‌ی خودت، از هر جا",
    "Home network tunnel": "تونل شبکهٔ خانگی",
    "Reach your own home network from anywhere": "شبکهٔ خودت را از هر جا باز کن",
    "No account, no relay server.": "بدون حساب، بدون سرور واسط.",
    "Host": "میزبان",
    "Guest": "مهمان",
    "Share this network": "این شبکه را به اشتراک بگذار",
    "Join a network": "به یک شبکه وصل شو",
    "Settings": "تنظیمات",
    "About Dirin": "دربارهٔ دیرین",
    "Quit": "خروج",
    "Refresh": "بررسی دوباره",
    "Refresh now": "بررسی دوباره",
    "Preferences": "تنظیمات",
    "Language": "زبان",
    "Interface language": "زبان رابط",
    "English": "English",
    "Persian": "فارسی",
    "Restart the window to apply": "برای اعمال، پنجره دوباره باز می‌شود",
    # ---- host status
    "Preparing…": "در حال آماده‌سازی…",
    "Ready to host": "آمادهٔ میزبانی",
    "Everything is ready": "همه چیز آماده است",
    "Hosting is not possible right now": "میزبانی فعلاً ممکن نیست",
    "A few things were not checked": "چند مورد بررسی نشده",
    "Send the share code to your friend": "کد اشتراک را برای دوستت بفرست",
    "Checking…": "در حال بررسی…",
    "The tunnel is up and your friend is connected": "تونل بالاست و دوستت وصل است",
    "The tunnel is up, waiting for your friend": "تونل بالاست، منتظر اتصال دوست",
    "Start hosting": "راه‌اندازی میزبانی",
    "Update settings": "به‌روزرسانی تنظیمات",
    "Stop hosting": "پایان میزبانی",
    "Hosting": "در حال میزبانی",
    "Offline": "خاموش",
    "Public address": "نشانی عمومی",
    "Port": "پورت",
    "Last handshake": "آخرین دست‌دهی",
    "Tunnel": "تونل",
    "Peers": "دوستان",
    "Not connected": "وصل نیست",
    "never": "هرگز",
    # ---- share code
    "Share code": "کد اشتراک",
    "Send this to your friend": "این را برای دوستت بفرست",
    "Your friend enters it in the Guest tab and connects without any manual setup.": (
        "دوستت این کد را در تب «مهمان» وارد می‌کند و بدون تنظیم دستی وصل می‌شود."
    ),
    "Copy code": "کپی کد",
    "Code copied": "کد کپی شد",
    "Windows bundle": "بستهٔ ویندوز",
    "The Windows package is ready": "بستهٔ ویندوز آماده شد",
    "Building the Windows package failed: {reason}": "ساخت بسته نشد: {reason}",
    "No code yet": "هنوز کدی ساخته نشده",
    "Address not found": "آدرس اینترنت پیدا نشد",
    "Address: {address}    Port: {port}/udp": "آدرس: {address}   پورت: {port}/udp",
    "Also send the dirin.conf file": "فایل dirin.conf را هم بفرست",
    "The code only carries the address. The file carries the keys, so your friend needs both.": (
        "کد فقط آدرس را دارد. کلیدها در فایل است، پس دوستت به هر دو نیاز دارد."
    ),
    # ---- checks
    "Why it might not connect": "چرا ممکن است وصل نشود",
    "Checks": "بررسی‌ها",
    "Tunnel keys": "کلیدهای تونل",
    "are ready": "آماده است",
    "are not created yet": "ساخته نشده‌اند",
    "Press Start hosting once": "یک بار «راه‌اندازی» را بزن",
    "Tunnel is not running": "روشن نیست",
    "Start hosting turns the tunnel on": "«راه‌اندازی» تونل را بالا می‌آورد",
    "Internet address": "آدرس اینترنتی",
    "was not found": "پیدا نشد",
    "Check your internet; without a public IP there is no way in for your friend": (
        "اینترنت را بررسی کن؛ بدون IP عمومی دوستت راهی برای اتصال ندارد"
    ),
    "{ip} belongs to your provider, not to your home": "{ip} متعلق به اپراتور است، نه خانه‌ی تو",
    "This kind of connection (CGNAT) does not allow incoming connections": (
        "این نوع اینترنت (CGNAT) اجازه‌ی اتصال از بیرون نمی‌دهد"
    ),
    " (sources disagree)": " (با اختلاف منابع)",
    "still checking": "در حال بررسی",
    "Port on the router": "پورت روی مودم",
    "not checked yet": "هنوز بررسی نشده",
    "Press “Open the port” below": "دکمه‌ی «باز کردن پورت» را بزن",
    "opened ({method})": "باز شد ({method})",
    "The router refused": "مودم اجازه نداد",
    "See the guide below, or forward the port in the router panel yourself": (
        "راهنمای پایین صفحه را ببین یا خودت در پنل مودم پورت را باز کن"
    ),
    "System firewall": "فایروال سیستم",
    "not checked without administrator access": "بدون دسترسی مدیر بررسی نشد",
    "Start hosting sets it up": "با «راه‌اندازی» تنظیم می‌شود",
    "no firewall manager found": "مدیر فایروال پیدا نشد",
    "{manager}: port is open": "{manager}: پورت باز است",
    "{manager}: port is closed": "{manager}: پورت بسته است",
    "Start hosting opens it": "«راه‌اندازی» آن را باز می‌کند",
    "Home network": "شبکه‌ی خانه",
    "shared with your friend: {cidr}": "برای دوستت باز می‌شود: {cidr}",
    "network address not found": "آدرس شبکه پیدا نشد",
    "Check the Wi-Fi or cable connection": "اتصال وای‌فای یا کابلی را بررسی کن",
    "Run the check once to be sure": "برای اطمینان یک بار بررسی را اجرا کن",
    "Your friend is connected": "دوستت وصل است",
    "The tunnel is up": "تونل بالاست",
    "is up and your friend is connected": "بالاست و دوست وصل است",
    "is up, waiting for your friend": "بالاست، منتظر اتصال دوست",
    "Automatic": "خودکار",
    "{ok} ready, {warn} to check, {bad} blocked": "{ok} آماده، {warn} برای بررسی، {bad} مسدود",
    "{count} seconds ago": "{count} ثانیه پیش",
    "{count} minutes ago": "{count} دقیقه پیش",
    "{count} hours ago": "{count} ساعت پیش",
    "Menu": "منو",
    "Language changed": "زبان عوض شد",
    "Your provider does not allow incoming connections (CGNAT).": (
        "اپراتور اینترنت اجازه‌ی اتصال از بیرون را نمی‌دهد (CGNAT)."
    ),
    "The code only carries the address. The file carries the keys, so your friend needs both.": (
        "کد فقط آدرس را دارد و فایل کلیدها را؛ دوستت به هر دو نیاز دارد."
    ),
    "If your friend says their address changed, paste the new share code here. Nothing else changes.": (
        "اگر دوستت گفت آدرسش عوض شده، کد اشتراک تازه را همین‌جا بزن؛ بقیه‌ی تنظیمات دست نمی‌خورد."
    ),
    "Last handshake: {when}": "آخرین دست‌دهی: {when}",
    "The router {name} has neither UPnP nor NAT-PMP; forward the port by hand": (
        "مودم {name} نه UPnP دارد نه NAT-PMP؛ پورت را دستی باز کن"
    ),
    "General": "عمومی",
    "Choose the dirin.conf file": "فایل ‎dirin.conf‎ را انتخاب کن",
    "Config file": "فایل تنظیمات",
    "All files": "همه‌ی فایل‌ها",
    "The system refused or the VPN settings were rejected. The log below has the exact reason.": (
        "سیستم اجازه نداد یا تنظیمات وی‌پی‌ان پذیرفته نشد. گزارش پایین دلیل دقیق را دارد."
    ),
    "Connected to {endpoint}:{port}.": "به {endpoint}:{port} وصل شدی.",
    "No account, no relay server.": "بدون حساب، بدون سرور واسط.",
    "Open the dirin.conf file first": "اول فایل ‎dirin.conf‎ را باز کن",
    "Enter the new code or address": "کد یا آدرس تازه را وارد کن",
    "The Windows package is ready": "بسته‌ی ویندوز آماده شد",
    "Building the Windows package failed: {reason}": "ساخت بسته نشد: {reason}",
    "The Windows bundle": "بسته‌ی ویندوز",
    "Settings saved": "تنظیمات ذخیره شد",
    # ---- router
    "Router": "مودم",
    "Open the port on the router": "باز کردن پورت روی مودم",
    "If your router supports UPnP or NAT-PMP the port is opened automatically.": (
        "اگر مودم UPnP یا NAT-PMP داشته باشد، پورت خودکار باز می‌شود."
    ),
    "Not checked": "بررسی نشده",
    "Not checked on the router": "روی مودم بررسی نشده",
    "Trying the router…": "در حال تلاش روی مودم…",
    "Open the port automatically": "باز کردن خودکار پورت",
    "Port is open ({method} on {router})": "پورت باز است ({method} روی {router})",
    "Port opened ({method})": "پورت باز شد ({method})",
    "The router did not allow it automatically": "مودم خودکار اجازه نداد",
    "the router": "مودم",
    "Router panel guide": "راهنمای پنل مودم",
    "Open {address} in a browser and sign in.": "در مرورگر {address} را باز کن و وارد شو.",
    "Find the Port Forwarding or Virtual Server page.": "بخش Port Forwarding یا Virtual Server را پیدا کن.",
    "Add a rule: external port {port}, internal port {port}, protocol UDP.": (
        "یک ردیف بساز: پورت خارجی {port}، پورت داخلی {port}، پروتکل UDP."
    ),
    "Point it at {ip}, this computer.": "آدرس داخلی را روی {ip}، همین دستگاه، بگذار.",
    "Save, then press Refresh here.": "ذخیره کن و بعد در این پنجره «بررسی دوباره» را بزن.",
    "The router {name} has neither UPnP nor NAT-PMP; forward the port by hand": (
        "مودم {name} نه UPnP دارد نه NAT-PMP؛ باید پورت را دستی باز کنی"
    ),
    "No network gateway found": "درگاه شبکه پیدا نشد",
    # ---- guest
    "Connection file": "فایل اتصال",
    "1. Connection file": "۱. فایل اتصال",
    "2. New address (optional)": "۲. آدرس تازه (اختیاری)",
    "3. Connect": "۳. اتصال",
    "Open the dirin.conf file": "فایل dirin.conf را باز کن",
    "Your friend sends you a dirin.conf file. It holds every key and the address.": (
        "دوستت یک فایل ‎dirin.conf‎ برایت می‌فرستد. همان فایل همه‌ی کلیدها و آدرس را دارد."
    ),
    "Choose file": "انتخاب فایل",
    "No file chosen": "فایلی انتخاب نشده",
    "Saved profile: {endpoint}": "پروفایل ذخیره‌شده: {endpoint}",
    "This file cannot be used": "این فایل قابل استفاده نیست",
    "The file is ready; press Connect": "این فایل آماده است؛ دکمه‌ی «وصل شو» را بزن",
    "File loaded: {endpoint}:{port}": "فایل خوانده شد: {endpoint}:{port}",
    "Did the address change?": "آدرس عوض شده؟",
    "If your friend says their address changed, paste the new share code here. Nothing else changes.": (
        "اگر دوستت گفت آدرسش تغییر کرده، کد اشتراک تازه را اینجا بزن. تنظیمات دیگر عوض نمی‌شود."
    ),
    "Share code D1-… or IPv4:port": "کد اشتراک ‎D1-…‎ یا ‎IPv4:port‎",
    "Update address": "به‌روزرسانی آدرس",
    "Connect now": "وصل شو",
    "Disconnect": "قطع کردن",
    "Connecting…": "در حال وصل شدن…",
    "Not connected yet": "وصل نیستی",
    "Connected": "متصل",
    "Connected and active": "متصل و فعال",
    "Waiting for the host": "در انتظار پاسخ میزبان",
    "Could not connect": "وصل نشد",
    "Tunnel state": "وضعیت تونل",
    "Connection": "اتصال",
    "The system refused or the VPN settings were rejected. The log below has the exact reason.": (
        "سیستم اجازه نداد یا تنظیمات وی‌پی‌ان پذیرفته نشد. گزارش پایین دلیل دقیق را دارد."
    ),
    "You are connected to {endpoint}": "به {endpoint} وصل هستی",
    "Connected to {endpoint}:{port}.\nServices on your friend's network, like a local site or a game server, now open.": (
        "به {endpoint}:{port} وصل شدی.\nحالا آدرس‌های شبکهٔ دوستت مثل سایت محلی یا سرور بازی باز می‌شوند."
    ),
    "The tunnel was closed": "تونل قطع شد",
    "Bringing the tunnel up…": "بالا آوردن تونل…",
    "Open the dirin.conf file first": "اول فایل dirin.conf را باز کن",
    "Enter the new code or address": "کد یا آدرس تازه را وارد کن",
    "Address set to {endpoint}:{port}": "آدرس روی {endpoint}:{port} گذاشته شد",
    " (the code was valid)": " (کد معتبر بود)",
    # ---- logs
    "Log": "گزارش",
    "Recent events": "آخرین رویدادها",
    "Checking the status…": "بررسی وضعیت…",
    "Starting the tunnel…": "راه‌اندازی تونل…",
    "The tunnel is up": "تونل راه‌اندازی شد",
    "The tunnel did not start": "راه‌اندازی کامل نشد",
    "Error: {reason}": "خطا: {reason}",
    "Settings saved": "تنظیمات ذخیره شد",
    "Show log": "نمایش گزارش",
    # ---- settings
    "Tunnel address": "نشانی تونل",
    "Only change this when it clashes with another network.": (
        "فقط وقتی عوض کن که با شبکه‌ی دیگری تداخل داشته باشد."
    ),
    "UDP port": "پورت UDP",
    "Your friend reaches this port from the internet": "دوستت این پورت را از اینترنت می‌زند",
    "Tunnel network": "شبکه‌ی تونل",
    "Smaller is steadier on weak internet": "کوچک‌تر یعنی پایدارتر روی اینترنت‌های ضعیف",
    "Access": "دسترسی",
    "What your friend can reach": "دوستت به چه چیزی برسد",
    "The whole home network": "کل شبکه‌ی خانه",
    "Local sites and game servers on other devices become reachable": (
        "سایت محلی و سرور بازی روی بقیه‌ی دستگاه‌ها هم دیده می‌شود"
    ),
    "Route all internet through here": "همه‌ی اینترنت از این‌جا بگذرد",
    "Slower and rarely needed": "کندتر است و بیشتر اوقات لازم نیست",
    "Your friend's name": "نام دوستت",
    "Friend": "دوست",
    "Automatic setup": "مدیریت خودکار",
    "Open the port and keep it open without manual work.": (
        "باز کردن پورت و نگه‌داشتن آن بدون کار دستی."
    ),
    "Configure automatically": "خودکار تنظیم کن",
    "Checks the port every time and opens it when needed": (
        "هر بار پورت را بررسی می‌کند و در صورت نیاز باز می‌کند"
    ),
    "Router panel address": "آدرس پنل مودم",
    "Router username": "نام کاربری مودم",
    "Router password (optional)": "رمز مودم (اختیاری)",
    "The password stays on this computer with 0600 permissions": (
        "رمز فقط روی همین رایانه و با دسترسی ۰۶۰۰ نگه داشته می‌شود"
    ),
    "Save": "ذخیره",
    "Cancel": "لغو",
    # ---- module messages
    "Neither pkexec nor sudo is available": "نه pkexec و نه sudo در دسترس نیست",
    "A sudo password is required": "رمز sudo لازم است",
    "Public IP not found: {reason}": "IP عمومی پیدا نشد: {reason}",
    "Warning: {reason} ({votes})": "هشدار: {reason} ({votes})",
    "Public IP changed: {ip}": "IP عمومی تغییر کرد: {ip}",
    "Could not build the share code: {reason}": "ساخت کد اشتراک نشد: {reason}",
    "No root access: {reason}": "دسترسی root نشد: {reason}",
    "Host config: {path}": "کانفیگ میزبان: {path}",
    "Friend config: {path}": "کانفیگ دوست: {path}",
    "No source answered (internet or DNS is unavailable)": (
        "هیچ منبعی جواب نداد (اینترنت یا DNS در دسترس نیست)"
    ),
    "Sources disagreed; the result is not reliable": (
        "منابع با هم اختلاف داشتند؛ نتیجه قابل اعتماد نیست"
    ),
    "This file is incomplete; missing: {names}": (
        "این فایل کامل نیست؛ این‌ها را ندارد: {names}"
    ),
    "The file has no endpoint; enter the host address with a code": (
        "فایل endpoint ندارد؛ آدرس میزبان را با کد وارد کن"
    ),
    "Could not read the file: {reason}": "خواندن فایل ممکن نشد: {reason}",
    "Nothing was entered": "چیزی وارد نشده",
    "wg-quick is not installed; install WireGuard with sudo apt install wireguard": (
        "wg-quick نصب نیست؛ WireGuard را با ‎sudo apt install wireguard‎ نصب کن"
    ),
    "Could not bring the tunnel up: {reason}": "بالا آمدن تونل ممکن نشد: {reason}",
    "The guest tunnel is up": "تونل مهمان بالاست",
    "The guest tunnel came down": "تونل مهمان پایین آمد",
    "The guest tunnel was not running": "تونل مهمان روشن نبود",
    "The router already gave this port to another device": (
        "روتر این پورت را قبلاً به دستگاه دیگری داده است"
    ),
    "The router only accepts a permanent mapping": "روتر فقط نگاشت دائمی می‌پذیرد",
    "The router wants a username for UPnP": "روتر برای UPnP نام کاربری می‌خواهد",
    "The router refused UPnP": "روتر UPnP را قبول نکرد",
    "Port {port}/udp was opened on the router": "پورت {port}/udp روی روتر باز شد",
    "Port {port}/udp was opened on the router (could not confirm)": (
        "پورت {port}/udp روی روتر باز شد (تأیید دوباره ممکن نشد)"
    ),
    "Could not create the code": "کد ساخته نشد",
    "A wrong character was caught: {char}": "یک نویسه اشتباه بود: {char}",
    "The code must start with D1": "کد باید با D1 شروع شود",
    "The code must be 16 characters (it has {count})": "طول کد باید ۱۶ نویسه باشد (الان {count} نویسه است)",
    "The code does not match this tunnel: mistyped or from another machine": (
        "کد با این تونل هم‌خوان نیست: یا اشتباه تایپ شده یا مال سیستم دیگری است"
    ),
    "«{host}» is not a valid IPv4 address": "«{host}» یک IPv4 معتبر نیست",
    "Enter a D1-… code or an IPv4 address (like 188.211.49.34)": (
        "یک کد D1-… یا آدرس IPv4 (مثل 188.211.49.34) وارد کن"
    ),
    "The host public key is needed to build a code": (
        "برای ساخت کد، کلید عمومی میزبان لازم است"
    ),
    "port out of range": "پورت خارج از محدوده است",
}


def set_language(code: str | None) -> str:
    """Pick the interface language. Anything starting with `fa` means Persian."""
    global _LANGUAGE
    value = (code or "").strip().lower()
    _LANGUAGE = PERSIAN if value.startswith("fa") or value in ("فارسی", "persian") else ENGLISH
    return _LANGUAGE


def get_language() -> str:
    return _LANGUAGE


def is_rtl() -> bool:
    return _LANGUAGE == PERSIAN


def t(text: str) -> str:
    """Translate an English source string to the current language."""
    if _LANGUAGE == PERSIAN:
        return _FA.get(text, text)
    return text


def n(value: object) -> str:
    """Write a number in the digits of the current language."""
    text = str(value)
    if _LANGUAGE == PERSIAN:
        return text.translate(_PERSIAN_DIGITS)
    return text.translate(_LATIN_DIGITS)


def direction() -> "object":
    """The Gtk.TextDirection that matches the language, imported lazily."""
    import gi

    gi.require_version("Gtk", "4.0")
    from gi.repository import Gtk

    return Gtk.TextDirection.RTL if is_rtl() else Gtk.TextDirection.LTR


def translated_count() -> int:
    """How many Persian strings are known, handy in tests."""
    return len(_FA)
