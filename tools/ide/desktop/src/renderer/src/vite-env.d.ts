interface Window {
  remlIDE: {
    health: {
      check: () => Promise<{
        name: string;
        protocolVersion: number;
        status: string;
      }>;
    };
    workspace: {
      open: (path: string) => Promise<{
        rootPath: string;
      }>;
      selectFolder: () => Promise<string | null>;
      listTree: (rootPath: string) => Promise<
        Array<{
          name: string;
          path: string;
          isDir: boolean;
          children: unknown[];
        }>
      >;
      listChildren: (rootPath: string, parentPath: string) => Promise<
        Array<{
          name: string;
          path: string;
          isDir: boolean;
          children: unknown[];
        }>
      >;
      createFile: (rootPath: string, parentPath: string, name: string) => Promise<{
        path: string;
      }>;
      createDirectory: (rootPath: string, parentPath: string, name: string) => Promise<{
        path: string;
      }>;
      deleteEntry: (rootPath: string, targetPath: string) => Promise<void>;
      renameEntry: (rootPath: string, targetPath: string, newName: string) => Promise<{
        path: string;
      }>;
      searchFiles: (
        rootPath: string,
        query?: string,
        maxResults?: number,
      ) => Promise<
        Array<{
          path: string;
          name: string;
          score: number;
        }>
      >;
      searchText: (
        rootPath: string,
        query: string,
        caseSensitive?: boolean,
        wholeWord?: boolean,
        maxResults?: number,
      ) => Promise<
        Array<{
          path: string;
          line: number;
          column: number;
          preview: string;
        }>
      >;
    };
    projectIndex: {
      build: (rootPath: string) => Promise<{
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
      }>;
      status: () => Promise<{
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
      }>;
      benchmark: (rootPath: string, iterations?: number) => Promise<{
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
      }>;
      updateFile: (rootPath: string, path: string, content?: string) => Promise<{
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
      }>;
      removeFile: (rootPath: string, path: string) => Promise<{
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
      }>;
      benchmarkIncremental: (
        rootPath: string,
        path: string,
        content: string,
        iterations?: number,
      ) => Promise<{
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
      }>;
      searchSymbols: (query?: string, maxResults?: number) => Promise<{
        symbols: unknown[];
      }>;
      searchReferences: (
        rootPath: string,
        symbol: string,
        maxResults?: number,
        target?: { path: string; line: number; character: number },
      ) => Promise<{
        symbol: string;
        locations: unknown[];
      }>;
      renamePreview: (
        rootPath: string,
        symbol: string,
        newName: string,
        maxResults?: number,
        target?: { path: string; line: number; character: number },
      ) => Promise<{
        symbol: string;
        edit: unknown;
        locationCount: number;
      }>;
    };
    document: {
      open: (path: string) => Promise<{
        path: string;
        content: string;
      }>;
      save: (path: string, content: string) => Promise<{
        path: string;
      }>;
    };
    runConfig: {
      save: (rootPath: string, content: string) => Promise<{
        path: string;
      }>;
    };
    tab: {
      showContextMenu: (path: string, pinned: boolean) => Promise<void>;
    };
    task: {
      runCheck: (targetPath: string) => Promise<unknown>;
      runTests: (targetPath: string, workingDirectory: string | null, compatMain: boolean) => Promise<unknown>;
      engineInspect: () => Promise<unknown>;
      execute: (targetPath: string, options: unknown, runId?: string | null) => Promise<unknown>;
      buildRun: (targetPath: string, options?: unknown) => Promise<unknown>;
      debugBuild: (targetPath: string, options?: unknown) => Promise<unknown>;
      cancel: (runId?: string | null) => Promise<boolean>;
    };
    debug: {
      state: () => Promise<unknown>;
      start: (config: unknown) => Promise<unknown>;
      stop: () => Promise<void>;
      setBreakpoints: (path: string, breakpoints: unknown[]) => Promise<unknown>;
      continue: (threadId?: number) => Promise<void>;
      pause: (threadId?: number) => Promise<void>;
      stepOver: (threadId?: number) => Promise<void>;
      stepInto: (threadId?: number) => Promise<void>;
      stepOut: (threadId?: number) => Promise<void>;
      stackTrace: (threadId: number) => Promise<unknown>;
      scopes: (frameId: number) => Promise<unknown>;
      variables: (variablesReference: number) => Promise<unknown>;
      evaluate: (expression: string, frameId?: number, context?: "repl" | "watch") => Promise<unknown>;
      disassemble: (frameId?: number, instructionCount?: number, instructionOffset?: number) => Promise<unknown>;
      previewArtifactLocation: (
        artifactId: "llvm" | "assembly",
        path: string,
        frameLine: number,
        sourcePath?: string | null,
      ) => Promise<unknown>;
      onEvent: (callback: (event: unknown) => void) => () => void;
    };
    terminal: {
      create: (options: { cwd?: string | null; cols?: number; rows?: number }) => Promise<{
        id: string;
        shell: string;
        cwd: string;
        pid: number;
      }>;
      write: (id: string, data: string) => Promise<void>;
      resize: (id: string, cols: number, rows: number) => Promise<void>;
      kill: (id: string) => Promise<void>;
      onData: (callback: (event: { id: string; data: string }) => void) => () => void;
      onExit: (
        callback: (event: {
          id: string;
          exitCode: number | null;
          signal?: number | string | null;
        }) => void,
      ) => () => void;
    };
    git: {
      status: (rootPath: string) => Promise<{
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
      }>;
      graph: (
        rootPath: string,
        options?: {
          maxCount?: number;
          all?: boolean;
          branch?: string | null;
          includeRemotes?: boolean;
          includeTags?: boolean;
        },
      ) => Promise<{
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
      }>;
      commitFiles: (rootPath: string, commitHash: string) => Promise<{
        commitHash: string;
        files: Array<{
          path: string;
          originalPath?: string | null;
          status: "added" | "modified" | "deleted" | "renamed" | "copied" | "typechange" | "unknown";
        }>;
      }>;
      commitFileDiff: (rootPath: string, commitHash: string, path: string) => Promise<{
        commitHash: string;
        path: string;
        diff: string;
      }>;
      diff: (rootPath: string, path: string, staged?: boolean) => Promise<{
        path: string;
        diff: string;
      }>;
      showFile: (rootPath: string, path: string, revision?: string) => Promise<{
        path: string;
        content: string;
      }>;
      stage: (rootPath: string, path: string) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
      stageAll: (rootPath: string) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
      unstage: (rootPath: string, path: string) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
      unstageAll: (rootPath: string) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
      discard: (rootPath: string, path: string, untracked?: boolean) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
      applyPatch: (
        rootPath: string,
        patch: string,
        staged?: boolean,
        reverse?: boolean,
      ) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
      commit: (rootPath: string, message: string) => Promise<{
        success: boolean;
        stdout: string;
        stderr: string;
      }>;
    };
    file: {
      reveal: (path: string) => Promise<{ success: boolean }>;
    };
    lsp: {
      start: (workspaceRoot: string) => Promise<unknown>;
      state: () => Promise<unknown>;
      notifyDidOpen: (path: string, content: string, languageId?: string) => Promise<unknown>;
      notifyDidChange: (path: string, content: string) => Promise<unknown>;
      notifyDidSave: (path: string, content?: string) => Promise<unknown>;
      notifyDidClose: (path: string) => Promise<unknown>;
      drainDiagnostics: () => Promise<unknown>;
      requestHover: (path: string, line: number, character: number) => Promise<unknown>;
      requestDefinition: (path: string, line: number, character: number) => Promise<unknown>;
      requestReferences: (path: string, line: number, character: number) => Promise<unknown>;
      requestDocumentSymbols: (path: string) => Promise<unknown>;
      requestRename: (
        path: string,
        line: number,
        character: number,
        newName: string,
      ) => Promise<unknown>;
      requestFormatting: (path: string) => Promise<unknown>;
      requestRangeFormatting: (
        path: string,
        startLine: number,
        startCharacter: number,
        endLine: number,
        endCharacter: number,
      ) => Promise<unknown>;
      requestCodeActions: (path: string, line: number, character: number) => Promise<unknown>;
      requestCommandDryRun: (command: string, argumentsValue?: unknown[]) => Promise<unknown>;
      requestCompletion: (path: string, line: number, character: number) => Promise<unknown>;
      requestSignatureHelp: (path: string, line: number, character: number) => Promise<unknown>;
      requestInlayHints: (path: string) => Promise<unknown>;
      requestSemanticTokens: (path: string) => Promise<unknown>;
      requestWorkspaceSymbols: (query: string) => Promise<unknown>;
      requestExecuteCommand: (command: string, argumentsValue?: unknown[]) => Promise<unknown>;
    };
    settings: {
      readUser: () => Promise<unknown>;
      writeUser: (settings: unknown) => Promise<unknown>;
      readWorkspace: (rootPath: string) => Promise<unknown>;
      writeWorkspace: (rootPath: string, settings: unknown) => Promise<unknown>;
    };
    resource: {
      snapshot: () => Promise<unknown>;
      history: () => Promise<unknown>;
      setEnabled: (enabled: boolean) => Promise<unknown>;
      setSamplingInterval: (intervalMs: number) => Promise<unknown>;
      setHistorySamples: (historySamples: number) => Promise<unknown>;
      setTrackIdeProcesses: (enabled: boolean) => Promise<unknown>;
      setTrackTerminalProcesses: (enabled: boolean) => Promise<unknown>;
      setTrackDebugProcesses: (enabled: boolean) => Promise<unknown>;
      setTrackRunProcesses: (enabled: boolean) => Promise<unknown>;
      onSample: (callback: (snapshot: unknown) => void) => () => void;
    };
    events: {
      onBackendEvent: (callback: (event: unknown) => void) => () => void;
      onAppCommand: (callback: (command: string) => void) => () => void;
      onWorkspaceFileChanged: (callback: (event: unknown) => void) => () => void;
      onWorkspaceOpenFolder: (callback: (path: string) => void) => () => void;
      onTabContextCommand: (
        callback: (event: { action: string; path: string }) => void,
      ) => () => void;
    };
  };
}
