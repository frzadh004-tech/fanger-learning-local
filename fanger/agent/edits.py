"""Accepted edit history and undo support."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path


@dataclass
class AcceptedEdit:
    """A committed edit and its original contents."""

    path: Path
    before: str | None
    after: str


class EditHistory:
    """Keep accepted edits in reverse-application order."""

    def __init__(self) -> None:
        self._edits: list[AcceptedEdit] = []

    def record(self, edit: AcceptedEdit) -> None:
        """Append a successfully applied edit."""
        self._edits.append(edit)

    def undo(self) -> AcceptedEdit | None:
        """Restore the previous file contents and return the reverted edit."""
        if not self._edits:
            return None
        edit = self._edits.pop()
        if edit.before is None:
            edit.path.unlink(missing_ok=True)
        else:
            edit.path.write_text(edit.before, encoding="utf-8")
        return edit

    @property
    def paths(self) -> list[str]:
        """Return unique changed file paths."""
        return list(dict.fromkeys(str(edit.path) for edit in self._edits))
