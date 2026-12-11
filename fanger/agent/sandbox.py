"""Path validation for project-rooted file operations."""

from __future__ import annotations

from pathlib import Path


class SandboxViolation(ValueError):
    """Raised when an operation escapes the project boundary."""


class ProjectSandbox:
    """Resolve paths within one project and protect Git internals."""

    def __init__(self, root: Path) -> None:
        self.root = root.resolve(strict=True)

    def resolve(self, value: str | Path, *, for_write: bool = False) -> Path:
        """Resolve a path and reject traversal, symlink escape, and .git access."""
        candidate = Path(value)
        if not candidate.is_absolute():
            candidate = self.root / candidate
        if ".git" in candidate.parts:
            raise SandboxViolation("Access to .git is denied")
        resolved = candidate.resolve(strict=not for_write)
        try:
            relative = resolved.relative_to(self.root)
        except ValueError as error:
            raise SandboxViolation("Path is outside the project root") from error
        if ".git" in relative.parts:
            raise SandboxViolation("Access to .git is denied")
        return resolved

    def warn_sensitive(self, path: Path) -> bool:
        """Return whether a path resembles a dotenv secret file."""
        return path.name == ".env" or path.name.startswith(".env.")
