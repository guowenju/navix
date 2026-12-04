/** 分组管理接口返回的元数据，不包含站点内容。 */
export interface GroupMetadata {
  uuid: string;
  name: string;
  description?: string | null;
  sort_order?: number | null;
  is_locked: boolean;
  password_required: boolean;
}

/** 导航站点，包含当前页面展示和编辑所需字段。 */
export interface LaunchpadWebsite {
  uuid: string;
  group_uuid: string;
  title: string;
  url: string;
  url_lan?: string | null;
  default_icon?: string | null;
  local_icon_path?: string | null;
  background_color?: string | null;
  description?: string | null;
  sort_order?: number | null;
}

/** 含当前会话可见站点的导航分组。 */
export interface LaunchpadGroup extends GroupMetadata {
  websites: LaunchpadWebsite[];
}

/** 密码解锁结果，图标与管理操作使用不同凭据。 */
export interface LaunchpadUnlockResponse {
  group: LaunchpadGroup;
  icon_access_token: string;
  management_access_token: string;
}

/** 设置中的分组变更通知，导航页按成功结果合并本地状态。 */
export type GroupManagementChange =
  | { type: "saved"; group: GroupMetadata }
  | { type: "deleted"; uuid: string }
  | { type: "reordered"; uuids: string[] }
  | { type: "unlocked"; result: LaunchpadUnlockResponse };
