"""Deepgram Speech Provider Package.

Supports Deepgram text-to-speech API with:
- High quality neural voices
- Multiple voice models (Aura, etc.)
- Streaming audio output
- Custom pronunciation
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
from app.modules.ai.adapters.protocols import OpenAISpeechProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "deepgram_speech"


@dataclass
class DeepgramSpeechOptions:
    """Deepgram-specific speech options."""

    # Deepgram-specific parameters
    model: str = "aura-asteria-en"  # Aura voice models
    encoding: str = "mp3"  # "mp3", "wav", "opus", "flac"
    sample_rate: int = 24000
    container: Optional[str] = None  # "none", "wav", "mp3"
    pronunciation_dictionary: Optional[dict] = None
    punctuate: bool = True
    profanity_filter: bool = False


class DeepgramSpeechProvider:
    """Configured Deepgram speech provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        # Use custom protocol for Deepgram TTS
        from app.modules.ai.adapters.protocols import OpenAISpeechProtocol
        self._protocol = OpenAISpeechProtocol(
            base_url=settings.base_url or "https://api.deepgram.com/v1",
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: DeepgramSpeechOptions | None = None) -> LanguageModel:
        """Create a Deepgram speech model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: Optional[Any] = None,
) -> 'DeepgramSpeechProvider':
    """Configure a Deepgram speech provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url or "https://api.deepgram.com/v1",
        default_options=default_options.__dict__ if default_options else {},
    )
    return DeepgramSpeechProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> 'LanguageModel':
    """Create a Deepgram speech model directly."""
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

    if settings.DEEPGRAM_API_KEY:
        _default_provider = configure(
            api_key=settings.DEEPGRAM_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider