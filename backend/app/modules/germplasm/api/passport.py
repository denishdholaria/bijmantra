"""
Germplasm Passport API for Plant Breeding
FAO/IPGRI Multi-Crop Passport Descriptors (MCPD) compliant

Endpoints:
- POST /api/v2/passport/accessions - Register accession
- GET /api/v2/passport/accessions - List accessions
- GET /api/v2/passport/accessions/{id} - Get passport
- POST /api/v2/passport/accessions/{id}/collection-site - Add collection site
- GET /api/v2/passport/search - Search accessions
- GET /api/v2/passport/export/mcpd - Export MCPD format
- GET /api/v2/passport/statistics - Collection statistics
"""

from collections.abc import Mapping
from typing import Any

from fastapi import APIRouter, Depends, HTTPException, Query
from pydantic import BaseModel, ConfigDict, Field
from sqlalchemy.ext.asyncio import AsyncSession

from app.domains.germplasm.capabilities.accession_passport.adapters.api.access import (
    require_accession_passport_api_access,
)
from app.domains.germplasm.capabilities.accession_passport.application import (
    legacy_bijmantra_passport_acquisition_source_codes,
    legacy_bijmantra_passport_biological_status_codes,
)
from app.modules.germplasm.services.passport_service import get_passport_service
from brain.shared import get_current_user, get_tenant_db


router = APIRouter(prefix="/passport", tags=["Germplasm Passport"])


# ============================================
# SCHEMAS
# ============================================


class AccessionRegisterRequest(BaseModel):
    """Request to register an accession"""

    model_config = ConfigDict(
        json_schema_extra={
            "example": {
                "accession_id": "ACC-2025-001",
                "accession_name": "IR64",
                "genus": "Oryza",
                "species": "sativa",
                "species_authority": "L.",
                "common_name": "Rice",
                "biological_status": "500",
                "sample_type": "seed",
                "acquisition_source": "40",
                "acquisition_date": "2020-06-15",
                "donor_institute": "IRRI",
                "pedigree": "IR5657-33-2-1/IR2061-465-1-5-5",
                "storage_location": "ROOM-A-SHELF-1",
            }
        }
    )

    accession_id: str = Field(..., description="Unique accession number")
    accession_name: str = Field(..., description="Accession name")
    genus: str = Field(..., description="Genus name")
    species: str = Field(..., description="Species epithet")
    species_authority: str = Field("", description="Species authority")
    subtaxa: str = Field("", description="Subtaxa (subspecies, variety)")
    common_name: str = Field("", description="Common/vernacular name")
    biological_status: str = Field("999", description="MCPD biological status code")
    sample_type: str = Field("seed", description="Sample type: seed, vegetative, dna, tissue")
    acquisition_source: str = Field("99", description="MCPD acquisition source code")
    acquisition_date: str | None = Field(None, description="Acquisition date (YYYY-MM-DD)")
    donor_institute: str = Field("", description="Donor institute code")
    donor_accession: str = Field("", description="Donor accession number")
    pedigree: str = Field("", description="Pedigree/ancestry")
    remarks: str = Field("", description="Remarks")
    storage_location: str = Field("", description="Storage location")
    mls_status: str = Field("", description="MLS status")


class CollectionSiteRequest(BaseModel):
    """Request to add collection site"""

    model_config = ConfigDict(
        json_schema_extra={
            "example": {
                "country": "IND",
                "state_province": "Odisha",
                "municipality": "Cuttack",
                "locality": "Near Mahanadi River",
                "latitude": 20.4625,
                "longitude": 85.8830,
                "elevation": 26,
                "collection_date": "2019-11-15",
                "collector_name": "Dr. R. Sharma",
                "collector_institute": "NRRI",
            }
        }
    )

    country: str = Field(..., description="Country code (ISO 3166-1 alpha-3)")
    state_province: str = Field(..., description="State/Province")
    municipality: str = Field("", description="Municipality/District")
    locality: str = Field(..., description="Locality description")
    latitude: float | None = Field(None, ge=-90, le=90, description="Latitude (decimal degrees)")
    longitude: float | None = Field(
        None, ge=-180, le=180, description="Longitude (decimal degrees)"
    )
    elevation: float | None = Field(None, description="Elevation (meters)")
    collection_date: str | None = Field(None, description="Collection date (YYYY-MM-DD)")
    collector_name: str = Field("", description="Collector name")
    collector_institute: str = Field("", description="Collector institute code")


# ============================================
# ENDPOINTS
# ============================================


@router.post("/accessions")
async def register_accession(
    request: AccessionRegisterRequest,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """
    Register a new germplasm accession

    Uses FAO/IPGRI Multi-Crop Passport Descriptors (MCPD) standard.
    """
    await _require_passport_manage_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    try:
        passport = service.register_accession(
            organization_id=organization_id,
            accession_id=request.accession_id,
            accession_name=request.accession_name,
            genus=request.genus,
            species=request.species,
            species_authority=request.species_authority,
            subtaxa=request.subtaxa,
            common_name=request.common_name,
            biological_status=request.biological_status,
            sample_type=request.sample_type,
            acquisition_source=request.acquisition_source,
            acquisition_date=request.acquisition_date,
            donor_institute=request.donor_institute,
            donor_accession=request.donor_accession,
            pedigree=request.pedigree,
            remarks=request.remarks,
            storage_location=request.storage_location,
            mls_status=request.mls_status,
        )

        return {
            "success": True,
            "message": f"Accession {request.accession_id} registered",
            **passport.to_dict(),
        }
    except Exception as e:
        raise HTTPException(500, f"Failed to register accession: {str(e)}")


@router.get("/accessions")
async def list_accessions(
    genus: str | None = Query(None, description="Filter by genus"),
    species: str | None = Query(None, description="Filter by species"),
    biological_status: str | None = Query(None, description="Filter by biological status code"),
    country: str | None = Query(None, description="Filter by collection country"),
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """List germplasm accessions with optional filters"""
    await _require_passport_read_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    passports = service.list_passports(
        organization_id=organization_id,
        genus=genus,
        species=species,
        biological_status=biological_status,
        country=country,
    )

    return {
        "success": True,
        "count": len(passports),
        "filters": {
            "genus": genus,
            "species": species,
            "biological_status": biological_status,
            "country": country,
        },
        "accessions": passports,
    }


@router.get("/accessions/{accession_id}")
async def get_passport(
    accession_id: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """Get passport data for an accession"""
    await _require_passport_read_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    passport = service.get_passport(accession_id, organization_id=organization_id)
    if passport is None:
        raise HTTPException(404, f"Accession {accession_id} not found")

    return {
        "success": True,
        **passport,
    }


@router.post("/accessions/{accession_id}/collection-site")
async def add_collection_site(
    accession_id: str,
    request: CollectionSiteRequest,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """
    Add collection site information to an accession

    Records geographic origin and collection details.
    """
    await _require_passport_manage_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    try:
        passport = service.add_collection_site(
            organization_id=organization_id,
            accession_id=accession_id,
            country=request.country,
            state_province=request.state_province,
            municipality=request.municipality,
            locality=request.locality,
            latitude=request.latitude,
            longitude=request.longitude,
            elevation=request.elevation,
            collection_date=request.collection_date,
            collector_name=request.collector_name,
            collector_institute=request.collector_institute,
        )

        return {
            "success": True,
            "message": f"Collection site added to {accession_id}",
            **passport.to_dict(),
        }
    except ValueError as e:
        raise HTTPException(404, str(e))
    except Exception as e:
        raise HTTPException(500, f"Failed to add collection site: {str(e)}")


@router.get("/search")
async def search_accessions(
    q: str = Query(..., min_length=2, description="Search query"),
    limit: int = Query(50, ge=1, le=200, description="Maximum results"),
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """
    Search accessions by name, ID, or taxonomy

    Searches across accession ID, name, genus, species, and common name.
    """
    await _require_passport_read_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    results = service.search(q, limit, organization_id=organization_id)

    return {
        "success": True,
        "query": q,
        "count": len(results),
        "results": results,
    }


@router.get("/export/mcpd")
async def export_mcpd(
    accession_ids: str | None = Query(
        None, description="Comma-separated accession IDs (empty = all)"
    ),
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """
    Export passport data in MCPD format

    Multi-Crop Passport Descriptors format for data exchange.
    """
    await _require_passport_read_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    ids = accession_ids.split(",") if accession_ids else None
    mcpd_data = service.export_mcpd(ids, organization_id=organization_id)

    return {
        "success": True,
        "format": "MCPD",
        "count": len(mcpd_data),
        "data": mcpd_data,
    }


@router.get("/statistics")
async def get_statistics(
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """Get collection statistics"""
    await _require_passport_read_access(current_user, db)
    organization_id = _current_organization_id(current_user)
    service = get_passport_service()

    stats = service.get_statistics(organization_id=organization_id)

    return {
        "success": True,
        **stats,
    }


@router.get("/biological-status-codes")
async def list_biological_status_codes(
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """List MCPD biological status codes"""
    await _require_passport_read_access(current_user, db)
    return legacy_bijmantra_passport_biological_status_codes()


@router.get("/acquisition-source-codes")
async def list_acquisition_source_codes(
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """List MCPD acquisition source codes"""
    await _require_passport_read_access(current_user, db)
    return legacy_bijmantra_passport_acquisition_source_codes()


async def _require_passport_read_access(current_user, db: AsyncSession) -> None:
    await require_accession_passport_api_access(
        current_user,
        db=db,
        required_permission="germplasm.read",
    )


async def _require_passport_manage_access(current_user, db: AsyncSession) -> None:
    await require_accession_passport_api_access(
        current_user,
        db=db,
        required_permission="germplasm.passport.manage",
    )


def _current_organization_id(current_user: Any) -> int:
    if isinstance(current_user, Mapping):
        return int(current_user["organization_id"])
    return int(getattr(current_user, "organization_id"))
