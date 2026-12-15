import { BrowserWindow } from "electron";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const currentDir = dirname(fileURLToPath(import.meta.url));

function rendererUrl() {
  return process.env.ELECTRON_RENDERER_URL;
}

export function createMainWindow() {
  const window = new BrowserWindow({
    width: 1440,
    height: 920,
    minWidth: 960,
    minHeight: 640,
    title: "Reml IDE",
    backgroundColor: "#10141d",
    webPreferences: {
      preload: join(currentDir, "../preload/index.mjs"),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: false,
    },
  });

  const devServerUrl = rendererUrl();
  if (devServerUrl) {
    void window.loadURL(devServerUrl);
    window.webContents.openDevTools({ mode: "detach" });
  } else {
    const smokeWorkspace = process.env.REML_IDE_SMOKE_WORKSPACE;
    void window.loadFile(join(currentDir, "../renderer/index.html"), {
      query: smokeWorkspace ? { workspace: smokeWorkspace, e2e: "1" } : undefined,
    });
  }

  return window;
}
