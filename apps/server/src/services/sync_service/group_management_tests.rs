//! 分组删除与离线客户端上传的同步回归测试。

use super::*;

/// 构造离线客户端上传的分组。
fn group(uuid: &str, name: &str) -> WebsiteGroupDto {
    WebsiteGroupDto {
        uuid: uuid.into(),
        name: name.into(),
        description: None,
        sort_order: Some(1),
        is_deleted: 0,
        rev: 1000,
        updated_at: "2026-01-01T00:00:00.000Z".into(),
    }
}

/// 构造离线客户端新增的站点。
fn website(uuid: &str, parent: &str) -> WebsitesDto {
    WebsitesDto {
        uuid: uuid.into(),
        group_uuid: parent.into(),
        title: "Offline".into(),
        url: "https://example.com".into(),
        url_lan: None,
        default_icon: None,
        local_icon_path: None,
        background_color: None,
        description: None,
        sort_order: Some(1),
        is_deleted: 0,
        rev: 1000,
        updated_at: "2026-01-01T00:00:00.000Z".into(),
    }
}

#[tokio::test]
async fn deleted_group_is_not_revived_and_same_name_can_be_recreated() {
    let pool = super::tests::create_test_pool().await;
    sqlx::query("INSERT INTO website_groups (uuid, user_uuid, name, is_deleted, rev) VALUES ('old', 'u1', 'Shared name', 1, 50)").execute(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    let uploaded = [group("old", "Shared name"), group("new", "Shared name")];
    process_website_groups(&mut tx, "u1", 100, &uploaded)
        .await
        .unwrap();
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT uuid, is_deleted FROM website_groups WHERE user_uuid = 'u1' ORDER BY uuid",
    )
    .fetch_all(tx.as_mut())
    .await
    .unwrap();
    assert_eq!(rows, vec![("new".into(), 0), ("old".into(), 1)]);
    assert_eq!(
        get_group_uuid_by_name(&mut tx, "u1", "Shared name")
            .await
            .unwrap(),
        "new"
    );
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn offline_sites_under_deleted_group_return_tombstones_without_name_redirection() {
    let pool = super::tests::create_test_pool().await;
    sqlx::query("INSERT INTO website_groups (uuid, user_uuid, name, is_deleted, rev) VALUES ('old', 'u1', 'Shared', 1, 50), ('new', 'u1', 'Shared', 0, 60)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO websites (uuid, user_uuid, group_uuid, title, url, is_deleted, rev) VALUES ('deleted-site', 'u1', 'old', 'Deleted', 'https://example.com', 1, 50)").execute(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    process_websites(
        &mut tx,
        "u1",
        100,
        &[
            website("offline-new", "old"),
            website("deleted-site", "new"),
        ],
        &[group("old", "Shared")],
    )
    .await
    .unwrap();
    let (parent, deleted): (String, i64) =
        sqlx::query_as("SELECT group_uuid, is_deleted FROM websites WHERE uuid = 'offline-new'")
            .fetch_one(tx.as_mut())
            .await
            .unwrap();
    assert_eq!(parent, "old");
    assert_eq!(deleted, 1);
    let still_deleted: i64 =
        sqlx::query_scalar("SELECT is_deleted FROM websites WHERE uuid = 'deleted-site'")
            .fetch_one(tx.as_mut())
            .await
            .unwrap();
    assert_eq!(still_deleted, 1);
    let returned = fetch_records_after_client_rev(&mut tx, "u1", 100)
        .await
        .unwrap();
    assert!(
        returned
            .websites
            .iter()
            .any(|site| site.uuid == "offline-new" && site.is_deleted == 1)
    );
    tx.commit().await.unwrap();
}
