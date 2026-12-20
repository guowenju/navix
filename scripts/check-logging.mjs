import { readFileSync, readdirSync, statSync } from "node:fs";
import { extname, join, relative } from "node:path";

const root = process.cwd();
const failures = [];
const textExtensions = new Set([".rs", ".ts", ".tsx", ".js", ".mjs"]);
const ignoredDirs = new Set([
  ".git",
  "node_modules",
  "dist",
  "target",
  ".pnpm-store",
]);
const consoleAllowed = new Set([
  "apps/client/vite.config.ts",
  "packages/shared-ts/src/logging.ts",
]);
const directPluginLogAllowed = new Set([
  "apps/client/src/utils/logger.ts",
  "apps/client/src/components/layout/RootLayout.tsx",
]);

function rel(path) {
  return relative(root, path).replaceAll("\\", "/");
}

function fail(file, line, message) {
  failures.push(`${file}:${line} ${message}`);
}

function lineOf(text, index) {
  return text.slice(0, index).split(/\r?\n/u).length;
}

function walk(dir) {
  const entries = readdirSync(dir, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    if (entry.isDirectory()) {
      if (!ignoredDirs.has(entry.name)) {
        files.push(...walk(join(dir, entry.name)));
      }
      continue;
    }
    if (!entry.isFile()) continue;
    const path = join(dir, entry.name);
    if (textExtensions.has(extname(path))) {
      files.push(path);
    }
  }
  return files;
}

function checkNoConsole(file, text) {
  const name = rel(file);
  const isRuntimeSource =
    name.startsWith("apps/client/src/") ||
    name.startsWith("apps/server/web/src/") ||
    name.startsWith("packages/shared-ts/src/");
  if (!isRuntimeSource || consoleAllowed.has(name)) return;
  for (const match of text.matchAll(
    /\bconsole\.(?:log|debug|info|warn|error)\s*\(/gu,
  )) {
    fail(
      name,
      lineOf(text, match.index),
      "do not add console.* runtime logging; use shared logging helpers",
    );
  }
}

function checkNoDirectPluginLog(file, text) {
  const name = rel(file);
  if (!name.startsWith("apps/client/src/") || directPluginLogAllowed.has(name))
    return;
  if (text.includes("@tauri-apps/plugin-log")) {
    fail(
      name,
      1,
      "do not import @tauri-apps/plugin-log outside the logger adapter",
    );
  }
}

/** 检查直接日志调用，禁止裸异常、凭据及未经筛选的对象。 */
function checkMessages(file, text) {
  const name = rel(file);
  if (
    !/^(apps\/(client\/(src|src-tauri\/src)|server\/(web\/)?src)|packages\/shared-(rs|ts)\/src)\//u.test(
      name,
    )
  )
    return;
  const calls =
    /\b(?:log\.(?:debug|info|warn|error)|(?:debug|info|warn|error)!)\(\s*([^;]+?)\);/gu;
  for (const match of text.matchAll(calls)) {
    const message = match[1];
    if (!/^["\x60]\[[a-z]+\] /u.test(message))
      fail(
        name,
        lineOf(text, match.index),
        "use a static module and a readable message",
      );
    if (
      /(?:\b(?:password|api[_-]?key|token|authorization|cookie|secret|refresh_token)\s*[=:]|JSON\.stringify|\{:\?\}.*(?:err|user)|\b(?:password|authorization|cookie|token|secret|apiKey|error|err|username|email|db_url|file_name)\b\s*[,}.):])/iu.test(
        message,
      )
    )
      fail(name, lineOf(text, match.index), "unsafe log argument");
  }
}
for (const file of walk(root)) {
  if (!statSync(file).isFile()) continue;
  const text = readFileSync(file, "utf8");
  checkMessages(file, text);
  checkNoConsole(file, text);
  checkNoDirectPluginLog(file, text);
}

if (failures.length > 0) {
  console.error("Logging check failed:");
  for (const failure of failures) {
    console.error(`- ${failure}`);
  }
  process.exit(1);
}

console.log("Logging check passed.");
