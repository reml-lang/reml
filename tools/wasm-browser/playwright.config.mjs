import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests",
  // Node の独立テストと専用 staging 向け統合テストは別経路で実行する。
  testMatch: "browser.spec.mjs",
  timeout: 30_000,
  fullyParallel: false,
  use: { baseURL: "http://127.0.0.1:4178" },
  webServer: {
    command: "node serve.mjs",
    port: 4178,
    reuseExistingServer: false,
  },
  projects: [
    { name: "chromium", use: { browserName: "chromium" } },
    { name: "webkit", use: { browserName: "webkit" } },
  ],
});
