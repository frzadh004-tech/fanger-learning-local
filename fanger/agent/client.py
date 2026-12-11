"""Compatibility wrapper for content-only OpenAI-compatible streaming."""

from __future__ import annotations

from collections.abc import AsyncIterator

from fanger.agent.provider import stream_events


async def stream_chat(
    base_url: str,
    api_key: str,
    model: str,
    messages: list[dict[str, str]],
    timeout: int = 60,
) -> AsyncIterator[str]:
    """Yield assistant text while retaining the typed provider event adapter."""
    async for event in stream_events(base_url, api_key, model, messages, timeout):
        if event.kind == "text":
            yield event.text
