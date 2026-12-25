use std::collections::HashMap;

use aum_contracts::{ContractError, ObservationEditor, Result};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;

use super::reference_catalog::{catalog_tx, db_error};
use crate::genotype_exchange::{DatasetInput, DatasetReceipt, ResolvedSample};

const UNAVAILABLE_MANIFEST_SAMPLES: &str =
    "One or more manifest samples are unavailable in the active organization";

macro_rules! receipt_fields {
    () => { "variant_set_id,manifest_version,manifest_sha256,assembly_pui,sample_count,variant_count,call_count,actor,
             floor(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms,source" };
}

/// Transactional import and read projection over the authoritative genotype stores.
pub struct PgGenotypeExchange {
    pool: PgPool,
}

pub(crate) struct MatrixFilter {
    pub(crate) dataset: Uuid,
    pub(crate) variant: Option<Uuid>,
    pub(crate) call_set: Option<Uuid>,
    pub(crate) variants: AxisPage,
    pub(crate) call_sets: AxisPage,
    pub(crate) preview: bool,
}

pub(crate) struct AxisPage {
    pub(crate) page: usize,
    pub(crate) size: usize,
    pub(crate) offset: i64,
}

#[derive(Default)]
pub(crate) struct RecordFilter {
    pub(crate) dataset: Option<Uuid>,
    pub(crate) variant: Option<Uuid>,
    pub(crate) call_set: Option<Uuid>,
    pub(crate) reference: Option<Uuid>,
    pub(crate) reference_set: Option<Uuid>,
    pub(crate) sample: Option<Uuid>,
}

macro_rules! record_page {
    ($matching:literal,$limit:literal,$offset:literal$(,)?) => {
        concat!("WITH matching AS NOT MATERIALIZED (", $matching,
            "), page AS (SELECT * FROM matching ORDER BY dataset,ordinal,id LIMIT ", $limit, " OFFSET ", $offset,
            ") SELECT (SELECT count(*) FROM matching),coalesce(jsonb_agg(item ORDER BY dataset,ordinal,id),'[]'::jsonb) FROM page")
    };
}

impl PgGenotypeExchange {
    /// Use the same PostgreSQL pools and tenant context as Genotyping.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(crate) async fn variants(
        &self,
        tenant: Uuid,
        filter: RecordFilter,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (count,Json(rows)):(i64,Json<Vec<Value>>)=sqlx::query_as(record_page!(
            "SELECT v.id,d.variant_set_id AS dataset,v.dataset_ordinal AS ordinal,jsonb_strip_nulls(jsonb_build_object(
                'variantDbId',v.id,'variantNames',jsonb_build_array(v.name),'variantName',v.name,
                'variantSetDbIds',jsonb_build_array(d.variant_set_id),'referenceSetDbId',s.reference_set_id,
                'referenceDbId',v.reference_id,'referenceName',r.name,'start',v.start_offset,
                'end',v.start_offset+length(v.reference_bases),'referenceBases',v.reference_bases,
                'alternateBases',v.alternate_bases)) AS item
             FROM variants v JOIN genotype_datasets d ON d.tenant_id=v.tenant_id AND d.variant_set_id=v.variant_set_id
                JOIN variant_sets s ON s.tenant_id=d.tenant_id AND s.id=d.variant_set_id
                LEFT JOIN \"references\" r ON r.id=v.reference_id
             WHERE v.tenant_id=$1 AND v.dataset_ordinal IS NOT NULL
                AND ($2::uuid IS NULL OR d.variant_set_id=$2) AND ($3::uuid IS NULL OR v.id=$3)
                AND ($4::uuid IS NULL OR v.reference_id=$4) AND ($5::uuid IS NULL OR s.reference_set_id=$5)", "$6", "$7",
        )).bind(tenant).bind(filter.dataset).bind(filter.variant).bind(filter.reference).bind(filter.reference_set)
          .bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((count as usize, rows))
    }

    pub(crate) async fn call_sets(
        &self,
        tenant: Uuid,
        filter: RecordFilter,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (count,Json(rows)):(i64,Json<Vec<Value>>)=sqlx::query_as(record_page!(
            "SELECT s.id,d.variant_set_id AS dataset,s.dataset_ordinal AS ordinal,jsonb_build_object(
                'callSetDbId',s.id,'callSetName',s.name,'sampleDbId',s.sample_id,
                'variantSetDbIds',jsonb_build_array(d.variant_set_id)) AS item
             FROM call_sets s JOIN genotype_datasets d ON d.tenant_id=s.tenant_id AND d.variant_set_id=s.variant_set_id
             WHERE s.tenant_id=$1 AND s.dataset_ordinal IS NOT NULL
                AND ($2::uuid IS NULL OR d.variant_set_id=$2) AND ($3::uuid IS NULL OR s.id=$3)
                AND ($4::uuid IS NULL OR s.sample_id=$4)", "$5", "$6",
        )).bind(tenant).bind(filter.dataset).bind(filter.call_set).bind(filter.sample)
          .bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((count as usize, rows))
    }

    pub(crate) async fn calls(
        &self,
        tenant: Uuid,
        filter: RecordFilter,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (count,Json(rows)):(i64,Json<Vec<Value>>)=sqlx::query_as(record_page!(
            "SELECT c.id,c.dataset_id AS dataset,v.dataset_ordinal*128+s.dataset_ordinal AS ordinal,jsonb_build_object(
                'callSetDbId',c.call_set_id,'callSetName',s.name,'variantDbId',c.variant_id,'variantName',v.name,
                'variantSetDbId',c.dataset_id,'genotypeValue',c.genotype,'additionalInfo',jsonb_build_object('callDbId',c.id)) AS item
             FROM calls c JOIN variants v ON v.tenant_id=c.tenant_id AND v.id=c.variant_id AND v.variant_set_id=c.dataset_id
                JOIN call_sets s ON s.tenant_id=c.tenant_id AND s.id=c.call_set_id AND s.variant_set_id=c.dataset_id
             WHERE c.tenant_id=$1 AND c.dataset_id IS NOT NULL AND v.dataset_ordinal IS NOT NULL AND s.dataset_ordinal IS NOT NULL
               AND ($2::uuid IS NULL OR c.dataset_id=$2) AND ($3::uuid IS NULL OR c.variant_id=$3)
               AND ($4::uuid IS NULL OR c.call_set_id=$4)", "$5", "$6",
        )).bind(tenant).bind(filter.dataset).bind(filter.variant).bind(filter.call_set)
          .bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((count as usize, rows))
    }

    pub(crate) async fn register(
        &self,
        tenant: Uuid,
        input: DatasetInput,
        digest: String,
        actor: ObservationEditor,
    ) -> Result<DatasetReceipt> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        if let Some(receipt) = previous(&mut tx, tenant, input.request_id).await? {
            return replay(receipt, &digest, &actor);
        }
        let assembly = confirm_manifest(&mut tx, tenant, &input).await?;
        let dataset = Uuid::now_v7();
        let call_count = input
            .genotypes
            .iter()
            .flatten()
            .filter(|cell| cell.is_some())
            .count() as i32;
        sqlx::query(
            "INSERT INTO variant_sets(id,tenant_id,name,reference_set_id) VALUES ($1,$2,$3,$4)",
        )
        .bind(dataset)
        .bind(tenant)
        .bind(&input.name)
        .bind(input.reference_set_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let saved: Option<Json<DatasetReceipt>> = sqlx::query_scalar(concat!(
            "WITH saved AS (
                INSERT INTO genotype_datasets (tenant_id,variant_set_id,request_id,manifest_version,
                    manifest_sha256,sample_count,variant_count,call_count,actor,assembly_pui,source)
                VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
                ON CONFLICT (tenant_id,request_id) DO NOTHING RETURNING ",
            receipt_fields!(),
            "
            ) SELECT to_jsonb(saved) FROM saved",
        ))
        .bind(tenant)
        .bind(dataset)
        .bind(input.request_id)
        .bind(input.manifest_version)
        .bind(&digest)
        .bind(input.samples.len() as i32)
        .bind(input.variants.len() as i32)
        .bind(call_count)
        .bind(Json(&actor))
        .bind(assembly)
        .bind(input.source.as_ref().map(Json))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        let Some(Json(saved)) = saved else {
            let receipt = previous(&mut tx, tenant, input.request_id)
                .await?
                .ok_or(ContractError::NotFound)?;
            tx.rollback().await.map_err(db_error)?;
            return replay(receipt, &digest, &actor);
        };

        let call_set_ids: Vec<_> = input.samples.iter().map(|_| Uuid::now_v7()).collect();
        let sample_rows: Vec<_> = input.samples.iter().zip(&call_set_ids).enumerate().map(|(ordinal,(sample,id))|
            json!({"id":id,"sample_id":sample.sample_id,"name":sample.label,"ordinal":ordinal})).collect();
        sqlx::query(
            "INSERT INTO call_sets (id,tenant_id,variant_set_id,sample_id,name,dataset_ordinal)
            SELECT r.id,$1,$2,r.sample_id,r.name,r.ordinal FROM jsonb_to_recordset($3::jsonb)
              AS r(id uuid,sample_id uuid,name text,ordinal integer)",
        )
        .bind(tenant)
        .bind(dataset)
        .bind(Json(sample_rows))
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;

        let variant_ids: Vec<_> = input.variants.iter().map(|_| Uuid::now_v7()).collect();
        let variant_rows: Vec<_> = input.variants.iter().zip(&variant_ids).enumerate().map(|(ordinal,(variant,id))|
            json!({"id":id,"name":variant.label,"reference_id":variant.reference_id,"start_offset":variant.start,
                "reference_bases":variant.reference_bases,"alternate_bases":variant.alternate_bases,"ordinal":ordinal})).collect();
        sqlx::query("INSERT INTO variants (id,tenant_id,variant_set_id,name,reference_id,start_offset,reference_bases,alternate_bases,dataset_ordinal)
            SELECT r.id,$1,$2,r.name,r.reference_id,r.start_offset,r.reference_bases,r.alternate_bases,r.ordinal
            FROM jsonb_to_recordset($3::jsonb) AS r(id uuid,name text,reference_id uuid,start_offset bigint,
                reference_bases text,alternate_bases jsonb,ordinal integer)")
            .bind(tenant).bind(dataset).bind(Json(variant_rows)).execute(&mut *tx).await.map_err(db_error)?;

        let capacity = call_count as usize;
        let mut call_ids = Vec::with_capacity(capacity);
        let mut row_ids = Vec::with_capacity(capacity);
        let mut column_ids = Vec::with_capacity(capacity);
        let mut calls = Vec::with_capacity(capacity);
        for (variant, row) in variant_ids.iter().zip(input.genotypes) {
            for (call_set, cell) in call_set_ids.iter().zip(row) {
                if let Some(cell) = cell {
                    call_ids.push(Uuid::now_v7());
                    row_ids.push(*variant);
                    column_ids.push(*call_set);
                    calls.push(cell.text());
                }
            }
        }
        sqlx::query("INSERT INTO calls(id,tenant_id,dataset_id,variant_id,call_set_id,genotype)
            SELECT cell.id,$1,$2,cell.variant,cell.call_set,cell.gt
            FROM unnest($3::uuid[],$4::uuid[],$5::uuid[],$6::text[]) AS cell(id,variant,call_set,gt)")
            .bind(tenant).bind(dataset).bind(call_ids).bind(row_ids).bind(column_ids).bind(calls)
            .execute(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(saved)
    }

    pub(crate) async fn resolve_vcf_references(
        &self,
        tenant: Uuid,
        reference_set_id: Uuid,
        assembly: &str,
        contigs: &[&str],
    ) -> Result<HashMap<String, (Uuid, Option<i64>)>> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let matches: Vec<(String, Uuid, Option<i64>)> = sqlx::query_as(concat!(
            "SELECT r.name,r.id,r.length FROM \"references\" r
             JOIN reference_sets rs ON rs.id=r.reference_set_id
             WHERE rs.id=$2 AND rs.assembly_pui=$3 AND r.name=ANY($4::text[]) AND ",
            visible_reference_set!(),
        ))
        .bind(tenant)
        .bind(reference_set_id)
        .bind(assembly)
        .bind(contigs)
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let found = matches.len();
        let resolved: HashMap<_, _> = matches
            .into_iter()
            .map(|(name, id, length)| (name, (id, length)))
            .collect();
        if resolved.len() != found || found != contigs.len() {
            return Err(ContractError::Invalid(
                "VCF reference and contigs must resolve unambiguously to the selected assembly"
                    .into(),
            ));
        }
        tx.commit().await.map_err(db_error)?;
        Ok(resolved)
    }

    pub(crate) async fn preview(
        &self,
        tenant: Uuid,
        input: &DatasetInput,
        include_sample_mapping: bool,
    ) -> Result<(String, Option<Vec<ResolvedSample>>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let assembly = confirm_manifest(&mut tx, tenant, input).await?;
        let mapping = if include_sample_mapping {
            let labels: Vec<_> = input
                .samples
                .iter()
                .map(|sample| sample.label.as_str())
                .collect();
            let ids: Vec<_> = input
                .samples
                .iter()
                .map(|sample| sample.sample_id)
                .collect();
            let resolved: Vec<ResolvedSample> = sqlx::query_as(
                "SELECT mapping.label, s.id AS sample_id, s.name AS sample_name, s.germplasm_id AS accession_id
                 FROM unnest($2::text[], $3::uuid[]) WITH ORDINALITY AS mapping(label,sample_id,position)
                 JOIN samples s ON s.id=mapping.sample_id AND s.tenant_id=$1
                 ORDER BY mapping.position",
            )
            .bind(tenant)
            .bind(labels)
            .bind(ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(db_error)?;
            if resolved.len() != input.samples.len() {
                return Err(ContractError::Invalid(UNAVAILABLE_MANIFEST_SAMPLES.into()));
            }
            Some(resolved)
        } else {
            None
        };
        tx.commit().await.map_err(db_error)?;
        Ok((assembly, mapping))
    }

    pub(crate) async fn receipt(&self, tenant: Uuid, id: Uuid) -> Result<DatasetReceipt> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let found: Json<DatasetReceipt> = sqlx::query_scalar(concat!(
            "SELECT to_jsonb(record) FROM (SELECT ",
            receipt_fields!(),
            " FROM genotype_datasets WHERE tenant_id=$1 AND variant_set_id=$2) record",
        ))
        .bind(tenant)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(db_error)?;
        Ok(found.0)
    }

    pub(crate) async fn variant_sets(
        &self,
        tenant: Uuid,
        id: Option<Uuid>,
        reference: Option<Uuid>,
        size: i64,
        offset: i64,
    ) -> Result<(usize, Vec<Value>)> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let (total, Json(rows)): (i64,Json<Vec<Value>>) = sqlx::query_as(
            "WITH matching AS NOT MATERIALIZED (
                SELECT v.id,v.name,v.reference_set_id,d.sample_count,d.variant_count,d.call_count,d.manifest_sha256,d.assembly_pui
                FROM genotype_datasets d JOIN variant_sets v ON v.tenant_id=d.tenant_id AND v.id=d.variant_set_id
                WHERE d.tenant_id=$1 AND ($2::uuid IS NULL OR v.id=$2) AND ($3::uuid IS NULL OR v.reference_set_id=$3)
             ), page AS (SELECT * FROM matching ORDER BY id LIMIT $4 OFFSET $5)
             SELECT (SELECT count(*) FROM matching),coalesce(jsonb_agg(jsonb_build_object(
                'variantSetDbId',id,'variantSetName',name,'referenceSetDbId',reference_set_id,
                'callSetCount',sample_count,'variantCount',variant_count,'additionalInfo',jsonb_build_object(
                  'manifestSHA256',manifest_sha256,'callCount',call_count,'assemblyPUI',assembly_pui)) ORDER BY id),'[]'::jsonb) FROM page",
        ).bind(tenant).bind(id).bind(reference).bind(size).bind(offset).fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok((total as usize, rows))
    }

    pub(crate) async fn matrix(&self, tenant: Uuid, query: MatrixFilter) -> Result<Value> {
        let mut tx = catalog_tx(&self.pool, Some(tenant)).await?;
        let scope: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM genotype_datasets WHERE tenant_id=$1 AND variant_set_id=$2)")
            .bind(tenant).bind(query.dataset).fetch_one(&mut *tx).await.map_err(db_error)?;
        let (variant_ids, variant_count, call_set_ids, call_set_count) = if scope {
            let (variant_count,variant_ids): (i64,Vec<Uuid>) = sqlx::query_as(
                "WITH matching AS NOT MATERIALIZED (SELECT id,dataset_ordinal FROM variants WHERE tenant_id=$1
                   AND variant_set_id=$2 AND dataset_ordinal IS NOT NULL AND ($3::uuid IS NULL OR id=$3))
                 SELECT (SELECT count(*) FROM matching),ARRAY(SELECT id FROM matching ORDER BY dataset_ordinal LIMIT $4 OFFSET $5)",
            ).bind(tenant).bind(query.dataset).bind(query.variant).bind(query.variants.size as i64).bind(query.variants.offset)
             .fetch_one(&mut *tx).await.map_err(db_error)?;
            let (call_set_count,call_set_ids): (i64,Vec<Uuid>) = sqlx::query_as(
                "WITH matching AS NOT MATERIALIZED (SELECT id,dataset_ordinal FROM call_sets WHERE tenant_id=$1
                   AND variant_set_id=$2 AND dataset_ordinal IS NOT NULL AND ($3::uuid IS NULL OR id=$3))
                 SELECT (SELECT count(*) FROM matching),ARRAY(SELECT id FROM matching ORDER BY dataset_ordinal LIMIT $4 OFFSET $5)",
            ).bind(tenant).bind(query.dataset).bind(query.call_set).bind(query.call_sets.size as i64).bind(query.call_sets.offset)
             .fetch_one(&mut *tx).await.map_err(db_error)?;
            (variant_ids, variant_count, call_set_ids, call_set_count)
        } else {
            (vec![], 0, vec![], 0)
        };
        let matrices = if scope && !query.preview {
            let cells: Vec<(Uuid,Uuid,String)> = sqlx::query_as(
                "SELECT variant_id,call_set_id,genotype FROM calls WHERE tenant_id=$1 AND dataset_id=$2
                   AND variant_id=ANY($3::uuid[]) AND call_set_id=ANY($4::uuid[])",
            ).bind(tenant).bind(query.dataset).bind(&variant_ids).bind(&call_set_ids).fetch_all(&mut *tx).await.map_err(db_error)?;
            let mut cells: HashMap<_, _> = cells
                .into_iter()
                .map(|(variant, call, value)| ((variant, call), value))
                .collect();
            let values: Vec<Vec<String>> = variant_ids
                .iter()
                .map(|variant| {
                    call_set_ids
                        .iter()
                        .map(|call| {
                            cells
                                .remove(&(*variant, *call))
                                .unwrap_or_else(|| ".".into())
                        })
                        .collect()
                })
                .collect();
            vec![
                json!({"dataMatrixName":"Genotype","dataMatrixAbbreviation":"GT","dataType":"string","dataMatrix":values}),
            ]
        } else {
            vec![]
        };
        tx.commit().await.map_err(db_error)?;
        Ok(
            json!({"variantSetDbIds":scope.then_some(query.dataset).into_iter().collect::<Vec<_>>(),
            "variantDbIds":variant_ids,"callSetDbIds":call_set_ids,"dataMatrices":matrices,
            "sepPhased":"|","sepUnphased":"/","unknownString":".","expandHomozygotes":true,"pagination":[
                dimension("VARIANTS",query.variants,variant_count),dimension("CALLSETS",query.call_sets,call_set_count)
            ]}),
        )
    }
}

async fn previous(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    request: Uuid,
) -> Result<Option<DatasetReceipt>> {
    let found: Option<Json<DatasetReceipt>> = sqlx::query_scalar(concat!(
        "SELECT to_jsonb(record) FROM (SELECT ",
        receipt_fields!(),
        " FROM genotype_datasets WHERE tenant_id=$1 AND request_id=$2) record",
    ))
    .bind(tenant)
    .bind(request)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_error)?;
    Ok(found.map(|row| row.0))
}

fn replay(
    receipt: DatasetReceipt,
    digest: &str,
    actor: &ObservationEditor,
) -> Result<DatasetReceipt> {
    if receipt.manifest_sha256 != digest
        || receipt.actor.subject != actor.subject
        || receipt.actor.issuer != actor.issuer
    {
        return Err(ContractError::Conflict(
            "This request identifier already belongs to a different submission".into(),
        ));
    }
    Ok(receipt)
}

async fn confirm_manifest(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    input: &DatasetInput,
) -> Result<String> {
    let assembly: String = sqlx::query_scalar(concat!(
        "SELECT rs.assembly_pui FROM reference_sets rs WHERE rs.id=$2 AND rs.assembly_pui IS NOT NULL AND ",
        visible_reference_set!(),
    )).bind(tenant).bind(input.reference_set_id).fetch_optional(&mut **tx).await.map_err(db_error)?
        .ok_or_else(|| ContractError::Invalid("Select a visible, versioned reference assembly".into()))?;
    let samples: Vec<_> = input
        .samples
        .iter()
        .map(|sample| sample.sample_id)
        .collect();
    let sample_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM samples WHERE tenant_id=$1 AND id=ANY($2::uuid[])",
    )
    .bind(tenant)
    .bind(samples)
    .fetch_one(&mut **tx)
    .await
    .map_err(db_error)?;
    if sample_count != input.samples.len() as i64 {
        return Err(ContractError::Invalid(UNAVAILABLE_MANIFEST_SAMPLES.into()));
    }
    let refs: Vec<_> = input
        .variants
        .iter()
        .map(|variant| variant.reference_id)
        .collect();
    let lengths: Vec<(Uuid, Option<i64>)> = sqlx::query_as(
        "SELECT id,length FROM \"references\" WHERE reference_set_id=$1 AND id=ANY($2::uuid[])",
    )
    .bind(input.reference_set_id)
    .bind(refs)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_error)?;
    let lengths: HashMap<_, _> = lengths.into_iter().collect();
    for (index, variant) in input.variants.iter().enumerate() {
        let end = variant
            .start
            .checked_add(variant.reference_bases.len() as i64);
        if !lengths
            .get(&variant.reference_id)
            .copied()
            .flatten()
            .zip(end)
            .is_some_and(|(length, end)| end <= length)
        {
            return Err(ContractError::Invalid(format!(
                "Variant row {} is outside the registered sequence or uses a different assembly",
                index + 1
            )));
        }
    }
    Ok(assembly)
}

fn dimension(id: &str, page: AxisPage, total: i64) -> Value {
    json!({"dimension":id,"page":page.page,"pageSize":page.size,"totalCount":total,"totalPages":(total as usize).div_ceil(page.size)})
}
