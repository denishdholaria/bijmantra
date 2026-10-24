"""Speech/TTS and Transcription Protocols.

Ported from OpenCode's speech and transcription protocols.
Supports: OpenAI TTS/Whisper, ElevenLabs, Cartesia, Deepgram, Google, Azure, AWS
"""

from __future__ import annotations

import json
import logging
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.adapters.media import Asset
from app.modules.ai.services.provider_types import LLMConfig

logger = logging.getLogger(__name__)


# ---------------------------------------------------------------------------
# Speech/TTS Protocols
# ---------------------------------------------------------------------------

class SpeechOptions(ProtocolOptions):
    """Speech generation options."""

    text: str = ""
    model: str = ""
    voice: str = "alloy"
    response_format: str = "mp3"  # mp3, opus, aac, flac, wav, pcm
    speed: float = 1.0


class OpenAISpeechProtocol(Protocol[SpeechOptions]):
    """OpenAI TTS protocol."""

    DEFAULT_BASE_URL = "https://api.openai.com/v1"
    PROTOCOL_NAME = "openai-speech"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: SpeechOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        text = options.text
        if not text and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    text = msg["content"]
                    break

        body = {
            "model": model or "tts-1",
            "input": text,
            "voice": options.voice,
            "response_format": options.response_format,
            "speed": options.speed,
        }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/audio/speech",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: SpeechOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: Any) -> Asset:
        """Parse audio response."""
        from app.modules.ai.adapters.media import asset_bytes

        if isinstance(data, bytes):
            return asset_bytes(data, "audio/mpeg")
        # For streaming responses, data might be the raw response object
        return asset_bytes(b"", "audio/mpeg")

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        # TTS can stream audio chunks
        return None


class ElevenLabsSpeechProtocol(Protocol[SpeechOptions]):
    """ElevenLabs TTS protocol."""

    DEFAULT_BASE_URL = "https://api.elevenlabs.io/v1"
    PROTOCOL_NAME = "elevenlabs-speech"

    def __init__(self, voice_id: str = "21m00Tcm4TlvDq8ikWAM") -> None:
        super().__init__()
        self.voice_id = voice_id

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["xi-api-key"] = api_key
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: SpeechOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        text = options.text
        if not text and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    text = msg["content"]
                    break

        body = {
            "text": text,
            "model_id": model or "eleven_monolingual_v1",
            "voice_settings": {
                "stability": 0.5,
                "similarity_boost": 0.5,
            },
        }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/text-to-speech/{options.voice or self.voice_id}",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: SpeechOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.headers["Accept"] = "audio/mpeg"
        return request

    def parse_response(self, data: Any) -> Asset:
        from app.modules.ai.adapters.media import asset_bytes
        if isinstance(data, bytes):
            return asset_bytes(data, "audio/mpeg")
        return asset_bytes(b"", "audio/mpeg")

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


class CartesiaSpeechProtocol(Protocol[SpeechOptions]):
    """Cartesia TTS protocol."""

    DEFAULT_BASE_URL = "https://api.cartesia.ai"
    PROTOCOL_NAME = "cartesia-speech"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json", "Cartesia-Version": "2024-06-10"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: SpeechOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        text = options.text
        if not text and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    text = msg["content"]
                    break

        body = {
            "model_id": model or "sonic-english",
            "transcript": text,
            "voice": {"mode": "id", "id": options.voice},
            "output_format": {"container": "mp3", "encoding": "mp3", "sample_rate": 22050},
        }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/tts/bytes",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: SpeechOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: Any) -> Asset:
        from app.modules.ai.adapters.media import asset_bytes
        if isinstance(data, bytes):
            return asset_bytes(data, "audio/mpeg")
        return asset_bytes(b"", "audio/mpeg")

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


# ---------------------------------------------------------------------------
# Transcription Protocols
# ---------------------------------------------------------------------------

class TranscriptionOptions(ProtocolOptions):
    """Transcription options."""

    model: str = ""
    language: Optional[str] = None
    prompt: Optional[str] = None
    response_format: str = "json"  # json, text, srt, vtt, verbose_json
    temperature: float = 0.0
    timestamp_granularities: list[str] = []  # segment, word


class OpenAITranscriptionProtocol(Protocol[TranscriptionOptions]):
    """OpenAI Whisper transcription protocol."""

    DEFAULT_BASE_URL = "https://api.openai.com/v1"
    PROTOCOL_NAME = "openai-transcription"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: TranscriptionOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # For transcription, the audio file is in messages or config
        audio_asset = config.get("audio_asset") if hasattr(config, "get") else None
        if not audio_asset and hasattr(config, "audio_asset"):
            audio_asset = config.audio_asset

        if not audio_asset:
            raise ValueError("No audio asset provided for transcription")

        # Build multipart form data
        # In practice, this would use aiohttp's FormData
        body = {
            "model": model or "whisper-1",
            "response_format": options.response_format,
            "temperature": options.temperature,
        }

        if options.language:
            body["language"] = options.language
        if options.prompt:
            body["prompt"] = options.prompt
        if options.timestamp_granularities:
            body["timestamp_granularities[]"] = options.timestamp_granularities

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/audio/transcriptions",
            headers=auth_headers,
            body=body,
            metadata={"audio_asset": audio_asset, "multipart": True},
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: TranscriptionOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: Any) -> dict:
        """Parse transcription response."""
        if isinstance(data, dict):
            return data
        return {"text": str(data)}

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


class DeepgramTranscriptionProtocol(Protocol[TranscriptionOptions]):
    """Deepgram transcription protocol."""

    DEFAULT_BASE_URL = "https://api.deepgram.com/v1"
    PROTOCOL_NAME = "deepgram-transcription"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "audio/wav"}  # Default, can be overridden
        if api_key:
            headers["Authorization"] = f"Token {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: TranscriptionOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        audio_asset = getattr(config, "audio_asset", None)
        if not audio_asset:
            raise ValueError("No audio asset provided for transcription")

        params = {
            "model": model or "nova-2",
            "smart_format": True,
            "punctuate": True,
        }

        if options.language:
            params["language"] = options.language
        if options.prompt:
            params["prompt"] = options.prompt

        query = "&".join(f"{k}={v}" for k, v in params.items())

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/listen?{query}",
            headers=auth_headers,
            body=None,
            metadata={"audio_asset": audio_asset, "raw_body": True},
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: TranscriptionOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: Any) -> dict:
        if isinstance(data, dict):
            results = data.get("results", {})
            channels = results.get("channels", [])
            if channels:
                alternatives = channels[0].get("alternatives", [])
                if alternatives:
                    return {"text": alternatives[0].get("transcript", "")}
        return {"text": ""}

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        # Deepgram supports streaming transcription
        return None


class GoogleTranscriptionProtocol(Protocol[TranscriptionOptions]):
    """Google Speech-to-Text protocol."""

    DEFAULT_BASE_URL = "https://speech.googleapis.com/v1"
    PROTOCOL_NAME = "google-transcription"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: TranscriptionOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        audio_asset = getattr(config, "audio_asset", None)
        if not audio_asset:
            raise ValueError("No audio asset provided for transcription")

        body = {
            "config": {
                "encoding": "LINEAR16",
                "sampleRateHertz": 16000,
                "languageCode": options.language or "en-US",
                "enableAutomaticPunctuation": True,
            },
            "audio": {"content": ""},  # Filled by transport
        }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/speech:recognize?key={api_key}" if api_key else f"{self.base_url}/speech:recognize",
            headers=auth_headers,
            body=body,
            metadata={"audio_asset": audio_asset},
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: TranscriptionOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: Any) -> dict:
        if isinstance(data, dict):
            results = data.get("results", [])
            transcripts = []
            for result in results:
                alternatives = result.get("alternatives", [])
                if alternatives:
                    transcripts.append(alternatives[0].get("transcript", ""))
            return {"text": " ".join(transcripts)}
        return {"text": ""}

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


# Factory functions
def create_openai_speech_protocol() -> OpenAISpeechProtocol:
    return OpenAISpeechProtocol()


def create_elevenlabs_speech_protocol(voice_id: str = "21m00Tcm4TlvDq8ikWAM") -> ElevenLabsSpeechProtocol:
    return ElevenLabsSpeechProtocol(voice_id)


def create_cartesia_speech_protocol() -> CartesiaSpeechProtocol:
    return CartesiaSpeechProtocol()


def create_openai_transcription_protocol() -> OpenAITranscriptionProtocol:
    return OpenAITranscriptionProtocol()


def create_deepgram_transcription_protocol() -> DeepgramTranscriptionProtocol:
    return DeepgramTranscriptionProtocol()


def create_google_transcription_protocol() -> GoogleTranscriptionProtocol:
    return GoogleTranscriptionProtocol()


__all__ = [
    "SpeechOptions",
    "OpenAISpeechProtocol",
    "ElevenLabsSpeechProtocol",
    "CartesiaSpeechProtocol",
    "TranscriptionOptions",
    "OpenAITranscriptionProtocol",
    "DeepgramTranscriptionProtocol",
    "GoogleTranscriptionProtocol",
    "create_openai_speech_protocol",
    "create_elevenlabs_speech_protocol",
    "create_cartesia_speech_protocol",
    "create_openai_transcription_protocol",
    "create_deepgram_transcription_protocol",
    "create_google_transcription_protocol",
]