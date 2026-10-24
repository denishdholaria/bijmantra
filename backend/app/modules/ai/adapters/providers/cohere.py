"""Cohere Provider Package.

Supports Cohere Command, Command-R, Command-R+ models.
"""

from __future__ import annotations

import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Any, Optional

from app.modules.ai.adapters.provider_package import (
    LanguageModel,
    ProtocolLanguageModel,
    ProtocolModelFactory,
    ProviderSettings,
)
from app.modules.ai.adapters.protocols import CohereChatProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "cohere"


@dataclass
class CohereProviderOptions:
    """Cohere-specific provider options."""

    preamble: Optional[str] = None
    connectors: Optional[list[dict]] = None
    search_queries_only: bool = False
    documents: Optional[list[dict]] = None
    citation_quality: Optional[str] = None
    temperature: Optional[float] = None
    top_p: Optional[float] = None
    top_k: Optional[int] = None
    frequency_penalty: Optional[float] = None
    presence_penalty: Optional[float] = None
    stop_sequences: Optional[list[str]] = None
    seed: Optional[int] = None


class CohereProvider:
    """Configured Cohere provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        self._protocol = CohereChatProtocol(
            base_url=settings.base_url or "https://api.cohere.ai/v1",
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: CohereProviderOptions | None = None) -> LanguageModel:
        """Create a Cohere model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: CohereProviderOptions | None = None,
) -> CohereProvider:
    """Configure a Cohere provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url,
        default_options=default_options.__dict__ if default_options else {},
    )
    return CohereProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Cohere model directly."""
    provider = configure(
        api_key=api_key,
        base_url=base_url,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if settings.COHERE_API_KEY:
        _default_provider = configure(
            api_key=settings.COHERE_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider