#!/usr/bin/env python3
"""Root helper for Dirin. The only thing that ever runs as root.

    dirin-root.py probe <plan.json>     read-only status
    dirin-root.py fix   <plan.json>     write config, firewall, service
    dirin-root.py down  <plan.json>     turn hosting off: stop the tunnel and
                                        close the port again

Output is line based: @@LOG@@ lines for humans, one @@JSON@@ line with the
result. The plan arrives as a 0600 file, never on the command line, so the
private keys cannot show up in `ps`.
"""

from __future__ import annotations

import json
import sys
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from dirin import hostops  # noqa: E402

ACTIONS = ("probe", "fix", "down")


def main(argv: list[str]) -> int:
    if len(argv) != 3 or argv[1] not in ACTIONS:
        print("usage: dirin-root.py probe|fix|down <plan.json>", file=sys.stderr)
        return 2
    action, plan_path = argv[1], argv[2]
    try:
        plan = json.loads(Path(plan_path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        hostops.emit({"ok": False, "error": f"bad plan: {exc}"})
        return 1

    hostops.log("dirin root helper, action=" + action)
    try:
        if action == "probe":
            result = hostops.probe(plan)
            hostops.emit({"ok": True, "probe": result.as_dict()})
            return 0

        if action == "down":
            steps = hostops.stop(plan)
        else:
            steps = hostops.fix(plan)

        payload = {
            "ok": all(step.ok for step in steps),
            "changed": any(step.changed for step in steps),
            "steps": [step.as_dict() for step in steps],
        }
        if not payload["ok"]:
            failed = [s.name for s in steps if not s.ok]
            payload["failed"] = failed
            payload["error"] = "failed: " + ", ".join(failed)
        hostops.emit(payload)
        return 0 if payload["ok"] else 1
    except Exception as exc:  # noqa: BLE001 - root side must answer, not crash
        hostops.emit({"ok": False, "error": f"{type(exc).__name__}: {exc}"})
        print(traceback.format_exc(), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
