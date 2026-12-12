"""Human-readable slash command help."""

from __future__ import annotations

SLASH_HELP = (
    "/new  /sessions  /models  /settings  /provider [name|setup]  /probe  /agent [build|tutor|chat]\n"
    "/theme [name]  /lang [en|fa]\n"
    "/courses  /course new <title>  /lessons  /lesson new <title>\n"
    "/progress  /assess <0..1>  /stage [next|stage]  /quiz new <question> => <answer> | <alias>\n"
    "/quiz  /review\n"
    "/analyze  /review-ui\n"
    "/mode [build|plan]  /think  /cd [path]  /undo  /share  /init  /help  /exit"
)
