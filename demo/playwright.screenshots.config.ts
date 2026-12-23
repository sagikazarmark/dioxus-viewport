import { defineConfig } from "@playwright/test";
import gallery from "./playwright.config";

function viewportProject(name: string, width: number, height: number) {
  return {
    name,
    outputDir: `./build/screenshots/${width}x${height}`,
    use: { viewport: { width, height } },
  };
}

export default defineConfig({
  testDir: "./e2e",
  globalSetup: gallery.globalSetup,
  testMatch: "screenshots.ts",
  timeout: 180_000,
  workers: 1,
  use: {
    ...gallery.use,
    colorScheme: "light",
    contextOptions: { reducedMotion: "reduce" },
  },
  projects: [
    viewportProject("mobile", 390, 844),
    viewportProject("tablet", 768, 1024),
    viewportProject("desktop", 1440, 900),
  ],
});
