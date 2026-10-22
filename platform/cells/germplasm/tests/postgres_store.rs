//! Destructive PostgreSQL tests require an explicit disposable test DSN.

use bij_cell_germplasm::{
    AccessionFilter, AccessionNumber, CELL_TYPE_ID, GERMPLASM_CAPABILITY,
    GERMPLASM_WRITE_PERMISSION, GermplasmCell, GermplasmRegister, PostgresGermplasmStore, PublicId,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, TenantId};
const MARKER: &str = "germplasm";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
use sqlx::postgres::PgPool;

const TEST_DSN_ENV: &str = "BIJMANTRA_TEST_POSTGRES_DSN";
async fn acquire() -> tokio::sync::MutexGuard<'static, ()> {
    exclusive().await
}

async fn connect() -> PgPool {
    test_database().connect().await
}

async fn fresh_pool() -> (tokio::sync::MutexGuard<'static, ()>, PgPool) {
    let guard = acquire().await;
    let database = test_database();
    let pool = database.connect().await;
    // Reset and migrate as one step: resetting the schema also drops sqlx's
    // bookkeeping table, so a caller able to stop between the two would leave
    // tables in place with their migrations unrecorded.
    database.reset_and_migrate(&pool, MIGRATIONS_DIR).await;
    (guard, pool)
}

/// The identity this suite's fixtures act as, built from the cell's own
/// exported constants rather than string literals.
fn identity() -> CellIdentity {
    CellIdentity::new(
        CELL_TYPE_ID,
        GERMPLASM_CAPABILITY,
        GERMPLASM_WRITE_PERMISSION,
    )
}
fn command(key: &str, number: &str) -> GermplasmRegister {
    GermplasmRegister::parse(
        PublicId::new_uuid7(),
        number,
        Some("IR64".into()),
        "Oryza",
        "sativa",
        None,
        Some("IRRI".into()),
        Some("PHL".into()),
        Some("19680101".into()),
        Some("400".into()),
        Some("10".into()),
        vec!["IR8".into()],
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn register_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresGermplasmStore::new(pool);
    let cell_activation = identity().activation_for_tenant(&tid);
    let request = identity().request_for_tenant(&tid);
    let mut cell = GermplasmCell::new(cell_activation, store);

    let outcome = cell
        .register(&request, command("pg-key-01", "PG-1001"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_germplasm::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_germplasm::RegisterOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .register(&request, command("pg-key-01", "PG-1001"))
        .await
        .unwrap();
    match replayed {
        bij_cell_germplasm::RegisterOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_germplasm::RegisterOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = command("pg-key-01", "PG-1001");
    conflicting.species = "glaberrima".into();
    assert_eq!(
        cell.register(&request, conflicting).await.unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn accession_number_identity_is_database_enforced() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = GermplasmCell::new(
        identity().activation_for_tenant(&tid),
        PostgresGermplasmStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register(&request, command("pg-key-01", "PG-1001"))
        .await
        .unwrap();
    // Fresh key, same number, different passport: identity collision.
    let mut colliding = command("pg-key-02", "PG-1001");
    colliding.species = "glaberrima".into();
    assert_eq!(
        cell.register(&request, colliding).await.unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into germplasm_accession (
            public_id, tenant_id, accession_number, genus, species,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'PG-1001', 'Oryza', 'sativa',
                   'pg-key-03', 'actor.1', 'germplasm-accession-1');",
    )
    .execute(&connect().await)
    .await
    .map(|_| ());
    assert!(duplicate.is_err());
}

#[tokio::test]
async fn rls_isolates_tenants() {
    let (_guard, pool) = fresh_pool().await;
    let tid_a = TenantId::parse("tenant.rls.a").expect("tenant fixture");
    let tid_b = TenantId::parse("tenant.rls.b").expect("tenant fixture");
    let mut cell_a = GermplasmCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresGermplasmStore::new(pool.clone()),
    );
    cell_a
        .register(
            &identity().request_for_tenant(&tid_a),
            command("rls-key-01", "RLS-1"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry, by public id or number.
    let mut cell_b = GermplasmCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresGermplasmStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_accession_page(&request_b, &AccessionFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);
    let by_number = cell_b
        .read_by_number(&request_b, &AccessionNumber::parse("RLS-1").unwrap())
        .await
        .unwrap();
    assert!(by_number.is_none());

    // Same accession number in another tenant is a different identity.
    cell_b
        .register(&request_b, command("rls-key-02", "RLS-1"))
        .await
        .unwrap();
    let page = cell_b
        .read_accession_page(&request_b, &AccessionFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_matches_prefix_and_escapes_wildcards() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = GermplasmCell::new(
        identity().activation_for_tenant(&tid),
        PostgresGermplasmStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register(&request, command("like-key-01", "A_1"))
        .await
        .unwrap();
    cell.register(&request, command("like-key-02", "A11"))
        .await
        .unwrap();
    cell.register(&request, command("like-key-03", "AB1"))
        .await
        .unwrap();

    // `A_` must match only the literal `A_1`, not `A11`/`AB1`: the adapter
    // escapes LIKE metacharacters exactly like the memory adapter's prefix.
    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                search: Some("A_".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].accession_number.as_str(), "A_1");

    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                search: Some("A".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    // Byte/codepoint order, identical to the memory adapter: '_' (0x5F)
    // sorts after uppercase letters and digits.
    let numbers: Vec<_> = page
        .entries
        .iter()
        .map(|entry| entry.accession_number.as_str().to_owned())
        .collect();
    assert_eq!(numbers, vec!["A11", "AB1", "A_1"]);
}

#[tokio::test]
async fn check_constraints_reject_bad_passport_at_the_database() {
    let (_guard, pool) = fresh_pool().await;
    // Tenant is set so RLS passes and the CHECK is what fires.
    let outcome: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into germplasm_accession (
            public_id, tenant_id, accession_number, genus, species,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'BAD CODE!', 'Oryza', 'sativa',
                   'check-key-01', 'actor.1', 'germplasm-accession-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(outcome.is_err());
}

fn discovery_command(
    key: &str,
    number: &str,
    name: &str,
    origin: Option<&str>,
) -> GermplasmRegister {
    let mut cmd = command(key, number);
    cmd.accession_name = Some(name.into());
    cmd.origin_country = origin.map(str::to_owned);
    cmd
}

async fn discovery_corpus(
    cell: &mut GermplasmCell<PostgresGermplasmStore>,
    request: &bij_kernel::RequestContext,
) {
    for (key, number, name, origin) in [
        ("pg-disc-01", "DEMO-IRRI-001", "IR64", Some("PHL")),
        ("pg-disc-02", "DEMO-CRRI-001", "Swarna", Some("IND")),
        ("pg-disc-03", "DEMO-MP-001", "Sharbati", Some("IND")),
        ("pg-disc-04", "LIT-100_X", "Pct%Name", None),
    ] {
        cell.register(request, discovery_command(key, number, name, origin))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn pg_substring_search_matches_pg_and_memory_semantics() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = GermplasmCell::new(
        identity().activation_for_tenant(&tid),
        PostgresGermplasmStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    discovery_corpus(&mut cell, &request).await;

    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                search: Some("MO-MP".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].accession_number.as_str(), "DEMO-MP-001");

    // Name substring, case-folded exactly like the memory adapter.
    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                search: Some("WARNA".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].accession_number.as_str(), "DEMO-CRRI-001");
    // Lowercase query over the uppercase-stored number (parity pin).
    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                search: Some("demo-mp-001".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].accession_number.as_str(), "DEMO-MP-001");
}

#[tokio::test]
async fn pg_like_metacharacters_are_literal() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = GermplasmCell::new(
        identity().activation_for_tenant(&tid),
        PostgresGermplasmStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    discovery_corpus(&mut cell, &request).await;

    // Literal % and _ match only rows that really contain them: "_" alone
    // hits just LIT-100_X (as a wildcard it would hit every row), and "%"
    // alone hits just Pct%Name (as a wildcard it would hit every row).
    for (probe, expected) in [("0_X", 1), ("_", 1), ("%", 1), ("100%", 0)] {
        let page = cell
            .read_accession_page(
                &request,
                &AccessionFilter {
                    search: Some(probe.into()),
                    ..Default::default()
                },
                1,
                50,
            )
            .await
            .unwrap();
        assert_eq!(page.total, expected, "probe {probe:?} must stay literal");
    }
    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                search: Some("X_Y".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn pg_origin_filter_and_combined_discovery() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = GermplasmCell::new(
        identity().activation_for_tenant(&tid),
        PostgresGermplasmStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    discovery_corpus(&mut cell, &request).await;

    let page = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                origin_country: Some("IND".into()),
                ..Default::default()
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 2);

    // Pagination is deterministic under the combined filter.
    let first = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                origin_country: Some("IND".into()),
                ..Default::default()
            },
            1,
            1,
        )
        .await
        .unwrap();
    let second = cell
        .read_accession_page(
            &request,
            &AccessionFilter {
                origin_country: Some("IND".into()),
                ..Default::default()
            },
            2,
            1,
        )
        .await
        .unwrap();
    assert_eq!(first.total, 2);
    assert_eq!(second.total, 2);
    assert_ne!(
        first.entries[0].accession_number,
        second.entries[0].accession_number
    );
}

#[tokio::test]
async fn pg_filter_values_are_sorted_distinct_and_tenant_scoped() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = GermplasmCell::new(
        identity().activation_for_tenant(&tid),
        PostgresGermplasmStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    discovery_corpus(&mut cell, &request).await;

    let values = cell.read_filter_values(&request).await.unwrap();
    assert_eq!(values.genus, vec!["Oryza"]);
    assert_eq!(values.species, vec!["sativa"]);
    assert_eq!(values.origins, vec!["IND", "PHL"]);
    assert_eq!(values.institutes, vec!["IRRI"]);

    // Another tenant's rows never leak into the lists.
    let other = TenantId::parse("tenant.pg.other").expect("tenant fixture");
    let mut foreign = GermplasmCell::new(
        identity().activation_for_tenant(&other),
        PostgresGermplasmStore::new(connect().await),
    );
    let foreign_request = identity().request_for_tenant(&other);
    foreign
        .register(&foreign_request, command("pg-xtra-01", "ZZZ-1"))
        .await
        .unwrap();
    let values = cell.read_filter_values(&request).await.unwrap();
    assert!(!values.genus.iter().any(|g| g == "ZZZ"));
    assert_eq!(values.origins, vec!["IND", "PHL"]);
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    TestDatabase::from_env(TEST_DSN_ENV, MARKER)
}
