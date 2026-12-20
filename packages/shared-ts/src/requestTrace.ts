/** 请求追踪与日志展示分离，保留原有请求头和响应继承规则。 */
/** 优先使用浏览器 UUID，兼容缺少该接口的运行环境。 */
export const createTraceId = () => {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID().replace(/-/g, "");
  }
  return `${Date.now().toString(16)}${Math.random().toString(16).slice(2, 10)}`;
};

/** 为每个 API 客户端隔离服务端返回的追踪标识。 */
export function createRequestTrace() {
  let traceId: string | undefined;
  return {
    /** 保留调用方显式传入的标识。 */
    withTraceHeaders(headers?: HeadersInit) {
      const next = new Headers(headers);
      if (!next.has("x-trace-id"))
        next.set("x-trace-id", traceId ?? createTraceId());
      if (!next.has("x-request-id")) next.set("x-request-id", createTraceId());
      return next;
    },
    /** 后续请求沿用服务端确认的追踪标识。 */
    captureResponseContext(headers?: Headers | null) {
      const id = headers?.get("x-trace-id")?.trim();
      if (id) traceId = id;
    },
  };
}
