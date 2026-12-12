"""Atomic JSON session persistence."""

from __future__ import annotations

import json
import os
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from uuid import uuid4

from fanger.agent.redaction import redact
from fanger.paths import data_dir


@dataclass
class Message:
    """A persisted user, assistant, or tool message."""

    role: str
    content: str
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    kind: str = "text"
    details: str = ""


@dataclass
class Session:
    """A conversation and its durable message history."""

    id: str = field(default_factory=lambda: uuid4().hex)
    title: str = "New session"
    mode: str = "build"
    model: str = "gpt-4o-mini"
    agent: str = "build"
    project_root: str = ""
    course_id: str | None = None
    lesson_id: str | None = None
    messages: list[Message] = field(default_factory=list)
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    updated_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    prompt_tokens: int = 0
    completion_tokens: int = 0
    usage_reported: bool = False


class SessionStore:
    """Load, save, and enumerate sessions as atomic JSON files."""

    def __init__(self, directory: Path | None = None) -> None:
        self.directory = directory or data_dir() / "sessions"
        self.directory.mkdir(parents=True, exist_ok=True)

    def save(self, session: Session) -> None:
        """Atomically persist a session."""
        session.updated_at = datetime.now(timezone.utc).isoformat()
        target = self.directory / f"{session.id}.json"
        temporary = target.with_suffix(".json.tmp")
        data = asdict(session)
        data["title"] = redact(session.title)
        for item in data["messages"]:
            item["content"] = redact(item["content"])
            item["details"] = redact(item["details"])
        temporary.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
        if os.name == "posix":
            temporary.chmod(0o600)
        temporary.replace(target)

    def load(self, session_id: str) -> Session:
        """Load a session by id."""
        data = json.loads((self.directory / f"{session_id}.json").read_text(encoding="utf-8"))
        data["messages"] = [Message(**message) for message in data.get("messages", [])]
        data["title"] = redact(data.get("title", "New session"))
        for message in data["messages"]:
            message.content = redact(message.content)
            message.details = redact(message.details)
        return Session(**data)

    def all(self, project_root: str | None = None) -> list[Session]:
        """Return saved sessions, optionally limited to one project."""
        sessions = []
        for path in self.directory.glob("*.json"):
            try:
                session = self.load(path.stem)
                if project_root is None or session.project_root == project_root:
                    sessions.append(session)
            except (OSError, ValueError, TypeError, json.JSONDecodeError):
                continue
        return sorted(
            sessions,
            key=lambda session: session.updated_at or session.created_at,
            reverse=True,
        )

    def delete(self, session_id: str) -> None:
        """Delete a saved session."""
        (self.directory / f"{session_id}.json").unlink(missing_ok=True)
