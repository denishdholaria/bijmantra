"""OpenCode Zen (Big Pickle) provider adapter.

Purpose: expose Big Pickle (`big-pickle`) as a REEVU option through the
OpenAI-compatible Zen endpoint `https://opencode.ai/zen/v1/chat/completions`.

Mental model:
    REEVU messages
      -> OpenAI-compatible /chat/completions + Zen session headers
      -> Big Pickle completion chunks

Responsibilities:
- Send `model`, `messages`, `max_tokens`, `temperature` like OpenAIAdapter.
- Attach Zen free-tier headers (`X-Session-Id`, `x-session-affinity`,
  `x-opencode-session`, `x-opencode-client`, `User-Agent`). Without them Zen
  rejects `Bearer public` with "free tier can only be used in OpenCode".
- Never log the API key.

Non-responsibilities:
- No provider selection, routing, or fallback (owned by ProviderRegistry/engine).
- No persistence of keys or session IDs.

Failure modes:
- 401/429/5xx bubble as None (non-stream) or `[Error: ...]` chunk (stream),
  matching existing adapter behaviour.
- Free `public` key is rate-limited; paid Zen key raises limits.

Verification: backend unit tests for registry/catalog + manual
`POST /api/v2/chat/stream` with provider `opencode_zen`.
"""

from __future__ import annotations

import json
import logging
import uuid
from collections.abc import AsyncGenerator, Awaitable, Callable

from app.modules.ai.adapters.base import IProviderAdapter
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider


logger = logging.getLogger(__name__)


def _zen_session_headers(api_key: str | None) -> dict[str, str]:
    """Build headers Zen requires for free-tier (`public`) calls."""
    session_id = f"ses_{uuid.uuid4().hex}"
    return {
        "Authorization": f"Bearer {api_key or 'public'}",
        "Content-Type": "application/json",
        "User-Agent": "bijmantra-reevu/zen",
        "X-Session-Id": session_id,
        "x-session-affinity": session_id,
        "x-opencode-session": session_id,
        "x-opencode-client": "bijmantra-reevu",
    }


class OpencodeZenAdapter(IProviderAdapter):
    """Adapter for OpenCode Zen Big Pickle (OpenAI-compatible)."""

    def __init__(self, get_client: Callable[[], Awaitable[object]]) -> None:
        self._get_client = get_client

    @property
    def provider(self) -> LLMProvider:
        return LLMProvider.OPENCODE_ZEN

    async def call(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig,
    ) -> LLMCallResult | None:
        try:
            client = await self._get_client()
            response = await client.post(
                f"{config.base_url}/chat/completions",
                headers=_zen_session_headers(config.api_key),
                json={
                    "model": config.model,
                    "messages": messages,
                    "max_tokens": config.max_tokens,
                    "temperature": config.temperature,
                },
            )

            if response.status_code == 200:
                data = response.json()
                usage = data.get("usage", {})
                content = data["choices"][0]["message"]["content"].strip()
                return LLMCallResult(
                    content=content,
                    model_from_response=data.get("model"),
                    tokens_used=usage.get("total_tokens"),
                    input_tokens=usage.get("prompt_tokens"),
                    output_tokens=usage.get("completion_tokens"),
                )
            logger.error("[REEVU] OpencodeZen unexpected status %s", response.status_code)
            return None
        except Exception as e:
            logger.error("[REEVU] OpencodeZen error: %s", e)
            raise e

    async def stream(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig,
    ) -> AsyncGenerator[str]:
        try:
            client = await self._get_client()
            async with client.stream(
                "POST",
                f"{config.base_url}/chat/completions",
                headers=_zen_session_headers(config.api_key),
                json={
                    "model": config.model,
                    "messages": messages,
                    "max_tokens": config.max_tokens,
                    "temperature": config.temperature,
                    "stream": True,
                },
            ) as response:
                async for line in response.aiter_lines():
                    if line.startswith("data: "):
                        data_str = line[6:]
                        if data_str == "[DONE]":
                            break
                        try:
                            data = json.loads(data_str)
                            delta = data.get("choices", [{}])[0].get("delta", {})
                            if "content" in delta:
                                yield delta["content"]
                        except json.JSONDecodeError:
                            continue
        except Exception as e:
            logger.error("[REEVU] OpencodeZen streaming error: %s", e)
            yield f"[Error: {str(e)}]"
