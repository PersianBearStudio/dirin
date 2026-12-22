"""The Dirin window: GTK 4 + libadwaita, Persian, right to left.

Two modes live side by side in one window:

* **میزبان** (host) - this computer shares its network. It shows the public
  address, the share code and, honestly, every check that could stop the other
  person from connecting.
* **مهمان** (guest) - this computer joins someone else's network with a code.

Nothing slow runs on the main thread: probing and root work happen on a worker
that reports through `GLib.idle_add`, so the window never freezes.
"""

from __future__ import annotations

import threading
import time
from pathlib import Path
from typing import Callable

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, GLib, Gtk, Pango  # noqa: E402

from . import APP_NAME, APP_TAGLINE, __version__, diagnose, engine, guest, netinfo, paths, router
from .settings import Settings
from .state import State

APP_ID = "io.github.PersianBearStudio.Dirin"


def _fa(text: str | int) -> str:
    return str(text).translate(str.maketrans("0123456789", "۰۱۲۳۴۵۶۷۸۹"))


def _ago(seconds: int | None) -> str:
    if seconds is None:
        return "بدون اتصال"
    if seconds < 60:
        return f"{_fa(max(0, seconds))} ثانیه پیش"
    if seconds < 3600:
        return f"{_fa(seconds // 60)} دقیقه پیش"
    return f"{_fa(seconds // 3600)} ساعت پیش"


def _ltr(widget: Gtk.Widget) -> Gtk.Widget:
    widget.set_direction(Gtk.TextDirection.LTR)
    return widget


class Card(Gtk.Box):
    """A titled white block, the unit the whole window is made of."""

    def __init__(self, title: str, subtitle: str = "") -> None:
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        self.add_css_class("card")
        self.set_margin_top(4)
        self.set_margin_bottom(4)
        self.set_margin_start(6)
        self.set_margin_end(6)
        content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        content.set_margin_top(16)
        content.set_margin_bottom(16)
        content.set_margin_start(18)
        content.set_margin_end(18)
        self.append(content)
        self.content = content

        head = Gtk.Label(label=title, xalign=1.0)
        head.add_css_class("heading")
        content.append(head)
        if subtitle:
            sub = Gtk.Label(label=subtitle, xalign=1.0, wrap=True)
            sub.add_css_class("dim-label")
            sub.add_css_class("caption")
            sub.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
            content.append(sub)

    def add(self, widget: Gtk.Widget) -> None:
        self.content.append(widget)


class CheckRow(Gtk.Box):
    """One line of the diagnostic list: dot, title, plain sentence."""

    def __init__(self, item: diagnose.Check) -> None:
        super().__init__(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        dot = Gtk.Label(label="●")
        dot.add_css_class("dirin-dot")
        dot.add_css_class(f"dirin-{item.level}")
        dot.set_valign(Gtk.Align.START)
        dot.set_margin_top(2)
        self.append(dot)

        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        text.set_hexpand(True)
        self.append(text)
        title = Gtk.Label(label=item.title, xalign=1.0)
        title.add_css_class("body")
        text.append(title)
        detail = Gtk.Label(label=item.detail, xalign=1.0, wrap=True)
        detail.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        detail.add_css_class("caption")
        detail.add_css_class("dim-label")
        text.append(detail)
        if item.hint and item.level in (diagnose.BAD, diagnose.WARN):
            hint = Gtk.Label(label=item.hint, xalign=1.0, wrap=True)
            hint.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
            hint.add_css_class("caption")
            hint.add_css_class("dirin-hint")
            text.append(hint)


CSS = b"""
window { background-color: @window_bg_color; }
.card {
  background-color: alpha(currentColor, 0.03);
  border-radius: 18px;
  box-shadow: 0 1px 2px rgba(0,0,0,0.08);
}
.dirin-hero {
  border-radius: 26px;
  padding: 22px;
  background-image: linear-gradient(135deg, #0f766e 0%, #115e59 45%, #0b3b38 100%);
  color: #f1fffc;
}
.dirin-hero .title-1 { color: #ffffff; }
.dirin-hero .dim-label { color: rgba(255,255,255,0.78); }
.dirin-code {
  font-family: "DejaVu Sans Mono", monospace;
  font-size: 20pt;
  font-weight: 700;
  letter-spacing: 2px;
  padding: 14px 10px;
  border-radius: 14px;
  background-color: alpha(currentColor, 0.06);
}
.dirin-dot { font-size: 9pt; }
.dirin-ok { color: #2ec27e; }
.dirin-warn { color: #e5a50a; }
.dirin-bad { color: #e01b24; }
.dirin-unknown { color: #9a9996; }
.dirin-hint { color: #e5a50a; }
.dirin-glue { font-family: "DejaVu Sans Mono", monospace; }
.dirin-guide { padding: 10px; border-radius: 10px; background-color: alpha(currentColor, 0.04); }
"""


class DirinWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        super().__init__(application=app, title=f"{APP_NAME} — {APP_TAGLINE}")
        self.set_default_size(980, 820)
        self.settings = Settings.load()
        self.state = State.load()
        self.snapshot: engine.Snapshot | None = None
        self.port_info = diagnose.PortInfo()
        self.busy = False
        self.guest_profile = guest.load_profile()
        self._host_public: str = self.guest_profile.host_public
        self.imported_text: str = ""

        self._install_css()
        self._build()
        self.refresh()

    # ------------------------------------------------------------------ chrome
    def _install_css(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS)
        display = Gdk.Display.get_default()
        if display:
            Gtk.StyleContext.add_provider_for_display(
                display, provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
            )

    def _build(self) -> None:
        self.toast = Adw.ToastOverlay()
        self.set_content(self.toast)
        self.root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.toast.set_child(self.root_box)

        self.stack = Adw.ViewStack()
        switcher = Adw.ViewSwitcher(stack=self.stack, policy=Adw.ViewSwitcherPolicy.WIDE)
        title = Adw.WindowTitle(title=APP_NAME, subtitle=APP_TAGLINE)
        header = Adw.HeaderBar()
        header.set_title_widget(Gtk.Box())
        header.set_direction(Gtk.TextDirection.RTL)
        header.pack_start(switcher)
        header.pack_end(title)

        menu_button = Gtk.MenuButton(icon_name="open-menu-symbolic")
        menu = Gio.Menu()
        menu.append("تنظیمات", "win.settings")
        menu.append("درباره", "app.about")
        menu_button.set_menu_model(menu)
        header.pack_end(menu_button)

        self.root_box.append(header)
        self.root_box.append(self.stack)
        self.stack.set_hexpand(True)
        self.stack.set_vexpand(True)

        self._build_host()
        self._build_guest()
        self.stack.set_visible_child_name("host")

        about_action = Gio.SimpleAction.new("about", None)
        about_action.connect("activate", self._about)
        self.add_action(about_action)
        settings_action = Gio.SimpleAction.new("settings", None)
        settings_action.connect("activate", self._open_settings)
        self.add_action(settings_action)

    def _about(self, *_args) -> None:
        about = Adw.AboutWindow(
            transient_for=self,
            application_name=APP_NAME,
            application_icon="dirin",
            developer_name="PersianBearStudio",
            version=__version__,
            comments=APP_TAGLINE + "\nبدون حساب، بدون سرور واسط.",
            website="https://github.com/PersianBearStudio",
            license_type=Gtk.License.MIT_X11,
        )
        about.set_direction(Gtk.TextDirection.RTL)
        about.present()

    def _open_settings(self, *_args) -> None:
        """Everything that normally never needs touching, in one place."""
        win = Adw.PreferencesWindow(transient_for=self, modal=True)
        win.set_title("تنظیمات")
        win.set_direction(Gtk.TextDirection.RTL)
        win.set_default_size(560, 620)

        s = self.settings
        changes: dict[str, object] = {}

        tunnel = Adw.PreferencesPage(title="تونل", icon_name="network-vpn-symbolic")

        group = Adw.PreferencesGroup(
            title="نشانی تونل",
            description="فقط وقتی عوض کن که با شبکه‌ی دیگری تداخل داشته باشد.",
        )
        port_row = Adw.SpinRow.new_with_range(1024, 65535, 1)
        port_row.set_title("پورت UDP")
        port_row.set_subtitle("دوستت این پورت را از اینترنت می‌زند")
        port_row.set_value(s.port)
        group.add(port_row)

        subnet_row = Adw.EntryRow()
        subnet_row.set_title("شبکه‌ی تونل")
        subnet_row.set_text(s.subnet)
        group.add(subnet_row)

        mtu_row = Adw.SpinRow.new_with_range(1280, 1500, 10)
        mtu_row.set_title("MTU")
        mtu_row.set_subtitle("کوچک‌تر یعنی پایدارتر روی اینترنت‌های ضعیف")
        mtu_row.set_value(s.mtu)
        group.add(mtu_row)
        tunnel.add(group)

        access = Adw.PreferencesPage(title="دسترسی", icon_name="preferences-system-sharing-symbolic")
        access_group = Adw.PreferencesGroup(title="دوستت به چه چیزی برسد")
        lan_row = Adw.SwitchRow()
        lan_row.set_title("کل شبکه‌ی خانه")
        lan_row.set_subtitle("سایت محلی و سرور بازی روی بقیه‌ی دستگاه‌ها هم دیده می‌شود")
        lan_row.set_active(s.share_lan)
        access_group.add(lan_row)

        all_row = Adw.SwitchRow()
        all_row.set_title("همه‌ی اینترنت از این‌جا بگذرد")
        all_row.set_subtitle("کندتر است و بیشتر اوقات لازم نیست")
        all_row.set_active(s.route_all)
        access_group.add(all_row)

        name_row = Adw.EntryRow()
        name_row.set_title("نام دوستت")
        name_row.set_text(s.peer_name)
        access_group.add(name_row)
        access.add(access_group)

        router_page = Adw.PreferencesPage(title="مودم", icon_name="router-symbolic")
        router_group = Adw.PreferencesGroup(
            title="مدیریت خودکار",
            description="باز کردن پورت و نگه‌داشتن آن بدون کار دستی.",
        )
        auto_row = Adw.SwitchRow()
        auto_row.set_title("خودکار تنظیم کن")
        auto_row.set_subtitle("هر بار پورت را بررسی می‌کند و در صورت نیاز باز می‌کند")
        auto_row.set_active(s.manage_router)
        router_group.add(auto_row)

        addr_row = Adw.EntryRow()
        addr_row.set_title("آدرس پنل مودم")
        addr_row.set_text(s.router_address)
        router_group.add(addr_row)

        user_row = Adw.EntryRow()
        user_row.set_title("نام کاربری مودم")
        user_row.set_text(s.router_username)
        router_group.add(user_row)

        pass_row = Adw.PasswordEntryRow()
        pass_row.set_title("رمز مودم (اختیاری)")
        pass_row.set_text(s.router_password)
        pass_row.set_tooltip_text("رمز فقط روی همین رایانه و با دسترسی ۰۶۰۰ نگه داشته می‌شود")
        router_group.add(pass_row)
        router_page.add(router_group)

        win.add(tunnel)
        win.add(access)
        win.add(router_page)

        apply_button = Gtk.Button(label="ذخیره")
        apply_button.add_css_class("suggested-action")
        apply_button.add_css_class("pill")
        apply_button.set_margin_bottom(12)
        apply_button.set_margin_top(6)
        apply_button.set_halign(Gtk.Align.CENTER)
        page_end = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        page_end.set_halign(Gtk.Align.CENTER)
        page_end.append(apply_button)
        footer = Adw.PreferencesGroup()
        footer.add(page_end)
        router_page.add(footer)

        def save(*_a) -> None:
            s.port = int(port_row.get_value())
            subnet = subnet_row.get_text().strip()
            if subnet:
                s.subnet = subnet
                parts = subnet.split("/")[0].rsplit(".", 1)
                if len(parts) == 2 and parts[1].isdigit():
                    base = parts[0]
                    s.host_ip = f"{base}.1"
                    s.peer_ip = f"{base}.2"
            s.mtu = int(mtu_row.get_value())
            s.share_lan = lan_row.get_active()
            s.route_all = all_row.get_active()
            s.peer_name = name_row.get_text().strip() or "دوست"
            s.manage_router = auto_row.get_active()
            s.router_address = addr_row.get_text().strip() or s.router_address
            s.router_username = user_row.get_text().strip() or s.router_username
            s.router_password = pass_row.get_text()
            s.save()
            changes["saved"] = True
            win.close()
            self._toast("تنظیمات ذخیره شد")
            self.refresh()

        apply_button.connect("clicked", save)
        win.present()


        about = Adw.AboutWindow(
            transient_for=self,
            application_name=APP_NAME,
            application_icon="dirin",
            developer_name="PersianBearStudio",
            version=__version__,
            comments=APP_TAGLINE + "\nبدون حساب، بدون سرور واسط.",
            website="https://github.com/PersianBearStudio",
            license_type=Gtk.License.MIT_X11,
        )
        about.set_direction(Gtk.TextDirection.RTL)
        about.present()

    # -------------------------------------------------------------------- host
    def _build_host(self) -> None:
        page = Adw.PreferencesPage()
        page.add_css_class("dirin-page")
        self.stack.add_titled(page, "host", "میزبان").set_icon_name("network-transmit-receive-symbolic")

        hero = Adw.PreferencesGroup()
        hero.add_css_class("dirin-hero")

        hero_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        hero_box.set_margin_top(8)
        hero_box.set_margin_bottom(8)
        hero.add(hero_box)

        self.hero_title = Gtk.Label(label="در حال آماده‌سازی…", xalign=1.0)
        self.hero_title.add_css_class("title-1")
        self.hero_title.set_direction(Gtk.TextDirection.RTL)
        hero_box.append(self.hero_title)

        self.hero_detail = Gtk.Label(label="", xalign=1.0, wrap=True)
        self.hero_detail.add_css_class("dim-label")
        self.hero_detail.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        hero_box.append(self.hero_detail)

        self.hero_button = Gtk.Button(label="راه‌اندازی")
        self.hero_button.add_css_class("suggested-action")
        self.hero_button.add_css_class("pill")
        self.hero_button.set_halign(Gtk.Align.START)
        self.hero_button.set_margin_top(8)
        self.hero_button.connect("clicked", lambda *_: self.start_host())
        hero_box.append(self.hero_button)
        page.add(hero)

        # Share code card
        code_group = Adw.PreferencesGroup(title="کد اشتراک")
        self.code_card = Card(
            "این را برای دوستت بفرست",
            "دوستت این کد را در تب «مهمان» وارد می‌کند و بدون تنظیم دستی وصل می‌شود.",
        )
        self.code_label = Gtk.Label(label="—", xalign=0.5)
        self.code_label.add_css_class("dirin-code")
        self.code_label.set_selectable(True)
        self.code_label.set_direction(Gtk.TextDirection.LTR)
        self.code_card.add(self.code_label)

        buttons = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8, halign=Gtk.Align.CENTER)
        copy_button = Gtk.Button(label="کپی کد")
        copy_button.add_css_class("pill")
        copy_button.connect("clicked", lambda *_: self._copy_code())
        buttons.append(copy_button)
        self.bundle_button = Gtk.Button(label="ساخت بستهٔ ویندوز")
        self.bundle_button.add_css_class("pill")
        self.bundle_button.connect("clicked", lambda *_: self._open_bundle())
        buttons.append(self.bundle_button)
        self.code_card.add(buttons)

        self.endpoint_label = Gtk.Label(label="", xalign=0.5)
        self.endpoint_label.add_css_class("caption")
        self.endpoint_label.add_css_class("dim-label")
        self.endpoint_label.set_selectable(True)
        self.code_card.add(self.endpoint_label)
        code_group.add(self.code_card)
        page.add(code_group)

        # Diagnostics
        check_group = Adw.PreferencesGroup(title="وضعیت")
        self.checks_card = Card("چرا ممکن است وصل نشود")
        self.checks_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        self.checks_card.add(self.checks_box)
        self.refresh_button = Gtk.Button(label="بررسی دوباره")
        self.refresh_button.add_css_class("pill")
        self.refresh_button.set_halign(Gtk.Align.START)
        self.refresh_button.connect("clicked", lambda *_: self.refresh())
        self.checks_card.add(self.refresh_button)
        check_group.add(self.checks_card)
        page.add(check_group)

        # Router
        router_group = Adw.PreferencesGroup(title="مودم")
        self.router_card = Card(
            "باز کردن پورت روی مودم",
            "اگر مودم UPnP یا NAT-PMP داشته باشد، پورت خودکار باز می‌شود.",
        )
        self.router_status = Gtk.Label(label="بررسی نشده", xalign=1.0, wrap=True)
        self.router_status.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        self.router_card.add(self.router_status)
        open_button = Gtk.Button(label="باز کردن خودکار پورت")
        open_button.add_css_class("pill")
        open_button.set_halign(Gtk.Align.START)
        open_button.connect("clicked", lambda *_: self.open_port())
        self.router_card.add(open_button)
        self.guide = Gtk.Revealer()
        guide_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        guide_box.add_css_class("dirin-guide")
        self.guide_label = Gtk.Label(label="", xalign=1.0, wrap=True)
        self.guide_label.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        guide_box.append(self.guide_label)
        self.guide.set_child(guide_box)
        self.router_card.add(self.guide)
        router_group.add(self.router_card)
        page.add(router_group)

        # Log
        log_group = Adw.PreferencesGroup(title="گزارش")
        log_card = Card("آخرین رویدادها")
        self.log_view = Gtk.TextView(editable=False, cursor_visible=False)
        self.log_view.add_css_class("dirin-glue")
        self.log_view.set_direction(Gtk.TextDirection.RTL)
        self.log_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.log_buffer = self.log_view.get_buffer()
        scroll = Gtk.ScrolledWindow()
        scroll.set_min_content_height(140)
        scroll.set_child(self.log_view)
        log_card.add(scroll)
        log_group.add(log_card)
        page.add(log_group)

    # ------------------------------------------------------------------- guest
    def _build_guest(self) -> None:
        page = Adw.PreferencesPage()
        self.stack.add_titled(page, "guest", "مهمان").set_icon_name("network-receive-symbolic")

        # Step 1: the file from the host. It carries every key, so the guest
        # never has to type or paste anything secret.
        join_group = Adw.PreferencesGroup(title="۱. فایل اتصال")
        card = Card(
            "فایل dirin.conf را باز کن",
            "دوستت یک فایل ‎dirin.conf‎ برایت می‌فرستد. همان فایل همه‌ی کلیدها و آدرس را دارد.",
        )
        self.file_row = Adw.ActionRow(title="فایلی انتخاب نشده")
        self.file_row.add_css_class("property")
        pick_button = Gtk.Button(label="انتخاب فایل")
        pick_button.add_css_class("pill")
        pick_button.add_css_class("suggested-action")
        pick_button.set_valign(Gtk.Align.CENTER)
        pick_button.connect("clicked", lambda *_: self.pick_config())
        self.file_row.add_suffix(pick_button)
        file_wrap = Gtk.ListBox()
        file_wrap.add_css_class("boxed-list")
        file_wrap.append(self.file_row)
        card.add(file_wrap)

        self.imported_info = guest.ImportResult()
        if self.guest_profile.ready:
            self.file_row.set_title(f"پروفایل ذخیره‌شده: {self.guest_profile.endpoint}")
        join_group.add(card)
        page.add(join_group)

        # Step 2: only needed when the host's home IP moved.
        code_group = Adw.PreferencesGroup(title="۲. آدرس تازه (اختیاری)")
        code_card = Card(
            "آدرس عوض شده؟",
            "اگر دوستت گفت آدرسش تغییر کرده، کد اشتراک تازه را اینجا بزن. تنظیمات دیگر عوض نمی‌شود.",
        )
        self.code_entry = Adw.EntryRow()
        self.code_entry.set_title("کد اشتراک ‎D1-…‎ یا ‎IPv4:port‎")
        self.code_entry.set_direction(Gtk.TextDirection.LTR)
        code_wrap = Gtk.ListBox()
        code_wrap.add_css_class("boxed-list")
        code_wrap.append(self.code_entry)
        code_card.add(code_wrap)
        apply_button = Gtk.Button(label="به‌روزرسانی آدرس")
        apply_button.add_css_class("pill")
        apply_button.set_halign(Gtk.Align.START)
        apply_button.set_margin_top(6)
        apply_button.connect("clicked", lambda *_: self.update_address())
        code_card.add(apply_button)
        code_group.add(code_card)
        page.add(code_group)

        # Step 3: go.
        connect_group = Adw.PreferencesGroup(title="۳. اتصال")
        connect_card = Card("وصل شو")
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.join_button = Gtk.Button(label="وصل شو")
        self.join_button.add_css_class("suggested-action")
        self.join_button.add_css_class("pill")
        self.join_button.connect("clicked", lambda *_: self.join_as_guest())
        row.append(self.join_button)
        self.leave_button = Gtk.Button(label="قطع کردن")
        self.leave_button.add_css_class("pill")
        self.leave_button.connect("clicked", lambda *_: self.leave_guest())
        row.append(self.leave_button)
        self.guest_state_label = Gtk.Label(label="وصل نیستی", xalign=1.0)
        self.guest_state_label.add_css_class("dim-label")
        row.append(self.guest_state_label)
        connect_card.add(row)
        connect_group.add(connect_card)
        page.add(connect_group)

        state_group = Adw.PreferencesGroup(title="وضعیت تونل")
        state_card = Card("اتصال")
        self.guest_detail = Gtk.Label(label="", xalign=1.0, wrap=True)
        self.guest_detail.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        state_card.add(self.guest_detail)
        state_group.add(state_card)
        page.add(state_group)

        log_group = Adw.PreferencesGroup(title="گزارش")
        log_card = Card("آخرین رویدادها")
        self.guest_log = Gtk.TextView(editable=False, cursor_visible=False)
        self.guest_log.add_css_class("dirin-glue")
        self.guest_log.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.guest_log_buffer = self.guest_log.get_buffer()
        scroll = Gtk.ScrolledWindow()
        scroll.set_min_content_height(140)
        scroll.set_child(self.guest_log)
        log_card.add(scroll)
        log_group.add(log_card)
        page.add(log_group)

    # ------------------------------------------------------------------- utils
    def _log(self, text: str) -> None:
        if self.busy is False and threading.current_thread() is threading.main_thread():
            self._append(self.log_buffer, text)
        else:
            GLib.idle_add(self._append, self.log_buffer, text)

    def _guest_log_line(self, text: str) -> None:
        GLib.idle_add(self._append, self.guest_log_buffer, text)

    @staticmethod
    def _append(buffer: Gtk.TextBuffer, text: str) -> bool:
        end = buffer.get_end_iter()
        stamp = time.strftime("%H:%M")
        buffer.insert(end, f"{_fa(stamp)}  {text}\n")
        return False

    def _toast(self, text: str) -> None:
        self.toast.add_toast(Adw.Toast(title=text, timeout=3))

    def _background(self, work: Callable[[], None]) -> None:
        def runner() -> None:
            try:
                work()
            except Exception as exc:  # noqa: BLE001 - report, never crash the window
                GLib.idle_add(self._log, f"خطا: {exc}")

        threading.Thread(target=runner, daemon=True).start()

    def _copy_code(self) -> None:
        display = Gdk.Display.get_default()
        if not display:
            return
        text = self.code_label.get_label()
        if not text or text == "—":
            self._toast("هنوز کدی ساخته نشده")
            return
        display.get_clipboard().set(text)
        self._toast("کد کپی شد")

    def _open_bundle(self) -> None:
        def work() -> None:
            try:
                path = engine.build_client_bundle(self.settings, self.state, log=self._log)
                engine.open_folder(path.parent)
                GLib.idle_add(self._toast, "بستهٔ ویندوز آماده شد")
            except (OSError, ValueError) as exc:
                GLib.idle_add(self._log, f"ساخت بسته نشد: {exc}")

        self._background(work)

    # ------------------------------------------------------------------ refresh
    def refresh(self) -> None:
        if self.busy:
            return
        self.busy = True
        self.refresh_button.set_sensitive(False)
        self._log("بررسی وضعیت…")

        def work() -> None:
            snap = engine.snapshot(self.settings, self.state, log=self._log, want_root=True)
            GLib.idle_add(self._apply_snapshot, snap)

        self._background(work)

    def _apply_snapshot(self, snap: engine.Snapshot) -> bool:
        self.snapshot = snap
        self.busy = False
        self.refresh_button.set_sensitive(True)

        items = diagnose.checks(self.settings, self.state, snap, self.port_info)
        title, detail = diagnose.headline(items)
        self.hero_title.set_label(title)
        self.hero_detail.set_label(detail)
        self.hero_button.set_label("راه‌اندازی" if not snap.tunnel_up else "به‌روزرسانی")

        while child := self.checks_box.get_first_child():
            self.checks_box.remove(child)
        for item in items:
            self.checks_box.append(CheckRow(item))

        if snap.code:
            self.code_label.set_label(snap.code)
            self.endpoint_label.set_label(
                f"آدرس: {snap.public.ip or snap.root.get('endpoint', '')}   پورت: {_fa(self.settings.port)}/udp"
            )
        else:
            self.code_label.set_label("—")
            self.endpoint_label.set_label("آدرس اینترنت پیدا نشد")

        if not self.port_info.tried:
            self.router_status.set_label("روی مودم بررسی نشده")
        elif self.port_info.opened:
            self.router_status.set_label(
                f"پورت باز است ({self.port_info.method} روی {self.port_info.router or 'مودم'})"
            )
        else:
            self.router_status.set_label(self.port_info.reason or "مودم خودکار اجازه نداد")
            self._show_guide()
        return False

    # --------------------------------------------------------------------- host
    def start_host(self) -> None:
        if self.busy:
            return
        self.busy = True
        self.hero_button.set_sensitive(False)
        self._log("راه‌اندازی تونل…")

        def work() -> None:
            result = engine.apply(self.settings, self.state, log=self._log)
            GLib.idle_add(self._after_apply, result)

        self._background(work)

    def _after_apply(self, result: engine.ApplyResult) -> bool:
        self.busy = False
        self.hero_button.set_sensitive(True)
        if result.ok:
            self._toast("تونل راه‌اندازی شد")
        else:
            self._toast("راه‌اندازی کامل نشد")
            self._log(result.error)
        self.refresh()
        return False

    def open_port(self) -> None:
        if self.busy:
            return
        self.busy = True
        self.router_status.set_label("در حال تلاش روی مودم…")

        def work() -> None:
            local = netinfo.local_net()
            result = PortResultProxy()
            info = diagnose.PortInfo(tried=True)
            device = router.discover_igd()
            if device:
                opened = router.open_upnp(
                    device, local.ip, self.settings.port, log=self._log
                )
                info.opened = opened.ok
                info.method = "UPnP"
                info.router = opened.router
                info.reason = opened.reason
                info.steps = opened.steps
            elif local.gateway:
                opened = router.open_natpmp(self.settings.port, local.gateway, log=self._log)
                info.opened = opened.ok
                info.method = "NAT-PMP"
                info.router = local.gateway
                info.reason = opened.reason
                info.external = opened.external_ip  # type: ignore[attr-defined]
                if not info.opened:
                    guess = router.probe_router(self.settings.router_address or local.gateway)
                    info.router = guess.brand or guess.model or local.gateway
                    info.reason = (
                        f"مودم {info.router} نه UPnP دارد نه NAT-PMP؛ باید پورت را دستی باز کنی"
                    )
            else:
                info.reason = "درگاه شبکه پیدا نشد"
            GLib.idle_add(self._after_port, info)

        self._background(work)

    def _after_port(self, info: diagnose.PortInfo) -> bool:
        self.busy = False
        self.port_info = info
        if info.opened:
            self.router_status.set_label(f"پورت باز شد ({info.method})")
            self.guide.set_reveal_child(False)
        else:
            self.router_status.set_label(info.reason)
            self._show_guide()
        self.refresh()
        return False

    def _show_guide(self) -> None:
        port = _fa(self.settings.port)
        ip = self.settings.lan_cidr.replace(".0/24", ".5")
        self.guide_label.set_label(
            "راهنمای پنل مودم:\n"
            f"۱. در مرورگر {self.settings.router_address} را باز کن و وارد شو.\n"
            "۲. بخش Port Forwarding یا Virtual Server را پیدا کن.\n"
            f"۳. یک ردیف بساز: پورت خارجی {port}، پورت داخلی {port}، پروتکل UDP.\n"
            f"۴. آدرس داخلی را روی {self.settings.lan_cidr.replace('.0/24', '.5')} (یا همین دستگاه) بگذار.\n"
            "۵. ذخیره کن و بعد در این پنجره «بررسی دوباره» را بزن."
        )
        self.guide.set_reveal_child(True)

    # -------------------------------------------------------------------- guest
    def pick_config(self) -> None:
        """Ask for the host's `dirin.conf`; it carries every key."""
        dialog = Gtk.FileDialog()
        dialog.set_title("فایل dirin.conf را انتخاب کن")
        dialog.set_direction(Gtk.TextDirection.RTL)

        filters = Gio.ListStore.new(Gtk.FileFilter)
        conf_filter = Gtk.FileFilter()
        conf_filter.set_name("فایل تنظیمات ‎.conf‎")
        conf_filter.add_pattern("*.conf")
        filters.append(conf_filter)
        all_filter = Gtk.FileFilter()
        all_filter.set_name("همه‌ی فایل‌ها")
        all_filter.add_pattern("*")
        filters.append(all_filter)
        dialog.set_filters(filters)

        def done(dlg: Gtk.FileDialog, result) -> None:
            try:
                file = dlg.open_finish(result)
            except GLib.Error:
                return
            if file is None:
                return
            path = file.get_path()
            if path:
                self._load_config_path(Path(path))

        dialog.open(self, None, done)

    def _load_config_path(self, path: Path) -> None:
        info = guest.load_config_file(path)
        if not info.ok:
            self.file_row.set_title("این فایل قابل استفاده نیست")
            self.file_row.set_subtitle(info.reason)
            self._guest_log_line(info.reason)
            return
        self._use_config_text(info.text, path.name)

    def _use_config_text(self, text: str, name: str) -> None:
        info = guest.inspect_config(text)
        if not info.ok:
            self._guest_log_line(info.reason)
            return
        self.imported_info = info
        self.imported_text = text
        values = guest.read_config(text)
        self.file_row.set_title(f"{name} — {info.endpoint}:{_fa(info.port)}")
        self.file_row.set_subtitle("این فایل آماده است؛ دکمه‌ی «وصل شو» را بزن")
        if values.get("publickey"):
            self._host_public = values["publickey"]
        self._guest_log_line(f"فایل خوانده شد: {info.endpoint}:{info.port}")

    def update_address(self) -> None:
        """Point the loaded config at a new address, keeping keys untouched."""
        code = self.code_entry.get_text().strip()
        if not code:
            self._toast("کد یا آدرس تازه را وارد کن")
            return
        if not self.imported_text:
            self._toast("اول فایل dirin.conf را باز کن")
            return
        host_public = self._host_public or self.guest_profile.host_public
        parsed = guest.parse_input(code, host_public)
        if not parsed.ok:
            self._toast(parsed.reason)
            self._guest_log_line(parsed.reason)
            return
        updated = guest.update_endpoint(self.imported_text, parsed.endpoint, parsed.port)
        self._use_config_text(updated, "dirin.conf")
        note = f"آدرس روی {parsed.endpoint}:{_fa(parsed.port)} گذاشته شد"
        if parsed.used_code:
            note += " (کد معتبر بود)"
        self._toast(note)
        self.code_entry.set_text("")

    def join_as_guest(self) -> None:
        if self.busy:
            return
        if not self.imported_text and self.guest_profile.ready:
            self.imported_text = guest.load_saved_config()
        if not self.imported_text:
            self._toast("اول فایل dirin.conf را باز کن")
            return
        info = guest.inspect_config(self.imported_text)
        if not info.ok:
            self._toast(info.reason)
            return
        values = guest.read_config(self.imported_text)
        profile = guest.GuestProfile(
            endpoint=info.endpoint,
            port=info.port,
            host_public=values.get("publickey", ""),
            allowed=values.get("allowedips", ""),
            code=self.code_entry.get_text().strip(),
            source="file",
        )

        self.busy = True
        self.join_button.set_sensitive(False)
        self.guest_state_label.set_label("در حال وصل شدن…")
        self._guest_log_line("بالا آوردن تونل…")
        text = self.imported_text

        def work() -> None:
            guest.save_profile(profile)
            ok = guest.install_config(text, log=self._guest_log_line)
            GLib.idle_add(self._after_join, ok, profile)

        self._background(work)

    def _guest_failed(self, reason: str) -> bool:
        self.busy = False
        self.join_button.set_sensitive(True)
        self.guest_state_label.set_label("وصل نشد")
        self.guest_detail.set_label(reason)
        self._guest_log_line(reason)
        return False

    def _after_join(self, ok: bool, profile: guest.GuestProfile) -> bool:
        self.busy = False
        self.join_button.set_sensitive(True)
        if not ok:
            self.guest_state_label.set_label("وصل نشد")
            self.guest_detail.set_label(
                "سیستم اجازه نداد یا تنظیمات وی‌پی‌ان پذیرفته نشد. گزارش پایین دلیل دقیق را دارد."
            )
            return False
        self.guest_profile = profile
        self.guest_state_label.set_label("متصل")
        self.file_row.set_subtitle(f"به {profile.endpoint} وصل هستی")
        self.guest_detail.set_label(
            f"به {profile.endpoint}:{_fa(profile.port)} وصل شدی.\n"
            "حالا آدرس‌های شبکهٔ دوستت مثل سایت محلی یا سرور بازی باز می‌شوند."
        )
        GLib.idle_add(self._poll_guest)
        return False

    def _poll_guest(self) -> bool:
        def work() -> None:
            state = guest.tunnel_state()
            GLib.idle_add(self._show_guest_state, state)

        self._background(work)
        return False

    def _show_guest_state(self, state: dict) -> bool:
        if not state.get("up"):
            self.guest_state_label.set_label("وصل نیستی")
            return False
        if state.get("online"):
            self.guest_state_label.set_label("متصل و فعال")
        else:
            self.guest_state_label.set_label("در انتظار پاسخ میزبان")
        return False

    def leave_guest(self) -> None:
        def work() -> None:
            guest.stop_tunnel(log=self._guest_log_line)
            GLib.idle_add(self._left)

        self._background(work)

    def _left(self) -> bool:
        self.guest_state_label.set_label("وصل نیستی")
        self.guest_detail.set_label("تونل قطع شد")
        return False


class PortResultProxy:
    """Placeholder kept so older imports keep working."""


class DirinApplication(Adw.Application):
    def __init__(self) -> None:
        super().__init__(application_id=APP_ID, flags=0)
        self.connect("activate", self._on_activate)

    def _on_activate(self, _app) -> None:
        window = self.props.active_window
        if window is None:
            window = DirinWindow(self)
        window.present()


def main(argv: list[str] | None = None) -> int:
    Adw.init()
    app = DirinApplication()
    return app.run(argv or [])
