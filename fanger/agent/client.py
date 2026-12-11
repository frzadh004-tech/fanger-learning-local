"""OpenAI-compatible asynchronous chat-completions client."""

from __future__ import annotations

import asyncio
import json
from collections.abc import AsyncIterator

import httpx


async def stream_chat(
    base_url: str,
    api_key: str,
    model: str,
    messages: list[dict[str, str]],
    timeout: int = 60,
) -> AsyncIterator[str]:
    """Yield assistant text from an OpenAI-compatible SSE response."""
    url = f"{base_url.rstrip('/')}/chat/completions"
    payload = {"model": model, "messages": messages, "stream": True}
    for attempt in range(4):
        async with httpx.AsyncClient(timeout=timeout) as client:
            async with client.stream(
                "POST",
                url,
                headers={"Authorization": f"Bearer {api_key}"},
                json=payload,
            ) as response:
                if response.status_code == 429 or response.status_code >= 500:
                    if attempt < 3:
                        await asyncio.sleep(min(2**attempt, 8))
                        continue
                response.raise_for_status()
                async for line in response.aiter_lines():
                    if not line.startswith("data:"):
                        continue
                    data = line[5:].strip()
                    if data == "[DONE]":
                        return
                    try:
                        item = json.loads(data)
                        content = item["choices"][0]["delta"].get("content")
                    except (ValueError, KeyError, IndexError, TypeError):
                        continue
                    if isinstance(content, str) and content:
                        yield content
                return
