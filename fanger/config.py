"""Load and persist Fanger's user configuration."""

from __future__ import annotations

import os
import re
import shutil
import tempfile
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit
from datetime import datetime, timezone

from fanger.paths import config_dir
from fanger.storage.credentials import CredentialStore

CONFIG_VERSION = 2
TOOL_POLICIES = {"auto", "on", "off"}
PROVIDER_PRESETS = {"openai", "freemodel", "tokenharbor", "ollama", "lmstudio", "llamacpp", "custom"}


@dataclass
class ProviderProfile:
    """Named OpenAI-compatible endpoint and its capabilities."""

    base_url: str = "https://freemodel.in/v1"
    api_key_env: str = ""
    default_model: str = ""
    timeout: int = 60
    supports_tools: str = "auto"
    detected_tools: bool | None = None
    models: list[str] = field(default_factory=list)
    preset: str = "custom"


def _default_profile() -> ProviderProfile:
    return ProviderProfile(
        base_url="https://freemodel.in/v1",
        api_key_env="",
        timeout=120,
        supports_tools="auto",
        preset="freemodel",
    )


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

    provider: ProviderConfig = field(default_factory=_default_profile)
    models: list[str] = field(default_factory=list)
    ui: UIConfig = field(default_factory=UIConfig)
    keybindings: dict[str, str] = field(default_factory=dict)
    providers: dict[str, ProviderProfile] = field(default_factory=dict)
    active_provider: str = "freemodel"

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
    def load(
        cls,
        path: Path | None = None,
        credentials_path: Path | None = None,
    ) -> "FangerConfig":
        """Load configuration and migrate legacy embedded provider keys."""
        target = path or config_dir() / "config.toml"
        if not target.exists():
            config = cls()
            target.parent.mkdir(parents=True, exist_ok=True)
            config.save(target)
            return config
        with target.open("rb") as stream:
            data: dict[str, Any] = tomllib.load(stream)

        legacy_credentials: dict[str, str] = {}
        providers_data = data.get("providers", {})
        if isinstance(providers_data, dict):
            for name, profile_data in providers_data.items():
                if isinstance(profile_data, dict) and isinstance(profile_data.get("api_key"), str):
                    legacy_credentials[str(name)] = str(profile_data.pop("api_key"))
        provider_data = data.get("provider", {})
        if isinstance(provider_data, dict) and isinstance(provider_data.get("api_key"), str):
            legacy_name = str(data.get("active_provider", "default"))
            legacy_credentials[legacy_name] = str(provider_data.pop("api_key"))

        if legacy_credentials:
            backup = target.with_name("config.toml.bak")
            shutil.copy2(target, backup)
            credential_store = CredentialStore(credentials_path)
            for name, api_key in legacy_credentials.items():
                credential_store.set(name, api_key)

            credential_store = CredentialStore(credentials_path)

        version = data.get("config_version", 1)
        if not isinstance(version, int) or version < 1 or version > CONFIG_VERSION:
            raise ValueError(f"Unsupported config version: {version!r}")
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
            if provider_data:
                if not isinstance(provider_data, dict):
                    raise ValueError("The provider setting must be a table")
                providers["default"] = _provider_profile(provider_data)
            else:
                providers["freemodel"] = _default_profile()
        active_provider = str(
            data.get(
                "active_provider",
                "default" if "default" in providers else "freemodel",
            )
        )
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
        models_value = data.get("models", [])
        models = [
            str(item.get("name", "") if isinstance(item, dict) else item)
            for item in models_value
            if str(item.get("name", "") if isinstance(item, dict) else item).strip()
        ]
        if not models and provider.default_model:
            models = [provider.default_model]
        config = cls(
            provider,
            models,
            ui,
            dict(data.get("keybindings", {})),
            providers,
            active_provider,
        )
        if legacy_credentials:
            config.save(target)
        elif version < CONFIG_VERSION:
            _backup_before_migration(target)
            config.save(target)
        return config

    def save(self, path: Path | None = None) -> None:
        """Write configuration atomically with restrictive file permissions."""
        target = path or config_dir() / "config.toml"
        target.parent.mkdir(parents=True, exist_ok=True)
        content = (
            f"config_version = {CONFIG_VERSION}\n"
            f"active_provider = {_quote(self.active_provider)}\n\n"
        )
        for name, profile in self.providers.items():
            _validate_profile_name(name)
            _validate_profile(profile)
            content += (
                f"[providers.{_quote(name)}]\n"
                f"base_url = {_quote(profile.base_url)}\n"
                f"api_key_env = {_quote(profile.api_key_env)}\n"
                f"default_model = {_quote(profile.default_model)}\n"
                f"timeout = {max(1, profile.timeout)}\n"
                f"preset = {_quote(profile.preset)}\n"
                f"supports_tools = {_quote(profile.supports_tools)}\n"
            )
            if profile.detected_tools is not None:
                content += f"detected_tools = {str(profile.detected_tools).lower()}\n"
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
        temporary_name = ""
        try:
            descriptor, temporary_name = tempfile.mkstemp(
                prefix=f".{target.name}-",
                suffix=".tmp",
                dir=target.parent,
            )
            with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
                stream.write(content)
                stream.flush()
                os.fsync(stream.fileno())
            if os.name == "posix":
                os.chmod(temporary_name, 0o600)
            os.replace(temporary_name, target)
            temporary_name = ""
        finally:
            if temporary_name and os.path.exists(temporary_name):
                os.unlink(temporary_name)


def _escape(value: str) -> str:
    """Escape a string for a TOML basic string."""
    return value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")


def _quote(value: str) -> str:
    """Encode a string using TOML basic-string escaping."""
    return f'"{_escape(value)}"'


def _validate_profile_name(name: str) -> None:
    if not re.fullmatch(r"[A-Za-z0-9._-]+", name):
        raise ValueError(f"Invalid provider profile name: {name!r}")


def validate_profile_name(name: str) -> str:
    """Validate and return a provider name safe for persistent config keys."""
    if (
        not isinstance(name, str)
        or len(name) > 64
        or not re.fullmatch(r"[A-Za-z0-9._-]+", name)
    ):
        raise ValueError("Provider name may contain only letters, numbers, dot, underscore, and hyphen")
    return name


def _provider_profile(data: dict[str, Any]) -> ProviderProfile:
    timeout = int(data.get("timeout", 60))
    if timeout < 1:
        raise ValueError("Provider timeout must be at least one second")
    supports_tools = data.get("supports_tools")
    if isinstance(supports_tools, bool):
        supports_tools = "on" if supports_tools else "off"
    elif supports_tools is None:
        supports_tools = "auto"
    if supports_tools not in TOOL_POLICIES:
        raise ValueError("Provider supports_tools must be auto, on, or off")
    detected_tools = data.get("detected_tools")
    if detected_tools is not None and not isinstance(detected_tools, bool):
        raise ValueError("Provider detected_tools must be true or false")
    models_data = data.get("models", [])
    if not isinstance(models_data, list) or any(not isinstance(model, str) for model in models_data):
        raise ValueError("Provider models must be an array of strings")
    profile = ProviderProfile(
        base_url=str(data.get("base_url", ProviderProfile.base_url)),
        api_key_env=str(data.get("api_key_env", ProviderProfile.api_key_env)),
        default_model=str(data.get("default_model", ProviderProfile.default_model)),
        timeout=timeout,
        supports_tools=supports_tools,
        detected_tools=detected_tools,
        models=list(dict.fromkeys(model for model in models_data if model.strip())),
        preset=str(data.get("preset", "custom")),
    )
    _validate_profile(profile)
    return profile


def _validate_profile(profile: ProviderProfile) -> None:
    validate_provider_url(profile.base_url)
    if profile.api_key_env and not re.fullmatch(
        r"[A-Za-z_][A-Za-z0-9_]*",
        profile.api_key_env,
    ):
        raise ValueError("Provider API key setting must be an environment variable name")
    if profile.timeout < 1:
        raise ValueError("Provider timeout must be at least one second")
    if profile.supports_tools not in TOOL_POLICIES:
        raise ValueError("Provider supports_tools must be auto, on, or off")
    if profile.preset not in PROVIDER_PRESETS:
        raise ValueError(f"Unknown provider preset: {profile.preset}")


def _backup_before_migration(target: Path) -> None:
    """Keep the original config intact before schema migration."""
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    backup = target.with_name(f"{target.name}.v1-{stamp}.bak")
    shutil.copy2(target, backup)


def validate_provider_url(value: str) -> str:
    """Validate an OpenAI-compatible HTTP or HTTPS provider URL."""
    url = value.strip().rstrip("/")
    if not url or len(url) > 2048:
        raise ValueError("Provider base URL must be between 1 and 2048 characters")
    try:
        parsed = urlsplit(url)
    except ValueError as error:
        raise ValueError("Provider base URL is malformed") from error
    try:
        parsed.port
    except ValueError as error:
        raise ValueError("Provider URL has an invalid port") from error
    if (
        parsed.scheme not in {"http", "https"}
        or not parsed.hostname
        or parsed.username is not None
        or parsed.password is not None
        or parsed.query
        or parsed.fragment
    ):
        raise ValueError("Enter a valid http(s) provider base URL without credentials or query parameters")
    return url
