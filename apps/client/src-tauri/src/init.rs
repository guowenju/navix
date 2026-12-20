use crate::db::pool;
use crate::db::repo::user_repo;
use crate::invokes::sync_apply::SyncApplyLock;
use crate::modules::{logger, tray};
use crate::utils::{HttpClientConfig, build_http_client};
use tauri::{Manager, Runtime};
use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};

pub trait CustomInit {
    fn init_plugin(self) -> Self;
}

impl<R: Runtime> CustomInit for tauri::Builder<R> {
    fn init_plugin(self) -> Self {
        self
    }
}

pub fn setup(app: &mut tauri::App) {
    let _ = logger::init(app);
    if tray::create(app).is_err() {
        log::warn!("[tray] Failed to create system tray");
    }

    tray::listener(app);

    #[cfg(desktop)]
    {
        if let Err(_e) = app.handle().plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_shortcuts(["ctrl+shift+x"])
                .unwrap()
                .with_handler(|app, shortcut, event| {
                    if event.state == ShortcutState::Pressed
                        && shortcut.matches(Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyX)
                        && let Some(window) = app.get_webview_window("main")
                    {
                        let is_visible = window.is_visible().unwrap();
                        let is_minimized = window.is_minimized().unwrap();
                        let is_focused = window.is_focused().unwrap();

                        if !is_visible {
                            // 窗口是隐藏的 → 显示并聚焦
                            window.show().unwrap();
                            window.unminimize().unwrap();
                            window.set_focus().unwrap();
                        } else if is_minimized {
                            // 窗口最小化 → 恢复显示
                            window.unminimize().unwrap();
                            window.set_focus().unwrap();
                        } else {
                            // 窗口不是隐藏或最小化 → 聚焦
                            if !is_focused {
                                window.set_focus().unwrap();
                            } else {
                                // 窗口是聚焦时 → 最小化
                                window.minimize().unwrap();
                            }
                        }
                    };
                })
                .build(),
        ) {
            log::warn!("[app] Global shortcut unavailable");
        };
    }
}

pub fn manage(app: &mut tauri::App) {
    let client = build_http_client(HttpClientConfig::builder()).unwrap();
    app.manage(client);
    let db_pool = tauri::async_runtime::block_on(async {
        let db_pool = pool::init(app).await?;
        user_repo::init_local_db(db_pool.inner()).await?;
        Ok::<_, crate::db::error::DbError>(db_pool)
    })
    .unwrap_or_else(|err| panic!("Database initialization failed (code={})", err.code()));
    app.manage(db_pool);
    app.manage(SyncApplyLock::default());

    log::info!(
        "[app] Application started (version={})",
        env!("CARGO_PKG_VERSION")
    );
}
