"""Session context sidebar."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Vertical
from textual.widgets import Static

from fanger.i18n import t


class Sidebar(Vertical):
    """Show session settings and accepted changes."""

    def compose(self) -> ComposeResult:
        yield Static(t("nav.context"), classes="section-title")
        yield Static(id="sidebar-session")
        yield Static(id="sidebar-mode")
        yield Static(id="sidebar-agent")
        yield Static(id="sidebar-model")
        yield Static(id="sidebar-course")
        yield Static(t("nav.changed"), classes="section-title")
        yield Static(t("nav.no_changes"), id="changed-files")
        yield Static("Context · 0 tokens", id="context-usage", classes="muted")
