"""Provider function schemas and safe local tool preparation."""

from __future__ import annotations

import json
from pathlib import Path

from fanger.agent.permissions import require_build
from fanger.agent.tools import ProjectTools, Proposal

MAX_TOOL_OUTPUT = 20 * 1024
MAX_TOOL_ROUNDS = 8

TOOL_SCHEMAS: list[dict[str, object]] = [
    {
        "type": "function",
        "function": {
            "name": "list_dir",
            "description": "List project-relative files in a directory.",
            "parameters": {
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "glob",
            "description": "Find project-relative paths matching a glob.",
            "parameters": {
                "type": "object",
                "properties": {"pattern": {"type": "string"}},
                "required": ["pattern"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "grep",
            "description": "Search project text files using a regular expression.",
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "path": {"type": "string"},
                    "glob": {"type": "string"},
                },
                "required": ["pattern"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "read_file",
            "description": "Read a project text file and optional one-based line range.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "start_line": {"type": "integer"},
                    "end_line": {"type": "integer"},
                },
                "required": ["path"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "propose_write",
            "description": "Propose a complete file write; it will require user approval.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"},
                },
                "required": ["path", "content"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "propose_edit",
            "description": "Propose an exact single-occurrence text replacement.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "old": {"type": "string"},
                    "new": {"type": "string"},
                },
                "required": ["path", "old", "new"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "run_shell",
            "description": "Propose a shell command; it requires one-time user approval.",
            "parameters": {
                "type": "object",
                "properties": {"command": {"type": "string"}},
                "required": ["command"],
                "additionalProperties": False,
            },
        },
    },
]
READ_TOOL_SCHEMAS = TOOL_SCHEMAS[:4]


class ToolExecutor:
    """Prepare safe reads and uncommitted mutations in one project root."""

    def __init__(self, root: Path) -> None:
        self.tools = ProjectTools(root)

    def prepare(self, name: str, raw_arguments: str, mode: str) -> str | Proposal:
        """Validate one provider call and return read output or a pending proposal."""
        try:
            arguments = json.loads(raw_arguments)
        except json.JSONDecodeError as error:
            raise ValueError(f"Invalid arguments for {name}") from error
        if not isinstance(arguments, dict):
            raise ValueError(f"Arguments for {name} must be an object")

        if name == "list_dir":
            return _truncate("\n".join(self.tools.list_dir(_string(arguments, "path", "."))))
        if name == "glob":
            return _truncate("\n".join(self.tools.glob(_required_string(arguments, "pattern"))))
        if name == "grep":
            return _truncate(
                "\n".join(
                    self.tools.grep(
                        _required_string(arguments, "pattern"),
                        _string(arguments, "path", "."),
                        _string(arguments, "glob", "*"),
                    )
                )
            )
        if name == "read_file":
            start = _integer(arguments, "start_line", 1)
            end = _integer(arguments, "end_line", 200)
            if start < 1 or end < start:
                raise ValueError("File line range must be one-based and ordered")
            return self.tools.read_file(_required_string(arguments, "path"), start, end)
        if name == "propose_write":
            return self.tools.propose_write(
                mode,
                _required_string(arguments, "path"),
                _required_string(arguments, "content", allow_empty=True),
            )
        if name == "propose_edit":
            return self.tools.propose_edit(
                mode,
                _required_string(arguments, "path"),
                _required_string(arguments, "old", allow_empty=True),
                _required_string(arguments, "new", allow_empty=True),
            )
        if name == "run_shell":
            require_build(mode, "shell")
            command = _required_string(arguments, "command")
            if len(command) > 4000:
                raise ValueError("Shell command exceeds the 4 KB limit")
            return Proposal("shell", None, None, command)
        raise ValueError(f"Unknown tool: {name}")

    async def run_shell(self, proposal: Proposal) -> str:
        """Run an approved shell proposal from the project root."""
        if proposal.action != "shell":
            raise ValueError("Expected an approved shell proposal")
        return await self.tools.run_shell("build", proposal.after)

    def commit(self, proposal: Proposal) -> None:
        """Commit an approved file proposal."""
        self.tools.commit(proposal)


def _required_string(
    arguments: dict[str, object],
    name: str,
    *,
    allow_empty: bool = False,
) -> str:
    value = arguments.get(name)
    if not isinstance(value, str) or (not allow_empty and not value.strip()):
        raise ValueError(f"Tool argument {name!r} must be a non-empty string")
    return value


def _string(arguments: dict[str, object], name: str, default: str) -> str:
    value = arguments.get(name, default)
    if not isinstance(value, str):
        raise ValueError(f"Tool argument {name!r} must be a string")
    return value


def _integer(arguments: dict[str, object], name: str, default: int) -> int:
    value = arguments.get(name, default)
    if not isinstance(value, int) or isinstance(value, bool):
        raise ValueError(f"Tool argument {name!r} must be an integer")
    return value


def _truncate(value: str) -> str:
    if len(value) <= MAX_TOOL_OUTPUT:
        return value
    return value[:MAX_TOOL_OUTPUT] + "\n[Output truncated at 20 KB]"
