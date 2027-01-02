import { defineConfig, devices } from "@playwright/test";

const browser = process.env.E2E_BROWSER ?? "chromium";
if (browser !== "chromium" && browser !== "firefox" && browser !== "webkit") {
  throw new Error(`Unknown E2E_BROWSER: ${browser}`);
}
const device = { chromium: "Desktop Chrome", firefox: "Desktop Firefox", webkit: "Desktop Safari" }[browser];
const egl = process.env.WEBKIT_EGL_VENDOR;
if (browser === "webkit" && egl) {
  process.env.__EGL_VENDOR_LIBRARY_FILENAMES = egl;
  process.env.LIBGL_ALWAYS_SOFTWARE = "1";
}

const webgpu = process.env.WEBGPU === "1";
const baseURL = process.env.DEMO_WORKER === "1"
  ? process.env.DEMO_WORKER_URL ?? "http://127.0.0.1:8787"
  : process.env.PLAYWRIGHT_BASE_URL ?? "http://127.0.0.1:8080";

export default defineConfig({
  testDir: "./e2e",
  globalSetup: process.env.DEMO_WORKER === "1" ? undefined : "./e2e/readiness.ts",
  outputDir: "./build/playwright/test-results",
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: 0,
  workers: 1,
  timeout: 90_000,
  expect: { timeout: 15_000 },
  reporter: [
    ["line"],
    ["html", { open: "never", outputFolder: "./build/playwright/report" }],
  ],
  use: {
    ...devices[device],
    browserName: browser,
    baseURL,
    viewport: { width: 1440, height: 940 },
    channel: browser === "chromium" ? "chromium" : undefined,
    launchOptions: browser === "chromium" ? {
      args: [
        "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
        ...(webgpu ? ["--enable-unsafe-webgpu", "--use-webgpu-adapter=swiftshader"] : []),
      ],
    } : undefined,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "retain-on-failure",
  },
});
