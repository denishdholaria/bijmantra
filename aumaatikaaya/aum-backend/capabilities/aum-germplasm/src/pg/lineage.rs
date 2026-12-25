use aum_contracts::{ContractError, RegisterAccession, Result};
use sqlx::{PgConnection, Postgres, Transaction, types::Json};
use uuid::Uuid;

use super::{PgGermplasmStore, insert_accession};
use crate::lineage::{
    Actor, Correction, CorrectionInput, Execution, ExecutionInput, Plan, PlanFilters, PlanInput,
};

macro_rules! plan_view { () => {
    "SELECT p.id,p.crossing_project_id,project.name AS project_name,project.program_id,
            p.parent1_id,p.parent2_id,p.method,p.created_by,
            (extract(epoch FROM p.created_at)*1000)::bigint AS created_at_ms,
            CASE WHEN e.plan_id IS NOT NULL THEN jsonb_build_object(
                'cross_id',e.cross_id,'pedigree_id',e.pedigree_id,'offspring_id',e.offspring_id,
                'name',crossed.name,'offspring_number',child.number,'offspring_name',child.name,
                'current_parent1_id',coalesce(r.parent1_id,p.parent1_id),
                'current_parent2_id',coalesce(r.parent2_id,p.parent2_id),
                'revision',coalesce(r.revision,0),'actor',e.actor,
                'executed_at_ms',(extract(epoch FROM e.executed_at)*1000)::bigint
            ) END AS execution
       FROM planned_crosses p
       JOIN crossing_projects project ON (project.tenant_id,project.id)=(p.tenant_id,p.crossing_project_id)
       LEFT JOIN cross_executions e ON (e.tenant_id,e.plan_id)=(p.tenant_id,p.id)
       LEFT JOIN crosses crossed ON (crossed.tenant_id,crossed.id)=(e.tenant_id,e.cross_id)
       LEFT JOIN accessions child ON (child.tenant_id,child.id)=(e.tenant_id,e.offspring_id)
       LEFT JOIN LATERAL (
           SELECT revision,parent1_id,parent2_id FROM pedigree_parentage_revisions
           WHERE tenant_id=e.tenant_id AND plan_id=e.plan_id ORDER BY revision DESC LIMIT 1
       ) r ON true
       WHERE p.tenant_id=$1 AND p.method IS NOT NULL AND ($2::uuid IS NULL OR p.id=$2)"
}; }

macro_rules! correction_view {
    () => {
        "SELECT revision,previous_parent1_id,previous_parent2_id,parent1_id,parent2_id,reason,actor,
            (extract(epoch FROM changed_at)*1000)::bigint AS changed_at_ms
     FROM pedigree_parentage_revisions WHERE tenant_id=$1 AND plan_id=$2"
    };
}

pub(super) fn internal(error: sqlx::Error) -> ContractError {
    ContractError::Internal(error.to_string())
}

fn invalid(message: &str) -> ContractError {
    ContractError::Invalid(message.into())
}

fn conflict(message: &str) -> ContractError {
    ContractError::Conflict(message.into())
}

fn same_actor(left: &Actor, right: &Actor) -> bool {
    left.subject == right.subject && left.issuer == right.issuer
}

pub(super) async fn lock_graph(connection: &mut PgConnection, tenant: Uuid) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::uuid::text, 57950))")
        .bind(tenant)
        .execute(connection)
        .await
        .map_err(internal)?;
    Ok(())
}

async fn require_parents(
    connection: &mut PgConnection,
    tenant: Uuid,
    first: Uuid,
    second: Uuid,
) -> Result<()> {
    if first == second {
        return Err(invalid("Choose two distinct parent accessions"));
    }
    let active: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accessions WHERE tenant_id=$1 AND id=ANY($2)
         AND lifecycle_status='active' ORDER BY id FOR SHARE",
    )
    .bind(tenant)
    .bind([first, second].as_slice())
    .fetch_all(connection)
    .await
    .map_err(internal)?;
    if active.len() != 2 {
        return Err(invalid(
            "Choose two active parent accessions in the organization",
        ));
    }
    Ok(())
}

pub(super) async fn ensure_acyclic(
    connection: &mut PgConnection,
    tenant: Uuid,
    child: Uuid,
    parents: &[Uuid],
) -> Result<()> {
    let cyclic: bool = sqlx::query_scalar(
        "WITH RECURSIVE ancestors(id) AS (
           SELECT unnest($3::uuid[])
           UNION
           SELECT edge.parent FROM ancestors a
           JOIN pedigree p ON p.tenant_id=$1 AND p.germplasm_id=a.id
           LEFT JOIN cross_executions e ON (e.tenant_id,e.pedigree_id)=(p.tenant_id,p.id)
           LEFT JOIN LATERAL (
               SELECT parent1_id,parent2_id FROM pedigree_parentage_revisions
               WHERE tenant_id=e.tenant_id AND plan_id=e.plan_id
               ORDER BY revision DESC LIMIT 1
           ) r ON true
           CROSS JOIN LATERAL (VALUES (coalesce(r.parent1_id,p.parent1_id)),
                                      (coalesce(r.parent2_id,p.parent2_id))) edge(parent)
           WHERE edge.parent IS NOT NULL
         ) SELECT EXISTS (SELECT FROM ancestors WHERE id=$2)",
    )
    .bind(tenant)
    .bind(child)
    .bind(parents)
    .fetch_one(connection)
    .await
    .map_err(internal)?;
    if cyclic {
        return Err(invalid(
            "The selected parents would create an ancestry cycle",
        ));
    }
    Ok(())
}

async fn read_plan(connection: &mut PgConnection, tenant: Uuid, id: Uuid) -> Result<Plan> {
    let query = concat!("SELECT to_jsonb(plan) FROM (", plan_view!(), ") plan");
    let Json(plan) = sqlx::query_scalar(query)
        .bind(tenant)
        .bind(id)
        .fetch_optional(connection)
        .await
        .map_err(internal)?
        .ok_or(ContractError::NotFound)?;
    Ok(plan)
}

impl PgGermplasmStore {
    async fn lineage_tx(&self, tenant: Uuid, writing: bool) -> Result<Transaction<'_, Postgres>> {
        let mut tx = self.pool.begin().await.map_err(internal)?;
        sqlx::query("SELECT set_config('app.current_tenant',$1,true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        if writing {
            lock_graph(&mut tx, tenant).await?;
        }
        Ok(tx)
    }

    pub(crate) async fn lineage_plans(
        &self,
        tenant: Uuid,
        id: Option<Uuid>,
        limit: usize,
        offset: i64,
    ) -> Result<(usize, Vec<Plan>)> {
        self.lineage_filtered(
            tenant,
            PlanFilters {
                id,
                ..Default::default()
            },
            limit,
            offset,
        )
        .await
    }

    pub(crate) async fn lineage_filtered(
        &self,
        tenant: Uuid,
        filters: PlanFilters,
        limit: usize,
        offset: i64,
    ) -> Result<(usize, Vec<Plan>)> {
        let mut tx = self.lineage_tx(tenant, false).await?;
        let query = concat!(
            "WITH matching AS NOT MATERIALIZED (",
            plan_view!(),
            "), page AS (
                 SELECT * FROM matching
                 WHERE ($3::uuid IS NULL OR crossing_project_id=$3)
                   AND ($4::uuid IS NULL OR (execution->>'cross_id')::uuid=$4)
                   AND (NOT $5 OR execution IS NOT NULL)
                 ORDER BY id DESC LIMIT $6 OFFSET $7
             ) SELECT (SELECT count(*) FROM matching
                        WHERE ($3::uuid IS NULL OR crossing_project_id=$3)
                          AND ($4::uuid IS NULL OR (execution->>'cross_id')::uuid=$4)
                          AND (NOT $5 OR execution IS NOT NULL)),
                      coalesce(jsonb_agg(to_jsonb(page) ORDER BY id DESC),'[]'::jsonb) FROM page"
        );
        let (total, Json(rows)): (i64, Json<Vec<Plan>>) = sqlx::query_as(query)
            .bind(tenant)
            .bind(filters.id)
            .bind(filters.project_id)
            .bind(filters.cross_id)
            .bind(filters.executed_only)
            .bind(limit as i64)
            .bind(offset)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok((total as usize, rows))
    }

    pub(crate) async fn lineage_project_page(
        &self,
        tenant: Uuid,
        id: Option<Uuid>,
        program: Option<Uuid>,
        crop: Option<String>,
        size: usize,
        offset: i64,
    ) -> Result<(usize, Vec<serde_json::Value>)> {
        let mut tx = self.lineage_tx(tenant, false).await?;
        let (total, Json(rows)): (i64, Json<Vec<_>>) = sqlx::query_as(
            "WITH matching AS NOT MATERIALIZED (
                SELECT project.id, project.name, project.program_id FROM crossing_projects project
                LEFT JOIN programs program ON (program.tenant_id,program.id)=(project.tenant_id,project.program_id)
                WHERE project.tenant_id=$1
                  AND ($2::uuid IS NULL OR project.id=$2) AND ($3::uuid IS NULL OR project.program_id=$3)
                  AND ($4::text IS NULL OR lower(program.crop)=lower($4))
             ), page AS (
                SELECT * FROM matching ORDER BY id LIMIT $5 OFFSET $6
             ) SELECT (SELECT count(*) FROM matching),
                      coalesce(jsonb_agg(jsonb_build_object('crossingProjectDbId',id,
                        'crossingProjectName',name,'programDbId',program_id) ORDER BY id),'[]'::jsonb)
               FROM page",
        ).bind(tenant).bind(id).bind(program).bind(crop).bind(size as i64).bind(offset)
         .fetch_one(&mut *tx).await.map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok((total as usize, rows))
    }

    pub(crate) async fn lineage_pedigree(
        &self,
        tenant: Uuid,
        focal: Uuid,
        parents: bool,
        progeny: bool,
    ) -> Result<Option<serde_json::Value>> {
        let mut tx = self.lineage_tx(tenant, false).await?;
        let row: Option<Json<serde_json::Value>> = sqlx::query_scalar(
            "WITH current_edges AS (
                SELECT e.offspring_id,plan.crossing_project_id,
                    coalesce(r.parent1_id,plan.parent1_id) AS parent1,
                    coalesce(r.parent2_id,plan.parent2_id) AS parent2
                FROM cross_executions e
                JOIN planned_crosses plan ON (plan.tenant_id,plan.id)=(e.tenant_id,e.plan_id)
                LEFT JOIN LATERAL (
                    SELECT parent1_id,parent2_id FROM pedigree_parentage_revisions
                    WHERE tenant_id=e.tenant_id AND plan_id=e.plan_id ORDER BY revision DESC LIMIT 1
                ) r ON true WHERE e.tenant_id=$1
             ) SELECT jsonb_build_object(
                'germplasmDbId',a.id,'germplasmName',coalesce(a.name,a.number),
                'parents',CASE WHEN $3 AND o.offspring_id IS NOT NULL THEN jsonb_build_array(
                    jsonb_build_object('germplasmDbId',o.parent1,'parentType','FEMALE'),
                    jsonb_build_object('germplasmDbId',o.parent2,'parentType','MALE')
                ) ELSE '[]'::jsonb END,
                'progeny',CASE WHEN $4 THEN coalesce((
                    SELECT jsonb_agg(jsonb_build_object('germplasmDbId',d.offspring_id,
                        'parentType',CASE WHEN d.parent1=a.id THEN 'FEMALE' ELSE 'MALE' END)
                        ORDER BY d.offspring_id)
                    FROM current_edges d WHERE d.parent1=a.id OR d.parent2=a.id
                ),'[]'::jsonb) ELSE '[]'::jsonb END
             ) FROM accessions a LEFT JOIN current_edges o ON o.offspring_id=a.id
             WHERE a.tenant_id=$1 AND a.id=$2 AND (o.offspring_id IS NOT NULL OR EXISTS (
                 SELECT FROM current_edges d WHERE d.parent1=a.id OR d.parent2=a.id
             ))",
        )
        .bind(tenant)
        .bind(focal)
        .bind(parents)
        .bind(progeny)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(row.map(|value| value.0))
    }

    pub(crate) async fn create_lineage_plan(
        &self,
        tenant: Uuid,
        input: PlanInput,
        actor: Actor,
    ) -> Result<Plan> {
        if input.request_id.is_nil() || input.method != "BIPARENTAL" {
            return Err(invalid(
                "Use the biparental method and supply a non-nil request ID",
            ));
        }
        let mut tx = self.lineage_tx(tenant, true).await?;
        let prior: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM planned_crosses WHERE tenant_id=$1 AND creation_request_id=$2",
        )
        .bind(tenant)
        .bind(input.request_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some(id) = prior {
            let existing = read_plan(&mut tx, tenant, id).await?;
            if !same_actor(&existing.created_by, &actor)
                || existing.crossing_project_id != input.crossing_project_id
                || existing.parent1_id != input.parent1_id
                || existing.parent2_id != input.parent2_id
            {
                return Err(conflict(
                    "This request already created a different cross plan",
                ));
            }
            tx.commit().await.map_err(internal)?;
            return Ok(existing);
        }
        let program: Option<Option<Uuid>> = sqlx::query_scalar(
            "SELECT program_id FROM crossing_projects WHERE tenant_id=$1 AND id=$2",
        )
        .bind(tenant)
        .bind(input.crossing_project_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if program.ok_or(ContractError::NotFound)?.is_none() {
            return Err(invalid(
                "Choose a crossing project linked to an organization program",
            ));
        }
        require_parents(&mut tx, tenant, input.parent1_id, input.parent2_id).await?;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO planned_crosses (tenant_id,id,crossing_project_id,parent1_id,parent2_id,
                                          method,creation_request_id,created_by,created_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,clock_timestamp())",
        )
        .bind(tenant)
        .bind(id)
        .bind(input.crossing_project_id)
        .bind(input.parent1_id)
        .bind(input.parent2_id)
        .bind(input.method)
        .bind(input.request_id)
        .bind(Json(actor))
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        let plan = read_plan(&mut tx, tenant, id).await?;
        tx.commit().await.map_err(internal)?;
        Ok(plan)
    }

    pub(crate) async fn execute_lineage_plan(
        &self,
        tenant: Uuid,
        id: Uuid,
        input: ExecutionInput,
        actor: Actor,
    ) -> Result<Execution> {
        let name = input.name.trim();
        if input.request_id.is_nil()
            || name.is_empty()
            || name.chars().count() > 200
            || input.offspring_number.trim().chars().count() > 200
            || input
                .offspring_name
                .as_ref()
                .is_some_and(|name| name.chars().count() > 200)
        {
            return Err(invalid(
                "Supply a request ID, a cross name, and offspring fields up to 200 characters",
            ));
        }
        let accession = crate::new_accession(
            tenant,
            RegisterAccession {
                number: input.offspring_number.trim().into(),
                name: input
                    .offspring_name
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty()),
            },
        )?;
        let mut tx = self.lineage_tx(tenant, true).await?;
        let plan = read_plan(&mut tx, tenant, id).await?;
        let prior: Option<Uuid> = sqlx::query_scalar(
            "SELECT plan_id FROM cross_executions WHERE tenant_id=$1 AND request_id=$2",
        )
        .bind(tenant)
        .bind(input.request_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some(mut execution) = plan.execution {
            if prior != Some(id)
                || !same_actor(&execution.actor, &actor)
                || execution.name != name
                || execution.offspring_number != accession.number
                || execution.offspring_name != accession.name
            {
                return Err(conflict("This plan has already been executed"));
            }
            execution.current_parent1_id = plan.parent1_id;
            execution.current_parent2_id = plan.parent2_id;
            execution.revision = 0;
            tx.commit().await.map_err(internal)?;
            return Ok(execution);
        }
        if prior.is_some() {
            return Err(conflict(
                "This request already executed a different cross plan",
            ));
        }
        require_parents(&mut tx, tenant, plan.parent1_id, plan.parent2_id).await?;
        let cross = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO crosses (tenant_id,id,name,parent1_id,parent2_id) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(tenant)
        .bind(cross)
        .bind(name)
        .bind(plan.parent1_id)
        .bind(plan.parent2_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        if !insert_accession(&mut tx, &accession).await? {
            return Err(conflict("The offspring accession number already exists"));
        }
        let pedigree = Uuid::now_v7();
        sqlx::query("INSERT INTO pedigree (tenant_id,id,germplasm_id,parent1_id,parent2_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(tenant).bind(pedigree).bind(accession.id).bind(plan.parent1_id).bind(plan.parent2_id)
            .execute(&mut *tx).await.map_err(internal)?;
        sqlx::query(
            "INSERT INTO cross_executions (tenant_id,plan_id,cross_id,offspring_id,pedigree_id,request_id,actor)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        ).bind(tenant).bind(id).bind(cross).bind(accession.id).bind(pedigree).bind(input.request_id)
         .bind(Json(actor)).execute(&mut *tx).await.map_err(internal)?;
        let execution = read_plan(&mut tx, tenant, id)
            .await?
            .execution
            .ok_or_else(|| {
                ContractError::Internal("Committed lineage would have no execution".into())
            })?;
        tx.commit().await.map_err(internal)?;
        Ok(execution)
    }

    pub(crate) async fn lineage_history(&self, tenant: Uuid, id: Uuid) -> Result<Vec<Correction>> {
        let mut tx = self.lineage_tx(tenant, false).await?;
        read_plan(&mut tx, tenant, id).await?;
        let query = concat!(
            "SELECT to_jsonb(r) FROM (",
            correction_view!(),
            " ORDER BY revision) r"
        );
        let rows: Vec<Json<Correction>> = sqlx::query_scalar(query)
            .bind(tenant)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(rows.into_iter().map(|row| row.0).collect())
    }

    pub(crate) async fn correct_lineage(
        &self,
        tenant: Uuid,
        id: Uuid,
        input: CorrectionInput,
        actor: Actor,
    ) -> Result<Correction> {
        let reason = input.reason.trim();
        if input.request_id.is_nil()
            || input.expected_revision < 0
            || reason.is_empty()
            || reason.chars().count() > 500
        {
            return Err(invalid(
                "Supply a request ID, the reviewed revision, and a reason up to 500 characters",
            ));
        }
        let mut tx = self.lineage_tx(tenant, true).await?;
        let execution = read_plan(&mut tx, tenant, id)
            .await?
            .execution
            .ok_or_else(|| conflict("Execute the plan before correcting parentage"))?;
        let query = concat!(
            "SELECT to_jsonb(r) FROM (",
            correction_view!(),
            " AND request_id=$3) r"
        );
        let existing: Option<Json<Correction>> = sqlx::query_scalar(query)
            .bind(tenant)
            .bind(id)
            .bind(input.request_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?;
        if let Some(Json(receipt)) = existing {
            if !same_actor(&receipt.actor, &actor)
                || receipt.revision - 1 != input.expected_revision
                || receipt.parent1_id != input.parent1_id
                || receipt.parent2_id != input.parent2_id
                || receipt.reason != reason
            {
                return Err(conflict(
                    "This request already recorded a different correction",
                ));
            }
            tx.commit().await.map_err(internal)?;
            return Ok(receipt);
        }
        if execution.revision != input.expected_revision {
            return Err(conflict(
                "Parentage changed. Review the current revision before correcting it",
            ));
        }
        if (execution.current_parent1_id, execution.current_parent2_id)
            == (input.parent1_id, input.parent2_id)
        {
            return Err(invalid("Change at least one parent"));
        }
        let revision = execution
            .revision
            .checked_add(1)
            .ok_or_else(|| conflict("Revision limit reached"))?;
        require_parents(&mut tx, tenant, input.parent1_id, input.parent2_id).await?;
        ensure_acyclic(
            &mut tx,
            tenant,
            execution.offspring_id,
            &[input.parent1_id, input.parent2_id],
        )
        .await?;
        sqlx::query(
            "INSERT INTO pedigree_parentage_revisions (tenant_id,plan_id,revision,request_id,
                    previous_parent1_id,previous_parent2_id,parent1_id,parent2_id,actor,reason)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(tenant)
        .bind(id)
        .bind(revision)
        .bind(input.request_id)
        .bind(execution.current_parent1_id)
        .bind(execution.current_parent2_id)
        .bind(input.parent1_id)
        .bind(input.parent2_id)
        .bind(Json(actor))
        .bind(reason)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        let Json(receipt) = sqlx::query_scalar(query)
            .bind(tenant)
            .bind(id)
            .bind(input.request_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(receipt)
    }
}
