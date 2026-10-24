"""Public AI service exports."""

from app.modules.ai.services.orchestrator_state import (
    AssignmentRecord,
    BlockerRecord,
    DecisionNoteRecord,
    EvidenceItemRecord,
    MissionRecord,
    MissionStateRepository,
    MissionStateSnapshot,
    MissionStatus,
    OrchestratorMissionStateService,
    SubtaskRecord,
    SubtaskStatus,
    VerificationResult,
    VerificationRunRecord,
    VolatileMissionStateRepository,
)

# Re-export provider types
from app.modules.ai.services.provider_types import (
    LLMCallResult,
    LLMConfig,
    LLMProvider,
)

# Lazy imports for adapter types to avoid circular dependencies
_IProviderAdapter = None
_ProviderRegistry = None


def _get_IProviderAdapter():
    global _IProviderAdapter
    if _IProviderAdapter is None:
        from app.modules.ai.adapters.base import IProviderAdapter as _IProviderAdapter
    return _IProviderAdapter


def _get_ProviderRegistry():
    global _ProviderRegistry
    if _ProviderRegistry is None:
        from app.modules.ai.adapters.provider_registry import ProviderRegistry as _ProviderRegistry
    return _ProviderRegistry


class _LazyProxy:
    def __getattr__(self, name):
        if name == "IProviderAdapter":
            return _get_IProviderAdapter()
        if name == "ProviderRegistry":
            return _get_ProviderRegistry()
        raise AttributeError(name)


_adapters = _LazyProxy()

# Use __getattr__ for module-level lazy loading
def __getattr__(name):
    if name == "IProviderAdapter":
        return _get_IProviderAdapter()
    if name == "ProviderRegistry":
        return _get_ProviderRegistry()
    raise AttributeError(f"module 'app.modules.ai.services' has no attribute '{name}'")


def __dir__():
    return [
        "AssignmentRecord",
        "BlockerRecord",
        "DecisionNoteRecord",
        "EvidenceItemRecord",
        "MissionRecord",
        "MissionStateRepository",
        "MissionStateSnapshot",
        "MissionStatus",
        "OrchestratorMissionStateService",
        "SubtaskRecord",
        "SubtaskStatus",
        "VerificationResult",
        "VerificationRunRecord",
        "VolatileMissionStateRepository",
        "LLMCallResult",
        "LLMConfig",
        "LLMProvider",
        "IProviderAdapter",
        "ProviderRegistry",
    ]


__all__ = [
    "AssignmentRecord",
    "BlockerRecord",
    "DecisionNoteRecord",
    "EvidenceItemRecord",
    "MissionRecord",
    "MissionStateRepository",
    "MissionStateSnapshot",
    "MissionStatus",
    "OrchestratorMissionStateService",
    "SubtaskRecord",
    "SubtaskStatus",
    "VerificationResult",
    "VerificationRunRecord",
    "VolatileMissionStateRepository",
    "LLMCallResult",
    "LLMConfig",
    "LLMProvider",
    "IProviderAdapter",
    "ProviderRegistry",
]