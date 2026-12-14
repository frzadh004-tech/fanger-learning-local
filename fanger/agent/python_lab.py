"""Restricted Python lab execution isolated from project and user files."""

from __future__ import annotations

import asyncio
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

try:
    import resource
except ImportError:
    resource = None

MAX_CODE_BYTES = 20_000
MAX_OUTPUT_BYTES = 16_000
PACKAGE_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,99}\Z")


def lab_packages_path(course_id: str) -> Path:
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,128}", course_id):
        raise ValueError("Invalid course identifier for Python lab")
    from fanger.paths import data_dir

    path = data_dir() / "learning-labs" / course_id / "packages"
    path.mkdir(parents=True, exist_ok=True, mode=0o700)
    if os.name == "posix":
        path.parent.chmod(0o700)
        path.chmod(0o700)
    return path


async def run_python(
    code: str,
    *,
    course_id: str,
    timeout_seconds: int = 5,
) -> str:
    """Run one Python snippet without project mounts or network access."""
    if not isinstance(code, str) or not code.strip() or len(code.encode("utf-8")) > MAX_CODE_BYTES:
        raise ValueError("Python code must contain 1 to 20 KB")
    if os.name != "posix" or resource is None:
        raise RuntimeError("Isolated Python execution currently requires Linux")
    sandbox = shutil.which("bwrap")
    if sandbox is None:
        raise RuntimeError("Bubblewrap (bwrap) is required for isolated Python execution")
    packages = lab_packages_path(course_id)
    with tempfile.TemporaryDirectory(prefix="fanger-python-lab-") as directory:
        workspace = Path(directory)
        script = workspace / "main.py"
        script.write_text(code, encoding="utf-8")
        if os.name == "posix":
            script.chmod(0o600)
        process = await asyncio.create_subprocess_exec(
            *(
                _sandbox_command(
                    sandbox,
                    workspace,
                    packages,
                    [
                        "/runtime/bin/python",
                        "-I",
                        "-c",
                        "import sys; sys.path.insert(0, '/packages'); "
                        "exec(compile(open('/workspace/main.py', encoding='utf-8').read(), "
                        "'main.py', 'exec'))",
                    ],
                    network=False,
                )
            ),
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
            preexec_fn=_apply_runtime_limits,
        )
        try:
            stdout, stderr = await asyncio.wait_for(
                _communicate_bounded(process),
                timeout=max(1, min(timeout_seconds, 15)),
            )
        except TimeoutError:
            process.kill()
            await process.wait()
            return "Execution stopped: time limit exceeded."
        output = (stdout + stderr).decode("utf-8", errors="replace")
        if process.returncode:
            return f"Python exited with status {process.returncode}.\n{output}".strip()
        return output.strip() or "Program finished with no output."


async def install_python_packages(
    packages_to_install: list[str],
    *,
    course_id: str,
    timeout_seconds: int = 120,
) -> str:
    """Install explicitly approved packages into the course-only lab."""
    if not packages_to_install or len(packages_to_install) > 10:
        raise ValueError("Choose between 1 and 10 packages")
    if os.name != "posix" or resource is None:
        raise RuntimeError("Isolated package installation currently requires Linux")
    if any(not PACKAGE_NAME.fullmatch(package) for package in packages_to_install):
        raise ValueError("Package names may contain only letters, digits, dot, underscore and hyphen")
    sandbox = shutil.which("bwrap")
    if sandbox is None:
        raise RuntimeError("Bubblewrap (bwrap) is required for isolated package installation")
    packages = lab_packages_path(course_id)
    with tempfile.TemporaryDirectory(prefix="fanger-python-install-") as directory:
        workspace = Path(directory)
        command = [
            "/runtime/bin/python",
            "-I",
            "-m",
            "pip",
            "install",
            "--disable-pip-version-check",
            "--no-input",
            "--target",
            "/packages",
            *packages_to_install,
        ]
        process = await asyncio.create_subprocess_exec(
            *            _sandbox_command(
                sandbox,
                workspace,
                packages,
                command,
                network=True,
                packages_read_only=False,
            ),
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
            preexec_fn=_apply_install_limits,
        )
        try:
            stdout, stderr = await asyncio.wait_for(
                _communicate_bounded(process),
                timeout=max(1, min(timeout_seconds, 180)),
            )
        except TimeoutError:
            process.kill()
            await process.wait()
            return "Package installation stopped: time limit exceeded."
        output = (stdout + stderr).decode("utf-8", errors="replace")
        if process.returncode:
            return f"Package installation failed with status {process.returncode}.\n{output}".strip()
        return output.strip() or "Packages installed in this course's isolated lab."


def _sandbox_command(
    sandbox: str,
    workspace: Path,
    packages: Path,
    command: list[str],
    *,
    network: bool,
    packages_read_only: bool = True,
) -> list[str]:
    arguments = [
        sandbox,
        "--die-with-parent",
        "--new-session",
        "--unshare-user",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
    ]
    if not network:
        arguments.append("--unshare-net")
    arguments.extend(
        [
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/usr",
            "/usr",
            "--ro-bind",
            "/usr/local",
            "/usr/local",
            "--ro-bind",
            "/lib",
            "/lib",
        ]
    )
    for path in ("/lib64", "/bin"):
        if Path(path).exists():
            arguments.extend(["--ro-bind", path, path])
    arguments.extend(
        [
            "--ro-bind",
            str(sys.prefix),
            "/runtime",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--bind",
            str(workspace),
            "/workspace",
            "--ro-bind" if packages_read_only else "--bind",
            str(packages),
            "/packages",
            "--chdir",
            "/workspace",
            "--setenv",
            "HOME",
            "/workspace",
            "--setenv",
            "PATH",
            "/runtime/bin:/usr/local/bin:/usr/bin:/bin",
            "--setenv",
            "PYTHONNOUSERSITE",
            "1",
        ]
    )
    if network:
        arguments.extend(
            [
                "--setenv",
                "PIP_CACHE_DIR",
                "/tmp/pip-cache",
                "--setenv",
                "TMPDIR",
                "/tmp",
            ]
        )
    arguments.extend(["--", *command])
    return arguments


async def _communicate_bounded(
    process: asyncio.subprocess.Process,
) -> tuple[bytes, bytes]:
    async def read_stream(stream: asyncio.StreamReader | None) -> bytes:
        if stream is None:
            return b""
        output = bytearray()
        while chunk := await stream.read(4096):
            output.extend(chunk)
            if len(output) > MAX_OUTPUT_BYTES:
                process.kill()
                return bytes(output[:MAX_OUTPUT_BYTES]) + b"\n[output truncated]"
        return bytes(output)

    stdout, stderr = await asyncio.gather(
        read_stream(process.stdout),
        read_stream(process.stderr),
    )
    await process.wait()
    return stdout, stderr


def _apply_runtime_limits() -> None:
    resource.setrlimit(resource.RLIMIT_CPU, (6, 6))
    resource.setrlimit(resource.RLIMIT_AS, (512 * 1024 * 1024, 512 * 1024 * 1024))
    resource.setrlimit(resource.RLIMIT_FSIZE, (1024 * 1024, 1024 * 1024))
    resource.setrlimit(resource.RLIMIT_NOFILE, (32, 32))


def _apply_install_limits() -> None:
    resource.setrlimit(resource.RLIMIT_CPU, (120, 120))
    resource.setrlimit(resource.RLIMIT_AS, (1536 * 1024 * 1024, 1536 * 1024 * 1024))
    resource.setrlimit(resource.RLIMIT_FSIZE, (128 * 1024 * 1024, 128 * 1024 * 1024))
    resource.setrlimit(resource.RLIMIT_NOFILE, (32, 32))
