"""Redact credentials from provider-facing error messages."""

from __future__ import annotations

import re
from collections.abc import Iterable


_BEARER = re.compile(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+")
_KEY_VALUE = re.compile(
    r"(?i)\b(api[_-]?key|access[_-]?token|authorization)(\s*[:=]\s*)[^\s,;]+"
)


def redact_secrets(message: str, secrets: Iterable[str] = ()) -> str:
    """Remove known credentials and common credential-shaped values."""
    for secret in sorted((value for value in secrets if value), key=len, reverse=True):
        message = message.replace(secret, "[redacted]")
    message = _BEARER.sub(r"\1 [redacted]", message)
    return _KEY_VALUE.sub(r"\1\2[redacted]", message)
