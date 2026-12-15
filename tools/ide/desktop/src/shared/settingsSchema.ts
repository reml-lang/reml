export const SETTINGS_SCHEMA_VERSION = 1;

export type EditorWordWrap = "off" | "on" | "wordWrapColumn" | "bounded";
export type PerformanceProfile = "full" | "balanced" | "light" | "manual";

export type RemlIDEUserSettings = {
  schemaVersion: number;
  performance: {
    profile: PerformanceProfile;
  };
  editor: {
    fontSize: number;
    tabSize: number;
    minimap: boolean;
    wordWrap: EditorWordWrap;
    smoothScrolling: boolean;
    autoSave: boolean;
    autoSaveDelayMs: number;
  };
  formatter: {
    formatOnSave: boolean;
  };
  lsp: {
    enabled: boolean;
    restartOnWorkspaceChange: boolean;
    capabilities: {
      hover: boolean;
      definition: boolean;
      references: boolean;
      documentSymbols: boolean;
      rename: boolean;
      formatting: boolean;
      codeActions: boolean;
      completion: boolean;
      semanticTokens: boolean;
      inlayHints: boolean;
      signatureHelp: boolean;
      workspaceSymbols: boolean;
    };
  };
  task: {
    autoSaveBeforeRun: boolean;
    defaultOutputChannel: "check" | "build" | "run" | "system";
    logRetentionLines: number;
  };
  projectIndex: {
    enabled: boolean;
    autoBuildOnWorkspaceOpen: boolean;
    incrementalUpdates: boolean;
    fallbackFullRebuild: boolean;
    maxWorkspaceSymbols: number;
  };
  git: {
    enabled: boolean;
    autoRefresh: boolean;
    refreshOnFileWatcher: boolean;
    refreshDebounceMs: number;
    decorations: boolean;
    graphEnabled: boolean;
    graphMaxCommits: number;
    graphShowRemotes: boolean;
    graphShowTags: boolean;
  };
  terminal: {
    enabled: boolean;
    autoStart: boolean;
    bufferLimitChars: number;
    fitOnResize: boolean;
  };
  search: {
    enabled: boolean;
    preloadFilesOnWorkspaceOpen: boolean;
    maxFileResults: number;
    maxTextResults: number;
  };
  resourceMonitor: {
    enabled: boolean;
    trackIdeProcesses: boolean;
    trackRunProcesses: boolean;
    trackDebugProcesses: boolean;
    trackTerminalProcesses: boolean;
    samplingIntervalMs: number;
    historySamples: number;
    warningCpuPercent: number;
    warningMemoryMb: number;
  };
  debug: {
    enabled: boolean;
    lldbDapPath: string;
    artifactsPreviewEnabled: boolean;
    disassemblyEnabled: boolean;
    maxVariableChildren: number;
  };
  output: {
    maxVisibleLogBytes: number;
  };
  decorations: {
    diagnostics: boolean;
    gitConflicts: boolean;
    breakpoints: boolean;
    executionLine: boolean;
    artifactMatches: boolean;
  };
  theme: {
    colorTheme: "dark";
  };
  keybindings: Record<string, string | null>;
};

export type RemlIDESettingsPatch = {
  schemaVersion?: number;
  performance?: Partial<RemlIDEUserSettings["performance"]>;
  editor?: Partial<RemlIDEUserSettings["editor"]>;
  formatter?: Partial<RemlIDEUserSettings["formatter"]>;
  lsp?: Partial<Omit<RemlIDEUserSettings["lsp"], "capabilities">> & {
    capabilities?: Partial<RemlIDEUserSettings["lsp"]["capabilities"]>;
  };
  task?: Partial<RemlIDEUserSettings["task"]>;
  projectIndex?: Partial<RemlIDEUserSettings["projectIndex"]>;
  git?: Partial<RemlIDEUserSettings["git"]>;
  terminal?: Partial<RemlIDEUserSettings["terminal"]>;
  search?: Partial<RemlIDEUserSettings["search"]>;
  resourceMonitor?: Partial<RemlIDEUserSettings["resourceMonitor"]>;
  debug?: Partial<RemlIDEUserSettings["debug"]>;
  output?: Partial<RemlIDEUserSettings["output"]>;
  decorations?: Partial<RemlIDEUserSettings["decorations"]>;
  theme?: Partial<RemlIDEUserSettings["theme"]>;
  keybindings?: Record<string, string | null>;
};

export const DEFAULT_USER_SETTINGS: RemlIDEUserSettings = {
  schemaVersion: SETTINGS_SCHEMA_VERSION,
  performance: {
    profile: "full",
  },
  editor: {
    fontSize: 13,
    tabSize: 2,
    minimap: false,
    wordWrap: "off",
    smoothScrolling: true,
    autoSave: false,
    autoSaveDelayMs: 1200,
  },
  formatter: {
    formatOnSave: false,
  },
  lsp: {
    enabled: true,
    restartOnWorkspaceChange: true,
    capabilities: {
      hover: true,
      definition: true,
      references: true,
      documentSymbols: true,
      rename: true,
      formatting: true,
      codeActions: true,
      completion: true,
      semanticTokens: true,
      inlayHints: true,
      signatureHelp: true,
      workspaceSymbols: true,
    },
  },
  task: {
    autoSaveBeforeRun: true,
    defaultOutputChannel: "check",
    logRetentionLines: 5000,
  },
  projectIndex: {
    enabled: true,
    autoBuildOnWorkspaceOpen: true,
    incrementalUpdates: true,
    fallbackFullRebuild: true,
    maxWorkspaceSymbols: 120,
  },
  git: {
    enabled: true,
    autoRefresh: true,
    refreshOnFileWatcher: true,
    refreshDebounceMs: 350,
    decorations: true,
    graphEnabled: true,
    graphMaxCommits: 30,
    graphShowRemotes: true,
    graphShowTags: true,
  },
  terminal: {
    enabled: true,
    autoStart: true,
    bufferLimitChars: 200_000,
    fitOnResize: true,
  },
  search: {
    enabled: true,
    preloadFilesOnWorkspaceOpen: true,
    maxFileResults: 160,
    maxTextResults: 500,
  },
  resourceMonitor: {
    enabled: true,
    trackIdeProcesses: true,
    trackRunProcesses: true,
    trackDebugProcesses: true,
    trackTerminalProcesses: true,
    samplingIntervalMs: 1000,
    historySamples: 60,
    warningCpuPercent: 200,
    warningMemoryMb: 512,
  },
  debug: {
    enabled: true,
    lldbDapPath: "",
    artifactsPreviewEnabled: true,
    disassemblyEnabled: true,
    maxVariableChildren: 200,
  },
  output: {
    maxVisibleLogBytes: 1_000_000,
  },
  decorations: {
    diagnostics: true,
    gitConflicts: true,
    breakpoints: true,
    executionLine: true,
    artifactMatches: true,
  },
  theme: {
    colorTheme: "dark",
  },
  keybindings: {},
};

export function normalizeUserSettings(value: unknown): RemlIDEUserSettings {
  const candidate = isRecord(value) ? value : {};
  const performance = isRecord(candidate.performance) ? candidate.performance : {};
  const editor = isRecord(candidate.editor) ? candidate.editor : {};
  const formatter = isRecord(candidate.formatter) ? candidate.formatter : {};
  const lsp = isRecord(candidate.lsp) ? candidate.lsp : {};
  const task = isRecord(candidate.task) ? candidate.task : {};
  const projectIndex = isRecord(candidate.projectIndex) ? candidate.projectIndex : {};
  const git = isRecord(candidate.git) ? candidate.git : {};
  const terminal = isRecord(candidate.terminal) ? candidate.terminal : {};
  const search = isRecord(candidate.search) ? candidate.search : {};
  const resourceMonitor = isRecord(candidate.resourceMonitor) ? candidate.resourceMonitor : {};
  const debug = isRecord(candidate.debug) ? candidate.debug : {};
  const output = isRecord(candidate.output) ? candidate.output : {};
  const decorations = isRecord(candidate.decorations) ? candidate.decorations : {};
  const keybindings = isRecord(candidate.keybindings) ? candidate.keybindings : {};

  return {
    schemaVersion: SETTINGS_SCHEMA_VERSION,
    performance: {
      profile: performanceProfileOr(
        performance.profile,
        DEFAULT_USER_SETTINGS.performance.profile,
      ),
    },
    editor: {
      fontSize: numberInRange(editor.fontSize, 10, 28, DEFAULT_USER_SETTINGS.editor.fontSize),
      tabSize: numberInRange(editor.tabSize, 1, 8, DEFAULT_USER_SETTINGS.editor.tabSize),
      minimap: booleanOr(editor.minimap, DEFAULT_USER_SETTINGS.editor.minimap),
      wordWrap: wordWrapOr(editor.wordWrap, DEFAULT_USER_SETTINGS.editor.wordWrap),
      smoothScrolling: booleanOr(
        editor.smoothScrolling,
        DEFAULT_USER_SETTINGS.editor.smoothScrolling,
      ),
      autoSave: booleanOr(editor.autoSave, DEFAULT_USER_SETTINGS.editor.autoSave),
      autoSaveDelayMs: numberInRange(
        editor.autoSaveDelayMs,
        300,
        10000,
        DEFAULT_USER_SETTINGS.editor.autoSaveDelayMs,
      ),
    },
    formatter: {
      formatOnSave: booleanOr(
        formatter.formatOnSave,
        DEFAULT_USER_SETTINGS.formatter.formatOnSave,
      ),
    },
    lsp: {
      enabled: booleanOr(lsp.enabled, DEFAULT_USER_SETTINGS.lsp.enabled),
      restartOnWorkspaceChange: booleanOr(
        lsp.restartOnWorkspaceChange,
        DEFAULT_USER_SETTINGS.lsp.restartOnWorkspaceChange,
      ),
      capabilities: normalizeLspCapabilities(lsp.capabilities),
    },
    task: {
      autoSaveBeforeRun: booleanOr(
        task.autoSaveBeforeRun,
        DEFAULT_USER_SETTINGS.task.autoSaveBeforeRun,
      ),
      defaultOutputChannel: outputChannelOr(
        task.defaultOutputChannel,
        DEFAULT_USER_SETTINGS.task.defaultOutputChannel,
      ),
      logRetentionLines: numberInRange(
        task.logRetentionLines,
        500,
        50000,
        DEFAULT_USER_SETTINGS.task.logRetentionLines,
      ),
    },
    projectIndex: {
      enabled: booleanOr(projectIndex.enabled, DEFAULT_USER_SETTINGS.projectIndex.enabled),
      autoBuildOnWorkspaceOpen: booleanOr(
        projectIndex.autoBuildOnWorkspaceOpen,
        DEFAULT_USER_SETTINGS.projectIndex.autoBuildOnWorkspaceOpen,
      ),
      incrementalUpdates: booleanOr(
        projectIndex.incrementalUpdates,
        DEFAULT_USER_SETTINGS.projectIndex.incrementalUpdates,
      ),
      fallbackFullRebuild: booleanOr(
        projectIndex.fallbackFullRebuild,
        DEFAULT_USER_SETTINGS.projectIndex.fallbackFullRebuild,
      ),
      maxWorkspaceSymbols: numberInRange(
        projectIndex.maxWorkspaceSymbols,
        10,
        1000,
        DEFAULT_USER_SETTINGS.projectIndex.maxWorkspaceSymbols,
      ),
    },
    git: {
      enabled: booleanOr(git.enabled, DEFAULT_USER_SETTINGS.git.enabled),
      autoRefresh: booleanOr(git.autoRefresh, DEFAULT_USER_SETTINGS.git.autoRefresh),
      refreshOnFileWatcher: booleanOr(
        git.refreshOnFileWatcher,
        DEFAULT_USER_SETTINGS.git.refreshOnFileWatcher,
      ),
      refreshDebounceMs: numberInRange(
        git.refreshDebounceMs,
        100,
        5000,
        DEFAULT_USER_SETTINGS.git.refreshDebounceMs,
      ),
      decorations: booleanOr(git.decorations, DEFAULT_USER_SETTINGS.git.decorations),
      graphEnabled: booleanOr(git.graphEnabled, DEFAULT_USER_SETTINGS.git.graphEnabled),
      graphMaxCommits: numberInRange(
        git.graphMaxCommits,
        30,
        1000,
        DEFAULT_USER_SETTINGS.git.graphMaxCommits,
      ),
      graphShowRemotes: booleanOr(
        git.graphShowRemotes,
        DEFAULT_USER_SETTINGS.git.graphShowRemotes,
      ),
      graphShowTags: booleanOr(git.graphShowTags, DEFAULT_USER_SETTINGS.git.graphShowTags),
    },
    terminal: {
      enabled: booleanOr(terminal.enabled, DEFAULT_USER_SETTINGS.terminal.enabled),
      autoStart: booleanOr(terminal.autoStart, DEFAULT_USER_SETTINGS.terminal.autoStart),
      bufferLimitChars: numberInRange(
        terminal.bufferLimitChars,
        10_000,
        2_000_000,
        DEFAULT_USER_SETTINGS.terminal.bufferLimitChars,
      ),
      fitOnResize: booleanOr(terminal.fitOnResize, DEFAULT_USER_SETTINGS.terminal.fitOnResize),
    },
    search: {
      enabled: booleanOr(search.enabled, DEFAULT_USER_SETTINGS.search.enabled),
      preloadFilesOnWorkspaceOpen: booleanOr(
        search.preloadFilesOnWorkspaceOpen,
        DEFAULT_USER_SETTINGS.search.preloadFilesOnWorkspaceOpen,
      ),
      maxFileResults: numberInRange(
        search.maxFileResults,
        10,
        5000,
        DEFAULT_USER_SETTINGS.search.maxFileResults,
      ),
      maxTextResults: numberInRange(
        search.maxTextResults,
        10,
        5000,
        DEFAULT_USER_SETTINGS.search.maxTextResults,
      ),
    },
    resourceMonitor: {
      enabled: booleanOr(resourceMonitor.enabled, DEFAULT_USER_SETTINGS.resourceMonitor.enabled),
      trackIdeProcesses: booleanOr(
        resourceMonitor.trackIdeProcesses,
        DEFAULT_USER_SETTINGS.resourceMonitor.trackIdeProcesses,
      ),
      trackRunProcesses: booleanOr(
        resourceMonitor.trackRunProcesses,
        DEFAULT_USER_SETTINGS.resourceMonitor.trackRunProcesses,
      ),
      trackDebugProcesses: booleanOr(
        resourceMonitor.trackDebugProcesses,
        DEFAULT_USER_SETTINGS.resourceMonitor.trackDebugProcesses,
      ),
      trackTerminalProcesses: booleanOr(
        resourceMonitor.trackTerminalProcesses,
        DEFAULT_USER_SETTINGS.resourceMonitor.trackTerminalProcesses,
      ),
      samplingIntervalMs: numberInRange(
        resourceMonitor.samplingIntervalMs,
        250,
        60_000,
        DEFAULT_USER_SETTINGS.resourceMonitor.samplingIntervalMs,
      ),
      historySamples: numberInRange(
        resourceMonitor.historySamples,
        1,
        1000,
        DEFAULT_USER_SETTINGS.resourceMonitor.historySamples,
      ),
      warningCpuPercent: numberInRange(
        resourceMonitor.warningCpuPercent,
        1,
        2000,
        DEFAULT_USER_SETTINGS.resourceMonitor.warningCpuPercent,
      ),
      warningMemoryMb: numberInRange(
        resourceMonitor.warningMemoryMb,
        1,
        1_000_000,
        DEFAULT_USER_SETTINGS.resourceMonitor.warningMemoryMb,
      ),
    },
    debug: {
      enabled: booleanOr(debug.enabled, DEFAULT_USER_SETTINGS.debug.enabled),
      lldbDapPath: stringOr(debug.lldbDapPath, DEFAULT_USER_SETTINGS.debug.lldbDapPath),
      artifactsPreviewEnabled: booleanOr(
        debug.artifactsPreviewEnabled,
        DEFAULT_USER_SETTINGS.debug.artifactsPreviewEnabled,
      ),
      disassemblyEnabled: booleanOr(
        debug.disassemblyEnabled,
        DEFAULT_USER_SETTINGS.debug.disassemblyEnabled,
      ),
      maxVariableChildren: numberInRange(
        debug.maxVariableChildren,
        20,
        2000,
        DEFAULT_USER_SETTINGS.debug.maxVariableChildren,
      ),
    },
    output: {
      maxVisibleLogBytes: numberInRange(
        output.maxVisibleLogBytes,
        10_000,
        5_000_000,
        DEFAULT_USER_SETTINGS.output.maxVisibleLogBytes,
      ),
    },
    decorations: {
      diagnostics: booleanOr(
        decorations.diagnostics,
        DEFAULT_USER_SETTINGS.decorations.diagnostics,
      ),
      gitConflicts: booleanOr(
        decorations.gitConflicts,
        DEFAULT_USER_SETTINGS.decorations.gitConflicts,
      ),
      breakpoints: booleanOr(
        decorations.breakpoints,
        DEFAULT_USER_SETTINGS.decorations.breakpoints,
      ),
      executionLine: booleanOr(
        decorations.executionLine,
        DEFAULT_USER_SETTINGS.decorations.executionLine,
      ),
      artifactMatches: booleanOr(
        decorations.artifactMatches,
        DEFAULT_USER_SETTINGS.decorations.artifactMatches,
      ),
    },
    theme: {
      colorTheme: "dark",
    },
    keybindings: normalizeKeybindings(keybindings),
  };
}

export function normalizeSettingsPatch(value: unknown): RemlIDESettingsPatch {
  const normalized = normalizeUserSettings(value);
  const candidate = isRecord(value) ? value : {};
  const patch: RemlIDESettingsPatch = {};

  if (isRecord(candidate.performance)) {
    patch.performance = normalized.performance;
  }
  if (isRecord(candidate.editor)) {
    patch.editor = normalized.editor;
  }
  if (isRecord(candidate.formatter)) {
    patch.formatter = normalized.formatter;
  }
  if (isRecord(candidate.lsp)) {
    patch.lsp = {
      enabled: normalized.lsp.enabled,
      restartOnWorkspaceChange: normalized.lsp.restartOnWorkspaceChange,
      capabilities: normalized.lsp.capabilities,
    };
  }
  if (isRecord(candidate.task)) {
    patch.task = normalized.task;
  }
  if (isRecord(candidate.projectIndex)) {
    patch.projectIndex = normalized.projectIndex;
  }
  if (isRecord(candidate.git)) {
    patch.git = normalized.git;
  }
  if (isRecord(candidate.terminal)) {
    patch.terminal = normalized.terminal;
  }
  if (isRecord(candidate.search)) {
    patch.search = normalized.search;
  }
  if (isRecord(candidate.resourceMonitor)) {
    patch.resourceMonitor = normalized.resourceMonitor;
  }
  if (isRecord(candidate.debug)) {
    patch.debug = normalized.debug;
  }
  if (isRecord(candidate.output)) {
    patch.output = normalized.output;
  }
  if (isRecord(candidate.decorations)) {
    patch.decorations = normalized.decorations;
  }
  if (isRecord(candidate.theme)) {
    patch.theme = normalized.theme;
  }
  if (isRecord(candidate.keybindings)) {
    patch.keybindings = normalized.keybindings;
  }

  return patch;
}

export function mergeSettings(
  userSettings: RemlIDEUserSettings,
  workspaceSettings: RemlIDESettingsPatch,
): RemlIDEUserSettings {
  return normalizeUserSettings({
    ...userSettings,
    performance: { ...userSettings.performance, ...workspaceSettings.performance },
    editor: { ...userSettings.editor, ...workspaceSettings.editor },
    formatter: { ...userSettings.formatter, ...workspaceSettings.formatter },
    lsp: {
      ...userSettings.lsp,
      ...workspaceSettings.lsp,
      capabilities: {
        ...userSettings.lsp.capabilities,
        ...workspaceSettings.lsp?.capabilities,
      },
    },
    task: { ...userSettings.task, ...workspaceSettings.task },
    projectIndex: { ...userSettings.projectIndex, ...workspaceSettings.projectIndex },
    git: { ...userSettings.git, ...workspaceSettings.git },
    terminal: { ...userSettings.terminal, ...workspaceSettings.terminal },
    search: { ...userSettings.search, ...workspaceSettings.search },
    resourceMonitor: {
      ...userSettings.resourceMonitor,
      ...workspaceSettings.resourceMonitor,
    },
    debug: { ...userSettings.debug, ...workspaceSettings.debug },
    output: { ...userSettings.output, ...workspaceSettings.output },
    decorations: { ...userSettings.decorations, ...workspaceSettings.decorations },
    theme: { ...userSettings.theme, ...workspaceSettings.theme },
    keybindings: {
      ...userSettings.keybindings,
      ...workspaceSettings.keybindings,
    },
  });
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value && typeof value === "object" && !Array.isArray(value));
}

function numberInRange(value: unknown, min: number, max: number, fallback: number) {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.max(min, Math.min(max, Math.round(value)));
}

function booleanOr(value: unknown, fallback: boolean) {
  return typeof value === "boolean" ? value : fallback;
}

function stringOr(value: unknown, fallback: string) {
  return typeof value === "string" ? value : fallback;
}

function performanceProfileOr(value: unknown, fallback: PerformanceProfile): PerformanceProfile {
  return value === "full" || value === "balanced" || value === "light" || value === "manual"
    ? value
    : fallback;
}

function normalizeLspCapabilities(value: unknown) {
  const capabilities = isRecord(value) ? value : {};
  const defaults = DEFAULT_USER_SETTINGS.lsp.capabilities;
  return {
    hover: booleanOr(capabilities.hover, defaults.hover),
    definition: booleanOr(capabilities.definition, defaults.definition),
    references: booleanOr(capabilities.references, defaults.references),
    documentSymbols: booleanOr(capabilities.documentSymbols, defaults.documentSymbols),
    rename: booleanOr(capabilities.rename, defaults.rename),
    formatting: booleanOr(capabilities.formatting, defaults.formatting),
    codeActions: booleanOr(capabilities.codeActions, defaults.codeActions),
    completion: booleanOr(capabilities.completion, defaults.completion),
    semanticTokens: booleanOr(capabilities.semanticTokens, defaults.semanticTokens),
    inlayHints: booleanOr(capabilities.inlayHints, defaults.inlayHints),
    signatureHelp: booleanOr(capabilities.signatureHelp, defaults.signatureHelp),
    workspaceSymbols: booleanOr(capabilities.workspaceSymbols, defaults.workspaceSymbols),
  };
}

function normalizeKeybindings(value: Record<string, unknown>) {
  return Object.fromEntries(
    Object.entries(value)
      .filter(([command, keybinding]) => command.length > 0 && keybinding !== undefined)
      .map(([command, keybinding]) => [
        command,
        typeof keybinding === "string" && keybinding.trim().length > 0
          ? keybinding.trim()
          : null,
      ]),
  );
}

function wordWrapOr(value: unknown, fallback: EditorWordWrap): EditorWordWrap {
  return value === "off" || value === "on" || value === "wordWrapColumn" || value === "bounded"
    ? value
    : fallback;
}

function outputChannelOr(
  value: unknown,
  fallback: RemlIDEUserSettings["task"]["defaultOutputChannel"],
) {
  return value === "check" || value === "build" || value === "run" || value === "system"
    ? value
    : fallback;
}
