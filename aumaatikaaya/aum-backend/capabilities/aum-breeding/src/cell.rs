#![allow(missing_docs)]
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreedingProject {
    #[serde(rename = "publicId")]
    pub public_id: String,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    #[serde(rename = "crossingYear")]
    pub crossing_year: Option<i32>,
    pub replayed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreedingCross {
    #[serde(rename = "publicId")]
    pub public_id: String,
    pub code: String,
    pub name: String,
    #[serde(rename = "projectRef")]
    pub project_ref: String,
    #[serde(rename = "plannedCrossRef")]
    pub planned_cross_ref: Option<String>,
    #[serde(rename = "femaleParent")]
    pub female_parent: String,
    #[serde(rename = "maleParent")]
    pub male_parent: String,
    #[serde(rename = "crossType")]
    pub cross_type: Option<String>,
    pub generation: Option<String>,
    pub replayed: bool,
}

#[derive(Debug, Serialize)]
pub struct Pagination {
    pub page: u64,
    pub page_size: u64,
    pub total: u64,
}

#[derive(Debug, Serialize)]
pub struct BreedingRecordList<T> {
    pub data: Vec<T>,
    pub pagination: Pagination,
}

#[derive(Debug, Deserialize)]
pub struct CreateBreedingProjectInput {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    #[serde(rename = "crossingYear")]
    pub crossing_year: Option<i32>,
    #[serde(rename = "publicId")]
    pub public_id: Option<String>,
    #[serde(rename = "idempotencyKey")]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateBreedingCrossInput {
    pub code: String,
    pub name: String,
    #[serde(rename = "projectRef")]
    pub project_ref: String,
    #[serde(rename = "plannedCrossRef")]
    pub planned_cross_ref: Option<String>,
    #[serde(rename = "femaleParent")]
    pub female_parent: String,
    #[serde(rename = "maleParent")]
    pub male_parent: String,
    #[serde(rename = "crossType")]
    pub cross_type: Option<String>,
    pub generation: Option<String>,
    #[serde(rename = "publicId")]
    pub public_id: Option<String>,
    #[serde(rename = "idempotencyKey")]
    pub idempotency_key: Option<String>,
}

use async_trait::async_trait;

#[async_trait]
pub trait BreedingCellStore: Send + Sync {
    async fn create_project(
        &self,
        input: CreateBreedingProjectInput,
    ) -> Result<BreedingProject, StatusCode>;
    async fn list_projects(&self) -> Result<Vec<BreedingProject>, StatusCode>;
    async fn get_project(&self, public_id: &str) -> Result<BreedingProject, StatusCode>;
    async fn get_project_by_code(&self, code: &str) -> Result<BreedingProject, StatusCode>;
    async fn create_cross(
        &self,
        input: CreateBreedingCrossInput,
    ) -> Result<BreedingCross, StatusCode>;
    async fn list_crosses(&self) -> Result<Vec<BreedingCross>, StatusCode>;
    async fn get_cross(&self, public_id: &str) -> Result<BreedingCross, StatusCode>;
    async fn get_cross_by_code(&self, code: &str) -> Result<BreedingCross, StatusCode>;
}

#[derive(Clone, Default)]
pub struct CellStore {
    projects: Arc<Mutex<HashMap<String, BreedingProject>>>,
    crosses: Arc<Mutex<HashMap<String, BreedingCross>>>,
    project_idempotency: Arc<Mutex<HashMap<String, (String, String)>>>,
    cross_idempotency: Arc<Mutex<HashMap<String, (String, String)>>>,
}

impl CellStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl BreedingCellStore for CellStore {
    async fn create_project(
        &self,
        input: CreateBreedingProjectInput,
    ) -> Result<BreedingProject, StatusCode> {
        let code = input.code.trim().to_string();
        let name = input.name.trim().to_string();
        let fingerprint = format!(
            "{}|{}|{:?}|{:?}",
            code, name, input.description, input.crossing_year
        );
        if let Some(key) = &input.idempotency_key {
            let found = self.project_idempotency.lock().unwrap().get(key).cloned();
            if let Some((fp, pid)) = found {
                if fp == fingerprint {
                    let store = self.projects.lock().unwrap();
                    if let Some(existing) = store.get(&pid) {
                        let mut replayed = existing.clone();
                        replayed.replayed = true;
                        return Ok(replayed);
                    }
                } else {
                    return Err(StatusCode::CONFLICT);
                }
            }
        }
        // duplicate code check
        {
            let store = self.projects.lock().unwrap();
            if store.values().any(|p| p.code == code) {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
        }
        let public_id = input
            .public_id
            .clone()
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let project = BreedingProject {
            public_id: public_id.clone(),
            code: code.clone(),
            name,
            description: input.description,
            crossing_year: input.crossing_year,
            replayed: false,
        };
        self.projects
            .lock()
            .unwrap()
            .insert(public_id.clone(), project.clone());
        if let Some(key) = &input.idempotency_key {
            self.project_idempotency
                .lock()
                .unwrap()
                .insert(key.clone(), (fingerprint, public_id));
        }
        Ok(project)
    }
    async fn list_projects(&self) -> Result<Vec<BreedingProject>, StatusCode> {
        Ok(self.projects.lock().unwrap().values().cloned().collect())
    }
    async fn get_project(&self, public_id: &str) -> Result<BreedingProject, StatusCode> {
        self.projects
            .lock()
            .unwrap()
            .get(public_id)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)
    }
    async fn get_project_by_code(&self, code: &str) -> Result<BreedingProject, StatusCode> {
        self.projects
            .lock()
            .unwrap()
            .values()
            .find(|&p| p.code == code)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)
    }
    async fn create_cross(
        &self,
        input: CreateBreedingCrossInput,
    ) -> Result<BreedingCross, StatusCode> {
        let code = input.code.trim().to_string();
        let name = input.name.trim().to_string();
        let project_ref = input.project_ref.trim().to_string();
        let female_parent = input.female_parent.trim().to_string();
        let male_parent = input.male_parent.trim().to_string();
        let fingerprint = format!(
            "{}|{}|{}|{}|{}|{:?}|{:?}",
            code, name, project_ref, female_parent, male_parent, input.cross_type, input.generation
        );
        if let Some(key) = &input.idempotency_key {
            let found = self.cross_idempotency.lock().unwrap().get(key).cloned();
            if let Some((fp, pid)) = found {
                if fp == fingerprint {
                    let store = self.crosses.lock().unwrap();
                    if let Some(existing) = store.get(&pid) {
                        let mut replayed = existing.clone();
                        replayed.replayed = true;
                        return Ok(replayed);
                    }
                } else {
                    return Err(StatusCode::CONFLICT);
                }
            }
        }
        // duplicate code check
        {
            let store = self.crosses.lock().unwrap();
            if store.values().any(|c| c.code == code) {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
        }
        let public_id = input
            .public_id
            .clone()
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let cross = BreedingCross {
            public_id: public_id.clone(),
            code: code.clone(),
            name,
            project_ref,
            planned_cross_ref: input.planned_cross_ref,
            female_parent,
            male_parent,
            cross_type: input.cross_type,
            generation: input.generation,
            replayed: false,
        };
        self.crosses
            .lock()
            .unwrap()
            .insert(public_id.clone(), cross.clone());
        if let Some(key) = &input.idempotency_key {
            self.cross_idempotency
                .lock()
                .unwrap()
                .insert(key.clone(), (fingerprint, public_id));
        }
        Ok(cross)
    }
    async fn list_crosses(&self) -> Result<Vec<BreedingCross>, StatusCode> {
        Ok(self.crosses.lock().unwrap().values().cloned().collect())
    }
    async fn get_cross(&self, public_id: &str) -> Result<BreedingCross, StatusCode> {
        self.crosses
            .lock()
            .unwrap()
            .get(public_id)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)
    }
    async fn get_cross_by_code(&self, code: &str) -> Result<BreedingCross, StatusCode> {
        self.crosses
            .lock()
            .unwrap()
            .values()
            .find(|&c| c.code == code)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)
    }
}

#[derive(Deserialize)]
struct ListParams {
    search: Option<String>,
    #[serde(rename = "projectCode")]
    project_code: Option<String>,
    page: Option<u64>,
    #[serde(rename = "pageSize")]
    page_size: Option<u64>,
}

fn paginate<T: Clone>(items: Vec<T>, page: u64, page_size: u64) -> BreedingRecordList<T> {
    let total = items.len() as u64;
    let page = page.max(1);
    let page_size = page_size.clamp(1, 100);
    let start = ((page - 1) * page_size) as usize;
    let data = items
        .into_iter()
        .skip(start)
        .take(page_size as usize)
        .collect();
    BreedingRecordList {
        data,
        pagination: Pagination {
            page,
            page_size,
            total,
        },
    }
}

pub struct AppState<S: BreedingCellStore> {
    pub store: Arc<S>,
}

impl<S: BreedingCellStore> Clone for AppState<S> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
        }
    }
}

impl<S: BreedingCellStore> AppState<S> {
    pub fn new(store: Arc<S>) -> Self {
        Self { store }
    }
}

async fn create_project<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Json(i): Json<CreateBreedingProjectInput>,
) -> Result<Json<BreedingProject>, StatusCode> {
    let project = s.store.create_project(i).await?;
    Ok(Json(project))
}

async fn list_projects<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Query(p): Query<ListParams>,
) -> Result<Json<BreedingRecordList<BreedingProject>>, StatusCode> {
    let search = p.search.clone();
    let mut items = s.store.list_projects().await?;
    if let Some(search) = search {
        let search = search.to_lowercase();
        if !search.is_empty() {
            items.retain(|x| {
                x.code.to_lowercase().starts_with(&search)
                    || x.name.to_lowercase().starts_with(&search)
            });
        }
    }
    items.sort_by(|a, b| a.code.cmp(&b.code));
    let page = p.page.unwrap_or(1);
    let page_size = p.page_size.unwrap_or(20);
    Ok(Json(paginate(items, page, page_size)))
}

async fn get_project<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Path(public_id): Path<String>,
) -> Result<Json<BreedingProject>, StatusCode> {
    let project = s.store.get_project(&public_id).await?;
    Ok(Json(project))
}

async fn get_project_by_code<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Path(code): Path<String>,
) -> Result<Json<BreedingProject>, StatusCode> {
    let project = s.store.get_project_by_code(&code).await?;
    Ok(Json(project))
}

async fn create_cross<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Json(i): Json<CreateBreedingCrossInput>,
) -> Result<Json<BreedingCross>, StatusCode> {
    let cross = s.store.create_cross(i).await?;
    Ok(Json(cross))
}

async fn list_crosses<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Query(p): Query<ListParams>,
) -> Result<Json<BreedingRecordList<BreedingCross>>, StatusCode> {
    let search = p.search.clone();
    let project_code = p.project_code.clone().unwrap_or_default();
    let mut items = s.store.list_crosses().await?;
    if let Some(search) = search {
        let search = search.to_lowercase();
        if !search.is_empty() {
            items.retain(|x| {
                x.code.to_lowercase().starts_with(&search)
                    || x.name.to_lowercase().starts_with(&search)
            });
        }
    }
    if !project_code.is_empty() {
        items.retain(|x| x.project_ref == project_code);
    }
    items.sort_by(|a, b| a.code.cmp(&b.code));
    let page = p.page.unwrap_or(1);
    let page_size = p.page_size.unwrap_or(20);
    Ok(Json(paginate(items, page, page_size)))
}

async fn get_cross<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Path(public_id): Path<String>,
) -> Result<Json<BreedingCross>, StatusCode> {
    let cross = s.store.get_cross(&public_id).await?;
    Ok(Json(cross))
}

async fn get_cross_by_code<S: BreedingCellStore>(
    State(s): State<AppState<S>>,
    Path(code): Path<String>,
) -> Result<Json<BreedingCross>, StatusCode> {
    let cross = s.store.get_cross_by_code(&code).await?;
    Ok(Json(cross))
}

async fn resolve_lineage(Json(_req): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "individuals": [], "status": "empty" }))
}

pub fn routes<S: BreedingCellStore + 'static>(state: AppState<S>) -> Router {
    Router::new()
        .route(
            "/breeding/projects",
            get(list_projects::<S>).post(create_project::<S>),
        )
        .route(
            "/breeding/projects/by-code/{code}",
            get(get_project_by_code::<S>),
        )
        .route("/breeding/projects/{public_id}", get(get_project::<S>))
        .route(
            "/breeding/crosses",
            get(list_crosses::<S>).post(create_cross::<S>),
        )
        .route(
            "/breeding/crosses/by-code/{code}",
            get(get_cross_by_code::<S>),
        )
        .route("/breeding/crosses/{public_id}", get(get_cross::<S>))
        .route("/breeding/pedigree-lineage", post(resolve_lineage))
        .with_state(state)
}

pub fn in_memory_routes() -> Router {
    routes(AppState::new(Arc::new(CellStore::new())))
}
