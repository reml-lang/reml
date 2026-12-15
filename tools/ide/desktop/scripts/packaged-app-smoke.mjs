import { _electron as electron } from "playwright";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const appPath = process.argv[2]
  ? resolve(process.argv[2])
  : resolve("dist/mac-arm64/Reml IDE.app");
const executablePath = join(appPath, "Contents/MacOS/Reml IDE");
const userData = await mkdtemp(join(tmpdir(), "reml-ide-packaged-smoke-"));
let app;
try {
  app = await electron.launch({
    executablePath,
    env: { ...process.env, REML_IDE_USER_DATA_DIR: userData },
  });
  const window = await app.firstWindow();
  await window.waitForLoadState("domcontentloaded");
  const title = await window.title();
  if (!title.includes("Reml IDE") || !(await window.locator("body").isVisible())) {
    throw new Error(`packaged renderer did not expose the IDE shell (title=${title})`);
  }
  console.log(`packaged app smoke: ok (${appPath})`);
} finally {
  await app?.close().catch(() => {});
  await rm(userData, { recursive: true, force: true });
}
