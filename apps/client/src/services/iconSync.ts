import { join } from "@tauri-apps/api/path";
import { getIconsDir } from "@/utils/fs";
import { callTauri } from "./tauri";
import { runWithActiveSessionRetry } from "./authSession";

/**
 * 将指定的图标文件上传到服务器。
 * @param iconsToUpload - 需要上传的图标文件名数组。
 * @returns 重试后仍然失败的图标数量。
 * @description 此函数会遍历文件名列表，并为每个文件调用后端的 `upload_icon` Tauri 命令。
 * 上传前会复用统一会话状态；若命中 token 失效，会先 refresh 再重试当前文件。
 */
export async function uploadIcons(iconsToUpload: string[]): Promise<number> {
  const iconsDir = await getIconsDir();

  let failed = 0;
  for (const filename of iconsToUpload) {
    try {
      const filePath = await join(iconsDir, filename);
      await runWithActiveSessionRetry((activeUser) =>
        callTauri("upload_icon", {
          user: activeUser,
          filePath: filePath,
          fileName: filename,
        }),
      );
    } catch {
      failed++;
    }
  }
  return failed;
}

/**
 * 从服务器下载指定的图标文件。
 * @param iconsToDownload - 需要下载的图标文件名数组。
 * @returns 重试后仍然失败的图标数量。
 * @description 此函数会遍历文件名列表，并为每个文件调用后端的 `download_icon` Tauri 命令。
 * 下载前会复用统一会话状态；若命中 token 失效，会先 refresh 再重试当前文件。
 */
export async function downloadIcons(
  iconsToDownload: string[],
): Promise<number> {
  let failed = 0;
  for (const filename of iconsToDownload) {
    try {
      await runWithActiveSessionRetry((activeUser) =>
        callTauri("download_icon", {
          user: activeUser,
          fileName: filename,
        }),
      );
    } catch {
      failed++;
    }
  }
  return failed;
}
