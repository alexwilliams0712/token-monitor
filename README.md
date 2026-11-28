# token-monitor

Claude and Codex plan usage as two small circles in the macOS menu bar and the Ubuntu top bar.

Each circle fills clockwise from 12 o'clock as usage grows.
It turns orange at 75% and red at 90%.
Click a circle to see each window's usage and reset time.

## Data sources

- **Claude** — the OAuth usage endpoint that Claude Code uses.
  It authenticates with the token Claude Code already stores:
  the macOS keychain item `Claude Code-credentials`, or `~/.claude/.credentials.json`.
  It never refreshes the token. If the token expires, run `claude` once.
- **Codex** — the newest `rate_limits` snapshot in `~/.codex/sessions`.
  This updates whenever Codex runs.

By default, each circle shows the most constrained window (`max` of session and weekly).

## Install

```sh
git clone git@github.com:alexwilliams0712/token-monitor.git
cd token-monitor
./install.sh
```

- **macOS** — installs into a venv and registers a LaunchAgent, so it starts at login.
- **Ubuntu** — installs `python3-gi`, Ayatana AppIndicator and the GNOME AppIndicator extension with apt.
  It then registers an autostart entry.

Remove it with `./uninstall.sh`.

To print the current usage without the UI, run `token-monitor --once`.

## Configuration

To override the defaults in [`config.json`](src/token_monitor/config.json),
create `~/.config/token-monitor/config.json`. For example:

```json
{ "window": "session", "refresh_seconds": 120, "warn_percent": 70 }
```

- `window` — `max`, `session` or `weekly`.
- `colours` — hex colours for the `normal`, `warn` and `critical` states.
  On macOS, the normal state follows the menu bar's light or dark appearance.
