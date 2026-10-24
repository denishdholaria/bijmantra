"""Backward-compatible adapter layer using new provider packages.

This provides the IProviderAdapter interface expected by existing code
while delegating to the new provider package system.
"""

from __future__ import annotations

import logging
from collections.abc import AsyncGenerator, Awaitable, Callable
from typing import Any

from app.modules.ai.adapters.base import IProviderAdapter
from app.modules.ai.adapters.provider_registry_v2 import ProviderRegistry
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)


class NewProviderAdapter(IProviderAdapter):
    """Adapter that uses new provider packages but implements old interface."""

    def __init__(
        self,
        provider: LLMProvider,
        registry: ProviderRegistry,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self._provider = provider
        self._registry = registry
        self._get_client = get_client
        self._model = None

    @property
    def provider(self) -> LLMProvider:
        return self._provider

    def _get_model(self, config: LLMConfig):
        """Get or create model instance."""
        if self._model is None or self._model.model_id != config.model:
            provider_instance = self._registry.get_provider_instance(self._provider)
            if provider_instance is None:
                return None
            self._model = provider_instance.model(config.model)
        return self._model

    async def call(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig,
    ) -> LLMCallResult | None:
        """Execute a non-streaming provider call."""
        model = self._get_model(config)
        if model is None:
            logger.warning("[REEVU] No model available for provider %s", self._provider)
            return None

        try:
            return await model.generate(messages, config)
        except Exception as e:
            logger.error("[REEVU] %s error: %s", self._provider.value, e)
            raise

    async def stream(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig,
    ) -> AsyncGenerator[str]:
        """Execute a streaming provider call."""
        model = self._get_model(config)
        if model is None:
            logger.warning("[REEVU] No model available for provider %s", self._provider)
            yield f"[Error: Provider {self._provider.value} not available]"
            return

        try:
            async for chunk in model.stream(messages, config):
                yield chunk
        except Exception as e:
            logger.error("[REEVU] %s streaming error: %s", self._provider.value, e)
            yield f"[Error: {str(e)}]"


def create_adapter(
    provider: LLMProvider,
    registry: ProviderRegistry,
    get_client: Callable[[], Awaitable[Any]],
) -> IProviderAdapter:
    """Create an adapter for a provider using the new system."""
    return NewProviderAdapter(provider, registry, get_client)


def create_all_adapters(
    registry: ProviderRegistry,
    get_client: Callable[[], Awaitable[Any]],
) -> dict[LLMProvider, IProviderAdapter]:
    """Create adapters for all providers that have new-style instances."""
    adapters = {}
    for provider in LLMProvider:
        if registry.get_provider_instance(provider) is not None:
            adapters[provider] = create_adapter(provider, registry, get_client)
    return adapters