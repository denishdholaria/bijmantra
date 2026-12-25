//! Capture a field observation and its accession atomically. No stock movement is implied.
use super::{insert_accession, passports};
use crate::{AppState, RegisterAccession, lineage::access};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Collection {
    id: Uuid,
    accession_number: String,
    genus: String,
    species: String,
    common_name: String,
    origin: String,
    collection_date: String,
    collector_name: String,
    latitude: Option<f64>,
    longitude: Option<f64>,
    altitude: Option<f64>,
    habitat: String,
    sample_type: String,
    seed_count: Option<u32>,
    notes: String,
}

fn unavailable(_: impl std::fmt::Debug) -> HttpError {
    StatusCode::INTERNAL_SERVER_ERROR.into()
}
fn invalid(message: &str) -> HttpError {
    HttpError::new((StatusCode::BAD_REQUEST, Json(json!({"message":message}))))
}
pub(crate) async fn save(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<Collection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, "germplasm:accession:write")?;
    if input.id.is_nil()
        || [
            &input.accession_number,
            &input.genus,
            &input.species,
            &input.origin,
        ]
        .iter()
        .any(|v| {
            v.trim().is_empty()
                || v.trim() != v.as_str()
                || v.chars().count() > 128
                || v.chars().any(char::is_control)
        })
        || input.common_name.chars().count() > 256
        || input.common_name.chars().any(char::is_control)
        || !matches!(
            input.sample_type.as_str(),
            "seed" | "cutting" | "tissue" | "pollen" | "dna"
        )
    {
        return Err(invalid(
            "Check the collection number, taxonomy, origin and sample type.",
        ));
    }
    if input.latitude.is_some() != input.longitude.is_some()
        || input.latitude.is_some_and(|x| !(-90.0..=90.0).contains(&x))
        || input
            .longitude
            .is_some_and(|x| !(-180.0..=180.0).contains(&x))
    {
        return Err(invalid(
            "Supply a valid latitude and longitude together or leave both blank.",
        ));
    }
    let mut tx = passports::transaction(&store.pool, tenant)
        .await
        .map_err(unavailable)?;
    let valid: bool = sqlx::query_scalar(
        "SELECT $1::text ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' AND pg_input_is_valid($1::text,'date')",
    )
    .bind(&input.collection_date)
    .fetch_one(&mut *tx)
    .await
    .map_err(unavailable)?;
    if !valid {
        return Err(invalid("Enter a valid collection date."));
    }
    passports::lock_imports(&mut tx, tenant)
        .await
        .map_err(unavailable)?;
    let details = json!(input);
    let prior:Option<(Uuid,i64,bool)>=sqlx::query_as("SELECT accession_id,floor(extract(epoch from recorded_at)*1000)::bigint,
        actor_issuer=$3 AND actor_subject=$4 AND details=$5 FROM accession_field_collections WHERE tenant_id=$1 AND request_id=$2")
        .bind(tenant).bind(input.id).bind(&user.issuer).bind(&user.subject).bind(&details)
        .fetch_optional(&mut *tx).await.map_err(unavailable)?;
    let (id, recorded) = match prior {
        Some((_, _, false)) => return Err(StatusCode::CONFLICT.into()),
        Some((id, time, true)) => (id, time),
        None => {
            let accession = crate::new_accession(
                tenant,
                RegisterAccession {
                    number: input.accession_number,
                    name: (!input.common_name.trim().is_empty()).then_some(input.common_name),
                },
            )
            .map_err(unavailable)?;
            if !insert_accession(&mut tx, &accession)
                .await
                .map_err(unavailable)?
            {
                return Err(HttpError::new((
                    StatusCode::CONFLICT,
                    Json(json!({"message":"This accession number is already registered."})),
                )));
            }
            let recorded:i64=sqlx::query_scalar("INSERT INTO accession_field_collections
                (tenant_id,accession_id,request_id,actor_issuer,actor_subject,details) VALUES($1,$2,$3,$4,$5,$6)
                RETURNING floor(extract(epoch from recorded_at)*1000)::bigint")
                .bind(tenant).bind(accession.id).bind(input.id).bind(user.issuer).bind(user.subject).bind(details)
                .fetch_one(&mut *tx).await.map_err(unavailable)?;
            (accession.id, recorded)
        }
    };
    tx.commit().await.map_err(unavailable)?;
    Ok(Json(
        json!({"accession_id":id,"recorded_at_ms":recorded,"request_id":input.id}),
    ))
}

pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Option<Value>>, HttpError> {
    let (tenant, store) = access(&state, &user, "germplasm:accession:read")?;
    let mut tx = passports::transaction(&store.pool, tenant)
        .await
        .map_err(unavailable)?;
    let record=sqlx::query_scalar("SELECT jsonb_build_object('actor_subject',actor_subject,'actor_issuer',actor_issuer,
        'recorded_at',recorded_at,'details',details) FROM accession_field_collections WHERE tenant_id=$1 AND accession_id=$2")
        .bind(tenant).bind(id).fetch_optional(&mut *tx).await.map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(Json(record))
}
