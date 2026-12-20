//! 桌面端控制台、文件和 WebView 共用一个格式化入口。
use log::LevelFilter;
use tauri_plugin_log::{Target, TargetKind};

/// 开发环境沿用独立数据目录，发布环境使用平台日志目录。
pub fn init(app: &tauri::App) -> tauri::Result<()> {
    #[cfg(debug_assertions)]
    let file_target = TargetKind::Folder {
        path: crate::utils::storage::root_dir(app.handle()).join("logs"),
        file_name: None,
    };
    #[cfg(not(debug_assertions))]
    let file_target = TargetKind::LogDir { file_name: None };
    app.handle().plugin(builder(file_target).build())
}

/// 在分发前格式化一次，限制输出来源，避免第三方库打印敏感请求参数。
fn builder(file_target: TargetKind) -> tauri_plugin_log::Builder {
    tauri_plugin_log::Builder::new()
        .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
        .max_file_size(10 * 1024 * 1024)
        .format(|out, message, record| {
            let line = shared_rs::logging::line(record.level().as_str(), &message.to_string());
            out.finish(format_args!("{line}"))
        })
        .targets([
            Target::new(TargetKind::Stdout),
            Target::new(file_target),
            Target::new(TargetKind::Webview),
        ])
        .level(LevelFilter::Info)
        .filter(|m| {
            m.target().starts_with(env!("CARGO_CRATE_NAME"))
                || m.target().starts_with(tauri_plugin_log::WEBVIEW_TARGET)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_webview_share_plain_text_file() {
        let app = tauri::test::mock_app();
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let (_, _, logger) = builder(TargetKind::Folder {
            path: dir.clone(),
            file_name: Some("test".into()),
        })
        .split(app.handle())
        .unwrap();
        for target in [
            env!("CARGO_CRATE_NAME"),
            tauri_plugin_log::WEBVIEW_TARGET,
            "third_party",
        ] {
            logger.log(
                &log::Record::builder()
                    .level(log::Level::Info)
                    .target(target)
                    .args(format_args!("[app] Test\nmessage"))
                    .build(),
            );
        }
        logger.flush();
        drop(logger);
        let path = dir.join("test.log");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(
            text.lines()
                .all(|line| line.ends_with(" INFO  [app] Test message"))
        );
    }
}
