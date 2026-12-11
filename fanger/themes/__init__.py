"""Theme loading and validation."""

from __future__ import annotations

import tomllib
from pathlib import Path
from typing import Any

from fanger.paths import config_dir

REQUIRED_KEYS = {
    "background", "background_panel", "border", "border_active", "text",
    "text_muted", "primary", "secondary", "accent", "success", "warning",
    "error", "info", "diff_added", "diff_removed", "code_bg",
}
REQUIRED_SYNTAX = {"keyword", "string", "comment", "number", "function"}
REQUIRED_MARKDOWN = {"heading", "link"}
BUILTIN_DIR = Path(__file__).parent / "builtin"


def load_themes() -> dict[str, dict[str, Any]]:
    """Load built-in and user-defined TOML themes."""
    themes: dict[str, dict[str, Any]] = {}
    for path in [*BUILTIN_DIR.glob("*.toml"), *user_theme_dir().glob("*.toml")]:
        try:
            with path.open("rb") as stream:
                data = tomllib.load(stream)
            validate_theme(data)
            themes[path.stem] = data
        except (OSError, tomllib.TOMLDecodeError, ValueError):
            continue
    return themes


def user_theme_dir() -> Path:
    """Return the directory for user-defined themes."""
    return config_dir() / "themes"


def validate_theme(data: dict[str, Any]) -> None:
    """Raise ValueError if a theme is incomplete or has invalid color values."""
    missing = REQUIRED_KEYS - data.keys()
    if missing:
        raise ValueError(f"Theme is missing colors: {', '.join(sorted(missing))}")
    for section, required in (("syntax", REQUIRED_SYNTAX), ("markdown", REQUIRED_MARKDOWN)):
        values = data.get(section)
        if not isinstance(values, dict) or required - values.keys():
            raise ValueError(f"Theme section {section!r} is incomplete")
    for key in REQUIRED_KEYS:
        value = data[key]
        if value != "ansi" and (
            not isinstance(value, str)
            or len(value) != 7
            or not value.startswith("#")
            or any(char not in "0123456789abcdefABCDEF" for char in value[1:])
        ):
            raise ValueError(f"Invalid color for {key}")
