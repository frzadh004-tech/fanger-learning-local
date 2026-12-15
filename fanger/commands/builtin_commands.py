"""Human-readable slash command help."""

from __future__ import annotations

SLASH_HELP = (
    "/new  /sessions  /models  /settings  /provider [name|setup]  /probe  /agent [build|tutor|chat]\n"
    "/theme [name]  /lang [en|fa]  /marketplace\n"
    "/courses  /course build <topic>  /course workspace  /course outline <title> :: lesson 1 | lesson 2\n"
    "/lessons  /lesson new <title>  /lesson material objective :: content\n"
    "/progress  /assess <0..1>  /stage [next|stage]  /quiz new <question> => <answer> | <alias>\n"
    "/quiz  /review  /plan  /study <minutes>  /budget [minutes]  /export [path]\n"
    "/analyze  /review-ui\n"
    "/mode [build|plan]  /think  /cd [path]  /undo  /share  /init  /help  /exit"
)
