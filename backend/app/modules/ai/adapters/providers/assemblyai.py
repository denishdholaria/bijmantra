"""AssemblyAI Transcription Provider Package.

Supports AssemblyAI transcription API with:
- Real-time streaming transcription
- Speaker diarization
- Entity detection
- Chapter detection
- Auto-chapters
- Sentiment analysis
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

PROVIDER_NAME = "assemblyai"


@dataclass
class AssemblyAITranscriptionOptions:
    """AssemblyAI-specific transcription options."""

    # AssemblyAI-specific parameters
    language_code: Optional[str] = None  # e.g., "en", "es", "fr"
    speech_model: str = "best"  # "best", "nano"
    punctuate: bool = True
    format_text: bool = True
    dual_channel: Optional[bool] = None
    speaker_labels: bool = False
    speakers_expected: Optional[int] = None
    auto_chapters: bool = False
    entity_detection: bool = False
    sentiment_analysis: bool = False
    content_safety: bool = False
    iab_categories: bool = False
    auto_highlights: bool = False
    filter_profanity: bool = False
    redact_pii: bool = False
    redact_pii_audio: bool = False
    redact_pii_policies: Optional[list[str]] = None
    word_boost: Optional[list[str]] = None
    boost_param: Optional[str] = None
    end_utterance_silence_threshold: Optional[int] = None
    disable_partial_transcripts: bool = False


class AssemblyAIProvider:
    """Configured AssemblyAI transcription provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        # Use OpenAI-compatible transcription protocol as base
        # but with AssemblyAI endpoint
        from app.modules.ai.adapters.protocols import OpenAITranscriptionProtocol
        self._protocol = OpenAITranscriptionProtocol(
            base_url=settings.base_url or "https://api.assemblyai.com/v2",
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: AssemblyAITranscriptionOptions | None = None) -> LanguageModel:
        """Create an AssemblyAI transcription model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: Optional[Any] = None,
) -> 'AssemblyAIProvider':
    """Configure an AssemblyAI transcription provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url or "https://api.assemblyai.com/v2",
        default_options=default_options.__dict__ if default_options else {},
    )
    return AssemblyAIProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> 'LanguageModel':
    """Create an AssemblyAI transcription model directly."""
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

    if settings.ASSEMBLYAI_API_KEY:
        _default_provider = configure(
            api_key=settings.ASSEMBLYAI_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider