import { defineConfig } from "@playwright/test";

/** 浏览器回归默认使用模拟接口，真实后端通过专用环境变量单独启用。 */
export default defineConfig({
  testDir: "./tests",
  outputDir: "./node_modules/.cache/playwright-results",
  fullyParallel: true,
  timeout: 30_000,
  use: {
    baseURL: "http://127.0.0.1:5185",
    trace: "retain-on-failure",
    launchOptions: process.env.PLAYWRIGHT_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHANNEL }
      : {},
  },
  webServer: {
    command: "pnpm dev --host 127.0.0.1 --port 5185 --strictPort",
    url: "http://127.0.0.1:5185",
    reuseExistingServer: !process.env.CI,
  },
});
