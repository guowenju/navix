//! Web 分组管理；写入、授权与级联软删除均在事务内完成。

#[cfg(test)]
mod tests;

use crate::api::routes::jwt;
use crate::db::DbPool;
use crate::error::{ApiError, ApiResult};
use crate::models::website::{GroupMetadata, SaveGroupPayload};
use sqlx::SqliteConnection;
use std::collections::HashSet;
use uuid::Uuid;

/// 在当前事务内读取属于当前用户的有效分组。
async fn metadata(
    connection: &mut SqliteConnection,
    user: &str,
    uuid: &str,
) -> ApiResult<GroupMetadata> {
    sqlx::query_as::<_, GroupMetadata>(
        "SELECT g.uuid, g.name, g.description, g.sort_order,
         EXISTS(SELECT 1 FROM launchpad_group_locks l WHERE l.group_uuid = g.uuid AND l.user_uuid = g.user_uuid) AS is_locked,
         EXISTS(SELECT 1 FROM launchpad_lock_settings s WHERE s.user_uuid = g.user_uuid AND s.password_hash IS NOT NULL) AS password_required
         FROM website_groups g WHERE g.user_uuid = ?1 AND g.uuid = ?2 AND g.is_deleted = 0"
    ).bind(user).bind(uuid).fetch_optional(connection).await?.ok_or(ApiError::ResourceNotFound)
}

/// 归一化名称并检查当前用户的有效同名分组。
async fn validate_name(
    connection: &mut SqliteConnection,
    user: &str,
    uuid: &str,
    name: &str,
) -> ApiResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ApiError::BadRequest("Group name is required".into()));
    }
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM website_groups WHERE user_uuid = ?1 AND name = ?2 AND uuid != ?3 AND is_deleted = 0)"
    ).bind(user).bind(name).bind(uuid).fetch_one(connection).await?;
    if exists {
        return Err(ApiError::BadRequest("Group name already exists".into()));
    }
    Ok(name.to_owned())
}

/// 锁定分组必须使用独立管理用途的解锁凭据。
fn authorize(
    group: &GroupMetadata,
    server: Uuid,
    user: &str,
    token: Option<&str>,
) -> ApiResult<()> {
    if group.is_locked {
        jwt::validate_launchpad_management_token(
            server,
            token.ok_or(ApiError::ForbiddenResource)?,
            user,
            &group.uuid,
        )?;
    }
    Ok(())
}

/// 新建分组并追加到有效分组顺序末尾。
pub async fn create_group(
    pool: &DbPool,
    user: &str,
    payload: &SaveGroupPayload,
) -> ApiResult<GroupMetadata> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let uuid = Uuid::new_v4().to_string();
    let name = validate_name(tx.as_mut(), user, &uuid, &payload.name).await?;
    // 补齐旧分组的空顺序，确保新分组追加到所有现有分组之后。
    let mut last_order: i64 = sqlx::query_scalar("SELECT MAX(COALESCE(MAX(sort_order), 0), 0) FROM website_groups WHERE user_uuid = ?1 AND is_deleted = 0")
        .bind(user).fetch_one(tx.as_mut()).await?;
    let unordered: Vec<String> = sqlx::query_scalar("SELECT uuid FROM website_groups WHERE user_uuid = ?1 AND is_deleted = 0 AND sort_order IS NULL ORDER BY lower(name), uuid")
        .bind(user).fetch_all(tx.as_mut()).await?;
    for id in unordered {
        last_order += 1;
        sqlx::query("UPDATE website_groups SET sort_order = ?1 WHERE uuid = ?2 AND user_uuid = ?3")
            .bind(last_order)
            .bind(id)
            .bind(user)
            .execute(tx.as_mut())
            .await?;
    }
    sqlx::query(
        "INSERT INTO website_groups (uuid, user_uuid, name, description, sort_order)
         SELECT ?1, ?2, ?3, ?4, MAX(COALESCE(MAX(sort_order), 0), 0) + 1 FROM website_groups WHERE user_uuid = ?2 AND is_deleted = 0"
    ).bind(&uuid).bind(user).bind(name).bind(payload.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .execute(tx.as_mut()).await?;
    let group = metadata(tx.as_mut(), user, &uuid).await?;
    tx.commit().await?;
    Ok(group)
}

/// 更新分组字段并保留站点、锁定状态和顺序。
pub async fn update_group(
    pool: &DbPool,
    user: &str,
    uuid: &str,
    payload: &SaveGroupPayload,
    server: Uuid,
    token: Option<&str>,
) -> ApiResult<GroupMetadata> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let group = metadata(tx.as_mut(), user, uuid).await?;
    authorize(&group, server, user, token)?;
    let name = validate_name(tx.as_mut(), user, uuid, &payload.name).await?;
    sqlx::query("UPDATE website_groups SET name = ?1, description = ?2 WHERE uuid = ?3 AND user_uuid = ?4 AND is_deleted = 0")
        .bind(name).bind(payload.description.as_deref().map(str::trim).filter(|s| !s.is_empty())).bind(uuid).bind(user)
        .execute(tx.as_mut()).await?;
    let group = metadata(tx.as_mut(), user, uuid).await?;
    tx.commit().await?;
    Ok(group)
}

/// 事务内保留分组和站点的删除标记，并移除 Web 分组锁。
pub async fn delete_group(
    pool: &DbPool,
    user: &str,
    uuid: &str,
    server: Uuid,
    token: Option<&str>,
) -> ApiResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let group = metadata(tx.as_mut(), user, uuid).await?;
    authorize(&group, server, user, token)?;
    sqlx::query("UPDATE website_groups SET is_deleted = 1 WHERE uuid = ?1 AND user_uuid = ?2 AND is_deleted = 0")
        .bind(uuid).bind(user).execute(tx.as_mut()).await?;
    sqlx::query("UPDATE websites SET is_deleted = 1 WHERE group_uuid = ?1 AND user_uuid = ?2 AND is_deleted = 0")
        .bind(uuid).bind(user).execute(tx.as_mut()).await?;
    sqlx::query("DELETE FROM launchpad_group_locks WHERE group_uuid = ?1 AND user_uuid = ?2")
        .bind(uuid)
        .bind(user)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    Ok(())
}

/// 验证完整分组集合后原子保存顺序，只更新实际发生变化的行。
pub async fn reorder_groups(pool: &DbPool, user: &str, uuids: &[String]) -> ApiResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let current = sqlx::query_as::<_, (String, Option<i64>)>(
        "SELECT uuid, sort_order FROM website_groups WHERE user_uuid = ?1 AND is_deleted = 0",
    )
    .bind(user)
    .fetch_all(tx.as_mut())
    .await?;
    let submitted: HashSet<&str> = uuids.iter().map(String::as_str).collect();
    let expected: HashSet<&str> = current.iter().map(|(uuid, _)| uuid.as_str()).collect();
    if submitted.len() != uuids.len() || submitted != expected {
        return Err(ApiError::BadRequest(
            "Group order must contain every active group exactly once".into(),
        ));
    }
    for (index, uuid) in uuids.iter().enumerate() {
        let order = index as i64 + 1;
        if current
            .iter()
            .any(|(id, old)| id == uuid && *old == Some(order))
        {
            continue;
        }
        sqlx::query("UPDATE website_groups SET sort_order = ?1 WHERE user_uuid = ?2 AND uuid = ?3 AND is_deleted = 0")
            .bind(order).bind(user).bind(uuid).execute(tx.as_mut()).await?;
    }
    tx.commit().await?;
    Ok(())
}
