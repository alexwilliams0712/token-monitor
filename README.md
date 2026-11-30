# token-monitor

Shows Claude and Codex plan usage in the Ubuntu top bar or macOS menu bar.
One indicator shows a small circle for each, Claude on the left and Codex on the right.
Each circle fills clockwise from 12 o'clock as usage grows.
A circle turns orange at 75% and red at 90%.
Click the indicator to see each usage window and when it resets.

By default, each circle shows the most constrained window:
the 5-hour session or the weekly limit, whichever is higher.

## Ubuntu

Works with Ubuntu 22.04 or newer on a 64-bit Intel or AMD PC.

1. Open the [latest release](https://github.com/alexwilliams0712/token-monitor/releases/latest)
   and download the file ending in `_amd64.deb`.
2. Open Terminal (press Ctrl+Alt+T) and run:

   ```sh
   sudo apt install ~/Downloads/token-monitor_*_amd64.deb
   setsid -f token-monitor
   ```

3. The circles appear at the top right of the screen.
   It starts by itself every time you log in.

To uninstall, run `sudo apt remove token-monitor`.

## macOS

Works with macOS 11 or newer, on Apple silicon or Intel.

1. Open Terminal (press Cmd+Space, type `Terminal`, press Return).
2. Run:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/alexwilliams0712/token-monitor/main/install-macos.sh | bash
   ```

3. The circles appear in the menu bar at the top right.
   It starts by itself every time you log in.

Run the same command again to update.

To uninstall, run:

```sh
curl -fsSL https://raw.githubusercontent.com/alexwilliams0712/token-monitor/main/install-macos.sh | bash -s -- --uninstall
```

## Where the numbers come from

- **Claude** — the usage endpoint that Claude Code uses.
  It authenticates with the sign-in Claude Code already stores:
  the macOS keychain item `Claude Code-credentials`, or `~/.claude/.credentials.json`.
  It never refreshes that sign-in. If it expires, the circle dims; run `claude` once to fix it.
  If Anthropic rate-limits the endpoint, the circle keeps its last reading
  and the app waits longer before each retry, up to 30 minutes.
- **Codex** — the newest usage snapshot that Codex writes to `~/.codex/sessions`.
  It updates whenever you use Codex.

Your credentials never leave your machine except in the request to Anthropic's usage endpoint.

## Configuration

To change the defaults in [`config.json`](src/token_monitor/config.json),
create `~/.config/token-monitor/config.json` with only the settings to change. For example:

```json
{ "window": "session", "refresh_seconds": 300, "warn_percent": 70 }
```

- `window` — `max`, `session` or `weekly`.
- `colours` — hex colours for the `normal`, `warn` and `critical` states.
  On macOS, the normal state follows the menu bar's light or dark appearance.
  While another circle is orange or red, normal circles are grey instead.
- `claude.enabled`, `codex.enabled` — set to `false` to hide a circle.

Restart Token Monitor after you change the file.

To print the current usage without the UI, run `token-monitor --once`.

## Releasing

Each pull request merged into `main` publishes a GitHub release
with the amd64 Debian package and a universal macOS binary.
The release tag points to the merged commit.

`Cargo.toml` sets the baseline version. Each first-parent commit on `main`
after that version was introduced adds one to the patch number.
For example, the first merge after `0.1.0` produces `v0.1.1`.
The workflow sets the package version in its build checkout.
To start a new minor or major series, change the baseline in `Cargo.toml`
and update `Cargo.lock` in a PR.

A manually pushed tag matching the manifest version can also publish a release.

## Building from source

```sh
cargo build --release
target/release/token-monitor --once
```

## Licence

[PolyForm Strict 1.0.0](LICENSE.md).
Required Notice: Copyright 2026 alexwilliams0712 (https://github.com/alexwilliams0712)
