"""Project-rooted file, search, edit, and shell operations."""

from __future__ import annotations

import asyncio
import re
import os
import stat
import tempfile
from dataclasses import dataclass
from pathlib import Path

from fanger.agent.permissions import require_build
from fanger.agent.ignore import ProjectIgnore
from fanger.agent.sandbox import ProjectSandbox

MAX_FILE_BYTES = 200 * 1024
MAX_OUTPUT = 20 * 1024


@dataclass(frozen=True)
class Proposal:
    """An uncommitted file or shell proposal requiring user approval."""

    action: str
    path: Path | None
    before: str | None
    after: str
    warning: str = ""


class ProjectTools:
    """File operations constrained to a project root."""

    def __init__(self, root: Path) -> None:
        self.sandbox = ProjectSandbox(root)
        self.ignore = ProjectIgnore(self.sandbox.root)

    def list_dir(self, path: str = ".") -> list[str]:
        """List entries in a project directory."""
        target = self.sandbox.resolve(path)
        return sorted(item.name + ("/" if item.is_dir() else "") for item in target.iterdir())

    def glob(self, pattern: str) -> list[str]:
        """Return project-relative paths matching a glob pattern."""
        results = []
        for path in self.sandbox.root.glob(pattern):
            try:
                relative = path.relative_to(self.sandbox.root)
                self.sandbox.resolve(path)
            except (ValueError, OSError):
                continue
            if any(part == ".git" for part in relative.parts):
                continue
            if not self.ignore.matches(path):
                results.append(str(relative))
        return sorted(results)

    def grep(self, pattern: str, path: str = ".", glob: str = "*") -> list[str]:
        """Search text files beneath a project path."""
        try:
            expression = re.compile(pattern)
        except re.error as error:
            raise ValueError(f"Invalid search pattern: {error}") from error
        root = self.sandbox.resolve(path)
        results = []
        for file in root.rglob(glob):
            if not file.is_file():
                continue
            if self.ignore.matches(file):
                continue
            if self.sandbox.warn_sensitive(file):
                continue
            try:
                safe = self.sandbox.resolve(file)
                content = safe.read_text(encoding="utf-8")
            except (OSError, UnicodeError, ValueError):
                continue
            relative = safe.relative_to(self.sandbox.root)
            results.extend(
                f"{relative}:{line_number}:{line}"
                for line_number, line in enumerate(content.splitlines(), 1)
                if expression.search(line)
            )
        return results

    def read_file(self, path: str, start_line: int = 1, end_line: int = 200) -> str:
        """Read a text file with optional one-based line range."""
        target = self.sandbox.resolve(path)
        if self.sandbox.warn_sensitive(target):
            raise PermissionError("Sensitive environment files are excluded from AI context")
        content = target.read_text(encoding="utf-8")
        if len(content.encode()) > MAX_FILE_BYTES:
            raise ValueError("File exceeds the 200 KB context limit")
        lines = content.splitlines()
        return "\n".join(lines[max(0, start_line - 1) : max(start_line - 1, end_line)])

    def propose_edit(self, mode: str, path: str, old: str, new: str) -> Proposal:
        """Propose one exact-occurrence replacement without writing it."""
        require_build(mode, "edit")
        target = self.sandbox.resolve(path, for_write=True)
        if self.sandbox.warn_sensitive(target):
            raise PermissionError("Sensitive environment files cannot be modified by the assistant")
        before = target.read_text(encoding="utf-8")
        if before.count(old) != 1:
            raise ValueError("The old text must match exactly once")
        after = before.replace(old, new, 1)
        if len(after.encode()) > MAX_FILE_BYTES:
            raise ValueError("Edited file exceeds the 200 KB limit")
        return Proposal(
            "edit", target, before, after,
        )

    def propose_write(self, mode: str, path: str, content: str) -> Proposal:
        """Propose a full file write without changing the filesystem."""
        require_build(mode, "write")
        target = self.sandbox.resolve(path, for_write=True)
        if self.sandbox.warn_sensitive(target):
            raise PermissionError("Sensitive environment files cannot be modified by the assistant")
        if len(content.encode()) > MAX_FILE_BYTES:
            raise ValueError("Proposed file exceeds the 200 KB limit")
        before = target.read_text(encoding="utf-8") if target.exists() else None
        return Proposal("write", target, before, content)

    def commit(self, proposal: Proposal) -> None:
        """Apply an approved file proposal."""
        if proposal.path is None:
            raise ValueError("File proposal has no target path")
        target = self.sandbox.resolve(proposal.path, for_write=True)
        if target != proposal.path or self.sandbox.warn_sensitive(target):
            raise PermissionError("Proposed file target is no longer safe")
        if len(proposal.after.encode()) > MAX_FILE_BYTES:
            raise ValueError("Proposed file exceeds the 200 KB limit")
        if target.exists():
            current = target.read_text(encoding="utf-8")
            if current != proposal.before:
                raise ValueError("File changed after the proposal was prepared")
        elif proposal.before is not None:
            raise ValueError("File was removed after the proposal was prepared")
        target.parent.mkdir(parents=True, exist_ok=True)
        mode = stat.S_IMODE(target.stat().st_mode) if target.exists() else 0o600
        temporary_name = ""
        try:
            descriptor, temporary_name = tempfile.mkstemp(prefix=".fanger-", dir=target.parent)
            with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
                stream.write(proposal.after)
                stream.flush()
                os.fsync(stream.fileno())
            os.chmod(temporary_name, mode)
            os.replace(temporary_name, target)
        finally:
            if temporary_name and os.path.exists(temporary_name):
                os.unlink(temporary_name)

    async def run_shell(self, mode: str, command: str, timeout: int = 60) -> str:
        """Run an explicitly approved shell command from the project root."""
        require_build(mode, "shell")
        process = await asyncio.create_subprocess_shell(
            command, cwd=self.sandbox.root, stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.STDOUT,
        )
        try:
            output, _ = await asyncio.wait_for(process.communicate(), timeout=timeout)
        except TimeoutError:
            process.kill()
            await process.wait()
            raise
        except asyncio.CancelledError:
            process.kill()
            await process.wait()
            raise
        return output.decode(errors="replace")[:MAX_OUTPUT]
