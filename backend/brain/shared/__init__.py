"""Shared primitives re-exported by the brain.

Transitional: these still resolve to their original locations in ``app.*``.
They will be moved here physically in a later phase. Modules should import
from ``brain.shared`` only, never from ``app.models``/``app.crud``/etc.
"""

# ruff: noqa: I001, E402
from datetime import UTC, datetime

from sqlalchemy import BigInteger, Column, DateTime

from brain.database import AsyncSessionLocal, Base, engine, get_db


# Define BaseModel here so app.crud.base (which imports it) and app.models.*
# (which import from brain.shared) resolve without circular imports.
class BaseModel(Base):
    """Base model with common fields."""

    __abstract__ = True

    id = Column(BigInteger, primary_key=True, index=True)
    created_at = Column(DateTime(timezone=True), default=lambda: datetime.now(UTC), nullable=False)
    updated_at = Column(
        DateTime(timezone=True),
        default=lambda: datetime.now(UTC),
        onupdate=lambda: datetime.now(UTC),
        nullable=False,
    )


__all__ = [
    "AsyncSessionLocal",
    "Base",
    "BaseModel",
    "CRUDBase",
    "engine",
    "get_current_active_user",
    "get_current_superuser",
    "get_current_user",
    "get_optional_user",
    "get_organization_id",
    "get_tenant_db",
    "get_db",
]

from typing import Generic, TypeVar

from pydantic import BaseModel as _PydanticBaseModel
from sqlalchemy import func, select
from sqlalchemy.ext.asyncio import AsyncSession

ModelType = TypeVar("ModelType", bound=Base)
CreateSchemaType = TypeVar("CreateSchemaType", bound=_PydanticBaseModel)
UpdateSchemaType = TypeVar("UpdateSchemaType", bound=_PydanticBaseModel)


class CRUDBase(Generic[ModelType, CreateSchemaType, UpdateSchemaType]):  # noqa: UP046
    """Base class for CRUD operations."""

    def __init__(self, model: type[ModelType]):
        self.model = model

    async def get(self, db: AsyncSession, id: int) -> ModelType | None:
        result = await db.execute(select(self.model).where(self.model.id == id))
        return result.scalar_one_or_none()

    async def get_by_db_id(self, db: AsyncSession, db_id: str, org_id: int) -> ModelType | None:
        db_id_field = getattr(self.model, f"{self.model.__tablename__[:-1]}_db_id", None)
        if db_id_field is None:
            return None
        result = await db.execute(
            select(self.model).where(
                db_id_field == db_id,
                self.model.organization_id == org_id,
            )
        )
        return result.scalar_one_or_none()

    async def get_multi(
        self,
        db: AsyncSession,
        *,
        skip: int = 0,
        limit: int = 100,
        org_id: int | None = None,
        filters: dict | None = None,
    ) -> tuple[list[ModelType], int]:
        query = select(self.model)
        if org_id is not None and hasattr(self.model, "organization_id"):
            query = query.where(self.model.organization_id == org_id)
        if filters:
            for key, value in filters.items():
                if hasattr(self.model, key) and value is not None:
                    query = query.where(getattr(self.model, key) == value)
        count_query = select(func.count()).select_from(query.subquery())
        total_result = await db.execute(count_query)
        total_count = total_result.scalar()
        query = query.offset(skip).limit(limit)
        result = await db.execute(query)
        records = result.scalars().all()
        return list(records), total_count

    async def create(
        self,
        db: AsyncSession,
        *,
        obj_in: CreateSchemaType,
        org_id: int | None = None,
    ) -> ModelType:
        obj_data = obj_in.model_dump(exclude_unset=True)
        if org_id is not None and hasattr(self.model, "organization_id"):
            obj_data["organization_id"] = org_id
        db_obj = self.model(**obj_data)
        db.add(db_obj)
        await db.flush()
        await db.refresh(db_obj)
        return db_obj

    async def update(
        self,
        db: AsyncSession,
        *,
        db_obj: ModelType,
        obj_in: UpdateSchemaType,
    ) -> ModelType:
        obj_data = obj_in.model_dump(exclude_unset=True)
        for field, value in obj_data.items():
            setattr(db_obj, field, value)
        db.add(db_obj)
        await db.flush()
        await db.refresh(db_obj)
        return db_obj

    async def delete(self, db: AsyncSession, *, id: int) -> ModelType:
        obj = await self.get(db, id)
        if obj:
            await db.delete(obj)
            await db.flush()
        return obj


# Imported after CRUDBase is defined to avoid circular imports.
from app.api.deps import (
    get_current_active_user,
    get_current_superuser,
    get_current_user,
    get_optional_user,
    get_organization_id,
)
from app.middleware.tenant_context import get_tenant_db
