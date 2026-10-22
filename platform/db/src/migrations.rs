//! Migration execution mechanics.
//!
//! ## Ownership
//!
//! [`run_migrations_in`] knows *how* to apply an ordered list of `.sql` files
//! and report failure. It does not know *which* migrations exist, what they
//! contain, or how they relate across cells.
//!
//! Every migration file, every migration identifier, and every ordering decision
//! stays in the owning cell's `migrations/` directory. A cell keeps its own
//! `run_migrations` entry point — that name is part of its public API and is
//! called from its gateway and its tests — and that function is now two lines:
//! name its own directory, delegate here.
//!
//! ## No dependency graph
//!
//! There is no cross-cell migration dependency management here, and this module
//! does not pretend otherwise. Ordering is exactly what it has always been: the
//! lexicographic order of one cell's own files, applied by `sqlx`. A cell's
//! migrations are independent of every other cell's, because each cell owns its
//! own database. A migration dependency *DAG* is a separate design concern and
//! is not implemented.

use std::path::Path;

use sqlx::postgres::PgPool;

/// Apply the `.sql` files in `dir`, in the order `sqlx` defines, to `pool`.
///
/// The error is returned unchanged so a caller keeps the migration version and
/// detail that `sqlx` produced. Callers treat it as fatal: a cell whose schema
/// did not fully apply cannot serve correctly, so it must not degrade.
///
/// This runs a transaction per migration, which is why a failure leaves the
/// database on the last successfully applied version rather than half way
/// through one. It does not make a *dropped* schema safe to re-migrate, because
/// dropping the schema also drops `sqlx`'s bookkeeping table; see
/// [`crate::test_support`] for how disposable databases avoid that state.
pub async fn run_migrations_in(
    dir: impl AsRef<Path>,
    pool: &PgPool,
) -> Result<(), sqlx::migrate::MigrateError> {
    let migrator = sqlx::migrate::Migrator::new(dir.as_ref()).await?;
    migrator.run(pool).await
}

#[cfg(test)]
mod tests {
    use sqlx::postgres::PgPoolOptions;

    use super::*;

    #[tokio::test]
    async fn a_missing_directory_fails_rather_than_silently_migrating_nothing() {
        // A typo in the migrations path must not look like "no migrations to
        // apply", which would let a cell boot against an empty schema.
        let result = run_migrations_in("/nonexistent/bijmantra/migrations", &connect_lazy()).await;
        assert!(result.is_err(), "a missing migrations directory must fail");
    }

    fn connect_lazy() -> PgPool {
        // Only the path is exercised; no connection is made because the
        // directory is rejected before the pool is touched.
        PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1:1/unused")
            .expect("lazy pool")
    }
}
