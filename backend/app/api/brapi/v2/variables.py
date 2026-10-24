"""
BrAPI v2.1 Observation Variables Endpoints

Database-backed implementation (no in-memory demo data).
Demo data is seeded into Demo Organization via seeders.

GOVERNANCE.md §4.3.1 Compliant: Fully async implementation.
"""

import uuid
from typing import Any

from fastapi import APIRouter, Depends, HTTPException, Query
from pydantic import BaseModel
from sqlalchemy import func, select
from sqlalchemy.ext.asyncio import AsyncSession

from app.api.brapi.shared.ontology import build_ontology_reference, extract_ontology_fields
from brain.shared import get_current_user
from brain.shared import get_optional_user
from brain.shared import get_tenant_db
from app.models.phenotyping import ObservationVariable


router = APIRouter()


class VariableBase(BaseModel):
    observationVariableName: str
    commonCropName: str | None = None
    defaultValue: str | None = None
    growthStage: str | None = None
    institution: str | None = None
    language: str | None = None
    scientist: str | None = None
    status: str | None = None
    synonyms: list[str] | None = None
    # Trait
    traitDbId: str | None = None
    traitName: str | None = None
    traitDescription: str | None = None
    traitClass: str | None = None
    # Method
    methodDbId: str | None = None
    methodName: str | None = None
    methodDescription: str | None = None
    methodClass: str | None = None
    formula: str | None = None
    # Scale
    scaleDbId: str | None = None
    scaleName: str | None = None
    dataType: str | None = None
    decimalPlaces: int | None = None
    validValues: dict | None = None
    # Ontology
    ontologyDbId: str | None = None
    ontologyName: str | None = None
    ontologyTermId: str | None = None
    ontologyVersion: str | None = None
    ontologyDocumentationLinks: list[dict[str, Any]] | None = None
    ontologyReference: dict[str, Any] | None = None


class VariableCreate(VariableBase):
    pass


class VariableUpdate(VariableBase):
    observationVariableName: str | None = None


def _model_to_brapi(var: ObservationVariable) -> dict:
    """Convert SQLAlchemy model to BrAPI response format.

    Args:
        var: The ObservationVariable SQLAlchemy model instance.

    Returns:
        A dictionary formatted for BrAPI v2.1 response.
    """
    return {
        "observationVariableDbId": var.observation_variable_db_id,
        "observationVariableName": var.observation_variable_name,
        "commonCropName": var.common_crop_name,
        "defaultValue": var.default_value,
        "growthStage": var.growth_stage,
        "institution": var.institution,
        "language": var.language,
        "scientist": var.scientist,
        "status": var.status,
        "submissionTimestamp": var.submission_timestamp,
        "synonyms": var.synonyms,
        "trait": {
            "traitDbId": var.trait_db_id,
            "traitName": var.trait_name,
            "traitDescription": var.trait_description,
            "traitClass": var.trait_class,
        }
        if var.trait_name
        else None,
        "method": {
            "methodDbId": var.method_db_id,
            "methodName": var.method_name,
            "methodDescription": var.method_description,
            "methodClass": var.method_class,
            "formula": var.formula,
        }
        if var.method_name
        else None,
        "scale": {
            "scaleDbId": var.scale_db_id,
            "scaleName": var.scale_name,
            "dataType": var.data_type,
            "decimalPlaces": var.decimal_places,
            "validValues": var.valid_values,
        }
        if var.scale_name
        else None,
        "ontologyReference": build_ontology_reference(
            ontology_db_id=var.ontology_db_id,
            ontology_name=var.ontology_name,
            ontology_term_id=var.ontology_term_id,
            ontology_version=var.ontology_version,
            ontology_documentation_links=var.ontology_documentation_links,
        ),
        "additionalInfo": var.additional_info,
        "externalReferences": var.external_references,
    }


@router.get("/variables")
async def list_variables(
    page: int = Query(0, ge=0),
    pageSize: int = Query(20, ge=1, le=1000),
    observationVariableDbId: str | None = None,
    observationVariableName: str | None = None,
    traitClass: str | None = None,
    commonCropName: str | None = None,
    methodDbId: str | None = None,
    scaleDbId: str | None = None,
    ontologyDbId: str | None = None,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_optional_user),
):
    """Get a list of observation variables.

    Args:
        page: The page number for pagination.
        pageSize: The number of items per page.
        observationVariableDbId: Filter by observation variable DB ID.
        observationVariableName: Filter by observation variable name.
        traitClass: Filter by trait class.
        commonCropName: Filter by common crop name.
        methodDbId: Filter by method DB ID.
        scaleDbId: Filter by scale DB ID.
        ontologyDbId: Filter by ontology DB ID.
        db: The database session.
        current_user: The current authenticated user.

    Returns:
        A dictionary containing the list of observation variables and metadata.
    """
    # Build base query with organization filtering
    stmt = select(ObservationVariable)

    # Filter by user's organization (multi-tenant isolation)
    if current_user and current_user.organization_id:
        stmt = stmt.where(ObservationVariable.organization_id == current_user.organization_id)

    # Apply filters
    if observationVariableDbId:
        stmt = stmt.where(ObservationVariable.observation_variable_db_id == observationVariableDbId)
    if observationVariableName:
        stmt = stmt.where(
            ObservationVariable.observation_variable_name.ilike(f"%{observationVariableName}%")
        )
    if traitClass:
        stmt = stmt.where(ObservationVariable.trait_class.ilike(f"%{traitClass}%"))
    if commonCropName:
        stmt = stmt.where(ObservationVariable.common_crop_name.ilike(f"%{commonCropName}%"))
    if methodDbId:
        stmt = stmt.where(ObservationVariable.method_db_id == methodDbId)
    if scaleDbId:
        stmt = stmt.where(ObservationVariable.scale_db_id == scaleDbId)
    if ontologyDbId:
        stmt = stmt.where(ObservationVariable.ontology_db_id == ontologyDbId)

    # Get total count
    count_stmt = select(func.count()).select_from(stmt.subquery())
    total_result = await db.execute(count_stmt)
    total = total_result.scalar() or 0

    # Apply pagination
    stmt = stmt.offset(page * pageSize).limit(pageSize)

    # Execute query
    result = await db.execute(stmt)
    variables = result.scalars().all()
    data = [_model_to_brapi(v) for v in variables]

    return {
        "metadata": {
            "datafiles": [],
            "pagination": {
                "currentPage": page,
                "pageSize": pageSize,
                "totalCount": total,
                "totalPages": (total + pageSize - 1) // pageSize if total > 0 else 0,
            },
            "status": [{"message": "Request successful", "messageType": "INFO"}],
        },
        "result": {"data": data},
    }


@router.post("/variables")
async def create_variable(
    variable: VariableCreate,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """Create a new observation variable.

    Args:
        variable: The observation variable data to create.
        db: The database session.
        current_user: The current authenticated user.

    Returns:
        A dictionary containing the newly created observation variable and metadata.
    """
    org_id = current_user.organization_id if current_user else None
    var_db_id = f"var_{uuid.uuid4().hex[:12]}"
    ontology_fields = extract_ontology_fields(
        variable.ontologyReference,
        ontology_db_id=variable.ontologyDbId,
        ontology_name=variable.ontologyName,
        ontology_term_id=variable.ontologyTermId,
        ontology_version=variable.ontologyVersion,
        ontology_documentation_links=variable.ontologyDocumentationLinks,
    )

    new_var = ObservationVariable(
        organization_id=org_id,
        observation_variable_db_id=var_db_id,
        observation_variable_name=variable.observationVariableName,
        common_crop_name=variable.commonCropName,
        default_value=variable.defaultValue,
        growth_stage=variable.growthStage,
        institution=variable.institution,
        language=variable.language,
        scientist=variable.scientist,
        status=variable.status or "active",
        synonyms=variable.synonyms,
        trait_db_id=variable.traitDbId,
        trait_name=variable.traitName,
        trait_description=variable.traitDescription,
        trait_class=variable.traitClass,
        method_db_id=variable.methodDbId,
        method_name=variable.methodName,
        method_description=variable.methodDescription,
        method_class=variable.methodClass,
        formula=variable.formula,
        scale_db_id=variable.scaleDbId,
        scale_name=variable.scaleName,
        data_type=variable.dataType,
        decimal_places=variable.decimalPlaces,
        valid_values=variable.validValues,
        ontology_db_id=ontology_fields["ontology_db_id"],
        ontology_name=ontology_fields["ontology_name"],
        ontology_term_id=ontology_fields["ontology_term_id"],
        ontology_version=ontology_fields["ontology_version"],
        ontology_documentation_links=ontology_fields["ontology_documentation_links"],
    )

    db.add(new_var)
    await db.commit()
    await db.refresh(new_var)

    return {
        "metadata": {
            "datafiles": [],
            "pagination": {"currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1},
            "status": [{"message": "Variable created successfully", "messageType": "INFO"}],
        },
        "result": _model_to_brapi(new_var),
    }


@router.get("/variables/{observationVariableDbId}")
async def get_variable(
    observationVariableDbId: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_optional_user),
):
    """Get an observation variable by its ID.

    Args:
        observationVariableDbId: The ID of the observation variable.
        db: The database session.
        current_user: The current authenticated user.

    Returns:
        A dictionary containing the observation variable data and metadata.

    Raises:
        HTTPException: If the observation variable is not found.
    """
    stmt = select(ObservationVariable).where(
        ObservationVariable.observation_variable_db_id == observationVariableDbId
    )
    if current_user and current_user.organization_id:
        stmt = stmt.where(ObservationVariable.organization_id == current_user.organization_id)
    result = await db.execute(stmt)
    var = result.scalar_one_or_none()

    if not var:
        raise HTTPException(status_code=404, detail="Observation variable not found")

    return {
        "metadata": {
            "datafiles": [],
            "pagination": {"currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1},
            "status": [],
        },
        "result": _model_to_brapi(var),
    }


@router.put("/variables/{observationVariableDbId}")
async def update_variable(
    observationVariableDbId: str,
    variable: VariableUpdate,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """Update an existing observation variable.

    Args:
        observationVariableDbId: The ID of the observation variable to update.
        variable: The observation variable data to update.
        db: The database session.
        current_user: The current authenticated user.

    Returns:
        A dictionary containing the updated observation variable and metadata.

    Raises:
        HTTPException: If the observation variable is not found.
    """
    stmt = select(ObservationVariable).where(
        ObservationVariable.observation_variable_db_id == observationVariableDbId
    )
    if current_user and current_user.organization_id:
        stmt = stmt.where(ObservationVariable.organization_id == current_user.organization_id)
    result = await db.execute(stmt)
    var = result.scalar_one_or_none()

    if not var:
        raise HTTPException(status_code=404, detail="Observation variable not found")

    # Update fields if provided
    if variable.observationVariableName:
        var.observation_variable_name = variable.observationVariableName
    if variable.commonCropName:
        var.common_crop_name = variable.commonCropName
    if variable.traitName:
        var.trait_name = variable.traitName
    if variable.traitDescription:
        var.trait_description = variable.traitDescription
    if variable.traitClass:
        var.trait_class = variable.traitClass
    if variable.methodName:
        var.method_name = variable.methodName
    if variable.methodDescription:
        var.method_description = variable.methodDescription
    if variable.scaleName:
        var.scale_name = variable.scaleName
    if variable.dataType:
        var.data_type = variable.dataType
    if variable.status:
        var.status = variable.status

    if (
        variable.ontologyReference is not None
        or variable.ontologyDbId is not None
        or variable.ontologyName is not None
        or variable.ontologyTermId is not None
        or variable.ontologyVersion is not None
        or variable.ontologyDocumentationLinks is not None
    ):
        ontology_fields = extract_ontology_fields(
            variable.ontologyReference,
            ontology_db_id=variable.ontologyDbId,
            ontology_name=variable.ontologyName,
            ontology_term_id=variable.ontologyTermId,
            ontology_version=variable.ontologyVersion,
            ontology_documentation_links=variable.ontologyDocumentationLinks,
        )
        for attr, value in ontology_fields.items():
            if value is not None:
                setattr(var, attr, value)

    await db.commit()
    await db.refresh(var)

    return {
        "metadata": {
            "datafiles": [],
            "pagination": {"currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1},
            "status": [{"message": "Variable updated successfully", "messageType": "INFO"}],
        },
        "result": _model_to_brapi(var),
    }


@router.delete("/variables/{observationVariableDbId}")
async def delete_variable(
    observationVariableDbId: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user=Depends(get_current_user),
):
    """Delete an observation variable.

    Args:
        observationVariableDbId: The ID of the observation variable to delete.
        db: The database session.
        current_user: The current authenticated user.

    Returns:
        A dictionary confirming the deletion.

    Raises:
        HTTPException: If the observation variable is not found.
    """
    stmt = select(ObservationVariable).where(
        ObservationVariable.observation_variable_db_id == observationVariableDbId
    )
    if current_user and current_user.organization_id:
        stmt = stmt.where(ObservationVariable.organization_id == current_user.organization_id)
    result = await db.execute(stmt)
    var = result.scalar_one_or_none()

    if not var:
        raise HTTPException(status_code=404, detail="Observation variable not found")

    await db.delete(var)
    await db.commit()

    return {
        "metadata": {
            "datafiles": [],
            "pagination": {"currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1},
            "status": [{"message": "Variable deleted successfully", "messageType": "INFO"}],
        },
        "result": {"observationVariableDbId": observationVariableDbId},
    }
