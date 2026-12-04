//! 统一管理桌面端的环境目录，开发数据固定存储在仓库的 target/navix 下。

use crate::types::{APP_CONFIG_DIR, APP_CONFIG_FILE, HOME_VUST_DIR};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

/// 获取编译时确定的仓库开发数据目录，与工作目录和 Cargo 输出目录无关。
pub fn development_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("Client must be located at apps/client/src-tauri in the repository")
        .join("target")
        .join("navix")
}

/// 按构建环境解析根目录，不依赖进程启动时的工作目录。
fn storage_root(home: &Path, development: bool) -> PathBuf {
    if development {
        development_root()
    } else {
        home.join(HOME_VUST_DIR).join(APP_CONFIG_DIR)
    }
}

/// 获取当前环境的数据根目录。
pub fn root_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    storage_root(
        &app.path()
            .home_dir()
            .expect("Failed to get user home directory"),
        cfg!(debug_assertions),
    )
}

/// 获取当前环境的配置文件路径，供前端和托盘共同使用。
pub fn config_file<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    root_dir(app).join(APP_CONFIG_FILE)
}

/// 返回前端使用的持久化路径，避免前后端分别判断环境。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoragePaths {
    root: PathBuf,
    config_file: PathBuf,
    database_file: PathBuf,
}

/// 获取当前实例实际使用的存储路径。
#[tauri::command]
pub fn get_storage_paths(app: AppHandle) -> StoragePaths {
    StoragePaths {
        root: root_dir(&app),
        config_file: config_file(&app),
        database_file: crate::modules::db::database_file_path_from_handle(&app),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证开发目录与生产目录完全独立，且开发路径固定在仓库内。
    #[test]
    fn development_and_production_roots_are_isolated() {
        let home = std::env::temp_dir().join("navix-storage-test-home");
        let development = storage_root(&home, true);
        let production = storage_root(&home, false);
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .unwrap();
        assert_eq!(development, repository.join("target/navix"));
        assert_eq!(production, home.join(".vust/navix"));
        assert!(development.is_absolute());
        assert!(!development.starts_with(&production));
        assert!(!production.starts_with(&development));
        assert_eq!(development, storage_root(&home.join("other-user"), true));
    }
}
