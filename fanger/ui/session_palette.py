"""Agent-filtered searchable picker for saved sessions."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical
from textual.screen import ModalScreen
from textual.widgets import Button, Input, OptionList, Static
from textual.widgets.option_list import Option

from fanger.commands.registry import fuzzy_search
from rich.markup import escape


class SessionPalette(ModalScreen[str | None]):
    """Filter sessions by agent and fuzzy-match their visible labels."""

    def __init__(
        self,
        title: str,
        choices: list[tuple[str, str, str]],
        filters: dict[str, str],
        placeholder: str,
    ) -> None:
        super().__init__()
        self.title = title
        self.choices = choices
        self.filters = filters
        self.placeholder = placeholder
        self.active_filter = "all"
        self.search_query = ""

    def compose(self) -> ComposeResult:
        with Vertical(id="palette-box"):
            yield Static(self.title)
            with Horizontal(id="session-filters"):
                for key, label in self.filters.items():
                    yield Button(label, id=f"session-filter-{key}")
            yield Input(placeholder=self.placeholder, id="selection-search")
            yield OptionList(id="selection-options")

    def on_mount(self) -> None:
        self.refresh_options()
        self.query_one("#selection-search", Input).focus()

    def on_input_changed(self, event: Input.Changed) -> None:
        self.search_query = event.value
        self.refresh_options()

    def on_input_submitted(self, event: Input.Submitted) -> None:
        self.search_query = event.value
        self.refresh_options()
        options = self.query_one("#selection-options", OptionList)
        if options.option_count:
            highlighted = options.highlighted
            if highlighted is None:
                highlighted = 0
            self.dismiss(options.get_option_at_index(highlighted).id)

    def on_button_pressed(self, event: Button.Pressed) -> None:
        button_id = event.button.id or ""
        if not button_id.startswith("session-filter-"):
            return
        selected = button_id.removeprefix("session-filter-")
        if selected not in self.filters:
            return
        self.active_filter = selected
        self.refresh_options()

    def refresh_options(self) -> None:
        options = self.query_one("#selection-options", OptionList)
        options.clear_options()
        choices = [
            (session_id, agent, label)
            for session_id, agent, label in self.choices
            if self.active_filter == "all" or agent == self.active_filter
        ]
        searchable_titles = [
            label.split(" · ", maxsplit=1)[0]
            for _, _, label in choices
        ]
        ranked_titles = fuzzy_search(
            self.search_query,
            searchable_titles,
            minimum_score=0.4,
        )
        rank = {title: index for index, title in enumerate(ranked_titles)}
        choices.sort(
            key=lambda choice: rank.get(choice[2].split(" · ", maxsplit=1)[0], len(rank))
        )
        for session_id, _, label in choices:
            if label.split(" · ", maxsplit=1)[0] in rank:
                options.add_option(Option(escape(label), id=session_id))
        if options.option_count:
            options.highlighted = 0

    def on_option_list_option_selected(self, event: OptionList.OptionSelected) -> None:
        self.dismiss(event.option.id)
