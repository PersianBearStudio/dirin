"""The small ini dialect WireGuard configs use.

Kept deliberately narrow: sections in brackets, `Key = value` lines, `#` or `;`
comments and blank lines. Order is preserved, so a regenerated file stays
readable and diffs stay small.
"""

from __future__ import annotations

from pathlib import Path


class WgConf:
    def __init__(self) -> None:
        # list of [name, [(key, value), ...]]
        self.sections: list[list] = []

    # ------------------------------------------------------------------ load
    @classmethod
    def load(cls, path: Path | str) -> "WgConf":
        return cls.parse(Path(path).read_text(encoding="utf-8"))

    @classmethod
    def parse(cls, text: str) -> "WgConf":
        conf = cls()
        current: list | None = None
        for raw in text.splitlines():
            line = raw.strip()
            if not line or line[0] in "#;":
                continue
            if line.startswith("[") and line.endswith("]"):
                current = [line[1:-1].strip(), []]
                conf.sections.append(current)
                continue
            if "=" not in line:
                continue
            if current is None:
                current = ["Interface", []]
                conf.sections.append(current)
            key, _, value = line.partition("=")
            current[1].append((key.strip(), value.strip()))
        return conf

    # ----------------------------------------------------------------- write
    def dumps(self, header: str = "") -> str:
        out: list[str] = []
        if header:
            out.extend(f"# {line}" for line in header.splitlines())
            out.append("")
        for name, items in self.sections:
            out.append(f"[{name}]")
            for key, value in items:
                out.append(f"{key} = {value}")
            out.append("")
        return "\n".join(out).rstrip() + "\n"

    def save(self, path: Path | str, header: str = "") -> None:
        Path(path).write_text(self.dumps(header), encoding="utf-8")

    # ------------------------------------------------------------------- get
    def _section(self, name: str) -> list | None:
        for section in self.sections:
            if section[0].lower() == name.lower():
                return section
        return None

    def get(self, section: str, key: str, default: str = "") -> str:
        found = self._section(section)
        if not found:
            return default
        for k, v in found[1]:
            if k.lower() == key.lower():
                return v
        return default

    def set(self, section: str, key: str, value: str) -> None:
        found = self._section(section)
        if found is None:
            found = [section, []]
            self.sections.append(found)
        for index, (k, _v) in enumerate(found[1]):
            if k.lower() == key.lower():
                found[1][index] = (k, value)
                return
        found[1].append((key, value))

    def setting(self, key: str, value: str) -> None:
        self.set("Interface", key, value)
