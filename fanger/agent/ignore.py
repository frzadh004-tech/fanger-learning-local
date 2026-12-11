"""Git-compatible project ignore matching."""

from __future__ import annotations

from pathlib import Path

from pathspec.gitignore import GitIgnoreSpec


class ProjectIgnore:
    """Apply the project's .gitignore patterns to root-relative paths."""

    def __init__(self, root: Path) -> None:
        self.root = root.resolve()
        ignore_file = self.root / ".gitignore"
        try:
            lines = ignore_file.read_text(encoding="utf-8").splitlines()
        except FileNotFoundError:
            lines = []
        self._spec = GitIgnoreSpec.from_lines(lines)

    def matches(self, path: Path) -> bool:
        """Return whether a path or one of its parent directories is ignored."""
        try:
            relative = path.resolve().relative_to(self.root)
        except ValueError:
            return True
        value = relative.as_posix()
        if path.is_dir() and value:
            value += "/"
        return bool(self._spec.match_file(value))
