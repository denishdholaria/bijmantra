"""OpenAI Responses API Protocol.

Ported from OpenCode's protocols/openai-responses.ts and providers/openai/responses.ts.
Supports structured outputs, reasoning, and hosted tools for o1, o3, GPT-4o, GPT-5 models.
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig

logger = logging.getLogger(__name__)


@dataclass
class OpenAIResponsesOptions(ProtocolOptions):
    """OpenAI Responses API-specific options."""

    # Responses API specific options
    reasoning_effort: Optional[str] = None  # "low", "medium", "high"
    text_verbosity: Optional[str] = None  # "low", "medium", "high"
    store: bool = True
    metadata: Optional[dict[str, str]] = None
    include: Optional[list[str]] = None  # e.g., ["reasoning.encrypted_content"]
    tools: Optional[list[dict]] = None
    tool_choice: Optional[str] = None  # "auto", "required", "none"
    parallel_tool_calls: bool = True
    truncation: Optional[str] = None  # "auto", "disabled"
    max_output_tokens: Optional[int] = None
    metadata: Optional[dict[str, str]] = None
    include: Optional[list[str]] = None  # e.g., ["reasoning.encrypted_content"]
    tools: Optional[list[dict]] = None
    tool_choice: Optional[str] = None  # "auto", "required", "none"
    parallel_tool_calls: bool = True
    truncation: Optional[str] = None  # "auto", "disabled"
    max_output_tokens: Optional[int] = None


class OpenAIResponsesProtocol(Protocol[OpenAIResponsesOptions]):
    """OpenAI Responses API protocol."""

    DEFAULT_BASE_URL = "https://api.openai.com/v1"
    PROTOCOL_NAME = "openai-responses"

    def build_auth_headers(self, api_key: Optional[str], organization: Optional[str] = None, project: Optional[str] = None, **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        if organization:
            headers["OpenAI-Organization"] = organization
        if project:
            headers["OpenAI-Project"] = project
        headers.update(extra)
        return headers

    def _convert_messages(self, messages: list[dict[str, str]]) -> list[dict[str, Any]]:
        """Convert standard messages to Responses API format."""
        input_messages = []
        for msg in messages:
            if msg["role"] == "system":
                # System messages become developer messages in Responses API
                input_messages.append({"role": "developer", "content": msg["content"]})
            else:
                input_messages.append({"role": msg["role"], "content": msg["content"]})
        return input_messages

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: OpenAIResponsesOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        input_messages = self._convert_messages(messages)

        body: dict[str, Any] = {
            "model": model,
            "input": input_messages,
            "max_output_tokens": options.max_output_tokens or options.max_tokens,
            "temperature": options.temperature,
            "store": options.store,
        }

        if options.reasoning_effort:
            body["reasoning"] = {"effort": options.reasoning_effort}
        if options.text_verbosity:
            body["text"] = {"verbosity": options.text_verbosity}
        if options.metadata:
            body["metadata"] = options.metadata
        if options.include:
            body["include"] = options.include
        if options.tools:
            body["tools"] = options.tools
        if options.tool_choice:
            body["tool_choice"] = options.tool_choice
        if options.parallel_tool_calls is not None:
            body["parallel_tool_calls"] = options.parallel_tool_calls
        if options.truncation:
            body["truncation"] = options.truncation

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/responses",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: OpenAIResponsesOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.body["stream"] = True
        return request

    def parse_response(self, data: dict[str, Any]) -> LLMCallResult:
        usage = data.get("usage", {})
        output = data.get("output", [])
        content = ""
        tool_calls = []

        for item in output:
            if item.get("type") == "message":
                for content_item in item.get("content", []):
                    if content_item.get("type") == "output_text":
                        content += content_item.get("text", "")
            elif item.get("type") == "function_call":
                tool_calls.append(item)

        return LLMCallResult(
            content=content.strip(),
            model_from_response=data.get("model"),
            tokens_used=usage.get("total_tokens"),
            input_tokens=usage.get("input_tokens"),
            output_tokens=usage.get("output_tokens"),
        )

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        if data_str == "[DONE]":
            return StreamChunk(is_final=True)
        try:
            data = json.loads(data_str)

            # Handle different event types
            event_type = data.get("type")

            if event_type == "response.output_text.delta":
                return StreamChunk(content=data.get("delta", ""))

            if event_type == "response.output_text.annotation":
                # Annotation - could be citation, etc.
                pass

            if event_type == "response.function_call_arguments.delta":
                # Tool call arguments streaming
                pass

            if event_type == "response.function_call_arguments.done":
                # Tool call complete
                pass

            if event_type == "response.reasoning.delta":
                # Reasoning streaming
                return StreamChunk(content=data.get("delta", ""), provider_metadata={"type": "reasoning"})

            if event_type == "response.reasoning.done":
                pass

            if event_type == "response.completed":
                response = data.get("response", {})
                usage = response.get("usage", {})
                return StreamChunk(
                    is_final=True,
                    usage={
                        "total_tokens": usage.get("total_tokens"),
                        "input_tokens": usage.get("input_tokens"),
                        "output_tokens": usage.get("output_tokens"),
                    },
                    model=response.get("model"),
                )

            if event_type == "response.failed":
                return StreamChunk(
                    error=data.get("response", {}).get("error", {}).get("message", "Unknown error"),
                    is_final=True,
                )

            if event_type == "response.incomplete":
                return StreamChunk(
                    error="Response incomplete",
                    is_final=True,
                )

        except json.JSONDecodeError:
            pass
        return None


__all__ = ["OpenAIResponsesProtocol", "OpenAIResponsesOptions"]