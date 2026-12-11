"""Textual application shell for the Fanger coding assistant."""

from __future__ import annotations

import asyncio
import os
import shlex
import time
from pathlib import Path

from textual import events
from textual.app import App, ComposeResult
from textual.binding import Binding
from textual.containers import Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.theme import Theme
from textual.widgets import Button, DirectoryTree, Input, Label, Markdown, Static, TextArea

from fanger import __version__
from fanger.agent.client import stream_chat
from fanger.agent.demo_client import respond as demo_respond
from fanger.agent.edits import AcceptedEdit, EditHistory
from fanger.agent.prompts import system_prompt
from fanger.agent.tools import ProjectTools
from fanger.commands.builtin_commands import SLASH_HELP
from fanger.commands.registry import COMMANDS
from fanger.commands.slash import parse_slash
from fanger.config import FangerConfig
from fanger.i18n import t
from fanger.paths import project_history_path
from fanger.storage.sessions import Message, Session, SessionStore
from fanger.themes import load_themes
from fanger.ui.file_tree import ProjectTree
from fanger.ui.home import HomeView
from fanger.ui.logo import ASCII_LOGO, LOGO
from fanger.ui.message_view import MessageView
from fanger.ui.palette import CommandPalette
from fanger.ui.permission_dialog import PermissionDialog
from fanger.ui.prompt_input import PromptInput, PromptSubmitted
from fanger.ui.session import SessionView
from fanger.ui.sidebar import Sidebar
from fanger.ui.status_bar import StatusBar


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
    .message { margin: 1 0; padding: 0 1; }
    .message-bar { color: $primary; width: 2; }
    .message-label { color: $primary; }
    .user-content { margin: 0 0 0 2; }
    .assistant-content { margin: 0 0 0 2; }
    .tool-line { color: $secondary; margin-left: 2; }
    #session-prompt { margin-top: 1; border: round $primary; background: $surface; }
    #status { height: 1; background: $panel; color: $text-muted; padding: 0 1; }
    .section-title { color: $primary; text-style: bold; margin-top: 1; }
    .muted { color: $text-muted; }
    #palette-box { width: 70%; max-width: 80; height: 70%; max-height: 18; padding: 1; background: $surface; border: round $primary; }
    #palette-options { height: 1fr; }
    .dialog-box { width: 80%; max-width: 90; height: auto; max-height: 80%; padding: 1; background: $surface; border: round $warning; }
    #proposal-content { height: 1fr; max-height: 18; overflow-y: auto; }
    .hidden { display: none; }
    """
    BINDINGS = [
        Binding("ctrl+p", "open_palette", "Commands", priority=True),
        Binding("ctrl+n", "new_session", "New session", priority=True),
        Binding("ctrl+b", "toggle_sidebar", "Sidebar", priority=True),
        Binding("ctrl+t", "toggle_tree", "File tree", priority=True),
        Binding("ctrl+c", "quit_twice", "Quit", priority=True),
        Binding("escape", "cancel_or_back", "Cancel / Back", priority=True),
        Binding("tab", "toggle_mode", "Toggle mode", priority=True),
        Binding("ctrl+s", "save_file", "Save file", priority=True),
    ]

    def __init__(
        self,
        project_root: Path,
        *,
        config: FangerConfig | None = None,
        session_store: SessionStore | None = None,
        **kwargs: object,
    ) -> None:
        super().__init__(**kwargs)
        self.project_root = project_root.resolve()
        self._persist_config = config is None
        self.config = config or FangerConfig.load()
        self.themes = load_themes()
        self.language = self.config.ui.language
        self.active_theme = self.config.ui.theme if self.config.ui.theme in self.themes else "tokyonight"
        self.mode = "build"
        self.session = Session(model=self.config.provider.default_model)
        self.sessions = session_store or SessionStore()
        self.sessions.save(self.session)
        self.sidebar_visible = True
        self.tree_visible = True
        self.demo = not bool(os.environ.get(self.config.provider.api_key_env))
        self.run_task: asyncio.Task[None] | None = None
        self.edit_history = EditHistory()
        self.quit_pressed_at = 0.0
        self.prompt_history: list[str] = self._load_history()
        self.history_index = len(self.prompt_history)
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

    def on_resize(self, event: events.Resize) -> None:
        """Adapt side panels and home branding to the terminal width."""
        self._apply_responsive_layout()

    def _apply_responsive_layout(self) -> None:
        if not self.is_mounted:
            return
        compact = self.size.width < 100
        self.query_one("#file-tree").display = self.tree_visible and not compact
        self.query_one("#sidebar").display = self.sidebar_visible and not compact
        logo = self.query_one("#logo")
        if self.size.width < 60:
            logo.update("[b]FANGER[/b]")
        else:
            logo.update(ASCII_LOGO if self.config.ui.ascii_icons else LOGO)
        logo.styles.height = 1 if self.size.width < 60 else 6

    def _refresh_ui(self) -> None:
        provider = f"{self.config.provider.default_model} · {self.config.provider.api_key_env}"
        mode = t(f"home.mode.{self.mode}", self.language)
        self.query_one("#tagline", Static).update(t("home.tagline", self.language))
        self.query_one("#prompt", PromptInput).placeholder = t("home.placeholder", self.language)
        self.query_one("#topbar", Static).update(
            f"[b]FANGER[/b]  /  {self.session.title}   "
            f"{'[bold yellow]DEMO[/]' if self.demo else '[green]● CONNECTED[/]'}"
        )
        self.query_one("#home-meta", Static).update(
            f"{mode}  ·  {provider}"
        )
        tips = [t("home.tip.palette", self.language), t("home.tip.files", self.language), t("home.tip.mode", self.language)]
        self.query_one("#tip", Static).update("  ·  ".join(tips))
        self.query_one("#status", StatusBar).update_status(
            self.project_root, self.language, self.active_theme, mode
        )
        self.query_one("#sidebar-session", Static).update(self.session.title)
        self.query_one("#sidebar-mode", Static).update(f"Mode · {mode}")
        self.query_one("#sidebar-model", Static).update(f"Model · {self.session.model}")
        border_color = self.themes[self.active_theme]["warning" if self.mode == "plan" else "primary"]
        for widget_id in ("#prompt", "#session-prompt"):
            widget = self.query_one(widget_id, PromptInput)
            widget.styles.border = ("round", border_color)

    def action_open_palette(self) -> None:
        """Open the searchable command palette."""
        self.push_screen(CommandPalette(self.language), self._run_command)

    def _run_command(self, command_id: str | None) -> None:
        if command_id:
            self._execute_command(command_id)

    def action_new_session(self) -> None:
        """Start a fresh conversation."""
        self.session = Session(model=self.config.provider.default_model)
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
        self.tree_visible = not self.tree_visible
        self.query_one("#file-tree").display = self.tree_visible

    def action_toggle_mode(self) -> None:
        """Toggle between permissioned Build and read-only Plan modes."""
        self.mode = "plan" if self.mode == "build" else "build"
        self.session.mode = self.mode
        self._refresh_ui()

    def action_history_up(self) -> None:
        """Recall the previous project prompt."""
        if not self.prompt_history:
            return
        self.history_index = max(0, self.history_index - 1)
        editor = self.focused if isinstance(self.focused, PromptInput) else self.query_one("#prompt", PromptInput)
        editor.text = self.prompt_history[self.history_index]

    def action_history_down(self) -> None:
        """Move forward through saved prompt history."""
        if not self.prompt_history:
            return
        self.history_index = min(len(self.prompt_history), self.history_index + 1)
        editor = self.focused if isinstance(self.focused, PromptInput) else self.query_one("#prompt", PromptInput)
        editor.text = self.prompt_history[self.history_index] if self.history_index < len(self.prompt_history) else ""

    def action_cancel_or_back(self) -> None:
        """Cancel current generation or dismiss the active modal."""
        if self.run_task and not self.run_task.done():
            self.run_task.cancel()
            self.notify("Generation cancelled")
        elif len(self.screen_stack) > 1:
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
        if not self.screen.query("#file-content"):
            return
        viewer = self.screen.query_one("#file-content", TextArea)
        file_screen = self.screen
        path = getattr(file_screen, "path", None)
        if path is None or viewer.read_only:
            return
        before = getattr(file_screen, "saved_content", "")
        path.write_text(viewer.text, encoding="utf-8")
        self.edit_history.record(AcceptedEdit(path, before, viewer.text))
        file_screen.saved_content = viewer.text
        viewer.read_only = True
        self.notify(f"Saved {path.name}")

    async def on_prompt_submitted(self, event: PromptSubmitted) -> None:
        """Handle prompts from both home and session editors."""
        event.stop()
        editor = self.focused
        if isinstance(editor, PromptInput):
            editor.text = ""
        command = parse_slash(event.value)
        if command:
            self._run_slash(command.name, command.argument)
            return
        if event.value.startswith("!"):
            await self._run_user_shell(event.value[1:].strip())
            return
        prompt = event.value
        references: list[str] = []
        tools = ProjectTools(self.project_root)
        for token in prompt.split():
            if not token.startswith("@") or len(token) < 2:
                continue
            try:
                path = tools.sandbox.resolve(token[1:])
                if tools.sandbox.warn_sensitive(path):
                    self.notify("Sensitive environment files are not attached", severity="warning")
                    continue
                references.append(f"--- {token[1:]} ---\n{tools.read_file(token[1:])}")
            except (OSError, UnicodeError, ValueError) as error:
                self.notify(f"Unable to attach {token}: {error}", severity="warning")
        if references:
            prompt = f"{prompt}\n\nProject file context:\n" + "\n\n".join(references)
        await self._send_prompt(event.value, prompt)

    async def _send_prompt(self, prompt: str, agent_prompt: str | None = None) -> None:
        if not prompt.strip():
            return
        self.prompt_history.append(prompt)
        self.history_index = len(self.prompt_history)
        project_history_path(self.project_root).parent.mkdir(parents=True, exist_ok=True)
        project_history_path(self.project_root).write_text(
            __import__("json").dumps(self.prompt_history[-200:], ensure_ascii=False), encoding="utf-8"
        )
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
            self._stream_answer(agent_prompt or prompt, assistant, assistant_view)
        )

    async def _stream_answer(self, prompt: str, message: Message, view: MessageView) -> None:
        try:
            if self.demo:
                stream = demo_respond(prompt)
            else:
                api_key = os.environ.get(self.config.provider.api_key_env, "")
                history = [{"role": "system", "content": system_prompt(self.project_root, self.mode)}]
                history.extend({"role": item.role, "content": item.content} for item in self.session.messages[:-1] if item.role in {"user", "assistant"})
                stream = stream_chat(
                    self.config.provider.base_url,
                    api_key,
                    self.session.model,
                    history,
                    self.config.provider.timeout,
                )
            async for chunk in stream:
                message.content += chunk
                markdown = view.query_one(Markdown)
                markdown.update(message.content)
                self.query_one("#messages", VerticalScroll).scroll_end(animate=False)
            self.sessions.save(self.session)
        except asyncio.CancelledError:
            message.content += "\n\n_Generation cancelled._"
            view.query_one(Markdown).update(message.content)
            self.sessions.save(self.session)
            raise
        except Exception as error:
            message.content += f"\n\nRequest failed: `{error}`"
            view.query_one(Markdown).update(message.content)
            self.sessions.save(self.session)

    def _run_slash(self, name: str, argument: str) -> None:
        handlers = {
            "new": lambda: self.action_new_session(),
            "sessions": lambda: self._switch_session(),
            "models": lambda: self._choose_model(),
            "theme": lambda: self._switch_theme(argument),
            "lang": lambda: self._switch_language(argument),
            "mode": lambda: self._set_mode(argument),
            "undo": lambda: self._undo_last(),
            "share": lambda: self._share(),
            "init": lambda: self._init_memory(),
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
            "theme": lambda: self._switch_theme(""),
            "language": lambda: self._switch_language(""),
            "sessions": self._switch_session,
            "model": self._choose_model,
            "rename": self._rename_session,
            "delete": self._delete_session,
            "undo": self._undo_last,
            "share": self._share,
            "init": self._init_memory,
            "help": lambda: self.notify(SLASH_HELP, title=t("help.title", self.language), timeout=12),
            "quit": self.action_quit_twice,
        }
        action = actions.get(command.id)
        if action:
            action()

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

    def _switch_language(self, language: str) -> None:
        self.language = "fa" if language == "fa" else "en" if language == "en" else ("fa" if self.language == "en" else "en")
        self.config.ui.language = self.language
        self._refresh_ui()
        self._save_config()

    def _set_mode(self, mode: str) -> None:
        self.mode = mode.lower() if mode.lower() in {"build", "plan"} else ("plan" if self.mode == "build" else "build")
        self.session.mode = self.mode
        self._refresh_ui()

    def _switch_session(self) -> None:
        sessions = self.sessions.all()
        if sessions:
            ids = [session.id for session in sessions]
            current = ids.index(self.session.id) if self.session.id in ids else -1
            self.session = sessions[(current + 1) % len(sessions)]
            self.mode = self.session.mode
            asyncio.create_task(self._restore_session_view())
            self._refresh_ui()

    async def _restore_session_view(self) -> None:
        messages = self.query_one("#messages", VerticalScroll)
        await messages.remove_children()
        for message in self.session.messages:
            await messages.mount(MessageView(message, self.language, classes="message"))
        has_messages = bool(self.session.messages)
        self.query_one("#home").set_class(not has_messages, "hidden")
        self.query_one("#session-view").set_class(has_messages, "hidden")
        if has_messages:
            self.query_one("#session-prompt", PromptInput).focus()

    def _choose_model(self) -> None:
        models = self.config.models
        if models:
            index = models.index(self.session.model) if self.session.model in models else -1
            self.session.model = models[(index + 1) % len(models)]
            self._refresh_ui()
            self.sessions.save(self.session)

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
        if not self.screen.query("#file-content"):
            self.notify("Open a file before enabling edit mode", severity="warning")
            return
        self.screen.query_one("#file-content", TextArea).read_only = False
        self.notify("Edit mode enabled · Ctrl+S saves")

    def _share(self) -> None:
        target = self.project_root / f"fanger-session-{self.session.id[:8]}.md"
        body = "\n\n".join(f"## {item.role.title()}\n\n{item.content}" for item in self.session.messages)
        target.write_text(f"# {self.session.title}\n\n{body}\n", encoding="utf-8")
        self.notify(t("share.done", self.language, path=target.name))

    def _init_memory(self) -> None:
        target = self.project_root / "FANGER.md"
        if target.exists():
            self.notify("FANGER.md already exists", severity="warning")
        else:
            target.write_text("# Project Memory\n\nAdd project conventions and useful context here.\n", encoding="utf-8")
            self.notify(t("init.done", self.language))

    async def _run_user_shell(self, command: str) -> None:
        if self.mode == "plan":
            self.notify(t("tool.rejected", self.language), severity="warning")
            return
        decision = await self.push_screen_wait(
            PermissionDialog(f"$ {command}", self.language, allow_session_edit=False)
        )
        if decision != "allow":
            self.notify(t("tool.rejected", self.language))
            return
        try:
            process = await asyncio.create_subprocess_shell(
                command,
                cwd=self.project_root,
                stdout=asyncio.subprocess.PIPE,
                stderr=asyncio.subprocess.STDOUT,
            )
            output, _ = await asyncio.wait_for(process.communicate(), timeout=60)
            result = output.decode(errors="replace")[:20_000]
            if not self.session.messages:
                self.query_one("#home").add_class("hidden")
                self.query_one("#session-view").remove_class("hidden")
            self.session.messages.append(Message("tool", f"▸ {command}\n{result}", kind="tool"))
            await self.query_one("#messages", VerticalScroll).mount(MessageView(self.session.messages[-1], self.language, classes="message"))
            self.sessions.save(self.session)
        except (OSError, TimeoutError) as error:
            self.notify(f"Command failed: {error}", severity="error")

    def _load_history(self) -> list[str]:
        try:
            import json
            return json.loads(project_history_path(self.project_root).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return []

    def _save_config(self) -> None:
        if self._persist_config:
            self.config.save()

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
            self.push_screen(FileViewerScreen(path, content))
        except (OSError, UnicodeError) as error:
            self.notify(f"Unable to read file: {error}", severity="error")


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

    def __init__(self, path: Path, content: str) -> None:
        super().__init__()
        self.path = path
        self.content = content
        self.saved_content = content

    def compose(self) -> ComposeResult:
        with Vertical(id="viewer-box"):
            yield Static(f"{self.path}  ·  {t('file.viewer')}", id="file-title")
            yield TextArea(self.content, read_only=True, show_line_numbers=True, id="file-content")

    def on_text_area_changed(self, event: TextArea.Changed) -> None:
        """Mark unsaved changes in the viewer heading."""
        if event.text_area.id == "file-content":
            suffix = t("file.unsaved", self.app.language) if event.text_area.text != self.saved_content else ""
            self.query_one("#file-title", Static).update(
                f"{self.path}  ·  {t('file.viewer', self.app.language)}{suffix}"
            )


def main() -> None:
    """Start Fanger in the current working directory."""
    FangerApp(project_root=Path.cwd()).run()
