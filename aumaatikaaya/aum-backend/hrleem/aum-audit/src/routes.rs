use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::AppState;
use crate::AuditStats;
use crate::EntriesParams;
use crate::ExportParams;
use crate::InMemoryAuditStore;
use crate::SearchParams;
use crate::StatsParams;

async fn list_entries(
    State(s): State<AppState>,
    Query(p): Query<EntriesParams>,
) -> Json<serde_json::Value> {
    let limit = p.limit.unwrap_or(100).min(1000);
    let offset = p.offset.or(p.skip).unwrap_or(0);
    let (entries, total) = s
        .store
        .list_entries(limit, offset)
        .await
        .unwrap_or((vec![], 0));
    Json(serde_json::json!({ "entries": entries, "total": total }))
}

async fn stats(State(s): State<AppState>, Query(p): Query<StatsParams>) -> Json<AuditStats> {
    let hours = p.hours.unwrap_or(24);
    let st = s.store.stats(hours).await.unwrap_or(AuditStats {
        total_entries: 0,
        entries_last_24h: 0,
        by_category: HashMap::new(),
        by_severity: HashMap::new(),
        failed_actions: 0,
        unique_actors: 0,
        unique_ips: 0,
    });
    Json(st)
}

async fn search(
    State(s): State<AppState>,
    Query(p): Query<SearchParams>,
) -> Json<serde_json::Value> {
    let q = p.q.unwrap_or_default();
    let limit = p.limit.unwrap_or(100);
    let (results, total) = s.store.search(&q, limit).await.unwrap_or((vec![], 0));
    Json(serde_json::json!({ "results": results, "total": total }))
}

async fn export(
    State(s): State<AppState>,
    Query(p): Query<ExportParams>,
) -> Json<serde_json::Value> {
    let data = s
        .store
        .export(
            p.start_date,
            p.end_date,
            p.format.unwrap_or_else(|| "json".into()),
        )
        .await
        .unwrap_or(serde_json::json!({ "data": [] }));
    Json(data)
}

/// Returns REST API routes for audit entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/audit/entries", get(list_entries))
        .route("/audit/stats", get(stats))
        .route("/audit/search", get(search))
        .route("/audit/export", get(export))
        .with_state(state)
}

/// Returns in-memory audit routes.
pub fn in_memory_routes() -> Router {
    routes(AppState::new(Arc::new(InMemoryAuditStore::new())))
}

// avoid unused warnings
#[allow(dead_code)]
fn _uuid() -> Uuid {
    Uuid::now_v7()
}
