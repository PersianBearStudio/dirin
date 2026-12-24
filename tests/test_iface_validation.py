"""Validation tests for the root guest helper's interface name handling.

The helper's file name contains a dash, so it is loaded with
importlib.util.spec_from_file_location rather than a normal import.

Nothing here needs root, runs wg-quick, or writes outside tmp_path.
"""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

HELPER = Path(__file__).resolve().parents[1] / "host" / "dirin-guest-root.py"

_spec = importlib.util.spec_from_file_location("dirin_guest_root", HELPER)
assert _spec and _spec.loader
helper = importlib.util.module_from_spec(_spec)
sys.modules["dirin_guest_root"] = helper
_spec.loader.exec_module(helper)


def _conf(iface: str) -> str:
    return (
        f"# dirin-iface: {iface}\n"
        "[Interface]\n"
        "PrivateKey = fake\n"
        "Address = 10.8.0.2/32\n"
        "[Peer]\n"
        "PublicKey = fake\n"
        "Endpoint = 203.0.113.9:51820\n"
    )


def test_valid_name_is_accepted() -> None:
    assert helper.interface_of(_conf("dirin0")) == "dirin0"


def test_missing_header_falls_back_to_default() -> None:
    assert helper.interface_of("[Interface]\nPrivateKey = fake\n") == helper.DEFAULT_IFACE


def test_traversal_name_is_rejected() -> None:
    with pytest.raises(ValueError):
        helper.interface_of(_conf("../../../../etc/cron.d/payload"))


def test_option_like_name_is_rejected() -> None:
    with pytest.raises(ValueError):
        helper.interface_of(_conf("--help"))


def test_slash_in_name_is_rejected() -> None:
    with pytest.raises(ValueError):
        helper.interface_of(_conf("../../tmp/evil"))


def test_conf_path_stays_inside_wg_dir(monkeypatch, tmp_path: Path) -> None:
    monkeypatch.setattr(helper, "WG_DIR", tmp_path)
    target = helper.conf_path("dirin0")
    assert target == tmp_path / "dirin0.conf"
    assert target.parent == tmp_path
    assert not any(p.is_file() for p in tmp_path.iterdir())


def test_conf_path_rejects_escaping_value(monkeypatch, tmp_path: Path) -> None:
    monkeypatch.setattr(helper, "WG_DIR", tmp_path)
    with pytest.raises(ValueError):
        helper.conf_path("../../../../etc/cron.d/payload")


def test_up_reports_bad_name_instead_of_raising(monkeypatch, tmp_path: Path, capsys) -> None:
    """A bad `# dirin-iface:` must give exit code 1 and a message, not a traceback."""
    source = tmp_path / "bad.conf"
    source.write_text(_conf("../../../../etc/cron.d/payload"), encoding="utf-8")

    calls: list[list[str]] = []

    def fake_run(cmd: list[str], timeout: int = 90) -> tuple[int, str]:
        calls.append(cmd)
        return 0, ""

    monkeypatch.setattr(helper, "WG_DIR", tmp_path)
    monkeypatch.setattr(helper.os, "geteuid", lambda: 0)
    monkeypatch.setattr(helper.shutil, "which", lambda name: "/usr/bin/wg-quick")
    monkeypatch.setattr(helper.sys, "executable", "/usr/bin/python3")
    monkeypatch.setattr(helper, "run", fake_run)

    code = helper.up(str(source))

    assert code == 1
    assert calls == []
    err = capsys.readouterr().err
    assert "نام اینترفیس نامعتبر است" in err
    assert "Traceback" not in err
    assert not any(p.is_file() for p in tmp_path.iterdir() if p != source)

