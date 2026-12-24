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

This file is generated from a single table on purpose: tests/test_core.py checks
that no key repeats and that no `t(...)` call in the program is left without a
Persian entry, which is where the previous hand-edited version drifted.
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
    ' (sources disagree)': ' (با اختلاف منابع)',
    ' (the code was valid)': ' (کد معتبر بود)',
    '1. Connection file': '۱. فایل اتصال',
    '2. New address (optional)': '۲. آدرس تازه (اختیاری)',
    '3. Connect': '۳. اتصال',
    'A few things were not checked': 'چند مورد بررسی نشده',
    'A sudo password is required': 'رمز sudo لازم است',
    'A wrong character was caught: {char}': 'یک نویسه اشتباه بود: {char}',
    'About Dirin': 'دربارهٔ دیرین',
    'Add': 'افزودن',
    'Add a person': 'افزودن فرد',
    'Add a rule: external port {port}, internal port {port}, protocol UDP.': 'یک ردیف بساز: پورت خارجی {port}، پورت داخلی {port}، پروتکل UDP.',
    'Add at least one person first': 'اول حداقل یک نفر اضافه کن',
    'Added {name} at {ip}': '{name} با آدرس {ip} اضافه شد',
    'Address not found': 'آدرس اینترنت پیدا نشد',
    'Address set to {endpoint}:{port}': 'آدرس روی {endpoint}:{port} گذاشته شد',
    'Address: {address}    Port: {port}/udp': 'آدرس: {address}   پورت: {port}/udp',
    'All bundles': 'همهٔ بسته\u200cها',
    'All files': 'همهٔ فایل\u200cها',
    'All internet traffic is routed through this machine': 'همهٔ اینترنت از این دستگاه می\u200cگذرد',
    'Applying the new settings…': 'اعمال تنظیمات تازه…',
    'Automatic': 'خودکار',
    'Automatic setup': 'مدیریت خودکار',
    'Background IP watching': 'پایش پس\u200cزمینهٔ IP',
    'Bringing the tunnel up with the new settings…': 'بالا آوردن تونل با تنظیمات تازه…',
    'Bringing the tunnel up…': 'بالا آوردن تونل…',
    "Build a bundle with only this person's file": 'بسته\u200cای بساز که فقط فایل همین نفر را دارد',
    'Building the package failed: {reason}': 'ساخت بسته نشد: {reason}',
    'Built-in messenger': 'پیام\u200cرسان داخلی',
    'Cancel': 'لغو',
    'Chat': 'گفتگو',
    'Check the Wi-Fi or cable connection': 'اتصال وای\u200cفای یا کابلی را بررسی کن',
    'Check your internet; without a public IP there is no way in for your friend': 'اینترنت را بررسی کن؛ بدون IP عمومی هیچ\u200cکس راهی برای اتصال ندارد',
    'Checking the status…': 'بررسی وضعیت…',
    'Checks': 'بررسی\u200cها',
    'Choose file': 'انتخاب فایل',
    'Choose the dirin.conf file': 'فایل dirin.conf را انتخاب کن',
    'Code copied': 'کد کپی شد',
    'Config file': 'فایل تنظیمات',
    'Config for {name}: {path}': 'کانفیگ {name}: {path}',
    'Configure automatically': 'مدیریت خودکار',
    'Connect now': 'وصل شو',
    'Connected': 'متصل',
    'Connected and active': 'متصل و فعال',
    'Connected to {endpoint}:{port}.': 'به {endpoint}:{port} وصل شدی.',
    'Connecting…': 'در حال وصل شدن…',
    'Connection': 'اتصال',
    'Copy code': 'کپی کد',
    'Could not bring the tunnel up: {reason}': 'بالا آمدن تونل ممکن نشد: {reason}',
    'Could not build the share code: {reason}': 'ساخت کد اشتراک نشد: {reason}',
    'Could not connect': 'وصل نشد',
    'Could not create the code: {reason}': 'ساخت کد ممکن نشد: {reason}',
    'Could not read the file: {reason}': 'خواندن فایل ممکن نشد: {reason}',
    'Did not start: {reason}': 'شروع نشد: {reason}',
    'Did not stop: {reason}': 'متوقف نشد: {reason}',
    'Did the address change?': 'آدرس عوض شده؟',
    'Disabled': 'غیرفعال',
    'Disconnect': 'قطع کردن',
    'Each person gets their own file. Removing one never disturbs the others, and nobody sees who else is here.': 'هر نفر فایل خودش را دارد. حذف یکی به بقیه کاری ندارد و هیچ\u200cکس نمی\u200cفهمد چه کس دیگری اینجاست.',
    'Endpoint set by hand to {ip}': 'آدرس به\u200cصورت دستی روی {ip} گذاشته شد',
    'Enter a D1-… code or an IPv4 address (like 188.211.49.34)': 'یک کد D1-… یا آدرس IPv4 (مثل 188.211.49.34) وارد کن',
    'Enter a name': 'یک نام وارد کن',
    'Enter the new code or address': 'کد یا آدرس تازه را وارد کن',
    'Error: {reason}': 'خطا: {reason}',
    'Everything is ready': 'همه چیز آماده است',
    'File loaded: {endpoint}:{port}': 'فایل خوانده شد: {endpoint}:{port}',
    'Find the Port Forwarding or Virtual Server page.': 'بخش Port Forwarding یا Virtual Server را پیدا کن.',
    'General': 'عمومی',
    'Guest': 'مهمان',
    'Home network': 'شبکهٔ خانه',
    'Host': 'میزبان',
    'Hosting': 'در حال میزبانی',
    'Hosting is not possible right now': 'میزبانی فعلاً ممکن نیست',
    'Hosting is off': 'میزبانی خاموش است',
    'Hosting is on': 'میزبانی روشن است',
    'If the host says their address changed, paste the new share code here. Nothing else changes.': 'اگر میزبان گفت آدرسش عوض شده، کد اشتراک تازه را همین\u200cجا بزن. بقیهٔ تنظیمات دست نمی\u200cخورد.',
    'If your router supports UPnP or NAT-PMP the port is opened automatically.': 'اگر مودم UPnP یا NAT-PMP داشته باشد، پورت خودکار باز می\u200cشود.',
    'Interface language': 'زبان رابط',
    'Internet address': 'آدرس اینترنتی',
    'Language': 'زبان',
    'Language changed': 'زبان عوض شد',
    'Listening on {ip}:{port} inside the tunnel.': 'روی {ip}:{port} داخل تونل گوش می\u200cدهد.',
    'Live connection state is refreshed every few seconds while this page is open.': 'تا وقتی این صفحه باز است، وضعیت اتصال هر چند ثانیه تازه می\u200cشود.',
    'Local sites and game servers on other devices become reachable': 'سایت محلی و سرور بازی روی بقیهٔ دستگاه\u200cها هم دیده می\u200cشود',
    'Log': 'گزارش',
    'Menu': 'منو',
    'Messenger': 'پیام\u200cرسان',
    'Messenger could not listen: {reason}': 'پیام\u200cرسان نتوانست گوش بدهد: {reason}',
    'Messenger is listening on {ip}:{port}': 'پیام\u200cرسان روی {ip}:{port} گوش می\u200cدهد',
    'Neither pkexec nor sudo is available': 'نه pkexec و نه sudo در دسترس نیست',
    'Never connected': 'هرگز وصل نشده',
    'No account, no relay server.': 'بدون حساب، بدون سرور واسط.',
    'No code yet': 'هنوز کدی ساخته نشده',
    'No file chosen': 'فایلی انتخاب نشده',
    'No known firewall manager found; skipped': 'مدیر فایروال شناخته\u200cشده\u200cای پیدا نشد؛ رد شد',
    'No network gateway found': 'درگاه شبکه پیدا نشد',
    'No root access: {reason}': 'دسترسی root نشد: {reason}',
    'No source answered (internet or DNS is unavailable)': 'هیچ منبعی جواب نداد (اینترنت یا DNS در دسترس نیست)',
    'No way to run as root on this system': 'در این سیستم راهی برای اجرا با دسترسی مدیر نیست',
    'Nobody is connected on the tunnel': 'هیچ\u200cکس روی تونل وصل نیست',
    'Nobody yet. Press “Add a person” and send them their file.': 'هنوز کسی نیست. دکمهٔ «افزودن فرد» را بزن و فایلش را برایش بفرست.',
    'Not checked': 'بررسی نشده',
    'Not checked on the router': 'روی مودم بررسی نشده',
    'Not connected': 'وصل نیست',
    'Not connected yet': 'وصل نیستی',
    'Nothing was entered': 'چیزی وارد نشده',
    'Offline': 'خاموش',
    'One config per person': 'برای هر نفر یک کانفیگ',
    'Online': 'آنلاین',
    'Only change this when it clashes with another network.': 'فقط وقتی عوض کن که با شبکهٔ دیگری تداخل داشته باشد.',
    'Only on the tunnel': 'فقط روی تونل',
    'Open People for the file that carries the keys. This code only says where to connect.': 'برای فایلی که کلیدها را دارد به «افراد» برو. این کد فقط می\u200cگوید کجا وصل شود.',
    'Open the dirin.conf file': 'فایل dirin.conf را باز کن',
    'Open the dirin.conf file first': 'اول فایل dirin.conf را باز کن',
    'Open the port and keep it open without manual work.': 'باز کردن پورت و نگه\u200cداشتن آن بدون کار دستی.',
    'Open the port automatically': 'باز کردن خودکار پورت',
    'Open the port on the router': 'باز کردن پورت روی مودم',
    'Open {address} in a browser and sign in.': 'در مرورگر {address} را باز کن و وارد شو.',
    'People': 'افراد',
    'People reach this port from the internet': 'مهمان\u200cها این پورت را از اینترنت می\u200cزنند',
    "Person's name": 'نام فرد',
    'Point it at {ip}, this computer.': 'آدرس داخلی را روی {ip}، همین دستگاه، بگذار.',
    'Port is open ({method} on {router})': 'پورت باز است ({method} روی {router})',
    'Port on the router': 'پورت روی مودم',
    'Port opened ({method})': 'پورت باز شد ({method})',
    'Port {port}/udp was opened on the router': 'پورت {port}/udp روی روتر باز شد',
    'Port {port}/udp was opened on the router (could not confirm)': 'پورت {port}/udp روی روتر باز شد (تأیید دوباره ممکن نشد)',
    'Port {port}/udp was opened with NAT-PMP': 'پورت {port}/udp با NAT-PMP باز شد',
    'Preferences': 'تنظیمات',
    'Preparing…': 'در حال آماده\u200cسازی…',
    'Press Start hosting once': 'یک بار سوئیچ میزبانی را روشن کن',
    'Press “Open the port” below': 'دکمهٔ «باز کردن پورت» را بزن',
    'Public IP changed: {ip}': 'IP عمومی تغییر کرد: {ip}',
    'Public IP not found: {reason}': 'IP عمومی پیدا نشد: {reason}',
    'Quit': 'خروج',
    'Ready': 'آماده',
    'Recent events': 'آخرین رویدادها',
    'Reconnecting the tunnel after the change…': 'اتصال دوبارهٔ تونل بعد از تغییر…',
    'Reconnecting the tunnel for the new person…': 'اتصال دوبارهٔ تونل برای فرد تازه…',
    'Refresh': 'بررسی دوباره',
    'Refresh now': 'بررسی دوباره',
    'Remove': 'حذف',
    'Remove this person': 'این فرد را حذف کن',
    'Remove {name}?': '{name} حذف شود؟',
    'Removed {name}': '{name} حذف شد',
    'Route all internet through here': 'همهٔ اینترنت از این\u200cجا بگذرد',
    'Router': 'مودم',
    'Router panel address': 'آدرس پنل مودم',
    'Router panel guide': 'راهنمای پنل مودم',
    'Router password (optional)': 'رمز مودم (اختیاری)',
    'Router username': 'نام کاربری مودم',
    'Run the check once to be sure': 'برای اطمینان یک بار بررسی را اجرا کن',
    'Save': 'ذخیره',
    'Save, then press Refresh here.': 'ذخیره کن و بعد در این پنجره «بررسی دوباره» را بزن.',
    'Saved profile: {endpoint}': 'پروفایل ذخیره\u200cشده: {endpoint}',
    'See the guide below, or forward the port in the router panel yourself': 'راهنمای پایین صفحه را ببین یا خودت در پنل مودم پورت را باز کن',
    'Send': 'ارسال',
    'Send the share code to your friend': 'کد اشتراک را برای کسی که دعوت کردی بفرست',
    'Send this to the people you invited': 'این را برای کسانی که دعوت کردی بفرست',
    'Send to': 'ارسال به',
    'Settings saved': 'تنظیمات ذخیره شد',
    'Share code': 'کد اشتراک',
    'Share code D1-… or IPv4:port': 'کد اشتراک D1-… یا IPv4:port',
    'Sharing settings': 'تنظیمات اشتراک',
    'Slower and rarely needed': 'کندتر است و بیشتر اوقات لازم نیست',
    'Smaller is steadier on weak internet': 'کوچک\u200cتر یعنی پایدارتر روی اینترنت\u200cهای ضعیف',
    'Someone shares their network with you and sends you a dirin.conf file.': 'کسی شبکه\u200cاش را با تو شریک می\u200cکند و یک فایل dirin.conf برایت می\u200cفرستد.',
    'Sources disagreed; the result is not reliable': 'منابع با هم اختلاف داشتند؛ نتیجه قابل اعتماد نیست',
    'Start hosting opens it': 'روشن کردن میزبانی آن را باز می\u200cکند',
    'Start hosting or connect as a guest; the chat appears with the tunnel.': 'میزبانی را روشن کن یا به\u200cعنوان مهمان وصل شو؛ گفتگو با تونل ظاهر می\u200cشود.',
    'Start hosting sets it up': 'با روشن کردن میزبانی تنظیم می\u200cشود',
    'Start hosting turns the tunnel on': 'سوئیچ میزبانی تونل را بالا می\u200cآورد',
    'Starting the tunnel…': 'راه\u200cاندازی تونل…',
    'Stopping the tunnel…': 'خاموش کردن تونل…',
    'System firewall': 'فایروال سیستم',
    'The chat only listens inside the tunnel.': 'گفتگو فقط داخل تونل گوش می\u200cدهد.',
    'The code does not match this tunnel: mistyped or from another machine': 'کد با این تونل هم\u200cخوان نیست: یا اشتباه تایپ شده یا مال سیستم دیگری است',
    'The code must be 16 characters (it has {count})': 'طول کد باید ۱۶ نویسه باشد (الان {count} نویسه است)',
    'The code could not be built': 'ساخت کد ممکن نشد',
    'The code does not match: mistyped, shortened or from another machine': 'کد هم‌خوان نیست: یا اشتباه تایپ شده، یا ناقص کپی شده، یا مال سیستم دیگری است',
    'The code is incomplete: copy the whole thing without a line break': 'کد ناقص است: همه‌اش را بدون شکستن خط کپی کن',
    'The code is too long; copy it again': 'کد زیادی بلند است؛ دوباره کپی کن',
    'That is not a WireGuard key': 'این کلید WireGuard نیست',
    'This code was made by a different Dirin version': 'این کد با نسخهٔ دیگری از دیرین ساخته شده',
    'This is not a profile code': 'این کد پروفایل نیست',
    'The code must start with D1': 'کد باید با D1 شروع شود',
    'The code only carries the address. You also need the host public key or their config file.': 'کد فقط آدرس را دارد. کلید عمومی میزبان یا فایل کانفیگش هم لازم است.',
    'The file for {name} is ready': 'فایل {name} آماده شد',
    'The file has no endpoint; enter the host address with a code': 'فایل endpoint ندارد؛ آدرس میزبان را با کد وارد کن',
    'The file is ready; press Connect': 'این فایل آماده است؛ دکمهٔ «وصل شو» را بزن',
    'The guest tunnel came down': 'تونل مهمان پایین آمد',
    'The interface name in this file is not allowed': 'نام اینترفیس در این فایل مجاز نیست',
    'The guest tunnel is up': 'تونل مهمان بالاست',
    'The guest tunnel was not running': 'تونل مهمان روشن نبود',
    'The host public key is needed to build a code': 'برای ساخت کد، کلید عمومی میزبان لازم است',
    'The package for {name} is ready: {path}': 'بستهٔ {name} آماده شد: {path}',
    'The package is ready': 'بسته آماده شد',
    'The package is ready: {path}': 'بسته آماده شد: {path}',
    'The password stays on this computer with 0600 permissions': 'رمز فقط روی همین رایانه و با دسترسی ۰۶۰۰ نگه داشته می\u200cشود',
    'The port was closed again': 'پورت دوباره بسته شد',
    'The router already gave this port to another device': 'روتر این پورت را قبلاً به دستگاه دیگری داده است',
    'The router did not allow it automatically': 'مودم خودکار اجازه نداد',
    'The router gave a different port': 'مودم پورت دیگری داد',
    'The router has no NAT-PMP': 'مودم NAT-PMP ندارد',
    'The router only accepts a permanent mapping': 'روتر فقط نگاشت دائمی می\u200cپذیرد',
    'The router refused': 'مودم اجازه نداد',
    'The router refused UPnP': 'روتر UPnP را قبول نکرد',
    'The router rejected the NAT-PMP request': 'مودم درخواست NAT-PMP را رد کرد',
    'The router wants a username for UPnP': 'روتر برای UPnP نام کاربری می\u200cخواهد',
    'The router {name} has neither UPnP nor NAT-PMP; forward the port by hand': 'مودم {name} نه UPnP دارد نه NAT-PMP؛ پورت را دستی باز کن',
    'The system refused or the VPN settings were rejected. The log below has the exact reason.': 'سیستم اجازه نداد یا تنظیمات وی\u200cپی\u200cان پذیرفته نشد. گزارش پایین دلیل دقیق را دارد.',
    'The tunnel did not start': 'راه\u200cاندازی کامل نشد',
    'The tunnel is not up yet': 'تونل هنوز بالا نیست',
    'The tunnel is up': 'تونل بالاست',
    'The tunnel was already up': 'تونل از قبل بالا بود',
    'The tunnel was closed': 'تونل قطع شد',
    'The whole home network': 'کل شبکهٔ خانه',
    'The whole home network is reachable': 'کل شبکهٔ خانه در دسترس است',
    'Their config stops working. The others are not touched.': 'کانفیگ این فرد از کار می\u200cافتد. بقیه دست نمی\u200cخورند.',
    'Their name is only for you; it shows in this list and in the chat.': 'این نام فقط برای خودت است؛ در این فهرست و در گفتگو دیده می\u200cشود.',
    'There is no public IP yet': 'هنوز IP عمومی پیدا نشده',
    'This chat lives inside the tunnel and nowhere else: no relay, no history on disk. It stops the moment the tunnel stops.': 'این گفتگو فقط داخل تونل است: نه سرور واسط، نه تاریخچه روی دیسک. با خاموش شدن تونل تمام می\u200cشود.',
    'This file cannot be used': 'این فایل قابل استفاده نیست',
    'This file is for {name} only.\nPut dirin-{name}.conf next to Dirin-Client and run the client.\nThen press Connect.\n': 'این فایل فقط برای {name} است.\nفایل dirin-{name}.conf را کنار Dirin-Client بگذار و کلاینت را اجرا کن.\nبعد «وصل شو» را بزن.\n',
    'This file is incomplete; missing: {names}': 'این فایل کامل نیست؛ این\u200cها را ندارد: {names}',
    'This kind of connection (CGNAT) does not allow incoming connections': 'این نوع اینترنت (CGNAT) اجازهٔ اتصال از بیرون نمی\u200cدهد',
    'Trying the router…': 'در حال تلاش روی مودم…',
    'Tunnel': 'تونل',
    'Tunnel address': 'نشانی تونل',
    'Tunnel is not running': 'روشن نیست',
    'Tunnel keys': 'کلیدهای تونل',
    'Tunnel network': 'شبکهٔ تونل',
    'Turn access for this person on or off': 'دسترسی این فرد را روشن یا خاموش کن',
    'UDP port': 'پورت UDP',
    'UPnP: router {router}, external IP {ip}': 'UPnP: مودم {router}، IP بیرونی {ip}',
    'Update address': 'به\u200cروزرسانی آدرس',
    'Waiting for the first person to connect': 'منتظر اتصال اولین نفر',
    'Waiting for the host': 'در انتظار پاسخ میزبان',
    'Warning: {reason} ({votes})': 'هشدار: {reason} ({votes})',
    'What people can reach': 'مهمان\u200cها به چه چیزی برسند',
    'When it is off, the tunnel is down and nobody can reach this computer': 'وقتی خاموش است تونل پایین است و هیچ\u200cکس به این رایانه نمی\u200cرسد',
    'Who can reach this computer': 'چه کسی به این رایانه دسترسی دارد',
    'Why it might not connect': 'چرا ممکن است وصل نشود',
    'Write a message…': 'یک پیام بنویس…',
    'You are connected to {endpoint}': 'به {endpoint} وصل هستی',
    'Your friend is connected': 'کسانی که دعوت کردی وصل\u200cاند',
    'Your name': 'نام تو',
    'Your provider does not allow incoming connections (CGNAT).': 'اپراتور اینترنت اجازهٔ اتصال از بیرون را نمی\u200cدهد (CGNAT).',
    'allowed': 'مجاز',
    'are not created yet': 'ساخته نشده\u200cاند',
    'are ready': 'آماده است',
    'blocked': 'مسدود',
    'enabled': 'فعال شد',
    'ip forwarding is already on': 'ارسال بسته بین شبکه\u200cها از قبل روشن است',
    'is active': 'فعال است',
    'is up and your friend is connected': 'بالاست و افراد وصل\u200cاند',
    'is up, waiting for your friend': 'بالاست، منتظر اتصال افراد',
    'me': 'من',
    'net.ipv4.ip_forward = 1 (saved)': 'net.ipv4.ip_forward = 1 (ذخیره شد)',
    'network address not found': 'آدرس شبکه پیدا نشد',
    'no firewall manager found': 'مدیر فایروال پیدا نشد',
    'not checked without administrator access': 'بدون دسترسی مدیر بررسی نشد',
    'not checked yet': 'هنوز بررسی نشده',
    'opened ({method})': 'باز شد ({method})',
    'port out of range': 'پورت خارج از محدوده است',
    'refreshed': 'تازه شد',
    'shared with your friend: {cidr}': 'برای مهمان\u200cها باز می\u200cشود: {cidr}',
    'shared with your friends: {cidr}': 'برای مهمان\u200cها باز می\u200cشود: {cidr}',
    'still checking': 'در حال بررسی',
    'the router': 'مودم',
    'udp/{port} opened in zone public': 'udp/{port} در زون public باز شد',
    'udp/{port} was already open': 'udp/{port} از قبل باز بود',
    'unchanged': 'بدون تغییر',
    'unknown': 'نامشخص',
    'updated': 'به\u200cروز شد',
    'was not found': 'پیدا نشد',
    'wg-quick is not installed; install WireGuard first': 'wg-quick نصب نیست؛ اول WireGuard را نصب کن',
    '{count} hours ago': '{count} ساعت پیش',
    '{count} minutes ago': '{count} دقیقه پیش',
    '{count} of {total} people are online': '{count} از {total} نفر آنلاین\u200cاند',
    '{count} people can reach this computer. Everyone reaches the whole home network because “The whole home network” is on in Preferences.': '{count} نفر می\u200cتوانند به این رایانه برسند. همه کل شبکهٔ خانه را می\u200cبینند چون گزینهٔ «کل شبکهٔ خانه» در تنظیمات روشن است.',
    '{count} seconds ago': '{count} ثانیه پیش',
    '{ip} belongs to your provider, not to your home': '{ip} متعلق به اپراتور است، نه خانهٔ تو',
    '{manager}: port is closed': '{manager}: پورت بسته است',
    '{manager}: port is open': '{manager}: پورت باز است',
    '{name} is now {state}': '{name} حالا {state} است',
    '{name} not found; skipped': '{name} پیدا نشد؛ رد شد',
    '{ok} ready, {warn} to check, {bad} blocked': '{ok} آماده، {warn} برای بررسی، {bad} مسدود',
    '{service} enabled at boot': '{service} هنگام روشن شدن اجرا می\u200cشود',
    '{service} is already enabled': '{service} از قبل فعال است',
    '«{host}» is not a valid IPv4 address': '«{host}» یک IPv4 معتبر نیست',
    '1. The code': '۱. کد',
    'A D2 code starts with D2 and is one long line': 'کد D2 با D2 شروع می\u200cشود و یک خط بلند پیوسته است',
    'Code loaded': 'کد خوانده شد',
    'Code loaded: {endpoint}:{port}': 'کد خوانده شد: {endpoint}:{port}',
    'If someone sent you a dirin.conf file instead, open it here.': 'اگر کسی به\u200cجای کد فایل dirin.conf فرستاده، همین\u200cجا بازش کن.',
    'Or a file': 'یا از فایل',
    'Paste the code you were given': 'کدی را که گرفتی اینجا بچسبان',
    'The code is complete; press Use code': 'کد کامل است؛ دکمهٔ «استفاده از کد» را بزن',
    'The code is ready; press Connect': 'کد آماده است؛ دکمهٔ «وصل شو» را بزن',
    'The code starts with D2. It carries the address and the keys, so Dirin builds the connection here and nothing has to be sent or edited.': 'کد با D2 شروع می\u200cشود. آدرس و کلیدها را با خود دارد، پس Dirin اتصال را همین\u200cجا می\u200cسازد و لازم نیست چیزی فرستاده یا ویرایش شود.',
    'This is a D1 address code. It only says where to connect; use step 2.': 'این کد نشانی D1 است. فقط می\u200cگوید کجا وصل شوی؛ از گام ۲ استفاده کن.',
    'Use code': 'استفاده از کد',
    '\u201c{name}\u201d is not an interface Dirin created. Dirin only touches its own tunnel and never {foreign}.': '«{name}» اینترفیسی نیست که Dirin ساخته باشد. Dirin فقط به تونل خودش دست می\u200cزند و هرگز {foreign} را نه.',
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


def direction():
    """The Gtk.TextDirection that matches the language, imported lazily."""
    import gi

    gi.require_version("Gtk", "4.0")
    from gi.repository import Gtk

    return Gtk.TextDirection.RTL if is_rtl() else Gtk.TextDirection.LTR


def translated_count() -> int:
    """How many Persian strings are known, handy in tests."""
    return len(_FA)
