use std::collections::HashSet;

use aum_contracts::{ContractError, PlateRegistrar, PlateStore, Result};
use sqlx::{PgConnection, types::Json};
use uuid::Uuid;

use super::{PgPlateStore, plate_db_error, plate_map::snapshot_rows};
use crate::{
    plate_handoff::{HandoffInput, LabHandoff},
    plate_manifest::{
        FrozenManifest, ManifestFile, ManifestPreview, ManifestSummary, PAGE_SIZE, Reconciliation,
        ReturnCoverage, ReturnInput, ReturnReceipt, ReturnSummary, Snapshot, check_return_manifest,
        parse_return_rows, reconcile_rows, sha256_hex,
    },
    plate_wells,
};

type FrozenRow = (Uuid, String, Json<Snapshot>, Json<PlateRegistrar>, i64);
type ReturnRow = (
    String,
    Json<Reconciliation>,
    Json<PlateRegistrar>,
    i64,
    Option<Uuid>,
);

macro_rules! record_fields {
    () => {
        "id,sha256,snapshot,actor,floor(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms"
    };
}

macro_rules! return_fields {
    () => {
        "source_sha256,report,actor,floor(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms,lab_handoff_id"
    };
}

macro_rules! handoff_fields {
    () => {
        "id,manifest_id,manifest_version,manifest_sha256,export_receipt_id,lab_namespace,order_reference,
         assay,actor,floor(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms"
    };
}

impl PgPlateStore {
    pub(crate) async fn lab_handoff(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
    ) -> Result<Option<LabHandoff>> {
        let mut tx = self.transaction(tenant, true).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        let handoff = find_handoff(&mut tx, tenant, plate, manifest).await?;
        if let Some(handoff) = &handoff {
            verify_handoff(&mut tx, tenant, &frozen, handoff).await?;
        }
        tx.commit().await.map_err(plate_db_error)?;
        Ok(handoff)
    }

    pub(crate) async fn record_lab_handoff(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        input: HandoffInput,
        actor: PlateRegistrar,
    ) -> Result<LabHandoff> {
        let mut tx = self.transaction(tenant, false).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        if frozen.sha256 != input.expected_sha256 {
            return Err(ContractError::Conflict(
                "The handoff references a different manifest checksum".into(),
            ));
        }
        if !matches_export(&mut tx, tenant, &frozen, input.export_receipt_id).await? {
            return Err(ContractError::NotFound);
        }
        let inserted = sqlx::query_as::<_, LabHandoff>(concat!(
            "INSERT INTO plate_lab_handoffs
             (tenant_id,plate_id,manifest_id,id,manifest_version,manifest_sha256,export_receipt_id,
              lab_namespace,order_reference,assay,actor)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
             ON CONFLICT DO NOTHING RETURNING ",
            handoff_fields!(),
        ))
        .bind(tenant)
        .bind(plate)
        .bind(manifest)
        .bind(Uuid::now_v7())
        .bind(i32::from(frozen.snapshot.version))
        .bind(&frozen.sha256)
        .bind(input.export_receipt_id)
        .bind(&input.lab_namespace)
        .bind(&input.order_reference)
        .bind(&input.assay)
        .bind(Json(&actor))
        .fetch_optional(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        let handoff = match inserted {
            Some(handoff) => handoff,
            None => {
                let existing = find_handoff(&mut tx, tenant, plate, manifest)
                    .await?
                    .ok_or_else(|| {
                        ContractError::Conflict(
                            "This lab order reference already belongs to another manifest".into(),
                        )
                    })?;
                if existing.manifest_version != i32::from(frozen.snapshot.version) {
                    return Err(ContractError::Internal(
                        "Lab handoff manifest version mismatch".into(),
                    ));
                }
                existing.replay(&input, &actor)?
            }
        };
        tx.commit().await.map_err(plate_db_error)?;
        Ok(handoff)
    }

    pub(crate) async fn preview_manifest(
        &self,
        tenant: Uuid,
        plate: Uuid,
    ) -> Result<ManifestPreview> {
        plate_wells::require_96(&self.get(tenant, plate).await?)?;
        let mut tx = self.transaction(tenant, true).await?;
        let snapshot = ManifestPreview::new(plate, snapshot_rows(&mut tx, tenant, plate).await?)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(snapshot)
    }

    pub(crate) async fn manifest_history(
        &self,
        tenant: Uuid,
        plate: Uuid,
        offset: i64,
    ) -> Result<Vec<ManifestSummary>> {
        plate_wells::require_96(&self.get(tenant, plate).await?)?;
        let mut tx = self.transaction(tenant, true).await?;
        let records = sqlx::query_as(
            "SELECT id,floor(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms,
                    jsonb_array_length(snapshot->'rows') AS well_count
             FROM plate_submission_manifests WHERE tenant_id=$1 AND plate_id=$2
             ORDER BY recorded_at DESC,id DESC LIMIT $3 OFFSET $4",
        )
        .bind(tenant)
        .bind(plate)
        .bind(PAGE_SIZE)
        .bind(offset)
        .fetch_all(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(records)
    }

    pub(crate) async fn frozen_manifest(
        &self,
        tenant: Uuid,
        plate: Uuid,
        id: Uuid,
    ) -> Result<FrozenManifest> {
        let mut tx = self.transaction(tenant, true).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, id)
            .await?
            .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(frozen)
    }

    pub(crate) async fn download_manifest(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        reader: Option<(&str, &str)>,
    ) -> Result<ManifestFile> {
        let mut tx = self.transaction(tenant, reader.is_none()).await?;
        let (frozen, bytes) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        let receipt_id = if let Some((issuer, subject)) = reader {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO plate_manifest_exports
                 (tenant_id, plate_id, manifest_id, id, sha256, actor_issuer, actor_subject)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(tenant)
            .bind(plate)
            .bind(manifest)
            .bind(id)
            .bind(&frozen.sha256)
            .bind(issuer)
            .bind(subject)
            .execute(&mut *tx)
            .await
            .map_err(plate_db_error)?;
            Some(id)
        } else {
            None
        };
        tx.commit().await.map_err(plate_db_error)?;
        Ok(ManifestFile {
            bytes,
            sha256: frozen.sha256,
            receipt_id,
        })
    }

    pub(crate) async fn freeze_manifest(
        &self,
        tenant: Uuid,
        plate: Uuid,
        id: Uuid,
        expected: &str,
        actor: PlateRegistrar,
    ) -> Result<FrozenManifest> {
        plate_wells::require_96(&self.get(tenant, plate).await?)?;
        let mut tx = self.transaction(tenant, false).await?;
        if let Some((existing, _)) = find(&mut tx, tenant, plate, id).await? {
            return replay(existing, expected, &actor);
        }
        let preview = ManifestPreview::new(plate, snapshot_rows(&mut tx, tenant, plate).await?)?;
        if preview.sha256 != expected {
            return Err(ContractError::Conflict(
                "The plate changed. Review the current assignments first.".into(),
            ));
        }
        if preview.snapshot.rows.is_empty() {
            return Err(ContractError::Invalid(
                "Assign a sample before freezing a manifest".into(),
            ));
        }
        let saved: Option<FrozenRow> = sqlx::query_as(concat!(
            "INSERT INTO plate_submission_manifests (tenant_id,plate_id,id,sha256,snapshot,actor)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (tenant_id,plate_id,id) DO NOTHING RETURNING ",
            record_fields!(),
        ))
        .bind(tenant)
        .bind(plate)
        .bind(id)
        .bind(expected)
        .bind(Json(&preview.snapshot))
        .bind(Json(&actor))
        .fetch_optional(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        let frozen = match saved {
            Some(row) => checked_record(row)?.0,
            None => {
                let (existing, _) = find(&mut tx, tenant, plate, id)
                    .await?
                    .ok_or(ContractError::NotFound)?;
                replay(existing, expected, &actor)?
            }
        };
        tx.commit().await.map_err(plate_db_error)?;
        Ok(frozen)
    }

    pub(crate) async fn preview_return(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        input: ReturnInput,
    ) -> Result<Reconciliation> {
        let mut tx = self.transaction(tenant, true).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        check_return_manifest(&frozen, &input.expected_sha256)?;
        let order = checked_order(&mut tx, tenant, &frozen, input.lab_handoff_id).await?;
        let report = review_file(&mut tx, tenant, &frozen, &input.csv, order.as_ref()).await?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(report)
    }

    pub(crate) async fn save_return(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        input: ReturnInput,
        actor: PlateRegistrar,
    ) -> Result<ReturnReceipt> {
        let mut tx = self.transaction(tenant, false).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        check_return_manifest(&frozen, &input.expected_sha256)?;
        let order = checked_order(&mut tx, tenant, &frozen, input.lab_handoff_id).await?;
        let source = sha256_hex(input.csv.as_bytes());
        if let Some(row) = find_return(&mut tx, tenant, plate, manifest, &source).await? {
            return replay_return(row, &frozen, input.lab_handoff_id);
        }
        let report = review_file(&mut tx, tenant, &frozen, &input.csv, order.as_ref()).await?;
        if report.rows.iter().any(|row| !row.errors.is_empty()) {
            return Err(ContractError::Invalid(
                "Resolve every returned row before saving the reconciliation".into(),
            ));
        }
        let inserted: Option<ReturnRow> = sqlx::query_as(concat!(
            "INSERT INTO plate_return_receipts (tenant_id,plate_id,manifest_id,source_sha256,report,actor,lab_handoff_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (tenant_id,plate_id,manifest_id,source_sha256) DO NOTHING RETURNING ",
            return_fields!(),
        ))
        .bind(tenant)
        .bind(plate)
        .bind(manifest)
        .bind(&source)
        .bind(Json(&report))
        .bind(Json(&actor))
        .bind(input.lab_handoff_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        let row = match inserted {
            Some(row) => row,
            None => find_return(&mut tx, tenant, plate, manifest, &source)
                .await?
                .ok_or(ContractError::NotFound)?,
        };
        let receipt = replay_return(row, &frozen, input.lab_handoff_id)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(receipt)
    }

    pub(crate) async fn return_history(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        offset: i64,
        lab_handoff_id: Option<Uuid>,
    ) -> Result<Vec<ReturnSummary>> {
        let mut tx = self.transaction(tenant, true).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        checked_order(&mut tx, tenant, &frozen, lab_handoff_id).await?;
        let rows = sqlx::query_as(
            "SELECT source_sha256, lab_handoff_id, (report->>'matched')::integer AS matched,
                    floor(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms
             FROM plate_return_receipts WHERE tenant_id=$1 AND plate_id=$2 AND manifest_id=$3
               AND ($6::uuid IS NULL OR lab_handoff_id=$6)
             ORDER BY recorded_at DESC,source_sha256 DESC LIMIT $4 OFFSET $5",
        )
        .bind(tenant)
        .bind(plate)
        .bind(manifest)
        .bind(PAGE_SIZE)
        .bind(offset)
        .bind(lab_handoff_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(rows)
    }

    pub(crate) async fn return_coverage(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        lab_handoff_id: Option<Uuid>,
    ) -> Result<ReturnCoverage> {
        let mut tx = self.transaction(tenant, true).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        checked_order(&mut tx, tenant, &frozen, lab_handoff_id).await?;
        let (saved_files, matched, valid): (i64, Vec<String>, bool) = sqlx::query_as(
            "SELECT count(DISTINCT receipt.source_sha256),
                    coalesce(array_agg(DISTINCT expected.well)
                        FILTER (WHERE expected.well IS NOT NULL), ARRAY[]::text[]),
                    count(expected.well) = count(*)
                      AND count(DISTINCT (receipt.source_sha256, expected.well)) = count(*)
             FROM plate_return_receipts receipt
             CROSS JOIN LATERAL jsonb_array_elements(receipt.report->'rows') AS item(row_data)
             LEFT JOIN jsonb_to_recordset($4::jsonb) AS expected(well text, sample_id text, accession_id text)
               ON item.row_data->>'well' = expected.well
              AND item.row_data->>'sample_id' = expected.sample_id
              AND item.row_data->>'accession_id' = expected.accession_id
              AND item.row_data->'errors' = '[]'::jsonb
             WHERE receipt.tenant_id=$1 AND receipt.plate_id=$2 AND receipt.manifest_id=$3
               AND ($5::uuid IS NULL OR receipt.lab_handoff_id=$5)",
        )
        .bind(tenant)
        .bind(plate)
        .bind(manifest)
        .bind(Json(&frozen.snapshot.rows))
        .bind(lab_handoff_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        if !valid {
            return Err(ContractError::Internal(
                "Saved return coverage contains unmatched or duplicate identities".into(),
            ));
        }
        tx.commit().await.map_err(plate_db_error)?;
        let matched: HashSet<_> = matched.into_iter().collect();
        let (matched_wells, outstanding_wells) = frozen
            .snapshot
            .rows
            .into_iter()
            .map(|row| row.well)
            .partition(|well| matched.contains(well));
        Ok(ReturnCoverage {
            manifest_sha256: frozen.sha256,
            saved_files,
            matched_wells,
            outstanding_wells,
        })
    }

    pub(crate) async fn saved_return(
        &self,
        tenant: Uuid,
        plate: Uuid,
        manifest: Uuid,
        source: &str,
    ) -> Result<ReturnReceipt> {
        let mut tx = self.transaction(tenant, true).await?;
        let (frozen, _) = find(&mut tx, tenant, plate, manifest)
            .await?
            .ok_or(ContractError::NotFound)?;
        let row = find_return(&mut tx, tenant, plate, manifest, source)
            .await?
            .ok_or(ContractError::NotFound)?;
        let receipt = checked_return_receipt(row, &frozen)?;
        checked_order(&mut tx, tenant, &frozen, receipt.lab_handoff_id).await?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(receipt)
    }
}

async fn find_return(
    connection: &mut PgConnection,
    tenant: Uuid,
    plate: Uuid,
    manifest: Uuid,
    source: &str,
) -> Result<Option<ReturnRow>> {
    sqlx::query_as(concat!(
        "SELECT ",
        return_fields!(),
        " FROM plate_return_receipts
          WHERE tenant_id=$1 AND plate_id=$2 AND manifest_id=$3 AND source_sha256=$4",
    ))
    .bind(tenant)
    .bind(plate)
    .bind(manifest)
    .bind(source)
    .fetch_optional(connection)
    .await
    .map_err(plate_db_error)
}

fn checked_return_receipt(
    (source_sha256, Json(report), Json(actor), recorded_at_ms, lab_handoff_id): ReturnRow,
    frozen: &FrozenManifest,
) -> Result<ReturnReceipt> {
    report.validate_saved(&frozen.snapshot)?;
    Ok(ReturnReceipt {
        source_sha256,
        manifest_sha256: frozen.sha256.clone(),
        report,
        actor,
        recorded_at_ms,
        lab_handoff_id,
    })
}

fn replay_return(
    row: ReturnRow,
    frozen: &FrozenManifest,
    requested: Option<Uuid>,
) -> Result<ReturnReceipt> {
    let receipt = checked_return_receipt(row, frozen)?;
    if receipt.lab_handoff_id != requested {
        return Err(ContractError::Conflict(
            "Return was saved under a different lab handoff".into(),
        ));
    }
    Ok(receipt)
}

async fn review_file(
    connection: &mut PgConnection,
    tenant: Uuid,
    frozen: &FrozenManifest,
    csv: &str,
    order: Option<&LabHandoff>,
) -> Result<Reconciliation> {
    let returned = parse_return_rows(csv, order)?;
    let plate = frozen.snapshot.plate_id;
    let current = ManifestPreview::new(plate, snapshot_rows(connection, tenant, plate).await?)?;
    Ok(reconcile_rows(
        &frozen.snapshot,
        returned,
        current.sha256 != frozen.sha256,
    ))
}

async fn verify_handoff(
    connection: &mut PgConnection,
    tenant: Uuid,
    frozen: &FrozenManifest,
    handoff: &LabHandoff,
) -> Result<()> {
    if handoff.manifest_sha256 != frozen.sha256
        || handoff.manifest_version != i32::from(frozen.snapshot.version)
        || !matches_export(connection, tenant, frozen, handoff.export_receipt_id).await?
    {
        return Err(ContractError::Internal(
            "Lab handoff does not match the frozen manifest export".into(),
        ));
    }
    Ok(())
}

async fn checked_order(
    connection: &mut PgConnection,
    tenant: Uuid,
    frozen: &FrozenManifest,
    requested: Option<Uuid>,
) -> Result<Option<LabHandoff>> {
    let Some(id) = requested else { return Ok(None) };
    let order = find_handoff(connection, tenant, frozen.snapshot.plate_id, frozen.id)
        .await?
        .filter(|order| order.id == id)
        .ok_or(ContractError::NotFound)?;
    verify_handoff(connection, tenant, frozen, &order).await?;
    Ok(Some(order))
}

async fn find_handoff(
    connection: &mut PgConnection,
    tenant: Uuid,
    plate: Uuid,
    manifest: Uuid,
) -> Result<Option<LabHandoff>> {
    sqlx::query_as(concat!(
        "SELECT ",
        handoff_fields!(),
        " FROM plate_lab_handoffs WHERE tenant_id=$1 AND plate_id=$2 AND manifest_id=$3",
    ))
    .bind(tenant)
    .bind(plate)
    .bind(manifest)
    .fetch_optional(connection)
    .await
    .map_err(plate_db_error)
}

async fn matches_export(
    connection: &mut PgConnection,
    tenant: Uuid,
    frozen: &FrozenManifest,
    export_receipt_id: Uuid,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM plate_manifest_exports
           WHERE tenant_id=$1 AND id=$2 AND plate_id=$3 AND manifest_id=$4 AND sha256=$5)",
    )
    .bind(tenant)
    .bind(export_receipt_id)
    .bind(frozen.snapshot.plate_id)
    .bind(frozen.id)
    .bind(&frozen.sha256)
    .fetch_one(connection)
    .await
    .map_err(plate_db_error)
}

async fn find(
    connection: &mut PgConnection,
    tenant: Uuid,
    plate: Uuid,
    id: Uuid,
) -> Result<Option<(FrozenManifest, Vec<u8>)>> {
    let row: Option<FrozenRow> = sqlx::query_as(concat!(
        "SELECT ",
        record_fields!(),
        " FROM plate_submission_manifests WHERE tenant_id=$1 AND plate_id=$2 AND id=$3",
    ))
    .bind(tenant)
    .bind(plate)
    .bind(id)
    .fetch_optional(connection)
    .await
    .map_err(plate_db_error)?;
    row.map(checked_record).transpose()
}

fn checked_record(
    (id, sha256, Json(snapshot), Json(actor), recorded_at_ms): FrozenRow,
) -> Result<(FrozenManifest, Vec<u8>)> {
    let bytes = snapshot.canonical_bytes()?;
    if sha256_hex(&bytes) != sha256 {
        return Err(ContractError::Internal(
            "Frozen manifest checksum mismatch".into(),
        ));
    }
    let manifest = FrozenManifest {
        id,
        sha256,
        snapshot,
        actor,
        recorded_at_ms,
    };
    Ok((manifest, bytes))
}

fn replay(
    existing: FrozenManifest,
    expected: &str,
    actor: &PlateRegistrar,
) -> Result<FrozenManifest> {
    if existing.sha256 != expected
        || existing.actor.subject != actor.subject
        || existing.actor.issuer != actor.issuer
    {
        return Err(ContractError::Conflict(
            "This request identifier already belongs to a different manifest submission".into(),
        ));
    }
    Ok(existing)
}
