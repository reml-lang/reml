import { BrowserWindow } from "electron";
import { statSync, watch, type FSWatcher } from "node:fs";
import { join, resolve } from "node:path";

type WatchPayload = {
  rootPath: string;
  path: string;
  eventType: string;
  exists: boolean;
  isDir: boolean;
};

let currentWatcher: FSWatcher | null = null;
let currentRoot: string | null = null;

export function startWorkspaceWatcher(window: BrowserWindow, rootPath: string) {
  const normalizedRoot = resolve(rootPath);
  if (currentRoot === normalizedRoot && currentWatcher) {
    return;
  }
  stopWorkspaceWatcher();
  currentRoot = normalizedRoot;
  currentWatcher = watch(
    normalizedRoot,
    { recursive: true },
    (eventType, filename) => {
      if (!filename || shouldIgnore(filename.toString())) {
        return;
      }
      const path = join(normalizedRoot, filename.toString());
      const stat = statPath(path);
      const payload: WatchPayload = {
        rootPath: normalizedRoot,
        path,
        eventType,
        exists: stat.exists,
        isDir: stat.isDir,
      };
      window.webContents.send("workspace:fileChanged", payload);
    },
  );
  currentWatcher.on("error", (error) => {
    window.webContents.send("workspace:fileChanged", {
      rootPath: normalizedRoot,
      path: normalizedRoot,
      eventType: `error:${String(error)}`,
      exists: true,
      isDir: true,
    } satisfies WatchPayload);
  });
}

export function stopWorkspaceWatcher() {
  currentWatcher?.close();
  currentWatcher = null;
  currentRoot = null;
}

function shouldIgnore(filename: string) {
  return (
    filename.includes("node_modules/") ||
    filename.includes("target/") ||
    filename.includes(".git/") ||
    filename.includes("/out/")
  );
}

function statPath(path: string) {
  try {
    const stat = statSync(path);
    return {
      exists: true,
      isDir: stat.isDirectory(),
    };
  } catch {
    return {
      exists: false,
      isDir: false,
    };
  }
}
