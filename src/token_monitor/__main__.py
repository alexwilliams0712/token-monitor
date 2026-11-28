"""Entry point: pick the top bar backend for this platform."""

from __future__ import annotations

import signal
import sys

from .usage import describe, load_config, poll


def main() -> None:
    config = load_config()
    if "--once" in sys.argv:
        for usage in poll(config):
            print("\n".join(describe(usage)))
        return
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    match sys.platform:
        case "darwin":
            from .app_macos import MacApp as App
        case "linux":
            from .app_linux import LinuxApp as App
        case other:
            sys.exit(f"unsupported platform: {other}")
    App(config).run()


if __name__ == "__main__":
    main()
