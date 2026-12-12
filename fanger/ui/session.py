"""Session message and prompt layout."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Vertical, VerticalScroll
from textual.widgets import Static

from fanger.ui.prompt_input import PromptInput


class SessionView(Vertical):
    """Scrollable chat history followed by the prompt editor."""

    def compose(self) -> ComposeResult:
        yield Static(id="session-heading")
        yield VerticalScroll(id="messages")
        yield Static(id="thinking-indicator", classes="muted hidden")
        yield PromptInput(id="session-prompt")
        yield Static(id="session-slash-suggestions", classes="slash-suggestions hidden")
