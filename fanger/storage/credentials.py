"""Private local storage for provider credentials."""

from __future__ import annotations

import json
import os
import tempfile
from pathlib import Path
from typing import Any


class CredentialStore:
    """Persist provider API keys separately from ordinary application config."""

    def __init__(self, path: Path) -> None:
        self.path = path

    def get(self, profile: str) -> str:
        credentials = self._load()
        return credentials.get(profile, "")

    def set(self, profile: str, api_key: str) -> None:
        credentials = self._load()
        if api_key:
            credentials[profile] = api_key
        else:
            credentials.pop(profile, None)
        self._save(credentials)

    def _load(self) -> dict[str, str]:
        if not self.path.exists():
            return {}
        if os.name == "posix":
            os.chmod(self.path, 0o600)
        with self.path.open(encoding="utf-8") as stream:
            data: Any = json.load(stream)
        if not isinstance(data, dict) or any(
            not isinstance(profile, str) or not isinstance(key, str)
            for profile, key in data.items()
        ):
            raise ValueError(f"Invalid credential store format: {self.path}")
        return data

    def _save(self, credentials: dict[str, str]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary_name = ""
        try:
            descriptor, temporary_name = tempfile.mkstemp(
                prefix=f".{self.path.name}-",
                suffix=".tmp",
                dir=self.path.parent,
            )
            if os.name == "posix":
                os.fchmod(descriptor, 0o600)
            with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
                json.dump(credentials, stream, ensure_ascii=False, indent=2)
                stream.write("\n")
                stream.flush()
                os.fsync(stream.fileno())
            os.replace(temporary_name, self.path)
            temporary_name = ""
            if os.name == "posix":
                os.chmod(self.path, 0o600)
        finally:
            if temporary_name and os.path.exists(temporary_name):
                os.unlink(temporary_name)
