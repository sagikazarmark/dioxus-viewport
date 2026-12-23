import { defineConfig, devices } from "@playwright/test";

const webgpu = process.env.WEBGPU === "1";
const baseURL = process.env.DEMO_WORKER === "1"
  ? process.env.DEMO_WORKER_URL ?? "http://127.0.0.1:8787"
  : process.env.PLAYWRIGHT_BASE_URL ?? "http://127.0.0.1:8080";

export default defineConfig({
  testDir: "./e2e",
  globalSetup: "./e2e/readiness.ts",
  outputDir: "./build/playwright/test-results",
  workers: 1,
  retries: 0,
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
      args: webgpu
        ? ["--enable-unsafe-swiftshader", "--use-angle=vulkan", "--use-vulkan=swiftshader",
           "--enable-features=Vulkan", "--enable-unsafe-webgpu"]
        : ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
    },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "retain-on-failure",
  },
});
