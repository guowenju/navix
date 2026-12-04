import { test, expect } from "@playwright/test";
import { randomUUID } from "node:crypto";

const backend = process.env.NAVIX_E2E_REAL_URL;

/** 专用测试数据库上的真实 Web 操作和桌面同步协议烟测。 */
test("real backend: settings groups, locked writes, refresh and desktop sync roundtrip", async ({
  page,
  request,
}) => {
  test.skip(!backend, "Set NAVIX_E2E_REAL_URL to an isolated test server.");
  const base = backend!;
  const password = "test-only-password-123";
  const admin = "group_smoke_admin";
  await request.post(base + "/api/bootstrap/init", {
    data: { username: admin, password },
  });
  const adminLogin = await (
    await request.post(base + "/api/login", {
      data: { username: admin, password },
    })
  ).json();
  expect(adminLogin.access_token).toBeTruthy();
  const username = "groups_" + randomUUID().slice(0, 8);
  const created = await request.post(base + "/api/v1/admin/users", {
    headers: { Authorization: "Bearer " + adminLogin.access_token },
    data: { username, password },
  });
  expect(created.status()).toBe(201);
  const login = await (
    await request.post(base + "/api/login", { data: { username, password } })
  ).json();
  const token = login.access_token;
  const headers = { Authorization: "Bearer " + token };
  const claims = JSON.parse(
    Buffer.from(token.split(".")[1], "base64url").toString(),
  );
  await page.addInitScript((token) => {
    localStorage.setItem("navix.web.user_access_token", token);
    if (!localStorage.getItem("appLocale"))
      localStorage.setItem("appLocale", "zh-CN");
    if (!localStorage.getItem("appTheme"))
      localStorage.setItem("appTheme", "dark");
  }, token);
  const ui = (name: string) => page.locator('[data-ui="' + name + '"]');
  const row = (uuid: string) =>
    page.locator(
      '[data-ui="group-manager-row"][data-group-uuid="' + uuid + '"]',
    );
  const open = async () => {
    await ui("control-center-toggle").click();
    await ui("control-center-groups").click();
    await ui("group-manager-panel").waitFor();
  };
  await page.goto(base + "/launchpad");
  await expect(ui("launchpad-empty")).toBeVisible();
  await expect(ui("launchpad-create-first-group")).toHaveCount(0);
  await expect(ui("launchpad-manage-groups")).toHaveCount(0);
  await open();
  for (const name of ["Work", "Personal"]) {
    await ui("group-manager-add").click();
    await ui("group-manager-name").fill(name);
    await ui("group-manager-description").fill(name + " description");
    await ui("group-manager-save").click();
    await expect(ui("group-manager-panel")).toHaveAttribute(
      "data-view",
      "list",
    );
  }
  let navigation = await (
    await request.get(base + "/api/v1/launchpad", { headers })
  ).json();
  const work = navigation.data.find(
    (group: { name: string }) => group.name === "Work",
  );
  const personal = navigation.data.find(
    (group: { name: string }) => group.name === "Personal",
  );
  const siteResponse = await request.post(base + "/api/v1/launchpad/items", {
    headers,
    multipart: {
      payload: JSON.stringify({
        title: "Example",
        url: "https://example.com",
        group_uuid: work.uuid,
      }),
    },
  });
  expect(siteResponse.status()).toBe(201);
  await request.put(base + "/api/v1/launchpad/lock-password", {
    headers,
    data: { new_password: "lock-password" },
  });
  await request.put(base + "/api/v1/launchpad/groups/" + work.uuid + "/lock", {
    headers,
    data: { locked: true },
  });
  const denied = await request.put(
    base + "/api/v1/launchpad/groups/" + work.uuid,
    { headers, data: { name: "Must fail", description: null } },
  );
  expect(denied.status()).toBe(403);
  await page.reload();
  await open();
  await row(work.uuid).locator('[data-ui="group-manager-edit"]').click();
  await ui("group-manager-password").fill("lock-password");
  await ui("group-manager-unlock").click();
  await expect(ui("group-manager-description")).toHaveValue("Work description");
  await ui("group-manager-name").fill("Work edited");
  await ui("group-manager-save").click();
  await expect(row(work.uuid)).toContainText("Work edited");
  await ui("group-manager-sort").click();
  await row(personal.uuid).locator('[data-ui="group-manager-up"]').click();
  await ui("group-manager-sort-save").click();
  await expect(ui("group-manager-sort-save")).toHaveCount(0);
  navigation = await (
    await request.get(base + "/api/v1/launchpad", { headers })
  ).json();
  expect(navigation.data.map((group: { uuid: string }) => group.uuid)).toEqual([
    personal.uuid,
    work.uuid,
  ]);

  /** 通过桌面端现有 start/chunk/complete 协议完成一次同步。 */
  const sync = async (
    lastRev: number,
    chunks: Record<string, unknown[]> = {},
  ) => {
    const start = await (
      await request.post(base + "/api/v1/sync/start", {
        headers,
        data: { user_uuid: claims.sub, last_synced_rev: lastRev },
      })
    ).json();
    expect(start.success).toBe(true);
    const session = start.data.session_id;
    for (const [data_type, chunk_data] of Object.entries(chunks)) {
      const chunk = await (
        await request.post(base + "/api/v1/sync/chunk", {
          headers,
          data: {
            session_id: session,
            data_type,
            chunk_index: 0,
            total_chunks: 1,
            chunk_checksum: JSON.stringify(chunk_data),
            chunk_data,
          },
        })
      ).json();
      expect(chunk.success).toBe(true);
    }
    const complete = await (
      await request.post(base + "/api/v1/sync/complete", {
        headers,
        data: { session_id: session },
      })
    ).json();
    expect(complete.success).toBe(true);
    return complete.data;
  };
  const desktopBeforeDelete = await sync(0);
  const syncedWork = desktopBeforeDelete.sync_data.website_groups.find(
    (group: { uuid: string }) => group.uuid === work.uuid,
  );
  expect(syncedWork.name).toBe("Work edited");
  expect(
    desktopBeforeDelete.sync_data.website_groups.find(
      (group: { uuid: string }) => group.uuid === personal.uuid,
    ).sort_order,
  ).toBe(1);
  await page.screenshot({
    path: "node_modules/.cache/group-settings-dark.png",
    fullPage: true,
  });
  await row(work.uuid).locator('[data-ui="group-manager-delete"]').click();
  await ui("group-manager-delete-confirm").click();
  await expect(row(work.uuid)).toHaveCount(0);
  const offline = {
    ...desktopBeforeDelete.sync_data.websites[0],
    uuid: randomUUID(),
    title: "Offline new site",
    is_deleted: 0,
  };
  const desktopAfterDelete = await sync(
    desktopBeforeDelete.current_synced_rev,
    {
      WebsiteGroups: [syncedWork],
      Websites: [offline],
    },
  );
  expect(
    desktopAfterDelete.sync_data.website_groups.find(
      (group: { uuid: string }) => group.uuid === work.uuid,
    ).is_deleted,
  ).toBe(1);
  expect(
    desktopAfterDelete.sync_data.websites.find(
      (site: { uuid: string }) => site.uuid === offline.uuid,
    ).is_deleted,
  ).toBe(1);
  await ui("control-center-close-button").click();
  await page.reload();
  await open();
  await expect(row(work.uuid)).toHaveCount(0);
  await expect(row(personal.uuid)).toBeVisible();
  await page.setViewportSize({ width: 375, height: 812 });
  await page.evaluate(() => {
    localStorage.setItem("appLocale", "en-US");
    localStorage.setItem("appTheme", "light");
  });
  await page.reload();
  await open();
  await expect(ui("control-center-groups")).toHaveText("Manage groups");
  await page.screenshot({
    path: "node_modules/.cache/group-settings-light-mobile.png",
    fullPage: true,
  });
});
