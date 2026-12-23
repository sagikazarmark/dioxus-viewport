import path from "node:path";
import { expect, test } from "@playwright/test";

test("capture every demo page", async ({ page }, testInfo) => {
  await page.goto("/");
  const nav = page.getByRole("navigation", { name: "Demo navigation" });
  await expect(nav).toBeVisible();
  const routes = await nav.locator("a[href]").evaluateAll((links: HTMLAnchorElement[]) =>
    links.map(link => link.pathname),
  );

  for (const route of new Set(["/", ...routes])) {
    await test.step(route, async () => {
      if (route !== "/") await page.goto(route);
      await page.waitForFunction(() => {
        const canvases = [...document.querySelectorAll("canvas")];
        return canvases.length && canvases.every(canvas =>
          canvas.width > 100 && canvas.height > 100 &&
          canvas.parentElement?.querySelector('line[x1="50"][y1="50"]'),
        );
      });
      await page.screenshot({
        path: path.join(testInfo.project.outputDir, `${route.slice(1) || "home"}.png`),
        animations: "disabled",
        fullPage: true,
      });
    });
  }
});
