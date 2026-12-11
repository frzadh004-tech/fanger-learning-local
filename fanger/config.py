"""Load and persist Fanger's user configuration."""

from __future__ import annotations

import os
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from fanger.paths import config_dir


@dataclass
class ProviderConfig:
    """OpenAI-compatible endpoint settings."""

    base_url: str = "https://api.openai.com/v1"
    api_key_env: str = "OPENAI_API_KEY"
    default_model: str = "gpt-4o-mini"
    timeout: int = 60


@dataclass
class UIConfig:
    """Appearance and locale settings."""

    theme: str = "tokyonight"
    language: str = ""
    ascii_icons: bool = False


@dataclass
class FangerConfig:
    """Validated application configuration."""

    provider: ProviderConfig = field(default_factory=ProviderConfig)
    models: list[str] = field(default_factory=lambda: ["gpt-4o-mini"])
    ui: UIConfig = field(default_factory=UIConfig)
    keybindings: dict[str, str] = field(default_factory=dict)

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
        provider = ProviderConfig(
            base_url=str(provider_data.get("base_url", ProviderConfig.base_url)),
            api_key_env=str(provider_data.get("api_key_env", ProviderConfig.api_key_env)),
            default_model=str(provider_data.get("default_model", ProviderConfig.default_model)),
            timeout=max(1, int(provider_data.get("timeout", 60))),
        )
        language = str(ui_data.get("language", ""))
        if not language:
            language = "fa" if os.environ.get("LANG", "").lower().startswith("fa") else "en"
        ui = UIConfig(
            theme=str(ui_data.get("theme", "tokyonight")),
            language="fa" if language.startswith("fa") else "en",
            ascii_icons=bool(ui_data.get("ascii_icons", False)),
        )
        models_value = data.get("models", [{"name": provider.default_model}])
        models = [
            str(item.get("name", "") if isinstance(item, dict) else item)
            for item in models_value
            if str(item.get("name", "") if isinstance(item, dict) else item).strip()
        ]
        if not models:
            models = [provider.default_model]
        return cls(provider, models, ui, dict(data.get("keybindings", {})))

    def save(self, path: Path | None = None) -> None:
        """Write configuration atomically with restrictive file permissions."""
        target = path or config_dir() / "config.toml"
        target.parent.mkdir(parents=True, exist_ok=True)
        content = (
            "[provider]\n"
            f'base_url = "{_escape(self.provider.base_url)}"\n'
            f'api_key_env = "{_escape(self.provider.api_key_env)}"\n'
            f'default_model = "{_escape(self.provider.default_model)}"\n'
            f"timeout = {max(1, self.provider.timeout)}\n\n"
            + "".join(f'[[models]]\nname = "{_escape(model)}"\n\n' for model in self.models)
            + "[ui]\n"
            f'theme = "{_escape(self.ui.theme)}"\n'
            f'language = "{_escape(self.ui.language)}"\n'
            f"ascii_icons = {str(self.ui.ascii_icons).lower()}\n"
        )
        temporary = target.with_suffix(".toml.tmp")
        temporary.write_text(content, encoding="utf-8")
        if os.name == "posix":
            temporary.chmod(0o600)
        temporary.replace(target)


def _escape(value: str) -> str:
    """Escape a string for a TOML basic string."""
    return value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
