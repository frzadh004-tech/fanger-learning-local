"""Project-rooted file, search, edit, and shell operations."""

from __future__ import annotations

import asyncio
import fnmatch
import re
from dataclasses import dataclass
from pathlib import Path

from fanger.agent.permissions import require_build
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

    def list_dir(self, path: str = ".") -> list[str]:
        """List entries in a project directory."""
        target = self.sandbox.resolve(path)
        return sorted(item.name + ("/" if item.is_dir() else "") for item in target.iterdir())

    def glob(self, pattern: str) -> list[str]:
        """Return project-relative paths matching a glob pattern."""
        ignored = self._ignore_patterns()
        results = []
        for path in self.sandbox.root.glob(pattern):
            try:
                relative = path.relative_to(self.sandbox.root)
                self.sandbox.resolve(path)
            except (ValueError, OSError):
                continue
            if any(part == ".git" for part in relative.parts):
                continue
            if not any(fnmatch.fnmatch(str(relative), item) for item in ignored):
                results.append(str(relative))
        return sorted(results)

    def grep(self, pattern: str, path: str = ".", glob: str = "*") -> list[str]:
        """Search text files beneath a project path."""
        expression = re.compile(pattern)
        root = self.sandbox.resolve(path)
        results = []
        for file in root.rglob(glob):
            if not file.is_file():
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
        before = target.read_text(encoding="utf-8")
        if before.count(old) != 1:
            raise ValueError("The old text must match exactly once")
        return Proposal(
            "edit", target, before, before.replace(old, new, 1),
            "Sensitive environment file" if self.sandbox.warn_sensitive(target) else "",
        )

    def propose_write(self, mode: str, path: str, content: str) -> Proposal:
        """Propose a full file write without changing the filesystem."""
        require_build(mode, "write")
        target = self.sandbox.resolve(path, for_write=True)
        before = target.read_text(encoding="utf-8") if target.exists() else None
        return Proposal(
            "write", target, before, content,
            "Sensitive environment file" if self.sandbox.warn_sensitive(target) else "",
        )

    def commit(self, proposal: Proposal) -> None:
        """Apply an approved file proposal."""
        if proposal.path is None:
            raise ValueError("File proposal has no target path")
        proposal.path.parent.mkdir(parents=True, exist_ok=True)
        proposal.path.write_text(proposal.after, encoding="utf-8")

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
        return output.decode(errors="replace")[:MAX_OUTPUT]

    def _ignore_patterns(self) -> list[str]:
        ignore = self.sandbox.root / ".gitignore"
        try:
            return [
                line.strip().rstrip("/")
                for line in ignore.read_text(encoding="utf-8").splitlines()
                if line.strip() and not line.lstrip().startswith("#")
            ]
        except OSError:
            return []
