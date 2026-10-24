"""
Field Planning API
Field and season planning — queries Trial, Study, Season, Location tables.

Refactored: Session 94 — migrated from DEMO_FIELD_PLANS/DEMO_SEASON_PLANS to real DB queries.
"""


from fastapi import APIRouter, Depends, HTTPException, Query
from sqlalchemy import func, select
from sqlalchemy.ext.asyncio import AsyncSession
from sqlalchemy.orm import selectinload

from brain.shared import get_current_user
from brain.shared import get_organization_id
from brain.shared import get_tenant_db
from app.models.core import Season, Trial


router = APIRouter(prefix="/field-planning", tags=["Field Planning"], dependencies=[Depends(get_current_user)])


@router.get("/plans")
async def get_field_plans(
    field_id: str | None = Query(None),
    season: str | None = Query(None),
    status: str | None = Query(None),
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get field plans — derived from Trials with their Studies."""
    query = select(Trial).options(selectinload(Trial.studies)).where(Trial.organization_id == organization_id)
    if status:
        query = query.where(Trial.active == (status == "active"))

    # Optional: Filter by location/field_id if provided
    if field_id:
        # Assuming field_id is Location ID
        try:
            f_id = int(field_id)
            query = query.where(Trial.location_id == f_id)
        except ValueError:
            pass # Ignore invalid ID

    result = await db.execute(query)
    trials = result.scalars().all()

    plans = []
    for t in trials:
        studies = t.studies

        plan = {
            "id": str(t.id),
            "name": t.trial_name,
            "field_id": str(t.location_id) if t.location_id else None,
            "field_name": None, # Could fetch Location name if joined
            "season": None, # Could fetch Season name if joined
            "crop": t.common_crop_name,
            "total_plots": sum(s.observation_units_count or 0 for s in studies) if studies else 0,
            "allocated_plots": sum(s.observation_units_count or 0 for s in studies) if studies else 0,
            "trials": [{"trial_id": str(t.id), "name": t.trial_name, "plots": sum(s.observation_units_count or 0 for s in studies)}],
            "start_date": t.start_date.isoformat() if hasattr(t, "start_date") and t.start_date else None,
            "end_date": t.end_date.isoformat() if hasattr(t, "end_date") and t.end_date else None,
            "status": "active" if t.active else "completed",
        }
        plans.append(plan)

    return plans


@router.get("/plans/{plan_id}")
async def get_field_plan(
    plan_id: int,
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get single field plan (Trial)."""
    t = (await db.execute(
        select(Trial).options(selectinload(Trial.studies)).where(Trial.id == plan_id, Trial.organization_id == organization_id)
    )).scalar_one_or_none()
    if not t:
        raise HTTPException(status_code=404, detail="Plan not found")

    studies = t.studies

    return {
        "id": str(t.id),
        "name": t.trial_name,
        "crop": t.common_crop_name,
        "total_plots": sum(s.observation_units_count or 0 for s in studies),
        "studies": [{"id": str(s.id), "name": s.study_name, "plots": s.observation_units_count or 0} for s in studies],
        "status": "active" if t.active else "completed",
    }


@router.get("/seasons")
async def get_season_plans(
    year: int | None = Query(None),
    season_type: str | None = Query(None),
    status: str | None = Query(None),
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get season plans — from Season table."""
    query = select(Season).options(selectinload(Season.trials)).where(Season.organization_id == organization_id)
    if year:
        query = query.where(Season.year == year)

    result = await db.execute(query)
    seasons = result.scalars().all()

    plans = []
    for s in seasons:
        # Count trials in this season using loaded relationship
        trial_count = len(s.trials)

        plans.append({
            "id": str(s.id),
            "name": s.season_name,
            "year": s.year,
            "season_type": s.season_name,
            "total_trials": trial_count,
            "status": "active",
        })

    return plans


@router.get("/seasons/{plan_id}")
async def get_season_plan(
    plan_id: int,
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get single season plan."""
    s = (await db.execute(
        select(Season).options(selectinload(Season.trials)).where(Season.id == plan_id, Season.organization_id == organization_id)
    )).scalar_one_or_none()
    if not s:
        raise HTTPException(status_code=404, detail="Season plan not found")

    trial_count = len(s.trials)

    return {
        "id": str(s.id),
        "name": s.season_name,
        "year": s.year,
        "total_trials": trial_count,
    }


@router.get("/resources/{plan_id}")
async def get_resource_allocation(
    plan_id: int,
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get resource allocation for a plan. Returns empty structure — resource tracking table not yet created."""
    t = (await db.execute(
        select(Trial).where(Trial.id == plan_id, Trial.organization_id == organization_id)
    )).scalar_one_or_none()
    if not t:
        raise HTTPException(status_code=404, detail="Plan not found")

    return {
        "plan_id": str(plan_id),
        "resources": [],
        "budget": {"total": 0, "allocated": 0, "spent": 0},
        "note": "Resource allocation tracking not yet implemented. Table creation pending.",
    }


@router.get("/calendar")
async def get_calendar(
    year: int = Query(...),
    month: int | None = Query(None),
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get planning calendar — derived from Trial start/end dates."""
    # Filter in DB for efficiency
    query = select(Trial).where(Trial.organization_id == organization_id)

    # This assumes start_date and end_date are date/datetime columns
    # Extract year from date in SQL is DB-specific (extract('year', ...))
    # For now, let's keep Python filtering but maybe select only relevant columns if optimization needed
    # Or implement DB-side filtering if performance is critical with huge dataset.
    # Given typical trial counts, loading them might be acceptable for now,
    # but let's stick to simple query for "audit fix" scope unless we want to rewrite SQL.

    result = await db.execute(query)
    trials = result.scalars().all()

    events = []
    for t in trials:
        if hasattr(t, "start_date") and t.start_date:
            if t.start_date.year == year and (not month or t.start_date.month == month):
                events.append({
                    "id": f"trial-start-{t.id}",
                    "date": t.start_date.isoformat(),
                    "activity": "Trial Start",
                    "field": t.trial_name,
                    "trial": t.trial_name,
                })
        if hasattr(t, "end_date") and t.end_date:
            if t.end_date.year == year and (not month or t.end_date.month == month):
                events.append({
                    "id": f"trial-end-{t.id}",
                    "date": t.end_date.isoformat(),
                    "activity": "Trial End",
                    "field": t.trial_name,
                    "trial": t.trial_name,
                })

    events.sort(key=lambda x: x["date"])
    return events


@router.get("/statistics")
async def get_statistics(
    db: AsyncSession = Depends(get_tenant_db),
    organization_id: int = Depends(get_organization_id),
):
    """Get planning statistics from real Trial/Season data."""
    trial_count = (await db.execute(
        select(func.count(Trial.id)).where(Trial.organization_id == organization_id)
    )).scalar() or 0

    active_count = (await db.execute(
        select(func.count(Trial.id)).where(Trial.organization_id == organization_id, Trial.active)
    )).scalar() or 0

    season_count = (await db.execute(
        select(func.count(Season.id)).where(Season.organization_id == organization_id)
    )).scalar() or 0

    return {
        "total_field_plans": trial_count,
        "total_season_plans": season_count,
        "active_plans": active_count,
        "total_plots_planned": 0,
        "total_plots_allocated": 0,
        "utilization_rate": 0,
    }
