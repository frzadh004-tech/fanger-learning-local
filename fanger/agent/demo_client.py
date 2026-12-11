"""Deterministic offline assistant used when no API key is configured."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncIterator


async def respond(
    prompt: str,
    *,
    agent: str = "build",
    tutor_context: str = "",
) -> AsyncIterator[str]:
    """Yield a stable educational response in short chunks."""
    if agent == "tutor":
        lesson = _context_value(tutor_context, "Lesson")
        objectives = _context_value(tutor_context, "Objectives")
        stage = _context_value(tutor_context, "Teaching stage") or "explanation"
        if not lesson:
            response = (
                "## Tutor demo\n\n"
                "Choose a course and lesson with `/courses` and `/lessons`, or create "
                "them with `/course new <title>` and `/lesson new <title>`. I will then "
                "teach the selected lesson without accessing project files."
            )
        elif stage == "explanation":
            response = (
                f"## {lesson}\n\n"
                f"Learning objectives: {objectives or 'Build a clear understanding of this topic.'}\n\n"
                "Let's begin with the central idea. Try to explain the concept in your "
                "own words; I will adapt the next step to your response. This offline "
                "lesson is a demo draft, not generated or saved course content."
            )
        elif stage == "example":
            response = (
                f"## Worked example: {lesson}\n\n"
                "Start with a small case, identify the important parts, and explain "
                "why each step follows from the previous one. Now try a similar case "
                "yourself before moving to the understanding check."
            )
        elif stage == "understanding_check":
            response = (
                f"## Check your understanding\n\n"
                f"Without looking back, describe one key idea from **{lesson}** and "
                "give an example. I will provide feedback, then you can advance with "
                "`/stage next`."
            )
        elif stage == "exercise":
            response = (
                f"## Practice: {lesson}\n\n"
                "Try a short exercise using the ideas from this lesson. Share your "
                "attempt and reasoning; I will offer a hint before showing a worked "
                "example. This demo does not automatically grade answers."
            )
        else:
            response = (
                f"## {lesson}\n\n"
                f"The current teaching stage is **{stage}**. Reflect on what felt "
                "clear or difficult, then use `/assess 0.0` to `/assess 1.0` to record "
                "your self-assessment. That score is learner-reported, not verified."
            )
    elif agent == "chat":
        response = (
            "## Fanger Chat\n\n"
            "This is the offline general assistant. Ask a question, or explicitly "
            "attach a project file with `@path` if you want me to discuss its content. "
            "I cannot inspect or change files on my own."
        )
    elif "read" in prompt.lower() or "file" in prompt.lower():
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


def _context_value(context: str, label: str) -> str:
    prefix = f"{label}: "
    return next(
        (line[len(prefix) :] for line in context.splitlines() if line.startswith(prefix)),
        "",
    )
