import { AxeBuilder } from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

test("the splash uses the saved theme before Wasm starts", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("demo-theme", "dark"));
  await page.route(/\.wasm(?:\?|$)/, route => route.abort());
  await page.goto("/tools");
  await expect(page.locator("#splash")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
});

for (const path of ["/", "/triangle", "/linked", "/tools", "/renderers", "/appearance", "/playground"]) {
  for (const theme of ["light", "dark"]) {
    test(`accessibility: ${path} (${theme})`, async ({ page }, testInfo) => {
      // Exercise the saved preference independently of the OS color scheme.
      await page.addInitScript(value => localStorage.setItem("demo-theme", value), theme);
      await page.goto(path);
      // WASM and WebGL startup can outlast the assertion timeout on CI.
      await page.locator("[data-demo-hydrated=true]").waitFor({ timeout: 45_000 });
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      await expect(page.locator("main canvas").first()).toBeVisible();
      await expect(page.getByRole("navigation", { name: "Demo navigation" })).toBeVisible();
      // Check the theme tokens before scanning the page.
      await page.waitForFunction(() =>
        getComputedStyle(document.documentElement).getPropertyValue("--color-base-100").trim() !== ""
      );
      // Avoid measuring button contrast midway through the saved theme transition.
      await page.waitForFunction(() =>
        !document.getAnimations().some(animation => animation instanceof CSSTransition)
      );

      const { violations } = await new AxeBuilder({ page }).analyze();
      if (violations.length) {
        await testInfo.attach("axe", {
          body: JSON.stringify(violations, null, 2),
          contentType: "application/json",
        });
      }
      expect(violations.map(({ id, nodes }) => ({
        id, targets: nodes.map(node => node.target),
      }))).toEqual([]);
    });
  }
}
