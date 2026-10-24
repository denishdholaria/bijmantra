"""Anthropic provider package."""

from __future__ import annotations

import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Any

from app.modules.ai.adapters.provider_package import (
    LanguageModel,
    ProtocolLanguageModel,
    ProtocolModelFactory,
    ProviderSettings,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "anthropic"


@dataclass
class AnthropicProviderOptions:
    """Anthropic-specific provider options."""

    thinking_budget: int | None = None
    stop_sequences: list[str] | None = None


class AnthropicProvider:
    """Configured Anthropic provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        from app.modules.ai.adapters.protocols import AnthropicMessagesProtocol

        self._protocol = AnthropicMessagesProtocol(
            base_url=settings.base_url or "https://api.anthropic.com/v1",
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: AnthropicProviderOptions | None = None) -> LanguageModel:
        """Create an Anthropic model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: str | None = None,
    base_url: str | None = None,
    auth_token: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: AnthropicProviderOptions | None = None,
) -> AnthropicProvider:
    """Configure an Anthropic provider."""
    settings = ProviderSettings(
        api_key=api_key or auth_token,
        base_url=base_url,
        default_options=default_options.__dict__ if default_options else {},
    )
    return AnthropicProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: str | None = None,
    base_url: str | None = None,
    auth_token: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create an Anthropic model directly."""
    provider = configure(
        api_key=api_key,
        base_url=base_url,
        auth_token=auth_token,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


_default_provider = None

try:
    from app.core.config import settings

    if settings.ANTHROPIC_API_KEY:
        _default_provider = configure(
            api_key=settings.ANTHROPIC_API_KEY,
            get_client=_default_get_client,
        )
except Exception:
    pass

provider = _default_provider