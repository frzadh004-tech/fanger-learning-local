"""Searchable selector for persisted course and lesson entries."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Vertical
from textual.screen import ModalScreen
from textual.widgets import Input, OptionList, Static
from textual.widgets.option_list import Option
from rich.markup import escape


class SelectionPalette(ModalScreen[str | None]):
    """Filter labeled choices and return the selected identifier."""

    def __init__(self, title: str, choices: list[tuple[str, str]], placeholder: str) -> None:
        super().__init__()
        self.title = title
        self.choices = choices
        self.placeholder = placeholder

    def compose(self) -> ComposeResult:
        with Vertical(id="palette-box"):
            yield Static(self.title)
            yield Input(placeholder=self.placeholder, id="selection-search")
            yield OptionList(id="selection-options")

    def on_mount(self) -> None:
        self.refresh_options("")
        self.query_one("#selection-search", Input).focus()

    def on_input_changed(self, event: Input.Changed) -> None:
        self.refresh_options(event.value)

    def on_input_submitted(self, event: Input.Submitted) -> None:
        options = self.query_one("#selection-options", OptionList)
        if options.highlighted is not None:
            self.dismiss(options.get_option_at_index(options.highlighted).id)

    def refresh_options(self, query: str) -> None:
        options = self.query_one("#selection-options", OptionList)
        options.clear_options()
        folded = query.strip().casefold()
        for value, label in self.choices:
            if folded in label.casefold():
                options.add_option(Option(escape(label), id=value))
        if options.option_count:
            options.highlighted = 0

    def on_option_list_option_selected(self, event: OptionList.OptionSelected) -> None:
        self.dismiss(event.option.id)
