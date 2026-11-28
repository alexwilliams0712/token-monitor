#!/usr/bin/env bash
# Build dist/TokenMonitor-macos-arm64.zip containing Token Monitor.app.
set -euo pipefail

version="$1"
repo="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The release asset and installer promise an Apple-silicon build.
test "$(uname -m)" = arm64

cd "$work"
pyinstaller --noconfirm --log-level WARN --windowed \
  --name "Token Monitor" \
  --osx-bundle-identifier io.github.alexwilliams0712.token-monitor \
  --collect-data token_monitor \
  "$repo/packaging/entry.py"
app="$work/dist/Token Monitor.app"
plist="$app/Contents/Info.plist"
# A menu bar app has no Dock icon.
plutil -replace LSUIElement -bool true "$plist"
plutil -replace CFBundleShortVersionString -string "$version" "$plist"
plutil -replace CFBundleVersion -string "$version" "$plist"
# Editing Info.plist invalidates PyInstaller's ad-hoc signature.
codesign --force --deep --sign - "$app"
"$app/Contents/MacOS/Token Monitor" --once

mkdir -p "$repo/dist"
ditto -c -k --keepParent "$app" "$repo/dist/TokenMonitor-macos-arm64.zip"
