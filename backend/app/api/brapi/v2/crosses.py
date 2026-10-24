
from fastapi import APIRouter, Depends, HTTPException, Query
from sqlalchemy.ext.asyncio import AsyncSession

from brain.shared import get_current_user
from brain.shared import get_optional_user
from brain.shared import get_tenant_db
from app.schemas.brapi import BrAPIResponse, Metadata, Pagination, Status
from app.schemas.germplasm import Cross, CrossCreate, CrossStats, CrossUpdate
from app.modules.breeding.services.cross_service import CrossService


router = APIRouter()

@router.get("/crosses/stats", response_model=BrAPIResponse[CrossStats])
async def get_cross_stats(
    db: AsyncSession = Depends(get_tenant_db),
    current_user = Depends(get_optional_user),
):
    """Get statistics about crosses."""
    org_id = current_user.organization_id if current_user else None
    stats = await CrossService.get_stats(db, org_id)

    return BrAPIResponse(
        metadata=Metadata(
            pagination=Pagination(
                currentPage=0,
                pageSize=1,
                totalCount=1,
                totalPages=1
            ),
            status=[Status(message="Success", message_type="INFO")]
        ),
        result=stats
    )

@router.get("/crosses", response_model=BrAPIResponse[list[Cross]])
async def list_crosses(
    page: int = Query(0, ge=0),
    pageSize: int = Query(20, ge=1, le=1000),
    crossingProjectDbId: str | None = None,
    crossType: str | None = None,
    crossDbId: str | None = None,
    crossName: str | None = None,
    db: AsyncSession = Depends(get_tenant_db),
    current_user = Depends(get_optional_user),
):
    """Get a list of crosses."""
    org_id = current_user.organization_id if current_user else None
    crosses, total = await CrossService.list_crosses(
        db, page, pageSize, crossingProjectDbId, crossType, crossDbId, crossName, org_id
    )

    return BrAPIResponse(
        metadata=Metadata(
            pagination=Pagination(
                currentPage=page,
                pageSize=pageSize,
                totalCount=total,
                totalPages=(total + pageSize - 1) // pageSize if total > 0 else 0
            ),
            status=[Status(message="Request successful", message_type="INFO")]
        ),
        result=[CrossService.model_to_schema(c) for c in crosses]
    )

@router.post("/crosses", response_model=BrAPIResponse[Cross])
async def create_cross(
    cross: CrossCreate,
    db: AsyncSession = Depends(get_tenant_db),
    current_user = Depends(get_current_user),
):
    """Create a new cross."""
    # Assuming organization_id is 1 if not set (fallback)
    org_id = current_user.organization_id if current_user and current_user.organization_id else None

    new_cross = await CrossService.create_cross(db, cross, org_id)

    return BrAPIResponse(
        metadata=Metadata(
            pagination=Pagination(
                currentPage=0,
                pageSize=1,
                totalCount=1,
                totalPages=1
            ),
            status=[Status(message="Cross created successfully", message_type="INFO")]
        ),
        result=CrossService.model_to_schema(new_cross)
    )

@router.get("/crosses/{crossDbId}", response_model=BrAPIResponse[Cross])
async def get_cross(
    crossDbId: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user = Depends(get_optional_user)
):
    """Get a cross by its database ID."""
    org_id = current_user.organization_id if current_user else None
    cross = await CrossService.get_cross(db, crossDbId, org_id)

    if not cross:
        raise HTTPException(status_code=404, detail="Cross not found")

    return BrAPIResponse(
        metadata=Metadata(
            pagination=Pagination(
                currentPage=0,
                pageSize=1,
                totalCount=1,
                totalPages=1
            ),
            status=[Status(message="Success", message_type="INFO")]
        ),
        result=CrossService.model_to_schema(cross)
    )

@router.put("/crosses", response_model=BrAPIResponse[list[Cross]])
async def update_crosses(
    crosses: list[CrossUpdate],
    db: AsyncSession = Depends(get_tenant_db),
    current_user = Depends(get_current_user),
):
    """Update existing crosses in bulk."""
    org_id = current_user.organization_id if current_user else None
    updated = await CrossService.update_crosses(db, crosses, org_id)

    return BrAPIResponse(
        metadata=Metadata(
            pagination=Pagination(
                currentPage=0,
                pageSize=len(updated),
                totalCount=len(updated),
                totalPages=1
            ),
            status=[Status(message=f"Updated {len(updated)} crosses", message_type="INFO")]
        ),
        result=[CrossService.model_to_schema(c) for c in updated]
    )
