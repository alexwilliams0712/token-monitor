#!/usr/bin/env bash
# Install token-monitor into a private venv and start it at login.
set -euo pipefail

repo="$(cd "$(dirname "$0")" && pwd)"
prefix="${XDG_DATA_HOME:-$HOME/.local/share}/token-monitor"
venv="$prefix/venv"
bin="$venv/bin/token-monitor"

case "$(uname -s)" in
  Darwin)
    python3 -m venv "$venv"
    "$venv/bin/pip" install --quiet --upgrade "$repo"
    plist="$HOME/Library/LaunchAgents/com.alexwilliams0712.token-monitor.plist"
    mkdir -p "$(dirname "$plist")"
    cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.alexwilliams0712.token-monitor</string>
  <key>ProgramArguments</key><array><string>$bin</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
PLIST
    launchctl bootout "gui/$(id -u)" "$plist" 2>/dev/null || true
    launchctl bootstrap "gui/$(id -u)" "$plist"
    ;;
  Linux)
    # PyGObject and AppIndicator come from the distro, so the venv sees system packages.
    pkgs=(python3-venv python3-gi gir1.2-gtk-3.0 gir1.2-ayatanaappindicator3-0.1 gnome-shell-extension-appindicator)
    missing=()
    for pkg in "${pkgs[@]}"; do dpkg -s "$pkg" >/dev/null 2>&1 || missing+=("$pkg"); done
    if ((${#missing[@]})); then sudo apt-get install -y "${missing[@]}"; fi
    gnome-extensions enable ubuntu-appindicators@ubuntu.com 2>/dev/null || true
    /usr/bin/python3 -m venv --system-site-packages "$venv"
    "$venv/bin/pip" install --quiet --upgrade "$repo"
    desktop="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/token-monitor.desktop"
    mkdir -p "$(dirname "$desktop")"
    cat > "$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Token Monitor
Exec=$bin
X-GNOME-Autostart-enabled=true
NoDisplay=true
DESKTOP
    pkill -f "$bin" 2>/dev/null || true
    nohup "$bin" >/dev/null 2>&1 &
    ;;
  *) echo "unsupported OS: $(uname -s)" >&2; exit 1 ;;
esac

echo "token-monitor installed and running."
