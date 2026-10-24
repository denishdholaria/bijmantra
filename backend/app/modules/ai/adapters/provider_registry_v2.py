"""Upgraded provider registry using the new provider packages.

This replaces the old ProviderRegistry with a version that integrates
with the OpenCode-style provider packages while maintaining backward compatibility.
"""

from __future__ import annotations

import logging
from math import inf
from typing import Any

from app.modules.ai.services.model_catalog import get_default_provider_model
from app.modules.ai.services.provider_types import LLMConfig, LLMProvider

logger = logging.getLogger(__name__)


class ProviderRegistry:
    """Centralized provider configuration using new provider packages."""

    # Priority order for automatic provider selection
    PRIORITY_ORDER = [
        LLMProvider.OPENCODE_ZEN,
        LLMProvider.GROQ,
        LLMProvider.GOOGLE,
        LLMProvider.OPENAI,
        LLMProvider.ANTHROPIC,
        LLMProvider.NVIDIA_NIM,
        LLMProvider.HUGGINGFACE,
        LLMProvider.FUNCTIONGEMMA,
        LLMProvider.OLLAMA,
        LLMProvider.TEMPLATE,
    ]

    def __init__(self) -> None:
        self._configs: dict[LLMProvider, LLMConfig] = {}
        self._providers: dict[LLMProvider, Any] = {}  # New provider instances
        self._preferred_provider: LLMProvider | None = None
        self._preferred_provider_only = False
        self._priority_overrides: dict[LLMProvider, int] = {}
        self._initialize_from_settings()

    def _get_providers_module(self):
        """Lazily import providers module to avoid circular deps."""
        from app.modules.ai.adapters.providers import providers as _providers
        return _providers

    def _initialize_from_settings(self) -> None:
        """Load provider configs from backend settings and create provider instances."""
        from app.core.config import settings

        providers = self._get_providers_module()

        # OpenCode Zen (highest priority - free tier)
        if settings.OPENCODE_ZEN_API_KEY:
            self._register_provider(
                LLMProvider.OPENCODE_ZEN,
                providers.opencode_zen,
                LLMConfig(
                    provider=LLMProvider.OPENCODE_ZEN,
                    model=settings.OPENCODE_ZEN_MODEL,
                    source="server_env",
                    api_key=settings.OPENCODE_ZEN_API_KEY,
                    base_url=settings.OPENCODE_ZEN_BASE_URL,
                    available=True,
                    free_tier=True,
                    rate_limit=30,
                ),
            )

        # Groq
        if settings.GROQ_API_KEY:
            self._register_provider(
                LLMProvider.GROQ,
                providers.groq,
                LLMConfig(
                    provider=LLMProvider.GROQ,
                    model=settings.GROQ_MODEL,
                    source="server_env",
                    api_key=settings.GROQ_API_KEY,
                    base_url="https://api.groq.com/openai/v1",
                    available=True,
                    free_tier=True,
                    rate_limit=30,
                ),
            )

        # Google
        if settings.GOOGLE_AI_KEY:
            self._register_provider(
                LLMProvider.GOOGLE,
                providers.google,
                LLMConfig(
                    provider=LLMProvider.GOOGLE,
                    model=settings.GOOGLE_MODEL,
                    source="server_env",
                    api_key=settings.GOOGLE_AI_KEY,
                    base_url="https://generativelanguage.googleapis.com/v1beta",
                    available=True,
                    free_tier=True,
                    rate_limit=60,
                ),
            )

        # OpenAI
        if settings.OPENAI_API_KEY:
            self._register_provider(
                LLMProvider.OPENAI,
                providers.openai,
                LLMConfig(
                    provider=LLMProvider.OPENAI,
                    model=settings.OPENAI_MODEL,
                    source="server_env",
                    api_key=settings.OPENAI_API_KEY,
                    base_url="https://api.openai.com/v1",
                    available=True,
                    free_tier=False,
                    rate_limit=60,
                ),
            )

        # Anthropic
        if settings.ANTHROPIC_API_KEY:
            self._register_provider(
                LLMProvider.ANTHROPIC,
                providers.anthropic,
                LLMConfig(
                    provider=LLMProvider.ANTHROPIC,
                    model=settings.ANTHROPIC_MODEL,
                    source="server_env",
                    api_key=settings.ANTHROPIC_API_KEY,
                    base_url="https://api.anthropic.com/v1",
                    available=True,
                    free_tier=False,
                    rate_limit=60,
                ),
            )

        # NVIDIA NIM
        if settings.NVIDIA_API_KEY and settings.NIM_BASE_URL:
            self._register_provider(
                LLMProvider.NVIDIA_NIM,
                providers.nvidia_nim,
                LLMConfig(
                    provider=LLMProvider.NVIDIA_NIM,
                    model=settings.NIM_MODEL,
                    source="server_env",
                    api_key=settings.NVIDIA_API_KEY,
                    base_url=settings.NIM_BASE_URL,
                    available=True,
                    free_tier=False,
                    rate_limit=60,
                ),
            )

        # Ollama (local, no API key needed)
        self._register_provider(
            LLMProvider.OLLAMA,
            None,  # Uses legacy adapter
            LLMConfig(
                provider=LLMProvider.OLLAMA,
                model=settings.OLLAMA_MODEL,
                source="local_runtime",
                base_url=settings.OLLAMA_HOST,
                available=False,  # Checked at runtime
                free_tier=True,
            ),
        )

        # HuggingFace
        if settings.HUGGINGFACE_API_KEY:
            self._register_provider(
                LLMProvider.HUGGINGFACE,
                None,  # Uses legacy adapter
                LLMConfig(
                    provider=LLMProvider.HUGGINGFACE,
                    model=settings.HF_MODEL,
                    source="server_env",
                    api_key=settings.HUGGINGFACE_API_KEY,
                    base_url="https://api-inference.huggingface.co/models",
                    available=True,
                    free_tier=True,
                    rate_limit=10,
                ),
            )

        # FunctionGemma
        functiongemma_key = settings.FUNCTIONGEMMA_API_KEY or settings.HUGGINGFACE_API_KEY
        if functiongemma_key:
            self._register_provider(
                LLMProvider.FUNCTIONGEMMA,
                None,  # Uses legacy adapter
                LLMConfig(
                    provider=LLMProvider.FUNCTIONGEMMA,
                    model=get_default_provider_model("functiongemma", "google/functiongemma-270m-it"),
                    source="server_env",
                    api_key=functiongemma_key,
                    base_url="https://api-inference.huggingface.co/models",
                    available=True,
                    free_tier=True,
                    rate_limit=10,
                    max_tokens=512,
                    temperature=0.1,
                ),
            )

        # Template (built-in)
        self._register_provider(
            LLMProvider.TEMPLATE,
            None,
            LLMConfig(
                provider=LLMProvider.TEMPLATE,
                model=get_default_provider_model("template", "template-v1"),
                source="template_builtin",
                available=True,
                free_tier=True,
            ),
        )

    def _register_provider(self, provider: LLMProvider, provider_instance: Any, config: LLMConfig) -> None:
        """Register a provider with its config and new-style instance."""
        self._configs[provider] = config
        if provider_instance is not None:
            self._providers[provider] = provider_instance

    def get_provider_instance(self, provider: LLMProvider) -> Any | None:
        """Get the new-style provider instance for a provider."""
        return self._providers.get(provider)

    @property
    def providers(self) -> dict[LLMProvider, LLMConfig]:
        """Backward-compatible alias for _configs."""
        return self._configs

    def get_config(self, provider: LLMProvider) -> LLMConfig | None:
        """Get a provider config."""
        return self._configs.get(provider)

    def set_preferred_provider(self, provider: LLMProvider | None) -> None:
        """Set an org- or agent-scoped preferred provider."""
        self._preferred_provider = provider

    def set_preferred_provider_only(self, preferred_only: bool) -> None:
        """Control whether managed routing may fall back beyond the preferred provider."""
        self._preferred_provider_only = preferred_only

    def configure_priority(self, provider: LLMProvider, priority: int) -> None:
        """Override canonical ordering with a persisted priority value."""
        self._priority_overrides[provider] = priority

    def register(self, provider: LLMProvider, config: LLMConfig) -> None:
        """Register or replace a provider config (backward-compatible)."""
        self._configs[provider] = config

    def get(self, provider: LLMProvider) -> LLMConfig | None:
        """Get a single provider config (backward-compatible)."""
        return self._configs.get(provider)

    def set_temporary_config(self, provider: LLMProvider, config: LLMConfig) -> None:
        """Temporarily override a provider config, used by BYOK flows."""
        self._configs[provider] = config
        # Note: Provider instance not updated for temp configs

    def get_available(self, forced_provider: str | None = None) -> list[LLMConfig]:
        """Return available providers in canonical priority order."""
        provider_name = forced_provider or (
            self._preferred_provider.value if self._preferred_provider else None
        )
        if provider_name:
            try:
                provider = LLMProvider(provider_name.lower())
                config = self._configs.get(provider)
                if config and config.available:
                    return [config]
                if forced_provider is not None or self._preferred_provider_only:
                    return []
            except ValueError:
                logger.warning("[REEVU] Unknown forced provider: %s", provider_name)
                if forced_provider is not None:
                    return []

        available: list[LLMConfig] = []
        for provider in self.PRIORITY_ORDER:
            config = self._configs.get(provider)
            if config and config.available:
                available.append(config)

        canonical_index = {provider: index for index, provider in enumerate(self.PRIORITY_ORDER)}
        available.sort(
            key=lambda config: (
                self._priority_overrides.get(config.provider, inf),
                canonical_index.get(config.provider, len(self.PRIORITY_ORDER)),
            )
        )

        return available

    def get_health_status(self) -> dict[str, bool]:
        """Return availability state for each registered provider."""
        return {provider.value: config.available for provider, config in self._configs.items()}

    def get_routing_state(self) -> dict[str, str | bool | None]:
        """Describe the currently configured routing posture."""
        preferred_provider = self._preferred_provider.value if self._preferred_provider else None
        if preferred_provider and self._preferred_provider_only:
            selection_mode = "preferred_only"
        elif preferred_provider:
            selection_mode = "preferred_with_fallback"
        else:
            selection_mode = "priority_order"

        return {
            "preferred_provider": preferred_provider,
            "preferred_provider_only": self._preferred_provider_only,
            "selection_mode": selection_mode,
        }

    def create_model(self, provider: LLMProvider, model_id: str | None = None) -> Any | None:
        """Create a model instance using the new provider packages."""
        provider_instance = self._providers.get(provider)
        config = self._configs.get(provider)

        if provider_instance is None or config is None:
            return None

        model = model_id or config.model

        from app.modules.ai.adapters.providers.openai_compatible import OpenAICompatibleProvider
        if isinstance(provider_instance, OpenAICompatibleProvider):
            return provider_instance.model(model)
        elif hasattr(provider_instance, "model"):
            return provider_instance.model(model)
        return None