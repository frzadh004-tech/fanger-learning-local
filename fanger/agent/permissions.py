"""Permission policy for Build and Plan actions."""

from __future__ import annotations


class PermissionDenied(PermissionError):
    """Raised when a requested action is not permitted in the active mode."""


def require_build(mode: str, action: str) -> None:
    """Reject write and shell operations in Plan mode."""
    if mode == "plan" and action in {"write", "edit", "shell"}:
        raise PermissionDenied(f"{action} operations are disabled in Plan mode")
