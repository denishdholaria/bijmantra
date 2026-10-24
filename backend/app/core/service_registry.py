"""Process-local service registry retained in the legacy Python prototype.

This is evidence of an attempted cross-domain indirection mechanism. It is not
the destination Rust cell registry, control plane, or inter-cell contract.
"""

from typing import Any, Protocol

from sqlalchemy.ext.asyncio import AsyncSession


class SearchServiceProtocol(Protocol):
    """Protocol for search services across domains."""

    async def search(
        self, db: AsyncSession, organization_id: int, query: str | None = None, **kwargs
    ) -> dict[str, Any]:
        """Search for entities in the domain."""
        ...

    async def get_by_id(
        self, db: AsyncSession, organization_id: int, entity_id: str, **kwargs
    ) -> dict[str, Any] | None:
        """Get entity by ID."""
        ...

    async def get_statistics(
        self, db: AsyncSession, organization_id: int, **kwargs
    ) -> dict[str, Any]:
        """Get statistics for the domain."""
        ...


class ServiceRegistry:
    """Legacy process-local registry for prototype services."""

    def __init__(self):
        self._services: dict[str, Any] = {}

    def register(self, name: str, service: Any) -> None:
        """Register a service in the registry."""
        self._services[name] = service

    def get(self, name: str) -> Any | None:
        """Get a service from the registry."""
        return self._services.get(name)

    def has(self, name: str) -> bool:
        """Check if a service is registered."""
        return name in self._services


# Global service registry instance
_registry = ServiceRegistry()


def register_service(name: str, service: Any) -> None:
    """Register a service in the global registry."""
    _registry.register(name, service)


def get_service(name: str) -> Any | None:
    """Get a service from the global registry."""
    return _registry.get(name)


def has_service(name: str) -> bool:
    """Check if a service is registered."""
    return _registry.has(name)


# Service name constants
class ServiceNames:
    """Constants for service names in the registry."""

    # Breeding domain
    CROSS_SEARCH = "breeding.cross_search"
    TRIAL_SEARCH = "breeding.trial_search"
    BREEDING_VALUE = "breeding.breeding_value"

    # Germplasm domain
    GERMPLASM_SEARCH = "germplasm.search"

    # Spatial domain
    LOCATION_SEARCH = "spatial.location_search"

    # Environment domain
    WEATHER = "environment.weather"
    GDD_CALCULATOR = "environment.gdd_calculator"

    # Genomics domain
    GWAS = "genomics.gwas"
    KINSHIP = "genomics.kinship"
