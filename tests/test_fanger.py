"""Tests for Fanger's local Python coding assistant."""

from __future__ import annotations

import asyncio
import json
import os
from pathlib import Path

import httpx
import pytest

from fanger.agent.edits import AcceptedEdit, EditHistory
from fanger.agent.agents import agent_prompt
from fanger.agent.demo_client import respond as demo_respond
from fanger.agent.ignore import ProjectIgnore
from fanger.agent.index import ProjectIndex
from fanger.agent.orchestrator import READ_TOOL_SCHEMAS, ToolExecutor
from fanger.agent.permissions import PermissionDenied, require_build
from fanger.agent.provider import ProviderEvent, ProviderProbe, ToolCall, probe_provider, stream_events
from fanger.agent.redaction import redact, redact_secrets
from fanger.agent.sandbox import ProjectSandbox, SandboxViolation
from fanger.agent.tools import ProjectTools
from fanger.commands.registry import COMMANDS, fuzzy_search
from fanger.commands.slash import parse_slash
from fanger.config import FangerConfig, ProviderProfile, validate_provider_url
from fanger.i18n import _load
from fanger.storage.history import PromptHistoryStore
from fanger.storage.credentials import CredentialStore
from fanger.storage.learning import LearningStore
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


def test_session_atomic_roundtrip(tmp_path: Path) -> None:
    store = SessionStore(tmp_path / "sessions")
    session = Session(title="Test", messages=[Message("user", "hello")])
    store.save(session)
    restored = store.load(session.id)
    assert restored.title == "Test"
    assert restored.messages[0].content == "hello"
    assert json.loads((tmp_path / "sessions" / f"{session.id}.json").read_text())["title"] == "Test"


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
        credential_store=CredentialStore(tmp_path / "credentials.json"),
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
    assert restored.connection.execute("PRAGMA user_version").fetchone()[0] == 2
    restored.close()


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
        store.connection.execute("DROP TABLE quiz_attempts")
        store.connection.execute("DROP TABLE lesson_quizzes")
        store.connection.execute("PRAGMA user_version = 1")
    store.close()

    migrated = LearningStore(path)
    assert migrated.get_course(course.id).title == "Existing course"
    assert migrated.connection.execute("PRAGMA user_version").fetchone()[0] == 2
    assert migrated.connection.execute(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'lesson_quizzes'"
    ).fetchone()
    migrated.close()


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


def test_provider_url_validation_allows_loopback_http_only() -> None:
    assert validate_provider_url("http://localhost:11434/v1/") == "http://localhost:11434/v1"
    assert validate_provider_url("https://api.example.test/v1") == "https://api.example.test/v1"
    assert validate_provider_url("http://api.example.test/v1") == "http://api.example.test/v1"
    with pytest.raises(ValueError, match="without credentials"):
        validate_provider_url("https://user:pass@example.test/v1")


def test_provider_setup_wizard_saves_local_api_key_and_selects_model(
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
    credential_store = CredentialStore(tmp_path / "credentials.json")
    app = FangerApp(
        tmp_path,
        config=FangerConfig(),
        session_store=SessionStore(tmp_path / "sessions"),
        learning_store=LearningStore(tmp_path / "learning.sqlite3"),
        credential_store=credential_store,
    )

    async def run() -> None:
        async with app.run_test() as pilot:
            app._configure_provider()
            await pilot.pause()
            await pilot.click("#preset-ollama")
            await pilot.click("#provider-api-key")
            await pilot.press(*list("test-key-for-storage"))
            await pilot.click("#provider-connect")
            await pilot.pause()
            assert isinstance(app.screen, SelectionPalette)
            await pilot.click("#selection-search")
            await pilot.press(*list("model-b"), "enter")
            await pilot.pause()
            assert app.config.active_provider == "ollama"
            assert app.session.model == "model-b"
            assert app.config.provider.base_url == "http://127.0.0.1:11434/v1"
            assert app.config.provider.supports_tools == "auto"
            assert app.config.provider.detected_tools is True
            assert app.demo is False

    asyncio.run(run())
    assert calls == [("http://127.0.0.1:11434/v1", "test-key-for-storage")]
    assert credential_store.get("ollama") == "test-key-for-storage"
    assert app._provider_api_key() == "test-key-for-storage"
    if os.name == "posix":
        assert (tmp_path / "credentials.json").stat().st_mode & 0o777 == 0o600
    saved_config = tmp_path / "configured.toml"
    app.config.save(saved_config)
    saved_text = saved_config.read_text(encoding="utf-8")
    assert "test-key-for-storage" not in saved_text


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
            assert not app.query_one("#file-tree").display
            app._switch_agent("build")
            await pilot.pause()
            assert app.session.id == build_session.id
            assert app.session.id != chat_session_id
            assert app.session.messages[0].content == "Build-only history"

    asyncio.run(run())
