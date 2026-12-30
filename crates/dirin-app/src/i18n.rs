#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Fa,
}

impl Lang {
    pub fn is_fa(self) -> bool {
        matches!(self, Lang::Fa)
    }

    pub fn from_setting(value: &str) -> Self {
        if value.trim().eq_ignore_ascii_case("fa") {
            Lang::Fa
        } else {
            Lang::En
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fa => "fa",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Lang::En => Lang::Fa,
            Lang::Fa => Lang::En,
        }
    }
}

/// Inline UI translation: English is the default, Persian is opt-in.
pub fn t(lang: Lang, en: &str, fa: &str) -> String {
    if lang.is_fa() {
        fa.to_string()
    } else {
        en.to_string()
    }
}

pub fn tr_core(lang: Lang, text: &str) -> String {
    if !lang.is_fa() || text.is_empty() {
        return text.to_string();
    }
    let trimmed = text.trim();
    let map: &[(&str, &str)] = &[
        ("Tunnel keys", "کلیدهای تونل"),
        ("are ready", "آماده است"),
        ("are not created yet", "هنوز ساخته نشده"),
        ("Press Start hosting once", "یک بار «شروع میزبانی» را بزن"),
        ("Tunnel", "تونل"),
        (
            "is up and your friend is connected",
            "بالاست و دوستت وصل است",
        ),
        (
            "is up, waiting for your friend",
            "بالاست و منتظر اتصال دوستت است",
        ),
        ("Tunnel is not running", "تونل روشن نیست"),
        (
            "Start hosting turns the tunnel on",
            "با «شروع میزبانی» تونل بالا می‌آید",
        ),
        ("Internet address", "آدرس اینترنتی"),
        ("was not found", "پیدا نشد"),
        (
            "Check your internet; without a public IP there is no way in for your friend",
            "اینترنت را بررسی کن؛ بدون IP عمومی راهی برای اتصال دوستت نیست",
        ),
        (
            "This kind of connection (CGNAT) does not allow incoming connections",
            "این نوع اتصال (CGNAT) اجازهٔ اتصال ورودی نمی‌دهد",
        ),
        ("still checking", "در حال بررسی"),
        ("Port on the router", "پورت روی روتر"),
        ("not checked yet", "هنوز بررسی نشده"),
        ("Press “Open the port” below", "دکمهٔ «باز کردن پورت» را بزن"),
        ("The router refused", "روتر اجازه نداد"),
        (
            "See the guide below, or forward the port in the router panel yourself",
            "راهنمای پایین را ببین یا خودت در پنل روتر پورت را باز کن",
        ),
        ("System firewall", "فایروال سیستم"),
        (
            "not checked without administrator access",
            "بدون دسترسی مدیر بررسی نشده",
        ),
        ("Start hosting sets it up", "با شروع میزبانی تنظیم می‌شود"),
        ("no firewall manager found", "مدیر فایروال پیدا نشد"),
        ("Start hosting opens it", "با شروع میزبانی باز می‌شود"),
        ("Home network", "شبکهٔ خانه"),
        ("network address not found", "آدرس شبکه پیدا نشد"),
        (
            "Check the Wi-Fi or cable connection",
            "اتصال وای‌فای یا کابل را بررسی کن",
        ),
        ("Hosting is not possible right now", "میزبانی فعلاً ممکن نیست"),
        ("A few things were not checked", "چند مورد بررسی نشده"),
        (
            "Run the check once to be sure",
            "برای اطمینان یک بار بررسی را اجرا کن",
        ),
        ("Your friend is connected", "دوستت وصل است"),
        ("The tunnel is up", "تونل بالاست"),
        ("Everything is ready", "همه‌چیز آماده است"),
        (
            "Send the share code to your friend",
            "کد اشتراک را برای دوستت بفرست",
        ),
        ("Preparing…", "در حال آماده‌سازی…"),
        ("Add at least one person first", "اول حداقل یک نفر اضافه کن"),
        (
            "No way to run as root on this system",
            "در این سیستم راهی برای دسترسی مدیر نیست",
        ),
        (
            "Neither pkexec nor sudo is available",
            "نه pkexec و نه sudo در دسترس نیست",
        ),
        ("There is no public IP yet", "هنوز IP عمومی پیدا نشده"),
        ("Public IP not found", "IP عمومی پیدا نشد"),
        (
            "Sources disagreed; the result is not reliable",
            "منابع با هم اختلاف داشتند؛ نتیجه قابل اعتماد نیست",
        ),
        (
            "No source answered (internet or DNS is unavailable)",
            "هیچ منبعی جواب نداد (اینترنت یا DNS در دسترس نیست)",
        ),
        ("The router has no NAT-PMP", "روتر NAT-PMP ندارد"),
        (
            "The router rejected the NAT-PMP request",
            "روتر درخواست NAT-PMP را رد کرد",
        ),
        ("The router refused UPnP", "روتر UPnP را قبول نکرد"),
        (
            "The router wants a username for UPnP",
            "روتر برای UPnP نام کاربری می‌خواهد",
        ),
        (
            "The router already gave this port to another device",
            "روتر این پورت را قبلاً به دستگاه دیگری داده است",
        ),
        (
            "The router only accepts a permanent mapping",
            "روتر فقط نگاشت دائمی می‌پذیرد",
        ),
        (
            "The router mapped this port to a different device",
            "روتر این پورت را به دستگاه دیگری وصل کرده",
        ),
        ("The router gave a different port", "روتر پورت دیگری داد"),
        ("No network gateway found", "درگاه شبکه پیدا نشد"),
        (
            "No free tunnel address left in this subnet",
            "آدرس آزادی در این زیرشبکه نماند",
        ),
        (
            "Paste a D2 code or dirin.conf first",
            "اول یک کد D2 یا فایل dirin.conf را بچسبان",
        ),
        ("Could not read that code", "خواندن آن کد ممکن نشد"),
        (
            "That code only carries the address. Use a D2 code or dirin.conf",
            "این کد فقط آدرس را دارد؛ از کد D2 یا فایل dirin.conf استفاده کن",
        ),
        (
            "The config is missing a key or address",
            "کانفیگ یک کلید یا آدرس کم دارد",
        ),
        (
            "There is no saved guest config yet",
            "هنوز کانفیگ مهمان ذخیره‌شده‌ای نیست",
        ),
        (
            "Enter the new D1/D2 code or address",
            "کد D1/D2 جدید یا آدرس تازه را وارد کن",
        ),
        ("The new address is empty", "آدرس تازه خالی است"),
        (
            "Files are limited to 150 MB",
            "حجم فایل حداکثر ۱۵۰ مگابایت است",
        ),
        ("Only web links can be opened", "فقط لینک‌های وب باز می‌شوند"),
        (
            "The system could not open the link",
            "سیستم نتوانست لینک را باز کند",
        ),
        ("Enter the host address", "آدرس میزبان را وارد کن"),
        (
            "Subnet must look like 10.8.0.0/24",
            "زیرشبکه باید مثل 10.8.0.0/24 باشد",
        ),
        (
            "Host tunnel address must be an IPv4 address",
            "آدرس تونل میزبان باید IPv4 باشد",
        ),
        (
            "Check interval must be a number",
            "فاصلهٔ بررسی باید عدد باشد",
        ),
        ("The administrator helper did not run", "هلپر مدیر اجرا نشد"),
    ];
    for (en, fa) in map {
        if trimmed == *en {
            return (*fa).to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix("belongs to your provider, not to your home") {
        return format!(
            "{} متعلق به ارائه‌دهندهٔ اینترنت است، نه شبکهٔ خانه",
            rest.trim()
        );
    }
    if let Some(rest) = trimmed.strip_prefix("shared with your friend:") {
        return format!("با دوستت به اشتراک گذاشته شده: {}", rest.trim());
    }
    if let Some(rest) = trimmed.strip_prefix("opened (") {
        return format!("باز شد ({})", rest.trim_end_matches(')'));
    }
    if let Some(rest) = trimmed.strip_prefix("no firewall manager found") {
        let _ = rest;
        return "مدیر فایروال پیدا نشد".into();
    }
    if let Some(rest) = trimmed.strip_prefix(": port is open") {
        let _ = rest;
    }
    if let Some(rest) = trimmed.strip_prefix("Could not read the file:") {
        return format!("خواندن فایل ممکن نشد:{}", rest);
    }
    if let Some(rest) = trimmed.strip_prefix("Could not send:") {
        return format!("ارسال نشد:{}", rest);
    }
    if trimmed.ends_with(": port is open") {
        return format!(
            "{}: پورت باز است",
            trimmed.trim_end_matches(": port is open")
        );
    }
    if trimmed.ends_with(": port is closed") {
        return format!(
            "{}: پورت بسته است",
            trimmed.trim_end_matches(": port is closed")
        );
    }
    if trimmed.ends_with(" (sources disagree)") {
        return format!(
            "{} (با اختلاف منابع)",
            trimmed.trim_end_matches(" (sources disagree)")
        );
    }
    text.to_string()
}

pub fn router_reason(lang: Lang, reason: &str) -> String {
    let r = reason.trim();
    if !lang.is_fa() {
        return if r.is_empty() {
            "The router did not answer UPnP or NAT-PMP".into()
        } else {
            r.to_string()
        };
    }
    let lower = r.to_lowercase();
    if lower.contains("neither upnp nor nat-pmp") {
        "این روتر UPnP یا NAT-PMP ندارد".into()
    } else if lower.contains("no network gateway") {
        "درگاه شبکه پیدا نشد".into()
    } else if lower.contains("refused upnp") {
        "روتر درخواست UPnP را قبول نکرد".into()
    } else if lower.contains("username for upnp") {
        "روتر برای UPnP نام کاربری می‌خواهد".into()
    } else if lower.contains("permanent mapping") {
        "روتر فقط نگاشت دائمی می‌پذیرد".into()
    } else if lower.contains("another device") || lower.contains("different device") {
        "این پورت قبلاً به دستگاه دیگری داده شده است".into()
    } else if lower.contains("no nat-pmp") || lower.contains("nat-pmp") {
        "روتر به NAT-PMP جواب نداد".into()
    } else if r.is_empty() {
        "روتر به UPnP/NAT-PMP جواب نداد".into()
    } else {
        format!("روتر بازکردن خودکار پورت را نپذیرفت ({r})")
    }
}

pub fn login_label(lang: Lang, login: &str) -> String {
    match login {
        "basic" => t(lang, "Basic login", "ورود Basic"),
        "form" => t(lang, "Web form login", "ورود با فرم وب"),
        "openwrt" => t(lang, "OpenWrt / LuCI", "OpenWrt / LuCI"),
        "referer_cookie" => t(lang, "Cookie login", "ورود با کوکی"),
        _ => String::new(),
    }
}

pub fn fmt_size(lang: Lang, bytes: u64) -> String {
    if bytes < 1024 {
        return if lang.is_fa() {
            format!("{} بایت", bytes)
        } else {
            format!("{bytes} B")
        };
    }
    if bytes < 1024 * 1024 {
        let v = bytes as f64 / 1024.0;
        return if lang.is_fa() {
            format!("{v:.1} کیلوبایت")
        } else {
            format!("{v:.1} KB")
        };
    }
    let v = bytes as f64 / (1024.0 * 1024.0);
    if lang.is_fa() {
        format!("{v:.1} مگابایت")
    } else {
        format!("{v:.1} MB")
    }
}
