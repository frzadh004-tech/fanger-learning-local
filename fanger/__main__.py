"""Run Fanger as a Python module."""

from __future__ import annotations

import argparse
from pathlib import Path

from fanger.app import FangerApp


def main() -> None:
    """Parse command-line options and start the application."""
    parser = argparse.ArgumentParser(prog="fanger")
    parser.add_argument("project", nargs="?", default=".", help="project root")
    args = parser.parse_args()

    FangerApp(project_root=Path(args.project).expanduser().resolve()).run()


if __name__ == "__main__":
    main()
