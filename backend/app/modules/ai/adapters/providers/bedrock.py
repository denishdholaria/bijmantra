"""AWS Bedrock Provider Package.

Supports Anthropic Claude, Amazon Titan, Meta Llama, Cohere, Mistral, AI21
via Bedrock Converse API.
"""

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
from app.modules.ai.adapters.protocols.bedrock_converse import BedrockConverseProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "bedrock"


@dataclass
class BedrockProviderOptions:
    """Bedrock-specific provider options."""

    thinking_budget: Optional[int] = None
    stop_sequences: Optional[list[str]] = None
    top_p: Optional[float] = None
    top_k: Optional[int] = None
    region: str = "us-east-1"


class BedrockProvider:
    """Configured Bedrock provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        self._protocol = BedrockConverseProtocol(
            region=settings.default_options.get("region", "us-east-1")
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: BedrockProviderOptions | None = None) -> LanguageModel:
        """Create a Bedrock model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    region: str = "us-east-1",
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: BedrockProviderOptions | None = None,
) -> BedrockProvider:
    """Configure a Bedrock provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=f"https://bedrock-runtime.{region}.amazonaws.com",
        default_options=default_options.__dict__ if default_options else {},
    )
    return BedrockProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    region: str = "us-east-1",
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Bedrock model directly."""
    provider = configure(
        api_key=api_key,
        region=region,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if hasattr(settings, "AWS_BEDROCK_API_KEY") and settings.AWS_BEDROCK_API_KEY:
        _default_provider = configure(
            api_key=settings.AWS_BEDROCK_API_KEY,
            region=getattr(settings, "AWS_BEDROCK_REGION", "us-east-1"),
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider