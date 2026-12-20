use crate::modules::request_trace;
use crate::types::{
    session::{CurrentUserPayload, User},
    sync::{
        ApiResponse, ClientCompatibilityRequest, ClientInfoDto, ClientSyncDataChunk,
        ClientSyncPayload, CompatibilityInfo, ServerSyncData, StartSyncResponse,
    },
};
use crate::utils::storage;

use std::path::PathBuf;
use std::time::Duration;
use std::{fs, io::Write};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_http::reqwest::{
    Client,
    header::{HeaderName, HeaderValue},
    multipart::{Form, Part},
};

fn apply_trace_headers(
    builder: tauri_plugin_http::reqwest::RequestBuilder,
    trace_id: &str,
) -> tauri_plugin_http::reqwest::RequestBuilder {
    let request_id = request_trace::new_id();
    builder
        .header(
            HeaderName::from_static("x-trace-id"),
            HeaderValue::from_str(trace_id).unwrap_or_else(|_| HeaderValue::from_static("")),
        )
        .header(
            HeaderName::from_static("x-request-id"),
            HeaderValue::from_str(&request_id).unwrap_or_else(|_| HeaderValue::from_static("")),
        )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_server_compatibility(
    http_client: State<'_, Client>,
    server_address: String,
    payload: ClientCompatibilityRequest,
) -> Result<ApiResponse<CompatibilityInfo>, String> {
    let trace_id = request_trace::ensure_trace_id();

    let url = format!("{}/api/compat", server_address);

    let response = apply_trace_headers(http_client.post(url), &trace_id)
        .json(&payload)
        .send()
        .await;

    match response {
        Ok(res) => {
            request_trace::capture_trace_id_from_response(&res);
            let status = res.status();
            let text = res
                .text()
                .await
                .map_err(|e| format!("Failed to read response body: {e}"))?;
            let parsed = serde_json::from_str::<ApiResponse<CompatibilityInfo>>(&text)
                .map_err(|e| format!("Failed to parse compatibility response: {e}"))?;
            if !parsed.success {
                log::debug!("[sync] Server rejected compatibility check (status={status})");
            }
            Ok(parsed)
        }
        Err(e) => {
            log::debug!("[sync] Compatibility request failed");
            Err(format!("Failed to request server compatibility: {e}"))
        }
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_token_and_user(
    app: AppHandle,
    http_client: State<'_, Client>,
    client_info: ClientInfoDto,
) -> Result<String, String> {
    let trace_id = request_trace::ensure_trace_id();

    let url = format!("{}/api/v1/auth/status", client_info.server_address);

    let response = apply_trace_headers(http_client.get(url), &trace_id)
        .bearer_auth(client_info.token)
        .send()
        .await;

    match response {
        Ok(res) => {
            request_trace::capture_trace_id_from_response(&res);
            if !res.status().is_success() {
                let status = res.status();
                let error_text = res
                    .text()
                    .await
                    .unwrap_or_else(|_| "Unable to read response body".into());

                log::debug!("[auth] Session verification failed (status={status})");
                return Err(error_text);
            }

            // 使用 map_err 来优雅地处理反序列化可能出现的错误，避免 .unwrap()
            match res.json::<ApiResponse<CurrentUserPayload>>().await {
                Ok(resp) => {
                    if resp.success {
                        // 判断用户名是否发生变更
                        let username_changed = resp
                            .data
                            .as_ref()
                            .is_some_and(|payload| client_info.username != payload.username);
                        let current_user_payload = resp
                            .data
                            .expect("JWT validation response is missing user data");
                        if username_changed {
                            app.emit_to("main", "user-rename", current_user_payload)
                                .expect("Failed to emit username change event");
                        }

                        if let Some(trace) = resp.trace_id.clone() {
                            request_trace::set_trace_id(trace);
                        }

                        Ok(resp.message)
                    } else {
                        Err(resp.message)
                    }
                }
                Err(e) => {
                    log::debug!("[auth] Invalid verification response");
                    Err(format!("Failed to parse response: {e}"))
                }
            }
        }
        Err(_) => {
            log::debug!("[auth] Verification request failed");
            Err("Failed to connect to sync server".to_string())
        }
    }
}

#[tauri::command]
pub async fn sync_start(
    user: User,
    payload: ClientSyncPayload,
    http_client: State<'_, Client>,
) -> Result<ApiResponse<StartSyncResponse>, String> {
    let trace_id = request_trace::ensure_trace_id();

    let url = format!("{}/api/v1/sync/start", user.server_address.unwrap());
    let response = apply_trace_headers(http_client.post(url), &trace_id)
        .bearer_auth(user.token.unwrap())
        .json(&payload)
        .send()
        .await;

    match response {
        Ok(res) => {
            request_trace::capture_trace_id_from_response(&res);
            let parsed = res
                .json::<ApiResponse<StartSyncResponse>>()
                .await
                .map_err(|e| e.to_string())?;
            if let Some(trace) = parsed.trace_id.clone() {
                request_trace::set_trace_id(trace);
            }
            Ok(parsed)
        }
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_chunk(
    user: User,
    payload: ClientSyncDataChunk,
    http_client: State<'_, Client>,
) -> Result<ApiResponse<()>, String> {
    let trace_id = request_trace::ensure_trace_id();
    let url = format!("{}/api/v1/sync/chunk", user.server_address.unwrap());
    let response = apply_trace_headers(http_client.post(url), &trace_id)
        .bearer_auth(user.token.unwrap())
        .json(&payload)
        .send()
        .await;
    match response {
        Ok(res) => {
            request_trace::capture_trace_id_from_response(&res);
            let parsed = res
                .json::<ApiResponse<()>>()
                .await
                .map_err(|e| e.to_string())?;
            if let Some(trace) = parsed.trace_id.clone() {
                request_trace::set_trace_id(trace);
            }
            Ok(parsed)
        }
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub async fn sync_complete(
    user: User,
    session_id: String,
    http_client: State<'_, Client>,
) -> Result<ApiResponse<ServerSyncData>, String> {
    let trace_id = request_trace::ensure_trace_id();
    let url = format!("{}/api/v1/sync/complete", user.server_address.unwrap());
    let response = apply_trace_headers(http_client.post(url), &trace_id)
        .bearer_auth(user.token.unwrap())
        .json(&serde_json::json!({ "session_id": session_id }))
        .send()
        .await;

    match response {
        Ok(res) => {
            request_trace::capture_trace_id_from_response(&res);
            let parsed = res
                .json::<ApiResponse<ServerSyncData>>()
                .await
                .map_err(|e| e.to_string())?;
            if let Some(trace) = parsed.trace_id.clone() {
                request_trace::set_trace_id(trace);
            }
            Ok(parsed)
        }
        Err(e) => Err(e.to_string()),
    }
}

/// 从客户端接收一个图标的完整路径，并将其上传到服务器。
#[tauri::command]
pub async fn upload_icon(
    user: User,
    file_path: PathBuf,
    file_name: String,
    http_client: State<'_, Client>,
) -> Result<(), String> {
    let trace_id = request_trace::ensure_trace_id();

    let server_address = user
        .server_address
        .ok_or_else(|| "Server address is not configured".to_string())?;
    let token = user
        .token
        .ok_or_else(|| "User authentication token is missing".to_string())?;

    let upload_url = format!("{server_address}/api/v1/icons/upload");

    let file_contents = fs::read(&file_path).map_err(|e| format!("Failed to read file: {e}"))?;

    let part = Part::bytes(file_contents).file_name(file_name.clone());
    let form = Form::new().part("icon", part);

    let response = apply_trace_headers(http_client.post(&upload_url), &trace_id)
        .bearer_auth(token)
        .timeout(Duration::from_secs(60))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Upload request failed: {e}"))?;
    request_trace::capture_trace_id_from_response(&response);

    if response.status().is_success() {
        Ok(())
    } else {
        let error_text = response
            .text()
            .await
            .unwrap_or_else(|_| "Unable to read error response".into());
        Err(format!("Server returned an error: {error_text}"))
    }
}

/// 从服务器下载指定的图标文件并保存到本地。
#[tauri::command]
pub async fn download_icon(
    app_handle: AppHandle,
    user: User,
    file_name: String,
    http_client: State<'_, Client>,
) -> Result<(), String> {
    let trace_id = request_trace::ensure_trace_id();

    let server_address = user
        .server_address
        .ok_or_else(|| "Server address is not configured".to_string())?;
    let token = user
        .token
        .ok_or_else(|| "User authentication token is missing".to_string())?;
    let user_uuid = user.uuid;

    let download_url = format!("{server_address}/api/v1/icons/download/{user_uuid}/{file_name}");

    let icons_dir = storage::root_dir(&app_handle).join("icons");

    if !icons_dir.exists() {
        fs::create_dir_all(&icons_dir).map_err(|e| e.to_string())?;
    }

    let dest_path = icons_dir.join(&file_name);

    let response = apply_trace_headers(http_client.get(&download_url), &trace_id)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?;
    request_trace::capture_trace_id_from_response(&response);

    if response.status().is_success() {
        let file_bytes = response.bytes().await.map_err(|e| e.to_string())?;
        let mut file = fs::File::create(&dest_path).map_err(|e| e.to_string())?;
        file.write_all(&file_bytes).map_err(|e| e.to_string())?;

        Ok(())
    } else {
        let error_text = response
            .text()
            .await
            .unwrap_or_else(|_| "Unable to read error response".into());
        Err(format!("Server returned an error: {error_text}"))
    }
}
