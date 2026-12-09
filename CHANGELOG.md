# Changelog

格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，并遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## [Unreleased]

## [0.5.1](https://github.com/guowenju/navix/compare/0.5.0...0.5.1) - 2026-12-09

### Changed

- 为 Web 端控制中心的「偏好设置」和「管理分组」菜单补齐图标，与其他菜单项保持一致。
- 更新前端构建与检查工具：Vite `8.4.2`、ESLint `10.16.0`、`eslint-plugin-react-refresh` `0.5.8` 和 `globals` `17.15.0`。
- 更新图标库 `@iconify/react` 至 `6.0.5`，Node.js 类型定义 `@types/node` 至 `24.19.4`。

## [0.5.0](https://github.com/guowenju/navix/compare/0.4.1...0.5.0) - 2026-12-04

### Added

- Web 端设置新增分组管理，支持新建、编辑、删除和调整顺序，锁定分组可在解锁后管理。

### Fixed

- 修复 Web 端删除站点时使用浏览器默认确认框的问题，改为与页面主题一致的确认弹窗，删除失败时可在弹窗内重试。

## [0.4.1](https://github.com/guowenju/navix/compare/0.4.0...0.4.1) - 2026-11-22

### Changed

- 将应用程序标识符更新为 `dev.vust.navix`。

### Fixed

- 修复 Web 端在页面下方锁定分组时，未设置分组锁密码的提示显示在页面顶部而不可见的问题。

## [0.4.0](https://github.com/guowenju/navix/compare/0.3.1...0.4.0) - 2026-09-19

### Added

- Web 端新增分组密码锁，可隐藏锁定分组中的站点信息，并在解锁后查看和管理分组内容。
- Web 端和桌面客户端新增分组折叠功能，并在当前设备上保存各用户的折叠偏好。

## [0.3.1](https://github.com/guowenju/navix/compare/0.3.0...0.3.1) - 2026-09-11

### Added

- Web 端登录页新增 GitHub 仓库入口，方便快速访问项目主页。

### Fixed

- 修复 Web 端刷新登录页时短暂显示导航页面骨架的问题。
- 修复 Web 端刷新登录页时表单标题短暂变为“加载中...”的问题。
- 修复 Web 端亮色主题刷新时首帧短暂使用暗色样式的问题。

## [0.3.0](https://github.com/guowenju/navix/compare/0.2.4...0.3.0) - 2026-09-01

### Added

- Web 端支持在指定分组中新增站点，并可在新增或编辑时上传、替换和恢复默认站点图标。
- Web 端支持在分组内通过鼠标、触屏或键盘拖动调整站点顺序，并同步到桌面客户端。

### Changed

- 延长登录会话的可续签期限，减少低频使用客户端时因长期未启动而需要重新登录的情况。

## [0.2.4](https://github.com/guowenju/navix/compare/0.2.3...0.2.4) - 2026-08-03

### Changed

- 允许在导航搜索框未聚焦时按 Esc 键清空搜索内容

## [0.2.3](https://github.com/guowenju/navix/compare/0.2.2...0.2.3) - 2026-07-12

### Changed

- 完善项目说明与桌面端、Web 端界面预览，并更新项目归属及仓库链接。

### Fixed

- 修复从 Web 端删除站点后，旧客户端同步可能将其恢复的问题，确保删除状态能够正确同步到各客户端。

## [0.2.2](https://github.com/guowenju/navix/compare/0.2.1...0.2.2) - 2026-06-16

### Changed

- 调整 Web 应用在仓库中的组织位置，使服务端内嵌网页资源、构建脚本和部署结构更一致。
- 收敛全栈 telemetry 日志体系，统一服务端、桌面端和网页端的结构化日志入口、事件命名、链路追踪和脱敏规则。
- 新增 telemetry 自动检查并接入常规校验流程，降低后续新增日志时出现不规范事件名或敏感信息泄露的风险。
- 补充中文 telemetry 日志规范文档，便于后续排障、审计和新增埋点时保持一致。

### Fixed

- 修复 Web 端 Launchpad 分组侧边栏在多屏场景下可能持续显示的问题；当鼠标移到左侧副屏、窗口失焦或页面隐藏时，侧边栏会自动收起。

## [0.2.1](https://github.com/guowenju/navix/compare/0.2.0...0.2.1) - 2026-05-17

### Changed

- 升级桌面端 Tauri 及相关依赖，更新 Rust 工具链至 1.95.0，并同步 Docker 基础镜像，提升构建与运行环境的维护性。
- 简化项目许可证配置，统一使用 MIT 许可证。
- 调整 Tauri 打包配置，补充发布者信息并清理不再需要的配置字段。

### Fixed

- 修复 Web 端控制中心账户页首次打开时不显示已保存账号的问题。
- 优化 Web 端登录页初始化阶段的错误提示，减少加载过程中的误导性报错。
- 清理 Rust 代码中多余的迭代器转换，确保 clippy 严格检查通过。

## [0.2.0](https://github.com/guowenju/navix/compare/0.1.0...0.2.0) - 2026-04-22

### Added

- Web 端 Launchpad 新增搜索能力，并支持使用内置搜索引擎发起检索，提升启动页内的内容查找与快速搜索体验。

### Changed

- 调整桌面端路由结构，移除 generouted 并重建路由组织，为后续跨平台客户端演进清理结构基础。
- 将桌面端工作区统一更名为 client，统一项目内客户端命名，便于后续多平台扩展。
- 补充 Apache-2.0 与 MIT 许可证文件，完善仓库分发与开源许可信息。

### Fixed

- 修复 Web 端 Launchpad 在构建场景下活动分组状态同步异常的问题，避免当前分组显示与实际状态不一致。
- 修复桌面端拖拽排序后 `sort_order` 未及时同步的问题，避免编辑后条目或分组跳回顶部。
- 修复桌面端退出过程中数据库路径相关错误日志，减少关闭应用时的误导性报错。
- 修复系统托盘图标错误提示文案，减少托盘异常时的误导信息。

## [0.1.0](https://github.com/guowenju/navix/compare/0.1.0-rc.2...0.1.0) - 2026-04-18

### Added

- Web 端控制中心支持删除已保存账号，便于清理不再使用的登录记录。

### Changed

- 重构 Web 端控制中心弹窗布局，优化信息组织与操作区域分布。
- 统一 frontend lint 与类型检查脚本的工作区调用方式，减少命令执行差异。

### Fixed

- 修复 Web 端退出登录后仍可能恢复陈旧会话的问题，避免重新进入无效登录状态。
- 修复 Web 端控制中心瞬时提示消息不会自动清理的问题，减少残留提示干扰。
- 禁用桌面端输入框的浏览器自动补全行为，提升桌面应用登录与编辑体验。
- 修复桌面端在元数据获取失败后，手动上传图标无法正常显示的问题。

## [0.1.0-rc.2](https://github.com/guowenju/navix/compare/0.1.0-rc.1...0.1.0-rc.2) - 2026-03-30

### Changed

- 优化 Web 端冷启动恢复登录状态时的过渡表现，减少页面切换带来的闪烁感。

## [0.1.0-rc.1](https://github.com/guowenju/navix/compare/0.1.0-alpha.2...0.1.0-rc.1) - 2026-03-30

### Fixed

- 修复 Web 端关闭浏览器后再次打开仍需重新登录的问题，现在会在会话有效期内自动恢复登录状态。

## [0.1.0-alpha.2](https://github.com/guowenju/navix/compare/0.1.0-alpha.1...0.1.0-alpha.2) - 2026-03-29

### Added

- 网页端导航卡片支持右键编辑和删除。

### Changed

- 优化 Web 端与桌面端的登录续签体验，减少使用过程中频繁重新登录。
- 将服务端 access token 有效期调整为 24 小时。
- 会话失效时自动清理不可用登录状态，减少切换到失效账号或停留在伪登录状态的情况。
- 禁用桌面端登录窗口的原生账号自动填充与历史用户名提示。
- 更新桌面端与网页端的应用图标及品牌视觉资源。

## [0.1.0-alpha.1](https://github.com/sfwwslm/navix/commits/0.1.0-alpha.1) - 2026-03-24

### Added

- 发布基于 Tauri、React 和本地 SQLite 的桌面客户端，提供导航面板、账户切换、应用设置与自动更新能力。
- 支持桌面端与 Navix 服务端进行版本校验、会话化同步和图标传输。
- 发布基于 Rust、Axum、SQLx 和 SQLite 的服务端，提供用户管理、登录鉴权、兼容性检查及同步会话能力。
- 服务端支持结构化日志、链路追踪字段和内嵌网页端静态资源分发。
- 提供 Docker 镜像构建与发布流程，支持通过 GitHub Release 发布多端资源。
