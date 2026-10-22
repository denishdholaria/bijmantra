//! Disposable test-database lifecycle.
//!
//! Enabled by the `test-support` feature, which cells turn on from
//! `[dev-dependencies]` only. A production binary never links this module.
//!
//! ## What it replaces
//!
//! Nine cell suites and two boundary suites each carried their own copy of the
//! same preamble: a `OnceLock` schema lock, a DSN reader that asserted the
//! database was disposable, a connect that re-asserted it *after* connecting,
//! and a `drop schema public cascade; create schema public;` reset. The copies
//! had drifted — some asserted the prefix, some did not; some used a
//! process-wide lock, some a per-binary one.
//!
//! ## The lifecycle
//!
//! ```text
//! TestDatabase::from_env   read the DSN, refuse anything not disposable
//!        |
//! connect                  open a pool, re-verify the database, refuse a superuser
//!        |
//! exclusive                serialise destructive work inside this process
//!        |
//! reset                    drop and recreate the public schema
//!        |
//! reset_and_migrate        reset and apply a cell's migrations as one step
//! ```
//!
//! ## Why `reset_and_migrate` is one call
//!
//! A half-migrated database is the failure mode that bit this repository. A
//! suite that resets the schema and then migrates in a *separate* step leaves the
//! database in a state where the tables exist but `sqlx`'s bookkeeping table does
//! not, because the bookkeeping table lived in the schema that was just dropped.
//! The next boot then tries to create a table that is already there and panics
//! with `relation ... already exists`.
//!
//! Closing the window is the fix, and closing it is a one-call discipline rather
//! than a repair system: the reset and the migration are applied together, so a
//! caller that follows the lifecycle cannot observe or leave the intermediate
//! state. The database harness also recreates the disposable databases
//! themselves, so a run interrupted after a reset still starts clean.
//!
//! No migration-repair logic is implemented, and none is needed: the two
//! mechanisms that make the state unreachable are cheaper than detecting it.

use std::path::Path;
use std::sync::OnceLock;

use sqlx::postgres::{PgPool, PgPoolOptions};

use crate::pool::PgPoolConfig;

/// Every disposable database carries this prefix. The suites assert on it, so a
/// misconfigured DSN cannot point destructive tests at a working database.
pub const DISPOSABLE_PREFIX: &str = "bijmantra_test_";

/// Database names that hold real data and must never be reset.
///
/// This is a denylist of consequence, not of configuration: even if the prefix
/// check were bypassed, these names still refuse.
pub const PROTECTED_DATABASES: &[&str] = &[
    "bijmantra_db",
    "seedlot",
    "germplasm",
    "ontology",
    "trial",
    "phenotype",
    "breeding",
    "compute",
    "research",
    "polyglot",
];

static SCHEMA_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

/// Serialise destructive work within this process.
///
/// A process-wide lock, not a per-binary one, so two suites linked into the same
/// test binary cannot reset a schema underneath each other. It cannot serialise
/// across *binaries* — that is why each cell provisions its own database.
pub async fn exclusive() -> tokio::sync::MutexGuard<'static, ()> {
    SCHEMA_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

/// The database name in a PostgreSQL URL.
///
/// Deliberately strict: a query string or fragment is refused by the caller,
/// because `?dbname=` would let a URL name one database and connect to another.
pub fn database_name(url: &str) -> &str {
    let authority_and_path = url.split_once("://").map_or(url, |(_, value)| value);
    authority_and_path
        .split_once('/')
        .map_or("", |(_, value)| value)
        .split('?')
        .next()
        .unwrap_or("")
}

/// A disposable database a test may destroy.
#[derive(Debug, Clone)]
pub struct TestDatabase {
    url: String,
    marker: &'static str,
}

impl TestDatabase {
    /// Read the DSN from `env_var` and refuse anything that is not disposable.
    ///
    /// `marker` is the cell's short name; the database must carry the disposable
    /// prefix and contain it, so a suite cannot be pointed at a sibling cell's
    /// database. Missing infrastructure panics rather than skipping, which is the
    /// contract every one of these suites already had.
    pub fn from_env(env_var: &str, marker: &'static str) -> Self {
        let url = std::env::var(env_var)
            .unwrap_or_else(|_| panic!("{env_var} is required for destructive PostgreSQL tests"));
        Self::require_disposable(&url, marker);
        Self { url, marker }
    }

    /// Use an explicit URL, applying the same checks.
    pub fn from_url(url: impl Into<String>, marker: &'static str) -> Self {
        let url = url.into();
        Self::require_disposable(&url, marker);
        Self { url, marker }
    }

    /// Assert that `url` names a database this suite may destroy.
    ///
    /// The runtime denylist is checked *before* the disposable-prefix check.
    /// The nine original copies listed the denylist second, which made it
    /// unreachable: every entry lacks the disposable prefix, so the prefix
    /// assertion always fired first and the denylist could never reject
    /// anything. Checking it first makes the second line of defence real, and
    /// gives the better diagnostic when a DSN genuinely points at a runtime
    /// database.
    pub fn require_disposable<'a>(url: &'a str, marker: &str) -> &'a str {
        assert!(
            !url.contains('?') && !url.contains('#'),
            "test DSN query parameters and fragments are forbidden"
        );
        let database = database_name(url);
        assert!(
            !PROTECTED_DATABASES.contains(&database),
            "refusing destructive test against a runtime database: {database}"
        );
        assert!(
            database.starts_with(DISPOSABLE_PREFIX) && database.contains(marker),
            "test database name must identify the cell and carry the disposable \
             prefix: {database}"
        );
        database
    }

    /// The DSN this database was opened with.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The cell marker this database was validated against.
    pub fn marker(&self) -> &str {
        self.marker
    }

    /// The database name, validated again.
    pub fn database(&self) -> &str {
        database_name(&self.url)
    }

    /// Open a pool and re-verify what was actually connected to.
    ///
    /// The URL is checked before connecting and the *connected* database is
    /// checked after. The second check is not redundant: a DSN can name one
    /// database and a role's search path or a proxy can land somewhere else.
    ///
    /// A superuser is refused, because a superuser bypasses row-level security
    /// and would make every tenancy assertion in the suite vacuous.
    pub async fn connect(&self) -> PgPool {
        let pool = PgPoolOptions::new()
            .max_connections(PgPoolConfig::test().max_connections)
            .acquire_timeout(PgPoolConfig::test().acquire_timeout)
            .connect(&self.url)
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "cannot reach disposable PostgreSQL test database {}",
                    self.database()
                )
            });

        let database: String = sqlx::query_scalar("select current_database()")
            .fetch_one(&pool)
            .await
            .expect("read effective test database");
        // Denylist first here too, for the reason given on require_disposable.
        assert!(
            !PROTECTED_DATABASES.contains(&database.as_str()),
            "refusing destructive test against a runtime database: {database}"
        );
        assert!(
            database.starts_with(DISPOSABLE_PREFIX) && database.contains(self.marker),
            "connected database is not the isolated cell test database: {database}"
        );

        let superuser: bool =
            sqlx::query_scalar("select rolsuper from pg_roles where rolname = current_user")
                .fetch_one(&pool)
                .await
                .expect("read test role privileges");
        assert!(!superuser, "destructive tests require a non-superuser role");

        pool
    }

    /// Drop and recreate the public schema.
    ///
    /// On its own this leaves a database with no tables and no `sqlx`
    /// bookkeeping, which is the half-migrated state described in the module
    /// note. Prefer [`Self::reset_and_migrate`] unless a suite has a reason to
    /// migrate by hand.
    pub async fn reset(&self, pool: &PgPool) {
        sqlx::raw_sql("drop schema public cascade; create schema public;")
            .execute(pool)
            .await
            .expect("reset public schema");
    }

    /// Drop the schema and apply `dir`'s migrations as one step.
    ///
    /// The single call is the point: a caller cannot leave the database between
    /// the reset and the migration.
    pub async fn reset_and_migrate(&self, pool: &PgPool, dir: impl AsRef<Path>) {
        self.reset(pool).await;
        crate::migrations::run_migrations_in(dir, pool)
            .await
            .expect("apply migrations to a disposable test database");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_name_is_read_from_the_path() {
        assert_eq!(
            database_name("postgres://u:p@127.0.0.1:5432/bijmantra_test_trial"),
            "bijmantra_test_trial"
        );
        assert_eq!(
            database_name("postgres://u:p@127.0.0.1:5432/bijmantra_test_trial?x=1"),
            "bijmantra_test_trial"
        );
        // A bare name has no path to take a database from, so it reads as
        // empty. Preserved from the nine originals: a caller that passes
        // something other than a URL is caught by the prefix check, not here.
        assert_eq!(database_name("bijmantra_test_trial"), "");
        assert_eq!(database_name("postgres://u:p@host"), "");
    }

    #[test]
    fn a_disposable_cell_database_is_accepted() {
        let url = "postgres://u:p@127.0.0.1:5432/bijmantra_test_trial";
        assert!(TestDatabase::require_disposable(url, "trial").starts_with(DISPOSABLE_PREFIX));
    }

    #[test]
    #[should_panic(expected = "refusing destructive test against a runtime database")]
    fn a_runtime_database_is_refused_by_name() {
        // The denylist is the last line of defence for a name that carries no
        // disposable prefix, which the prefix check would otherwise pass over
        // because it reads as absent.
        TestDatabase::require_disposable("postgres://u:p@127.0.0.1:5432/seedlot", "seedlot");
    }

    #[test]
    fn a_prefixed_database_named_after_a_cell_is_still_disposable() {
        // The harness creates `bijmantra_test_seedlot` and friends, so the
        // denylist must match whole names, not substrings. Refusing these would
        // make the disposable per-cell databases unusable.
        assert_eq!(
            TestDatabase::require_disposable(
                "postgres://u:p@127.0.0.1:5432/bijmantra_test_seedlot",
                "seedlot"
            ),
            "bijmantra_test_seedlot"
        );
    }

    #[test]
    #[should_panic(expected = "must identify the cell")]
    fn a_database_without_the_disposable_prefix_is_refused() {
        // A name that is not on the runtime denylist, so the prefix check is
        // what rejects it.
        TestDatabase::require_disposable("postgres://u:p@127.0.0.1:5432/scratch", "trial");
    }

    #[test]
    #[should_panic(expected = "must identify the cell")]
    fn another_cells_database_is_refused() {
        TestDatabase::require_disposable(
            "postgres://u:p@127.0.0.1:5432/bijmantra_test_germplasm",
            "trial",
        );
    }

    #[test]
    #[should_panic(expected = "query parameters and fragments are forbidden")]
    fn a_dsn_carrying_a_dbname_parameter_is_refused() {
        // `?dbname=` would let the URL name one database and connect to another,
        // defeating every name check above.
        TestDatabase::require_disposable(
            "postgres://u:p@127.0.0.1:5432/bijmantra_test_trial?dbname=seedlot",
            "trial",
        );
    }

    #[test]
    fn every_runtime_database_is_on_the_denylist() {
        // If a new cell database is added, it must be added here too. This test
        // is the reminder.
        for name in [
            "seedlot",
            "germplasm",
            "ontology",
            "trial",
            "phenotype",
            "breeding",
            "compute",
            "research",
            "polyglot",
        ] {
            assert!(
                PROTECTED_DATABASES.contains(&name),
                "{name} is missing from the denylist"
            );
        }
    }
}
