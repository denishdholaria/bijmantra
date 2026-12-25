use aum_contracts::{ContractError, brapi::metadata};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::lineage::{Plan, PlanFilters, access};

const PROJECTS: &str = "/brapi/v2/crossingprojects";
const PROJECT: &str = "/brapi/v2/crossingprojects/{crossingProjectDbId}";
const PLANS: &str = "/brapi/v2/plannedcrosses";
const CROSSES: &str = "/brapi/v2/crosses";
const PEDIGREE: &str = "/brapi/v2/pedigree";
const READ: &str = "germplasm:accession:read";

/// Verified PostgreSQL crossing and direct pedigree reads.
pub const LINEAGE_READS: &[&str] = &[PROJECTS, PROJECT, PLANS, CROSSES, PEDIGREE];

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(PROJECTS, get(projects))
        .route(PROJECT, get(project))
        .route(PLANS, get(plans))
        .route(CROSSES, get(crosses))
        .route(PEDIGREE, get(pedigree))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectsQuery {
    crossing_project_db_id: Option<Uuid>,
    program_db_id: Option<Uuid>,
    common_crop_name: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlansQuery {
    crossing_project_db_id: Option<Uuid>,
    planned_cross_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CrossesQuery {
    crossing_project_db_id: Option<Uuid>,
    cross_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PedigreeQuery {
    germplasm_db_id: Option<Uuid>,
    include_parents: Option<bool>,
    include_progeny: Option<bool>,
    include_siblings: Option<bool>,
    include_full_tree: Option<bool>,
    pedigree_depth: Option<u8>,
    progeny_depth: Option<u8>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Clone, Copy)]
struct Page {
    number: usize,
    size: usize,
    offset: i64,
}

fn paging(page: Option<usize>, page_size: Option<usize>) -> Result<Page, HttpError> {
    let number = page.unwrap_or(0);
    let size = page_size.unwrap_or(100).clamp(1, 1000);
    let offset = number
        .checked_mul(size)
        .and_then(|offset| i64::try_from(offset).ok())
        .ok_or_else(|| bad("Page is out of range"))?;
    Ok(Page {
        number,
        size,
        offset,
    })
}

fn bad(message: &str) -> HttpError {
    HttpError::new((
        StatusCode::BAD_REQUEST,
        Json(json!({
            "metadata":{"status":[{"messageType":"ERROR","message":message}]},"result":null
        })),
    ))
}

fn db(problem: ContractError) -> StatusCode {
    match problem {
        ContractError::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn page_json(page: Page, total: usize, data: Vec<Value>) -> Json<Value> {
    Json(json!({"metadata":metadata(total,page.number,page.size),"result":{"data":data}}))
}

fn parent(id: Uuid, role: &str) -> Value {
    json!({"germplasmDbId":id,"parentType":role})
}

fn new_plan_json(plan: Plan) -> Value {
    json!({
        "plannedCrossDbId":plan.id,"crossingProjectDbId":plan.crossing_project_id,
        "crossingProjectName":plan.project_name,"crossType":plan.method,
        "parent1":parent(plan.parent1_id,"FEMALE"),"parent2":parent(plan.parent2_id,"MALE"),
        "status":if plan.execution.is_some() { "DONE" } else { "TODO" },
    })
}

async fn projects(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<ProjectsQuery>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, READ)?;
    let page = paging(query.page, query.page_size)?;
    let (total, rows) = store
        .lineage_project_page(
            tenant,
            query.crossing_project_db_id,
            query.program_db_id,
            query.common_crop_name,
            page.size,
            page.offset,
        )
        .await
        .map_err(db)?;
    Ok(page_json(page, total, rows))
}

async fn project(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, READ)?;
    let item = store
        .lineage_project_page(tenant, Some(id), None, None, 1, 0)
        .await
        .map_err(db)?
        .1
        .pop()
        .ok_or_else(|| db(ContractError::NotFound))?;
    Ok(Json(json!({"metadata":metadata(1,0,1),"result":item})))
}

async fn plans(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<PlansQuery>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, READ)?;
    let page = paging(query.page, query.page_size)?;
    let filter = PlanFilters {
        id: query.planned_cross_db_id,
        project_id: query.crossing_project_db_id,
        ..Default::default()
    };
    let (total, rows) = store
        .lineage_filtered(tenant, filter, page.size, page.offset)
        .await
        .map_err(db)?;
    Ok(page_json(
        page,
        total,
        rows.into_iter().map(new_plan_json).collect(),
    ))
}

async fn crosses(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<CrossesQuery>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, READ)?;
    let page = paging(query.page, query.page_size)?;
    let filter = PlanFilters {
        project_id: query.crossing_project_db_id,
        cross_id: query.cross_db_id,
        executed_only: true,
        ..Default::default()
    };
    let (total, rows) = store
        .lineage_filtered(tenant, filter, page.size, page.offset)
        .await
        .map_err(db)?;
    let data = rows.into_iter().filter_map(|row| row.execution.map(|cross| json!({
        "crossDbId":cross.cross_id,"crossName":cross.name,"crossType":row.method,
        "plannedCrossDbId":row.id,"crossingProjectDbId":row.crossing_project_id,
        "crossingProjectName":row.project_name,
        "parent1":parent(cross.current_parent1_id,"FEMALE"),"parent2":parent(cross.current_parent2_id,"MALE"),
    }))).collect();
    Ok(page_json(page, total, data))
}

async fn pedigree(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<PedigreeQuery>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, READ)?;
    let focal = query
        .germplasm_db_id
        .ok_or_else(|| bad("Supply germplasmDbId for direct pedigree"))?;
    if query.include_full_tree == Some(true)
        || query.include_siblings == Some(true)
        || query.pedigree_depth.is_some_and(|depth| depth > 1)
        || query.progeny_depth.is_some_and(|depth| depth > 1)
    {
        return Err(bad("The pilot supports direct parents and offspring only"));
    }
    let page = paging(query.page, query.page_size)?;
    let row = store
        .lineage_pedigree(
            tenant,
            focal,
            query.include_parents != Some(false) && query.pedigree_depth != Some(0),
            query.include_progeny != Some(false) && query.progeny_depth != Some(0),
        )
        .await
        .map_err(db)?;
    let total = usize::from(row.is_some());
    Ok(page_json(
        page,
        total,
        row.into_iter().skip(page.offset as usize).collect(),
    ))
}
