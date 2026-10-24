"""AWS Bedrock Converse API Protocol.

Supports: Anthropic Claude, Amazon Titan, Meta Llama, Cohere, Mistral, AI21
"""

from __future__ import annotations

import json
import logging
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    OpenAICompatibleProtocolBase,
    PreparedRequest,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig

logger = logging.getLogger(__name__)


class BedrockConverseOptions(ProtocolOptions):
    """Bedrock-specific options."""

    thinking_budget: Optional[int] = None
    stop_sequences: Optional[list[str]] = None
    top_p: Optional[float] = None
    top_k: Optional[int] = None


class BedrockConverseProtocol(OpenAICompatibleProtocolBase):
    """AWS Bedrock Converse API protocol."""

    PROTOCOL_NAME = "bedrock-converse"

    def __init__(self, region: str = "us-east-1") -> None:
        # Bedrock doesn't use a single base URL - it's per-region
        super().__init__(f"https://bedrock-runtime.{region}.amazonaws.com")

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        # Bedrock uses AWS SigV4 auth, not Bearer tokens
        # The actual signing is done by the transport layer
        headers = {"Content-Type": "application/json"}
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: BedrockConverseOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # Convert messages to Bedrock format
        bedrock_messages = []
        system = None

        for msg in messages:
            if msg["role"] == "system":
                system = msg["content"]
            else:
                role = "user" if msg["role"] == "user" else "assistant"
                bedrock_messages.append({
                    "role": role,
                    "content": [{"text": msg["content"]}],
                })

        body: dict[str, Any] = {
            "modelId": model,
            "messages": bedrock_messages,
            "inferenceConfig": {
                "maxTokens": options.max_tokens,
                "temperature": options.temperature,
            },
        }

        if system:
            body["system"] = [{"text": system}]

        if options.stop_sequences:
            body["inferenceConfig"]["stopSequences"] = options.stop_sequences

        if options.top_p is not None:
            body["inferenceConfig"]["topP"] = options.top_p

        if options.top_k is not None:
            body["additionalModelRequestFields"] = {"top_k": options.top_k}

        if options.thinking_budget:
            body["additionalModelRequestFields"] = {
                **body.get("additionalModelRequestFields", {}),
                "thinking": {"type": "enabled", "budget_tokens": options.thinking_budget},
            }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/model/{model}/converse",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: BedrockConverseOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.url = request.url.replace("/converse", "/converse-stream")
        return request

    def parse_response(self, data: dict[str, Any]) -> LLMCallResult:
        output = data.get("output", {})
        message = output.get("message", {})
        content = message.get("content", [])

        text = ""
        for block in content:
            if "text" in block:
                text += block["text"]

        usage = data.get("usage", {})
        return LLMCallResult(
            content=text.strip(),
            model_from_response=data.get("modelId"),
            tokens_used=usage.get("totalTokens"),
            input_tokens=usage.get("inputTokens"),
            output_tokens=usage.get("outputTokens"),
        )

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        # Bedrock stream uses JSON lines (not SSE)
        line = line.strip()
        if not line:
            return None

        try:
            data = json.loads(line)

            # Handle different event types
            if "contentBlockDelta" in data:
                delta = data["contentBlockDelta"].get("delta", {})
                if "text" in delta:
                    return StreamChunk(content=delta["text"])

            if "contentBlockStop" in data:
                return StreamChunk(is_final=True)

            if "metadata" in data:
                metadata = data["metadata"]
                usage = metadata.get("usage", {})
                return StreamChunk(
                    is_final=True,
                    usage={
                        "total_tokens": usage.get("totalTokens"),
                        "input_tokens": usage.get("inputTokens"),
                        "output_tokens": usage.get("outputTokens"),
                    },
                    model=metadata.get("modelId"),
                )

            if "amazon-bedrock-trace" in data:
                # Trace events - ignore for now
                pass

        except json.JSONDecodeError:
            pass

        return None


__all__ = ["BedrockConverseProtocol", "BedrockConverseOptions"]