use std::collections::{BTreeSet, HashMap};

use aum_contracts::{
    ContractError, Result, SeedLot, SeedLotBalanceReader, SeedLotReadAudit, VerifiedSeedLotBalance,
    VerifiedSeedLotBalances,
};
use aum_gateway::AuthenticatedUser;
use serde::Serialize;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{
    PgSeedBankStore,
    lot_movement::{Movement, MovementActor, MovementReceipt, VaultBalance, display_quantity},
    read_receipts,
};

const HISTORY_LIMIT: usize = 50;

macro_rules! receipt_columns {
    () => {
        r#"id, lot_id, kind, quantity_scaled, unit, reason, from_vault_id, to_vault_id, to_lot_id,
         stocktake_reference, to_char(stocktake_date, 'YYYY-MM-DD') AS stocktake_date,
         actor_issuer, actor_subject, brapi_batch_id, brapi_batch_index,
         (extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms,
         to_char(recorded_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS recorded_at_utc"#
    };
}

macro_rules! lot_deltas {
    () => {
        "WITH included AS (SELECT DISTINCT unnest($2::uuid[]) AS lot_id), deltas AS (
            SELECT l.lot_id, m.to_vault_id AS vault, m.unit, m.quantity_scaled::numeric AS delta
            FROM included l JOIN seedbank_lot_movements m
              ON m.tenant_id=$1 AND ((m.lot_id=l.lot_id AND m.to_lot_id IS NULL) OR m.to_lot_id=l.lot_id)
            WHERE m.to_vault_id IS NOT NULL
            UNION ALL
            SELECT l.lot_id, m.from_vault_id, m.unit, -m.quantity_scaled::numeric
            FROM included l JOIN seedbank_lot_movements m ON m.tenant_id=$1 AND m.lot_id=l.lot_id
            WHERE m.from_vault_id IS NOT NULL
        ) "
    };
}

// A positive lot total can conceal a negative vault, and scaled quantities
// are comparable only within the dimension set by the opening stocktake.
macro_rules! lot_positions {
    () => {
        concat!(
            lot_deltas!(),
            ", positions AS (
                SELECT d.lot_id, d.vault, d.unit, sum(d.delta) AS balance,
                       (opening.unit IS NOT NULL AND d.unit=opening.unit AND sum(d.delta)>=0) AS valid
                FROM deltas d LEFT JOIN seedbank_lot_movements opening
                  ON opening.tenant_id=$1 AND opening.lot_id=d.lot_id AND opening.kind='opening'
                GROUP BY d.lot_id, d.vault, d.unit, opening.unit
            ) "
        )
    };
}

#[derive(sqlx::FromRow)]
struct MovementRow {
    id: Uuid,
    lot_id: Uuid,
    kind: String,
    quantity_scaled: i64,
    unit: String,
    reason: String,
    from_vault_id: Option<Uuid>,
    to_vault_id: Option<Uuid>,
    to_lot_id: Option<Uuid>,
    stocktake_reference: Option<String>,
    stocktake_date: Option<String>,
    actor_issuer: String,
    actor_subject: String,
    recorded_at_ms: i64,
    brapi_batch_id: Option<Uuid>,
    brapi_batch_index: Option<i32>,
    recorded_at_utc: String,
}

impl MovementRow {
    fn replay(
        self,
        lot: Uuid,
        input: &Movement,
        actor: &AuthenticatedUser,
    ) -> Result<MovementReceipt> {
        if self.lot_id != lot
            || self.kind != input.kind
            || self.quantity_scaled != input.scaled
            || self.unit != input.unit
            || self.reason != input.reason
            || self.from_vault_id != input.from_vault_id
            || self.to_vault_id != input.to_vault_id
            || self.to_lot_id != input.to_lot_id
            || self.stocktake_reference != input.stocktake_reference
            || self.stocktake_date != input.stocktake_date
            || self.actor_issuer != actor.issuer
            || self.actor_subject != actor.subject
        {
            return Err(conflict(
                "This request already recorded a different movement",
            ));
        }
        Ok(self.into_receipt())
    }

    fn into_receipt(self) -> MovementReceipt {
        MovementReceipt {
            id: self.id,
            lot_id: self.lot_id,
            kind: self.kind,
            quantity: display_quantity(i128::from(self.quantity_scaled), &self.unit),
            unit: self.unit,
            reason: self.reason,
            from_vault_id: self.from_vault_id,
            to_vault_id: self.to_vault_id,
            to_lot_id: self.to_lot_id,
            stocktake_reference: self.stocktake_reference,
            stocktake_date: self.stocktake_date,
            actor: MovementActor {
                issuer: self.actor_issuer,
                subject: self.actor_subject,
            },
            recorded_at_ms: self.recorded_at_ms,
            brapi_batch_id: self.brapi_batch_id,
            brapi_batch_index: self.brapi_batch_index,
            recorded_at_utc: self.recorded_at_utc,
        }
    }
}

#[derive(Serialize)]
struct Reconciliation {
    movement_count: i64,
    opening: String,
    received: String,
    issued: String,
    correction_in: String,
    correction_out: String,
    transfer_in: String,
    transfer_out: String,
    relocated: String,
}

// Independently group all receipts by their effect on this lot. The positions
// query instead debits and credits individual vaults. Both use the same snapshot.
async fn reconcile(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    lot: Uuid,
    unit: &str,
    position_total: i128,
) -> Result<Reconciliation> {
    let groups: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT CASE
           WHEN kind='lot_transfer' AND to_lot_id=$2 THEN 'transfer_in'
           WHEN kind='lot_transfer' THEN 'transfer_out'
           WHEN kind='correction' AND from_vault_id IS NULL THEN 'correction_in'
           WHEN kind='correction' THEN 'correction_out'
           ELSE kind END AS activity,
           unit, count(*), sum(quantity_scaled)::text
         FROM seedbank_lot_movements
         WHERE tenant_id=$1 AND (lot_id=$2 OR to_lot_id=$2)
         GROUP BY activity, unit",
    )
    .bind(tenant)
    .bind(lot)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let invalid =
        || ContractError::Internal("Seed lot receipts disagree with vault balances".into());
    let mut quantities = HashMap::new();
    let mut movement_count = 0_i64;
    let mut balance = 0_i128;
    for (activity, recorded_unit, count, sum) in groups {
        if recorded_unit != unit || (activity == "opening" && count != 1) {
            return Err(invalid());
        }
        let scaled = parse_balance(&sum)?;
        movement_count = movement_count.checked_add(count).ok_or_else(invalid)?;
        let change = match activity.as_str() {
            "opening" | "receipt" | "transfer_in" | "correction_in" => scaled,
            "issue" | "transfer_out" | "correction_out" => -scaled,
            "transfer" => 0,
            _ => return Err(invalid()),
        };
        balance = balance.checked_add(change).ok_or_else(invalid)?;
        quantities.insert(activity, scaled);
    }
    if !quantities.contains_key("opening") || balance != position_total {
        return Err(invalid());
    }
    let amount = |kind: &str| display_quantity(quantities.get(kind).copied().unwrap_or(0), unit);
    Ok(Reconciliation {
        movement_count,
        opening: amount("opening"),
        received: amount("receipt"),
        issued: amount("issue"),
        correction_in: amount("correction_in"),
        correction_out: amount("correction_out"),
        transfer_in: amount("transfer_in"),
        transfer_out: amount("transfer_out"),
        relocated: amount("transfer"),
    })
}

#[derive(Serialize)]
pub(crate) struct MovementHistory {
    lot_id: Uuid,
    accession_id: Option<Uuid>,
    unit: Option<String>,
    total: Option<String>,
    balances: Vec<VaultBalance>,
    reconciliation: Option<Reconciliation>,
    movements: Vec<MovementReceipt>,
    next_offset: Option<u32>,
}

pub(crate) enum LedgerTransaction {
    Read { audited: bool },
    Movement,
}

impl PgSeedBankStore {
    pub(crate) async fn movement_tx(
        &self,
        tenant: Uuid,
        mode: LedgerTransaction,
    ) -> Result<Transaction<'_, Postgres>> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query(match mode {
            LedgerTransaction::Read { audited: false } => {
                "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY"
            }
            LedgerTransaction::Read { audited: true } => {
                "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ WRITE"
            }
            LedgerTransaction::Movement => "SET TRANSACTION ISOLATION LEVEL READ COMMITTED",
        })
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        Ok(tx)
    }

    pub(crate) async fn record_movement(
        &self,
        tenant: Uuid,
        lot: Uuid,
        input: Movement,
        actor: &AuthenticatedUser,
    ) -> Result<MovementReceipt> {
        let mut tx = self
            .movement_tx(tenant, LedgerTransaction::Movement)
            .await?;
        lock_lots(&mut tx, tenant, std::iter::once(lot).chain(input.to_lot_id)).await?;
        if let Some(saved) = find_request(&mut tx, tenant, input.id).await? {
            return saved.replay(lot, &input, actor);
        }
        let receipt = match Self::append_movement(&mut tx, tenant, lot, &input, actor, None).await?
        {
            Some(row) => row.into_receipt(),
            None => find_request(&mut tx, tenant, input.id)
                .await?
                .ok_or_else(|| conflict("Another movement used this request ID"))?
                .replay(lot, &input, actor)?,
        };
        tx.commit().await.map_err(database_error)?;
        Ok(receipt)
    }

    pub(crate) async fn record_transfer_batch(
        &self,
        tenant: Uuid,
        key: Uuid,
        items: Vec<(Uuid, Movement)>,
        actor: &AuthenticatedUser,
    ) -> Result<Vec<MovementReceipt>> {
        let mut tx = self
            .movement_tx(tenant, LedgerTransaction::Movement)
            .await?;
        advisory_lock(&mut tx, format!("seedbank-movement-batch:{tenant}:{key}")).await?;
        let saved: Vec<MovementRow> = sqlx::query_as(concat!(
            "SELECT ",
            receipt_columns!(),
            " FROM seedbank_lot_movements
              WHERE tenant_id=$1 AND brapi_batch_id=$2 ORDER BY brapi_batch_index",
        ))
        .bind(tenant)
        .bind(key)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        if !saved.is_empty() {
            if saved.len() != items.len() {
                return Err(conflict(
                    "This request already recorded a different transfer batch",
                ));
            }
            return saved
                .into_iter()
                .zip(&items)
                .map(|(row, (lot, input))| row.replay(*lot, input, actor))
                .collect();
        }
        lock_lots(
            &mut tx,
            tenant,
            items
                .iter()
                .flat_map(|(lot, input)| std::iter::once(*lot).chain(input.to_lot_id)),
        )
        .await?;
        let mut receipts = Vec::with_capacity(items.len());
        for (index, (lot, input)) in items.into_iter().enumerate() {
            let row = Self::append_movement(
                &mut tx,
                tenant,
                lot,
                &input,
                actor,
                Some((key, index as i32)),
            )
            .await?
            .ok_or_else(|| conflict("Another movement used this transaction ID"))?;
            receipts.push(row.into_receipt());
        }
        tx.commit().await.map_err(database_error)?;
        Ok(receipts)
    }

    async fn append_movement(
        tx: &mut Transaction<'_, Postgres>,
        tenant: Uuid,
        lot: Uuid,
        input: &Movement,
        actor: &AuthenticatedUser,
        batch: Option<(Uuid, i32)>,
    ) -> Result<Option<MovementRow>> {
        let unit = opening_unit(tx, tenant, lot).await?;
        match (unit.as_deref(), input.kind) {
            (Some(_), "opening") => {
                return Err(conflict("This lot already has an opening stocktake"));
            }
            (None, "opening") => {}
            (None, _) => {
                return Err(conflict(
                    "Record the opening stocktake before other movements",
                ));
            }
            (Some(unit), _) if unit != input.unit => {
                return Err(conflict(
                    "The movement must use the lot's quantity dimension",
                ));
            }
            _ => {}
        }
        if let Some(destination) = input.to_lot_id {
            match opening_unit(tx, tenant, destination).await?.as_deref() {
                None => {
                    return Err(conflict(
                        "Record the destination lot's opening stocktake first",
                    ));
                }
                Some(unit) if unit != input.unit => {
                    return Err(conflict("Both lots must use the same quantity dimension"));
                }
                Some(_) => {}
            }
        }

        let mut vaults: Vec<_> = [input.from_vault_id, input.to_vault_id]
            .into_iter()
            .flatten()
            .collect();
        vaults.dedup();
        let found: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM seedbank_vaults WHERE tenant_id=$1 AND id=ANY($2)",
        )
        .bind(tenant)
        .bind(&vaults)
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
        if found as usize != vaults.len() {
            return Err(ContractError::NotFound);
        }
        let mut affected = vec![lot];
        affected.extend(input.to_lot_id);
        let (valid, sufficient): (bool, bool) = sqlx::query_as(concat!(
            lot_positions!(),
            "SELECT coalesce(bool_and(valid),true),
                    coalesce(sum(balance) FILTER (WHERE lot_id=$3 AND vault=$4),0) >= $5::bigint
             FROM positions",
        ))
        .bind(tenant)
        .bind(&affected)
        .bind(lot)
        .bind(input.from_vault_id)
        .bind(input.scaled)
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
        if !valid {
            return Err(conflict(
                "Reconcile inconsistent stock before recording movements",
            ));
        }
        if input.from_vault_id.is_some() && !sufficient {
            return Err(conflict(
                "The source vault does not have enough stock for this movement",
            ));
        }
        let (batch_id, batch_index) = batch.unzip();
        sqlx::query_as::<_, MovementRow>(concat!(
            "INSERT INTO seedbank_lot_movements
             (tenant_id,id,lot_id,kind,unit,quantity_scaled,from_vault_id,to_vault_id,reason,
              stocktake_reference,stocktake_date,actor_issuer,actor_subject,to_lot_id,
              brapi_batch_id,brapi_batch_index)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11::text::date,$12,$13,$14,$15,$16)
             ON CONFLICT (tenant_id, id) DO NOTHING RETURNING ",
            receipt_columns!(),
        ))
        .bind(tenant)
        .bind(input.id)
        .bind(lot)
        .bind(input.kind)
        .bind(input.unit)
        .bind(input.scaled)
        .bind(input.from_vault_id)
        .bind(input.to_vault_id)
        .bind(&input.reason)
        .bind(&input.stocktake_reference)
        .bind(&input.stocktake_date)
        .bind(&actor.issuer)
        .bind(&actor.subject)
        .bind(input.to_lot_id)
        .bind(batch_id)
        .bind(batch_index)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)
    }

    pub(crate) async fn movement_history(
        &self,
        tenant: Uuid,
        lot: SeedLot,
        offset: u32,
        audit: Option<SeedLotReadAudit<'_>>,
    ) -> Result<(MovementHistory, Option<Uuid>)> {
        let mut tx = self
            .movement_tx(
                tenant,
                LedgerTransaction::Read {
                    audited: audit.is_some(),
                },
            )
            .await?;
        let unit = opening_unit(&mut tx, tenant, lot.id).await?;
        let positions: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(concat!(
            lot_deltas!(),
            "SELECT d.vault, v.name, v.location, sum(d.delta)::text FROM deltas d
             JOIN seedbank_vaults v ON v.tenant_id=$1 AND v.id=d.vault
             GROUP BY d.vault, v.name, v.location ORDER BY v.name, d.vault",
        ))
        .bind(tenant)
        .bind(&[lot.id][..])
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let mut total_scaled = 0_i128;
        let mut balances = Vec::with_capacity(positions.len());
        for (vault_id, vault_name, vault_location, scaled) in positions {
            let quantity = parse_balance(&scaled)?;
            total_scaled = total_scaled.checked_add(quantity).ok_or_else(|| {
                ContractError::Internal("Stock balance exceeds the supported range".into())
            })?;
            let unit = unit
                .as_deref()
                .ok_or_else(|| ContractError::Internal("Missing opening stocktake".into()))?;
            balances.push(VaultBalance {
                vault_id,
                vault_name,
                vault_location,
                quantity: display_quantity(quantity, unit),
            });
        }
        let reconciliation = match unit.as_deref() {
            Some(unit) => Some(reconcile(&mut tx, tenant, lot.id, unit, total_scaled).await?),
            None => None,
        };
        let rows = sqlx::query_as::<_, MovementRow>(concat!(
            "SELECT ",
            receipt_columns!(),
            " FROM seedbank_lot_movements
             WHERE tenant_id=$1 AND (lot_id=$2 OR to_lot_id=$2)
             ORDER BY recorded_at DESC,id DESC LIMIT $3 OFFSET $4",
        ))
        .bind(tenant)
        .bind(lot.id)
        .bind(HISTORY_LIMIT as i64 + 1)
        .bind(i64::from(offset))
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let next_offset =
            (rows.len() > HISTORY_LIMIT).then(|| offset.saturating_add(HISTORY_LIMIT as u32));
        let movements: Vec<_> = rows
            .into_iter()
            .take(HISTORY_LIMIT)
            .map(MovementRow::into_receipt)
            .collect();
        let receipt = if let Some(audit) = audit {
            let ids: Vec<_> = movements.iter().map(|movement| movement.id).collect();
            Some(read_receipts::record(&mut tx, tenant, audit, &[lot.id], &ids).await?)
        } else {
            None
        };
        tx.commit().await.map_err(database_error)?;
        Ok((
            MovementHistory {
                lot_id: lot.id,
                accession_id: lot.accession_id,
                total: unit
                    .as_deref()
                    .map(|unit| display_quantity(total_scaled, unit)),
                unit,
                balances,
                reconciliation,
                next_offset,
                movements,
            },
            receipt,
        ))
    }
}

#[async_trait::async_trait]
impl SeedLotBalanceReader for PgSeedBankStore {
    async fn verified_balances(
        &self,
        tenant: Uuid,
        lots: &[Uuid],
        audit: Option<SeedLotReadAudit<'_>>,
    ) -> Result<VerifiedSeedLotBalances> {
        if lots.is_empty() {
            return Ok(VerifiedSeedLotBalances::default());
        }
        let mut tx = self
            .movement_tx(
                tenant,
                LedgerTransaction::Read {
                    audited: audit.is_some(),
                },
            )
            .await?;
        let totals: Vec<(Uuid, String, String, bool)> = sqlx::query_as(concat!(
            lot_positions!(),
            "SELECT lot_id, unit, sum(balance)::text, bool_and(valid)
             FROM positions GROUP BY lot_id, unit",
        ))
        .bind(tenant)
        .bind(lots)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let balances = totals
            .into_iter()
            .map(|(lot, unit, scaled, valid)| {
                if !valid {
                    return Err(ContractError::Internal(
                        "Inconsistent seed lot positions".into(),
                    ));
                }
                let quantity = display_quantity(parse_balance(&scaled)?, &unit);
                Ok((lot, VerifiedSeedLotBalance { quantity, unit }))
            })
            .collect::<Result<HashMap<_, _>>>()?;
        let receipt_id = if let Some(audit) = audit.filter(|_| !balances.is_empty()) {
            let served: Vec<_> = lots
                .iter()
                .copied()
                .filter(|lot| balances.contains_key(lot))
                .collect();
            Some(read_receipts::record(&mut tx, tenant, audit, &served, &[]).await?)
        } else {
            None
        };
        tx.commit().await.map_err(database_error)?;
        Ok(VerifiedSeedLotBalances {
            balances,
            receipt_id,
        })
    }
}

async fn lock_lots(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    lots: impl Iterator<Item = Uuid>,
) -> Result<()> {
    // Native writes and BrAPI batches share the lock namespace and order.
    for lot in lots.collect::<BTreeSet<_>>() {
        advisory_lock(tx, format!("seedbank-movements:{tenant}:{lot}")).await?;
    }
    Ok(())
}

async fn advisory_lock(tx: &mut Transaction<'_, Postgres>, key: String) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(key)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    Ok(())
}

fn parse_balance(scaled: &str) -> Result<i128> {
    scaled
        .parse::<i128>()
        .ok()
        .filter(|value| *value >= 0)
        .ok_or_else(|| ContractError::Internal("Invalid stock balance".into()))
}

async fn opening_unit(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    lot: Uuid,
) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT unit FROM seedbank_lot_movements WHERE tenant_id=$1 AND lot_id=$2 AND kind='opening'")
        .bind(tenant).bind(lot).fetch_optional(&mut **tx).await.map_err(database_error)
}

async fn find_request(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    id: Uuid,
) -> Result<Option<MovementRow>> {
    sqlx::query_as(concat!(
        "SELECT ",
        receipt_columns!(),
        " FROM seedbank_lot_movements WHERE tenant_id=$1 AND id=$2"
    ))
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)
}

fn conflict(message: &str) -> ContractError {
    ContractError::Conflict(message.to_owned())
}

pub(crate) fn database_error(error: sqlx::Error) -> ContractError {
    let code = error.as_database_error().and_then(|error| error.code());
    match code.as_deref() {
        Some("22007" | "22008") => ContractError::Invalid("Enter a valid stocktake date".into()),
        Some("23503") => ContractError::NotFound,
        _ => ContractError::Internal(error.to_string()),
    }
}
