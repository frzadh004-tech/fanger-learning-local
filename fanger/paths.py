"""Platform-aware locations for Fanger configuration and data."""

from __future__ import annotations

import os
from pathlib import Path


def home_dir() -> Path:
    """Return the configured Fanger home or the user's home directory."""
    return Path(os.environ.get("FANGER_HOME", Path.home())).expanduser().resolve()


def config_dir() -> Path:
    """Return the Fanger configuration directory."""
    override = os.environ.get("FANGER_HOME")
    return Path(override).expanduser() / "config" if override else Path.home() / ".config" / "fanger"


def data_dir() -> Path:
    """Return the Fanger application data directory."""
    override = os.environ.get("FANGER_HOME")
    return Path(override).expanduser() / "data" if override else Path.home() / ".local" / "share" / "fanger"


def ensure_directories() -> None:
    """Create private application directories if they do not exist."""
    for path in (config_dir(), data_dir()):
        path.mkdir(parents=True, exist_ok=True)


def project_history_path(project_root: Path) -> Path:
    """Return prompt history storage for a specific project."""
    import hashlib

    digest = hashlib.sha256(str(project_root.resolve()).encode()).hexdigest()[:20]
    return data_dir() / "history" / f"{digest}.json"
