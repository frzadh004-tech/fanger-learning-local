"""Bounded, atomic prompt-history persistence."""

from __future__ import annotations

import json
import os
from pathlib import Path

from fanger.agent.redaction import redact


class PromptHistoryStore:
    """Load and persist deduplicated project prompt history."""

    LIMIT = 500

    def __init__(self, path: Path) -> None:
        self.path = path

    def load(self) -> list[str]:
        """Return valid stored prompt strings, newest last."""
        try:
            raw: object = json.loads(self.path.read_text(encoding="utf-8"))
        except FileNotFoundError:
            return []
        if not isinstance(raw, list):
            raise ValueError(f"Prompt history at {self.path} must contain a JSON array")
        if any(not isinstance(item, str) for item in raw):
            raise ValueError(f"Prompt history at {self.path} contains a non-string entry")
        return [redact(item) for item in raw if item.strip()][-self.LIMIT :]

    def save(self, prompts: list[str]) -> None:
        """Atomically persist at most the newest 500 non-empty prompts."""
        values = [redact(prompt) for prompt in prompts if prompt.strip()][-self.LIMIT :]
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary = self.path.with_suffix(self.path.suffix + ".tmp")
        temporary.write_text(json.dumps(values, ensure_ascii=False), encoding="utf-8")
        if os.name == "posix":
            temporary.chmod(0o600)
        temporary.replace(self.path)

    def append(self, prompts: list[str], prompt: str) -> list[str]:
        """Deduplicate an exact prompt and persist the updated history."""
        value = redact(prompt.strip())
        if not value:
            return prompts[-self.LIMIT :]
        updated = [item for item in prompts if item != value]
        updated.append(value)
        updated = updated[-self.LIMIT :]
        self.save(updated)
        return updated
