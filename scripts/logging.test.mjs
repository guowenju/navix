/** 运行 node --experimental-strip-types --test scripts/logging.test.mjs。 */
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  cleanLogLine,
  createLogger,
  formatLogDuration,
} from "../packages/shared-ts/src/logging.ts";
import { createRequestTrace } from "../packages/shared-ts/src/requestTrace.ts";

test("控制字符不会产生新行，截断保留完整 UTF-8 字符", () => {
  const line = cleanLogLine("[app] a\r\n\x1b\u2028" + "站".repeat(3000));
  assert.ok(line.startsWith("[app] a    站"));
  assert.ok(line.endsWith("站…"));
  assert.ok(Buffer.byteLength(line) <= 4096);
  assert.equal(formatLogDuration(0.2), "<1ms");
  assert.equal(formatLogDuration(3200), "3.2s");
  assert.equal(formatLogDuration(3905000), "1h05m05s");
});
test("桌面消息没有重复前缀，输出异常与业务隔离", async () => {
  const lines = [];
  const logger = createLogger((level, line) => {
    lines.push([level, line]);
    throw new Error("sink unavailable");
  });
  logger.info("[app] Application started");
  assert.deepEqual(lines, [["info", "[app] Application started"]]);
  createLogger(() => Promise.reject(new Error("write failed"))).warn(
    "[app] Test",
  );
  await new Promise((resolve) => setImmediate(resolve));
});
test("保留自定义追踪头，后续请求继承响应标识并更新请求号", () => {
  const trace = createRequestTrace();
  const first = trace.withTraceHeaders({
    "x-trace-id": "custom",
    "x-request-id": "first",
  });
  assert.equal(first.get("x-trace-id"), "custom");
  assert.equal(first.get("x-request-id"), "first");
  trace.captureResponseContext(new Headers({ "x-trace-id": "server" }));
  const second = trace.withTraceHeaders();
  assert.equal(second.get("x-trace-id"), "server");
  assert.ok(second.get("x-request-id"));
  assert.notEqual(second.get("x-request-id"), "first");
});
