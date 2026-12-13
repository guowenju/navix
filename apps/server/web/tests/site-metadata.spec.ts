import { test, expect } from "@playwright/test";

/** 使用可控响应覆盖双地址、部分结果、手动修改和取消请求。 */
test("site metadata preview, save and cancellation", async ({ page }) => {
  const ui = (name: string) =>
    page.locator('[data-ui="launchpad-' + name + '"]');
  await page.addInitScript(() => {
    localStorage.setItem(
      "navix.web.user_access_token",
      "e30.eyJzdWIiOiJ0ZXN0IiwidXNlcm5hbWUiOiJ0ZXN0Iiwicm9sZXMiOltdfQ.test",
    );
    localStorage.setItem("appLocale", "zh-CN");
  });
  const site = {
    uuid: "site",
    title: "Existing",
    url: "https://example.com",
    group_uuid: "a",
  };
  const icon = {
    filename: "favicon.svg",
    mime_type: "image/svg+xml",
    base64: Buffer.from(
      '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"></svg>',
    ).toString("base64"),
  };
  let saved = "";
  let release: () => void = () => {};
  const delayed = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route(
    (url) => url.pathname.startsWith("/api/"),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname;
      let data: unknown = null;
      let status = 200;
      if (path.endsWith("/welcome"))
        data = { sub: "test", username: "test", roles: [] };
      if (path.endsWith("/launchpad"))
        data = [
          { uuid: "a", name: "Alpha", websites: [site], is_locked: false },
        ];
      if (path.endsWith("/metadata")) {
        const { url } = request.postDataJSON();
        if (url === "https://example.com") data = { title: "Docs", icon };
        else if (url === "http://192.168.1.1")
          data = { title: "Router", icon: null };
        else if (url === "http://slow") {
          await delayed;
          data = { title: "Late", icon };
        } else if (url === "http://empty") data = { title: null, icon: null };
        else if (url === "http://icon") data = { title: null, icon };
        else status = 400;
      }
      if (path.endsWith("/items")) {
        saved = request.postDataBuffer()?.toString() ?? "";
        data = { ...site, uuid: "new", title: "Custom" };
      }
      await route.fulfill({
        status,
        json: {
          success: status === 200,
          code: "OK",
          http_status: status,
          message: "test",
          data,
        },
      });
    },
  );
  await page.goto("/launchpad");
  await ui("add-site").click();
  const title = ui("site-title-input");
  const primary = ui("site-fetch-url");
  const lan = ui("site-fetch-lan");
  const address = ui("site-lan-url-input");
  await expect(primary).toBeDisabled();
  await ui("site-url-input").fill(site.url);
  const editor = ui("site-editor");
  const preview = editor.locator('img[src^="blob:"]');
  const initialBounds = await editor.boundingBox();
  await primary.click();
  await expect(title).toHaveValue("Docs");
  await expect(preview).toBeVisible();
  await expect(ui("site-icon-file-name")).toHaveCount(0);
  expect(await editor.boundingBox()).toEqual(initialBounds);
  await address.fill("http://192.168.1.1");
  await lan.click();
  await expect(title).toHaveValue("Router");
  for (const url of ["http://empty", "http://failed"]) {
    await address.fill(url);
    await lan.click();
    await expect(ui("site-form-error")).toBeVisible();
    await expect(title).toHaveValue("Router");
    await expect(preview).toBeVisible();
  }
  await ui("site-icon-input").setInputFiles({
    name: "custom.svg",
    mimeType: "image/svg+xml",
    buffer: Buffer.from(icon.base64, "base64"),
  });
  await expect(ui("site-icon-file-name")).toHaveText("custom.svg");
  await ui("site-icon-reset").click();
  await expect(ui("site-icon-file-name")).toHaveCount(0);
  await address.fill("http://icon");
  await lan.click();
  await expect(preview).toBeVisible();
  await expect(ui("site-icon-file-name")).toHaveCount(0);
  await expect(title).toHaveValue("Router");
  await title.fill("Custom");
  await ui("site-modal-overlay").click({ position: { x: 1, y: 1 } });
  await expect(title).toBeFocused();
  await expect(title).toHaveValue("Custom");
  await expect(preview).toBeVisible();
  await ui("site-submit").click();
  await expect(ui("site-editor")).toHaveCount(0);
  expect(saved).toContain('"icon_source":"auto_fetched"');
  expect(saved).toContain('filename="favicon.svg"');
  await ui("site-card")
    .filter({ hasText: "Existing" })
    .click({ button: "right" });
  await ui("context-edit").click();
  await address.fill("http://slow");
  await ui("site-modal-overlay").click({ position: { x: 1, y: 1 } });
  await expect(address).toHaveValue("http://slow");
  const started = page.waitForRequest("**/launchpad/metadata");
  await lan.click();
  await started;
  await expect(ui("site-submit")).toBeDisabled();
  await expect(primary).toBeDisabled();
  await page.keyboard.press("Escape");
  await ui("add-site").click();
  release();
  await expect(title).toHaveValue("");
  await expect(ui("site-icon-file-name")).toHaveCount(0);
});
