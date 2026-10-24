from fastapi.params import Depends

from app.modules.security.api.rls import router
from brain.shared import get_current_superuser


def test_rls_router_requires_superuser_dependency():
    dependencies = [dependency.dependency for dependency in router.dependencies]

    assert get_current_superuser in dependencies
    assert all(isinstance(dependency, Depends) for dependency in router.dependencies)
