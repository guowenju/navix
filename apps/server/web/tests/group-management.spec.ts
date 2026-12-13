import { test, expect, type Page } from "@playwright/test";

const ui = (page: Page, name: string) =>
  page.locator('[data-ui="' + name + '"]');
const row = (page: Page, uuid: string) =>
  page.locator('[data-ui="group-manager-row"][data-group-uuid="' + uuid + '"]');

/** 模拟分组后端以稳定覆盖失败、延迟、凭据过期和数据变更。 */
async function setup(page: Page, locale: string, theme: string, width: number) {
  await page.setViewportSize({ width, height: 900 });
  await page.addInitScript(
    ({ locale, theme }) => {
      localStorage.setItem(
        "navix.web.user_access_token",
        "e30.eyJzdWIiOiJ0ZXN0IiwidXNlcm5hbWUiOiJ0ZXN0Iiwicm9sZXMiOltdfQ.test",
      );
      localStorage.setItem("appLocale", locale);
      localStorage.setItem("appTheme", theme);
    },
    { locale, theme },
  );
  const groups = [
    {
      uuid: "a",
      name: "Alpha",
      description: "First",
      sort_order: 1,
      is_locked: false,
      password_required: true,
      websites: [
        {
          uuid: "site",
          group_uuid: "a",
          title: "Example",
          url: "https://example.com",
        },
      ],
    },
    {
      uuid: "b",
      name: "Beta",
      description: "",
      sort_order: 2,
      is_locked: false,
      password_required: true,
      websites: [],
    },
    {
      uuid: "locked",
      name: "Locked",
      description: "Secret description",
      sort_order: 3,
      is_locked: true,
      password_required: true,
      websites: [],
    },
  ];
  const state = {
    failNext: 0,
    pauseNext: false,
    release: () => {},
    writes: 0,
    orderWrites: 0,
    nativeDialogs: 0,
  };
  page.on("dialog", async (dialog) => {
    state.nativeDialogs++;
    await dialog.dismiss();
  });
  await page.route(
    (url) => url.pathname.startsWith("/api/"),
    async (route) => {
      const request = route.request(),
        path = new URL(request.url()).pathname;
      const method = request.method();
      const body = request.postDataJSON() ?? {};
      let data: unknown = null,
        status = 200,
        code = "OK";
      if (method !== "GET") {
        state.writes++;
        if (state.pauseNext) {
          state.pauseNext = false;
          await new Promise<void>((resolve) => {
            state.release = resolve;
          });
        }
        if (state.failNext) {
          status = state.failNext;
          state.failNext = 0;
        }
      }
      if (status === 200) {
        if (path === "/api/v1/welcome")
          data = { sub: "test", username: "test", roles: [] };
        else if (path === "/api/v1/launchpad")
          data = groups.map((group) => ({
            ...group,
            description: group.is_locked ? null : group.description,
            websites: group.is_locked ? [] : group.websites,
          }));
        else if (path.endsWith("/unlock")) {
          if (body.password !== "password") {
            status = 400;
            code = "AUTH.INVALID_PASSWORD";
          } else
            data = {
              group: groups.find(
                (group) => group.uuid === path.split("/").at(-2),
              ),
              icon_access_token: "icon",
              management_access_token: "management",
            };
        } else if (path.endsWith("/groups/order")) {
          state.orderWrites++;
          for (const [index, uuid] of body.group_uuids.entries())
            groups.find((group) => group.uuid === uuid)!.sort_order = index + 1;
          groups.sort((a, b) => a.sort_order - b.sort_order);
        } else if (path === "/api/v1/launchpad/groups") {
          const group = {
            uuid: "new",
            ...body,
            sort_order: groups.length + 1,
            is_locked: false,
            password_required: true,
            websites: [],
          };
          groups.push(group);
          const { websites: _sites, ...metadata } = group;
          data = metadata;
        } else if (path.startsWith("/api/v1/launchpad/groups/")) {
          const uuid = path.split("/").at(-1);
          const index = groups.findIndex((group) => group.uuid === uuid);
          if (index < 0) status = 404;
          else if (method === "DELETE") groups.splice(index, 1);
          else {
            Object.assign(groups[index], body);
            const { websites: _sites, ...metadata } = groups[index];
            data = metadata;
          }
        }
      }
      if (status === 403) code = "RESOURCE.FORBIDDEN";
      if (status === 401) code = "AUTH.TOKEN_INVALID";
      await route.fulfill({
        status,
        json: {
          success: status === 200,
          code,
          http_status: status,
          message: "test response",
          data,
        },
      });
    },
  );
  await page.goto("/launchpad");
  await ui(page, "control-center-toggle").click();
  await ui(page, "control-center-groups").click();
  await expect(ui(page, "group-manager-add")).toBeFocused();
  return state;
}

for (const [locale, theme, width] of [
  ["zh-CN", "dark", 1200],
  ["en-US", "light", 375],
] as const) {
  test.describe(locale + " / " + theme, () => {
    test("create, validate, edit metadata without losing sites, and restore focus", async ({
      page,
    }) => {
      const state = await setup(page, locale, theme, width);
      await ui(page, "group-manager-add").click();
      await ui(page, "group-manager-save").click();
      await expect(ui(page, "group-manager-error")).toBeVisible();
      expect(state.writes).toBe(0);
      await ui(page, "group-manager-name").fill("Alpha");
      await ui(page, "group-manager-save").click();
      expect(state.writes).toBe(0);
      await ui(page, "group-manager-name").fill("  Gamma  ");
      await ui(page, "group-manager-description").fill(" Description ");
      await ui(page, "control-center-backdrop").click({
        position: { x: 1, y: 1 },
      });
      await expect(ui(page, "group-manager-description")).toBeFocused();
      await expect(ui(page, "group-manager-name")).toHaveValue("  Gamma  ");
      await expect(ui(page, "group-manager-description")).toHaveValue(
        " Description ",
      );
      await ui(page, "group-manager-save").click();
      await expect(row(page, "new")).toContainText("Gamma");
      await row(page, "a").locator('[data-ui="group-manager-edit"]').click();
      await ui(page, "group-manager-name").fill("Alpha edited");
      await ui(page, "group-manager-save").click();
      await expect(row(page, "a")).toContainText("Alpha edited");
      await ui(page, "control-center-close-button").click();
      await expect(ui(page, "launchpad-site-card")).toHaveCount(1);
      await expect(ui(page, "control-center-toggle")).toBeFocused();
      expect(state.nativeDialogs).toBe(0);
    });

    test("pointer drag changes only the sorting draft until saved", async ({
      page,
    }) => {
      const state = await setup(page, locale, theme, width);
      await ui(page, "group-manager-sort").click();
      const source = await row(page, "a")
        .locator('[data-ui="group-manager-drag"]')
        .boundingBox();
      const target = await row(page, "b").boundingBox();
      expect(source).not.toBeNull();
      expect(target).not.toBeNull();
      const x = source!.x + source!.width / 2;
      const y = source!.y + source!.height / 2;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x, y + 12, { steps: 3 });
      await expect(row(page, "a")).toHaveAttribute("data-dragging", "true");
      await page.mouse.move(x, target!.y + target!.height / 2, { steps: 10 });
      await expect(page.locator('[id^="DndLiveRegion"]').last()).toContainText(
        "over droppable area b",
      );
      await page.mouse.up();
      await expect(ui(page, "group-manager-row").first()).toHaveAttribute(
        "data-group-uuid",
        "b",
      );
      await expect(ui(page, "launchpad-group-card").first()).toHaveAttribute(
        "data-group-uuid",
        "a",
      );
      expect(state.orderWrites).toBe(0);
      await page.keyboard.press("Escape");
      await expect(ui(page, "group-manager-row").first()).toHaveAttribute(
        "data-group-uuid",
        "a",
      );
    });

    test("sorting drafts cancel, keyboard reorder, failure retry and pending guard", async ({
      page,
    }) => {
      const state = await setup(page, locale, theme, width);
      await ui(page, "group-manager-sort").click();
      await row(page, "a").locator('[data-ui="group-manager-down"]').click();
      await expect(ui(page, "group-manager-row").first()).toHaveAttribute(
        "data-group-uuid",
        "b",
      );
      await expect(ui(page, "launchpad-group-card").first()).toHaveAttribute(
        "data-group-uuid",
        "a",
      );
      await ui(page, "group-manager-sort-cancel").click();
      await expect(ui(page, "group-manager-row").first()).toHaveAttribute(
        "data-group-uuid",
        "a",
      );
      expect(state.orderWrites).toBe(0);
      await ui(page, "group-manager-sort").click();
      const drag = row(page, "a").locator('[data-ui="group-manager-drag"]');
      await drag.focus();
      await page.keyboard.press("Space");
      await expect(row(page, "a")).toHaveAttribute("data-dragging", "true");
      // 拖动传感器在下一事件循环安装监听器并测量列表布局。
      await page.evaluate(
        () =>
          new Promise<void>((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
          ),
      );
      await page.keyboard.press("ArrowDown");
      await expect(page.locator('[id^="DndLiveRegion"]').last()).toContainText(
        "over droppable area b",
      );
      await page.keyboard.press("Space");
      await expect(row(page, "a")).toHaveAttribute("data-dragging", "false");
      await expect(ui(page, "group-manager-row").first()).toHaveAttribute(
        "data-group-uuid",
        "b",
      );
      state.failNext = 500;
      await ui(page, "group-manager-sort-save").click();
      await expect(ui(page, "group-manager-error")).toBeVisible();
      await expect(ui(page, "group-manager-row").first()).toHaveAttribute(
        "data-group-uuid",
        "b",
      );
      state.pauseNext = true;
      await ui(page, "group-manager-sort-save").click();
      await expect(ui(page, "group-manager-sort-save")).toBeDisabled();
      await page.keyboard.press("Escape");
      await ui(page, "control-center-backdrop").click({
        position: { x: 1, y: 1 },
      });
      await expect(ui(page, "group-manager-panel")).toBeVisible();
      expect(state.writes).toBe(2);
      state.release();
      await expect(ui(page, "group-manager-sort-save")).toHaveCount(0);
      await expect(ui(page, "launchpad-group-card").first()).toHaveAttribute(
        "data-group-uuid",
        "b",
      );
    });

    test("delete dialog keeps list context, traps focus, cancels and retries failures", async ({
      page,
    }) => {
      const state = await setup(page, locale, theme, width);
      const trigger = row(page, "a").locator(
        '[data-ui="group-manager-delete"]',
      );
      await trigger.click();
      const dialog = ui(page, "group-delete-dialog");
      await expect(dialog).toHaveAttribute("role", "dialog");
      await expect(dialog).toContainText("Alpha");
      await expect(ui(page, "group-manager-row")).toHaveCount(3);
      await expect(ui(page, "group-manager-delete-cancel")).toBeFocused();
      await expect(ui(page, "control-center")).toHaveJSProperty("inert", true);
      await page.keyboard.press("Shift+Tab");
      await expect(ui(page, "group-manager-delete-confirm")).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(ui(page, "group-manager-delete-cancel")).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(dialog).toHaveCount(0);
      await expect(trigger).toBeFocused();
      await expect(ui(page, "control-center")).toHaveAttribute(
        "data-section",
        "groups",
      );
      expect(state.writes).toBe(0);
      await trigger.click();
      await ui(page, "group-delete-overlay").click({
        position: { x: 1, y: 1 },
      });
      await expect(dialog).toBeVisible();
      await expect(ui(page, "group-manager-panel")).toBeVisible();
      await ui(page, "group-manager-delete-cancel").click();
      await expect(trigger).toBeFocused();
      await expect(dialog).toHaveCount(0);
      expect(state.writes).toBe(0);
      await trigger.click();
      state.failNext = 500;
      await ui(page, "group-manager-delete-confirm").click();
      await expect(dialog.locator('[role="alert"]')).toBeVisible();
      await expect(row(page, "a")).toHaveCount(1);
      await page.screenshot({
        path: "node_modules/.cache/group-delete-" + locale + ".png",
      });
      state.pauseNext = true;
      await ui(page, "group-manager-delete-confirm").click();
      await expect(ui(page, "group-manager-delete-cancel")).toBeDisabled();
      await expect(ui(page, "group-manager-delete-confirm")).toBeDisabled();
      await page.keyboard.press("Escape");
      await ui(page, "group-delete-overlay").click({
        position: { x: 1, y: 1 },
      });
      await ui(page, "group-manager-delete-confirm").evaluate(
        (button: HTMLButtonElement) => button.click(),
      );
      await expect(dialog).toBeVisible();
      expect(state.writes).toBe(2);
      state.release();
      await expect(dialog).toHaveCount(0);
      await expect(row(page, "a")).toHaveCount(0);
      await expect(
        row(page, "b").locator('[data-ui="group-manager-delete"]'),
      ).toBeFocused();
      await expect(ui(page, "control-center")).toHaveJSProperty("inert", false);
      expect(state.nativeDialogs).toBe(0);
    });

    test("locked edits require unlock, expired proof preserves draft, then delete clears state", async ({
      page,
    }) => {
      const state = await setup(page, locale, theme, width);
      await expect(row(page, "locked")).not.toContainText("Secret description");
      await row(page, "locked")
        .locator('[data-ui="group-manager-edit"]')
        .click();
      await ui(page, "group-manager-password").fill("wrong");
      await ui(page, "group-manager-unlock").click();
      await expect(ui(page, "group-manager-error")).toBeVisible();
      await ui(page, "group-manager-password").fill("password");
      await ui(page, "group-manager-unlock").click();
      await expect(ui(page, "group-manager-description")).toHaveValue(
        "Secret description",
      );
      await ui(page, "group-manager-name").fill("Edited locked");
      state.failNext = 403;
      await ui(page, "group-manager-save").click();
      await expect(ui(page, "group-manager-password")).toBeVisible();
      await ui(page, "group-manager-password").fill("password");
      await ui(page, "group-manager-unlock").click();
      await expect(ui(page, "group-manager-name")).toHaveValue("Edited locked");
      await ui(page, "group-manager-save").click();
      await expect(row(page, "locked")).toContainText("Edited locked");
      await row(page, "locked")
        .locator('[data-ui="group-manager-delete"]')
        .click();
      state.failNext = 403;
      await ui(page, "group-manager-delete-confirm").click();
      await expect(ui(page, "group-delete-dialog")).toHaveCount(0);
      await ui(page, "group-manager-password").fill("password");
      await ui(page, "group-manager-unlock").click();
      await expect(ui(page, "group-delete-dialog")).toBeVisible();
      await expect(ui(page, "group-manager-delete-cancel")).toBeFocused();
      await expect(ui(page, "group-manager-delete-confirm")).not.toBeFocused();
      await ui(page, "group-manager-delete-confirm").click();
      await expect(row(page, "locked")).toHaveCount(0);
      for (const uuid of ["a", "b"]) {
        await row(page, uuid)
          .locator('[data-ui="group-manager-delete"]')
          .click();
        await ui(page, "group-manager-delete-confirm").click();
        await expect(row(page, uuid)).toHaveCount(0);
      }
      await expect(ui(page, "group-manager-empty")).toBeVisible();
      await ui(page, "control-center-close-button").click();
      await expect(ui(page, "launchpad-site-card")).toHaveCount(0);
      await expect(ui(page, "launchpad-create-first-group")).toHaveCount(0);
      await expect(ui(page, "launchpad-manage-groups")).toHaveCount(0);
      await ui(page, "control-center-toggle").click();
      await ui(page, "control-center-groups").click();
      await ui(page, "group-manager-add").click();
      await expect(ui(page, "group-manager-name")).toBeFocused();
      expect(state.nativeDialogs).toBe(0);
    });

    test("stale order reloads, modal traps Tab, authentication failure redirects", async ({
      page,
    }) => {
      const state = await setup(page, locale, theme, width);
      await ui(page, "control-center-close-button").focus();
      await page.keyboard.press("Shift+Tab");
      await expect(
        row(page, "locked").locator('[data-ui="group-manager-delete"]'),
      ).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(ui(page, "control-center-close-button")).toBeFocused();
      await ui(page, "group-manager-sort").click();
      state.failNext = 400;
      await ui(page, "group-manager-sort-save").click();
      await expect(ui(page, "group-manager-reload")).toBeVisible();
      await ui(page, "group-manager-reload").click();
      await expect(ui(page, "group-manager-sort")).toBeVisible();
      await ui(page, "group-manager-add").click();
      await ui(page, "group-manager-name").fill("New group");
      state.failNext = 401;
      await ui(page, "group-manager-save").click();
      await expect(page).toHaveURL(/\/login$/);
    });
  });
}
