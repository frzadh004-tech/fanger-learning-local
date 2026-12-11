"""Deterministic offline assistant used when no API key is configured."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncIterator


async def respond(prompt: str) -> AsyncIterator[str]:
    """Yield a stable educational response in short chunks."""
    if "read" in prompt.lower() or "file" in prompt.lower():
        response = (
            "## Demo mode\n\n"
            "I can help inspect your project once a provider is configured. "
            "No files were changed. Set the environment variable named in "
            "`~/.config/fanger/config.toml` to enable the connected assistant."
        )
    else:
        response = (
            "## Fanger is ready\n\n"
            "This is a deterministic offline response. I can explain a design, "
            "help plan a refactor, or review project files after you configure an "
            "OpenAI-compatible provider. **No project changes are made in demo mode.**"
        )
    for start in range(0, len(response), 12):
        await asyncio.sleep(0.025)
        yield response[start : start + 12]
