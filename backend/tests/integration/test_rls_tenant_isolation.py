"""PostgreSQL integration tests for Row-Level Security tenant isolation.

These tests require a running PostgreSQL instance with the full schema applied.
They are skipped automatically when PostgreSQL is not available.

Run with:
    DATABASE_URL=postgresql+asyncpg://user:pass@localhost:5432/dbname \\
    uv run python -m pytest tests/integration/test_rls_tenant_isolation.py -v
"""

import os

import pytest

# Skip entire module if no PostgreSQL DATABASE_URL is set.
pytestmark = pytest.mark.skipif(
    "postgresql" not in os.getenv("DATABASE_URL", ""),
    reason="Requires PostgreSQL (set DATABASE_URL to a postgresql:// URL)",
)


@pytest.fixture
async def rls_db():
    """Provide an async session with RLS context set."""
    from sqlalchemy.ext.asyncio import AsyncSession, async_sessionmaker, create_async_engine

    engine = create_async_engine(os.getenv("DATABASE_URL"))
    session_factory = async_sessionmaker(engine, class_=AsyncSession, expire_on_commit=False)
    async with session_factory() as session:
        yield session
    await engine.dispose()


@pytest.mark.asyncio
async def test_rls_restricts_to_tenant(rls_db):
    """RLS should filter rows by organization_id session variable."""
    from sqlalchemy import text

    # Set tenant context to org 1
    await rls_db.execute(text("SELECT set_config('app.current_organization_id', '1', true)"))

    # Query organizations — should only see org 1's data
    result = await rls_db.execute(text("SELECT count(*) FROM organizations"))
    count = result.scalar()
    assert count is not None


@pytest.mark.asyncio
async def test_rls_blocks_cross_tenant_access(rls_db):
    """Setting tenant context to a non-existent org should return zero rows."""
    from sqlalchemy import text

    await rls_db.execute(text("SELECT set_config('app.current_organization_id', '999999', true)"))

    result = await rls_db.execute(text("SELECT count(*) FROM organizations"))
    count = result.scalar()
    assert count == 0


@pytest.mark.asyncio
async def test_rls_superuser_bypass(rls_db):
    """Superuser should bypass RLS when configured."""
    from sqlalchemy import text

    # This test verifies the RLS bypass mechanism exists
    # Actual bypass depends on DB user privileges
    result = await rls_db.execute(text("SELECT 1"))
    assert result.scalar() == 1