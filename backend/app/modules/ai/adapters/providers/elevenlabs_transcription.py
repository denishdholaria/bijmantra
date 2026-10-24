"""ElevenLabs Transcription Provider Package.

Supports ElevenLabs speech-to-text API with:
- High accuracy transcription
- Speaker diarization
- Language detection
- Timestamps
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
from app.modules.ai.adapters.protocols import OpenAITranscriptionProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "elevenlabs_transcription"


@dataclass
class ElevenLabsTranscriptionOptions:
    """ElevenLabs-specific transcription options."""

    # ElevenLabs-specific parameters
    model_id: str = "scribe_v1"  # "scribe_v1"
    language_code: Optional[str] = None  # ISO 639-1 code
    tag_audio_events: bool = False
    diarize: bool = False
    num_speakers: Optional[int] = None
    timestamps_granularity: str = "word"  # "word", "segment"
    timestamp_format: str = "seconds"  # "seconds", "milliseconds"


class ElevenLabsTranscriptionProvider:
    """Configured ElevenLabs transcription provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        # Use custom protocol for ElevenLabs transcription
        from app.modules.ai.adapters.protocols import OpenAITranscriptionProtocol
        self._protocol = OpenAITranscriptionProtocol(
            base_url=settings.base_url or "https://api.elevenlabs.io/v1",
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: ElevenLabsTranscriptionOptions | None = None) -> LanguageModel:
        """Create an ElevenLabs transcription model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: Optional[Any] = None,
) -> 'ElevenLabsTranscriptionProvider':
    """Configure an ElevenLabs transcription provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url or "https://api.elevenlabs.io/v1",
        default_options=default_options.__dict__ if default_options else {},
    )
    return ElevenLabsTranscriptionProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> 'LanguageModel':
    """Create an ElevenLabs transcription model directly."""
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

    if settings.ELEVENLABS_API_KEY:
        _default_provider = configure(
            api_key=settings.ELEVENLABS_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider