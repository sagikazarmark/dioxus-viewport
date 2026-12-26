import { defineConfig, devices } from "@playwright/test";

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
    ...devices["Desktop Chrome"],
    baseURL,
    viewport: { width: 1440, height: 940 },
    channel: "chromium",
    launchOptions: {
      args: [
        "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
        ...(webgpu ? ["--enable-unsafe-webgpu", "--use-webgpu-adapter=swiftshader"] : []),
      ],
    },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "retain-on-failure",
  },
});
