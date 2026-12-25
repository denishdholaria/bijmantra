use aum_contracts::{ContractError, Result};
use uuid::Uuid;

use super::PgSeedLotStore;

#[derive(Default)]
pub(crate) struct SeedLotCatalogFilter {
    pub id: Option<Uuid>,
    pub accession_id: Option<Uuid>,
    pub accession_name: Option<String>,
}

pub(crate) struct SeedLotIdentity {
    pub id: Uuid,
    pub name: String,
    pub accession: Option<(Uuid, String)>,
}

#[derive(sqlx::FromRow)]
struct PageRow {
    total: i64,
    id: Option<Uuid>,
    lot_number: Option<String>,
    accession_id: Option<Uuid>,
    accession_name: Option<String>,
}

impl PgSeedLotStore {
    pub(crate) async fn catalog_page(
        &self,
        tenant: Uuid,
        filter: SeedLotCatalogFilter,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<SeedLotIdentity>, usize)> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        let rows: Vec<PageRow> = sqlx::query_as(
            "WITH matched AS NOT MATERIALIZED (
                SELECT l.id, l.lot_number, a.id AS accession_id,
                       COALESCE(a.name, a.number) AS accession_name
                FROM seed_lots l
                LEFT JOIN accessions a ON a.tenant_id = l.tenant_id AND a.id = l.accession_id
                WHERE l.tenant_id = $1
                  AND ($2::uuid IS NULL OR l.id = $2)
                  AND ($3::uuid IS NULL OR a.id = $3)
                  AND ($4::text IS NULL OR COALESCE(a.name, a.number) = $4)
             ), page AS (
                SELECT * FROM matched ORDER BY id LIMIT $5 OFFSET $6
             )
             SELECT (SELECT count(*) FROM matched) AS total, page.*
             FROM (SELECT 1) AS tally LEFT JOIN page ON true
             ORDER BY page.id",
        )
        .bind(tenant)
        .bind(filter.id)
        .bind(filter.accession_id)
        .bind(filter.accession_name)
        .bind(limit)
        .bind(offset)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;

        let total = rows.first().map_or(0, |row| row.total as usize);
        let entries = rows
            .into_iter()
            .filter_map(|row| {
                Some(SeedLotIdentity {
                    id: row.id?,
                    name: row.lot_number?,
                    accession: row.accession_id.zip(row.accession_name),
                })
            })
            .collect();
        Ok((entries, total))
    }
}

fn database_error(error: sqlx::Error) -> ContractError {
    ContractError::Internal(error.to_string())
}
