"""Background polling shared by both UI backends."""

from __future__ import annotations

import threading
from collections.abc import Callable

from .usage import Usage, poll


class Poller:
    def __init__(self, config: dict, on_result: Callable[[list[Usage]], None]):
        self.config = config
        self.on_result = on_result
        self._wake = threading.Event()

    def start(self) -> None:
        threading.Thread(target=self._loop, daemon=True).start()

    def refresh(self) -> None:
        self._wake.set()

    def _loop(self) -> None:
        while True:
            self.on_result(poll(self.config))
            self._wake.wait(self.config["refresh_seconds"])
            self._wake.clear()
