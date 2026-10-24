"""Versioned Provider API.

Ported from VS Code's extension API versioning.
Provides contract-based provider evolution with:
- Semantic versioning for provider contracts
- Breaking change detection
- Backward compatibility shims
- Migration utilities
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from datetime import datetime
from enum import Enum
from typing import Any, Optional, Callable

logger = logging.getLogger(__name__)


class APIVersion(str, Enum):
    """API version enum."""

    V1 = "1.0"
    V2 = "2.0"
    V3 = "3.0"


@dataclass
class ProviderContract:
    """Versioned provider contract."""

    version: APIVersion
    provider_name: str
    methods: dict[str, str]  # method_name -> signature
    models: list[str]
    capabilities: list[str]
    deprecated_methods: list[str] = field(default_factory=list)
    migration_notes: dict[str, str] = field(default_factory=dict)

    def is_compatible_with(self, other: "ProviderContract") -> bool:
        """Check if this contract is compatible with another."""
        if self.provider_name != other.provider_name:
            return False

        # Check if all methods in other exist in self
        for method in other.methods:
            if method not in self.methods:
                return False

        return True

    def get_breaking_changes(self, other: "ProviderContract") -> list[str]:
        """Get list of breaking changes between contracts."""
        changes = []

        # Removed methods
        for method in other.methods:
            if method not in self.methods:
                changes.append(f"Removed method: {method}")

        # Changed signatures
        for method, sig in other.methods.items():
            if method in self.methods and self.methods[method] != sig:
                changes.append(f"Changed signature for {method}: {sig} -> {self.methods[method]}")

        # Removed capabilities
        for cap in other.capabilities:
            if cap not in self.capabilities:
                changes.append(f"Removed capability: {cap}")

        return changes


@dataclass
class VersionedProvider:
    """A provider with versioned API."""

    name: str
    current_version: APIVersion
    contracts: dict[APIVersion, ProviderContract] = field(default_factory=dict)
    _shims: dict[APIVersion, Callable] = field(default_factory=dict)

    def register_contract(self, contract: ProviderContract) -> None:
        """Register a contract version."""
        self.contracts[contract.version] = contract

    def get_contract(self, version: APIVersion) -> Optional[ProviderContract]:
        """Get contract for a specific version."""
        return self.contracts.get(version)

    def register_shim(self, version: APIVersion, shim: Callable) -> None:
        """Register a backward-compatibility shim."""
        self._shims[version] = shim

    def call_with_version(
        self,
        method: str,
        version: APIVersion,
        *args,
        **kwargs,
    ) -> Any:
        """Call a method with version-specific behavior."""
        # Check if method is deprecated in this version
        contract = self.contracts.get(version)
        if contract and method in contract.deprecated_methods:
            logger.warning(f"Method {method} is deprecated in API {version}")

        # Apply shim if needed
        shim = self._shims.get(version)
        if shim:
            return shim(method, *args, **kwargs)

        # Default: call the method directly
        return getattr(self, method)(*args, **kwargs)

    def migrate(self, from_version: APIVersion, to_version: APIVersion) -> dict[str, Any]:
        """Get migration guide between versions."""
        from_contract = self.contracts.get(from_version)
        to_contract = self.contracts.get(to_version)

        if not from_contract or not to_contract:
            return {}

        return {
            "from": from_version.value,
            "to": to_version.value,
            "breaking_changes": to_contract.get_breaking_changes(from_contract),
            "migration_notes": to_contract.migration_notes,
            "removed_methods": [m for m in from_contract.methods if m not in to_contract.methods],
            "added_methods": [m for m in to_contract.methods if m not in from_contract.methods],
            "removed_capabilities": [c for c in from_contract.capabilities if c not in to_contract.capabilities],
            "added_capabilities": [c for c in to_contract.capabilities if c not in from_contract.capabilities],
        }


@dataclass
class APIVersionManager:
    """Manages API versions for all providers."""

    providers: dict[str, VersionedProvider] = field(default_factory=dict)
    default_version: APIVersion = APIVersion.V1

    def register_provider(self, provider: VersionedProvider) -> None:
        """Register a versioned provider."""
        self.providers[provider.name] = provider

    def get_provider(self, name: str) -> Optional[VersionedProvider]:
        """Get a versioned provider."""
        return self.providers.get(name)

    def get_latest_version(self, provider_name: str) -> Optional[APIVersion]:
        """Get the latest version of a provider."""
        provider = self.providers.get(provider_name)
        if not provider:
            return None
        return max(provider.contracts.keys(), key=lambda v: v.value, default=None)

    def check_compatibility(
        self,
        provider_name: str,
        from_version: APIVersion,
        to_version: APIVersion,
    ) -> dict[str, Any]:
        """Check compatibility between versions."""
        provider = self.providers.get(provider_name)
        if not provider:
            return {"compatible": False, "error": "Provider not found"}

        from_contract = provider.contracts.get(from_version)
        to_contract = provider.contracts.get(to_version)

        if not from_contract or not to_contract:
            return {"compatible": False, "error": "Version not found"}

        return {
            "compatible": from_contract.is_compatible_with(to_contract),
            "breaking_changes": to_contract.get_breaking_changes(from_contract),
        }


# ---------------------------------------------------------------------------
# Built-in Provider Contracts
# ---------------------------------------------------------------------------

def create_openai_contract(version: APIVersion = APIVersion.V1) -> ProviderContract:
    """Create OpenAI provider contract."""
    methods = {
        "model": "model(model_id: str, options: dict) -> LanguageModel",
        "chat": "chat(model_id: str, options: dict) -> LanguageModel",
        "responses": "responses(model_id: str, options: dict) -> LanguageModel",
    }
    capabilities = ["chat", "responses", "streaming", "tools", "images", "speech", "transcription"]
    
    if version == APIVersion.V2:
        methods["reasoning"] = "reasoning(model_id: str, options: dict) -> LanguageModel"
        capabilities.append("reasoning")
    
    if version == APIVersion.V3:
        methods["realtime"] = "realtime(model_id: str, options: dict) -> RealtimeModel"
        capabilities.append("realtime")

    return ProviderContract(
        version=version,
        provider_name="openai",
        methods=methods,
        models=["gpt-4o", "gpt-4o-mini", "o1", "o3", "gpt-4-turbo"],
        capabilities=capabilities,
        migration_notes={
            "V1->V2": "Added reasoning models (o1, o3) with reasoning_effort parameter",
            "V2->V3": "Added realtime API for voice/video streaming",
        },
    )


def create_anthropic_contract(version: APIVersion = APIVersion.V1) -> ProviderContract:
    """Create Anthropic provider contract."""
    methods = {
        "model": "model(model_id: str, options: dict) -> LanguageModel",
        "chat": "chat(model_id: str, options: dict) -> LanguageModel",
    }
    capabilities = ["chat", "streaming", "tools", "thinking", "cache_control"]

    if version == APIVersion.V2:
        methods["computer_use"] = "computer_use(model_id: str, options: dict) -> LanguageModel"
        capabilities.append("computer_use")

    return ProviderContract(
        version=version,
        provider_name="anthropic",
        methods=methods,
        models=["claude-3-5-sonnet", "claude-3-opus", "claude-3-haiku"],
        capabilities=capabilities,
        migration_notes={
            "V1->V2": "Added computer use capability for Claude 3.5 Sonnet",
        },
    )


# Global version manager
version_manager = APIVersionManager()


def get_version_manager() -> APIVersionManager:
    """Get the global version manager."""
    return version_manager


def register_provider_versions(provider_name: str) -> None:
    """Register all versions for a provider."""
    provider = VersionedProvider(name=provider_name, current_version=APIVersion.V1)
    
    for version in APIVersion:
        if provider_name == "openai":
            contract = create_openai_contract(version)
        elif provider_name == "anthropic":
            contract = create_anthropic_contract(version)
        else:
            contract = ProviderContract(
                version=version,
                provider_name=provider_name,
                methods={"model": "model(model_id: str, options: dict) -> LanguageModel"},
                models=[],
                capabilities=["chat", "streaming"],
            )
        provider.register_contract(contract)
    
    version_manager.register_provider(provider)


# Register known providers
for provider_name in ["openai", "anthropic", "google", "groq", "bedrock", "azure", "vertex", "cohere"]:
    register_provider_versions(provider_name)


__all__ = [
    "APIVersion",
    "ProviderContract",
    "VersionedProvider",
    "APIVersionManager",
    "version_manager",
    "get_version_manager",
    "register_provider_versions",
    "create_openai_contract",
    "create_anthropic_contract",
]