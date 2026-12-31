#!/usr/bin/env bash
# Build the installable .deb for Dirin (Rust core + native Rust iced UI). Run from the project root.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)}"
ARCH="${ARCH:-amd64}"
NAME="dirin"
APP_ID="studio.persianbear.dirin"
PKG="build/${NAME}_${VERSION}_${ARCH}"
OUT="dist"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
BIN_DIR="$TARGET_DIR/release"

echo "Building Dirin $VERSION ($ARCH) with Rust..."
cargo build --release --locked -p dirin-app -p dirin-mcp -p dirin-helper

for bin in dirin dirin-mcp dirin-helper; do
    if [ ! -x "$BIN_DIR/$bin" ]; then
        echo "error: missing $BIN_DIR/$bin" >&2
        exit 1
    fi
done

rm -rf "build/${NAME}_${VERSION}_${ARCH}"
mkdir -p "$PKG/DEBIAN" \
         "$PKG/usr/lib/dirin" \
         "$PKG/usr/bin" \
         "$PKG/usr/share/applications" \
         "$PKG/usr/share/doc/$NAME" \
         "$PKG/usr/lib/systemd/system" \
         "$PKG/usr/share/polkit-1/actions"

# ---- app binaries ------------------------------------------------------
install -m 755 "$BIN_DIR/dirin"        "$PKG/usr/lib/dirin/dirin"
install -m 755 "$BIN_DIR/dirin-helper" "$PKG/usr/lib/dirin/dirin-helper"
install -m 755 "$BIN_DIR/dirin-mcp"    "$PKG/usr/lib/dirin/dirin-mcp"
ln -s /usr/lib/dirin/dirin-mcp "$PKG/usr/bin/dirin-mcp"

# ---- launcher, desktop entry, icons ------------------------------------
install -m 755 packaging/dirin "$PKG/usr/bin/dirin"
install -m 644 packaging/dirin.desktop "$PKG/usr/share/applications/$APP_ID.desktop"

for size in 16 24 32 48 64 128 256 512; do
    src="packaging/icons/dirin-${size}.png"
    [ -f "$src" ] || continue
    install -d "$PKG/usr/share/icons/hicolor/${size}x${size}/apps"
    install -m 644 "$src" "$PKG/usr/share/icons/hicolor/${size}x${size}/apps/dirin.png"
done
install -d "$PKG/usr/share/icons/hicolor/scalable/apps"
install -m 644 packaging/icons/dirin.svg "$PKG/usr/share/icons/hicolor/scalable/apps/dirin.svg"

# ---- systemd units (installed, enabled on first host setup) ------------
install -m 644 packaging/dirin-watch.service "$PKG/usr/lib/systemd/system/dirin-watch.service"
install -m 644 packaging/dirin-watch.timer "$PKG/usr/lib/systemd/system/dirin-watch.timer"

# ---- polkit policy so the Rust helper can run without a terminal --------
cat > "$PKG/usr/share/polkit-1/actions/studio.persianbear.dirin.policy" <<'POLICY'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policyconfig PUBLIC
 "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd">
<policyconfig>
  <vendor>PersianBearStudio</vendor>
  <action id="studio.persianbear.dirin.host">
    <description>Configure the Dirin host tunnel</description>
    <description xml:lang="fa">راه‌اندازی تونل میزبان دیرین</description>
    <message>Dirin needs administrator rights to configure WireGuard, the firewall and the background watcher.</message>
    <message xml:lang="fa">دیرین برای تنظیم WireGuard و فایروال به دسترسی مدیر نیاز دارد.</message>
    <defaults>
      <allow_any>auth_admin</allow_any>
      <allow_inactive>auth_admin</allow_inactive>
      <allow_active>auth_admin</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">/usr/lib/dirin/dirin-helper</annotate>
  </action>
  <action id="studio.persianbear.dirin.guest">
    <description>Bring the Dirin guest tunnel up or down</description>
    <description xml:lang="fa">اتصال تونل مهمان دیرین</description>
    <message>Dirin needs administrator rights to start or stop the guest tunnel and its firewall rule.</message>
    <message xml:lang="fa">دیرین برای روشن یا خاموش کردن تونل مهمان و قاعده‌ی فایروال آن به دسترسی مدیر نیاز دارد.</message>
    <defaults>
      <allow_any>auth_admin</allow_any>
      <allow_inactive>auth_admin</allow_inactive>
      <allow_active>auth_admin</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">/usr/lib/dirin/dirin-helper</annotate>
  </action>
</policyconfig>
POLICY
chmod 644 "$PKG/usr/share/polkit-1/actions/studio.persianbear.dirin.policy"

# ---- docs --------------------------------------------------------------
install -m 644 README.md README.fa.md LICENSE SECURITY.md CHANGELOG.md "$PKG/usr/share/doc/$NAME/"
install -m 644 crates/dirin-app/assets/fonts/OFL.txt "$PKG/usr/share/doc/$NAME/OFL-Vazirmatn.txt"
gzip -9 -n -f "$PKG/usr/share/doc/$NAME/CHANGELOG.md" 2>/dev/null || true

# ---- control -----------------------------------------------------------
SIZE="$(du -sk "$PKG" | cut -f1)"
cat > "$PKG/DEBIAN/control" <<CONTROL
Package: $NAME
Version: $VERSION
Section: net
Priority: optional
Architecture: $ARCH
Depends: wireguard-tools, iproute2, pkexec | policykit-1
Recommends: firewalld | ufw | nftables | iptables, xdg-utils, zenity | kdialog, grim | imagemagick, pipewire-bin | pulseaudio-utils | alsa-utils, wl-clipboard | xclip
Suggests: network-manager
Maintainer: PersianBearStudio <persianbearstudio@users.noreply.github.com>
Installed-Size: $SIZE
Homepage: https://github.com/PersianBearStudio/dirin
Description: Dirin - your own home network from anywhere
 A self-hosted WireGuard tunnel and full messenger (text, files, voice
 calls, screen sharing) with a native Rust UI on Linux and Windows (no
 WebView or browser engine). It also ships an MCP server for AI agents
 (dirin-mcp) and can
 configure the router port forward automatically when the router
 supports UPnP or NAT-PMP.
CONTROL

mkdir -p "$PKG/DEBIAN"
cat > "$PKG/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if [ -d /usr/share/icons/hicolor ]; then
    (command -v gtk-update-icon-cache >/dev/null 2>&1 &&
        gtk-update-icon-cache -q -t /usr/share/icons/hicolor) || true
fi
if [ -d /usr/share/applications ]; then
    rm -f /usr/share/applications/dirin.desktop
    (command -v update-desktop-database >/dev/null 2>&1 &&
        update-desktop-database -q /usr/share/applications) || true
fi
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload >/dev/null 2>&1 || true
fi
exit 0
POSTINST
chmod 755 "$PKG/DEBIAN/postinst"

cat > "$PKG/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -e
if [ "$1" = remove ] && [ -d /run/systemd/system ]; then
    systemctl stop dirin-watch.timer >/dev/null 2>&1 || true
    systemctl disable dirin-watch.timer >/dev/null 2>&1 || true
fi
exit 0
PRERM
chmod 755 "$PKG/DEBIAN/prerm"

mkdir -p "$OUT"
fakeroot dpkg-deb --build --root-owner-group "$PKG" \
    "$OUT/${NAME}_${VERSION}_${ARCH}.deb"
echo "built: $OUT/${NAME}_${VERSION}_${ARCH}.deb"
dpkg-deb --info "$OUT/${NAME}_${VERSION}_${ARCH}.deb" | sed -n '1,20p'
