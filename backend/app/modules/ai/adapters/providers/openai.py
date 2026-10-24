"""OpenAI provider package.

Exports:
- configure(): Create a configured OpenAI provider
- model(): Create an OpenAI model
- provider: Default configured instance
- OpenAIChatOptions: Options for OpenAI chat
"""

from __future__ import annotations

import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Any

from app.modules.ai.adapters.provider_package import (
    LanguageModel,
    ModelFactory,
    ProtocolLanguageModel,
    ProtocolModelFactory,
    ProviderSettings,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "openai"


@dataclass
class OpenAIProviderOptions:
    """OpenAI-specific provider options."""

    reasoning_effort: str | None = None  # For responses API
    text_verbosity: str | None = None
    store: bool = True


class OpenAIProvider:
    """Configured OpenAI provider with model factories."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        # Lazy import to avoid circular deps
        from app.modules.ai.adapters.protocols import OpenAIChatProtocol, OpenAIResponsesProtocol

        self._chat_protocol = OpenAIChatProtocol(
            base_url=settings.base_url or "https://api.openai.com/v1",
        )
        self._responses_protocol = OpenAIResponsesProtocol(
            base_url=settings.base_url or "https://api.openai.com/v1",
        )

        self._chat_factory = ProtocolModelFactory(
            protocol=self._chat_protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )
        self._responses_factory = ProtocolModelFactory(
            protocol=self._responses_protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def chat(self, model_id: str, options: OpenAIProviderOptions | None = None) -> LanguageModel:
        """Create a chat completions model."""
        return self._chat_factory.create_model(model_id, options)

    def responses(self, model_id: str, options: OpenAIProviderOptions | None = None) -> LanguageModel:
        """Create a responses API model."""
        return self._responses_factory.create_model(model_id, options)

    def model(self, model_id: str, options: OpenAIProviderOptions | None = None) -> LanguageModel:
        """Default to responses API for newer models, chat for older."""
        # Use responses API for GPT-4o and newer
        if any(m in model_id.lower() for m in ["gpt-4o", "gpt-5", "o1", "o3"]):
            return self.responses(model_id, options)
        return self.chat(model_id, options)


def configure(
    *,
    api_key: str | None = None,
    base_url: str | None = None,
    organization: str | None = None,
    project: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: OpenAIProviderOptions | None = None,
) -> OpenAIProvider:
    """Configure an OpenAI provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url,
        organization=organization,
        project=project,
        default_options=default_options.__dict__ if default_options else {},
    )
    return OpenAIProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: str | None = None,
    base_url: str | None = None,
    organization: str | None = None,
    project: str | None = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create an OpenAI model directly."""
    provider = configure(
        api_key=api_key,
        base_url=base_url,
        organization=organization,
        project=project,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance (configured at module load with env vars)
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


_default_provider = None

try:
    from app.core.config import settings

    if settings.OPENAI_API_KEY:
        _default_provider = configure(
            api_key=settings.OPENAI_API_KEY,
            organization=getattr(settings, "OPENAI_ORGANIZATION", None),
            project=getattr(settings, "OPENAI_PROJECT", None),
            get_client=_default_get_client,
        )
except Exception:
    pass

provider = _default_provider