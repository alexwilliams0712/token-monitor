#!/usr/bin/env bash
# Install or update Token Monitor on macOS and start it at login.
# Run with --uninstall to remove it.
set -euo pipefail

bin="$HOME/.local/bin/token-monitor"
label="io.github.alexwilliams0712.token-monitor"
plist="$HOME/Library/LaunchAgents/$label.plist"
url="https://github.com/alexwilliams0712/token-monitor/releases/latest/download/token-monitor-macos"

if [[ "${1:-}" == "--uninstall" ]]; then
  launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
  rm -f "$bin" "$plist"
  echo "Token Monitor removed."
  exit 0
fi

mkdir -p "$(dirname "$bin")" "$(dirname "$plist")"
# Download beside the target, so the swap below is an atomic rename.
tmp="$(mktemp "$bin.XXXXXX")"
trap 'rm -f "$tmp"' EXIT
curl -fsSL "$url" -o "$tmp"
chmod 755 "$tmp"
"$tmp" --version >/dev/null

launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
mv -f "$tmp" "$bin"
cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key><array><string>$bin</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
PLIST
launchctl bootstrap "gui/$(id -u)" "$plist"
echo "Token Monitor $("$bin" --version) is running in the menu bar."
