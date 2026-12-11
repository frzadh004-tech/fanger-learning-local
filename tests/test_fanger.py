"""Tests for Fanger's local Python coding assistant."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path

import pytest

from fanger.agent.edits import AcceptedEdit, EditHistory
from fanger.agent.permissions import PermissionDenied, require_build
from fanger.agent.sandbox import ProjectSandbox, SandboxViolation
from fanger.agent.tools import ProjectTools
from fanger.commands.registry import COMMANDS, fuzzy_search
from fanger.commands.slash import parse_slash
from fanger.config import FangerConfig
from fanger.i18n import _load
from fanger.storage.sessions import Message, Session, SessionStore
from fanger.themes import REQUIRED_KEYS, REQUIRED_MARKDOWN, REQUIRED_SYNTAX, load_themes, validate_theme
from fanger.ui.diff_view import unified_diff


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
    assert parse_slash("/mode plan").name == "mode"
    assert parse_slash("/mode plan").argument == "plan"
    assert parse_slash("ordinary prompt") is None


def test_session_atomic_roundtrip(tmp_path: Path) -> None:
    store = SessionStore(tmp_path / "sessions")
    session = Session(title="Test", messages=[Message("user", "hello")])
    store.save(session)
    restored = store.load(session.id)
    assert restored.title == "Test"
    assert restored.messages[0].content == "hello"
    assert json.loads((tmp_path / "sessions" / f"{session.id}.json").read_text())["title"] == "Test"


def test_config_roundtrip(tmp_path: Path) -> None:
    path = tmp_path / "config.toml"
    config = FangerConfig()
    config.models = ["model-a", "model-b"]
    config.save(path)
    assert FangerConfig.load(path).models == ["model-a", "model-b"]


def test_textual_pilot_boot_palette_mode_theme_and_narrow_render(tmp_path: Path) -> None:
    from fanger.app import FangerApp

    async def run(size: tuple[int, int]) -> None:
        config = FangerConfig()
        store = SessionStore(tmp_path / f"sessions-{size[0]}")
        app = FangerApp(tmp_path, config=config, session_store=store)
        async with app.run_test(size=size) as pilot:
            await pilot.pause()
            assert app.query_one("#home")
            await pilot.press("tab")
            assert app.mode == "plan"
            await pilot.press("ctrl+p")
            await pilot.pause()
            assert app.screen.__class__.__name__ == "CommandPalette"
            await pilot.press("escape")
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
