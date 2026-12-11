"""Permission prompt for proposed project changes."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical
from textual.screen import ModalScreen
from textual.widgets import Button, Static

from fanger.i18n import t


class PermissionDialog(ModalScreen[str | None]):
    """Ask the user before applying a proposed change."""

    def __init__(self, proposal: str, language: str, allow_session_edit: bool = True) -> None:
        super().__init__()
        self.proposal = proposal
        self.language = language
        self.allow_session_edit = allow_session_edit

    def compose(self) -> ComposeResult:
        with Vertical(classes="dialog-box"):
            yield Static(t("permission.title", self.language))
            yield Static(self.proposal, id="proposal-content", markup=False)
            with Horizontal():
                yield Button(t("permission.allow", self.language), id="allow", variant="primary")
                if self.allow_session_edit:
                    yield Button(t("permission.session", self.language), id="allow-session")
                yield Button(t("permission.reject", self.language), id="reject", variant="error")

    def on_button_pressed(self, event: Button.Pressed) -> None:
        """Return the chosen permission decision."""
        self.dismiss(event.button.id)
