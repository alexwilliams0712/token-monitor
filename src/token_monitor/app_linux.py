"""Ubuntu/GNOME top bar backend: one AppIndicator per provider."""

from __future__ import annotations

import os
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
try:
    gi.require_version("AyatanaAppIndicator3", "0.1")
    from gi.repository import AyatanaAppIndicator3 as AppIndicator
except (ValueError, ImportError):
    gi.require_version("AppIndicator3", "0.1")
    from gi.repository import AppIndicator3 as AppIndicator
from gi.repository import GLib, Gtk

from . import icon
from .poller import Poller
from .usage import Usage, describe

ICON_DIR = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "token-monitor"


class LinuxApp:
    def __init__(self, config: dict):
        self.config = config
        self.indicators: dict[str, AppIndicator.Indicator] = {}
        self.poller = Poller(
            config, lambda results: GLib.idle_add(self.update, results)
        )
        ICON_DIR.mkdir(parents=True, exist_ok=True)

    def _indicator(self, provider: str) -> AppIndicator.Indicator:
        if provider not in self.indicators:
            indicator = AppIndicator.Indicator.new(
                f"token-monitor-{provider.lower()}",
                "",
                AppIndicator.IndicatorCategory.APPLICATION_STATUS,
            )
            indicator.set_status(AppIndicator.IndicatorStatus.ACTIVE)
            self.indicators[provider] = indicator
        return self.indicators[provider]

    def update(self, results: list[Usage]) -> bool:
        for usage in results:
            percent = usage.percent(self.config["window"])
            state = icon.level(percent, self.config)
            dim = usage.error is not None
            # The indicator caches by path, so each distinct image needs its own file.
            shown = -1 if percent is None else round(percent)
            path = ICON_DIR / f"{usage.provider.lower()}-{shown}-{state}-{int(dim)}.png"
            if not path.exists():
                path.write_bytes(
                    icon.render(
                        percent, self.config["colours"][state], size=44, dim=dim
                    )
                )
            indicator = self._indicator(usage.provider)
            label = "?" if percent is None else f"{percent:.0f}%"
            indicator.set_icon_full(str(path), f"{usage.provider} {label}")
            indicator.set_title(f"{usage.provider}: {label}")
            indicator.set_menu(self._menu(usage))
        return False

    def _menu(self, usage: Usage) -> Gtk.Menu:
        menu = Gtk.Menu()
        for line in describe(usage):
            entry = Gtk.MenuItem(label=line)
            entry.set_sensitive(False)
            menu.append(entry)
        menu.append(Gtk.SeparatorMenuItem())
        for title, handler in (
            ("Refresh", lambda _: self.poller.refresh()),
            ("Quit Token Monitor", Gtk.main_quit),
        ):
            entry = Gtk.MenuItem(label=title)
            entry.connect("activate", handler)
            menu.append(entry)
        menu.show_all()
        return menu

    def run(self) -> None:
        self.poller.start()
        Gtk.main()
