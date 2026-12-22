"""Filesystem locations. Everything the app writes lives in one private dir."""

from __future__ import annotations

import os
import stat
from pathlib import Path

PROJECT_DIR = Path(__file__).resolve().parent.parent

CONFIG_DIR = Path(
    os.environ.get("DIRIN_CONFIG_DIR")
    or Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "dirin"
)

SETTINGS_FILE = CONFIG_DIR / "settings.ini"
SECRETS_FILE = CONFIG_DIR / "secrets.ini"
STATE_FILE = CONFIG_DIR / "state.json"
LOG_FILE = CONFIG_DIR / "dirin.log"

# Output for the other person. When the app is installed, the source tree lives
# in /usr/lib and cannot be written, so the bundle always goes to the home folder
# where the user can actually find and send it.
DIST_DIR = Path(os.environ.get("DIRIN_OUT_DIR") or Path.home() / "Dirin")
CLIENT_DIR = DIST_DIR / "Dirin-Client"
CLIENT_ZIP = DIST_DIR / "Dirin-Client.zip"

# Root helper and the system units. A packaged install lives under
# /usr/lib/dirin, a source checkout has everything one level up.
INSTALL_DIR = PROJECT_DIR if (PROJECT_DIR / "host").is_dir() else Path("/usr/lib/dirin")

ROOT_HELPER = INSTALL_DIR / "host" / "dirin-root.py"

# systemd units ship to /usr/lib/systemd/system with the package, while a source
# checkout keeps the templates in packaging/.
PREFIX = PROJECT_DIR.parent.parent  # /usr for /usr/lib/dirin, unusable for a checkout
UNIT_DIR: Path = (
    PREFIX / "lib" / "systemd" / "system"
    if (PREFIX / "lib" / "systemd" / "system").is_dir()
    else Path("/usr/lib/systemd/system")
)
SOURCE_UNIT_DIR: Path = PROJECT_DIR / "packaging"
SYSTEMD_UNIT = (
    SOURCE_UNIT_DIR / "dirin-watch.service"
    if (SOURCE_UNIT_DIR / "dirin-watch.service").is_file()
    else UNIT_DIR / "dirin-watch.service"
)
DESKTOP_FILE = (
    PROJECT_DIR / "packaging" / "dirin.desktop"
    if (PROJECT_DIR / "packaging" / "dirin.desktop").is_file()
    else (
        PREFIX / "share" / "applications" / "dirin.desktop"
        if (PREFIX / "share" / "applications" / "dirin.desktop").is_file()
        else Path("/usr/share/applications/dirin.desktop")
    )
)

WG_DIR = Path("/etc/wireguard")


def ensure_config_dir() -> Path:
    CONFIG_DIR.mkdir(parents=True, exist_ok=True)
    try:
        CONFIG_DIR.chmod(stat.S_IRWXU)
    except OSError:
        pass
    return CONFIG_DIR


def secure_write(path: Path, text: str) -> None:
    """Write a file that holds secrets: 0600, atomic replace."""
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as fh:
        fh.write(text)
    tmp.replace(path)
    try:
        path.chmod(0o600)
    except OSError:
        pass


def redact(text: str) -> str:
    """Hide private keys before text is shown or logged."""
    out = []
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.lower().startswith(("privatekey", "presharedkey")):
            key, sep, _ = line.partition("=")
            out.append(f"{key}{sep or '='}<hidden>")
        else:
            out.append(line)
    return "\n".join(out)


def scrub(value):
    """Recursively drop secret-looking values from a structure."""
    hints = ("private", "secret", "password", "preshared")
    if isinstance(value, dict):
        return {
            key: "<hidden>" if any(h in str(key).lower() for h in hints) else scrub(item)
            for key, item in value.items()
        }
    if isinstance(value, list):
        return [scrub(item) for item in value]
    if isinstance(value, str):
        return redact(value)
    return value
