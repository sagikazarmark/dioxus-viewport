import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "dioxus-viewport-demo",
    compatibilityDate: "2026-12-23",
    workersDev: true,
    previewUrls: true,
    observability: {
      enabled: true,
    },
    domains: ["dioxus-viewport-demo.dioxus.cc"],
    assets: {
      notFoundHandling: "single-page-application",
    },
  },
});
