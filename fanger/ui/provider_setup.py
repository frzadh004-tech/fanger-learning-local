"""Provider profile setup dialog with local key storage."""

from __future__ import annotations

from textual.app import ComposeResult
from textual.containers import Horizontal, Vertical
from textual.screen import ModalScreen
from textual.widgets import Button, Input, Label, Select, Static
from urllib.parse import urlsplit

from fanger.i18n import t


class ProviderSetupScreen(ModalScreen[tuple[str, str, str, str, str, str] | None]):
    """Collect provider metadata and the environment variable name for its key."""

    def __init__(
        self,
        language: str,
        *,
        name: str = "",
        base_url: str = "",
        api_key_env: str = "",
        preset: str = "freemodel",
        saved_key_last4: str = "",
        active_source: str = "NONE",
        models: list[str] | None = None,
        selected_model: str = "",
    ) -> None:
        super().__init__()
        self.language = language
        self.initial_name = name
        self.initial_url = base_url
        self.initial_api_key_env = api_key_env
        self.initial_preset = preset
        self.saved_key_last4 = saved_key_last4
        self.active_source = active_source
        self.models = models or []
        self.selected_model = selected_model

    def compose(self) -> ComposeResult:
        with Vertical(classes="dialog-box"):
            yield Label(t("provider.setup.title", self.language))
            yield Input(
                value=self.initial_name,
                placeholder=t("provider.setup.name", self.language),
                id="provider-name",
            )
            yield Select(
                [
                    ("OpenAI", "openai"),
                    ("Freemodel", "freemodel"),
                    ("Ollama", "ollama"),
                    ("LM Studio", "lmstudio"),
                    ("llama.cpp", "llamacpp"),
                    ("TokenHarbor", "tokenharbor"),
                    ("Custom", "custom"),
                ],
                value=self.initial_preset,
                allow_blank=False,
                id="provider-preset",
            )
            yield Input(
                value=self.initial_url,
                placeholder=t("provider.setup.base_url", self.language),
                id="provider-base-url",
            )
            suffix = f" · ending {self.saved_key_last4}" if self.saved_key_last4 else ""
            yield Static(f"Active key source: {self.active_source}{suffix}", id="provider-key-source", markup=False)
            yield Input(
                value="",
                password=True,
                placeholder=t("provider.setup.api_key", self.language),
                id="provider-api-key",
            )
            model_options = [(model, model) for model in self.models]
            yield Select(
                model_options,
                value=self.selected_model if self.selected_model in self.models else Select.NULL,
                allow_blank=True,
                prompt="Select model",
                id="provider-model-select",
            )
            yield Input(
                value="",
                placeholder="Free-text model ID",
                id="provider-model-input",
            )
            yield Static("", id="provider-error", markup=False)
            with Horizontal():
                yield Button("Save", id="provider-save", variant="primary")
                yield Button("Test connection", id="provider-test")
                yield Button("Forget saved key", id="provider-forget", variant="error")

    def on_mount(self) -> None:
        self.query_one("#provider-name", Input).focus()

    def on_select_changed(self, event: Select.Changed) -> None:
        if event.select.id != "provider-preset":
            return
        preset = event.value
        preset_defaults = {
            "openai": ("openai", "https://api.openai.com/v1", "OPENAI_API_KEY"),
            "freemodel": ("freemodel", "https://freemodel.in/v1", "FREEMODEL_API_KEY"),
            "ollama": ("ollama", "http://127.0.0.1:11434/v1", ""),
            "lmstudio": ("lmstudio", "http://127.0.0.1:1234/v1", ""),
            "llamacpp": ("llamacpp", "http://127.0.0.1:8080/v1", ""),
            "tokenharbor": ("tokenharbor", "https://tokenharbor.ai/v1", "TOKENHARBOR_API_KEY"),
        }
        if preset in preset_defaults:
            name, base_url, api_key_env = preset_defaults[preset]
            self.query_one("#provider-name", Input).value = name
            self.query_one("#provider-base-url", Input).value = base_url
            self.initial_api_key_env = api_key_env

    def on_button_pressed(self, event: Button.Pressed) -> None:
        button_id = event.button.id or ""
        if button_id in {"provider-save", "provider-test", "provider-forget"}:
            action = button_id.removeprefix("provider-")
            self._submit(action)

    def on_input_submitted(self, event: Input.Submitted) -> None:
        self._submit("save")

    def set_error(self, message: str) -> None:
        """Show an inline provider configuration error."""
        self.query_one("#provider-error", Static).update(message)

    def _submit(self, action: str) -> None:
        name = self.query_one("#provider-name", Input).value.strip()
        base_url = self.query_one("#provider-base-url", Input).value.strip()
        try:
            parsed = urlsplit(base_url)
            if parsed.scheme not in {"http", "https"} or not parsed.hostname:
                raise ValueError("Base URL must use http or https")
            if parsed.username or parsed.password or parsed.query or parsed.fragment:
                raise ValueError("Base URL cannot contain credentials, query parameters, or fragments")
        except ValueError as error:
            self.set_error(str(error))
            return
        if base_url.endswith("/"):
            base_url = base_url.rstrip("/")
            self.query_one("#provider-base-url", Input).value = base_url
        if parsed.scheme == "http" and parsed.hostname not in {"localhost", "127.0.0.1", "::1"}:
            self.set_error("Warning: plain HTTP to a remote host exposes provider traffic and the key")
        api_key = self.query_one("#provider-api-key", Input).value
        preset = self.query_one("#provider-preset", Select).value
        free_text_model = self.query_one("#provider-model-input", Input).value.strip()
        selected_model = self.query_one("#provider-model-select", Select).value
        model = free_text_model or (str(selected_model) if selected_model is not Select.NULL else "")
        if action in {"save", "test"}:
            self.query_one("#provider-api-key", Input).value = ""
        self.dismiss((action, name, base_url, api_key, str(preset), model))
