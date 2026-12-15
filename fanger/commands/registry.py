"""Shared command metadata and fuzzy lookup."""

from __future__ import annotations

from dataclasses import dataclass
from difflib import SequenceMatcher

@dataclass(frozen=True)
class Command:
    """A command exposed through the palette and slash interface."""

    id: str
    title_key: str
    category_key: str
    keybinding: str
    slash: str
    handler: str


COMMANDS = (
    Command("new", "palette.new", "palette.category.session", "ctrl+n", "/new", "new_session"),
    Command("sessions", "palette.sessions", "palette.category.session", "", "/sessions", "switch_session"),
    Command("rename", "palette.rename", "palette.category.session", "", "", "rename_session"),
    Command("delete", "palette.delete", "palette.category.session", "", "", "delete_session"),
    Command("model", "palette.model", "palette.category.settings", "", "/models", "switch_model"),
    Command("provider", "palette.provider", "palette.category.settings", "", "/provider", "switch_provider"),
    Command("configure-provider", "palette.configure_provider", "palette.category.settings", "", "/settings", "configure_settings"),
    Command("marketplace", "palette.marketplace", "palette.category.settings", "", "/marketplace", "open_marketplace"),
    Command("probe", "palette.probe", "palette.category.settings", "", "/probe", "probe_provider"),
    Command("agent", "palette.agent", "palette.category.settings", "", "/agent", "switch_agent"),
    Command("courses", "palette.courses", "palette.category.project", "", "/courses", "choose_course"),
    Command("lessons", "palette.lessons", "palette.category.project", "", "/lessons", "choose_lesson"),
    Command("progress", "palette.progress", "palette.category.project", "", "/progress", "show_progress"),
    Command("course", "palette.course", "palette.category.project", "", "/course", "manage_course"),
    Command("quiz", "palette.quiz", "palette.category.project", "", "/quiz", "tutor_quiz"),
    Command("lesson", "palette.lesson", "palette.category.project", "", "/lesson", "manage_lesson"),
    Command("assess", "palette.assess", "palette.category.project", "", "/assess", "record_assessment"),
    Command("stage", "palette.stage", "palette.category.project", "", "/stage", "advance_stage"),
    Command("review", "palette.review", "palette.category.project", "", "/review", "review_queue"),
    Command("plan", "palette.plan", "palette.category.project", "", "/plan", "study_plan"),
    Command("study", "palette.study", "palette.category.project", "", "/study", "record_study"),
    Command("budget", "palette.budget", "palette.category.project", "", "/budget", "set_study_budget"),
    Command("export-learning", "palette.export_learning", "palette.category.project", "", "/export", "export_learning"),
    Command("analyze", "palette.analyze", "palette.category.project", "", "/analyze", "analyze_project"),
    Command("review-ui", "palette.review-ui", "palette.category.project", "", "/review-ui", "review_ui"),
    Command("theme", "palette.theme", "palette.category.settings", "", "/theme", "switch_theme"),
    Command("language", "palette.language", "palette.category.settings", "", "/lang", "switch_language"),
    Command("think", "palette.think", "palette.category.settings", "", "/think", "toggle_thinking"),
    Command("cd", "palette.cd", "palette.category.project", "", "/cd", "change_directory"),
    Command("sidebar", "palette.sidebar", "palette.category.view", "ctrl+b", "", "toggle_sidebar"),
    Command("tree", "palette.tree", "palette.category.view", "ctrl+t", "", "toggle_tree"),
    Command("edit-file", "file.edit", "palette.category.project", "", "", "edit_file"),
    Command("mode", "palette.mode", "palette.category.settings", "tab", "/mode", "toggle_mode"),
    Command("undo", "palette.undo", "palette.category.project", "", "/undo", "undo"),
    Command("share", "palette.share", "palette.category.project", "", "/share", "share"),
    Command("init", "palette.init", "palette.category.project", "", "/init", "init"),
    Command("help", "palette.help", "palette.category.app", "", "/help", "help"),
    Command("quit", "palette.quit", "palette.category.app", "ctrl+c", "/exit", "quit"),
)


def fuzzy_search(
    query: str,
    candidates: tuple[str, ...] | list[str],
    *,
    minimum_score: float = 0.3,
) -> list[str]:
    """Return candidate strings ranked by substring match and fuzzy similarity."""
    needle = query.strip().casefold()
    if not needle:
        return list(candidates)
    ranked = []
    for candidate in candidates:
        value = candidate.casefold()
        score = 1.0 if needle in value else SequenceMatcher(None, needle, value).ratio()
        if score >= minimum_score:
            ranked.append((score, candidate))
    return [candidate for _, candidate in sorted(ranked, key=lambda pair: (-pair[0], pair[1]))]
