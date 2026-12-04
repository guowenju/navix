import { exists, mkdir } from "@tauri-apps/plugin-fs";
import { join } from "@tauri-apps/api/path";
import { invoke } from "@tauri-apps/api/core";
import { log } from "./logger";

/** Rust 返回的当前环境存储路径。 */
export interface StoragePaths {
  root: string;
  configFile: string;
  databaseFile: string;
}

/** 获取后端确定的路径，确保调试构建与前端模式不一致时仍使用同一份数据。 */
export async function getStoragePaths(): Promise<StoragePaths> {
  return await invoke<StoragePaths>("get_storage_paths");
}

/** 获取应用配置根目录：开发使用项目 target/navix，生产使用 ~/.vust/navix。 */
export async function getAppConfigDir(): Promise<string> {
  return (await getStoragePaths()).root;
}

/** 获取当前环境的应用图标目录。 */
export async function getIconsDir(): Promise<string> {
  return await join(await getAppConfigDir(), "icons");
}

/** 确保当前环境的数据根目录存在。 */
export async function ensureAppRootDirExists(): Promise<void> {
  const dir = await getAppConfigDir();
  if (!(await exists(dir))) {
    log.info(`Application root directory does not exist, creating: ${dir}`);
    await mkdir(dir, { recursive: true });
  }
}
