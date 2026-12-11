"""Theme picker with temporary live previews."""

from __future__ import annotations

from collections.abc import Callable

from textual.app import ComposeResult
from textual.containers import Vertical
from textual.screen import ModalScreen
from textual.widgets import Input, OptionList
from textual.widgets.option_list import Option

from fanger.i18n import t


class ThemePalette(ModalScreen[str | None]):
    """Search, preview, and select a theme without persisting previews."""

    def __init__(
        self,
        names: list[str],
        language: str,
        preview: Callable[[str], None],
    ) -> None:
        super().__init__()
        self.names = names
        self.language = language
        self.preview = preview

    def compose(self) -> ComposeResult:
        with Vertical(id="palette-box"):
            yield Input(placeholder=t("theme.search", self.language), id="theme-search")
            yield OptionList(id="theme-options")

    def on_mount(self) -> None:
        self.refresh_options("")
        self.query_one("#theme-search", Input).focus()

    def on_input_changed(self, event: Input.Changed) -> None:
        self.refresh_options(event.value)

    def on_input_submitted(self, event: Input.Submitted) -> None:
        options = self.query_one("#theme-options", OptionList)
        if options.highlighted is not None:
            option = options.get_option_at_index(options.highlighted)
            self.dismiss(option.id)

    def refresh_options(self, query: str) -> None:
        options = self.query_one("#theme-options", OptionList)
        options.clear_options()
        folded = query.strip().casefold()
        names = [name for name in self.names if folded in name.casefold()]
        for name in names:
            options.add_option(Option(name, id=name))
        if options.option_count:
            options.highlighted = 0

    def on_option_list_option_highlighted(self, event: OptionList.OptionHighlighted) -> None:
        if event.option is not None:
            self.preview(event.option.id)

    def on_option_list_option_selected(self, event: OptionList.OptionSelected) -> None:
        self.dismiss(event.option.id)
