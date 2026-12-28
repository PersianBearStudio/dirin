"""The Dirin window: GTK 4 + libadwaita.

The window has four pages, because Dirin does two jobs at once and each one
needs its own place:

* **Host** - the on/off switch, the share code, the address and the checks.
* **People** - everyone allowed in, with live state and one bundle each, so
  adding or removing somebody never touches anyone else's config.
* **Guest** - join someone else's network with a file or a short code.
* **Chat** - the built-in messenger that only lives on the tunnel.

The same window is the host and the guest: a Linux desktop can share its
network with three people and also join a fourth at the same time. Nothing
here says "this machine is only a host" or "only a friend".

The language is English by default and Persian is one switch away. Nothing
slow runs on the main thread: probing and root work happen on a worker that
reports through `GLib.idle_add`, so the window never freezes.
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

from . import (
    APP_NAME,
    APP_TAGLINE,
    __version__,
    diagnose,
    engine,
    guest,
    messenger,
    netinfo,
    router,
    sharecode,
)
from .i18n import is_rtl, n, set_language, t
from .settings import Settings
from .state import State

APP_ID = "io.github.PersianBearStudio.Dirin"

LANGUAGES = (("en", "English"), ("fa", "فارسی"))


# --------------------------------------------------------------------- helpers
def _xa() -> float:
    """Label alignment that follows the reading direction."""
    return 1.0 if is_rtl() else 0.0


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
    if seconds < 0:
        seconds = 0
    if seconds < 60:
        return t("{count} seconds ago").format(count=n(seconds))
    if seconds < 3600:
        return t("{count} minutes ago").format(count=n(seconds // 60))
    return t("{count} hours ago").format(count=n(seconds // 3600))


def _clock(stamp: float) -> str:
    return time.strftime("%H:%M", time.localtime(stamp)) if stamp else ""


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
.dirin-bubble {
  padding: 8px 12px;
  border-radius: 14px;
  background-color: alpha(currentColor, 0.07);
}
.dirin-bubble.mine { background-color: alpha(#11867c, 0.25); }
.dirin-avatar {
  min-width: 34px;
  min-height: 34px;
  border-radius: 17px;
  background-color: alpha(#11867c, 0.20);
  font-weight: 700;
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


class PeerRow(Adw.ActionRow):
    """One person in the list: live dot, name, address, bundle button."""

    def __init__(self, row: engine.PeerStatus, on_bundle, on_remove, on_toggle) -> None:
        super().__init__(title=row.name)
        self.status = row
        self.add_css_class("property")

        dot = Gtk.Label(label="●")
        dot.add_css_class("dirin-dot")
        dot.add_css_class("dirin-ok" if row.online else "dirin-unknown")
        dot.set_valign(Gtk.Align.CENTER)
        self.add_prefix(dot)

        state = t("Online") if row.online else (
            _ago(row.seconds_ago) if row.seconds_ago is not None else t("Never connected")
        )
        self.set_subtitle(f"{row.ip} · {state}" if row.enabled else f"{row.ip} · {t('Disabled')}")

        if not row.enabled:
            self.add_css_class("dim-label")

        send = Gtk.Button(label=t("Send to"))
        send.add_css_class("pill")
        send.set_valign(Gtk.Align.CENTER)
        send.set_tooltip_text(t("Build a bundle with only this person's file"))
        send.connect("clicked", lambda *_: on_bundle(row))
        self.add_suffix(send)

        enabled = Gtk.Switch()
        enabled.set_active(row.enabled)
        enabled.set_valign(Gtk.Align.CENTER)
        enabled.set_tooltip_text(t("Turn access for this person on or off"))
        enabled.connect("notify::active", lambda *_a: on_toggle(row, enabled.get_active()))
        self.add_suffix(enabled)

        remove = Gtk.Button(icon_name="user-trash-symbolic")
        remove.add_css_class("flat")
        remove.set_valign(Gtk.Align.CENTER)
        remove.set_tooltip_text(t("Remove this person"))
        remove.connect("clicked", lambda *_: on_remove(row))
        self.add_suffix(remove)


class DirinWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        self.settings = Settings.load()
        set_language(self.settings.language)
        super().__init__(application=app, title=APP_NAME)
        self.set_default_size(940, 820)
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
        self.messenger: messenger.Messenger | None = None
        self._chat_poll: int = 0
        self._last_chat_id: str = ""

        self._install_css()
        self._install_actions()
        self._build()
        self._restore()
        self.refresh()
        self._start_messenger()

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
        self._build_people()
        self._build_guest()
        self._build_chat()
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
        self.page = self.stack.get_visible_child_name() or "host"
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
        self._apply_switch(getattr(self.snapshot, "tunnel_up", False), initial=True)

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
        group = Adw.PreferencesGroup()
        group.add(self.cgnat_banner)
        page.add(group)

        # Hero with the master switch --------------------------------------
        hero_group = Adw.PreferencesGroup()
        hero_group.add_css_class("dirin-hero")
        hero_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        hero_box.set_margin_top(8)
        hero_box.set_margin_bottom(8)
        hero_group.add(hero_box)

        switch_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self.hero_title = label(t("Hosting is off"), ("title-1",))
        self.hero_title.set_hexpand(True)
        switch_row.append(self.hero_title)
        self.host_switch = Gtk.Switch()
        self.host_switch.set_valign(Gtk.Align.CENTER)
        self.host_switch.set_tooltip_text(
            t("When it is off, the tunnel is down and nobody can reach this computer")
        )
        self.host_switch.connect("notify::active", self._on_switch)
        switch_row.append(self.host_switch)
        hero_box.append(switch_row)

        self.hero_detail = label("", ("dirin-hero-detail",), wrap=True)
        hero_box.append(self.hero_detail)
        self.hero_meta = label("", ("dirin-hero-meta",))
        hero_box.append(self.hero_meta)
        page.add(hero_group)

        # Share code -------------------------------------------------------
        code_group = Adw.PreferencesGroup(title=t("Share code"))
        self.code_card = Card(
            t("Send this to the people you invited"),
            t(
                "Open People for the file that carries the keys. This code only says where to connect."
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
        self.bundle_button = Gtk.Button(label=t("All bundles"))
        self.bundle_button.add_css_class("pill")
        self.bundle_button.connect("clicked", lambda *_: self._open_bundle())
        buttons.append(self.bundle_button)
        self.code_card.add(buttons)

        self.endpoint_label = label("", ("caption", "dim-label"), xalign=0.5)
        self.endpoint_label.set_selectable(True)
        self.endpoint_label.set_direction(Gtk.TextDirection.LTR)
        self.code_card.add(self.endpoint_label)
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
            t("If your router supports UPnP or NAT-PMP the port is opened automatically."),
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

    # ------------------------------------------------------------------ people
    def _build_people(self) -> None:
        page = Adw.PreferencesPage()
        tab = self.stack.add_titled(page, "people", t("People"))
        tab.set_icon_name("system-users-symbolic")

        intro = Adw.PreferencesGroup(title=t("Who can reach this computer"))
        card = Card(
            t("One config per person"),
            t(
                "Each person gets their own file. Removing one never disturbs the others, "
                "and nobody sees who else is here."
            ),
            "system-users-symbolic",
        )
        self.people_list = Gtk.ListBox()
        self.people_list.add_css_class("boxed-list")
        self.people_list.set_selection_mode(Gtk.SelectionMode.NONE)
        self.people_empty = label(
            t("Nobody yet. Press “Add a person” and send them their file."),
            ("caption", "dim-label"),
            wrap=True,
        )
        self.people_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        self.people_box.append(self.people_empty)
        self.people_box.append(self.people_list)
        card.add(self.people_box)

        add_button = Gtk.Button(label=t("Add a person"))
        add_button.add_css_class("pill")
        add_button.add_css_class("suggested-action")
        add_button.set_halign(Gtk.Align.START)
        add_button.connect("clicked", lambda *_: self.add_person())
        card.add(add_button)
        intro.add(card)
        page.add(intro)

        self.people_note = label("", ("caption", "dim-label"), wrap=True)
        note_group = Adw.PreferencesGroup(title=t("Sharing settings"))
        note_card = Card(t("Sharing settings"))
        note_card.add(self.people_note)
        note_group.add(note_card)
        page.add(note_group)

        log_group = Adw.PreferencesGroup(title=t("Log"))
        log_card = Card(t("Recent events"), icon_name="utilities-terminal-symbolic")
        label_widget = label(
            t("Live connection state is refreshed every few seconds while this page is open."),
            ("caption", "dim-label"),
            wrap=True,
        )
        log_card.add(label_widget)
        log_group.add(log_card)
        page.add(log_group)
        self._redraw_people()

    # ------------------------------------------------------------------- guest
    def _build_guest(self) -> None:
        page = Adw.PreferencesPage()
        tab = self.stack.add_titled(page, "guest", t("Guest"))
        tab.set_icon_name("network-receive-symbolic")

        # Step 1: the code. It carries everything, so the guest pastes one
        # string and Dirin builds the config here - no file is sent or edited.
        join_group = Adw.PreferencesGroup(title=t("1. The code"))
        card = Card(
            t("Paste the code you were given"),
            t(
                "The code starts with D2. It carries the address and the keys, "
                "so Dirin builds the connection here and nothing has to be sent "
                "or edited."
            ),
            "edit-copy-symbolic",
        )
        self.profile_entry = Gtk.Entry()
        self.profile_entry.set_placeholder_text("D2…")
        self.profile_entry.set_direction(Gtk.TextDirection.LTR)
        self.profile_entry.add_css_class("dirin-code")
        self.profile_entry.connect("changed", lambda *_: self._code_changed())
        self.profile_entry.connect("activate", lambda *_: self.use_code())
        card.add(self.profile_entry)

        use_button = Gtk.Button(label=t("Use code"))
        use_button.add_css_class("pill")
        use_button.add_css_class("suggested-action")
        use_button.set_halign(Gtk.Align.START)
        use_button.connect("clicked", lambda *_: self.use_code())
        card.add(use_button)

        # Says early whether the paste is whole, shortened, or a D1 address
        # code, so nobody presses Connect on a half-copied string.
        self.profile_hint = label("", ("caption", "dim-label"), wrap=True)
        card.add(self.profile_hint)
        join_group.add(card)
        page.add(join_group)

        # Same thing, for people holding a file from an older Dirin.
        file_group = Adw.PreferencesGroup(title=t("Or a file"))
        file_card = Card(
            t("Open the dirin.conf file"),
            t("If someone sent you a dirin.conf file instead, open it here."),
            "document-open-symbolic",
        )
        self.file_row = Adw.ActionRow(title=t("No file chosen"))
        self.file_row.add_css_class("property")
        pick_button = Gtk.Button(label=t("Choose file"))
        pick_button.add_css_class("pill")
        pick_button.set_valign(Gtk.Align.CENTER)
        pick_button.connect("clicked", lambda *_: self.pick_config())
        self.file_row.add_suffix(pick_button)
        wrapper = Gtk.ListBox()
        wrapper.add_css_class("boxed-list")
        wrapper.append(self.file_row)
        file_card.add(wrapper)
        file_group.add(file_card)
        page.add(file_group)

        # Step 2: only needed when the host's home IP moved.
        code_group = Adw.PreferencesGroup(title=t("2. New address (optional)"))
        code_card = Card(
            t("Did the address change?"),
            t(
                "If the host says their address changed, paste the new share code "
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

    # -------------------------------------------------------------------- chat
    def _build_chat(self) -> None:
        page = Adw.PreferencesPage()
        tab = self.stack.add_titled(page, "chat", t("Chat"))
        tab.set_icon_name("chat-bubbles-symbolic")

        group = Adw.PreferencesGroup(title=t("Messenger"))
        card = Card(
            t("Only on the tunnel"),
            t(
                "This chat lives inside the tunnel and nowhere else: no relay, no history "
                "on disk. It stops the moment the tunnel stops."
            ),
            "chat-bubbles-symbolic",
        )
        self.chat_state = label(t("Not connected"), ("heading",))
        card.add(self.chat_state)
        self.chat_detail = label("", ("caption", "dim-label"), wrap=True)
        card.add(self.chat_detail)

        self.chat_view = Gtk.TextView(editable=False, cursor_visible=False)
        self.chat_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.chat_view.set_left_margin(4)
        self.chat_view.set_right_margin(4)
        self.chat_buffer = self.chat_view.get_buffer()
        self.chat_tag_mine = self.chat_buffer.create_tag("mine", justify=Gtk.Justification.RIGHT)
        self.chat_tag_theirs = self.chat_buffer.create_tag("theirs", justify=Gtk.Justification.LEFT)
        self.chat_tag_meta = self.chat_buffer.create_tag(
            "meta", scale=0.85, foreground="#9a9996"
        )
        chat_scroll = Gtk.ScrolledWindow()
        chat_scroll.set_min_content_height(300)
        chat_scroll.set_child(self.chat_view)
        card.add(chat_scroll)

        entry_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.chat_entry = Gtk.Entry()
        self.chat_entry.set_hexpand(True)
        self.chat_entry.set_placeholder_text(t("Write a message…"))
        self.chat_entry.connect("activate", lambda *_: self.send_chat())
        entry_row.append(self.chat_entry)
        send = Gtk.Button(label=t("Send"))
        send.add_css_class("suggested-action")
        send.add_css_class("pill")
        send.connect("clicked", lambda *_: self.send_chat())
        entry_row.append(send)
        card.add(entry_row)
        group.add(card)
        page.add(group)

    # ------------------------------------------------------------------- utils
    def _log(self, text: str) -> None:
        buffer = getattr(self, "log_buffer", None)
        if buffer is None:
            return
        if not self.busy and threading.current_thread() is threading.main_thread():
            self._append(buffer, text)
        else:
            GLib.idle_add(self._append, buffer, text)

    def _guest_log_line(self, text: str) -> None:
        buffer = getattr(self, "guest_log_buffer", None)
        if buffer is not None:
            GLib.idle_add(self._append, buffer, text)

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

    # ------------------------------------------------------------------- host
    def _apply_switch(self, on: bool, initial: bool = False) -> None:
        """Reflect the host state in the hero without firing the handler."""
        if getattr(self, "host_switch", None) is None:
            return
        self.host_switch.handler_block_by_func(self._on_switch)
        self.host_switch.set_active(on)
        self.host_switch.handler_unblock_by_func(self._on_switch)
        if on:
            self.hero_title.set_label(t("Hosting is on"))
        else:
            self.hero_title.set_label(t("Hosting is off"))

    def _on_switch(self, switch: Gtk.Switch, _param) -> None:
        if self.busy:
            switch.handler_block_by_func(self._on_switch)
            switch.set_active(self.settings.host_enabled)
            switch.handler_unblock_by_func(self._on_switch)
            return
        if switch.get_active():
            self.start_host()
        else:
            self._stop_host()

    def start_host(self) -> None:
        if self.busy:
            return
        if not self.state.enabled_peers():
            self._toast(t("Add at least one person first"))
            self._apply_switch(False)
            return
        self.busy = True
        self.host_switch.set_sensitive(False)
        self._log(t("Starting the tunnel…"))

        def work() -> None:
            self.settings.host_enabled = True
            self.settings.save()
            result = engine.apply(self.settings, self.state, log=self._log)
            GLib.idle_add(self._after_apply, result, True)

        self._background(work)

    def _stop_host(self) -> None:
        self.busy = True
        self.host_switch.set_sensitive(False)
        self._log(t("Stopping the tunnel…"))

        def work() -> None:
            result = engine.stop_hosting(self.settings, self.state, log=self._log)
            GLib.idle_add(self._after_apply, result, False)

        self._background(work)

    def _after_apply(self, result: engine.ApplyResult, wanted_on: bool) -> bool:
        self.busy = False
        if getattr(self, "host_switch", None) is not None:
            self.host_switch.set_sensitive(True)
        if result.ok:
            self._toast(t("Hosting is on") if wanted_on else t("Hosting is off"))
        else:
            self._toast(t("Hosting is off") if not wanted_on else t("The tunnel did not start"))
            if result.error:
                self._log(t("Error: {reason}").format(reason=result.error))
        if wanted_on:
            self.settings.host_enabled = True
        else:
            self.settings.host_enabled = False
        self._apply_switch(self.settings.host_enabled)
        if not wanted_on and self.messenger is not None:
            self.messenger.stop()
        self.refresh()
        return False

    def _open_bundle(self) -> None:
        def work() -> None:
            try:
                path = engine.build_client_bundle(self.settings, self.state, log=self._log)
                engine.open_folder(path.parent)
                GLib.idle_add(self._toast, t("The package is ready"))
            except (OSError, ValueError) as exc:
                GLib.idle_add(
                    self._log,
                    t("Building the package failed: {reason}").format(reason=exc),
                )

        self._background(work)

    # ------------------------------------------------------------------ people
    def add_person(self) -> None:
        dialog = Adw.MessageDialog(
            transient_for=self,
            heading=t("Add a person"),
            body=t("Their name is only for you; it shows in this list and in the chat."),
        )
        dialog.add_response("cancel", t("Cancel"))
        dialog.add_response("add", t("Add"))
        dialog.set_response_appearance("add", Adw.ResponseAppearance.SUGGESTED)
        dialog.set_default_response("add")
        dialog.set_close_response("cancel")

        entry = Adw.EntryRow(title=t("Person's name"))
        wrapper = Gtk.ListBox()
        wrapper.add_css_class("boxed-list")
        wrapper.append(entry)
        dialog.set_extra_child(wrapper)

        def on_response(_dialog, response: str) -> None:
            if response != "add":
                return
            name = entry.get_text().strip()
            if not name:
                self._toast(t("Enter a name"))
                return
            self._add_person(name)

        dialog.connect("response", on_response)
        dialog.present(self)

    def _add_person(self, name: str) -> None:
        try:
            peer = self.state.add_peer(name, self.settings.subnet, self.settings.host_ip)
        except ValueError as exc:
            self._toast(str(exc))
            return
        self.state.save()
        self._log(t("Added {name} at {ip}").format(name=peer.name, ip=peer.ip))
        self._redraw_people()
        if self.settings.host_enabled:
            self._resync(t("Reconnecting the tunnel for the new person…"))

    def _remove_person(self, row: engine.PeerStatus) -> None:
        dialog = Adw.MessageDialog(
            transient_for=self,
            heading=t("Remove {name}?").format(name=row.name),
            body=t("Their config stops working. The others are not touched."),
        )
        dialog.add_response("cancel", t("Cancel"))
        dialog.add_response("remove", t("Remove"))
        dialog.set_response_appearance("remove", Adw.ResponseAppearance.DESTRUCTIVE)
        dialog.set_close_response("cancel")

        def on_response(_dialog, response: str) -> None:
            if response != "remove":
                return
            if self.state.remove_peer(row.id):
                self.state.save()
                self._log(t("Removed {name}").format(name=row.name))
                self._redraw_people()
                if self.settings.host_enabled:
                    self._resync(t("Reconnecting the tunnel after the change…"))

        dialog.connect("response", on_response)
        dialog.present(self)

    def _toggle_person(self, row: engine.PeerStatus, enabled: bool) -> None:
        peer = self.state.peer(row.id)
        if peer is None or peer.enabled == enabled:
            return
        peer.enabled = enabled
        self.state.save()
        self._log(
            t("{name} is now {state}").format(
                name=peer.name, state=t("allowed") if enabled else t("blocked")
            )
        )
        self._redraw_people()
        if self.settings.host_enabled:
            self._resync(t("Bringing the tunnel up with the new settings…"))

    def _resync(self, message: str) -> None:
        self._log(message)

        def work() -> None:
            engine.apply(self.settings, self.state, log=self._log, build_bundle=False)
            GLib.idle_add(self.refresh)

        self._background(work)

    def _send_bundle(self, row: engine.PeerStatus) -> None:
        peer = self.state.peer(row.id)
        if peer is None:
            return
        if not self.state.endpoint:
            self._toast(t("There is no public IP yet"))
            return

        def work() -> None:
            try:
                path = engine.build_peer_bundle(self.settings, self.state, peer, log=self._log)
                engine.open_folder(path.parent)
                GLib.idle_add(
                    self._toast, t("The file for {name} is ready").format(name=peer.name)
                )
            except (OSError, ValueError) as exc:
                GLib.idle_add(
                    self._log, t("Building the package failed: {reason}").format(reason=exc)
                )

        self._background(work)

    def _redraw_people(self) -> None:
        if getattr(self, "people_list", None) is None:
            return
        while child := self.people_list.get_first_child():
            self.people_list.remove(child)
        statuses = self.snapshot.peers if self.snapshot else [
            engine.PeerStatus(
                id=peer.id, name=peer.name, ip=peer.ip, enabled=peer.enabled
            )
            for peer in self.state.peers
        ]
        if statuses:
            self.people_empty.set_visible(False)
        else:
            self.people_empty.set_visible(True)
        for row in statuses:
            self.people_list.append(
                PeerRow(
                    row,
                    on_bundle=self._send_bundle,
                    on_remove=self._remove_person,
                    on_toggle=self._toggle_person,
                )
            )
        enabled = len([p for p in self.state.peers if p.enabled])
        self.people_note.set_label(
            t(
                "{count} people can reach this computer. Everyone reaches the whole home "
                "network because “The whole home network” is on in Preferences."
            ).format(count=n(enabled))
        )

    # ------------------------------------------------------------------ refresh
    def refresh(self) -> None:
        if self.busy:
            return
        self.busy = True
        if getattr(self, "refresh_button", None) is not None:
            self.refresh_button.set_sensitive(False)
        self._log(t("Checking the status…"))

        def work() -> None:
            snap = engine.snapshot(self.settings, self.state, log=self._log, want_root=True)
            GLib.idle_add(self._apply_snapshot, snap)

        self._background(work)

    def _apply_snapshot(self, snap: engine.Snapshot) -> bool:
        self.snapshot = snap
        self.busy = False
        if getattr(self, "refresh_button", None) is not None:
            self.refresh_button.set_sensitive(True)

        items = diagnose.checks(self.settings, self.state, snap, self.port_info)
        title, detail = diagnose.headline(items)
        self.hero_detail.set_label(detail)
        self.cgnat_banner.set_revealed(bool(snap.cgnat))
        self._apply_switch(snap.tunnel_up)

        if snap.tunnel_up:
            online = snap.online_count
            if online:
                meta = t("{count} of {total} people are online").format(
                    count=n(online), total=n(len(snap.peers))
                )
            else:
                meta = t("Waiting for the first person to connect")
            self.hero_meta.set_label(f"{t('Hosting')} · {meta} · {_ago(snap.peer_seen)}")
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

        self._redraw_people()
        self._update_chat_state()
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
        ip = netinfo.local_net().ip or self.settings.host_ip
        address = self.settings.router_address or t("the router")
        steps = [
            t("Open {address} in a browser and sign in.").format(address=address),
            t("Find the Port Forwarding or Virtual Server page."),
            t("Add a rule: external port {port}, internal port {port}, protocol UDP.").format(port=port),
            t("Point it at {ip}, this computer.").format(ip=ip),
            t("Save, then press Refresh here."),
        ]
        self.guide_label.set_label("\n".join(f"{n(i + 1)}. {s}" for i, s in enumerate(steps)))
        self.guide.set_reveal_child(True)

    # ----------------------------------------------------------------- settings
    def _open_settings(self, *_args) -> None:
        """A normal dialog with Save and Cancel.

        Adw.PreferencesDialog has no Save button at all: it only has a close
        button, so binding a save to "closed" meant every cancel was a save.
        This is an Adw.Dialog with its own header and two real buttons.
        """
        dialog = Adw.Dialog()
        dialog.set_title(t("Preferences"))
        dialog.set_content_width(600)
        dialog.set_content_height(700)

        toolbar = Adw.ToolbarView()
        header = Adw.HeaderBar()
        header.set_title_widget(Adw.WindowTitle(title=t("Preferences")))
        cancel = Gtk.Button(label=t("Cancel"))
        save = Gtk.Button(label=t("Save"))
        save.add_css_class("suggested-action")
        header.pack_start(cancel)
        header.pack_end(save)
        toolbar.add_top_bar(header)

        pages = Adw.PreferencesPage()
        toolbar.set_content(pages)
        dialog.set_child(toolbar)

        general = Adw.PreferencesGroup(title=t("General"))
        general.title = t("General")
        language_row = Adw.ComboRow(title=t("Interface language"))
        names = Gtk.StringList()
        for _code, name in LANGUAGES:
            names.append(name)
        language_row.set_model(names)
        language_row.set_selected(1 if self.settings.language.startswith("fa") else 0)
        general.add(language_row)

        name_row = Adw.EntryRow(title=t("Your name"))
        name_row.set_text(self.settings.peer_name)
        general.add(name_row)
        pages.add(general)

        tunnel = Adw.PreferencesGroup(
            title=t("Tunnel address"),
            description=t("Only change this when it clashes with another network."),
        )
        port_row = Adw.SpinRow.new_with_range(1024, 65535, 1)
        port_row.set_title(t("UDP port"))
        port_row.set_subtitle(t("People reach this port from the internet"))
        port_row.set_value(self.settings.port)
        tunnel.add(port_row)

        subnet_row = Adw.EntryRow()
        subnet_row.set_title(t("Tunnel network"))
        subnet_row.set_text(self.settings.subnet)
        tunnel.add(subnet_row)

        mtu_row = Adw.SpinRow.new_with_range(1280, 1500, 10)
        mtu_row.set_title("MTU")
        mtu_row.set_subtitle(t("Smaller is steadier on weak internet"))
        mtu_row.set_value(self.settings.mtu)
        tunnel.add(mtu_row)
        pages.add(tunnel)

        access = Adw.PreferencesGroup(title=t("What people can reach"))
        share_lan_row = Adw.SwitchRow()
        share_lan_row.set_title(t("The whole home network"))
        share_lan_row.set_subtitle(
            t("Local sites and game servers on other devices become reachable")
        )
        share_lan_row.set_active(self.settings.share_lan)
        access.add(share_lan_row)

        route_all_row = Adw.SwitchRow()
        route_all_row.set_title(t("Route all internet through here"))
        route_all_row.set_subtitle(t("Slower and rarely needed"))
        route_all_row.set_active(self.settings.route_all)
        access.add(route_all_row)
        pages.add(access)

        chat_group = Adw.PreferencesGroup(
            title=t("Messenger"),
            description=t("The chat only listens inside the tunnel."),
        )
        chat_row = Adw.SwitchRow()
        chat_row.set_title(t("Built-in messenger"))
        chat_row.set_active(self.settings.messenger_enabled)
        chat_group.add(chat_row)
        pages.add(chat_group)

        router_page = Adw.PreferencesGroup(
            title=t("Automatic setup"),
            description=t("Open the port and keep it open without manual work."),
        )
        auto_row = Adw.SwitchRow()
        auto_row.set_title(t("Configure automatically"))
        auto_row.set_active(self.settings.manage_router)
        router_page.add(auto_row)

        addr_row = Adw.EntryRow()
        addr_row.set_title(t("Router panel address"))
        addr_row.set_text(self.settings.router_address)
        router_page.add(addr_row)

        user_row = Adw.EntryRow()
        user_row.set_title(t("Router username"))
        user_row.set_text(self.settings.router_username)
        router_page.add(user_row)

        pass_row = Adw.PasswordEntryRow()
        pass_row.set_title(t("Router password (optional)"))
        pass_row.set_text(self.settings.router_password)
        pass_row.set_tooltip_text(
            t("The password stays on this computer with 0600 permissions")
        )
        router_page.add(pass_row)
        pages.add(router_page)

        def apply(*_a) -> None:
            s = self.settings
            selected = language_row.get_selected()
            code = LANGUAGES[min(selected, len(LANGUAGES) - 1)][0]
            old_subnet = s.subnet
            s.port = int(port_row.get_value())
            subnet = subnet_row.get_text().strip()
            if subnet:
                s.subnet = subnet
                parts = subnet.split("/")[0].rsplit(".", 1)
                if len(parts) == 2 and parts[1].isdigit():
                    base = parts[0]
                    s.host_ip = f"{base}.1"
            s.mtu = int(mtu_row.get_value())
            s.share_lan = share_lan_row.get_active()
            s.route_all = route_all_row.get_active()
            s.peer_name = name_row.get_text().strip()
            s.manage_router = auto_row.get_active()
            s.router_address = addr_row.get_text().strip() or s.router_address
            s.router_username = user_row.get_text().strip() or s.router_username
            s.router_password = pass_row.get_text()
            s.messenger_enabled = chat_row.get_active()
            s.save()
            if s.subnet != old_subnet:
                self.state.renumber(s.subnet, s.host_ip)
                self.state.save()
            if code != s.language:
                self.set_language_code(code)
            else:
                self._toast(t("Settings saved"))
            if self.settings.host_enabled:
                self._resync(t("Applying the new settings…"))
            else:
                self.refresh()

        def close_cancel(*_a) -> None:
            dialog.close()

        save.connect("clicked", lambda *_: (apply(), dialog.close()))
        cancel.connect("clicked", close_cancel)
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

    def _code_changed(self) -> None:
        """Say what the pasted string is before anyone presses Connect."""
        if getattr(self, "profile_hint", None) is None:
            return
        text = self.profile_entry.get_text().strip()
        if not text:
            self.profile_hint.set_label("")
            return
        if sharecode.looks_like_profile(text):
            try:
                sharecode.decode_profile(text)
            except sharecode.ShareCodeError as exc:
                self.profile_hint.set_label(str(exc))
                return
            self.profile_hint.set_label(t("The code is complete; press Use code"))
            return
        normalised = sharecode.normalise(text)
        if normalised.startswith(sharecode.PROFILE_PREFIX):
            self.profile_hint.set_label(
                t("The code is incomplete: copy the whole thing without a line break")
            )
            return
        if normalised.startswith(sharecode.PREFIX):
            self.profile_hint.set_label(
                t("This is a D1 address code. It only says where to connect; use step 2.")
            )
            return
        self.profile_hint.set_label(t("A D2 code starts with D2 and is one long line"))

    def use_code(self) -> None:
        """Build the whole guest config from one pasted D2 code."""
        text = self.profile_entry.get_text().strip()
        if not text:
            self._toast(t("Nothing was entered"))
            return
        parsed = guest.parse_input(text)
        if not parsed.ok:
            self._toast(parsed.reason)
            self._guest_log_line(parsed.reason)
            return
        if not parsed.used_code:
            # A D1 code alone carries no keys, so the file stays the way in.
            self._toast(parsed.reason or t("The code only carries the address. You also need the host public key or their config file."))
            return
        self._use_config_text(parsed.text, "D2 code")
        self._host_public = ""
        self.imported_name = "D2 code"
        self.file_row.set_title(t("Code loaded"))
        self.file_row.set_subtitle(
            t("The code is ready; press Connect")
        )
        self.join_button.set_sensitive(True)
        self._guest_log_line(
            t("Code loaded: {endpoint}:{port}").format(
                endpoint=parsed.endpoint, port=n(parsed.port)
            )
        )
        self.profile_hint.set_label(t("The code is complete; press Use code"))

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
            subnet=guest.subnet_of(values.get("address", "")),
            host_name=values.get("comment", ""),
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
        self._start_messenger()
        self._poll_guest()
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

    # --------------------------------------------------------------------- chat
    def _start_messenger(self) -> None:
        """Bind the messenger to the tunnel address of this machine."""
        if not self.settings.messenger_enabled:
            return
        if self.messenger is not None and self.messenger.running:
            return
        bind = self._tunnel_ip()
        if not bind:
            return
        self.messenger = messenger.Messenger(
            self.settings,
            self.state,
            bind_ip=bind,
            log=self._chat_log,
            on_message=lambda _m: GLib.idle_add(self._render_chat),
        )
        self.messenger.start()
        self._update_chat_state()

    def _tunnel_ip(self) -> str:
        if self.settings.host_enabled and netinfo.tunnel_running(self.settings.interface):
            return self.settings.host_ip
        state = guest.tunnel_state()
        if state.get("up"):
            values = guest.read_config(guest.load_saved_config())
            address = values.get("address", "")
            return address.split("/")[0].strip()
        return ""

    def _chat_log(self, text: str) -> None:
        self._log(text)

    def _update_chat_state(self) -> None:
        if getattr(self, "chat_state", None) is None:
            return
        if self.messenger is not None and self.messenger.running:
            self.chat_state.set_label(t("Ready"))
            self.chat_detail.set_label(
                t("Listening on {ip}:{port} inside the tunnel.").format(
                    ip=self.messenger.bind_ip, port=n(self.messenger.port)
                )
            )
        else:
            self.chat_state.set_label(t("Not connected"))
            self.chat_detail.set_label(
                t("Start hosting or connect as a guest; the chat appears with the tunnel.")
            )

    def _render_chat(self) -> bool:
        if getattr(self, "chat_buffer", None) is None or self.messenger is None:
            return False
        last = self.messenger.history[-1].id if self.messenger.history else ""
        if last == self._last_chat_id:
            return False
        self._last_chat_id = last
        self.chat_buffer.set_text("")
        for message in self.messenger.history[-120:]:
            meta = f"{message.sender} · {_clock(message.at)}\n"
            end = self.chat_buffer.get_end_iter()
            self.chat_buffer.insert_with_tags(end, meta, self.chat_tag_meta)
            end = self.chat_buffer.get_end_iter()
            self.chat_buffer.insert_with_tags(
                end,
                message.text + "\n\n",
                self.chat_tag_mine if message.mine else self.chat_tag_theirs,
            )
        end_iter = self.chat_buffer.get_end_iter()
        self.chat_view.scroll_to_iter(end_iter, 0.0, False, 0.0, 1.0)
        self._update_chat_state()
        return False

    def send_chat(self) -> None:
        text = self.chat_entry.get_text().strip()
        if not text:
            return
        if self.messenger is None or not self.messenger.running:
            self._toast(t("The tunnel is not up yet"))
            return
        sent = self.messenger.send_all(text)
        if sent == 0:
            self._toast(t("Nobody is connected on the tunnel"))
            return
        self.chat_entry.set_text("")
        self._render_chat()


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
