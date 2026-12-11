"""Home screen layout."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Center, Vertical
from textual.widgets import Label, Static

from fanger.i18n import t
from fanger.ui.logo import Logo
from fanger.ui.prompt_input import PromptInput


class HomeView(Vertical):
    """Centered home content and request editor."""

    def compose(self) -> ComposeResult:
        yield Center(Logo(id="logo"))
        yield Center(Label(t("home.tagline"), id="tagline"))
        yield PromptInput(t("home.placeholder"), id="prompt")
        yield Static(id="home-slash-suggestions", classes="slash-suggestions hidden")
        yield Static(id="home-meta")
        yield Static(id="tip", classes="muted")
