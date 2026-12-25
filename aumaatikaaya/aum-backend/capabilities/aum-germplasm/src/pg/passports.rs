use aum_contracts::passport::{
    EnrichmentTarget, PassportAccession, PassportActor, PassportCreation, PassportExport,
    PassportFilter, PassportImportAttempt, PassportImportMode, PassportInput, PassportPreview,
    PassportReadAudit, PassportReadPage, PassportReadSource, PassportReceipt, PassportReview,
};
use aum_contracts::{ContractError, RegisterAccession, Result};
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;

use super::insert_accession;
use crate::{
    accession_import::{MAX_ACCESSIONS, import_attempt_conflict},
    passport,
};

fn internal(error: sqlx::Error) -> ContractError {
    ContractError::Internal(error.to_string())
}

pub(super) async fn transaction(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<Transaction<'_, Postgres>> {
    let mut tx = pool.begin().await.map_err(internal)?;
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    Ok(tx)
}

pub(super) async fn import(
    pool: &PgPool,
    tenant_id: Uuid,
    mode: PassportImportMode,
    actor: PassportActor,
    rows: Vec<PassportInput>,
    attempt: Option<PassportImportAttempt>,
) -> Result<PassportReceipt> {
    let mut tx = transaction(pool, tenant_id).await?;
    lock_imports(&mut tx, tenant_id).await?;
    if let Some(attempt) = &attempt {
        let saved: Option<(Uuid, i32, String, String, String, Vec<u8>)> = sqlx::query_as(
            "SELECT id, record_count, mode, actor_issuer, actor_subject, source_sha256
             FROM accession_passport_imports WHERE tenant_id=$1 AND request_id=$2",
        )
        .bind(tenant_id)
        .bind(attempt.submission.request_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some((batch_id, count, saved_mode, issuer, subject, sha256)) = saved {
            if saved_mode != mode_name(mode)
                || issuer != actor.issuer
                || subject != actor.subject
                || sha256 != attempt.submission.source_sha256
            {
                return Err(import_attempt_conflict());
            }
            tx.commit().await.map_err(internal)?;
            return Ok(PassportReceipt {
                batch_id,
                imported: count as usize,
            });
        }
        // Under the same tenant lock, recover a matching committed receipt above
        // before refusing any new write under a stale review.
        if matches!(attempt.review, PassportReview::ReplayOnly) {
            return Err(passport::stale_review());
        }
    }
    let (receipt, _) =
        stage_import(&mut tx, tenant_id, mode, actor, rows, attempt.as_ref()).await?;
    tx.commit().await.map_err(internal)?;
    Ok(receipt)
}

pub(super) async fn preview(
    pool: &PgPool,
    tenant_id: Uuid,
    mode: PassportImportMode,
    actor: PassportActor,
    rows: Vec<PassportInput>,
) -> Result<PassportPreview> {
    let mut tx = transaction(pool, tenant_id).await?;
    lock_imports(&mut tx, tenant_id).await?;
    // Resolve the identities under the same constraints and locks as the real import.
    let (receipt, targets) = stage_import(&mut tx, tenant_id, mode, actor, rows, None).await?;
    tx.rollback().await.map_err(internal)?;
    Ok(PassportPreview {
        valid: receipt.imported,
        targets,
    })
}

pub(super) async fn lock_imports(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
) -> Result<()> {
    // A batch can overlap another by number, PUI, or external reference in
    // different row orders. Serialize passport imports for the same tenant.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('aum-germplasm:passport-import:' || $1::text, 0))")
        .bind(tenant_id.to_string())
        .execute(&mut **tx)
        .await
        .map_err(internal)?;
    Ok(())
}

fn mode_name(mode: PassportImportMode) -> &'static str {
    match mode {
        PassportImportMode::Register => "register",
        PassportImportMode::Enrich => "enrich",
    }
}

async fn stage_import(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    mode: PassportImportMode,
    actor: PassportActor,
    mut rows: Vec<PassportInput>,
    attempt: Option<&PassportImportAttempt>,
) -> Result<(PassportReceipt, Vec<EnrichmentTarget>)> {
    let imported = rows.len();
    let mut targets = Vec::new();
    rows.sort_unstable_by(|a, b| a.accession.number.cmp(&b.accession.number));
    let mut attachments = Vec::with_capacity(imported);
    for row in rows {
        let accession_id = match mode {
            PassportImportMode::Register => {
                let accession = crate::new_accession(
                    tenant_id,
                    RegisterAccession {
                        number: row.accession.number.clone(),
                        name: row.accession.name.clone(),
                    },
                )?;
                if !insert_accession(tx, &accession).await? {
                    return Err(passport::duplicate_conflict(row.record));
                }
                accession.id
            }
            PassportImportMode::Enrich => {
                let (id, name, lifecycle_status): (Uuid, Option<String>, String) = sqlx::query_as(
                    "SELECT id, name, lifecycle_status FROM accessions WHERE tenant_id=$1 AND number=$2 FOR UPDATE",
                )
                .bind(tenant_id)
                .bind(&row.accession.number)
                .fetch_optional(&mut **tx)
                .await
                .map_err(internal)?
                .ok_or_else(|| passport::resolve_conflict(row.record))?;
                if passport::name_conflicts(name.as_deref(), row.accession.name.as_deref()) {
                    return Err(passport::resolve_conflict(row.record));
                }
                targets.push(EnrichmentTarget {
                    record: row.record,
                    number: row.accession.number.clone(),
                    accession_id: id,
                    name,
                    lifecycle_status,
                });
                id
            }
        };
        attachments.push((accession_id, row));
    }
    // Lock order follows accession numbers. Reviews and fingerprints follow CSV order.
    targets.sort_unstable_by_key(|target| target.record);
    passport::verify_targets(attempt.map(|a| &a.review), &targets)?;
    let batch_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accession_passport_imports (tenant_id, id, mode, actor_issuer, actor_subject, record_count,
                                                request_id, source_sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(tenant_id).bind(batch_id)
    .bind(mode_name(mode))
    .bind(actor.issuer).bind(actor.subject).bind(imported as i32)
    .bind(attempt.map(|value| value.submission.request_id))
    .bind(attempt.map(|value| value.submission.source_sha256.as_slice()))
    .execute(&mut **tx).await.map_err(internal)?;
    for (accession_id, row) in attachments {
        let inserted = sqlx::query(
            "INSERT INTO accession_passports (tenant_id, accession_id, batch_id, common_crop_name, germplasm_pui,
                   genus, species, country_of_origin_code, external_reference_source, external_reference_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT DO NOTHING",
        )
        .bind(tenant_id).bind(accession_id).bind(batch_id).bind(row.common_crop_name)
        .bind(row.germplasm_pui)
        .bind(row.details.genus)
        .bind(row.details.species)
        .bind(row.details.country_of_origin_code)
        .bind(row.details.external_reference_source)
        .bind(row.details.external_reference_id)
        .execute(&mut **tx).await.map_err(internal)?;
        if inserted.rows_affected() == 0 {
            return Err(passport::duplicate_conflict(row.record));
        }
    }
    Ok((PassportReceipt { batch_id, imported }, targets))
}

pub(super) async fn page(
    pool: &PgPool,
    tenant_id: Uuid,
    filter: PassportFilter,
    limit: usize,
    offset: usize,
    audit: Option<PassportReadAudit>,
) -> Result<PassportReadPage> {
    let mut tx = transaction(pool, tenant_id).await?;
    let (total, rows) = read_page(&mut tx, tenant_id, filter, limit, offset).await?;
    let mut creation = None;
    let receipt_id = if let (Some(audit), Some(first)) = (audit, rows.first()) {
        let source = match audit.source {
            PassportReadSource::SeedBankDetail => {
                creation = Some(read_creation(&mut tx, tenant_id, first.accession_id).await?);
                "seed_bank_detail"
            }
            PassportReadSource::BrApiList => "brapi_list",
            PassportReadSource::BrApiDetail => "brapi_detail",
        };
        let id = Uuid::now_v7();
        let accession_ids: Vec<Uuid> = rows.iter().map(|row| row.accession_id).collect();
        sqlx::query(
            "INSERT INTO accession_passport_reads
             (tenant_id, id, actor_issuer, actor_subject, source, accession_ids)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(audit.actor.issuer)
        .bind(audit.actor.subject)
        .bind(source)
        .bind(accession_ids)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        Some(id)
    } else {
        None
    };
    tx.commit().await.map_err(internal)?;
    Ok(PassportReadPage {
        total,
        rows,
        receipt_id,
        creation,
    })
}

async fn read_creation(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    accession_id: Uuid,
) -> Result<PassportCreation> {
    let Json(creation) = sqlx::query_scalar(
        "SELECT to_jsonb(receipt) FROM (
            SELECT i.id AS batch_id, i.mode, i.actor_issuer, i.actor_subject, i.recorded_at,
                   encode(i.source_sha256, 'hex') AS source_sha256
            FROM accession_passports p JOIN accession_passport_imports i
              ON (p.tenant_id, p.batch_id) = (i.tenant_id, i.id)
            WHERE p.tenant_id = $1 AND p.accession_id = $2
         ) receipt",
    )
    .bind(tenant_id)
    .bind(accession_id)
    .fetch_one(connection)
    .await
    .map_err(internal)?;
    Ok(creation)
}

pub(super) async fn export(
    pool: &PgPool,
    tenant_id: Uuid,
    filter: PassportFilter,
    actor: Option<PassportActor>,
) -> Result<PassportExport> {
    let mut tx = transaction(pool, tenant_id).await?;
    let expected_count = if let Some(batch_id) = filter.import_batch_id {
        let count: i32 = sqlx::query_scalar(
            "SELECT record_count FROM accession_passport_imports WHERE tenant_id=$1 AND id=$2",
        )
        .bind(tenant_id)
        .bind(batch_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?
        .ok_or(ContractError::NotFound)?;
        Some(count as usize)
    } else {
        None
    };
    let (total, rows) = read_page(&mut tx, tenant_id, filter, MAX_ACCESSIONS, 0).await?;
    if expected_count.is_some_and(|count| count != total) {
        return Err(ContractError::Internal(
            "Passport export rows do not match the committed import batch".into(),
        ));
    }
    let mut export = passport::prepare_export(total, &rows)?;
    if let Some(actor) = actor {
        let id = Uuid::now_v7();
        let accession_ids: Vec<Uuid> = rows.iter().map(|row| row.accession_id).collect();
        sqlx::query(
            "INSERT INTO accession_passport_exports
                (tenant_id, id, actor_issuer, actor_subject, accession_ids, csv_sha256)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(actor.issuer)
        .bind(actor.subject)
        .bind(accession_ids)
        .bind(&export.sha256)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        export.receipt_id = Some(id);
    }
    tx.commit().await.map_err(internal)?;
    Ok(export)
}

async fn read_page(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    filter: PassportFilter,
    limit: usize,
    offset: usize,
) -> Result<(usize, Vec<PassportAccession>)> {
    let (total, rows): (i64, Json<Vec<PassportAccession>>) = sqlx::query_as(
        "WITH matches AS (
            SELECT a.id AS accession_id, a.number, a.name, p.common_crop_name, p.germplasm_pui,
                   p.genus, p.species, p.country_of_origin_code, p.external_reference_source, p.external_reference_id
            FROM accession_passports p JOIN accessions a ON (a.tenant_id, a.id) = (p.tenant_id, p.accession_id)
            WHERE p.tenant_id = $1
              AND ($2::uuid IS NULL OR a.id = $2)
              AND ($3::text IS NULL OR a.number = $3)
              AND ($4::text IS NULL OR strpos(lower(a.number), lower($4)) > 0 OR strpos(lower(a.name), lower($4)) > 0)
              AND ($5::text IS NULL OR lower(p.common_crop_name) = lower($5))
              AND ($6::text IS NULL OR p.germplasm_pui = $6)
              AND ($7::uuid IS NULL OR p.batch_id = $7)
         ), page AS (SELECT * FROM matches ORDER BY accession_id LIMIT $8 OFFSET $9)
         SELECT (SELECT count(*) FROM matches),
                (SELECT coalesce(jsonb_agg(to_jsonb(page) ORDER BY accession_id), '[]'::jsonb) FROM page)",
    )
    .bind(tenant_id).bind(filter.accession_id).bind(filter.accession_number)
    .bind(filter.name).bind(filter.crop).bind(filter.pui).bind(filter.import_batch_id)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .bind(i64::try_from(offset).unwrap_or(i64::MAX))
    .fetch_one(connection).await.map_err(internal)?;
    Ok((total as usize, rows.0))
}
