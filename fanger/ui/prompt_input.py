"""Prompt editor with app-specific keyboard actions."""

from __future__ import annotations

from textual import events
from textual.message import Message
from textual.widgets import TextArea


class PromptSubmitted(Message):
    """Posted when the user submits a prompt."""

    def __init__(self, value: str) -> None:
        super().__init__()
        self.value = value


class PromptInput(TextArea):
    """A multiline prompt editor that grows within a bounded height."""

    BINDINGS = [
        ("enter", "submit", "Send"),
        ("shift+enter", "newline", "New line"),
        ("tab", "toggle_mode", "Toggle mode"),
        ("up", "history_up", "Previous prompt"),
        ("down", "history_down", "Next prompt"),
    ]

    def __init__(self, placeholder: str = "", **kwargs: object) -> None:
        super().__init__(text="", soft_wrap=True, show_line_numbers=False, placeholder=placeholder, **kwargs)
        self.styles.height = 3
        self.styles.min_height = 1
        self.styles.max_height = 8
        self.styles.border = ("round", "blue")

    def action_submit(self) -> None:
        """Send the current prompt to the application."""
        value = self.text.strip()
        if value:
            self.post_message(PromptSubmitted(value))

    def action_newline(self) -> None:
        """Insert a newline without submitting."""
        self.insert("\n")

    def action_toggle_mode(self) -> None:
        """Toggle Build/Plan mode through the application."""
        self.app.action_toggle_mode()

    def action_history_up(self) -> None:
        """Recall the previous prompt."""
        if self.cursor_location[0] == 0:
            self.app.action_history_up()
        else:
            self.action_cursor_up()

    def action_history_down(self) -> None:
        """Recall the next prompt or move the cursor down."""
        if self.cursor_location[0] == self.document.line_count - 1:
            self.app.action_history_down()
        else:
            self.action_cursor_down()

    def on_key(self, event: events.Key) -> None:
        """Handle submission and alternate multiline editing keys."""
        if event.key == "enter":
            self.action_submit()
            event.stop()
        elif event.key in {"shift+enter", "ctrl+j"}:
            self.insert("\n")
            event.stop()


class FilePrompt(PromptInput):
    """Prompt input with a localized hint."""
