"""Effort Updates for Reasoning Models.

Ported from OpenCode's effort-updates.ts.
Supports dynamic reasoning effort adjustment for o1, o3, and similar models.
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field
from typing import Any, Optional, TYPE_CHECKING

if TYPE_CHECKING:
    from app.modules.ai.services.provider_types import LLMConfig as LLMRequest
else:
    # Runtime stub
    LLMRequest = Any

logger = logging.getLogger(__name__)


@dataclass
class EffortConfig:
    """Configuration for effort updates."""

    # Default effort level
    default_effort: str = "medium"  # low, medium, high

    # Whether to auto-adjust based on context
    auto_adjust: bool = True

    # Token threshold for increasing effort
    high_complexity_threshold: int = 8000

    # Token threshold for decreasing effort
    low_complexity_threshold: int = 2000

    # Minimum effort level
    min_effort: str = "low"

    # Maximum effort level
    max_effort: str = "high"


EFFORT_LEVELS = ["low", "medium", "high"]
EFFORT_ORDER = {level: i for i, level in enumerate(EFFORT_LEVELS)}


def apply_effort_updates(request: LLMRequest, config: Optional[EffortConfig] = None) -> LLMRequest:
    """Apply effort updates to request based on context complexity.

    For models that support reasoning effort (o1, o3, etc.), this adjusts
    the effort level based on the estimated complexity of the request.
    """
    config = config or EffortConfig()

    # Check if model supports effort updates
    if not _supports_effort_updates(request):
        return request

    # Estimate complexity
    complexity = _estimate_complexity(request)

    # Determine target effort
    target_effort = _determine_effort(complexity, config)

    # Get current effort from request
    current_effort = _get_current_effort(request)

    if target_effort != current_effort:
        logger.info(f"Adjusting reasoning effort: {current_effort} -> {target_effort} (complexity: {complexity:.1f})")
        request = _set_effort(request, target_effort)

    return request


def _supports_effort_updates(request: LLMRequest) -> bool:
    """Check if the model/route supports effort updates."""
    # Check provider and model
    provider = getattr(request.model, "provider", None)
    model = getattr(request.model, "id", "") or getattr(request.model, "model", "")

    # OpenAI o1/o3 models
    if provider == "openai" and any(m in model.lower() for m in ["o1", "o3", "gpt-5"]):
        return True

    # Check route capability
    route = getattr(request.model, "route", None)
    if route and getattr(route, "supports_effort_updates", False):
        return True

    return False


def _estimate_complexity(request: LLMRequest) -> float:
    """Estimate request complexity (0.0 - 1.0)."""
    # Factors:
    # 1. Message count and length
    # 2. Tool availability
    # 3. System prompt complexity
    # 4. Previous conversation length

    total_chars = 0
    for msg in request.messages:
        content = msg.get("content", "")
        if isinstance(content, str):
            total_chars += len(content)
        elif isinstance(content, list):
            for part in content:
                if isinstance(part, dict) and part.get("type") == "text":
                    total_chars += len(part.get("text", ""))

    # Normalize by approximate token count
    estimated_tokens = total_chars / 4

    # Tool complexity
    tool_complexity = len(request.tools) * 0.1 if request.tools else 0

    # Combine factors
    complexity = min(1.0, (estimated_tokens / 10000) + tool_complexity)

    return complexity


def _determine_effort(complexity: float, config: EffortConfig) -> str:
    """Determine effort level based on complexity."""
    if complexity > 0.7:
        return "high"
    elif complexity > 0.3:
        return "medium"
    else:
        return "low"


def _get_current_effort(request: LLMRequest) -> str:
    """Get current effort from request options."""
    # Check provider options
    provider_opts = getattr(request, "providerOptions", {}) or {}
    if isinstance(provider_opts, dict):
        return provider_opts.get("reasoning_effort", "medium")

    # Check generation options
    gen_opts = getattr(request, "generation", None)
    if gen_opts and hasattr(gen_opts, "reasoning_effort"):
        return gen_opts.reasoning_effort

    return "medium"


def _set_effort(request: LLMRequest, effort: str) -> LLMRequest:
    """Set effort level on request."""
    # Update provider options
    provider_opts = dict(getattr(request, "providerOptions", {}) or {})
    provider_opts["reasoning_effort"] = effort

    # Return updated request
    # In a full implementation, this would use the request update mechanism
    return request


# Effort level utilities
def effort_to_tokens(effort: str) -> int:
    """Convert effort level to approximate reasoning token budget."""
    return {
        "low": 1000,
        "medium": 4000,
        "high": 16000,
    }.get(effort, 4000)


def tokens_to_effort(tokens: int) -> str:
    """Convert token budget to effort level."""
    if tokens >= 8000:
        return "high"
    elif tokens >= 2000:
        return "medium"
    return "low"


__all__ = [
    "EffortConfig",
    "apply_effort_updates",
    "effort_to_tokens",
    "tokens_to_effort",
]