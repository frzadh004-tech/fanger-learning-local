"""Agent identities and their system-prompt policies."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from fanger.agent.prompts import system_prompt


@dataclass(frozen=True)
class AgentSpec:
    """User-selectable assistant role and permitted capability class."""

    name: str
    title: str
    tool_access: bool


AGENTS = {
    "build": AgentSpec("build", "Build", True),
    "tutor": AgentSpec("tutor", "Tutor", False),
    "chat": AgentSpec("chat", "Chat", False),
}


def agent_prompt(
    project_root: Path,
    mode: str,
    agent: str,
    course_context: str = "",
) -> str:
    """Compose the role-specific prompt while retaining the Build/Plan policy."""
    spec = AGENTS.get(agent)
    if spec is None:
        raise ValueError(f"Unknown agent: {agent}")
    if agent == "tutor":
        role = (
            "You are the Fanger Tutor. Teach with clear objectives, worked "
            "examples, retrieval practice, short understanding checks, and "
            "constructive feedback. Adapt the next step to demonstrated mastery. "
            "If a course is selected but no lesson is selected, treat the user's "
            "message as their learning goal and begin with a short first lesson; "
            "do not block on lesson selection. "
            "Do not claim course progress was saved unless a tutor workflow did so. "
            "You have no access to the learner's project files or shell."
        )
        base = "You are Fanger, a private learning assistant. Teach the learner directly."
    elif agent == "chat":
        role = (
            "You are the Fanger Chat assistant. Help with general questions and "
            "reasoning. You have no project-file or shell access. Only use project "
            "content explicitly included in the user's message."
        )
        base = "You are Fanger, a general-purpose assistant."
    else:
        base = system_prompt(project_root, mode)
        role = "You are the Fanger Build assistant. Use only the tools explicitly provided."
    context = f"\n\nPersistent course context:\n{course_context}" if course_context else ""
    return f"{base}\n{role}{context}"
