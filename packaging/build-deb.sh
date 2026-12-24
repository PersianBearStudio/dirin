#!/usr/bin/env bash
# Build the installable .deb for Dirin. Run from the project root.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-$(/usr/bin/python3 -c 'import sys; sys.path.insert(0,"."); from dirin import __version__; print(__version__)')}"
ARCH="${ARCH:-amd64}"
NAME="dirin"
APP_ID="io.github.PersianBearStudio.Dirin"
PKG="build/${NAME}_${VERSION}_${ARCH}"
OUT="dist"

rm -rf "build"
mkdir -p "$PKG/DEBIAN" \
         "$PKG/usr/lib/dirin" \
         "$PKG/usr/bin" \
         "$PKG/usr/share/applications" \
         "$PKG/usr/share/doc/$NAME" \
         "$PKG/usr/lib/systemd/system" \
         "$PKG/usr/share/polkit-1/actions"

# ---- app ---------------------------------------------------------------
install -d "$PKG/usr/lib/dirin/dirin"
install -m 644 dirin/*.py "$PKG/usr/lib/dirin/dirin/"
rm -f "$PKG/usr/lib/dirin/dirin/__pycache__"/*.pyc 2>/dev/null || true
find "$PKG/usr/lib/dirin" -name '__pycache__' -type d -prune -exec rm -rf {} +

install -d "$PKG/usr/lib/dirin/host" "$PKG/usr/lib/dirin/client"
install -m 755 host/dirin-root.py host/dirin-guest-root.py "$PKG/usr/lib/dirin/host/"
install -m 644 host/dirin-watch.py "$PKG/usr/lib/dirin/host/"
install -m 644 client/* "$PKG/usr/lib/dirin/client/"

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
sed 's#@DIRIN_DIR@#/usr/lib/dirin#g' packaging/dirin-watch.service \
    > "$PKG/usr/lib/systemd/system/dirin-watch.service"
install -m 644 packaging/dirin-watch.timer "$PKG/usr/lib/systemd/system/dirin-watch.timer"

# ---- polkit policy so the root helpers can run without a terminal ------
cat > "$PKG/usr/share/polkit-1/actions/io.github.PersianBearStudio.Dirin.policy" <<'POLICY'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policyconfig PUBLIC
 "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd">
<policyconfig>
  <vendor>Dirin</vendor>
  <action id="io.github.PersianBearStudio.Dirin.host">
    <description>Configure the Dirin host tunnel</description>
    <description xml:lang="fa">راه‌اندازی تونل میزبان دیرین</description>
    <message>Dirin needs administrator rights to configure WireGuard, the firewall and the background watcher.</message>
    <message xml:lang="fa">دیرین برای تنظیم WireGuard و فایروال به دسترسی مدیر نیاز دارد.</message>
    <defaults>
      <allow_any>auth_admin</allow_any>
      <allow_inactive>auth_admin</allow_inactive>
      <allow_active>auth_admin</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">/usr/lib/dirin/host/dirin-root.py</annotate>
  </action>
  <action id="io.github.PersianBearStudio.Dirin.guest">
    <description>Bring the Dirin guest tunnel up or down</description>
    <description xml:lang="fa">اتصال تونل مهمان دیرین</description>
    <message>Dirin needs administrator rights to start the guest tunnel.</message>
    <message xml:lang="fa">دیرین برای روشن کردن تونل مهمان به دسترسی مدیر نیاز دارد.</message>
    <defaults>
      <allow_any>auth_admin</allow_any>
      <allow_inactive>auth_admin</allow_inactive>
      <allow_active>auth_admin</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">/usr/lib/dirin/host/dirin-guest-root.py</annotate>
  </action>
</policyconfig>
POLICY

# ---- docs --------------------------------------------------------------
install -m 644 README.md README.fa.md LICENSE SECURITY.md CHANGELOG.md "$PKG/usr/share/doc/$NAME/"
gzip -9 -n -f "$PKG/usr/share/doc/$NAME/CHANGELOG.md" 2>/dev/null || true

# ---- control -----------------------------------------------------------
SIZE="$(du -sk "$PKG" | cut -f1)"
cat > "$PKG/DEBIAN/control" <<CONTROL
Package: $NAME
Version: $VERSION
Section: net
Priority: optional
Architecture: $ARCH
Depends: python3 (>= 3.10), python3-gi, gir1.2-gtk-4.0 (>= 4.10), gir1.2-adw-1 (>= 1.4), wireguard-tools, iproute2, pkexec | policykit-1
Recommends: firewalld | ufw | nftables | iptables
Suggests: network-manager
Maintainer: PersianBear Studio <persianbearstudio@users.noreply.github.com>
Installed-Size: $SIZE
Homepage: https://github.com/PersianBearStudio/dirin
Description: Dirin - your own home network from anywhere
 A self hosted WireGuard tunnel that lets someone outside your home reach
 your LAN services with no account and no cloud relay. The app runs as
 host (share your network) or guest (join with a config file or a short
 code), can configure the router port forward automatically when the
 router supports it, and explains in plain words what still blocks
 hosting when it cannot.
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
    # Older builds shipped "dirin.desktop"; the entry is now named after the
    # app id so the shell and Dash to Panel match it to the running window.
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
