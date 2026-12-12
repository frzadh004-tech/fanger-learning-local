"""Parse slash commands and arguments."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class SlashCommand:
    """A slash command name and its remaining argument."""

    name: str
    argument: str = ""


def parse_slash(text: str) -> SlashCommand | None:
    """Parse input beginning with a slash; return None for ordinary prompts."""
    normalized = text.strip()
    if not normalized.startswith("/"):
        return None
    parts = normalized[1:].split(maxsplit=1)
    return SlashCommand(parts[0].lower() if parts else "", parts[1] if len(parts) > 1 else "")
