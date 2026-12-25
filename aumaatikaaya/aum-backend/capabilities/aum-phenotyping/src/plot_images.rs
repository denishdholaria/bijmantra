use std::{fmt::Write, io::Cursor};

use aum_contracts::ContractError;
use aum_gateway::{AuthenticatedUser, HttpError, MembershipRecheck};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;

pub(crate) mod brapi;
mod s3;
use s3::S3;

const PNG: &str = "image/png";
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_SIDE: u32 = 2048;
pub(crate) const READ: &str = "phenotyping:plot-image:read";
const WRITE: &str = "phenotyping:plot-image:write";

/// Stores plot image provenance in PostgreSQL and verified bytes in a private S3 bucket.
pub struct PlotImageStore {
    pub(crate) pool: PgPool,
    objects: S3,
}

impl PlotImageStore {
    /// Resolve explicit image storage configuration. An unset bucket leaves the capability disabled.
    pub fn from_env(pool: PgPool, production: bool) -> Result<Option<Self>, &'static str> {
        Ok(S3::from_env(production)?.map(|objects| Self { pool, objects }))
    }

    async fn save(
        &self,
        tenant: Uuid,
        image: &ImageMetadata,
        bytes: Bytes,
    ) -> Result<(), StatusCode> {
        let status = self
            .objects
            .request(Method::PUT, tenant, image.id, bytes)
            .await?
            .status();
        if !status.is_success()
            && !matches!(
                status,
                StatusCode::PRECONDITION_FAILED | StatusCode::CONFLICT
            )
        {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        // A retry can reach an object that was written before its PostgreSQL completion.
        // Verify the exact bytes before publishing either the initial attempt or the retry.
        self.content(tenant, image).await.map(|_| ())
    }

    async fn content(&self, tenant: Uuid, image: &ImageMetadata) -> Result<Bytes, StatusCode> {
        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        let mut object = self
            .objects
            .request(Method::GET, tenant, image.id, Bytes::new())
            .await?;
        let expected = image.byte_length as usize;
        if object.status() != StatusCode::OK || object.content_length() != Some(expected as u64) {
            return Err(unavailable);
        }
        let mut bytes = Vec::with_capacity(expected);
        while let Some(chunk) = object.chunk().await.map_err(|_| unavailable)? {
            if chunk.len() > expected - bytes.len() {
                return Err(unavailable);
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.len() != expected || digest(&bytes) != image.sha256 {
            return Err(unavailable);
        }
        Ok(bytes.into())
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ImageMetadata {
    pub(crate) id: Uuid,
    pub(crate) study_id: Uuid,
    pub(crate) observation_unit_id: Uuid,
    pub(crate) capture_source: String,
    pub(crate) content_type: String,
    pub(crate) byte_length: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) actor_issuer: String,
    pub(crate) actor_subject: String,
    pub(crate) uploaded_at_ms: Option<i64>,
}

#[derive(Default)]
pub(crate) struct ImageFilter {
    pub(crate) study: Option<Uuid>,
    pub(crate) plot: Option<Uuid>,
    pub(crate) image: Option<Uuid>,
}

pub(crate) enum ImageReadSource {
    NativePlot,
    BrApiList,
    BrApiDetail,
}

pub(crate) struct ImageReadPage {
    pub(crate) total: usize,
    pub(crate) images: Vec<ImageMetadata>,
    pub(crate) receipt: Option<Uuid>,
}

pub(crate) fn metadata_response(body: impl IntoResponse, receipt: Option<Uuid>) -> Response {
    let mut response = ([(header::CACHE_CONTROL, "no-store")], body).into_response();
    if let Some(id) = receipt {
        response.headers_mut().insert(
            "x-plot-image-metadata-read-id",
            id.to_string().parse().expect("UUID is a valid header"),
        );
    }
    response
}

#[derive(Deserialize)]
struct Capture {
    capture_source: String,
}

#[derive(Deserialize)]
struct ImagePage {
    limit: Option<u32>,
    offset: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReservationMode {
    CreateOrReplay,
    RecoverOnly,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/phenotyping/studies/{study}/plots/{plot}/images",
            get(list)
                .post(upload)
                .layer(Extension(ReservationMode::CreateOrReplay)),
        )
        .route(
            "/phenotyping/studies/{study}/plots/{plot}/images/recover",
            post(upload).layer(Extension(ReservationMode::RecoverOnly)),
        )
        .route(
            "/phenotyping/studies/{study}/plots/{plot}/images/{image}/content",
            get(download).head(|| async { StatusCode::METHOD_NOT_ALLOWED }),
        )
        .layer(DefaultBodyLimit::max(MAX_BYTES))
}

fn digest(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    hex
}

fn dimensions(bytes: Bytes) -> Option<(u32, u32)> {
    let mut source = Cursor::new(bytes);
    let mut decoder = png::Decoder::new_with_limits(
        &mut source,
        png::Limits {
            bytes: 16 * 1024 * 1024,
        },
    );
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if !(1..=MAX_SIDE).contains(&width)
        || !(1..=MAX_SIDE).contains(&height)
        || info.animation_control.is_some()
    {
        return None;
    }
    let mut frame = vec![0; reader.output_buffer_size()?];
    reader.next_frame(&mut frame).ok()?;
    reader.finish().ok()?;
    drop(reader);
    // The decoder stops at the PNG end chunk. Require the complete upload to be one image.
    (source.position() == source.get_ref().len() as u64).then_some((width, height))
}

fn failure(status: StatusCode, message: &'static str) -> HttpError {
    HttpError::new((status, Json(json!({ "message": message }))))
}

fn data_error(error: ContractError) -> HttpError {
    match error {
        ContractError::NotFound => {
            failure(StatusCode::NOT_FOUND, "Study, plot or image unavailable")
        }
        ContractError::Conflict(_) => failure(
            StatusCode::CONFLICT,
            "This request already recorded a different image",
        ),
        _ => failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Plot image operation failed",
        ),
    }
}

pub(crate) fn authorized_store<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    permission: &str,
) -> Result<(Uuid, &'a PlotImageStore), HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .plot_image_store
        .as_deref()
        .ok_or_else(|| failure(StatusCode::NOT_IMPLEMENTED, crate::IMAGES_UNAVAILABLE))?;
    if !user.permissions.iter().any(|grant| grant == permission) {
        return Err(StatusCode::FORBIDDEN.into());
    }
    Ok((tenant, store))
}

async fn scoped_store<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    study: Uuid,
    permission: &str,
) -> Result<(Uuid, &'a PlotImageStore), HttpError> {
    let (tenant, store) = authorized_store(state, user, permission)?;
    state
        .study_store
        .get(tenant, study)
        .await
        .map_err(data_error)?;
    Ok((tenant, store))
}

async fn upload(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    recheck: Option<Extension<MembershipRecheck>>,
    Path((study, plot)): Path<(Uuid, Uuid)>,
    Query(capture): Query<Capture>,
    Extension(mode): Extension<ReservationMode>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, HttpError> {
    let (tenant, store) = scoped_store(&state, &user, study, WRITE).await?;
    let Extension(recheck) = recheck.ok_or(StatusCode::FORBIDDEN)?;
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        != Some(PNG)
    {
        return Err(failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Choose a PNG image",
        ));
    }
    let request_id = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|value| !value.is_nil())
        .ok_or_else(|| failure(StatusCode::BAD_REQUEST, "Provide a valid image request ID"))?;
    let capture_source = capture.capture_source.trim();
    if !(1..=160).contains(&capture_source.chars().count())
        || capture_source.chars().any(char::is_control)
    {
        return Err(failure(
            StatusCode::BAD_REQUEST,
            "Enter a capture source of up to 160 characters",
        ));
    }
    let input = bytes.clone();
    let (width, height) = tokio::task::spawn_blocking(move || dimensions(input))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or_else(|| {
            failure(
                StatusCode::BAD_REQUEST,
                "Choose a valid still PNG of up to 2048 × 2048 pixels",
            )
        })?;
    let upload = ImageMetadata {
        id: Uuid::now_v7(),
        study_id: study,
        observation_unit_id: plot,
        capture_source: capture_source.into(),
        content_type: PNG.into(),
        byte_length: bytes.len() as i32,
        width,
        height,
        sha256: digest(&bytes),
        actor_issuer: user.issuer.clone(),
        actor_subject: user.subject.clone(),
        uploaded_at_ms: None,
    };
    let saved = store
        .reserve(tenant, request_id, &upload, mode)
        .await
        .map_err(|error| match (mode, error) {
            (ReservationMode::RecoverOnly, ContractError::NotFound | ContractError::Conflict(_)) =>
                failure(StatusCode::NOT_FOUND, "No matching upload. Check the original request ID, account, plot, capture source and PNG."),
            (_, error) => data_error(error),
        })?;
    store.save(tenant, &saved, bytes).await.map_err(|status| {
        failure(
            status,
            "Image storage is unavailable or the saved bytes could not be verified",
        )
    })?;
    // A verified object stays private until its completion commits. A retry
    // must pass the same membership check even if the bytes already existed.
    recheck.require(&user, WRITE).await.map_err(|status| {
        failure(
            status,
            "Upload permission could not be confirmed. Once access is restored, retry with the same file and capture source.",
        )
    })?;
    let ready = store.complete(tenant, saved).await.map_err(|_| {
        failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "The image bytes were saved. Retry with the same file and capture source to confirm the upload.",
        )
    })?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(ready),
    )
        .into_response())
}

async fn list(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    method: Method,
    Path((study, plot)): Path<(Uuid, Uuid)>,
    Query(page): Query<ImagePage>,
) -> Result<Response, HttpError> {
    let (tenant, store) = scoped_store(&state, &user, study, READ).await?;
    let page = store
        .images(
            tenant,
            ImageFilter {
                study: Some(study),
                plot: Some(plot),
                image: None,
            },
            i64::from(page.limit.unwrap_or(50).clamp(1, 200)),
            i64::from(page.offset.unwrap_or_default()),
            (method == Method::GET).then_some((&user, ImageReadSource::NativePlot)),
        )
        .await
        .map_err(data_error)?;
    Ok(metadata_response(Json(page.images), page.receipt))
}

async fn download(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    recheck: Option<Extension<MembershipRecheck>>,
    Path((study, plot, image)): Path<(Uuid, Uuid, Uuid)>,
) -> Result<Response, HttpError> {
    let (tenant, store) = scoped_store(&state, &user, study, READ).await?;
    let Extension(recheck) = recheck.ok_or(StatusCode::FORBIDDEN)?;
    let image = store
        .get_image(tenant, study, plot, image)
        .await
        .map_err(data_error)?;
    let bytes = store.content(tenant, &image).await.map_err(|status| {
        failure(
            status,
            "Image storage is unavailable or the saved bytes could not be verified",
        )
    })?;
    // Resolve the original membership again after potentially slow storage I/O.
    // Until this succeeds no bytes or successful content receipt can escape.
    recheck.require(&user, READ).await?;
    let receipt = store
        .record_content_read(tenant, image.id, &user)
        .await
        .map_err(data_error)?;
    Ok((
        [
            (header::CONTENT_TYPE, PNG),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        [("x-plot-image-read-id", receipt.to_string())],
        bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_the_entire_still_png() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[32, 128, 32]).unwrap();
        writer.finish().unwrap();

        assert_eq!(dimensions(Bytes::copy_from_slice(&png)), Some((1, 1)));
        assert_eq!(
            dimensions(Bytes::from([png.as_slice(), b"extra"].concat())),
            None
        );
        assert_eq!(
            dimensions(Bytes::from([png.as_slice(), png.as_slice()].concat())),
            None
        );
    }
}
