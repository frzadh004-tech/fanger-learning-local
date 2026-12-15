"""Application settings dialog."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical
from textual.screen import ModalScreen
from textual.widgets import Button, OptionList, Static
from textual.widgets.option_list import Option


class SettingsScreen(ModalScreen[tuple[str, str] | None]):
    """Choose and save the default active agent or open provider setup."""

    def __init__(
        self,
        title: str,
        active_agent_label: str,
        choices: list[tuple[str, str]],
        current_agent: str,
        save_label: str,
        cancel_label: str,
        provider_label: str,
        marketplace_label: str = "Provider Marketplace",
    ) -> None:
        super().__init__()
        self.title = title
        self.active_agent_label = active_agent_label
        self.choices = choices
        self.current_agent = current_agent
        self.save_label = save_label
        self.cancel_label = cancel_label
        self.provider_label = provider_label
        self.marketplace_label = marketplace_label

    def compose(self) -> ComposeResult:
        with Vertical(id="settings-box"):
            yield Static(self.title)
            yield Static(self.active_agent_label, classes="section-title")
            yield OptionList(
                *(Option(label, id=value) for value, label in self.choices),
                id="settings-agent-options",
            )
            with Horizontal():
                yield Button(self.save_label, id="settings-save", variant="primary")
                yield Button(self.cancel_label, id="settings-cancel")
            yield Button(self.provider_label, id="settings-provider")
            yield Button(self.marketplace_label, id="settings-marketplace")

    def on_mount(self) -> None:
        options = self.query_one("#settings-agent-options", OptionList)
        for index in range(options.option_count):
            if options.get_option_at_index(index).id == self.current_agent:
                options.highlighted = index
                break

    def on_button_pressed(self, event: Button.Pressed) -> None:
        if event.button.id == "settings-cancel":
            self.dismiss(None)
        elif event.button.id == "settings-provider":
            self.dismiss(("provider", ""))
        elif event.button.id == "settings-marketplace":
            self.dismiss(("marketplace", ""))
        elif event.button.id == "settings-save":
            options = self.query_one("#settings-agent-options", OptionList)
            if options.highlighted is not None:
                value = options.get_option_at_index(options.highlighted).id
                self.dismiss(("agent", value))
