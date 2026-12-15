"""Tests for Fanger's local Python coding assistant."""

from __future__ import annotations

import asyncio
import json
import os
import subprocess
import sys
import threading
from datetime import date, timedelta
from pathlib import Path

import httpx
import pytest

from fanger.agent.edits import AcceptedEdit, EditHistory
from fanger.agent.agents import agent_prompt
from fanger.agent.course_builder import course_topic_from_request, generate_course, parse_course
from fanger.agent.demo_client import respond as demo_respond
from fanger.agent.ignore import ProjectIgnore
from fanger.agent.index import ProjectIndex
from fanger.agent.orchestrator import PLAN_TOOL_SCHEMAS, READ_TOOL_SCHEMAS, ToolExecutor
from fanger.agent.permissions import PermissionDenied, require_build
from fanger.agent.python_lab import install_python_packages, run_python
from fanger.agent.provider import ProviderEvent, ProviderProbe, ToolCall, probe_provider, stream_events
from fanger.agent.redaction import redact, redact_secrets
from fanger.agent.sandbox import ProjectSandbox, SandboxViolation
from fanger.agent.tools import ProjectTools
from fanger.commands.registry import COMMANDS, fuzzy_search
from fanger.commands.slash import parse_slash
from fanger.config import FangerConfig, ProviderProfile, validate_provider_url
from fanger.i18n import _load
from fanger.storage.history import PromptHistoryStore
from fanger.storage.learning import CourseDraft, LearningStore, LessonDraft, QuizDraft
from fanger.storage.credentials import CredentialStore
from fanger.storage.sessions import Message, Session, SessionStore
from fanger.themes import REQUIRED_KEYS, REQUIRED_MARKDOWN, REQUIRED_SYNTAX, load_themes, validate_theme
from fanger.ui.diff_view import unified_diff
from fanger.ui.prompt_input import PromptInput


def test_sandbox_blocks_traversal_git_and_symlink_escape(tmp_path: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    outside = tmp_path / "outside"
    outside.mkdir()
    (root / "link").symlink_to(outside, target_is_directory=True)
    sandbox = ProjectSandbox(root)
    with pytest.raises(SandboxViolation):
        sandbox.resolve("../outside", for_write=True)
    with pytest.raises(SandboxViolation):
        sandbox.resolve(".git/config")
    with pytest.raises(SandboxViolation):
        sandbox.resolve("link/secret", for_write=True)


def test_edit_requires_exactly_one_match_and_plan_is_read_only(tmp_path: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    file = root / "main.py"
    file.write_text("value = 1\n", encoding="utf-8")
    tools = ProjectTools(root)
    proposal = tools.propose_edit("build", "main.py", "1", "2")
    assert file.read_text(encoding="utf-8") == "value = 1\n"
    tools.commit(proposal)
    assert file.read_text(encoding="utf-8") == "value = 2\n"
    with pytest.raises(ValueError, match="exactly once"):
        tools.propose_edit("build", "main.py", "absent", "name")
    with pytest.raises(PermissionDenied):
        tools.propose_write("plan", "main.py", "bad")


def test_tool_executor_prepares_mutations_without_committing(tmp_path: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    target = root / "example.txt"
    target.write_text("before\n", encoding="utf-8")
    executor = ToolExecutor(root)
    proposal = executor.prepare(
        "propose_edit",
        json.dumps({"path": "example.txt", "old": "before", "new": "after"}),
        "build",
    )
    assert not isinstance(proposal, str)
    assert target.read_text(encoding="utf-8") == "before\n"
    with pytest.raises(PermissionDenied):
        executor.prepare(
            "propose_write",
            json.dumps({"path": "example.txt", "content": "blocked"}),
            "plan",
        )
    target.write_text("concurrently changed\n", encoding="utf-8")
    with pytest.raises(ValueError, match="changed after"):
        executor.commit(proposal)
    assert target.read_text(encoding="utf-8") == "concurrently changed\n"


def test_plan_tool_set_contains_only_read_operations() -> None:
    names = {
        schema["function"]["name"]
        for schema in READ_TOOL_SCHEMAS
        if isinstance(schema.get("function"), dict)
    }
    assert names == {"list_dir", "glob", "grep", "read_file"}


def test_plan_tools_include_questions_and_bounded_local_skills_only() -> None:
    names = {
        schema["function"]["name"]
        for schema in PLAN_TOOL_SCHEMAS
        if isinstance(schema.get("function"), dict)
    }
    assert names == {
        "list_dir",
        "glob",
        "grep",
        "read_file",
        "ask_user",
        "list_skills",
        "load_skill",
        "update_todos",
    }


def test_project_skills_are_bounded_local_markdown_and_respect_ignore_rules(
    tmp_path: Path,
) -> None:
    root = tmp_path / "project"
    skills = root / ".agents" / "skills" / "review"
    skills.mkdir(parents=True)
    skill_file = skills / "SKILL.md"
    skill_file.write_text("# Review\nCheck tests and edge cases.\n", encoding="utf-8")
    ignored = root / "skills" / "ignored"
    ignored.mkdir(parents=True)
    (ignored / "SKILL.md").write_text("ignored", encoding="utf-8")
    (root / ".gitignore").write_text("skills/ignored/\n", encoding="utf-8")
    tools = ProjectTools(root)
    assert tools.list_skills() == [".agents/skills/review/SKILL.md"]
    assert tools.load_skill(".agents/skills/review/SKILL.md") == (
        "# Review\nCheck tests and edge cases.\n"
    )
    with pytest.raises(ValueError, match="supported skill directory"):
        tools.load_skill("README.md")
    with pytest.raises(PermissionError, match="Ignored"):
        tools.load_skill("skills/ignored/SKILL.md")


def test_update_todos_tool_validates_and_returns_structured_list(tmp_path: Path) -> None:
    executor = ToolExecutor(tmp_path)
    proposal = executor.prepare(
        "update_todos",
        json.dumps(
            {
                "todos": [
                    {"id": "inspect", "content": "Inspect repository", "status": "completed"},
                    {"id": "test", "content": "Run focused tests", "status": "in_progress"},
                ]
            }
        ),
        "plan",
    )
    assert not isinstance(proposal, str)
    assert proposal.action == "todo"
    assert json.loads(proposal.after)[1]["status"] == "in_progress"
    with pytest.raises(ValueError, match="unique"):
        executor.prepare(
            "update_todos",
            json.dumps(
                {
                    "todos": [
                        {"id": "same", "content": "First", "status": "pending"},
                        {"id": "same", "content": "Second", "status": "pending"},
                    ]
                }
            ),
            "plan",
        )


def test_apply_patch_tool_proposes_atomic_multi_edit_and_respects_plan_mode(
    tmp_path: Path,
) -> None:
    root = tmp_path / "project"
    root.mkdir()
    target = root / "example.py"
    target.write_text("first = 1\nsecond = 2\n", encoding="utf-8")
    executor = ToolExecutor(root)
    proposal = executor.prepare(
        "apply_patch",
        json.dumps(
            {
                "path": "example.py",
                "edits": [
                    {"old": "first = 1", "new": "first = 10"},
                    {"old": "second = 2", "new": "second = 20"},
                ],
            }
        ),
        "build",
    )
    assert not isinstance(proposal, str)
    assert target.read_text(encoding="utf-8") == "first = 1\nsecond = 2\n"
    executor.commit(proposal)
    assert target.read_text(encoding="utf-8") == "first = 10\nsecond = 20\n"

    with pytest.raises(PermissionDenied):
        executor.prepare(
            "apply_patch",
            json.dumps(
                {"path": "example.py", "edits": [{"old": "first = 10", "new": "blocked"}]}
            ),
            "plan",
        )
    with pytest.raises(ValueError, match="match exactly once"):
        executor.prepare(
            "apply_patch",
            json.dumps(
                {"path": "example.py", "edits": [{"old": "missing", "new": "blocked"}]}
            ),
            "build",
        )


def test_question_tool_waits_for_user_answer(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    executor = ToolExecutor(tmp_path)
    question = executor.prepare(
        "ask_user",
        json.dumps({"question": "Which option?", "options": ["A", "B"]}),
        "build",
    )
    assert not isinstance(question, str)

    async def run() -> None:
        async with app.run_test() as pilot:
            answer_task = asyncio.create_task(app._approve_tool(executor, question))
            await pilot.pause()
            assert app.screen.__class__.__name__ == "InputModal"
            await pilot.click("#modal-input")
            await pilot.press(*list("Option B"), "enter")
            await pilot.pause()
            assert await answer_task == "Option B"

    asyncio.run(run())


def test_diff_generation_and_undo(tmp_path: Path) -> None:
    result = unified_diff("src.py", "before\n", "after\n")
    assert "-before" in result and "+after" in result
    target = tmp_path / "src.py"
    target.write_text("after\n", encoding="utf-8")
    history = EditHistory()
    history.record(AcceptedEdit(target, "before\n", "after\n"))
    assert history.undo() is not None
    assert target.read_text(encoding="utf-8") == "before\n"


def test_i18n_key_parity_and_all_theme_fields() -> None:
    assert _load("en").keys() == _load("fa").keys()
    themes = load_themes()
    assert set(themes) >= {
        "tokyonight", "catppuccin", "catppuccin-macchiato", "gruvbox", "nord",
        "dracula", "one-dark", "solarized-dark", "rose-pine", "kanagawa",
        "everforest", "monokai", "system",
    }
    for theme in themes.values():
        validate_theme(theme)
        assert REQUIRED_KEYS <= theme.keys()
        assert REQUIRED_SYNTAX <= theme["syntax"].keys()
        assert REQUIRED_MARKDOWN <= theme["markdown"].keys()


def test_command_fuzzy_search_and_slash_parser() -> None:
    titles = ["New session", "Switch theme", "Show help"]
    assert fuzzy_search("thme", titles)[0] == "Switch theme"
    assert any(command.id == "theme" for command in COMMANDS)
    assert len({command.id for command in COMMANDS}) == len(COMMANDS)
    assert len({command.title_key for command in COMMANDS}) == len(COMMANDS)
    assert parse_slash("/mode plan").name == "mode"
    assert parse_slash("/mode plan").argument == "plan"
    assert parse_slash("  /provider setup  ").name == "provider"
    assert parse_slash("  /provider setup  ").argument == "setup"
    assert parse_slash("ordinary prompt") is None


def test_credentials_save_reload_special_characters_and_mode(tmp_path: Path) -> None:
    store = CredentialStore(tmp_path / "credentials.toml")
    key = 'test-"key\\with\nnewline'

    store.set("freemodel", key)

    assert store.get("freemodel") == key
    assert store.last_four("freemodel") == key[-4:]
    if os.name == "posix":
        assert store.path.stat().st_mode & 0o777 == 0o600


def test_saved_key_redaction_and_env_resolution(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr("fanger.storage.credentials.config_dir", lambda: tmp_path)
    store = CredentialStore(tmp_path / "credentials.toml")
    key = 'sk-test-SAVED-key'
    monkeypatch.delenv("CUSTOM_API_KEY", raising=False)
    assert CredentialStore.resolve_source(store, "custom", "CUSTOM_API_KEY") == ("", "NONE")

    store.set("custom", key)

    assert redact(key) == "[redacted]"
    assert redact_secrets(f"Authorization: {key}", [key]) == "Authorization: [redacted]"

    monkeypatch.delenv("CUSTOM_API_KEY", raising=False)
    assert CredentialStore.resolve_source(store, "custom", "CUSTOM_API_KEY") == (key, "SAVED")

    monkeypatch.setenv("CUSTOM_API_KEY", "sk-test-ENV-key")
    assert CredentialStore.resolve_source(store, "custom", "CUSTOM_API_KEY") == (
        "sk-test-ENV-key",
        "ENV",
    )


def test_legacy_api_key_migrates_to_credentials(tmp_path: Path) -> None:
    from fanger.config import FangerConfig

    target = tmp_path / "config.toml"
    key = 'legacy-"key\\with\nnewline'
    target.write_text(
        'config_version = 2\nactive_provider = "freemodel"\n\n'
        '[providers.freemodel]\n'
        'base_url = "https://freemodel.in/v1"\n'
        f'api_key = {json.dumps(key, ensure_ascii=False)}\n'
        'api_key_env = "FREEMODEL_API_KEY"\n'
        'default_model = "model-a"\n'
        'timeout = 120\n'
        'preset = "freemodel"\n'
        'supports_tools = "auto"\n',
        encoding="utf-8",
    )

    credentials = tmp_path / "credentials.toml"
    config = FangerConfig.load(target, credentials_path=credentials)

    assert list(tmp_path.glob("config.toml.bak"))
    assert '\napi_key =' not in target.read_text(encoding="utf-8")
    assert CredentialStore(credentials).get("freemodel") == key
    assert config.providers["freemodel"].base_url == "https://freemodel.in/v1"


def test_forget_saved_key_falls_back_to_environment(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    store = CredentialStore(tmp_path / "credentials.toml")
    store.set("freemodel", "saved-secret")

    store.delete("freemodel")

    monkeypatch.setenv("FREEMODEL_API_KEY", "env-secret")
    assert CredentialStore.resolve_source(store, "freemodel", "FREEMODEL_API_KEY") == (
        "env-secret",
        "ENV",
    )
    assert store.get("freemodel") == ""


def test_provider_screen_save_clears_password_and_never_renders_full_key(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    key = 'render-secret-"\\line'
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.credentials = CredentialStore(tmp_path / "credentials.toml")

    async def run() -> None:
        async with app.run_test() as pilot:
            app._configure_provider()
            await pilot.pause()
            password = app.screen.query_one("#provider-api-key")
            await pilot.click("#provider-api-key")
            await pilot.press(*list(key))
            assert password.value == key
            app.screen._submit("save")
            await pilot.pause()
            assert password.value == ""
            rendered = "\n".join(
                str(widget.content)
                for widget in app.screen.query("Static")
            )
            assert key not in rendered

    asyncio.run(run())


def test_401_message_names_source_without_key(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    from fanger.app import provider_auth_error_message

    key = "test-401-secret"
    monkeypatch.setenv("TEST_PROVIDER_API_KEY", key)
    message = provider_auth_error_message(401, "ENV", key)

    assert "ENV" in message
    assert "Settings" in message
    assert key not in message


def test_credentials_never_land_in_session_exports_or_prompts(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    from fanger.app import FangerApp

    key = 'test-export-"slash\\secret\nline'
    monkeypatch.setenv("FANGER_TEST_API_KEY", key)
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test():
            app.session.messages = [Message("assistant", f"echo {key}")]
            app.sessions.save(app.session)

    asyncio.run(run())

    output_root = tmp_path / "exports"
    output_root.mkdir()
    (output_root / "guide.md").write_text("safe guide", encoding="utf-8")

    for directory in (tmp_path / "sessions", tmp_path / "data", tmp_path / "config", tmp_path / "exports"):
        for path in directory.rglob("*"):
            if path.is_file():
                assert key not in path.read_text(encoding="utf-8", errors="ignore")


def test_session_atomic_roundtrip(tmp_path: Path) -> None:
    store = SessionStore(tmp_path / "sessions")
    session = Session(title="Test", messages=[Message("user", "hello")])
    store.save(session)
    restored = store.load(session.id)
    assert restored.title == "Test"
    assert restored.messages[0].content == "hello"
    assert json.loads((tmp_path / "sessions" / f"{session.id}.json").read_text())["title"] == "Test"


def test_sessions_are_ordered_by_latest_persisted_update(tmp_path: Path) -> None:
    store = SessionStore(tmp_path / "sessions")
    older = Session(title="Older", messages=[Message("user", "first")])
    newer = Session(title="Newer", messages=[Message("user", "second")])

    store.save(older)
    store.save(newer)

    sessions = store.all()
    assert sessions[0].id == newer.id
    assert sessions[-1].id == older.id


def test_saved_sessions_command_lists_and_restores_conversations_across_projects(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    original_root = tmp_path / "original"
    saved_root = tmp_path / "saved-project"
    original_root.mkdir()
    saved_root.mkdir()
    sessions = SessionStore(tmp_path / "sessions")
    saved = Session(
        title="English practice",
        agent="tutor",
        project_root=str(saved_root),
        messages=[
            Message("user", "I want to learn English"),
            Message("assistant", "Let's begin with greetings."),
        ],
    )
    sessions.save(saved)
    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        original_root,
        config=FangerConfig(),
        session_store=sessions,
        learning_store=learning,
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._run_slash("sessions", "")
            await pilot.pause()
            options = app.screen.query_one("#selection-options")
            assert options.option_count == 2
            await pilot.click("#selection-search")
            await pilot.press(*list("English practice"), "enter")
            await pilot.pause(0.25)
            assert app.session.id == saved.id
            assert app.project_root == saved_root
            assert [message.content for message in app.session.messages] == [
                "I want to learn English",
                "Let's begin with greetings.",
            ]
            assert not app.query_one("#session-view").has_class("hidden")

    asyncio.run(run())
    learning.close()


def test_agent_switch_updates_every_surface_and_persists_default_agent(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    from fanger.app import FangerApp

    config_directory = tmp_path / "config"
    monkeypatch.setattr("fanger.config.config_dir", lambda: config_directory)
    config = FangerConfig()
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app._persist_config = True
    async def run() -> None:
        async with app.run_test() as pilot:
            app._run_slash("settings", "")
            await pilot.pause()
            options = app.screen.query_one("#settings-agent-options")
            options.highlighted = 1
            await pilot.click("#settings-save")
            await pilot.pause()
            assert app.session.agent == "tutor"
            assert config.ui.default_agent == "tutor"
            assert "Tutor" in str(app.query_one("#topbar").content)
            assert "Tutor" in str(app.query_one("#sidebar-agent").content)
            assert "Tutor" in str(app.query_one("#status").content)
            config.ui.default_agent = "build"
            app._run_slash("settings", "")
            await pilot.pause()
            options = app.screen.query_one("#settings-agent-options")
            options.highlighted = 1
            await pilot.click("#settings-save")
            await pilot.pause()
            restored = FangerConfig.load(config_directory / "config.toml")
            assert restored.ui.default_agent == "tutor"

    asyncio.run(run())
    app.learning.close()


def test_sessions_picker_filters_agents_and_fuzzy_searches_all_sessions(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    store = SessionStore(tmp_path / "sessions")
    for agent, title in (
        ("build", "Build workspace"),
        ("tutor", "German tutoring"),
        ("chat", "General discussion"),
    ):
        store.save(
            Session(
                title=title,
                agent=agent,
                project_root=str(tmp_path),
                messages=[Message("user", f"hello from {agent}")],
            )
        )
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=store,
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            await pilot.press("ctrl+o")
            await pilot.pause()
            screen = app.screen
            assert screen.query_one("#session-filter-all")
            assert screen.query_one("#session-filter-build")
            assert screen.query_one("#session-filter-tutor")
            assert screen.query_one("#session-filter-chat")
            options = screen.query_one("#selection-options")
            assert options.option_count == 4
            assert "New session" in str(options.get_option_at_index(0).prompt)
            await pilot.click("#session-filter-tutor")
            assert options.option_count == 1
            await pilot.click("#session-filter-all")
            search = screen.query_one("#selection-search")
            search.value = "grman"
            await pilot.pause()
            assert options.option_count == 1
            assert "German tutoring" in str(options.get_option_at_index(0).prompt)

    asyncio.run(run())
    app.learning.close()


def test_tool_message_renders_project_content_as_literal_text(tmp_path: Path) -> None:
    from fanger.app import FangerApp
    from fanger.ui.message_view import MessageView
    from textual.widgets import Static

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    hostile_content = "file contents: [/bold] and [not-a-style]"
    message = Message("tool", hostile_content, kind="tool")

    async def run() -> None:
        async with app.run_test() as pilot:
            await app.query_one("#messages").mount(
                MessageView(message, "en", classes="message")
            )
            await pilot.pause()
            line = app.query_one(".tool-line", Static)
            assert line._render_markup is False
            assert line.content == hostile_content
            app.session.title = "[red]untrusted[/red]"
            app._refresh_ui()
            assert r"\[red]" in str(app.query_one("#topbar", Static).content)
            assert app.query_one("#status")._render_markup is False

    asyncio.run(run())
    app.learning.close()


def test_prompt_history_is_atomic_bounded_and_deduplicated(tmp_path: Path) -> None:
    store = PromptHistoryStore(tmp_path / "history.json")
    history = [f"prompt {index}" for index in range(502)]
    store.save(history)
    loaded = store.load()
    assert len(loaded) == 500
    assert loaded[0] == "prompt 2"
    loaded = store.append(loaded, "prompt 10")
    assert loaded[-1] == "prompt 10"
    assert loaded.count("prompt 10") == 1
    assert not list(tmp_path.glob("*.tmp"))
    (tmp_path / "invalid.json").write_text('{"not": "an array"}', encoding="utf-8")
    with pytest.raises(ValueError, match="JSON array"):
        PromptHistoryStore(tmp_path / "invalid.json").load()


def test_gitignore_patterns_apply_consistently_to_project_tools(tmp_path: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    (root / ".gitignore").write_text(
        "*.log\n!important.log\nnested/*.tmp\n!nested/keep.tmp\n",
        encoding="utf-8",
    )
    (root / "hidden.log").write_text("hidden\n", encoding="utf-8")
    (root / "important.log").write_text("visible\n", encoding="utf-8")
    nested = root / "nested"
    nested.mkdir()
    (nested / "drop.tmp").write_text("hidden\n", encoding="utf-8")
    (nested / "keep.tmp").write_text("visible\n", encoding="utf-8")
    ignore = ProjectIgnore(root)
    assert ignore.matches(root / "hidden.log")
    assert not ignore.matches(root / "important.log")
    tools = ProjectTools(root)
    assert tools.glob("**/*") == [".gitignore", "important.log", "nested", "nested/keep.tmp"]
    assert tools.grep("visible") == ["important.log:1:visible", "nested/keep.tmp:1:visible"]


def test_project_index_respects_ignore_and_builds_bounded_ui_context(tmp_path: Path) -> None:
    root = tmp_path / "project"
    (root / "src" / "ui").mkdir(parents=True)
    (root / "docs").mkdir()
    (root / "generated" / "ui").mkdir(parents=True)
    (root / ".gitignore").write_text("generated/\n", encoding="utf-8")
    (root / ".env").write_text("SECRET=value\n", encoding="utf-8")
    (root / "src" / "ui" / "view.tsx").write_text(
        "export function View() { return <main />; }\n",
        encoding="utf-8",
    )
    (root / "docs" / "page.html").write_text("<main>docs</main>\n", encoding="utf-8")
    (root / "generated" / "ui" / "ignored.tsx").write_text("hidden\n", encoding="utf-8")
    index = ProjectIndex.scan(root, limit=10)
    assert "src/ui/view.tsx" in index.files
    assert "generated/ui/ignored.tsx" not in index.files
    assert ".env" not in index.files
    context = index.ui_review_context()
    assert "src/ui/view.tsx" in context
    assert "docs/page.html" not in context
    assert "SECRET=value" not in context


def test_project_index_stops_after_entry_safety_limit(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    for index in range(6):
        (tmp_path / f"source-{index}.py").write_text("pass\n", encoding="utf-8")
    monkeypatch.setattr("fanger.agent.index.MAX_INDEX_ENTRIES", 2)

    index = ProjectIndex.scan(tmp_path, limit=20)

    assert index.truncated
    assert len(index.files) <= 2


def test_project_grep_stops_after_entry_safety_limit(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    for index in range(6):
        (tmp_path / f"source-{index}.py").write_text("needle\n", encoding="utf-8")
    monkeypatch.setattr("fanger.agent.tools.MAX_SCAN_ENTRIES", 2)

    results = ProjectTools(tmp_path).grep("needle")

    assert any("Search stopped at its safety limit" in result for result in results)
    assert len(results) <= 3
    paths = ProjectTools(tmp_path).glob("**/*")
    assert any("Search stopped at its safety limit" in result for result in paths)


def test_read_file_rejects_binary_and_oversized_content(tmp_path: Path) -> None:
    binary = tmp_path / "binary.dat"
    binary.write_bytes(b"\xff\xfe\x00")
    oversized = tmp_path / "large.txt"
    oversized.write_bytes(b"x" * (200 * 1024 + 1))
    tools = ProjectTools(tmp_path)

    with pytest.raises(UnicodeError):
        tools.read_file("binary.dat")
    with pytest.raises(ValueError, match="200 KB"):
        tools.read_file("large.txt")


def test_provider_errors_redact_known_and_bearer_credentials() -> None:
    message = redact_secrets(
        "request failed with Bearer secret-token and api_key=other-secret",
        ["secret-token"],
    )
    assert "secret-token" not in message
    assert "other-secret" not in message
    assert "[redacted]" in message


def test_tutor_prompt_starts_from_goal_when_course_has_no_lesson(tmp_path: Path) -> None:
    prompt = agent_prompt(
        tmp_path,
        "build",
        "tutor",
        "Course: English\nLanguage: en\nDifficulty: beginner",
    )
    assert "treat the user's message as their learning goal" in prompt
    assert "do not block on lesson selection" in prompt


def test_provider_timeout_error_is_not_rendered_blank(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    async def timeout_stream(*args: object, **kwargs: object):
        raise httpx.ReadTimeout("")
        yield  # Make this an async generator.

    monkeypatch.setattr(app_module, "stream_events", timeout_stream)
    monkeypatch.setenv("FANGER_TEST_API_KEY", "local-test-key")
    config = FangerConfig()
    config.provider.api_key_env = "FANGER_TEST_API_KEY"
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.session.model = "test-model"

    async def run() -> None:
        async with app.run_test():
            await app._send_prompt("i need learn english")
            assert app.run_task is not None
            await app.run_task
            response = app.session.messages[-1].content
            assert "Request failed (ReadTimeout)" in response
            assert "provider timed out" in response.lower()
            assert "Request failed: ``" not in response

    asyncio.run(run())


def test_binary_file_tool_error_does_not_stop_following_chat_turns(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    (tmp_path / "binary.dat").write_bytes(b"\xff\xfe\x00")
    stream_count = 0

    async def fake_stream(*args: object, **kwargs: object):
        nonlocal stream_count
        stream_count += 1
        if stream_count == 1:
            yield ProviderEvent(
                "tool_call",
                tool_call=ToolCall("call-1", "read_file", '{"path":"binary.dat"}'),
            )
            yield ProviderEvent("done", finish_reason="tool_calls")
        else:
            yield ProviderEvent("text", text="I could not read that binary file.")
            yield ProviderEvent("done")

    monkeypatch.setattr(app_module, "stream_events", fake_stream)
    config = FangerConfig()
    config.provider.base_url = "http://127.0.0.1:11434/v1"
    config.provider.preset = "ollama"
    config.provider.supports_tools = "on"
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.demo = False
    app.session.model = "local-model"

    async def run() -> None:
        async with app.run_test() as pilot:
            await app._send_prompt("Read binary.dat")
            assert app.run_task is not None
            await app.run_task
            assert any(
                item.role == "tool" and "Tool failed:" in item.content
                for item in app.session.messages
            )
            await app._send_prompt("Continue")
            assert app.run_task is not None
            await app.run_task
            await pilot.pause()
            assert app.session.messages[-1].content == "I could not read that binary file."
            assert app.is_running

    asyncio.run(run())
    app.learning.close()


def test_redact_masks_runtime_environment_and_common_provider_key_patterns(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    runtime_value = "runtime" + "-value"
    monkeypatch.setenv("FREEMODEL_API_KEY", runtime_value)
    sample = (
        runtime_value
        + " "
        + "fm_" + "example"
        + " "
        + "sk-" + "example"
        + " "
        + "*" * 6
    )
    sanitized = redact(sample)
    assert runtime_value not in sanitized
    assert "fm_" + "example" not in sanitized
    assert "sk-" + "example" not in sanitized
    assert "*" * 6 not in sanitized
    assert sanitized.count("[redacted]") == 4


def test_tutor_and_chat_prompts_exclude_project_memory(tmp_path: Path) -> None:
    (tmp_path / "FANGER.md").write_text("private project convention\n", encoding="utf-8")
    for agent in ("tutor", "chat"):
        prompt = agent_prompt(tmp_path, "build", agent)
        assert "private project convention" not in prompt
        assert "Project root:" not in prompt
    assert "private project convention" in agent_prompt(tmp_path, "build", "build")


def test_offline_demo_has_agent_specific_tutor_response() -> None:
    async def run() -> None:
        response = "".join(
            [
                chunk
                async for chunk in demo_respond(
                    "Explain this",
                    agent="tutor",
                    tutor_context="Lesson: Variables\nObjectives: Name values\nTeaching stage: explanation",
                )
            ]
        )
        assert "Variables" in response
        assert "Name values" in response
        assert "demo draft" in response

    asyncio.run(run())


def test_learning_store_persists_courses_progress_and_teaching_stages(tmp_path: Path) -> None:
    database = tmp_path / "learning.sqlite3"
    store = LearningStore(database)
    course = store.create_course(
        "Python foundations",
        description="A gradual introduction",
        language="en",
    )
    lesson = store.create_lesson(
        course.id,
        "Variables",
        objectives=["Name values", "Assign a value"],
        content="A variable refers to a value.",
    )
    session = store.start_tutor_session("conversation-1", course.id, lesson.id)
    assert session.teaching_stage == "explanation"
    assert store.progress(lesson.id).status == "in_progress"
    assert store.advance_tutor_stage("conversation-1", "example").teaching_stage == "example"
    with pytest.raises(ValueError, match="Invalid teaching-stage transition"):
        store.advance_tutor_stage("conversation-1", "completed")

    first = store.record_assessment(lesson.id, 0.9)
    assert first.status == "completed"
    assert first.mastery_score == pytest.approx(0.9)
    assert first.interval_days == 1
    second = store.record_assessment(lesson.id, 0.4)
    assert second.status == "in_progress"
    assert second.repetitions == 0
    assert second.interval_days == 1
    store.close()

    restored = LearningStore(database)
    assert restored.get_course(course.id).title == "Python foundations"
    assert restored.get_lesson(lesson.id).objectives == ("Name values", "Assign a value")
    assert restored.tutor_session("conversation-1").teaching_stage == "example"
    assert restored.progress(lesson.id).mastery_score == pytest.approx(0.75)
    assert restored.connection.execute("PRAGMA user_version").fetchone()[0] == 5
    restored.close()


def test_course_outline_and_lesson_material_are_validated_and_persisted(
    tmp_path: Path,
) -> None:
    store = LearningStore(tmp_path / "learning.sqlite3")
    course, lessons = store.create_course_outline(
        "Python basics",
        ["Values", "Control flow", "Functions"],
        language="en",
    )
    assert [lesson.position for lesson in lessons] == [0, 1, 2]
    assert [lesson.title for lesson in store.lessons(course.id)] == [
        "Values",
        "Control flow",
        "Functions",
    ]

    with pytest.raises(ValueError, match="duplicate lesson titles"):
        store.create_course_outline("Invalid outline", ["Basics", " basics "])
    assert [item.title for item in store.courses()] == ["Python basics"]

    material = store.save_lesson_material(
        lessons[0].id,
        objectives=["Explain a value", "Assign a name"],
        content="# Values\n\nA value is information used by a program.",
        estimated_minutes=25,
    )
    assert material.objectives == ("Explain a value", "Assign a name")
    assert material.content.startswith("# Values")
    assert material.estimated_minutes == 25
    with pytest.raises(ValueError, match="between 1 and 10 objectives"):
        store.save_lesson_material(
            lessons[0].id,
            objectives=[],
            content="Replacement content",
        )
    with pytest.raises(ValueError, match="50 KB limit"):
        store.save_lesson_material(
            lessons[0].id,
            objectives=["Valid objective"],
            content="é" * 25_001,
        )
    persisted = store.get_lesson(lessons[0].id)
    assert persisted.content == material.content
    assert persisted.objectives == material.objectives
    store.close()


def _sample_course_draft() -> CourseDraft:
    return CourseDraft(
        title="Python from zero",
        description="A short introduction to Python.",
        language="en",
        difficulty="beginner",
        lessons=tuple(
            LessonDraft(
                title=f"Lesson {index}",
                objectives=("Understand one concept", "Apply the concept"),
                content=f"## Lesson {index}\n\nA short explanation.",
                estimated_minutes=10,
                code_example=f"print({index})",
                quiz=QuizDraft(
                    question=f"What does lesson {index} teach?",
                    accepted_answers=(f"concept {index}",),
                    hint="Review the example.",
                ),
                packages=("rich",) if index == 1 else (),
            )
            for index in range(1, 5)
        ),
    )


def test_generated_course_curriculum_persists_short_lessons_code_and_quizzes(
    tmp_path: Path,
) -> None:
    store = LearningStore(tmp_path / "learning.sqlite3")

    course = store.create_course_curriculum(_sample_course_draft())

    lessons = store.lessons(course.id)
    assert len(lessons) == 4
    assert lessons[0].estimated_minutes == 10
    assert lessons[0].code_example == "print(1)"
    assert lessons[0].packages == ("rich",)
    assert lessons[0].content.startswith("## Lesson 1")
    store.start_tutor_session("generated-course-chat", course.id, lessons[0].id)
    quiz = store.quiz_prompt(lessons[0].id)
    assert quiz.question == "What does lesson 1 teach?"
    assert store.grade_quiz("generated-course-chat", "concept 1").correct
    with pytest.raises(ValueError, match="between 4 and 12 lessons"):
        store.create_course_curriculum(
            CourseDraft("Invalid", "", "en", "beginner", ())
        )
    store.close()


def test_course_request_detection_and_generated_course_validation() -> None:
    assert course_topic_from_request("می‌خوام دورهٔ راست رو بسازی") == "راست"
    assert course_topic_from_request("می‌خوام دورهٔ Python رو") == "Python"
    assert course_topic_from_request("من میخوام انگلیسی یاد بگیرم") == "انگلیسی"
    assert course_topic_from_request("I want to learn English") == "English"
    assert course_topic_from_request("Explain what a course is") is None

    data = {
        "title": "Python basics",
        "description": "Start learning Python.",
        "lessons": [
            {
                "title": f"Lesson {index}",
                "objectives": ["Explain the concept", "Use the concept"],
                "content": "A concise lesson.",
                "estimated_minutes": 10,
                "code_example": f"print({index})",
                "quiz": {
                    "question": "What is the answer?",
                    "accepted_answers": ["42"],
                    "hint": "Review the example.",
                },
            }
            for index in range(4)
        ],
    }
    draft = parse_course(json.dumps(data), language="en", difficulty="beginner")
    assert len(draft.lessons) == 4
    assert draft.lessons[0].quiz.accepted_answers == ("42",)
    data["lessons"][0]["estimated_minutes"] = 60
    with pytest.raises(ValueError, match="5 to 15 minutes"):
        parse_course(json.dumps(data), language="en", difficulty="beginner")


def test_tokenharbor_preset_configures_its_base_url_and_key_environment(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._configure_provider()
            await pilot.pause()
            preset = app.screen.query_one("#provider-preset")
            preset.value = "tokenharbor"
            await pilot.pause()
            assert app.screen.query_one("#provider-base-url").value == "https://tokenharbor.ai/v1"

    asyncio.run(run())
    app.learning.close()


def test_course_builder_falls_back_when_provider_rejects_json_format() -> None:
    payload = {
        "title": "Python basics",
        "description": "A first course.",
        "lessons": [
            {
                "title": f"Lesson {index}",
                "objectives": ["Explain one idea", "Use one idea"],
                "content": "Short lesson content.",
                "estimated_minutes": 10,
                "code_example": f"print({index})",
                "packages": [],
                "quiz": {
                    "question": "What is the answer?",
                    "accepted_answers": ["42"],
                    "hint": "Review the example.",
                },
            }
            for index in range(4)
        ],
    }

    async def run() -> None:
        call_count = 0

        def handler(request: httpx.Request) -> httpx.Response:
            nonlocal call_count
            call_count += 1
            body = json.loads(request.content)
            if call_count == 1:
                assert "response_format" in body
                return httpx.Response(422, json={"error": {"message": "unsupported format"}})
            assert "response_format" not in body
            return httpx.Response(
                200,
                json={"choices": [{"message": {"content": json.dumps(payload)}}]},
            )

        course = await generate_course(
            "https://tokenharbor.ai/v1",
            "test-key",
            "test-model",
            "Python",
            "en",
            "beginner",
            transport=httpx.MockTransport(handler),
        )
        assert call_count == 2
        assert len(course.lessons) == 4

    asyncio.run(run())


def test_course_builder_requests_json_and_validates_provider_response() -> None:
    payload = {
        "title": "Python basics",
        "description": "A first course.",
        "lessons": [
            {
                "title": f"Lesson {index}",
                "objectives": ["Explain one idea", "Use one idea"],
                "content": "Short lesson content.",
                "estimated_minutes": 10,
                "code_example": f"print({index})",
                "quiz": {
                    "question": "What is the answer?",
                    "accepted_answers": ["42"],
                    "hint": "Review the example.",
                },
            }
            for index in range(4)
        ],
    }

    async def run() -> None:
        def handler(request: httpx.Request) -> httpx.Response:
            assert request.url.path == "/v1/chat/completions"
            assert request.headers["Authorization"] == "Bearer test-key"
            body = json.loads(request.content)
            assert body["response_format"] == {"type": "json_object"}
            assert "5-15 minutes" in body["messages"][1]["content"]
            return httpx.Response(
                200,
                json={
                    "choices": [
                        {"message": {"content": json.dumps(payload)}},
                    ]
                },
            )

        course = await generate_course(
            "https://provider.test/v1",
            "test-key",
            "test-model",
            "Python",
            "en",
            "beginner",
            transport=httpx.MockTransport(handler),
        )
        assert course.title == "Python basics"
        assert len(course.lessons) == 4

    asyncio.run(run())


def test_ai_course_request_builds_persisted_curriculum_and_opens_workspace(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp
    from fanger.ui.learning_workspace import LearningWorkspace
    from fanger.ui.prompt_input import PromptSubmitted

    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )
    app.session.agent = "tutor"
    monkeypatch.setattr(app, "_provider_configured", lambda: True)
    monkeypatch.setattr(app, "_provider_api_key", lambda profile=None: "test-key")

    async def fake_generate(*args: object, **kwargs: object) -> CourseDraft:
        return _sample_course_draft()

    monkeypatch.setattr(app_module, "generate_course", fake_generate)

    async def run() -> None:
        async with app.run_test() as pilot:
            await app.on_prompt_submitted(PromptSubmitted("می‌خوام دورهٔ Python رو"))
            await pilot.pause()
            assert isinstance(app.screen, LearningWorkspace)
            course = learning.get_course(app.session.course_id or "")
            lessons = learning.lessons(course.id)
            assert course.title == "Python from zero"
            assert len(lessons) == 4
            assert app.session.agent == "tutor"
            assert app.session.lesson_id == lessons[0].id
            assert app.screen.query_one("#learning-content").is_attached
            assert app.screen.query_one("#learning-code").text == "print(1)"
            assert app.screen.query_one("#learning-packages").value == "rich"
            await pilot.click("#learning-run")
            for _ in range(20):
                await pilot.pause(0.05)
                if "print(1)" not in str(app.screen.query_one("#learning-output").render()):
                    break
            assert "1" in str(app.screen.query_one("#learning-output").render())
            app.screen.query_one("#learning-packages").value = "requests"
            await pilot.click("#learning-install")
            await pilot.pause()
            assert app.screen.query_one("#package-approve").is_attached
            await pilot.click("#package-cancel")
            await pilot.pause()
            assert "cancelled" in str(app.screen.query_one("#learning-output").render())
            await pilot.click("#learning-quiz")
            await pilot.pause()
            await pilot.click("#modal-input")
            await pilot.press(*list("concept 1"), "enter")
            await pilot.pause()
            assert learning.progress(lessons[0].id).status == "completed"
            assert isinstance(app.screen, LearningWorkspace)

    asyncio.run(run())
    learning.close()


def test_python_lab_executes_without_project_files_or_network(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.paths

    monkeypatch.setattr(fanger.paths, "data_dir", lambda: tmp_path / "private-data")
    private_file = tmp_path / "project-secret.txt"
    private_file.write_text("must not be visible", encoding="utf-8")
    code = (
        "print('output:', 6 * 7)\n"
        f"try:\n    open({str(private_file)!r}).read()\n"
        "except OSError:\n    print('project access blocked')\n"
        "import socket\n"
        "try:\n    socket.create_connection(('1.1.1.1', 80), timeout=1)\n"
        "except OSError:\n    print('network blocked')\n"
    )

    output = asyncio.run(run_python(code, course_id="course-test"))

    assert "output: 42" in output
    assert "project access blocked" in output
    assert "network blocked" in output
    assert "must not be visible" not in output
    with pytest.raises(ValueError, match="Package names"):
        asyncio.run(install_python_packages(["--index-url=bad"], course_id="course-test"))


def test_tutor_session_restarts_reset_state_and_completed_stage_reactivates(
    tmp_path: Path,
) -> None:
    store = LearningStore(tmp_path / "learning.sqlite3")
    course = store.create_course("State transitions")
    first = store.create_lesson(course.id, "First")
    second = store.create_lesson(course.id, "Second")
    store.start_tutor_session("reused-session", course.id, first.id)
    store.advance_tutor_stage("reused-session", "example")
    with store.connection:
        store.connection.execute(
            """UPDATE tutor_sessions
               SET current_concept = 'old concept', current_exercise = 'old exercise',
                   awaiting_evaluation = 1
               WHERE conversation_id = 'reused-session'"""
        )

    restarted = store.start_tutor_session("reused-session", course.id, second.id)
    assert restarted.lesson_id == second.id
    assert restarted.teaching_stage == "explanation"
    assert restarted.current_concept == ""
    assert restarted.current_exercise == ""
    assert not restarted.awaiting_evaluation

    for stage in (
        "example",
        "understanding_check",
        "exercise",
        "evaluation",
        "reinforcement",
        "completed",
    ):
        state = store.advance_tutor_stage("reused-session", stage)
    assert state.status == "completed"
    state = store.advance_tutor_stage("reused-session", "explanation")
    assert state.status == "active"
    store.close()


def test_tutor_quiz_hides_separate_answer_key_and_records_attempts(tmp_path: Path) -> None:
    store = LearningStore(tmp_path / "learning.sqlite3")
    course = store.create_course("Testing")
    lesson = store.create_lesson(course.id, "Assertions")
    store.start_tutor_session("quiz-session", course.id, lesson.id)
    store.save_quiz(
        lesson.id,
        "What does this assertion check?",
        ["value equals 3", "value == 3"],
        hint="Compare the expected and actual values.",
    )

    prompt = store.quiz_prompt(lesson.id)
    assert prompt.question == "What does this assertion check?"
    assert not hasattr(prompt, "accepted_answers")
    incorrect = store.grade_quiz("quiz-session", "it checks nothing")
    correct = store.grade_quiz("quiz-session", "VALUE == 3")
    assert not incorrect.correct
    assert incorrect.hint == "Compare the expected and actual values."
    assert correct.correct
    assert (
        store.connection.execute("SELECT COUNT(*) FROM quiz_attempts").fetchone()[0]
        == 2
    )
    store.close()


def test_learning_store_migrates_existing_version_one_database(tmp_path: Path) -> None:
    path = tmp_path / "learning.sqlite3"
    store = LearningStore(path)
    course = store.create_course("Existing course")
    with store.connection:
        store.connection.execute("DROP TABLE study_days")
        store.connection.execute("DROP TABLE tutor_settings")
        store.connection.execute("ALTER TABLE lessons DROP COLUMN packages_json")
        store.connection.execute("ALTER TABLE lessons DROP COLUMN code_example")
        store.connection.execute("ALTER TABLE lessons DROP COLUMN estimated_minutes")
        store.connection.execute("DROP TABLE quiz_attempts")
        store.connection.execute("DROP TABLE lesson_quizzes")
        store.connection.execute("PRAGMA user_version = 1")
    store.close()

    migrated = LearningStore(path)
    assert migrated.get_course(course.id).title == "Existing course"
    assert migrated.connection.execute("PRAGMA user_version").fetchone()[0] == 5
    assert migrated.connection.execute(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'lesson_quizzes'"
    ).fetchone()
    migrated.close()


def test_tutor_study_budget_streak_and_course_estimate(tmp_path: Path) -> None:
    store = LearningStore(tmp_path / "learning.sqlite3")
    course = store.create_course("Learning foundations")
    first = store.create_lesson(course.id, "First", estimated_minutes=15)
    store.create_lesson(course.id, "Second", estimated_minutes=35)
    store.record_assessment(first.id, 0.9)
    assert store.course_estimate(course.id).total_lessons == 2
    assert store.course_estimate(course.id).completed_lessons == 1
    assert store.course_estimate(course.id).remaining_minutes == 35

    today = date(2026, 12, 13)
    store.set_daily_budget(50)
    store.record_study_minutes(20, study_date=today - timedelta(days=2))
    store.record_study_minutes(25, study_date=today - timedelta(days=1))
    summary = store.record_study_minutes(15, study_date=today)
    assert summary.today == today.isoformat()
    assert summary.minutes_today == 15
    assert summary.daily_budget_minutes == 50
    assert summary.streak_days == 3
    assert summary.total_minutes == 60
    assert store.study_summary(today=today + timedelta(days=1)).streak_days == 3
    with pytest.raises(ValueError, match="between 1 and 1440"):
        store.set_daily_budget(0)
    with pytest.raises(ValueError, match="1440 minutes per day"):
        store.record_study_minutes(1426, study_date=today)
    store.close()


def test_tutor_progress_export_excludes_private_quiz_answers_and_never_overwrites(
    tmp_path: Path,
) -> None:
    store = LearningStore(tmp_path / "learning.sqlite3")
    course = store.create_course("Private answer export")
    lesson = store.create_lesson(course.id, "Answer isolation", content="Public lesson material")
    store.start_tutor_session("export-session", course.id, lesson.id)
    store.save_quiz(
        lesson.id,
        "Which answer is accepted?",
        ["secret answer"],
        hint="Review the lesson.",
    )
    store.record_study_minutes(12, study_date=date(2026, 12, 13))

    export_path = tmp_path / "exports" / "progress.json"
    written = store.write_export(export_path)
    payload = written.read_text(encoding="utf-8")
    data = json.loads(payload)
    assert "secret answer" not in payload
    assert data["daily_budget_minutes"] == 30
    assert data["study_days"] == [{"study_date": "2026-12-13", "minutes": 12}]
    assert data["courses"][0]["lessons"][0]["quiz"] == {
        "question": "Which answer is accepted?",
        "hint": "Review the lesson.",
    }
    with pytest.raises(FileExistsError):
        store.write_export(export_path)
    assert export_path.read_text(encoding="utf-8") == payload
    store.close()


def test_tutor_study_commands_record_budget_plan_and_export(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    learning = LearningStore(tmp_path / "learning.sqlite3")
    course = learning.create_course("Command integration")
    lesson = learning.create_lesson(course.id, "Daily practice", estimated_minutes=25)
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )
    export_path = tmp_path / "exports" / "from-command.json"

    async def run() -> None:
        async with app.run_test():
            app.session.agent = "tutor"
            app.session.course_id = course.id
            app.session.lesson_id = lesson.id
            app._run_slash("budget", "45")
            app._run_slash("study", "20")
            app._run_slash("plan", "")
            app._run_slash("export", str(export_path))
            assert learning.daily_budget() == 45
            assert learning.study_summary().minutes_today == 20
            assert json.loads(export_path.read_text(encoding="utf-8"))["courses"]

    asyncio.run(run())
    learning.close()


def test_tutor_quiz_ui_grades_without_adding_answer_to_chat_history(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    learning = LearningStore(tmp_path / "learning.sqlite3")
    course = learning.create_course("Testing")
    lesson = learning.create_lesson(course.id, "Assertions")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )
    app.session.agent = "tutor"
    app.session.course_id = course.id
    app.session.lesson_id = lesson.id
    learning.start_tutor_session(app.session.id, course.id, lesson.id)

    async def run() -> None:
        async with app.run_test() as pilot:
            app._quiz_command("new What does the assertion check? => value equals 3")
            app._quiz_command("")
            await pilot.pause()
            await pilot.click("#modal-input")
            await pilot.press(*list("value equals 3"), "enter")
            await pilot.pause()
            assert learning.connection.execute(
                "SELECT correct FROM quiz_attempts"
            ).fetchone()[0] == 1
            assert learning.progress(lesson.id).status == "completed"
            assert all("value equals 3" not in item.content for item in app.session.messages)

    asyncio.run(run())
    learning.close()


def test_config_roundtrip(tmp_path: Path) -> None:
    path = tmp_path / "config.toml"
    config = FangerConfig()
    config.models = ["model-a", "model-b"]
    config.ui.default_agent = "tutor"
    config.save(path)
    restored = FangerConfig.load(path)
    assert restored.models == ["model-a", "model-b"]
    assert restored.ui.default_agent == "tutor"


def test_default_provider_uses_freemodel_environment_and_auto_tools() -> None:
    config = FangerConfig()
    assert config.active_provider == "freemodel"
    assert config.provider.base_url == "https://freemodel.in/v1"
    assert config.provider.api_key_env == ""
    assert config.provider.timeout == 120
    assert config.provider.supports_tools == "auto"
    assert config.provider.default_model == ""


def test_proxychains_detection_prevents_double_http_proxy(monkeypatch: pytest.MonkeyPatch) -> None:
    from fanger.agent.provider import running_under_proxychains

    monkeypatch.delenv("LD_PRELOAD", raising=False)
    monkeypatch.delenv("PROXYCHAINS_CONF_FILE", raising=False)
    assert not running_under_proxychains()

    monkeypatch.setenv("LD_PRELOAD", "/usr/lib/libproxychains4.so")
    assert running_under_proxychains()

    monkeypatch.delenv("LD_PRELOAD", raising=False)
    monkeypatch.setenv("PROXYCHAINS_CONF_FILE", "/etc/proxychains.conf")
    assert running_under_proxychains()


def test_provider_url_validation_allows_loopback_http_only() -> None:
    assert validate_provider_url("http://localhost:11434/v1/") == "http://localhost:11434/v1"
    assert validate_provider_url("https://api.example.test/v1") == "https://api.example.test/v1"
    assert validate_provider_url("http://api.example.test/v1") == "http://api.example.test/v1"
    with pytest.raises(ValueError, match="without credentials"):
        validate_provider_url("https://user:pass@example.test/v1")


def test_provider_marketplace_catalog_filters_and_tab_navigation(tmp_path: Path) -> None:
    from textual.widgets import Input, OptionList
    from fanger.app import FangerApp
    from fanger.ui.provider_marketplace import filter_providers, find_provider

    assert find_provider("ollama") is not None
    assert find_provider("groq").base_url == "https://api.groq.com/openai/v1"
    assert all(item.access == "local" for item in filter_providers("", "local"))

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._open_provider_marketplace()
            await pilot.pause()
            search = app.screen.query_one("#marketplace-search", Input)
            options = app.screen.query_one("#marketplace-list", OptionList)
            assert search.has_focus
            await pilot.press("tab")
            await pilot.pause()
            assert app.screen.focused is options

    asyncio.run(run())


def test_provider_marketplace_connect_prefills_existing_setup(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._provider_marketplace_selected("groq")
            await pilot.pause()
            assert app.screen.query_one("#provider-name").value == "Groq"
            assert app.screen.query_one("#provider-base-url").value == "https://api.groq.com/openai/v1"

    asyncio.run(run())


def test_provider_marketplace_uses_new_profile_for_an_existing_provider(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    profile = ProviderProfile(
        base_url="https://api.groq.com/openai/v1",
        preset="custom",
    )
    config = FangerConfig(
        provider=profile,
        providers={"Groq": profile},
        active_provider="Groq",
    )
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._provider_marketplace_selected("groq")
            await pilot.pause()
            assert app.screen.query_one("#provider-name").value == "Groq-2"

    asyncio.run(run())


def test_provider_marketplace_add_custom_saves_key_base_and_model(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp
    from fanger.ui.selection import SelectionPalette

    async def fake_probe(base_url: str, api_key: str, timeout: int) -> ProviderProbe:
        assert base_url == "https://custom.example.test/v1"
        assert api_key == "custom-test-key"
        assert timeout == 60
        return ProviderProbe(("custom-model",), True)

    monkeypatch.setattr(app_module, "probe_provider", fake_probe)
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.credentials = CredentialStore(tmp_path / "credentials.toml")

    async def run() -> None:
        async with app.run_test() as pilot:
            app._open_provider_marketplace()
            await pilot.pause()
            await pilot.click("#marketplace-add-custom")
            await pilot.pause()
            setup = app.screen
            setup.query_one("#provider-name").value = "custom-backup"
            setup.query_one("#provider-base-url").value = "https://custom.example.test/v1"
            setup.query_one("#provider-api-key").value = "custom-test-key"
            setup._submit("save")
            for _ in range(20):
                await pilot.pause()
                if isinstance(app.screen, SelectionPalette):
                    break
            assert isinstance(app.screen, SelectionPalette)
            await pilot.press("enter")
            for _ in range(20):
                await pilot.pause()
                if app.config.active_provider == "custom-backup":
                    break
            assert app.config.active_provider == "custom-backup"
            assert app.config.provider.base_url == "https://custom.example.test/v1"
            assert app.config.provider.default_model == "custom-model"
            assert app.credentials.get("custom-backup") == "custom-test-key"

    asyncio.run(run())


def test_chat_automatically_fails_over_to_another_provider_profile(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    primary = ProviderProfile(
        base_url="https://primary.example.test/v1",
        default_model="primary-model",
        preset="custom",
    )
    backup = ProviderProfile(
        base_url="https://backup.example.test/v1",
        default_model="backup-model",
        preset="custom",
    )
    config = FangerConfig(
        provider=primary,
        providers={"primary": primary, "backup": backup},
        active_provider="primary",
    )
    attempts: list[tuple[str, str, str, int]] = []

    async def failing_then_successful_stream(
        base_url: str,
        api_key: str,
        model: str,
        messages: list[dict[str, object]],
        timeout: int,
        **kwargs: object,
    ):
        del messages
        attempts.append((base_url, api_key, model, int(kwargs["retries"])))
        if base_url == primary.base_url:
            request = httpx.Request("POST", base_url + "/chat/completions")
            response = httpx.Response(429, request=request)
            raise httpx.HTTPStatusError("quota exhausted", request=request, response=response)
        yield ProviderEvent("text", text="Backup provider replied.")
        yield ProviderEvent("done")

    monkeypatch.setattr(app_module, "stream_events", failing_then_successful_stream)
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.credentials = CredentialStore(tmp_path / "credentials.toml")
    app.credentials.set("primary", "primary-key")
    app.credentials.set("backup", "backup-key")
    app.demo = False

    async def run() -> None:
        async with app.run_test():
            await app._send_prompt("Test automatic failover")
            assert app.run_task is not None
            await app.run_task
            assert app.session.messages[-1].content == "Backup provider replied."
            assert app.config.active_provider == "backup"
            assert app.session.model == "backup-model"

    asyncio.run(run())
    assert attempts == [
        (primary.base_url, "primary-key", "primary-model", 0),
        (backup.base_url, "backup-key", "backup-model", 0),
    ]


def test_chat_does_not_fail_over_after_partial_provider_response(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    primary = ProviderProfile(
        base_url="https://primary.example.test/v1",
        default_model="primary-model",
        preset="custom",
    )
    backup = ProviderProfile(
        base_url="https://backup.example.test/v1",
        default_model="backup-model",
        preset="custom",
    )
    config = FangerConfig(
        provider=primary,
        providers={"primary": primary, "backup": backup},
        active_provider="primary",
    )
    attempted_urls: list[str] = []

    async def partial_then_failure(
        base_url: str,
        api_key: str,
        model: str,
        messages: list[dict[str, object]],
        timeout: int,
        **kwargs: object,
    ):
        del api_key, model, messages, timeout, kwargs
        attempted_urls.append(base_url)
        yield ProviderEvent("text", text="Partial response.")
        request = httpx.Request("POST", base_url + "/chat/completions")
        response = httpx.Response(502, request=request)
        raise httpx.HTTPStatusError("provider disconnected", request=request, response=response)

    monkeypatch.setattr(app_module, "stream_events", partial_then_failure)
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.credentials = CredentialStore(tmp_path / "credentials.toml")
    app.credentials.set("primary", "primary-key")
    app.credentials.set("backup", "backup-key")
    app.demo = False

    async def run() -> None:
        async with app.run_test():
            await app._send_prompt("Test partial response handling")
            assert app.run_task is not None
            await app.run_task
            assert "Partial response." in app.session.messages[-1].content
            assert "Request failed" in app.session.messages[-1].content
            assert app.config.active_provider == "primary"

    asyncio.run(run())
    assert attempted_urls == [primary.base_url]


def test_tutor_course_generation_fails_over_to_another_provider(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    primary = ProviderProfile(
        base_url="https://primary.example.test/v1",
        default_model="primary-model",
        preset="custom",
    )
    backup = ProviderProfile(
        base_url="https://backup.example.test/v1",
        default_model="backup-model",
        preset="custom",
    )
    config = FangerConfig(
        provider=primary,
        providers={"primary": primary, "backup": backup},
        active_provider="primary",
    )
    attempted_urls: list[str] = []

    async def failing_then_successful_course(
        base_url: str,
        api_key: str,
        model: str,
        topic: str,
        language: str,
        difficulty: str,
        timeout: int,
    ) -> CourseDraft:
        del api_key, model, topic, language, difficulty, timeout
        attempted_urls.append(base_url)
        if base_url == primary.base_url:
            request = httpx.Request("POST", base_url + "/chat/completions")
            response = httpx.Response(429, request=request)
            raise httpx.HTTPStatusError("quota exhausted", request=request, response=response)
        return _sample_course_draft()

    monkeypatch.setattr(app_module, "generate_course", failing_then_successful_course)
    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )
    app.credentials = CredentialStore(tmp_path / "credentials.toml")
    app.credentials.set("primary", "primary-key")
    app.credentials.set("backup", "backup-key")
    monkeypatch.setattr(app, "_open_learning_workspace", lambda *args, **kwargs: None)

    async def run() -> None:
        async with app.run_test():
            app.session.agent = "tutor"
            await app._generate_course_from_topic("Python")
            assert app.config.active_provider == "backup"
            assert app.session.model == "backup-model"
            assert learning.courses()[0].title == "Python from zero"

    asyncio.run(run())
    assert attempted_urls == [primary.base_url, backup.base_url]
    learning.close()


def test_provider_setup_uses_environment_key_and_selects_model(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp
    from fanger.ui.selection import SelectionPalette

    calls: list[tuple[str, str]] = []

    async def fake_probe(base_url: str, api_key: str, timeout: int) -> ProviderProbe:
        calls.append((base_url, api_key))
        return ProviderProbe(("model-a", "model-b"), True)

    monkeypatch.setattr(app_module, "probe_provider", fake_probe)
    monkeypatch.setenv("FANGER_OLLAMA_KEY", "unit-test-provider-value")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.credentials = CredentialStore(tmp_path / "credentials.toml")

    async def run() -> None:
        async with app.run_test() as pilot:
            app._configure_provider()
            await pilot.pause()
            preset = app.screen.query_one("#provider-preset")
            preset.value = "ollama"
            await pilot.pause()
            name = app.screen.query_one("#provider-name")
            name.value = "ollama"
            base_url = app.screen.query_one("#provider-base-url")
            base_url.value = "http://127.0.0.1:11434/v1"
            key_input = app.screen.query_one("#provider-api-key")
            key_input.value = "unit-test-provider-value"
            name.value = "ollama"
            base_url.value = "http://127.0.0.1:11434/v1"
            model_input = app.screen.query_one("#provider-model-input")
            model_input.value = "model-b"
            app.screen._submit("save")
            for _ in range(20):
                await pilot.pause()
                if app.config.active_provider == "ollama":
                    break
            assert app.config.active_provider == "ollama"
            assert app.session.model == "model-b"
            assert app.config.provider.base_url == "http://127.0.0.1:11434/v1"
            assert app.config.provider.supports_tools == "auto"
            assert app.config.provider.detected_tools is True
            assert app.demo is False
    asyncio.run(run())
    assert calls == [("http://127.0.0.1:11434/v1", "unit-test-provider-value")]
    assert app._provider_api_key() == "unit-test-provider-value"
    assert not (tmp_path / "credentials.json").exists()
    saved_config = tmp_path / "configured.toml"
    app.config.save(saved_config)
    saved_text = saved_config.read_text(encoding="utf-8")
    assert "unit-test-provider-value" not in saved_text
    assert 'api_key_env = ""' in saved_text


def test_provider_setup_mounts_with_custom_preset(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    profile = ProviderProfile(
        base_url="https://custom.example.test/v1",
        preset="custom",
    )
    config = FangerConfig(
        provider=profile,
        providers={"custom-profile": profile},
        active_provider="custom-profile",
    )
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._configure_provider()
            await pilot.pause()
            preset = app.screen.query_one("#provider-preset")
            assert preset.value == "custom"

    asyncio.run(run())


def test_provider_profile_config_migrates_legacy_and_roundtrips(tmp_path: Path) -> None:
    legacy = tmp_path / "legacy.toml"
    legacy.write_text(
        '[provider]\nbase_url = "http://localhost:9000/v1"\n'
        'api_key_env = "LOCAL_KEY"\ndefault_model = "legacy-model"\n',
        encoding="utf-8",
    )
    migrated = FangerConfig.load(legacy)
    assert migrated.active_provider == "default"
    assert migrated.provider.default_model == "legacy-model"
    backups = list(tmp_path.glob("legacy.toml.v1-*.bak"))
    assert len(backups) == 1

    migrated.providers["local"] = type(migrated.provider)(
        base_url="http://localhost:8000/v1",
        api_key_env="LOCAL_KEY",
        default_model="local-model",
        models=["local-model", "local-fast"],
        supports_tools="on",
    )
    migrated.select_provider("local")
    migrated.save(legacy)
    restored = FangerConfig.load(legacy)
    assert restored.active_provider == "local"
    assert restored.provider.models == ["local-model", "local-fast"]
    assert restored.provider.supports_tools == "on"
    assert restored.provider.base_url == "http://localhost:8000/v1"


def test_provider_stream_assembles_tool_call_deltas_and_probes_models(monkeypatch: pytest.MonkeyPatch) -> None:
    requests = 0

    async def no_sleep(_: float) -> None:
        return None

    monkeypatch.setattr("fanger.agent.provider.asyncio.sleep", no_sleep)

    def handler(request: httpx.Request) -> httpx.Response:
        nonlocal requests
        requests += 1
        assert request.headers["Authorization"] == "Bearer x"
        if request.url.path.endswith("/models"):
            return httpx.Response(
                200,
                json={"data": [{"id": "model-a", "supports_tools": True}]},
            )
        if requests == 1:
            return httpx.Response(429, headers={"Retry-After": "0"})
        first = {
            "choices": [
                {
                    "delta": {
                        "content": "checking ",
                        "tool_calls": [
                            {
                                "index": 0,
                                "id": "call_1",
                                "function": {"name": "read_file", "arguments": '{"path":'},
                            }
                        ],
                    }
                }
            ]
        }
        second = {
            "choices": [
                {
                    "delta": {
                        "tool_calls": [
                            {
                                "index": 0,
                                "function": {"arguments": '"README.md"}'},
                            }
                        ]
                    },
                    "finish_reason": "tool_calls",
                }
            ]
        }
        body = (
            f"data: {json.dumps(first)}\n\n"
            f"data: {json.dumps(second)}\n\n"
            f"data: {json.dumps({'choices': [], 'usage': {'prompt_tokens': 12, 'completion_tokens': 3, 'total_tokens': 15}})}\n\n"
            "data: [DONE]\n\n"
        )
        if request.url.path.endswith("/chat/completions"):
            assert request.read()
            payload = json.loads(request.content)
            assert payload["stream_options"] == {"include_usage": True}
        return httpx.Response(200, text=body)

    transport = httpx.MockTransport(handler)

    async def run() -> None:
        events = [
            event
            async for event in stream_events(
                "http://localhost/v1",
                "x",
                "model-a",
                [{"role": "user", "content": "inspect"}],
                tools=[{"type": "function"}],
                transport=transport,
            )
        ]
        assert [event.kind for event in events] == ["text", "tool_call", "done"]
        assert events[0].text == "checking "
        assert events[1].tool_call is not None
        assert json.loads(events[1].tool_call.arguments) == {"path": "README.md"}
        assert events[2].finish_reason == "tool_calls"
        assert events[2].usage == {
            "prompt_tokens": 12,
            "completion_tokens": 3,
            "total_tokens": 15,
        }
        result = await probe_provider("http://localhost/v1", "x", transport=transport)
        assert result.models == ("model-a",)
        assert result.supports_tools is True

    asyncio.run(run())
    assert requests == 3


def test_local_provider_probe_omits_auth_header_when_key_is_empty() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        assert "Authorization" not in request.headers
        return httpx.Response(200, json={"data": [{"id": "local-model"}]})

    async def run() -> None:
        result = await probe_provider(
            "http://localhost:11434/v1",
            "",
            transport=httpx.MockTransport(handler),
        )
        assert result.models == ("local-model",)

    asyncio.run(run())


def test_textual_pilot_boot_palette_mode_theme_and_narrow_render(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    async def run(size: tuple[int, int]) -> None:
        config = FangerConfig()
        store = SessionStore(tmp_path / f"sessions-{size[0]}")
        app = FangerApp(
            tmp_path,
            config=config,
            session_store=store,
            learning_store=LearningStore(tmp_path / f"learning-{size[0]}.sqlite3"),
        )
        async with app.run_test(size=size) as pilot:
            await pilot.pause()
            assert app.query_one("#home")
            await pilot.press("tab")
            assert app.mode == "plan"
            await pilot.press("ctrl+p")
            await pilot.pause()
            assert app.screen.__class__.__name__ == "CommandPalette"
            await pilot.press("escape")
            await pilot.pause()
            await pilot.click("#prompt")
            await pilot.press(*list("/theme nord"), "enter")
            await pilot.pause()
            assert app.active_theme == "nord"
            await pilot.click("#prompt")
            await pilot.press(*list("hello"), "enter")
            await pilot.pause(0.35)
            assert [message.role for message in app.session.messages] == ["user", "assistant"]
            assert app.session.messages[-1].content

    asyncio.run(run((80, 24)))
    asyncio.run(run((48, 16)))


def test_chat_messages_remain_visible_after_multiple_turns(tmp_path: Path) -> None:
    from fanger.app import FangerApp
    from textual.containers import VerticalScroll
    from textual.widgets import Markdown

    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )

    async def run() -> None:
        async with app.run_test(size=(80, 24)) as pilot:
            for index in range(4):
                await app._send_prompt(f"question {index}")
                assert app.run_task is not None
                await app.run_task
                await pilot.pause(0.05)

            panel = app.query_one("#messages", VerticalScroll)
            last_message = panel.children[-1]
            markdown = last_message.query_one(Markdown)
            assert len(app.session.messages) == 8
            assert app.session.messages[-1].content
            assert markdown.size.height > 0
            assert last_message.region.y < panel.region.bottom
            assert last_message.region.bottom > panel.region.y

    asyncio.run(run())
    learning.close()


def test_slash_completion_and_reverse_history_search(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    app.prompt_history = ["first prompt", "newer prompt", "/theme nord"]
    app.history_index = len(app.prompt_history)

    async def run() -> None:
        async with app.run_test() as pilot:
            await pilot.click("#prompt")
            editor = app.query_one("#prompt", PromptInput)
            editor.text = "unsent draft"
            await pilot.press("up")
            assert editor.text == "/theme nord"
            await pilot.press("up")
            assert editor.text == "newer prompt"
            await pilot.press("down")
            await pilot.press("down")
            assert editor.text == "unsent draft"
            editor.text = ""
            await pilot.press(*list("/r"))
            await pilot.pause()
            assert app.slash_candidates["prompt"] == ["/review", "/review-ui"]
            await pilot.press("down")
            assert app.slash_selection["prompt"] == 1
            await pilot.press("tab")
            assert app.query_one("#prompt", PromptInput).text == "/review-ui "

            await pilot.press("ctrl+r")
            await pilot.pause()
            await pilot.press(*list("nord"), "enter")
            await pilot.pause()
            await pilot.press("enter")
            await pilot.pause()
            assert app.query_one("#prompt", PromptInput).text == "/theme nord"

    asyncio.run(run())


def test_tool_proposal_rejection_and_approval_in_textual_ui(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    root = tmp_path / "project"
    root.mkdir()
    target = root / "example.txt"
    target.write_text("before\n", encoding="utf-8")
    app = FangerApp(
        root,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    executor = ToolExecutor(root)
    proposal = executor.prepare(
        "propose_write",
        json.dumps({"path": "example.txt", "content": "after\n"}),
        "build",
    )
    assert not isinstance(proposal, str)

    async def run() -> None:
        async with app.run_test() as pilot:
            rejected = asyncio.create_task(app._approve_tool(executor, proposal))
            await pilot.pause()
            await pilot.click("#reject")
            assert "Rejected" in await rejected
            assert target.read_text(encoding="utf-8") == "before\n"

            approved = asyncio.create_task(app._approve_tool(executor, proposal))
            await pilot.pause()
            await pilot.click("#allow")
            assert "Approved" in await approved
            assert target.read_text(encoding="utf-8") == "after\n"
            assert app.edit_history.paths == [str(target)]

    asyncio.run(run())


def test_build_agent_stream_runs_approved_tool_and_continues(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    root = tmp_path / "project"
    root.mkdir()
    target = root / "created.txt"
    monkeypatch.setenv("FANGER_TEST_KEY", "x")
    config = FangerConfig()
    config.provider.api_key_env = "FANGER_TEST_KEY"
    app = FangerApp(
        root,
        config=config,
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    calls = 0

    async def fake_stream(*args: object, **kwargs: object):
        nonlocal calls
        calls += 1
        if calls == 1:
            yield ProviderEvent(
                "tool_call",
                tool_call=ToolCall(
                    "call_1",
                    "propose_write",
                    json.dumps({"path": "created.txt", "content": "approved\n"}),
                ),
            )
        else:
            yield ProviderEvent("text", text="The approved file is ready.")
        yield ProviderEvent("done", finish_reason="stop")

    monkeypatch.setattr(app_module, "stream_events", fake_stream)

    async def run() -> None:
        async with app.run_test() as pilot:
            await app._send_prompt("Create the file")
            await pilot.pause()
            assert app.screen.__class__.__name__ == "PermissionDialog"
            await pilot.click("#allow")
            assert app.run_task is not None
            await app.run_task
            assert target.read_text(encoding="utf-8") == "approved\n"
            assert calls == 2
            assert any(item.role == "tool" for item in app.session.messages)
            assert app.session.messages[-1].content == "The approved file is ready."

    asyncio.run(run())


def test_course_slash_completion_opens_course_title_prompt(tmp_path: Path) -> None:
    from fanger.app import FangerApp, InputModal

    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            await pilot.click("#prompt")
            await pilot.press(*list("/course"))
            await pilot.pause()
            assert app.slash_candidates["prompt"][:2] == ["/course", "/courses"]
            await pilot.press("tab")
            assert app.query_one("#prompt", PromptInput).text == "/course "
            await pilot.press(*list("new"), "enter")
            await pilot.pause()
            assert isinstance(app.screen, InputModal)
            await pilot.press(*list("Python from zero"), "enter")
            await pilot.pause()
            assert learning.courses()[0].title == "Python from zero"
            assert app.session.agent == "tutor"

    asyncio.run(run())
    learning.close()


def test_thinking_command_toggles_animated_response_indicator(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    async def delayed_demo(*args: object, **kwargs: object):
        await asyncio.sleep(0.25)
        yield "A response"

    monkeypatch.setattr(app_module, "demo_respond", delayed_demo)
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test():
            await app._send_prompt("hello")
            indicator = app.query_one("#thinking-indicator")
            assert not indicator.has_class("hidden")
            app._run_slash("think", "")
            assert indicator.has_class("hidden")
            app._run_slash("think", "")
            assert not indicator.has_class("hidden")
            assert app.run_task is not None
            await app.run_task
            assert indicator.has_class("hidden")

    asyncio.run(run())


def test_cd_command_replaces_workspace_tree_and_starts_fresh_session(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp, InputModal
    from fanger.ui.file_tree import ProjectTree

    root = tmp_path / "old-project"
    target = tmp_path / "new-project"
    root.mkdir()
    target.mkdir()
    (target / "visible.txt").write_text("new workspace", encoding="utf-8")
    sessions = SessionStore(tmp_path / "sessions")
    app = FangerApp(
        root,
        config=FangerConfig(),
        session_store=sessions,
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    old_session_id = app.session.id

    async def run() -> None:
        async with app.run_test() as pilot:
            app._run_slash("cd", "")
            assert isinstance(app.screen, InputModal)
            await pilot.pause()
            await pilot.click("#modal-input")
            await pilot.press(*list(str(target)), "enter")
            await pilot.pause(0.25)
            assert app.project_root == target
            assert app.session.project_root == str(target)
            assert app.session.id != old_session_id
            assert app.query_one("#file-tree", ProjectTree).path == target
            assert old_session_id in {item.id for item in sessions.all(str(root))}
            assert not sessions.all(str(target))[0].messages

    asyncio.run(run())


def test_reported_provider_usage_is_accumulated_and_persisted(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import fanger.app as app_module
    from fanger.app import FangerApp

    async def fake_stream(*args: object, **kwargs: object):
        yield ProviderEvent("text", text="answer")
        yield ProviderEvent(
            "done",
            usage={"prompt_tokens": 23, "completion_tokens": 7, "total_tokens": 30},
        )

    monkeypatch.setattr(app_module, "stream_events", fake_stream)
    monkeypatch.setenv("FANGER_USAGE_TEST_KEY", "local-test-key")
    config = FangerConfig()
    config.provider.api_key_env = "FANGER_USAGE_TEST_KEY"
    sessions = SessionStore(tmp_path / "sessions")
    app = FangerApp(
        tmp_path,
        config=config,
        session_store=sessions,
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test():
            await app._send_prompt("count tokens")
            assert app.run_task is not None
            await app.run_task
            assert app.session.prompt_tokens == 23
            assert app.session.completion_tokens == 7
            assert app.session.usage_reported
            restored = sessions.load(app.session.id)
            assert restored.prompt_tokens == 23
            assert restored.completion_tokens == 7
            assert "23" in app.query_one("#status").render().plain
            assert "7" in app.query_one("#context-usage").render().plain

    asyncio.run(run())


def test_live_slash_completion_and_theme_preview(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            await pilot.click("#prompt")
            await pilot.press(*list("/th"))
            await pilot.pause()
            suggestion = app.query_one("#home-slash-suggestions")
            assert "/theme" in suggestion.render().plain
            await pilot.press("tab")
            assert app.query_one("#prompt").text == "/theme "
            assert app.mode == "build"

            app._open_theme_palette()
            await pilot.pause()
            await pilot.press(*list("nord"))
            await pilot.pause()
            assert app.theme == "nord"
            await pilot.press("enter")
            await pilot.pause()
            assert app.active_theme == "nord"

            app._open_theme_palette()
            await pilot.pause()
            await pilot.press(*list("dracula"))
            await pilot.pause()
            assert app.theme == "dracula"
            await pilot.press("escape")
            await pilot.pause()
            assert app.theme == "nord"
            assert app.active_theme == "nord"

    asyncio.run(run())


def test_slash_command_in_session_prompt_keeps_focus_and_does_not_toggle_mode(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            await app._send_prompt("start session")
            assert app.run_task is not None
            await app.run_task
            editor = app.query_one("#session-prompt", PromptInput)
            await pilot.click("#session-prompt")
            await pilot.press(*list("/help"))
            await pilot.pause()
            assert app.focused is editor
            await pilot.press("tab")
            assert editor.text == "/help "
            assert app.mode == "build"
            await pilot.press("enter")
            await pilot.pause()
            assert editor.text == ""
            assert app.mode == "build"

    asyncio.run(run())


def test_tutor_commands_persist_course_lesson_and_adaptive_progress(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            await pilot.pause()
            app._course_command("new Python basics")
            course_id = app.session.course_id
            assert course_id is not None
            app._lesson_command("new Variables")
            lesson_id = app.session.lesson_id
            assert lesson_id is not None
            assert app.session.agent == "tutor"
            assert "Lesson: Variables" in app._tutor_context()
            app._advance_stage("next")
            assert learning.tutor_session(app.session.id).teaching_stage == "example"
            app._record_assessment("0.8")
            assert learning.progress(lesson_id).mastery_score == pytest.approx(0.8)
            assert learning.progress(lesson_id).status == "completed"
            assert learning.get_course(course_id).title == "Python basics"

    asyncio.run(run())
    learning.close()


def test_tutor_outline_and_material_slash_commands(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    learning = LearningStore(tmp_path / "learning.sqlite3")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=learning,
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            await pilot.pause()
            app._run_slash("course", "outline Python basics :: Values | Functions")
            assert app.session.agent == "tutor"
            assert app.session.course_id
            assert app.session.lesson_id
            assert app.session.lesson_id == learning.lessons(app.session.course_id)[0].id
            app._run_slash(
                "lesson",
                "material Explain values | Assign names :: # Values\nA named value is useful.",
            )
            lesson = learning.get_lesson(app.session.lesson_id)
            assert lesson.objectives == ("Explain values", "Assign names")
            assert lesson.content == "# Values\nA named value is useful."

    asyncio.run(run())
    learning.close()


def test_lessons_command_lists_saved_courses_and_restores_each_tutor_chat(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    learning = LearningStore(tmp_path / "learning.sqlite3")
    course = learning.create_course("English")
    basics = learning.create_lesson(course.id, "Basics")
    phrases = learning.create_lesson(course.id, "Common phrases")
    sessions = SessionStore(tmp_path / "sessions")
    empty_tutor_session = Session(
        agent="tutor",
        project_root=str(tmp_path.resolve()),
        course_id=course.id,
        lesson_id=basics.id,
    )
    sessions.save(empty_tutor_session)
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=sessions,
        learning_store=learning,
    )
    app.session.messages.append(Message("user", "Build history stays separate"))
    sessions.save(app.session)

    async def choose_lesson(pilot, title: str) -> None:
        app._run_slash("lessons", "")
        await pilot.pause()
        await pilot.click("#selection-search")
        await pilot.press(*list(title), "enter")
        await pilot.pause(0.2)

    async def run() -> None:
        async with app.run_test() as pilot:
            await choose_lesson(pilot, "English / Basics")
            basics_session_id = app.session.id
            assert basics_session_id == empty_tutor_session.id
            assert app.session.agent == "tutor"
            assert app.session.lesson_id == basics.id
            assert not app.session.messages
            assert not app.query_one("#home").has_class("hidden")
            assert app.query_one("#session-view").has_class("hidden")
            app.session.messages.extend(
                [
                    Message("user", "Teach me greetings"),
                    Message("assistant", "Hello means سلام."),
                ]
            )
            sessions.save(app.session)

            await choose_lesson(pilot, "Common phrases")
            phrases_session_id = app.session.id
            assert phrases_session_id != basics_session_id
            assert app.session.lesson_id == phrases.id
            app.session.messages.append(Message("assistant", "How are you?"))
            sessions.save(app.session)

            await choose_lesson(pilot, "English / Basics")
            assert app.session.id == basics_session_id
            assert app.session.lesson_id == basics.id
            assert app.session.messages[-1].content == "Hello means سلام."
            assert len(
                [
                    item
                    for item in sessions.all()
                    if item.agent == "tutor" and item.course_id == course.id
                ]
            ) == 2

    asyncio.run(run())


def test_command_palette_tab_moves_focus_and_highlight_to_results(tmp_path: Path) -> None:
    from textual.widgets import Input, OptionList
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app.action_open_palette()
            await pilot.pause()
            search = app.screen.query_one("#palette-input", Input)
            search.focus()
            await pilot.press("tab")
            await pilot.pause()
            options = app.screen.query_one("#palette-options", OptionList)
            assert app.screen.focused is options
            if options.option_count > 1:
                assert options.highlighted == 1
            else:
                assert options.highlighted == 0

    asyncio.run(run())


def test_file_tree_creates_refreshes_and_opens_editable_files(tmp_path: Path) -> None:
    from textual.widgets import DirectoryTree, TextArea
    from fanger.app import FangerApp, FileViewerScreen

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            tree = app.query_one("#file-tree", DirectoryTree)
            tree.focus()
            await pilot.pause()
            app.action_new_project_file()
            await pilot.pause()
            await pilot.click("#modal-input")
            await pilot.press(*list("new-file.txt"), "enter")
            await pilot.pause(1.2)
            created = tmp_path / "new-file.txt"
            assert created.exists()

            app.push_screen(FileViewerScreen(created, "", editable=True))
            await pilot.pause()
            editor = app.screen.query_one("#file-content", TextArea)
            assert not editor.read_only
            editor.text = "editable from tree"
            app.action_save_file()
            await pilot.pause()
            assert created.read_text(encoding="utf-8") == "editable from tree"

    asyncio.run(run())


def test_project_tree_snapshot_prunes_virtualenv_and_ignores(tmp_path: Path) -> None:
    from fanger.ui.file_tree import ProjectTree

    (tmp_path / ".venv").mkdir()
    (tmp_path / ".venv" / "python").write_text("large dependency file", encoding="utf-8")
    (tmp_path / "visible.txt").write_text("source", encoding="utf-8")

    tree = ProjectTree(tmp_path)
    snapshot = tree._capture_snapshot()

    assert "visible.txt" in snapshot
    assert not any(".venv" in relative for relative in snapshot)


def test_project_tree_refreshes_for_external_file_changes(tmp_path: Path) -> None:
    from textual.widgets import DirectoryTree
    from fanger.app import FangerApp

    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            external = tmp_path / "external.txt"
            external.write_text("created outside", encoding="utf-8")
            tree = app.query_one("#file-tree", DirectoryTree)
            await tree._refresh_if_changed()
            assert "external.txt" in tree._snapshot

    asyncio.run(run())


def test_project_tree_snapshot_runs_off_event_loop(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    from fanger.ui.file_tree import ProjectTree

    tree = ProjectTree(tmp_path)
    loop_thread = threading.get_ident()
    scan_threads: list[int] = []

    def capture_snapshot() -> dict[str, tuple[int, int]]:
        scan_threads.append(threading.get_ident())
        return tree._snapshot

    monkeypatch.setattr(tree, "_capture_snapshot", capture_snapshot)
    asyncio.run(tree._refresh_if_changed())

    assert scan_threads
    assert scan_threads[0] != loop_thread


def test_python_module_help_option() -> None:
    result = subprocess.run(
        [sys.executable, "-m", "fanger", "--help"],
        cwd=Path(__file__).resolve().parents[1],
        capture_output=True,
        text=True,
        check=False,
        timeout=10,
    )

    assert result.returncode == 0
    assert "project root" in result.stdout


def test_non_build_agent_cannot_run_user_shell(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    root = tmp_path / "project"
    root.mkdir()
    marker = root / "should-not-exist"
    app = FangerApp(
        root,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )

    async def run() -> None:
        async with app.run_test():
            app.session.agent = "chat"
            await app._run_user_shell(f"touch {marker.name}")
            assert not marker.exists()

    asyncio.run(run())


def test_agent_switch_restores_separate_project_sessions(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    root = tmp_path / "project"
    root.mkdir()
    sessions = SessionStore(tmp_path / "sessions")
    app = FangerApp(
        root,
        config=FangerConfig(),
        session_store=sessions,
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
    )
    build_session = app.session
    build_session.messages.append(Message("user", "Build-only history"))
    sessions.save(build_session)

    async def run() -> None:
        async with app.run_test() as pilot:
            app._switch_agent("chat")
            await pilot.pause()
            chat_session_id = app.session.id
            assert app.session.agent == "chat"
            assert app.session.messages == []
            assert not app.query_one("#home").has_class("hidden")
            assert app.query_one("#session-view").has_class("hidden")
            assert not app.query_one("#file-tree").display
            app._switch_agent("build")
            await pilot.pause()
            assert app.session.id == build_session.id
            assert app.session.id != chat_session_id
            assert app.session.messages[0].content == "Build-only history"
            assert app.query_one("#home").has_class("hidden")
            assert not app.query_one("#session-view").has_class("hidden")

    asyncio.run(run())


def test_agent_switch_keeps_active_tutor_course_and_chat_session(
    tmp_path: Path,
) -> None:
    from fanger.app import FangerApp

    root = tmp_path / "project"
    root.mkdir()
    learning = LearningStore(tmp_path / "learning.sqlite3")
    course = learning.create_course("Python")
    lesson = learning.create_lesson(course.id, "Variables")
    other_course = learning.create_course("Networking")
    other_lesson = learning.create_lesson(other_course.id, "Protocols")
    sessions = SessionStore(tmp_path / "sessions")
    tutor_session = Session(
        agent="tutor",
        project_root=str(root.resolve()),
        course_id=course.id,
        lesson_id=lesson.id,
        messages=[Message("assistant", "Variables lesson history")],
    )
    chat_session = Session(
        agent="chat",
        project_root=str(root.resolve()),
        messages=[Message("assistant", "General chat history")],
    )
    sessions.save(tutor_session)
    sessions.save(chat_session)
    app = FangerApp(
        root,
        config=FangerConfig(),
        session_store=sessions,
        learning_store=learning,
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._select_lesson(lesson.id)
            await pilot.pause()
            assert app.session.id == tutor_session.id

            other_tutor_session = Session(
                agent="tutor",
                project_root=str(root.resolve()),
                course_id=other_course.id,
                lesson_id=other_lesson.id,
                messages=[Message("assistant", "Networking lesson history")],
            )
            sessions.save(other_tutor_session)

            app._switch_agent("chat")
            await pilot.pause()
            assert app.session.id == chat_session.id
            assert app.session.messages[-1].content == "General chat history"

            app._switch_agent("tutor")
            await pilot.pause()
            assert app.session.id == tutor_session.id
            assert app.session.course_id == course.id
            assert app.session.lesson_id == lesson.id
            assert app.session.messages[-1].content == "Variables lesson history"

    asyncio.run(run())
    learning.close()
