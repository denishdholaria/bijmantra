"""Google Gemini protocol implementation."""

from __future__ import annotations

import json
import logging
import urllib.parse
from typing import Any

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)

logger = logging.getLogger(__name__)


class GoogleGeminiOptions(ProtocolOptions):
    """Google Gemini-specific options."""

    top_p: float | None = None
    top_k: int | None = None
    candidate_count: int = 1


class GoogleGeminiProtocol(Protocol[GoogleGeminiOptions]):
    """Google Gemini API protocol."""

    DEFAULT_BASE_URL = "https://generativelanguage.googleapis.com/v1beta"
    PROTOCOL_NAME = "google-gemini"

    def build_auth_headers(self, api_key: str | None, **extra: str) -> dict[str, str]:
        # Google uses API key as query parameter, not header
        headers = {"Content-Type": "application/json"}
        headers.update(extra)
        return headers

    def _convert_messages(self, messages: list[dict[str, str]]) -> tuple[list[dict[str, Any]], str | None]:
        """Convert OpenAI-style messages to Gemini format."""
        contents = []
        system_instruction = None

        for msg in messages:
            if msg["role"] == "system":
                system_instruction = msg["content"]
            else:
                role = "user" if msg["role"] == "user" else "model"
                contents.append(
                    {
                        "role": role,
                        "parts": [{"text": msg["content"]}],
                    }
                )
        return contents, system_instruction

    def _build_generation_config(self, options: GoogleGeminiOptions) -> dict[str, Any]:
        config = {
            "maxOutputTokens": options.max_tokens,
            "temperature": options.temperature,
        }
        if options.top_p is not None:
            config["topP"] = options.top_p
        if options.top_k is not None:
            config["topK"] = options.top_k
        if options.candidate_count != 1:
            config["candidateCount"] = options.candidate_count
        return config

    def _build_url(self, model: str, api_key: str, streaming: bool = False) -> str:
        safe_model = urllib.parse.quote(model)
        method = "streamGenerateContent" if streaming else "generateContent"
        return f"{self.base_url}/models/{safe_model}:{method}?key={api_key}"

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: GoogleGeminiOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        contents, system_instruction = self._convert_messages(messages)

        body: dict[str, Any] = {
            "contents": contents,
            "generationConfig": self._build_generation_config(options),
        }
        if system_instruction:
            body["systemInstruction"] = {"parts": [{"text": system_instruction}]}

        return PreparedRequest(
            method="POST",
            url=self._build_url(model, config.api_key or "", streaming=False),
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: GoogleGeminiOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.url = self._build_url(model, config.api_key or "", streaming=True)
        # For streaming, use alt=sse
        request.url += "&alt=sse"
        return request

    def parse_response(self, data: dict[str, Any]) -> Any:
        from app.modules.ai.services.provider_types import LLMCallResult
        usage = data.get("usageMetadata", {})
        candidates = data.get("candidates", [])
        content = ""
        if candidates:
            parts = candidates[0].get("content", {}).get("parts", [])
            if parts:
                content = parts[0].get("text", "").strip()
        return LLMCallResult(
            content=content,
            model_from_response=data.get("modelVersion") or data.get("model"),
            tokens_used=usage.get("totalTokenCount"),
            input_tokens=usage.get("promptTokenCount"),
            output_tokens=usage.get("candidatesTokenCount"),
        )

    def parse_stream_chunk(self, line: str) -> StreamChunk | None:
        line = line.strip()
        if not line:
            return None

        if line.startswith("data: "):
            line = line[6:]

        if not line:
            return None

        try:
            data = json.loads(line)
            if "error" in data:
                return StreamChunk(
                    error=data["error"].get("message", "Unknown error"),
                    is_final=True,
                )
            candidates = data.get("candidates", [])
            if candidates:
                parts = candidates[0].get("content", {}).get("parts", [])
                if parts:
                    text = parts[0].get("text", "")
                    if text:
                        return StreamChunk(content=text)
        except json.JSONDecodeError:
            logger.debug("Skipping non-JSON line: %s", line[:100])
        return None