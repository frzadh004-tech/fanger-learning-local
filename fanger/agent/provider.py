"""Typed OpenAI-compatible provider events and connection probing."""

from __future__ import annotations

import os
import asyncio
import json
import random
from collections.abc import AsyncIterator
from dataclasses import dataclass
from datetime import datetime, timezone
from email.utils import parsedate_to_datetime
from typing import Literal

import httpx


@dataclass(frozen=True)
class ToolCall:
    """A complete tool invocation assembled from streaming deltas."""

    id: str
    name: str
    arguments: str


def running_under_proxychains() -> bool:
    """Detect ProxyChains so HTTP clients do not apply an extra environment proxy."""
    preloaded = os.environ.get("LD_PRELOAD", "")
    if "proxychains" in preloaded.casefold():
        return True
    return bool(os.environ.get("PROXYCHAINS_CONF_FILE"))


@dataclass(frozen=True)
class ProviderEvent:
    """A normalized event emitted by a provider stream."""

    kind: Literal["text", "tool_call", "done"]
    text: str = ""
    tool_call: ToolCall | None = None
    finish_reason: str | None = None
    usage: dict[str, int] | None = None


@dataclass(frozen=True)
class ProviderProbe:
    """Models and advertised capabilities returned by a provider probe."""

    models: tuple[str, ...]
    supports_tools: bool | None


class ProviderProtocolError(RuntimeError):
    """Raised when an upstream response violates the expected streaming shape."""


async def stream_events(
    base_url: str,
    api_key: str,
    model: str,
    messages: list[dict[str, object]],
    timeout: int = 60,
    tools: list[dict[str, object]] | None = None,
    transport: httpx.AsyncBaseTransport | None = None,
    retries: int = 3,
) -> AsyncIterator[ProviderEvent]:
    """Stream normalized text and complete tool calls from chat completions."""
    if retries < 0:
        raise ValueError("Provider retries cannot be negative")
    url = f"{base_url.rstrip('/')}/chat/completions"
    payload: dict[str, object] = {
        "model": model,
        "messages": messages,
        "stream": True,
        "stream_options": {"include_usage": True},
    }
    if tools:
        payload["tools"] = tools
    for attempt in range(retries + 1):
        async with httpx.AsyncClient(
            timeout=timeout,
            transport=transport,
            trust_env=not running_under_proxychains(),
        ) as client:
            async with client.stream(
                "POST",
                url,
                headers={"Authorization": f"Bearer {api_key}"} if api_key else {},
                json=payload,
            ) as response:
                if response.status_code == 429 or response.status_code >= 500:
                    if attempt < retries:
                        await asyncio.sleep(_retry_delay(response, attempt))
                        continue
                response.raise_for_status()
                calls: dict[int, dict[str, str]] = {}
                finish_reason: str | None = None
                usage: dict[str, int] | None = None
                async for line in response.aiter_lines():
                    if not line.startswith("data:"):
                        continue
                    data = line[5:].strip()
                    if data == "[DONE]":
                        break
                    try:
                        item = json.loads(data)
                    except json.JSONDecodeError as error:
                        raise ProviderProtocolError("Provider returned invalid SSE JSON") from error
                    if not isinstance(item, dict):
                        raise ProviderProtocolError("Provider SSE event must be a JSON object")
                    raw_usage = item.get("usage")
                    if isinstance(raw_usage, dict):
                        usage = {
                            key: value
                            for key, value in raw_usage.items()
                            if key in {"prompt_tokens", "completion_tokens", "total_tokens"}
                            and isinstance(value, int)
                        }
                    choices = item.get("choices", [])
                    if not isinstance(choices, list):
                        raise ProviderProtocolError("Provider choices must be a list")
                    for choice in choices:
                        if not isinstance(choice, dict):
                            continue
                        delta = choice.get("delta") or {}
                        if not isinstance(delta, dict):
                            raise ProviderProtocolError("Provider delta must be an object")
                        content = delta.get("content")
                        if isinstance(content, str) and content:
                            yield ProviderEvent("text", text=content)
                        raw_calls = delta.get("tool_calls", [])
                        if isinstance(raw_calls, list):
                            for raw_call in raw_calls:
                                if not isinstance(raw_call, dict):
                                    continue
                                index = raw_call.get("index")
                                if not isinstance(index, int):
                                    raise ProviderProtocolError("Tool call delta is missing its index")
                                call = calls.setdefault(index, {"id": "", "name": "", "arguments": ""})
                                if isinstance(raw_call.get("id"), str):
                                    call["id"] += raw_call["id"]
                                function = raw_call.get("function")
                                if isinstance(function, dict):
                                    if isinstance(function.get("name"), str):
                                        call["name"] += function["name"]
                                    if isinstance(function.get("arguments"), str):
                                        call["arguments"] += function["arguments"]
                        reason = choice.get("finish_reason")
                        if isinstance(reason, str):
                            finish_reason = reason
                for index in sorted(calls):
                    call = calls[index]
                    if not call["id"] or not call["name"]:
                        raise ProviderProtocolError("Provider returned an incomplete tool call")
                    try:
                        arguments = json.loads(call["arguments"])
                    except json.JSONDecodeError as error:
                        raise ProviderProtocolError(
                            f"Provider returned invalid arguments for tool {call['name']}"
                        ) from error
                    if not isinstance(arguments, dict):
                        raise ProviderProtocolError(
                            f"Tool arguments for {call['name']} must be a JSON object"
                        )
                    yield ProviderEvent(
                        "tool_call",
                        tool_call=ToolCall(call["id"], call["name"], call["arguments"]),
                    )
                yield ProviderEvent("done", finish_reason=finish_reason, usage=usage)
                return


async def probe_provider(
    base_url: str,
    api_key: str,
    timeout: int = 20,
    transport: httpx.AsyncBaseTransport | None = None,
) -> ProviderProbe:
    """Query the provider's model endpoint and read advertised tool support."""
    async with httpx.AsyncClient(
        timeout=timeout,
        transport=transport,
        trust_env=not running_under_proxychains(),
    ) as client:
        response = await client.get(
            f"{base_url.rstrip('/')}/models",
            headers={"Authorization": f"Bearer {api_key}"} if api_key else {},
        )
        response.raise_for_status()
    try:
        payload = response.json()
    except ValueError as error:
        raise ProviderProtocolError("Provider returned invalid model-list JSON") from error
    if not isinstance(payload, dict) or not isinstance(payload.get("data"), list):
        raise ProviderProtocolError("Provider model-list response has no data array")
    models: list[str] = []
    capabilities: set[bool] = set()
    for item in payload["data"]:
        if not isinstance(item, dict):
            continue
        if isinstance(item.get("id"), str):
            models.append(item["id"])
        if isinstance(item.get("supports_tools"), bool):
            capabilities.add(item["supports_tools"])
    supports_tools = capabilities.pop() if len(capabilities) == 1 else None
    return ProviderProbe(tuple(sorted(set(models))), supports_tools)


def _retry_delay(response: httpx.Response, attempt: int) -> float:
    """Honor Retry-After when valid, otherwise use capped exponential jitter."""
    retry_after = response.headers.get("Retry-After", "")
    try:
        delay = float(retry_after)
    except ValueError:
        try:
            retry_at = parsedate_to_datetime(retry_after)
            if retry_at.tzinfo is None:
                retry_at = retry_at.replace(tzinfo=timezone.utc)
            delay = (retry_at - datetime.now(timezone.utc)).total_seconds()
        except (TypeError, ValueError, OverflowError):
            delay = 2**attempt
    return min(max(delay, 0) * random.uniform(0.9, 1.1), 30)
