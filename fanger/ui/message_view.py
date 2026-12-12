"""Message widgets for a coding session."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical
from textual.widgets import Markdown, Static

from fanger.i18n import t
from fanger.storage.sessions import Message


class MessageView(Vertical):
    """Render one conversation message with role-specific framing."""

    def __init__(self, message: Message, language: str, **kwargs: object) -> None:
        super().__init__(**kwargs)
        self.message = message
        self.language = language

    def compose(self) -> ComposeResult:
        label = (
            t("session.you", self.language)
            if self.message.role == "user"
            else t("session.tool", self.language)
            if self.message.role == "tool"
            else t("session.assistant", self.language)
        )
        yield Horizontal(Static("▌", classes="message-bar"), Static(f"[b]{label}[/b]", classes="message-label"))
        if self.message.kind == "tool":
            yield Static(self.message.content, classes="tool-line", markup=False)
        elif self.message.role == "user":
            yield Static(self.message.content, classes="user-content", markup=False)
        else:
            yield Markdown(self.message.content, classes="assistant-content")
