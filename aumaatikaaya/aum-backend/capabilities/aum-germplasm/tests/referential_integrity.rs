use aum_germplasm::PgGermplasmStore;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

const TENANT: &str = "11111111-1111-1111-1111-111111111111";

async fn clean_public(pool: &sqlx::PgPool) {
    sqlx::raw_sql(
        "DROP TABLE IF EXISTS accession_passports; \
         DROP TABLE IF EXISTS accession_passport_imports; \
         DROP TABLE IF EXISTS planned_crosses CASCADE; \
         DROP TABLE IF EXISTS seed_lots CASCADE; \
         DROP TABLE IF EXISTS pedigree CASCADE; \
         DROP TABLE IF EXISTS crosses CASCADE; \
         DROP TABLE IF EXISTS germplasm_attribute_values CASCADE; \
         DROP TABLE IF EXISTS crossing_projects CASCADE; \
         DROP TABLE IF EXISTS germplasm_attributes CASCADE; \
         DROP TABLE IF EXISTS accessions CASCADE;",
    )
    .execute(pool)
    .await
    .ok();
}

#[tokio::test]
#[ignore = "requires a dedicated disposable PostgreSQL database"]
async fn db_fk_referential_integrity_suite() {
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

    clean_public(&pool).await;
    let store = PgGermplasmStore::new(pool.clone());
    store.migrate().await.unwrap();

    let tid = Uuid::parse_str(TENANT).unwrap();

    // 1. Existing valid records work.
    let parent = Uuid::now_v7();
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(TENANT)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO accessions (id, tenant_id, number, name) VALUES ($1,$2,'P','p')")
            .bind(parent)
            .bind(tid)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO seed_lots (id, tenant_id, lot_number, accession_id, quantity) VALUES ($1,$2,'L',$3,1)")
            .bind(Uuid::now_v7())
            .bind(tid)
            .bind(parent)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(TENANT)
            .execute(&mut *tx)
            .await
            .unwrap();
        let count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM seed_lots WHERE accession_id = $1")
                .bind(parent)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        assert_eq!(count.0, 1);
        tx.commit().await.unwrap();
    }

    // 2. Parent deletion rejected (SeedLot).
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(TENANT)
            .execute(&mut *tx)
            .await
            .unwrap();
        let res = sqlx::query("DELETE FROM accessions WHERE id = $1")
            .bind(parent)
            .execute(&mut *tx)
            .await;
        assert!(res.is_err());
        assert!(
            res.unwrap_err()
                .to_string()
                .contains("seed_lots_tenant_accession_fk")
        );
        tx.rollback().await.ok();
    }

    // 3. Cross-tenant reference rejected.
    {
        let other_parent = Uuid::now_v7();
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind("22222222-2222-2222-2222-222222222222")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO accessions (id, tenant_id, number, name) VALUES ($1,$2,'P2','p2')",
        )
        .bind(other_parent)
        .bind(Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();

        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(TENANT)
            .execute(&mut *tx)
            .await
            .unwrap();
        let res = sqlx::query("INSERT INTO seed_lots (id, tenant_id, lot_number, accession_id, quantity) VALUES ($1,$2,'L',$3,1)")
            .bind(Uuid::now_v7())
            .bind(tid)
            .bind(other_parent)
            .execute(&mut *tx)
            .await;
        assert!(res.is_err(), "cross-tenant should be rejected");
        tx.rollback().await.ok();
    }

    // 4. Optional null accepted.
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(TENANT)
            .execute(&mut *tx)
            .await
            .unwrap();
        let res = sqlx::query("INSERT INTO seed_lots (id, tenant_id, lot_number, accession_id, quantity) VALUES ($1,$2,'L',NULL,1)")
            .bind(Uuid::now_v7())
            .bind(tid)
            .execute(&mut *tx)
            .await;
        assert!(res.is_ok(), "null optional ref should be accepted");
        tx.commit().await.unwrap();
    }

    // 5. Invalid required reference rejected.
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(TENANT)
            .execute(&mut *tx)
            .await
            .unwrap();
        let res = sqlx::query("INSERT INTO pedigree (id, tenant_id, germplasm_id, parent1_id, parent2_id) VALUES ($1,$2,$3,NULL,NULL)")
            .bind(Uuid::now_v7())
            .bind(tid)
            .bind(Uuid::now_v7())
            .execute(&mut *tx)
            .await;
        assert!(res.is_err(), "invalid required ref should be rejected");
        tx.rollback().await.ok();
    }

    // 6. Existing constraints preserved.
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT conname FROM pg_constraint WHERE conname IN ('germplasm_attribute_values_tenant_germplasm_fk','germplasm_attribute_values_tenant_attribute_fk','planned_crosses_tenant_crossing_project_fk')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(names.len(), 3, "existing constraints must be preserved");

    clean_public(&pool).await;
}
