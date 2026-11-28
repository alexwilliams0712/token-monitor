"""macOS menu bar backend: one NSStatusItem per provider."""

from __future__ import annotations

import AppKit
import Foundation
import objc
from PyObjCTools import AppHelper

from . import icon
from .poller import Poller
from .usage import Usage, describe

POINTS = 18


class _Target(Foundation.NSObject):
    def initWithPoller_(self, poller):
        self = objc.super(_Target, self).init()  # noqa: PLW0642 - PyObjC init idiom
        self.poller = poller
        return self

    def refresh_(self, _sender):
        self.poller.refresh()

    def quit_(self, _sender):
        AppKit.NSApp.terminate_(None)


class MacApp:
    def __init__(self, config: dict):
        self.config = config
        self.items: dict[str, AppKit.NSStatusItem] = {}
        self.poller = Poller(
            config, lambda results: AppHelper.callAfter(self.update, results)
        )
        self.target = _Target.alloc().initWithPoller_(self.poller)

    def _item(self, provider: str) -> AppKit.NSStatusItem:
        if provider not in self.items:
            bar = AppKit.NSStatusBar.systemStatusBar()
            self.items[provider] = bar.statusItemWithLength_(
                AppKit.NSSquareStatusItemLength
            )
        return self.items[provider]

    def update(self, results: list[Usage]) -> None:
        for usage in results:
            item = self._item(usage.provider)
            percent = usage.percent(self.config["window"])
            state = icon.level(percent, self.config)
            # Normal state is a template image so macOS tints it for light and dark bars.
            colour = "#000000" if state == "normal" else self.config["colours"][state]
            png = icon.render(
                percent, colour, size=POINTS * 2, dim=usage.error is not None
            )
            image = AppKit.NSImage.alloc().initWithData_(
                Foundation.NSData.dataWithBytes_length_(png, len(png))
            )
            image.setSize_((POINTS, POINTS))
            image.setTemplate_(state == "normal")
            button = item.button()
            button.setImage_(image)
            shown = "?" if percent is None else f"{percent:.0f}%"
            button.setToolTip_(f"{usage.provider}: {shown}")
            item.setMenu_(self._menu(usage))

    def _menu(self, usage: Usage) -> AppKit.NSMenu:
        menu = AppKit.NSMenu.alloc().init()
        menu.setAutoenablesItems_(False)
        for line in describe(usage):
            entry = menu.addItemWithTitle_action_keyEquivalent_(line, None, "")
            entry.setEnabled_(False)
        menu.addItem_(AppKit.NSMenuItem.separatorItem())
        for title, action, key in (
            ("Refresh", "refresh:", "r"),
            ("Quit Token Monitor", "quit:", "q"),
        ):
            entry = menu.addItemWithTitle_action_keyEquivalent_(title, action, key)
            entry.setTarget_(self.target)
        return menu

    def run(self) -> None:
        app = AppKit.NSApplication.sharedApplication()
        app.setActivationPolicy_(AppKit.NSApplicationActivationPolicyAccessory)
        self.poller.start()
        AppHelper.runEventLoop()
