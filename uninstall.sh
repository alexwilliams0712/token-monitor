#!/usr/bin/env bash
# Stop token-monitor, remove autostart and the private venv.
set -euo pipefail

prefix="${XDG_DATA_HOME:-$HOME/.local/share}/token-monitor"
case "$(uname -s)" in
  Darwin)
    plist="$HOME/Library/LaunchAgents/com.alexwilliams0712.token-monitor.plist"
    launchctl bootout "gui/$(id -u)" "$plist" 2>/dev/null || true
    rm -f "$plist"
    ;;
  Linux)
    pkill -f "$prefix/venv/bin/token-monitor" 2>/dev/null || true
    rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/token-monitor.desktop"
    ;;
esac
rm -rf "$prefix"
echo "token-monitor removed."
