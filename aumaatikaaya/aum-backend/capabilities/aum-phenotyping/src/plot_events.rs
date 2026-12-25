use aum_contracts::{ContractError, ObservationEditor, brapi::metadata};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, Query, State, rejection::QueryRejection};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Datelike, FixedOffset};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{AppState, PgPEventStore};

#[derive(Deserialize)]
pub(crate) struct EventInput {
    pub(crate) request_id: Uuid,
    pub(crate) observation_unit_id: Uuid,
    pub(crate) name: String,
    pub(crate) event_type: String,
    pub(crate) observed_time: String,
    pub(crate) measurement_value: String,
    pub(crate) measurement_unit: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PlotEvent {
    pub(crate) id: Uuid,
    pub(crate) study_id: Uuid,
    pub(crate) observation_unit_id: Uuid,
    pub(crate) name: String,
    pub(crate) event_type: String,
    pub(crate) observed_time: String,
    pub(crate) measurement_value: String,
    pub(crate) measurement_unit: String,
    pub(crate) actor: ObservationEditor,
    pub(crate) recorded_at_ms: i64,
}

pub(crate) enum EventReadSource {
    NativeList,
    BrApiList,
}

fn event_response(body: impl IntoResponse, receipt: Option<Uuid>) -> Response {
    let mut response = (
        [
            (header::CACHE_CONTROL, "no-store"),
            (
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                "x-plot-event-read-id, x-plot-event-total",
            ),
        ],
        body,
    )
        .into_response();
    if let Some(id) = receipt {
        response.headers_mut().insert(
            "x-plot-event-read-id",
            id.to_string().parse().expect("UUID is a valid header"),
        );
    }
    response
}

#[derive(Default)]
pub(crate) struct EventFilter {
    pub(crate) study: Option<Uuid>,
    pub(crate) plot: Option<Uuid>,
    pub(crate) event: Option<Uuid>,
    pub(crate) kind: Option<String>,
    pub(crate) start: Option<String>,
    pub(crate) end: Option<String>,
}

#[derive(Deserialize)]
struct NativeQuery {
    observation_unit_id: Option<Uuid>,
    limit: Option<usize>,
    offset: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BrapiQuery {
    study_db_id: Option<Uuid>,
    observation_unit_db_id: Option<Uuid>,
    event_db_id: Option<Uuid>,
    event_type: Option<String>,
    date_range_start: Option<String>,
    date_range_end: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

pub(crate) fn native_routes() -> Router<AppState> {
    Router::new().route(
        "/phenotyping/studies/{id}/plot-events",
        get(native_list).post(native_record),
    )
}

fn time(value: &str) -> aum_contracts::Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .filter(|time| {
            time.year() >= 1
                && time.timestamp_subsec_nanos().is_multiple_of(1000)
                && !value.ends_with("-00:00")
        })
        .ok_or_else(|| {
            ContractError::Invalid(
                "Use an RFC 3339 time with a known UTC offset and at most microsecond precision"
                    .into(),
            )
        })
}

fn validate(input: &mut EventInput) -> aum_contracts::Result<()> {
    input.name = input.name.trim().into();
    input.event_type = input.event_type.trim().into();
    input.observed_time = input.observed_time.trim().into();
    input.measurement_value = input.measurement_value.trim().into();
    input.measurement_unit = input.measurement_unit.trim().into();
    if input.request_id.is_nil()
        || !(1..=160).contains(&input.name.chars().count())
        || !(1..=64).contains(&input.event_type.len())
        || !input.event_type.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
    {
        return Err(ContractError::Invalid(
            "Enter a name and a lowercase event type with a valid request ID".into(),
        ));
    }
    if !(1..=24).contains(&input.measurement_unit.chars().count())
        || input.measurement_value.len() > 64
        || !input
            .measurement_value
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
    {
        return Err(ContractError::Invalid(
            "Enter a finite measurement and its unit".into(),
        ));
    }
    time(&input.observed_time)?;
    Ok(())
}

fn scope<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
) -> Result<(Uuid, &'a PgPEventStore), HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .plot_event_store
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((tenant, store))
}

fn error(problem: ContractError) -> HttpError {
    let (code, message) = match problem {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => (StatusCode::NOT_FOUND, "Study or plot unavailable".into()),
        ContractError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Plot event operation failed".into(),
        ),
    };
    HttpError::new((code, Json(json!({"error":{"message":message}}))))
}

async fn native_record(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(study): Path<Uuid>,
    Json(mut input): Json<EventInput>,
) -> Result<Json<PlotEvent>, HttpError> {
    let (tenant, store) = scope(&state, &user)?;
    state.study_store.get(tenant, study).await.map_err(error)?;
    validate(&mut input).map_err(error)?;
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    store
        .record_plot_event(tenant, study, input, actor)
        .await
        .map(Json)
        .map_err(error)
}

async fn native_list(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(study): Path<Uuid>,
    method: Method,
    Query(query): Query<NativeQuery>,
) -> Result<Response, HttpError> {
    let (tenant, store) = scope(&state, &user)?;
    state.study_store.get(tenant, study).await.map_err(error)?;
    let filter = EventFilter {
        study: Some(study),
        plot: query.observation_unit_id,
        ..Default::default()
    };
    let (total, rows, receipt) = store
        .plot_event_page(
            tenant,
            filter,
            query.limit.unwrap_or(50).clamp(1, 200),
            i64::from(query.offset.unwrap_or(0)),
            (method == Method::GET).then_some((&user, EventReadSource::NativeList)),
        )
        .await
        .map_err(error)?;
    Ok(event_response(
        ([("x-plot-event-total", total.to_string())], Json(rows)),
        receipt,
    ))
}

pub(crate) async fn brapi_events(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    method: Method,
    query: Result<Query<BrapiQuery>, QueryRejection>,
) -> Result<Response, HttpError> {
    let (tenant, store) = scope(&state, &user)?;
    let Query(query) = query.map_err(|_| {
        error(ContractError::Invalid(
            "Invalid event filter or page".into(),
        ))
    })?;
    let start = query
        .date_range_start
        .as_deref()
        .map(time)
        .transpose()
        .map_err(error)?;
    let end = query
        .date_range_end
        .as_deref()
        .map(time)
        .transpose()
        .map_err(error)?;
    if start.zip(end).is_some_and(|(start, end)| start > end) {
        return Err(error(ContractError::Invalid(
            "The date range ends before it starts".into(),
        )));
    }
    let page = query.page.unwrap_or(0);
    let size = query.page_size.unwrap_or(100).clamp(1, 1000);
    let offset = page
        .checked_mul(size)
        .and_then(|n| i64::try_from(n).ok())
        .ok_or_else(|| error(ContractError::Invalid("Event page is out of range".into())))?;
    let filter = EventFilter {
        study: query.study_db_id,
        plot: query.observation_unit_db_id,
        event: query.event_db_id,
        kind: query.event_type,
        start: query.date_range_start,
        end: query.date_range_end,
    };
    let (total, rows, receipt) = store
        .plot_event_page(
            tenant,
            filter,
            size,
            offset,
            (method == Method::GET).then_some((&user, EventReadSource::BrApiList)),
        )
        .await
        .map_err(error)?;
    let data: Vec<_> = rows.into_iter().map(|row| json!({
        "eventDbId":row.id,"eventType":row.event_type,"eventDescription":row.name,
        "studyDbId":row.study_id,"observationUnitDbIds":[row.observation_unit_id],
        "eventDateRange":{"discreteDates":[row.observed_time]},
        "eventParameters":[{"name":row.name,"value":row.measurement_value,"units":row.measurement_unit}],
    })).collect();
    Ok(event_response(
        Json(json!({"metadata":metadata(total,page,size),"result":{"data":data}})),
        receipt,
    ))
}
