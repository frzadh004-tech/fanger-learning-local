"""Provider profile setup dialog with quick local endpoint presets."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical
from textual.screen import ModalScreen
from textual.widgets import Button, Input, Label

from fanger.i18n import t


class ProviderSetupScreen(ModalScreen[tuple[str, str, str, str] | None]):
    """Collect provider metadata and a locally stored API key."""

    def __init__(
        self,
        language: str,
        *,
        name: str = "",
        base_url: str = "",
        preset: str = "freemodel",
        has_saved_key: bool = False,
    ) -> None:
        super().__init__()
        self.language = language
        self.initial_name = name
        self.initial_url = base_url
        self.initial_preset = preset
        self.has_saved_key = has_saved_key

    def compose(self) -> ComposeResult:
        with Vertical(classes="dialog-box"):
            yield Label(t("provider.setup.title", self.language))
            yield Input(
                value=self.initial_name,
                placeholder=t("provider.setup.name", self.language),
                id="provider-name",
            )
            yield Input(
                value=self.initial_url,
                placeholder=t("provider.setup.base_url", self.language),
                id="provider-base-url",
            )
            yield Input(
                placeholder=t(
                    "provider.setup.api_key_saved" if self.has_saved_key else "provider.setup.api_key",
                    self.language,
                ),
                password=True,
                id="provider-api-key",
            )
            with Horizontal():
                yield Button("OpenAI", id="preset-openai")
                yield Button("Freemodel", id="preset-freemodel")
                yield Button("Ollama", id="preset-ollama")
            with Horizontal():
                yield Button("LM Studio", id="preset-lmstudio")
                yield Button("llama.cpp", id="preset-llamacpp")
            yield Button(t("provider.setup.connect", self.language), id="provider-connect")

    def on_mount(self) -> None:
        self.query_one("#provider-name", Input).focus()

    def on_button_pressed(self, event: Button.Pressed) -> None:
        presets = {
            "preset-openai": ("openai", "https://api.openai.com/v1", "openai"),
            "preset-freemodel": ("freemodel", "https://freemodel.in/v1", "freemodel"),
            "preset-ollama": ("ollama", "http://127.0.0.1:11434/v1", "ollama"),
            "preset-lmstudio": ("lmstudio", "http://127.0.0.1:1234/v1", "lmstudio"),
            "preset-llamacpp": ("llamacpp", "http://127.0.0.1:8080/v1", "llamacpp"),
        }
        preset = presets.get(event.button.id or "")
        if preset:
            self.query_one("#provider-name", Input).value = preset[0]
            self.query_one("#provider-base-url", Input).value = preset[1]
            self.query_one("#provider-api-key", Input).value = ""
            self.initial_preset = preset[2]
            self.query_one("#provider-api-key", Input).focus()
            return
        if event.button.id == "provider-connect":
            self._submit()

    def on_input_submitted(self, event: Input.Submitted) -> None:
        if event.input.id == "provider-name":
            self.query_one("#provider-base-url", Input).focus()
        elif event.input.id == "provider-base-url":
            self.query_one("#provider-api-key", Input).focus()
        else:
            self._submit()

    def _submit(self) -> None:
        name = self.query_one("#provider-name", Input).value.strip()
        base_url = self.query_one("#provider-base-url", Input).value.strip()
        api_key = self.query_one("#provider-api-key", Input).value.strip()
        self.dismiss((name, base_url, api_key, self.initial_preset))
