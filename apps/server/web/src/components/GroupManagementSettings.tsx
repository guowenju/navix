import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { apiFetch, isAuthError } from "../api";
import { clearUserAccessToken, getUserAccessToken } from "../auth/tokenStore";
import { useI18n } from "../i18n/useI18n";
import type {
  GroupManagementChange,
  GroupMetadata,
  LaunchpadGroup,
  LaunchpadUnlockResponse,
} from "../types/launchpad";
import GroupManagementPanel from "./GroupManagementPanel";

/** 设置子模块向应用外壳发布变更和请求状态的接口。 */
interface Props {
  onChange: (change: GroupManagementChange) => void;
  onBack: () => void;
  onBusyChange: (busy: boolean) => void;
}

/** 设置模块独立加载完整分组，向导航页发布提交成功的变更。 */
export default function GroupManagementSettings({
  onChange,
  onBack,
  onBusyChange,
}: Props) {
  const { t } = useI18n();
  const navigate = useNavigate();
  const [groups, setGroups] = useState<LaunchpadGroup[]>([]);
  const [tokens, setTokens] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);

  /** 重新加载服务端列表，丢弃旧解锁凭据。 */
  const load = useCallback(
    async (signal?: AbortSignal): Promise<boolean> => {
      try {
        const token = getUserAccessToken();
        if (!token) {
          clearUserAccessToken();
          void navigate("/login");
          return false;
        }
        const response = await apiFetch<LaunchpadGroup[]>("/api/v1/launchpad", {
          headers: { Authorization: "Bearer " + token },
          signal,
        });
        if (signal?.aborted) return false;
        setGroups(response.data ?? []);
        setTokens({});
        setFailed(false);
        return true;
      } catch (error) {
        if (signal?.aborted) return false;
        if (isAuthError(error)) {
          clearUserAccessToken();
          void navigate("/login");
        } else setFailed(true);
        return false;
      } finally {
        if (!signal?.aborted) setLoading(false);
      }
    },
    [navigate],
  );

  useEffect(() => {
    const controller = new AbortController();
    void Promise.resolve().then(() => {
      if (!controller.signal.aborted) return load(controller.signal);
    });
    return () => controller.abort();
  }, [load]);

  /** 合并字段时保留站点，新建分组同时补齐旧的空顺序。 */
  const saved = (group: GroupMetadata) => {
    setGroups((current) => {
      if (current.some((item) => item.uuid === group.uuid))
        return current.map((item) =>
          item.uuid === group.uuid ? { ...item, ...group } : item,
        );
      const unordered = current.filter((item) => item.sort_order == null);
      const start = (group.sort_order ?? 1) - unordered.length;
      return [
        ...current.map((item) =>
          item.sort_order == null
            ? {
                ...item,
                sort_order:
                  start +
                  unordered.findIndex((entry) => entry.uuid === item.uuid),
              }
            : item,
        ),
        { ...group, websites: [] },
      ];
    });
    onChange({ type: "saved", group });
  };

  if (loading)
    return <p data-ui="group-settings-loading">{t("common.loading")}</p>;
  if (failed)
    return (
      <div role="alert" data-ui="group-settings-error">
        {t("groups.failed")}{" "}
        <button type="button" onClick={() => void load()}>
          {t("groups.reload")}
        </button>
      </div>
    );

  return (
    <GroupManagementPanel
      groups={groups}
      tokens={tokens}
      onClose={onBack}
      onBusyChange={onBusyChange}
      onReload={() => load()}
      onSaved={saved}
      onDeleted={(uuid) => {
        setGroups((current) => current.filter((group) => group.uuid !== uuid));
        setTokens((current) => {
          const next = { ...current };
          delete next[uuid];
          return next;
        });
        onChange({ type: "deleted", uuid });
      }}
      onReordered={(uuids) => {
        setGroups((current) =>
          uuids.map((uuid, index) => ({
            ...current.find((group) => group.uuid === uuid)!,
            sort_order: index + 1,
          })),
        );
        onChange({ type: "reordered", uuids });
      }}
      onUnlock={async (uuid, password) => {
        const token = getUserAccessToken();
        if (!token) {
          clearUserAccessToken();
          void navigate("/login");
          throw new Error("Missing access token");
        }
        const response = await apiFetch<LaunchpadUnlockResponse>(
          "/api/v1/launchpad/groups/" + encodeURIComponent(uuid) + "/unlock",
          {
            method: "POST",
            headers: {
              Authorization: "Bearer " + token,
              "Content-Type": "application/json",
            },
            body: JSON.stringify({ password }),
          },
        );
        if (!response.data) throw new Error("Missing unlock result");
        const result = response.data;
        setGroups((current) =>
          current.map((group) => (group.uuid === uuid ? result.group : group)),
        );
        setTokens((current) => ({
          ...current,
          [uuid]: result.management_access_token,
        }));
        onChange({ type: "unlocked", result });
        return result.group;
      }}
    />
  );
}
