//! 独立维护同步协议使用的请求追踪头。
use std::sync::{Mutex, OnceLock};
use tauri_plugin_http::reqwest::Response;

static TRACE_CONTEXT: OnceLock<Mutex<String>> = OnceLock::new();

/// 由同步命令共享最近一次有效的响应追踪标识。
fn trace_context() -> &'static Mutex<String> {
    TRACE_CONTEXT.get_or_init(|| Mutex::new(String::new()))
}

/// 按既有协议使用无连字符 UUID。
pub fn new_id() -> String {
    uuid::Uuid::new_v4().as_simple().to_string()
}

/// 保存服务端返回的标识，不将其直接写入日志。
pub fn set_trace_id(trace_id: impl Into<String>) {
    if let Ok(mut guard) = trace_context().lock() {
        *guard = trace_id.into();
    }
}

/// 首次请求时生成追踪标识。
pub fn ensure_trace_id() -> String {
    if let Ok(mut guard) = trace_context().lock() {
        if guard.is_empty() {
            *guard = new_id();
        }
        return guard.clone();
    }
    new_id()
}

/// 忽略无效或空的响应头。
pub fn capture_trace_id_from_response(response: &Response) {
    let Some(value) = response.headers().get("x-trace-id") else {
        return;
    };
    let Ok(trace_id) = value.to_str() else {
        return;
    };
    let trimmed = trace_id.trim();
    if !trimmed.is_empty() {
        set_trace_id(trimmed.to_string());
    }
}
