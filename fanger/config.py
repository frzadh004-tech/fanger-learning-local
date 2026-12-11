"""Load and persist Fanger's user configuration."""

from __future__ import annotations

import os
import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from fanger.paths import config_dir


@dataclass
class ProviderProfile:
    """Named OpenAI-compatible endpoint and its capabilities."""

    base_url: str = "https://api.openai.com/v1"
    api_key_env: str = "OPENAI_API_KEY"
    default_model: str = "gpt-4o-mini"
    timeout: int = 60
    supports_tools: bool | None = None
    models: list[str] = field(default_factory=list)


ProviderConfig = ProviderProfile


@dataclass
class UIConfig:
    """Appearance and locale settings."""

    theme: str = "tokyonight"
    language: str = "en"
    ascii_icons: bool = False
    default_agent: str = "build"


@dataclass
class FangerConfig:
    """Validated application configuration."""

    provider: ProviderConfig = field(default_factory=ProviderConfig)
    models: list[str] = field(default_factory=lambda: ["gpt-4o-mini"])
    ui: UIConfig = field(default_factory=UIConfig)
    keybindings: dict[str, str] = field(default_factory=dict)
    providers: dict[str, ProviderProfile] = field(default_factory=dict)
    active_provider: str = "default"

    def __post_init__(self) -> None:
        if not self.providers:
            self.providers = {self.active_provider: self.provider}
        if self.active_provider not in self.providers:
            raise ValueError(f"Unknown active provider profile: {self.active_provider}")
        self.provider = self.providers[self.active_provider]

    def select_provider(self, name: str) -> None:
        """Select a configured provider profile."""
        if name not in self.providers:
            raise KeyError(f"Unknown provider profile: {name}")
        self.active_provider = name
        self.provider = self.providers[name]

    @classmethod
    def load(cls, path: Path | None = None) -> "FangerConfig":
        """Load configuration without replacing malformed user files."""
        target = path or config_dir() / "config.toml"
        if not target.exists():
            config = cls()
            target.parent.mkdir(parents=True, exist_ok=True)
            config.save(target)
            return config
        with target.open("rb") as stream:
            data: dict[str, Any] = tomllib.load(stream)
        provider_data = data.get("provider", {})
        ui_data = data.get("ui", {})
        providers_data = data.get("providers", {})
        providers: dict[str, ProviderProfile] = {}
        if providers_data:
            if not isinstance(providers_data, dict):
                raise ValueError("The providers setting must be a named table")
            for name, profile_data in providers_data.items():
                if not isinstance(profile_data, dict):
                    raise ValueError(f"Provider profile {name!r} must be a table")
                _validate_profile_name(str(name))
                providers[str(name)] = _provider_profile(profile_data)
        if not providers:
            if not isinstance(provider_data, dict):
                raise ValueError("The provider setting must be a table")
            providers["default"] = _provider_profile(provider_data)
        active_provider = str(data.get("active_provider", "default"))
        if active_provider not in providers:
            raise ValueError(f"Unknown active provider profile: {active_provider}")
        provider = providers[active_provider]
        language = str(ui_data.get("language", ""))
        if not language:
            language = "fa" if os.environ.get("LANG", "").lower().startswith("fa") else "en"
        ui = UIConfig(
            theme=str(ui_data.get("theme", "tokyonight")),
            language="fa" if language.startswith("fa") else "en",
            ascii_icons=bool(ui_data.get("ascii_icons", False)),
            default_agent=str(ui_data.get("default_agent", "build")),
        )
        if ui.default_agent not in {"build", "tutor", "chat"}:
            raise ValueError(f"Unknown default agent: {ui.default_agent}")
        models_value = data.get("models", [{"name": provider.default_model}])
        models = [
            str(item.get("name", "") if isinstance(item, dict) else item)
            for item in models_value
            if str(item.get("name", "") if isinstance(item, dict) else item).strip()
        ]
        if not models:
            models = [provider.default_model]
        return cls(
            provider,
            models,
            ui,
            dict(data.get("keybindings", {})),
            providers,
            active_provider,
        )

    def save(self, path: Path | None = None) -> None:
        """Write configuration atomically with restrictive file permissions."""
        target = path or config_dir() / "config.toml"
        target.parent.mkdir(parents=True, exist_ok=True)
        content = f"active_provider = {_quote(self.active_provider)}\n\n"
        for name, profile in self.providers.items():
            _validate_profile_name(name)
            content += (
                f"[providers.{_quote(name)}]\n"
                f"base_url = {_quote(profile.base_url)}\n"
                f"api_key_env = {_quote(profile.api_key_env)}\n"
                f"default_model = {_quote(profile.default_model)}\n"
                f"timeout = {max(1, profile.timeout)}\n"
            )
            if profile.supports_tools is not None:
                content += f"supports_tools = {str(profile.supports_tools).lower()}\n"
            if profile.models:
                content += "models = [" + ", ".join(_quote(model) for model in profile.models) + "]\n"
            content += "\n"
        content += (
            "".join(f'[[models]]\nname = "{_escape(model)}"\n\n' for model in self.models)
            + "[ui]\n"
            f'theme = "{_escape(self.ui.theme)}"\n'
            f'language = "{_escape(self.ui.language)}"\n'
            f"ascii_icons = {str(self.ui.ascii_icons).lower()}\n"
            f'default_agent = "{_escape(self.ui.default_agent)}"\n'
        )
        temporary = target.with_suffix(".toml.tmp")
        temporary.write_text(content, encoding="utf-8")
        if os.name == "posix":
            temporary.chmod(0o600)
        temporary.replace(target)


def _escape(value: str) -> str:
    """Escape a string for a TOML basic string."""
    return value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")


def _quote(value: str) -> str:
    """Encode a string using TOML basic-string escaping."""
    return f'"{_escape(value)}"'


def _validate_profile_name(name: str) -> None:
    if not re.fullmatch(r"[A-Za-z0-9._-]+", name):
        raise ValueError(f"Invalid provider profile name: {name!r}")


def _provider_profile(data: dict[str, Any]) -> ProviderProfile:
    timeout = int(data.get("timeout", 60))
    if timeout < 1:
        raise ValueError("Provider timeout must be at least one second")
    supports_tools = data.get("supports_tools")
    if supports_tools is not None and not isinstance(supports_tools, bool):
        raise ValueError("Provider supports_tools must be true or false")
    models_data = data.get("models", [])
    if not isinstance(models_data, list) or any(not isinstance(model, str) for model in models_data):
        raise ValueError("Provider models must be an array of strings")
    return ProviderProfile(
        base_url=str(data.get("base_url", ProviderProfile.base_url)),
        api_key_env=str(data.get("api_key_env", ProviderProfile.api_key_env)),
        default_model=str(data.get("default_model", ProviderProfile.default_model)),
        timeout=timeout,
        supports_tools=supports_tools,
        models=list(dict.fromkeys(model for model in models_data if model.strip())),
    )
