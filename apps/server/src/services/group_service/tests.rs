//! 分组管理事务、资源隔离和管理凭据回归测试。

use super::*;
use sqlx::sqlite::SqlitePoolOptions;

/// 使用真实同步表结构和触发器创建隔离数据库。
async fn setup() -> DbPool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../migrations/20260000000000_baseline.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../migrations/20260917000000_launchpad_locks.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    for user in ["u1", "u2"] {
        sqlx::query("INSERT INTO users (uuid, username, username_normalized, password_hash) VALUES (?1, ?1, ?1, 'unused')")
            .bind(user).execute(&pool).await.unwrap();
    }
    pool
}

/// 构造包含首尾空格的表单数据。
fn payload(name: &str) -> SaveGroupPayload {
    SaveGroupPayload {
        name: name.into(),
        description: Some("  description  ".into()),
    }
}

#[tokio::test]
async fn validates_names_and_appends_after_null_orders() {
    let pool = setup().await;
    let server = Uuid::new_v4();
    assert!(create_group(&pool, "u1", &payload("  ")).await.is_err());
    let a = create_group(&pool, "u1", &payload("  Alpha  "))
        .await
        .unwrap();
    assert_eq!(a.name, "Alpha");
    assert_eq!(a.description.as_deref(), Some("description"));
    assert_eq!(a.sort_order, Some(1));
    assert!(create_group(&pool, "u1", &payload("Alpha")).await.is_err());
    create_group(&pool, "u2", &payload("Alpha")).await.unwrap();
    sqlx::query("UPDATE website_groups SET sort_order = NULL WHERE uuid = ?1")
        .bind(&a.uuid)
        .execute(&pool)
        .await
        .unwrap();
    let b = create_group(&pool, "u1", &payload("alpha")).await.unwrap();
    assert_eq!(b.sort_order, Some(2));
    assert!(
        update_group(&pool, "u1", &b.uuid, &payload("Alpha"), server, None)
            .await
            .is_err()
    );
    let saved = update_group(
        &pool,
        "u1",
        &a.uuid,
        &SaveGroupPayload {
            name: " Renamed ".into(),
            description: Some(" ".into()),
        },
        server,
        None,
    )
    .await
    .unwrap();
    assert_eq!(saved.name, "Renamed");
    assert!(saved.description.is_none());
    assert_eq!(saved.sort_order, Some(1));
    assert!(matches!(
        update_group(&pool, "u2", &a.uuid, &payload("Other"), server, None).await,
        Err(ApiError::ResourceNotFound)
    ));
}

#[tokio::test]
async fn order_is_complete_atomic_and_skips_unchanged_rows() {
    let pool = setup().await;
    let a = create_group(&pool, "u1", &payload("A")).await.unwrap();
    let b = create_group(&pool, "u1", &payload("B")).await.unwrap();
    let other = create_group(&pool, "u2", &payload("Other")).await.unwrap();
    for invalid in [
        vec![a.uuid.clone()],
        vec![a.uuid.clone(), a.uuid.clone()],
        vec![a.uuid.clone(), other.uuid],
    ] {
        assert!(reorder_groups(&pool, "u1", &invalid).await.is_err());
        let order: i64 =
            sqlx::query_scalar("SELECT sort_order FROM website_groups WHERE uuid = ?1")
                .bind(&a.uuid)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(order, 1);
    }
    let order = vec![b.uuid.clone(), a.uuid.clone()];
    reorder_groups(&pool, "u1", &order).await.unwrap();
    let rev: i64 = sqlx::query_scalar("SELECT rev FROM website_groups WHERE uuid = ?1")
        .bind(&a.uuid)
        .fetch_one(&pool)
        .await
        .unwrap();
    reorder_groups(&pool, "u1", &order).await.unwrap();
    let unchanged: i64 = sqlx::query_scalar("SELECT rev FROM website_groups WHERE uuid = ?1")
        .bind(&a.uuid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rev, unchanged);
}

#[tokio::test]
async fn locked_writes_require_management_proof_and_delete_keeps_tombstones() {
    let pool = setup().await;
    let server = Uuid::new_v4();
    let a = create_group(&pool, "u1", &payload("A")).await.unwrap();
    sqlx::query("INSERT INTO launchpad_group_locks (user_uuid, group_uuid) VALUES ('u1', ?1)")
        .bind(&a.uuid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO websites (uuid, user_uuid, group_uuid, title, url, rev) VALUES ('site', 'u1', ?1, 'Site', 'https://example.com', 1)").bind(&a.uuid).execute(&pool).await.unwrap();
    let icon = jwt::issue_launchpad_icon_token(server, "u1", &a.uuid).unwrap();
    let proof = jwt::issue_launchpad_management_token(server, "u1", &a.uuid).unwrap();
    for token in [None, Some(icon.as_str())] {
        assert!(matches!(
            delete_group(&pool, "u1", &a.uuid, server, token).await,
            Err(ApiError::ForbiddenResource)
        ));
    }
    for (issuer, user, id) in [
        (Uuid::new_v4(), "u1", a.uuid.as_str()),
        (server, "u2", a.uuid.as_str()),
        (server, "u1", "other"),
    ] {
        let invalid = jwt::issue_launchpad_management_token(issuer, user, id).unwrap();
        assert!(matches!(
            update_group(&pool, "u1", &a.uuid, &payload("B"), server, Some(&invalid)).await,
            Err(ApiError::ForbiddenResource)
        ));
    }
    let renamed = update_group(&pool, "u1", &a.uuid, &payload("B"), server, Some(&proof))
        .await
        .unwrap();
    assert!(renamed.is_locked);
    delete_group(&pool, "u1", &a.uuid, server, Some(&proof))
        .await
        .unwrap();
    let (deleted, rev): (i64, i64) =
        sqlx::query_as("SELECT is_deleted, rev FROM websites WHERE uuid = 'site'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(deleted, 1);
    assert!(rev > 1);
    let locks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM launchpad_group_locks")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(locks, 0);
    assert!(matches!(
        delete_group(&pool, "u1", &a.uuid, server, Some(&proof)).await,
        Err(ApiError::ResourceNotFound)
    ));
    assert_ne!(
        create_group(&pool, "u1", &payload("B")).await.unwrap().uuid,
        a.uuid
    );
}

#[tokio::test]
async fn cascade_failure_rolls_back_every_change() {
    let pool = setup().await;
    let server = Uuid::new_v4();
    let a = create_group(&pool, "u1", &payload("A")).await.unwrap();
    sqlx::query("INSERT INTO websites (uuid, user_uuid, group_uuid, title, url) VALUES ('site', 'u1', ?1, 'Site', 'https://example.com')").bind(&a.uuid).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE TRIGGER fail_delete BEFORE UPDATE ON websites BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").execute(&pool).await.unwrap();
    assert!(
        delete_group(&pool, "u1", &a.uuid, server, None)
            .await
            .is_err()
    );
    let deleted: i64 = sqlx::query_scalar("SELECT is_deleted FROM website_groups WHERE uuid = ?1")
        .bind(&a.uuid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(deleted, 0);
    assert!(matches!(
        delete_group(&pool, "u2", &a.uuid, server, None).await,
        Err(ApiError::ResourceNotFound)
    ));
}
