//! 仅输出业务消息，避免 tracing 自动附加源码路径、跨度和请求参数。
#[cfg(debug_assertions)]
mod file;

/// 开发环境在固定数据目录追加日志，互斥锁保证整条消息和轮转不会交错。
#[cfg(debug_assertions)]
pub fn development_file() -> impl for<'a> tracing_subscriber::fmt::MakeWriter<'a> {
    let dir = std::path::Path::new(crate::config::DEV_DATA_DIR).join("logs");
    std::sync::Mutex::new(file::RollingFile::new(dir, 10 * 1024 * 1024))
}

use std::fmt;
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::{
    fmt::{FmtContext, FormatEvent, FormatFields, format::Writer},
    registry::LookupSpan,
};

/// 忽略未明确选入正文的上下文字段。
#[derive(Default)]
pub struct TextLog(String);
impl Visit for TextLog {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}
impl<S, N> FormatEvent<S, N> for TextLog
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _: &FmtContext<'_, S, N>,
        mut w: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let mut message = Self::default();
        event.record(&mut message);
        writeln!(
            w,
            "{}",
            shared_rs::logging::line(event.metadata().level().as_str(), &message.0)
        )
    }
}
