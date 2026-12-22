"""Entry point: python3 -m dirin (the window) or python3 -m dirin.watch."""

from __future__ import annotations

import sys


def main() -> int:
    if len(sys.argv) > 1 and sys.argv[1] in ("--version", "-V"):
        from . import APP_NAME, __version__

        print(f"{APP_NAME} {__version__}")
        return 0
    from .ui import main as ui_main

    return ui_main(sys.argv[1:])


if __name__ == "__main__":
    raise SystemExit(main())
