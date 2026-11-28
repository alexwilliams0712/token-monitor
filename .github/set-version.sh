#!/usr/bin/env bash
# Print the release version, and stamp it into Cargo.toml for a merged PR.
set -euo pipefail

case "$GITHUB_EVENT_NAME" in
  pull_request_target)
    version=$(python3 .github/release-version.py)
    # The first `version =` line is the [package] one.
    VERSION="$version" perl -0pi -e 's/^version = ".*?"/version = "$ENV{VERSION}"/m' Cargo.toml
    cargo update --workspace --quiet
    ;;
  *)
    version=$(cargo pkgid --locked | sed 's/.*[#@]//')
    test "$GITHUB_REF_NAME" = "v$version"
    ;;
esac
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
echo "$version"
