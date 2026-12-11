"""Bottom status line."""

from __future__ import annotations

from pathlib import Path

from textual.widgets import Static

from fanger import __version__
from fanger.i18n import t


class StatusBar(Static):
    """Display project, app version, language, theme, and current mode."""

    def update_status(self, root: Path, language: str, theme: str, mode: str) -> None:
        """Render the current status values."""
        project = str(root).replace(str(Path.home()), "~", 1)
        self.update(
            f"{project}  ·  Fanger {__version__}  ·  "
            f"{t('status.commands', language)}  ·  {language.upper()}  ·  {theme}  ·  "
            f"{t('status.mode', language, mode=mode.title())}"
        )
