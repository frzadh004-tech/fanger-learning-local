"""Keyboard-navigable project tree."""

from __future__ import annotations

import asyncio
import os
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
        self._snapshot: dict[str, tuple[int, int]] = {}
        self._snapshot_check_running = False

    async def on_mount(self) -> None:
        self._snapshot = await asyncio.to_thread(self._capture_snapshot)
        self.set_interval(10.0, self._refresh_if_changed)

    def _capture_snapshot(self) -> dict[str, tuple[int, int]]:
        snapshot: dict[str, tuple[int, int]] = {}
        pruned_dirs = {
            ".git",
            ".venv",
            "__pycache__",
            ".pytest_cache",
            "node_modules",
            "target",
            ".mypy_cache",
            ".ruff_cache",
        }
        try:
            for base, directories, files in os.walk(self.path, followlinks=False):
                directories[:] = [
                    name
                    for name in directories
                    if name not in pruned_dirs
                    and not name.startswith(".")
                ]
                base_path = Path(base)
                for name in files:
                    if name == ".env" or name.startswith(".env."):
                        continue
                    path = base_path / name
                    try:
                        relative = path.relative_to(self.path)
                        if self.ignore.matches(path):
                            continue
                        stat = path.lstat()
                        snapshot[str(relative)] = (stat.st_mtime_ns, stat.st_size)
                    except (OSError, ValueError):
                        continue
        except OSError:
            pass
        return snapshot

    async def _refresh_if_changed(self) -> None:
        if self._snapshot_check_running:
            return
        self._snapshot_check_running = True
        try:
            snapshot = await asyncio.to_thread(self._capture_snapshot)
            if snapshot != self._snapshot:
                self._snapshot = snapshot
                await self.reload()
        finally:
            self._snapshot_check_running = False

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
