//! 透传请求追踪标识，仅在服务故障时记录路由模板和安全原因。
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::HeaderValue,
    middleware::Next,
    response::Response,
};
use serde_json::Value;
use std::time::Instant;
use uuid::Uuid;

pub const TRACE_ID_HEADER: &str = "x-trace-id";
pub const REQUEST_ID_HEADER: &str = "x-request-id";

/// 每次请求独立持有追踪和请求标识。
#[derive(Clone, Debug)]
pub struct RequestTraceContext {
    pub trace_id: String,
    pub request_id: String,
}

/// 从请求扩展中读取追踪标识。
pub fn get_trace_id(request: &Request) -> Option<&str> {
    request
        .extensions()
        .get::<RequestTraceContext>()
        .map(|ctx| ctx.trace_id.as_str())
}

/// 只接受非空且可以转换为文本的请求头。
fn parse_header_value(request: &Request, key: &str) -> Option<String> {
    request
        .headers()
        .get(key)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
}

/// 与客户端保持一致的紧凑 UUID 格式。
fn new_id() -> String {
    Uuid::new_v4().as_simple().to_string()
}

/// 只使用路由模板，避免记录 URL 中的用户标识、签名和查询参数。
pub async fn request_trace_layer(mut request: Request, next: Next) -> Response {
    let started_at = Instant::now();
    let route = request
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .cloned();

    let trace_id = parse_header_value(&request, TRACE_ID_HEADER).unwrap_or_else(new_id);
    let request_id = parse_header_value(&request, REQUEST_ID_HEADER).unwrap_or_else(new_id);

    request.extensions_mut().insert(RequestTraceContext {
        trace_id: trace_id.clone(),
        request_id: request_id.clone(),
    });

    let mut response = next.run(request).await;
    inject_trace_id_into_api_json(&mut response, &trace_id).await;
    let status = response.status();

    if let Ok(value) = HeaderValue::from_str(&trace_id) {
        response.headers_mut().insert(TRACE_ID_HEADER, value);
    }
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }

    let failure = response.extensions().get::<crate::error::FailureReason>();
    if status.is_server_error() || failure.is_some() {
        let path = route.as_ref().map_or("unknown", |p| p.as_str());
        let reason = failure.map_or("Internal server error", |r| r.0);
        tracing::warn!(
            "[http] Request failed: {reason} (route={path}, status={}, duration={})",
            status.as_u16(),
            shared_rs::logging::duration(started_at.elapsed())
        );
    }

    response
}

/// 对已有追踪字段补值，保留业务显式设置的标识。
async fn inject_trace_id_into_api_json(response: &mut Response, trace_id: &str) {
    let is_json = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.starts_with("application/json"))
        .unwrap_or(false);
    if !is_json {
        return;
    }

    let (parts, body) = std::mem::replace(response, Response::new(Body::empty())).into_parts();
    let bytes = match to_bytes(body, 2 * 1024 * 1024).await {
        Ok(bytes) => bytes,
        Err(_) => {
            *response = Response::from_parts(parts, Body::empty());
            return;
        }
    };

    let mut value: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => {
            *response = Response::from_parts(parts, Body::from(bytes));
            return;
        }
    };

    if let Some(obj) = value.as_object_mut()
        && obj.contains_key("trace_id")
    {
        let should_fill = obj
            .get("trace_id")
            .map(|v| v.is_null() || v.as_str().is_some_and(|s| s.is_empty()))
            .unwrap_or(false);
        if should_fill {
            obj.insert("trace_id".to_string(), Value::String(trace_id.to_string()));
        }

        if let Some(error) = obj.get_mut("error").and_then(Value::as_object_mut) {
            let should_fill_error = error
                .get("trace_id")
                .map(|v| v.is_null() || v.as_str().is_some_and(|s| s.is_empty()))
                .unwrap_or(true);
            if should_fill_error {
                error.insert("trace_id".to_string(), Value::String(trace_id.to_string()));
            }
        }
    }

    let next_bytes = match serde_json::to_vec(&value) {
        Ok(v) => v,
        Err(_) => bytes.to_vec(),
    };
    *response = Response::from_parts(parts, Body::from(next_bytes));
}
