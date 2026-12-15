import { defineConfig } from "@playwright/test";
import { resolve } from "node:path";

// 専用 staging と予約ポートを呼出側で用意する。共有出力には書き込まない。
const root = process.env.REML_LOADER_TEST_RUN_ROOT;
const port = Number(process.env.REML_LOADER_TEST_PORT);
if (!root || !Number.isInteger(port) || port < 1 || port > 65535) {
  throw new Error("REML_LOADER_TEST_RUN_ROOT と REML_LOADER_TEST_PORT が必要です");
}
export default defineConfig({
  testDir: resolve(root, "tests"),
  testMatch: "loader-*.spec.mjs",
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  outputDir: resolve(root, "results"),
  reporter: [["list"], ["json", { outputFile: resolve(root, "results.json") }]],
  use: { baseURL: `http://127.0.0.1:${port}` },
  webServer: {
    command: "node serve.mjs",
    cwd: root,
    env: { PORT: String(port) },
    port,
    reuseExistingServer: false,
  },
  projects: [
    { name: "chromium", use: { browserName: "chromium" } },
    { name: "webkit", use: { browserName: "webkit" } },
  ],
});
