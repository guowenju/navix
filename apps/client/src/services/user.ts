import { join } from "@tauri-apps/api/path";
import { readDir, remove } from "@tauri-apps/plugin-fs";
import { log } from "@/utils/logger";
import { getIconsDir } from "@/utils/fs";
import {
  deleteUserWithDataRecord,
  getAllUsersRecord,
  getUsedIconNamesRecord,
  setUserLoginStatusRecord,
  updateUserServerAddressRecord,
  updateUsernameRecord,
} from "./database/commands/user";

/** 用户表的数据结构 */
export interface User {
  uuid: string;
  username: string;
  isLoggedIn: number;
  serverAddress?: string;
  serverInstanceUuid?: string;
  token?: string;
  refreshToken?: string;
}

export const ANONYMOUS_USER_UUID = "00000000-0000-0000-0000-000000000000";
export const ANONYMOUS_USER = "anonymous";

export async function updateUsername(
  uuid: string,
  newUsername: string,
): Promise<void> {
  await updateUsernameRecord(uuid, newUsername);
  log.info("[account] Username updated");
}

export async function setUserLoginStatus(
  uuid: string,
  isLoggedIn: boolean,
): Promise<void> {
  await setUserLoginStatusRecord(uuid, isLoggedIn);
}

export async function updateUserServerAddress(
  uuid: string,
  serverAddress: string,
): Promise<void> {
  await updateUserServerAddressRecord(uuid, serverAddress);
  log.info("[account] Server address updated");
}

export const getAllUsers = async (): Promise<User[]> => {
  try {
    return await getAllUsersRecord();
  } catch {
    log.warn("[account] Failed to load accounts");
    return [];
  }
};

export const getActiveUserFromStorage = (): User | null => {
  try {
    const item = window.localStorage.getItem("activeUser");
    if (!item) {
      return null;
    }

    const parsedUser: unknown = JSON.parse(item);
    if (
      parsedUser &&
      typeof parsedUser === "object" &&
      "uuid" in parsedUser &&
      typeof parsedUser.uuid === "string" &&
      "username" in parsedUser &&
      typeof parsedUser.username === "string" &&
      "isLoggedIn" in parsedUser &&
      typeof parsedUser.isLoggedIn === "number"
    ) {
      return parsedUser as User;
    }

    return null;
  } catch {
    log.warn("[account] Failed to restore active account");
    return null;
  }
};

export async function cleanupUnusedIcons(): Promise<number> {
  try {
    const usedIconNames = new Set(await getUsedIconNamesRecord());

    const iconsDir = await getIconsDir();
    let entries: Awaited<ReturnType<typeof readDir>>;
    try {
      entries = await readDir(iconsDir);
    } catch {
      log.warn("[account] Cannot read icon directory, skipping cleanup");
      return 0;
    }

    let removed = 0;
    for (const entry of entries) {
      if (!entry.name || entry.isDirectory) continue;
      if (!usedIconNames.has(entry.name)) {
        const fullPath = await join(iconsDir, entry.name);
        try {
          await remove(fullPath);
          removed += 1;
        } catch {
          log.debug("[account] Failed to delete unused icon");
        }
      }
    }

    return removed;
  } catch {
    log.warn("[account] Icon cleanup failed");
    return 0;
  }
}

export async function deleteUserWithData(userUuid: string): Promise<void> {
  if (userUuid === ANONYMOUS_USER_UUID) {
    throw new Error("匿名用户用于离线数据，无法删除。");
  }

  try {
    await deleteUserWithDataRecord(userUuid);
    log.info("[account] Account and local data deleted");
  } catch (error) {
    log.warn("[account] Failed to delete account");
    throw error instanceof Error ? error : new Error(String(error));
  }

  const removedIcons = await cleanupUnusedIcons();
  if (removedIcons > 0) {
    log.info("[account] Unused icons removed");
  }
}
