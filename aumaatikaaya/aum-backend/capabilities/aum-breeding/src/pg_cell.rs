use crate::cell::{
    BreedingCellStore, BreedingCross, BreedingProject, CreateBreedingCrossInput,
    CreateBreedingProjectInput,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed cell store.
pub struct PgCellStore {
    pool: PgPool,
}

impl PgCellStore {
    /// Create a new PostgreSQL cell store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<(), sqlx::Error> {
        sqlx::raw_sql(
            r#"
CREATE TABLE IF NOT EXISTS breeding_projects (
    public_id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT,
    crossing_year INTEGER,
    replayed BOOLEAN NOT NULL DEFAULT FALSE,
    idempotency_key TEXT,
    payload_fingerprint TEXT
);
ALTER TABLE breeding_projects ADD COLUMN IF NOT EXISTS idempotency_key TEXT;
ALTER TABLE breeding_projects ADD COLUMN IF NOT EXISTS payload_fingerprint TEXT;
CREATE TABLE IF NOT EXISTS breeding_crosses_cell (
    public_id TEXT PRIMARY KEY,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    project_ref TEXT NOT NULL,
    planned_cross_ref TEXT,
    female_parent TEXT NOT NULL,
    male_parent TEXT NOT NULL,
    cross_type TEXT,
    generation TEXT,
    replayed BOOLEAN NOT NULL DEFAULT FALSE,
    idempotency_key TEXT,
    payload_fingerprint TEXT
);
ALTER TABLE breeding_crosses_cell ADD COLUMN IF NOT EXISTS idempotency_key TEXT;
ALTER TABLE breeding_crosses_cell ADD COLUMN IF NOT EXISTS payload_fingerprint TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS breeding_crosses_cell_code_unique ON breeding_crosses_cell(code);
CREATE TABLE IF NOT EXISTS breeding_audit (
    id BIGSERIAL PRIMARY KEY,
    action TEXT NOT NULL,
    public_id TEXT NOT NULL,
    local_append BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS breeding_audit_public_id_idx ON breeding_audit(public_id);"#,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[async_trait]
impl BreedingCellStore for PgCellStore {
    async fn create_project(
        &self,
        input: CreateBreedingProjectInput,
    ) -> Result<BreedingProject, axum::http::StatusCode> {
        let code = input.code.trim().to_string();
        let name = input.name.trim().to_string();
        let fingerprint = format!(
            "{}|{}|{:?}|{:?}",
            code, name, input.description, input.crossing_year
        );
        if let Some(key) = &input.idempotency_key {
            let row: Option<(String,String,String,Option<String>,Option<i32>,bool,Option<String>)> = sqlx::query_as(
                "SELECT public_id, code, name, description, crossing_year, replayed, payload_fingerprint FROM breeding_projects WHERE idempotency_key=$1"
            ).bind(key).fetch_optional(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
            if let Some((public_id, code, name, description, crossing_year, _replayed, fp)) = row {
                if fp.as_deref() == Some(fingerprint.as_str()) {
                    return Ok(BreedingProject {
                        public_id,
                        code,
                        name,
                        description,
                        crossing_year,
                        replayed: true,
                    });
                } else {
                    return Err(axum::http::StatusCode::CONFLICT);
                }
            }
        }
        // duplicate code
        let existing_code: Option<(String,)> =
            sqlx::query_as("SELECT public_id FROM breeding_projects WHERE code=$1")
                .bind(&code)
                .fetch_optional(&self.pool)
                .await
                .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        if existing_code.is_some() {
            return Err(axum::http::StatusCode::UNPROCESSABLE_ENTITY);
        }
        let public_id = input
            .public_id
            .clone()
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        sqlx::query("INSERT INTO breeding_projects (public_id, code, name, description, crossing_year, replayed, idempotency_key, payload_fingerprint) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(&public_id).bind(&code).bind(&name).bind(&input.description).bind(input.crossing_year).bind(false)
            .bind(&input.idempotency_key).bind(&fingerprint)
            .execute(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        sqlx::query(
            "INSERT INTO breeding_audit (action, public_id, local_append) VALUES ($1, $2, $3)",
        )
        .bind("breeding.project.registered")
        .bind(&public_id)
        .bind(true)
        .execute(&self.pool)
        .await
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(BreedingProject {
            public_id,
            code,
            name,
            description: input.description,
            crossing_year: input.crossing_year,
            replayed: false,
        })
    }
    async fn list_projects(&self) -> Result<Vec<BreedingProject>, axum::http::StatusCode> {
        let rows: Vec<(String,String,String,Option<String>,Option<i32>,bool)> = sqlx::query_as(
            "SELECT public_id, code, name, description, crossing_year, replayed FROM breeding_projects"
        ).fetch_all(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(rows
            .into_iter()
            .map(
                |(public_id, code, name, description, crossing_year, replayed)| BreedingProject {
                    public_id,
                    code,
                    name,
                    description,
                    crossing_year,
                    replayed,
                },
            )
            .collect())
    }
    async fn get_project(
        &self,
        public_id: &str,
    ) -> Result<BreedingProject, axum::http::StatusCode> {
        let row: Option<(String,String,String,Option<String>,Option<i32>,bool)> = sqlx::query_as(
            "SELECT public_id, code, name, description, crossing_year, replayed FROM breeding_projects WHERE public_id=$1"
        ).bind(public_id).fetch_optional(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        row.map(
            |(public_id, code, name, description, crossing_year, replayed)| BreedingProject {
                public_id,
                code,
                name,
                description,
                crossing_year,
                replayed,
            },
        )
        .ok_or(axum::http::StatusCode::NOT_FOUND)
    }
    async fn get_project_by_code(
        &self,
        code: &str,
    ) -> Result<BreedingProject, axum::http::StatusCode> {
        let row: Option<(String,String,String,Option<String>,Option<i32>,bool)> = sqlx::query_as(
            "SELECT public_id, code, name, description, crossing_year, replayed FROM breeding_projects WHERE code=$1"
        ).bind(code).fetch_optional(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        row.map(
            |(public_id, code, name, description, crossing_year, replayed)| BreedingProject {
                public_id,
                code,
                name,
                description,
                crossing_year,
                replayed,
            },
        )
        .ok_or(axum::http::StatusCode::NOT_FOUND)
    }
    async fn create_cross(
        &self,
        input: CreateBreedingCrossInput,
    ) -> Result<BreedingCross, axum::http::StatusCode> {
        let code = input.code.trim().to_string();
        let name = input.name.trim().to_string();
        let project_ref = input.project_ref.trim().to_string();
        let female_parent = input.female_parent.trim().to_string();
        let male_parent = input.male_parent.trim().to_string();
        let fingerprint = format!(
            "{}|{}|{}|{}|{}|{:?}|{:?}",
            code, name, project_ref, female_parent, male_parent, input.cross_type, input.generation
        );
        if let Some(key) = &input.idempotency_key {
            let row: Option<(String,String,String,String,Option<String>,String,String,Option<String>,Option<String>,bool,Option<String>)> = sqlx::query_as(
                "SELECT public_id, code, name, project_ref, planned_cross_ref, female_parent, male_parent, cross_type, generation, replayed, payload_fingerprint FROM breeding_crosses_cell WHERE idempotency_key=$1"
            ).bind(key).fetch_optional(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
            if let Some((
                public_id,
                code,
                name,
                project_ref,
                planned_cross_ref,
                female_parent,
                male_parent,
                cross_type,
                generation,
                _replayed,
                fp,
            )) = row
            {
                if fp.as_deref() == Some(fingerprint.as_str()) {
                    return Ok(BreedingCross {
                        public_id,
                        code,
                        name,
                        project_ref,
                        planned_cross_ref,
                        female_parent,
                        male_parent,
                        cross_type,
                        generation,
                        replayed: true,
                    });
                } else {
                    return Err(axum::http::StatusCode::CONFLICT);
                }
            }
        }
        // duplicate code
        let existing: Option<(String,)> =
            sqlx::query_as("SELECT public_id FROM breeding_crosses_cell WHERE code=$1")
                .bind(&code)
                .fetch_optional(&self.pool)
                .await
                .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        if existing.is_some() {
            return Err(axum::http::StatusCode::UNPROCESSABLE_ENTITY);
        }
        let public_id = input
            .public_id
            .clone()
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        sqlx::query("INSERT INTO breeding_crosses_cell (public_id, code, name, project_ref, planned_cross_ref, female_parent, male_parent, cross_type, generation, replayed, idempotency_key, payload_fingerprint) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)")
            .bind(&public_id).bind(&code).bind(&name).bind(&project_ref).bind(&input.planned_cross_ref)
            .bind(&female_parent).bind(&male_parent).bind(&input.cross_type).bind(&input.generation).bind(false)
            .bind(&input.idempotency_key).bind(&fingerprint)
            .execute(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        sqlx::query(
            "INSERT INTO breeding_audit (action, public_id, local_append) VALUES ($1, $2, $3)",
        )
        .bind("breeding.cross.registered")
        .bind(&public_id)
        .bind(true)
        .execute(&self.pool)
        .await
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(BreedingCross {
            public_id,
            code,
            name,
            project_ref,
            planned_cross_ref: input.planned_cross_ref,
            female_parent,
            male_parent,
            cross_type: input.cross_type,
            generation: input.generation,
            replayed: false,
        })
    }
    async fn list_crosses(&self) -> Result<Vec<BreedingCross>, axum::http::StatusCode> {
        let rows: Vec<(String,String,String,String,Option<String>,String,String,Option<String>,Option<String>,bool)> = sqlx::query_as(
            "SELECT public_id, code, name, project_ref, planned_cross_ref, female_parent, male_parent, cross_type, generation, replayed FROM breeding_crosses_cell"
        ).fetch_all(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    public_id,
                    code,
                    name,
                    project_ref,
                    planned_cross_ref,
                    female_parent,
                    male_parent,
                    cross_type,
                    generation,
                    replayed,
                )| BreedingCross {
                    public_id,
                    code,
                    name,
                    project_ref,
                    planned_cross_ref,
                    female_parent,
                    male_parent,
                    cross_type,
                    generation,
                    replayed,
                },
            )
            .collect())
    }
    async fn get_cross(&self, public_id: &str) -> Result<BreedingCross, axum::http::StatusCode> {
        let row: Option<(String,String,String,String,Option<String>,String,String,Option<String>,Option<String>,bool)> = sqlx::query_as(
            "SELECT public_id, code, name, project_ref, planned_cross_ref, female_parent, male_parent, cross_type, generation, replayed FROM breeding_crosses_cell WHERE public_id=$1"
        ).bind(public_id).fetch_optional(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        row.map(
            |(
                public_id,
                code,
                name,
                project_ref,
                planned_cross_ref,
                female_parent,
                male_parent,
                cross_type,
                generation,
                replayed,
            )| BreedingCross {
                public_id,
                code,
                name,
                project_ref,
                planned_cross_ref,
                female_parent,
                male_parent,
                cross_type,
                generation,
                replayed,
            },
        )
        .ok_or(axum::http::StatusCode::NOT_FOUND)
    }
    async fn get_cross_by_code(&self, code: &str) -> Result<BreedingCross, axum::http::StatusCode> {
        let row: Option<(String,String,String,String,Option<String>,String,String,Option<String>,Option<String>,bool)> = sqlx::query_as(
            "SELECT public_id, code, name, project_ref, planned_cross_ref, female_parent, male_parent, cross_type, generation, replayed FROM breeding_crosses_cell WHERE code=$1"
        ).bind(code).fetch_optional(&self.pool).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
        row.map(
            |(
                public_id,
                code,
                name,
                project_ref,
                planned_cross_ref,
                female_parent,
                male_parent,
                cross_type,
                generation,
                replayed,
            )| BreedingCross {
                public_id,
                code,
                name,
                project_ref,
                planned_cross_ref,
                female_parent,
                male_parent,
                cross_type,
                generation,
                replayed,
            },
        )
        .ok_or(axum::http::StatusCode::NOT_FOUND)
    }
}
