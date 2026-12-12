"""Redact credentials from provider-facing error messages."""

from __future__ import annotations

import re
from collections.abc import Iterable
import os


_BEARER = re.compile(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+")
_KEY_VALUE = re.compile(
    r"(?i)\b(api[_-]?key|access[_-]?token|authorization)(\s*[:=]\s*)[^\s,;]+"
)
_KNOWN_KEY = re.compile(r"\b(?:fm_\w+|sk-\w+)\b")
_MASKED_KEY = re.compile(r"\*{6,}")


def redact(text: str) -> str:
    """Remove active environment and locally saved credentials."""
    current_values = [
        value
        for name, value in os.environ.items()
        if name.endswith("_API_KEY") and value
    ]
    try:
        from fanger.storage.credentials import CredentialStore

        current_values.extend(
            credential.api_key
            for credential in CredentialStore().all()
            if credential.api_key
        )
    except (OSError, ValueError):
        pass
    return redact_secrets(text, current_values)


def redact_secrets(text: str, secrets: Iterable[str] = ()) -> str:
    """Remove supplied credentials and common API-key patterns."""
    for secret in sorted((value for value in secrets if value), key=len, reverse=True):
        text = text.replace(secret, "[redacted]")
    text = _KNOWN_KEY.sub("[redacted]", text)
    text = _MASKED_KEY.sub("[redacted]", text)
    text = _BEARER.sub(r"\1 [redacted]", text)
    return _KEY_VALUE.sub(r"\1\2[redacted]", text)
