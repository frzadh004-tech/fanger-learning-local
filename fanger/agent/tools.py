"""Project-rooted file, search, edit, and shell operations."""

from __future__ import annotations

import asyncio
import fnmatch
import re
import os
import stat
import tempfile
from dataclasses import dataclass
from pathlib import Path
from pathlib import PurePath

from fanger.agent.permissions import require_build
from fanger.agent.ignore import ProjectIgnore
from fanger.agent.sandbox import ProjectSandbox

MAX_FILE_BYTES = 200 * 1024
MAX_OUTPUT = 20 * 1024
MAX_SCAN_ENTRIES = 10_000
MAX_SCAN_FILES = 2_000
MAX_SKILL_BYTES = 50 * 1024
MAX_SKILLS = 100
MAX_SKILL_SCAN_ENTRIES = 1_000
SKIPPED_SCAN_DIRS = {".git", ".venv", "venv", "node_modules", "target", "__pycache__"}
SKILL_DIRECTORIES = ("skills", ".agents/skills", ".claude/skills", ".opencode/skills", ".fanger/skills")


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
        entries: list[str] = []
        truncated = False
        with os.scandir(target) as iterator:
            for entry in iterator:
                if len(entries) >= MAX_SCAN_FILES:
                    truncated = True
                    break
                entries.append(entry.name + ("/" if entry.is_dir(follow_symlinks=False) else ""))
        results = sorted(entries)
        if truncated:
            results.append(f"Directory listing stopped at {MAX_SCAN_FILES} entries.")
        return results

    def list_skills(self) -> list[str]:
        """List bounded Markdown skills in supported project-local locations."""
        results: list[str] = []
        visited_entries = 0
        for directory in SKILL_DIRECTORIES:
            root = self.sandbox.root / directory
            if (
                not root.is_dir()
                or root.resolve() != root
                or self.ignore.matches(root)
            ):
                continue
            pending = [root]
            while pending and len(results) < MAX_SKILLS:
                current = pending.pop()
                try:
                    with os.scandir(current) as iterator:
                        entries = sorted(iterator, key=lambda entry: entry.name)
                except OSError as error:
                    raise OSError(f"Unable to list skills in {current}: {error}") from error
                for entry in entries:
                    visited_entries += 1
                    if visited_entries > MAX_SKILL_SCAN_ENTRIES:
                        return sorted(results)
                    path = Path(entry.path)
                    if entry.is_symlink() or self.ignore.matches(path):
                        continue
                    if entry.is_dir(follow_symlinks=False):
                        pending.append(path)
                    elif entry.is_file(follow_symlinks=False) and entry.name == "SKILL.md":
                        results.append(path.relative_to(self.sandbox.root).as_posix())
                        if len(results) == MAX_SKILLS:
                            break
        return sorted(results)

    def load_skill(self, path: str) -> str:
        """Read a bounded SKILL.md from a supported project-local skill folder."""
        normalized = Path(path).as_posix()
        if not normalized.endswith("/SKILL.md") or not any(
            normalized.startswith(f"{directory}/") for directory in SKILL_DIRECTORIES
        ):
            raise ValueError("Skill path must point to SKILL.md in a supported skill directory")
        target = self.sandbox.resolve(normalized)
        candidate = self.sandbox.root
        for part in target.relative_to(self.sandbox.root).parts:
            candidate = candidate / part
            if candidate.is_symlink():
                raise PermissionError("Skill paths cannot follow symlinks")
        if self.ignore.matches(target) or self.sandbox.warn_sensitive(target):
            raise PermissionError("Ignored or sensitive skill files are not available")
        if not target.is_file() or target.stat().st_size > MAX_SKILL_BYTES:
            raise ValueError("Skill file is missing or exceeds the 50 KB limit")
        content = target.read_text(encoding="utf-8")
        if "\x00" in content:
            raise ValueError("Skill file must be text")
        return content

    def glob(self, pattern: str) -> list[str]:
        """Return project-relative paths matching a glob pattern."""
        results: list[str] = []
        pending = [self.sandbox.root]
        visited_entries = 0
        truncated = False
        while pending and len(results) < MAX_SCAN_FILES:
            directory = pending.pop()
            with os.scandir(directory) as entries:
                for entry in entries:
                    visited_entries += 1
                    if visited_entries > MAX_SCAN_ENTRIES:
                        truncated = True
                        pending.clear()
                        break
                    path = Path(entry.path)
                    if entry.is_symlink() or self.ignore.matches(path):
                        continue
                    relative = path.relative_to(self.sandbox.root)
                    is_directory = entry.is_dir(follow_symlinks=False)
                    if is_directory and entry.name not in SKIPPED_SCAN_DIRS:
                        pending.append(path)
                    if _matches_path_glob(relative, pattern):
                        results.append(str(relative))
                        if len(results) >= MAX_SCAN_FILES:
                            truncated = True
                            pending.clear()
                            break
                if truncated:
                    break
        if truncated:
            results.append(f"Search stopped at its safety limit ({MAX_SCAN_ENTRIES} entries).")
        return sorted(results[:-1]) + results[-1:] if truncated else sorted(results)

    def grep(self, pattern: str, path: str = ".", glob: str = "*") -> list[str]:
        """Search text files beneath a project path."""
        try:
            expression = re.compile(pattern)
        except re.error as error:
            raise ValueError(f"Invalid search pattern: {error}") from error
        root = self.sandbox.resolve(path)
        results: list[str] = []
        pending = [root]
        visited_entries = 0
        visited_files = 0
        output_size = 0
        truncated = False
        while pending and output_size < MAX_OUTPUT:
            directory = pending.pop()
            try:
                children = os.scandir(directory)
            except OSError as error:
                relative = directory.relative_to(self.sandbox.root)
                result = f"Unable to scan {relative}: {error}"
                results.append(result)
                output_size += len(result)
                continue
            with children:
                for entry in children:
                    visited_entries += 1
                    if visited_entries > MAX_SCAN_ENTRIES:
                        truncated = True
                        pending.clear()
                        break
                    child = Path(entry.path)
                    if entry.is_symlink():
                        continue
                    if entry.is_dir(follow_symlinks=False):
                        if entry.name not in SKIPPED_SCAN_DIRS and not self.ignore.matches(child):
                            pending.append(child)
                        continue
                    relative_to_root = child.relative_to(root)
                    matches_glob = (
                        fnmatch.fnmatchcase(entry.name, glob)
                        if "/" not in glob
                        else _matches_path_glob(relative_to_root, glob)
                    )
                    if not entry.is_file(follow_symlinks=False) or not matches_glob:
                        continue
                    if self.ignore.matches(child) or self.sandbox.warn_sensitive(child):
                        continue
                    visited_files += 1
                    if visited_files > MAX_SCAN_FILES:
                        truncated = True
                        pending.clear()
                        break
                    try:
                        safe = self.sandbox.resolve(child)
                        if safe.stat().st_size > MAX_FILE_BYTES:
                            continue
                        content = safe.read_text(encoding="utf-8")
                    except (OSError, UnicodeError, ValueError):
                        continue
                    relative = safe.relative_to(self.sandbox.root)
                    for line_number, line in enumerate(content.splitlines(), 1):
                        if not expression.search(line):
                            continue
                        result = f"{relative}:{line_number}:{line}"
                        if output_size + len(result) > MAX_OUTPUT:
                            truncated = True
                            break
                        results.append(result)
                        output_size += len(result)
                    if truncated:
                        break
                if truncated:
                    break
        if pending and output_size >= MAX_OUTPUT:
            truncated = True
        if truncated:
            results.append(
                f"Search stopped at its safety limit "
                f"({MAX_SCAN_ENTRIES} entries, {MAX_SCAN_FILES} files, or {MAX_OUTPUT} results)."
            )
        return sorted(results[:-1]) + results[-1:] if truncated else sorted(results)

    def read_file(self, path: str, start_line: int = 1, end_line: int = 200) -> str:
        """Read a text file with optional one-based line range."""
        target = self.sandbox.resolve(path)
        if self.sandbox.warn_sensitive(target):
            raise PermissionError("Sensitive environment files are excluded from AI context")
        if target.stat().st_size > MAX_FILE_BYTES:
            raise ValueError("File exceeds the 200 KB context limit")
        content = target.read_text(encoding="utf-8")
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

    def propose_patch(
        self,
        mode: str,
        path: str,
        edits: list[tuple[str, str]],
    ) -> Proposal:
        """Prepare multiple exact replacements in one file as one approval."""
        require_build(mode, "edit")
        if not 1 <= len(edits) <= 20:
            raise ValueError("A patch must contain between 1 and 20 edits")
        target = self.sandbox.resolve(path, for_write=True)
        if self.sandbox.warn_sensitive(target):
            raise PermissionError("Sensitive environment files cannot be modified by the assistant")
        if target.stat().st_size > MAX_FILE_BYTES:
            raise ValueError("File exceeds the 200 KB context limit")
        before = target.read_text(encoding="utf-8")
        after = before
        seen_old: set[str] = set()
        for old, new in edits:
            if not old:
                raise ValueError("Patch search text must not be empty")
            if old in seen_old:
                raise ValueError("Patch search blocks must be unique")
            seen_old.add(old)
            if after.count(old) != 1:
                raise ValueError("Each patch search block must match exactly once")
            after = after.replace(old, new, 1)
            if len(after.encode("utf-8")) > MAX_FILE_BYTES:
                raise ValueError("Patched file exceeds the 200 KB context limit")
        return Proposal("edit", target, before, after)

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


def _matches_path_glob(path: PurePath, pattern: str) -> bool:
    """Match pathlib-style glob patterns without traversing the filesystem."""
    pattern_parts = PurePath(pattern).parts
    path_parts = path.parts
    if pattern_parts.count("**") == 0:
        return len(path_parts) == len(pattern_parts) and all(
            fnmatch.fnmatchcase(value, part)
            for value, part in zip(path_parts, pattern_parts, strict=True)
        )
    if pattern_parts.count("**") == 1:
        index = pattern_parts.index("**")
        prefix = pattern_parts[:index]
        suffix = pattern_parts[index + 1 :]
        if len(path_parts) < len(prefix) + len(suffix):
            return False
        prefix_matches = all(
            fnmatch.fnmatchcase(value, part)
            for value, part in zip(path_parts[: len(prefix)], prefix, strict=True)
        )
        suffix_matches = all(
            fnmatch.fnmatchcase(value, part)
            for value, part in zip(path_parts[len(path_parts) - len(suffix) :], suffix, strict=True)
        )
        return prefix_matches and suffix_matches
    return path.match(pattern)
