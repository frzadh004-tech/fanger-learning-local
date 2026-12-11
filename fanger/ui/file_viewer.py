"""Read-only text file viewer with optional editing."""

from __future__ import annotations

from pathlib import Path

from textual.app import ComposeResult
from textual.containers import Vertical
from textual.widgets import Static, TextArea


class FileViewer(Vertical):
    """Display file contents and allow explicit edit mode."""

    def __init__(self, path: Path, content: str, editable: bool = False) -> None:
        super().__init__()
        self.path = path
        self.content = content
        self.editable = editable

    def compose(self) -> ComposeResult:
        yield Static(str(self.path), id="file-title")
        yield TextArea(self.content, read_only=not self.editable, show_line_numbers=True, id="file-content")
