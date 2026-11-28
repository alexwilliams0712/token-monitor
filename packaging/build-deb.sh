#!/usr/bin/env bash
# Build dist/token-monitor_<version>_all.deb from the source tree.
set -euo pipefail

version="$1"
repo="$(cd "$(dirname "$0")/.." && pwd)"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT

install -d "$root/DEBIAN" "$root/usr/bin" "$root/usr/lib/token-monitor" "$root/etc/xdg/autostart" "$root/usr/share/doc/token-monitor"
cp -r "$repo/src/token_monitor" "$root/usr/lib/token-monitor/"
find "$root" -name __pycache__ -prune -exec rm -rf {} +
install -m 644 "$repo/packaging/token-monitor.desktop" "$root/etc/xdg/autostart/"
install -m 644 "$repo/README.md" "$repo/LICENSE.md" "$root/usr/share/doc/token-monitor/"
cat > "$root/usr/bin/token-monitor" <<'SH'
#!/bin/sh
PYTHONPATH=/usr/lib/token-monitor exec /usr/bin/python3 -m token_monitor "$@"
SH
chmod 755 "$root/usr/bin/token-monitor"
cat > "$root/DEBIAN/control" <<CONTROL
Package: token-monitor
Version: $version
Section: utils
Priority: optional
Architecture: all
Depends: python3 (>= 3.10), python3-gi, python3-pil, gir1.2-gtk-3.0, gir1.2-ayatanaappindicator3-0.1
Recommends: gnome-shell-extension-appindicator
Maintainer: alexwilliams0712 <36959865+alexwilliams0712@users.noreply.github.com>
Homepage: https://github.com/alexwilliams0712/token-monitor
Description: Claude and Codex plan usage in the top bar
 Shows two circles that fill clockwise as Claude and Codex usage grows.
CONTROL

mkdir -p "$repo/dist"
dpkg-deb --root-owner-group --build "$root" "$repo/dist/token-monitor_${version}_all.deb"
