"""Read plan usage for Claude and Codex.

Claude: the OAuth usage endpoint Claude Code itself uses, authenticated with
the token Claude Code stores (macOS keychain or ~/.claude/.credentials.json).
Codex: the newest `rate_limits` snapshot Codex writes into its session logs.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from datetime import datetime
from importlib import resources
from pathlib import Path

USER_CONFIG = (
    Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config"))
    / "token-monitor"
    / "config.json"
)


def load_config() -> dict:
    config = json.loads(
        resources.files(__package__).joinpath("config.json").read_text()
    )
    if USER_CONFIG.exists():
        _merge(config, json.loads(USER_CONFIG.read_text()))
    return config


def _merge(base: dict, override: dict) -> None:
    for key, value in override.items():
        if isinstance(value, dict) and isinstance(base.get(key), dict):
            _merge(base[key], value)
            continue
        base[key] = value


@dataclass
class Window:
    name: str
    percent: float
    resets_at: float | None  # Unix seconds


@dataclass
class Usage:
    provider: str
    windows: list[Window] = field(default_factory=list)
    error: str | None = None
    note: str | None = None

    def percent(self, mode: str) -> float | None:
        """Percentage the icon shows: `max` across windows, or a named window."""
        if not self.windows:
            return None
        if mode == "max":
            return max(w.percent for w in self.windows)
        return next((w.percent for w in self.windows if w.name == mode), None)


def _window_name(minutes: int | None) -> str:
    if minutes is None:
        return "window"
    if minutes == 300:
        return "session"
    if minutes == 10080:
        return "weekly"
    if minutes % 1440 == 0:
        return f"{minutes // 1440}d"
    return f"{minutes / 60:g}h"


def _iso_to_unix(value: str | None) -> float | None:
    if not value:
        return None
    return datetime.fromisoformat(value.replace("Z", "+00:00")).timestamp()


def _claude_token() -> str:
    config_dir = Path(os.environ.get("CLAUDE_CONFIG_DIR", Path.home() / ".claude"))
    creds_file = config_dir / ".credentials.json"
    raw = None
    if creds_file.exists():
        raw = creds_file.read_text()
    if raw is None and sys.platform == "darwin":
        result = subprocess.run(
            [
                "security",
                "find-generic-password",
                "-s",
                "Claude Code-credentials",
                "-w",
            ],
            check=False,
            capture_output=True,
            text=True,
        )
        if result.returncode == 0:
            raw = result.stdout
    if raw is None:
        raise RuntimeError("no Claude Code credentials found; sign in with `claude`")
    oauth = json.loads(raw)["claudeAiOauth"]
    expires_at = oauth.get("expiresAt")
    if expires_at and expires_at / 1000 < time.time():
        # Refreshing here would rotate Claude Code's tokens, so leave it to Claude Code.
        raise RuntimeError("Claude token expired; run `claude` once to refresh it")
    return oauth["accessToken"]


def claude_usage(config: dict) -> Usage:
    usage = Usage("Claude")
    try:
        request = urllib.request.Request(
            config["usage_url"],
            headers={
                "Authorization": f"Bearer {_claude_token()}",
                "anthropic-beta": config["beta_header"],
                "User-Agent": "token-monitor",
            },
        )
        with urllib.request.urlopen(request, timeout=15) as response:
            data = json.load(response)
    except urllib.error.HTTPError as err:
        usage.error = f"HTTP {err.code} from usage endpoint"
        return usage
    except Exception as err:  # noqa: BLE001 - shown to the user in the menu
        usage.error = str(err)
        return usage
    for key, name in (("five_hour", "session"), ("seven_day", "weekly")):
        window = data.get(key)
        if window and window.get("utilization") is not None:
            usage.windows.append(
                Window(
                    name,
                    float(window["utilization"]),
                    _iso_to_unix(window.get("resets_at")),
                )
            )
    if not usage.windows:
        usage.error = "no usage windows in response"
    return usage


def _reverse_lines(path: Path, chunk: int = 1 << 16):
    """Yield the lines of a file from last to first without reading it whole."""
    with path.open("rb") as f:
        f.seek(0, os.SEEK_END)
        pos = f.tell()
        tail = b""
        while pos > 0:
            step = min(chunk, pos)
            pos -= step
            f.seek(pos)
            lines = (f.read(step) + tail).split(b"\n")
            tail = lines.pop(0)
            yield from reversed(lines)
        yield tail


def _codex_session_files(root: Path, limit: int) -> list[Path]:
    files = sorted(root.glob("*/*/*/rollout-*.jsonl"), reverse=True)[: limit * 2]
    return sorted(files, key=lambda p: p.stat().st_mtime, reverse=True)[:limit]


def codex_usage(config: dict) -> Usage:
    usage = Usage("Codex")
    root = Path(os.environ.get("CODEX_HOME", Path.home() / ".codex")) / "sessions"
    for path in _codex_session_files(root, config["max_session_files"]):
        for line in _reverse_lines(path):
            if b'"rate_limits"' not in line:
                continue
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue
            limits = (event.get("payload") or {}).get("rate_limits") or {}
            now = time.time()
            for key in ("primary", "secondary"):
                window = limits.get(key)
                if not window:
                    continue
                resets_at = window.get("resets_at")
                # A snapshot from before the reset says nothing about the new window.
                percent = (
                    0.0
                    if resets_at and resets_at < now
                    else float(window["used_percent"])
                )
                usage.windows.append(
                    Window(
                        _window_name(window.get("window_minutes")), percent, resets_at
                    )
                )
            if usage.windows:
                usage.note = (
                    f"as of {event.get('timestamp', '?')[:16].replace('T', ' ')} UTC"
                )
                return usage
    usage.error = "no Codex rate-limit data yet; run codex once"
    return usage


def poll(config: dict) -> list[Usage]:
    results = []
    if config["claude"]["enabled"]:
        results.append(claude_usage(config["claude"]))
    if config["codex"]["enabled"]:
        results.append(codex_usage(config["codex"]))
    return results


def describe(usage: Usage) -> list[str]:
    """Menu lines for one provider."""
    if usage.error:
        return [f"{usage.provider}: {usage.error}"]
    lines = [usage.provider]
    for w in usage.windows:
        reset = ""
        if w.resets_at:
            reset = (
                f" · resets {datetime.fromtimestamp(w.resets_at).strftime('%a %H:%M')}"
            )
        lines.append(f"  {w.name}: {w.percent:.0f}%{reset}")
    if usage.note:
        lines.append(f"  {usage.note}")
    return lines
