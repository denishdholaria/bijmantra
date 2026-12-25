use aum_genotyping::{
    PgGenomeMapStore, PgReferenceSetStore, PgReferenceStore, ReferenceSetStore, ReferenceStore,
};
use sqlx::postgres::PgPoolOptions;

#[tokio::test]
#[ignore = "requires db"]
async fn pg_migrate_and_visibility() {
    let url = std::env::var("AUM_TEST_DATABASE_URL").unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    // clean
    sqlx::raw_sql("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
        .execute(&pool)
        .await
        .unwrap();
    let s = PgReferenceStore::new(pool.clone());
    let rs = PgReferenceSetStore::new(pool.clone());
    let gm = PgGenomeMapStore::new(pool.clone());
    // migrate via sample store? The migrate sql is in PgSampleStore. Instead call PgSampleStore migrate to create all tables.
    let sample = aum_genotyping::PgSampleStore::new(pool.clone());
    sample.migrate().await.unwrap();
    // now test
    let tid = uuid::Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap();
    let tid2 = uuid::Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();
    // set tenant context for inserts
    // create platform refset as admin (tenant none) -> need set_config? RLS with check owner null; current_tenant null okay platform visible
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', '', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let platform_rs = rs
        .register(
            None,
            "platform".into(),
            aum_genotyping::RegisterReferenceSet {
                assembly_pui: None,
                source_uri: None,
                source_sha256: None,
                name: "plat".into(),
            },
        )
        .await
        .unwrap();
    // tenant private
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid.to_string())
        .execute(&pool)
        .await
        .unwrap();
    let priv_rs = rs
        .register(
            Some(tid),
            "tenant".into(),
            aum_genotyping::RegisterReferenceSet {
                assembly_pui: None,
                source_uri: None,
                source_sha256: None,
                name: "priv".into(),
            },
        )
        .await
        .unwrap();
    // list visible for tenant
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid.to_string())
        .execute(&pool)
        .await
        .unwrap();
    let visible = rs.list_visible(Some(tid)).await.unwrap();
    println!("tenant visible count {}", visible.len());
    assert!(visible.iter().any(|r| r.id == platform_rs.id));
    assert!(visible.iter().any(|r| r.id == priv_rs.id));
    // other tenant should not see priv
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid2.to_string())
        .execute(&pool)
        .await
        .unwrap();
    let visible2 = rs.list_visible(Some(tid2)).await.unwrap();
    assert!(!visible2.iter().any(|r| r.id == priv_rs.id));
    // inheritance: create reference under priv rs
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid.to_string())
        .execute(&pool)
        .await
        .unwrap();
    let r = s
        .register(
            Some(tid),
            "tenant".into(),
            aum_genotyping::RegisterReference {
                name: "ref".into(),
                length: None,
                reference_set_id: Some(priv_rs.id),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.ownership_scope, "tenant");
    assert_eq!(r.owner_tenant_id, Some(tid));
    // sharing
    let share = rs
        .grant_share(
            tid,
            None,
            aum_genotyping::RegisterReferenceSetShare {
                reference_set_id: priv_rs.id,
                recipient_tenant_id: tid2,
            },
        )
        .await
        .unwrap();
    assert_eq!(share.status, "active");
    // recipient visible
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid2.to_string())
        .execute(&pool)
        .await
        .unwrap();
    let v = rs.get_visible(Some(tid2), priv_rs.id).await.unwrap();
    assert_eq!(v.id, priv_rs.id);
    // revoke
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid.to_string())
        .execute(&pool)
        .await
        .unwrap();
    rs.revoke_share(tid, priv_rs.id, tid2).await.unwrap();
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tid2.to_string())
        .execute(&pool)
        .await
        .unwrap();
    assert!(rs.get_visible(Some(tid2), priv_rs.id).await.is_err());
    let _ = gm;
}
