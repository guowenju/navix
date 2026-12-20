use std::collections::HashMap;

use tauri::{
    AppHandle, Listener, Manager, Runtime,
    menu::{IsMenuItem, Menu, MenuEvent, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

use crate::utils::storage;
use serde::Deserialize;
use std::fs;

// 定义需要的配置项
#[derive(Deserialize, Default, Debug, Clone)]
#[serde(rename_all = "camelCase")]
struct AppConfig {
    #[serde(default = "default_bool_false")]
    start_minimized: bool,
}

fn default_bool_false() -> bool {
    false
}

fn read_config(app_handle: &AppHandle) -> AppConfig {
    let config_path = storage::config_file(app_handle);

    if config_path.exists()
        && let Ok(content) = fs::read_to_string(config_path)
        && !content.trim().is_empty()
    {
        return serde_json::from_str::<AppConfig>(&content).unwrap_or_default();
    }
    AppConfig::default()
}

// 退出前先持久化窗口隐藏状态，保证下次启动时能按该状态恢复；
// 真正的退出流程由调用方负责，避免这里混入窗口关闭或应用退出逻辑。
fn prepare_window_state_for_exit(app_handle: &AppHandle) {
    let config = read_config(app_handle);
    if config.start_minimized {
        // 如果用户希望下次启动时最小化，则先隐藏所有窗口再退出
        let window = app_handle.get_webview_window("main").unwrap();
        if window.hide().is_err() {
            log::warn!("[tray] Failed to hide window");
        }
    }
}

// 定义一个类型别名，方便处理事件 payload
pub type TrayMenuItemsPayload = HashMap<String, String>;

/// 更新托盘菜单：接收一个 `HashMap`，用 ID 和标题重建菜单项
pub fn update_tray_menu_items<R: Runtime>(
    app: &AppHandle<R>,
    mut new_items: TrayMenuItemsPayload,
) -> tauri::Result<()> {
    let tray = app.tray_by_id("main_tray").unwrap();

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let title = new_items.remove("title").unwrap_or_default();

    #[cfg(target_os = "macos")]
    let _ = new_items.remove("title");

    // 直接用栈上的 MenuItem<R>
    let mut menu_items = Vec::with_capacity(new_items.len());

    for (id, text) in new_items {
        let item = MenuItem::with_id(app, id, text, true, None::<&str>)?;
        menu_items.push(item);
    }

    // 构造 &[&dyn IsMenuItem] 切片
    let item_refs: Vec<&dyn IsMenuItem<R>> =
        menu_items.iter().map(|i| i as &dyn IsMenuItem<R>).collect();

    let new_menu = Menu::with_items(app, &item_refs)?;
    tray.set_menu(Some(new_menu))?;

    #[cfg(target_os = "windows")]
    tray.set_tooltip(Some(title))?;

    #[cfg(target_os = "linux")]
    tray.set_title(Some(title))?;

    Ok(())
}

/// 创建系统托盘
pub fn create(app: &mut tauri::App) -> tauri::Result<()> {
    let menu = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    TrayIconBuilder::with_id("main_tray")
        .tooltip("Navix")
        .icon(app.default_window_icon().unwrap().clone())
        .menu(&Menu::with_items(app, &[&menu])?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray: &TrayIcon, event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    if window
                        .is_minimized()
                        .expect("Failed to get window minimized state")
                    {
                        window.unminimize().expect("Failed to unminimize window");
                    }
                    window.show().expect("Failed to show window");
                    window.set_focus().expect("Failed to focus window");
                }
            }
        })
        .on_menu_event(|app: &tauri::AppHandle, event: MenuEvent| {
            if event.id.as_ref() == "quit" {
                log::info!("[app] Quit requested");
                prepare_window_state_for_exit(app);
                if let Some(window) = app.get_webview_window("main")
                    && window.close().is_err()
                {
                    log::warn!("[tray] Failed to exit application");
                }
                app.exit(0);
            }
        })
        .build(app)?;

    Ok(())
}

pub fn listener(app: &mut tauri::App) {
    // 监听前端发来的事件
    let app_handle = app.handle().clone();
    app.listen(
        "update-tray-menu",
        move |event| match serde_json::from_str::<TrayMenuItemsPayload>(event.payload()) {
            Ok(payload) => {
                if update_tray_menu_items(&app_handle, payload).is_err() {
                    log::warn!("[tray] Failed to update tray menu");
                }
            }
            Err(_) => {
                log::warn!("[tray] Ignored invalid menu data");
            }
        },
    );
}
