"""Keyboard-navigable project tree."""

from __future__ import annotations

import fnmatch
from pathlib import Path
from collections.abc import Iterable

from textual.widgets import DirectoryTree


class ProjectTree(DirectoryTree):
    """Directory tree rooted at the selected project."""

    def __init__(self, root: Path) -> None:
        super().__init__(root, id="file-tree")
        self.show_root = False

    def filter_paths(self, paths: Iterable[Path]) -> Iterable[Path]:
        """Hide Git internals, hidden directories, and simple gitignore globs."""
        try:
            ignored = [
                line.strip().lstrip("!").rstrip("/")
                for line in (self.path / ".gitignore").read_text(encoding="utf-8").splitlines()
                if line.strip() and not line.lstrip().startswith("#")
            ]
        except OSError:
            ignored = []
        for path in paths:
            relative = path.relative_to(self.path)
            if ".git" in relative.parts:
                continue
            if path.name == ".env" or path.name.startswith(".env."):
                continue
            if path.is_dir() and any(part.startswith(".") for part in relative.parts):
                continue
            if any(fnmatch.fnmatch(str(relative), rule) for rule in ignored):
                continue
            yield path
