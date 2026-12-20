# Navix 运行日志

桌面端、服务端和 Web 使用单行 UTF-8 文本。默认级别为 INFO。时间采用本地 24 小时制，精确到秒。级别左对齐至 5 个字符，模块使用稳定的小写英文名称。

    2026-12-20 10:00:00 INFO  [database] Connection pool established
    2026-12-20 10:00:01 INFO  [server] Access URL: http://127.0.0.1:9990
    2026-12-20 10:00:05 WARN  [sync] Sync partially completed (failedIcons=2, duration=3.2s)

## 写入规则

- 掌握最终结果的层级用英文说明操作、结果和已知原因。补充字段使用小驼峰，耗时使用单调时钟，大小使用 IEC 单位。批量操作汇总数量，避免逐项输出。
- DEBUG 记录有限的排查信息。INFO 记录正常结果和恢复。WARN 记录可恢复故障、部分完成和降级。ERROR 用于关键能力不可用或数据损坏风险。
- 正常请求、轮询、分块和进度不逐次记录 INFO。连续故障按对象和原因去重，恢复时记录状态变化。性能指标独立采集。
- 所有级别都只允许安全字段。禁止拼接原始异常、用户信息、凭据、请求正文、完整 URL 和配置。输出端清理控制字符，单条上限为 4096 个 UTF-8 字节。
- 服务端启动时保留中文安全提示、实例文件路径、实例 UUID、监听地址和访问地址。数据库连接串和 TLS 密钥路径不输出。环境变量 RUST_LOG 可调整服务端级别，设置为 warn 会隐藏正常启动信息。

## 接入和验证

- `pnpm server:dev` 同时输出到控制台和 `target/navix-server/logs/navix-server.log`。重启后继续追加，单文件上限 10 MiB，保留最近 5 个归档（`.1` 最新）。发布构建仅输出到控制台。

- Rust 服务端使用 tracing，桌面宿主使用 log。正文从方括号模块名开始。共享格式化函数位于 packages/shared-rs/src/logging.rs。
- 两端 React 使用各自的 utils/logger.ts。浏览器由共享 TypeScript 入口生成前缀，桌面由 Tauri 统一输出至控制台、WebView 和日志文件。桌面文件按 10 MiB 轮转，保留最近 5 个归档。
- x-trace-id、x-request-id 和 API 的 trace_id 继续用于协议追踪。不要通过解析日志处理业务或计算指标。
- 运行 pnpm logging:check 检查日志入口和常见不安全参数，运行 cargo test --workspace 验证格式与桌面文件输出。静态检查无法替代动态字段审查。
