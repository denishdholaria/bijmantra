use aum_contracts::passport::{PassportActor, PassportReadAudit, PassportReadSource};
use aum_germplasm::{GermplasmStore, PgGermplasmStore, RegisterAccession};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

/// Run only against a dedicated disposable database:
/// `AUM_TEST_DATABASE_URL=... cargo test -p aum-germplasm --test pg_migrations -- --ignored`.
#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn migrate_handles_fresh_and_legacy_cross_schemas() {
    let url = std::env::var("AUM_TEST_DATABASE_URL")
        .expect("set AUM_TEST_DATABASE_URL to a dedicated disposable database");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let role: (bool, bool) =
        sqlx::query_as("SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname=current_user")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !role.0 && !role.1,
        "migration test role must be subject to RLS"
    );

    // A per-test schema ensures this migration check cannot alter application tables in the
    // disposable database. The generated identifier contains only lowercase letters and digits.
    let schema = format!("germplasm_migration_{}", Uuid::now_v7().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("SET search_path TO {schema}")))
        .execute(&pool)
        .await
        .unwrap();

    let store = PgGermplasmStore::new(pool.clone());
    store.migrate().await.unwrap();

    // Recreate the four-column passport schema and verify its existing data survives the upgrade.
    sqlx::raw_sql("DROP TABLE accession_passports; DROP TABLE accession_passport_imports; DROP TABLE accession_csv_imports; DROP TABLE accession_passport_reads;")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../migrations/002_accession_passports.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let tenant = Uuid::now_v7();
    let accession = store
        .register(
            tenant,
            RegisterAccession {
                number: "000123".into(),
                name: Some("Existing accession".into()),
            },
        )
        .await
        .unwrap();
    let lot_id = Uuid::now_v7();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO seed_lots (id, tenant_id, lot_number, accession_id, quantity) VALUES ($1,$2,'existing-lot',$3,1)")
        .bind(lot_id).bind(tenant).bind(accession.id).execute(&mut *tx).await.unwrap();
    let receipt_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accession_passport_imports (tenant_id, id, mode, actor_issuer, actor_subject, record_count)
         VALUES ($1, $2, 'enrich', 'fixture', 'steward', 1)",
    )
    .bind(tenant)
    .bind(receipt_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO accession_passports (tenant_id, accession_id, batch_id, common_crop_name, germplasm_pui)
         VALUES ($1, $2, $3, 'Rice', 'https://example.test/original')",
    )
    .bind(tenant)
    .bind(accession.id)
    .bind(receipt_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    let persisted = store.get(tenant, accession.id).await.unwrap();
    assert_eq!(persisted.number, "000123");
    assert_eq!(persisted.name.as_deref(), Some("Existing accession"));
    let (total, passports) = store
        .passport_page(tenant, Default::default(), 10, 0)
        .await
        .unwrap();
    assert_eq!(total, 1);
    let passport = &passports[0];
    assert_eq!(passport.accession_id, accession.id);
    assert_eq!(passport.common_crop_name, "Rice");
    assert_eq!(passport.germplasm_pui, "https://example.test/original");
    assert_eq!(passport.details, Default::default());
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let linked_accession: Uuid =
        sqlx::query_scalar("SELECT accession_id FROM seed_lots WHERE id = $1")
            .bind(lot_id)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(linked_accession, accession.id);
    let legacy_request: (Option<Uuid>, Option<Vec<u8>>, i32) =
        sqlx::query_as("SELECT request_id, source_sha256, record_count FROM accession_passport_imports WHERE id=$1")
            .bind(receipt_id)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(legacy_request, (None, None, 1));
    let historical_csv_receipts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM accession_csv_imports")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(historical_csv_receipts, 0);
    let historical_read_receipts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM accession_passport_reads")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(historical_read_receipts, 0);
    tx.commit().await.unwrap();

    let read = store
        .read_passport_page(
            tenant,
            Default::default(),
            1,
            0,
            Some(PassportReadAudit {
                actor: PassportActor {
                    issuer: "fixture".into(),
                    subject: "reader".into(),
                },
                source: PassportReadSource::SeedBankDetail,
            }),
        )
        .await
        .unwrap();
    let read_id = read
        .receipt_id
        .expect("Persist the receipt for the upgraded passport");
    sqlx::raw_sql(include_str!(
        "../migrations/008_accession_passport_reads.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let stored: (Vec<Uuid>, String, String) = sqlx::query_as(
        "SELECT accession_ids, actor_subject, source FROM accession_passport_reads WHERE id=$1",
    )
    .bind(read_id)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        stored,
        (
            vec![accession.id],
            "reader".into(),
            "seed_bank_detail".into()
        )
    );
    tx.commit().await.unwrap();

    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = 'crosses'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for expected in ["id", "tenant_id", "name", "parent1_id", "parent2_id"] {
        assert!(columns.iter().any(|column| column == expected));
    }
    for legacy in ["female", "male", "status"] {
        assert!(
            !columns.iter().any(|column| column == legacy),
            "fresh germplasm crosses table must not require legacy column {legacy}"
        );
    }

    sqlx::raw_sql(
        "ALTER TABLE crosses ADD COLUMN female TEXT NOT NULL DEFAULT 'legacy-female';\
         ALTER TABLE crosses ADD COLUMN male TEXT NOT NULL DEFAULT 'legacy-male';\
         ALTER TABLE crosses ADD COLUMN status TEXT NOT NULL DEFAULT 'legacy-status'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let legacy_id = Uuid::now_v7();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('app.current_tenant', '11111111-1111-1111-1111-111111111111', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("INSERT INTO crosses (id, tenant_id, female, male, status) VALUES ($1, '11111111-1111-1111-1111-111111111111', 'f', 'm', 'old')")
        .bind(legacy_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    store.migrate().await.unwrap();
    let legacy_nullability: Vec<(String, String)> = sqlx::query_as(
        "SELECT column_name, is_nullable FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = 'crosses' \
           AND column_name = ANY($1)",
    )
    .bind(vec!["female", "male", "status"])
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(legacy_nullability.len(), 3);
    assert!(
        legacy_nullability
            .iter()
            .all(|(_, is_nullable)| is_nullable == "YES")
    );

    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('app.current_tenant', '11111111-1111-1111-1111-111111111111', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let migrated_name: String = sqlx::query_scalar("SELECT name FROM crosses WHERE id = $1")
        .bind(legacy_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(migrated_name, format!("legacy-{legacy_id}"));

    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('app.current_tenant', '11111111-1111-1111-1111-111111111111', true)",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crosses (id, tenant_id, name, parent1_id, parent2_id) VALUES ($1, '11111111-1111-1111-1111-111111111111', 'new', NULL, NULL)",
    )
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&pool)
        .await
        .unwrap();
}
