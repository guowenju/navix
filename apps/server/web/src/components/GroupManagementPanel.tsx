import { useEffect, useRef, useState } from "react";
import {
  DndContext,
  KeyboardSensor,
  PointerSensor,
  closestCenter,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import {
  SortableContext,
  arrayMove,
  sortableKeyboardCoordinates,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  IoArrowDownOutline,
  IoArrowUpOutline,
  IoLockClosedOutline,
  IoReorderThreeOutline,
} from "react-icons/io5";
import { useNavigate } from "react-router-dom";
import { ApiRequestError, apiFetch, isAuthError } from "../api";
import { clearUserAccessToken, getUserAccessToken } from "../auth/tokenStore";
import { useI18n } from "../i18n/useI18n";
import type { GroupMetadata } from "../types/launchpad";
import styles from "./GroupManagementPanel.module.css";
import GroupDeleteDialog from "./GroupDeleteDialog";

/** 分组管理视图的数据、请求状态与提交成功回调。 */
interface Props {
  groups: GroupMetadata[];
  tokens: Record<string, string>;
  onClose: () => void;
  onBusyChange: (busy: boolean) => void;
  onSaved: (group: GroupMetadata) => void;
  onDeleted: (uuid: string) => void;
  onReordered: (uuids: string[]) => void;
  onReload: () => Promise<boolean>;
  onUnlock: (uuid: string, password: string) => Promise<GroupMetadata>;
}

type View = "list" | "form" | "delete" | "unlock";

/** 可排序分组行，拖动手柄与普通操作按钮分离。 */
function GroupRow({
  group,
  sorting,
  busy,
  index,
  total,
  onEdit,
  onDelete,
  onMove,
}: {
  group: GroupMetadata;
  sorting: boolean;
  busy: boolean;
  index: number;
  total: number;
  onEdit: () => void;
  onDelete: () => void;
  onMove: (offset: number) => void;
}) {
  const { t } = useI18n();
  const {
    attributes,
    listeners,
    setNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({ id: group.uuid, disabled: !sorting || busy });
  return (
    <li
      ref={setNodeRef}
      className={styles.row}
      data-ui="group-manager-row"
      data-group-uuid={group.uuid}
      data-dragging={isDragging}
      style={{ transform: CSS.Transform.toString(transform), transition }}
    >
      {sorting ? (
        <button
          type="button"
          className={styles.iconButton}
          data-ui="group-manager-drag"
          disabled={busy}
          {...attributes}
          {...listeners}
        >
          <IoReorderThreeOutline />
        </button>
      ) : null}
      <div className={styles.identity}>
        <strong>{group.name}</strong>
        {group.is_locked ? (
          <span className={styles.lock}>
            <IoLockClosedOutline aria-hidden="true" />
            {t("groups.locked")}
          </span>
        ) : null}
        {group.description ? <p>{group.description}</p> : null}
      </div>
      <div className={styles.rowActions}>
        {sorting ? (
          <>
            <button
              type="button"
              className={styles.iconButton}
              data-ui="group-manager-up"
              disabled={busy || index === 0}
              onClick={() => onMove(-1)}
            >
              <IoArrowUpOutline />
            </button>
            <button
              type="button"
              className={styles.iconButton}
              data-ui="group-manager-down"
              disabled={busy || index === total - 1}
              onClick={() => onMove(1)}
            >
              <IoArrowDownOutline />
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              data-ui="group-manager-edit"
              disabled={busy}
              onClick={onEdit}
            >
              {t("common.edit")}
            </button>
            <button
              type="button"
              className={styles.danger}
              data-ui="group-manager-delete"
              disabled={busy}
              onClick={onDelete}
            >
              {t("common.delete")}
            </button>
          </>
        )}
      </div>
    </li>
  );
}

/** 设置中的分组管理子模块，编辑和解锁在模块内完成，删除使用独立确认弹窗。 */
export default function GroupManagementPanel({
  groups,
  tokens,
  onClose,
  onBusyChange,
  onSaved,
  onDeleted,
  onReordered,
  onReload,
  onUnlock,
}: Props) {
  const { t } = useI18n();
  const navigate = useNavigate();
  const [view, setView] = useState<View>("list");
  const [selected, setSelected] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [password, setPassword] = useState("");
  const [resumeView, setResumeView] = useState<"form" | "delete">("form");
  const [preserveDraft, setPreserveDraft] = useState(false);
  const [draftOrder, setDraftOrder] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reloadRequired, setReloadRequired] = useState(false);
  const dialogRef = useRef<HTMLDivElement>(null);
  const busyRef = useRef(false);
  const draggingRef = useRef(false);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 8 } }),
    useSensor(KeyboardSensor, {
      coordinateGetter: sortableKeyboardCoordinates,
    }),
  );
  const group = groups.find((item) => item.uuid === selected);

  /** 取消当前草稿或返回列表；请求中不允许退出。 */
  const cancel = () => {
    if (busyRef.current) return;
    if (view !== "list") {
      setView("list");
      setError(null);
      setReloadRequired(false);
    } else if (draftOrder) {
      setDraftOrder(null);
      setError(null);
      setReloadRequired(false);
    } else onClose();
  };
  const previousViewRef = useRef(view);
  useEffect(() => {
    const previous = previousViewRef.current;
    previousViewRef.current = view;
    if (view === "delete" || (previous === "delete" && view === "list")) return;
    const frame = window.requestAnimationFrame(() => {
      dialogRef.current
        ?.querySelector<HTMLElement>("[data-autofocus]:not(:disabled)")
        ?.focus();
    });
    return () => window.cancelAnimationFrame(frame);
  }, [view]);

  /** 所有写操作共用防重复提交、鉴权失败和错误恢复流程。 */
  const perform = async (operation: () => Promise<void>) => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    onBusyChange(true);
    setError(null);
    dialogRef.current?.focus();
    try {
      await operation();
    } catch (err) {
      if (isAuthError(err)) {
        clearUserAccessToken();
        void navigate("/login");
        return;
      }
      if (
        err instanceof ApiRequestError &&
        err.httpStatus === 403 &&
        selected &&
        (view === "form" || view === "delete")
      ) {
        setResumeView(view);
        setPreserveDraft(true);
        setPassword("");
        setView("unlock");
        setError("groups.unlockAgain");
      } else if (
        err instanceof ApiRequestError &&
        err.message === "Group name already exists"
      )
        setError("groups.duplicate");
      else if (
        err instanceof ApiRequestError &&
        (err.httpStatus === 404 || (draftOrder && err.httpStatus === 400))
      ) {
        setError("groups.stale");
        setReloadRequired(true);
      } else
        setError(view === "unlock" ? "groups.unlockFailed" : "groups.failed");
    } finally {
      busyRef.current = false;
      setBusy(false);
      onBusyChange(false);
    }
  };

  /** 构造登录请求头，管理凭据只用于当前选中的分组。 */
  const headers = (): Record<string, string> => {
    const token = getUserAccessToken();
    if (!token) {
      clearUserAccessToken();
      void navigate("/login");
      throw new Error("Missing access token");
    }
    return {
      Authorization: "Bearer " + token,
      "Content-Type": "application/json",
      ...(selected && tokens[selected]
        ? { "X-Launchpad-Management-Token": tokens[selected] }
        : {}),
    };
  };

  /** 开始编辑或删除，锁定分组先切换至解锁视图。 */
  const begin = (item: GroupMetadata, next: "form" | "delete") => {
    setSelected(item.uuid);
    setName(item.name);
    setDescription(item.description ?? "");
    setError(null);
    setReloadRequired(false);
    setPreserveDraft(false);
    if (item.is_locked && !tokens[item.uuid]) {
      setResumeView(next);
      setPassword("");
      setView("unlock");
    } else setView(next);
  };

  /** 校验名称后提交新增或编辑，成功结果由导航页增量合并。 */
  const save = () => {
    if (!name.trim()) {
      setError("groups.nameRequired");
      return;
    }
    if (
      groups.some((item) => item.uuid !== selected && item.name === name.trim())
    ) {
      setError("groups.duplicate");
      return;
    }
    void perform(async () => {
      const response = await apiFetch<GroupMetadata>(
        selected
          ? "/api/v1/launchpad/groups/" + encodeURIComponent(selected)
          : "/api/v1/launchpad/groups",
        {
          method: selected ? "PUT" : "POST",
          headers: headers(),
          body: JSON.stringify({
            name: name.trim(),
            description: description.trim() || null,
          }),
        },
      );
      if (!response.data) throw new Error("Missing group metadata");
      onSaved(response.data);
      setView("list");
    });
  };

  /** 根据目标索引调整本地排序草稿，不提前修改导航页面。 */
  const move = (uuid: string, target: number) => {
    if (busyRef.current) return;
    setDraftOrder((current) => {
      if (!current || target < 0 || target >= current.length) return current;
      return arrayMove(current, current.indexOf(uuid), target);
    });
  };

  const rows = draftOrder
    ? draftOrder
        .map((uuid) => groups.find((item) => item.uuid === uuid))
        .filter((item): item is GroupMetadata => !!item)
    : groups;
  const title =
    view === "list"
      ? t("groups.manage")
      : view === "unlock"
        ? t("groups.unlock")
        : view === "delete"
          ? t("groups.deleteTitle")
          : selected
            ? t("groups.editTitle")
            : t("groups.create");

  return (
    <section
      ref={dialogRef}
      className={styles.dialog}
      aria-label={t("groups.manage")}
      aria-busy={busy}
      tabIndex={-1}
      data-ui="group-manager-panel"
      data-view={view}
      data-sorting={Boolean(draftOrder)}
      onKeyDown={(event) => {
        if (event.key === "Escape" && !draggingRef.current) {
          event.preventDefault();
          event.stopPropagation();
          cancel();
        }
      }}
    >
      {view !== "list" && view !== "delete" ? (
        <header className={styles.header}>
          <h3>{title}</h3>
        </header>
      ) : null}
      {error && view !== "delete" ? (
        <p className={styles.error} role="alert" data-ui="group-manager-error">
          {t(error)}
        </p>
      ) : null}
      {reloadRequired && view !== "delete" ? (
        <button
          type="button"
          disabled={busy}
          data-ui="group-manager-reload"
          onClick={() =>
            void perform(async () => {
              if (!(await onReload())) throw new Error("Reload failed");
              setDraftOrder(null);
              setSelected(null);
              setView("list");
              setReloadRequired(false);
            })
          }
        >
          {t("groups.reload")}
        </button>
      ) : null}
      {view === "list" || view === "delete" ? (
        <>
          <div className={styles.toolbar}>
            <button
              type="button"
              data-autofocus
              data-ui="group-manager-add"
              disabled={busy || view === "delete" || Boolean(draftOrder)}
              onClick={() => {
                setSelected(null);
                setName("");
                setDescription("");
                setError(null);
                setView("form");
              }}
            >
              {t("groups.create")}
            </button>
            {!draftOrder ? (
              <button
                type="button"
                disabled={busy || groups.length < 2}
                data-ui="group-manager-sort"
                onClick={() => {
                  setDraftOrder(groups.map((item) => item.uuid));
                  setError(null);
                }}
              >
                {t("groups.sort")}
              </button>
            ) : null}
          </div>
          {!rows.length ? (
            <p data-ui="group-manager-empty">{t("groups.empty")}</p>
          ) : null}
          <DndContext
            sensors={sensors}
            collisionDetection={closestCenter}
            onDragStart={() => {
              draggingRef.current = true;
            }}
            onDragCancel={() => {
              draggingRef.current = false;
            }}
            onDragEnd={({ active, over }) => {
              draggingRef.current = false;
              if (over && draftOrder && active.id !== over.id)
                move(String(active.id), draftOrder.indexOf(String(over.id)));
            }}
          >
            <SortableContext
              items={rows.map((item) => item.uuid)}
              strategy={verticalListSortingStrategy}
            >
              <ul className={styles.list}>
                {rows.map((item, index) => (
                  <GroupRow
                    key={item.uuid}
                    group={{
                      ...item,
                      description:
                        item.is_locked && !tokens[item.uuid]
                          ? null
                          : item.description,
                    }}
                    sorting={Boolean(draftOrder)}
                    busy={busy}
                    index={index}
                    total={rows.length}
                    onEdit={() => begin(item, "form")}
                    onDelete={() => begin(item, "delete")}
                    onMove={(offset) => move(item.uuid, index + offset)}
                  />
                ))}
              </ul>
            </SortableContext>
          </DndContext>
          {draftOrder ? (
            <footer className={styles.actions}>
              <button
                type="button"
                disabled={busy}
                data-ui="group-manager-sort-cancel"
                onClick={cancel}
              >
                {t("common.cancel")}
              </button>
              <button
                type="button"
                className={styles.primary}
                disabled={busy || reloadRequired}
                data-ui="group-manager-sort-save"
                onClick={() =>
                  void perform(async () => {
                    await apiFetch("/api/v1/launchpad/groups/order", {
                      method: "PUT",
                      headers: headers(),
                      body: JSON.stringify({ group_uuids: draftOrder }),
                    });
                    onReordered(draftOrder);
                    setDraftOrder(null);
                  })
                }
              >
                {busy ? t("common.saving") : t("groups.saveOrder")}
              </button>
            </footer>
          ) : null}
        </>
      ) : view === "form" ? (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
        >
          <label className={styles.field}>
            {t("groups.name")}
            <input
              data-autofocus
              data-ui="group-manager-name"
              value={name}
              disabled={busy}
              onChange={(event) => setName(event.target.value)}
              aria-invalid={
                error === "groups.nameRequired" || error === "groups.duplicate"
              }
            />
          </label>
          <label className={styles.field}>
            {t("groups.description")}
            <textarea
              data-ui="group-manager-description"
              value={description}
              disabled={busy}
              rows={3}
              onChange={(event) => setDescription(event.target.value)}
            />
          </label>
          <footer className={styles.actions}>
            <button type="button" disabled={busy} onClick={cancel}>
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              className={styles.primary}
              disabled={busy || reloadRequired}
              data-ui="group-manager-save"
            >
              {busy ? t("common.saving") : t("common.save")}
            </button>
          </footer>
        </form>
      ) : (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void perform(async () => {
              if (!selected) return;
              const unlocked = await onUnlock(selected, password);
              if (!preserveDraft && resumeView === "form") {
                setName(unlocked.name);
                setDescription(unlocked.description ?? "");
              }
              setPassword("");
              setView(resumeView);
            });
          }}
        >
          <p className={styles.message}>
            {t("groups.unlockHint", { name: group?.name ?? name })}
          </p>
          <label className={styles.field}>
            {t("groups.password")}
            <input
              data-autofocus
              data-ui="group-manager-password"
              type="password"
              autoComplete="off"
              value={password}
              disabled={busy}
              onChange={(event) => setPassword(event.target.value)}
            />
          </label>
          <footer className={styles.actions}>
            <button type="button" disabled={busy} onClick={cancel}>
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              className={styles.primary}
              disabled={busy}
              data-ui="group-manager-unlock"
            >
              {t("groups.unlock")}
            </button>
          </footer>
        </form>
      )}
      {view === "delete" && selected ? (
        <GroupDeleteDialog
          uuid={selected}
          name={group?.name ?? name}
          busy={busy}
          error={error}
          reloadRequired={reloadRequired}
          onCancel={cancel}
          onReload={() =>
            void perform(async () => {
              if (!(await onReload())) throw new Error("Reload failed");
              setSelected(null);
              setView("list");
              setReloadRequired(false);
            })
          }
          onConfirm={() =>
            void perform(async () => {
              await apiFetch(
                "/api/v1/launchpad/groups/" + encodeURIComponent(selected),
                { method: "DELETE", headers: headers() },
              );
              onDeleted(selected);
              setSelected(null);
              setView("list");
            })
          }
        />
      ) : null}
    </section>
  );
}
