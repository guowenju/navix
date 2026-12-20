use crate::{
    api::response::ApiResponse,
    api::routes::{AppState, jwt::Claims},
    config::STORAGE_BASE_DIR,
    error::{ApiError, ApiResult},
    models::sync::{
        ClientSyncData, ClientSyncDataChunk, ClientSyncPayload, CompleteSyncPayload,
        ServerSyncData, StartSyncResponse,
    },
    services::{sync_service, sync_session_persist},
    utils::is_safe_path_segment,
};
use axum::{
    Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sqlx::Error as SqlxError;
use std::{path::PathBuf as StdPathBuf, sync::Arc, time::UNIX_EPOCH};
use tokio::fs;
use tokio_util::io::ReaderStream;

fn ensure_session_owner(claims: &Claims, session_user_uuid: &str) -> ApiResult<()> {
    if claims.sub != session_user_uuid {
        return Err(ApiError::SyncSessionInvalid(
            "会话归属与当前用户不匹配".to_string(),
        ));
    }
    Ok(())
}

/// 处理图标上传
pub async fn icon_upload_handler(
    claims: Claims,
    mut multipart: axum::extract::Multipart,
) -> ApiResult<Response> {
    while let Some(field) = multipart.next_field().await.unwrap() {
        if field.name() == Some("icon") {
            let file_name = field.file_name().unwrap_or("unknown_icon").to_string();
            let data = field.bytes().await.unwrap();

            let user_icon_dir = StdPathBuf::from(STORAGE_BASE_DIR).join(claims.sub);
            tokio::fs::create_dir_all(&user_icon_dir).await.unwrap();

            let path = user_icon_dir.join(file_name);
            tokio::fs::write(&path, &data).await.unwrap();

            return Ok(ApiResponse::success_msg("图标上传成功", 201).into_response());
        }
    }
    Err(ApiError::BadRequest("缺少 'icon' 字段".to_string()))
}

/// 处理图标下载
pub async fn icon_download_handler(
    request_headers: HeaderMap,
    claims: Claims,
    Path((user_uuid, file_name)): Path<(String, String)>,
) -> ApiResult<Response> {
    if claims.sub != user_uuid {
        return Err(ApiError::ForbiddenResource);
    }

    serve_user_icon(&request_headers, &user_uuid, &file_name).await
}

/// 从当前用户的图标目录安全地读取文件并构造带缓存头的下载响应。
pub async fn serve_user_icon(
    request_headers: &HeaderMap,
    user_uuid: &str,
    file_name: &str,
) -> ApiResult<Response> {
    if !is_safe_path_segment(user_uuid) || !is_safe_path_segment(file_name) {
        return Err(ApiError::ForbiddenResource);
    }

    let storage_root = fs::canonicalize(STORAGE_BASE_DIR)
        .await
        .map_err(|_| ApiError::ResourceNotFound)?;
    let file_path = StdPathBuf::from(STORAGE_BASE_DIR)
        .join(user_uuid)
        .join(file_name);
    let canonical_file = fs::canonicalize(&file_path)
        .await
        .map_err(|_| ApiError::NotFound)?;

    if !canonical_file.starts_with(&storage_root) {
        return Err(ApiError::ForbiddenResource);
    }

    let metadata = tokio::fs::metadata(&canonical_file)
        .await
        .map_err(|_| ApiError::NotFound)?;
    let modified = metadata.modified().ok();
    let etag = modified
        .and_then(|mtime| mtime.duration_since(UNIX_EPOCH).ok())
        .map(|duration| format!("W/\"{}-{}\"", metadata.len(), duration.as_secs()));
    let last_modified = modified.map(httpdate::fmt_http_date);

    let if_none_match = request_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok());
    if let (Some(etag_value), Some(if_none_match_value)) = (&etag, if_none_match)
        && if_none_match_value == etag_value
    {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CACHE_CONTROL,
            "private, max-age=86400".parse().unwrap(),
        );
        headers.insert(header::ETAG, etag_value.parse().unwrap());
        if let Some(last_modified_value) = &last_modified {
            headers.insert(header::LAST_MODIFIED, last_modified_value.parse().unwrap());
        }
        return Ok((StatusCode::NOT_MODIFIED, headers).into_response());
    }

    if if_none_match.is_none()
        && let (Some(last_modified_value), Some(if_modified_since)) = (
            &last_modified,
            request_headers
                .get(header::IF_MODIFIED_SINCE)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| httpdate::parse_http_date(value).ok()),
        )
        && let Ok(modified_time) = httpdate::parse_http_date(last_modified_value)
        && modified_time <= if_modified_since
    {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CACHE_CONTROL,
            "private, max-age=86400".parse().unwrap(),
        );
        if let Some(etag_value) = &etag {
            headers.insert(header::ETAG, etag_value.parse().unwrap());
        }
        headers.insert(header::LAST_MODIFIED, last_modified_value.parse().unwrap());
        return Ok((StatusCode::NOT_MODIFIED, headers).into_response());
    }

    let file = tokio::fs::File::open(canonical_file).await?;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);

    let mut headers = HeaderMap::new();
    let content_type = mime_guess::from_path(file_name)
        .first_or_octet_stream()
        .to_string();
    headers.insert(header::CONTENT_TYPE, content_type.parse().unwrap());
    headers.insert(
        header::CONTENT_DISPOSITION,
        format!("inline; filename=\"{}\"", file_name)
            .parse()
            .unwrap(),
    );
    headers.insert(
        header::CACHE_CONTROL,
        "private, max-age=86400".parse().unwrap(),
    );
    if let Some(etag_value) = etag {
        headers.insert(header::ETAG, etag_value.parse().unwrap());
    }
    if let Some(last_modified_value) = last_modified {
        headers.insert(header::LAST_MODIFIED, last_modified_value.parse().unwrap());
    }

    Ok((StatusCode::OK, headers, body).into_response())
}

/// 处理 /sync/start 请求
pub async fn sync_start_handler(
    claims: Claims,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ClientSyncPayload>,
) -> ApiResult<ApiResponse<StartSyncResponse>> {
    if claims.sub != payload.user_uuid {
        tracing::warn!("[sync] Session rejected: Account mismatch");
        return Err(ApiError::ForbiddenResource);
    }

    let session_id = state
        .sync_session_manager
        .start_session(payload.user_uuid, payload.last_synced_rev);

    let suggested_chunk_size = std::env::var("SYNC_SUGGESTED_CHUNK_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok());

    // 持久化会话，用于 ACK/重试/TTL 清理
    sync_session_persist::create_session(
        &state.pool,
        session_id.clone(),
        claims.sub.clone(),
        payload.last_synced_rev,
    )
    .await
    .map_err(|e| ApiError::Internal(format!("创建会话失败: {}", e)))?;

    Ok(ApiResponse::success_with_raw(
        "会话已开启",
        StartSyncResponse {
            session_id,
            server_instance_uuid: state.server_instance_uuid.to_string(),
            suggested_chunk_size,
        },
    ))
}

/// 处理 /sync/chunk 请求
pub async fn sync_chunk_handler(
    claims: Claims,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ClientSyncDataChunk>,
) -> ApiResult<ApiResponse<()>> {
    // ACK 之前先校验会话是否有效且未过期
    let session =
        match sync_session_persist::ensure_session_active(&state.pool, &payload.session_id).await {
            Ok(session) => session,
            Err(e) => {
                return match e.downcast_ref::<SqlxError>() {
                    Some(SqlxError::RowNotFound) => {
                        tracing::debug!("[sync] Chunk rejected: Inactive session");
                        Err(ApiError::SyncSessionInvalid(
                            "会话不存在、已过期或已完成".to_string(),
                        ))
                    }
                    _ => Err(ApiError::Internal(format!("查询会话失败: {}", e))),
                };
            }
        };
    ensure_session_owner(&claims, &session.user_uuid)?;

    let server_checksum = payload.chunk_data.to_string();
    let checksum_matches = payload.chunk_checksum == server_checksum
        || serde_json::from_str::<serde_json::Value>(&payload.chunk_checksum)
            .is_ok_and(|client_checksum_value| client_checksum_value == payload.chunk_data);
    if !checksum_matches {
        tracing::warn!("[sync] Chunk rejected: Checksum mismatch");
        return Err(ApiError::SyncSessionInvalid(
            "chunk_checksum 与 chunk_data 不一致".to_string(),
        ));
    }
    if payload.chunk_index < 0 || payload.total_chunks <= 0 {
        tracing::warn!("[sync] Chunk rejected: Invalid index");
        return Err(ApiError::SyncSessionInvalid(
            "chunk_index 或 total_chunks 非法".to_string(),
        ));
    }

    state
        .sync_session_manager
        .add_chunk(
            &payload.session_id,
            payload.data_type.clone(),
            payload.chunk_index as usize,
            payload.total_chunks as usize,
            payload.chunk_data.clone(),
        )
        .map_err(|e| ApiError::SyncSessionInvalid(e.to_string()))?;

    // 记录分块，保证幂等；checksum 用服务器端计算，避免客户端差异
    let checksum = format!("{:x}", md5::compute(server_checksum));
    sync_session_persist::upsert_chunk(
        &state.pool,
        &payload.session_id,
        &payload.data_type,
        payload.chunk_index,
        &checksum,
    )
    .await
    .map_err(|e| ApiError::SyncSessionInvalid(format!("记录分块失败: {}", e)))?;

    Ok(ApiResponse::ok("数据块已接收"))
}

/// 处理 /sync/complete 请求
pub async fn sync_complete_handler(
    claims: Claims,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CompleteSyncPayload>,
) -> ApiResult<ApiResponse<ServerSyncData>> {
    // 先校验会话活跃态与归属，不消费会话，失败可重试。
    let persisted_session =
        match sync_session_persist::ensure_session_active(&state.pool, &payload.session_id).await {
            Ok(session) => session,
            Err(e) => {
                return match e.downcast_ref::<SqlxError>() {
                    Some(SqlxError::RowNotFound) => {
                        tracing::warn!("[sync] Cannot complete inactive session");
                        Err(ApiError::SyncSessionInvalid(
                            "会话不存在、已过期或已完成".to_string(),
                        ))
                    }
                    _ => Err(ApiError::Internal(format!("查询会话失败: {}", e))),
                };
            }
        };
    ensure_session_owner(&claims, &persisted_session.user_uuid)?;

    // 组装数据（不移除会话）
    let (session, combined_data, local_icons) = state
        .sync_session_manager
        .build_session_data(&payload.session_id)
        .map_err(|e| ApiError::SyncSessionInvalid(e.to_string()))?;

    // 权限验证
    ensure_session_owner(&claims, &session.user_uuid)?;

    let client_sync_data = ClientSyncData {
        user_uuid: session.user_uuid,
        last_synced_rev: session.last_synced_rev,
        sync_data: combined_data,
        local_icons,
    };

    let started = std::time::Instant::now();
    match sync_service::process_data_sync(&state.pool, claims, client_sync_data).await {
        Ok(data) => {
            // 标记会话完成
            let _ = state
                .sync_session_manager
                .finish_session(&payload.session_id);
            let _ = sync_session_persist::complete_session(&state.pool, &payload.session_id).await;
            tracing::info!(
                "[sync] Data merge completed (groups={}, sites={}, engines={}, duration={})",
                data.website_groups_count,
                data.websites_count,
                data.search_engines_count,
                shared_rs::logging::duration(started.elapsed())
            );
            Ok(ApiResponse::success_with_raw("数据合并与写入完成", data))
        }
        Err(e) => Err(ApiError::Internal(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::ensure_session_owner;
    use crate::api::routes::jwt::Claims;
    use crate::error::ApiError;

    #[test]
    fn ensure_session_owner_rejects_mismatch() {
        let claims = Claims {
            sub: "user-a".to_string(),
            exp: 0,
            iss: "test".to_string(),
            subject_type: "user".to_string(),
            username: "u".to_string(),
            roles: vec![],
        };

        let result = ensure_session_owner(&claims, "user-b");
        match result {
            Err(ApiError::SyncSessionInvalid(_)) => {}
            _ => panic!("expected ApiError::SyncSessionInvalid"),
        }
    }
}
