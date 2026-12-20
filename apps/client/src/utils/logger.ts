import * as tauriLog from "@tauri-apps/plugin-log";
import { createLogger } from "@navix/shared-ts";
/** 提取供业务和界面使用的异常文本，禁止直接写入日志。 */
export function toErrorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }

  if (typeof error === "string") {
    return error;
  }

  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}

/** 宿主负责前缀、文件轮转和多端输出。 */
export const log = createLogger((level, message) => tauriLog[level](message));
