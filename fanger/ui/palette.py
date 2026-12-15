"""Fuzzy command palette modal."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.binding import Binding
from textual.containers import Vertical
from textual.screen import ModalScreen
from textual.widgets import Input, OptionList
from textual.widgets.option_list import Option

from fanger.commands.registry import COMMANDS, fuzzy_search
from fanger.i18n import t


class CommandPalette(ModalScreen[str | None]):
    """Search and select a command using keyboard or touch."""

    BINDINGS = [
        Binding("tab", "move_to_options", "Move to results", priority=True),
        Binding("down", "next_option", "Next result", priority=True),
        Binding("up", "previous_option", "Previous result", priority=True),
    ]

    def __init__(self, language: str) -> None:
        super().__init__()
        self.language = language

    def compose(self) -> ComposeResult:
        with Vertical(id="palette-box"):
            yield Input(placeholder=t("palette.placeholder", self.language), id="palette-input")
            yield OptionList(id="palette-options")

    def on_mount(self) -> None:
        """Populate the initial command list."""
        self.refresh_options("")
        self.query_one("#palette-input", Input).focus()

    def on_input_changed(self, event: Input.Changed) -> None:
        """Filter the command list as the user types."""
        self.refresh_options(event.value)

    def on_input_submitted(self, event: Input.Submitted) -> None:
        """Run the highlighted command when search input is focused."""
        options = self.query_one("#palette-options", OptionList)
        if options.highlighted is not None:
            self.dismiss(options.get_option_at_index(options.highlighted).id)

    def action_move_to_options(self) -> None:
        """Move keyboard focus from search to the filtered list."""
        options = self.query_one("#palette-options", OptionList)
        if options.option_count:
            options.highlighted = (options.highlighted or 0) + 1
            if options.highlighted >= options.option_count:
                options.highlighted = 0
        options.focus()

    def action_next_option(self) -> None:
        """Move to the next command without leaving the options list."""
        options = self.query_one("#palette-options", OptionList)
        if options.option_count:
            options.highlighted = (
                (options.highlighted or 0) + 1
            ) % options.option_count

    def action_previous_option(self) -> None:
        """Move to the previous command without leaving the options list."""
        options = self.query_one("#palette-options", OptionList)
        if options.option_count:
            options.highlighted = (
                (options.highlighted or 0) - 1
            ) % options.option_count

    def refresh_options(self, query: str) -> None:
        """Replace palette rows with localized, fuzzy-matched commands."""
        options = self.query_one("#palette-options", OptionList)
        options.clear_options()
        titles = {command.id: t(command.title_key, self.language) for command in COMMANDS}
        matched = fuzzy_search(query, list(titles.values()))
        for title in matched:
            command = next(item for item in COMMANDS if titles[item.id] == title)
            category = t(command.category_key, self.language)
            hint = f"  {command.keybinding}" if command.keybinding else ""
            options.add_option(Option(f"{title}  ·  {category}{hint}", id=command.id))
        if options.option_count:
            options.highlighted = 0

    def on_option_list_option_selected(self, event: OptionList.OptionSelected) -> None:
        """Dismiss with the selected command id."""
        self.dismiss(event.option.id)
