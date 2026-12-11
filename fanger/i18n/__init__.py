"""Small English/Persian translation loader."""

from __future__ import annotations

import json
from functools import lru_cache
from pathlib import Path
from typing import Any

_ROOT = Path(__file__).parent


@lru_cache(maxsize=2)
def _load(language: str) -> dict[str, str]:
    path = _ROOT / f"{language}.json"
    if not path.exists():
        return {}
    with path.open(encoding="utf-8") as stream:
        raw: Any = json.load(stream)
    return {str(key): str(value) for key, value in raw.items()}


def t(key: str, language: str = "en", **values: object) -> str:
    """Translate a key, falling back from the requested language to English."""
    text = _load(language).get(key, _load("en").get(key, key))
    try:
        return shape(text.format(**values), language)
    except (KeyError, ValueError):
        return shape(text, language)


def shape(text: str, language: str) -> str:
    """Apply optional Persian shaping when shaping packages are installed."""
    if language != "fa":
        return text
    try:
        import arabic_reshaper
        from bidi.algorithm import get_display
    except ImportError:
        return text
    return get_display(arabic_reshaper.reshape(text))
