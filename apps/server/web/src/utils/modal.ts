import type { MouseEvent } from "react";

/** 防止点击遮罩时焦点离开弹窗，保留弹窗内控件的默认交互。 */
export function keepModalFocus(event: MouseEvent<HTMLDivElement>) {
  if (event.target === event.currentTarget) event.preventDefault();
}
