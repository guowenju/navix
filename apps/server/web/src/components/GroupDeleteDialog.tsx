import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../i18n/useI18n";
import styles from "./GroupManagementPanel.module.css";

/** 删除确认弹窗的数据、请求状态和操作回调。 */
interface Props {
  uuid: string;
  name: string;
  busy: boolean;
  error: string | null;
  reloadRequired: boolean;
  onCancel: () => void;
  onConfirm: () => void;
  onReload: () => void;
}

/** 保留分组列表上下文的删除确认框，与站点删除采用相同视觉和交互。 */
export default function GroupDeleteDialog(props: Props) {
  const { t } = useI18n();
  const dialogRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const actionsRef = useRef(props);
  useEffect(() => {
    actionsRef.current = props;
  });

  useEffect(() => {
    const settings = document.querySelector<HTMLElement>(
      '[data-ui="control-center"]',
    );
    const panel = settings?.querySelector<HTMLElement>(
      '[data-ui="group-manager-panel"]',
    );
    const rows = Array.from(
      panel?.querySelectorAll<HTMLElement>('[data-ui="group-manager-row"]') ??
        [],
    );
    const index = rows.findIndex((row) => row.dataset.groupUuid === props.uuid);
    const trigger = rows[index]?.querySelector<HTMLElement>(
      '[data-ui="group-manager-delete"]',
    );
    const wasInert = settings?.inert ?? false;
    if (settings) settings.inert = true;
    cancelRef.current?.focus();

    /** 弹窗独立处理 Escape 和 Tab，避免关闭后方设置或把焦点移出确认框。 */
    const keydown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        if (!actionsRef.current.busy) actionsRef.current.onCancel();
      }
      if (event.key !== "Tab") return;
      event.preventDefault();
      event.stopImmediatePropagation();
      const buttons = Array.from(
        dialogRef.current?.querySelectorAll<HTMLButtonElement>(
          "button:not(:disabled)",
        ) ?? [],
      );
      if (!buttons.length) {
        dialogRef.current?.focus();
        return;
      }
      const active = buttons.findIndex(
        (button) => button === document.activeElement,
      );
      const next =
        active < 0
          ? event.shiftKey
            ? buttons.length - 1
            : 0
          : (active + (event.shiftKey ? -1 : 1) + buttons.length) %
            buttons.length;
      buttons[next].focus();
    };
    /** 后方设置被暂时禁用，外部焦点统一返回当前确认框。 */
    const focusin = (event: FocusEvent) => {
      if (
        event.target instanceof Node &&
        !dialogRef.current?.contains(event.target)
      ) {
        (actionsRef.current.busy
          ? dialogRef.current
          : cancelRef.current
        )?.focus();
      }
    };
    document.addEventListener("keydown", keydown, true);
    document.addEventListener("focusin", focusin, true);
    return () => {
      document.removeEventListener("keydown", keydown, true);
      document.removeEventListener("focusin", focusin, true);
      if (settings) settings.inert = wasInert;
      const remaining = panel?.querySelectorAll<HTMLElement>(
        '[data-ui="group-manager-row"]',
      );
      const fallback =
        remaining?.[
          Math.min(Math.max(index, 0), remaining.length - 1)
        ]?.querySelector<HTMLElement>('[data-ui="group-manager-delete"]') ??
        panel?.querySelector<HTMLElement>("[data-autofocus]");
      (trigger?.isConnected ? trigger : fallback)?.focus();
    };
  }, [props.uuid]);

  useEffect(() => {
    if (props.busy) dialogRef.current?.focus();
  }, [props.busy]);

  return createPortal(
    <div
      className={styles.deleteOverlay}
      data-ui="group-delete-overlay"
      onClick={(event) => {
        event.stopPropagation();
        if (event.target === event.currentTarget && !props.busy)
          props.onCancel();
      }}
    >
      <div
        ref={dialogRef}
        className={`${styles.dialog} ${styles.deleteDialog}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby="group-delete-title"
        aria-describedby="group-delete-description"
        aria-busy={props.busy}
        data-ui="group-delete-dialog"
        data-parent-dialog="control-center"
        tabIndex={-1}
      >
        <h2 id="group-delete-title">{t("groups.deleteTitle")}</h2>
        <p id="group-delete-description" className={styles.message}>
          {t("groups.deleteConfirm", { name: props.name })}
        </p>
        {props.error ? (
          <p
            className={styles.error}
            role="alert"
            data-ui="group-manager-error"
          >
            {t(props.error)}
          </p>
        ) : null}
        {props.reloadRequired ? (
          <button
            type="button"
            disabled={props.busy}
            data-ui="group-manager-reload"
            onClick={props.onReload}
          >
            {t("groups.reload")}
          </button>
        ) : null}
        <footer className={styles.actions}>
          <button
            ref={cancelRef}
            type="button"
            data-ui="group-manager-delete-cancel"
            disabled={props.busy}
            onClick={props.onCancel}
          >
            {t("common.cancel")}
          </button>
          <button
            type="button"
            className={styles.deleteConfirm}
            disabled={props.busy || props.reloadRequired}
            data-ui="group-manager-delete-confirm"
            onClick={props.onConfirm}
          >
            {props.busy ? t("common.deleting") : t("common.delete")}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
