"""Unified diff rendering helper."""

from __future__ import annotations

import difflib


def unified_diff(path: str, old: str, new: str) -> str:
    """Return a unified diff suitable for displaying and approving."""
    return "".join(
        difflib.unified_diff(
            old.splitlines(keepends=True),
            new.splitlines(keepends=True),
            fromfile=f"a/{path}",
            tofile=f"b/{path}",
        )
    )
