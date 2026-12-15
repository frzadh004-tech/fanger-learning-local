"""Searchable provider marketplace for the Python assistant."""

from __future__ import annotations

import webbrowser
from dataclasses import dataclass

from rich.markup import escape
from textual.app import ComposeResult
from textual.binding import Binding
from textual.containers import Horizontal, Vertical
from textual.screen import ModalScreen
from textual.widgets import Button, Input, OptionList, Static
from textual.widgets.option_list import Option


@dataclass(frozen=True)
class ProviderListing:
    id: str
    name: str
    description: str
    access: str
    base_url: str
    website: str = ""
    registration: str = ""
    api_key: str = ""
    docs: str = ""
    protocol: str = "OpenAI-compatible"
    discovery: bool = True


PROVIDER_CATALOG = (
    ProviderListing("openrouter", "OpenRouter", "Unified hosted model gateway.", "varies", "https://openrouter.ai/api/v1", "https://openrouter.ai/", "https://openrouter.ai/", "https://openrouter.ai/keys", "https://openrouter.ai/docs"),
    ProviderListing("openai", "OpenAI", "Official OpenAI API.", "paid", "https://api.openai.com/v1", "https://openai.com/", "https://platform.openai.com/", "https://platform.openai.com/api-keys", "https://platform.openai.com/docs"),
    ProviderListing("gemini", "Google AI Studio / Gemini", "Google Gemini API.", "varies", "https://generativelanguage.googleapis.com/v1beta/openai", "https://aistudio.google.com/", "https://aistudio.google.com/", "https://aistudio.google.com/apikey", "https://ai.google.dev/gemini-api/docs"),
    ProviderListing("groq", "Groq", "Fast hosted OpenAI-compatible inference.", "free", "https://api.groq.com/openai/v1", "https://groq.com/", "https://console.groq.com/", "https://console.groq.com/keys", "https://console.groq.com/docs"),
    ProviderListing("nvidia", "NVIDIA NIM", "Hosted NVIDIA inference endpoints.", "trial", "https://integrate.api.nvidia.com/v1", "https://build.nvidia.com/", "https://build.nvidia.com/", "https://build.nvidia.com/", "https://docs.api.nvidia.com/nim/reference"),
    ProviderListing("cerebras", "Cerebras", "Hosted inference API.", "free", "https://api.cerebras.ai/v1", "https://www.cerebras.ai/", "https://cloud.cerebras.ai/", "https://cloud.cerebras.ai/", "https://inference-docs.cerebras.ai/"),
    ProviderListing("mistral", "Mistral AI", "Hosted Mistral model API.", "varies", "https://api.mistral.ai/v1", "https://mistral.ai/", "https://console.mistral.ai/", "https://console.mistral.ai/api-keys/", "https://docs.mistral.ai/"),
    ProviderListing("deepseek", "DeepSeek", "Hosted DeepSeek models.", "paid", "https://api.deepseek.com", "https://www.deepseek.com/", "https://platform.deepseek.com/", "https://platform.deepseek.com/api_keys", "https://api-docs.deepseek.com/"),
    ProviderListing("together", "Together AI", "Open-model hosted inference.", "trial", "https://api.together.xyz/v1", "https://www.together.ai/", "https://api.together.ai/signin", "https://api.together.ai/settings/api-keys", "https://docs.together.ai/"),
    ProviderListing("fireworks", "Fireworks AI", "Hosted open-model inference.", "trial", "https://api.fireworks.ai/inference/v1", "https://fireworks.ai/", "https://fireworks.ai/", "https://fireworks.ai/account/api-keys", "https://docs.fireworks.ai/"),
    ProviderListing("deepinfra", "DeepInfra", "Open-model hosted inference.", "varies", "https://api.deepinfra.com/v1/openai", "https://deepinfra.com/", "https://deepinfra.com/login", "https://deepinfra.com/dash/api_keys", "https://deepinfra.com/docs"),
    ProviderListing("huggingface", "Hugging Face", "Inference Providers gateway.", "varies", "https://router.huggingface.co/v1", "https://huggingface.co/", "https://huggingface.co/join", "https://huggingface.co/settings/tokens", "https://huggingface.co/docs/inference-providers"),
    ProviderListing("sambanova", "SambaNova", "Hosted open-model inference.", "trial", "https://api.sambanova.ai/v1", "https://sambanova.ai/", "https://cloud.sambanova.ai/", "https://cloud.sambanova.ai/", "https://docs.sambanova.ai/"),
    ProviderListing("siliconflow", "SiliconFlow", "Hosted model catalog.", "varies", "https://api.siliconflow.com/v1", "https://siliconflow.com/", "https://cloud.siliconflow.cn/", "https://cloud.siliconflow.cn/account/ak", "https://docs.siliconflow.cn/"),
    ProviderListing("moonshot", "Moonshot / Kimi", "Kimi hosted model API.", "varies", "https://api.moonshot.ai/v1", "https://www.moonshot.ai/", "https://platform.moonshot.ai/", "https://platform.moonshot.ai/console/api-keys", "https://platform.moonshot.ai/docs"),
    ProviderListing("ollama", "Ollama", "Local models through an OpenAI-compatible server.", "local", "http://127.0.0.1:11434/v1", "https://ollama.com/", docs="https://github.com/ollama/ollama/blob/main/docs/api.md"),
    ProviderListing("lmstudio", "LM Studio", "Local models through LM Studio.", "local", "http://127.0.0.1:1234/v1", "https://lmstudio.ai/", docs="https://lmstudio.ai/docs/app/api/endpoints/openai"),
    ProviderListing("llamacpp", "llama.cpp", "Local llama.cpp server.", "local", "http://127.0.0.1:8080/v1", "https://github.com/ggml-org/llama.cpp", docs="https://github.com/ggml-org/llama.cpp/tree/master/examples/server"),
)


def find_provider(provider_id: str) -> ProviderListing | None:
    return next((item for item in PROVIDER_CATALOG if item.id == provider_id), None)


def filter_providers(query: str, access: str) -> list[ProviderListing]:
    needle = query.strip().casefold()
    return [
        item
        for item in PROVIDER_CATALOG
        if (access == "all" or item.access == access)
        and (not needle or needle in item.name.casefold() or needle in item.description.casefold())
    ]


class ProviderMarketplaceScreen(ModalScreen[str | None]):
    """Search providers and start the existing provider setup flow."""

    CSS = """
    #marketplace-box { width: 92%; height: 82%; border: round $primary; background: $surface; }
    #marketplace-filter-row { height: 3; }
    #marketplace-filter-row Button { min-width: 10; }
    #marketplace-body { height: 1fr; }
    #marketplace-list { width: 42%; border-right: solid $border; }
    #marketplace-detail { width: 1fr; padding: 1; }
    #marketplace-actions { height: 3; }
    """

    BINDINGS = [
        Binding("tab", "move_to_results", "Search to results", priority=True),
        Binding("down", "next_option", "Next provider", priority=True),
        Binding("up", "previous_option", "Previous provider", priority=True),
        Binding("escape", "cancel", "Close", priority=True),
    ]

    def __init__(self, language: str) -> None:
        super().__init__()
        self.language = language
        self.access = "all"

    def compose(self) -> ComposeResult:
        with Vertical(id="marketplace-box"):
            yield Static("Provider Marketplace" if self.language == "en" else "بازار ارائه‌دهندگان", id="marketplace-title")
            yield Input(placeholder="Search providers...", id="marketplace-search")
            with Horizontal(id="marketplace-filter-row"):
                yield Button("All", id="filter-all")
                yield Button("Free", id="filter-free")
                yield Button("Paid", id="filter-paid")
                yield Button("Trial", id="filter-trial")
                yield Button("Local", id="filter-local")
            with Horizontal(id="marketplace-body"):
                yield OptionList(id="marketplace-list")
                yield Static("Select a provider", id="marketplace-detail", markup=False)
            with Horizontal(id="marketplace-actions"):
                yield Button("Connect", id="marketplace-connect", variant="primary")
                yield Button("Add provider", id="marketplace-add-custom")
                yield Button("Website", id="marketplace-website")
                yield Button("Registration", id="marketplace-registration")
                yield Button("API key", id="marketplace-key")
                yield Button("Docs", id="marketplace-docs")
                yield Button("Close", id="marketplace-close")

    def on_mount(self) -> None:
        self.refresh_options("")
        self.query_one("#marketplace-search", Input).focus()

    def on_input_changed(self, event: Input.Changed) -> None:
        if event.input.id == "marketplace-search":
            self.refresh_options(event.value)

    def refresh_options(self, query: str) -> None:
        options = self.query_one("#marketplace-list", OptionList)
        options.clear_options()
        for provider in filter_providers(query, self.access):
            label = f"{provider.name} · {provider.access}"
            options.add_option(Option(escape(label), id=provider.id))
        if options.option_count:
            options.highlighted = 0
        self.update_detail()

    def selected_provider(self) -> ProviderListing | None:
        options = self.query_one("#marketplace-list", OptionList)
        if options.highlighted is None:
            return None
        provider_id = options.get_option_at_index(options.highlighted).id
        return find_provider(str(provider_id))

    def update_detail(self) -> None:
        provider = self.selected_provider()
        detail = self.query_one("#marketplace-detail", Static)
        if provider is None:
            detail.update("No matching provider")
            return
        lines = [
            provider.name,
            "",
            provider.description,
            f"Access: {provider.access}",
            f"Protocol: {provider.protocol}",
            f"Model discovery: {'available adapter' if provider.discovery else 'manual model ID'}",
            f"API base: {provider.base_url or 'Not verified'}",
        ]
        detail.update("\n".join(lines))

    def on_option_list_option_highlighted(self, event: OptionList.OptionHighlighted) -> None:
        self.update_detail()

    def on_option_list_option_selected(self, event: OptionList.OptionSelected) -> None:
        self.update_detail()

    def action_move_to_results(self) -> None:
        options = self.query_one("#marketplace-list", OptionList)
        if options.option_count:
            options.focus()

    def action_next_option(self) -> None:
        options = self.query_one("#marketplace-list", OptionList)
        if options.option_count:
            options.action_cursor_down()

    def action_previous_option(self) -> None:
        options = self.query_one("#marketplace-list", OptionList)
        if options.option_count:
            options.action_cursor_up()

    def action_cancel(self) -> None:
        self.dismiss(None)

    def on_button_pressed(self, event: Button.Pressed) -> None:
        button_id = event.button.id or ""
        if button_id == "marketplace-close":
            self.dismiss(None)
            return
        if button_id.startswith("filter-"):
            self.access = button_id.removeprefix("filter-")
            query = self.query_one("#marketplace-search", Input).value
            self.refresh_options(query)
            return
        provider = self.selected_provider()
        if provider is None:
            return
        if button_id == "marketplace-connect":
            self.dismiss(provider.id)
        elif button_id == "marketplace-add-custom":
            self.dismiss("add-custom")
        elif button_id == "marketplace-website":
            self._open_link(provider.website)
        elif button_id == "marketplace-registration":
            self._open_link(provider.registration)
        elif button_id == "marketplace-key":
            self._open_link(provider.api_key)
        elif button_id == "marketplace-docs":
            self._open_link(provider.docs)

    def _open_link(self, url: str) -> None:
        if not url:
            self.notify("Official link unavailable")
            return
        if webbrowser.open(url):
            self.notify("Opened official provider page")
        else:
            self.notify("Could not open the browser")
