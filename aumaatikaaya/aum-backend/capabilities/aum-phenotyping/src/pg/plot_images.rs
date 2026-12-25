use aum_contracts::{ContractError, Result};
use aum_gateway::AuthenticatedUser;
use sqlx::types::Json;
use uuid::Uuid;

use super::{phenotyping_db_error, phenotyping_tx};
use crate::plot_images::{
    ImageFilter, ImageMetadata, ImageReadPage, ImageReadSource, PlotImageStore, ReservationMode,
};

impl PlotImageStore {
    pub(crate) async fn reserve(
        &self,
        tenant: Uuid,
        request: Uuid,
        image: &ImageMetadata,
        mode: ReservationMode,
    ) -> Result<ImageMetadata> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        // A manually supplied key must never create a new reservation.
        if mode == ReservationMode::CreateOrReplay {
            sqlx::query(
                "INSERT INTO plot_image_uploads
                (tenant_id, id, request_id, study_id, observation_unit_id, capture_source,
                 content_type, byte_length, width, height, sha256, actor_issuer, actor_subject)
             SELECT tenant_id,$2,$3,assigned_study_id,id,$6,$7,$8,$9,$10,$11,$12,$13
             FROM observation_units WHERE tenant_id=$1 AND assigned_study_id=$4 AND id=$5
             ON CONFLICT (tenant_id,request_id) DO NOTHING",
            )
            .bind(tenant)
            .bind(image.id)
            .bind(request)
            .bind(image.study_id)
            .bind(image.observation_unit_id)
            .bind(&image.capture_source)
            .bind(&image.content_type)
            .bind(image.byte_length)
            .bind(image.width as i32)
            .bind(image.height as i32)
            .bind(&image.sha256)
            .bind(&image.actor_issuer)
            .bind(&image.actor_subject)
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        }
        let Json(saved): Json<ImageMetadata> = sqlx::query_scalar(
            "SELECT to_jsonb(image) FROM (
                SELECT i.*, (extract(epoch FROM c.uploaded_at)*1000)::bigint AS uploaded_at_ms
                FROM plot_image_uploads i LEFT JOIN plot_image_completions c
                    ON (c.tenant_id,c.image_id) = (i.tenant_id,i.id)
                WHERE i.tenant_id=$1 AND i.request_id=$2
             ) image",
        )
        .bind(tenant)
        .bind(request)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        if saved.study_id != image.study_id
            || saved.observation_unit_id != image.observation_unit_id
            || saved.actor_issuer != image.actor_issuer
            || saved.actor_subject != image.actor_subject
            || saved.capture_source != image.capture_source
            || saved.sha256 != image.sha256
        {
            return Err(ContractError::Conflict(
                "Plot image request ID already used".into(),
            ));
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(saved)
    }

    pub(crate) async fn complete(
        &self,
        tenant: Uuid,
        mut image: ImageMetadata,
    ) -> Result<ImageMetadata> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        sqlx::query(
            "INSERT INTO plot_image_completions (tenant_id,image_id) VALUES ($1,$2)
             ON CONFLICT (tenant_id,image_id) DO NOTHING",
        )
        .bind(tenant)
        .bind(image.id)
        .execute(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        image.uploaded_at_ms = Some(
            sqlx::query_scalar(
                "SELECT (extract(epoch FROM uploaded_at)*1000)::bigint
             FROM plot_image_completions WHERE tenant_id=$1 AND image_id=$2",
            )
            .bind(tenant)
            .bind(image.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?,
        );
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(image)
    }

    pub(crate) async fn get_image(
        &self,
        tenant: Uuid,
        study: Uuid,
        plot: Uuid,
        image: Uuid,
    ) -> Result<ImageMetadata> {
        self.images(
            tenant,
            ImageFilter {
                study: Some(study),
                plot: Some(plot),
                image: Some(image),
            },
            1,
            0,
            None,
        )
        .await?
        .images
        .pop()
        .ok_or(ContractError::NotFound)
    }

    pub(crate) async fn images(
        &self,
        tenant: Uuid,
        filter: ImageFilter,
        limit: i64,
        offset: i64,
        audit: Option<(&AuthenticatedUser, ImageReadSource)>,
    ) -> Result<ImageReadPage> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let (total, Json(images)): (i64, Json<Vec<ImageMetadata>>) = sqlx::query_as(
            "WITH matching AS NOT MATERIALIZED (
                SELECT i.*, (extract(epoch FROM c.uploaded_at)*1000)::bigint AS uploaded_at_ms
                FROM plot_image_uploads i JOIN plot_image_completions c
                    ON (c.tenant_id,c.image_id) = (i.tenant_id,i.id)
                WHERE i.tenant_id=$1 AND ($2::uuid IS NULL OR i.study_id=$2)
                    AND ($3::uuid IS NULL OR i.observation_unit_id=$3)
                    AND ($4::uuid IS NULL OR i.id=$4)
             ), page AS (SELECT * FROM matching ORDER BY id DESC LIMIT $5 OFFSET $6)
             SELECT (SELECT count(*) FROM matching),
                    coalesce(jsonb_agg(to_jsonb(page) ORDER BY id DESC), '[]'::jsonb) FROM page",
        )
        .bind(tenant)
        .bind(filter.study)
        .bind(filter.plot)
        .bind(filter.image)
        .bind(limit)
        .bind(offset)
        .fetch_one(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        let receipt = if let Some((actor, source)) = audit.filter(|_| !images.is_empty()) {
            let id = Uuid::now_v7();
            let image_ids: Vec<_> = images.iter().map(|image| image.id).collect();
            let source = match source {
                ImageReadSource::NativePlot => "native_plot",
                ImageReadSource::BrApiList => "brapi_list",
                ImageReadSource::BrApiDetail => "brapi_detail",
            };
            sqlx::query(
                "INSERT INTO plot_image_metadata_reads
                    (tenant_id, id, actor_issuer, actor_subject, source, image_ids)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(tenant)
            .bind(id)
            .bind(&actor.issuer)
            .bind(&actor.subject)
            .bind(source)
            .bind(image_ids)
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
            Some(id)
        } else {
            None
        };
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(ImageReadPage {
            total: total as usize,
            images,
            receipt,
        })
    }

    pub(crate) async fn record_content_read(
        &self,
        tenant: Uuid,
        image: Uuid,
        actor: &AuthenticatedUser,
    ) -> Result<Uuid> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let receipt = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO plot_image_content_reads (tenant_id,id,image_id,actor_issuer,actor_subject)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(tenant).bind(receipt).bind(image).bind(&actor.issuer).bind(&actor.subject)
        .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(receipt)
    }
}
