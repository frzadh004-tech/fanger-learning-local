"""Private plaintext storage for provider API keys."""

from __future__ import annotations

import os
import tempfile
import tomllib
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from fanger.paths import config_dir


@dataclass(frozen=True)
class StoredCredential:
    """One provider profile credential stored outside application config."""

    profile: str
    api_key: str


class CredentialStore:
    """Atomically persist provider API keys in a restrictive TOML file."""

    def __init__(self, path: Path | None = None) -> None:
        self.path = path or config_dir() / "credentials.toml"
        self.path.parent.mkdir(parents=True, exist_ok=True)

    def _load(self) -> dict[str, Any]:
        if not self.path.exists():
            return {"profiles": {}}
        try:
            with self.path.open("rb") as stream:
                data = tomllib.load(stream)
        except (OSError, tomllib.TOMLDecodeError):
            return {"profiles": {}}
        if not isinstance(data, dict):
            return {"profiles": {}}
        profiles = data.get("profiles")
        return {"profiles": profiles if isinstance(profiles, dict) else {}}

    def all(self) -> list[StoredCredential]:
        """Return every stored credential without exposing values to callers."""
        profiles = self._load()["profiles"]
        return [
            StoredCredential(str(profile), str(value["api_key"]))
            for profile, value in profiles.items()
            if isinstance(value, dict) and isinstance(value.get("api_key"), str)
        ]

    def get(self, profile: str) -> str:
        """Return a saved key, or an empty string when none exists."""
        value = self._load()["profiles"].get(profile)
        if not isinstance(value, dict):
            return ""
        api_key = value.get("api_key")
        return api_key if isinstance(api_key, str) else ""

    def set(self, profile: str, api_key: str) -> None:
        """Replace one saved key atomically and keep the file owner-only."""
        data = self._load()
        profiles = data["profiles"]
        profiles[profile] = {"api_key": api_key}
        content = "[profiles]\n"
        for name in sorted(profiles):
            value = profiles[name]
            if not isinstance(value, dict):
                continue
            key = value.get("api_key")
            if isinstance(key, str):
                content += f"\n[profiles.{_quote_table_name(name)}]\n"
                content += f"api_key = {_quote_string(key)}\n"
        self._atomic_write(content)

    def delete(self, profile: str) -> None:
        """Forget one saved key and persist the remaining credentials."""
        data = self._load()
        profiles = data["profiles"]
        profiles.pop(profile, None)
        content = "[profiles]\n"
        for name in sorted(profiles):
            value = profiles[name]
            if not isinstance(value, dict):
                continue
            key = value.get("api_key")
            if isinstance(key, str):
                content += f"\n[profiles.{_quote_table_name(name)}]\n"
                content += f"api_key = {_quote_string(key)}\n"
        self._atomic_write(content)

    def last_four(self, profile: str) -> str:
        """Return at most the last four characters of a saved key."""
        key = self.get(profile)
        return key[-4:] if key else ""

    def _atomic_write(self, content: str) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        if not self.path.exists():
            descriptor = os.open(
                self.path,
                os.O_WRONLY | os.O_CREAT | os.O_TRUNC,
                0o600,
            )
            os.close(descriptor)
        descriptor, temporary_name = tempfile.mkstemp(
            prefix=f".{self.path.name}-",
            suffix=".tmp",
            dir=self.path.parent,
        )
        try:
            with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
                stream.write(content)
                stream.flush()
                os.fsync(stream.fileno())
            if os.name == "posix":
                os.chmod(temporary_name, 0o600)
            os.replace(temporary_name, self.path)
            temporary_name = ""
            if os.name == "posix":
                os.chmod(self.path, 0o600)
            mode = self.path.stat().st_mode & 0o777
            if mode != 0o600:
                raise OSError("credentials.toml mode could not be verified as 0600")
        finally:
            if temporary_name:
                try:
                    os.unlink(temporary_name)
                except FileNotFoundError:
                    pass

    @staticmethod
    def resolve_source(
        store: "CredentialStore",
        profile: str,
        api_key_env: str,
    ) -> tuple[str, str]:
        """Resolve ENV, then SAVED, then NONE without exposing the key in text."""
        if api_key_env:
            environment_key = os.environ.get(api_key_env, "")
            if environment_key:
                return environment_key, "ENV"
        saved_key = store.get(profile)
        if saved_key:
            return saved_key, "SAVED"
        return "", "NONE"


def _quote_table_name(name: str) -> str:
    return _quote_string(name)


def _quote_string(value: str) -> str:
    return '"' + (
        value.replace("\\", "\\\\")
        .replace('"', '\\"')
        .replace("\b", "\\b")
        .replace("\t", "\\t")
        .replace("\n", "\\n")
        .replace("\f", "\\f")
        .replace("\r", "\\r")
    ) + '"'
