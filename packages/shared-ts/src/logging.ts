/** 浏览器和桌面共用单行消息，桌面由宿主统一补齐时间和级别。 */
type Level = "debug" | "info" | "warn" | "error";
type Sink = (level: Level, message: string) => void | Promise<void>;

/** 只保留完整的 UTF-8 字符，防止外部数据换行或控制终端。 */
export function cleanLogLine(message: string) {
  const text = message.replace(/[\p{Cc}\u2028\u2029]/gu, " ");
  const bytes = new TextEncoder().encode(text);
  if (bytes.length <= 4096) return text;
  let end = 4093;
  while ((bytes[end] & 192) === 128) end--;
  return new TextDecoder().decode(bytes.subarray(0, end)) + "…";
}

/** 按本地时区生成与 Rust 相同的时间前缀。 */
function browserSink(level: Level, message: string) {
  const now = new Date();
  const time = new Date(now.getTime() - now.getTimezoneOffset() * 60000)
    .toISOString()
    .slice(0, 19)
    .replace("T", " ");
  console[level](
    cleanLogLine(time + " " + level.toUpperCase().padEnd(5) + " " + message),
  );
}

/** 输出失败时隔离插件或控制台异常，避免影响调用方。 */
export function createLogger(sink: Sink = browserSink) {
  function write(level: Level, message: string) {
    try {
      void Promise.resolve(sink(level, cleanLogLine(message))).catch(
        () => undefined,
      );
    } catch {
      /* 日志入口不能递归报告自身错误。 */
    }
  }
  return {
    debug: (message: string) => write("debug", message),
    info: (message: string) => write("info", message),
    warn: (message: string) => write("warn", message),
    error: (message: string) => write("error", message),
  };
}

/** 将 performance.now 的时间差转换为可读耗时。 */
export function formatLogDuration(ms: number) {
  if (ms < 1000) return ms > 0 && ms < 1 ? "<1ms" : Math.floor(ms) + "ms";
  if (ms < 60000) return Number((ms / 1000).toFixed(2)) + "s";
  const seconds = Math.floor(ms / 1000);
  const minutes = Math.floor(seconds / 60);
  return (
    (minutes >= 60
      ? Math.floor(minutes / 60) + "h" + String(minutes % 60).padStart(2, "0")
      : String(minutes)) +
    "m" +
    String(seconds % 60).padStart(2, "0") +
    "s"
  );
}
