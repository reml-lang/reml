import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";

const api = {
  health: {
    check: () =>
      ipcRenderer.invoke("backend:health") as Promise<{
        name: string;
        protocolVersion: number;
        status: string;
      }>,
  },
  workspace: {
    open: (path: string) =>
      ipcRenderer.invoke("workspace:open", path) as Promise<{
        rootPath: string;
      }>,
    selectFolder: () =>
      ipcRenderer.invoke("workspace:selectFolder") as Promise<string | null>,
    listTree: (rootPath: string) =>
      ipcRenderer.invoke("workspace:listTree", rootPath) as Promise<
        Array<{
          name: string;
          path: string;
          isDir: boolean;
          children: unknown[];
        }>
      >,
    listChildren: (rootPath: string, parentPath: string) =>
      ipcRenderer.invoke("workspace:listChildren", rootPath, parentPath) as Promise<
        Array<{
          name: string;
          path: string;
          isDir: boolean;
          children: unknown[];
        }>
      >,
    createFile: (rootPath: string, parentPath: string, name: string) =>
      ipcRenderer.invoke("workspace:createFile", rootPath, parentPath, name) as Promise<{
        path: string;
      }>,
    createDirectory: (rootPath: string, parentPath: string, name: string) =>
      ipcRenderer.invoke("workspace:createDirectory", rootPath, parentPath, name) as Promise<{
        path: string;
      }>,
    deleteEntry: (rootPath: string, targetPath: string) =>
      ipcRenderer.invoke("workspace:deleteEntry", rootPath, targetPath) as Promise<void>,
    renameEntry: (rootPath: string, targetPath: string, newName: string) =>
      ipcRenderer.invoke("workspace:renameEntry", rootPath, targetPath, newName) as Promise<{
        path: string;
      }>,
    searchFiles: (rootPath: string, query?: string, maxResults?: number) =>
      ipcRenderer.invoke("workspace:searchFiles", rootPath, query, maxResults) as Promise<
        Array<{
          path: string;
          name: string;
          score: number;
        }>
      >,
    searchText: (
      rootPath: string,
      query: string,
      caseSensitive?: boolean,
      wholeWord?: boolean,
      maxResults?: number,
    ) =>
      ipcRenderer.invoke(
        "workspace:searchText",
        rootPath,
        query,
        caseSensitive,
        wholeWord,
        maxResults,
      ) as Promise<
        Array<{
          path: string;
          line: number;
          column: number;
          preview: string;
        }>
      >,
  },
  projectIndex: {
    build: (rootPath: string) =>
      ipcRenderer.invoke("projectIndex:build", rootPath) as Promise<{
        rootPath: string;
        state: string;
        fileCount: number;
        remlFileCount: number;
        symbolCount: number;
        dependencyCount: number;
        skippedLargeFiles: number;
        truncated: boolean;
        durationMs: number;
        builtAtUnixMs: number;
        symbols: unknown[];
        moduleDependencies: unknown[];
      }>,
    status: () =>
      ipcRenderer.invoke("projectIndex:status") as Promise<{
        rootPath?: string | null;
        state: string;
        fileCount: number;
        remlFileCount: number;
        symbolCount: number;
        dependencyCount: number;
        skippedLargeFiles: number;
        truncated: boolean;
        durationMs: number;
        builtAtUnixMs?: number | null;
      }>,
    benchmark: (rootPath: string, iterations?: number) =>
      ipcRenderer.invoke("projectIndex:benchmark", rootPath, iterations) as Promise<{
        rootPath: string;
        iterations: number;
        coldBuildMs: number;
        rebuildDurationsMs: number[];
        minMs: number;
        maxMs: number;
        avgMs: number;
        lastFileCount: number;
        lastRemlFileCount: number;
        lastSymbolCount: number;
        lastDependencyCount: number;
        lastTruncated: boolean;
      }>,
    updateFile: (rootPath: string, path: string, content?: string) =>
      ipcRenderer.invoke("projectIndex:updateFile", rootPath, path, content) as Promise<{
        rootPath: string;
        path: string;
        operation: string;
        durationMs: number;
        fileCount: number;
        remlFileCount: number;
        symbolCount: number;
        dependencyCount: number;
        truncated: boolean;
        builtAtUnixMs: number;
      }>,
    removeFile: (rootPath: string, path: string) =>
      ipcRenderer.invoke("projectIndex:removeFile", rootPath, path) as Promise<{
        rootPath: string;
        path: string;
        operation: string;
        durationMs: number;
        fileCount: number;
        remlFileCount: number;
        symbolCount: number;
        dependencyCount: number;
        truncated: boolean;
        builtAtUnixMs: number;
      }>,
    benchmarkIncremental: (rootPath: string, path: string, content: string, iterations?: number) =>
      ipcRenderer.invoke("projectIndex:benchmarkIncremental", rootPath, path, content, iterations) as Promise<{
        rootPath: string;
        path: string;
        iterations: number;
        updateDurationsMs: number[];
        removeDurationsMs: number[];
        avgUpdateMs: number;
        avgRemoveMs: number;
        finalFileCount: number;
        finalRemlFileCount: number;
        finalSymbolCount: number;
        finalDependencyCount: number;
        finalTruncated: boolean;
      }>,
    searchSymbols: (query?: string, maxResults?: number) =>
      ipcRenderer.invoke("projectIndex:searchSymbols", query, maxResults) as Promise<{
        symbols: unknown[];
      }>,
    searchReferences: (rootPath: string, symbol: string, maxResults?: number, target?: unknown) =>
      ipcRenderer.invoke("projectIndex:searchReferences", rootPath, symbol, maxResults, target) as Promise<{
        symbol: string;
        locations: unknown[];
      }>,
    renamePreview: (rootPath: string, symbol: string, newName: string, maxResults?: number, target?: unknown) =>
      ipcRenderer.invoke("projectIndex:renamePreview", rootPath, symbol, newName, maxResults, target) as Promise<{
        symbol: string;
        edit: unknown;
        locationCount: number;
      }>,
  },
  document: {
    open: (path: string) =>
      ipcRenderer.invoke("document:open", path) as Promise<{
        path: string;
        content: string;
      }>,
    save: (path: string, content: string) =>
      ipcRenderer.invoke("document:save", path, content) as Promise<{
        path: string;
      }>,
  },
  runConfig: {
    save: (rootPath: string, content: string) =>
      ipcRenderer.invoke("runConfig:save", rootPath, content) as Promise<{
        path: string;
      }>,
  },
  tab: {
    showContextMenu: (path: string, pinned: boolean) =>
      ipcRenderer.invoke("tab:showContextMenu", path, pinned) as Promise<void>,
  },
  task: {
    runTests: (targetPath: string, workingDirectory: string | null, compatMain: boolean) =>
      ipcRenderer.invoke("task:runTests", targetPath, workingDirectory, compatMain) as Promise<unknown>,
    runCheck: (targetPath: string) =>
      ipcRenderer.invoke("task:runCheck", targetPath) as Promise<unknown>,
    engineInspect: () => ipcRenderer.invoke("task:engineInspect") as Promise<unknown>,
    execute: (targetPath: string, options: unknown, runId?: string | null) =>
      ipcRenderer.invoke("task:execute", targetPath, options, runId) as Promise<unknown>,
    buildRun: (targetPath: string, options?: unknown) =>
      ipcRenderer.invoke("task:buildRun", targetPath, options) as Promise<unknown>,
    debugBuild: (targetPath: string, options?: unknown) =>
      ipcRenderer.invoke("task:debugBuild", targetPath, options) as Promise<unknown>,
    cancel: (runId?: string | null) => ipcRenderer.invoke("task:cancel", runId) as Promise<boolean>,
  },
  debug: {
    state: () => ipcRenderer.invoke("debug:state") as Promise<unknown>,
    start: (config: unknown) => ipcRenderer.invoke("debug:start", config) as Promise<unknown>,
    stop: () => ipcRenderer.invoke("debug:stop") as Promise<void>,
    setBreakpoints: (path: string, breakpoints: unknown[]) =>
      ipcRenderer.invoke("debug:setBreakpoints", path, breakpoints) as Promise<unknown>,
    continue: (threadId?: number) =>
      ipcRenderer.invoke("debug:continue", threadId) as Promise<void>,
    pause: (threadId?: number) => ipcRenderer.invoke("debug:pause", threadId) as Promise<void>,
    stepOver: (threadId?: number) =>
      ipcRenderer.invoke("debug:stepOver", threadId) as Promise<void>,
    stepInto: (threadId?: number) =>
      ipcRenderer.invoke("debug:stepInto", threadId) as Promise<void>,
    stepOut: (threadId?: number) =>
      ipcRenderer.invoke("debug:stepOut", threadId) as Promise<void>,
    stackTrace: (threadId: number) =>
      ipcRenderer.invoke("debug:stackTrace", threadId) as Promise<unknown>,
    scopes: (frameId: number) => ipcRenderer.invoke("debug:scopes", frameId) as Promise<unknown>,
    variables: (variablesReference: number) =>
      ipcRenderer.invoke("debug:variables", variablesReference) as Promise<unknown>,
    evaluate: (expression: string, frameId?: number, context?: "repl" | "watch") =>
      ipcRenderer.invoke("debug:evaluate", expression, frameId, context) as Promise<unknown>,
    disassemble: (frameId?: number, instructionCount?: number, instructionOffset?: number) =>
      ipcRenderer.invoke("debug:disassemble", frameId, instructionCount, instructionOffset) as Promise<unknown>,
    previewArtifactLocation: (
      artifactId: "llvm" | "assembly",
      path: string,
      frameLine: number,
      sourcePath?: string | null,
    ) =>
      ipcRenderer.invoke("debug:previewArtifactLocation", artifactId, path, frameLine, sourcePath) as Promise<unknown>,
    onEvent: (callback: (event: unknown) => void) => {
      const listener = (_event: IpcRendererEvent, payload: unknown) => {
        callback(payload);
      };
      ipcRenderer.on("debug:event", listener);
      return () => {
        ipcRenderer.off("debug:event", listener);
      };
    },
  },
  terminal: {
    create: (options: { cwd?: string | null; cols?: number; rows?: number }) =>
      ipcRenderer.invoke("terminal:create", options) as Promise<{
        id: string;
        shell: string;
        cwd: string;
        pid: number;
      }>,
    write: (id: string, data: string) =>
      ipcRenderer.invoke("terminal:write", id, data) as Promise<void>,
    resize: (id: string, cols: number, rows: number) =>
      ipcRenderer.invoke("terminal:resize", id, cols, rows) as Promise<void>,
    kill: (id: string) => ipcRenderer.invoke("terminal:kill", id) as Promise<void>,
    onData: (callback: (event: { id: string; data: string }) => void) => {
      const listener = (
        _event: IpcRendererEvent,
        payload: { id: string; data: string },
      ) => {
        callback(payload);
      };
      ipcRenderer.on("terminal:data", listener);
      return () => {
        ipcRenderer.off("terminal:data", listener);
      };
    },
    onExit: (
      callback: (event: {
        id: string;
        exitCode: number | null;
        signal?: number | string | null;
      }) => void,
    ) => {
      const listener = (
        _event: IpcRendererEvent,
        payload: {
          id: string;
          exitCode: number | null;
          signal?: number | string | null;
        },
      ) => {
        callback(payload);
      };
      ipcRenderer.on("terminal:exit", listener);
      return () => {
        ipcRenderer.off("terminal:exit", listener);
      };
    },
  },
  git: {
    status: (rootPath: string) =>
      ipcRenderer.invoke("git:status", rootPath) as Promise<{
        isRepository: boolean;
        branch?: string | null;
        entries: Array<{
          path: string;
          indexStatus: string;
          worktreeStatus: string;
          originalPath?: string | null;
          staged: boolean;
          unstaged: boolean;
          untracked: boolean;
          conflicted: boolean;
          renamed: boolean;
          deleted: boolean;
        }>;
        branchDetail: {
          name?: string | null;
          upstream?: string | null;
          ahead: number;
          behind: number;
          detached: boolean;
        };
        counts: {
          staged: number;
          unstaged: number;
          untracked: number;
          conflicted: number;
          renamed: number;
          deleted: number;
        };
      }>,
    graph: (rootPath: string, options?: {
      maxCount?: number;
      all?: boolean;
      branch?: string | null;
      includeRemotes?: boolean;
      includeTags?: boolean;
    }) =>
      ipcRenderer.invoke("git:graph", rootPath, options) as Promise<{
        rootPath: string;
        head?: string | null;
        currentBranch?: string | null;
        commits: Array<{
          hash: string;
          shortHash: string;
          parents: string[];
          authorName: string;
          authorEmail: string;
          authorDate: string;
          subject: string;
          refs: Array<{
            name: string;
            fullName: string;
            kind: "head" | "remote" | "tag" | "stash" | "other";
            current?: boolean;
          }>;
          isHead: boolean;
        }>;
        truncated: boolean;
        maxCount: number;
      }>,
    commitFiles: (rootPath: string, commitHash: string) =>
      ipcRenderer.invoke("git:commitFiles", rootPath, commitHash) as Promise<{
        commitHash: string;
        files: Array<{
          path: string;
          originalPath?: string | null;
          status: "added" | "modified" | "deleted" | "renamed" | "copied" | "typechange" | "unknown";
        }>;
      }>,
    commitFileDiff: (rootPath: string, commitHash: string, path: string) =>
      ipcRenderer.invoke("git:commitFileDiff", rootPath, commitHash, path) as Promise<{
        commitHash: string;
        path: string;
        diff: string;
      }>,
    diff: (rootPath: string, path: string, staged?: boolean) =>
      ipcRenderer.invoke("git:diff", rootPath, path, staged) as Promise<{
        path: string;
        diff: string;
      }>,
    showFile: (rootPath: string, path: string, revision?: string) =>
      ipcRenderer.invoke("git:showFile", rootPath, path, revision) as Promise<{
        path: string;
        content: string;
      }>,
    stage: (rootPath: string, path: string) =>
      ipcRenderer.invoke("git:stage", rootPath, path) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
    stageAll: (rootPath: string) =>
      ipcRenderer.invoke("git:stageAll", rootPath) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
    unstage: (rootPath: string, path: string) =>
      ipcRenderer.invoke("git:unstage", rootPath, path) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
    unstageAll: (rootPath: string) =>
      ipcRenderer.invoke("git:unstageAll", rootPath) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
    discard: (rootPath: string, path: string, untracked?: boolean) =>
      ipcRenderer.invoke("git:discard", rootPath, path, untracked) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
    applyPatch: (rootPath: string, patch: string, staged?: boolean, reverse?: boolean) =>
      ipcRenderer.invoke("git:applyPatch", rootPath, patch, staged, reverse) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
    commit: (rootPath: string, message: string) =>
      ipcRenderer.invoke("git:commit", rootPath, message) as Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>,
  },
  file: {
    reveal: (path: string) =>
      ipcRenderer.invoke("file:reveal", path) as Promise<{
        success: boolean;
      }>,
  },
  lsp: {
    start: (workspaceRoot: string) =>
      ipcRenderer.invoke("lsp:start", workspaceRoot) as Promise<unknown>,
    state: () => ipcRenderer.invoke("lsp:state") as Promise<unknown>,
    notifyDidOpen: (path: string, content: string, languageId?: string) =>
      ipcRenderer.invoke("lsp:notifyDidOpen", path, content, languageId) as Promise<unknown>,
    notifyDidChange: (path: string, content: string) =>
      ipcRenderer.invoke("lsp:notifyDidChange", path, content) as Promise<unknown>,
    notifyDidSave: (path: string, content?: string) =>
      ipcRenderer.invoke("lsp:notifyDidSave", path, content) as Promise<unknown>,
    notifyDidClose: (path: string) =>
      ipcRenderer.invoke("lsp:notifyDidClose", path) as Promise<unknown>,
    drainDiagnostics: () =>
      ipcRenderer.invoke("lsp:drainDiagnostics") as Promise<unknown>,
    requestHover: (path: string, line: number, character: number) =>
      ipcRenderer.invoke("lsp:requestHover", path, line, character) as Promise<unknown>,
    requestDefinition: (path: string, line: number, character: number) =>
      ipcRenderer.invoke("lsp:requestDefinition", path, line, character) as Promise<unknown>,
    requestReferences: (path: string, line: number, character: number) =>
      ipcRenderer.invoke("lsp:requestReferences", path, line, character) as Promise<unknown>,
    requestDocumentSymbols: (path: string) =>
      ipcRenderer.invoke("lsp:requestDocumentSymbols", path) as Promise<unknown>,
    requestRename: (path: string, line: number, character: number, newName: string) =>
      ipcRenderer.invoke("lsp:requestRename", path, line, character, newName) as Promise<unknown>,
    requestFormatting: (path: string) =>
      ipcRenderer.invoke("lsp:requestFormatting", path) as Promise<unknown>,
    requestRangeFormatting: (
      path: string,
      startLine: number,
      startCharacter: number,
      endLine: number,
      endCharacter: number,
    ) =>
      ipcRenderer.invoke(
        "lsp:requestRangeFormatting",
        path,
        startLine,
        startCharacter,
        endLine,
        endCharacter,
      ) as Promise<unknown>,
    requestCodeActions: (path: string, line: number, character: number) =>
      ipcRenderer.invoke("lsp:requestCodeActions", path, line, character) as Promise<unknown>,
    requestCommandDryRun: (command: string, argumentsValue?: unknown[]) =>
      ipcRenderer.invoke("lsp:requestCommandDryRun", command, argumentsValue) as Promise<unknown>,
    requestCompletion: (path: string, line: number, character: number) =>
      ipcRenderer.invoke("lsp:requestCompletion", path, line, character) as Promise<unknown>,
    requestSignatureHelp: (path: string, line: number, character: number) =>
      ipcRenderer.invoke("lsp:requestSignatureHelp", path, line, character) as Promise<unknown>,
    requestInlayHints: (path: string) =>
      ipcRenderer.invoke("lsp:requestInlayHints", path) as Promise<unknown>,
    requestSemanticTokens: (path: string) =>
      ipcRenderer.invoke("lsp:requestSemanticTokens", path) as Promise<unknown>,
    requestWorkspaceSymbols: (query: string) =>
      ipcRenderer.invoke("lsp:requestWorkspaceSymbols", query) as Promise<unknown>,
    requestExecuteCommand: (command: string, argumentsValue?: unknown[]) =>
      ipcRenderer.invoke("lsp:requestExecuteCommand", command, argumentsValue) as Promise<unknown>,
  },
  settings: {
    readUser: () => ipcRenderer.invoke("settings:readUser") as Promise<unknown>,
    writeUser: (settings: unknown) =>
      ipcRenderer.invoke("settings:writeUser", settings) as Promise<unknown>,
    readWorkspace: (rootPath: string) =>
      ipcRenderer.invoke("settings:readWorkspace", rootPath) as Promise<unknown>,
    writeWorkspace: (rootPath: string, settings: unknown) =>
      ipcRenderer.invoke("settings:writeWorkspace", rootPath, settings) as Promise<unknown>,
  },
  resource: {
    snapshot: () => ipcRenderer.invoke("resource:snapshot") as Promise<unknown>,
    history: () => ipcRenderer.invoke("resource:history") as Promise<unknown>,
    setEnabled: (enabled: boolean) =>
      ipcRenderer.invoke("resource:setEnabled", enabled) as Promise<unknown>,
    setSamplingInterval: (intervalMs: number) =>
      ipcRenderer.invoke("resource:setSamplingInterval", intervalMs) as Promise<unknown>,
    setHistorySamples: (historySamples: number) =>
      ipcRenderer.invoke("resource:setHistorySamples", historySamples) as Promise<unknown>,
    setTrackIdeProcesses: (enabled: boolean) =>
      ipcRenderer.invoke("resource:setTrackIdeProcesses", enabled) as Promise<unknown>,
    setTrackTerminalProcesses: (enabled: boolean) =>
      ipcRenderer.invoke("resource:setTrackTerminalProcesses", enabled) as Promise<unknown>,
    setTrackDebugProcesses: (enabled: boolean) =>
      ipcRenderer.invoke("resource:setTrackDebugProcesses", enabled) as Promise<unknown>,
    setTrackRunProcesses: (enabled: boolean) =>
      ipcRenderer.invoke("resource:setTrackRunProcesses", enabled) as Promise<unknown>,
    onSample: (callback: (snapshot: unknown) => void) => {
      const listener = (_event: IpcRendererEvent, payload: unknown) => {
        callback(payload);
      };
      ipcRenderer.on("resource:sample", listener);
      return () => {
        ipcRenderer.off("resource:sample", listener);
      };
    },
  },
  events: {
    onBackendEvent: (callback: (event: unknown) => void) => {
      const listener = (_event: IpcRendererEvent, payload: unknown) => {
        callback(payload);
      };
      ipcRenderer.on("backend:event", listener);
      return () => {
        ipcRenderer.off("backend:event", listener);
      };
    },
    onAppCommand: (callback: (command: string) => void) => {
      const listener = (_event: IpcRendererEvent, command: string) => {
        callback(command);
      };
      ipcRenderer.on("app:command", listener);
      return () => {
        ipcRenderer.off("app:command", listener);
      };
    },
    onWorkspaceFileChanged: (callback: (event: unknown) => void) => {
      const listener = (_event: IpcRendererEvent, payload: unknown) => {
        callback(payload);
      };
      ipcRenderer.on("workspace:fileChanged", listener);
      return () => {
        ipcRenderer.off("workspace:fileChanged", listener);
      };
    },
    onWorkspaceOpenFolder: (callback: (path: string) => void) => {
      const listener = (_event: IpcRendererEvent, path: string) => {
        callback(path);
      };
      ipcRenderer.on("workspace:openFolder", listener);
      return () => {
        ipcRenderer.off("workspace:openFolder", listener);
      };
    },
    onTabContextCommand: (
      callback: (event: { action: string; path: string }) => void,
    ) => {
      const listener = (
        _event: IpcRendererEvent,
        payload: { action: string; path: string },
      ) => {
        callback(payload);
      };
      ipcRenderer.on("tab:contextCommand", listener);
      return () => {
        ipcRenderer.off("tab:contextCommand", listener);
      };
    },
  },
};

contextBridge.exposeInMainWorld("remlIDE", api);
