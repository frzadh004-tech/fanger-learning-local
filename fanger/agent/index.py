"""Bounded project indexing for architecture and UI review prompts."""

from __future__ import annotations

import os
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from fanger.agent.sandbox import ProjectSandbox
from fanger.agent.tools import MAX_FILE_BYTES
from fanger.agent.ignore import ProjectIgnore

MAX_INDEX_FILES = 2000
MAX_INDEX_ENTRIES = 20_000
MAX_REVIEW_FILES = 12
MAX_REVIEW_BYTES = 100 * 1024
EXCLUDED_DIRS = {".git", ".venv", "venv", "node_modules", "target", ".tox", "__pycache__"}
UI_EXTENSIONS = {".css", ".html", ".jsx", ".js", ".py", ".rs", ".scss", ".svelte", ".tsx", ".vue"}
UI_PATH_WORDS = {"component", "frontend", "screen", "template", "ui", "view", "web"}


@dataclass(frozen=True)
class ProjectIndex:
    """A bounded snapshot of safe project-relative file paths."""

    root: Path
    files: tuple[str, ...]
    truncated: bool

    @classmethod
    def scan(cls, root: Path, limit: int = MAX_INDEX_FILES) -> "ProjectIndex":
        if limit < 1:
            raise ValueError("Index file limit must be positive")
        sandbox = ProjectSandbox(root)
        ignore = ProjectIgnore(sandbox.root)
        files: list[str] = []
        truncated = False
        pending = [sandbox.root]
        visited_entries = 0
        while pending:
            directory = pending.pop()
            with os.scandir(directory) as entries:
                for entry in entries:
                    visited_entries += 1
                    if visited_entries > MAX_INDEX_ENTRIES:
                        truncated = True
                        pending.clear()
                        break
                    path = Path(entry.path)
                    relative = path.relative_to(sandbox.root)
                    if entry.is_symlink() or any(
                        part in EXCLUDED_DIRS for part in relative.parts
                    ):
                        continue
                    if entry.is_dir(follow_symlinks=False):
                        if not ignore.matches(path):
                            pending.append(path)
                        continue
                    if (
                        not entry.is_file(follow_symlinks=False)
                        or ignore.matches(path)
                        or path.name == ".env"
                        or path.name.startswith(".env.")
                    ):
                        continue
                    safe = sandbox.resolve(path)
                    files.append(safe.relative_to(sandbox.root).as_posix())
                    if len(files) > limit:
                        files.pop()
                        truncated = True
                        pending.clear()
                        break
                if truncated:
                    break
        return cls(sandbox.root, tuple(sorted(files)), truncated)

    def summary(self) -> str:
        counts = Counter(Path(value).suffix.lower() or "[no extension]" for value in self.files)
        manifests = [
            path
            for path in self.files
            if Path(path).name.lower()
            in {
                "cargo.toml",
                "package.json",
                "pyproject.toml",
                "requirements.txt",
                "go.mod",
                "pom.xml",
            }
        ]
        lines = [
            f"Project root: {self.root}",
            f"Indexed files: {len(self.files)}" + (" (limit reached)" if self.truncated else ""),
            "File types: "
            + ", ".join(f"{suffix}={count}" for suffix, count in sorted(counts.items())),
            "Dependency manifests: " + (", ".join(manifests) if manifests else "none found"),
            "Project paths:",
            *self.files[:100],
        ]
        return "\n".join(lines)

    def ui_review_context(self) -> str:
        sandbox = ProjectSandbox(self.root)
        candidates = [
            path
            for path in self.files
            if Path(path).suffix.lower() in UI_EXTENSIONS
            and any(word in {part.lower() for part in Path(path).parts} for word in UI_PATH_WORDS)
        ]
        if not candidates:
            candidates = [
                path for path in self.files if Path(path).suffix.lower() in UI_EXTENSIONS
            ]
        chunks: list[str] = []
        size = 0
        for relative in candidates[:MAX_REVIEW_FILES]:
            path = sandbox.resolve(relative)
            if path.stat().st_size > MAX_FILE_BYTES:
                continue
            try:
                content = path.read_text(encoding="utf-8")
            except UnicodeError:
                continue
            chunk = f"--- {relative} ---\n{content}\n"
            encoded_size = len(chunk.encode("utf-8"))
            if size + encoded_size > MAX_REVIEW_BYTES:
                break
            chunks.append(chunk)
            size += encoded_size
        return "\n".join(chunks)
