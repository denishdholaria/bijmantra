"""Tests for DELETE /brapi/v2/attributevalues/{attributeValueDbId}."""

from types import SimpleNamespace
from unittest.mock import AsyncMock, MagicMock, patch

import pytest
from fastapi import HTTPException

from app.api.brapi.v2.attributevalues import delete_attribute_value
from app.modules.germplasm.services.attribute_service import GermplasmAttributeService


def _request(organization_id=1, is_superuser=False):
    return SimpleNamespace(
        state=SimpleNamespace(
            organization_id=organization_id,
            is_superuser=is_superuser,
            user_id=7,
        )
    )


def _execute_result(row):
    result = MagicMock()
    result.scalar_one_or_none.return_value = row
    return result


@pytest.mark.asyncio
async def test_delete_attribute_value_success():
    """DELETE removes the tenant record and returns the 200 message envelope."""
    db = AsyncMock()
    row = SimpleNamespace(attribute_value_db_id="av1")
    db.execute.return_value = _execute_result(row)

    with (
        patch(
            "app.api.brapi.v2.attributevalues.GermplasmAttributeService.delete_attribute_value",
            wraps=GermplasmAttributeService.delete_attribute_value,
        ) as service,
        patch("app.api.brapi.v2.attributevalues.set_tenant_context") as tenant,
    ):
        response = await delete_attribute_value(attributeValueDbId="av1", request=_request(), db=db)

    tenant.assert_awaited_once_with(db, 1, False, user_id=7)
    service.assert_awaited_once_with(db, "av1", organization_id=1)
    db.delete.assert_awaited_once_with(row)
    db.commit.assert_awaited_once()
    assert response["result"] == {"message": "Attribute value deleted successfully"}


@pytest.mark.asyncio
async def test_delete_attribute_value_missing_returns_404_without_mutation():
    """Unknown id converges to 404 and never touches delete/commit."""
    db = AsyncMock()
    db.delete.side_effect = AssertionError("db.delete must not run on lookup miss")
    db.commit.side_effect = AssertionError("db.commit must not run on lookup miss")

    with (
        patch(
            "app.api.brapi.v2.attributevalues.GermplasmAttributeService.delete_attribute_value",
            return_value=False,
        ),
        patch("app.api.brapi.v2.attributevalues.set_tenant_context"),
    ):
        with pytest.raises(HTTPException) as excinfo:
            await delete_attribute_value(attributeValueDbId="av-missing", request=_request(), db=db)

    assert excinfo.value.status_code == 404
    assert excinfo.value.detail == "Attribute value not found"


@pytest.mark.asyncio
async def test_delete_attribute_value_other_org_record_is_not_deletable():
    """Organization B's id under organization A's request converges to 404."""
    db = AsyncMock()
    db.delete.side_effect = AssertionError("cross-org delete must not run")
    db.commit.side_effect = AssertionError("cross-org commit must not run")

    with (
        patch(
            "app.api.brapi.v2.attributevalues.GermplasmAttributeService.delete_attribute_value",
            return_value=False,
        ) as service,
        patch("app.api.brapi.v2.attributevalues.set_tenant_context"),
    ):
        with pytest.raises(HTTPException) as excinfo:
            await delete_attribute_value(
                attributeValueDbId="av-org-b", request=_request(organization_id=2), db=db
            )

    service.assert_awaited_once_with(db, "av-org-b", organization_id=2)
    assert excinfo.value.status_code == 404


@pytest.mark.asyncio
async def test_delete_attribute_value_superuser_skips_org_filter():
    """Superusers pass organization_id=None like the sibling attribute DELETE."""
    db = AsyncMock()
    db.execute.return_value = _execute_result(SimpleNamespace(attribute_value_db_id="av1"))

    with (
        patch(
            "app.api.brapi.v2.attributevalues.GermplasmAttributeService.delete_attribute_value",
            wraps=GermplasmAttributeService.delete_attribute_value,
        ) as service,
        patch("app.api.brapi.v2.attributevalues.set_tenant_context"),
    ):
        await delete_attribute_value(
            attributeValueDbId="av1", request=_request(is_superuser=True), db=db
        )

    service.assert_awaited_once_with(db, "av1", organization_id=None)


@pytest.mark.asyncio
async def test_delete_attribute_value_service_scopes_lookup_by_organization():
    """Service lookup carries the organization filter; miss deletes nothing."""
    db = AsyncMock()
    db.execute.return_value = _execute_result(None)

    assert (
        await GermplasmAttributeService.delete_attribute_value(db, "av-x", organization_id=2)
        is False
    )
    stmt = db.execute.call_args[0][0]
    assert "germplasm_attribute_values.organization_id" in str(stmt)
    db.delete.assert_not_awaited()
    db.commit.assert_not_awaited()
