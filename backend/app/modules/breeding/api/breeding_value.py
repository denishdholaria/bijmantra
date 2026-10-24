"""
Breeding Value Estimation API
BLUP, GBLUP, and genomic prediction
"""

from typing import Any

from fastapi import APIRouter, Depends, HTTPException, Request
from pydantic import BaseModel
from sqlalchemy.ext.asyncio import AsyncSession
from starlette.concurrency import run_in_threadpool

from brain.shared import get_current_active_user
from app.models.core import User
from app.modules.breeding.services.breeding_value_service import breeding_value_service
from brain.shared import get_tenant_db


router = APIRouter(
    prefix="/breeding-value",
    tags=["Breeding Value"],
    dependencies=[Depends(get_current_active_user)],
)


class BLUPRequest(BaseModel):
    phenotypes: list[dict[str, Any]]
    pedigree: list[dict[str, str]] | None = None
    fixed_effects: list[str] | None = None
    trait: str = "value"
    heritability: float = 0.3


class GBLUPRequest(BaseModel):
    phenotypes: list[dict[str, Any]]
    markers: list[dict[str, Any]]
    trait: str = "value"
    heritability: float = 0.3


class CrossPredictionRequest(BaseModel):
    parent1_ebv: float
    parent2_ebv: float
    trait_mean: float
    heritability: float = 0.3


class AccuracyRequest(BaseModel):
    predicted: list[float]
    observed: list[float]


class RankCandidatesRequest(BaseModel):
    breeding_values: list[dict[str, Any]]
    selection_intensity: float = 0.1
    ebv_key: str = "ebv"


class KinshipRequest(BaseModel):
    markers: list[dict[str, Any]]
    method: str = "vanraden"


class EstimateFromDbRequest(BaseModel):
    study_db_ids: list[str]
    trait_db_id: str


@router.post("/blup")
async def estimate_blup(data: BLUPRequest):
    """
    Estimate breeding values using BLUP
    Best Linear Unbiased Prediction using pedigree information
    """
    result = await run_in_threadpool(
        breeding_value_service.estimate_blup,
        phenotypes=data.phenotypes,
        pedigree=data.pedigree,
        fixed_effects=data.fixed_effects,
        trait=data.trait,
        heritability=data.heritability,
    )
    if "error" in result:
        raise HTTPException(status_code=400, detail=result["error"])
    return {"status": "success", "data": result}


@router.post("/gblup")
async def estimate_gblup(data: GBLUPRequest):
    """
    Estimate genomic breeding values using GBLUP
    Uses genomic relationship matrix from marker data
    """
    result = await run_in_threadpool(
        breeding_value_service.estimate_gblup,
        phenotypes=data.phenotypes,
        markers=data.markers,
        trait=data.trait,
        heritability=data.heritability,
    )
    if "error" in result:
        raise HTTPException(status_code=400, detail=result["error"])
    return {"status": "success", "data": result}


@router.post("/predict-cross")
async def predict_cross(data: CrossPredictionRequest):
    """Predict offspring performance from cross"""
    result = await run_in_threadpool(
        breeding_value_service.predict_cross,
        parent1_ebv=data.parent1_ebv,
        parent2_ebv=data.parent2_ebv,
        trait_mean=data.trait_mean,
        heritability=data.heritability,
    )
    return {"status": "success", "data": result}


@router.post("/accuracy")
async def calculate_accuracy(data: AccuracyRequest):
    """Calculate prediction accuracy"""
    result = await run_in_threadpool(
        breeding_value_service.calculate_accuracy,
        predicted=data.predicted,
        observed=data.observed,
    )
    if "error" in result:
        raise HTTPException(status_code=400, detail=result["error"])
    return {"status": "success", "data": result}


@router.post("/rank-candidates")
async def rank_candidates(data: RankCandidatesRequest):
    """Rank and select breeding candidates"""
    result = await run_in_threadpool(
        breeding_value_service.rank_candidates,
        breeding_values=data.breeding_values,
        selection_intensity=data.selection_intensity,
        ebv_key=data.ebv_key,
    )
    return {"status": "success", "data": result}


@router.post("/kinship")
async def calculate_kinship(data: KinshipRequest):
    """
    Calculate Genomic Relationship Matrix (Kinship/G-Matrix)
    Uses VanRaden Method 1
    """
    if data.method != "vanraden":
        raise HTTPException(status_code=400, detail="Only 'vanraden' method supported currently")

    result = await run_in_threadpool(breeding_value_service._calculate_g_matrix, data.markers)

    if not result:
        raise HTTPException(
            status_code=400, detail="Kinship calculation failed. Check marker data format."
        )

    return {"status": "success", "data": {"K": result}}


@router.get("/analyses")
async def list_analyses():
    """List all breeding value analyses"""
    analyses = await run_in_threadpool(breeding_value_service.list_analyses)
    return {"status": "success", "data": analyses, "count": len(analyses)}


@router.get("/analyses/{analysis_id}")
async def get_analysis(analysis_id: str):
    """Get analysis results"""
    analysis = await run_in_threadpool(breeding_value_service.get_analysis, analysis_id)
    if not analysis:
        raise HTTPException(status_code=404, detail=f"Analysis {analysis_id} not found")
    return {"status": "success", "data": analysis}


@router.get("/methods")
async def get_methods():
    """Get available breeding value estimation methods"""
    methods = breeding_value_service.get_methods()
    return {"status": "success", "data": methods}


@router.post("/estimate-from-db")
async def estimate_from_db(
    request: EstimateFromDbRequest,
    http_request: Request,
    current_user: User = Depends(get_current_active_user),
    db: AsyncSession = Depends(get_tenant_db),
):
    """
    Estimate Breeding Values from Database Observations.

    Variance components are estimated by the compute cell's ``reml-ai``
    method from the retrieved observations; the legacy fixed heritability
    assumption no longer feeds this path. A refused or failed estimation
    surfaces as an explicit error, never a default.
    """
    authorization = http_request.headers.get("authorization")
    result = await breeding_value_service.get_breeding_values_from_db(
        db=db,
        study_db_ids=request.study_db_ids,
        trait_db_id=request.trait_db_id,
        tenant_id=f"org.{current_user.organization_id}",
        actor_id=f"user.{current_user.id}",
        authorization=authorization,
    )

    if "error" in result:
        kind = result.get("error_kind")
        if result["error"] == "No data found":
            raise HTTPException(status_code=404, detail=result["error"])
        elif kind in ("invalid", "estimation_failed"):
            raise HTTPException(status_code=422, detail=result["error"])
        elif kind == "cell_denied":
            raise HTTPException(status_code=403, detail=result["error"])
        elif kind == "cell_unavailable":
            raise HTTPException(status_code=503, detail=result["error"])
        else:
            raise HTTPException(status_code=500, detail=result["error"])

    return {"status": "success", "data": result}
