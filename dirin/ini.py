"""A tiny ini reader/writer that keeps comments and section order.

The settings file is meant to be editable by hand, so rewriting it must not
throw away comments or reorder keys. Only the keys the app knows are touched.
"""

from __future__ import annotations

from pathlib import Path


class Ini:
    def __init__(self) -> None:
        # [(header-line or "", [(key, value, raw-line-index)])] is overkill;
        # keep it simple: a list of lines, and edit them in place.
        self.lines: list[str] = []

    @classmethod
    def load(cls, path: Path | str) -> "Ini":
        ini = cls()
        try:
            ini.lines = Path(path).read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError):
            ini.lines = []
        return ini

    # ------------------------------------------------------------------- read
    def _bounds(self, section: str) -> tuple[int, int]:
        """(first body line, one past last body line) for a section."""
        start = None
        for index, line in enumerate(self.lines):
            stripped = line.strip()
            if stripped.startswith("[") and stripped.endswith("]"):
                name = stripped[1:-1].strip()
                if start is not None:
                    return start, index
                if name.lower() == section.lower():
                    start = index + 1
        if start is None:
            return -1, -1
        return start, len(self.lines)

    def get(self, section: str, key: str, default: str = "") -> str:
        start, end = self._bounds(section)
        if start < 0:
            return default
        for line in self.lines[start:end]:
            stripped = line.strip()
            if not stripped or stripped[0] in "#;":
                continue
            name, sep, value = stripped.partition("=")
            if sep and name.strip().lower() == key.lower():
                return value.strip()
        return default

    def get_int(self, section: str, key: str, default: int) -> int:
        try:
            return int(self.get(section, key, str(default)).strip())
        except ValueError:
            return default

    def sections(self) -> list[str]:
        out = []
        for line in self.lines:
            stripped = line.strip()
            if stripped.startswith("[") and stripped.endswith("]"):
                out.append(stripped[1:-1].strip())
        return out

    # ------------------------------------------------------------------ write
    def set(self, section: str, key: str, value: str) -> None:
        start, end = self._bounds(section)
        if start < 0:
            if self.lines and self.lines[-1].strip():
                self.lines.append("")
            self.lines.append(f"[{section}]")
            self.lines.append(f"{key} = {value}")
            return
        for index in range(start, end):
            stripped = self.lines[index].strip()
            if not stripped or stripped[0] in "#;":
                continue
            name, sep, _ = stripped.partition("=")
            if sep and name.strip().lower() == key.lower():
                self.lines[index] = f"{key} = {value}"
                return
        # Insert after the last non-empty line of the section.
        insert = start
        for index in range(start, end):
            if self.lines[index].strip():
                insert = index + 1
        self.lines.insert(insert, f"{key} = {value}")

    def update(self, section: str, values: dict[str, str]) -> None:
        for key, value in values.items():
            self.set(section, key, value)

    def save(self, path: Path | str) -> None:
        text = "\n".join(self.lines).rstrip() + "\n"
        Path(path).write_text(text, encoding="utf-8")
