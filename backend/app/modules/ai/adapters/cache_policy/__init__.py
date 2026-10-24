"""Cache Policy for Provider Requests.

Ported from OpenCode's cache-policy.ts.
Automatically manages prompt caching for providers that support it
(Anthropic, OpenAI, Google, etc.).
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field
from typing import Any, Optional

logger = logging.getLogger(__name__)


@dataclass
class CacheControl:
    """Cache control directive for a message block."""

    type: str = "ephemeral"  # "ephemeral" or "persistent"
    ttl: Optional[str] = None  # e.g., "1h", "24h"


@dataclass
class CachePolicyConfig:
    """Configuration for cache policy."""

    # Minimum tokens to consider caching (below this, not worth it)
    min_cache_tokens: int = 1024

    # Cache system prompts by default
    cache_system_prompts: bool = True

    # Cache long user messages
    cache_long_messages: bool = True
    long_message_threshold: int = 2048

    # Cache tools/schemas
    cache_tools: bool = True

    # Provider-specific overrides
    provider_overrides: dict[str, dict[str, Any]] = field(default_factory=dict)


# Default configuration
DEFAULT_CACHE_POLICY = CachePolicyConfig(
    min_cache_tokens=1024,
    cache_system_prompts=True,
    cache_long_messages=True,
    long_message_threshold=2048,
    cache_tools=True,
    provider_overrides={
        "anthropic": {
            "cache_system_prompts": True,
            "cache_tools": True,
            "type": "ephemeral",
        },
        "openai": {
            # OpenAI uses automatic caching, no explicit control
            "cache_system_prompts": False,
        },
        "google": {
            # Google uses context caching API separately
            "cache_system_prompts": False,
        },
    },
)


def apply_cache_policy(
    messages: list[dict],
    provider: str,
    config: Optional[CachePolicyConfig] = None,
) -> list[dict]:
    """Apply cache policy to request messages.

    Adds cache_control to messages that should be cached based on policy.
    """
    config = config or DEFAULT_CACHE_POLICY
    provider_config = config.provider_overrides.get(provider, {})

    # Skip if provider doesn't support explicit caching
    if provider_config.get("cache_system_prompts") is False and provider_config.get("cache_tools") is False:
        return messages

    messages = list(messages)
    modified = False

    for i, message in enumerate(messages):
        # Skip if already has cache_control
        if message.get("cache_control"):
            continue

        content = message.get("content", "")
        role = message.get("role", "")

        # Estimate tokens (rough approximation)
        token_estimate = len(str(content)) // 4

        should_cache = False
        cache_type = "ephemeral"

        if role == "system" and config.cache_system_prompts:
            if provider_config.get("cache_system_prompts", True):
                should_cache = token_estimate >= config.min_cache_tokens
                cache_type = provider_config.get("type", "ephemeral")

        elif role == "user" and config.cache_long_messages:
            if token_estimate >= config.long_message_threshold:
                should_cache = True
                cache_type = "ephemeral"

        # Check for tool definitions in message
        if message.get("tool_calls") and config.cache_tools:
            if provider_config.get("cache_tools", True):
                should_cache = True
                cache_type = provider_config.get("type", "ephemeral")

        if should_cache:
            messages[i] = {**message, "cache_control": {"type": cache_type}}
            modified = True
            logger.debug(f"Added cache_control to message {i} (role={role}, ~{token_estimate} tokens)")

    return messages


def get_cache_usage(response: dict, provider: str) -> dict[str, int]:
    """Extract cache usage from provider response."""
    usage = {}

    if provider == "anthropic":
        usage["cache_read"] = response.get("usage", {}).get("cache_read_input_tokens", 0)
        usage["cache_write"] = response.get("usage", {}).get("cache_creation_input_tokens", 0)
    elif provider == "openai":
        # OpenAI reports cached tokens in prompt_tokens_details
        details = response.get("usage", {}).get("prompt_tokens_details", {})
        usage["cache_read"] = details.get("cached_tokens", 0)
        usage["cache_write"] = 0  # OpenAI doesn't report cache writes
    elif provider == "google":
        # Google reports via context caching API
        usage["cache_read"] = response.get("usageMetadata", {}).get("cachedContentTokenCount", 0)
        usage["cache_write"] = 0

    return usage


__all__ = [
    "CacheControl",
    "CachePolicyConfig",
    "DEFAULT_CACHE_POLICY",
    "apply_cache_policy",
    "get_cache_usage",
]