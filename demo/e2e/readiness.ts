import { expect, type FullConfig } from "@playwright/test";

// dx accepts connections before compiling the app. Wait for the app's HTML
// instead of treating its temporary loading page as a successful build.
export default async function ready(config: FullConfig) {
  if (process.env.DEMO_WORKER === "1") return;
  const { baseURL } = config.projects[0].use;
  if (!baseURL) throw new Error("Missing demo URL");
  await expect.poll(async () => {
    const response = await fetch(baseURL).catch(() => undefined);
    return response?.ok && (await response.text()).includes('id="main"');
  }, { message: `Waiting for dx to build ${baseURL}`, timeout: 600_000 }).toBe(true);
}
