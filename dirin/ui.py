"""The Dirin window: GTK 4 + libadwaita.

Two modes live side by side in one window:

* **Host** - this computer shares its network. It shows the public address,
  the share code and, honestly, every check that could stop the other person
  from connecting.
* **Guest** - this computer joins someone else's network with a code or a
  config file.

The language is English by default and Persian is one switch away; the whole
window is rebuilt in place when it changes, so nothing has to be restarted.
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

from . import APP_NAME, APP_TAGLINE, __version__, diagnose, engine, guest, netinfo, router
from .i18n import is_rtl, n, set_language, t
from .settings import Settings
from .state import State

APP_ID = "io.github.PersianBearStudio.Dirin"

LANGUAGES = (("en", "English"), ("fa", "فارسی"))


# --------------------------------------------------------------------- helpers
def _xa() -> float:
    """Label alignment that follows the reading direction."""
    return 1.0 if is_rtl() else 0.0


def _ltr(widget: Gtk.Widget) -> Gtk.Widget:
    widget.set_direction(Gtk.TextDirection.LTR)
    return widget


def label(
    text: str = "",
    css: tuple[str, ...] = (),
    wrap: bool = False,
    xalign: float | None = None,
) -> Gtk.Label:
    item = Gtk.Label(label=text, xalign=_xa() if xalign is None else xalign)
    if wrap:
        item.set_wrap(True)
        item.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
    for name in css:
        item.add_css_class(name)
    return item


def _ago(seconds: int | None) -> str:
    if seconds is None:
        return t("Not connected")
    if seconds < 60:
        return t("{count} seconds ago").format(count=n(max(0, seconds)))
    if seconds < 3600:
        return t("{count} minutes ago").format(count=n(seconds // 60))
    return t("{count} hours ago").format(count=n(seconds // 3600))


CSS = b"""
.dirin-card {
  border-radius: 16px;
  box-shadow: 0 1px 3px rgba(0,0,0,0.06);
}
.dirin-hero {
  border-radius: 22px;
  padding: 24px;
  background-image: linear-gradient(135deg, #11867c 0%, #0f6b62 48%, #0a3f3b 100%);
  color: #f2fffd;
}
.dirin-hero label { color: #f2fffd; }
.dirin-hero .dirin-hero-detail { color: rgba(255,255,255,0.80); }
.dirin-hero .dirin-hero-meta { color: rgba(255,255,255,0.62); font-size: 0.85em; }
.dirin-hero button.suggested-action {
  background-color: #ffffff;
  color: #0a3f3b;
  font-weight: 700;
}
/* Button labels sit inside the hero, so they must not inherit its white text. */
.dirin-hero button.suggested-action label {
  color: #0a3f3b;
}
.dirin-code {
  font-family: monospace;
  font-size: 19pt;
  font-weight: 700;
  letter-spacing: 2px;
  padding: 14px 10px;
  border-radius: 12px;
  background-color: alpha(currentColor, 0.06);
}
.dirin-dot { font-size: 9pt; }
.dirin-ok { color: #2ec27e; }
.dirin-warn { color: #e5a50a; }
.dirin-bad { color: #e01b24; }
.dirin-unknown { color: #9a9996; }
.dirin-hint { color: #e5a50a; }
.dirin-glue { font-family: monospace; font-size: 0.9em; }
.dirin-guide {
  padding: 12px;
  border-radius: 12px;
  background-color: alpha(currentColor, 0.05);
}
"""


class Card(Gtk.Box):
    """A titled block, the unit the pages are made of."""

    def __init__(self, title: str = "", subtitle: str = "", icon_name: str = "") -> None:
        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        self.add_css_class("card")
        self.add_css_class("dirin-card")

        inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        inner.set_margin_top(16)
        inner.set_margin_bottom(16)
        inner.set_margin_start(18)
        inner.set_margin_end(18)
        self.append(inner)
        self.content = inner

        if title:
            head = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=9)
            if icon_name:
                icon = Gtk.Image.new_from_icon_name(icon_name)
                icon.add_css_class("dim-label")
                head.append(icon)
            text = label(title, ("heading",))
            text.set_hexpand(True)
            head.append(text)
            inner.append(head)
        if subtitle:
            inner.append(label(subtitle, ("caption", "dim-label"), wrap=True))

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
        dot.set_margin_top(3)
        self.append(dot)

        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        text.set_hexpand(True)
        self.append(text)
        text.append(label(item.title, ("body",)))
        text.append(label(item.detail, ("caption", "dim-label"), wrap=True))
        if item.hint and item.level in (diagnose.BAD, diagnose.WARN):
            text.append(label(item.hint, ("caption", "dirin-hint"), wrap=True))


class DirinWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        self.settings = Settings.load()
        set_language(self.settings.language)
        super().__init__(application=app, title=APP_NAME)
        self.set_default_size(900, 780)
        self.set_direction(Gtk.TextDirection.RTL if is_rtl() else Gtk.TextDirection.LTR)

        self.state = State.load()
        self.snapshot: engine.Snapshot | None = None
        self.port_info = diagnose.PortInfo()
        self.busy = False
        self.guest_profile = guest.load_profile()
        self._host_public: str = self.guest_profile.host_public
        self.imported_text: str = ""
        self.imported_name: str = ""
        self.imported_info = guest.ImportResult()
        self.guest_state_key: str = ""
        self.guest_state_detail: str = ""

        self._install_css()
        self._install_actions()
        self._build()
        self._restore()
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

    def _install_actions(self) -> None:
        for name, handler in (
            ("settings", self._open_settings),
            ("about", self._about),
            ("refresh", lambda *_: self.refresh()),
            ("lang-en", lambda *_: self.set_language_code("en")),
            ("lang-fa", lambda *_: self.set_language_code("fa")),
        ):
            action = Gio.SimpleAction.new(name, None)
            action.connect("activate", handler)
            self.add_action(action)

    def _menu(self) -> Gio.Menu:
        menu = Gio.Menu()
        main = Gio.Menu()
        main.append(t("Preferences"), "win.settings")
        main.append(t("Refresh"), "win.refresh")
        menu.append_section(None, main)

        languages = Gio.Menu()
        for code, name in LANGUAGES:
            languages.append(name, f"win.lang-{code}")
        menu.append_section(t("Language"), languages)

        extra = Gio.Menu()
        extra.append(t("About Dirin"), "win.about")
        extra.append(t("Quit"), "app.quit")
        menu.append_section(None, extra)
        return menu

    def _build(self) -> None:
        self.toast = Adw.ToastOverlay()
        self.set_content(self.toast)
        self.toolbar = Adw.ToolbarView()
        self.toast.set_child(self.toolbar)

        self.stack = Adw.ViewStack()
        header = Adw.HeaderBar()
        header.set_title_widget(
            Adw.ViewSwitcher(stack=self.stack, policy=Adw.ViewSwitcherPolicy.WIDE)
        )
        menu_button = Gtk.MenuButton(icon_name="open-menu-symbolic")
        menu_button.set_menu_model(self._menu())
        menu_button.set_tooltip_text(t("Menu"))
        header.pack_end(menu_button)
        self.toolbar.add_top_bar(header)
        self.toolbar.set_content(self.stack)

        self._build_host()
        self._build_guest()
        self.stack.set_visible_child_name(getattr(self, "page", "host"))

    def _about(self, *_args) -> None:
        about = Adw.AboutDialog(
            application_name=APP_NAME,
            application_icon="dirin",
            developer_name="PersianBearStudio",
            version=__version__,
            comments=f"{t(APP_TAGLINE)}\n{t('No account, no relay server.')}",
            website="https://github.com/PersianBearStudio/dirin",
            issue_url="https://github.com/PersianBearStudio/dirin/issues",
            license_type=Gtk.License.GPL_3_0,
        )
        about.present(self)

    # ----------------------------------------------------------------- language
    def set_language_code(self, code: str) -> None:
        if code == self.settings.language:
            return
        self.settings.language = code
        self.settings.save()
        set_language(code)
        self.set_direction(Gtk.TextDirection.RTL if is_rtl() else Gtk.TextDirection.LTR)
        self._rebuild()
        self._toast(t("Language changed"))

    def _rebuild(self) -> None:
        """Redraw every label in the new language, keeping the current state."""
        page = self.stack.get_visible_child_name()
        self.page = page or "host"
        self._build()
        self._restore()
        if self.snapshot is not None:
            self._apply_snapshot(self.snapshot)
        else:
            self.refresh()

    def _restore(self) -> None:
        """Put back the text that is not rebuilt from a snapshot."""
        if self.imported_info.ok and self.imported_name:
            self.file_row.set_title(
                f"{self.imported_name} — {self.imported_info.endpoint}:{n(self.imported_info.port)}"
            )
            self.file_row.set_subtitle(t("The file is ready; press Connect"))
        elif self.guest_profile.ready:
            self.file_row.set_title(
                t("Saved profile: {endpoint}").format(endpoint=self.guest_profile.endpoint)
            )
        self._set_guest_state(self.guest_state_key, self.guest_state_detail)
        self.hero_button.set_sensitive(not self.busy)

    # -------------------------------------------------------------------- host
    def _build_host(self) -> None:
        page = Adw.PreferencesPage()
        page.add_css_class("dirin-page")
        tab = self.stack.add_titled(page, "host", t("Host"))
        tab.set_icon_name("network-transmit-receive-symbolic")

        # Banner: the only case where nothing can be fixed from inside Dirin.
        self.cgnat_banner = Adw.Banner(
            title=t("Your provider does not allow incoming connections (CGNAT)."),
            revealed=False,
        )
        self.cgnat_banner.add_css_class("dirin-banner")
        group = Adw.PreferencesGroup()
        group.add(self.cgnat_banner)
        page.add(group)

        # Hero -------------------------------------------------------------
        hero_group = Adw.PreferencesGroup()
        hero_group.add_css_class("dirin-hero")
        hero_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        hero_box.set_margin_top(8)
        hero_box.set_margin_bottom(8)
        hero_group.add(hero_box)

        self.hero_title = label(t("Preparing…"), ("title-1",))
        hero_box.append(self.hero_title)

        self.hero_detail = label("", ("dirin-hero-detail",), wrap=True)
        hero_box.append(self.hero_detail)

        self.hero_meta = label("", ("dirin-hero-meta",))
        hero_box.append(self.hero_meta)

        self.hero_button = Gtk.Button(label=t("Start hosting"))
        self.hero_button.add_css_class("suggested-action")
        self.hero_button.add_css_class("pill")
        self.hero_button.set_halign(Gtk.Align.START)
        self.hero_button.set_margin_top(10)
        self.hero_button.connect("clicked", lambda *_: self.start_host())
        hero_box.append(self.hero_button)
        page.add(hero_group)

        # Share code -------------------------------------------------------
        code_group = Adw.PreferencesGroup(title=t("Share code"))
        self.code_card = Card(
            t("Send this to your friend"),
            t(
                "Your friend enters it in the Guest tab and connects without any manual setup."
            ),
            "send-to-symbolic",
        )
        self.code_label = Gtk.Label(label="—", xalign=0.5)
        self.code_label.add_css_class("dirin-code")
        self.code_label.set_selectable(True)
        self.code_label.set_direction(Gtk.TextDirection.LTR)
        self.code_card.add(self.code_label)

        buttons = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        buttons.set_halign(Gtk.Align.CENTER)
        copy_button = Gtk.Button(label=t("Copy code"))
        copy_button.add_css_class("pill")
        copy_button.add_css_class("suggested-action")
        copy_button.connect("clicked", lambda *_: self._copy_code())
        buttons.append(copy_button)
        self.bundle_button = Gtk.Button(label=t("Windows bundle"))
        self.bundle_button.add_css_class("pill")
        self.bundle_button.connect("clicked", lambda *_: self._open_bundle())
        buttons.append(self.bundle_button)
        self.code_card.add(buttons)

        self.endpoint_label = label("", ("caption", "dim-label"), xalign=0.5)
        self.endpoint_label.set_selectable(True)
        self.endpoint_label.set_direction(Gtk.TextDirection.LTR)
        self.code_card.add(self.endpoint_label)

        self.code_note = label(
            t(
                "The code only carries the address. The file carries the keys, "
                "so your friend needs both."
            ),
            ("caption", "dim-label"),
            wrap=True,
        )
        self.code_card.add(self.code_note)
        code_group.add(self.code_card)
        page.add(code_group)

        # Checks -----------------------------------------------------------
        check_group = Adw.PreferencesGroup(title=t("Checks"))
        self.checks_card = Card(t("Why it might not connect"), icon_name="dialog-information-symbolic")
        self.checks_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        self.checks_card.add(self.checks_box)
        self.refresh_button = Gtk.Button(label=t("Refresh now"))
        self.refresh_button.add_css_class("pill")
        self.refresh_button.set_halign(Gtk.Align.START)
        self.refresh_button.connect("clicked", lambda *_: self.refresh())
        self.checks_card.add(self.refresh_button)
        check_group.add(self.checks_card)
        page.add(check_group)

        # Router -----------------------------------------------------------
        router_group = Adw.PreferencesGroup(title=t("Router"))
        self.router_card = Card(
            t("Open the port on the router"),
            t(
                "If your router supports UPnP or NAT-PMP the port is opened automatically."
            ),
            "router-symbolic",
        )
        self.router_status = label(t("Not checked"), wrap=True)
        self.router_card.add(self.router_status)
        self.open_port_button = Gtk.Button(label=t("Open the port automatically"))
        self.open_port_button.add_css_class("pill")
        self.open_port_button.set_halign(Gtk.Align.START)
        self.open_port_button.connect("clicked", lambda *_: self.open_port())
        self.router_card.add(self.open_port_button)

        self.guide = Gtk.Revealer()
        guide_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        guide_box.add_css_class("dirin-guide")
        self.guide_title = label(t("Router panel guide"), ("caption",))
        guide_box.append(self.guide_title)
        self.guide_label = label("", ("caption", "dim-label"), wrap=True)
        guide_box.append(self.guide_label)
        self.guide.set_child(guide_box)
        self.router_card.add(self.guide)
        router_group.add(self.router_card)
        page.add(router_group)

        # Log --------------------------------------------------------------
        log_group = Adw.PreferencesGroup(title=t("Log"))
        log_card = Card(t("Recent events"), icon_name="utilities-terminal-symbolic")
        self.log_view = Gtk.TextView(editable=False, cursor_visible=False)
        self.log_view.add_css_class("dirin-glue")
        self.log_view.set_direction(Gtk.TextDirection.LTR)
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
        tab = self.stack.add_titled(page, "guest", t("Guest"))
        tab.set_icon_name("network-receive-symbolic")

        # Step 1: the file from the host. It carries every key, so the guest
        # never has to type or paste anything secret.
        join_group = Adw.PreferencesGroup(title=t("1. Connection file"))
        card = Card(
            t("Open the dirin.conf file"),
            t(
                "Your friend sends you a dirin.conf file. It holds every key and the address."
            ),
            "document-open-symbolic",
        )
        self.file_row = Adw.ActionRow(title=t("No file chosen"))
        self.file_row.add_css_class("property")
        pick_button = Gtk.Button(label=t("Choose file"))
        pick_button.add_css_class("pill")
        pick_button.add_css_class("suggested-action")
        pick_button.set_valign(Gtk.Align.CENTER)
        pick_button.connect("clicked", lambda *_: self.pick_config())
        self.file_row.add_suffix(pick_button)
        wrapper = Gtk.ListBox()
        wrapper.add_css_class("boxed-list")
        wrapper.append(self.file_row)
        card.add(wrapper)
        join_group.add(card)
        page.add(join_group)

        # Step 2: only needed when the host's home IP moved.
        code_group = Adw.PreferencesGroup(title=t("2. New address (optional)"))
        code_card = Card(
            t("Did the address change?"),
            t(
                "If your friend says their address changed, paste the new share code "
                "here. Nothing else changes."
            ),
            "edit-copy-symbolic",
        )
        self.code_entry = Adw.EntryRow()
        self.code_entry.set_title(t("Share code D1-… or IPv4:port"))
        self.code_entry.set_direction(Gtk.TextDirection.LTR)
        code_wrap = Gtk.ListBox()
        code_wrap.add_css_class("boxed-list")
        code_wrap.append(self.code_entry)
        code_card.add(code_wrap)
        apply_button = Gtk.Button(label=t("Update address"))
        apply_button.add_css_class("pill")
        apply_button.set_halign(Gtk.Align.START)
        apply_button.connect("clicked", lambda *_: self.update_address())
        code_card.add(apply_button)
        code_group.add(code_card)
        page.add(code_group)

        # Step 3: go.
        connect_group = Adw.PreferencesGroup(title=t("3. Connect"))
        connect_card = Card(t("Connection"), icon_name="network-vpn-symbolic")
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.join_button = Gtk.Button(label=t("Connect now"))
        self.join_button.add_css_class("suggested-action")
        self.join_button.add_css_class("pill")
        self.join_button.connect("clicked", lambda *_: self.join_as_guest())
        row.append(self.join_button)
        self.leave_button = Gtk.Button(label=t("Disconnect"))
        self.leave_button.add_css_class("pill")
        self.leave_button.connect("clicked", lambda *_: self.leave_guest())
        row.append(self.leave_button)
        connect_card.add(row)

        self.guest_state_label = label(t("Not connected yet"), ("heading",))
        self.guest_state_label.set_margin_top(6)
        connect_card.add(self.guest_state_label)
        self.guest_detail = label("", ("caption", "dim-label"), wrap=True)
        connect_card.add(self.guest_detail)
        connect_group.add(connect_card)
        page.add(connect_group)

        # Log
        log_group = Adw.PreferencesGroup(title=t("Log"))
        log_card = Card(t("Recent events"), icon_name="utilities-terminal-symbolic")
        self.guest_log = Gtk.TextView(editable=False, cursor_visible=False)
        self.guest_log.add_css_class("dirin-glue")
        self.guest_log.set_direction(Gtk.TextDirection.LTR)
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
        if not self.busy and threading.current_thread() is threading.main_thread():
            self._append(self.log_buffer, text)
        else:
            GLib.idle_add(self._append, self.log_buffer, text)

    def _guest_log_line(self, text: str) -> None:
        GLib.idle_add(self._append, self.guest_log_buffer, text)

    @staticmethod
    def _append(buffer: Gtk.TextBuffer, text: str) -> bool:
        end = buffer.get_end_iter()
        buffer.insert(end, f"{n(time.strftime('%H:%M'))}  {text}\n")
        return False

    def _toast(self, text: str) -> None:
        self.toast.add_toast(Adw.Toast(title=text, timeout=3))

    def _background(self, work: Callable[[], None]) -> None:
        def runner() -> None:
            try:
                work()
            except Exception as exc:  # noqa: BLE001 - report, never crash the window
                GLib.idle_add(self._log, t("Error: {reason}").format(reason=exc))

        threading.Thread(target=runner, daemon=True).start()

    def _set_guest_state(self, key: str, detail: str = "") -> None:
        self.guest_state_key = key
        self.guest_state_detail = detail
        names = {
            "": t("Not connected yet"),
            "connecting": t("Connecting…"),
            "connected": t("Connected"),
            "active": t("Connected and active"),
            "waiting": t("Waiting for the host"),
            "failed": t("Could not connect"),
        }
        self.guest_state_label.set_label(names.get(key, names[""]))
        self.guest_detail.set_label(detail)

    def _copy_code(self) -> None:
        display = Gdk.Display.get_default()
        if not display:
            return
        text = self.code_label.get_label()
        if not text or text == "—":
            self._toast(t("No code yet"))
            return
        display.get_clipboard().set(text)
        self._toast(t("Code copied"))

    def _open_bundle(self) -> None:
        def work() -> None:
            try:
                path = engine.build_client_bundle(self.settings, self.state, log=self._log)
                engine.open_folder(path.parent)
                GLib.idle_add(self._toast, t("The Windows package is ready"))
            except (OSError, ValueError) as exc:
                GLib.idle_add(
                    self._log,
                    t("Building the Windows package failed: {reason}").format(reason=exc),
                )

        self._background(work)

    # ------------------------------------------------------------------ refresh
    def refresh(self) -> None:
        if self.busy:
            return
        self.busy = True
        self.refresh_button.set_sensitive(False)
        self._log(t("Checking the status…"))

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
        self.hero_button.set_label(t("Update settings") if snap.tunnel_up else t("Start hosting"))
        self.cgnat_banner.set_revealed(bool(snap.cgnat))

        if snap.tunnel_up:
            handshake = t("Last handshake: {when}").format(when=_ago(snap.peer_seen))
            self.hero_meta.set_label(f"{t('Hosting')} · {handshake}")
        else:
            self.hero_meta.set_label(t("Offline"))

        while child := self.checks_box.get_first_child():
            self.checks_box.remove(child)
        for item in items:
            self.checks_box.append(CheckRow(item))

        host = snap.public.ip or snap.root.get("endpoint", "")
        if snap.code:
            self.code_label.set_label(snap.code)
            self.endpoint_label.set_label(
                t("Address: {address}    Port: {port}/udp").format(
                    address=host, port=n(self.settings.port)
                )
            )
        else:
            self.code_label.set_label("—")
            self.endpoint_label.set_label(t("Address not found"))

        if not self.port_info.tried:
            self.router_status.set_label(t("Not checked on the router"))
        elif self.port_info.opened:
            self.router_status.set_label(
                t("Port is open ({method} on {router})").format(
                    method=self.port_info.method, router=self.port_info.router or t("the router")
                )
            )
            self.guide.set_reveal_child(False)
        else:
            self.router_status.set_label(
                self.port_info.reason or t("The router did not allow it automatically")
            )
            self._show_guide()
        return False

    # --------------------------------------------------------------------- host
    def start_host(self) -> None:
        if self.busy:
            return
        self.busy = True
        self.hero_button.set_sensitive(False)
        self._log(t("Starting the tunnel…"))

        def work() -> None:
            result = engine.apply(self.settings, self.state, log=self._log)
            GLib.idle_add(self._after_apply, result)

        self._background(work)

    def _after_apply(self, result: engine.ApplyResult) -> bool:
        self.busy = False
        self.hero_button.set_sensitive(True)
        if result.ok:
            self._toast(t("The tunnel is up"))
        else:
            self._toast(t("The tunnel did not start"))
            if result.error:
                self._log(t("Error: {reason}").format(reason=result.error))
        self.refresh()
        return False

    def open_port(self) -> None:
        if self.busy:
            return
        self.busy = True
        self.open_port_button.set_sensitive(False)
        self.router_status.set_label(t("Trying the router…"))

        def work() -> None:
            local = netinfo.local_net()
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
                if not info.opened:
                    guess = router.probe_router(self.settings.router_address or local.gateway)
                    info.router = guess.brand or guess.model or local.gateway
                    info.reason = t(
                        "The router {name} has neither UPnP nor NAT-PMP; "
                        "forward the port by hand"
                    ).format(name=info.router)
            else:
                info.reason = t("No network gateway found")
            GLib.idle_add(self._after_port, info)

        self._background(work)

    def _after_port(self, info: diagnose.PortInfo) -> bool:
        self.busy = False
        self.open_port_button.set_sensitive(True)
        self.port_info = info
        if info.opened:
            self.router_status.set_label(
                t("Port opened ({method})").format(method=info.method)
            )
            self.guide.set_reveal_child(False)
        else:
            self.router_status.set_label(
                info.reason or t("The router did not allow it automatically")
            )
            self._show_guide()
        self.refresh()
        return False

    def _show_guide(self) -> None:
        port = n(self.settings.port)
        ip = self.settings.lan_cidr.replace(".0/24", ".5") or self.settings.host_ip
        address = self.settings.router_address or t("the router")
        steps = [
            t("Open {address} in a browser and sign in.").format(address=address),
            t("Find the Port Forwarding or Virtual Server page."),
            t(
                "Add a rule: external port {port}, internal port {port}, protocol UDP."
            ).format(port=port),
            t("Point it at {ip}, this computer.").format(ip=ip),
            t("Save, then press Refresh here."),
        ]
        self.guide_label.set_label("\n".join(f"{n(i + 1)}. {s}" for i, s in enumerate(steps)))
        self.guide.set_reveal_child(True)

    # ----------------------------------------------------------------- settings
    def _open_settings(self, *_args) -> None:
        dialog = Adw.PreferencesDialog()
        dialog.set_title(t("Preferences"))
        dialog.set_content_width(560)
        dialog.set_content_height(620)

        general = Adw.PreferencesPage(
            title=t("General"), icon_name="preferences-system-symbolic"
        )
        general_group = Adw.PreferencesGroup(title=t("Language"))
        language_row = Adw.ComboRow(title=t("Interface language"))
        names = Gtk.StringList()
        for code, name in LANGUAGES:
            names.append(name)
        language_row.set_model(names)
        language_row.set_selected(
            1 if self.settings.language.startswith("fa") else 0
        )
        general_group.add(language_row)
        general.add(general_group)

        people = Adw.PreferencesGroup(title=t("Friend"))
        name_row = Adw.EntryRow(title=t("Your friend's name"))
        name_row.set_text(self.settings.peer_name)
        people.add(name_row)
        general.add(people)
        dialog.add(general)

        tunnel = Adw.PreferencesPage(title=t("Tunnel"), icon_name="network-vpn-symbolic")
        tunnel_group = Adw.PreferencesGroup(
            title=t("Tunnel address"),
            description=t("Only change this when it clashes with another network."),
        )
        port_row = Adw.SpinRow.new_with_range(1024, 65535, 1)
        port_row.set_title(t("UDP port"))
        port_row.set_subtitle(t("Your friend reaches this port from the internet"))
        port_row.set_value(self.settings.port)
        tunnel_group.add(port_row)

        subnet_row = Adw.EntryRow()
        subnet_row.set_title(t("Tunnel network"))
        subnet_row.set_text(self.settings.subnet)
        tunnel_group.add(subnet_row)

        mtu_row = Adw.SpinRow.new_with_range(1280, 1500, 10)
        mtu_row.set_title("MTU")
        mtu_row.set_subtitle(t("Smaller is steadier on weak internet"))
        mtu_row.set_value(self.settings.mtu)
        tunnel_group.add(mtu_row)
        tunnel.add(tunnel_group)
        dialog.add(tunnel)

        access = Adw.PreferencesPage(
            title=t("Access"), icon_name="preferences-system-sharing-symbolic"
        )
        access_group = Adw.PreferencesGroup(title=t("What your friend can reach"))
        lan_row = Adw.SwitchRow()
        lan_row.set_title(t("The whole home network"))
        lan_row.set_subtitle(
            t("Local sites and game servers on other devices become reachable")
        )
        lan_row.set_active(self.settings.share_lan)
        access_group.add(lan_row)

        all_row = Adw.SwitchRow()
        all_row.set_title(t("Route all internet through here"))
        all_row.set_subtitle(t("Slower and rarely needed"))
        all_row.set_active(self.settings.route_all)
        access_group.add(all_row)
        access.add(access_group)
        dialog.add(access)

        router_page = Adw.PreferencesPage(title=t("Router"), icon_name="router-symbolic")
        router_group = Adw.PreferencesGroup(
            title=t("Automatic setup"),
            description=t("Open the port and keep it open without manual work."),
        )
        auto_row = Adw.SwitchRow()
        auto_row.set_title(t("Configure automatically"))
        auto_row.set_subtitle(t("Checks the port every time and opens it when needed"))
        auto_row.set_active(self.settings.manage_router)
        router_group.add(auto_row)

        addr_row = Adw.EntryRow()
        addr_row.set_title(t("Router panel address"))
        addr_row.set_text(self.settings.router_address)
        router_group.add(addr_row)

        user_row = Adw.EntryRow()
        user_row.set_title(t("Router username"))
        user_row.set_text(self.settings.router_username)
        router_group.add(user_row)

        pass_row = Adw.PasswordEntryRow()
        pass_row.set_title(t("Router password (optional)"))
        pass_row.set_text(self.settings.router_password)
        pass_row.set_tooltip_text(
            t("The password stays on this computer with 0600 permissions")
        )
        router_group.add(pass_row)
        router_page.add(router_group)
        dialog.add(router_page)

        def apply(*_a) -> None:
            s = self.settings
            selected = language_row.get_selected()
            code = LANGUAGES[min(selected, len(LANGUAGES) - 1)][0]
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
            s.peer_name = name_row.get_text().strip() or t("Friend")
            s.manage_router = auto_row.get_active()
            s.router_address = addr_row.get_text().strip() or s.router_address
            s.router_username = user_row.get_text().strip() or s.router_username
            s.router_password = pass_row.get_text()
            s.save()
            if code != s.language:
                self.set_language_code(code)
            else:
                self._toast(t("Settings saved"))
            self.refresh()

        dialog.connect("closed", apply)
        dialog.present(self)

    # -------------------------------------------------------------------- guest
    def pick_config(self) -> None:
        """Ask for the host's `dirin.conf`; it carries every key."""
        dialog = Gtk.FileDialog()
        dialog.set_title(t("Choose the dirin.conf file"))

        filters = Gio.ListStore.new(Gtk.FileFilter)
        conf_filter = Gtk.FileFilter()
        conf_filter.set_name(t("Config file"))
        conf_filter.add_pattern("*.conf")
        filters.append(conf_filter)
        all_filter = Gtk.FileFilter()
        all_filter.set_name(t("All files"))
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
            self.file_row.set_title(t("This file cannot be used"))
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
        self.imported_name = name
        values = guest.read_config(text)
        self.file_row.set_title(f"{name} — {info.endpoint}:{n(info.port)}")
        self.file_row.set_subtitle(t("The file is ready; press Connect"))
        if values.get("publickey"):
            self._host_public = values["publickey"]
        self._guest_log_line(
            t("File loaded: {endpoint}:{port}").format(endpoint=info.endpoint, port=n(info.port))
        )

    def update_address(self) -> None:
        """Point the loaded config at a new address, keeping keys untouched."""
        code = self.code_entry.get_text().strip()
        if not code:
            self._toast(t("Enter the new code or address"))
            return
        if not self.imported_text:
            self._toast(t("Open the dirin.conf file first"))
            return
        host_public = self._host_public or self.guest_profile.host_public
        parsed = guest.parse_input(code, host_public)
        if not parsed.ok:
            self._toast(parsed.reason)
            self._guest_log_line(parsed.reason)
            return
        updated = guest.update_endpoint(self.imported_text, parsed.endpoint, parsed.port)
        self._use_config_text(updated, "dirin.conf")
        note = t("Address set to {endpoint}:{port}").format(
            endpoint=parsed.endpoint, port=n(parsed.port)
        )
        if parsed.used_code:
            note += t(" (the code was valid)")
        self._toast(note)
        self.code_entry.set_text("")

    def join_as_guest(self) -> None:
        if self.busy:
            return
        if not self.imported_text and self.guest_profile.ready:
            self.imported_text = guest.load_saved_config()
            self.imported_name = "dirin.conf"
        if not self.imported_text:
            self._toast(t("Open the dirin.conf file first"))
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
        self._set_guest_state("connecting")
        self._guest_log_line(t("Bringing the tunnel up…"))
        text = self.imported_text

        def work() -> None:
            guest.save_profile(profile)
            ok = guest.install_config(text, log=self._guest_log_line)
            GLib.idle_add(self._after_join, ok, profile)

        self._background(work)

    def _after_join(self, ok: bool, profile: guest.GuestProfile) -> bool:
        self.busy = False
        self.join_button.set_sensitive(True)
        if not ok:
            self._set_guest_state(
                "failed",
                t(
                    "The system refused or the VPN settings were rejected. "
                    "The log below has the exact reason."
                ),
            )
            return False
        self.guest_profile = profile
        self._set_guest_state(
            "connected",
            t("Connected to {endpoint}:{port}.").format(
                endpoint=profile.endpoint, port=n(profile.port)
            ),
        )
        self.file_row.set_subtitle(
            t("You are connected to {endpoint}").format(endpoint=profile.endpoint)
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
            self._set_guest_state("", self.guest_state_detail)
            return False
        if state.get("online"):
            self._set_guest_state("active", self.guest_state_detail)
        else:
            self._set_guest_state("waiting", self.guest_state_detail)
        return False

    def leave_guest(self) -> None:
        def work() -> None:
            guest.stop_tunnel(log=self._guest_log_line)
            GLib.idle_add(self._left)

        self._background(work)

    def _left(self) -> bool:
        self._set_guest_state("", t("The tunnel was closed"))
        return False


class DirinApplication(Adw.Application):
    def __init__(self) -> None:
        super().__init__(application_id=APP_ID, flags=0)
        self.connect("activate", self._on_activate)
        quit_action = Gio.SimpleAction.new("quit", None)
        quit_action.connect("activate", lambda *_: self.quit())
        self.add_action(quit_action)
        self.set_accels_for_action("app.quit", ["<Control>q"])

    def _on_activate(self, _app) -> None:
        window = self.props.active_window
        if window is None:
            window = DirinWindow(self)
        window.present()


def main(argv: list[str] | None = None) -> int:
    Adw.init()
    app = DirinApplication()
    return app.run(argv or [])
