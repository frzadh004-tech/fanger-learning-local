"""Keyboard-navigable project tree."""

from __future__ import annotations

from pathlib import Path
from collections.abc import Iterable

from textual.widgets import DirectoryTree

from fanger.agent.ignore import ProjectIgnore


class ProjectTree(DirectoryTree):
    """Directory tree rooted at the selected project."""

    def __init__(self, root: Path) -> None:
        super().__init__(root, id="file-tree")
        self.show_root = False
        self.ignore = ProjectIgnore(root)

    def filter_paths(self, paths: Iterable[Path]) -> Iterable[Path]:
        """Hide Git internals, hidden directories, secrets, and ignored paths."""
        for path in paths:
            relative = path.relative_to(self.path)
            if ".git" in relative.parts:
                continue
            if path.name == ".env" or path.name.startswith(".env."):
                continue
            if path.is_dir() and any(part.startswith(".") for part in relative.parts):
                continue
            if self.ignore.matches(path):
                continue
            yield path
