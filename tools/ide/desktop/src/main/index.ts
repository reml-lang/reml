import { app, BrowserWindow, dialog, ipcMain, shell } from "electron";
import { mkdir, writeFile } from "node:fs/promises";
import { basename, dirname } from "node:path";
import { installApplicationMenu, popupTabContextMenu } from "./menu";
import { ResourceMonitor } from "./resource_monitor";
import { DebugSessionManager } from "./debug/debug_session_manager";
import { previewDebugArtifactLocation } from "./debug/artifact_preview";
import type { DebugBreakpointInput, DebugLaunchConfig } from "./debug/debug_types";
import {
  readUserSettings,
  readWorkspaceSettings,
  writeUserSettings,
  writeWorkspaceSettings,
} from "./settings";
import {
  createTerminalSession,
  killAllTerminalSessions,
  killTerminalSession,
  killTerminalSessionsForWebContents,
  onTerminalSessionExit,
  resizeTerminalSession,
  writeTerminalSession,
} from "./terminal";
import { createMainWindow } from "./windows";
import { startWorkspaceWatcher, stopWorkspaceWatcher } from "./workspace_watcher";
import {
  documentOpen,
  documentSave,
  disposeRustBackend,
  ensureRustBackendReady,
  executionTaskProcessInfo,
  gitCommit,
  gitCommitFileDiff,
  gitCommitFiles,
  gitApplyPatch,
  gitDiscard,
  gitDiff,
  gitGraph,
  gitShowFile,
  gitStage,
  gitStageAll,
  gitStatus,
  gitUnstage,
  gitUnstageAll,
  healthCheck,
  lspDrainDiagnostics,
  lspNotifyDidClose,
  lspNotifyDidChange,
  lspNotifyDidOpen,
  lspNotifyDidSave,
  lspRequestCompletion,
  lspRequestCommandDryRun,
  lspRequestDefinition,
  lspRequestDocumentSymbols,
  lspRequestCodeActions,
  lspRequestFormatting,
  lspRequestRangeFormatting,
  lspRequestHover,
  lspRequestInlayHints,
  lspRequestExecuteCommand,
  lspRequestReferences,
  lspRequestRename,
  lspRequestSemanticTokens,
  lspRequestSignatureHelp,
  lspRequestWorkspaceSymbols,
  lspStart,
  onBackendEvent,
  lspState,
  taskBuildRun,
  taskCancel,
  taskDebugBuild,
  taskEngineInspect,
  taskExecute,
  taskRunCheck,
  taskRunTests,
  workspaceListChildren,
  workspaceListTree,
  workspaceCreateDirectory,
  workspaceCreateFile,
  workspaceDeleteEntry,
  workspaceRenameEntry,
  workspaceSearchFiles,
  workspaceSearchText,
  workspaceOpen,
  projectIndexBuild,
  projectIndexBenchmark,
  projectIndexBenchmarkIncremental,
  projectIndexRemoveFile,
  projectIndexRenamePreview,
  projectIndexSearchReferences,
  projectIndexSearchSymbols,
  projectIndexStatus,
  projectIndexUpdateFile,
  rustBackendProcessInfo,
} from "./rust_backend";
import type {
  ResourceProcessRole,
  ResourceProcessSummary,
  ResourceUsageSummary,
} from "../shared/resourceMonitorModel";

if (process.env.REML_IDE_USER_DATA_DIR) {
  app.setPath("userData", process.env.REML_IDE_USER_DATA_DIR);
}

let mainWindow: BrowserWindow | null = null;
const debugSessionManager = new DebugSessionManager();
const resourceMonitor = new ResourceMonitor();
const trackedResourceProcessIds = new Map<string, string>();
const trackedResourceProcessPids = new Map<string, number>();
const trackedResourceProcessRoles = new Map<string, ResourceProcessRole>();
const resourceRoleTracking = new Map<ResourceProcessRole, boolean>([
  ["terminal", true],
  ["lldb-dap", true],
  ["debuggee", true],
  ["lsp", true],
  ["rust-backend", true],
  ["run-target", true],
  ["build-stage", true],
]);
let isQuitting = false;

async function bootstrap() {
  mainWindow = createMainWindow();
  const window = mainWindow;
  const webContentsId = window.webContents.id;
  debugSessionManager.setWebContents(window.webContents);
  debugSessionManager.setResourceHooks({
    onAdapterStart: ({ pid, adapterPath, sessionId }) => {
      trackKnownResourceProcess(`debug-adapter:${sessionId}`, {
        role: "lldb-dap",
        pid,
        label: basename(adapterPath),
        targetPath: adapterPath,
      });
    },
    onAdapterExit: ({ sessionId }) => {
      untrackKnownResourceProcess(`debug-adapter:${sessionId}`);
    },
    onDebuggeeStart: ({ pid, name, targetPath, sessionId }) => {
      trackKnownResourceProcess(`debuggee:${sessionId}`, {
        role: "debuggee",
        pid,
        label: name ?? "debuggee",
        targetPath,
        runId: sessionId,
      });
    },
    onDebuggeeExit: ({ sessionId }) => {
      untrackKnownResourceProcess(`debuggee:${sessionId}`);
    },
  });
  resourceMonitor.setSnapshotListener((snapshot) => {
    if (!window.isDestroyed() && !window.webContents.isDestroyed()) {
      window.webContents.send("resource:sample", snapshot);
    }
  });
  resourceMonitor.start();
  installApplicationMenu(window);

  ipcMain.handle("backend:health", async () => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    return healthCheck();
  });
  ipcMain.handle("tab:showContextMenu", (_, path: string, pinned: boolean) => {
    if (mainWindow) {
      popupTabContextMenu(mainWindow, path, pinned);
    }
  });
  ipcMain.handle("workspace:open", async (_, path: string) => {
    await ensureRustBackendReady();
    const workspace = await workspaceOpen(path);
    if (mainWindow) {
      startWorkspaceWatcher(mainWindow, workspace.rootPath);
    }
    return workspace;
  });
  ipcMain.handle("workspace:selectFolder", async () => {
    if (!mainWindow) {
      return null;
    }
    const result = await dialog.showOpenDialog(mainWindow, {
      properties: ["openDirectory"],
    });
    return result.canceled ? null : (result.filePaths[0] ?? null);
  });
  ipcMain.handle("workspace:listTree", async (_, rootPath: string) => {
    await ensureRustBackendReady();
    return workspaceListTree(rootPath);
  });
  ipcMain.handle("workspace:listChildren", async (_, rootPath: string, parentPath: string) => {
    await ensureRustBackendReady();
    return workspaceListChildren(rootPath, parentPath);
  });
  ipcMain.handle(
    "workspace:createFile",
    async (_, rootPath: string, parentPath: string, name: string) => {
      await ensureRustBackendReady();
      return workspaceCreateFile(rootPath, parentPath, name);
    },
  );
  ipcMain.handle(
    "workspace:createDirectory",
    async (_, rootPath: string, parentPath: string, name: string) => {
      await ensureRustBackendReady();
      return workspaceCreateDirectory(rootPath, parentPath, name);
    },
  );
  ipcMain.handle(
    "workspace:deleteEntry",
    async (_, rootPath: string, targetPath: string) => {
      await ensureRustBackendReady();
      return workspaceDeleteEntry(rootPath, targetPath);
    },
  );
  ipcMain.handle(
    "workspace:renameEntry",
    async (_, rootPath: string, targetPath: string, newName: string) => {
      await ensureRustBackendReady();
      return workspaceRenameEntry(rootPath, targetPath, newName);
    },
  );
  ipcMain.handle(
    "workspace:searchFiles",
    async (_, rootPath: string, query?: string, maxResults?: number) => {
      await ensureRustBackendReady();
      return workspaceSearchFiles(rootPath, query, maxResults);
    },
  );
  ipcMain.handle(
    "workspace:searchText",
    async (
      _,
      rootPath: string,
      query: string,
      caseSensitive?: boolean,
      wholeWord?: boolean,
      maxResults?: number,
    ) => {
      await ensureRustBackendReady();
      return workspaceSearchText(rootPath, query, caseSensitive, wholeWord, maxResults);
    },
  );
  ipcMain.handle("projectIndex:build", async (_, rootPath: string) => {
    await ensureRustBackendReady();
    return projectIndexBuild(rootPath);
  });
  ipcMain.handle("projectIndex:status", async () => {
    await ensureRustBackendReady();
    return projectIndexStatus();
  });
  ipcMain.handle("projectIndex:benchmark", async (_, rootPath: string, iterations?: number) => {
    await ensureRustBackendReady();
    return projectIndexBenchmark(rootPath, iterations ?? 3);
  });
  ipcMain.handle(
    "projectIndex:updateFile",
    async (_, rootPath: string, path: string, content?: string) => {
      await ensureRustBackendReady();
      return projectIndexUpdateFile(rootPath, path, content);
    },
  );
  ipcMain.handle("projectIndex:removeFile", async (_, rootPath: string, path: string) => {
    await ensureRustBackendReady();
    return projectIndexRemoveFile(rootPath, path);
  });
  ipcMain.handle(
    "projectIndex:benchmarkIncremental",
    async (_, rootPath: string, path: string, content: string, iterations?: number) => {
      await ensureRustBackendReady();
      return projectIndexBenchmarkIncremental(rootPath, path, content, iterations ?? 5);
    },
  );
  ipcMain.handle(
    "projectIndex:searchSymbols",
    async (_, query?: string, maxResults?: number) => {
      await ensureRustBackendReady();
      return projectIndexSearchSymbols(query ?? "", maxResults ?? 120);
    },
  );
  ipcMain.handle(
    "projectIndex:searchReferences",
    async (
      _,
      rootPath: string,
      symbol: string,
      maxResults?: number,
      target?: { path: string; line: number; character: number },
    ) => {
      await ensureRustBackendReady();
      return projectIndexSearchReferences(rootPath, symbol, maxResults ?? 1000, target);
    },
  );
  ipcMain.handle(
    "projectIndex:renamePreview",
    async (
      _,
      rootPath: string,
      symbol: string,
      newName: string,
      maxResults?: number,
      target?: { path: string; line: number; character: number },
    ) => {
      await ensureRustBackendReady();
      return projectIndexRenamePreview(rootPath, symbol, newName, maxResults ?? 1000, target);
    },
  );
  ipcMain.handle("document:open", async (_, path: string) => {
    if (isQuitting) {
      return { path, content: "" };
    }
    await ensureRustBackendReady();
    return documentOpen(path);
  });
  ipcMain.handle("document:save", async (_, path: string, content: string) => {
    if (isQuitting) {
      return { path };
    }
    await ensureRustBackendReady();
    return documentSave(path, content);
  });
  ipcMain.handle("runConfig:save", async (_, rootPath: string, content: string) => {
    if (!rootPath) {
      throw new Error("workspace root is required.");
    }
    const path = `${rootPath.replace(/[/\\]+$/, "")}/.reml/ide/run-configurations.json`;
    await mkdir(dirname(path), { recursive: true });
    await writeFile(path, content, "utf8");
    return { path };
  });
  ipcMain.handle("task:runCheck", async (_, targetPath: string) => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    return taskRunCheck(targetPath);
  });
  ipcMain.handle("task:runTests", async (_, targetPath: string, workingDirectory: string | null, compatMain: boolean) => {
    await ensureRustBackendReady();
    return taskRunTests(targetPath, workingDirectory, compatMain);
  });
  ipcMain.handle("task:engineInspect", async () => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    return taskEngineInspect();
  });
  ipcMain.handle("task:execute", async (_, targetPath: string, options: unknown, runId?: string | null) => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    const pending = taskExecute(targetPath, options, runId);
    const process = executionTaskProcessInfo();
    const key = `execution-sidecar:${runId ?? "current"}`;
    if (process) {
      trackKnownResourceProcess(key, {
        role: "run-target",
        pid: process.pid,
        label: "Reml execution sidecar",
        targetPath,
        runId: runId ?? undefined,
      });
    }
    try {
      return await pending;
    } finally {
      untrackKnownResourceProcess(key);
    }
  });
  ipcMain.handle("task:buildRun", async (_, targetPath: string, options?: unknown) => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    const result = await taskBuildRun(targetPath, options as never);
    return attachTaskResourceSummaries(result as Record<string, unknown>);
  });
  ipcMain.handle("task:debugBuild", async (_, targetPath: string, options?: unknown) => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    return taskDebugBuild(targetPath, options as never);
  });
  ipcMain.handle("task:cancel", async (_, runId?: string | null) => {
    return taskCancel(runId);
  });
  ipcMain.handle("debug:state", async () => debugSessionManager.snapshot());
  ipcMain.handle("debug:start", async (_, config: DebugLaunchConfig) =>
    debugSessionManager.start(config),
  );
  ipcMain.handle("debug:stop", async () => {
    await debugSessionManager.stop();
  });
  ipcMain.handle(
    "debug:setBreakpoints",
    async (_, path: string, breakpoints: DebugBreakpointInput[]) =>
      debugSessionManager.setBreakpoints(path, breakpoints),
  );
  ipcMain.handle("debug:continue", async (_, threadId?: number) =>
    debugSessionManager.continue(threadId),
  );
  ipcMain.handle("debug:pause", async (_, threadId?: number) =>
    debugSessionManager.pause(threadId),
  );
  ipcMain.handle("debug:stepOver", async (_, threadId?: number) =>
    debugSessionManager.stepOver(threadId),
  );
  ipcMain.handle("debug:stepInto", async (_, threadId?: number) =>
    debugSessionManager.stepInto(threadId),
  );
  ipcMain.handle("debug:stepOut", async (_, threadId?: number) =>
    debugSessionManager.stepOut(threadId),
  );
  ipcMain.handle("debug:stackTrace", async (_, threadId: number) =>
    debugSessionManager.stackTrace(threadId),
  );
  ipcMain.handle("debug:scopes", async (_, frameId: number) =>
    debugSessionManager.scopes(frameId),
  );
  ipcMain.handle("debug:variables", async (_, variablesReference: number) =>
    debugSessionManager.variables(variablesReference),
  );
  ipcMain.handle(
    "debug:evaluate",
    async (_, expression: string, frameId?: number, context?: "repl" | "watch") =>
      debugSessionManager.evaluate(expression, frameId, context ?? "repl"),
  );
  ipcMain.handle(
    "debug:disassemble",
    async (_, frameId?: number, instructionCount?: number, instructionOffset?: number) =>
      debugSessionManager.disassemble(frameId, instructionCount, instructionOffset),
  );
  ipcMain.handle(
    "debug:previewArtifactLocation",
    async (
      _,
      artifactId: "llvm" | "assembly",
      path: string,
      frameLine: number,
      sourcePath?: string | null,
    ) => previewDebugArtifactLocation({ artifactId, path, frameLine, sourcePath }),
  );
  ipcMain.handle(
    "terminal:create",
    async (event, options?: { cwd?: string | null; cols?: number; rows?: number }) => {
      const session = createTerminalSession(event.sender, options ?? {});
      trackKnownResourceProcess(`terminal:${session.id}`, {
        role: "terminal",
        pid: session.pid,
        label: session.shell,
        targetPath: session.cwd,
      });
      return session;
    },
  );
  ipcMain.handle("terminal:write", async (_, id: string, data: string) => {
    writeTerminalSession(id, data);
  });
  ipcMain.handle("terminal:resize", async (_, id: string, cols: number, rows: number) => {
    resizeTerminalSession(id, cols, rows);
  });
  ipcMain.handle("terminal:kill", async (_, id: string) => {
    killTerminalSession(id);
  });
  ipcMain.handle("git:status", async (_, rootPath: string) => {
    await ensureRustBackendReady();
    return gitStatus(rootPath);
  });
  ipcMain.handle("git:graph", async (_, rootPath: string, options?: unknown) => {
    await ensureRustBackendReady();
    return gitGraph(rootPath, typeof options === "object" && options ? options : {});
  });
  ipcMain.handle("git:commitFiles", async (_, rootPath: string, commitHash: string) => {
    await ensureRustBackendReady();
    return gitCommitFiles(rootPath, commitHash);
  });
  ipcMain.handle("git:commitFileDiff", async (_, rootPath: string, commitHash: string, path: string) => {
    await ensureRustBackendReady();
    return gitCommitFileDiff(rootPath, commitHash, path);
  });
  ipcMain.handle("git:diff", async (_, rootPath: string, path: string, staged?: boolean) => {
    await ensureRustBackendReady();
    return gitDiff(rootPath, path, staged ?? false);
  });
  ipcMain.handle("git:showFile", async (_, rootPath: string, path: string, revision?: string) => {
    await ensureRustBackendReady();
    return gitShowFile(rootPath, path, revision ?? "HEAD");
  });
  ipcMain.handle("git:stage", async (_, rootPath: string, path: string) => {
    await ensureRustBackendReady();
    return gitStage(rootPath, path);
  });
  ipcMain.handle("git:stageAll", async (_, rootPath: string) => {
    await ensureRustBackendReady();
    return gitStageAll(rootPath);
  });
  ipcMain.handle("git:unstage", async (_, rootPath: string, path: string) => {
    await ensureRustBackendReady();
    return gitUnstage(rootPath, path);
  });
  ipcMain.handle("git:unstageAll", async (_, rootPath: string) => {
    await ensureRustBackendReady();
    return gitUnstageAll(rootPath);
  });
  ipcMain.handle("git:discard", async (_, rootPath: string, path: string, untracked?: boolean) => {
    await ensureRustBackendReady();
    return gitDiscard(rootPath, path, untracked ?? false);
  });
  ipcMain.handle(
    "git:applyPatch",
    async (_, rootPath: string, patch: string, staged?: boolean, reverse?: boolean) => {
      await ensureRustBackendReady();
      return gitApplyPatch(rootPath, patch, staged ?? false, reverse ?? false);
    },
  );
  ipcMain.handle("git:commit", async (_, rootPath: string, message: string) => {
    await ensureRustBackendReady();
    return gitCommit(rootPath, message);
  });
  ipcMain.handle("file:reveal", async (_, path: string) => {
    shell.showItemInFolder(path);
    return { success: true };
  });
  ipcMain.handle("lsp:start", async (_, workspaceRoot: string) => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    const state = await lspStart(workspaceRoot);
    syncLspResourceProcess(workspaceRoot, state);
    return state;
  });
  ipcMain.handle("lsp:state", async () => {
    await ensureRustBackendReady();
    trackRustBackendProcess();
    const state = await lspState();
    syncLspResourceProcess(undefined, state);
    return state;
  });
  ipcMain.handle(
    "lsp:notifyDidOpen",
    async (_, path: string, content: string, languageId?: string) => {
      await ensureRustBackendReady();
      return lspNotifyDidOpen(path, content, languageId);
    },
  );
  ipcMain.handle("lsp:notifyDidChange", async (_, path: string, content: string) => {
    await ensureRustBackendReady();
    return lspNotifyDidChange(path, content);
  });
  ipcMain.handle(
    "lsp:notifyDidSave",
    async (_, path: string, content?: string) => {
      await ensureRustBackendReady();
      return lspNotifyDidSave(path, content);
    },
  );
  ipcMain.handle("lsp:notifyDidClose", async (_, path: string) => {
    await ensureRustBackendReady();
    return lspNotifyDidClose(path);
  });
  ipcMain.handle("lsp:drainDiagnostics", async () => {
    await ensureRustBackendReady();
    return lspDrainDiagnostics();
  });
  ipcMain.handle(
    "lsp:requestHover",
    async (_, path: string, line: number, character: number) => {
      await ensureRustBackendReady();
      return lspRequestHover(path, line, character);
    },
  );
  ipcMain.handle(
    "lsp:requestDefinition",
    async (_, path: string, line: number, character: number) => {
      await ensureRustBackendReady();
      return lspRequestDefinition(path, line, character);
    },
  );
  ipcMain.handle(
    "lsp:requestReferences",
    async (_, path: string, line: number, character: number) => {
      await ensureRustBackendReady();
      return lspRequestReferences(path, line, character);
    },
  );
  ipcMain.handle(
    "lsp:requestDocumentSymbols",
    async (_, path: string) => {
      await ensureRustBackendReady();
      return lspRequestDocumentSymbols(path);
    },
  );
  ipcMain.handle(
    "lsp:requestRename",
    async (_, path: string, line: number, character: number, newName: string) => {
      await ensureRustBackendReady();
      return lspRequestRename(path, line, character, newName);
    },
  );
  ipcMain.handle("lsp:requestFormatting", async (_, path: string) => {
    await ensureRustBackendReady();
    return lspRequestFormatting(path);
  });
  ipcMain.handle(
    "lsp:requestRangeFormatting",
    async (
      _,
      path: string,
      startLine: number,
      startCharacter: number,
      endLine: number,
      endCharacter: number,
    ) => {
      await ensureRustBackendReady();
      return lspRequestRangeFormatting(
        path,
        startLine,
        startCharacter,
        endLine,
        endCharacter,
      );
    },
  );
  ipcMain.handle(
    "lsp:requestCodeActions",
    async (_, path: string, line: number, character: number) => {
      await ensureRustBackendReady();
      return lspRequestCodeActions(path, line, character);
    },
  );
  ipcMain.handle(
    "lsp:requestCommandDryRun",
    async (_, command: string, argumentsValue?: unknown[]) => {
      await ensureRustBackendReady();
      return lspRequestCommandDryRun(command, argumentsValue);
    },
  );
  ipcMain.handle(
    "lsp:requestCompletion",
    async (_, path: string, line: number, character: number) => {
      await ensureRustBackendReady();
      return lspRequestCompletion(path, line, character);
    },
  );
  ipcMain.handle(
    "lsp:requestSignatureHelp",
    async (_, path: string, line: number, character: number) => {
      await ensureRustBackendReady();
      return lspRequestSignatureHelp(path, line, character);
    },
  );
  ipcMain.handle("lsp:requestInlayHints", async (_, path: string) => {
    await ensureRustBackendReady();
    return lspRequestInlayHints(path);
  });
  ipcMain.handle("lsp:requestSemanticTokens", async (_, path: string) => {
    await ensureRustBackendReady();
    return lspRequestSemanticTokens(path);
  });
  ipcMain.handle("lsp:requestWorkspaceSymbols", async (_, query: string) => {
    await ensureRustBackendReady();
    return lspRequestWorkspaceSymbols(query);
  });
  ipcMain.handle(
    "lsp:requestExecuteCommand",
    async (_, command: string, argumentsValue?: unknown[]) => {
      await ensureRustBackendReady();
      return lspRequestExecuteCommand(command, argumentsValue ?? []);
    },
  );
  ipcMain.handle("settings:readUser", async () => readUserSettings());
  ipcMain.handle("settings:writeUser", async (_, settings: unknown) =>
    writeUserSettings(settings),
  );
  ipcMain.handle("settings:readWorkspace", async (_, rootPath: string) =>
    readWorkspaceSettings(rootPath),
  );
  ipcMain.handle(
    "settings:writeWorkspace",
    async (_, rootPath: string, settings: unknown) =>
      writeWorkspaceSettings(rootPath, settings),
  );
  ipcMain.handle("resource:snapshot", async () => resourceMonitor.snapshot());
  ipcMain.handle("resource:history", async () => resourceMonitor.history());
  ipcMain.handle("resource:setEnabled", async (_, enabled: boolean) =>
    resourceMonitor.setEnabled(Boolean(enabled)),
  );
  ipcMain.handle("resource:setSamplingInterval", async (_, intervalMs: number) =>
    resourceMonitor.setSamplingInterval(intervalMs),
  );
  ipcMain.handle("resource:setHistorySamples", async (_, historySamples: number) =>
    resourceMonitor.setHistorySamples(historySamples),
  );
  ipcMain.handle("resource:setTrackIdeProcesses", async (_, enabled: boolean) =>
    resourceMonitor.setIncludeElectronProcesses(Boolean(enabled)),
  );
  ipcMain.handle("resource:setTrackTerminalProcesses", async (_, enabled: boolean) => {
    setResourceRoleTracking("terminal", Boolean(enabled));
    return resourceMonitor.snapshot();
  });
  ipcMain.handle("resource:setTrackDebugProcesses", async (_, enabled: boolean) => {
    setResourceRoleTracking("lldb-dap", Boolean(enabled));
    setResourceRoleTracking("debuggee", Boolean(enabled));
    return resourceMonitor.snapshot();
  });
  ipcMain.handle("resource:setTrackRunProcesses", async (_, enabled: boolean) => {
    setResourceRoleTracking("run-target", Boolean(enabled));
    setResourceRoleTracking("build-stage", Boolean(enabled));
    return resourceMonitor.snapshot();
  });

  window.on("closed", () => {
    stopWorkspaceWatcher();
    killTerminalSessionsForWebContents(webContentsId);
    debugSessionManager.setWebContents(null);
    resourceMonitor.setSnapshotListener(undefined);
    mainWindow = null;
  });

  const disposeBackendEvents = onBackendEvent((event) => {
    handleTaskProcessResourceEvent(event);
    if (mainWindow && !mainWindow.isDestroyed() && !mainWindow.webContents.isDestroyed()) {
      mainWindow.webContents.send("backend:event", event);
    }
  });
  window.on("closed", () => {
    disposeBackendEvents();
  });

  const disposeTerminalExitEvents = onTerminalSessionExit(({ id }) => {
    untrackKnownResourceProcess(`terminal:${id}`);
  });
  window.on("closed", () => {
    disposeTerminalExitEvents();
  });
}

function trackRustBackendProcess() {
  const processInfo = rustBackendProcessInfo();
  if (!processInfo?.pid) {
    return;
  }
  trackKnownResourceProcess("rust-backend", {
    role: "rust-backend",
    pid: processInfo.pid,
    label: "Reml Rust backend",
  });
}

function syncLspResourceProcess(workspaceRoot: string | undefined, state: { pid?: number | null; phase?: string }) {
  if (!state.pid) {
    untrackKnownResourceProcess("lsp");
    return;
  }
  trackKnownResourceProcess("lsp", {
    role: "lsp",
    pid: state.pid,
    label: "Reml LSP",
    targetPath: workspaceRoot,
  });
}

function handleTaskProcessResourceEvent(event: { event: string; payload: unknown }) {
  if (event.event !== "task.processStarted" && event.event !== "task.processExited") {
    return;
  }
  const payload = parseTaskProcessPayload(event.payload);
  if (!payload) {
    return;
  }
  const key = taskProcessResourceKey(payload);
  if (event.event === "task.processExited") {
    untrackKnownResourceProcess(key);
    return;
  }
  const role: ResourceProcessRole = payload.stage === "run" || payload.stage === "execute"
    ? "run-target"
    : "build-stage";
  trackKnownResourceProcess(key, {
    role,
    pid: payload.pid,
    label: `${payload.stage}: ${basename(payload.command ?? payload.stage)}`,
    targetPath: payload.targetPath,
    runId: payload.taskId,
  });
}

function parseTaskProcessPayload(value: unknown) {
  if (!value || typeof value !== "object") {
    return null;
  }
  const candidate = value as {
    taskId?: unknown;
    taskKind?: unknown;
    stage?: unknown;
    pid?: unknown;
    targetPath?: unknown;
    command?: unknown;
  };
  if (
    typeof candidate.taskId !== "string" ||
    typeof candidate.stage !== "string" ||
    typeof candidate.pid !== "number" ||
    typeof candidate.targetPath !== "string"
  ) {
    return null;
  }
  return {
    taskId: candidate.taskId,
    taskKind: typeof candidate.taskKind === "string" ? candidate.taskKind : "",
    stage: candidate.stage,
    pid: candidate.pid,
    targetPath: candidate.targetPath,
    command: typeof candidate.command === "string" ? candidate.command : undefined,
  };
}

function taskProcessResourceKey(payload: { taskId: string; stage: string; pid: number }) {
  return `task:${payload.taskId}:${payload.stage}:${payload.pid}`;
}

function trackKnownResourceProcess(
  key: string,
  descriptor: {
    role: ResourceProcessRole;
    pid: number;
    label: string;
    targetPath?: string;
    runId?: string;
  },
) {
  if (resourceRoleTracking.get(descriptor.role) === false) {
    return;
  }
  const existingId = trackedResourceProcessIds.get(key);
  if (
    existingId &&
    trackedResourceProcessPids.get(key) === descriptor.pid &&
    trackedResourceProcessRoles.get(key) === descriptor.role
  ) {
    return;
  }
  if (existingId) {
    resourceMonitor.unregisterProcess(existingId);
  }
  const registered = resourceMonitor.registerProcess({
    role: descriptor.role,
    pid: descriptor.pid,
    label: descriptor.label,
    targetPath: descriptor.targetPath,
    runId: descriptor.runId,
  });
  trackedResourceProcessIds.set(key, registered.id);
  trackedResourceProcessPids.set(key, descriptor.pid);
  trackedResourceProcessRoles.set(key, descriptor.role);
  void resourceMonitor.sampleNow();
}

function untrackKnownResourceProcess(key: string) {
  const id = trackedResourceProcessIds.get(key);
  if (!id) {
    return;
  }
  trackedResourceProcessIds.delete(key);
  trackedResourceProcessPids.delete(key);
  trackedResourceProcessRoles.delete(key);
  resourceMonitor.unregisterProcess(id);
}

function setResourceRoleTracking(role: ResourceProcessRole, enabled: boolean) {
  resourceRoleTracking.set(role, enabled);
  if (enabled) {
    return;
  }
  for (const [key, id] of [...trackedResourceProcessIds.entries()]) {
    if (trackedResourceProcessRoles.get(key) === role) {
      trackedResourceProcessIds.delete(key);
      trackedResourceProcessPids.delete(key);
      trackedResourceProcessRoles.delete(key);
      resourceMonitor.unregisterProcess(id);
    }
  }
}

function attachTaskResourceSummaries(result: Record<string, unknown>) {
  const runId = typeof result.runId === "string" ? result.runId : null;
  if (!runId) {
    return result;
  }
  const summaries = resourceMonitor.history().filter((summary) => summary.runId === runId);
  const stages = Array.isArray(result.stages) ? result.stages : [];
  for (const stage of stages) {
    if (!stage || typeof stage !== "object") {
      continue;
    }
    const stageRecord = stage as Record<string, unknown>;
    const stageName = typeof stageRecord.stage === "string" ? stageRecord.stage : "";
    const summary = summaries.find(
      (item) => item.role === "build-stage" && item.label.startsWith(`${stageName}:`),
    );
    if (summary) {
      stageRecord.resourceSummary = toResourceUsageSummary(summary);
    }
  }
  const execution = result.execution;
  if (execution && typeof execution === "object") {
    const summary = summaries.find((item) => item.role === "run-target");
    if (summary) {
      (execution as Record<string, unknown>).resourceSummary = toResourceUsageSummary(summary);
    }
  }
  return result;
}

function toResourceUsageSummary(summary: ResourceProcessSummary): ResourceUsageSummary {
  return {
    maxCpuPercent: summary.maxCpuPercent,
    averageCpuPercent: summary.averageCpuPercent,
    peakMemoryBytes: summary.peakMemoryBytes,
    lastMemoryBytes: summary.lastMemoryBytes,
    sampleCount: summary.sampleCount,
  };
}

app.whenReady().then(async () => {
  await bootstrap();

  app.on("activate", async () => {
    if (BrowserWindow.getAllWindows().length === 0) {
      await bootstrap();
    }
  });
});

app.on("window-all-closed", () => {
  if (process.platform !== "darwin") {
    app.quit();
  }
});

app.on("before-quit", async () => {
  isQuitting = true;
  stopWorkspaceWatcher();
  resourceMonitor.dispose();
  killAllTerminalSessions();
  debugSessionManager.setWebContents(null);
  await debugSessionManager.stop();
  await disposeRustBackend({ rejectPending: false });
});

app.on("web-contents-created", (_, contents) => {
  contents.setWindowOpenHandler(() => ({ action: "deny" }));
});

process.on("exit", () => {
  isQuitting = true;
  resourceMonitor.dispose();
  killAllTerminalSessions();
  debugSessionManager.setWebContents(null);
  void debugSessionManager.stop();
  void disposeRustBackend({ rejectPending: false });
});

process.on("uncaughtException", (error) => {
  console.error("[reml-ide] uncaught exception", error);
});

process.on("unhandledRejection", (reason) => {
  console.error("[reml-ide] unhandled rejection", reason);
});
