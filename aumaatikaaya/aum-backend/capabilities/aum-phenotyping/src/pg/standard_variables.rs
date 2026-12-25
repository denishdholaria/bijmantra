use async_trait::async_trait;
use aum_contracts::{ContractError, FieldTrait, ObservationEditor, Result};
use sqlx::{PgConnection, types::Json};
use uuid::Uuid;

use super::{PgObservationStore, field_trait, phenotyping_db_error, phenotyping_tx};
use crate::standard_variables::{
    RegisterStandardVariable, StandardVariable, StandardVariableFilter, StandardVariableStore,
    validate_text,
};

const DEFINITIONS: &str = "SELECT v.id,v.name,v.external_reference,
    jsonb_build_object('id',t.id,'name',t.name,'description',t.description) AS trait,
    jsonb_build_object('id',m.id,'name',m.name,'description',m.description) AS method,
    jsonb_build_object('id',s.id,'name',s.name,'data_type',s.data_type,'unit',s.unit) AS scale
    FROM variables v JOIN traits t ON t.id=v.trait_id JOIN methods m ON m.id=v.method_id
    JOIN scales s ON s.id=v.scale_id WHERE v.tenant_id=$1";

async fn definition(
    connection: &mut PgConnection,
    tenant: Uuid,
    id: Uuid,
) -> Result<StandardVariable> {
    let query = format!("SELECT to_jsonb(r) FROM ({DEFINITIONS} AND v.id=$2) r");
    let Json(record) = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
        .bind(tenant)
        .bind(id)
        .fetch_optional(connection)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
    Ok(record)
}

#[async_trait]
impl StandardVariableStore for PgObservationStore {
    async fn register_definition(
        &self,
        tenant: Uuid,
        mut input: RegisterStandardVariable,
        actor: ObservationEditor,
    ) -> Result<StandardVariable> {
        input.name = validate_text(&input.name, 128, "a variable name")?;
        if let Some(reference) = &mut input.external_reference {
            reference.id = validate_text(&reference.id, 512, "an external reference ID")?;
            reference.source =
                validate_text(&reference.source, 256, "an external reference source")?;
        }
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM traits t CROSS JOIN methods m CROSS JOIN scales s
             WHERE t.id=$1 AND m.id=$2 AND s.id=$3 AND s.data_type='Numerical' AND s.unit IS NOT NULL)",
        )
        .bind(input.trait_id).bind(input.method_id).bind(input.scale_id)
        .fetch_one(&mut *tx).await.map_err(phenotyping_db_error)?;
        if !exists {
            return Err(ContractError::Invalid(
                "Choose an existing trait, method, and numerical scale with a unit".into(),
            ));
        }
        sqlx::query(
            "INSERT INTO variables (tenant_id,id,name,trait_id,method_id,scale_id,external_reference,actor_issuer,actor_subject,recorded_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,clock_timestamp()) ON CONFLICT DO NOTHING",
        )
        .bind(tenant).bind(Uuid::now_v7()).bind(&input.name).bind(input.trait_id).bind(input.method_id).bind(input.scale_id)
        .bind(input.external_reference.as_ref().map(Json)).bind(actor.issuer).bind(actor.subject)
        .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
        let id = sqlx::query_scalar(
            "SELECT id FROM variables WHERE tenant_id=$1 AND trait_id=$2 AND method_id=$3 AND scale_id=$4",
        )
        .bind(tenant).bind(input.trait_id).bind(input.method_id).bind(input.scale_id)
        .fetch_one(&mut *tx).await.map_err(phenotyping_db_error)?;
        let recorded = definition(&mut tx, tenant, id).await?;
        if recorded.name != input.name || recorded.external_reference != input.external_reference {
            return Err(ContractError::Conflict(
                "This trait, method and scale already define a variable in your organization"
                    .into(),
            ));
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(recorded)
    }

    async fn definitions(
        &self,
        tenant: Uuid,
        filter: StandardVariableFilter,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<StandardVariable>)> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let query = format!(
            "WITH matches AS ({DEFINITIONS} AND ($2::uuid IS NULL OR v.id=$2)
              AND ($3::uuid IS NULL OR v.trait_id=$3) AND ($4::uuid IS NULL OR v.method_id=$4) AND ($5::uuid IS NULL OR v.scale_id=$5)),
             page AS (SELECT * FROM matches ORDER BY id LIMIT $6 OFFSET $7)
             SELECT (SELECT count(*) FROM matches),
                    (SELECT coalesce(jsonb_agg(to_jsonb(page) ORDER BY id),'[]'::jsonb) FROM page)",
        );
        let (total, Json(data)): (i64, Json<Vec<StandardVariable>>) =
            sqlx::query_as(sqlx::AssertSqlSafe(query))
                .bind(tenant)
                .bind(filter.id)
                .bind(filter.trait_id)
                .bind(filter.method_id)
                .bind(filter.scale_id)
                .bind(i64::try_from(limit).unwrap_or(i64::MAX))
                .bind(i64::try_from(offset).unwrap_or(i64::MAX))
                .fetch_one(&mut *tx)
                .await
                .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok((total as usize, data))
    }

    async fn map_field_trait(
        &self,
        tenant: Uuid,
        field: Uuid,
        variable: Uuid,
        actor: ObservationEditor,
    ) -> Result<FieldTrait> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let unit: String = sqlx::query_scalar(
            "SELECT unit FROM field_traits WHERE tenant_id=$1 AND id=$2 FOR NO KEY UPDATE",
        )
        .bind(tenant)
        .bind(field)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        let approved = definition(&mut tx, tenant, variable).await?;
        if approved.scale.unit.as_deref() != Some(unit.as_str()) {
            return Err(ContractError::Invalid(
                "The variable scale unit must match the field trait's recorded unit".into(),
            ));
        }
        sqlx::query(
            "INSERT INTO field_trait_variables (tenant_id,field_trait_id,variable_id,actor_issuer,actor_subject)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (tenant_id,field_trait_id) DO NOTHING",
        )
        .bind(tenant).bind(field).bind(variable).bind(actor.issuer).bind(actor.subject)
        .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
        let mapped = field_trait(&mut tx, tenant, field).await?;
        if mapped.variable.as_ref().map(|link| link.id) != Some(variable) {
            return Err(ContractError::Conflict("This field trait already has a variable. Create a separate field trait for a different definition.".into()));
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(mapped)
    }
}
