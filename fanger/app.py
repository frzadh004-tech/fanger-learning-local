"""Textual application shell for the Fanger coding assistant."""

from __future__ import annotations

import asyncio
import json
import os
import re
import sqlite3
import time
from pathlib import Path
from urllib.parse import urlsplit

import httpx
from rich.markup import escape
from textual import events
from textual.app import App, ComposeResult
from textual.binding import Binding
from textual.containers import Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.theme import Theme
from textual.widgets import Button, DirectoryTree, Input, Label, Markdown, Static, TextArea
from textual.worker import WorkerFailed

from fanger import __version__
from fanger.agent.agents import AGENTS, agent_prompt
from fanger.agent.course_builder import course_topic_from_request, generate_course
from fanger.agent.demo_client import respond as demo_respond
from fanger.agent.edits import AcceptedEdit, EditHistory
from fanger.agent.index import ProjectIndex
from fanger.agent.orchestrator import (
    MAX_TOOL_ROUNDS,
    PLAN_TOOL_SCHEMAS,
    TOOL_SCHEMAS,
    ToolExecutor,
)
from fanger.agent.provider import ProviderProbe, ProviderProtocolError, ToolCall, probe_provider, stream_events
from fanger.agent.redaction import redact, redact_secrets
from fanger.agent.tools import ProjectTools, Proposal
from fanger.commands.builtin_commands import SLASH_HELP
from fanger.commands.registry import COMMANDS
from fanger.commands.slash import parse_slash
from fanger.config import (
    FangerConfig,
    ProviderProfile,
    validate_profile_name,
    validate_provider_url,
)
from fanger.i18n import t
from fanger.paths import project_history_path
from fanger.storage.history import PromptHistoryStore
from fanger.storage.credentials import CredentialStore
from fanger.storage.learning import LearningStore, STAGE_TRANSITIONS
from fanger.storage.sessions import Message, Session, SessionStore
from fanger.themes import load_themes
from fanger.ui.file_tree import ProjectTree
from fanger.ui.diff_view import unified_diff
from fanger.ui.home import HomeView
from fanger.ui.learning_workspace import LearningWorkspace
from fanger.ui.logo import ASCII_LOGO, LOGO
from fanger.ui.message_view import MessageView
from fanger.ui.palette import CommandPalette
from fanger.ui.permission_dialog import PermissionDialog
from fanger.ui.provider_setup import ProviderSetupScreen
from fanger.ui.provider_marketplace import ProviderMarketplaceScreen, find_provider
from fanger.ui.prompt_input import PromptInput, PromptSubmitted
from fanger.ui.session import SessionView
from fanger.ui.session_palette import SessionPalette
from fanger.ui.settings import SettingsScreen
from fanger.ui.selection import SelectionPalette
from fanger.ui.sidebar import Sidebar
from fanger.ui.status_bar import StatusBar
from fanger.ui.theme_palette import ThemePalette


def provider_auth_error_message(status_code: int, source: str, api_key: str) -> str:
    """Return a safe 401/403 provider-authentication message."""
    del api_key
    if status_code in {401, 403}:
        return (
            f"Provider authentication failed ({status_code}) using key source {source}. "
            "Re-enter the key in Settings → Provider."
        )
    return f"Provider request failed ({status_code})."


class FangerApp(App[None]):
    """Local-first coding assistant with explicit user-controlled actions."""

    TITLE = "Fanger"
    CSS = """
    Screen { background: $background; color: $foreground; }
    #topbar { height: 1; background: $surface; padding: 0 1; }
    #tagline { color: $text-muted; height: 1; }
    #workspace { height: 1fr; }
    #file-tree { width: 30; border-right: solid $border; }
    #sidebar { width: 34; border-left: solid $border; padding: 1; }
    #main { width: 1fr; padding: 1 2; }
    #home { width: 1fr; height: 1fr; align: center middle; }
    #logo { color: $primary; text-align: center; height: 6; }
    #tagline { text-align: center; }
    #prompt { width: 80%; max-width: 90; margin: 1 0; border: round $primary; background: $surface; }
    #home-meta, #tip { width: 80%; max-width: 90; text-align: center; color: $text-muted; height: 1; }
    #session-view { height: 1fr; }
    #session-heading { height: 1; color: $text-muted; }
    #messages { height: 1fr; padding: 1 0; }
    #thinking-indicator { height: 1; color: $secondary; padding-left: 2; }
    .message { height: auto; margin: 1 0; padding: 0 1; }
    .message > Horizontal { height: 1; }
    .message-bar, .message-label { height: 1; }
    .message-bar { color: $primary; width: 2; }
    .message-label { color: $primary; }
    .user-content, .assistant-content, .tool-line { height: auto; }
    .user-content { margin: 0 0 0 2; }
    .assistant-content { margin: 0 0 0 2; }
    .tool-line { color: $secondary; margin-left: 2; }
    #session-prompt { margin-top: 1; border: round $primary; background: $surface; }
    .slash-suggestions { height: 1; color: $text-muted; }
    #status { height: 1; background: $panel; color: $text-muted; padding: 0 1; }
    .section-title { color: $primary; text-style: bold; margin-top: 1; }
    .muted { color: $text-muted; }
    #palette-box { width: 70%; max-width: 80; height: 70%; max-height: 18; padding: 1; background: $surface; border: round $primary; }
    #palette-options { height: 1fr; }
    #settings-box { width: 70%; max-width: 80; height: auto; max-height: 80%; padding: 1; background: $surface; border: round $primary; }
    #settings-agent-options { height: 8; }
    #session-filters { height: 3; }
    .dialog-box { width: 80%; max-width: 90; height: auto; max-height: 80%; padding: 1; background: $surface; border: round $warning; }
    #proposal-content { height: 1fr; max-height: 18; overflow-y: auto; }
    .hidden { display: none; }
    """
    BINDINGS = [
        Binding("ctrl+p", "open_palette", "Commands", priority=True),
        Binding("ctrl+o", "open_sessions", "Sessions", priority=True),
        Binding("ctrl+r", "search_history", "Search history", priority=True),
        Binding("ctrl+a", "cycle_agent", "Switch agent", priority=True),
        Binding("ctrl+n", "new_session", "New session", priority=True),
        Binding("ctrl+b", "toggle_sidebar", "Sidebar", priority=True),
        Binding("ctrl+t", "toggle_tree", "File tree", priority=True),
        Binding("ctrl+c", "quit_twice", "Quit", priority=True),
        Binding("escape", "cancel_or_back", "Cancel / Back", priority=True),
        Binding("tab", "toggle_mode", "Toggle mode", priority=False),
        Binding("ctrl+s", "save_file", "Save file", priority=True),
        Binding("n", "new_project_file", "New file", priority=False),
        Binding("shift+n", "new_project_directory", "New folder", priority=False),
        Binding("r", "rename_project_entry", "Rename", priority=False),
        Binding("delete", "delete_project_entry", "Delete", priority=False),
    ]

    def __init__(
        self,
        project_root: Path,
        *,
        config: FangerConfig | None = None,
        session_store: SessionStore | None = None,
        learning_store: LearningStore | None = None,
        **kwargs: object,
    ) -> None:
        super().__init__(**kwargs)
        self.project_root = project_root.resolve()
        self._persist_config = config is None
        self.config = config or FangerConfig.load()
        self.themes = load_themes()
        self.language = self.config.ui.language or "en"
        self.active_theme = self.config.ui.theme if self.config.ui.theme in self.themes else "tokyonight"
        self.mode = "build"
        self.session = Session(
            model=self.config.provider.default_model,
            agent=self.config.ui.default_agent,
            project_root=str(self.project_root),
        )
        self.agent_session_ids: dict[tuple[str, str], str] = {
            (str(self.project_root), self.session.agent): self.session.id
        }
        self.sessions = session_store or SessionStore()
        self.learning = learning_store or LearningStore()
        self.credentials = CredentialStore()
        self.sessions.save(self.session)
        self.sidebar_visible = True
        self.tree_visible = True
        self.demo = not bool(self._provider_candidates())
        self._is_termux = bool(os.environ.get("TERMUX_VERSION"))
        self._stream_render_interval = 0.2 if self._is_termux else 0.08
        self.run_task: asyncio.Task[None] | None = None
        self.show_thinking = True
        self.thinking_frame = 0
        self.edit_history = EditHistory()
        self.approved_session_edits: set[str] = set()
        self.quit_pressed_at = 0.0
        self.history_store = PromptHistoryStore(project_history_path(self.project_root))
        try:
            self.prompt_history = self._load_history()
            self.history_load_error = ""
        except (OSError, ValueError) as error:
            self.prompt_history = []
            self.history_load_error = str(error)
        self.history_index = len(self.prompt_history)
        self.history_draft: str | None = None
        self.slash_candidates: dict[str, list[str]] = {}
        self.slash_selection: dict[str, int] = {}
        self._register_themes()
        self.theme = self.active_theme

    def _register_themes(self) -> None:
        for name, colors in self.themes.items():
            system = name == "system"
            self.register_theme(
                Theme(
                    name=name,
                    primary="ansi_blue" if system else colors["primary"],
                    secondary="ansi_magenta" if system else colors["secondary"],
                    warning="ansi_yellow" if system else colors["warning"],
                    error="ansi_red" if system else colors["error"],
                    success="ansi_green" if system else colors["success"],
                    accent="ansi_cyan" if system else colors["accent"],
                    foreground="ansi_white" if system else colors["text"],
                    background="ansi_default" if system else colors["background"],
                    surface="ansi_default" if system else colors["background_panel"],
                    panel="ansi_default" if system else colors["code_bg"],
                    dark=True,
                    ansi=system,
                    variables={
                        "border": "ansi_bright_black" if system else colors["border"],
                        "text-muted": "ansi_bright_black" if system else colors["text_muted"],
                    },
                )
            )

    def compose(self) -> ComposeResult:
        yield Static(id="topbar")
        with Horizontal(id="workspace"):
            yield ProjectTree(self.project_root)
            with Vertical(id="main"):
                yield HomeView(id="home")
                yield SessionView(id="session-view", classes="hidden")
            yield Sidebar(id="sidebar")
        yield StatusBar(id="status")

    def on_mount(self) -> None:
        self._refresh_ui()
        self._apply_responsive_layout()
        self.query_one("#prompt", PromptInput).focus()
        self.thinking_timer = self.set_interval(
            0.5 if self._is_termux else 0.12,
            self._animate_thinking,
        )
        if self.history_load_error:
            self.notify(f"Unable to load prompt history: {self.history_load_error}", severity="error")

    def action_complete_slash(self) -> None:
        """Complete the closest registered slash command in the focused editor."""
        editor = self.focused if isinstance(self.focused, PromptInput) else None
        if editor is None:
            return
        text = editor.text.strip()
        if not text.lstrip().startswith("/") or " " in text:
            return
        candidates = self.slash_candidates.get(editor.id or "", [])
        if not candidates:
            return
        index = self.slash_selection.get(editor.id or "", 0) % len(candidates)
        completed = candidates[index].split()[0] + " "
        editor.text = completed
        editor.move_cursor((0, len(completed)))

    def on_text_area_changed(self, event: TextArea.Changed) -> None:
        if event.text_area.id == "prompt":
            target_id = "#home-slash-suggestions"
        elif event.text_area.id == "session-prompt":
            target_id = "#session-slash-suggestions"
        else:
            return
        text = event.text_area.text.lstrip()
        target = self.query_one(target_id, Static)
        if not text.startswith("/"):
            self.slash_candidates.pop(event.text_area.id or "", None)
            self.slash_selection.pop(event.text_area.id or "", None)
            target.update("")
            target.add_class("hidden")
            return
        token = text[1:].split(maxsplit=1)[0].casefold() if text[1:].strip() else ""
        matches = [
            command.slash.split()[0]
            for command in COMMANDS
            if command.slash and command.slash.split()[0].casefold().startswith("/" + token)
        ]
        matches = list(dict.fromkeys(matches))[:5]
        if token:
            matches.sort(key=lambda command: command.casefold() != f"/{token}")
        editor_id = event.text_area.id or ""
        if self.slash_candidates.get(editor_id) != matches:
            self.slash_selection[editor_id] = 0
        self.slash_candidates[editor_id] = matches
        selected = self.slash_selection.get(editor_id, 0)
        target.update(
            "  ".join(
                f"[bold reverse]{item}[/]" if index == selected else item
                for index, item in enumerate(matches)
            )
        )
        if matches:
            target.remove_class("hidden")
        else:
            target.add_class("hidden")
    def on_unmount(self) -> None:
        timer = getattr(self, "thinking_timer", None)
        if timer is not None:
            timer.stop()
        self.learning.close()

    def on_resize(self, event: events.Resize) -> None:
        """Adapt side panels and home branding to the terminal width."""
        self._apply_responsive_layout()

    def _apply_responsive_layout(self) -> None:
        if not self.is_mounted:
            return
        compact = self.size.width < 100
        self.query_one("#file-tree").display = (
            self.tree_visible and not compact and self.session.agent == "build"
        )
        self.query_one("#sidebar").display = self.sidebar_visible and not compact
        logo = self.query_one("#logo")
        if self.size.width < 60:
            logo.update("[b]FANGER[/b]")
        else:
            logo.update(ASCII_LOGO if self.config.ui.ascii_icons else LOGO)
        logo.styles.height = 1 if self.size.width < 60 else 6

    def _refresh_ui(self) -> None:
        provider = (
            f"{self.config.active_provider} · {self.session.model} · "
            f"{'configured' if not self.demo else 'demo'}"
        )
        mode = (
            t(f"home.mode.{self.mode}", self.language)
            if self.session.agent == "build"
            else t(f"agent.{self.session.agent}", self.language)
        )
        agent = t(f"agent.{self.session.agent}", self.language)
        self.query_one("#tagline", Static).update(t("home.tagline", self.language))
        placeholder = (
            t("home.placeholder.tutor", self.language)
            if self.session.agent == "tutor"
            else t("home.placeholder", self.language)
        )
        for widget_id in ("#prompt", "#session-prompt"):
            self.query_one(widget_id, PromptInput).placeholder = placeholder
        self.query_one("#topbar", Static).update(
            f"[b]FANGER[/b]  /  {agent}  /  {escape(self.session.title)}   "
            f"{'[bold yellow]DEMO[/]' if self.demo else '[green]● CONNECTED[/]'}"
        )
        self.query_one("#home-meta", Static).update(
            f"{mode}  ·  {escape(provider)}"
        )
        tips = [t("home.tip.palette", self.language)]
        if self.session.agent != "tutor":
            tips.append(t("home.tip.files", self.language))
        tips.append(
            t("home.tip.mode", self.language)
            if self.session.agent == "build"
            else t("home.tip.agents", self.language)
        )
        self.query_one("#tip", Static).update("  ·  ".join(tips))
        self.query_one("#status", StatusBar).update_status(
            self.project_root,
            self.language,
            self.active_theme,
            mode,
            self.session.prompt_tokens,
            self.session.completion_tokens,
            self.session.usage_reported,
        )
        self.query_one("#sidebar-session", Static).update(escape(self.session.title))
        self.query_one("#sidebar-mode", Static).update(escape(f"Mode · {mode}"))
        self.query_one("#sidebar-agent", Static).update(escape(f"Agent · {agent}"))
        self.query_one("#sidebar-model", Static).update(escape(f"Model · {self.session.model}"))
        course_label = "No course selected"
        if self.session.course_id:
            try:
                course_label = self.learning.get_course(self.session.course_id).title
                if self.session.lesson_id:
                    course_label += " / " + self.learning.get_lesson(self.session.lesson_id).title
            except KeyError:
                course_label = "Selected course is unavailable"
        self.query_one("#sidebar-course", Static).update(escape(f"Course · {course_label}"))
        usage_text = (
            t(
                "status.tokens",
                self.language,
                prompt=f"{self.session.prompt_tokens:,}",
                completion=f"{self.session.completion_tokens:,}",
            )
            if self.session.usage_reported
            else t("status.tokens.unavailable", self.language)
        )
        self.query_one("#context-usage", Static).update(usage_text)
        changed_files = (
            "\n".join(Path(path).name for path in self.edit_history.paths)
            if self.session.agent == "build"
            else t("nav.no_changes", self.language)
        )
        self.query_one("#changed-files", Static).update(
            "\n".join(escape(line) for line in changed_files.splitlines())
        )
        border_color = self.themes[self.active_theme][
            "warning" if self.session.agent == "build" and self.mode == "plan" else "primary"
        ]
        for widget_id in ("#prompt", "#session-prompt"):
            widget = self.query_one(widget_id, PromptInput)
            widget.styles.border = ("round", border_color)

    def action_open_palette(self) -> None:
        """Open the searchable command palette."""
        self.push_screen(CommandPalette(self.language), self._run_command)

    def action_open_sessions(self) -> None:
        """Open the searchable list of saved sessions."""
        self._switch_session()

    def _run_command(self, command_id: str | None) -> None:
        if command_id:
            self._execute_command(command_id)

    def action_new_session(self) -> None:
        """Start a fresh conversation."""
        self.session = Session(
            model=self.config.provider.default_model,
            agent=self.session.agent,
            course_id=self.session.course_id if self.session.agent == "tutor" else None,
            lesson_id=self.session.lesson_id if self.session.agent == "tutor" else None,
            project_root=str(self.project_root),
        )
        self.agent_session_ids[(str(self.project_root), self.session.agent)] = self.session.id
        if self.session.agent == "tutor" and self.session.course_id and self.session.lesson_id:
            self.learning.start_tutor_session(
                self.session.id,
                self.session.course_id,
                self.session.lesson_id,
            )
        self.sessions.save(self.session)
        self.query_one("#home").remove_class("hidden")
        self.query_one("#session-view").add_class("hidden")
        self.query_one("#messages", VerticalScroll).remove_children()
        self._refresh_ui()
        self.query_one("#prompt", PromptInput).focus()

    def action_toggle_sidebar(self) -> None:
        """Toggle the right-side context panel."""
        self.sidebar_visible = not self.sidebar_visible
        self.query_one("#sidebar").display = self.sidebar_visible

    def action_toggle_tree(self) -> None:
        """Toggle the project file tree."""
        if self.session.agent != "build":
            self.notify("The file tree is available only in the Build agent", severity="warning")
            return
        self.tree_visible = not self.tree_visible
        self.query_one("#file-tree").display = self.tree_visible

    def _animate_thinking(self) -> None:
        if not self.is_mounted:
            return
        widgets = list(self.screen_stack[0].query("#thinking-indicator"))
        if not widgets:
            return
        widget = widgets[0]
        running = self.run_task is not None and not self.run_task.done()
        if not self.show_thinking or not running:
            widget.add_class("hidden")
            return
        frames = ("|", "/", "-", "\\")
        frame = frames[self.thinking_frame % len(frames)]
        self.thinking_frame += 1
        widget.update(f"[cyan]{frame}[/] {t('thinking.active', self.language)}")
        widget.remove_class("hidden")

    def _toggle_thinking(self) -> None:
        self.show_thinking = not self.show_thinking
        self._animate_thinking()
        key = "thinking.visible" if self.show_thinking else "thinking.hidden"
        self.notify(t(key, self.language))

    async def _wait_for_refresh(self) -> None:
        future: asyncio.Future[None] = asyncio.get_running_loop().create_future()
        if not self.call_after_refresh(future.set_result, None):
            raise RuntimeError("Unable to wait for the UI refresh")
        await future

    def action_toggle_mode(self) -> None:
        """Toggle between permissioned Build and read-only Plan modes."""
        if isinstance(self.focused, PromptInput) and self.focused.text.lstrip().startswith("/"):
            self.action_complete_slash()
            return
        if self.session.agent != "build":
            self.notify("Build/Plan mode is available only in the Build agent", severity="information")
            return
        self.mode = "plan" if self.mode == "build" else "build"
        self.session.mode = self.mode
        self._refresh_ui()

    def action_cycle_agent(self) -> None:
        """Cycle agents in the documented build, tutor, chat order."""
        agents = list(AGENTS)
        current = agents.index(self.session.agent)
        self._switch_agent(agents[(current + 1) % len(agents)])

    def action_search_history(self) -> None:
        """Search submitted prompt history without replacing the editor draft."""
        self.push_screen(
            InputModal(t("history.search", self.language)),
            self._filter_prompt_history,
        )

    def _filter_prompt_history(self, query: str | None) -> None:
        needle = (query or "").strip().casefold()
        if not needle:
            return
        matches = [
            item
            for item in reversed(self.prompt_history)
            if needle in item.casefold()
        ]
        if not matches:
            self.notify(t("history.no_matches", self.language), severity="warning")
            return
        self.push_screen(
            SelectionPalette(
                t("history.results", self.language),
                [(item, item.replace("\n", " ")[:100]) for item in matches],
                t("palette.placeholder", self.language),
            ),
            self._restore_prompt_history,
        )

    def _restore_prompt_history(self, value: str | None) -> None:
        if value is None:
            return
        editor = (
            self.focused
            if isinstance(self.focused, PromptInput)
            else self.query_one("#prompt", PromptInput)
        )
        editor.text = value
        lines = value.splitlines() or [""]
        editor.move_cursor((len(lines) - 1, len(lines[-1])))
        editor.focus()

    def action_history_up(self) -> None:
        """Recall the previous project prompt."""
        if self._move_slash_selection(-1):
            return
        if not self.prompt_history:
            return
        editor = self.focused if isinstance(self.focused, PromptInput) else self.query_one("#prompt", PromptInput)
        if self.history_index == len(self.prompt_history):
            self.history_draft = editor.text
        self.history_index = max(0, self.history_index - 1)
        editor.text = self.prompt_history[self.history_index]

    def action_history_down(self) -> None:
        """Move forward through saved prompt history."""
        if self._move_slash_selection(1):
            return
        if not self.prompt_history:
            return
        self.history_index = min(len(self.prompt_history), self.history_index + 1)
        editor = self.focused if isinstance(self.focused, PromptInput) else self.query_one("#prompt", PromptInput)
        if self.history_index < len(self.prompt_history):
            editor.text = self.prompt_history[self.history_index]
        else:
            editor.text = self.history_draft or ""
            self.history_draft = None

    def _move_slash_selection(self, step: int) -> bool:
        editor = self.focused if isinstance(self.focused, PromptInput) else None
        if (
            editor is None
            or self.history_index != len(self.prompt_history)
            or not editor.text.lstrip().startswith("/")
            or " " in editor.text.strip()
        ):
            return False
        candidates = self.slash_candidates.get(editor.id or "", [])
        if not candidates:
            return False
        editor_id = editor.id or ""
        self.slash_selection[editor_id] = (
            self.slash_selection.get(editor_id, 0) + step
        ) % len(candidates)
        target_id = (
            "#home-slash-suggestions"
            if editor.id == "prompt"
            else "#session-slash-suggestions"
        )
        target = self.query_one(target_id, Static)
        selected = self.slash_selection[editor_id]
        target.update(
            "  ".join(
                f"[bold reverse]{item}[/]" if index == selected else item
                for index, item in enumerate(candidates)
            )
        )
        return True

    def action_cancel_or_back(self) -> None:
        """Cancel current generation or dismiss the active modal."""
        if self.run_task and not self.run_task.done():
            self.run_task.cancel()
            self.notify("Generation cancelled")
        elif len(self.screen_stack) > 1:
            if isinstance(self.screen, ThemePalette):
                self.theme = self.active_theme
            self.pop_screen()

    def action_quit_twice(self) -> None:
        """Require two Ctrl+C presses to quit."""
        now = time.monotonic()
        if now - self.quit_pressed_at < 2:
            self.exit()
        else:
            self.quit_pressed_at = now
            self.notify("Press Ctrl+C again to quit")

    def action_save_file(self) -> None:
        """Save the focused file editor when available."""
        if self.session.agent != "build" or self.mode == "plan":
            self.notify("File editing is available only in Build mode", severity="warning")
            return
        if not self.screen.query("#file-content"):
            return
        viewer = self.screen.query_one("#file-content", TextArea)
        file_screen = self.screen
        path = getattr(file_screen, "path", None)
        if path is None or viewer.read_only:
            return
        before = getattr(file_screen, "saved_content", "")
        try:
            path.write_text(viewer.text, encoding="utf-8")
        except (OSError, UnicodeError) as error:
            self.notify(f"Could not save {path.name}: {error}", severity="error")
            return
        self.edit_history.record(AcceptedEdit(path, before, viewer.text))
        file_screen.saved_content = viewer.text
        self.notify(f"Saved {path.name}")
        asyncio.create_task(self._refresh_project_tree())

    def _selected_project_path(self) -> Path:
        tree = self.query_one("#file-tree", ProjectTree)
        node = tree.cursor_node
        if node is not None and node.data is not None:
            selected = node.data.path.resolve()
            if selected.is_relative_to(self.project_root):
                return selected
        return self.project_root

    def _project_action_base(self) -> Path:
        selected = self._selected_project_path()
        if selected == self.project_root:
            return self.project_root
        return selected if selected.is_dir() else selected.parent

    def action_new_project_file(self) -> None:
        if not isinstance(self.focused, ProjectTree) or self.session.agent != "build" or self.mode == "plan":
            return
        base = self._project_action_base()
        self.push_screen(InputModal("New file name"), lambda name: asyncio.create_task(self._create_project_file(base, name)))

    def action_new_project_directory(self) -> None:
        if not isinstance(self.focused, ProjectTree) or self.session.agent != "build" or self.mode == "plan":
            return
        base = self._project_action_base()
        self.push_screen(InputModal("New folder name"), lambda name: asyncio.create_task(self._create_project_directory(base, name)))

    def action_rename_project_entry(self) -> None:
        if not isinstance(self.focused, ProjectTree) or self.session.agent != "build" or self.mode == "plan":
            return
        selected = self._selected_project_path()
        if selected == self.project_root:
            return
        self.push_screen(
            InputModal("Rename", selected.name),
            lambda name: asyncio.create_task(self._rename_project_entry(selected, name)),
        )

    def action_delete_project_entry(self) -> None:
        if not isinstance(self.focused, ProjectTree) or self.session.agent != "build" or self.mode == "plan":
            return
        selected = self._selected_project_path()
        if selected == self.project_root:
            return
        self.push_screen(
            ConfirmModal(f"Delete {selected.name}?"),
            lambda confirmed: asyncio.create_task(self._delete_project_entry(selected, confirmed)),
        )

    async def _refresh_project_tree(self) -> None:
        tree = self.query_one("#file-tree", ProjectTree)
        await tree.reload()

    async def _create_project_file(self, base: Path, name: str | None) -> None:
        if not name:
            return
        target = (base / name.strip()).resolve()
        try:
            if not target.is_relative_to(self.project_root):
                raise ValueError("File must stay inside the project")
            if target.exists():
                raise FileExistsError("That file or folder already exists")
            target.parent.mkdir(parents=True, exist_ok=True)
            target.touch()
            await self._refresh_project_tree()
            self.notify(f"Created {target.relative_to(self.project_root)}")
        except (OSError, ValueError, FileExistsError) as error:
            self.notify(f"Could not create file: {error}", severity="error")

    async def _create_project_directory(self, base: Path, name: str | None) -> None:
        if not name:
            return
        target = (base / name.strip()).resolve()
        try:
            if not target.is_relative_to(self.project_root):
                raise ValueError("Folder must stay inside the project")
            target.mkdir(parents=False, exist_ok=False)
            await self._refresh_project_tree()
            self.notify(f"Created {target.relative_to(self.project_root)}")
        except (OSError, ValueError, FileExistsError) as error:
            self.notify(f"Could not create folder: {error}", severity="error")

    async def _rename_project_entry(self, selected: Path, name: str | None) -> None:
        if not name:
            return
        target = (selected.parent / name.strip()).resolve()
        try:
            if not target.is_relative_to(self.project_root):
                raise ValueError("Name must stay inside the project")
            if target.exists():
                raise FileExistsError("That file or folder already exists")
            selected.rename(target)
            await self._refresh_project_tree()
            self.notify(f"Renamed to {target.relative_to(self.project_root)}")
        except (OSError, ValueError, FileExistsError) as error:
            self.notify(f"Could not rename: {error}", severity="error")

    async def _delete_project_entry(self, selected: Path, confirmed: bool | None) -> None:
        if not confirmed:
            return
        try:
            if selected.is_dir():
                import shutil
                shutil.rmtree(selected)
            else:
                selected.unlink()
            await self._refresh_project_tree()
            self.notify(f"Deleted {selected.name}")
        except (OSError, ValueError) as error:
            self.notify(f"Could not delete: {error}", severity="error")

    async def on_prompt_submitted(self, event: PromptSubmitted) -> None:
        """Handle prompts from both home and session editors."""
        event.stop()
        submitted = redact_secrets(event.value, [self._provider_api_key()])
        editor = self.focused
        if isinstance(editor, PromptInput):
            editor.text = ""
        command = parse_slash(submitted)
        self._record_prompt_history(submitted)
        if command:
            self._run_slash(command.name, command.argument)
            return
        if self.session.agent == "tutor":
            course_topic = course_topic_from_request(submitted)
            if course_topic:
                asyncio.create_task(self._generate_course_from_topic(course_topic))
                return
        if submitted.startswith("!"):
            if self.session.agent != "build":
                self.notify(
                    "Shell commands are available only in the Build agent",
                    severity="warning",
                )
                return
            await self._run_user_shell(submitted[1:].strip())
            return
        prompt = submitted
        references: list[str] = []
        tools = ProjectTools(self.project_root) if self.session.agent in {"build", "chat"} else None
        for token in prompt.split() if tools is not None else ():
            if not token.startswith("@") or len(token) < 2:
                continue
            try:
                worker = self.run_worker(
                    lambda reference=token[1:]: self._read_project_reference(reference),
                    name="attached-project-file",
                    group="project-files",
                    thread=True,
                    exit_on_error=False,
                )
                references.append(redact(await worker.wait()))
            except WorkerFailed as error:
                self.notify(
                    f"Unable to attach {token}: {error.error}",
                    severity="warning",
                    markup=False,
                )
            except (OSError, UnicodeError, ValueError) as error:
                self.notify(f"Unable to attach {token}: {error}", severity="warning", markup=False)
        if references:
            prompt = f"{prompt}\n\nProject file context:\n" + "\n\n".join(references)
        await self._send_prompt(submitted, prompt)

    def _read_project_reference(self, reference: str) -> str:
        """Read one explicitly attached project file outside the UI thread."""
        tools = ProjectTools(self.project_root)
        path = tools.sandbox.resolve(reference)
        if tools.sandbox.warn_sensitive(path):
            raise PermissionError("Sensitive environment files are not attached")
        return f"--- {reference} ---\n{tools.read_file(reference)}"

    async def _send_prompt(
        self,
        prompt: str,
        agent_prompt: str | None = None,
        *,
        allow_tools: bool = True,
    ) -> None:
        prompt = redact(prompt)
        agent_prompt = redact(agent_prompt) if agent_prompt is not None else None
        if not prompt.strip():
            return
        if not self.session.messages:
            self.session.title = prompt[:48].strip()
            self.query_one("#home").add_class("hidden")
            self.query_one("#session-view").remove_class("hidden")
            self.query_one("#session-prompt", PromptInput).focus()
        self.session.messages.append(Message("user", prompt))
        messages = self.query_one("#messages", VerticalScroll)
        await messages.mount(MessageView(self.session.messages[-1], self.language, classes="message"))
        assistant = Message("assistant", "")
        self.session.messages.append(assistant)
        assistant_view = MessageView(assistant, self.language, classes="message")
        await messages.mount(assistant_view)
        messages.scroll_end(animate=False)
        self.sessions.save(self.session)
        self._refresh_ui()
        self.run_task = asyncio.create_task(
            self._run_answer_worker(
                agent_prompt or prompt,
                assistant,
                assistant_view,
                allow_tools,
            )
        )
        self.run_task.add_done_callback(lambda _: self._animate_thinking())
        self._animate_thinking()

    async def _run_answer_worker(
        self,
        prompt: str,
        message: Message,
        view: MessageView,
        allow_tools: bool,
    ) -> None:
        """Run provider generation in a cancellable Textual worker."""
        worker = self.run_worker(
            self._stream_answer(prompt, message, view, allow_tools),
            name="assistant-response",
            group="assistant",
            exit_on_error=False,
        )
        try:
            await worker.wait()
        except asyncio.CancelledError:
            worker.cancel()
            raise
        except WorkerFailed as error:
            detail = redact_secrets(str(error.error), [self._provider_api_key()]).strip()
            message.content += f"\n\nRequest failed ({type(error.error).__name__}): `{detail}`"
            view.query_one(Markdown).update(message.content)
            self.sessions.save(self.session)
            self.notify(
                f"Request failed: {detail}",
                severity="error",
                markup=False,
            )

    def _record_prompt_history(self, prompt: str) -> None:
        try:
            self.prompt_history = self.history_store.append(self.prompt_history, prompt)
        except OSError as error:
            self.notify(f"Unable to save prompt history: {error}", severity="error")
            self.prompt_history = [item for item in self.prompt_history if item != prompt]
            self.prompt_history = (self.prompt_history + [prompt])[-PromptHistoryStore.LIMIT :]
        self.history_index = len(self.prompt_history)
        self.history_draft = None

    async def _stream_answer(
        self,
        prompt: str,
        message: Message,
        view: MessageView,
        allow_tools: bool = True,
    ) -> None:
        api_key = ""
        provider_name = self.config.active_provider
        current_message, current_view = message, view
        streamed_text = ""
        loop = asyncio.get_running_loop()
        last_render = last_save = loop.time()
        await self._wait_for_refresh()

        def append_text(text: str) -> None:
            nonlocal last_render, last_save, streamed_text
            streamed_text += text
            current_message.content = redact_secrets(streamed_text, [api_key])
            now = loop.time()
            if now - last_render >= self._stream_render_interval:
                current_view.query_one(Markdown).update(current_message.content)
                self.query_one("#messages", VerticalScroll).scroll_end(animate=False)
                last_render = now
            if now - last_save >= 0.5:
                self.sessions.save(self.session)
                last_save = now

        try:
            if self.demo:
                async for chunk in demo_respond(
                    prompt,
                    agent=self.session.agent,
                    tutor_context=self._tutor_context(),
                ):
                    append_text(chunk)
            else:
                providers = self._provider_candidates()
                if not providers:
                    raise RuntimeError(
                        "Configure at least one provider with an API key or a local endpoint."
                    )
                api_key = providers[0][2]
                provider_messages: list[dict[str, object]] = [
                    {
                        "role": "system",
                        "content": redact(agent_prompt(
                            self.project_root,
                            self.mode,
                            self.session.agent,
                            self._tutor_context(),
                        )),
                    }
                ]
                provider_messages.extend(
                    provider_message
                    for item in self.session.messages[:-2]
                    if (provider_message := self._provider_message(item)) is not None
                )
                provider_messages.append({"role": "user", "content": prompt})
                offered_tools = (
                    TOOL_SCHEMAS if self.mode == "build" else PLAN_TOOL_SCHEMAS
                )
                executor = ToolExecutor(self.project_root)
                for round_number in range(MAX_TOOL_ROUNDS):
                    calls: list[ToolCall] = []
                    providers = self._provider_candidates()
                    if not providers:
                        raise RuntimeError("No configured provider is available.")
                    active_provider = self.config.active_provider
                    active_model = self.session.model
                    for provider_index, (name, profile, key) in enumerate(providers):
                        try:
                            model = self._provider_model_for_profile(
                                name,
                                profile,
                                active_provider,
                                active_model,
                            )
                        except ValueError:
                            if provider_index + 1 == len(providers):
                                raise
                            next_name = providers[provider_index + 1][0]
                            self.notify(
                                f"Provider {name} has no usable model; trying {next_name}.",
                                severity="warning",
                                markup=False,
                            )
                            continue
                        api_key = key
                        provider_name = name
                        received_event = False
                        provider_tools_allowed = (
                            allow_tools
                            and AGENTS[self.session.agent].tool_access
                            and profile.supports_tools != "off"
                            and not (
                                profile.supports_tools == "auto"
                                and profile.detected_tools is False
                            )
                        )
                        try:
                            async for event in stream_events(
                                profile.base_url,
                                key,
                                model,
                                provider_messages,
                                profile.timeout,
                                tools=offered_tools if provider_tools_allowed else None,
                                retries=0,
                            ):
                                if not received_event:
                                    received_event = True
                                    if name != self.config.active_provider:
                                        self.notify(
                                            f"Switched to backup provider: {name}",
                                            severity="warning",
                                            markup=False,
                                        )
                                        self._activate_provider_fallback(name, model)
                                    provider_name = name
                                if event.kind == "text":
                                    append_text(event.text)
                                elif event.kind == "tool_call" and event.tool_call is not None:
                                    calls.append(event.tool_call)
                                elif event.kind == "done" and event.usage is not None:
                                    self.session.prompt_tokens += event.usage.get("prompt_tokens", 0)
                                    self.session.completion_tokens += event.usage.get(
                                        "completion_tokens",
                                        0,
                                    )
                                    self.session.usage_reported = True
                                    self.sessions.save(self.session)
                                    self._refresh_ui()
                            break
                        except (httpx.HTTPError, ProviderProtocolError, OSError) as error:
                            if received_event or provider_index + 1 == len(providers):
                                raise
                            next_name = providers[provider_index + 1][0]
                            self.notify(
                                f"Provider {name} failed ({type(error).__name__}); "
                                f"trying {next_name}.",
                                severity="warning",
                                markup=False,
                            )
                    if not calls:
                        break
                    current_message.kind = "tool_calls"
                    current_message.details = json.dumps(
                        [
                            {
                                "id": call.id,
                                "type": "function",
                                "function": {
                                    "name": call.name,
                                    "arguments": redact(call.arguments),
                                },
                            }
                            for call in calls
                        ],
                        ensure_ascii=False,
                    )
                    provider_messages.append(
                        {
                            "role": "assistant",
                            "content": current_message.content,
                            "tool_calls": json.loads(current_message.details),
                        }
                    )
                    was_cancelled = False
                    for call in calls:
                        if was_cancelled:
                            result = "Cancelled; no action was taken."
                            tool_message = Message(
                                "tool",
                                f"{call.name}: {result}",
                                kind="tool",
                                details=call.id,
                            )
                            self.session.messages.append(tool_message)
                            await self.query_one("#messages", VerticalScroll).mount(
                                MessageView(tool_message, self.language, classes="message")
                            )
                            provider_messages.append(
                                {
                                    "role": "tool",
                                    "tool_call_id": call.id,
                                    "content": result,
                                }
                            )
                            continue
                        try:
                            worker = self.run_worker(
                                lambda: executor.prepare(
                                    call.name,
                                    call.arguments,
                                    self.mode,
                                ),
                                name=f"project-tool-{call.name}",
                                group="project-tools",
                                thread=True,
                                exit_on_error=False,
                            )
                            prepared = await worker.wait()
                            result = (
                                await self._approve_tool(executor, prepared)
                                if not isinstance(prepared, str)
                                else prepared
                            )
                        except (
                            OSError,
                            UnicodeError,
                            ValueError,
                            httpx.HTTPError,
                            TimeoutError,
                        ) as error:
                            result = f"Tool failed: {redact_secrets(str(error), [api_key])}"
                            self.notify(result, severity="error", markup=False)
                        except WorkerFailed as error:
                            result = (
                                "Tool failed: "
                                + redact_secrets(str(error.error), [api_key])
                            )
                            self.notify(result, severity="error", markup=False)
                        except asyncio.CancelledError:
                            result = "Cancelled; no action was taken."
                            was_cancelled = True
                        result = redact(result)
                        tool_message = Message(
                            "tool",
                            f"{call.name}: {result}",
                            kind="tool",
                            details=call.id,
                        )
                        self.session.messages.append(tool_message)
                        tool_view = MessageView(tool_message, self.language, classes="message")
                        await self.query_one("#messages", VerticalScroll).mount(tool_view)
                        provider_messages.append(
                            {
                                "role": "tool",
                                "tool_call_id": call.id,
                                "content": result,
                            }
                        )
                    if was_cancelled:
                        raise asyncio.CancelledError
                    if round_number + 1 == MAX_TOOL_ROUNDS:
                        current_message.content += (
                            "\n\nTool-call limit reached; submit a follow-up to continue."
                        )
                        current_view.query_one(Markdown).update(current_message.content)
                        break
                    current_message = Message("assistant", "")
                    streamed_text = ""
                    self.session.messages.append(current_message)
                    current_view = MessageView(
                        current_message, self.language, classes="message"
                    )
                    await self.query_one("#messages", VerticalScroll).mount(current_view)
                    await self._wait_for_refresh()
                    self.query_one("#messages", VerticalScroll).scroll_end(animate=False)
            current_view.query_one(Markdown).update(current_message.content)
            await self._wait_for_refresh()
            self.query_one("#messages", VerticalScroll).scroll_end(animate=False)
            self.sessions.save(self.session)
        except asyncio.CancelledError:
            current_message.content += "\n\n_Generation cancelled._"
            current_view.query_one(Markdown).update(current_message.content)
            self.sessions.save(self.session)
            raise
        except httpx.HTTPStatusError as error:
            status_code = error.response.status_code
            if status_code in {401, 403}:
                detail = provider_auth_error_message(
                    status_code,
                    self._provider_key_source(profile_name=provider_name),
                    api_key,
                )
            else:
                detail = redact_secrets(str(error), [api_key]).strip() or type(error).__name__
            current_message.content += f"\n\nRequest failed ({type(error).__name__}): `{detail}`"
            current_view.query_one(Markdown).update(redact_secrets(current_message.content, [api_key]))
            self.sessions.save(self.session)
        except (httpx.HTTPError, ProviderProtocolError, OSError, ValueError, RuntimeError) as error:
            detail = redact_secrets(str(error), [api_key]).strip()
            if isinstance(error, httpx.TimeoutException):
                detail = (
                    "The provider timed out. Check your internet connection and "
                    "provider availability, then try again."
                )
            elif not detail:
                detail = type(error).__name__
            current_message.content += (
                f"\n\nRequest failed ({type(error).__name__}): `{detail}`"
            )
            current_view.query_one(Markdown).update(current_message.content)
            self.sessions.save(self.session)
        finally:
            self._animate_thinking()

    def _provider_message(self, message: Message) -> dict[str, object] | None:
        if message.kind == "tool_calls":
            calls = json.loads(message.details)
            if not isinstance(calls, list):
                raise ValueError("Saved tool-call metadata is invalid")
            return {"role": "assistant", "content": message.content, "tool_calls": calls}
        if message.role == "tool":
            if message.details:
                return {
                    "role": "tool",
                    "tool_call_id": message.details,
                    "content": message.content,
                }
            return None
        if message.role in {"user", "assistant"}:
            return {"role": message.role, "content": message.content}
        return None

    async def _approve_tool(self, executor: ToolExecutor, proposal: Proposal) -> str:
        if self.session.agent != "build":
            return "Rejected because Build mode is no longer active."
        if self.mode != "build" and (
            self.mode != "plan" or proposal.action not in {"question", "todo"}
        ):
            return "Rejected because Build mode is no longer active."
        if proposal.action == "todo":
            todos = json.loads(proposal.after)
            if not isinstance(todos, list) or not todos:
                raise ValueError("Todo tool payload is invalid")
            lines = [
                f"[{'x' if task['status'] == 'completed' else '>' if task['status'] == 'in_progress' else ' '}] "
                f"{task['content']}"
                for task in todos
            ]
            self.notify(
                "\n".join(lines),
                title=t("tool.todo.title", self.language),
                timeout=12,
                markup=False,
            )
            return json.dumps({"todos": todos, "updated": True}, ensure_ascii=False)
        if proposal.action == "question":
            raw_options = json.loads(proposal.warning)
            if not isinstance(raw_options, list) or any(
                not isinstance(option, str) for option in raw_options
            ):
                raise ValueError("Question tool options are invalid")
            prompt = proposal.after
            if raw_options:
                prompt += "\n\nOptions: " + " · ".join(raw_options)
            answer = await self._ask_permission(InputModal(prompt))
            return answer if answer is not None else "User skipped the question."
        if proposal.action == "shell":
            decision = await self._ask_permission(
                PermissionDialog(
                    f"$ {proposal.after}",
                    self.language,
                    allow_session_edit=False,
                )
            )
            if decision != "allow":
                return "Rejected by user."
            if self.session.agent != "build" or self.mode != "build":
                return "Rejected because Build mode is no longer active."
            output = await executor.run_shell(proposal)
            return f"Approved shell command completed:\n{output}"
        if proposal.path is None:
            raise ValueError("File proposal has no target path")
        relative = proposal.path.relative_to(self.project_root).as_posix()
        diff = unified_diff(relative, proposal.before or "", proposal.after)
        if proposal.before is None:
            diff = f"New file: {relative}\n{diff}"
        if proposal.warning:
            diff = f"Warning: {proposal.warning}\n\n{diff}"
        if len(diff) > 20_000:
            diff = diff[:20_000] + "\n[Diff preview truncated]"
        approved = self.session.id in self.approved_session_edits
        if not approved:
            decision = await self._ask_permission(PermissionDialog(diff, self.language))
            if decision not in {"allow", "allow-session"}:
                return "Rejected by user; no file changes were made."
            if decision == "allow-session":
                self.approved_session_edits.add(self.session.id)
        if self.session.agent != "build" or self.mode != "build":
            return "Rejected because Build mode is no longer active."
        executor.commit(proposal)
        self.edit_history.record(AcceptedEdit(proposal.path, proposal.before, proposal.after))
        changed = "\n".join(Path(path).name for path in self.edit_history.paths) or "No accepted changes"
        self.query_one("#changed-files", Static).update(changed)
        return f"Approved and applied changes to {relative}."

    async def _ask_permission(self, screen: ModalScreen[str | None]) -> str | None:
        """Await a modal result without requiring a Textual worker context."""
        future: asyncio.Future[str | None] = asyncio.get_running_loop().create_future()

        def finish(result: str | None) -> None:
            if not future.done():
                future.set_result(result)

        self.push_screen(screen, finish)
        try:
            return await future
        except asyncio.CancelledError:
            if self.screen is screen:
                self.pop_screen()
            raise

    def _run_slash(self, name: str, argument: str) -> None:
        handlers = {
            "new": lambda: self.action_new_session(),
            "sessions": self._switch_session,
            "models": lambda: self._choose_model(),
            "provider": lambda: self._configure_provider() if argument.strip().lower() == "setup" else self._switch_provider(argument),
            "settings": self._configure_settings,
            "marketplace": self._open_provider_marketplace,
            "agent": lambda: self._switch_agent(argument),
            "probe": lambda: asyncio.create_task(self._probe_provider()),
            "courses": self._choose_course,
            "course": lambda: self._course_command(argument),
            "cd": lambda: self._cd_command(argument),
            "think": self._toggle_thinking,
            "lessons": self._choose_lesson,
            "lesson": lambda: self._lesson_command(argument),
            "progress": self._show_progress,
            "assess": lambda: self._assess_command(argument),
            "stage": lambda: self._advance_stage(argument or "next"),
            "quiz": lambda: self._quiz_command(argument),
            "review": self._review_queue,
            "plan": self._study_plan,
            "study": lambda: self._study_command(argument),
            "budget": lambda: self._budget_command(argument),
            "export": lambda: self._export_learning(argument),
            "analyze": lambda: asyncio.create_task(self._run_project_action("analyze")),
            "review-ui": lambda: asyncio.create_task(self._run_project_action("review-ui")),
            "theme": lambda: self._switch_theme(argument) if argument else self._open_theme_palette(),
            "lang": lambda: self._switch_language(argument),
            "mode": lambda: self._set_mode(argument),
            "undo": lambda: self._undo_last(),
            "share": lambda: asyncio.create_task(self._share()),
            "init": lambda: asyncio.create_task(self._init_memory()),
            "help": lambda: self.notify(SLASH_HELP, title=t("help.title", self.language), timeout=12),
            "exit": lambda: self.action_quit_twice(),
        }
        handler = handlers.get(name)
        if handler:
            handler()
        else:
            self.notify(t("error.command", self.language, name=f"/{name}"), severity="error")

    def _execute_command(self, command_id: str) -> None:
        command = next((item for item in COMMANDS if item.id == command_id), None)
        if command is None:
            return
        actions = {
            "new": self.action_new_session,
            "sidebar": self.action_toggle_sidebar,
            "tree": self.action_toggle_tree,
            "edit-file": self._enable_file_edit,
            "mode": self.action_toggle_mode,
            "theme": self._open_theme_palette,
            "language": lambda: self._switch_language(""),
            "sessions": self._switch_session,
            "model": self._choose_model,
            "provider": self._configure_provider,
            "configure-provider": self._configure_settings,
            "marketplace": self._open_provider_marketplace,
            "agent": lambda: self._switch_agent(""),
            "probe": lambda: asyncio.create_task(self._probe_provider()),
            "courses": self._choose_course,
            "course": lambda: self._course_command(""),
            "cd": lambda: self._cd_command(""),
            "think": self._toggle_thinking,
            "lessons": self._choose_lesson,
            "lesson": lambda: self._lesson_command(""),
            "progress": self._show_progress,
            "quiz": lambda: self._quiz_command(""),
            "assess": self._prompt_assessment,
            "stage": lambda: self._advance_stage("next"),
            "review": self._review_queue,
            "plan": self._study_plan,
            "study": lambda: self._study_command(""),
            "budget": lambda: self._budget_command(""),
            "export-learning": lambda: self._export_learning(""),
            "analyze": lambda: asyncio.create_task(self._run_project_action("analyze")),
            "review-ui": lambda: asyncio.create_task(self._run_project_action("review-ui")),
            "rename": self._rename_session,
            "delete": self._delete_session,
            "undo": self._undo_last,
            "share": lambda: asyncio.create_task(self._share()),
            "init": lambda: asyncio.create_task(self._init_memory()),
            "help": lambda: self.notify(SLASH_HELP, title=t("help.title", self.language), timeout=12),
            "quit": self.action_quit_twice,
        }
        action = actions.get(command.id)
        if action:
            action()

    def _cd_command(self, argument: str = "") -> None:
        path = argument.strip()
        if not path:
            self.push_screen(
                InputModal(t("workspace.cd.prompt", self.language)),
                self._cd_submitted,
            )
            return
        self._cd_submitted(path)

    def _cd_submitted(self, path: str | None) -> None:
        if path and path.strip():
            asyncio.create_task(self._change_directory(path.strip()))

    async def _change_directory(self, path_value: str) -> None:
        if self.run_task is not None and not self.run_task.done():
            self.notify(t("workspace.cd.busy", self.language), severity="warning")
            return
        raw_path = path_value.strip()
        if len(raw_path) >= 2 and raw_path[0] == raw_path[-1] and raw_path[0] in {"'", '"'}:
            raw_path = raw_path[1:-1]
        candidate = Path(raw_path).expanduser()
        if not candidate.is_absolute():
            candidate = self.project_root / candidate
        try:
            target = candidate.resolve(strict=True)
            if not target.is_dir() or not os.access(target, os.R_OK | os.X_OK):
                raise OSError("directory is not readable")
        except (OSError, RuntimeError, ValueError):
            self.notify(
                t("workspace.cd.invalid", self.language, path=path_value),
                severity="error",
            )
            return
        if target == self.project_root:
            self.notify(t("workspace.cd.changed", self.language, path=target))
            return

        workspace = self.query_one("#workspace", Horizontal)
        old_tree = self.query_one("#file-tree", ProjectTree)
        main = self.query_one("#main", Vertical)
        await old_tree.remove()
        new_tree = ProjectTree(target)
        new_tree.display = True
        await workspace.mount(new_tree, before=main)

        self.project_root = target
        self.tree_visible = True
        self.edit_history = EditHistory()
        self.approved_session_edits.clear()
        self.session = Session(
            model=self.session.model,
            mode=self.mode,
            agent=self.session.agent,
            project_root=str(target),
            course_id=self.session.course_id if self.session.agent == "tutor" else None,
            lesson_id=self.session.lesson_id if self.session.agent == "tutor" else None,
        )
        self.agent_session_ids[(str(target), self.session.agent)] = self.session.id
        if self.session.agent == "tutor" and self.session.course_id and self.session.lesson_id:
            self.learning.start_tutor_session(
                self.session.id,
                self.session.course_id,
                self.session.lesson_id,
            )
        self.sessions.save(self.session)
        self.history_store = PromptHistoryStore(project_history_path(target))
        try:
            self.prompt_history = self._load_history()
            self.history_load_error = ""
        except (OSError, ValueError) as error:
            self.prompt_history = []
            self.history_load_error = str(error)
        self.history_index = len(self.prompt_history)
        self.history_draft = None
        self.query_one("#home").remove_class("hidden")
        self.query_one("#session-view").add_class("hidden")
        await self.query_one("#messages", VerticalScroll).remove_children()
        self._refresh_ui()
        self.query_one("#prompt", PromptInput).focus()
        self.notify(
            t("workspace.cd.changed", self.language, path=target)
        )

    def _switch_theme(self, name: str) -> None:
        themes = sorted(self.themes)
        if name in self.themes:
            selected = name
        else:
            selected = themes[(themes.index(self.active_theme) + 1) % len(themes)]
        self.active_theme = selected
        self.config.ui.theme = selected
        self.theme = selected
        self._refresh_ui()
        self._save_config()

    def _open_theme_palette(self) -> None:
        self.push_screen(
            ThemePalette(
                sorted(self.themes),
                self.language,
                lambda name: setattr(self, "theme", name),
            ),
            self._theme_selected,
        )

    def _theme_selected(self, name: str | None) -> None:
        if name not in self.themes:
            self.theme = self.active_theme
            return
        self.active_theme = name
        self.config.ui.theme = name
        self.theme = name
        self._refresh_ui()
        self._save_config()

    def _switch_provider(self, name: str) -> None:
        profiles = self.config.providers
        if not profiles:
            self.notify("No provider profiles are configured", severity="error")
            return
        if name and name not in profiles:
            self.notify(f"Unknown provider profile: {name}", severity="error")
            return
        if name:
            selected = name
        else:
            names = sorted(profiles)
            index = names.index(self.config.active_provider)
            selected = names[(index + 1) % len(names)]
        self.config.select_provider(selected)
        self.session.model = self._model_for_profile(
            selected,
            self.config.provider,
            selected,
            self.config.provider.default_model or self.session.model,
        )
        self.demo = not bool(self._provider_candidates())
        self.sessions.save(self.session)
        self._refresh_ui()
        self._save_config()

    def _provider_api_key(
        self,
        profile: ProviderProfile | None = None,
        profile_name: str | None = None,
    ) -> str:
        selected_name = profile_name or self.config.active_provider
        selected = profile or self.config.providers[selected_name]
        key, _ = CredentialStore.resolve_source(
            self.credentials,
            selected_name,
            selected.api_key_env,
        )
        return key

    def _provider_key_source(
        self,
        profile: ProviderProfile | None = None,
        profile_name: str | None = None,
    ) -> str:
        selected_name = profile_name or self.config.active_provider
        selected = profile or self.config.providers[selected_name]
        _, source = CredentialStore.resolve_source(
            self.credentials,
            selected_name,
            selected.api_key_env,
        )
        return source

    def _provider_configured(
        self,
        profile: ProviderProfile | None = None,
        profile_name: str | None = None,
    ) -> bool:
        selected_name = profile_name or self.config.active_provider
        selected = profile or self.config.providers[selected_name]
        return (
            bool(self._provider_api_key(selected, selected_name))
            or selected.preset in {"ollama", "lmstudio", "llamacpp"}
            or is_local_provider_url(selected.base_url)
        )

    def _provider_candidates(self) -> list[tuple[str, ProviderProfile, str]]:
        names = [self.config.active_provider]
        names.extend(
            name for name in self.config.providers if name != self.config.active_provider
        )
        candidates = []
        for name in names:
            profile = self.config.providers[name]
            if name == self.config.active_provider:
                configured = self._provider_configured()
                api_key = self._provider_api_key()
            else:
                configured = self._provider_configured(profile, name)
                api_key = self._provider_api_key(profile, name)
            if configured:
                candidates.append((name, profile, api_key))
        return candidates

    @staticmethod
    def _model_for_profile(
        name: str,
        profile: ProviderProfile,
        active_provider: str,
        active_model: str,
    ) -> str:
        if name == active_provider:
            return active_model
        if profile.default_model:
            return profile.default_model
        if active_model in profile.models:
            return active_model
        if profile.models:
            return profile.models[0]
        return active_model

    @staticmethod
    def _provider_model_for_profile(
        name: str,
        profile: ProviderProfile,
        active_provider: str,
        active_model: str,
    ) -> str:
        return FangerApp._model_for_profile(
            name,
            profile,
            active_provider,
            active_model,
        )

    def _activate_provider_fallback(self, name: str, model: str) -> None:
        self.config.select_provider(name)
        self.session.model = model
        self.demo = False
        self.sessions.save(self.session)
        self._save_config()
        self._refresh_ui()

    def _configure_provider(self) -> None:
        profile = self.config.provider
        saved_key_last4 = self.credentials.last_four(self.config.active_provider)
        self.push_screen(
            ProviderSetupScreen(
                self.language,
                name=self.config.active_provider,
                base_url=profile.base_url,
                api_key_env=profile.api_key_env,
                preset=profile.preset,
                saved_key_last4=saved_key_last4,
                active_source=self._provider_key_source(profile),
                models=profile.models or self.config.models,
                selected_model=profile.default_model or self.session.model,
            ),
            self._provider_setup_submitted,
        )

    def _open_provider_marketplace(self) -> None:
        self.push_screen(
            ProviderMarketplaceScreen(self.language),
            self._provider_marketplace_selected,
        )

    def _provider_marketplace_selected(self, provider_id: str | None) -> None:
        if not provider_id:
            return
        if provider_id == "add-custom":
            profile_name = "Custom"
            suffix = 2
            while profile_name in self.config.providers:
                profile_name = f"Custom-{suffix}"
                suffix += 1
            self.push_screen(
                ProviderSetupScreen(
                    self.language,
                    name=profile_name,
                    base_url="https://",
                    api_key_env="",
                    preset="custom",
                    models=[],
                    selected_model="",
                ),
                self._provider_setup_submitted,
            )
            return
        listing = find_provider(provider_id)
        if listing is None:
            self.notify("Provider is unavailable in the marketplace", severity="error")
            return
        preset = {
            "openai": "openai",
            "freemodel": "freemodel",
            "gemini": "custom",
            "groq": "custom",
            "nvidia": "custom",
            "cerebras": "custom",
            "mistral": "custom",
            "deepseek": "custom",
            "together": "custom",
            "fireworks": "custom",
            "deepinfra": "custom",
            "huggingface": "custom",
            "sambanova": "custom",
            "siliconflow": "custom",
            "moonshot": "custom",
            "ollama": "ollama",
            "lmstudio": "lmstudio",
            "llamacpp": "llamacpp",
        }.get(provider_id, "custom")
        profile_name = listing.name
        suffix = 2
        while profile_name in self.config.providers:
            profile_name = f"{listing.name}-{suffix}"
            suffix += 1
        saved_key_last4 = self.credentials.last_four(profile_name)
        self.push_screen(
            ProviderSetupScreen(
                self.language,
                name=profile_name,
                base_url=listing.base_url,
                api_key_env="",
                preset=preset,
                saved_key_last4=saved_key_last4,
                active_source=self.credentials.resolve_source(
                    self.credentials,
                    profile_name,
                    "",
                )[1],
                models=[],
                selected_model="",
            ),
            self._provider_setup_submitted,
        )

    def _provider_setup_submitted(
        self,
        result: tuple[str, str, str, str, str, str] | None,
    ) -> None:
        if result is None:
            return
        action, name, raw_url, entered_key, preset, model = result
        if action == "forget":
            self.push_screen(
                ConfirmModal("Forget the saved API key for this provider?"),
                lambda confirmed: self._forget_provider_key(name, confirmed),
            )
            return
        try:
            validate_profile_name(name)
            base_url = validate_provider_url(raw_url)
        except ValueError as error:
            self.notify(f"Invalid provider settings: {error}", severity="error", markup=False)
            return
        if urlsplit(base_url).scheme == "http" and not is_local_provider_url(base_url):
            self.notify(
                "Warning: this remote provider uses unencrypted HTTP; its key may be exposed.",
                severity="warning",
            )
        existing_profile = self.config.providers.get(name)
        api_key_env = existing_profile.api_key_env if existing_profile else (
            ""
            if entered_key
            else "OPENAI_API_KEY" if preset == "openai" else
            "FREEMODEL_API_KEY" if preset == "freemodel" else
            "TOKENHARBOR_API_KEY" if preset == "tokenharbor" else ""
        )
        profile = ProviderProfile(
            base_url=base_url,
            api_key_env=api_key_env,
            default_model=model,
            timeout=120 if preset == "freemodel" else 60,
            supports_tools="auto",
            preset=preset,
        )
        if entered_key:
            try:
                self.credentials.set(name, entered_key)
            except (OSError, ValueError) as error:
                self.notify(f"Unable to save the API key: {type(error).__name__}", severity="error", markup=False)
                return
        key, source = CredentialStore.resolve_source(self.credentials, name, api_key_env)
        if not key and preset not in {"ollama", "lmstudio", "llamacpp"} and not is_local_provider_url(base_url):
            self.notify(
                "A remote provider needs an API key. Set the environment variable or enter and save a key.",
                severity="warning",
                markup=False,
            )
            return
        self.config.providers[name] = profile
        self.config.select_provider(name)
        if model:
            profile.default_model = model
            if model not in profile.models:
                profile.models.append(model)
        if not self._save_config():
            return
        self.session.model = model or profile.default_model or self.session.model
        self.demo = not bool(self._provider_candidates())
        self.sessions.save(self.session)
        self._refresh_ui()
        self.notify(
            f"Provider saved · key source: {source}",
            severity="information",
            markup=False,
        )
        if action in {"save", "test"}:
            asyncio.create_task(self._load_provider_models(name, profile, key))

    def _forget_provider_key(self, name: str, confirmed: bool | None) -> None:
        """Forget only the saved key and leave provider configuration intact."""
        if not confirmed:
            self.notify("Forget saved key cancelled")
            return
        try:
            self.credentials.delete(name)
        except (OSError, ValueError) as error:
            self.notify(f"Unable to forget the API key: {type(error).__name__}", severity="error", markup=False)
            return
        self.demo = not bool(self._provider_candidates())
        self.sessions.save(self.session)
        self._refresh_ui()
        self.notify("Saved API key forgotten · active source updated", markup=False)

    async def _load_provider_models(
        self,
        name: str,
        profile: ProviderProfile,
        api_key: str,
    ) -> None:
        async def discover_models() -> ProviderProbe:
            return await probe_provider(profile.base_url, api_key, profile.timeout)

        try:
            worker = self.run_worker(
                discover_models,
                name="provider-model-discovery",
                group="provider",
                exit_on_error=False,
            )
            result = await worker.wait()
        except httpx.HTTPStatusError as error:
            status_code = error.response.status_code
            detail = provider_auth_error_message(status_code, self._provider_key_source(profile), api_key)
            self.notify(detail, severity="error", markup=False)
            return
        except (httpx.HTTPError, ProviderProtocolError) as error:
            self.notify(
                f"Unable to list provider models: {redact_secrets(str(error), [api_key])}",
                severity="error",
                markup=False,
            )
            self.push_screen(
                InputModal(t("provider.models.manual", self.language)),
                lambda model: self._provider_model_selected(
                    name,
                    profile,
                    model.strip() if model else None,
                ),
            )
            return
        except WorkerFailed as error:
            self.notify(
                f"Unable to list provider models: "
                f"{redact_secrets(str(error.error), [api_key])}",
                severity="error",
                markup=False,
            )
            return
        if not result.models:
            self.notify("The provider returned no models.", severity="error")
            return
        profile.models = list(result.models)
        profile.detected_tools = result.supports_tools
        self.push_screen(
            SelectionPalette(
                t("provider.models.title", self.language),
                [(model, model) for model in result.models],
                t("palette.placeholder", self.language),
            ),
            lambda model: self._provider_model_selected(name, profile, model),
        )

    def _provider_model_selected(
        self,
        name: str,
        profile: ProviderProfile,
        model: str | None,
    ) -> None:
        if model is None:
            return
        profile.default_model = model
        if model not in profile.models:
            profile.models.append(model)
        try:
            self.config.providers[name] = profile
            self.config.select_provider(name)
        except (ValueError, KeyError) as error:
            self.notify(f"Unable to save provider settings: {redact(str(error))}", severity="error")
            return
        self.session.model = model
        self.demo = False
        self.sessions.save(self.session)
        if not self._save_config():
            return
        self._refresh_ui()
        self.notify(t("provider.connected", self.language, name=name, model=model))

    def _switch_agent(self, name: str) -> None:
        if name not in AGENTS:
            if name:
                available = ", ".join(sorted(AGENTS))
                self.notify(f"Unknown agent {name!r}; choose {available}", severity="error")
                return
            names = list(AGENTS)
            name = names[(names.index(self.session.agent) + 1) % len(names)]
        if name == self.session.agent:
            self.agent_session_ids[(str(self.project_root), name)] = self.session.id
            self.config.ui.default_agent = name
            self._save_config()
            self._refresh_ui()
            return
        if self.run_task is not None and not self.run_task.done():
            self.notify("Wait for the current response to finish before switching agents", severity="warning")
            return
        self.agent_session_ids[(str(self.project_root), self.session.agent)] = self.session.id
        available = self.sessions.all(str(self.project_root))
        target_session_id = self.agent_session_ids.get((str(self.project_root), name))
        existing = next(
            (
                session
                for session in available
                if session.agent == name
                and session.id == target_session_id
            ),
            None,
        )
        if existing is None:
            existing = next(
                (
                    session
                    for session in available
                    if session.agent == name and session.id != self.session.id
                ),
                None,
            )
        if existing is not None:
            self.session = existing
        else:
            self.session = Session(
                model=self.config.provider.default_model,
                mode=self.mode,
                agent=name,
                project_root=str(self.project_root),
                course_id=self.session.course_id if name == "tutor" else None,
                lesson_id=self.session.lesson_id if name == "tutor" else None,
            )
        self.agent_session_ids[(str(self.project_root), name)] = self.session.id
        self.mode = self.session.mode
        self.config.ui.default_agent = self.session.agent
        self._save_config()
        if self.session.agent == "tutor" and self.session.course_id and self.session.lesson_id:
            self.learning.start_tutor_session(
                self.session.id,
                self.session.course_id,
                self.session.lesson_id,
            )
        self.sessions.save(self.session)
        self._apply_responsive_layout()
        asyncio.create_task(self._restore_session_view(self.session.id))
        self._refresh_ui()

    def _course_command(self, argument: str) -> None:
        command, _, payload = argument.partition(" ")
        if command.strip().lower() == "build":
            topic = payload.strip()
            if topic:
                asyncio.create_task(self._generate_course_from_topic(topic))
            else:
                self.notify("/course build <topic>", severity="warning")
            return
        if command.strip().lower() == "workspace":
            if self.session.course_id:
                self._open_learning_workspace(self.session.course_id)
            else:
                self._choose_course()
            return
        if command.strip().lower() == "new":
            if payload.strip():
                self._create_course(payload.strip())
            else:
                self.push_screen(InputModal(t("tutor.course.title", self.language)), self._course_created)
            return
        if command.strip().lower() == "outline":
            title, divider, lesson_titles = payload.partition("::")
            if not divider:
                self.notify(
                    "/course outline <title> :: <lesson 1> | <lesson 2>",
                    severity="warning",
                )
                return
            try:
                course, lessons = self.learning.create_course_outline(
                    title.strip(),
                    [item.strip() for item in lesson_titles.split("|")],
                    language=self.language,
                )
            except (ValueError, sqlite3.Error) as error:
                self.notify(f"Unable to create course outline: {error}", severity="error")
                return
            self._course_selected(course.id)
            self._select_lesson(lessons[0].id)
            self.notify(
                t(
                    "tutor.course.outline_created",
                    self.language,
                    title=course.title,
                    lessons=len(lessons),
                )
            )
            return
        self._choose_course()

    async def _generate_course_from_topic(self, topic: str) -> None:
        if self.session.agent != "tutor":
            self.notify("Switch to the Tutor agent to create a learning course.", severity="warning")
            return
        providers = self._provider_candidates()
        if not providers:
            self.notify("Configure and connect an AI provider before generating a course.", severity="warning")
            return
        self.notify(f"Designing a short course about {topic}…", markup=False)
        draft = None
        selected_provider = self.config.active_provider
        selected_model = self.session.model
        selected_key = ""
        last_failure: Exception | None = None
        for index, (name, profile, api_key) in enumerate(providers):
            try:
                model = self._provider_model_for_profile(
                    name,
                    profile,
                    self.config.active_provider,
                    self.session.model,
                )
            except ValueError as error:
                last_failure = error
                continue
            failure: BaseException | None = None
            try:
                worker = self.run_worker(
                    generate_course(
                        profile.base_url,
                        api_key,
                        model,
                        topic,
                        self.language,
                        "beginner",
                        profile.timeout,
                    ),
                    name="generate-learning-course",
                    group="learning",
                    exit_on_error=False,
                )
                draft = await worker.wait()
            except WorkerFailed as error:
                failure = error.error
            except (httpx.HTTPError, KeyError, RuntimeError, ValueError) as error:
                failure = error

            if failure is not None:
                if index + 1 < len(providers) and isinstance(
                    failure,
                    (httpx.HTTPError, KeyError, RuntimeError, ValueError),
                ):
                    next_name = providers[index + 1][0]
                    self.notify(
                        f"Provider {name} failed ({type(failure).__name__}); "
                        f"trying {next_name}.",
                        severity="warning",
                        markup=False,
                    )
                    last_failure = failure
                    continue
                detail = redact_secrets(str(failure), [api_key])
                self.notify(f"Could not generate course: {detail}", severity="error", markup=False)
                return

            selected_provider = name
            selected_model = model
            selected_key = api_key
            break

        if draft is None:
            if last_failure is not None:
                detail = str(last_failure)
                for _, _, api_key in providers:
                    detail = redact_secrets(detail, [api_key])
                self.notify(
                    f"Could not generate course: {detail}",
                    severity="error",
                    markup=False,
                )
            return
        try:
            if selected_provider != self.config.active_provider:
                self.notify(
                    f"Switched to backup provider: {selected_provider}",
                    severity="warning",
                    markup=False,
                )
                self._activate_provider_fallback(selected_provider, selected_model)
            course = self.learning.create_course_curriculum(draft)
            lessons = self.learning.lessons(course.id)
            if not lessons:
                raise RuntimeError("Generated course was saved without any lessons")
        except (KeyError, RuntimeError, ValueError, sqlite3.Error) as error:
            detail = redact_secrets(str(error), [selected_key])
            self.notify(f"Could not generate course: {detail}", severity="error", markup=False)
            return
        self._select_lesson(lessons[0].id)
        self._open_learning_workspace(course.id, selected_lesson_id=lessons[0].id)
        self.notify(f"Created {course.title} with {len(lessons)} lessons.", markup=False)

    def _open_learning_workspace(
        self,
        course_id: str,
        *,
        selected_lesson_id: str | None = None,
    ) -> None:
        try:
            course = self.learning.get_course(course_id)
            lessons = self.learning.lessons(course_id)
        except (KeyError, sqlite3.Error) as error:
            self.notify(f"Unable to open course: {error}", severity="error")
            return
        if not lessons:
            self.notify("This course has no lessons yet.", severity="warning")
            return
        selected = selected_lesson_id or (
            self.session.lesson_id
            if self.session.course_id == course_id
            else None
        )
        self.push_screen(
            LearningWorkspace(
                course,
                lessons,
                selected,
                on_lesson_selected=self._select_lesson,
                on_quiz=self._quiz_for_lesson,
            )
        )

    def _quiz_for_lesson(self, lesson_id: str) -> None:
        self._select_lesson(lesson_id)
        self._quiz_command("")

    def _create_course(self, title: str) -> None:
        try:
            course = self.learning.create_course(
                title,
                language=self.language,
                difficulty="beginner",
            )
        except (ValueError, sqlite3.Error) as error:
            self.notify(f"Unable to create course: {error}", severity="error")
            return
        if self.session.messages or self.session.agent != "tutor":
            self.session = Session(
                model=self.session.model,
                mode=self.mode,
                agent="tutor",
                project_root=str(self.project_root),
                course_id=course.id,
            )
        self.session.course_id = course.id
        self.session.lesson_id = None
        self.session.agent = "tutor"
        self.agent_session_ids[(str(self.project_root), "tutor")] = self.session.id
        self.sessions.save(self.session)
        asyncio.create_task(self._restore_session_view(self.session.id))
        self._refresh_ui()
        self.notify(t("tutor.course.created", self.language, title=course.title))

    def _course_created(self, title: str | None) -> None:
        if title:
            self._create_course(title)

    def _choose_course(self) -> None:
        courses = self.learning.courses()
        if not courses:
            self.notify(t("tutor.course.empty", self.language), severity="warning")
            return
        choices = [
            (
                course.id,
                t(
                    "library.course.label",
                    self.language,
                    title=course.title,
                    difficulty=course.difficulty,
                    lessons=len(self.learning.lessons(course.id)),
                ),
            )
            for course in courses
        ]
        self.push_screen(
            SelectionPalette(
                t("tutor.courses", self.language),
                choices,
                t("palette.placeholder", self.language),
            ),
            self._course_selected,
        )

    def _course_selected(self, course_id: str | None) -> None:
        if not course_id:
            return
        try:
            self.learning.get_course(course_id)
        except KeyError as error:
            self.notify(str(error), severity="error")
            return
        if self.session.course_id != course_id:
            self.session = Session(
                model=self.session.model,
                mode=self.mode,
                agent="tutor",
                project_root=str(self.project_root),
                course_id=course_id,
            )
        self.session.course_id = course_id
        self.session.lesson_id = None
        self.session.agent = "tutor"
        self.agent_session_ids[(str(self.project_root), "tutor")] = self.session.id
        self.sessions.save(self.session)
        self._refresh_ui()
        self.notify(t("tutor.lesson.select_hint", self.language))

    def _lesson_command(self, argument: str) -> None:
        command, _, payload = argument.partition(" ")
        if command.strip().lower() == "new":
            if payload.strip():
                self._create_lesson(payload.strip())
            else:
                self.push_screen(InputModal(t("tutor.lesson.title", self.language)), self._lesson_created)
            return
        if command.strip().lower() == "material":
            objectives_text, divider, content = payload.partition("::")
            if not divider:
                self.notify(
                    "/lesson material <objective 1> | <objective 2> :: <lesson content>",
                    severity="warning",
                )
                return
            self._save_lesson_material(
                [item.strip() for item in objectives_text.split("|")],
                content.strip(),
            )
            return
        self._choose_lesson()

    def _create_lesson(self, title: str) -> None:
        if not self.session.course_id:
            self.notify(t("tutor.course.required", self.language), severity="warning")
            return
        try:
            lesson = self.learning.create_lesson(self.session.course_id, title)
            self._select_lesson(lesson.id)
        except (ValueError, KeyError, sqlite3.Error) as error:
            self.notify(f"Unable to create lesson: {error}", severity="error")

    def _lesson_created(self, title: str | None) -> None:
        if title:
            self._create_lesson(title)

    def _save_lesson_material(
        self,
        objectives: list[str],
        content: str,
    ) -> None:
        if self.session.agent != "tutor":
            self.notify("Lesson material can be edited only in the Tutor agent", severity="warning")
            return
        if not self.session.lesson_id:
            self.notify(t("tutor.lesson.required", self.language), severity="warning")
            return
        try:
            lesson = self.learning.save_lesson_material(
                self.session.lesson_id,
                objectives=objectives,
                content=content,
            )
        except (ValueError, KeyError, sqlite3.Error) as error:
            self.notify(f"Unable to save lesson material: {error}", severity="error")
            return
        self.notify(
            t(
                "tutor.lesson.material_saved",
                self.language,
                title=lesson.title,
                objectives=len(lesson.objectives),
                minutes=lesson.estimated_minutes,
            )
        )

    def _choose_lesson(self) -> None:
        courses = self.learning.courses()
        lessons = [
            (course, lesson)
            for course in courses
            for lesson in self.learning.lessons(course.id)
        ]
        if not lessons:
            self.notify(t("tutor.lesson.empty", self.language), severity="warning")
            return
        self.push_screen(
            SelectionPalette(
                t("tutor.lessons", self.language),
                [
                    (
                        lesson.id,
                        t(
                            "library.lesson.label",
                            self.language,
                            course=course.title,
                            lesson=lesson.title,
                        ),
                    )
                    for course, lesson in lessons
                ],
                t("palette.placeholder", self.language),
            ),
            self._select_lesson,
        )

    def _select_lesson(self, lesson_id: str | None) -> None:
        if not lesson_id:
            return
        try:
            lesson = self.learning.get_lesson(lesson_id)
            previous = next(
                (
                    session
                    for session in self.sessions.all()
                    if session.agent == "tutor"
                    and session.course_id == lesson.course_id
                    and session.lesson_id == lesson.id
                    and session.project_root == str(self.project_root)
                ),
                None,
            )
            if previous is not None:
                self.session = previous
                self.mode = self.session.mode
            elif (
                self.session.agent != "tutor"
                or self.session.course_id != lesson.course_id
                or self.session.lesson_id != lesson.id
            ):
                self.session = Session(
                    model=self.session.model,
                    mode=self.mode,
                    agent="tutor",
                    project_root=str(self.project_root),
                    course_id=lesson.course_id,
                    lesson_id=lesson.id,
                )
            self.learning.start_tutor_session(self.session.id, lesson.course_id, lesson.id)
        except (KeyError, ValueError, sqlite3.Error) as error:
            self.notify(f"Unable to open lesson: {error}", severity="error")
            return
        self.session.course_id = lesson.course_id
        self.session.lesson_id = lesson.id
        self.session.agent = "tutor"
        self.agent_session_ids[(str(self.project_root), "tutor")] = self.session.id
        self.sessions.save(self.session)
        asyncio.create_task(self._restore_session_view(self.session.id))
        self._refresh_ui()

    def _record_assessment(self, value: str) -> None:
        if not self.session.lesson_id:
            self.notify(t("tutor.lesson.required", self.language), severity="warning")
            return
        try:
            score = float(value)
            progress = self.learning.record_assessment(self.session.lesson_id, score)
        except (ValueError, KeyError, sqlite3.Error) as error:
            self.notify(f"Unable to save self-assessment: {error}", severity="error")
            return
        self.notify(
            t(
                "tutor.assessment.saved",
                self.language,
                score=f"{score:.0%}",
                mastery=f"{progress.mastery_score:.0%}" if progress.mastery_score is not None else "—",
                days=progress.interval_days,
            )
        )

    def _assess_command(self, value: str) -> None:
        if value.strip():
            self._record_assessment(value)
        else:
            self._prompt_assessment()

    def _prompt_assessment(self) -> None:
        self.push_screen(
            InputModal(t("tutor.assessment.prompt", self.language)),
            lambda value: self._record_assessment(value or ""),
        )

    def _quiz_command(self, argument: str) -> None:
        if self.session.agent != "tutor":
            self.notify("Micro-quizzes are available only in the Tutor agent", severity="warning")
            return
        if not self.session.lesson_id:
            self.notify(t("tutor.lesson.required", self.language), severity="warning")
            return
        action, _, payload = argument.partition(" ")
        if action.strip().lower() == "new":
            question, divider, answers = payload.partition("=>")
            if not divider:
                self.notify(
                    "/quiz new <question> => <answer> | <accepted answer>",
                    severity="warning",
                )
                return
            try:
                quiz = self.learning.save_quiz(
                    self.session.lesson_id,
                    question.strip(),
                    [answer.strip() for answer in answers.split("|")],
                    hint="Review the lesson objective and try again.",
                )
            except (ValueError, KeyError, sqlite3.Error) as error:
                self.notify(f"Unable to save micro-quiz: {error}", severity="error")
                return
            self.notify(t("tutor.quiz.created", self.language, question=quiz.question))
            return
        try:
            quiz = self.learning.quiz_prompt(self.session.lesson_id)
        except KeyError:
            self.notify(t("tutor.quiz.missing", self.language), severity="warning")
            return
        session_id = self.session.id
        lesson_id = self.session.lesson_id
        self.push_screen(
            InputModal(quiz.question),
            lambda answer: self._grade_quiz(answer, session_id, lesson_id),
        )

    def _grade_quiz(
        self,
        answer: str | None,
        session_id: str,
        lesson_id: str,
    ) -> None:
        if (
            not answer
            or self.session.id != session_id
            or self.session.lesson_id != lesson_id
            or self.session.agent != "tutor"
        ):
            return
        try:
            result = self.learning.grade_quiz(self.session.id, answer)
            progress = self.learning.record_assessment(
                lesson_id,
                1.0 if result.correct else 0.0,
            )
        except (ValueError, KeyError, RuntimeError, sqlite3.Error) as error:
            self.notify(f"Unable to grade micro-quiz: {error}", severity="error")
            return
        message = t(
            "tutor.quiz.correct" if result.correct else "tutor.quiz.incorrect",
            self.language,
            hint=result.hint,
        )
        status = (
            "Lesson completed; the next course lesson is ready."
            if progress.status == "completed"
            else f"Review recommended; current mastery {progress.mastery_score:.0%}."
        )
        self.notify(
            f"{message} {status}",
            severity="information" if result.correct else "warning",
        )

    def _advance_stage(self, value: str) -> None:
        if not self.session.lesson_id:
            self.notify(t("tutor.lesson.required", self.language), severity="warning")
            return
        try:
            state = self.learning.tutor_session(self.session.id)
            stage = value.strip().lower()
            if stage == "next":
                choices = STAGE_TRANSITIONS[state.teaching_stage]
                if not choices:
                    raise ValueError("This teaching session has no next stage")
                stage = sorted(choices)[0]
            updated = self.learning.advance_tutor_stage(self.session.id, stage)
        except (ValueError, KeyError, sqlite3.Error) as error:
            self.notify(f"Unable to update teaching stage: {error}", severity="error")
            return
        self.notify(t("tutor.stage.changed", self.language, stage=updated.teaching_stage))

    def _show_progress(self) -> None:
        if not self.session.lesson_id:
            self.notify(t("tutor.lesson.required", self.language), severity="warning")
            return
        lesson = self.learning.get_lesson(self.session.lesson_id)
        progress = self.learning.progress(lesson.id)
        self.notify(
            t(
                "tutor.progress",
                self.language,
                lesson=lesson.title,
                status=progress.status,
                mastery=(
                    f"{progress.mastery_score:.0%}"
                    if progress.mastery_score is not None
                    else t("tutor.progress.not_assessed", self.language)
                ),
                days=progress.interval_days,
            ),
            timeout=10,
        )

    def _review_queue(self) -> None:
        due = self.learning.review_queue()
        if not due:
            self.notify(t("tutor.review.empty", self.language))
            return
        choices = []
        for lesson, _ in due:
            course = self.learning.get_course(lesson.course_id)
            choices.append((lesson.id, f"{course.title} / {lesson.title}"))
        self.push_screen(
            SelectionPalette(
                t("tutor.review.title", self.language),
                choices,
                t("palette.placeholder", self.language),
            ),
            self._select_lesson,
        )

    def _study_command(self, argument: str) -> None:
        if self.session.agent != "tutor":
            self.notify("Study time can be recorded only in the Tutor agent", severity="warning")
            return
        if argument.strip():
            self._record_study(argument.strip())
            return
        self.push_screen(
            InputModal(t("tutor.study.prompt", self.language)),
            lambda value: self._record_study(value) if value is not None else None,
        )

    def _record_study(self, value: str | None) -> None:
        if value is None:
            return
        try:
            summary = self.learning.record_study_minutes(int(value))
        except (ValueError, sqlite3.Error) as error:
            self.notify(f"Unable to record study time: {error}", severity="error")
            return
        self.notify(
            t(
                "tutor.study.recorded",
                self.language,
                minutes=summary.minutes_today,
                budget=summary.daily_budget_minutes,
                streak=summary.streak_days,
            )
        )

    def _budget_command(self, argument: str) -> None:
        if self.session.agent != "tutor":
            self.notify("Study budgets are available only in the Tutor agent", severity="warning")
            return
        if argument.strip():
            self._save_study_budget(argument.strip())
            return
        self.push_screen(
            InputModal(
                t("tutor.budget.prompt", self.language),
                str(self.learning.daily_budget()),
            ),
            lambda value: self._save_study_budget(value) if value is not None else None,
        )

    def _save_study_budget(self, value: str) -> None:
        try:
            minutes = self.learning.set_daily_budget(int(value))
        except (ValueError, sqlite3.Error) as error:
            self.notify(f"Unable to save daily study budget: {error}", severity="error")
            return
        self.notify(t("tutor.budget.saved", self.language, minutes=minutes))

    def _study_plan(self) -> None:
        if self.session.agent != "tutor":
            self.notify("Study plans are available only in the Tutor agent", severity="warning")
            return
        summary = self.learning.study_summary()
        lines = [
            t(
                "tutor.plan.today",
                self.language,
                studied=summary.minutes_today,
                budget=summary.daily_budget_minutes,
                streak=summary.streak_days,
            )
        ]
        if self.session.course_id:
            course = self.learning.get_course(self.session.course_id)
            estimate = self.learning.course_estimate(course.id)
            lines.append(
                t(
                    "tutor.plan.estimate",
                    self.language,
                    course=course.title,
                    completed=estimate.completed_lessons,
                    total=estimate.total_lessons,
                    minutes=estimate.remaining_minutes,
                )
            )
            upcoming = [
                lesson.title
                for lesson in self.learning.lessons(course.id)
                if self.learning.progress(lesson.id).status != "completed"
            ][:3]
            if upcoming:
                lines.append(
                    t("tutor.plan.next_lessons", self.language, lessons=", ".join(upcoming))
                )
        due = self.learning.review_queue()
        if due:
            lines.append(
                t(
                    "tutor.plan.due",
                    self.language,
                    lessons=", ".join(lesson.title for lesson, _ in due[:3]),
                    count=len(due),
                )
            )
        else:
            lines.append(t("tutor.plan.no_due", self.language))
        self.notify("\n".join(lines), timeout=15, markup=False)

    def _export_learning(self, argument: str) -> None:
        destination = (
            Path(argument.strip()).expanduser()
            if argument.strip()
            else self.learning.default_export_path()
        )
        try:
            path = self.learning.write_export(destination)
        except (OSError, sqlite3.Error, ValueError) as error:
            self.notify(f"Unable to export learning progress: {error}", severity="error")
            return
        self.notify(
            t("tutor.export.done", self.language, path=str(path)),
            timeout=10,
            markup=False,
        )

    def _tutor_context(self) -> str:
        if self.session.agent != "tutor" or not self.session.course_id:
            return ""
        course = self.learning.get_course(self.session.course_id)
        lines = [
            f"Course: {course.title}",
            f"Language: {course.language}",
            f"Difficulty: {course.difficulty}",
        ]
        if self.session.lesson_id:
            lesson = self.learning.get_lesson(self.session.lesson_id)
            progress = self.learning.progress(lesson.id)
            lines.extend(
                [
                    f"Lesson: {lesson.title}",
                    f"Objectives: {', '.join(lesson.objectives) or 'not specified'}",
                    f"Lesson content: {lesson.content or 'not authored yet'}",
                    f"Progress status: {progress.status}",
                    (
                        f"Mastery: {progress.mastery_score:.0%}"
                        if progress.mastery_score is not None
                        else "Mastery: not assessed"
                    ),
                    f"Suggested review interval: {progress.interval_days} day(s)",
                ]
            )
            try:
                state = self.learning.tutor_session(self.session.id)
                lines.extend(
                    [
                        f"Teaching stage: {state.teaching_stage}",
                        f"Current concept: {state.current_concept or 'not set'}",
                        f"Current exercise: {state.current_exercise or 'not set'}",
                    ]
                )
            except KeyError:
                lines.append("Teaching stage: explanation")
        return "\n".join(lines)

    async def _run_project_action(self, action: str) -> None:
        if self.session.agent != "build":
            self.notify("Project analysis is available only in the Build agent", severity="warning")
            return
        try:
            scan_worker = self.run_worker(
                lambda: ProjectIndex.scan(self.project_root),
                name="project-index",
                group="project-files",
                thread=True,
                exit_on_error=False,
            )
            index = await scan_worker.wait()
            if action == "analyze":
                prompt = (
                    "Analyze this project's architecture and organization. Identify its "
                    "main components, dependency/runtime entry points, and the most useful "
                    "next engineering improvements. Base claims on the indexed paths and "
                    "provided files; clearly separate evidence from assumptions."
                )
                context = index.summary()
            elif action == "review-ui":
                context_worker = self.run_worker(
                    index.ui_review_context,
                    name="project-ui-context",
                    group="project-files",
                    thread=True,
                    exit_on_error=False,
                )
                context = await context_worker.wait()
                if not context:
                    self.notify("No reviewable UI source files were found.", severity="warning")
                    return
                prompt = (
                    "Review the provided UI source for usability, accessibility, responsive "
                    "behavior, and consistency. Report concrete findings ordered by impact, "
                    "cite file paths and relevant code, and do not modify files."
                )
                context = index.summary() + "\n\nUI source excerpts:\n" + context
            else:
                raise ValueError(f"Unknown project action: {action}")
        except (OSError, UnicodeError, ValueError) as error:
            self.notify(f"Unable to prepare project review: {error}", severity="error")
            return
        except WorkerFailed as error:
            self.notify(
                f"Unable to prepare project review: {error.error}",
                severity="error",
                markup=False,
            )
            return
        await self._send_prompt(prompt, context, allow_tools=False)

    async def _probe_provider(self) -> None:
        profile = self.config.provider
        api_key = self._provider_api_key(profile)
        if not self._provider_configured(profile):
            self.notify(
                "Configure a provider with Ctrl+P > Configure provider first.",
                severity="warning",
            )
            return
        async def run_probe() -> ProviderProbe:
            return await probe_provider(profile.base_url, api_key, profile.timeout)

        try:
            worker = self.run_worker(
                run_probe,
                name="provider-connection-probe",
                group="provider",
                exit_on_error=False,
            )
            result = await worker.wait()
        except httpx.HTTPStatusError as error:
            detail = provider_auth_error_message(
                error.response.status_code,
                self._provider_key_source(profile),
                api_key,
            )
            self.notify(detail, severity="error", markup=False)
            return
        except (httpx.HTTPError, ProviderProtocolError) as error:
            self.notify(
                f"Provider probe failed: {redact_secrets(str(error), [api_key])}",
                severity="error",
                markup=False,
            )
            return
        except WorkerFailed as error:
            self.notify(
                f"Provider probe failed: {redact_secrets(str(error.error), [api_key])}",
                severity="error",
                markup=False,
            )
            return
        profile.models = list(result.models)
        profile.detected_tools = result.supports_tools
        if self.session.model not in profile.models and profile.models:
            self.session.model = profile.default_model if profile.default_model in profile.models else profile.models[0]
        self.sessions.save(self.session)
        self._save_config()
        capability = (
            "tool calls supported"
            if result.supports_tools is True
            else "tool calls unsupported"
            if result.supports_tools is False
            else "tool support unknown"
        )
        self.notify(
            f"Connected to {self.config.active_provider}: {len(result.models)} model(s), {capability}"
        )

    def _switch_language(self, language: str) -> None:
        self.language = "fa" if language == "fa" else "en" if language == "en" else ("fa" if self.language == "en" else "en")
        self.config.ui.language = self.language
        self._refresh_ui()
        self._save_config()

    def _set_mode(self, mode: str) -> None:
        if self.session.agent != "build":
            self.notify("Build/Plan mode is available only in the Build agent", severity="warning")
            return
        self.mode = mode.lower() if mode.lower() in {"build", "plan"} else ("plan" if self.mode == "build" else "build")
        self.session.mode = self.mode
        self._refresh_ui()

    def _switch_session(self) -> None:
        sessions = self.sessions.all()
        if not sessions:
            self.notify(t("history.sessions.empty", self.language), severity="warning")
            return
        choices = [
            (
                session.id,
                session.agent,
                t(
                    "history.session.label",
                    self.language,
                    title=session.title,
                    agent=t(f"agent.{session.agent}", self.language),
                    messages=len(session.messages),
                    project=Path(session.project_root).name or session.project_root,
                    date=session.created_at[:10],
                ),
            )
            for session in sessions
        ]
        self.push_screen(
            SessionPalette(
                t("palette.sessions", self.language),
                choices,
                {
                    "all": t("sessions.filter.all", self.language),
                    "build": t("sessions.filter.build", self.language),
                    "tutor": t("sessions.filter.tutor", self.language),
                    "chat": t("sessions.filter.chat", self.language),
                },
                t("palette.placeholder", self.language),
            ),
            self._session_selected,
        )

    def _configure_settings(self) -> None:
        choices = [
            (name, t(f"agent.{name}", self.language))
            for name in AGENTS
        ]
        self.push_screen(
            SettingsScreen(
                t("settings.title", self.language),
                t("settings.active_agent", self.language),
                choices,
                self.config.ui.default_agent,
                t("settings.save", self.language),
                t("settings.cancel", self.language),
                t("settings.provider", self.language),
                t("settings.marketplace", self.language),
            ),
            self._settings_submitted,
        )

    def _settings_submitted(self, result: tuple[str, str] | None) -> None:
        if result is None:
            return
        action, value = result
        if action == "provider":
            self._configure_provider()
        elif action == "marketplace":
            self._open_provider_marketplace()
        elif action == "agent":
            self._switch_agent(value)

    def _session_selected(self, session_id: str | None) -> None:
        if not session_id:
            return
        try:
            session = self.sessions.load(session_id)
            root = Path(session.project_root).expanduser().resolve(strict=True)
            if not root.is_dir():
                raise OSError("saved project folder is unavailable")
        except (OSError, ValueError, TypeError, json.JSONDecodeError) as error:
            self.notify(f"Unable to open saved conversation: {error}", severity="error")
            return
        if root != self.project_root:
            asyncio.create_task(self._restore_session_in_workspace(session, root))
            return
        self.session = session
        self.agent_session_ids[(str(self.project_root), session.agent)] = session.id
        self.mode = session.mode
        self.sessions.save(session)
        asyncio.create_task(self._restore_session_view(session.id))
        self._refresh_ui()

    async def _restore_session_in_workspace(self, session: Session, root: Path) -> None:
        workspace = self.query_one("#workspace", Horizontal)
        old_tree = self.query_one("#file-tree", ProjectTree)
        main = self.query_one("#main", Vertical)
        await old_tree.remove()
        await workspace.mount(ProjectTree(root), before=main)
        self.project_root = root
        self.tree_visible = True
        self.edit_history = EditHistory()
        self.approved_session_edits.clear()
        self.session = session
        self.agent_session_ids[(str(root), session.agent)] = session.id
        self.mode = session.mode
        self.history_store = PromptHistoryStore(project_history_path(root))
        try:
            self.prompt_history = self._load_history()
            self.history_load_error = ""
        except (OSError, ValueError) as error:
            self.prompt_history = []
            self.history_load_error = str(error)
        self.history_index = len(self.prompt_history)
        self.history_draft = None
        await self._restore_session_view(session.id)
        self._refresh_ui()

    async def _restore_session_view(self, session_id: str) -> None:
        if self.session.id != session_id:
            return
        session_messages = tuple(self.session.messages)
        messages = self.query_one("#messages", VerticalScroll)
        await messages.remove_children()
        if self.session.id != session_id:
            return
        for message in session_messages:
            await messages.mount(MessageView(message, self.language, classes="message"))
            if self.session.id != session_id:
                return
        if self.session.id != session_id:
            return
        has_messages = bool(session_messages)
        self.query_one("#home").set_class(has_messages, "hidden")
        self.query_one("#session-view").set_class(not has_messages, "hidden")
        if has_messages:
            self.query_one("#session-prompt", PromptInput).focus()

    def _choose_model(self) -> None:
        models = self.config.provider.models or self.config.models
        if not models:
            self.notify("No models are available. Configure or probe a provider first.", severity="warning")
            return
        self.push_screen(
            SelectionPalette(
                t("provider.models.title", self.language),
                [(model, model) for model in models],
                t("palette.placeholder", self.language),
            ),
            self._model_selected,
        )

    def _model_selected(self, model: str | None) -> None:
        if model is None:
            return
        self.session.model = model
        self.config.provider.default_model = model
        self.sessions.save(self.session)
        self._refresh_ui()
        self._save_config()

    def _rename_session(self) -> None:
        self.push_screen(InputModal("Rename session", self.session.title), self._renamed)

    def _renamed(self, value: str | None) -> None:
        if value:
            self.session.title = value
            self.sessions.save(self.session)
            self._refresh_ui()

    def _delete_session(self) -> None:
        self.push_screen(ConfirmModal(t("confirm.delete", self.language)), self._delete_confirmed)

    def _delete_confirmed(self, confirmed: bool | None) -> None:
        if confirmed:
            self.sessions.delete(self.session.id)
            self.action_new_session()

    def _undo_last(self) -> None:
        if self.session.agent != "build" or self.mode == "plan":
            self.notify("File edits are available only in Build mode", severity="warning")
            return
        edit = self.edit_history.undo()
        if edit is None:
            self.notify("There are no accepted edits to undo", severity="warning")
            return
        if self.screen.query("#file-content"):
            viewer = self.screen.query_one("#file-content", TextArea)
            if getattr(self.screen, "path", None) == edit.path:
                viewer.text = edit.path.read_text(encoding="utf-8") if edit.path.exists() else ""
        self.notify(f"Undid edit to {edit.path.name}")

    def _enable_file_edit(self) -> None:
        if self.session.agent != "build" or self.mode == "plan":
            self.notify("File editing is available only in Build mode", severity="warning")
            return
        if not self.screen.query("#file-content"):
            self.notify("Open a file before enabling edit mode", severity="warning")
            return
        self.screen.query_one("#file-content", TextArea).read_only = False
        self.notify("Edit mode enabled · Ctrl+S saves")

    async def _share(self) -> None:
        if self.session.agent != "build" or self.mode == "plan":
            self.notify("Session export is available only in Build mode", severity="warning")
            return
        target = self.project_root / f"fanger-session-{self.session.id[:8]}.md"
        body = redact(
            "\n\n".join(
                f"## {item.role.title()}\n\n{item.content}"
                for item in self.session.messages
            )
        )
        try:
            target = ProjectTools(self.project_root).sandbox.resolve(
                target.name,
                for_write=True,
            )
            decision = await self._ask_permission(
                PermissionDialog(f"Create session export: {target.name}", self.language)
            )
            if decision not in {"allow", "allow-session"}:
                self.notify("Session export cancelled")
                return
            if self.session.agent != "build" or self.mode == "plan":
                self.notify("Session export cancelled because Build mode is no longer active")
                return
            with target.open("x", encoding="utf-8") as stream:
                stream.write(f"# {self.session.title}\n\n{body}\n")
        except FileExistsError:
            self.notify("Session export already exists", severity="warning")
            return
        except (OSError, ValueError) as error:
            self.notify(f"Unable to export session: {error}", severity="error")
            return
        self.notify(t("share.done", self.language, path=target.name))

    async def _init_memory(self) -> None:
        if self.session.agent != "build" or self.mode == "plan":
            self.notify("Project setup is available only in Build mode", severity="warning")
            return
        try:
            target = ProjectTools(self.project_root).sandbox.resolve(
                "FANGER.md",
                for_write=True,
            )
        except (OSError, ValueError) as error:
            self.notify(f"Unable to prepare project memory: {error}", severity="error")
            return
        if target.exists():
            self.notify("FANGER.md already exists", severity="warning")
            return
        decision = await self._ask_permission(
            PermissionDialog(
                "Create FANGER.md with a starter project-memory template",
                self.language,
            )
        )
        if decision not in {"allow", "allow-session"}:
            self.notify("Project memory creation cancelled")
            return
        if self.session.agent != "build" or self.mode == "plan":
            self.notify("Project memory creation cancelled because Build mode is no longer active")
            return
        try:
            with target.open("x", encoding="utf-8") as stream:
                stream.write(
                    "# Project Memory\n\n"
                    "Add project conventions and useful context here.\n"
                )
        except FileExistsError:
            self.notify("FANGER.md already exists", severity="warning")
            return
        except OSError as error:
            self.notify(f"Unable to create project memory: {error}", severity="error")
            return
        self.notify(t("init.done", self.language))

    async def _run_user_shell(self, command: str) -> None:
        if self.session.agent != "build" or self.mode == "plan":
            self.notify(t("tool.rejected", self.language), severity="warning")
            return
        if not command:
            self.notify("Enter a shell command after !", severity="warning")
            return
        decision = await self._ask_permission(
            PermissionDialog(f"$ {command}", self.language, allow_session_edit=False)
        )
        if decision != "allow":
            self.notify(t("tool.rejected", self.language))
            return
        if self.session.agent != "build" or self.mode == "plan":
            self.notify(t("tool.rejected", self.language), severity="warning")
            return
        try:
            worker = self.run_worker(
                ProjectTools(self.project_root).run_shell("build", command),
                name="approved-user-shell",
                group="project-tools",
                exit_on_error=False,
            )
            output = await worker.wait()
            result = redact(output)
            if not self.session.messages:
                self.query_one("#home").add_class("hidden")
                self.query_one("#session-view").remove_class("hidden")
            self.session.messages.append(Message("tool", f"▸ {command}\n{result}", kind="tool"))
            await self.query_one("#messages", VerticalScroll).mount(MessageView(self.session.messages[-1], self.language, classes="message"))
            self.sessions.save(self.session)
        except asyncio.CancelledError:
            raise
        except TimeoutError:
            self.notify("Command timed out after 60 seconds", severity="error")
        except WorkerFailed as error:
            self.notify(
                f"Command failed: {redact(str(error.error))}",
                severity="error",
                markup=False,
            )
        except OSError as error:
            self.notify(f"Command failed: {redact(str(error))}", severity="error", markup=False)

    def _load_history(self) -> list[str]:
        return self.history_store.load()

    def _save_config(self) -> bool:
        if not self._persist_config:
            return True
        try:
            self.config.save()
        except OSError as error:
            self.notify(f"Unable to save configuration: {error}", severity="error")
            return False
        return True

    async def on_directory_tree_file_selected(self, event: DirectoryTree.FileSelected) -> None:
        """Open a selected project file in a read-only viewer."""
        try:
            path = event.path.resolve()
            if not path.is_relative_to(self.project_root) or ".git" in path.parts:
                self.notify("File is outside the project", severity="error")
                return
            if path.name == ".env" or path.name.startswith(".env."):
                self.notify("Environment files are excluded from the file viewer", severity="warning")
                return
            content = path.read_text(encoding="utf-8")
            if len(content.encode()) > 1_000_000:
                self.notify("File is too large to display", severity="warning")
                return
            editable = self.session.agent == "build" and self.mode != "plan"
            self.push_screen(FileViewerScreen(path, content, editable=editable))
        except (OSError, UnicodeError) as error:
            self.notify(f"Unable to read file: {error}", severity="error")


def is_local_provider_url(base_url: str) -> bool:
    """Return whether a provider URL targets a loopback host."""
    try:
        host = (urlsplit(base_url).hostname or "").casefold()
    except ValueError:
        return False
    return host in {"localhost", "127.0.0.1", "::1"}


class InputModal(ModalScreen[str | None]):
    """Small text input modal."""

    def __init__(self, title: str, value: str = "") -> None:
        super().__init__()
        self.title_text = title
        self.value = value

    def compose(self) -> ComposeResult:
        with Vertical(classes="dialog-box"):
            yield Label(self.title_text)
            yield Input(value=self.value, id="modal-input")

    def on_input_submitted(self, event: Input.Submitted) -> None:
        self.dismiss(event.value)


class ConfirmModal(ModalScreen[bool]):
    """Confirm an irreversible action."""

    def __init__(self, prompt: str) -> None:
        super().__init__()
        self.prompt = prompt

    def compose(self) -> ComposeResult:
        with Vertical(classes="dialog-box"):
            yield Static(self.prompt)
            with Horizontal():
                yield Button("Delete", id="confirm-delete", variant="error")
                yield Button("Cancel", id="cancel-delete")

    def on_button_pressed(self, event: Button.Pressed) -> None:
        button_id = event.button.id
        if button_id in {"confirm-delete", "cancel-delete"}:
            self.dismiss(button_id == "confirm-delete")


class FileViewerScreen(ModalScreen[None]):
    """Read-only file viewer modal."""

    def __init__(self, path: Path, content: str, *, editable: bool = False) -> None:
        super().__init__()
        self.path = path
        self.content = content
        self.saved_content = content
        self.editable = editable

    def compose(self) -> ComposeResult:
        label = t("file.edit") if self.editable else t("file.viewer")
        with Vertical(id="viewer-box"):
            yield Static(f"{self.path}  ·  {label}", id="file-title")
            yield TextArea(self.content, read_only=not self.editable, show_line_numbers=True, id="file-content")

    def on_text_area_changed(self, event: TextArea.Changed) -> None:
        """Mark unsaved changes in the viewer heading."""
        if event.text_area.id == "file-content":
            suffix = t("file.unsaved", self.app.language) if event.text_area.text != self.saved_content else ""
            label = t("file.edit", self.app.language) if self.editable else t("file.viewer", self.app.language)
            self.query_one("#file-title", Static).update(
                f"{self.path}  ·  {label}{suffix}"
            )


def main() -> None:
    """Start Fanger in the current working directory."""
    FangerApp(project_root=Path.cwd()).run()
