#!/usr/bin/env bash
# Install or update Token Monitor on macOS and start it at login.
# Run with --uninstall to remove it.
set -euo pipefail

app="$HOME/Applications/Token Monitor.app"
label="io.github.alexwilliams0712.token-monitor"
plist="$HOME/Library/LaunchAgents/$label.plist"
url="https://github.com/alexwilliams0712/token-monitor/releases/latest/download/TokenMonitor-macos-arm64.zip"

if [[ "${1:-}" == "--uninstall" ]]; then
  launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
  rm -rf "$app" "$plist"
  echo "Token Monitor removed."
  exit 0
fi

if [[ "$(uname -m)" != "arm64" ]]; then
  echo "Token Monitor needs a Mac with Apple silicon." >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "$url" -o "$tmp/app.zip"
ditto -x -k "$tmp/app.zip" "$tmp"
"$tmp/Token Monitor.app/Contents/MacOS/Token Monitor" --once >/dev/null

launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
mkdir -p "$HOME/Applications" "$(dirname "$plist")"
rm -rf "$app"
mv "$tmp/Token Monitor.app" "$app"

cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key><array><string>$app/Contents/MacOS/Token Monitor</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
PLIST
launchctl bootstrap "gui/$(id -u)" "$plist"
echo "Token Monitor $(defaults read "$app/Contents/Info" CFBundleShortVersionString) is running in the menu bar."
