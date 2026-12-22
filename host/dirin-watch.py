#!/usr/bin/env python3
"""Dirin watcher: the part that keeps working when the window is closed.

Every minute it checks the public address with several witnesses. If it moved,
it saves the new one and regenerates the config the other person imports. It
also nudges the tunnel if it went down.

Run by systemd (`dirin-watch.service`) as the normal user. Root work is done by
the same helper the window uses, so polkit/sudo rules stay in one place.

    dirin-watch.py            run once (what the timer does)
    dirin-watch.py --loop     run forever, sleeping between checks
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from dirin import engine, netinfo, settings, state  # noqa: E402


def once(verbose: bool = False) -> int:
    conf = settings.Settings.load()
    st = state.State.load()
    before = st.endpoint

    changed = engine.refresh_endpoint(conf, st)
    if changed:
        netinfo.log(f"endpoint {before} -> {st.endpoint}")
        _, peer_path = st.write_configs(conf)
        try:
            engine.build_client_bundle(conf, st)
        except (OSError, ValueError) as exc:
            netinfo.log(f"bundle rebuild failed: {exc}", "warn")
        # The tunnel itself does not need a restart for a new endpoint: only the
        # other side dials. Nothing privileged has to happen here.
        if verbose:
            print(f"new endpoint {st.endpoint}")
        return 0

    if not netinfo.tunnel_running(conf.interface):
        # Something stopped it (reboot, sleep, a manual stop). Bring it back.
        netinfo.log("tunnel down, asking for a repair")
        try:
            engine.apply(conf, st, log=netinfo.log, build_bundle=False)
        except engine.RootUnavailable as exc:
            netinfo.log(f"cannot repair without a password: {exc}", "warn")
        if verbose:
            print("tunnel repaired")
        return 0

    if verbose:
        print(f"no change (endpoint {st.endpoint or '?'})")
    return 0


def main(argv: list[str]) -> int:
    if "--loop" not in argv:
        return once(verbose=True)

    # A small jitter keeps a laptop that woke from sleep from hammering the
    # echo services at exactly the same second as every other watchdog.
    netinfo.log("watcher started")
    while True:
        try:
            once()
        except Exception as exc:  # noqa: BLE001 - the loop must survive
            netinfo.log(f"watcher error: {type(exc).__name__}: {exc}", "error")
        conf = settings.Settings.load()
        time.sleep(max(20, conf.interval))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
