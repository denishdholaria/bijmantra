use aum_contracts::brapi::metadata;
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{Method, StatusCode},
    response::Response,
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    ImageFilter, ImageMetadata, ImageReadSource, READ, authorized_store, metadata_response,
};
use crate::AppState;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImageQuery {
    image_db_id: Option<Uuid>,
    observation_unit_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

fn project(image: ImageMetadata) -> Value {
    json!({
        "imageDbId": image.id,
        "observationUnitDbId": image.observation_unit_id,
        "imageFileSize": image.byte_length,
        "imageWidth": image.width,
        "imageHeight": image.height,
        "mimeType": image.content_type
    })
}

pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    method: Method,
    query: Result<Query<ImageQuery>, QueryRejection>,
) -> Result<Response, HttpError> {
    let (tenant, store) = authorized_store(&state, &user, READ)?;
    let Query(query) = query.map_err(|_| StatusCode::BAD_REQUEST)?;
    let page = query.page.unwrap_or(0);
    let page_size = query.page_size.unwrap_or(100).clamp(1, 1000);
    let offset = page
        .checked_mul(page_size)
        .and_then(|offset| i64::try_from(offset).ok())
        .ok_or(StatusCode::BAD_REQUEST)?;
    let result = store
        .images(
            tenant,
            ImageFilter {
                plot: query.observation_unit_db_id,
                image: query.image_db_id,
                ..Default::default()
            },
            page_size as i64,
            offset,
            (method == Method::GET).then_some((&user, ImageReadSource::BrApiList)),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(metadata_response(
        Json(json!({
            "metadata": metadata(result.total, page, page_size),
            "result": { "data": result.images.into_iter().map(project).collect::<Vec<_>>() },
        })),
        result.receipt,
    ))
}

pub(crate) async fn detail(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    method: Method,
    Path(image): Path<Uuid>,
) -> Result<Response, HttpError> {
    let (tenant, store) = authorized_store(&state, &user, READ)?;
    let result = store
        .images(
            tenant,
            ImageFilter {
                image: Some(image),
                ..Default::default()
            },
            1,
            0,
            (method == Method::GET).then_some((&user, ImageReadSource::BrApiDetail)),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let saved = result
        .images
        .into_iter()
        .next()
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(metadata_response(
        Json(json!({
            "metadata": metadata(1, 0, 1),
            "result": project(saved),
        })),
        result.receipt,
    ))
}
