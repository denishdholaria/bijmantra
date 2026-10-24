"""OpenAI-compatible provider package for Groq, TogetherAI, OpenRouter, Fireworks, DeepSeek, etc."""

from __future__ import annotations

import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field
from typing import Any

from app.modules.ai.adapters.provider_package import (
    LanguageModel,
    ProtocolLanguageModel,
    ProtocolModelFactory,
    ProviderSettings,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)


@dataclass
class OpenAICompatibleProviderOptions:
    """OpenAI-compatible provider options."""

    # Most OpenAI-compatible APIs support standard options
    pass


class OpenAICompatibleProvider:
    """Configured OpenAI-compatible provider."""

    def __init__(
        self,
        provider_name: str,
        base_url: str,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
        default_headers: dict[str, str] | None = None,
        extra_body_fields: dict[str, Any] | None = None,
    ) -> None:
        self.provider_name = provider_name
        self.settings = settings
        self.get_client = get_client

        from app.modules.ai.adapters.protocols import OpenAICompatibleProtocol

        self._protocol = OpenAICompatibleProtocol(
            base_url=base_url,
            provider_name=provider_name,
            default_headers=default_headers or {},
            extra_body_fields=extra_body_fields or {},
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=provider_name,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: OpenAICompatibleProviderOptions | None = None) -> LanguageModel:
        """Create a model."""
        return self._factory.create_model(model_id, options)


def configure(
    provider_name: str,
    base_url: str,
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_headers: dict[str, str] | None = None,
    extra_body_fields: dict[str, Any] | None = None,
    default_options: OpenAICompatibleProviderOptions | None = None,
) -> OpenAICompatibleProvider:
    """Configure an OpenAI-compatible provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url,
        default_headers=default_headers or {},
        default_options=default_options.__dict__ if default_options else {},
    )
    return OpenAICompatibleProvider(
        provider_name=provider_name,
        base_url=base_url,
        settings=settings,
        get_client=get_client,
        default_headers=default_headers,
        extra_body_fields=extra_body_fields,
    )


def model(
    provider_name: str,
    base_url: str,
    model_id: str,
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_headers: dict[str, str] | None = None,
    extra_body_fields: dict[str, Any] | None = None,
) -> LanguageModel:
    """Create an OpenAI-compatible model directly."""
    provider = configure(
        provider_name=provider_name,
        base_url=base_url,
        api_key=api_key,
        get_client=get_client,
        default_headers=default_headers,
        extra_body_fields=extra_body_fields,
    )
    return provider.model(model_id)


# Pre-configured provider factories
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


def create_groq_provider(
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create a Groq provider."""
    return configure(
        provider_name="groq",
        base_url="https://api.groq.com/openai/v1",
        api_key=api_key,
        get_client=get_client or _default_get_client,
    )


def create_together_provider(
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create a TogetherAI provider."""
    return configure(
        provider_name="together",
        base_url="https://api.together.xyz/v1",
        api_key=api_key,
        get_client=get_client or _default_get_client,
    )


def create_openrouter_provider(
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create an OpenRouter provider."""
    return configure(
        provider_name="openrouter",
        base_url="https://openrouter.ai/api/v1",
        api_key=api_key,
        get_client=get_client or _default_get_client,
        default_headers={
            "HTTP-Referer": "https://bijmantra.org",
            "X-Title": "BijMantra REEVU",
        },
    )


def create_fireworks_provider(
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create a Fireworks provider."""
    return configure(
        provider_name="fireworks",
        base_url="https://api.fireworks.ai/inference/v1",
        api_key=api_key,
        get_client=get_client or _default_get_client,
    )


def create_deepseek_provider(
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create a DeepSeek provider."""
    return configure(
        provider_name="deepseek",
        base_url="https://api.deepseek.com/v1",
        api_key=api_key,
        get_client=get_client or _default_get_client,
    )


def create_nvidia_nim_provider(
    base_url: str,
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create an NVIDIA NIM provider."""
    return configure(
        provider_name="nvidia_nim",
        base_url=base_url,
        api_key=api_key,
        get_client=get_client or _default_get_client,
    )


def create_opencode_zen_provider(
    *,
    api_key: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> OpenAICompatibleProvider:
    """Create an OpenCode Zen provider."""
    import uuid

    session_id = f"ses_{uuid.uuid4().hex}"
    return configure(
        provider_name="opencode_zen",
        base_url="https://opencode.ai/zen/v1",
        api_key=api_key or "public",
        get_client=get_client or _default_get_client,
        default_headers={
            "User-Agent": "bijmantra-reevu/zen",
            "X-Session-Id": session_id,
            "x-session-affinity": session_id,
            "x-opencode-session": session_id,
            "x-opencode-client": "bijmantra-reevu",
        },
    )


# Default provider instances (configured from settings)
_groq_provider = None
_together_provider = None
_openrouter_provider = None
_fireworks_provider = None
_deepseek_provider = None
_nvidia_nim_provider = None
_opencode_zen_provider = None

try:
    from app.core.config import settings

    if settings.GROQ_API_KEY:
        _groq_provider = create_groq_provider(api_key=settings.GROQ_API_KEY)
    if getattr(settings, "TOGETHER_API_KEY", None):
        _together_provider = create_together_provider(api_key=settings.TOGETHER_API_KEY)
    if getattr(settings, "OPENROUTER_API_KEY", None):
        _openrouter_provider = create_openrouter_provider(api_key=settings.OPENROUTER_API_KEY)
    if getattr(settings, "FIREWORKS_API_KEY", None):
        _fireworks_provider = create_fireworks_provider(api_key=settings.FIREWORKS_API_KEY)
    if getattr(settings, "DEEPSEEK_API_KEY", None):
        _deepseek_provider = create_deepseek_provider(api_key=settings.DEEPSEEK_API_KEY)
    if settings.NVIDIA_API_KEY and settings.NIM_BASE_URL:
        _nvidia_nim_provider = create_nvidia_nim_provider(settings.NIM_BASE_URL, api_key=settings.NVIDIA_API_KEY)
    if settings.OPENCODE_ZEN_API_KEY:
        _opencode_zen_provider = create_opencode_zen_provider(api_key=settings.OPENCODE_ZEN_API_KEY)
except Exception:
    pass

groq = _groq_provider
together = _together_provider
openrouter = _openrouter_provider
fireworks = _fireworks_provider
deepseek = _deepseek_provider
nvidia_nim = _nvidia_nim_provider
opencode_zen = _opencode_zen_provider