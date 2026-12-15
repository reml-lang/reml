import Editor, { DiffEditor, type OnMount } from "@monaco-editor/react";
import {
  Bug,
  Check,
  ChevronDown,
  ChevronRight,
  Columns2,
  Copy,
  Ellipsis,
  FileCode2,
  FilePlus2,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderTree,
  GitBranch,
  Info,
  ListChecks,
  PanelBottom,
  PanelBottomClose,
  PanelBottomOpen,
  PanelLeftClose,
  PanelRightClose,
  Pencil,
  Play,
  RefreshCw,
  Search as SearchIcon,
  Settings,
  Square,
  SquareChartGantt,
  SquareTerminal,
  TriangleAlert,
  Trash2,
} from "lucide-react";
import type {
  editor as MonacoEditorApi,
  languages as MonacoLanguages,
} from "monaco-editor";
import { MarkerSeverity } from "monaco-editor";
import type { KeyboardEvent, MouseEvent as ReactMouseEvent } from "react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { IDELayout } from "./components/layout/IDELayout";
import {
  flattenDocumentSymbols,
  toDocumentSymbolPaletteItems,
  toReferenceListItems,
  type DocumentSymbolPaletteItem,
} from "./actions/lspResultMappers";
import { useWorkspaceEntryActions } from "./actions/workspaceEntryActions";
import { PanelShell } from "./components/layout/PanelShell";
import {
  CommandPalette,
  type CommandPaletteItem,
  type CommandPaletteLabels,
} from "./components/command/CommandPalette";
import type { BottomTab, TaskPhase } from "./components/layout/bottomPanelTypes";
import {
  StatusBar,
} from "./components/layout/StatusBar";
import {
  buildStatusBarItems,
  type StatusBarModelLabels,
} from "./components/layout/statusBarModel";
import { EditorArea, type EditorAreaLabels } from "./components/editor/EditorArea";
import {
  DebugPanel,
  type DebugArtifactItem,
  type DebugPanelLabels,
} from "./components/debug/DebugPanel";
import { PeekReferencesPanel } from "./components/editor/PeekReferencesPanel";
import {
  RenameSymbolModal,
  type RenameSymbolModalLabels,
  type RenamePreview,
} from "./components/editor/RenameSymbolModal";
import {
  CodeActionModal,
  type CodeActionModalLabels,
  type CodeActionPreviewItem,
} from "./components/editor/CodeActionModal";
import {
  WorkspaceWelcome,
  type WorkspaceHealthActionId,
  type WorkspaceHealthItem,
  type WorkspaceWelcomeLabels,
} from "./components/workspace/WorkspaceWelcome";
import {
  OutputPanel,
  type OutputPanelLabels,
} from "./components/panels/OutputPanel";
import {
  ProblemsPanel,
  type ProblemsPanelLabels,
} from "./components/panels/ProblemsPanel";
import {
  RunConfigurationPanel,
  type RunConfigurationLastResult,
  type RunConfigurationPanelLabels,
} from "./components/panels/RunConfigurationPanel";
import { SearchPanel, type SearchPanelLabels } from "./components/panels/SearchPanel";
import {
  SourceControlPanel,
  type SourceControlDiffMode,
  type SourceControlPanelLabels,
  type SourceControlViewMode,
} from "./components/panels/SourceControlPanel";
import {
  INITIAL_TERMINAL_SESSION,
  TerminalPanel,
  type TerminalPanelLabels,
  type TerminalSessionState,
} from "./components/panels/TerminalPanel";
import { ReplacePreviewModal } from "./components/search/ReplacePreviewModal";
import { RightSidebar, type RightSidebarLabels } from "./components/sidebar/RightSidebar";
import {
  ProjectInspectorPanel,
  type ProjectInspectorLabels,
} from "./components/sidebar/ProjectInspectorPanel";
import { SettingsModal } from "./components/settings/SettingsModal";
import { ToastViewport } from "./components/toast/ToastViewport";
import {
  ConfirmDialog,
  TextInputDialog,
  type ConfirmDialogState,
  type TextInputDialogState,
} from "./components/modal/PromptModals";
import {
  gitCommit,
  gitCommitFileDiff,
  gitApplyPatch,
  gitDiscard,
  gitDiff,
  gitShowFile,
  gitStage,
  gitStageAll,
  healthCheck,
  gitStatus,
  gitUnstage,
  gitUnstageAll,
  revealFile,
  workspaceListChildren,
  workspaceSearchFiles,
  workspaceSearchText,
  projectIndexBuild,
  projectIndexRemoveFile,
  projectIndexRenamePreview,
  projectIndexSearchReferences,
  projectIndexSearchSymbols,
  projectIndexUpdateFile,
  documentOpen as documentOpenFile,
  documentSave as documentSaveFile,
  runConfigSave,
  debugContinue,
  debugDisassemble,
  debugEvaluate,
  debugPause,
  debugScopes,
  debugSetBreakpoints,
  debugStart,
  debugState,
  debugStepInto,
  debugStepOut,
  debugStepOver,
  debugStop,
  debugPreviewArtifactLocation,
  debugVariables,
  onDebugEvent,
  taskBuildRun,
  taskEngineInspect,
  taskExecute,
  taskCancel,
  taskDebugBuild,
  taskRunCheck,
  taskRunTests,
  terminalKill,
  lspDrainDiagnostics,
  lspNotifyDidClose,
  lspNotifyDidChange,
  lspNotifyDidOpen,
  lspNotifyDidSave,
  lspRequestCompletion,
  lspRequestCommandDryRun,
  lspRequestCodeActions,
  lspRequestDefinition,
  lspRequestDocumentSymbols,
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
  onAppCommand,
  onTabContextCommand,
  onWorkspaceFileChanged,
  onWorkspaceOpenFolder,
  resourceOnSample,
  showTabContextMenu,
  workspaceSelectFolder,
  type BackendHealth,
} from "./electron";
import { ensureRemlLanguage, REML_LANGUAGE_ID } from "./language/remlLanguage";
import {
  isRemlCodePath,
  languageIdForPath,
  lspLanguageIdForPath,
} from "./language/fileLanguage";
import {
  applyTextEdits,
  normalizeWorkspaceEdit,
  type NormalizedWorkspaceEdit,
} from "./lib/workspaceEdit";
import {
  dedupeProblems,
  lspDiagnosticsToProblems,
  taskIssuesToProblems,
} from "./lib/problemEntries";
import {
  deriveBuildIssues,
  deriveCheckIssues,
  deriveExecutionIssues,
  deriveRunIssues,
} from "./lib/taskIssues";
import { applyMonacoTheme, setupMonacoEnvironment } from "./monacoEnvironment";
import {
  COMMAND_DEFINITIONS,
  type CommandId,
} from "../../shared/commandRegistry";
import {
  findOrganizableUseBlock,
  hasImportBinding,
  hasImportLine,
  importBindingConflicts,
  importBindingOccurrences,
  importBindingsFromLine,
  importInsertLine,
  importLineForSymbol,
  nextImportAlias,
  organizeImportLines,
  renameImportBindingInLine,
} from "../../shared/codeActionModel.mjs";
import {
  commandActionWorkspacePolicy,
  commandDryRunPreviewWorkspaceEdits,
} from "../../shared/codeActionCommandProtocol.mjs";
import {
  namespaceSpecTarget,
  stdlibSpecTarget,
} from "../../shared/docsSpecMapping.mjs";
import { PROJECT_INDEX_DIAGNOSTIC_SCHEMA_ID } from "../../shared/diagnosticModel.mjs";
import {
  commandKeybindingMap,
  detectKeybindingConflicts,
  effectiveKeybinding,
} from "../../shared/keybindings";
import type { RemlIDEUserSettings } from "../../shared/settingsSchema";
import {
  createCurrentFileRunConfiguration,
  parseRunConfigurations,
  runConfigurationsPath,
  serializeRunConfigurations,
} from "../../shared/runConfigurationModel";
import {
  findAssemblyDebugLocationLineInContent,
  findLlvmDebugLocationLineInContent,
  normalizeDebugArtifactPath,
  uniqueSortedLineIndexes,
  type DebugLocationMatch,
} from "../../shared/debugArtifactLocation";
import { useDiagnosticsStore } from "./stores/diagnosticsStore";
import { useBreakpointStore } from "./stores/breakpointStore";
import { useDebugSessionStore } from "./stores/debugSessionStore";
import {
  PRIMARY_GROUP_ID,
  SECONDARY_GROUP_ID,
  useEditorGroupStore,
} from "./stores/editorGroupStore";
import { useEditorStore } from "./stores/editorStore";
import {
  useExecutionStore,
  type OutputChannel,
  type TaskPhase as ExecutionTaskPhase,
} from "./stores/executionStore";
import { useLayoutStore } from "./stores/layoutStore";
import { useSettingsStore } from "./stores/settingsStore";
import { useSessionStore } from "./stores/sessionStore";
import { useToastStore } from "./stores/toastStore";
import { useGitGraphStore } from "./stores/gitGraphStore";
import {
  INITIAL_WORKSPACE_PATH,
  useWorkspaceStore,
} from "./stores/workspaceStore";
import { useResourceMonitorStore } from "./stores/resourceMonitorStore";
import type { ResourceSnapshot } from "../../shared/resourceMonitorModel";
import type {
  LspDiagnosticItem,
  LspCompletionItem,
  LspDefinitionLocation,
  LspDocumentSymbolItem,
  GitStatusResult,
  GitStatusEntry,
  DiffHunk,
  LspServerCapabilities,
  ProblemEntry,
  EditorTab,
  ProjectIndexedLocation,
  ProjectIndexedSymbol,
  ProjectIndexBuildResult,
  ProjectIndexStatus,
  ReferenceListItem,
  RunConfiguration,
  TaskEventPayload,
  CheckResult,
  BuildRunResult,
  WorkspaceFileSearchResult,
  WorkspaceTextSearchResult,
  WorkspaceTreeNode,
  DebugBuildResult,
  DebugDisassembledInstruction,
  DebugEvent,
  DebugStackFrame,
  ExecutionEngineDescriptor,
} from "./types";

const GIT_GRAPH_PAGE_SIZE = 30;

type LoadState =
  | { phase: "loading" }
  | { phase: "ready"; health: BackendHealth }
  | { phase: "error"; message: string };

type LspCapabilityToggle =
  | "hover"
  | "definition"
  | "references"
  | "documentSymbols"
  | "rename"
  | "formatting"
  | "codeActions"
  | "completion"
  | "semanticTokens"
  | "inlayHints"
  | "signatureHelp"
  | "workspaceSymbols";

type CommandPaletteMode = "files" | "commands" | "documentSymbols" | "workspaceSymbols" | "line" | "help";

type NavigationLocation = {
  path: string;
  line: number;
  column: number;
};

type RevealedOutputProblem = {
  outputChannel: OutputChannel;
  path: string;
  line: number;
  column: number;
  sourceLabel: string;
  freshness: ProblemEntry["freshness"];
  updatedAt?: string | null;
  stage?: string | null;
  message: string;
  kind?: string | null;
  streamChannel?: string | null;
  runId?: string | null;
  logLineStart?: number | null;
  logLineEnd?: number | null;
};

type GitDiffView = {
  path: string;
  mode: SourceControlDiffMode;
  changeKind: "deleted" | "renamed" | null;
  original: string;
  modified: string;
};

type SourceControlDiffNoticeKind = "binary" | "large" | "noHunks";

type LeftSidebarTab = "explorer" | "search" | "sourceControl";
type RightSidebarTab = "debug" | "project" | "info";

type SidebarLabels = {
  filesTitle: string;
  leftTabList: string;
  leftActions: string;
  closeLeft: string;
  explorer: string;
  explorerMoreActions: string;
  explorerFoldersView: string;
  sourceControlMoreActions: string;
  sourceControl: string;
  search: string;
  rightTabList: string;
  rightActions: string;
  closeRight: string;
  settings: string;
  debug: string;
  project: string;
  info: string;
};

type CommandPaletteDynamicLabels = {
  openTabsGroup: string;
  problemsGroup: string;
  filesGroup: string;
  textSearchGroup: string;
  documentSymbolsGroup: string;
  workspaceSymbolsGroup: string;
  helpGroup: string;
  lineJumpGroup: string;
  switchTab: (title: string) => string;
  dirty: string;
  saved: string;
  recent: string;
  match: string;
  symbol: string;
  quickOpenHelp: string;
  quickOpenDescription: string;
  problemsHelp: string;
  problemsDescription: string;
  goToLine: (line: number) => string;
};

type ProjectIndexTelemetry = {
  fullBuildCount: number;
  updateCount: number;
  removeCount: number;
  fallbackCount: number;
  lastOperation: string;
  lastPath: string | null;
  lastDurationMs: number;
};

type DebugPreflightStatus = "pending" | "ok" | "warning" | "error";

type DebugPreflightItem = {
  id: string;
  label: string;
  status: DebugPreflightStatus;
  detail?: string;
};

type DebugExpressionStatus = "pending" | "ok" | "error";

type DebugConsoleEntry = {
  id: string;
  expression: string;
  status: DebugExpressionStatus;
  result?: string;
  type?: string;
  error?: string;
};

type DebugWatchExpression = DebugConsoleEntry;

type ActiveRunConfigurationTask = {
  configId: string;
  action: RunConfigurationLastResult["action"];
  startedAt: number;
  cancelled: boolean;
};

type RunConfigurationRuntimeOptions = Pick<
  RunConfiguration,
  "args" | "env" | "cwd" | "stdin" | "timeoutMs" | "debugInfo" | "emitAssembly"
> & {
  keepArtifacts?: boolean;
  optimization?: string;
};

type DebugBuildArtifacts = {
  targetPath: string;
  buildDir: string;
  mirPath: string;
  llvmPath: string;
  assemblyPath?: string | null;
  executablePath: string;
};

type DebugArtifactLocationPreview = {
  status: "matched" | "nearest" | "missing" | "unknown";
  detail: string;
  path?: string;
  lineIndex?: number;
  lineIndexes?: number[];
  exact?: boolean;
};

type DebugArtifactDocumentCacheEntry = {
  path: string;
  content: string;
};

type DebugDisassemblyDocument = {
  path: string;
  title: string;
  content: string;
  currentLineIndex?: number;
};

function toDebugBuildArtifacts(result: DebugBuildResult): DebugBuildArtifacts {
  return {
    targetPath: result.targetPath,
    buildDir: result.buildDir,
    mirPath: result.mirPath,
    llvmPath: result.llvmPath,
    assemblyPath: result.assemblyPath,
    executablePath: result.executablePath,
  };
}

function debugDisassemblyPath(buildDir: string | undefined, rootPath: string | null, frameId: number) {
  const baseDir = buildDir || (rootPath ? `${rootPath.replace(/\/+$/, "")}/.reml-debug` : "/tmp/reml-debug");
  return `${baseDir.replace(/\/+$/, "")}/current-frame-${frameId}.disasm.s`;
}

function formatDebugDisassembly(
  frame: DebugStackFrame,
  memoryReference: string,
  instructions: DebugDisassembledInstruction[],
) {
  const header = [
    `# Reml IDE disassembly`,
    `# frame: ${frame.name} (${frame.id})`,
    `# source: ${frame.sourcePath ?? "unknown"}:${frame.line}:${frame.column}`,
    `# pc: ${memoryReference}`,
    "",
  ];
  const body = instructions.length > 0
    ? instructions.map((instruction) => formatDebugDisassemblyInstruction(instruction))
    : ["# no disassembly instructions returned"];
  return [...header, ...body, ""].join("\n");
}

function formatDebugDisassemblyInstruction(instruction: DebugDisassembledInstruction) {
  const address = instruction.address ? `${instruction.address}:` : "";
  const symbol = instruction.symbol ? ` <${instruction.symbol}>` : "";
  const location = instruction.location ? ` # ${instruction.location}` : "";
  return `${address.padEnd(20)}${instruction.instruction}${symbol}${location}`.trimEnd();
}

function findDebugDisassemblyCurrentLineIndex(content: string, memoryReference?: string | null) {
  if (!memoryReference) {
    return null;
  }
  const normalizedReference = memoryReference.toLowerCase();
  const lines = content.split(/\r?\n/);
  const lineIndex = lines.findIndex((line) => line.toLowerCase().includes(normalizedReference));
  return lineIndex >= 0 ? lineIndex : null;
}

declare global {
  interface Window {
    __remlIdeTest?: {
      openVirtualWorkspace: (rootPath: string, files: Array<{ path: string; content: string }>) => void;
      publishDiagnostics: (events: Array<{ uri: string; diagnostics: LspDiagnosticItem[] }>) => void;
      setCheckResult: (result: CheckResult) => void;
      setBuildRunResult: (result: BuildRunResult) => void;
      setExecutionEngineDescriptors: (descriptors: ExecutionEngineDescriptor[]) => void;
      startTask: (task: "check" | "build" | "run", targetPath: string) => void;
      invalidateTaskResultsForPath: (path: string) => void;
      setResourceSnapshot: (snapshot: ResourceSnapshot) => void;
      publishDebugEvents: (events: DebugEvent[]) => void;
      setDebugArtifacts: (artifacts: DebugBuildArtifacts) => void;
      setDebugDisassembly: (content: string | null) => void;
      activeModelLanguage: () => string | null;
      activeModelValue: () => string | null;
      activeCursorPosition: () => { lineNumber: number; column: number } | null;
      setActiveModelValue: (content: string) => boolean;
      saveActiveDocument: () => Promise<void>;
      setCursor: (lineNumber: number, column: number) => boolean;
      buildProjectIndex: () => Promise<void>;
      closeDocument: (path: string) => void;
      closeWorkspace: () => void;
      toggleBreakpoint: (lineNumber: number) => boolean;
      breakpointsByPath: () => Record<string, Array<{ line: number; enabled?: boolean; verified?: boolean }>>;
      activeBreakpointGlyphCount: () => number;
    };
  }
}

type DiagnosticsSummary = {
  errors: number;
  warnings: number;
  infos: number;
  stale: number;
  running: number;
};

const EMPTY_DIAGNOSTICS_SUMMARY: DiagnosticsSummary = {
  errors: 0,
  warnings: 0,
  infos: 0,
  stale: 0,
  running: 0,
};
const SOURCE_CONTROL_DIFF_DISPLAY_LIMIT = 180_000;

export function App() {
  const [state, setState] = useState<LoadState>({ phase: "loading" });
  const [activeBottomTab, setActiveBottomTab] = useState<BottomTab>(
    () => normalizeBottomTab(useSessionStore.getState().bottomTab),
  );
  const [bottomPanelOpen, setBottomPanelOpen] = useState(true);
  const [activeLeftSidebarTab, setActiveLeftSidebarTab] =
    useState<LeftSidebarTab>("explorer");
  const [activeRightSidebarTab, setActiveRightSidebarTab] =
    useState<RightSidebarTab>("info");
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [renameModalOpen, setRenameModalOpen] = useState(false);
  const [renamePreview, setRenamePreview] = useState<RenamePreview | null>(null);
  const [renameLoading, setRenameLoading] = useState(false);
  const [renameError, setRenameError] = useState<string | null>(null);
  const [codeActionModalOpen, setCodeActionModalOpen] = useState(false);
  const [codeActionItems, setCodeActionItems] = useState<CodeActionPreviewItem[]>([]);
  const [codeActionSelection, setCodeActionSelection] = useState(0);
  const [codeActionProblemMessage, setCodeActionProblemMessage] = useState<string | null>(null);
  const [codeActionProblem, setCodeActionProblem] = useState<ProblemEntry | null>(null);
  const [revealedOutputProblem, setRevealedOutputProblem] = useState<RevealedOutputProblem | null>(null);
  const [confirmDialog, setConfirmDialog] = useState<ConfirmDialogState | null>(null);
  const [textInputDialog, setTextInputDialog] = useState<TextInputDialogState | null>(null);
  const [commandQuery, setCommandQuery] = useState("");
  const [commandSelection, setCommandSelection] = useState(0);
  const [editorDecorationRevision, setEditorDecorationRevision] = useState(0);
  const [fileSearchResults, setFileSearchResults] = useState<WorkspaceFileSearchResult[]>([]);
  const [textSearchResults, setTextSearchResults] = useState<WorkspaceTextSearchResult[]>([]);
  const [searchPanelQuery, setSearchPanelQuery] = useState("");
  const [searchReplaceText, setSearchReplaceText] = useState("");
  const [searchCaseSensitive, setSearchCaseSensitive] = useState(false);
  const [searchWholeWord, setSearchWholeWord] = useState(false);
  const [searchRegex, setSearchRegex] = useState(false);
  const [searchIncludePattern, setSearchIncludePattern] = useState("");
  const [searchExcludePattern, setSearchExcludePattern] = useState("");
  const [searchStatus, setSearchStatus] = useState("Workspace search 未実行");
  const [replacePreviewOpen, setReplacePreviewOpen] = useState(false);
  const [gitStatusResult, setGitStatusResult] = useState<GitStatusResult | null>(null);
  const [testRunOutput, setTestRunOutput] = useState<string | null>(null);
  const [gitStatusText, setGitStatusText] = useState("Git status 未取得");
  const [gitSelectedPath, setGitSelectedPath] = useState<string | null>(null);
  const [sourceControlViewMode, setSourceControlViewMode] = useState<SourceControlViewMode>("changes");
  const [gitGraphBranchFilter, setGitGraphBranchFilter] = useState("");
  const [gitGraphSearchQuery, setGitGraphSearchQuery] = useState("");
  const [gitDiffMode, setGitDiffMode] = useState<SourceControlDiffMode>("unstaged");
  const [gitDiffByMode, setGitDiffByMode] = useState<Record<SourceControlDiffMode, string>>({
    staged: "",
    unstaged: "",
  });
  const [gitDiffText, setGitDiffText] = useState("");
  const [gitDiffNotice, setGitDiffNotice] = useState<string | null>(null);
  const [gitDiffHunks, setGitDiffHunks] = useState<DiffHunk[]>([]);
  const [gitDiffView, setGitDiffView] = useState<GitDiffView | null>(null);
  const [gitCommitMessage, setGitCommitMessage] = useState("");
  const [gitCommitStatus, setGitCommitStatus] = useState("変更を stage して commit できます");
  const [runConfigurations, setRunConfigurations] = useState<RunConfiguration[]>([]);
  const [selectedRunConfigurationId, setSelectedRunConfigurationId] = useState("");
  const [runConfigurationStatus, setRunConfigurationStatus] = useState(() =>
    runConfigurationStatusText("notLoaded"),
  );
  const [runConfigurationLastResults, setRunConfigurationLastResults] = useState<
    Partial<Record<string, RunConfigurationLastResult>>
  >({});
  const [executionEngineDescriptors, setExecutionEngineDescriptors] = useState<ExecutionEngineDescriptor[]>([]);
  const [debugPreflightItems, setDebugPreflightItems] = useState<DebugPreflightItem[]>([]);
  const [debugBuildArtifacts, setDebugBuildArtifacts] = useState<DebugBuildArtifacts | null>(null);
  const [debugArtifactLocationPreview, setDebugArtifactLocationPreview] = useState<
    Partial<Record<DebugArtifactItem["id"], DebugArtifactLocationPreview>>
  >({});
  const [debugConsoleEntries, setDebugConsoleEntries] = useState<DebugConsoleEntry[]>([]);
  const [debugWatchExpressions, setDebugWatchExpressions] = useState<DebugWatchExpression[]>([]);
  const [terminalSession, setTerminalSession] = useState<TerminalSessionState>(
    INITIAL_TERMINAL_SESSION,
  );
  const [navigationBackStack, setNavigationBackStack] = useState<NavigationLocation[]>([]);
  const [navigationForwardStack, setNavigationForwardStack] = useState<NavigationLocation[]>([]);
  const [documentSymbolItems, setDocumentSymbolItems] = useState<DocumentSymbolPaletteItem[]>([]);
  const [documentSymbolTree, setDocumentSymbolTree] = useState<LspDocumentSymbolItem[]>([]);
  const [documentSymbolPath, setDocumentSymbolPath] = useState<string | null>(null);
  const [workspaceSymbolItems, setWorkspaceSymbolItems] = useState<DocumentSymbolPaletteItem[]>([]);
  const [projectIndexStatus, setProjectIndexStatus] = useState<ProjectIndexStatus>({
    state: "empty",
    fileCount: 0,
    remlFileCount: 0,
    symbolCount: 0,
    dependencyCount: 0,
    skippedLargeFiles: 0,
    truncated: false,
    durationMs: 0,
  });
  const [projectIndexTelemetry, setProjectIndexTelemetry] = useState<ProjectIndexTelemetry>({
    fullBuildCount: 0,
    updateCount: 0,
    removeCount: 0,
    fallbackCount: 0,
    lastOperation: "none",
    lastPath: null,
    lastDurationMs: 0,
  });
  const [referenceItems, setReferenceItems] = useState<ReferenceListItem[]>([]);
  const [referenceStatus, setReferenceStatus] = useState("References 未取得");
  const [peekReferencesOpen, setPeekReferencesOpen] = useState(false);
  const [lspStatus, setLspStatus] = useState("LSP 未起動");
  const [serverCapabilities, setServerCapabilities] = useState<Partial<LspServerCapabilities>>({});
  const [editorSelection, setEditorSelection] = useState("未選択");
  const [editorCursorLabel, setEditorCursorLabel] = useState<string | null>(null);
  const [editorContextMenu, setEditorContextMenu] = useState<{
    groupId: string;
    x: number;
    y: number;
  } | null>(null);
  const explorerSize = useLayoutStore((store) => store.explorerSize);
  const rightSize = useLayoutStore((store) => store.rightSize);
  const bottomSize = useLayoutStore((store) => store.bottomSize);
  const leftSidebarOpen = useLayoutStore((store) => store.leftSidebarOpen);
  const rightSidebarOpen = useLayoutStore((store) => store.rightSidebarOpen);
  const setExplorerSize = useLayoutStore((store) => store.setExplorerSize);
  const setRightSize = useLayoutStore((store) => store.setRightSize);
  const setBottomSize = useLayoutStore((store) => store.setBottomSize);
  const setLeftSidebarOpen = useLayoutStore((store) => store.setLeftSidebarOpen);
  const setRightSidebarOpen = useLayoutStore((store) => store.setRightSidebarOpen);
  const resetLayout = useLayoutStore((store) => store.resetLayout);
  const splitEditorOpen = useEditorGroupStore((store) => store.splitEditorOpen);
  const splitDirection = useEditorGroupStore((store) => store.splitDirection);
  const secondaryActivePath = useEditorGroupStore((store) => store.secondaryActivePath);
  const setSecondaryActivePath = useEditorGroupStore((store) => store.setSecondaryActivePath);
  const openSplitEditor = useEditorGroupStore((store) => store.openSplitEditor);
  const toggleSplitEditor = useEditorGroupStore((store) => store.toggleSplitEditor);
  const closeSplitEditor = useEditorGroupStore((store) => store.closeSplitEditor);
  const userSettings = useSettingsStore((store) => store.effectiveSettings);
  const settingsStatus = useSettingsStore((store) => store.status);
  const settingsError = useSettingsStore((store) => store.error);
  const loadUserSettings = useSettingsStore((store) => store.loadUserSettings);
  const loadWorkspaceSettings = useSettingsStore((store) => store.loadWorkspaceSettings);
  const patchUserSettings = useSettingsStore((store) => store.patchUserSettings);
  const resetUserSettings = useSettingsStore((store) => store.resetUserSettings);
  const resourceSnapshotState = useResourceMonitorStore((store) => store.snapshot);
  const loadResourceSnapshot = useResourceMonitorStore((store) => store.loadSnapshot);
  const applyResourceSnapshot = useResourceMonitorStore((store) => store.applySnapshot);
  const setResourceMonitorEnabled = useResourceMonitorStore((store) => store.setEnabled);
  const setResourceMonitorSamplingInterval = useResourceMonitorStore(
    (store) => store.setSamplingInterval,
  );
  const setResourceMonitorHistorySamples = useResourceMonitorStore(
    (store) => store.setHistorySamples,
  );
  const setResourceMonitorTrackIdeProcesses = useResourceMonitorStore(
    (store) => store.setTrackIdeProcesses,
  );
  const setResourceMonitorTrackTerminalProcesses = useResourceMonitorStore(
    (store) => store.setTrackTerminalProcesses,
  );
  const setResourceMonitorTrackDebugProcesses = useResourceMonitorStore(
    (store) => store.setTrackDebugProcesses,
  );
  const setResourceMonitorTrackRunProcesses = useResourceMonitorStore(
    (store) => store.setTrackRunProcesses,
  );
  const gitGraphStatus = useGitGraphStore((store) => store.status);
  const gitGraphResult = useGitGraphStore((store) => store.graph);
  const gitGraphError = useGitGraphStore((store) => store.error);
  const selectedGitGraphCommitHash = useGitGraphStore((store) => store.selectedCommitHash);
  const gitGraphCommitFilesStatus = useGitGraphStore((store) => store.commitFilesStatus);
  const gitGraphCommitFiles = useGitGraphStore((store) => store.commitFiles);
  const gitGraphCommitFilesError = useGitGraphStore((store) => store.commitFilesError);
  const gitGraphMaxCount = useGitGraphStore((store) => store.maxCount);
  const loadGitGraph = useGitGraphStore((store) => store.loadGraph);
  const loadGitGraphCommitFiles = useGitGraphStore((store) => store.loadCommitFiles);
  const selectGitGraphCommit = useGitGraphStore((store) => store.selectCommit);
  const clearGitGraph = useGitGraphStore((store) => store.clear);
  const workspacePath = useWorkspaceStore((store) => store.inputPath);
  const rootPath = useWorkspaceStore((store) => store.rootPath);
  const tree = useWorkspaceStore((store) => store.tree);
  const workspaceStatus = useWorkspaceStore((store) => store.status);
  const openWorkspace = useWorkspaceStore((store) => store.openWorkspace);
  const closeWorkspace = useWorkspaceStore((store) => store.closeWorkspace);
  const reloadTree = useWorkspaceStore((store) => store.reloadTree);
  const tabs = useEditorStore((store) => store.tabs);
  const activePath = useEditorStore((store) => store.activePath);
  const editorStatus = useEditorStore((store) => store.status);
  const openDocument = useEditorStore((store) => store.openDocument);
  const openVirtualDocument = useEditorStore((store) => store.openVirtualDocument);
  const setActivePath = useEditorStore((store) => store.setActivePath);
  const closeTab = useEditorStore((store) => store.closeTab);
  const closeSavedTabs = useEditorStore((store) => store.closeSavedTabs);
  const closeOtherTabs = useEditorStore((store) => store.closeOtherTabs);
  const closeTabsToRight = useEditorStore((store) => store.closeTabsToRight);
  const reorderTab = useEditorStore((store) => store.reorderTab);
  const togglePinnedTab = useEditorStore((store) => store.togglePinnedTab);
  const pinTab = useEditorStore((store) => store.pinTab);
  const removePath = useEditorStore((store) => store.removePath);
  const removePathTree = useEditorStore((store) => store.removePathTree);
  const renamePath = useEditorStore((store) => store.renamePath);
  const renamePathTree = useEditorStore((store) => store.renamePathTree);
  const updateActiveContent = useEditorStore((store) => store.updateActiveContent);
  const replaceDocumentContent = useEditorStore((store) => store.replaceDocumentContent);
  const isTabDirty = useEditorStore((store) => store.isTabDirty);
  const diagnosticsByUri = useDiagnosticsStore((store) => store.diagnosticsByUri);
  const diagnosticsStateByUri = useDiagnosticsStore((store) => store.stateByUri);
  const diagnosticsStatus = useDiagnosticsStore((store) => store.status);
  const replaceDiagnostics = useDiagnosticsStore((store) => store.replaceDiagnostics);
  const markDiagnosticsPathStale = useDiagnosticsStore((store) => store.markPathStale);
  const markDiagnosticsSourceStale = useDiagnosticsStore((store) => store.markSourceStale);
  const clearDiagnostics = useDiagnosticsStore((store) => store.clearAll);
  const removeDiagnosticsPath = useDiagnosticsStore((store) => store.removePath);
  const removeDiagnosticsPathTree = useDiagnosticsStore((store) => store.removePathTree);
  const renameDiagnosticsPath = useDiagnosticsStore((store) => store.renamePath);
  const renameDiagnosticsPathTree = useDiagnosticsStore((store) => store.renamePathTree);
  const setDiagnosticsStatus = useDiagnosticsStore((store) => store.setStatus);
  const sessionWorkspaceRoot = useSessionStore((store) => store.workspaceRoot);
  const sessionHydrated = useSessionStore((store) => store.hasHydrated);
  const sessionOpenPaths = useSessionStore((store) => store.openPaths);
  const sessionActivePath = useSessionStore((store) => store.activePath);
  const recentPaths = useSessionStore((store) => store.recentPaths);
  const setSessionWorkspaceRoot = useSessionStore((store) => store.setWorkspaceRoot);
  const setEditorSession = useSessionStore((store) => store.setEditorSession);
  const markRecentPath = useSessionStore((store) => store.markRecentPath);
  const setSessionBottomTab = useSessionStore((store) => store.setBottomTab);
  const executionChannels = useExecutionStore((store) => store.channels);
  const executionTasks = useExecutionStore((store) => store.tasks);
  const executionResultHistory = useExecutionStore((store) => store.resultHistory);
  const checkResult = useExecutionStore((store) => store.checkResult);
  const buildResult = useExecutionStore((store) => store.buildResult);
  const executionResult = useExecutionStore((store) => store.executionResult);
  const activeOutputChannel = useExecutionStore((store) => store.activeChannel);
  const setActiveChannel = useExecutionStore((store) => store.setActiveChannel);
  const startTask = useExecutionStore((store) => store.startTask);
  const failTask = useExecutionStore((store) => store.failTask);
  const finishCheck = useExecutionStore((store) => store.finishCheck);
  const finishBuildRun = useExecutionStore((store) => store.finishBuildRun);
  const finishExecution = useExecutionStore((store) => store.finishExecution);
  const ingestTaskEvent = useExecutionStore((store) => store.ingestTaskEvent);
  const appendChannelLog = useExecutionStore((store) => store.appendChannelLog);
  const appendSystemLog = useExecutionStore((store) => store.appendSystemLog);
  const clearTaskResultsForPath = useExecutionStore((store) => store.clearResultsForPath);
  const clearTaskResultsForPathTree = useExecutionStore((store) => store.clearResultsForPathTree);
  const clearWorkspaceTaskResults = useExecutionStore((store) => store.clearWorkspaceResults);
  const breakpointsByPath = useBreakpointStore((store) => store.breakpointsByPath);
  const toggleBreakpoint = useBreakpointStore((store) => store.toggleBreakpoint);
  const removeBreakpoint = useBreakpointStore((store) => store.removeBreakpoint);
  const clearBreakpoints = useBreakpointStore((store) => store.clearBreakpoints);
  const setBreakpointEnabled = useBreakpointStore((store) => store.setBreakpointEnabled);
  const setBreakpointVerification = useBreakpointStore((store) => store.setBreakpointVerification);
  const clearWorkspaceBreakpoints = useBreakpointStore((store) => store.clearWorkspaceBreakpoints);
  const debugSessionState = useDebugSessionStore((store) => store.state);
  const debugMessage = useDebugSessionStore((store) => store.message);
  const debugActiveThreadId = useDebugSessionStore((store) => store.activeThreadId);
  const debugActiveFrame = useDebugSessionStore((store) => store.activeFrame);
  const debugStackFrames = useDebugSessionStore((store) => store.stackFrames);
  const debugScopesByFrameId = useDebugSessionStore((store) => store.scopesByFrameId);
  const debugVariablesByReference = useDebugSessionStore((store) => store.variablesByReference);
  const debugExpandedVariableReferences = useDebugSessionStore(
    (store) => store.expandedVariableReferences,
  );
  const debugOutput = useDebugSessionStore((store) => store.output);
  const setDebugActiveFrame = useDebugSessionStore((store) => store.setActiveFrame);
  const setDebugVariableExpanded = useDebugSessionStore((store) => store.setVariableExpanded);
  const applyDebugSnapshot = useDebugSessionStore((store) => store.applySnapshot);
  const ingestDebugEvent = useDebugSessionStore((store) => store.ingestEvent);
  const clearDebugSession = useDebugSessionStore((store) => store.clear);
  const debugSessionId = useDebugSessionStore((store) => store.sessionId);
  const debugEngine = useDebugSessionStore((store) => store.engine);
  const debugMirPath = useDebugSessionStore((store) => store.mirPath);
  const debugTracePath = useDebugSessionStore((store) => store.tracePath);
  const toasts = useToastStore((store) => store.toasts);
  const addToast = useToastStore((store) => store.addToast);
  const dismissToast = useToastStore((store) => store.dismissToast);

  const monacoRef = useRef<typeof import("monaco-editor") | null>(null);
  const editorRef = useRef<MonacoEditorApi.IStandaloneCodeEditor | null>(null);
  const saveActiveForTestRef = useRef<() => Promise<void>>(async () => undefined);
  const editorRefsByGroupRef = useRef<
    Map<string, MonacoEditorApi.IStandaloneCodeEditor>
  >(new Map());
  const diagnosticDecorationsByGroupRef = useRef<
    Map<string, MonacoEditorApi.IEditorDecorationsCollection>
  >(new Map());
  const breakpointDecorationsByGroupRef = useRef<
    Map<string, MonacoEditorApi.IEditorDecorationsCollection>
  >(new Map());
  const executionDecorationsByGroupRef = useRef<
    Map<string, MonacoEditorApi.IEditorDecorationsCollection>
  >(new Map());
  const artifactDecorationsByGroupRef = useRef<
    Map<string, MonacoEditorApi.IEditorDecorationsCollection>
  >(new Map());
  const conflictDecorationsByGroupRef = useRef<
    Map<string, MonacoEditorApi.IEditorDecorationsCollection>
  >(new Map());
  const commandPaletteInputRef = useRef<HTMLInputElement | null>(null);
  const viewStateByGroupPathRef = useRef<
    Map<string, MonacoEditorApi.ICodeEditorViewState | null>
  >(new Map());
  const sentContentRef = useRef<Map<string, string>>(new Map());
  const autoSaveSuspendedPathsRef = useRef<Set<string>>(new Set());
  const openNotifiedPathsRef = useRef<Set<string>>(new Set());
  const pendingRevealRef = useRef<{
    path: string;
    line: number;
    character: number;
  } | null>(null);
  const pendingCursorRef = useRef<{
    lineNumber: number;
    column: number;
  } | null>(null);
  const debugArtifactDocumentCacheRef = useRef<
    Map<string, Promise<DebugArtifactDocumentCacheEntry>>
  >(new Map());
  const debugArtifactPreviewCacheRef = useRef<Map<string, DebugArtifactLocationPreview>>(new Map());
  const debugDisassemblyFixtureRef = useRef<string | null>(null);
  const resourceSnapshotFixtureRef = useRef<ResourceSnapshot | null>(null);
  const debugDisassemblyDecorationRef = useRef<{ path: string; lineIndex: number } | null>(null);
  const projectIndexBuildPromiseRef = useRef<Promise<ProjectIndexBuildResult> | null>(null);
  const activeRunConfigurationTaskRef = useRef<ActiveRunConfigurationTask | null>(null);
  const renameTargetRef = useRef<{
    path: string;
    line: number;
    character: number;
    symbol: string;
  } | null>(null);
  const confirmResolverRef = useRef<((value: boolean) => void) | null>(null);
  const textInputResolverRef = useRef<((value: string | null) => void) | null>(null);
  const providersRegisteredRef = useRef(false);
  const serverCapabilitiesRef = useRef<Partial<LspServerCapabilities>>({});
  const initialWorkspaceOpenRef = useRef(false);
  const restoredTabsRef = useRef(false);
  const lastSettingsErrorRef = useRef<string | null>(null);
  const gitRefreshSeqRef = useRef(0);
  const e2eMode = useMemo(
    () => new URLSearchParams(window.location.search).get("e2e") === "1",
    [],
  );
  const locale = uiLocale();

  useEffect(() => {
    if (!editorContextMenu) {
      return;
    }

    const close = () => setEditorContextMenu(null);
    window.addEventListener("pointerdown", close);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  }, [editorContextMenu]);

  useEffect(() => {
    if (!activePath) {
      setEditorCursorLabel(null);
      return;
    }
    const editor = editorRef.current;
    setEditorCursorLabel(editor ? formatEditorCursorLabel(editor) : "Ln 1, Col 1");
  }, [activePath]);

  const activeTab = useMemo(
    () => tabs.find((tab) => tab.path === activePath) ?? null,
    [activePath, tabs],
  );
  const secondaryActiveTab = useMemo(
    () => tabs.find((tab) => tab.path === secondaryActivePath) ?? activeTab,
    [activeTab, secondaryActivePath, tabs],
  );
  const selectedRunConfiguration = useMemo(
    () => runConfigurations.find((configuration) => configuration.id === selectedRunConfigurationId) ?? null,
    [runConfigurations, selectedRunConfigurationId],
  );
  const breadcrumbs = useMemo(() => {
    if (!activePath) {
      return [];
    }
    const relative = rootPath && activePath.startsWith(rootPath)
      ? activePath.slice(rootPath.length).replace(/^\//, "")
      : activePath;
    const parts = relative.split("/").filter(Boolean);
    const currentSymbol = currentSymbolName(documentSymbolTree, editorRef.current?.getPosition()?.lineNumber);
    return currentSymbol ? [...parts, currentSymbol] : parts;
  }, [activePath, documentSymbolTree, rootPath, editorSelection]);
  const gitStatusByPath = useMemo(() => {
    if (!userSettings.git.decorations) {
      return new Map<string, string>();
    }
    const map = new Map<string, string>();
    for (const entry of gitStatusResult?.entries ?? []) {
      map.set(entry.path, gitShortStatus(entry));
    }
    return map;
  }, [gitStatusResult, userSettings.git.decorations]);
  const gitConflictPaths = useMemo(() => {
    if (!userSettings.git.decorations) {
      return new Set<string>();
    }
    return new Set((gitStatusResult?.entries ?? []).filter((entry) => entry.conflicted).map((entry) => entry.path));
  }, [gitStatusResult, userSettings.git.decorations]);
  const gitStatusForPath = useCallback((path: string) => {
    const relative = rootPath && path.startsWith(rootPath)
      ? path.slice(rootPath.length).replace(/^\//, "")
      : path;
    return gitStatusByPath.get(relative) ?? gitStatusByPath.get(path) ?? null;
  }, [gitStatusByPath, rootPath]);
  const gitGraphBranchOptions = useMemo(() => {
    const options = new Map<string, string>();
    if (gitGraphResult?.currentBranch) {
      options.set(gitGraphResult.currentBranch, gitGraphResult.currentBranch);
    }
    for (const commit of gitGraphResult?.commits ?? []) {
      for (const reference of commit.refs) {
        if (reference.fullName.startsWith("refs/heads/")) {
          options.set(reference.name, reference.name);
        } else if (userSettings.git.graphShowRemotes && reference.kind === "remote") {
          options.set(reference.name, reference.name);
        } else if (userSettings.git.graphShowTags && reference.kind === "tag") {
          options.set(reference.name, reference.name);
        }
      }
    }
    return [...options.entries()]
      .sort((left, right) => left[1].localeCompare(right[1]))
      .map(([value, label]) => ({ value, label }));
  }, [gitGraphResult, userSettings.git.graphShowRemotes, userSettings.git.graphShowTags]);

  const lspProblems = useMemo(() => {
    return lspDiagnosticsToProblems(diagnosticsByUri, diagnosticsStateByUri, fileUriToPath)
      .filter((problem) => isRemlCodePath(problem.path));
  }, [diagnosticsByUri, diagnosticsStateByUri]);
  const taskProblems = useMemo(() => {
    return [
      ...taskIssuesToProblems({
        issues: deriveCheckIssues(checkResult),
        source: "check",
        sourceLabel: "Check",
        outputChannel: "check",
        fallbackPath: checkResult?.targetPath,
        freshness: executionTasks.check.phase === "running" ? "stale" : "fresh",
        updatedAt: executionTasks.check.finishedAt ?? executionTasks.check.startedAt,
        runId: latestResultRunId(executionResultHistory.check),
      }),
      ...taskIssuesToProblems({
        issues: deriveBuildIssues(buildResult),
        source: "build",
        sourceLabel: "Build",
        outputChannel: "build",
        fallbackPath: buildResult?.targetPath,
        freshness: executionTasks.build.phase === "running" ? "stale" : "fresh",
        updatedAt: executionTasks.build.finishedAt ?? executionTasks.build.startedAt,
        runId: latestResultRunId(executionResultHistory.build),
      }),
      ...taskIssuesToProblems({
        issues: executionResult ? deriveExecutionIssues(executionResult) : deriveRunIssues(buildResult),
        source: "run",
        sourceLabel: "Run",
        outputChannel: "run",
        fallbackPath: executionResult?.targetPath ?? buildResult?.executablePath ?? buildResult?.targetPath,
        freshness: executionTasks.run.phase === "running" ? "stale" : "fresh",
        updatedAt: executionTasks.run.finishedAt ?? executionTasks.run.startedAt,
        runId: latestResultRunId(executionResultHistory.run),
      }),
    ];
  }, [buildResult, checkResult, executionResult, executionResultHistory, executionTasks]);
  const indexProblems = useMemo(
    () => deriveImportAliasConflictProblems(tabs.filter((tab) => isRemlCodePath(tab.path))),
    [tabs],
  );
  const problems = useMemo(
    () => dedupeProblems([...lspProblems, ...taskProblems, ...indexProblems]),
    [indexProblems, lspProblems, taskProblems],
  );
  const diagnosticsSummaryByPath = useMemo(
    () => summarizeProblemsByPath(problems),
    [problems],
  );
  const diagnosticsSummaryForPath = useCallback(
    (path: string) => diagnosticsSummaryByPath.get(path) ?? EMPTY_DIAGNOSTICS_SUMMARY,
    [diagnosticsSummaryByPath],
  );

  const tabMeta = useMemo(() => {
    const outputPhase =
      phaseForExecutionTask(executionTasks.check.phase) ??
      phaseForExecutionTask(executionTasks.build.phase) ??
      phaseForExecutionTask(executionTasks.run.phase) ??
      phaseForState(state);
    const outputBadge =
      state.phase === "error"
        ? "err"
        : executionTasks.run.phase === "failed" ||
            executionTasks.build.phase === "failed" ||
            executionTasks.check.phase === "failed"
          ? "!"
          : undefined;
    return {
      system: {
        badge: outputBadge,
        phase: outputPhase,
      },
      problems: {
        badge: problems.length || undefined,
      },
      runConfig: {
        badge: runConfigurations.length || undefined,
      },
      terminal: {
        phase: terminalSession.phase === "running" ? ("running" as const) : undefined,
      },
    };
  },
    [
      executionTasks,
      problems.length,
      runConfigurations.length,
      state,
      terminalSession.phase,
    ],
  );

  const currentOutputText = useMemo(
    () =>
      limitVisibleLogText(
        executionChannels[activeOutputChannel].lines.join("\n"),
        userSettings.output.maxVisibleLogBytes,
      ),
    [activeOutputChannel, executionChannels, userSettings.output.maxVisibleLogBytes],
  );

  const currentTaskState = useMemo(
    () => taskStateForOutputChannel(activeOutputChannel, executionTasks),
    [activeOutputChannel, executionTasks],
  );
  const currentResultHistory = useMemo(
    () => resultHistoryForOutputChannel(activeOutputChannel, executionResultHistory),
    [activeOutputChannel, executionResultHistory],
  );
  const debugActiveScopes = useMemo(
    () => (debugActiveFrame ? debugScopesByFrameId[debugActiveFrame.id] ?? [] : []),
    [debugActiveFrame, debugScopesByFrameId],
  );
  const clearDebugArtifactPreviewCache = useCallback(() => {
    debugArtifactDocumentCacheRef.current.clear();
    debugArtifactPreviewCacheRef.current.clear();
  }, []);
  const readDebugArtifactDocument = useCallback(async (path: string) => {
    const cacheKey = normalizeDebugArtifactPath(path);
    const cached = debugArtifactDocumentCacheRef.current.get(cacheKey);
    if (cached) {
      return cached;
    }
    const request = documentOpenFile(path)
      .then((document) => ({
        path: document.path,
        content: document.content,
      }))
      .catch((error) => {
        debugArtifactDocumentCacheRef.current.delete(cacheKey);
        throw error;
      });
    debugArtifactDocumentCacheRef.current.set(cacheKey, request);
    return request;
  }, []);
  const previewDebugArtifactLocationCached = useCallback(
    async (artifactId: "llvm" | "assembly", path: string, frame: DebugStackFrame, signal?: AbortSignal) => {
      throwIfDebugPreviewAborted(signal);
      const cacheKey = [
        artifactId,
        normalizeDebugArtifactPath(path),
        frame.line,
        normalizeDebugArtifactPath(frame.sourcePath ?? ""),
      ].join("|");
      const cached = debugArtifactPreviewCacheRef.current.get(cacheKey);
      if (cached) {
        return cached;
      }
      throwIfDebugPreviewAborted(signal);
      const preview = await debugPreviewArtifactLocation(
        artifactId,
        path,
        frame.line,
        frame.sourcePath,
      );
      throwIfDebugPreviewAborted(signal);
      debugArtifactPreviewCacheRef.current.set(cacheKey, preview);
      return preview;
    },
    [],
  );
  const debugArtifactItems = useMemo<DebugArtifactItem[]>(() => {
    const sourcePath = debugActiveFrame?.sourcePath ?? activeTab?.path ?? null;
    const sourceDetail = debugActiveFrame?.sourcePath
      ? `${debugActiveFrame.sourcePath}:${debugActiveFrame.line}`
      : sourcePath
        ? sourcePath
        : "active source is unavailable";
    const items: DebugArtifactItem[] = [
      {
        id: "source",
        label: "Source",
        path: sourcePath,
        detail: sourceDetail,
        available: Boolean(sourcePath),
      },
    ];
    if (debugEngine === "mir") {
      items.push(
        {
          id: "mir",
          label: "MIR",
          path: debugMirPath,
          detail: debugMirPath || "MIR artifact is being prepared",
          available: Boolean(debugMirPath),
        },
        {
          id: "trace",
          label: "Trace",
          path: debugTracePath,
          detail: debugTracePath || "trace is available after execution",
          available: Boolean(debugTracePath),
        },
      );
      return items;
    }
    if (!debugBuildArtifacts) {
      items.push(
        {
          id: "mir",
          label: "MIR",
          detail: "debug build artifact is unavailable",
          available: false,
        },
        {
          id: "llvm",
          label: "LLVM IR",
          detail: "debug build artifact is unavailable",
          available: false,
        },
        {
          id: "assembly",
          label: "Assembly",
          detail: "debug build artifact is unavailable",
          available: false,
        },
        userSettings.debug.disassemblyEnabled
          ? {
              id: "disassembly",
              label: "Disassembly",
              detail: debugActiveFrame
                ? debugActiveFrame.instructionPointerReference
                  ? `current PC ${debugActiveFrame.instructionPointerReference}`
                  : "current PC via LLDB command fallback"
                : "debug session is not stopped",
              available: Boolean(debugActiveFrame),
            }
          : {
              id: "disassembly",
              label: "Disassembly",
              detail: "disabled by settings",
              available: false,
            },
      );
      return items;
    }
    items.push(
      {
        id: "mir",
        label: "MIR",
        path: debugBuildArtifacts.mirPath,
        detail: debugBuildArtifacts.mirPath || "MIR path is unavailable",
        available: Boolean(debugBuildArtifacts.mirPath),
      },
      {
        id: "llvm",
        label: "LLVM IR",
        path: debugBuildArtifacts.llvmPath,
        detail: debugBuildArtifacts.llvmPath || "LLVM IR path is unavailable",
        available: Boolean(debugBuildArtifacts.llvmPath),
        locationStatus: debugArtifactLocationPreview.llvm?.status,
        locationDetail: debugArtifactLocationPreview.llvm?.detail,
      },
      {
        id: "assembly",
        label: "Assembly",
        path: debugBuildArtifacts.assemblyPath,
        detail: debugBuildArtifacts.assemblyPath || "assembly was not emitted",
        available: Boolean(debugBuildArtifacts.assemblyPath),
        locationStatus: debugArtifactLocationPreview.assembly?.status,
        locationDetail: debugArtifactLocationPreview.assembly?.detail,
      },
      userSettings.debug.disassemblyEnabled
        ? {
            id: "disassembly",
            label: "Disassembly",
            detail: debugActiveFrame
              ? debugActiveFrame.instructionPointerReference
                ? `current PC ${debugActiveFrame.instructionPointerReference}`
                : "current PC via LLDB command fallback"
              : "debug session is not stopped",
            available: Boolean(debugActiveFrame),
          }
        : {
            id: "disassembly",
            label: "Disassembly",
            detail: "disabled by settings",
            available: false,
          },
    );
    return items;
  }, [
    activeTab?.path,
    debugActiveFrame,
    debugArtifactLocationPreview,
    debugBuildArtifacts,
    debugEngine,
    debugMirPath,
    debugTracePath,
    userSettings.debug.disassemblyEnabled,
  ]);

  useEffect(() => {
    if (!userSettings.debug.artifactsPreviewEnabled || !debugBuildArtifacts || !debugActiveFrame) {
      setDebugArtifactLocationPreview({});
      return;
    }
    let canceled = false;
    const previewAbortController = new AbortController();
    const timerId = window.setTimeout(() => {
      void (async () => {
        try {
          const nextPreview: Partial<Record<DebugArtifactItem["id"], DebugArtifactLocationPreview>> = {};
          if (debugBuildArtifacts.llvmPath) {
            nextPreview.llvm = await previewDebugArtifactLocationCached(
              "llvm",
              debugBuildArtifacts.llvmPath,
              debugActiveFrame,
              previewAbortController.signal,
            );
          }
          if (debugBuildArtifacts.assemblyPath) {
            nextPreview.assembly = await previewDebugArtifactLocationCached(
              "assembly",
              debugBuildArtifacts.assemblyPath,
              debugActiveFrame,
              previewAbortController.signal,
            );
          }
          if (!canceled) {
            setDebugArtifactLocationPreview(nextPreview);
          }
        } catch (error) {
          if (!canceled && !isDebugPreviewAbortError(error)) {
            setDebugArtifactLocationPreview({
              llvm: debugBuildArtifacts.llvmPath
                ? { status: "unknown", detail: String(error) }
                : undefined,
              assembly: debugBuildArtifacts.assemblyPath
                ? { status: "unknown", detail: String(error) }
                : undefined,
            });
          }
        }
      })();
    }, 120);
    return () => {
      canceled = true;
      previewAbortController.abort();
      window.clearTimeout(timerId);
    };
  }, [
    debugActiveFrame?.line,
    debugActiveFrame?.sourcePath,
    debugBuildArtifacts?.assemblyPath,
    debugBuildArtifacts?.llvmPath,
    previewDebugArtifactLocationCached,
    userSettings.debug.artifactsPreviewEnabled,
  ]);
  const taskRunning =
    executionTasks.check.phase === "running" ||
    executionTasks.build.phase === "running" ||
    executionTasks.run.phase === "running";
  const resourceWarningCount = useMemo(
    () => countResourceWarnings(resourceSnapshotState, userSettings),
    [resourceSnapshotState, userSettings],
  );
  const statusBarItems = useMemo(
    () =>
      buildStatusBarItems({
        rootPath,
        gitStatus: gitStatusResult,
        lspStatus,
        backendLabel: statusText(state),
        projectIndexStatus,
        problems,
        executionTasks,
        labels: STATUS_BAR_MODEL_LABELS[locale],
        languageId: activeTab ? languageIdForPath(activeTab.path) : null,
        cursorLabel: editorCursorLabel,
        saveState: activePath ? (isTabDirty(activePath) ? "unsaved" : "saved") : null,
        resourceStatus: {
          enabled: userSettings.resourceMonitor.enabled,
          warningCount: resourceWarningCount,
          trackedCount: resourceSnapshotState.samples.length,
        },
        onOpenSourceControl: () => setActiveLeftSidebarTab("sourceControl"),
        onOpenProblems: () => setActiveBottomTab("problems"),
        onOpenTask: (channel) => {
          setActiveBottomTab("system");
          setActiveChannel(channel);
        },
        onOpenResourceMonitor: () => {
          setActiveRightSidebarTab("info");
          setRightSidebarOpen(true);
        },
      }),
    [
      activePath,
      activeTab,
      editorCursorLabel,
      executionTasks,
      gitStatusResult,
      isTabDirty,
      lspStatus,
      locale,
      problems,
      projectIndexStatus,
      resourceSnapshotState.samples.length,
      resourceWarningCount,
      rootPath,
      setActiveChannel,
      setActiveRightSidebarTab,
      setRightSidebarOpen,
      state,
      userSettings.resourceMonitor.enabled,
    ],
  );
  const effectiveKeybindings = useMemo(
    () => commandKeybindingMap(userSettings.keybindings),
    [userSettings.keybindings],
  );
  const keybindingConflicts = useMemo(
    () => detectKeybindingConflicts(userSettings.keybindings),
    [userSettings.keybindings],
  );
  const commandPaletteMode = useMemo(
    () => modeForCommandQuery(commandQuery),
    [commandQuery],
  );
  const commandSearchText = useMemo(
    () => searchTextForCommandQuery(commandQuery),
    [commandQuery],
  );

  const currentNavigationLocation = useCallback((): NavigationLocation | null => {
    const editor = editorRef.current;
    if (!activePath || !editor) {
      return activePath ? { path: activePath, line: 1, column: 1 } : null;
    }
    const position = editor.getPosition();
    return {
      path: activePath,
      line: position?.lineNumber ?? 1,
      column: position?.column ?? 1,
    };
  }, [activePath]);

  const pushNavigationLocation = useCallback(() => {
    const location = currentNavigationLocation();
    if (!location) {
      return;
    }
    setNavigationBackStack((current) => {
      const last = current[current.length - 1];
      if (last && sameNavigationLocation(last, location)) {
        return current;
      }
      return [...current.slice(-49), location];
    });
    setNavigationForwardStack([]);
  }, [currentNavigationLocation]);

  const loadSourceControlGraph = useCallback((maxCount?: number, branch = gitGraphBranchFilter) => {
    if (!rootPath || !userSettings.git.enabled || !userSettings.git.graphEnabled) {
      clearGitGraph();
      return;
    }
    void loadGitGraph(rootPath, {
      maxCount: maxCount ?? GIT_GRAPH_PAGE_SIZE,
      all: !branch,
      branch: branch || null,
      includeRemotes: !branch && userSettings.git.graphShowRemotes,
      includeTags: !branch && userSettings.git.graphShowTags,
    });
  }, [
    clearGitGraph,
    gitGraphBranchFilter,
    loadGitGraph,
    rootPath,
    userSettings.git.enabled,
    userSettings.git.graphEnabled,
    userSettings.git.graphShowRemotes,
    userSettings.git.graphShowTags,
  ]);

  const refreshGitStatus = useCallback(async () => {
    const requestSeq = gitRefreshSeqRef.current + 1;
    gitRefreshSeqRef.current = requestSeq;
    if (!userSettings.git.enabled) {
      setGitStatusResult(null);
      setGitStatusText("Git 無効");
      clearGitGraph();
      return;
    }
    if (!rootPath) {
      setGitStatusResult(null);
      setGitStatusText("workspace 未選択");
      clearGitGraph();
      return;
    }

    setGitStatusText("Git status 更新中...");
    try {
      const result = await gitStatus(rootPath);
      if (gitRefreshSeqRef.current !== requestSeq) {
        return;
      }
      setGitStatusResult(result);
      if (!result.isRepository) {
        setGitStatusText("workspace root は Git repository ではありません");
        clearGitGraph();
        return;
      }
      setGitStatusText(
        result.branch
          ? `${result.branch}: ${result.entries.length} changes`
          : `${result.entries.length} changes`,
      );
      if (sourceControlViewMode === "graph") {
        loadSourceControlGraph();
      }
    } catch (error) {
      if (gitRefreshSeqRef.current !== requestSeq) {
        return;
      }
      const message = error instanceof Error ? error.message : String(error);
      setGitStatusText(`Git status 失敗: ${message}`);
    }
  }, [clearGitGraph, loadSourceControlGraph, rootPath, sourceControlViewMode, userSettings.git.enabled]);

  const loadRunConfigurations = useCallback(async () => {
    if (!rootPath) {
      setRunConfigurations([]);
      setSelectedRunConfigurationId("");
      setRunConfigurationStatus(runConfigurationStatusText("noWorkspace"));
      return;
    }

    const configPath = runConfigurationsPath(rootPath);
    const fallback = createCurrentFileRunConfiguration(activePath, rootPath);

    let document: { content: string };
    try {
      document = await documentOpenFile(configPath);
    } catch {
      setRunConfigurations(fallback);
      setSelectedRunConfigurationId((current) => current || fallback[0]?.id || "");
      setRunConfigurationStatus(
        fallback.length > 0
          ? runConfigurationStatusText("missingWithCurrent")
          : runConfigurationStatusText("missing"),
      );
      return;
    }

    try {
      const parsed = parseRunConfigurations(document.content, rootPath);
      const configs = parsed.length > 0 ? parsed : fallback;
      setRunConfigurations(configs);
      setSelectedRunConfigurationId((current) => current || configs[0]?.id || "");
      setRunConfigurationStatus(runConfigurationStatusText("loaded", { count: configs.length }));
    } catch (error) {
      setRunConfigurations(fallback);
      setSelectedRunConfigurationId((current) => current || fallback[0]?.id || "");
      setRunConfigurationStatus(
        fallback.length > 0
          ? runConfigurationStatusText("invalidWithCurrent", { error: String(error) })
          : runConfigurationStatusText("invalid", { error: String(error) }),
      );
    }
  }, [activePath, rootPath]);

  const rebuildProjectIndex = useCallback(async (reason = "manual") => {
    if (!userSettings.projectIndex.enabled) {
      setProjectIndexStatus({
        rootPath,
        state: "disabled",
        fileCount: 0,
        remlFileCount: 0,
        symbolCount: 0,
        dependencyCount: 0,
        skippedLargeFiles: 0,
        truncated: false,
        durationMs: 0,
      });
      return;
    }
    if (!rootPath) {
      setProjectIndexStatus({
        state: "empty",
        fileCount: 0,
        remlFileCount: 0,
        symbolCount: 0,
        dependencyCount: 0,
        skippedLargeFiles: 0,
        truncated: false,
        durationMs: 0,
      });
      return;
    }

    setProjectIndexStatus((current) => ({
      ...current,
      rootPath,
      state: "building",
    }));
    try {
      let buildPromise = projectIndexBuildPromiseRef.current;
      if (!buildPromise) {
        buildPromise = projectIndexBuild(rootPath).finally(() => {
          if (projectIndexBuildPromiseRef.current === buildPromise) {
            projectIndexBuildPromiseRef.current = null;
          }
        });
        projectIndexBuildPromiseRef.current = buildPromise;
      }
      const snapshot = await buildPromise;
      setProjectIndexStatus(snapshot);
      setProjectIndexTelemetry((current) => ({
        ...current,
        fullBuildCount: current.fullBuildCount + 1,
        lastOperation: "build",
        lastPath: null,
        lastDurationMs: snapshot.durationMs,
      }));
      appendSystemLog(
        `[project-index] ${reason}: ${snapshot.remlFileCount} Reml files / ${snapshot.symbolCount} symbols in ${snapshot.durationMs}ms`,
      );
    } catch (error) {
      setProjectIndexStatus((current) => ({
        ...current,
        rootPath,
        state: `failed: ${String(error)}`,
      }));
      appendSystemLog(`[project-index] build failed ${String(error)}`);
    }
  }, [appendSystemLog, rootPath, userSettings.projectIndex.enabled]);
  const applyProjectIndexFileChange = useCallback(async (path: string, exists: boolean) => {
    if (!rootPath || !userSettings.projectIndex.enabled || !userSettings.projectIndex.incrementalUpdates || !path.endsWith(".reml")) {
      return;
    }

    try {
      const result = exists
        ? await projectIndexUpdateFile(rootPath, path)
        : await projectIndexRemoveFile(rootPath, path);
      setProjectIndexStatus((current) => ({
        ...current,
        rootPath: result.rootPath,
        state: "ready",
        fileCount: result.fileCount,
        remlFileCount: result.remlFileCount,
        symbolCount: result.symbolCount,
        dependencyCount: result.dependencyCount,
        truncated: result.truncated,
        durationMs: result.durationMs,
        builtAtUnixMs: result.builtAtUnixMs,
      }));
      setProjectIndexTelemetry((current) => ({
        ...current,
        updateCount: result.operation === "updateFile" ? current.updateCount + 1 : current.updateCount,
        removeCount: result.operation === "removeFile" ? current.removeCount + 1 : current.removeCount,
        lastOperation: result.operation,
        lastPath: result.path,
        lastDurationMs: result.durationMs,
      }));
      appendSystemLog(
        `[project-index] ${result.operation}: ${result.path} (${result.symbolCount} symbols / ${result.dependencyCount} deps in ${result.durationMs}ms)`,
      );
    } catch (error) {
      appendSystemLog(`[project-index] incremental update failed ${String(error)}`);
      setProjectIndexTelemetry((current) => ({
        ...current,
        fallbackCount: current.fallbackCount + 1,
        lastOperation: "fallback",
        lastPath: path,
        lastDurationMs: 0,
      }));
      if (userSettings.projectIndex.fallbackFullRebuild) {
        await rebuildProjectIndex("incremental fallback");
      }
    }
  }, [
    appendSystemLog,
    rebuildProjectIndex,
    rootPath,
    userSettings.projectIndex.enabled,
    userSettings.projectIndex.fallbackFullRebuild,
    userSettings.projectIndex.incrementalUpdates,
  ]);
  const isLspCapabilityEnabled = (capability: LspCapabilityToggle) => {
    const settingsEnabled = userSettings.lsp.enabled && userSettings.lsp.capabilities[capability];
    const serverValue = serverCapabilities[capability];
    return settingsEnabled && (serverValue !== false || Object.keys(serverCapabilities).length === 0);
  };
  const providerCapabilityEnabled = (capability: LspCapabilityToggle) => {
    const settings = useSettingsStore.getState().effectiveSettings;
    const server = serverCapabilitiesRef.current;
    const settingsEnabled = settings.lsp.enabled && settings.lsp.capabilities[capability];
    return settingsEnabled && (server[capability] !== false || Object.keys(server).length === 0);
  };

  useEffect(() => {
    setupMonacoEnvironment();
  }, [appendSystemLog]);

  useEffect(() => {
    serverCapabilitiesRef.current = serverCapabilities;
  }, [serverCapabilities]);

  useEffect(() => {
    void loadUserSettings();
  }, [loadUserSettings]);

  useEffect(() => {
    void loadResourceSnapshot();
    return resourceOnSample((snapshot) => {
      applyResourceSnapshot(resourceSnapshotFixtureRef.current ?? snapshot);
    });
  }, [applyResourceSnapshot, loadResourceSnapshot]);

  useEffect(() => {
    void setResourceMonitorEnabled(userSettings.resourceMonitor.enabled);
  }, [setResourceMonitorEnabled, userSettings.resourceMonitor.enabled]);

  useEffect(() => {
    void setResourceMonitorSamplingInterval(userSettings.resourceMonitor.samplingIntervalMs);
  }, [
    setResourceMonitorSamplingInterval,
    userSettings.resourceMonitor.samplingIntervalMs,
  ]);

  useEffect(() => {
    void setResourceMonitorHistorySamples(userSettings.resourceMonitor.historySamples);
  }, [
    setResourceMonitorHistorySamples,
    userSettings.resourceMonitor.historySamples,
  ]);

  useEffect(() => {
    void setResourceMonitorTrackIdeProcesses(userSettings.resourceMonitor.trackIdeProcesses);
  }, [
    setResourceMonitorTrackIdeProcesses,
    userSettings.resourceMonitor.trackIdeProcesses,
  ]);

  useEffect(() => {
    void setResourceMonitorTrackTerminalProcesses(userSettings.resourceMonitor.trackTerminalProcesses);
  }, [
    setResourceMonitorTrackTerminalProcesses,
    userSettings.resourceMonitor.trackTerminalProcesses,
  ]);

  useEffect(() => {
    void setResourceMonitorTrackDebugProcesses(userSettings.resourceMonitor.trackDebugProcesses);
  }, [
    setResourceMonitorTrackDebugProcesses,
    userSettings.resourceMonitor.trackDebugProcesses,
  ]);

  useEffect(() => {
    void setResourceMonitorTrackRunProcesses(userSettings.resourceMonitor.trackRunProcesses);
  }, [
    setResourceMonitorTrackRunProcesses,
    userSettings.resourceMonitor.trackRunProcesses,
  ]);

  useEffect(() => {
    if (!e2eMode) {
      return;
    }
    window.__remlIdeTest = {
      openVirtualWorkspace: (nextRootPath, files) => {
        useWorkspaceStore.setState({
          inputPath: nextRootPath,
          rootPath: nextRootPath,
          tree: files.map((file) => ({
            name: basename(file.path),
            path: file.path.replace(`${nextRootPath.replace(/\/+$/, "")}/`, ""),
            isDir: false,
            children: [],
          })),
          status: `ワークスペース: ${nextRootPath}`,
        });
        useEditorStore.setState({
          tabs: files.map((file) => ({
            path: file.path,
            title: basename(file.path),
            content: file.content,
            savedContent: file.content,
            pinned: false,
            preview: false,
          })),
          activePath: files[0]?.path ?? null,
          status: files[0] ? `編集中: ${files[0].path}` : "ファイル未選択",
        });
      },
      publishDiagnostics: (events) => {
        useDiagnosticsStore.getState().replaceDiagnostics(events);
      },
      setCheckResult: (result) => {
        useExecutionStore.getState().finishCheck(result);
      },
      setBuildRunResult: (result) => {
        useExecutionStore.getState().finishBuildRun(result);
      },
      setExecutionEngineDescriptors,
      startTask: (task, targetPath) => {
        useExecutionStore.getState().startTask(task, targetPath);
      },
      invalidateTaskResultsForPath: (path) => {
        useExecutionStore.getState().clearResultsForPath(path);
      },
      setResourceSnapshot: (snapshot) => {
        resourceSnapshotFixtureRef.current = snapshot;
        useResourceMonitorStore.getState().applySnapshot(snapshot);
      },
      publishDebugEvents: (events) => {
        for (const event of events) {
          useDebugSessionStore.getState().ingestEvent(event);
        }
      },
      setDebugArtifacts: (artifacts) => {
        clearDebugArtifactPreviewCache();
        setDebugBuildArtifacts(artifacts);
      },
      setDebugDisassembly: (content) => {
        debugDisassemblyFixtureRef.current = content;
      },
      closeDocument: (path) => {
        useEditorStore.getState().closeTab(path);
        useDiagnosticsStore.getState().removePath(path);
        useDiagnosticsStore.getState().clearAll();
      },
      closeWorkspace: () => {
        const currentRoot = useWorkspaceStore.getState().rootPath;
        if (currentRoot) {
          useEditorStore.getState().removePathTree(currentRoot);
        }
        useDiagnosticsStore.getState().clearAll();
        useExecutionStore.getState().clearWorkspaceResults();
        useWorkspaceStore.getState().closeWorkspace();
      },
      activeModelLanguage: () => editorRef.current?.getModel()?.getLanguageId() ?? null,
      activeModelValue: () => editorRef.current?.getValue() ?? null,
      activeCursorPosition: () => editorRef.current?.getPosition() ?? null,
      setActiveModelValue: (content) => {
        const editor = editorRef.current;
        if (!editor) {
          return false;
        }
        editor.setValue(content);
        return true;
      },
      saveActiveDocument: () => saveActiveForTestRef.current(),
      setCursor: (lineNumber, column) => {
        pendingCursorRef.current = { lineNumber, column };
        const editor = editorRef.current;
        if (!editor) {
          return Boolean(useEditorStore.getState().activePath);
        }
        editor.focus();
        editor.setPosition({ lineNumber, column });
        return true;
      },
      toggleBreakpoint: (lineNumber) => {
        const path = useEditorStore.getState().activePath;
        if (!path) {
          return false;
        }
        useBreakpointStore.getState().toggleBreakpoint(path, lineNumber);
        return true;
      },
      breakpointsByPath: () =>
        Object.fromEntries(
          Object.entries(useBreakpointStore.getState().breakpointsByPath).map(([path, breakpoints]) => [
            path,
            breakpoints.map(({ line, enabled, verified }) => ({ line, enabled, verified })),
          ]),
        ),
      activeBreakpointGlyphCount: () => document.querySelectorAll(".reml-breakpoint-glyph").length,
      buildProjectIndex: async () => {
        const currentRoot = useWorkspaceStore.getState().rootPath;
        if (!currentRoot) {
          return;
        }
        let buildPromise = projectIndexBuildPromiseRef.current;
        if (!buildPromise) {
          buildPromise = projectIndexBuild(currentRoot).finally(() => {
            if (projectIndexBuildPromiseRef.current === buildPromise) {
              projectIndexBuildPromiseRef.current = null;
            }
          });
          projectIndexBuildPromiseRef.current = buildPromise;
        }
        const snapshot = await buildPromise;
        setProjectIndexStatus(snapshot);
      },
    };
    return () => {
      delete window.__remlIdeTest;
    };
  }, [e2eMode]);

  useEffect(() => {
    void loadWorkspaceSettings(rootPath);
  }, [loadWorkspaceSettings, rootPath]);

  useEffect(() => {
    if (!settingsError || settingsError === lastSettingsErrorRef.current) {
      return;
    }
    lastSettingsErrorRef.current = settingsError;
    appendSystemLog(`[settings] ${settingsError}`);
    addToast({
      level: "error",
      title: "Settings の読み書きに失敗しました",
      detail: settingsError,
    });
  }, [addToast, appendSystemLog, settingsError]);

  useEffect(() => {
    return onBackendEvent((event) => {
      if (event.event !== "task.event" || !isTaskEventPayload(event.payload)) {
        return;
      }
      ingestTaskEvent(event.payload);
    });
  }, [ingestTaskEvent]);

  useEffect(() => {
    let disposed = false;

    void healthCheck()
      .then((health) => {
        if (!disposed) {
          setState({ phase: "ready", health });
          appendSystemLog(`backend ready: ${health.name} (${health.status})`);
        }
      })
      .catch((error) => {
        if (!disposed) {
          setState({ phase: "error", message: String(error) });
          appendSystemLog(`backend error: ${String(error)}`);
          addToast({
            level: "error",
            title: "Backend の起動確認に失敗しました",
            detail: String(error),
          });
        }
      });

    return () => {
      disposed = true;
    };
  }, [addToast, appendSystemLog]);

  useEffect(() => {
    if (state.phase !== "ready") {
      return;
    }
    let disposed = false;
    void taskEngineInspect()
      .then((result) => {
        if (!disposed) {
          setExecutionEngineDescriptors(result.descriptors.engines);
          appendSystemLog(`[engine] inspected ${result.descriptors.engines.length} engines for ${result.descriptors.host_target}`);
        }
      })
      .catch((error) => {
        if (!disposed) {
          setExecutionEngineDescriptors([]);
          appendSystemLog(`[engine] inspection failed ${String(error)}`);
        }
      });
    return () => {
      disposed = true;
    };
  }, [appendSystemLog, state.phase]);

  useEffect(() => {
    if (!rootPath) {
      setLspStatus("LSP 未起動");
      return;
    }
    if (!userSettings.lsp.enabled) {
      setLspStatus("LSP 無効");
      appendSystemLog("lsp disabled by settings");
      return;
    }

    void lspStart(rootPath)
      .then((result) => {
        setServerCapabilities(result.capabilities ?? {});
        setLspStatus(result.running ? `LSP 起動中: ${result.command}` : "LSP 停止中");
        appendSystemLog(result.running ? `lsp started: ${result.command}` : "lsp stopped");
      })
      .catch((error) => {
        setLspStatus(`LSP 起動失敗: ${String(error)}`);
        appendSystemLog(`lsp failed: ${String(error)}`);
        addToast({
          level: "error",
          title: "LSP の起動に失敗しました",
          detail: String(error),
        });
      });
  }, [addToast, appendSystemLog, rootPath, userSettings.lsp.enabled]);

  useEffect(() => {
    if (initialWorkspaceOpenRef.current || rootPath || state.phase !== "ready" || !sessionHydrated) {
      return;
    }

    initialWorkspaceOpenRef.current = true;
    const initialWorkspacePath = INITIAL_WORKSPACE_PATH || sessionWorkspaceRoot;
    if (initialWorkspacePath) {
      void openWorkspace(initialWorkspacePath);
    }
  }, [openWorkspace, rootPath, sessionHydrated, sessionWorkspaceRoot, state.phase]);

  useEffect(() => {
    if (!rootPath) {
      return;
    }
    setSessionWorkspaceRoot(rootPath);
  }, [rootPath, setSessionWorkspaceRoot]);

  useEffect(() => {
    if (!rootPath || !terminalSession.id || terminalSession.cwd === rootPath) {
      return;
    }
    const staleTerminalId = terminalSession.id;
    void terminalKill(staleTerminalId).finally(() => {
      setTerminalSession(INITIAL_TERMINAL_SESSION);
    });
  }, [rootPath, terminalSession.cwd, terminalSession.id]);

  useEffect(() => {
    if (userSettings.projectIndex.enabled) {
      return;
    }
    setProjectIndexStatus({
      rootPath,
      state: "disabled",
      fileCount: 0,
      remlFileCount: 0,
      symbolCount: 0,
      dependencyCount: 0,
      skippedLargeFiles: 0,
      truncated: false,
      durationMs: 0,
    });
  }, [rootPath, userSettings.projectIndex.enabled]);

  useEffect(() => {
    if (!userSettings.git.autoRefresh) {
      if (!userSettings.git.enabled) {
        void refreshGitStatus();
      }
      return;
    }
    void refreshGitStatus();
  }, [refreshGitStatus, userSettings.git.autoRefresh, userSettings.git.enabled]);

  useEffect(() => {
    if (!userSettings.git.enabled || !userSettings.git.graphEnabled || !rootPath) {
      clearGitGraph();
      return;
    }
    if (sourceControlViewMode === "graph" && gitStatusResult?.isRepository) {
      loadSourceControlGraph();
    }
  }, [
    clearGitGraph,
    gitStatusResult?.isRepository,
    loadSourceControlGraph,
    rootPath,
    sourceControlViewMode,
    userSettings.git.enabled,
    userSettings.git.graphEnabled,
  ]);

  useEffect(() => {
    if (!rootPath || sourceControlViewMode !== "graph" || !selectedGitGraphCommitHash) {
      return;
    }
    void loadGitGraphCommitFiles(rootPath, selectedGitGraphCommitHash);
  }, [loadGitGraphCommitFiles, rootPath, selectedGitGraphCommitHash, sourceControlViewMode]);

  useEffect(() => {
    void loadRunConfigurations();
  }, [loadRunConfigurations]);

  useEffect(() => {
    setEditorSession(
      tabs.map((tab) => tab.path),
      activePath,
    );
    if (activePath) {
      markRecentPath(activePath);
    }
  }, [activePath, markRecentPath, setEditorSession, tabs]);

  useEffect(() => {
    setSessionBottomTab(activeBottomTab);
  }, [activeBottomTab, setSessionBottomTab]);

  useEffect(() => {
    const handleBeforeUnload = (event: BeforeUnloadEvent) => {
      if (!useEditorStore.getState().tabs.some((tab) => tab.content !== tab.savedContent)) {
        return;
      }
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => window.removeEventListener("beforeunload", handleBeforeUnload);
  }, []);

  useEffect(() => {
    if (restoredTabsRef.current || !rootPath) {
      return;
    }

    restoredTabsRef.current = true;
    void (async () => {
      for (const path of sessionOpenPaths) {
        await openDocument(path);
      }
      if (sessionActivePath) {
        setActivePath(sessionActivePath);
      }
    })();
  }, [openDocument, rootPath, sessionActivePath, sessionOpenPaths, setActivePath]);

  useEffect(() => {
    if (!rootPath || !userSettings.lsp.enabled) {
      return;
    }

    const timerId = window.setInterval(() => {
      void lspDrainDiagnostics()
        .then((events) => {
          if (!Array.isArray(events) || events.length === 0) {
            return;
          }
          replaceDiagnostics(events);
        })
        .catch((error) => {
          setDiagnosticsStatus(`診断取得失敗: ${String(error)}`);
        });
    }, 400);

    return () => {
      window.clearInterval(timerId);
    };
  }, [replaceDiagnostics, rootPath, setDiagnosticsStatus, userSettings.lsp.enabled]);

  useEffect(() => {
    if (!rootPath) {
      setFileSearchResults([]);
      setTextSearchResults([]);
      return;
    }

    if (userSettings.search.enabled && userSettings.search.preloadFilesOnWorkspaceOpen) {
      void workspaceSearchFiles(rootPath, "", userSettings.search.maxFileResults)
        .then(setFileSearchResults)
        .catch((error) => appendSystemLog(`[search] file index failed ${String(error)}`));
    } else {
      setFileSearchResults([]);
    }
    if (userSettings.projectIndex.enabled && userSettings.projectIndex.autoBuildOnWorkspaceOpen) {
      void rebuildProjectIndex("workspace open");
    }
  }, [
    appendSystemLog,
    rebuildProjectIndex,
    rootPath,
    userSettings.projectIndex.autoBuildOnWorkspaceOpen,
    userSettings.projectIndex.enabled,
    userSettings.search.enabled,
    userSettings.search.maxFileResults,
    userSettings.search.preloadFilesOnWorkspaceOpen,
  ]);

  useEffect(() => {
    if (
      !commandPaletteOpen ||
      commandPaletteMode !== "workspaceSymbols"
    ) {
      return;
    }

    const query = commandSearchText;
    const timerId = window.setTimeout(() => {
      const request = Promise.all([
        isLspCapabilityEnabled("workspaceSymbols")
          ? lspRequestWorkspaceSymbols(query)
              .then((result) => toWorkspaceSymbolPaletteItems(result.result))
              .catch((error) => {
                appendSystemLog(`[lsp] workspace symbols failed; using Project Index ${String(error)}`);
                return [];
              })
          : Promise.resolve([]),
        rootPath && userSettings.projectIndex.enabled
          ? projectIndexSearchSymbols(query, userSettings.projectIndex.maxWorkspaceSymbols)
              .then((result) => projectSymbolsToPaletteItems(rootPath, result.symbols))
              .catch((error) => {
                appendSystemLog(`[project-index] workspace symbols failed ${String(error)}`);
                return [];
              })
          : Promise.resolve([]),
      ]).then(([lspItems, indexItems]) => mergePaletteItems(lspItems, indexItems));
      void request
        .then((items) => {
          if (!commandPaletteOpen || modeForCommandQuery(commandQuery) !== "workspaceSymbols") {
            return;
          }
          setWorkspaceSymbolItems(items);
        })
        .catch((error) => setLspStatus(`workspace/symbol 失敗: ${String(error)}`));
    }, 250);

    return () => {
      window.clearTimeout(timerId);
    };
  }, [
    commandPaletteMode,
    commandPaletteOpen,
    commandQuery,
    commandSearchText,
    appendSystemLog,
    rootPath,
    serverCapabilities.workspaceSymbols,
    userSettings.lsp.capabilities.workspaceSymbols,
    userSettings.lsp.enabled,
    userSettings.projectIndex.enabled,
    userSettings.projectIndex.maxWorkspaceSymbols,
  ]);

  useEffect(() => {
    if (!rootPath) {
      return;
    }

    for (const tab of tabs) {
      if (openNotifiedPathsRef.current.has(tab.path)) {
        continue;
      }
      const lspLanguageId = lspLanguageIdForPath(tab.path);
      if (!lspLanguageId) {
        continue;
      }

      openNotifiedPathsRef.current.add(tab.path);
      sentContentRef.current.set(tab.path, tab.content);
      void lspNotifyDidOpen(tab.path, tab.content, lspLanguageId).catch((error) => {
        setLspStatus(`didOpen 失敗: ${String(error)}`);
      });
    }
  }, [rootPath, tabs]);

  useEffect(() => {
    if (!activeTab || !rootPath || !lspLanguageIdForPath(activeTab.path)) {
      return;
    }

    const previousContent = sentContentRef.current.get(activeTab.path);
    if (previousContent === activeTab.content) {
      return;
    }

    const timerId = window.setTimeout(() => {
      if (sentContentRef.current.get(activeTab.path) === activeTab.content) {
        return;
      }
      sentContentRef.current.set(activeTab.path, activeTab.content);
      void lspNotifyDidChange(activeTab.path, activeTab.content).catch((error) => {
        setLspStatus(`didChange 失敗: ${String(error)}`);
      });
    }, 180);

    return () => {
      window.clearTimeout(timerId);
    };
  }, [activeTab, rootPath]);

  useEffect(() => {
    if (!activeTab || !rootPath || !userSettings.editor.autoSave) {
      return;
    }
    if (!isTabDirty(activeTab.path)) {
      return;
    }
    if (autoSaveSuspendedPathsRef.current.has(activeTab.path)) {
      return;
    }

    const path = activeTab.path;
    const content = activeTab.content;
    const timerId = window.setTimeout(() => {
      const latestTab = useEditorStore
        .getState()
        .tabs.find((tab) => tab.path === path);
      if (autoSaveSuspendedPathsRef.current.has(path)) {
        return;
      }
      if (!latestTab || latestTab.content !== content || latestTab.content === latestTab.savedContent) {
        return;
      }
      void saveTabContent(latestTab, { source: "auto" }).catch((error) => {
        addToast({
          level: "error",
          title: "Auto save に失敗しました",
          detail: String(error),
        });
        appendSystemLog(`[editor] auto save failed ${path}: ${String(error)}`);
      });
    }, userSettings.editor.autoSaveDelayMs);

    return () => {
      window.clearTimeout(timerId);
    };
  }, [
    activeTab,
    addToast,
    appendSystemLog,
    isTabDirty,
    rootPath,
    userSettings.editor.autoSave,
    userSettings.editor.autoSaveDelayMs,
  ]);

  useEffect(() => {
    if (!monacoRef.current) {
      return;
    }

    const monaco = monacoRef.current;
    for (const model of monaco.editor.getModels()) {
      const diagnostics = userSettings.decorations.diagnostics && isRemlCodePath(model.uri.fsPath)
        ? diagnosticsByUri[model.uri.toString()] ?? []
        : [];
      monaco.editor.setModelMarkers(
        model,
        "reml-problems",
        diagnostics.map((diagnostic) => toMarker(monaco, diagnostic)),
      );
    }
  }, [diagnosticsByUri, userSettings.decorations.diagnostics]);

  useEffect(() => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }

    for (const [groupId, editor] of editorRefsByGroupRef.current.entries()) {
      const model = editor.getModel();
      if (!model) {
        continue;
      }
      const modelPath = model.uri.fsPath;
      const decorations = userSettings.decorations.diagnostics
        ? problems
            .filter((problem) => problem.path === modelPath)
            .map((problem) => toDiagnosticEditorDecoration(monaco, problem))
        : [];
      const collection =
        diagnosticDecorationsByGroupRef.current.get(groupId) ??
        editor.createDecorationsCollection();
      collection.set(decorations);
      diagnosticDecorationsByGroupRef.current.set(groupId, collection);
    }
  }, [
    activeTab?.path,
    editorDecorationRevision,
    problems,
    secondaryActiveTab?.path,
    splitEditorOpen,
    userSettings.decorations.diagnostics,
  ]);

  useEffect(() => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }

    for (const [groupId, editor] of editorRefsByGroupRef.current.entries()) {
      const model = editor.getModel();
      if (!model) {
        continue;
      }
      const relativePath = rootPath && model.uri.fsPath.startsWith(rootPath)
        ? model.uri.fsPath.slice(rootPath.length).replace(/^\//, "")
        : model.uri.fsPath;
      const decorations = userSettings.decorations.gitConflicts &&
        (gitConflictPaths.has(relativePath) || gitConflictPaths.has(model.uri.fsPath))
        ? toGitConflictMarkerDecorations(monaco, model.getValue())
        : [];
      const collection =
        conflictDecorationsByGroupRef.current.get(groupId) ??
        editor.createDecorationsCollection();
      collection.set(decorations);
      conflictDecorationsByGroupRef.current.set(groupId, collection);
    }
  }, [
    activeTab?.content,
    activeTab?.path,
    editorDecorationRevision,
    gitConflictPaths,
    rootPath,
    secondaryActiveTab?.content,
    secondaryActiveTab?.path,
    splitEditorOpen,
    userSettings.decorations.gitConflicts,
  ]);

  useEffect(() => {
    if (!userSettings.debug.enabled) {
      return;
    }
    void debugState()
      .then((snapshot) => {
        applyDebugSnapshot(snapshot);
      })
      .catch((error) => {
        appendSystemLog(`[debug] state query failed: ${String(error)}`);
      });
    return onDebugEvent((event: DebugEvent) => {
      ingestDebugEvent(event);
      if (event.kind === "output" && event.text) {
        appendChannelLog("build", `[debug] ${event.text.trimEnd()}`);
      }
      if (event.kind === "breakpoint" && event.path) {
        setBreakpointVerification(event.path, [
          {
            line: event.line ?? 1,
            requestedLine: event.requestedLine,
            requestedColumn: event.requestedColumn,
            verified: event.verified,
            message: event.message,
          },
        ]);
      }
    });
  }, [
    appendChannelLog,
    appendSystemLog,
    applyDebugSnapshot,
    ingestDebugEvent,
    setBreakpointVerification,
    userSettings.debug.enabled,
  ]);

  useEffect(() => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }
    for (const [groupId, editor] of editorRefsByGroupRef.current.entries()) {
      const model = editor.getModel();
      if (!model) {
        continue;
      }
      const modelPath = model.uri.fsPath;
      const decorations = userSettings.decorations.breakpoints
        ? (breakpointsByPath[modelPath] ?? []).map((breakpoint) =>
            toBreakpointEditorDecoration(
              monaco,
              breakpoint.line,
              breakpoint.verified,
              breakpoint.enabled,
            ),
          )
        : [];
      const collection =
        breakpointDecorationsByGroupRef.current.get(groupId) ??
        editor.createDecorationsCollection();
      collection.set(decorations);
      breakpointDecorationsByGroupRef.current.set(groupId, collection);
    }
  }, [
    activeTab?.path,
    breakpointsByPath,
    editorDecorationRevision,
    secondaryActiveTab?.path,
    splitEditorOpen,
    userSettings.decorations.breakpoints,
  ]);

  useEffect(() => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }
    for (const [groupId, editor] of editorRefsByGroupRef.current.entries()) {
      const model = editor.getModel();
      const activePath = debugActiveFrame?.sourcePath;
      const decorations =
        userSettings.decorations.executionLine && model && activePath && model.uri.fsPath === activePath
          ? [toExecutionLineDecoration(monaco, debugActiveFrame.line)]
          : [];
      const collection =
        executionDecorationsByGroupRef.current.get(groupId) ??
        editor.createDecorationsCollection();
      collection.set(decorations);
      executionDecorationsByGroupRef.current.set(groupId, collection);
    }
  }, [
    activeTab?.path,
    debugActiveFrame,
    editorDecorationRevision,
    secondaryActiveTab?.path,
    splitEditorOpen,
    userSettings.decorations.executionLine,
  ]);

  useEffect(() => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }
    for (const [groupId, editor] of editorRefsByGroupRef.current.entries()) {
      const model = editor.getModel();
      const modelPath = model?.uri.fsPath;
      const artifactPreview = modelPath ? artifactPreviewForPath(debugArtifactLocationPreview, modelPath) : null;
      const decorations =
        userSettings.decorations.artifactMatches && artifactPreview?.lineIndexes && artifactPreview.lineIndexes.length > 0
          ? toDebugArtifactLineDecorations(monaco, artifactPreview.lineIndexes, artifactPreview)
          : userSettings.decorations.artifactMatches && modelPath && debugDisassemblyDecorationRef.current?.path === modelPath
            ? [toExecutionLineDecoration(monaco, debugDisassemblyDecorationRef.current.lineIndex + 1)]
          : [];
      const collection =
        artifactDecorationsByGroupRef.current.get(groupId) ??
        editor.createDecorationsCollection();
      collection.set(decorations);
      artifactDecorationsByGroupRef.current.set(groupId, collection);
    }
  }, [
    activeTab?.path,
    debugArtifactLocationPreview,
    editorDecorationRevision,
    secondaryActiveTab?.path,
    splitEditorOpen,
    userSettings.decorations.artifactMatches,
  ]);

  useEffect(() => {
    if (!activeTab) {
      return;
    }
    applyPendingRevealForPath(activeTab.path);
  }, [activeTab]);

  useEffect(() => {
    if (!activeTab) {
      return;
    }
    restoreGroupViewState(PRIMARY_GROUP_ID, activeTab.path);
  }, [activeTab]);

  useEffect(() => {
    if (!splitEditorOpen || !secondaryActiveTab) {
      return;
    }
    restoreGroupViewState(SECONDARY_GROUP_ID, secondaryActiveTab.path);
  }, [secondaryActiveTab, splitEditorOpen]);

  const notifyLspDocumentSaved = (path: string, content: string) => {
    if (!lspLanguageIdForPath(path)) {
      return;
    }
    const previousContent = sentContentRef.current.get(path);
    if (previousContent !== content) {
      sentContentRef.current.set(path, content);
      void lspNotifyDidChange(path, content).catch((error) => {
        setLspStatus(`didChange 失敗: ${String(error)}`);
      });
    }
    void lspNotifyDidSave(path, content).catch((error) => {
      setLspStatus(`didSave 失敗: ${String(error)}`);
    });
  };

  const closeDocumentDiagnostics = (path: string) => {
    removeDiagnosticsPath(path);
    openNotifiedPathsRef.current.delete(path);
    sentContentRef.current.delete(path);
    if (!lspLanguageIdForPath(path)) {
      return;
    }
    void lspNotifyDidClose(path).catch((error) => {
      setLspStatus(`didClose 失敗: ${String(error)}`);
    });
  };

  const closeDocumentDiagnosticsForPaths = (paths: string[]) => {
    for (const path of paths) {
      closeDocumentDiagnostics(path);
    }
  };

  const cleanupClosedDocuments = (paths: string[]) => {
    closeDocumentDiagnosticsForPaths(paths);
    for (const path of paths) {
      for (const key of Array.from(viewStateByGroupPathRef.current.keys())) {
        if (key.endsWith(`\u0000${path}`)) {
          viewStateByGroupPathRef.current.delete(key);
        }
      }
      disposeEditorModel(path);
    }
  };

  const mountedEditorForPath = (path: string) => {
    for (const editor of editorRefsByGroupRef.current.values()) {
      if (editor.getModel()?.uri.fsPath === path) {
        return editor;
      }
    }
    return null;
  };

  const saveTabContent = async (
    tab: NonNullable<typeof activeTab>,
    options: { format?: boolean; source?: "manual" | "auto" | "task" } = {},
  ) => {
    const mountedEditor = mountedEditorForPath(tab.path);
    if (options.format && mountedEditor) {
      await mountedEditor.getAction("editor.action.formatDocument")?.run();
    }
    const savedContent = mountedEditor?.getValue() ?? tab.content;

    await documentSaveFile(tab.path, savedContent);
    replaceDocumentContent(tab.path, savedContent, true);
    notifyLspDocumentSaved(tab.path, savedContent);

    if (options.source === "auto") {
      appendSystemLog(`[editor] auto saved ${tab.path}`);
    }
    return savedContent;
  };

  const handleSave = async () => {
    if (!activeTab) {
      return;
    }

    await saveTabContent(activeTab, {
      format: userSettings.formatter.formatOnSave,
      source: "manual",
    });
  };
  saveActiveForTestRef.current = handleSave;

  const viewStateKey = (groupId: string, path: string) => `${groupId}\u0000${path}`;

  const pathForEditorGroup = (groupId: string) => {
    if (groupId === SECONDARY_GROUP_ID) {
      return secondaryActiveTab?.path ?? activePath;
    }
    return activePath;
  };

  const saveGroupViewState = (groupId: string) => {
    const path = pathForEditorGroup(groupId);
    const editor = editorRefsByGroupRef.current.get(groupId);
    if (!path || !editor) {
      return;
    }
    viewStateByGroupPathRef.current.set(viewStateKey(groupId, path), editor.saveViewState());
  };

  const saveCurrentViewState = () => {
    saveGroupViewState(useEditorGroupStore.getState().activeGroupId);
  };

  const restoreGroupViewState = (groupId: string, path: string) => {
    const editor = editorRefsByGroupRef.current.get(groupId);
    const viewState = viewStateByGroupPathRef.current.get(viewStateKey(groupId, path));
    if (pendingRevealRef.current?.path === path) {
      return;
    }
    if (!editor || !viewState) {
      return;
    }
    window.setTimeout(() => {
      editor.restoreViewState(viewState);
      editor.focus();
    }, 0);
  };

  const handleCloseSplitEditor = useCallback(() => {
    saveGroupViewState(SECONDARY_GROUP_ID);
    closeSplitEditor();
    window.requestAnimationFrame(() => {
      const primaryEditor = editorRefsByGroupRef.current.get(PRIMARY_GROUP_ID);
      primaryEditor?.layout();
      primaryEditor?.focus();
    });
  }, [closeSplitEditor, saveGroupViewState]);

  const openEditorContextMenu = (
    event: ReactMouseEvent<HTMLElement>,
    groupId: string,
  ) => {
    event.preventDefault();
    event.stopPropagation();
    useEditorGroupStore.getState().setActiveGroupId(groupId);
    editorRefsByGroupRef.current.get(groupId)?.focus();
    setEditorContextMenu({ groupId, x: event.clientX, y: event.clientY });
  };

  const runEditorContextAction = (actionId: string) => {
    const editor = editorContextMenu
      ? editorRefsByGroupRef.current.get(editorContextMenu.groupId)
      : editorRef.current;
    setEditorContextMenu(null);
    if (!editor) {
      return;
    }
    editor.focus();
    const action = editor.getAction(actionId);
    if (!action) {
      return;
    }
    void action.run().catch((error) => {
      appendSystemLog(`[editor] context action failed ${actionId}: ${String(error)}`);
    });
  };

  const disposeEditorModel = (path: string) => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }
    monaco.editor.getModel(monaco.Uri.file(path))?.dispose();
  };

  const disposeEditorModelsUnder = (path: string) => {
    const monaco = monacoRef.current;
    if (!monaco) {
      return;
    }
    for (const model of monaco.editor.getModels()) {
      const modelPath = model.uri.fsPath;
      if (modelPath === path || modelPath.startsWith(`${path}/`)) {
        model.dispose();
      }
    }
  };

  const moveViewState = (fromPath: string, toPath: string) => {
    const moved: Array<[string, MonacoEditorApi.ICodeEditorViewState | null]> = [];
    for (const [key, state] of viewStateByGroupPathRef.current.entries()) {
      const separatorIndex = key.indexOf("\u0000");
      const groupId = key.slice(0, separatorIndex);
      const path = key.slice(separatorIndex + 1);
      if (path === fromPath) {
        moved.push([viewStateKey(groupId, toPath), state]);
        viewStateByGroupPathRef.current.delete(key);
      }
    }
    for (const [key, state] of moved) {
      viewStateByGroupPathRef.current.set(key, state);
    }
  };

  const moveViewStatesUnder = (fromPath: string, toPath: string) => {
    const moved: Array<[string, MonacoEditorApi.ICodeEditorViewState | null]> = [];
    for (const [key, state] of viewStateByGroupPathRef.current.entries()) {
      const separatorIndex = key.indexOf("\u0000");
      const groupId = key.slice(0, separatorIndex);
      const path = key.slice(separatorIndex + 1);
      if (path === fromPath || path.startsWith(`${fromPath}/`)) {
        moved.push([viewStateKey(groupId, path.replace(fromPath, toPath)), state]);
        viewStateByGroupPathRef.current.delete(key);
      }
    }
    for (const [key, state] of moved) {
      viewStateByGroupPathRef.current.set(key, state);
    }
  };

  const requestConfirm = (state: ConfirmDialogState) => {
    confirmResolverRef.current?.(false);
    setConfirmDialog(state);
    return new Promise<boolean>((resolve) => {
      confirmResolverRef.current = resolve;
    });
  };

  const resolveConfirm = (value: boolean) => {
    confirmResolverRef.current?.(value);
    confirmResolverRef.current = null;
    setConfirmDialog(null);
  };

  const requestTextInput = (state: TextInputDialogState) => {
    textInputResolverRef.current?.(null);
    setTextInputDialog(state);
    return new Promise<string | null>((resolve) => {
      textInputResolverRef.current = resolve;
    });
  };

  const resolveTextInput = (value: string | null) => {
    textInputResolverRef.current?.(value);
    textInputResolverRef.current = null;
    setTextInputDialog(null);
  };

  const confirmDestructive = async (title: string, detail?: string) => {
    const accepted = await requestConfirm({
      title,
      detail,
      confirmLabel: "Continue",
      danger: true,
    });
    if (!accepted) {
      addToast({
        level: "info",
        title: "操作をキャンセルしました",
        detail: title,
      });
    }
    return accepted;
  };

  const confirmDirtyTabs = async (
    paths: string[],
    title: string,
    detailForDirtyTabs: (dirtyTabs: typeof tabs) => string,
  ) => {
    const dirtyTabs = tabs.filter((tab) => paths.includes(tab.path) && isTabDirty(tab.path));
    if (dirtyTabs.length === 0) {
      return true;
    }
    return confirmDestructive(title, detailForDirtyTabs(dirtyTabs));
  };

  const workspaceEntryActions = useWorkspaceEntryActions({
    rootPath,
    reloadTree,
    openDocument,
    removePath,
    removePathTree,
    renamePath,
    renamePathTree,
    removeDiagnosticsPath,
    removeDiagnosticsPathTree,
    renameDiagnosticsPath,
    renameDiagnosticsPathTree,
    clearTaskResultsForPath,
    clearTaskResultsForPathTree,
    moveViewState,
    moveViewStatesUnder,
    disposeEditorModel,
    disposeEditorModelsUnder,
    forgetDocumentRuntimeState: (path) => {
      openNotifiedPathsRef.current.delete(path);
      sentContentRef.current.delete(path);
    },
    appendSystemLog,
    addToast,
  });

  const handleCloseTab = async (path: string) => {
    saveCurrentViewState();
    const tab = tabs.find((entry) => entry.path === path);
    const accepted = await confirmDirtyTabs(
      [path],
      `未保存の変更があります。${tab?.title ?? path} を閉じますか？`,
      () => "保存していない内容はタブを閉じると破棄されます。",
    );
    if (!accepted) {
      return;
    }

    closeTab(path);
    cleanupClosedDocuments([path]);
    if (secondaryActivePath === path) {
      setSecondaryActivePath(activePath === path ? null : activePath);
    }
  };

  const handleSelectTab = (path: string) => {
    saveCurrentViewState();
    setActivePath(path);
  };

  const handleReorderTab = (
    sourcePath: string,
    targetPath: string,
    position?: "before" | "after",
  ) => {
    reorderTab(sourcePath, targetPath, position);
  };

  const handleNativeTabContextMenu = (path: string, pinned: boolean) => {
    void showTabContextMenu(path, pinned).catch((error) => {
      appendSystemLog(`[tab] context menu failed ${String(error)}`);
    });
  };

  const handleCloseSavedTabs = () => {
    const beforePaths = tabs.map((tab) => tab.path);
    closeSavedTabs();
    const remainingPaths = new Set(useEditorStore.getState().tabs.map((tab) => tab.path));
    cleanupClosedDocuments(beforePaths.filter((path) => !remainingPaths.has(path)));
    if (secondaryActivePath && !useEditorStore.getState().tabs.some((tab) => tab.path === secondaryActivePath)) {
      setSecondaryActivePath(useEditorStore.getState().activePath);
    }
  };

  const handleCloseOtherTabs = async (path: string) => {
    const closeCandidatePaths = tabs
      .filter((tab) => tab.path !== path && !tab.pinned)
      .map((tab) => tab.path);
    const accepted = await confirmDirtyTabs(
      closeCandidatePaths,
      "未保存のタブがあります。他のタブを閉じますか？",
      (dirtyTabs) =>
        `${dirtyTabs.length} 件の未保存タブは保持されます。保存済みタブだけ閉じます。`,
    );
    if (!accepted) {
      return;
    }
    const beforePaths = tabs.map((tab) => tab.path);
    closeOtherTabs(path);
    const remainingPaths = new Set(useEditorStore.getState().tabs.map((tab) => tab.path));
    cleanupClosedDocuments(beforePaths.filter((entry) => !remainingPaths.has(entry)));
    const currentSecondary = useEditorGroupStore.getState().secondaryActivePath;
    setSecondaryActivePath(
      currentSecondary &&
        useEditorStore.getState().tabs.some((tab) => tab.path === currentSecondary)
        ? currentSecondary
        : path,
    );
  };

  const handleCloseTabsToRight = (path: string) => {
    const beforePaths = tabs.map((tab) => tab.path);
    closeTabsToRight(path);
    const remainingPaths = new Set(useEditorStore.getState().tabs.map((tab) => tab.path));
    cleanupClosedDocuments(beforePaths.filter((entry) => !remainingPaths.has(entry)));
    const currentSecondary = useEditorGroupStore.getState().secondaryActivePath;
    setSecondaryActivePath(
      currentSecondary &&
        useEditorStore.getState().tabs.some((tab) => tab.path === currentSecondary)
        ? currentSecondary
        : path,
    );
  };

  const ensureSavedBeforeTask = async (targetOverride?: string) => {
    if (targetOverride) {
      const matchingTab = tabs.find((tab) => tab.path === targetOverride);
      if (matchingTab && isTabDirty(matchingTab.path)) {
        if (!userSettings.task.autoSaveBeforeRun) {
          throw new Error("未保存の変更があります。保存してから実行してください。");
        }
        await saveTabContent(matchingTab, { source: "task" });
      }
      return targetOverride;
    }
    if (!activeTab) {
      throw new Error("アクティブなファイルがありません。");
    }
    if (isTabDirty(activeTab.path)) {
      if (!userSettings.task.autoSaveBeforeRun) {
        throw new Error("未保存の変更があります。保存してから実行してください。");
      }
      await saveTabContent(activeTab, { source: "task" });
    }
    return activeTab.path;
  };

  const handleCheck = async () => {
    setActiveBottomTab("system");
    setActiveChannel("check");

    try {
      const targetPath = await ensureSavedBeforeTask();
      startTask("check", targetPath);
      markDiagnosticsSourceStale("check");
      appendSystemLog(`[check] started ${targetPath}`);
      const result = await taskRunCheck(targetPath);
      finishCheck(result);
      appendSystemLog(`[check] ${result.success ? "completed" : "failed"} ${targetPath}`);
      addToast({
        level: result.success ? "success" : "error",
        title: result.success ? "Check が完了しました" : "Check が失敗しました",
        detail: targetPath,
      });
    } catch (error) {
      failTask("check", String(error));
      appendSystemLog(`[check] error ${String(error)}`);
      addToast({
        level: "error",
        title: "Check の実行に失敗しました",
        detail: String(error),
      });
    }
  };

  const handleBuildRun = async (
    targetOverride?: string,
    options?: Pick<RunConfiguration, "args" | "env" | "cwd" | "stdin" | "timeoutMs">,
  ) => {
    setTestRunOutput(null);
    setActiveBottomTab("system");
    setActiveChannel("build");

    try {
      const targetPath = await ensureSavedBeforeTask(targetOverride);
      startTask("build", targetPath);
      markDiagnosticsSourceStale("build");
      markDiagnosticsSourceStale("run");
      appendSystemLog(`[build/run] started ${targetPath}`);
      const result = await taskBuildRun(targetPath, options);
      finishBuildRun(result);
      if (result.success && result.execution?.success) {
        setActiveChannel("run");
      } else {
        setActiveChannel("build");
      }
      appendSystemLog(`[build/run] ${result.success ? "completed" : "failed"} ${targetPath}`);
      addToast({
        level: result.success ? "success" : "error",
        title: result.success ? "Build / Run が完了しました" : "Build / Run が失敗しました",
        detail: targetPath,
      });
      return Boolean(result.success && result.execution?.success);
    } catch (error) {
      failTask("build", String(error));
      setActiveBottomTab("system");
      setActiveChannel("build");
      appendSystemLog(`[build/run] error ${String(error)}`);
      addToast({
        level: "error",
        title: "Build / Run の実行に失敗しました",
        detail: String(error),
      });
      return false;
    }
  };

  const handleRunTests = async (compatMain: boolean) => {
    setBottomPanelOpen(true);
    setActiveBottomTab("system");
    setActiveChannel("run");
    setTestRunOutput("テストを準備しています。");
    try {
      const targetPath = await ensureSavedBeforeTask();
      setTestRunOutput(`${targetPath}\nテストを実行しています。`);
      const result = await taskRunTests(targetPath, rootPath, compatMain);
      const { counts } = result;
      const mode = result.mode === "run_error" ? result.execution_mode : result.mode;
      const units = mode === "compat_main"
        ? [
            ["main の候補", counts.main_candidates],
            ["main の実行", counts.main_executions],
            ["検査", counts.assertions],
            ["操作", counts.operations],
          ]
        : [
            ["宣言", counts.test_declarations],
            ["選択", counts.selected_tests],
            ["選択対象外", counts.excluded_tests],
            ["検査", counts.assertions],
          ];
      const lines = [
        targetPath,
        mode === "compat_main" ? "互換 main テスト" : "第一級テスト",
        ...units.map(([label, count]) => `${label} ${count ?? "情報なし"}`),
        `終了コード ${result.process_exit_code ?? "情報なし"}`,
      ];
      if (result.mode === "run_error") {
        lines.push(`[${result.stage}] ${result.diagnostic.code} ${result.diagnostic.message}`);
      } else if (result.mode === "first_class") {
        for (const test of result.tests) {
          const reason = test.attachments?.find((attachment) => attachment.name === "test.skip_reason")?.content;
          lines.push([test.status, test.test_id, test.failure_phase, test.diagnostic_code, reason].filter(Boolean).join("  "));
        }
      } else {
        for (const test of result.cases) {
          const phase = [
            test.phases.source_checked && "ソース検査済み",
            test.phases.harness_accepted && "実行準備済み",
            test.phases.main_executed ? "main 起動済み" : "main 未起動",
          ].filter(Boolean).join("・");
          lines.push([
            test.status,
            test.name,
            phase,
            ...test.diagnostics.map((diagnostic) => [diagnostic.stage, diagnostic.code].filter(Boolean).join(" ")),
          ].join("  "));
        }
      }
      setTestRunOutput(lines.join("\n"));
      addToast({
        level: result.process_exit_code === 0 ? "success" : "error",
        title: result.process_exit_code === 0 ? "テストが完了しました" : "テスト結果を確認してください",
        detail: targetPath,
      });
    } catch (error) {
      setTestRunOutput(String(error));
      addToast({ level: "error", title: "テストを実行できませんでした", detail: String(error) });
    }
  };

  const handleCanonicalExecute = async (
    configuration: RunConfiguration,
    targetOverride?: string,
  ) => {
    setTestRunOutput(null);
    setActiveBottomTab("system");
    setActiveChannel("run");

    try {
      const targetPath = await ensureSavedBeforeTask(targetOverride);
      startTask("run", targetPath);
      const runId = useExecutionStore.getState().tasks.run.runId;
      markDiagnosticsSourceStale("run");
      appendSystemLog(`[run:${configuration.engine}] started ${targetPath}`);
      const result = await taskExecute(targetPath, canonicalExecutionOptions(configuration), runId);
      finishExecution(result);
      const success = result.taskCompleted
        && result.outcome.termination === "exited"
        && result.outcome.exit_status === 0;
      appendSystemLog(
        `[run:${configuration.engine}] ${success ? "completed" : result.outcome.termination} ${targetPath}`,
      );
      addToast({
        level: success ? "success" : "error",
        title: success ? `${configuration.engine} Run が完了しました` : `${configuration.engine} Run が終了しました`,
        detail: result.outcome.termination === "exited"
          ? `${targetPath} (exit ${String(result.outcome.exit_status)})`
          : `${targetPath} (${result.outcome.termination})`,
      });
      return success;
    } catch (error) {
      failTask("run", String(error));
      appendSystemLog(`[run:${configuration.engine}] error ${String(error)}`);
      addToast({
        level: "error",
        title: `${configuration.engine} Run の実行に失敗しました`,
        detail: String(error),
      });
      return false;
    }
  };

  const handleQuickRun = async () => {
    const configuration = createCurrentFileRunConfiguration(activeTab?.path ?? null, rootPath)[0];
    if (!configuration) {
      addToast({ level: "error", title: "Runできるファイルがありません" });
      return false;
    }
    return handleCanonicalExecute(configuration, configuration.targetPath);
  };

  const handleDebugBuild = async (
    targetOverride?: string,
    options?: RunConfigurationRuntimeOptions,
  ) => {
    setActiveBottomTab("system");
    setActiveChannel("build");

    try {
      const targetPath = await ensureSavedBeforeTask(targetOverride);
      appendSystemLog(`[debug-build] started ${targetPath}`);
      const result = await taskDebugBuild(targetPath, {
        ...options,
        emitAssembly: options?.emitAssembly ?? true,
        keepArtifacts: options?.keepArtifacts ?? true,
      });
      if (result.success) {
        clearDebugArtifactPreviewCache();
        setDebugBuildArtifacts(toDebugBuildArtifacts(result));
      }
      const artifactLines = [
        `[debug-build] ${result.success ? "completed" : "failed"} ${targetPath}`,
        `buildDir=${result.buildDir}`,
        `mir=${result.mirPath}`,
        `llvm=${result.llvmPath}`,
        `object=${result.objectPath}`,
        result.assemblyPath ? `assembly=${result.assemblyPath}` : null,
        `executable=${result.executablePath}`,
      ].filter((line): line is string => Boolean(line));
      appendChannelLog("build", artifactLines);
      appendSystemLog(
        `[debug-build] ${result.success ? "completed" : "failed"} ${targetPath} buildDir=${result.buildDir}`,
      );
      addToast({
        level: result.success ? "success" : "error",
        title: result.success ? "Debug Build が完了しました" : "Debug Build が失敗しました",
        detail: result.buildDir,
      });
    } catch (error) {
      appendSystemLog(`[debug-build] error ${String(error)}`);
      addToast({
        level: "error",
        title: "Debug Build の実行に失敗しました",
        detail: String(error),
      });
    }
  };

  const resetDebugPreflight = () => {
    setDebugPreflightItems([
      { id: "config", label: "Run Config", status: "pending", detail: "checking selected configuration" },
      { id: "target", label: "Target", status: "pending", detail: "checking active file" },
      { id: "save", label: "Save state", status: "pending", detail: "checking document state" },
      { id: "build", label: "Debug build", status: "pending", detail: "waiting" },
      { id: "executable", label: "Executable", status: "pending", detail: "waiting" },
      { id: "adapter", label: "Debug adapter", status: "pending", detail: "waiting" },
      { id: "breakpoints", label: "Breakpoints", status: "pending", detail: "waiting" },
      { id: "session", label: "Debug session", status: "pending", detail: "waiting" },
    ]);
  };

  const updateDebugPreflight = (
    id: string,
    patch: Omit<Partial<DebugPreflightItem>, "id">,
  ) => {
    setDebugPreflightItems((items) =>
      items.map((item) => (item.id === id ? { ...item, ...patch } : item)),
    );
  };

  const handleDebugStart = async (configuration?: RunConfiguration) => {
    setActiveRightSidebarTab("debug");
    setRightSidebarOpen(true);
    setActiveBottomTab("system");
    setActiveChannel("build");
    resetDebugPreflight();
    try {
      if (!userSettings.debug.enabled) {
        updateDebugPreflight("session", {
          status: "error",
          detail: "Debug is disabled in Settings.",
        });
        throw new Error("Debug is disabled in Settings.");
      }
      const debugEngine = configuration?.engine ?? "aot";
      if (debugEngine === "llvm_jit") {
        updateDebugPreflight("adapter", {
          status: "error",
          detail: "LLVM JIT Debugは未supportです。AOTまたはMIRを選択してください。",
        });
        throw new Error("LLVM JIT Debugは未supportです。別engineへは自動切替しません。");
      }
      const configOptions = configuration ? runConfigurationRuntimeOptions(configuration) : undefined;
      const targetOverride = configuration ? resolveWorkspacePath(rootPath, configuration.targetPath) : undefined;
      updateDebugPreflight("config", {
        status: configuration ? "ok" : "warning",
        detail: configuration ? configuration.name : "active file fallback",
      });
      if (!targetOverride && !activeTab) {
        updateDebugPreflight("target", {
          status: "error",
          detail: "アクティブなファイルがありません。",
        });
        throw new Error("アクティブなファイルがありません。");
      }
      updateDebugPreflight("target", {
        status: "ok",
        detail: targetOverride ?? activeTab?.path ?? "",
      });
      const dirtyPath = targetOverride ?? activeTab?.path;
      const activeDirty = dirtyPath ? isTabDirty(dirtyPath) : false;
      if (activeDirty && !userSettings.task.autoSaveBeforeRun) {
        updateDebugPreflight("save", {
          status: "error",
          detail: "未保存の変更があります。保存してから実行してください。",
        });
        throw new Error("未保存の変更があります。保存してから実行してください。");
      }
      updateDebugPreflight("save", {
        status: activeDirty ? "warning" : "ok",
        detail: activeDirty ? "auto-save before debug" : "saved",
      });
      const targetPath = await ensureSavedBeforeTask(targetOverride);
      if (debugEngine === "mir") {
        clearDebugArtifactPreviewCache();
        setDebugBuildArtifacts(null);
        updateDebugPreflight("build", { status: "ok", detail: "typed MIR adapter compiles the source" });
        updateDebugPreflight("executable", { status: "ok", detail: targetPath });
        updateDebugPreflight("adapter", { status: "warning", detail: "auto-detect reml_mir_dap" });
        const breakpointInputs = useBreakpointStore.getState().inputsByPath();
        const enabledBreakpointCount = Object.values(breakpointInputs).reduce(
          (count, breakpoints) => count + breakpoints.length,
          0,
        );
        updateDebugPreflight("breakpoints", {
          status: enabledBreakpointCount > 0 ? "ok" : "warning",
          detail: `${enabledBreakpointCount} enabled`,
        });
        updateDebugPreflight("session", { status: "pending", detail: "starting reml_mir_dap" });
        const snapshot = await debugStart({
          program: targetPath,
          engine: "mir",
          profile: configuration?.profile ?? "debug",
          capabilities: configuration?.capabilities ?? [],
          engineOptions: configuration?.engineOptions ?? {},
          timeoutMs: configuration?.timeoutMs,
          cwd: configOptions?.cwd ?? rootPath,
          args: configOptions?.args,
          env: configOptions?.env,
          breakpoints: breakpointInputs,
        });
        applyDebugSnapshot(snapshot);
        updateDebugPreflight("session", {
          status: "ok",
          detail: snapshot.adapterPath ? `adapter=${snapshot.adapterPath}` : "MIR session started",
        });
        appendSystemLog(`[debug:mir] session started ${targetPath}`);
        return true;
      }
      updateDebugPreflight("build", { status: "pending", detail: "debug build running" });
      appendSystemLog(
        configuration
          ? `[debug] build started ${targetPath} config=${configuration.name}`
          : `[debug] build started ${targetPath}`,
      );
      const build = await taskDebugBuild(targetPath, {
        ...configOptions,
        emitAssembly: configOptions?.emitAssembly ?? true,
        keepArtifacts: configOptions?.keepArtifacts ?? true,
      });
      appendChannelLog("build", [
        `[debug] build ${build.success ? "completed" : "failed"} ${targetPath}`,
        `executable=${build.executablePath}`,
      ]);
      if (!build.success) {
        updateDebugPreflight("build", {
          status: "error",
          detail: build.message || "debug build failed",
        });
        updateDebugPreflight("session", {
          status: "error",
          detail: "debug build failed; session not started",
        });
        throw new Error(build.message || "debug build failed");
      }
      clearDebugArtifactPreviewCache();
      setDebugBuildArtifacts(toDebugBuildArtifacts(build));
      updateDebugPreflight("build", {
        status: "ok",
        detail: `${build.stages.length} stages / ${formatDurationLabel(build.durationMs)}`,
      });
      updateDebugPreflight("executable", {
        status: build.executablePath ? "ok" : "error",
        detail: build.executablePath || "executable path is empty",
      });
      if (!build.executablePath) {
        throw new Error("debug build did not produce an executable path.");
      }
      updateDebugPreflight("adapter", {
        status: userSettings.debug.lldbDapPath ? "ok" : "warning",
        detail: userSettings.debug.lldbDapPath || "auto-detect lldb-dap",
      });
      const breakpointInputs = useBreakpointStore.getState().inputsByPath();
      const enabledBreakpointCount = Object.values(breakpointInputs).reduce(
        (count, breakpoints) => count + breakpoints.length,
        0,
      );
      const storedBreakpointCount = Object.values(
        useBreakpointStore.getState().breakpointsByPath,
      ).reduce((count, breakpoints) => count + breakpoints.length, 0);
      updateDebugPreflight("breakpoints", {
        status: enabledBreakpointCount > 0 ? "ok" : "warning",
        detail:
          storedBreakpointCount === enabledBreakpointCount
            ? `${enabledBreakpointCount} enabled`
            : `${enabledBreakpointCount} enabled / ${storedBreakpointCount - enabledBreakpointCount} disabled`,
      });
      updateDebugPreflight("session", { status: "pending", detail: "starting adapter" });
      const snapshot = await debugStart({
        program: build.executablePath,
        engine: "aot",
        adapterPath: userSettings.debug.lldbDapPath || undefined,
        cwd: configOptions?.cwd ?? build.buildDir,
        args: configOptions?.args,
        env: configOptions?.env,
        breakpoints: breakpointInputs,
      });
      applyDebugSnapshot(snapshot);
      updateDebugPreflight("session", {
        status: "ok",
        detail: snapshot.adapterPath ? `adapter=${snapshot.adapterPath}` : "session started",
      });
      appendSystemLog(
        configuration
          ? `[debug] session started ${build.executablePath} config=${configuration.name}`
          : `[debug] session started ${build.executablePath}`,
      );
      return true;
    } catch (error) {
      updateDebugPreflight("session", {
        status: "error",
        detail: String(error),
      });
      appendSystemLog(`[debug] start failed: ${String(error)}`);
      appendChannelLog("build", [`[debug] start failed`, String(error)]);
      addToast({
        level: "error",
        title: "Debug の開始に失敗しました",
        detail: String(error),
      });
      return false;
    }
  };

  const handleDebugStop = async () => {
    try {
      await debugStop();
      clearDebugSession();
      appendSystemLog("[debug] session stopped");
    } catch (error) {
      appendSystemLog(`[debug] stop failed: ${String(error)}`);
    }
  };

  const handleDebugControl = async (
    action: "continue" | "pause" | "stepOver" | "stepInto" | "stepOut",
  ) => {
    try {
      const threadId = useDebugSessionStore.getState().activeThreadId;
      if (action === "continue") {
        await debugContinue(threadId);
      } else if (action === "pause") {
        await debugPause(threadId);
      } else if (action === "stepOver") {
        await debugStepOver(threadId);
      } else if (action === "stepInto") {
        await debugStepInto(threadId);
      } else {
        await debugStepOut(threadId);
      }
    } catch (error) {
      appendSystemLog(`[debug] ${action} failed: ${String(error)}`);
      addToast({
        level: "error",
        title: "Debug 操作に失敗しました",
        detail: String(error),
      });
    }
  };

  const loadDebugFrameScopesAndVariables = async (frame: DebugStackFrame) => {
    if (!userSettings.debug.enabled) {
      return;
    }
    try {
      const scopes = await debugScopes(frame.id);
      ingestDebugEvent({ kind: "scopes", frameId: frame.id, scopes });
      await Promise.all(
        scopes
          .filter((scope) => scope.variablesReference > 0)
          .slice(0, userSettings.debug.maxVariableChildren)
          .map(async (scope) => {
            const variables = await debugVariables(scope.variablesReference);
            ingestDebugEvent({
              kind: "variables",
              variablesReference: scope.variablesReference,
              variables,
            });
          }),
      );
    } catch (error) {
      appendSystemLog(`[debug] load frame variables failed: ${String(error)}`);
    }
  };

  const handleDebugFrameReveal = async (frame: DebugStackFrame) => {
    setDebugActiveFrame(frame);
    void loadDebugFrameScopesAndVariables(frame);
    if (!frame.sourcePath) {
      return;
    }
    pendingRevealRef.current = {
      path: frame.sourcePath,
      line: Math.max(0, frame.line - 1),
      character: Math.max(0, frame.column - 1),
    };
    await openDocument(frame.sourcePath);
  };

  const applyPendingRevealForPath = (path: string) => {
    const pendingReveal = pendingRevealRef.current;
    const editor = editorRef.current;
    if (!pendingReveal || !editor || pendingReveal.path !== path) {
      return;
    }
    const modelPath = editor.getModel()?.uri.fsPath;
    if (modelPath !== path) {
      return;
    }
    pendingRevealRef.current = null;
    const position = {
      lineNumber: pendingReveal.line + 1,
      column: pendingReveal.character + 1,
    };
    editor.focus();
    editor.setPosition(position);
    editor.revealPositionInCenter(position);
  };

  const schedulePendingRevealForPath = (path: string, attempts = 80) => {
    if (attempts <= 0 || pendingRevealRef.current?.path !== path) {
      return;
    }
    window.setTimeout(() => {
      applyPendingRevealForPath(path);
      if (pendingRevealRef.current?.path === path) {
        schedulePendingRevealForPath(path, attempts - 1);
      }
    }, 25);
  };

  const handleDebugArtifactOpen = (artifact: DebugArtifactItem) => {
    if (artifact.id === "disassembly") {
      if (!userSettings.debug.disassemblyEnabled) {
        addToast({
          level: "warning",
          title: "Disassembly は無効です",
          detail: "Settings で Debug Disassembly を有効にしてください。",
        });
        return;
      }
      void (async () => {
        const document = await loadDebugDisassemblyDocument();
        if (document.currentLineIndex !== undefined) {
          debugDisassemblyDecorationRef.current = {
            path: document.path,
            lineIndex: document.currentLineIndex,
          };
          pendingRevealRef.current = {
            path: document.path,
            line: document.currentLineIndex,
            character: 0,
          };
        }
        openVirtualDocument(document.path, document.title, document.content, { preview: true });
        schedulePendingRevealForPath(document.path);
      })().catch((error) => {
        addToast({
          level: "error",
          title: "Disassembly を取得できません",
          detail: String(error),
        });
      });
      return;
    }
    if (!artifact.available || !artifact.path) {
      addToast({
        level: "warning",
        title: `${artifact.label} を開けません`,
        detail: artifact.detail,
      });
      return;
    }
    if (artifact.id === "source" && debugActiveFrame?.sourcePath === artifact.path) {
      void handleDebugFrameReveal(debugActiveFrame);
      return;
    }
    const artifactPath = artifact.path;
    void (async () => {
      const frame = debugActiveFrame;
      let openPath = artifactPath;
      if ((artifact.id === "llvm" || artifact.id === "assembly") && frame) {
        const document = await readDebugArtifactDocument(artifactPath);
        openPath = document.path;
        const match =
          artifact.id === "llvm"
            ? findLlvmDebugLocationLineInContent(document.content, frame.line)
            : findAssemblyDebugLocationLineInContent(document.content, frame.line, frame.sourcePath);
        if (match) {
          pendingRevealRef.current = {
            path: document.path,
            line: match.lineIndex,
            character: match.character,
          };
          appendSystemLog(
            `[debug] reveal ${artifact.label} ${document.path}:${match.lineIndex + 1} (${match.reason})`,
          );
        } else {
          addToast({
            level: "info",
            title: `${artifact.label} の対応位置が見つかりません`,
            detail: `source line ${frame.line} に対応する debug location を検出できませんでした。`,
          });
        }
      }
      await openDocument(openPath, { preview: true });
      schedulePendingRevealForPath(openPath);
    })().catch((error) => {
      addToast({
        level: "error",
        title: `${artifact.label} を開けません`,
        detail: String(error),
      });
    });
  };

  const loadDebugDisassemblyDocument = async (): Promise<DebugDisassemblyDocument> => {
    if (!debugActiveFrame) {
      throw new Error("Debug session is not stopped at a stack frame.");
    }
    const path = debugDisassemblyPath(debugBuildArtifacts?.buildDir, rootPath, debugActiveFrame.id);
    const title = basename(path);
    const fixture = debugDisassemblyFixtureRef.current;
    if (fixture !== null) {
      return {
        path,
        title,
        content: fixture,
        currentLineIndex: findDebugDisassemblyCurrentLineIndex(
          fixture,
          debugActiveFrame.instructionPointerReference,
        ) ?? undefined,
      };
    }
    const result = await debugDisassemble(debugActiveFrame.id, 32, -16);
    const content = formatDebugDisassembly(debugActiveFrame, result.memoryReference, result.instructions);
    return {
      path,
      title,
      content,
      currentLineIndex: findDebugDisassemblyCurrentLineIndex(content, result.memoryReference) ?? undefined,
    };
  };

  const handleDebugVariableToggle = (variablesReference: number, expanded: boolean) => {
    setDebugVariableExpanded(variablesReference, expanded);
    if (!expanded || debugVariablesByReference[variablesReference]) {
      return;
    }
    void debugVariables(variablesReference)
      .then((variables) => {
        ingestDebugEvent({ kind: "variables", variablesReference, variables });
      })
      .catch((error) => {
        appendSystemLog(`[debug] load variable children failed: ${String(error)}`);
      });
  };

  const evaluateDebugExpression = async (
    expression: string,
    context: "repl" | "watch",
  ) => {
    if (debugSessionState !== "stopped" || !debugActiveFrame) {
      throw new Error("Debug session is not stopped at a stack frame.");
    }
    return debugEvaluate(expression, debugActiveFrame.id, context);
  };

  const handleDebugConsoleEvaluate = (expression: string) => {
    const trimmed = expression.trim();
    if (!trimmed) {
      return;
    }
    const id = `console:${Date.now()}:${Math.random().toString(36).slice(2)}`;
    setDebugConsoleEntries((entries) => [
      ...entries.slice(-39),
      { id, expression: trimmed, status: "pending" },
    ]);
    void evaluateDebugExpression(trimmed, "repl")
      .then((result) => {
        setDebugConsoleEntries((entries) =>
          entries.map((entry) =>
            entry.id === id
              ? {
                  ...entry,
                  status: "ok",
                  result: result.result,
                  type: result.type,
                }
              : entry,
          ),
        );
      })
      .catch((error) => {
        setDebugConsoleEntries((entries) =>
          entries.map((entry) =>
            entry.id === id
              ? {
                  ...entry,
                  status: "error",
                  error: String(error),
                }
              : entry,
          ),
        );
        appendSystemLog(`[debug] evaluate failed: ${String(error)}`);
      });
  };

  const refreshDebugWatchExpression = (watchId: string, expression: string) => {
    setDebugWatchExpressions((items) =>
      items.map((item) => (item.id === watchId ? { ...item, status: "pending", error: undefined } : item)),
    );
    void evaluateDebugExpression(expression, "watch")
      .then((result) => {
        setDebugWatchExpressions((items) =>
          items.map((item) =>
            item.id === watchId
              ? {
                  ...item,
                  status: "ok",
                  result: result.result,
                  type: result.type,
                }
              : item,
          ),
        );
      })
      .catch((error) => {
        setDebugWatchExpressions((items) =>
          items.map((item) =>
            item.id === watchId
              ? {
                  ...item,
                  status: "error",
                  error: String(error),
                }
              : item,
          ),
        );
      });
  };

  const handleDebugWatchAdd = (expression: string) => {
    const trimmed = expression.trim();
    if (!trimmed) {
      return;
    }
    const id = `watch:${Date.now()}:${Math.random().toString(36).slice(2)}`;
    setDebugWatchExpressions((items) => [
      ...items,
      { id, expression: trimmed, status: "pending" },
    ]);
    refreshDebugWatchExpression(id, trimmed);
  };

  const handleDebugWatchRemove = (watchId: string) => {
    setDebugWatchExpressions((items) => items.filter((item) => item.id !== watchId));
  };

  const handleDebugWatchRefresh = (watchId: string) => {
    const watch = debugWatchExpressions.find((item) => item.id === watchId);
    if (!watch) {
      return;
    }
    refreshDebugWatchExpression(watch.id, watch.expression);
  };

  const syncBreakpointsForPath = async (path: string) => {
    if (debugSessionState !== "running" && debugSessionState !== "stopped") {
      return;
    }
    try {
      const result = await debugSetBreakpoints(
        path,
        useBreakpointStore.getState().inputsByPath()[path] ?? [],
      );
      setBreakpointVerification(path, result.breakpoints);
    } catch (error) {
      appendSystemLog(`[debug] setBreakpoints failed ${path}: ${String(error)}`);
    }
  };

  const handleSetBreakpointEnabled = (path: string, breakpointId: string, enabled: boolean) => {
    setBreakpointEnabled(path, breakpointId, enabled);
    void syncBreakpointsForPath(path);
  };

  const handleRemoveBreakpoint = (path: string, breakpointId: string) => {
    removeBreakpoint(path, breakpointId);
    void syncBreakpointsForPath(path);
  };

  const handleClearBreakpoints = () => {
    const paths = Object.keys(useBreakpointStore.getState().breakpointsByPath);
    clearBreakpoints();
    for (const path of paths) {
      void syncBreakpointsForPath(path);
    }
  };

  const handleProblemSelect = async (problem: ProblemEntry) => {
    if (!problem.path) {
      handleProblemOutputReveal(problem);
      return;
    }
    pushNavigationLocation();
    pendingRevealRef.current = {
      path: problem.path,
      line: problem.range.start.line,
      character: problem.range.start.character,
    };
    await openDocument(problem.path);
  };

  const openCodeActionsAtLocation = async ({
    path,
    line,
    character,
    message,
    problem = null,
  }: {
    path: string;
    line: number;
    character: number;
    message: string;
    problem?: ProblemEntry | null;
  }) => {
    if (problem?.source === "index" && problem.kind === "import.alias_conflict") {
      const items = aliasConflictPreviewItemsForProblem(problem);
      if (items.length === 0) {
        addToast({
          level: "info",
          title: "Quick Fix はありません",
          detail: problem.message,
        });
        return;
      }
      setCodeActionItems(items);
      setCodeActionSelection(0);
      setCodeActionProblemMessage(message);
      setCodeActionProblem(problem);
      setCodeActionModalOpen(true);
      return;
    }
    if (!isLspCapabilityEnabled("codeActions")) {
      addToast({
        level: "warning",
        title: "Quick Fix は利用できません",
        detail: "LSP codeAction capability が無効です。",
      });
      return;
    }
    try {
      const result = await lspRequestCodeActions(path, line, character);
      const items = result.actions
        .map((action): CodeActionPreviewItem | null => {
          const workspaceEdits = normalizeWorkspaceEdit(codeActionEdit(action));
          const command = codeActionCommand(action);
          if (workspaceEdits.length === 0 && !command) {
            return null;
          }
          return {
            title: codeActionTitle(action),
            actionKind: codeActionKind(action),
            sourcePath: path,
            action,
            workspaceEdits,
            command,
          };
        })
        .filter((item): item is CodeActionPreviewItem => item !== null);
      if (items.length === 0) {
        addToast({
          level: "info",
          title: "Quick Fix はありません",
          detail: message,
        });
        return;
      }
      setCodeActionItems(items);
      setCodeActionSelection(0);
      setCodeActionProblemMessage(message);
      setCodeActionProblem(problem);
      setCodeActionModalOpen(true);
    } catch (error) {
      addToast({
        level: "error",
        title: "Quick Fix に失敗しました",
        detail: String(error),
      });
      appendSystemLog(`[lsp] quick fix failed ${String(error)}`);
    }
  };

  const aliasConflictPreviewItemsForProblem = (problem: ProblemEntry): CodeActionPreviewItem[] => {
    const tab = tabs.find((item) => item.path === problem.path);
    if (!tab) {
      return [];
    }
    const word = wordAtTextPosition(
      tab.content,
      problem.range.start.line + 1,
      problem.range.start.character + 1,
    );
    if (!word) {
      return [];
    }
    return importAliasConflictPreviewItems(tab.path, tab.content, word, problem.range.start.line);
  };

  const handleProblemQuickFix = async (problem: ProblemEntry) => {
    await openCodeActionsAtLocation({
      path: problem.path,
      line: problem.range.start.line,
      character: problem.range.start.character,
      message: problem.message,
      problem,
    });
  };

  const openQuickFixAtCursor = async () => {
    const editor = editorRef.current;
    if (!editor || !activeTab) {
      return;
    }
    const position = editor.getPosition();
    if (!position) {
      return;
    }
    const model = editor.getModel();
    const markers = monacoRef.current?.editor
      .getModelMarkers({ resource: model?.uri })
      .filter((marker) =>
        marker.startLineNumber <= position.lineNumber &&
        marker.endLineNumber >= position.lineNumber,
      ) ?? [];
    const marker = markers[0];
    await openCodeActionsAtLocation({
      path: activeTab.path,
      line: position.lineNumber - 1,
      character: position.column - 1,
      message: marker?.message ?? "カーソル位置の Quick Fix",
    });
  };

  const closeCodeActionModal = () => {
    setCodeActionModalOpen(false);
    setCodeActionItems([]);
    setCodeActionSelection(0);
    setCodeActionProblemMessage(null);
    setCodeActionProblem(null);
  };

  const applySelectedCodeAction = async () => {
    const item = codeActionItems[codeActionSelection];
    if (!item) {
      return;
    }
    await applyCodeActionItems([item], "Quick Fix を適用しました");
  };

  const applyMatchingCodeActions = async () => {
    const selected = codeActionItems[codeActionSelection];
    if (!selected) {
      return;
    }
    const matchingItems = codeActionItems.filter((item) => item.title === selected.title);
    await applyCodeActionItems(
      matchingItems,
      matchingItems.length > 1
        ? `${matchingItems.length} 件の Quick Fix を適用しました`
        : "Quick Fix を適用しました",
    );
  };

  const previewWorkspaceCodeActions = async () => {
    const selected = codeActionItems[codeActionSelection];
    if (!selected) {
      return;
    }
    if (!codeActionProblem) {
      return;
    }
    if (codeActionProblem.source === "index" && codeActionProblem.kind === "import.alias_conflict") {
      const candidates = collectWorkspaceFixCandidates(problems, codeActionProblem);
      const previewItems = candidates
        .flatMap((problem) => aliasConflictPreviewItemsForProblem(problem))
        .filter((item) => aliasConflictActionMatchesWorkspaceGroup(item, selected));
      if (previewItems.length <= 1) {
        addToast({
          level: "info",
          title: "Workspace に同種の診断はありません",
          detail: codeActionProblem.message,
        });
        return;
      }
      const conflictCount = countWorkspaceEditConflicts(previewItems);
      if (conflictCount > 0) {
        addToast({
          level: "error",
          title: "Workspace Fix All を停止しました",
          detail: `${conflictCount} 件の重複 edit range が見つかりました。`,
        });
        appendSystemLog(`[index] workspace fix all blocked by ${conflictCount} alias conflict edit conflicts`);
        return;
      }
      setCodeActionItems(previewItems);
      setCodeActionSelection(0);
      setCodeActionProblemMessage(
        `Workspace preview: ${previewItems.length} diagnostics / ${selected.title}`,
      );
      addToast({
        level: "info",
        title: "Workspace Fix All preview を作成しました",
        detail: `${previewItems.length} 件。Apply または Fix all matching で適用できます。`,
      });
      appendSystemLog(`[index] workspace alias conflict fix all preview ${previewItems.length} actions`);
      return;
    }
    if (codeActionProblem.source !== "lsp") {
      addToast({
        level: "warning",
        title: "Workspace Fix All は利用できません",
        detail: "LSP diagnostics から開いた Quick Fix だけが対象です。",
      });
      return;
    }

    const candidates = collectWorkspaceFixCandidates(problems, codeActionProblem);
    if (candidates.length <= 1) {
      addToast({
        level: "info",
        title: "Workspace に同種の診断はありません",
        detail: codeActionProblem.message,
      });
      return;
    }

    try {
      const previewItems: CodeActionPreviewItem[] = [];
      let skippedCommands = 0;
      for (const problem of candidates) {
        const result = await lspRequestCodeActions(
          problem.path,
          problem.range.start.line,
          problem.range.start.character,
        );
        const action = result.actions.find((candidate) =>
          codeActionMatchesWorkspaceGroup(candidate, selected),
        );
        if (!action) {
          continue;
        }
        const command = codeActionCommand(action);
        if (command) {
          const dryRunResult = await lspRequestCommandDryRun(command.command, command.arguments);
          const dryRun = dryRunResult.result;
          const policy = commandActionWorkspacePolicy({ command, dryRun });
          if (policy.workspaceWide !== "allow") {
            skippedCommands += 1;
            appendSystemLog(`[lsp] workspace fix all skipped command ${command.command}: ${policy.reason}`);
            continue;
          }
          const workspaceEdits = commandDryRunPreviewWorkspaceEdits(dryRun, normalizeWorkspaceEdit);
          if (workspaceEdits.length === 0) {
            skippedCommands += 1;
            appendSystemLog(`[lsp] workspace fix all skipped command ${command.command}: no preview edits`);
            continue;
          }
          previewItems.push({
            title: codeActionTitle(action),
            actionKind: codeActionKind(action),
            sourcePath: problem.path,
            action,
            workspaceEdits,
            command,
          });
          continue;
        }
        const workspaceEdits = normalizeWorkspaceEdit(codeActionEdit(action));
        if (workspaceEdits.length === 0) {
          continue;
        }
        previewItems.push({
          title: codeActionTitle(action),
          actionKind: codeActionKind(action),
          sourcePath: problem.path,
          action,
          workspaceEdits,
          command: null,
        });
      }

      if (previewItems.length === 0) {
        addToast({
          level: "info",
          title: "Workspace Fix All の候補はありません",
          detail: skippedCommands > 0 ? `${skippedCommands} 件の command action を除外しました。` : selected.title,
        });
        return;
      }

      const conflictCount = countWorkspaceEditConflicts(previewItems);
      if (conflictCount > 0) {
        addToast({
          level: "error",
          title: "Workspace Fix All を停止しました",
          detail: `${conflictCount} 件の重複 edit range が見つかりました。`,
        });
        appendSystemLog(`[lsp] workspace fix all blocked by ${conflictCount} edit conflicts`);
        return;
      }

      setCodeActionItems(previewItems);
      setCodeActionSelection(0);
      setCodeActionProblemMessage(
        `Workspace preview: ${previewItems.length} diagnostics / ${selected.title}`,
      );
      addToast({
        level: "info",
        title: "Workspace Fix All preview を作成しました",
        detail: `${previewItems.length} 件。Apply または Fix all matching で適用できます。`,
      });
      appendSystemLog(
        `[lsp] workspace fix all preview ${previewItems.length} actions / ${skippedCommands} commands skipped`,
      );
    } catch (error) {
      addToast({
        level: "error",
        title: "Workspace Fix All preview に失敗しました",
        detail: String(error),
      });
      appendSystemLog(`[lsp] workspace fix all preview failed ${String(error)}`);
    }
  };

  const applyCodeActionItems = async (
    items: CodeActionPreviewItem[],
    successTitle: string,
  ) => {
    try {
      let fileCount = 0;
      let commandCount = 0;
      for (const item of items) {
        if (item.workspaceEdits.length > 0) {
          fileCount += item.workspaceEdits.length;
          await applyWorkspaceEdits(item.workspaceEdits);
        }
        if (item.command) {
          commandCount += 1;
          const commandResult = await lspRequestExecuteCommand(
            item.command.command,
            item.command.arguments,
          );
          const commandEdits = normalizeWorkspaceEdit(commandResult.result);
          if (commandEdits.length > 0) {
            fileCount += commandEdits.length;
            await applyWorkspaceEdits(commandEdits);
          }
        }
      }
      addToast({
        level: "success",
        title: successTitle,
        detail: items.map((item) => item.title).join(", "),
      });
      appendSystemLog(
        `[lsp] quick fix applied ${fileCount} files / ${commandCount} commands / ${items.length} actions`,
      );
      closeCodeActionModal();
    } catch (error) {
      addToast({
        level: "error",
        title: "Quick Fix に失敗しました",
        detail: String(error),
      });
      appendSystemLog(`[lsp] quick fix failed ${String(error)}`);
    }
  };

  const handleProblemOutputReveal = (problem: ProblemEntry) => {
    if (!problem.outputChannel) {
      return;
    }
    setActiveBottomTab("system");
    setActiveChannel(problem.outputChannel);
    setRevealedOutputProblem({
      outputChannel: problem.outputChannel,
      path: problem.path,
      line: problem.range.start.line + 1,
      column: problem.range.start.character + 1,
      sourceLabel: problem.sourceLabel,
      freshness: problem.freshness,
      updatedAt: problem.updatedAt,
      stage: problem.taskStage,
      message: problem.message,
      kind: problem.diagnosticCode ?? problem.kind,
      streamChannel: problem.streamChannel,
      runId: problem.runId,
      logLineStart: problem.logLineStart,
      logLineEnd: problem.logLineEnd,
    });
    appendSystemLog(
      `[problems] reveal output ${problem.outputChannel} ${problem.taskStage ?? "unknown"} ${problem.path}:${problem.range.start.line + 1}:${problem.range.start.character + 1}`,
    );
  };

  const handleTaskIssueReveal = async (path: string, line: number, column: number) => {
    pushNavigationLocation();
    pendingRevealRef.current = {
      path,
      line: Math.max(0, line - 1),
      character: Math.max(0, column - 1),
    };
    await openDocument(path);
  };

  const handleReferenceSelect = async (item: ReferenceListItem) => {
    await handleTaskIssueReveal(item.path, item.line, item.column);
  };

  const handleSymbolSelect = async (path: string, line: number, column: number) => {
    await handleTaskIssueReveal(path, line, column);
  };

  const searchProjectInspectorSymbols = useCallback(
    async (query: string, maxResults: number) => {
      if (!rootPath || !userSettings.projectIndex.enabled) {
        return [];
      }
      const result = await projectIndexSearchSymbols(query, maxResults);
      return result.symbols;
    },
    [rootPath, userSettings.projectIndex.enabled],
  );

  const searchProjectInspectorReferences = useCallback(
    async (symbol: ProjectIndexedSymbol, maxResults: number) => {
      if (!rootPath || !userSettings.projectIndex.enabled) {
        return [];
      }
      const result = await projectIndexSearchReferences(
        rootPath,
        symbol.name,
        maxResults,
        {
          path: resolveWorkspacePath(rootPath, symbol.path),
          line: Math.max(0, symbol.line - 1),
          character: Math.max(0, symbol.column - 1),
        },
      );
      return result.locations;
    },
    [rootPath, userSettings.projectIndex.enabled],
  );

  const projectInspectorProblems = useMemo(
    () => problems.filter((problem) => problem.source === "index"),
    [problems],
  );

  const handleProjectInspectorSymbolReveal = async (symbol: ProjectIndexedSymbol) => {
    await handleTaskIssueReveal(
      resolveWorkspacePath(rootPath, symbol.path),
      symbol.line,
      symbol.column,
    );
  };

  const handleProjectInspectorReferenceReveal = async (location: ProjectIndexedLocation) => {
    await handleTaskIssueReveal(
      location.path,
      location.range.start.line + 1,
      location.range.start.character + 1,
    );
  };

  const handleProjectInspectorProblemReveal = async (problem: ProblemEntry) => {
    await handleTaskIssueReveal(
      problem.path,
      problem.range.start.line + 1,
      problem.range.start.character + 1,
    );
  };

  const handleProjectInspectorOpenDocs = async (symbol: ProjectIndexedSymbol) => {
    if (!rootPath) {
      return;
    }
    try {
      const target = stdlibSpecTarget(symbol.qualifiedName) ?? namespaceSpecTarget(symbol.namespace || symbol.kind);
      if (!target) {
        appendSystemLog(`[docs] missing document mapping for ${symbol.namespace || symbol.kind}: ${symbol.qualifiedName}`);
        addToast({
          level: "info",
          title: "Docs / Spec mapping がありません",
          detail: `${symbol.namespace || symbol.kind}: ${symbol.name}`,
        });
        return;
      }
      const path = resolveWorkspacePath(rootPath, target.path);
      await openDocument(path);
      appendSystemLog(`[docs] opened ${target.path} for ${symbol.qualifiedName}`);
    } catch (error) {
      addToast({
        level: "error",
        title: "Docs / Spec を開けませんでした",
        detail: String(error),
      });
    }
  };

  const handleProjectInspectorRename = (symbol: ProjectIndexedSymbol) => {
    if (!isLspCapabilityEnabled("rename")) {
      addToast({
        level: "warning",
        title: "Rename は無効です",
        detail: "Settings の LSP capability で無効化されています。",
      });
      return;
    }
    if (!rootPath) {
      addToast({
        level: "warning",
        title: "Rename 対象がありません",
        detail: "ワークスペースを開いてください。",
      });
      return;
    }
    renameTargetRef.current = {
      path: resolveWorkspacePath(rootPath, symbol.path),
      line: Math.max(0, symbol.line - 1),
      character: Math.max(0, symbol.column - 1),
      symbol: symbol.name,
    };
    setRenamePreview(null);
    setRenameError(null);
    setRenameModalOpen(true);
  };

  const jumpToDefinitionAtCursor = async () => {
    if (!isLspCapabilityEnabled("definition")) {
      setLspStatus("definition capability disabled");
      return;
    }
    const editor = editorRef.current;
    if (!editor || !activeTab) {
      return;
    }

    const position = editor.getPosition();
    if (!position) {
      return;
    }

    try {
      const result = await lspRequestDefinition(
        activeTab.path,
        position.lineNumber - 1,
        position.column - 1,
      );
      const target = result.locations[0];
      if (!target) {
        return;
      }

      const targetPath = fileUriToPath(target.uri);
      const nextPosition = {
        lineNumber: target.range.start.line + 1,
        column: target.range.start.character + 1,
      };
      pushNavigationLocation();

      if (targetPath === activeTab.path) {
        editor.focus();
        editor.setPosition(nextPosition);
        editor.revealPositionInCenter(nextPosition);
        return;
      }

      pendingRevealRef.current = {
        path: targetPath,
        line: target.range.start.line,
        character: target.range.start.character,
      };
      await openDocument(targetPath);
    } catch (error) {
      setLspStatus(`definition 失敗: ${String(error)}`);
    }
  };

  const navigateToLocation = async (location: NavigationLocation) => {
    pendingRevealRef.current = {
      path: location.path,
      line: Math.max(0, location.line - 1),
      character: Math.max(0, location.column - 1),
    };
    await openDocument(location.path);
  };

  const navigateBack = async () => {
    const previous = navigationBackStack[navigationBackStack.length - 1];
    if (!previous) {
      return;
    }
    const current = currentNavigationLocation();
    setNavigationBackStack((stack) => stack.slice(0, -1));
    if (current) {
      setNavigationForwardStack((stack) => [...stack.slice(-49), current]);
    }
    await navigateToLocation(previous);
  };

  const navigateForward = async () => {
    const next = navigationForwardStack[navigationForwardStack.length - 1];
    if (!next) {
      return;
    }
    const current = currentNavigationLocation();
    setNavigationForwardStack((stack) => stack.slice(0, -1));
    if (current) {
      setNavigationBackStack((stack) => [...stack.slice(-49), current]);
    }
    await navigateToLocation(next);
  };

  const restartLsp = async () => {
    if (!userSettings.lsp.enabled) {
      setLspStatus("LSP 無効");
      return;
    }
    if (!rootPath) {
      setLspStatus("LSP 再起動対象の workspace がありません");
      return;
    }

    try {
      markDiagnosticsSourceStale("lsp");
      const result = await lspStart(rootPath);
      setServerCapabilities(result.capabilities ?? {});
      setLspStatus(result.running ? `LSP 起動中: ${result.command}` : "LSP 停止中");
      appendSystemLog(`[lsp] restarted ${result.command}`);
      addToast({
        level: result.running ? "success" : "warning",
        title: result.running ? "LSP を再起動しました" : "LSP は停止中です",
        detail: result.command,
      });
    } catch (error) {
      setLspStatus(`LSP 再起動失敗: ${String(error)}`);
      appendSystemLog(`[lsp] restart failed ${String(error)}`);
      addToast({
        level: "error",
        title: "LSP の再起動に失敗しました",
        detail: String(error),
      });
    }
  };

  const runWorkspaceTextSearch = async () => {
    if (!rootPath) {
      return;
    }
    if (!userSettings.search.enabled) {
      setActiveLeftSidebarTab("search");
      setTextSearchResults([]);
      setSearchStatus("検索は Settings で無効化されています。");
      return;
    }
    const query = (searchPanelQuery || commandSearchText).trim();
    if (!query) {
      setActiveLeftSidebarTab("search");
      setSearchStatus("検索語を入力してください。");
      return;
    }

    try {
      setActiveLeftSidebarTab("search");
      setSearchStatus("検索中...");
      const rawResults = searchRegex
        ? await runRendererRegexSearch({
            rootPath,
            query,
            caseSensitive: searchCaseSensitive,
            wholeWord: searchWholeWord,
            includePattern: searchIncludePattern,
            excludePattern: searchExcludePattern,
            maxResults: userSettings.search.maxTextResults,
            maxFileResults: userSettings.search.maxFileResults,
          })
        : await workspaceSearchText(
            rootPath,
            query,
            searchCaseSensitive,
            searchWholeWord,
            userSettings.search.maxTextResults,
          );
      const results = rawResults
        .filter((result) => pathMatchesSearchPatterns(result.path, searchIncludePattern, searchExcludePattern))
        .slice(0, userSettings.search.maxTextResults);
      setTextSearchResults(results);
      setSearchPanelQuery(query);
      setSearchStatus(
        `${results.length} matches / ${searchRegex ? "regex scan" : "raw scan"} / binary and >512KB files skipped`,
      );
      setCommandQuery(query);
      setCommandPaletteOpen(true);
      appendSystemLog(`[search] text "${query}" ${results.length} results`);
      addToast({
        level: "info",
        title: "Workspace 検索が完了しました",
        detail: `${results.length} results`,
      });
    } catch (error) {
      setSearchStatus(`検索失敗: ${String(error)}`);
      appendSystemLog(`[search] text failed ${String(error)}`);
      addToast({
        level: "error",
        title: "Workspace 検索に失敗しました",
        detail: String(error),
      });
    }
  };

  const replaceAllSearchResults = async () => {
    if (!rootPath || !searchPanelQuery || textSearchResults.length === 0) {
      return;
    }
    setReplacePreviewOpen(true);
  };

  const performReplaceAllSearchResults = async () => {
    if (!rootPath || !searchPanelQuery || textSearchResults.length === 0) {
      setReplacePreviewOpen(false);
      return;
    }
    const paths = [...new Set(textSearchResults.map((result) => result.path))];
    try {
      for (const path of paths) {
        const openTab = tabs.find((tab) => tab.path === path);
        const content = openTab ? openTab.content : (await documentOpenFile(path)).content;
        const nextContent = replaceSearchMatches(
          content,
          searchPanelQuery,
          searchReplaceText,
          searchCaseSensitive,
          searchWholeWord,
          searchRegex,
        );
        if (nextContent === content) {
          continue;
        }
        await documentSaveFile(path, nextContent);
        replaceDocumentContent(path, nextContent, true);
        notifyLspDocumentSaved(path, nextContent);
      }
      appendSystemLog(`[search] replace all ${textSearchResults.length} matches`);
      setReplacePreviewOpen(false);
      await runWorkspaceTextSearch();
    } catch (error) {
      setSearchStatus(`置換失敗: ${String(error)}`);
      addToast({
        level: "error",
        title: "Replace All に失敗しました",
        detail: String(error),
      });
    }
  };

  const selectGitEntry = async (
    entry: Pick<GitStatusEntry, "path"> & Partial<Pick<GitStatusEntry, "staged" | "unstaged" | "untracked">>,
    requestedMode?: SourceControlDiffMode,
  ) => {
    if (!rootPath) {
      return;
    }
    setGitSelectedPath(entry.path);
    const nextMode = requestedMode ?? (entry.unstaged || entry.untracked ? "unstaged" : "staged");
    setGitDiffMode(nextMode);
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    setGitDiffText(labels.loadingDiff);
    setGitDiffNotice(null);
    try {
      const unstaged = await gitDiff(rootPath, entry.path, false);
      const staged = await gitDiff(rootPath, entry.path, true);
      const nextDiffs = {
        staged: staged.diff,
        unstaged: unstaged.diff,
      };
      setGitDiffByMode(nextDiffs);
      const nextDisplay = buildSourceControlDiffDisplay(nextDiffs, nextMode);
      setGitDiffText(nextDisplay.text);
      setGitDiffNotice(nextDisplay.noticeKind ? sourceControlDiffNoticeText(nextDisplay.noticeKind, locale) : null);
      setGitDiffHunks(nextDisplay.hunks);
    } catch (error) {
      setGitDiffText(labels.diffLoadFailed(String(error)));
      setGitDiffNotice(null);
      setGitDiffByMode({ staged: "", unstaged: "" });
      setGitDiffHunks([]);
    }
  };

  const changeGitDiffMode = (mode: SourceControlDiffMode) => {
    setGitDiffMode(mode);
    const nextDisplay = buildSourceControlDiffDisplay(gitDiffByMode, mode);
    setGitDiffText(nextDisplay.text);
    setGitDiffNotice(nextDisplay.noticeKind ? sourceControlDiffNoticeText(nextDisplay.noticeKind, locale) : null);
    setGitDiffHunks(nextDisplay.hunks);
  };

  const stageGitPath = async (path: string) => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const result = await gitStage(rootPath, path);
    setGitCommitStatus(result.success ? labels.stagePathStatus(path) : result.stderr || labels.stageFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.stageFailed, result.stderr, result.stdout));
    }
    await refreshGitStatus();
    if (gitSelectedPath === path) {
      await selectGitEntry({ path }, "staged");
    }
  };

  const stageAllGitChanges = async () => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const result = await gitStageAll(rootPath);
    setGitCommitStatus(result.success ? labels.stageAllStatus : result.stderr || labels.stageAllFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.stageAllFailed, result.stderr, result.stdout));
    }
    await refreshGitStatus();
    if (gitSelectedPath) {
      await selectGitEntry({ path: gitSelectedPath }, "staged");
    }
  };

  const unstageGitPath = async (path: string) => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const result = await gitUnstage(rootPath, path);
    setGitCommitStatus(result.success ? labels.unstagePathStatus(path) : result.stderr || labels.unstageFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.unstageFailed, result.stderr, result.stdout));
    }
    await refreshGitStatus();
    if (gitSelectedPath === path) {
      await selectGitEntry({ path }, "unstaged");
    }
  };

  const unstageAllGitChanges = async () => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const result = await gitUnstageAll(rootPath);
    setGitCommitStatus(result.success ? labels.unstageAllStatus : result.stderr || labels.unstageAllFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.unstageAllFailed, result.stderr, result.stdout));
    }
    await refreshGitStatus();
    if (gitSelectedPath) {
      await selectGitEntry({ path: gitSelectedPath }, "unstaged");
    }
  };

  const discardGitEntry = async (entry: GitStatusEntry) => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const accepted = await requestConfirm({
      title: labels.discardDialogTitle,
      detail: labels.discardDialogDetail(entry.path, entry.untracked),
      confirmLabel: labels.discardConfirm,
      cancelLabel: labels.cancel,
      danger: true,
    });
    if (!accepted) {
      return;
    }
    const absolutePath = resolveWorkspacePath(rootPath, entry.path);
    autoSaveSuspendedPathsRef.current.add(absolutePath);
    try {
      const result = await gitDiscard(rootPath, entry.path, entry.untracked);
      setGitCommitStatus(result.success ? labels.discardPathStatus(entry.path) : result.stderr || labels.discardFailed);
      if (!result.success) {
        setGitDiffText(formatGitCommandFailure(labels.discardFailed, result.stderr, result.stdout));
      }
      if (result.success) {
        const openTab = useEditorStore.getState().tabs.find((tab) => tab.path === absolutePath);
        if (openTab && !entry.untracked) {
          const refreshed = await documentOpenFile(absolutePath);
          replaceDocumentContent(refreshed.path, refreshed.content, true);
          sentContentRef.current.set(refreshed.path, refreshed.content);
        } else if (openTab && entry.untracked) {
          closeTab(absolutePath);
        }
      }
      await refreshGitStatus();
      if (gitSelectedPath === entry.path) {
        setGitSelectedPath(null);
        setGitDiffText("");
        setGitDiffNotice(null);
        setGitDiffHunks([]);
        setGitDiffByMode({ staged: "", unstaged: "" });
        setGitDiffView(null);
      }
    } finally {
      window.setTimeout(() => {
        autoSaveSuspendedPathsRef.current.delete(absolutePath);
      }, 0);
    }
  };

  const openGitFile = async (entry: GitStatusEntry) => {
    if (!rootPath || entry.deleted) {
      return;
    }
    await openDocument(resolveWorkspacePath(rootPath, entry.path), { preview: true });
  };

  const revealGitFile = async (entry: GitStatusEntry) => {
    if (!rootPath) {
      return;
    }
    await revealFile(resolveWorkspacePath(rootPath, entry.path)).catch((error) => {
      addToast({
        level: "error",
        title: SOURCE_CONTROL_PANEL_LABELS[locale].revealFileFailed,
        detail: String(error),
      });
    });
  };

  const openGitDiffEditor = async (
    entry: Pick<GitStatusEntry, "path" | "originalPath" | "deleted" | "renamed">,
    mode: SourceControlDiffMode = gitDiffMode,
  ) => {
    if (!rootPath) {
      return;
    }
    try {
      const head = await gitShowFile(rootPath, entry.originalPath ?? entry.path, "HEAD");
      const index = entry.deleted && mode === "staged"
        ? { content: "" }
        : await gitShowFile(rootPath, entry.path, "");
      const worktreePath = resolveWorkspacePath(rootPath, entry.path);
      const worktree = entry.deleted
        ? { content: "" }
        : await documentOpenFile(worktreePath).catch(() => ({ content: "" }));
      setGitDiffView({
        path: entry.path,
        mode,
        changeKind: entry.deleted ? "deleted" : entry.renamed ? "renamed" : null,
        original: mode === "staged" ? head.content : index.content || head.content,
        modified: mode === "staged" ? index.content : worktree.content,
      });
      setActiveLeftSidebarTab("sourceControl");
    } catch (error) {
      addToast({
        level: "error",
        title: SOURCE_CONTROL_PANEL_LABELS[locale].openDiffEditorFailed,
        detail: String(error),
      });
    }
  };

  const openGitGraphCommitFileDiff = async (commitHash: string, path: string) => {
    if (!rootPath) {
      return;
    }
    try {
      const result = await gitCommitFileDiff(rootPath, commitHash, path);
      const shortHash = commitHash.slice(0, 8);
      const title = `${shortHash} ${path}`;
      openVirtualDocument(
        `reml-ide://git-graph/${commitHash}/${path}`,
        title,
        result.diff || SOURCE_CONTROL_PANEL_LABELS[locale].noDiff,
        { preview: true },
      );
    } catch (error) {
      addToast({
        level: "error",
        title: SOURCE_CONTROL_PANEL_LABELS[locale].openDiffEditorFailed,
        detail: String(error),
      });
    }
  };

  const refreshGitGraph = () => {
    loadSourceControlGraph(GIT_GRAPH_PAGE_SIZE);
  };

  const loadMoreGitGraph = () => {
    loadSourceControlGraph(Math.min(1000, (gitGraphMaxCount || GIT_GRAPH_PAGE_SIZE) + GIT_GRAPH_PAGE_SIZE));
  };

  const changeGitGraphBranchFilter = (branch: string) => {
    setGitGraphBranchFilter(branch);
    loadSourceControlGraph(GIT_GRAPH_PAGE_SIZE, branch);
  };

  const stageGitHunk = async (hunk: DiffHunk) => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const result = await gitApplyPatch(rootPath, hunk.patch, true, false);
    setGitCommitStatus(result.success ? labels.stageHunkStatus(hunk.header) : result.stderr || labels.stageHunkFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.stageHunkFailed, result.stderr, result.stdout));
      setGitDiffNotice(sourceControlDiffNoticeText("noHunks", locale));
    }
    await refreshGitStatus();
    if (gitSelectedPath) {
      await selectGitEntry({ path: gitSelectedPath }, "staged");
    }
  };

  const unstageGitHunk = async (hunk: DiffHunk) => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const result = await gitApplyPatch(rootPath, hunk.patch, true, true);
    setGitCommitStatus(result.success ? labels.unstageHunkStatus(hunk.header) : result.stderr || labels.unstageHunkFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.unstageHunkFailed, result.stderr, result.stdout));
      setGitDiffNotice(sourceControlDiffNoticeText("noHunks", locale));
    }
    await refreshGitStatus();
    if (gitSelectedPath) {
      await selectGitEntry({ path: gitSelectedPath }, "unstaged");
    }
  };

  const revertGitHunk = async (hunk: DiffHunk) => {
    if (!rootPath) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const accepted = await requestConfirm({
      title: labels.revertHunkDialogTitle,
      detail: hunk.header,
      confirmLabel: labels.revertHunkConfirm,
      cancelLabel: labels.cancel,
      danger: true,
    });
    if (!accepted) {
      return;
    }
    const result = await gitApplyPatch(rootPath, hunk.patch, false, true);
    setGitCommitStatus(result.success ? labels.revertHunkStatus(hunk.header) : result.stderr || labels.revertHunkFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.revertHunkFailed, result.stderr, result.stdout));
      setGitDiffNotice(sourceControlDiffNoticeText("noHunks", locale));
    }
    await refreshGitStatus();
    if (gitSelectedPath) {
      await selectGitEntry({ path: gitSelectedPath }, "unstaged");
    }
  };

  const commitGitChanges = async () => {
    if (!rootPath || !gitCommitMessage.trim()) {
      return;
    }
    const labels = SOURCE_CONTROL_PANEL_LABELS[locale];
    const conflictCount = gitStatusResult?.counts?.conflicted ?? 0;
    if (conflictCount > 0) {
      const message = labels.conflictCommitBlocked(conflictCount);
      setGitCommitStatus(message);
      setGitDiffNotice(message);
      addToast({
        level: "warning",
        title: labels.mergeConflicts,
        detail: message,
      });
      return;
    }
    const accepted = await requestConfirm({
      title: labels.commitDialogTitle,
      detail: labels.commitDialogDetail(gitCommitMessage.trim()),
      confirmLabel: labels.commitConfirm,
      cancelLabel: labels.cancel,
    });
    if (!accepted) {
      return;
    }
    const result = await gitCommit(rootPath, gitCommitMessage);
    setGitCommitStatus(result.success ? labels.commitCompleted : result.stderr || labels.commitFailed);
    if (!result.success) {
      setGitDiffText(formatGitCommandFailure(labels.commitFailed, result.stderr, result.stdout));
    }
    if (result.success) {
      setGitCommitMessage("");
      setGitDiffText("");
      setGitSelectedPath(null);
    }
    await refreshGitStatus();
    if (result.success && rootPath) {
      loadSourceControlGraph();
    }
  };

  const startRunConfigurationTask = (
    configuration: RunConfiguration,
    action: RunConfigurationLastResult["action"],
  ): ActiveRunConfigurationTask => {
    const task = {
      configId: configuration.id,
      action,
      startedAt: Date.now(),
      cancelled: false,
    };
    activeRunConfigurationTaskRef.current = task;
    setRunConfigurationLastResults((current) => ({
      ...current,
      [configuration.id]: {
        action,
        status: "running",
        startedAt: task.startedAt,
        summary: configuration.name,
        outputChannel: action === "debug" ? "build" : "run",
      },
    }));
    return task;
  };

  const finishRunConfigurationTask = (
    configuration: RunConfiguration,
    task: ActiveRunConfigurationTask,
    status: RunConfigurationLastResult["status"],
    summary?: string,
  ) => {
    const finishedAt = Date.now();
    if (activeRunConfigurationTaskRef.current === task) {
      activeRunConfigurationTaskRef.current = null;
    }
    setRunConfigurationLastResults((current) => ({
      ...current,
      [configuration.id]: {
        action: task.action,
        status,
        startedAt: task.startedAt,
        finishedAt,
        durationMs: Math.max(0, finishedAt - task.startedAt),
        summary,
        outputChannel: task.action === "debug" ? "build" : "run",
      },
    }));
  };

  const openRunConfigurationOutput = (channel: "build" | "run") => {
    setActiveBottomTab("system");
    setActiveChannel(channel);
  };

  const runSelectedConfiguration = async () => {
    const selected = runConfigurations.find(
      (configuration) => configuration.id === selectedRunConfigurationId,
    );
    if (!selected) {
      setRunConfigurationStatus(runConfigurationStatusText("notSelected"));
      return;
    }
    const targetPath = resolveWorkspacePath(rootPath, selected.targetPath);
    const task = startRunConfigurationTask(selected, "run");
    setRunConfigurationStatus(runConfigurationStatusText("running", { name: selected.name }));
    const success = await handleCanonicalExecute(selected, targetPath);
    const status = task.cancelled ? "cancelled" : success ? "success" : "failed";
    finishRunConfigurationTask(
      selected,
      task,
      status,
      status === "success" ? `${selected.engine} Run completed` : status === "cancelled" ? "Task cancelled" : `${selected.engine} Run failed`,
    );
    setRunConfigurationStatus(runConfigurationStatusText(status, { name: selected.name }));
  };

  const debugSelectedConfiguration = async () => {
    const selected = runConfigurations.find(
      (configuration) => configuration.id === selectedRunConfigurationId,
    );
    if (!selected) {
      setRunConfigurationStatus(runConfigurationStatusText("notSelected"));
      return;
    }
    const task = startRunConfigurationTask(selected, "debug");
    setRunConfigurationStatus(runConfigurationStatusText("debugging", { name: selected.name }));
    const success = await handleDebugStart(selected);
    const status = task.cancelled ? "cancelled" : success ? "success" : "failed";
    finishRunConfigurationTask(
      selected,
      task,
      status,
      status === "success" ? "Debug session started" : status === "cancelled" ? "Task cancelled" : "Debug start failed",
    );
    setRunConfigurationStatus(runConfigurationStatusText(status, { name: selected.name }));
  };

  const runConfigurationRuntimeOptions = (
    configuration: RunConfiguration,
  ): RunConfigurationRuntimeOptions => ({
    args: configuration.args,
    env: configuration.env,
    cwd: configuration.cwd ? resolveWorkspacePath(rootPath, configuration.cwd) : undefined,
    stdin: configuration.stdin,
    timeoutMs: configuration.timeoutMs,
    debugInfo: configuration.debugInfo,
    emitAssembly: configuration.emitAssembly,
    keepArtifacts: configuration.engine === "aot" ? configuration.engineOptions?.keepArtifacts : undefined,
    optimization: configuration.engine === "aot" ? configuration.engineOptions?.optimization : undefined,
  });

  const canonicalExecutionOptions = (configuration: RunConfiguration) => ({
    engine: configuration.engine,
    profile: configuration.profile,
    capabilities: configuration.capabilities ?? [],
    args: configuration.args ?? [],
    env: configuration.env ?? {},
    cwd: configuration.cwd ? resolveWorkspacePath(rootPath, configuration.cwd) : undefined,
    stdin: configuration.stdin,
    timeoutMs: configuration.timeoutMs,
    inheritEnvironment: configuration.inheritEnvironment ?? false,
    engineOptions: configuration.engineOptions ?? {},
  });

  const persistRunConfigurations = async (
    nextConfigurations: RunConfiguration[],
    nextSelectedId: string,
    statusMessage: string,
  ) => {
    if (!rootPath) {
      setRunConfigurationStatus(runConfigurationStatusText("cannotSaveNoWorkspace"));
      return;
    }
    const persistedConfigurations = nextConfigurations
      .filter((configuration) => configuration.source !== "temporary")
      .map((configuration) => ({ ...configuration, source: "file" as const }));
    const content = serializeRunConfigurations(persistedConfigurations, rootPath);
    const result = await runConfigSave(rootPath, content);
    setRunConfigurations(persistedConfigurations);
    setSelectedRunConfigurationId(nextSelectedId);
    setRunConfigurationStatus(statusMessage);
    appendSystemLog(`[run-config] saved ${result.path}`);
    addToast({
      level: "success",
      title: "Run configuration を保存しました",
      detail: result.path,
    });
  };

  const saveRunConfiguration = async (configuration: RunConfiguration) => {
    try {
      const nextConfiguration = { ...configuration, source: "file" as const };
      const withoutSameId = runConfigurations.filter(
        (item) => item.id !== nextConfiguration.id && item.source !== "temporary",
      );
      await persistRunConfigurations(
        [...withoutSameId, nextConfiguration],
        nextConfiguration.id,
        runConfigurationStatusText("saved", { name: nextConfiguration.name }),
      );
    } catch (error) {
      setRunConfigurationStatus(runConfigurationStatusText("saveFailed", { error: String(error) }));
      appendSystemLog(`[run-config] save failed ${String(error)}`);
      addToast({
        level: "error",
        title: "Run configuration の保存に失敗しました",
        detail: String(error),
      });
    }
  };

  const deleteRunConfiguration = async (id: string) => {
    try {
      const nextConfigurations = runConfigurations.filter(
        (configuration) => configuration.id !== id && configuration.source !== "temporary",
      );
      await persistRunConfigurations(
        nextConfigurations,
        nextConfigurations[0]?.id ?? "",
        runConfigurationStatusText("deleted"),
      );
      setRunConfigurationLastResults((current) => {
        const next = { ...current };
        delete next[id];
        return next;
      });
    } catch (error) {
      setRunConfigurationStatus(runConfigurationStatusText("deleteFailed", { error: String(error) }));
      appendSystemLog(`[run-config] delete failed ${String(error)}`);
      addToast({
        level: "error",
        title: "Run configuration の削除に失敗しました",
        detail: String(error),
      });
    }
  };

  const cancelRunningTask = async () => {
    const runId = useExecutionStore.getState().tasks.run.runId;
    const cancelled = await taskCancel(runId);
    if (!cancelled) {
      addToast({ level: "warning", title: "cancel対象のRun taskがありません" });
      return;
    }
    failTask("run", "task cancelled");
    const activeRunConfigurationTask = activeRunConfigurationTaskRef.current;
    if (activeRunConfigurationTask) {
      activeRunConfigurationTask.cancelled = true;
      const finishedAt = Date.now();
      setRunConfigurationLastResults((current) => ({
        ...current,
        [activeRunConfigurationTask.configId]: {
          action: activeRunConfigurationTask.action,
          status: "cancelled",
          startedAt: activeRunConfigurationTask.startedAt,
          finishedAt,
          durationMs: Math.max(0, finishedAt - activeRunConfigurationTask.startedAt),
          summary: "Task cancellation requested",
          outputChannel: activeRunConfigurationTask.action === "debug" ? "build" : "run",
        },
      }));
      activeRunConfigurationTaskRef.current = null;
    }
    appendSystemLog(`[task] cancellation requested run_id=${runId ?? "-"}; persistent backend remains active`);
    setRunConfigurationStatus(runConfigurationStatusText("cancelRequested"));
    addToast({
      level: "warning",
      title: "Task を cancel しました",
      detail: `Run task ${runId ?? ""} の実行processだけを停止しました。`,
    });
  };

  const loadDocumentSymbols = async () => {
    if (!isLspCapabilityEnabled("documentSymbols")) {
      setDocumentSymbolTree([]);
      setDocumentSymbolItems([]);
      setDocumentSymbolPath(null);
      appendSystemLog("[lsp] document symbols disabled by settings");
      return;
    }
    if (!activeTab || !isRemlCodePath(activeTab.path)) {
      setDocumentSymbolTree([]);
      setDocumentSymbolItems([]);
      setDocumentSymbolPath(null);
      return;
    }

    try {
      const result = await lspRequestDocumentSymbols(activeTab.path);
      const items = flattenDocumentSymbols(result.symbols);
      setDocumentSymbolTree(result.symbols);
      setDocumentSymbolPath(activeTab.path);
      setDocumentSymbolItems(toDocumentSymbolPaletteItems(activeTab.path, result.symbols));
      if (items.length === 0) {
        appendSystemLog("[lsp] document symbols: no result");
        return;
      }
      setCommandQuery("");
      setCommandPaletteOpen(true);
      appendSystemLog(`[lsp] document symbols: ${items.length} items`);
      addToast({
        level: "info",
        title: "Document Symbols を取得しました",
        detail: `${items.length} items`,
      });
    } catch (error) {
      appendSystemLog(`[lsp] document symbols failed ${String(error)}`);
      addToast({
        level: "error",
        title: "Document Symbols の取得に失敗しました",
        detail: String(error),
      });
    }
  };

  useEffect(() => {
    if (
      !activeTab ||
      !rootPath ||
      !isRemlCodePath(activeTab.path) ||
      !userSettings.lsp.enabled ||
      !userSettings.lsp.capabilities.documentSymbols
    ) {
      setDocumentSymbolTree([]);
      setDocumentSymbolItems([]);
      setDocumentSymbolPath(null);
      return;
    }
    if (serverCapabilities.documentSymbols === false) {
      setDocumentSymbolTree([]);
      setDocumentSymbolItems([]);
      setDocumentSymbolPath(null);
      return;
    }

    const path = activeTab.path;
    const content = activeTab.content;
    const timerId = window.setTimeout(() => {
      const latestTab = useEditorStore
        .getState()
        .tabs.find((tab) => tab.path === path);
      if (!latestTab || latestTab.content !== content) {
        return;
      }
      void lspRequestDocumentSymbols(path)
        .then((result) => {
          const currentTab = useEditorStore.getState().tabs.find((tab) => tab.path === path);
          if (!currentTab || currentTab.content !== content) {
            return;
          }
          setDocumentSymbolTree(result.symbols);
          setDocumentSymbolPath(path);
          setDocumentSymbolItems(toDocumentSymbolPaletteItems(path, result.symbols));
        })
        .catch((error) => {
          setLspStatus(`documentSymbol 失敗: ${String(error)}`);
        });
    }, 350);

    return () => {
      window.clearTimeout(timerId);
    };
  }, [
    activeTab,
    rootPath,
    serverCapabilities.documentSymbols,
    userSettings.lsp.capabilities.documentSymbols,
    userSettings.lsp.enabled,
  ]);

  const loadReferencesAtCursor = async () => {
    const editor = editorRef.current;
    if (!editor || !activeTab) {
      setReferenceStatus("References 取得対象のファイルがありません");
      return;
    }

    const position = editor.getPosition();
    if (!position) {
      setReferenceStatus("References 取得対象のカーソル位置がありません");
      return;
    }
    const symbol = editor.getModel()?.getWordAtPosition(position)?.word;
    if (!symbol) {
      setReferenceStatus("References 対象の識別子がありません");
      return;
    }

    try {
      const lspLocations = isLspCapabilityEnabled("references")
        ? await lspRequestReferences(
            activeTab.path,
            position.lineNumber - 1,
            position.column - 1,
          )
            .then((result) => result.locations)
            .catch((error) => {
              appendSystemLog(`[lsp] references failed; falling back to Project Index ${String(error)}`);
              return [];
            })
        : [];
      const indexLocations = rootPath && userSettings.projectIndex.enabled
        ? await projectIndexSearchReferences(rootPath, symbol, 1000, {
            path: activeTab.path,
            line: position.lineNumber - 1,
            character: position.column - 1,
          })
            .then((result) => result.locations)
            .catch((error) => {
              appendSystemLog(`[project-index] references failed ${String(error)}`);
              return [];
            })
        : [];
      const nextItems = toReferenceListItems(mergeLocations(lspLocations, indexLocations));
      setReferenceItems(nextItems);
      setPeekReferencesOpen(true);
      setReferenceStatus(
        nextItems.length > 0
          ? `${nextItems.length} references / LSP ${lspLocations.length} + Project Index ${indexLocations.length}`
          : "References は見つかりませんでした",
      );
      appendSystemLog(`[references] ${nextItems.length} items`);
      addToast({
        level: "info",
        title: "References を取得しました",
        detail: `${nextItems.length} items`,
      });
    } catch (error) {
      setReferenceStatus(`References 取得失敗: ${String(error)}`);
      appendSystemLog(`[lsp] references failed ${String(error)}`);
      addToast({
        level: "error",
        title: "References の取得に失敗しました",
        detail: String(error),
      });
    }
  };

  const loadWorkspaceSymbols = async () => {
    try {
      const query = commandSearchText;
      const [lspItems, indexItems] = await Promise.all([
        isLspCapabilityEnabled("workspaceSymbols")
          ? lspRequestWorkspaceSymbols(query)
              .then((result) => toWorkspaceSymbolPaletteItems(result.result))
              .catch((error) => {
                appendSystemLog(`[lsp] workspace symbols failed; using Project Index ${String(error)}`);
                return [];
              })
          : Promise.resolve([]),
        rootPath && userSettings.projectIndex.enabled
          ? projectIndexSearchSymbols(query, userSettings.projectIndex.maxWorkspaceSymbols)
              .then((result) => projectSymbolsToPaletteItems(rootPath, result.symbols))
              .catch((error) => {
                appendSystemLog(`[project-index] workspace symbols failed ${String(error)}`);
                return [];
              })
          : Promise.resolve([]),
      ]);
      const items = mergePaletteItems(lspItems, indexItems);
      setWorkspaceSymbolItems(items);
      setCommandQuery(`#${query}`);
      setCommandPaletteOpen(true);
      appendSystemLog(`[workspace-symbols] ${items.length} items`);
      addToast({
        level: "info",
        title: "Workspace Symbols を取得しました",
        detail: `${items.length} items`,
      });
    } catch (error) {
      appendSystemLog(`[lsp] workspace symbols failed ${String(error)}`);
      addToast({
        level: "error",
        title: "Workspace Symbols の取得に失敗しました",
        detail: String(error),
      });
    }
  };

  const openDocsForSymbolAtCursor = async () => {
    const editor = editorRef.current;
    const position = editor?.getPosition();
    const model = editor?.getModel();
    const fallbackCursor = pendingCursorRef.current;
    const word = position
      ? model?.getWordAtPosition(position)?.word
      : activeTab && fallbackCursor
        ? wordAtTextPosition(activeTab.content, fallbackCursor.lineNumber, fallbackCursor.column)
        : null;
    if (!rootPath || !word || !userSettings.projectIndex.enabled) {
      addToast({
        level: "info",
        title: "Docs / Spec 対象がありません",
        detail: "カーソルを symbol 上に置いてください。",
      });
      return;
    }
    try {
      const result = await projectIndexSearchSymbols(word, 20);
      const symbol = bestProjectIndexHoverSymbol(result.symbols, activePath ?? "", word);
      if (!symbol) {
        addToast({
          level: "info",
          title: "Docs / Spec 対象がありません",
          detail: word,
        });
        return;
      }
      const target = stdlibSpecTarget(symbol.qualifiedName) ?? namespaceSpecTarget(symbol.namespace || symbol.kind);
      if (!target) {
        appendSystemLog(`[docs] missing document mapping for ${symbol.namespace || symbol.kind}: ${symbol.qualifiedName}`);
        addToast({
          level: "info",
          title: "Docs / Spec mapping がありません",
          detail: `${symbol.namespace || symbol.kind}: ${symbol.name}`,
        });
        return;
      }
      const path = resolveWorkspacePath(rootPath, target.path);
      await openDocument(path);
      appendSystemLog(`[docs] opened ${target.path} for ${symbol.qualifiedName}`);
    } catch (error) {
      addToast({
        level: "error",
        title: "Docs / Spec を開けませんでした",
        detail: String(error),
      });
    }
  };

  const renameSymbolAtCursor = async () => {
    if (!isLspCapabilityEnabled("rename")) {
      addToast({
        level: "warning",
        title: "Rename は無効です",
        detail: "Settings の LSP capability で無効化されています。",
      });
      return;
    }
    const editor = editorRef.current;
    if (!editor || !activeTab) {
      addToast({
        level: "warning",
        title: "Rename 対象がありません",
        detail: "ファイルとカーソル位置を選択してください。",
      });
      return;
    }

    const position = editor.getPosition();
    if (!position) {
      return;
    }
    const symbol = editor.getModel()?.getWordAtPosition(position)?.word;
    if (!symbol) {
      addToast({
        level: "warning",
        title: "Rename 対象がありません",
        detail: "カーソル位置の識別子を取得できませんでした。",
      });
      return;
    }

    renameTargetRef.current = {
      path: activeTab.path,
      line: position.lineNumber - 1,
      character: position.column - 1,
      symbol,
    };
    setRenamePreview(null);
    setRenameError(null);
    setRenameModalOpen(true);
  };

  const closeRenameModal = () => {
    setRenameModalOpen(false);
    setRenamePreview(null);
    setRenameError(null);
    setRenameLoading(false);
  };

  const previewRename = async (newName: string) => {
    const target = renameTargetRef.current;
    if (!target) {
      setRenameError("Rename target is not available.");
      return;
    }
    setRenameLoading(true);
    setRenameError(null);
    try {
      const lspEdit = isLspCapabilityEnabled("rename")
        ? await lspRequestRename(target.path, target.line, target.character, newName)
            .then((result) => result.edit)
            .catch((error) => {
              appendSystemLog(`[lsp] rename preview failed; falling back to Project Index ${String(error)}`);
              return null;
            })
        : null;
      const indexEdit = rootPath && userSettings.projectIndex.enabled
        ? await projectIndexRenamePreview(rootPath, target.symbol, newName, 1000, {
            path: target.path,
            line: target.line,
            character: target.character,
          })
            .then((result) => result.edit)
            .catch((error) => {
              appendSystemLog(`[project-index] rename preview failed ${String(error)}`);
              return null;
            })
        : null;
      const lspWorkspaceEdits = normalizeWorkspaceEdit(lspEdit);
      const indexWorkspaceEdits = normalizeWorkspaceEdit(indexEdit);
      const workspaceEdits = mergeWorkspaceEdits([
        ...lspWorkspaceEdits,
        ...indexWorkspaceEdits,
      ]);
      if (workspaceEdits.length === 0) {
        setRenamePreview(null);
        setRenameError("Rename preview の WorkspaceEdit が返りませんでした。");
        return;
      }
      const editCount = workspaceEdits.reduce((total, item) => total + item.edits.length, 0);
      const dirtyPaths = workspaceEdits.map((item) => item.path).filter((path) => isTabDirty(path));
      setRenamePreview({
        newName,
        workspaceEdits,
        dirtyPaths,
        editCount,
        sourceSummary: formatRenameSourceSummary(lspWorkspaceEdits, indexWorkspaceEdits),
      });
    } catch (error) {
      setRenameError(String(error));
      appendSystemLog(`[lsp] rename preview failed ${String(error)}`);
    } finally {
      setRenameLoading(false);
    }
  };

  const applyRenamePreview = async () => {
    if (!renamePreview) {
      return;
    }
    setRenameLoading(true);
    try {
      await applyWorkspaceEdits(renamePreview.workspaceEdits);
      addToast({
        level: "success",
        title: "Rename を適用しました",
        detail: `${renamePreview.workspaceEdits.length} files / ${renamePreview.editCount} edits`,
      });
      appendSystemLog(
        `[lsp] rename applied ${renamePreview.workspaceEdits.length} files ${renamePreview.editCount} edits`,
      );
      closeRenameModal();
    } catch (error) {
      setRenameError(String(error));
      appendSystemLog(`[lsp] rename failed ${String(error)}`);
    } finally {
      setRenameLoading(false);
    }
  };

  const applyWorkspaceEdits = async (workspaceEdits: NormalizedWorkspaceEdit[]) => {
    for (const item of workspaceEdits) {
      const openTab = tabs.find((tab) => tab.path === item.path);
      const baseContent = openTab
        ? openTab.content
        : (await documentOpenFile(item.path)).content;
      const nextContent = applyTextEdits(baseContent, item.edits);
      await documentSaveFile(item.path, nextContent);
      replaceDocumentContent(item.path, nextContent, true);
      if (isRemlCodePath(item.path)) {
        markDiagnosticsPathStale(item.path, "lsp");
      }
      notifyLspDocumentSaved(item.path, nextContent);
    }
  };

  const openWorkspacePath = useCallback(async (folderPath: string) => {
    try {
      await openWorkspace(folderPath);
      refreshHealth(setState);
      appendSystemLog(`workspace opened: ${folderPath}`);
    } catch (error) {
      appendSystemLog(`workspace open failed: ${String(error)}`);
    }
  }, [appendSystemLog, openWorkspace, setState]);

  const handleOpenFolder = useCallback(async () => {
    const folderPath = await workspaceSelectFolder();
    if (!folderPath) {
      return;
    }
    await openWorkspacePath(folderPath);
  }, [openWorkspacePath]);

  const handleCloseWorkspace = useCallback(async () => {
    if (!rootPath) {
      closeWorkspace();
      setSessionWorkspaceRoot(null);
      return;
    }
    const workspaceTabs = tabs.filter(
      (tab) => tab.path === rootPath || tab.path.startsWith(`${rootPath}/`),
    );
    const accepted = await confirmDirtyTabs(
      workspaceTabs.map((tab) => tab.path),
      "未保存の変更があります。フォルダを閉じますか？",
      (dirtyTabs) =>
        `${dirtyTabs.length} 件の未保存タブがあります。フォルダを閉じると未保存の変更は破棄されます。`,
    );
    if (!accepted) {
      return;
    }

    cleanupClosedDocuments(workspaceTabs.map((tab) => tab.path));
    removePathTree(rootPath);
    clearDiagnostics();
    clearWorkspaceTaskResults();
    setTestRunOutput(null);
    disposeEditorModelsUnder(rootPath);
    closeWorkspace();
    setSessionWorkspaceRoot(null);
    setSecondaryActivePath(null);
    setDocumentSymbolItems([]);
    setDocumentSymbolTree([]);
    setDocumentSymbolPath(null);
    setWorkspaceSymbolItems([]);
    setReferenceItems([]);
    setGitStatusResult(null);
    setGitStatusText("workspace 未選択");
    setGitSelectedPath(null);
    setGitDiffMode("unstaged");
    setGitDiffByMode({ staged: "", unstaged: "" });
    setGitDiffText("");
    setGitDiffNotice(null);
    setGitDiffHunks([]);
    setGitDiffView(null);
    setGitCommitStatus("変更を stage して commit できます");
    setProjectIndexStatus({
      state: "empty",
      fileCount: 0,
      remlFileCount: 0,
      symbolCount: 0,
      dependencyCount: 0,
      skippedLargeFiles: 0,
      truncated: false,
      durationMs: 0,
    });
    setProjectIndexTelemetry({
      fullBuildCount: 0,
      updateCount: 0,
      removeCount: 0,
      fallbackCount: 0,
      lastOperation: "none",
      lastPath: null,
      lastDurationMs: 0,
    });
    clearWorkspaceBreakpoints();
    clearDebugSession();
    appendSystemLog(`workspace closed: ${rootPath}`);
  }, [
    appendSystemLog,
    clearDebugSession,
    clearWorkspaceBreakpoints,
    closeWorkspace,
    confirmDirtyTabs,
    cleanupClosedDocuments,
    disposeEditorModelsUnder,
    removeDiagnosticsPathTree,
    clearDiagnostics,
    clearWorkspaceTaskResults,
    removePathTree,
    rootPath,
    setSecondaryActivePath,
    setSessionWorkspaceRoot,
    tabs,
  ]);

  const commandActions = useMemo<Record<CommandId, () => void | Promise<void>>>(
    () => ({
      "workspace.open": () => openWorkspace(),
      "workspace.close": () => handleCloseWorkspace(),
      "editor.save": () => handleSave(),
      "settings.open": () => setSettingsOpen(true),
      "commandPalette.open": () => {
        setCommandQuery(">");
        setCommandPaletteOpen(true);
      },
      "quickOpen.open": () => {
        setCommandQuery("");
        setCommandPaletteOpen(true);
      },
      "search.workspace": () => runWorkspaceTextSearch(),
      "task.check": () => handleCheck(),
      "task.test": () => handleRunTests(false),
      "task.testCompatMain": () => handleRunTests(true),
      "task.buildRun": async () => {
        await handleQuickRun();
      },
      "task.debugBuild": () => handleDebugBuild(),
      "debug.start": async () => {
        if (selectedRunConfiguration) {
          await debugSelectedConfiguration();
          return;
        }
        await handleDebugStart();
      },
      "navigation.definition": () => jumpToDefinitionAtCursor(),
      "navigation.back": () => navigateBack(),
      "navigation.forward": () => navigateForward(),
      "navigation.references": () => loadReferencesAtCursor(),
      "navigation.documentSymbols": () => loadDocumentSymbols(),
      "navigation.workspaceSymbols": () => loadWorkspaceSymbols(),
      "navigation.symbolDocs": () => openDocsForSymbolAtCursor(),
      "language.rename": () => renameSymbolAtCursor(),
      "lsp.restart": () => restartLsp(),
      "panel.problems": () => setActiveBottomTab("problems"),
      "panel.sourceControl": () => setActiveLeftSidebarTab("sourceControl"),
      "panel.debug": () => {
        setActiveRightSidebarTab("debug");
        setRightSidebarOpen(true);
      },
      "panel.runConfig": () => setActiveBottomTab("runConfig"),
      "panel.terminal": () => setActiveBottomTab("terminal"),
      "panel.system": () => {
        setActiveBottomTab("system");
        setActiveChannel("system");
      },
      "panel.check": () => {
        setActiveBottomTab("system");
        setActiveChannel("check");
      },
      "panel.build": () => {
        setActiveBottomTab("system");
        setActiveChannel("build");
      },
      "panel.run": () => {
        setActiveBottomTab("system");
        setActiveChannel("run");
      },
      "layout.splitRight": () => {
        toggleSplitEditor("right", activePath);
      },
      "layout.splitDown": () => {
        toggleSplitEditor("down", activePath);
      },
      "layout.closeEditorGroup": () => handleCloseSplitEditor(),
      "layout.reset": () => resetLayout(),
    }),
    [
      handleDebugBuild,
      handleDebugStart,
      handleBuildRun,
      handleCheck,
      handleRunTests,
      handleCloseWorkspace,
      handleSave,
      debugSelectedConfiguration,
      jumpToDefinitionAtCursor,
      loadDocumentSymbols,
      loadReferencesAtCursor,
      loadWorkspaceSymbols,
      openWorkspace,
      renameSymbolAtCursor,
      resetLayout,
      restartLsp,
      runWorkspaceTextSearch,
      setActiveChannel,
      activePath,
      selectedRunConfiguration,
      toggleSplitEditor,
      handleCloseSplitEditor,
    ],
  );

  useEffect(() => {
    return onAppCommand((command) => {
      if (isCommandId(command)) {
        void commandActions[command]();
        return;
      }
      appendSystemLog(`[command] unknown app command ${command}`);
    });
  }, [appendSystemLog, commandActions]);

  useEffect(() => {
    return onWorkspaceOpenFolder((folderPath) => {
      void openWorkspacePath(folderPath);
    });
  }, [openWorkspacePath]);

  useEffect(() => {
    return onTabContextCommand((event) => {
      switch (event.action) {
        case "open":
          handleSelectTab(event.path);
          break;
        case "togglePinned":
          togglePinnedTab(event.path);
          break;
        case "close":
          handleCloseTab(event.path);
          break;
        case "closeOthers":
          handleCloseOtherTabs(event.path);
          break;
        case "closeToRight":
          handleCloseTabsToRight(event.path);
          break;
        case "closeSaved":
          handleCloseSavedTabs();
          break;
      }
    });
  }, [
    handleCloseSavedTabs,
    handleCloseTab,
    handleCloseOtherTabs,
    handleCloseTabsToRight,
    handleSelectTab,
    togglePinnedTab,
  ]);

  useEffect(() => {
    let reloadTimer: number | null = null;
    let indexTimer: number | null = null;
    let gitTimer: number | null = null;
    const pendingIndexChanges = new Map<string, boolean>();
    const dispose = onWorkspaceFileChanged((event) => {
      if (!rootPath || event.rootPath !== rootPath) {
        return;
      }
      if (event.eventType.startsWith("error:")) {
        appendSystemLog(`[watcher] ${event.eventType}`);
        return;
      }
      if (reloadTimer !== null) {
        window.clearTimeout(reloadTimer);
      }
      reloadTimer = window.setTimeout(() => {
        void reloadTree().catch((error) => {
          appendSystemLog(`[watcher] reload failed ${String(error)}`);
        });
      }, 250);
      if (userSettings.git.enabled && userSettings.git.refreshOnFileWatcher) {
        if (gitTimer !== null) {
          window.clearTimeout(gitTimer);
        }
        gitTimer = window.setTimeout(() => {
          void refreshGitStatus();
        }, userSettings.git.refreshDebounceMs);
      }
      if (
        userSettings.projectIndex.enabled &&
        userSettings.projectIndex.incrementalUpdates &&
        event.path.endsWith(".reml") &&
        !event.isDir
      ) {
        pendingIndexChanges.set(event.path, event.exists !== false);
        if (indexTimer !== null) {
          window.clearTimeout(indexTimer);
        }
        indexTimer = window.setTimeout(() => {
          const changes = Array.from(pendingIndexChanges.entries());
          pendingIndexChanges.clear();
          void Promise.all(
            changes.map(([path, exists]) => applyProjectIndexFileChange(path, exists)),
          ).catch((error) => {
            appendSystemLog(`[project-index] incremental batch failed ${String(error)}`);
          });
        }, 300);
      }

      const openTab = useEditorStore.getState().tabs.find((tab) => tab.path === event.path);
      if (!openTab) {
        return;
      }
      if (useEditorStore.getState().isTabDirty(event.path)) {
        addToast({
          level: "warning",
          title: "外部変更を検出しました",
          detail: `${basename(event.path)} は未保存のため自動更新しません。`,
        });
        return;
      }
      void documentOpenFile(event.path)
        .then((result) => {
          replaceDocumentContent(result.path, result.content, true);
          appendSystemLog(`[watcher] reloaded ${result.path}`);
        })
        .catch((error) => {
          appendSystemLog(`[watcher] open tab reload failed ${String(error)}`);
          addToast({
            level: "warning",
            title: "外部削除または移動を検出しました",
            detail: `${basename(event.path)} を再読み込みできません。タブの内容は保持しています。`,
          });
        });
    });
    return () => {
      if (reloadTimer !== null) {
        window.clearTimeout(reloadTimer);
      }
      if (indexTimer !== null) {
        window.clearTimeout(indexTimer);
      }
      if (gitTimer !== null) {
        window.clearTimeout(gitTimer);
      }
      dispose();
    };
  }, [
    addToast,
    appendSystemLog,
    applyProjectIndexFileChange,
    reloadTree,
    replaceDocumentContent,
    refreshGitStatus,
    rootPath,
    userSettings.git.enabled,
    userSettings.git.refreshDebounceMs,
    userSettings.git.refreshOnFileWatcher,
    userSettings.projectIndex.enabled,
    userSettings.projectIndex.incrementalUpdates,
  ]);

  const commandItems = useMemo<CommandPaletteItem[]>(() => {
    const coreItems: CommandPaletteItem[] = COMMAND_DEFINITIONS
      .filter((definition) => definition.palette)
      .map((definition) => ({
        id: definition.id,
        group: definition.group,
        label: definition.label,
        description: definition.description,
        keywords: definition.keywords,
        hint: commandRequiredCapability(definition.id)
          ? isLspCapabilityEnabled(commandRequiredCapability(definition.id)!)
            ? effectiveKeybinding(definition, userSettings.keybindings) ?? definition.group
            : "unsupported"
          : effectiveKeybinding(definition, userSettings.keybindings) ?? definition.group,
        action: commandActions[definition.id],
      }));

    const paletteLabels = COMMAND_PALETTE_DYNAMIC_LABELS[locale];
    const tabItems: CommandPaletteItem[] = tabs.map((tab) => ({
      id: `tab-${tab.path}`,
      group: paletteLabels.openTabsGroup,
      label: paletteLabels.switchTab(tab.title),
      description: tab.path,
      keywords: ["tab", "editor", "switch", tab.title, tab.path],
      hint: isTabDirty(tab.path) ? paletteLabels.dirty : paletteLabels.saved,
      action: () => handleSelectTab(tab.path),
    }));

    const problemItems: CommandPaletteItem[] = problems.slice(0, 12).map((problem) => ({
      id: `problem-${problem.key}`,
      group: paletteLabels.problemsGroup,
      label: `${severityLabel(problem.severity)}: ${basename(problem.path)}`,
      description: `${problem.message} (${problem.range.start.line + 1}:${problem.range.start.character + 1})`,
      keywords: ["problem", "diagnostic", problem.message, problem.path, problem.sourceLabel],
      hint: problem.sourceLabel,
      action: () => handleProblemSelect(problem),
    }));

    const recentRank = new Map(recentPaths.map((path, index) => [path, index]));
    const fileItems: CommandPaletteItem[] = [...fileSearchResults]
      .sort((a, b) => {
        const aRecent = recentRank.get(a.path) ?? Number.MAX_SAFE_INTEGER;
        const bRecent = recentRank.get(b.path) ?? Number.MAX_SAFE_INTEGER;
        return aRecent - bRecent || b.score - a.score || a.path.localeCompare(b.path);
      })
      .slice(0, 80)
      .map((result) => ({
        id: `file-${result.path}`,
        group: paletteLabels.filesGroup,
        label: result.name,
        description: result.path,
        keywords: ["file", "open", result.name, result.path],
        hint: recentRank.has(result.path) ? paletteLabels.recent : String(result.score),
        action: () => openDocument(result.path),
      }));

    const textItems: CommandPaletteItem[] = textSearchResults.slice(0, 40).map((result) => ({
      id: `text-${result.path}-${result.line}-${result.column}`,
      group: paletteLabels.textSearchGroup,
      label: `${basename(result.path)}:${result.line}:${result.column}`,
      description: result.preview,
      keywords: ["search", "text", result.preview, result.path],
      hint: paletteLabels.match,
      action: () => handleTaskIssueReveal(result.path, result.line, result.column),
    }));

    const symbolItems: CommandPaletteItem[] = documentSymbolItems.slice(0, 80).map((item) => ({
      id: `symbol-${item.path}-${item.line}-${item.column}-${item.name}`,
      group: paletteLabels.documentSymbolsGroup,
      label: item.name,
      description: `${item.path}:${item.line}:${item.column}`,
      keywords: ["symbol", "outline", item.name, item.path],
      hint: paletteLabels.symbol,
      action: () => handleTaskIssueReveal(item.path, item.line, item.column),
    }));

    const workspaceSymbolPaletteItems: CommandPaletteItem[] = workspaceSymbolItems
      .slice(0, 80)
      .map((item) => ({
        id: `workspace-symbol-${item.path}-${item.line}-${item.column}-${item.name}`,
        group: paletteLabels.workspaceSymbolsGroup,
        label: item.name,
        description: `${item.path}:${item.line}:${item.column}`,
        keywords: ["symbol", "workspace", item.name, item.path],
        hint: paletteLabels.symbol,
        action: () => handleTaskIssueReveal(item.path, item.line, item.column),
      }));

    const lineItem = lineJumpItem(commandSearchText, activeTab?.path, handleTaskIssueReveal, paletteLabels);
    const helpItems: CommandPaletteItem[] = [
      {
        id: "help-files",
        group: paletteLabels.helpGroup,
        label: paletteLabels.quickOpenHelp,
        description: paletteLabels.quickOpenDescription,
        keywords: ["help", "quick open", "command palette"],
        hint: "?",
        action: () => setCommandQuery(""),
      },
      {
        id: "help-problems",
        group: paletteLabels.helpGroup,
        label: paletteLabels.problemsHelp,
        description: paletteLabels.problemsDescription,
        keywords: ["help", "problems", "diagnostics"],
        hint: "panel",
        action: () => setActiveBottomTab("problems"),
      },
    ];

    switch (commandPaletteMode) {
      case "commands":
        return [...coreItems, ...problemItems];
      case "documentSymbols":
        return symbolItems;
      case "workspaceSymbols":
        return workspaceSymbolPaletteItems;
      case "line":
        return lineItem ? [lineItem] : [];
      case "help":
        return helpItems;
      case "files":
      default:
        return [...tabItems, ...fileItems, ...textItems];
    }
  }, [
    activeTab?.path,
    commandQuery,
    commandPaletteMode,
    commandSearchText,
    commandActions,
    documentSymbolItems,
    fileSearchResults,
    handleProblemSelect,
    handleSelectTab,
    handleTaskIssueReveal,
    isTabDirty,
    locale,
    openDocument,
    problems,
    recentPaths,
    rootPath,
    tabs,
    textSearchResults,
    serverCapabilities,
    userSettings.lsp,
    userSettings.keybindings,
    workspaceSymbolItems,
  ]);

  const filteredCommandItems = useMemo(() => {
    const normalizedQuery = commandSearchText.trim().toLowerCase();
    if (!normalizedQuery) {
      return commandItems;
    }

    return commandItems.filter((item) =>
      [item.label, item.description, item.hint, ...item.keywords].some((value) =>
        value.toLowerCase().includes(normalizedQuery),
      ),
    );
  }, [commandItems, commandSearchText]);

  useEffect(() => {
    if (!commandPaletteOpen) {
      setCommandQuery("");
      setCommandSelection(0);
      return;
    }

    window.setTimeout(() => {
      commandPaletteInputRef.current?.focus();
      commandPaletteInputRef.current?.select();
    }, 0);
  }, [commandPaletteOpen]);

  useEffect(() => {
    setCommandSelection((current) =>
      filteredCommandItems.length === 0
        ? 0
        : Math.min(current, filteredCommandItems.length - 1),
    );
  }, [filteredCommandItems]);

  useEffect(() => {
    const handleKeyDown = (event: globalThis.KeyboardEvent) => {
      if (matchesKeybinding(event, effectiveKeybindings["commandPalette.open"])) {
        event.preventDefault();
        setCommandQuery(">");
        setCommandPaletteOpen(true);
        return;
      }

      if (matchesKeybinding(event, effectiveKeybindings["quickOpen.open"])) {
        event.preventDefault();
        setCommandQuery("");
        setCommandPaletteOpen(true);
        return;
      }

      if (!commandPaletteOpen) {
        return;
      }

      if (event.key === "Escape") {
        event.preventDefault();
        setCommandPaletteOpen(false);
        return;
      }

      if (event.key === "ArrowDown") {
        event.preventDefault();
        setCommandSelection((current) =>
          filteredCommandItems.length === 0
            ? 0
            : (current + 1) % filteredCommandItems.length,
        );
        return;
      }

      if (event.key === "ArrowUp") {
        event.preventDefault();
        setCommandSelection((current) =>
          filteredCommandItems.length === 0
            ? 0
            : (current - 1 + filteredCommandItems.length) % filteredCommandItems.length,
        );
        return;
      }

      if (event.key === "Enter") {
        const selected = filteredCommandItems[commandSelection];
        if (!selected) {
          return;
        }
        event.preventDefault();
        setCommandPaletteOpen(false);
        void selected.action();
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [commandPaletteOpen, commandSelection, effectiveKeybindings, filteredCommandItems]);

  const clearEditorDecorationCollections = (groupId: string) => {
    for (const store of [
      diagnosticDecorationsByGroupRef,
      breakpointDecorationsByGroupRef,
      executionDecorationsByGroupRef,
      artifactDecorationsByGroupRef,
    ]) {
      const collection = store.current.get(groupId);
      if (!collection) {
        continue;
      }
      collection.set([]);
      store.current.delete(groupId);
    }
  };

  const handleEditorGroupMount =
    (groupId: string): OnMount =>
    (editor, monaco) => {
    monacoRef.current = monaco;
    editorRefsByGroupRef.current.set(groupId, editor);
    if (groupId === PRIMARY_GROUP_ID) {
      editorRef.current = editor;
    }
    setEditorDecorationRevision((revision) => revision + 1);
    editor.onDidChangeModel(() => {
      clearEditorDecorationCollections(groupId);
      setEditorDecorationRevision((revision) => revision + 1);
    });
    editor.onDidDispose(() => {
      if (editorRefsByGroupRef.current.get(groupId) === editor) {
        editorRefsByGroupRef.current.delete(groupId);
      }
      clearEditorDecorationCollections(groupId);
      setEditorDecorationRevision((revision) => revision + 1);
      if (groupId === PRIMARY_GROUP_ID && editorRef.current === editor) {
        editorRef.current = null;
      }
    });
    setEditorSelection(formatEditorSelection(editor));
    setEditorCursorLabel(formatEditorCursorLabel(editor));

    editor.onDidChangeCursorSelection((event) => {
      useEditorGroupStore.getState().setActiveGroupId(groupId);
      setEditorSelection(formatEditorSelection(editor, event.selection));
      setEditorCursorLabel(formatEditorCursorLabel(editor));
    });
    editor.onDidFocusEditorText(() => {
      useEditorGroupStore.getState().setActiveGroupId(groupId);
    });
    editor.onMouseDown((event) => {
      if (event.target.type !== monaco.editor.MouseTargetType.GUTTER_GLYPH_MARGIN) {
        return;
      }
      const model = editor.getModel();
      const lineNumber = event.target.position?.lineNumber;
      if (!model || !lineNumber || !isRemlCodePath(model.uri.fsPath)) {
        return;
      }
      toggleBreakpoint(model.uri.fsPath, lineNumber);
      void syncBreakpointsForPath(model.uri.fsPath);
      setActiveRightSidebarTab("debug");
      setRightSidebarOpen(true);
    });

    registerMonacoCommandKeybindings(monaco, editor, commandActions, userSettings.keybindings);
    editor.addAction({
      id: "reml.openQuickFixAtCursor",
      label: "Reml: Quick Fix at Cursor",
      keybindings: [monaco.KeyMod.CtrlCmd | monaco.KeyCode.Period],
      contextMenuGroupId: "1_modification",
      contextMenuOrder: 1.5,
      run: () => {
        void openQuickFixAtCursor();
      },
    });

    const mountedPath = pathForEditorGroup(groupId);
    if (mountedPath) {
      restoreGroupViewState(groupId, mountedPath);
      applyPendingRevealForPath(mountedPath);
      schedulePendingRevealForPath(mountedPath);
    }

    applyMonacoTheme(monaco);
    ensureRemlLanguage(monaco);

    if (!providersRegisteredRef.current) {
      providersRegisteredRef.current = true;

      monaco.languages.registerHoverProvider(REML_LANGUAGE_ID, {
        provideHover: async (model, position) => {
          const settings = useSettingsStore.getState().effectiveSettings;
          if (!settings.lsp.capabilities.hover) {
            return null;
          }
          const indexHover = await projectIndexHover(monaco, model, position);
          if (!providerCapabilityEnabled("hover")) {
            return indexHover;
          }
          try {
            const result = await lspRequestHover(
              model.uri.fsPath,
              position.lineNumber - 1,
              position.column - 1,
            );
            if (!result.contents) {
              return indexHover;
            }
            return {
              range: result.range
                ? new monaco.Range(
                    result.range.start.line + 1,
                    result.range.start.character + 1,
                    result.range.end.line + 1,
                    result.range.end.character + 1,
                  )
                : undefined,
              contents: [
                { value: result.contents },
                ...(indexHover?.contents ?? []),
              ],
            };
          } catch (error) {
            setLspStatus(`hover 失敗: ${String(error)}`);
            return indexHover;
          }
        },
      });

      monaco.languages.registerDefinitionProvider(REML_LANGUAGE_ID, {
        provideDefinition: async (model, position) => {
          if (!providerCapabilityEnabled("definition")) {
            return [];
          }
          try {
            const result = await lspRequestDefinition(
              model.uri.fsPath,
              position.lineNumber - 1,
              position.column - 1,
            );
            return result.locations.map((location) => ({
              uri: monaco.Uri.file(fileUriToPath(location.uri)),
              range: new monaco.Range(
                location.range.start.line + 1,
                location.range.start.character + 1,
                location.range.end.line + 1,
                location.range.end.character + 1,
              ),
            }));
          } catch (error) {
            setLspStatus(`definition 失敗: ${String(error)}`);
            return [];
          }
        },
      });

      monaco.languages.registerReferenceProvider(REML_LANGUAGE_ID, {
        provideReferences: async (model, position) => {
          try {
            const symbol = model.getWordAtPosition(position)?.word;
            if (!symbol) {
              return [];
            }
            const lspLocations = providerCapabilityEnabled("references")
              ? await lspRequestReferences(
                  model.uri.fsPath,
                  position.lineNumber - 1,
                  position.column - 1,
                )
                  .then((result) => result.locations)
                  .catch(() => [])
              : [];
            const settings = useSettingsStore.getState().effectiveSettings;
            const root = useWorkspaceStore.getState().rootPath;
            const indexLocations = root && settings.projectIndex.enabled
              ? await projectIndexSearchReferences(root, symbol, 1000, {
                  path: model.uri.fsPath,
                  line: position.lineNumber - 1,
                  character: position.column - 1,
                })
                  .then((result) => result.locations)
                  .catch(() => [])
              : [];
            return mergeLocations(lspLocations, indexLocations).map((location) => ({
              uri: monaco.Uri.file(fileUriToPath(location.uri)),
              range: new monaco.Range(
                location.range.start.line + 1,
                location.range.start.character + 1,
                location.range.end.line + 1,
                location.range.end.character + 1,
              ),
            }));
          } catch (error) {
            setLspStatus(`references 失敗: ${String(error)}`);
            return [];
          }
        },
      });

      monaco.languages.registerDocumentSymbolProvider(REML_LANGUAGE_ID, {
        provideDocumentSymbols: async (model) => {
          if (!providerCapabilityEnabled("documentSymbols")) {
            return [];
          }
          try {
            const result = await lspRequestDocumentSymbols(model.uri.fsPath);
            return flattenDocumentSymbols(result.symbols).map((symbol) => ({
              name: symbol.name,
              detail: "",
              kind: monaco.languages.SymbolKind.Function,
              range: new monaco.Range(
                symbol.range.start.line + 1,
                symbol.range.start.character + 1,
                symbol.range.end.line + 1,
                symbol.range.end.character + 1,
              ),
              selectionRange: new monaco.Range(
                symbol.selectionRange.start.line + 1,
                symbol.selectionRange.start.character + 1,
                symbol.selectionRange.end.line + 1,
                symbol.selectionRange.end.character + 1,
              ),
              tags: [],
            }));
          } catch (error) {
            setLspStatus(`documentSymbol 失敗: ${String(error)}`);
            return [];
          }
        },
      });

      monaco.languages.registerRenameProvider(REML_LANGUAGE_ID, {
        provideRenameEdits: async (model, position, newName) => {
          try {
            const symbol = model.getWordAtPosition(position)?.word;
            if (!symbol) {
              return { edits: [] };
            }
            const settings = useSettingsStore.getState().effectiveSettings;
            const root = useWorkspaceStore.getState().rootPath;
            const [lspEdit, indexEdit] = await Promise.all([
              providerCapabilityEnabled("rename")
                ? lspRequestRename(
                    model.uri.fsPath,
                    position.lineNumber - 1,
                    position.column - 1,
                    newName,
                  )
                    .then((result) => result.edit)
                    .catch((error) => {
                      setLspStatus(`rename LSP fallback: ${String(error)}`);
                      return null;
                    })
                : Promise.resolve(null),
              root && settings.projectIndex.enabled
                ? projectIndexRenamePreview(root, symbol, newName, 1000, {
                    path: model.uri.fsPath,
                    line: position.lineNumber - 1,
                    character: position.column - 1,
                  })
                    .then((result) => result.edit)
                    .catch(() => null)
                : Promise.resolve(null),
            ]);
            const workspaceEdits = mergeWorkspaceEdits([
              ...normalizeWorkspaceEdit(lspEdit),
              ...normalizeWorkspaceEdit(indexEdit),
            ]);
            return toMonacoWorkspaceEdit(monaco, workspaceEdits);
          } catch (error) {
            setLspStatus(`rename 失敗: ${String(error)}`);
            return { edits: [] };
          }
        },
      });

      monaco.languages.registerDocumentFormattingEditProvider(REML_LANGUAGE_ID, {
        provideDocumentFormattingEdits: async (model) => {
          if (!providerCapabilityEnabled("formatting")) {
            return [];
          }
          try {
            const result = await lspRequestFormatting(model.uri.fsPath);
            return result.edits.flatMap((edit) => toMonacoTextEdit(monaco, edit));
          } catch (error) {
            setLspStatus(`formatting 失敗: ${String(error)}`);
            return [];
          }
        },
      });

      monaco.languages.registerDocumentRangeFormattingEditProvider(REML_LANGUAGE_ID, {
        provideDocumentRangeFormattingEdits: async (model, range) => {
          if (
            !providerCapabilityEnabled("formatting") ||
            serverCapabilitiesRef.current.rangeFormatting === false
          ) {
            return [];
          }
          try {
            const result = await lspRequestRangeFormatting(
              model.uri.fsPath,
              range.startLineNumber - 1,
              range.startColumn - 1,
              range.endLineNumber - 1,
              range.endColumn - 1,
            );
            return result.edits.flatMap((edit) => toMonacoTextEdit(monaco, edit));
          } catch (error) {
            setLspStatus(`rangeFormatting 失敗: ${String(error)}`);
            return [];
          }
        },
      });

      monaco.languages.registerCodeActionProvider(REML_LANGUAGE_ID, {
        provideCodeActions: async (model, range) => {
          const settings = useSettingsStore.getState().effectiveSettings;
          if (!settings.lsp.capabilities.codeActions) {
            return { actions: [], dispose: () => {} };
          }
          const indexActions = settings.projectIndex.enabled
            ? await projectIndexCodeActions(monaco, model, range)
            : [];
          if (!providerCapabilityEnabled("codeActions")) {
            return { actions: indexActions, dispose: () => {} };
          }
          try {
            const result = await lspRequestCodeActions(
              model.uri.fsPath,
              range.startLineNumber - 1,
              range.startColumn - 1,
            );
            const actions: MonacoLanguages.CodeAction[] = result.actions
              .map((action) => toMonacoCodeAction(action))
              .filter((action): action is MonacoLanguages.CodeAction => action !== null);
            return {
              actions: [...actions, ...indexActions],
              dispose: () => {},
            };
          } catch (error) {
            setLspStatus(`codeAction 失敗: ${String(error)}`);
            return { actions: indexActions, dispose: () => {} };
          }
        },
      });

      monaco.languages.registerCompletionItemProvider(REML_LANGUAGE_ID, {
        triggerCharacters: [".", ":"],
        provideCompletionItems: async (model, position) => {
          const settings = useSettingsStore.getState().effectiveSettings;
          if (!settings.lsp.capabilities.completion) {
            return { suggestions: [] };
          }
          const root = useWorkspaceStore.getState().rootPath;
          const word = model.getWordUntilPosition(position);
          const query = word.word;
          const range = new monaco.Range(
            position.lineNumber,
            word.startColumn,
            position.lineNumber,
            word.endColumn,
          );
          try {
            const [lspItems, indexSymbols] = await Promise.all([
              providerCapabilityEnabled("completion")
                ? lspRequestCompletion(
                    model.uri.fsPath,
                    position.lineNumber - 1,
                    position.column - 1,
                  )
                    .then((result) => result.items)
                    .catch((error) => {
                      setLspStatus(`completion LSP fallback: ${String(error)}`);
                      return [];
                    })
                : Promise.resolve([]),
              root && settings.projectIndex.enabled
                ? projectIndexSearchSymbols(query, Math.min(settings.projectIndex.maxWorkspaceSymbols, 80))
                    .then((result) => result.symbols)
                    .catch(() => [])
                : Promise.resolve([]),
            ]);
            return {
              suggestions: mergeCompletionItems(
                lspItems.map((item) => toLspCompletionSuggestion(monaco, item, range)),
                indexSymbols.map((symbol) => toProjectIndexCompletionSuggestion(monaco, symbol, range)),
              ),
            };
          } catch (error) {
            setLspStatus(`completion 失敗: ${String(error)}`);
            return { suggestions: [] };
          }
        },
      });

      monaco.languages.registerSignatureHelpProvider(REML_LANGUAGE_ID, {
        signatureHelpTriggerCharacters: ["(", ","],
        provideSignatureHelp: async (model, position) => {
          if (!providerCapabilityEnabled("signatureHelp")) {
            return null;
          }
          try {
            const result = await lspRequestSignatureHelp(
              model.uri.fsPath,
              position.lineNumber - 1,
              position.column - 1,
            );
            const value = result.result as
              | {
                  signatures?: Array<{
                    label?: string;
                    documentation?: string;
                    parameters?: Array<{ label?: string }>;
                  }>;
                  activeSignature?: number;
                  activeParameter?: number;
                }
              | null
              | undefined;
            const signatures = value?.signatures ?? [];
            return {
              value: {
                signatures: signatures.map((signature) => ({
                  label: signature.label ?? "",
                  documentation: signature.documentation,
                  parameters: (signature.parameters ?? []).map((parameter) => ({
                    label: parameter.label ?? "",
                  })),
                })),
                activeSignature: value?.activeSignature ?? 0,
                activeParameter: value?.activeParameter ?? 0,
              },
              dispose: () => {},
            };
          } catch (error) {
            setLspStatus(`signatureHelp 失敗: ${String(error)}`);
            return null;
          }
        },
      });

      monaco.languages.registerInlayHintsProvider(REML_LANGUAGE_ID, {
        provideInlayHints: async (model) => {
          if (!providerCapabilityEnabled("inlayHints")) {
            return { hints: [], dispose: () => {} };
          }
          try {
            const result = await lspRequestInlayHints(model.uri.fsPath);
            return {
              hints: toMonacoInlayHints(monaco, result.result),
              dispose: () => {},
            };
          } catch (error) {
            setLspStatus(`inlayHint 失敗: ${String(error)}`);
            return { hints: [], dispose: () => {} };
          }
        },
      });

      monaco.languages.registerDocumentSemanticTokensProvider(REML_LANGUAGE_ID, {
        getLegend: () => semanticTokensLegend(serverCapabilitiesRef.current),
        provideDocumentSemanticTokens: async (model) => {
          if (!providerCapabilityEnabled("semanticTokens")) {
            return null;
          }
          try {
            const result = await lspRequestSemanticTokens(model.uri.fsPath);
            const data = semanticTokenData(result.result);
            return data ? { data, resultId: undefined } : null;
          } catch (error) {
            setLspStatus(`semanticTokens 失敗: ${String(error)}`);
            return null;
          }
        },
        releaseDocumentSemanticTokens: () => {},
      });
    }
  };

  const handleMonacoMount = handleEditorGroupMount(PRIMARY_GROUP_ID);
  const handleSecondaryMonacoMount = handleEditorGroupMount(SECONDARY_GROUP_ID);
  const handleHorizontalLayout = useCallback(
    (sizes: number[]) => {
      let index = 0;
      if (leftSidebarOpen) {
        const nextExplorer = sizes[index];
        if (typeof nextExplorer === "number") {
          setExplorerSize(nextExplorer);
        }
        index += 1;
      }
      index += 1;
      const nextRight = rightSidebarOpen ? sizes[index] : undefined;
      if (rightSidebarOpen && typeof nextRight === "number") {
        setRightSize(nextRight);
      }
    },
    [leftSidebarOpen, rightSidebarOpen, setExplorerSize, setRightSize],
  );
  const handleVerticalLayout = useCallback(
    (sizes: number[]) => {
      const [, nextBottom] = sizes;
      if (typeof nextBottom === "number") {
        setBottomSize(nextBottom);
      }
    },
    [setBottomSize],
  );
  const editorContextLabels = EDITOR_CONTEXT_LABELS[locale];
  const workspaceHealthItems = useMemo(
    () =>
      buildWorkspaceHealthItems({
        labels: WORKSPACE_HEALTH_LABELS[locale],
        backendStatus: statusText(state),
        backendPhase: state.phase,
        rootPath,
        workspaceStatus,
        lspStatus,
        projectIndexStatus,
        runConfigurationStatus,
        executionEngineDescriptors,
        debugPreflightItems,
        userSettings,
        resourceSnapshot: resourceSnapshotState,
        lldbDapPath: userSettings.debug.lldbDapPath,
        gitStatusText,
        gitStatusResult,
      }),
    [
      debugPreflightItems,
      gitStatusResult,
      gitStatusText,
      locale,
      lspStatus,
      projectIndexStatus,
      rootPath,
      runConfigurationStatus,
      executionEngineDescriptors,
      resourceSnapshotState,
      state,
      userSettings,
      userSettings.debug.lldbDapPath,
      workspaceStatus,
    ],
  );
  const handleWorkspaceHealthAction = useCallback(
    async (actionId: WorkspaceHealthActionId) => {
      switch (actionId) {
        case "openWorkspace":
          await handleOpenFolder();
          return;
        case "openSettings":
          setSettingsOpen(true);
          return;
        case "openProject":
          setActiveRightSidebarTab("project");
          setRightSidebarOpen(true);
          return;
        case "openRunConfig":
          setActiveBottomTab("runConfig");
          return;
        case "openDebug":
          setActiveRightSidebarTab("debug");
          setRightSidebarOpen(true);
          return;
        case "openSourceControl":
          setActiveLeftSidebarTab("sourceControl");
          setLeftSidebarOpen(true);
          return;
      }
    },
    [handleOpenFolder, setLeftSidebarOpen, setRightSidebarOpen],
  );
  const debuggeeResourceLabel = useMemo(
    () => formatDebuggeeResourceLabel(resourceSnapshotState, debugSessionId),
    [debugSessionId, resourceSnapshotState],
  );
  const debugPanelContent = (
    <DebugPanel
      state={debugSessionState}
      message={debugMessage}
      activeThreadId={debugActiveThreadId}
      activeFrame={debugActiveFrame}
      stackFrames={debugStackFrames}
      scopes={debugActiveScopes}
      variablesByReference={debugVariablesByReference}
      expandedVariableReferences={debugExpandedVariableReferences}
      breakpointsByPath={breakpointsByPath}
      output={debugOutput}
      preflightItems={debugPreflightItems}
      artifacts={debugArtifactItems}
      consoleEntries={debugConsoleEntries}
      watchExpressions={debugWatchExpressions}
      labels={DEBUG_PANEL_LABELS[locale]}
      showHeader={false}
      resourceLabel={debuggeeResourceLabel}
      canStart={userSettings.debug.enabled && Boolean(activeTab || selectedRunConfiguration)}
      onStart={async () => {
        if (selectedRunConfiguration) {
          await debugSelectedConfiguration();
          return;
        }
        await handleDebugStart();
      }}
      onStop={handleDebugStop}
      onContinue={() => void handleDebugControl("continue")}
      onPause={() => void handleDebugControl("pause")}
      onStepOver={() => void handleDebugControl("stepOver")}
      onStepInto={() => void handleDebugControl("stepInto")}
      onStepOut={() => void handleDebugControl("stepOut")}
      onRevealFrame={handleDebugFrameReveal}
      onToggleVariable={handleDebugVariableToggle}
      onOpenArtifact={handleDebugArtifactOpen}
      onEvaluateConsole={handleDebugConsoleEvaluate}
      onAddWatch={handleDebugWatchAdd}
      onRefreshWatch={handleDebugWatchRefresh}
      onRemoveWatch={handleDebugWatchRemove}
      onSetBreakpointEnabled={handleSetBreakpointEnabled}
      onRemoveBreakpoint={handleRemoveBreakpoint}
      onClearBreakpoints={handleClearBreakpoints}
    />
  );

  return (
    <>
      <IDELayout
        bottomPanelOpen={bottomPanelOpen}
        explorer={
        <PanelShell
          className="panel-shell--explorer"
          title={SIDEBAR_LABELS[locale].filesTitle}
          header={
            <>
              <LeftSidebarTabs
                activeTab={activeLeftSidebarTab}
                searchBadge={textSearchResults.length}
                sourceControlBadge={gitStatusResult?.entries.length}
                labels={SIDEBAR_LABELS[locale]}
                onClose={() => setLeftSidebarOpen(false)}
                onSelectTab={setActiveLeftSidebarTab}
              />
              <SidebarPanelHeader
                title={leftSidebarTitle(activeLeftSidebarTab, {
                  sidebar: SIDEBAR_LABELS[locale],
                  search: SEARCH_PANEL_LABELS[locale],
                  sourceControl: SOURCE_CONTROL_PANEL_LABELS[locale],
                })}
                menuAriaLabel={
                  activeLeftSidebarTab === "explorer"
                    ? SIDEBAR_LABELS[locale].explorerMoreActions
                    : activeLeftSidebarTab === "sourceControl"
                      ? SIDEBAR_LABELS[locale].sourceControlMoreActions
                      : undefined
                }
                menuItems={
                  activeLeftSidebarTab === "explorer"
                    ? [{ label: SIDEBAR_LABELS[locale].explorerFoldersView, checked: true, disabled: true }]
                    : activeLeftSidebarTab === "sourceControl"
                      ? [{ label: SOURCE_CONTROL_PANEL_LABELS[locale].unstagedChanges, checked: true, disabled: true }]
                      : undefined
                }
              />
            </>
          }
        >
          {activeLeftSidebarTab === "search" ? (
            <SearchPanel
              query={searchPanelQuery}
              replaceText={searchReplaceText}
              caseSensitive={searchCaseSensitive}
              wholeWord={searchWholeWord}
              regex={searchRegex}
              includePattern={searchIncludePattern}
              excludePattern={searchExcludePattern}
              status={searchStatus}
              results={textSearchResults}
              onQueryChange={setSearchPanelQuery}
              onReplaceTextChange={setSearchReplaceText}
              onCaseSensitiveChange={setSearchCaseSensitive}
              onWholeWordChange={setSearchWholeWord}
              onRegexChange={setSearchRegex}
              onIncludePatternChange={setSearchIncludePattern}
              onExcludePatternChange={setSearchExcludePattern}
              onSearch={runWorkspaceTextSearch}
              onReplaceAll={replaceAllSearchResults}
              onRevealResult={handleTaskIssueReveal}
              labels={SEARCH_PANEL_LABELS[locale]}
              enabled={userSettings.search.enabled}
              variant="sidebar"
              showSidebarHeader={false}
            />
          ) : activeLeftSidebarTab === "sourceControl" ? (
            <SourceControlPanel
              status={gitStatusResult}
              statusText={gitStatusText}
              selectedPath={gitSelectedPath}
              diffMode={gitDiffMode}
              diffText={gitDiffText}
              diffNotice={gitDiffNotice}
              hunks={gitDiffHunks}
              commitMessage={gitCommitMessage}
              commitStatus={gitCommitStatus}
              onRefresh={refreshGitStatus}
              onSelectEntry={selectGitEntry}
              onDiffModeChange={changeGitDiffMode}
              onStage={stageGitPath}
              onStageAll={stageAllGitChanges}
              onUnstage={unstageGitPath}
              onUnstageAll={unstageAllGitChanges}
              onDiscard={discardGitEntry}
              onOpenFile={openGitFile}
              onRevealFile={revealGitFile}
              onOpenDiff={openGitDiffEditor}
              onStageHunk={stageGitHunk}
              onUnstageHunk={unstageGitHunk}
              onRevertHunk={revertGitHunk}
              onCommitMessageChange={setGitCommitMessage}
              onCommit={commitGitChanges}
              labels={SOURCE_CONTROL_PANEL_LABELS[locale]}
              disabled={!userSettings.git.enabled}
              variant="sidebar"
              showSidebarHeader={false}
              viewMode={sourceControlViewMode}
              onViewModeChange={setSourceControlViewMode}
              graphStatus={gitGraphStatus}
              graph={gitGraphResult}
              graphError={gitGraphError}
              selectedGraphCommitHash={selectedGitGraphCommitHash}
              graphBranchFilter={gitGraphBranchFilter}
              graphSearchQuery={gitGraphSearchQuery}
              graphBranchOptions={gitGraphBranchOptions}
              graphCommitFilesStatus={gitGraphCommitFilesStatus}
              graphCommitFiles={gitGraphCommitFiles}
              graphCommitFilesError={gitGraphCommitFilesError}
              onSelectGraphCommit={selectGitGraphCommit}
              onGraphRefresh={refreshGitGraph}
              onGraphLoadMore={loadMoreGitGraph}
              onGraphBranchFilterChange={changeGitGraphBranchFilter}
              onGraphSearchQueryChange={setGitGraphSearchQuery}
              onOpenGraphCommitFileDiff={openGitGraphCommitFileDiff}
            />
          ) : rootPath ? (
            <ExplorerTreeView
              rootPath={rootPath}
              nodes={tree}
              activePath={activePath}
              onOpenFile={(path) => {
                void openDocument(path, { preview: true });
              }}
              onOpenFilePinned={(path) => {
                void openDocument(path, { preview: false }).then(() => pinTab(path));
              }}
              onOpenFileBeside={(path) => {
                const primaryPath = useEditorStore.getState().activePath;
                void openDocument(path, { preview: false }).then(() => {
                  if (
                    primaryPath &&
                    primaryPath !== path &&
                    useEditorStore.getState().tabs.some((tab) => tab.path === primaryPath)
                  ) {
                    setActivePath(primaryPath);
                  }
                  setSecondaryActivePath(path);
                  openSplitEditor("right", path);
                });
              }}
              onCreateFile={workspaceEntryActions.createFile}
              onCreateDirectory={workspaceEntryActions.createDirectory}
              onDeleteEntry={workspaceEntryActions.deleteEntry}
              onRenameEntry={workspaceEntryActions.renameEntry}
              onConfirmDestructive={confirmDestructive}
              onRequestTextInput={requestTextInput}
              onRefresh={() => void reloadTree()}
              onLoadChildren={(path) => workspaceListChildren(rootPath, path)}
              gitStatusForPath={gitStatusForPath}
              diagnosticsSummaryForPath={diagnosticsSummaryForPath}
            />
          ) : (
            <div className="empty-panel-state explorer-empty-state">
              <strong>Workspace 未選択</strong>
              <p>フォルダを開くと Explorer にファイルツリーを表示します。</p>
              <button
                type="button"
                className="empty-panel-state__action"
                onClick={() => void handleOpenFolder()}
              >
                <FolderOpen size={15} strokeWidth={2} />
                <span>フォルダを開く</span>
              </button>
            </div>
          )}
        </PanelShell>
      }
      editor={
        <EditorArea
          tabs={tabs}
          activePath={activePath}
          isTabDirty={isTabDirty}
          onSelectTab={handleSelectTab}
          onCloseTab={handleCloseTab}
          onReorderTab={handleReorderTab}
          onPinTab={pinTab}
          onNativeContextMenu={handleNativeTabContextMenu}
          onSplitRight={() => {
            if (activePath) {
              openSplitEditor("right", activePath);
            }
          }}
          leftSidebarOpen={leftSidebarOpen}
          onOpenLeftSidebar={() => setLeftSidebarOpen(true)}
          rightSidebarOpen={rightSidebarOpen}
          onOpenRightSidebar={() => setRightSidebarOpen(true)}
          onOpenSettings={() => setSettingsOpen(true)}
          breadcrumbs={breadcrumbs}
          onSelectBreadcrumb={(index) => {
            if (index === breadcrumbs.length - 1 && documentSymbolTree.length > 0 && activePath) {
              const symbol = findSymbolForLine(
                documentSymbolTree,
                editorRef.current?.getPosition()?.lineNumber ?? 1,
              );
              if (symbol) {
                void handleSymbolSelect(
                  activePath,
                  symbol.selectionRange.start.line + 1,
                  symbol.selectionRange.start.character + 1,
                );
              }
            }
          }}
          gitStatusForPath={gitStatusForPath}
          diagnosticsSummaryForPath={diagnosticsSummaryForPath}
          labels={EDITOR_AREA_LABELS[locale]}
        >
          {!rootPath ? (
            <WorkspaceWelcome
              sessionWorkspaceRoot={sessionWorkspaceRoot}
              recentPaths={recentPaths}
              healthItems={workspaceHealthItems}
              labels={WORKSPACE_WELCOME_LABELS[locale]}
              onSelectWorkspace={handleOpenFolder}
              onOpenWorkspace={openWorkspacePath}
              onHealthAction={handleWorkspaceHealthAction}
            />
          ) : gitDiffView ? (
            <div className="git-diff-editor">
              <div className="git-diff-editor__bar">
                <strong>
                  {gitDiffView.path}
                  <span>{gitDiffView.mode === "staged" ? SOURCE_CONTROL_PANEL_LABELS[locale].stagedDiff : SOURCE_CONTROL_PANEL_LABELS[locale].unstagedDiff}</span>
                  {gitDiffView.changeKind ? (
                    <span>
                      {gitDiffView.changeKind === "deleted"
                        ? SOURCE_CONTROL_PANEL_LABELS[locale].deletedDiff
                        : SOURCE_CONTROL_PANEL_LABELS[locale].renamedDiff}
                    </span>
                  ) : null}
                </strong>
                <button type="button" onClick={() => setGitDiffView(null)}>
                  {EDITOR_AREA_LABELS[locale].closeDiff}
                </button>
              </div>
              <DiffEditor
                key={`git-diff:${gitDiffView.path}`}
                original={gitDiffView.original}
                modified={gitDiffView.modified}
        language={languageIdForPath(gitDiffView.path)}
                options={{
                  readOnly: true,
                  fontSize: userSettings.editor.fontSize,
                  minimap: { enabled: false },
                  automaticLayout: true,
                  renderSideBySide: true,
                }}
              />
            </div>
          ) : activeTab ? (
            <div className={`editor-group-layout${splitEditorOpen ? ` editor-group-layout--split editor-group-layout--${splitDirection}` : ""}`}>
              <div
                className="editor-context-target"
                onContextMenu={(event) => openEditorContextMenu(event, PRIMARY_GROUP_ID)}
              >
                <Editor
                  key={`${activeTab.path}:primary`}
                  path={activeTab.path}
                  defaultLanguage={languageIdForPath(activeTab.path)}
                  language={languageIdForPath(activeTab.path)}
                  keepCurrentModel
                  value={activeTab.content}
                  onMount={handleMonacoMount}
                  onChange={(value) => {
                    updateActiveContent(value ?? "");
                    if (isRemlCodePath(activeTab.path)) {
                      markDiagnosticsPathStale(activeTab.path);
                    }
                  }}
                  options={{
                    contextmenu: false,
                    fontSize: userSettings.editor.fontSize,
                    glyphMargin: true,
                    minimap: { enabled: userSettings.editor.minimap },
                    automaticLayout: true,
                    smoothScrolling: userSettings.editor.smoothScrolling,
                    tabSize: userSettings.editor.tabSize,
                    wordWrap: userSettings.editor.wordWrap,
                  }}
                />
              </div>
              {splitEditorOpen ? (
                <div className="editor-group-pane">
                  <div className="editor-group-pane__bar">
                    <select
                      value={secondaryActiveTab?.path ?? activeTab.path}
                      onChange={(event) => {
                        saveGroupViewState(SECONDARY_GROUP_ID);
                        setSecondaryActivePath(event.currentTarget.value);
                      }}
                    >
                      {tabs.map((tab) => (
                        <option key={tab.path} value={tab.path}>
                          {tab.title}
                        </option>
                      ))}
                    </select>
                    <button type="button" onClick={handleCloseSplitEditor}>
                      Close
                    </button>
                  </div>
                  <div
                    className="editor-context-target"
                    onContextMenu={(event) => openEditorContextMenu(event, SECONDARY_GROUP_ID)}
                  >
                    <Editor
                      key={`${secondaryActiveTab?.path ?? activeTab.path}:secondary`}
                      path={secondaryActiveTab?.path ?? activeTab.path}
                      defaultLanguage={languageIdForPath(secondaryActiveTab?.path ?? activeTab.path)}
                      language={languageIdForPath(secondaryActiveTab?.path ?? activeTab.path)}
                      keepCurrentModel
                      value={secondaryActiveTab?.content ?? activeTab.content}
                      onMount={handleSecondaryMonacoMount}
                      onChange={(value) => {
                        const path = secondaryActiveTab?.path;
                        if (path) {
                          useEditorGroupStore.getState().setActiveGroupId(SECONDARY_GROUP_ID);
                          replaceDocumentContent(path, value ?? "", false);
                          if (isRemlCodePath(path)) {
                            markDiagnosticsPathStale(path);
                          }
                        }
                      }}
                      options={{
                        contextmenu: false,
                        fontSize: userSettings.editor.fontSize,
                        glyphMargin: true,
                        minimap: { enabled: userSettings.editor.minimap },
                        automaticLayout: true,
                        smoothScrolling: userSettings.editor.smoothScrolling,
                        tabSize: userSettings.editor.tabSize,
                        wordWrap: userSettings.editor.wordWrap,
                      }}
                    />
                  </div>
                </div>
              ) : null}
              {editorContextMenu ? (
                <div
                  className="editor-context-menu"
                  style={{ left: `${editorContextMenu.x}px`, top: `${editorContextMenu.y}px` }}
                  role="menu"
                  onPointerDown={(event) => event.stopPropagation()}
                >
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("undo")}
                  >
                    {editorContextLabels.undo}
                  </button>
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("redo")}
                  >
                    {editorContextLabels.redo}
                  </button>
                  <div className="editor-context-menu__separator" />
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.clipboardCutAction")}
                  >
                    {editorContextLabels.cut}
                  </button>
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.clipboardCopyAction")}
                  >
                    {editorContextLabels.copy}
                  </button>
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.clipboardPasteAction")}
                  >
                    {editorContextLabels.paste}
                  </button>
                  <div className="editor-context-menu__separator" />
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.selectAll")}
                  >
                    {editorContextLabels.selectAll}
                  </button>
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.quickFix")}
                  >
                    {editorContextLabels.quickFix}
                  </button>
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.formatDocument")}
                  >
                    {editorContextLabels.formatDocument}
                  </button>
                  <button
                    type="button"
                    className="editor-context-menu__item"
                    onClick={() => runEditorContextAction("editor.action.rename")}
                  >
                    {editorContextLabels.rename}
                  </button>
                </div>
              ) : null}
            </div>
          ) : (
            <div className="editor-placeholder">
              <div className="empty-panel-state">
                <strong>Editor Area</strong>
                <p>Explorer からファイルを開くと Monaco Editor に表示されます。</p>
              </div>
            </div>
          )}
          <PeekReferencesPanel
            open={peekReferencesOpen}
            references={referenceItems}
            status={referenceStatus}
            onSelect={handleReferenceSelect}
            onClose={() => setPeekReferencesOpen(false)}
          />
        </EditorArea>
      }
      bottomPanel={
        renderBottomPanel({
          activeBottomTab,
          diagnosticsStatus,
          problems,
          activePath,
          handleProblemSelect,
          handleProblemQuickFix,
          handleProblemOutputReveal,
          handleTaskIssueReveal,
          runConfigurations,
          selectedRunConfigurationId,
          runConfigurationLastResults,
          runConfigurationStatus,
          executionEngineDescriptors,
          rootPath,
          terminalSession,
          setSelectedRunConfigurationId,
          loadRunConfigurations,
          runSelectedConfiguration,
          debugSelectedConfiguration,
          openRunConfigurationOutput,
          cancelRunningTask,
          saveRunConfiguration,
          deleteRunConfiguration,
          setTerminalSession,
          activeOutputChannel,
          channelState: executionChannels[activeOutputChannel],
          outputText: currentOutputText,
          testRunOutput,
          revealedOutputProblem,
          checkResult,
          buildResult,
          executionTasks,
          resourceSnapshot: resourceSnapshotState,
          checkProblemsCount: lspProblems.length,
          taskState: currentTaskState,
          resultHistory: currentResultHistory,
          tabMeta,
          bottomPanelOpen,
          onToggleBottomPanel: () => setBottomPanelOpen((open) => !open),
          onSelectBottomTab: setActiveBottomTab,
          onSelectOutputChannel: setActiveChannel,
          onCheck: handleCheck,
          onRun: async () => {
            await handleQuickRun();
          },
          onCancel: cancelRunningTask,
          taskRunning,
          canRunActiveFile: Boolean(activeTab),
          locale,
          terminalSettings: userSettings.terminal,
        })
      }
      rightSidebar={
        <PanelShell
          className="panel-shell--sidebar"
          title={rightSidebarTitle(
            activeRightSidebarTab,
            SIDEBAR_LABELS[locale],
            PROJECT_INSPECTOR_LABELS[locale],
          )}
          header={
            <>
              <RightSidebarTabs
                activeTab={activeRightSidebarTab}
                debugActive={debugSessionState === "running" || debugSessionState === "stopped"}
                labels={SIDEBAR_LABELS[locale]}
                onSelectTab={setActiveRightSidebarTab}
                onOpenSettings={() => setSettingsOpen(true)}
                onClose={() => setRightSidebarOpen(false)}
              />
              <SidebarPanelHeader
                title={rightSidebarTitle(
                  activeRightSidebarTab,
                  SIDEBAR_LABELS[locale],
                  PROJECT_INSPECTOR_LABELS[locale],
                )}
              />
            </>
          }
        >
          {activeRightSidebarTab === "debug" ? (
            debugPanelContent
          ) : activeRightSidebarTab === "project" ? (
            <ProjectInspectorPanel
              rootPath={rootPath}
              status={projectIndexStatus}
              telemetry={projectIndexTelemetry}
              projectProblems={projectInspectorProblems}
              labels={PROJECT_INSPECTOR_LABELS[locale]}
              disabled={!userSettings.projectIndex.enabled}
              showHeader={false}
              onSearchSymbols={searchProjectInspectorSymbols}
              onSearchReferences={searchProjectInspectorReferences}
              onRevealSymbol={handleProjectInspectorSymbolReveal}
              onRevealReference={handleProjectInspectorReferenceReveal}
              onRevealProblem={handleProjectInspectorProblemReveal}
              onQuickFixProblem={handleProblemQuickFix}
              onOpenDocs={handleProjectInspectorOpenDocs}
              onRenameSymbol={handleProjectInspectorRename}
            />
          ) : (
            <RightSidebar
              workspaceStatus={workspaceStatus}
              rootPath={rootPath}
              workspacePath={workspacePath}
              problemsCount={problems.length}
              diagnosticsStatus={diagnosticsStatus}
              commandPaletteOpen={commandPaletteOpen}
              layoutLabel={`${explorerSize}/${bottomSize}/${rightSize}`}
              activePath={activePath}
              editorSelection={editorSelection}
              editorStatus={editorStatus}
              activeDirty={activePath ? isTabDirty(activePath) : null}
              symbolPath={documentSymbolPath}
              symbols={documentSymbolTree}
              referenceStatus={referenceStatus}
              references={referenceItems}
              healthItems={workspaceHealthItems}
              resourceSnapshot={resourceSnapshotState}
              resourceWarningCpuPercent={userSettings.resourceMonitor.warningCpuPercent}
              resourceWarningMemoryMb={userSettings.resourceMonitor.warningMemoryMb}
              healthTitle={WORKSPACE_WELCOME_LABELS[locale].health}
              healthStatusLabels={WORKSPACE_WELCOME_LABELS[locale].healthStatus}
              labels={RIGHT_SIDEBAR_LABELS[locale]}
              onRefreshSymbols={() => void loadDocumentSymbols()}
              onSelectSymbol={handleSymbolSelect}
              onRefreshReferences={() => void loadReferencesAtCursor()}
              onSelectReference={handleReferenceSelect}
              onHealthAction={handleWorkspaceHealthAction}
            />
          )}
        </PanelShell>
      }
      statusBar={
        <StatusBar
          leftItems={statusBarItems.left}
          rightItems={statusBarItems.right}
        />
      }
      explorerSize={explorerSize}
      rightSize={rightSize}
      bottomSize={bottomSize}
      leftSidebarOpen={leftSidebarOpen}
      rightSidebarOpen={rightSidebarOpen}
      onHorizontalLayout={handleHorizontalLayout}
      onVerticalLayout={handleVerticalLayout}
      />
      <CommandPalette
        open={commandPaletteOpen}
        query={commandQuery}
        modeLabel={commandPaletteModeLabel(commandPaletteMode, COMMAND_PALETTE_LABELS[locale])}
        placeholder={commandPalettePlaceholder(commandPaletteMode, COMMAND_PALETTE_LABELS[locale])}
        selection={commandSelection}
        items={filteredCommandItems}
        labels={COMMAND_PALETTE_LABELS[locale]}
        onClose={() => setCommandPaletteOpen(false)}
        onQueryChange={setCommandQuery}
        onSelectionChange={setCommandSelection}
        inputRef={commandPaletteInputRef}
      />
      <SettingsModal
        open={settingsOpen}
        locale={locale}
        settings={userSettings}
        status={settingsStatus}
        error={settingsError}
        keybindingConflicts={keybindingConflicts}
        onClose={() => setSettingsOpen(false)}
        onPatch={patchUserSettings}
        onReset={resetUserSettings}
      />
      <RenameSymbolModal
        open={renameModalOpen}
        loading={renameLoading}
        error={renameError}
        preview={renamePreview}
        labels={RENAME_SYMBOL_MODAL_LABELS[locale]}
        onCancel={closeRenameModal}
        onPreview={previewRename}
        onApply={applyRenamePreview}
      />
      <CodeActionModal
        open={codeActionModalOpen}
        problemMessage={codeActionProblemMessage}
        items={codeActionItems}
        selectedIndex={codeActionSelection}
        labels={CODE_ACTION_MODAL_LABELS[locale]}
        onSelect={setCodeActionSelection}
        onCancel={closeCodeActionModal}
        onApply={applySelectedCodeAction}
        onApplyAll={applyMatchingCodeActions}
        onPreviewWorkspaceAll={previewWorkspaceCodeActions}
      />
      <ConfirmDialog
        open={Boolean(confirmDialog)}
        title={confirmDialog?.title ?? ""}
        detail={confirmDialog?.detail}
        confirmLabel={confirmDialog?.confirmLabel}
        cancelLabel={confirmDialog?.cancelLabel}
        danger={confirmDialog?.danger}
        onCancel={() => resolveConfirm(false)}
        onConfirm={() => resolveConfirm(true)}
      />
      <TextInputDialog
        open={Boolean(textInputDialog)}
        title={textInputDialog?.title ?? ""}
        initialValue={textInputDialog?.initialValue}
        placeholder={textInputDialog?.placeholder}
        confirmLabel={textInputDialog?.confirmLabel}
        onCancel={() => resolveTextInput(null)}
        onSubmit={(value) => resolveTextInput(value)}
      />
      <ReplacePreviewModal
        open={replacePreviewOpen}
        query={searchPanelQuery}
        replaceText={searchReplaceText}
        results={textSearchResults}
        onCancel={() => setReplacePreviewOpen(false)}
        onConfirm={performReplaceAllSearchResults}
      />
      <ToastViewport toasts={toasts} onDismiss={dismissToast} />
    </>
  );
}

function renderBottomPanel({
  activeBottomTab,
  diagnosticsStatus,
  problems,
  activePath,
  handleProblemSelect,
  handleProblemQuickFix,
  handleProblemOutputReveal,
  handleTaskIssueReveal,
  runConfigurations,
  selectedRunConfigurationId,
  runConfigurationLastResults,
  runConfigurationStatus,
  executionEngineDescriptors,
  rootPath,
  terminalSession,
  setSelectedRunConfigurationId,
  loadRunConfigurations,
  runSelectedConfiguration,
  debugSelectedConfiguration,
  openRunConfigurationOutput,
  cancelRunningTask,
  saveRunConfiguration,
  deleteRunConfiguration,
  setTerminalSession,
  activeOutputChannel,
  channelState,
  outputText,
  testRunOutput,
  revealedOutputProblem,
  checkResult,
  buildResult,
  executionTasks,
  resourceSnapshot,
  checkProblemsCount,
  taskState,
  resultHistory,
  tabMeta,
  bottomPanelOpen,
  onToggleBottomPanel,
  onSelectBottomTab,
  onSelectOutputChannel,
  onCheck,
  onRun,
  onCancel,
  taskRunning,
  canRunActiveFile,
  locale,
  terminalSettings,
}: {
  activeBottomTab: BottomTab;
  diagnosticsStatus: string;
  problems: ProblemEntry[];
  activePath: string | null;
  handleProblemSelect: (problem: ProblemEntry) => Promise<void>;
  handleProblemQuickFix: (problem: ProblemEntry) => Promise<void>;
  handleProblemOutputReveal: (problem: ProblemEntry) => void;
  handleTaskIssueReveal: (path: string, line: number, column: number) => Promise<void>;
  runConfigurations: RunConfiguration[];
  selectedRunConfigurationId: string;
  runConfigurationLastResults: Partial<Record<string, RunConfigurationLastResult>>;
  runConfigurationStatus: string;
  executionEngineDescriptors: ExecutionEngineDescriptor[];
  rootPath: string | null;
  terminalSession: TerminalSessionState;
  setSelectedRunConfigurationId: (value: string) => void;
  loadRunConfigurations: () => Promise<void>;
  runSelectedConfiguration: () => Promise<void>;
  debugSelectedConfiguration: () => Promise<void>;
  openRunConfigurationOutput: (channel: "build" | "run") => void;
  cancelRunningTask: () => Promise<void>;
  saveRunConfiguration: (configuration: RunConfiguration) => Promise<void>;
  deleteRunConfiguration: (id: string) => Promise<void>;
  setTerminalSession: (session: TerminalSessionState) => void;
  activeOutputChannel: OutputChannel;
  channelState: ReturnType<typeof useExecutionStore.getState>["channels"][OutputChannel];
  outputText: string;
  testRunOutput: string | null;
  revealedOutputProblem: RevealedOutputProblem | null;
  checkResult: ReturnType<typeof useExecutionStore.getState>["checkResult"];
  buildResult: ReturnType<typeof useExecutionStore.getState>["buildResult"];
  executionTasks: ReturnType<typeof useExecutionStore.getState>["tasks"];
  resourceSnapshot: ResourceSnapshot;
  checkProblemsCount: number;
  taskState: ReturnType<typeof useExecutionStore.getState>["tasks"][TaskChannelKey];
  resultHistory: ReturnType<typeof useExecutionStore.getState>["resultHistory"][TaskChannelKey];
  tabMeta: Partial<Record<BottomTab, { badge?: number | string; phase?: TaskPhase }>>;
  bottomPanelOpen: boolean;
  onToggleBottomPanel: () => void;
  onSelectBottomTab: (tab: BottomTab) => void;
  onSelectOutputChannel: (channel: OutputChannel) => void;
  onCheck: () => Promise<void>;
  onRun: () => Promise<void>;
  onCancel: () => Promise<void>;
  taskRunning: boolean;
  canRunActiveFile: boolean;
  locale: UiLocale;
  terminalSettings: RemlIDEUserSettings["terminal"];
}) {
  const panelContent = (() => {
  switch (activeBottomTab) {
    case "problems":
      return (
        <ProblemsPanel
          diagnosticsStatus={diagnosticsStatus}
          problems={problems}
          activePath={activePath}
          labels={PROBLEMS_PANEL_LABELS[locale]}
          onSelectProblem={handleProblemSelect}
          onQuickFix={handleProblemQuickFix}
          onRevealOutput={handleProblemOutputReveal}
        />
      );
    case "runConfig":
      return (
        <RunConfigurationPanel
          configurations={runConfigurations}
          selectedId={selectedRunConfigurationId}
          lastResults={runConfigurationLastResults}
          labels={RUN_CONFIGURATION_PANEL_LABELS[locale]}
          status={runConfigurationStatus}
          engineDescriptors={executionEngineDescriptors}
          onSelect={setSelectedRunConfigurationId}
          onRefresh={loadRunConfigurations}
          onRun={runSelectedConfiguration}
          onDebug={debugSelectedConfiguration}
          onCancel={cancelRunningTask}
          onOpenOutput={openRunConfigurationOutput}
          onSaveConfiguration={saveRunConfiguration}
          onDeleteConfiguration={deleteRunConfiguration}
        />
      );
    case "terminal":
      return (
        <TerminalPanel
          cwd={rootPath}
          session={terminalSession}
          labels={TERMINAL_PANEL_LABELS[locale]}
          enabled={terminalSettings.enabled}
          autoStart={terminalSettings.autoStart}
          bufferLimitChars={terminalSettings.bufferLimitChars}
          fitOnResize={terminalSettings.fitOnResize}
          onSessionChange={setTerminalSession}
        />
      );
    case "system":
      return (
        <OutputPanel
          activeChannel={activeOutputChannel}
          channelState={channelState}
          outputText={outputText}
          testRunOutput={testRunOutput}
          labels={OUTPUT_PANEL_LABELS[locale]}
          revealedProblem={
            revealedOutputProblem?.outputChannel === activeOutputChannel
              ? revealedOutputProblem
              : null
          }
          checkResult={checkResult}
          checkProblemsCount={checkProblemsCount}
          buildResult={buildResult}
          taskState={taskState}
          resultHistory={resultHistory}
          onSelectChannel={onSelectOutputChannel}
          onRevealLocation={handleTaskIssueReveal}
        />
      );
    default:
      return null;
  }
  })();
  const summary = buildBottomPanelCompactSummary({
    problems,
    buildResult,
    executionTasks,
    resourceSnapshot,
  });

  return (
    <div className={`bottom-panel-frame${bottomPanelOpen ? "" : " bottom-panel-frame--collapsed"}`}>
      <BottomPanelTabs
        activeBottomTab={activeBottomTab}
        tabMeta={tabMeta}
        open={bottomPanelOpen}
        summary={summary}
        onToggleOpen={onToggleBottomPanel}
        onSelectBottomTab={onSelectBottomTab}
        onCheck={onCheck}
        onRun={onRun}
        onCancel={onCancel}
        taskRunning={taskRunning}
        canRunActiveFile={canRunActiveFile}
        locale={locale}
      />
      {bottomPanelOpen ? <div className="bottom-panel-frame__content">{panelContent}</div> : null}
    </div>
  );
}

const BOTTOM_PANEL_TABS: BottomTab[] = [
  "problems",
  "terminal",
  "system",
  "runConfig",
];

type BottomPanelCompactSummaryModel = {
  errors: number;
  warnings: number;
  build: "idle" | "running" | "succeeded" | "failed";
  run: "idle" | "running" | "succeeded" | "failed";
  stdout: string | null;
  stderr: string | null;
  resource: string | null;
};

function BottomPanelTabs({
  activeBottomTab,
  tabMeta,
  open,
  summary,
  onToggleOpen,
  onSelectBottomTab,
  onCheck,
  onRun,
  onCancel,
  taskRunning,
  canRunActiveFile,
  locale,
}: {
  activeBottomTab: BottomTab;
  tabMeta: Partial<Record<BottomTab, { badge?: number | string; phase?: TaskPhase }>>;
  open: boolean;
  summary: BottomPanelCompactSummaryModel;
  onToggleOpen: () => void;
  onSelectBottomTab: (tab: BottomTab) => void;
  onCheck: () => Promise<void>;
  onRun: () => Promise<void>;
  onCancel: () => Promise<void>;
  taskRunning: boolean;
  canRunActiveFile: boolean;
  locale: UiLocale;
}) {
  const labels = BOTTOM_PANEL_LABELS[locale];
  const toggleTitle = open ? labels.closeBottomPanel : labels.openBottomPanel;
  return (
    <div
      className={`bottom-panel-tabs${open ? "" : " bottom-panel-tabs--collapsed"}`}
      aria-label={labels.header}
    >
      <div className="bottom-panel-tabs__left-actions" aria-label={labels.panelActions}>
        <button
          type="button"
          className="bottom-panel-tabs__icon-action"
          title={toggleTitle}
          aria-label={toggleTitle}
          onClick={onToggleOpen}
        >
          {open ? <PanelBottomClose size={15} strokeWidth={2} /> : <PanelBottomOpen size={15} strokeWidth={2} />}
        </button>
      </div>
      {open ? (
        <div className="bottom-panel-tabs__list" role="tablist" aria-label={labels.tabList}>
          {BOTTOM_PANEL_TABS.map((tab) => {
            const meta = tabMeta[tab];
            const active = activeBottomTab === tab;
            const label = bottomPanelTabLabel(tab, labels);
            return (
              <button
                key={tab}
                type="button"
                className={`bottom-panel-tabs__tab${
                  active ? " bottom-panel-tabs__tab--active" : ""
                }`}
                role="tab"
                aria-selected={active}
                aria-label={label}
                title={label}
                onClick={() => onSelectBottomTab(tab)}
              >
                {bottomPanelTabIcon(tab)}
                <span>{label}</span>
                {meta?.phase ? (
                  <span className={`bottom-panel-tabs__dot bottom-panel-tabs__dot--${meta.phase}`} />
                ) : null}
                {meta?.badge ? (
                  <span className="bottom-panel-tabs__badge">{meta.badge}</span>
                ) : null}
              </button>
            );
          })}
        </div>
      ) : (
        <BottomPanelCompactSummary summary={summary} labels={labels} />
      )}
      {open ? (
        <div className="bottom-panel-tabs__actions" aria-label={labels.taskActions}>
          <button
            type="button"
            className="bottom-panel-tabs__action"
            title={canRunActiveFile ? labels.checkTitle : labels.noActiveFile}
            disabled={!canRunActiveFile || taskRunning}
            onClick={() => void onCheck()}
          >
            <ListChecks size={13} strokeWidth={2} />
            <span>{labels.checkAction}</span>
          </button>
          <button
            type="button"
            className="bottom-panel-tabs__action bottom-panel-tabs__action--run"
            title={canRunActiveFile ? labels.runTitle : labels.noActiveFile}
            disabled={!canRunActiveFile || taskRunning}
            onClick={() => void onRun()}
          >
            <Play size={13} strokeWidth={2} />
            <span>{labels.runAction}</span>
          </button>
          <button
            type="button"
            className="bottom-panel-tabs__action bottom-panel-tabs__action--cancel"
            title={taskRunning ? labels.cancelTitle : labels.noRunningTask}
            disabled={!taskRunning}
            onClick={() => void onCancel()}
          >
            <Square size={12} strokeWidth={2} />
            <span>{labels.cancelAction}</span>
          </button>
        </div>
      ) : (
        <div className="bottom-panel-tabs__actions bottom-panel-tabs__actions--compact" aria-label={labels.taskActions}>
          {taskRunning ? (
            <button
              type="button"
              className="bottom-panel-tabs__icon-action bottom-panel-tabs__icon-action--cancel"
              title={labels.cancelTitle}
              aria-label={labels.cancelTitle}
              onClick={() => void onCancel()}
            >
              <Square size={13} strokeWidth={2} />
            </button>
          ) : (
            <button
              type="button"
              className="bottom-panel-tabs__icon-action bottom-panel-tabs__icon-action--run"
              title={canRunActiveFile ? labels.runTitle : labels.noActiveFile}
              aria-label={labels.runTitle}
              disabled={!canRunActiveFile}
              onClick={() => void onRun()}
            >
              <Play size={14} strokeWidth={2} />
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function BottomPanelCompactSummary({
  summary,
  labels,
}: {
  summary: BottomPanelCompactSummaryModel;
  labels: BottomPanelLabels;
}) {
  return (
    <div className="bottom-panel-summary" aria-label={labels.summary}>
      <span className="bottom-panel-summary__badge bottom-panel-summary__badge--error">
        E{summary.errors}
      </span>
      <span className="bottom-panel-summary__badge bottom-panel-summary__badge--warning">
        W{summary.warnings}
      </span>
      <span className="bottom-panel-summary__status" title={labels.buildStatus}>
        <span>{labels.buildShort}</span>
        {summaryIcon(summary.build)}
      </span>
      <span className="bottom-panel-summary__status" title={labels.runStatus}>
        <span>{labels.runShort}</span>
        {summaryIcon(summary.run)}
      </span>
      {summary.resource ? (
        <span className="bottom-panel-summary__resource" title={`${labels.resourceStatus}: ${summary.resource}`}>
          {summary.resource}
        </span>
      ) : null}
      {summary.stderr ? (
        <span className="bottom-panel-summary__log bottom-panel-summary__log--stderr" title={summary.stderr}>
          stderr: {summary.stderr}
        </span>
      ) : null}
      {summary.stdout ? (
        <span className="bottom-panel-summary__log" title={summary.stdout}>
          stdout: {summary.stdout}
        </span>
      ) : null}
    </div>
  );
}

function summaryIcon(status: BottomPanelCompactSummaryModel["build"]) {
  switch (status) {
    case "running":
      return <span className="bottom-panel-summary__spinner" aria-hidden="true" />;
    case "succeeded":
      return <Check size={13} strokeWidth={2.2} aria-hidden="true" />;
    case "failed":
      return <span className="bottom-panel-summary__x" aria-hidden="true">x</span>;
    default:
      return <span className="bottom-panel-summary__dash" aria-hidden="true">-</span>;
  }
}

function buildBottomPanelCompactSummary({
  problems,
  buildResult,
  executionTasks,
  resourceSnapshot,
}: {
  problems: ProblemEntry[];
  buildResult: ReturnType<typeof useExecutionStore.getState>["buildResult"];
  executionTasks: ReturnType<typeof useExecutionStore.getState>["tasks"];
  resourceSnapshot: ResourceSnapshot;
}): BottomPanelCompactSummaryModel {
  let errors = 0;
  let warnings = 0;
  for (const problem of problems) {
    if (problem.severity === 1) {
      errors += 1;
    } else if (problem.severity === 2) {
      warnings += 1;
    }
  }
  return {
    errors,
    warnings,
    build: compactTaskStatus(executionTasks.build.phase, buildResult?.success),
    run: compactTaskStatus(executionTasks.run.phase, buildResult?.execution?.success),
    stdout: firstNonEmptyLine(buildResult?.execution?.stdout),
    stderr: firstNonEmptyLine(buildResult?.execution?.stderr),
    resource: formatLatestRunTargetResource(resourceSnapshot),
  };
}

function compactTaskStatus(
  phase: ReturnType<typeof useExecutionStore.getState>["tasks"]["build"]["phase"],
  success?: boolean | null,
): BottomPanelCompactSummaryModel["build"] {
  if (phase === "running") {
    return "running";
  }
  if (typeof success === "boolean") {
    return success ? "succeeded" : "failed";
  }
  if (phase === "succeeded" || phase === "failed") {
    return phase;
  }
  return "idle";
}

function formatLatestRunTargetResource(snapshot: ResourceSnapshot) {
  const sample = [...snapshot.samples].reverse().find((item) => item.role === "run-target");
  if (sample) {
    return [
      `CPU ${formatResourceCpu(sample.cpuPercent)}`,
      `MEM ${formatResourceBytes(sample.memoryBytes)}`,
      sample.peakMemoryBytes != null ? `Peak ${formatResourceBytes(sample.peakMemoryBytes)}` : null,
    ].filter(Boolean).join(" ");
  }
  const summary = [...snapshot.summaries].reverse().find((item) => item.role === "run-target");
  if (!summary) {
    return null;
  }
  return [
    `CPU ${formatResourceCpu(summary.maxCpuPercent)}`,
    `Peak ${formatResourceBytes(summary.peakMemoryBytes)}`,
  ].join(" ");
}

function firstNonEmptyLine(value?: string | null) {
  const line = (value ?? "")
    .split(/\r?\n/)
    .map((entry) => entry.trim())
    .find(Boolean);
  if (!line) {
    return null;
  }
  return line.length > 96 ? `${line.slice(0, 95)}...` : line;
}

const SEARCH_PANEL_LABELS: Record<UiLocale, SearchPanelLabels> = {
  en: {
    title: "Search",
    queryPlaceholder: "Search",
    queryAria: "Search query",
    replacePlaceholder: "Replace",
    replaceAria: "Replace text",
    caseSensitive: "Case",
    wholeWord: "Word",
    regex: "Regex",
    includePlaceholder: "Include",
    includeAria: "Include pattern",
    excludePlaceholder: "Exclude",
    excludeAria: "Exclude pattern",
    search: "Search",
    replaceAll: "Replace All",
    disabledTitle: "Search is disabled.",
    disabledDetail: "Enable Search in Settings to scan workspace files.",
    emptyTitle: "No search results yet.",
    emptyDetail: "Enter a search term to show text matches in the workspace.",
    matches: (count) => `${count} matches`,
    files: (count) => `${count} files`,
  },
  ja: {
    title: "検索",
    queryPlaceholder: "検索",
    queryAria: "検索語",
    replacePlaceholder: "置換",
    replaceAria: "置換テキスト",
    caseSensitive: "大文字小文字",
    wholeWord: "単語",
    regex: "正規表現",
    includePlaceholder: "含める",
    includeAria: "含めるパターン",
    excludePlaceholder: "除外",
    excludeAria: "除外パターン",
    search: "検索",
    replaceAll: "すべて置換",
    disabledTitle: "検索は無効です。",
    disabledDetail: "ワークスペース検索を使うには Settings で検索を有効にしてください。",
    emptyTitle: "検索結果はまだありません。",
    emptyDetail: "検索語を入力してワークスペース内の text match を表示します。",
    matches: (count) => `${count} 件の一致`,
    files: (count) => `${count} ファイル`,
  },
};

const SOURCE_CONTROL_PANEL_LABELS: Record<UiLocale, SourceControlPanelLabels> = {
  en: {
    title: "Source Control",
    refresh: "Refresh Git status",
    commitMessage: "Commit message",
    commit: "Commit",
    cancel: "Cancel",
    actionForPath: (action, path) => `${action}: ${path}`,
    notRepositoryTitle: "This is not a Git repository.",
    notRepositoryDetail: "Changes appear here when a .git directory is found at the workspace root.",
    disabledTitle: "Git integration is disabled.",
    disabledDetail: "Enable Git / Source Control in Settings to refresh repository status.",
    cleanTitle: "Working tree is clean.",
    cleanDetail: "Changed files will appear here.",
    viewMode: "Source Control view",
    changesView: "Changes",
    graphView: "Graph",
    graphLoading: "Loading Git graph...",
    graphEmptyTitle: "Git graph is not connected yet.",
    graphEmptyDetail: "Phase 0 adds the Graph view shell. Commit history will appear after git.graph is connected.",
    graphLoaded: (count) => `${count} commits loaded`,
    graphTruncated: (maxCount) => `Showing the first ${maxCount} commits.`,
    graphErrorTitle: "Could not load Git graph.",
    graphCommitAria: (commit) => [
      commit.subject,
      commit.shortHash,
      commit.authorName,
      commit.refs,
      commit.isMerge ? "merge commit" : "",
    ].filter(Boolean).join(", "),
    graphMerge: "merge",
    graphHead: "HEAD",
    graphDetails: "Commit details",
    graphRefresh: "Refresh",
    graphBranchFilter: "Branch filter",
    graphAllBranches: "All",
    graphSearch: "Search graph",
    graphLoadMore: "More",
    graphParents: "Parents",
    graphChangedFiles: "Changed Files",
    graphFilesLoading: "Loading changed files...",
    graphFilesLoadFailed: "Could not load changed files",
    graphNoChangedFiles: "No changed files.",
    graphCopyHash: "Copy hash",
    graphOpenFileDiff: "Open commit file diff",
    graphFileStatus: {
      added: "Added",
      modified: "Modified",
      deleted: "Deleted",
      renamed: "Renamed",
      copied: "Copied",
      typechange: "Type changed",
      unknown: "Unknown",
    },
    graphUnavailableTitle: "Git graph is unavailable.",
    graphUnavailableDetail: "Open a Git repository to show commit history.",
    selectChangedFile: "Select a changed file",
    stage: "Stage",
    stageAll: "Stage All",
    unstage: "Unstage",
    unstageAll: "Unstage All",
    discardFile: "Discard File",
    openFile: "Open File",
    revealFile: "Reveal in Finder",
    openDiff: "Open diff",
    diff: "Diff",
    stagedDiff: "Staged",
    unstagedDiff: "Unstaged",
    deletedDiff: "Deleted",
    renamedDiff: "Renamed",
    diffForPath: (path) => `Diff: ${path}`,
    noDiff: "Select a changed file to show its diff.",
    conflictCommitBlocked: (count) => `Resolve ${count} merge conflict${count === 1 ? "" : "s"} before committing.`,
    conflictResolveHint: "Open the file, resolve conflict markers, then stage the file to mark it resolved.",
    loadingDiff: "Loading diff...",
    diffLoadFailed: (message) => `Failed to load diff: ${message}`,
    stagePathStatus: (path) => `Staged: ${path}`,
    stageFailed: "Stage failed",
    stageAllStatus: "Staged all changes",
    stageAllFailed: "Stage All failed",
    unstagePathStatus: (path) => `Unstaged: ${path}`,
    unstageFailed: "Unstage failed",
    unstageAllStatus: "Unstaged all changes",
    unstageAllFailed: "Unstage All failed",
    discardDialogTitle: "Discard file changes",
    discardDialogDetail: (path, untracked) => untracked ? `Delete untracked file: ${path}` : `Discard all changes: ${path}`,
    discardConfirm: "Discard",
    discardPathStatus: (path) => `Discarded: ${path}`,
    discardFailed: "Discard failed",
    revealFileFailed: "Could not reveal file",
    openDiffEditorFailed: "Could not open Diff Editor",
    revertHunkDialogTitle: "Revert hunk",
    revertHunkConfirm: "Revert",
    stageHunkStatus: (header) => `Staged hunk: ${header}`,
    stageHunkFailed: "Stage hunk failed",
    unstageHunkStatus: (header) => `Unstaged hunk: ${header}`,
    unstageHunkFailed: "Unstage hunk failed",
    revertHunkStatus: (header) => `Reverted hunk: ${header}`,
    revertHunkFailed: "Revert hunk failed",
    commitDialogTitle: "Commit changes",
    commitDialogDetail: (message) => `Message: ${message}`,
    commitConfirm: "Commit",
    commitCompleted: "Commit completed",
    commitFailed: "Commit failed",
    stageHunk: "Stage Hunk",
    unstageHunk: "Unstage Hunk",
    revertHunk: "Revert Hunk",
    changes: (count) => `${count} changes`,
    stagedChanges: "Staged Changes",
    unstagedChanges: "Changes",
    untrackedChanges: "Untracked",
    mergeConflicts: "Merge Conflicts",
    sectionCount: (count) => `${count}`,
    staged: (count) => `Staged ${count}`,
    unstaged: (count) => `Changes ${count}`,
    untracked: (count) => `Untracked ${count}`,
    conflicts: (count) => `Conflicts ${count}`,
  },
  ja: {
    title: "ソース管理",
    refresh: "Git 状態を更新",
    commitMessage: "コミットメッセージ",
    commit: "コミット",
    cancel: "キャンセル",
    actionForPath: (action, path) => `${action}: ${path}`,
    notRepositoryTitle: "Git repository ではありません。",
    notRepositoryDetail: "workspace root に .git が見つかると変更一覧を表示します。",
    disabledTitle: "Git 連携は無効です。",
    disabledDetail: "リポジトリ状態を更新するには Settings で Git / ソース管理を有効にしてください。",
    cleanTitle: "Working tree は clean です。",
    cleanDetail: "変更があるとここに一覧表示されます。",
    viewMode: "ソース管理ビュー",
    changesView: "変更",
    graphView: "グラフ",
    graphLoading: "Git グラフ読込中...",
    graphEmptyTitle: "Git グラフはまだ接続されていません。",
    graphEmptyDetail: "Phase 0 では Graph view の枠だけを追加しています。git.graph 接続後に履歴を表示します。",
    graphLoaded: (count) => `${count} 件の commit を読み込みました`,
    graphTruncated: (maxCount) => `先頭 ${maxCount} 件の commit を表示しています。`,
    graphErrorTitle: "Git グラフを読み込めませんでした。",
    graphCommitAria: (commit) => [
      commit.subject,
      commit.shortHash,
      commit.authorName,
      commit.refs,
      commit.isMerge ? "merge commit" : "",
    ].filter(Boolean).join(", "),
    graphMerge: "merge",
    graphHead: "HEAD",
    graphDetails: "Commit 詳細",
    graphRefresh: "更新",
    graphBranchFilter: "Branch filter",
    graphAllBranches: "すべて",
    graphSearch: "グラフ検索",
    graphLoadMore: "追加",
    graphParents: "Parents",
    graphChangedFiles: "変更ファイル",
    graphFilesLoading: "変更ファイル読込中...",
    graphFilesLoadFailed: "変更ファイルを読み込めません",
    graphNoChangedFiles: "変更ファイルはありません。",
    graphCopyHash: "hash をコピー",
    graphOpenFileDiff: "commit file diff を開く",
    graphFileStatus: {
      added: "追加",
      modified: "変更",
      deleted: "削除",
      renamed: "リネーム",
      copied: "コピー",
      typechange: "型変更",
      unknown: "不明",
    },
    graphUnavailableTitle: "Git グラフを表示できません。",
    graphUnavailableDetail: "commit 履歴を表示するには Git repository を開いてください。",
    selectChangedFile: "変更ファイルを選択",
    stage: "ステージ",
    stageAll: "すべてステージ",
    unstage: "ステージ解除",
    unstageAll: "すべて解除",
    discardFile: "ファイルを破棄",
    openFile: "ファイルを開く",
    revealFile: "Finder に表示",
    openDiff: "diff を開く",
    diff: "Diff",
    stagedDiff: "ステージ済み",
    unstagedDiff: "未ステージ",
    deletedDiff: "削除",
    renamedDiff: "リネーム",
    diffForPath: (path) => `Diff: ${path}`,
    noDiff: "変更ファイルを選択すると diff を表示します。",
    conflictCommitBlocked: (count) => `コミット前に ${count} 件の競合を解決してください。`,
    conflictResolveHint: "ファイルを開いて conflict marker を解決し、ステージすると解決済みになります。",
    loadingDiff: "diff 読込中...",
    diffLoadFailed: (message) => `diff 取得失敗: ${message}`,
    stagePathStatus: (path) => `ステージしました: ${path}`,
    stageFailed: "ステージに失敗しました",
    stageAllStatus: "すべての変更をステージしました",
    stageAllFailed: "すべてステージに失敗しました",
    unstagePathStatus: (path) => `ステージ解除しました: ${path}`,
    unstageFailed: "ステージ解除に失敗しました",
    unstageAllStatus: "すべてステージ解除しました",
    unstageAllFailed: "すべて解除に失敗しました",
    discardDialogTitle: "ファイルの変更を破棄",
    discardDialogDetail: (path, untracked) => untracked ? `未追跡ファイルを削除します: ${path}` : `すべての変更を破棄します: ${path}`,
    discardConfirm: "破棄",
    discardPathStatus: (path) => `破棄しました: ${path}`,
    discardFailed: "破棄に失敗しました",
    revealFileFailed: "ファイルを表示できません",
    openDiffEditorFailed: "Diff editor を開けません",
    revertHunkDialogTitle: "Hunk を戻す",
    revertHunkConfirm: "戻す",
    stageHunkStatus: (header) => `Hunk をステージしました: ${header}`,
    stageHunkFailed: "Hunk のステージに失敗しました",
    unstageHunkStatus: (header) => `Hunk のステージを解除しました: ${header}`,
    unstageHunkFailed: "Hunk のステージ解除に失敗しました",
    revertHunkStatus: (header) => `Hunk を戻しました: ${header}`,
    revertHunkFailed: "Hunk を戻せませんでした",
    commitDialogTitle: "変更をコミット",
    commitDialogDetail: (message) => `メッセージ: ${message}`,
    commitConfirm: "コミット",
    commitCompleted: "コミットしました",
    commitFailed: "コミットに失敗しました",
    stageHunk: "Hunk をステージ",
    unstageHunk: "Hunk のステージ解除",
    revertHunk: "Hunk を戻す",
    changes: (count) => `${count} 件の変更`,
    stagedChanges: "ステージ済み",
    unstagedChanges: "変更",
    untrackedChanges: "未追跡",
    mergeConflicts: "競合",
    sectionCount: (count) => `${count}`,
    staged: (count) => `ステージ ${count}`,
    unstaged: (count) => `変更 ${count}`,
    untracked: (count) => `未追跡 ${count}`,
    conflicts: (count) => `競合 ${count}`,
  },
};

const TERMINAL_PANEL_LABELS: Record<UiLocale, TerminalPanelLabels> = {
  en: {
    title: "Terminal",
    start: "Start Terminal",
    restart: "Restart Terminal",
    kill: "Kill Terminal",
    disabledTitle: "Terminal is disabled.",
    disabledDetail: "Enable Terminal in Settings to start an integrated shell.",
    connected: (shell, cwd) => `Connected to ${shell} in ${cwd}`,
    exited: (exitCode) => `Terminal exited with code ${exitCode ?? "unknown"}`,
    status: {
      idle: "Idle",
      starting: "Starting",
      running: "Running",
      exited: "Exited",
      error: "Failed",
    },
    runningShell: (shell) => `Running ${shell}`,
    cwd: (basename) => `cwd ${basename}`,
  },
  ja: {
    title: "ターミナル",
    start: "ターミナルを開始",
    restart: "ターミナルを再起動",
    kill: "ターミナルを停止",
    disabledTitle: "ターミナルは無効です。",
    disabledDetail: "統合シェルを使うには Settings でターミナルを有効にしてください。",
    connected: (shell, cwd) => `${shell} に接続しました: ${cwd}`,
    exited: (exitCode) => `ターミナルは終了しました: ${exitCode ?? "不明"}`,
    status: {
      idle: "待機中",
      starting: "起動中",
      running: "実行中",
      exited: "終了",
      error: "失敗",
    },
    runningShell: (shell) => `${shell} 実行中`,
    cwd: (basename) => `cwd ${basename}`,
  },
};

const EDITOR_AREA_LABELS: Record<UiLocale, EditorAreaLabels> = {
  en: {
    openDocuments: "Open documents",
    leftPanelActions: "Left panel actions",
    openLeftSidebar: "Open left sidebar",
    closeTab: (title) => `Close ${title}`,
    noFileSelected: "No file selected",
    editorActions: "Editor actions",
    splitRight: "Split editor right",
    openRightSidebar: "Open right sidebar",
    settings: "Settings",
    breadcrumbs: "Breadcrumbs",
    stale: "stale",
    closeDiff: "Close Diff",
  },
  ja: {
    openDocuments: "開いているドキュメント",
    leftPanelActions: "左パネル操作",
    openLeftSidebar: "左サイドバーを開く",
    closeTab: (title) => `${title} を閉じる`,
    noFileSelected: "ファイル未選択",
    editorActions: "エディター操作",
    splitRight: "エディターを右に分割",
    openRightSidebar: "右サイドバーを開く",
    settings: "設定",
    breadcrumbs: "パンくずリスト",
    stale: "古い",
    closeDiff: "Diff を閉じる",
  },
};

const SIDEBAR_LABELS: Record<UiLocale, SidebarLabels> = {
  en: {
    filesTitle: "Files",
    leftTabList: "Left sidebar",
    leftActions: "Left sidebar actions",
    closeLeft: "Close left sidebar",
    explorer: "Explorer",
    explorerMoreActions: "Explorer actions",
    explorerFoldersView: "Folders",
    sourceControlMoreActions: "Source Control actions",
    sourceControl: "Git",
    search: "Search",
    rightTabList: "Right sidebar",
    rightActions: "Right sidebar actions",
    closeRight: "Close right sidebar",
    settings: "Settings",
    debug: "Debug",
    project: "Project",
    info: "Info",
  },
  ja: {
    filesTitle: "ファイル",
    leftTabList: "左サイドバー",
    leftActions: "左サイドバー操作",
    closeLeft: "左サイドバーを閉じる",
    explorer: "エクスプローラー",
    explorerMoreActions: "エクスプローラー操作",
    explorerFoldersView: "フォルダ",
    sourceControlMoreActions: "ソース管理操作",
    sourceControl: "Git",
    search: "検索",
    rightTabList: "右サイドバー",
    rightActions: "右サイドバー操作",
    closeRight: "右サイドバーを閉じる",
    settings: "設定",
    debug: "デバッグ",
    project: "プロジェクト",
    info: "情報",
  },
};

const COMMAND_PALETTE_LABELS: Record<UiLocale, CommandPaletteLabels> = {
  en: {
    title: "Command Palette",
    mode: {
      commands: "> Commands",
      documentSymbols: "@ Document Symbols",
      workspaceSymbols: "# Workspace Symbols",
      line: ": Line Jump",
      help: "? Help",
      files: "Files",
    },
    placeholder: {
      commands: "> Search commands",
      documentSymbols: "@ Search symbols in current file",
      workspaceSymbols: "# Search workspace symbols",
      line: ": Go to line",
      help: "? prefix help",
      files: "Search files. Use > @ # : ? to switch modes",
    },
    count: (count) => `${count} items`,
    shortcutHelp: "Use ↑↓ to select / Enter to run / Esc to close",
    emptyTitle: "No matching commands.",
    emptyDetail: "Try another keyword or clear the query.",
  },
  ja: {
    title: "コマンドパレット",
    mode: {
      commands: "> コマンド",
      documentSymbols: "@ Document Symbols",
      workspaceSymbols: "# Workspace Symbols",
      line: ": 行ジャンプ",
      help: "? ヘルプ",
      files: "ファイル",
    },
    placeholder: {
      commands: "> コマンドを検索",
      documentSymbols: "@ 現在のファイルの symbol を検索",
      workspaceSymbols: "# workspace symbol を検索",
      line: ": 行番号へ移動",
      help: "? prefix help",
      files: "ファイルを検索。> @ # : ? で mode 切替",
    },
    count: (count) => `${count} 件`,
    shortcutHelp: "↑↓ で選択 / Enter で実行 / Esc で閉じる",
    emptyTitle: "一致するコマンドはありません。",
    emptyDetail: "別のキーワードで絞り込むか、query を空にしてください。",
  },
};

const COMMAND_PALETTE_DYNAMIC_LABELS: Record<UiLocale, CommandPaletteDynamicLabels> = {
  en: {
    openTabsGroup: "Open Tabs",
    problemsGroup: "Problems",
    filesGroup: "Files",
    textSearchGroup: "Text Search",
    documentSymbolsGroup: "Document Symbols",
    workspaceSymbolsGroup: "Workspace Symbols",
    helpGroup: "Help",
    lineJumpGroup: "Line Jump",
    switchTab: (title) => `Switch to tab: ${title}`,
    dirty: "dirty",
    saved: "saved",
    recent: "recent",
    match: "match",
    symbol: "symbol",
    quickOpenHelp: "Quick Open",
    quickOpenDescription: "Use query for files, > for commands, @ for current file symbols, # for workspace symbols, and :line to jump.",
    problemsHelp: "Problems",
    problemsDescription: "Problems are available from the panel and the Problems group in command mode.",
    goToLine: (line) => `Go to line ${line}`,
  },
  ja: {
    openTabsGroup: "開いているタブ",
    problemsGroup: "問題",
    filesGroup: "ファイル",
    textSearchGroup: "テキスト検索",
    documentSymbolsGroup: "Document Symbols",
    workspaceSymbolsGroup: "Workspace Symbols",
    helpGroup: "ヘルプ",
    lineJumpGroup: "行ジャンプ",
    switchTab: (title) => `タブに切替: ${title}`,
    dirty: "未保存",
    saved: "保存済み",
    recent: "最近使用",
    match: "一致",
    symbol: "symbol",
    quickOpenHelp: "Quick Open",
    quickOpenDescription: "query で file、> で command、@ で current file symbol、# で workspace symbol、:line で移動します。",
    problemsHelp: "問題",
    problemsDescription: "問題はパネルと command mode の問題グループから開けます。",
    goToLine: (line) => `${line} 行目へ移動`,
  },
};

type BottomPanelLabels = {
  header: string;
  tabList: string;
  taskActions: string;
  panelActions: string;
  summary: string;
  tabs: Record<BottomTab, string>;
  checkAction: string;
  runAction: string;
  cancelAction: string;
  buildShort: string;
  runShort: string;
  buildStatus: string;
  runStatus: string;
  resourceStatus: string;
  checkTitle: string;
  runTitle: string;
  cancelTitle: string;
  openBottomPanel: string;
  closeBottomPanel: string;
  noActiveFile: string;
  noRunningTask: string;
};

const BOTTOM_PANEL_LABELS: Record<UiLocale, BottomPanelLabels> = {
  en: {
    header: "Bottom panel header",
    tabList: "Bottom panel",
    taskActions: "Task actions",
    panelActions: "Bottom panel actions",
    summary: "Bottom panel summary",
    tabs: {
      problems: "Problems",
      terminal: "Terminal",
      system: "Output",
      runConfig: "Run Config",
    },
    checkAction: "Check",
    runAction: "Run",
    cancelAction: "Cancel",
    buildShort: "B",
    runShort: "R",
    buildStatus: "Build status",
    runStatus: "Run status",
    resourceStatus: "Run target resources",
    checkTitle: "Run check for active file",
    runTitle: "Run active file",
    cancelTitle: "Cancel running task",
    openBottomPanel: "Open bottom panel",
    closeBottomPanel: "Close bottom panel",
    noActiveFile: "No active file",
    noRunningTask: "No running task",
  },
  ja: {
    header: "ボトムパネルヘッダー",
    tabList: "ボトムパネル",
    taskActions: "タスク操作",
    panelActions: "ボトムパネル操作",
    summary: "ボトムパネル概要",
    tabs: {
      problems: "問題",
      terminal: "ターミナル",
      system: "出力",
      runConfig: "実行設定",
    },
    checkAction: "チェック",
    runAction: "実行",
    cancelAction: "キャンセル",
    buildShort: "B",
    runShort: "R",
    buildStatus: "ビルド状態",
    runStatus: "実行状態",
    resourceStatus: "実行対象リソース",
    checkTitle: "アクティブファイルをチェック",
    runTitle: "アクティブファイルを実行",
    cancelTitle: "実行中のタスクをキャンセル",
    openBottomPanel: "下部パネルを開く",
    closeBottomPanel: "下部パネルを閉じる",
    noActiveFile: "アクティブなファイルがありません",
    noRunningTask: "実行中のタスクはありません",
  },
};

const PROBLEMS_PANEL_LABELS: Record<UiLocale, ProblemsPanelLabels> = {
  en: {
    title: "Problems",
    scopeLabel: "Problem scope",
    workspaceScope: "Workspace",
    activeScope: "Active",
    workspaceScopeTitle: "Workspace",
    activeScopeTitle: "Active file",
    severityFilter: "Severity filter",
    sourceFilter: "Source filter",
    noLocation: "No location",
    quickFix: "Quick Fix",
    output: "Output",
    outputWithLog: "Log location",
    outputWithoutLog: "Log fallback",
    runId: "run",
    emptyTitle: "No problems yet.",
    emptyDescription: "LSP diagnostics, Check, Build, and Run issues will appear here.",
    hintPrefix: "hint",
    expectedPrefix: "expected",
    notesPrefix: "notes",
    updatedAt: (value) => `updated ${formatCompactTimestamp(value)}`,
    severityFilterOptions: {
      all: "All",
      error: "Errors",
      warning: "Warnings",
      info: "Info",
    },
    sourceFilterOptions: {
      all: "All sources",
      lsp: "LSP",
      check: "Check",
      build: "Build",
      run: "Run",
      index: "Index",
    },
    freshness: {
      fresh: "Fresh",
      running: "Running",
      stale: "Stale",
      cleared: "Cleared",
    },
  },
  ja: {
    title: "問題",
    scopeLabel: "問題の対象範囲",
    workspaceScope: "ワークスペース",
    activeScope: "アクティブ",
    workspaceScopeTitle: "ワークスペース全体",
    activeScopeTitle: "アクティブファイル",
    severityFilter: "重要度フィルター",
    sourceFilter: "ソースフィルター",
    noLocation: "位置情報なし",
    quickFix: "クイック修正",
    output: "出力",
    outputWithLog: "ログ位置あり",
    outputWithoutLog: "ログ推定",
    runId: "run",
    emptyTitle: "問題はまだありません。",
    emptyDescription: "LSP 診断、チェック、ビルド、実行の issue が入るとここに一覧表示されます。",
    hintPrefix: "ヒント",
    expectedPrefix: "期待",
    notesPrefix: "ノート",
    updatedAt: (value) => `更新 ${formatCompactTimestamp(value)}`,
    severityFilterOptions: {
      all: "すべて",
      error: "エラー",
      warning: "警告",
      info: "情報",
    },
    sourceFilterOptions: {
      all: "すべてのソース",
      lsp: "LSP",
      check: "チェック",
      build: "ビルド",
      run: "実行",
      index: "インデックス",
    },
    freshness: {
      fresh: "最新",
      running: "実行中",
      stale: "古い",
      cleared: "クリア済み",
    },
  },
};

const STATUS_BAR_MODEL_LABELS: Record<UiLocale, StatusBarModelLabels> = {
  en: {
    openSourceControl: "Open Source Control",
    openProblems: "Open Problems panel",
    gitChanges: (count) => `${count} changes`,
    problems: {
      errors: (count) => `${count} errors`,
      warnings: (count) => `${count} warnings`,
      errorsAndWarnings: (errors, warnings) => `${errors} errors  ${warnings} warnings`,
      running: "Diagnostics running",
      stale: (count) => `${count} stale`,
      clear: "0 errors",
    },
    projectIndex: {
      building: "Indexing...",
      buildingTitle: "Project Index is building",
      failed: "Index failed",
      truncated: "Index truncated",
      ready: (symbolCount) => `Index ${symbolCount} symbols`,
      title: (remlFileCount, dependencyCount) => `${remlFileCount} Reml files / ${dependencyCount} deps`,
    },
    tasks: {
      check: "Check",
      build: "Build",
      run: "Run",
    },
    taskPhase: {
      running: "running",
      succeeded: "succeeded",
      failed: "failed",
    },
    lsp: {
      backendError: "Backend error",
      error: "LSP error",
      ready: "LSP Ready",
      inactive: "LSP inactive",
    },
    save: {
      saved: "Saved",
      unsaved: "Unsaved",
    },
    resource: {
      warnings: (count) => `${count} resource warnings`,
      tracked: (count) => `${count} tracked`,
      disabled: "Resource monitor off",
      title: "Resource Monitor",
    },
  },
  ja: {
    openSourceControl: "ソース管理を開く",
    openProblems: "問題パネルを開く",
    gitChanges: (count) => `変更 ${count}`,
    problems: {
      errors: (count) => `エラー ${count}`,
      warnings: (count) => `警告 ${count}`,
      errorsAndWarnings: (errors, warnings) => `エラー ${errors}  警告 ${warnings}`,
      running: "診断実行中",
      stale: (count) => `古い診断 ${count}`,
      clear: "エラー 0",
    },
    projectIndex: {
      building: "インデックス作成中",
      buildingTitle: "Project Index を作成中",
      failed: "インデックス失敗",
      truncated: "インデックス省略あり",
      ready: (symbolCount) => `Index ${symbolCount} symbols`,
      title: (remlFileCount, dependencyCount) => `${remlFileCount} Reml files / deps ${dependencyCount}`,
    },
    tasks: {
      check: "チェック",
      build: "ビルド",
      run: "実行",
    },
    taskPhase: {
      running: "実行中",
      succeeded: "成功",
      failed: "失敗",
    },
    lsp: {
      backendError: "Backend エラー",
      error: "LSP エラー",
      ready: "LSP Ready",
      inactive: "LSP 無効",
    },
    save: {
      saved: "保存済み",
      unsaved: "未保存",
    },
    resource: {
      warnings: (count) => `リソース警告 ${count}`,
      tracked: (count) => `追跡 ${count}`,
      disabled: "リソース監視 off",
      title: "リソースモニター",
    },
  },
};

const OUTPUT_PANEL_LABELS: Record<UiLocale, OutputPanelLabels> = {
  en: {
    title: "Output",
    channelAria: "Output channel",
    channels: {
      system: "System",
      check: "Check",
      build: "Build",
      run: "Run",
    },
    channelDescriptions: {
      system: "Internal state and support logs",
      check: "Structured `reml check` results and logs",
      build: "Build stage results and logs",
      run: "Execution result and stdout / stderr",
    },
    phases: {
      idle: "Idle",
      running: "Running",
      succeeded: "Succeeded",
      failed: "Failed",
    },
    status: {
      checkOk: "Check OK",
      checkFailed: "Check Failed",
      buildOk: "Build OK",
      buildFailed: "Build Failed",
      runOk: "Run OK",
      runFailed: "Run Failed",
      buildRunOk: "Build / Run OK",
      buildRunFailed: "Build / Run Failed",
    },
    summary: {
      noCheckResult: "no check result",
      checkRunning: "check running",
      checkOk: "check ok",
      checkFailed: "check failed",
      noBuildResult: "no build result",
      buildRunning: "build running",
      buildOk: "build ok",
      buildFailed: "build failed",
      noRunResult: "no run result",
      runStarting: "run starting",
      runOk: "run ok",
      runFailed: "run failed",
      diagnostics: (count) => `${count} diagnostics`,
      issues: (count) => `${count} issues`,
      stages: (count) => `${count} stages`,
      lineCount: (count) => `${count} lines`,
      sections: (count) => `${count} sections`,
      updatedAt: (value) => value ? `Updated ${formatCompactTimestamp(value)}` : "Updated -",
    },
    revealed: {
      title: "Shown from Problems",
      logFallback: "log fallback",
      noLocation: "No location",
      logUnavailable: "log line unavailable",
      freshness: {
        fresh: "fresh",
        stale: "stale",
        running: "running",
        cleared: "cleared",
      },
    },
    logs: {
      rawLogs: "Raw Logs",
      stageLogs: "Stage Logs",
      executionLogs: "Execution Logs",
      systemLog: "System Log",
      empty: "(empty)",
      noExecutionResult: "(no execution result)",
      open: "Open",
      closed: "Closed",
    },
    issues: {
      title: "Issues",
      emptyCheck: "No issues were extracted from Check.",
      emptyBuild: "No issues were extracted from Build.",
      emptyRun: "No issues were extracted from Run.",
      hintPrefix: "hint",
    },
    empty: {
      checkTitle: "No Check output yet.",
      checkRunning: "check is running.",
      checkDescription: "Run `reml check` for the current file to show the summary and logs.",
      buildTitle: "No Build output yet.",
      buildRunning: "build is preparing.",
      buildDescription: "Run Build / Run to show build stage summaries and logs.",
      runTitle: "No Run output yet.",
      runRunning: "Waiting for execution result.",
      runDescription: "Run Build / Run to show execution results and stdout / stderr.",
    },
    system: {
      title: "System Log",
      description: "Stores internal events, LSP state, and operation logs.",
    },
    facts: {
      task: "Task",
      target: "target",
      started: "started",
      finished: "finished",
      duration: "duration",
      none: "(none)",
    },
    history: {
      title: "Task Result History",
      empty: "No task result history yet.",
      run: "run",
      target: "target",
      finished: "finished",
      duration: "duration",
    },
    words: {
      ok: "ok",
      failed: "failed",
      available: "available",
      none: "none",
      exit: "exit",
      stage: "stage",
      stream: "stream",
      execution: "execution",
      stderr: "stderr",
      resource: "resource",
    },
  },
  ja: {
    title: "出力",
    channelAria: "出力チャンネル",
    channels: {
      system: "システム",
      check: "チェック",
      build: "ビルド",
      run: "実行",
    },
    channelDescriptions: {
      system: "内部状態と補助ログ",
      check: "構造化された `reml check` 結果とログ",
      build: "ビルド各 stage の結果とログ",
      run: "実行結果と stdout / stderr",
    },
    phases: {
      idle: "待機中",
      running: "実行中",
      succeeded: "成功",
      failed: "失敗",
    },
    status: {
      checkOk: "チェック成功",
      checkFailed: "チェック失敗",
      buildOk: "ビルド成功",
      buildFailed: "ビルド失敗",
      runOk: "実行成功",
      runFailed: "実行失敗",
      buildRunOk: "ビルド / 実行成功",
      buildRunFailed: "ビルド / 実行失敗",
    },
    summary: {
      noCheckResult: "チェック結果なし",
      checkRunning: "チェック実行中",
      checkOk: "チェック成功",
      checkFailed: "チェック失敗",
      noBuildResult: "ビルド結果なし",
      buildRunning: "ビルド実行中",
      buildOk: "ビルド成功",
      buildFailed: "ビルド失敗",
      noRunResult: "実行結果なし",
      runStarting: "実行開始中",
      runOk: "実行成功",
      runFailed: "実行失敗",
      diagnostics: (count) => `診断 ${count}`,
      issues: (count) => `issue ${count}`,
      stages: (count) => `stage ${count}`,
      lineCount: (count) => `${count} 行`,
      sections: (count) => `section ${count}`,
      updatedAt: (value) => value ? `更新 ${formatCompactTimestamp(value)}` : "更新 -",
    },
    revealed: {
      title: "Problems から表示",
      logFallback: "ログ推定",
      noLocation: "位置情報なし",
      logUnavailable: "ログ行なし",
      freshness: {
        fresh: "最新",
        stale: "古い",
        running: "実行中",
        cleared: "クリア済み",
      },
    },
    logs: {
      rawLogs: "Raw Logs",
      stageLogs: "Stage Logs",
      executionLogs: "Execution Logs",
      systemLog: "システムログ",
      empty: "(空)",
      noExecutionResult: "(実行結果なし)",
      open: "開く",
      closed: "閉じる",
    },
    issues: {
      title: "Issues",
      emptyCheck: "チェックで抽出された issue はありません。",
      emptyBuild: "ビルドで抽出された issue はありません。",
      emptyRun: "実行で抽出された issue はありません。",
      hintPrefix: "ヒント",
    },
    empty: {
      checkTitle: "チェック出力はまだありません。",
      checkRunning: "チェックを実行中です。",
      checkDescription: "現在のファイルに対して `reml check` を実行すると、要約とログが表示されます。",
      buildTitle: "ビルド出力はまだありません。",
      buildRunning: "ビルドを準備中です。",
      buildDescription: "ビルド / 実行を開始すると build stage summary とログが表示されます。",
      runTitle: "実行出力はまだありません。",
      runRunning: "実行結果を待っています。",
      runDescription: "ビルド / 実行を開始すると、実行結果と stdout / stderr が表示されます。",
    },
    system: {
      title: "システムログ",
      description: "内部イベント、LSP 状態、操作ログを蓄積します。",
    },
    facts: {
      task: "タスク",
      target: "対象",
      started: "開始",
      finished: "終了",
      duration: "時間",
      none: "(なし)",
    },
    history: {
      title: "タスク結果履歴",
      empty: "タスク結果履歴はまだありません。",
      run: "run",
      target: "対象",
      finished: "終了",
      duration: "時間",
    },
    words: {
      ok: "成功",
      failed: "失敗",
      available: "あり",
      none: "なし",
      exit: "exit",
      stage: "stage",
      stream: "stream",
      execution: "execution",
      stderr: "stderr",
      resource: "リソース",
    },
  },
};

const RUN_CONFIGURATION_PANEL_LABELS: Record<UiLocale, RunConfigurationPanelLabels> = {
  en: {
    heading: "Run Configurations",
    configurationSelect: "Run configuration",
    configurationsList: "Run configurations",
    editor: "Run configuration editor",
    configCount: (count) => `${count} configs`,
    unsaved: "Unsaved",
    runSelected: "Run Selected",
    debugSelected: "Debug Selected",
    cancel: "Cancel",
    refresh: "Refresh",
    new: "New",
    newConfigurationName: "New Run Configuration",
    duplicate: "Duplicate",
    copySuffix: "Copy",
    save: "Save",
    revert: "Revert",
    delete: "Delete",
    name: "Name",
    nameInput: "Run configuration name",
    targetPath: "Target Path",
    targetPathInput: "Run configuration target path",
    workingDirectory: "Working Directory",
    workingDirectoryInput: "Run configuration working directory",
    workspaceRootPlaceholder: "(workspace root)",
    engine: "Engine",
    engineInput: "Run configuration engine",
    profile: "Profile",
    profileInput: "Run configuration profile",
    capabilities: "Capabilities",
    capabilitiesInput: "Run configuration capabilities",
    capabilitiesPlaceholder: "1 capability per line",
    arguments: "Arguments",
    argumentsInput: "Run configuration arguments",
    argumentsPlaceholder: "1 argument per line",
    environment: "Environment",
    add: "Add",
    environmentNameInput: "Environment variable name",
    environmentValueInput: (key) => `Environment variable value for ${key}`,
    removeEnvironment: (key) => `Remove ${key}`,
    environmentEmpty: "Environment variables are not set.",
    stdin: "Stdin",
    stdinInput: "Run configuration stdin",
    timeout: "Timeout",
    timeoutInput: "Run configuration timeout",
    timeoutPlaceholder: "milliseconds",
    detailsArgs: "args",
    detailsEnv: "env",
    detailsTimeout: "timeout",
    detailsEngine: "engine",
    detailsLast: "last",
    lastResult: "Run configuration last result",
    openOutput: "Open Output",
    emptyTitle: "No run configurations.",
    emptyDescription: ".reml/ide/run-configurations.json entries will appear here.",
    newConfiguration: "New Run Configuration",
    temporary: "temporary",
    action: {
      run: "run",
      debug: "debug",
    },
    resultStatus: {
      running: "running",
      success: "success",
      failed: "failed",
      cancelled: "cancelled",
    },
    runningDuration: "running",
  },
  ja: {
    heading: "実行設定",
    configurationSelect: "実行設定",
    configurationsList: "実行設定一覧",
    editor: "実行設定エディター",
    configCount: (count) => `${count} 件`,
    unsaved: "未保存",
    runSelected: "選択を実行",
    debugSelected: "選択をデバッグ",
    cancel: "キャンセル",
    refresh: "再読み込み",
    new: "新規",
    newConfigurationName: "新しい実行設定",
    duplicate: "複製",
    copySuffix: "コピー",
    save: "保存",
    revert: "戻す",
    delete: "削除",
    name: "名前",
    nameInput: "実行設定名",
    targetPath: "対象パス",
    targetPathInput: "実行設定の対象パス",
    workingDirectory: "作業ディレクトリ",
    workingDirectoryInput: "実行設定の作業ディレクトリ",
    workspaceRootPlaceholder: "(ワークスペースルート)",
    engine: "実行エンジン",
    engineInput: "実行設定の実行エンジン",
    profile: "プロファイル",
    profileInput: "実行設定のプロファイル",
    capabilities: "Capability",
    capabilitiesInput: "実行設定のCapability",
    capabilitiesPlaceholder: "1 行に 1 Capability",
    arguments: "引数",
    argumentsInput: "実行設定の引数",
    argumentsPlaceholder: "1 行に 1 引数",
    environment: "環境変数",
    add: "追加",
    environmentNameInput: "環境変数名",
    environmentValueInput: (key) => `${key} の環境変数値`,
    removeEnvironment: (key) => `${key} を削除`,
    environmentEmpty: "環境変数は設定されていません。",
    stdin: "標準入力",
    stdinInput: "実行設定の標準入力",
    timeout: "タイムアウト",
    timeoutInput: "実行設定のタイムアウト",
    timeoutPlaceholder: "ミリ秒",
    detailsArgs: "引数",
    detailsEnv: "環境",
    detailsTimeout: "制限",
    detailsEngine: "エンジン",
    detailsLast: "直近",
    lastResult: "実行設定の直近結果",
    openOutput: "出力を開く",
    emptyTitle: "実行設定がありません。",
    emptyDescription: ".reml/ide/run-configurations.json を作成するとここに表示されます。",
    newConfiguration: "新しい実行設定",
    temporary: "一時",
    action: {
      run: "実行",
      debug: "デバッグ",
    },
    resultStatus: {
      running: "実行中",
      success: "成功",
      failed: "失敗",
      cancelled: "キャンセル",
    },
    runningDuration: "実行中",
  },
};

type RunConfigurationStatusKey =
  | "notLoaded"
  | "noWorkspace"
  | "missing"
  | "missingWithCurrent"
  | "loaded"
  | "invalid"
  | "invalidWithCurrent"
  | "notSelected"
  | "running"
  | "debugging"
  | "success"
  | "failed"
  | "cancelled"
  | "saved"
  | "deleted"
  | "cannotSaveNoWorkspace"
  | "saveFailed"
  | "deleteFailed"
  | "cancelRequested";

function runConfigurationStatusText(
  key: RunConfigurationStatusKey,
  detail: { count?: number; name?: string; error?: string } = {},
) {
  const labels = RUN_CONFIGURATION_STATUS_LABELS[uiLocale()];
  return labels[key](detail);
}

const RUN_CONFIGURATION_STATUS_LABELS: Record<
  UiLocale,
  Record<RunConfigurationStatusKey, (detail: { count?: number; name?: string; error?: string }) => string>
> = {
  en: {
    notLoaded: () => "Run configuration not loaded",
    noWorkspace: () => "No workspace selected",
    missing: () => ".reml/ide/run-configurations.json has not been created",
    missingWithCurrent: () => ".reml/ide/run-configurations.json has not been created. Using Current File",
    loaded: ({ count }) => `${count ?? 0} configs loaded`,
    invalid: ({ error }) => `run-configurations.json is invalid: ${error ?? ""}`,
    invalidWithCurrent: ({ error }) => `run-configurations.json is invalid: ${error ?? ""}. Using Current File`,
    notSelected: () => "No run configuration selected",
    running: ({ name }) => `running: ${name ?? ""}`,
    debugging: ({ name }) => `debugging: ${name ?? ""}`,
    success: ({ name }) => `success: ${name ?? ""}`,
    failed: ({ name }) => `failed: ${name ?? ""}`,
    cancelled: ({ name }) => `cancelled: ${name ?? ""}`,
    saved: ({ name }) => `saved: ${name ?? ""}`,
    deleted: () => "deleted run configuration",
    cannotSaveNoWorkspace: () => "Cannot save because no workspace is selected",
    saveFailed: ({ error }) => `Save failed: ${error ?? ""}`,
    deleteFailed: ({ error }) => `Delete failed: ${error ?? ""}`,
    cancelRequested: () => "task cancellation requested",
  },
  ja: {
    notLoaded: () => "実行設定 未読込",
    noWorkspace: () => "workspace 未選択",
    missing: () => ".reml/ide/run-configurations.json 未作成",
    missingWithCurrent: () => ".reml/ide/run-configurations.json 未作成。Current File を使用します",
    loaded: ({ count }) => `${count ?? 0} 件の実行設定を読み込みました`,
    invalid: ({ error }) => `run-configurations.json が不正です: ${error ?? ""}`,
    invalidWithCurrent: ({ error }) => `run-configurations.json が不正です: ${error ?? ""}。Current File を使用します`,
    notSelected: () => "実行設定が選択されていません",
    running: ({ name }) => `実行中: ${name ?? ""}`,
    debugging: ({ name }) => `デバッグ中: ${name ?? ""}`,
    success: ({ name }) => `成功: ${name ?? ""}`,
    failed: ({ name }) => `失敗: ${name ?? ""}`,
    cancelled: ({ name }) => `キャンセル: ${name ?? ""}`,
    saved: ({ name }) => `保存済み: ${name ?? ""}`,
    deleted: () => "実行設定を削除しました",
    cannotSaveNoWorkspace: () => "workspace 未選択のため保存できません",
    saveFailed: ({ error }) => `保存に失敗しました: ${error ?? ""}`,
    deleteFailed: ({ error }) => `削除に失敗しました: ${error ?? ""}`,
    cancelRequested: () => "タスクのキャンセルを要求しました",
  },
};

const PROJECT_INSPECTOR_LABELS: Record<UiLocale, ProjectInspectorLabels> = {
  en: {
    title: "Project Index",
    searchPlaceholder: "Search workspace symbols",
    searchLabel: "Search workspace symbols",
    noWorkspace: "Open a workspace to inspect project symbols.",
    disabledTitle: "Project Index is disabled.",
    disabledDetail: "Enable Project Index in Settings to search symbols and references.",
    noSymbols: "No symbols matched.",
    loading: "Searching symbols...",
    failed: (message) => `Symbol search failed: ${message}`,
    status: "Status",
    files: (count) => `${count} files`,
    symbols: (count) => `${count} symbols`,
    dependencies: (count) => `${count} deps`,
    duration: (durationMs) => `${durationMs}ms`,
    truncated: "truncated",
    telemetry: "Telemetry",
    lastOperation: "last",
    builtAt: "built",
    neverBuilt: "not built",
    stale: "workspace changed; rebuild recommended",
    stateEmpty: "empty",
    stateDisabled: "disabled",
    stateBuilding: "building...",
    stateReady: "ready",
    stateFailed: (message) => `failed: ${message}`,
    location: "location",
    detailTitle: "Symbol Detail",
    qualifiedName: "qualified",
    namespace: "namespace",
    kind: "kind",
    container: "container",
    referencesTitle: "References",
    references: (count) => `${count} refs`,
    noSelection: "Select a symbol to inspect details and references.",
    noReferences: "No references found.",
    actions: "Symbol actions",
    openDocs: "Docs / Spec",
    rename: "Rename...",
    projectIssuesTitle: "Project Index Issues",
    projectIssues: (count) => `${count} issues`,
    quickFix: "Quick Fix",
  },
  ja: {
    title: "プロジェクトインデックス",
    searchPlaceholder: "ワークスペース symbol を検索",
    searchLabel: "ワークスペース symbol 検索",
    noWorkspace: "ワークスペースを開くと Project symbol を確認できます。",
    disabledTitle: "プロジェクトインデックスは無効です。",
    disabledDetail: "symbol と参照を検索するには Settings でプロジェクトインデックスを有効にしてください。",
    noSymbols: "一致する symbol はありません。",
    loading: "symbol を検索中...",
    failed: (message) => `symbol 検索に失敗しました: ${message}`,
    status: "状態",
    files: (count) => `${count} files`,
    symbols: (count) => `${count} symbols`,
    dependencies: (count) => `${count} deps`,
    duration: (durationMs) => `${durationMs}ms`,
    truncated: "truncated",
    telemetry: "Telemetry",
    lastOperation: "last",
    builtAt: "作成",
    neverBuilt: "未作成",
    stale: "workspace が変わっています。再作成してください",
    stateEmpty: "未作成",
    stateDisabled: "無効",
    stateBuilding: "作成中...",
    stateReady: "準備完了",
    stateFailed: (message) => `失敗: ${message}`,
    location: "位置",
    detailTitle: "Symbol 詳細",
    qualifiedName: "修飾名",
    namespace: "namespace",
    kind: "kind",
    container: "container",
    referencesTitle: "参照",
    references: (count) => `${count} refs`,
    noSelection: "symbol を選択すると詳細と参照を確認できます。",
    noReferences: "参照は見つかりませんでした。",
    actions: "Symbol アクション",
    openDocs: "Docs / Spec",
    rename: "名前変更...",
    projectIssuesTitle: "Project Index 問題",
    projectIssues: (count) => `${count} 件`,
    quickFix: "クイック修正",
  },
};

const RENAME_SYMBOL_MODAL_LABELS: Record<UiLocale, RenameSymbolModalLabels> = {
  en: {
    title: "Rename Symbol",
    close: "Close",
    newSymbolName: "New symbol name",
    preview: "Preview",
    summary: (fileCount, editCount) => `${fileCount} files / ${editCount} edits`,
    newName: (name) => `new name: ${name}`,
    dirtyWarning: "Dirty buffers will be edited from their current in-memory content and saved.",
    cancel: "Cancel",
    apply: "Apply Rename",
  },
  ja: {
    title: "Symbol 名変更",
    close: "閉じる",
    newSymbolName: "新しい symbol 名",
    preview: "プレビュー",
    summary: (fileCount, editCount) => `${fileCount} files / ${editCount} edits`,
    newName: (name) => `新しい名前: ${name}`,
    dirtyWarning: "未保存バッファは現在のメモリ上の内容をもとに編集され、保存されます。",
    cancel: "キャンセル",
    apply: "Rename を適用",
  },
};

const CODE_ACTION_MODAL_LABELS: Record<UiLocale, CodeActionModalLabels> = {
  en: {
    title: "Quick Fix",
    close: "Close",
    codeActions: "Code actions",
    files: (count) => `${count} files`,
    edits: (count) => `${count} edits`,
    command: "command",
    kind: "kind",
    source: "source",
    noTextEditsCommand: "No text edits. This action runs a command.",
    noActionSelected: "No action selected.",
    cancel: "Cancel",
    fixAllMatching: "Fix all matching",
    previewWorkspaceFixes: "Preview workspace fixes",
    apply: "Apply",
  },
  ja: {
    title: "クイック修正",
    close: "閉じる",
    codeActions: "Code actions",
    files: (count) => `${count} files`,
    edits: (count) => `${count} edits`,
    command: "command",
    kind: "kind",
    source: "source",
    noTextEditsCommand: "テキスト編集はありません。この action は command を実行します。",
    noActionSelected: "action が選択されていません。",
    cancel: "キャンセル",
    fixAllMatching: "一致する修正をすべて適用",
    previewWorkspaceFixes: "Workspace 修正をプレビュー",
    apply: "適用",
  },
};

const RIGHT_SIDEBAR_LABELS: Record<UiLocale, RightSidebarLabels> = {
  en: {
    workspace: "Workspace",
    workspaceNotSelected: "not selected",
    workspaceInputEmpty: "empty",
    editor: "Editor",
    editorNoFile: "no file",
    file: "File",
    selection: "Selection",
    status: "Status",
    root: "Root",
    input: "Input",
    dirty: "Dirty",
    dirtyYes: "yes",
    dirtyNo: "no",
    notAvailable: "n/a",
    outline: "Outline",
    refresh: "Refresh",
    outlineSummary: (count) => `${count} symbols`,
    outlineEmptyWithFile: "Refresh to load symbols for the current file.",
    outlineEmptyNoFile: "No file selected",
    references: "References",
    referencesSummary: (count) => `${count} refs`,
    findReferences: "Find",
    diagnostics: "Diagnostics",
    problems: "Problems",
    problemsSummary: (count) => `${count} problems`,
    palette: "Palette",
    paletteOpen: "open",
    paletteClosed: "closed",
    layout: "Layout",
    healthIssues: (count) => `${count} issues`,
    healthOk: "OK",
    resourceMonitor: "Resource Monitor",
    resourceDisabled: "disabled",
    resourceProcessesSummary: (count) => `${count} processes`,
    resourceWarningsSummary: (warnings, total) => `${warnings}/${total} warnings`,
    resourcePid: "PID",
    resourceRole: "Role",
    resourceCpu: "CPU",
    resourceMemory: "Memory",
    resourcePeakMemory: "Peak",
    resourceState: "State",
    resourceWarning: "warning",
    resourceRoleFilter: "Role",
    resourceAllRoles: "All",
  },
  ja: {
    workspace: "ワークスペース",
    workspaceNotSelected: "未選択",
    workspaceInputEmpty: "未入力",
    editor: "エディタ",
    editorNoFile: "ファイル未選択",
    file: "ファイル",
    selection: "選択範囲",
    status: "状態",
    root: "ルート",
    input: "入力",
    dirty: "未保存",
    dirtyYes: "あり",
    dirtyNo: "なし",
    notAvailable: "該当なし",
    outline: "アウトライン",
    refresh: "更新",
    outlineSummary: (count) => `${count} symbols`,
    outlineEmptyWithFile: "更新すると現在ファイルの symbol を取得します。",
    outlineEmptyNoFile: "ファイル未選択",
    references: "参照",
    referencesSummary: (count) => `${count} refs`,
    findReferences: "検索",
    diagnostics: "診断",
    problems: "問題",
    problemsSummary: (count) => `${count} 件の問題`,
    palette: "パレット",
    paletteOpen: "開いている",
    paletteClosed: "閉じている",
    layout: "レイアウト",
    healthIssues: (count) => `${count} 件の注意`,
    healthOk: "正常",
    resourceMonitor: "リソースモニター",
    resourceDisabled: "無効",
    resourceProcessesSummary: (count) => `${count} プロセス`,
    resourceWarningsSummary: (warnings, total) => `警告 ${warnings}/${total}`,
    resourcePid: "PID",
    resourceRole: "役割",
    resourceCpu: "CPU",
    resourceMemory: "メモリ",
    resourcePeakMemory: "ピーク",
    resourceState: "状態",
    resourceWarning: "警告",
    resourceRoleFilter: "役割",
    resourceAllRoles: "すべて",
  },
};

const WORKSPACE_WELCOME_LABELS: Record<UiLocale, WorkspaceWelcomeLabels> = {
  en: {
    title: "Reml IDE",
    subtitle: "Open a workspace to start editing, running, and debugging Reml projects.",
    openWorkspace: "Open Workspace",
    openLastWorkspace: "Open Last Workspace",
    recent: "Recent",
    noRecent: "No recent workspaces yet.",
    health: "Health",
    healthStatus: {
      ok: "OK",
      warning: "Warning",
      error: "Error",
      pending: "Pending",
    },
  },
  ja: {
    title: "Reml IDE",
    subtitle: "ワークスペースを開いて Reml project の編集、実行、デバッグを開始します。",
    openWorkspace: "ワークスペースを開く",
    openLastWorkspace: "前回のワークスペースを開く",
    recent: "最近使った項目",
    noRecent: "最近使ったワークスペースはまだありません。",
    health: "状態",
    healthStatus: {
      ok: "正常",
      warning: "注意",
      error: "エラー",
      pending: "待機中",
    },
  },
};

type WorkspaceHealthLabels = {
  backend: string;
  workspace: string;
  performance: string;
  resourceMonitor: string;
  lsp: string;
  projectIndex: string;
  runConfig: string;
  debug: string;
  debugAdapter: string;
  git: string;
  terminal: string;
  search: string;
  noWorkspace: string;
  enabled: string;
  disabled: string;
  autoStart: string;
  manualStart: string;
  preloadEnabled: string;
  preloadDisabled: string;
  resourceTracked: (count: number) => string;
  resourceWarnings: (count: number) => string;
  profileDetail: (profile: string) => string;
  lldbAutoDetect: string;
  gitNoWorkspace: string;
  gitClean: string;
  gitChanges: (count: number) => string;
  actionOpenWorkspace: string;
  actionOpenSettings: string;
  actionOpenProject: string;
  actionOpenRunConfig: string;
  actionOpenDebug: string;
  actionOpenSourceControl: string;
};

const WORKSPACE_HEALTH_LABELS: Record<UiLocale, WorkspaceHealthLabels> = {
  en: {
    backend: "Backend",
    workspace: "Workspace",
    performance: "Performance",
    resourceMonitor: "Resource Monitor",
    lsp: "LSP",
    projectIndex: "Project Index",
    runConfig: "Run Config",
    debug: "Debug",
    debugAdapter: "Debug Adapter",
    git: "Git",
    terminal: "Terminal",
    search: "Search",
    noWorkspace: "No workspace selected",
    enabled: "enabled",
    disabled: "disabled in Settings",
    autoStart: "auto start",
    manualStart: "manual start",
    preloadEnabled: "preload enabled",
    preloadDisabled: "preload disabled",
    resourceTracked: (count) => `${count} tracked`,
    resourceWarnings: (count) => `${count} warnings`,
    profileDetail: (profile) => `profile: ${profile}`,
    lldbAutoDetect: "auto-detect lldb-dap",
    gitNoWorkspace: "waiting for workspace",
    gitClean: "clean",
    gitChanges: (count) => `${count} changes`,
    actionOpenWorkspace: "Open",
    actionOpenSettings: "Settings",
    actionOpenProject: "Project",
    actionOpenRunConfig: "Run Config",
    actionOpenDebug: "Debug",
    actionOpenSourceControl: "Git",
  },
  ja: {
    backend: "バックエンド",
    workspace: "ワークスペース",
    performance: "パフォーマンス",
    resourceMonitor: "リソースモニター",
    lsp: "LSP",
    projectIndex: "プロジェクトインデックス",
    runConfig: "実行設定",
    debug: "デバッグ",
    debugAdapter: "デバッグアダプタ",
    git: "Git",
    terminal: "ターミナル",
    search: "検索",
    noWorkspace: "workspace 未選択",
    enabled: "有効",
    disabled: "Settings で無効",
    autoStart: "自動開始",
    manualStart: "手動開始",
    preloadEnabled: "先読み有効",
    preloadDisabled: "先読み無効",
    resourceTracked: (count) => `${count} 件を追跡`,
    resourceWarnings: (count) => `${count} 件の警告`,
    profileDetail: (profile) => `プロファイル: ${profile}`,
    lldbAutoDetect: "lldb-dap 自動検出",
    gitNoWorkspace: "workspace 待機中",
    gitClean: "変更なし",
    gitChanges: (count) => `${count} 件の変更`,
    actionOpenWorkspace: "開く",
    actionOpenSettings: "設定",
    actionOpenProject: "プロジェクト",
    actionOpenRunConfig: "実行設定",
    actionOpenDebug: "デバッグ",
    actionOpenSourceControl: "Git",
  },
};

const DEBUG_PANEL_LABELS: Record<UiLocale, DebugPanelLabels> = {
  en: {
    title: "Debug",
    controls: "Debug controls",
    start: "Start Debugging",
    continue: "Continue",
    pause: "Pause",
    stepOver: "Step Over",
    stepInto: "Step Into",
    stepOut: "Step Out",
    stop: "Stop",
    debuggeeResource: "Debuggee resources",
    preflight: "Preflight",
    callStack: "Call Stack",
    artifacts: "Source / IR / Assembly / Disassembly",
    variables: "Variables",
    watch: "Watch",
    debugConsole: "Debug Console",
    breakpoints: "Breakpoints",
    debugOutput: "Debug Output",
    noStoppedFrame: "No stopped stack frame.",
    noArtifacts: "Debug build artifacts are not available yet.",
    noVariables: "No variables are available yet.",
    noScopeVariables: "No variables.",
    watchExpression: "Watch expression",
    watchPlaceholder: "expression",
    watchEmpty: "Add watch expressions while stopped.",
    debugConsoleExpression: "Debug console expression",
    debugConsolePlaceholder: "evaluate",
    debugConsoleEmpty: "Run DAP evaluate while stopped.",
    refreshWatch: "Refresh Watch",
    removeWatch: "Remove Watch",
    refresh: "Refresh",
    remove: "Remove",
    clearAllBreakpoints: "Clear All Breakpoints",
    clear: "Clear",
    noBreakpoints: "Click the glyph margin to set breakpoints.",
    disabledBreakpoint: "Disabled",
    enableBreakpoint: "Enable Breakpoint",
    disableBreakpoint: "Disable Breakpoint",
    enable: "Enable",
    disable: "Disable",
    removeBreakpoint: "Remove Breakpoint",
    expandVariable: "Expand Variable",
    collapseVariable: "Collapse Variable",
    unknown: "unknown",
    openArtifact: (label) => `Open ${label}`,
    artifactLocation: {
      matched: "match",
      nearest: "nearest",
      missing: "no source location",
      unknown: "not checked",
    },
    state: {
      idle: "Idle",
      starting: "Starting",
      running: "Running",
      stopped: "Stopped",
      terminated: "Terminated",
      failed: "Failed",
    },
    preflightStatus: {
      pending: "...",
      ok: "OK",
      warning: "WARN",
      error: "ERR",
    },
    expressionStatus: {
      pending: "...",
      ok: "OK",
      error: "ERR",
    },
  },
  ja: {
    title: "デバッグ",
    controls: "デバッグ操作",
    start: "デバッグを開始",
    continue: "続行",
    pause: "一時停止",
    stepOver: "ステップオーバー",
    stepInto: "ステップイン",
    stepOut: "ステップアウト",
    stop: "停止",
    debuggeeResource: "デバッグ対象リソース",
    preflight: "事前確認",
    callStack: "コールスタック",
    artifacts: "ソース / IR / Assembly / Disassembly",
    variables: "変数",
    watch: "ウォッチ",
    debugConsole: "デバッグコンソール",
    breakpoints: "ブレークポイント",
    debugOutput: "デバッグ出力",
    noStoppedFrame: "停止中のスタックフレームはありません。",
    noArtifacts: "debug build artifact はまだありません。",
    noVariables: "表示できる変数はまだありません。",
    noScopeVariables: "変数はありません。",
    watchExpression: "ウォッチ式",
    watchPlaceholder: "式",
    watchEmpty: "停止中にウォッチ式を追加します。",
    debugConsoleExpression: "デバッグコンソール式",
    debugConsolePlaceholder: "評価式",
    debugConsoleEmpty: "停止中に DAP evaluate を実行します。",
    refreshWatch: "ウォッチを再評価",
    removeWatch: "ウォッチを削除",
    refresh: "再評価",
    remove: "削除",
    clearAllBreakpoints: "すべてのブレークポイントを削除",
    clear: "全削除",
    noBreakpoints: "glyph margin をクリックしてブレークポイントを設定します。",
    disabledBreakpoint: "無効",
    enableBreakpoint: "ブレークポイントを有効化",
    disableBreakpoint: "ブレークポイントを無効化",
    enable: "有効化",
    disable: "無効化",
    removeBreakpoint: "ブレークポイントを削除",
    expandVariable: "変数を展開",
    collapseVariable: "変数を折りたたむ",
    unknown: "不明",
    openArtifact: (label) => `${label} を開く`,
    artifactLocation: {
      matched: "対応あり",
      nearest: "近傍",
      missing: "対応位置なし",
      unknown: "未確認",
    },
    state: {
      idle: "待機中",
      starting: "開始中",
      running: "実行中",
      stopped: "停止中",
      terminated: "終了",
      failed: "失敗",
    },
    preflightStatus: {
      pending: "...",
      ok: "OK",
      warning: "警告",
      error: "エラー",
    },
    expressionStatus: {
      pending: "...",
      ok: "OK",
      error: "ERR",
    },
  },
};

function bottomPanelTabLabel(tab: BottomTab, labels: BottomPanelLabels) {
  return labels.tabs[tab] ?? tab;
}

function bottomPanelTabIcon(tab: BottomTab) {
  switch (tab) {
    case "problems":
      return <TriangleAlert size={14} strokeWidth={2} />;
    case "terminal":
      return <SquareTerminal size={14} strokeWidth={2} />;
    case "system":
      return <PanelBottom size={14} strokeWidth={2} />;
    case "runConfig":
      return <Play size={14} strokeWidth={2} />;
    default:
      return null;
  }
}

function formatCompactTimestamp(value: string) {
  return value.replace("T", " ").replace(/\.\d+Z$/, " UTC").replace("Z", " UTC");
}

type UiLocale = "en" | "ja";

const EDITOR_CONTEXT_LABELS: Record<UiLocale, Record<string, string>> = {
  en: {
    undo: "Undo",
    redo: "Redo",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    selectAll: "Select All",
    quickFix: "Quick Fix",
    formatDocument: "Format Document",
    rename: "Rename Symbol",
  },
  ja: {
    undo: "元に戻す",
    redo: "やり直し",
    cut: "切り取り",
    copy: "コピー",
    paste: "貼り付け",
    selectAll: "すべて選択",
    quickFix: "クイック修正",
    formatDocument: "ドキュメントのフォーマット",
    rename: "シンボル名を変更",
  },
};

const EXPLORER_CONTEXT_LABELS: Record<UiLocale, Record<string, string>> = {
  en: {
    newFile: "New File",
    newFolder: "New Folder",
    newFileNearby: "New File Nearby",
    fileName: "File name",
    folderName: "Folder name",
    create: "Create",
    expand: "Expand",
    collapse: "Collapse",
    openFile: "Open File",
    openBeside: "Open Beside",
    renameEntry: "Rename Entry",
    newName: "New name",
    rename: "Rename",
    copyPath: "Copy Path",
    refresh: "Refresh",
    delete: "Delete",
    deleteDirectoryConfirm: "Delete directory \"{name}\".",
    deleteFileConfirm: "Delete file \"{name}\".",
    deleteCannotUndo: "This action cannot be undone.",
  },
  ja: {
    newFile: "新しいファイル",
    newFolder: "新しいフォルダ",
    newFileNearby: "同じ場所に新しいファイル",
    fileName: "ファイル名",
    folderName: "フォルダ名",
    create: "作成",
    expand: "展開",
    collapse: "折りたたむ",
    openFile: "ファイルを開く",
    openBeside: "横に並べて開く",
    renameEntry: "名前を変更",
    newName: "新しい名前",
    rename: "名前を変更",
    copyPath: "パスをコピー",
    refresh: "更新",
    delete: "削除",
    deleteDirectoryConfirm: "ディレクトリ「{name}」を削除します。",
    deleteFileConfirm: "ファイル「{name}」を削除します。",
    deleteCannotUndo: "この操作は元に戻せません。",
  },
};

function uiLocale(): UiLocale {
  return navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en";
}

function contextLabel(labels: Record<string, string>, key: string, replacements?: Record<string, string>) {
  let value = labels[key] ?? EXPLORER_CONTEXT_LABELS.en[key] ?? key;
  if (!replacements) {
    return value;
  }
  for (const [replacementKey, replacementValue] of Object.entries(replacements)) {
    value = value.replace(`{${replacementKey}}`, replacementValue);
  }
  return value;
}

function buildWorkspaceHealthItems({
  labels,
  backendStatus,
  backendPhase,
  rootPath,
  workspaceStatus,
  lspStatus,
  projectIndexStatus,
  runConfigurationStatus,
  executionEngineDescriptors,
  debugPreflightItems,
  userSettings,
  resourceSnapshot,
  lldbDapPath,
  gitStatusText,
  gitStatusResult,
}: {
  labels: WorkspaceHealthLabels;
  backendStatus: string;
  backendPhase: LoadState["phase"];
  rootPath: string | null;
  workspaceStatus: string;
  lspStatus: string;
  projectIndexStatus: ProjectIndexStatus;
  runConfigurationStatus: string;
  executionEngineDescriptors: ExecutionEngineDescriptor[];
  debugPreflightItems: DebugPreflightItem[];
  userSettings: RemlIDEUserSettings;
  resourceSnapshot: ResourceSnapshot;
  lldbDapPath?: string | null;
  gitStatusText: string;
  gitStatusResult: GitStatusResult | null;
}): WorkspaceHealthItem[] {
  const adapterItem = debugPreflightItems.find((item) => item.id === "adapter");
  const resourceWarningCount = countResourceWarnings(resourceSnapshot, userSettings);
  return [
    {
      id: "backend",
      label: labels.backend,
      status: backendPhase === "ready" ? "ok" : backendPhase === "error" ? "error" : "pending",
      detail: backendStatus,
    },
    {
      id: "workspace",
      label: labels.workspace,
      status: rootPath ? "ok" : "pending",
      detail: rootPath || workspaceStatus || labels.noWorkspace,
      actionId: rootPath ? undefined : "openWorkspace",
      actionLabel: rootPath ? undefined : labels.actionOpenWorkspace,
    },
    {
      id: "performance",
      label: labels.performance,
      status: userSettings.performance.profile === "full" ? "ok" : "warning",
      detail: labels.profileDetail(userSettings.performance.profile),
      actionId: "openSettings",
      actionLabel: labels.actionOpenSettings,
    },
    {
      id: "resource-monitor",
      label: labels.resourceMonitor,
      status: userSettings.resourceMonitor.enabled
        ? (resourceWarningCount > 0 ? "warning" : "ok")
        : "warning",
      detail: userSettings.resourceMonitor.enabled
        ? (resourceWarningCount > 0
          ? labels.resourceWarnings(resourceWarningCount)
          : labels.resourceTracked(resourceSnapshot.samples.length))
        : labels.disabled,
      actionId: "openSettings",
      actionLabel: labels.actionOpenSettings,
    },
    {
      id: "lsp",
      label: labels.lsp,
      status: userSettings.lsp.enabled ? lspHealthStatus(rootPath, lspStatus) : "warning",
      detail: userSettings.lsp.enabled ? (rootPath ? lspStatus : labels.noWorkspace) : labels.disabled,
      actionId: rootPath ? "openSettings" : "openWorkspace",
      actionLabel: rootPath ? labels.actionOpenSettings : labels.actionOpenWorkspace,
    },
    {
      id: "project-index",
      label: labels.projectIndex,
      status: userSettings.projectIndex.enabled ? projectIndexHealthStatus(rootPath, projectIndexStatus) : "warning",
      detail: userSettings.projectIndex.enabled ? (rootPath ? projectIndexStatusLabel(projectIndexStatus) : labels.noWorkspace) : labels.disabled,
      actionId: userSettings.projectIndex.enabled ? (rootPath ? "openProject" : "openWorkspace") : "openSettings",
      actionLabel: userSettings.projectIndex.enabled
        ? (rootPath ? labels.actionOpenProject : labels.actionOpenWorkspace)
        : labels.actionOpenSettings,
    },
    {
      id: "run-config",
      label: labels.runConfig,
      status: runConfigurationHealthStatus(rootPath, runConfigurationStatus),
      detail: rootPath ? runConfigurationStatus : labels.noWorkspace,
      actionId: rootPath ? "openRunConfig" : "openWorkspace",
      actionLabel: rootPath ? labels.actionOpenRunConfig : labels.actionOpenWorkspace,
    },
    ...executionEngineDescriptors.map((descriptor): WorkspaceHealthItem => ({
      id: `execution-engine-${descriptor.engine}`,
      label: `Execution: ${descriptor.engine}`,
      status: descriptor.support === "supported"
        ? "ok"
        : descriptor.support === "experimental"
          ? "warning"
          : "error",
      detail: descriptor.unavailable_reason
        ?? `profiles=${descriptor.profiles.join(",")} run=${descriptor.run_supported} debug=${descriptor.debug_supported}${descriptor.debug_adapter ? ` adapter=${descriptor.debug_adapter}` : ""}`,
      actionId: rootPath ? "openRunConfig" : "openWorkspace",
      actionLabel: rootPath ? labels.actionOpenRunConfig : labels.actionOpenWorkspace,
    })),
    {
      id: "debug",
      label: labels.debug,
      status: userSettings.debug.enabled ? "ok" : "warning",
      detail: userSettings.debug.enabled ? labels.enabled : labels.disabled,
      actionId: userSettings.debug.enabled && rootPath ? "openDebug" : "openSettings",
      actionLabel: userSettings.debug.enabled && rootPath ? labels.actionOpenDebug : labels.actionOpenSettings,
    },
    {
      id: "debug-adapter",
      label: labels.debugAdapter,
      status: lldbDapPath ? "ok" : adapterItem?.status ?? "warning",
      detail: lldbDapPath || adapterItem?.detail || labels.lldbAutoDetect,
      actionId: rootPath ? "openDebug" : "openSettings",
      actionLabel: rootPath ? labels.actionOpenDebug : labels.actionOpenSettings,
    },
    {
      id: "git",
      label: labels.git,
      status: userSettings.git.enabled ? gitHealthStatus(rootPath, gitStatusResult, gitStatusText) : "warning",
      detail: userSettings.git.enabled ? gitHealthDetail(rootPath, gitStatusResult, gitStatusText, labels) : labels.disabled,
      actionId: userSettings.git.enabled ? (rootPath ? "openSourceControl" : "openWorkspace") : "openSettings",
      actionLabel: userSettings.git.enabled
        ? (rootPath ? labels.actionOpenSourceControl : labels.actionOpenWorkspace)
        : labels.actionOpenSettings,
    },
    {
      id: "terminal",
      label: labels.terminal,
      status: userSettings.terminal.enabled ? "ok" : "warning",
      detail: userSettings.terminal.enabled
        ? (userSettings.terminal.autoStart ? labels.autoStart : labels.manualStart)
        : labels.disabled,
      actionId: "openSettings",
      actionLabel: labels.actionOpenSettings,
    },
    {
      id: "search",
      label: labels.search,
      status: userSettings.search.enabled ? "ok" : "warning",
      detail: userSettings.search.enabled
        ? (userSettings.search.preloadFilesOnWorkspaceOpen ? labels.preloadEnabled : labels.preloadDisabled)
        : labels.disabled,
      actionId: "openSettings",
      actionLabel: labels.actionOpenSettings,
    },
  ];
}

function lspHealthStatus(rootPath: string | null, lspStatus: string): WorkspaceHealthItem["status"] {
  if (!rootPath) {
    return "pending";
  }
  if (lspStatus.includes("失敗") || lspStatus.toLowerCase().includes("failed")) {
    return "error";
  }
  if (lspStatus.includes("起動中") || lspStatus.toLowerCase().includes("running")) {
    return "ok";
  }
  return "warning";
}

function projectIndexHealthStatus(
  rootPath: string | null,
  status: ProjectIndexStatus,
): WorkspaceHealthItem["status"] {
  if (!rootPath) {
    return "pending";
  }
  if (status.state === "ready") {
    return status.rootPath && status.rootPath !== rootPath ? "warning" : "ok";
  }
  if (status.state === "building") {
    return "pending";
  }
  if (status.state.startsWith("failed:")) {
    return "error";
  }
  return "warning";
}

function projectIndexStatusLabel(status: ProjectIndexStatus) {
  if (status.state === "ready") {
    return `${status.remlFileCount} files / ${status.symbolCount} symbols / ${status.durationMs}ms`;
  }
  return status.state;
}

function runConfigurationHealthStatus(
  rootPath: string | null,
  status: string,
): WorkspaceHealthItem["status"] {
  if (!rootPath) {
    return "pending";
  }
  if (status.includes("invalid") || status.includes("不正") || status.includes("失敗")) {
    return "error";
  }
  if (
    status.includes("running") ||
    status.includes("debugging") ||
    status.includes("実行中") ||
    status.includes("デバッグ中")
  ) {
    return "pending";
  }
  if (status.includes("未作成") || status.includes("has not been created") || status.includes("未選択")) {
    return "warning";
  }
  return "ok";
}

function countResourceWarnings(
  snapshot: ResourceSnapshot,
  settings: RemlIDEUserSettings,
) {
  if (!settings.resourceMonitor.enabled) {
    return 0;
  }
  const memoryWarningBytes = settings.resourceMonitor.warningMemoryMb * 1024 * 1024;
  return snapshot.samples.filter((sample) => {
    const highCpu =
      sample.cpuPercent != null &&
      sample.cpuPercent >= settings.resourceMonitor.warningCpuPercent;
    const highMemory =
      sample.memoryBytes != null &&
      sample.memoryBytes >= memoryWarningBytes;
    return highCpu || highMemory;
  }).length;
}

function formatDebuggeeResourceLabel(snapshot: ResourceSnapshot, sessionId?: string) {
  const sample = snapshot.samples.find((item) =>
    item.role === "debuggee" && (!sessionId || item.runId === sessionId),
  );
  if (sample) {
    return [
      `PID ${sample.pid}`,
      `CPU ${formatResourceCpu(sample.cpuPercent)}`,
      `MEM ${formatResourceBytes(sample.memoryBytes)}`,
      sample.peakMemoryBytes != null ? `Peak ${formatResourceBytes(sample.peakMemoryBytes)}` : null,
    ].filter(Boolean).join(" / ");
  }
  const summary = [...snapshot.summaries].reverse().find((item) =>
    item.role === "debuggee" && (!sessionId || item.runId === sessionId),
  );
  if (!summary) {
    return null;
  }
  return [
    `last PID ${summary.pid}`,
    `Max ${formatResourceCpu(summary.maxCpuPercent)}`,
    `Peak ${formatResourceBytes(summary.peakMemoryBytes)}`,
  ].join(" / ");
}

function formatResourceCpu(value: number | null) {
  return value == null ? "-" : `${value.toFixed(value >= 10 ? 0 : 1)}%`;
}

function formatResourceBytes(value: number | null) {
  if (value == null) {
    return "-";
  }
  const mib = value / (1024 * 1024);
  if (mib < 1024) {
    return `${mib.toFixed(mib >= 100 ? 0 : 1)}MiB`;
  }
  return `${(mib / 1024).toFixed(1)}GiB`;
}

function gitHealthStatus(
  rootPath: string | null,
  result: GitStatusResult | null,
  statusText: string,
): WorkspaceHealthItem["status"] {
  if (!rootPath) {
    return "pending";
  }
  if (result?.isRepository) {
    return "ok";
  }
  if (statusText.includes("ではありません") || statusText.toLowerCase().includes("not")) {
    return "warning";
  }
  return "pending";
}

function gitHealthDetail(
  rootPath: string | null,
  result: GitStatusResult | null,
  statusText: string,
  labels: WorkspaceHealthLabels,
) {
  if (!rootPath) {
    return labels.gitNoWorkspace;
  }
  if (result?.isRepository) {
    const branch = result.branch ? `${result.branch} / ` : "";
    return `${branch}${result.entries.length > 0 ? labels.gitChanges(result.entries.length) : labels.gitClean}`;
  }
  return statusText;
}

function leftSidebarTitle(
  tab: LeftSidebarTab,
  labels: {
    sidebar: SidebarLabels;
    search: SearchPanelLabels;
    sourceControl: SourceControlPanelLabels;
  },
) {
  switch (tab) {
    case "sourceControl":
      return labels.sourceControl.title;
    case "search":
      return labels.search.title;
    case "explorer":
    default:
      return labels.sidebar.explorer;
  }
}

function rightSidebarTitle(tab: RightSidebarTab, labels: SidebarLabels, projectLabels: ProjectInspectorLabels) {
  switch (tab) {
    case "debug":
      return labels.debug;
    case "project":
      return projectLabels.title;
    case "info":
    default:
      return labels.info;
  }
}

type SidebarPanelHeaderMenuItem = {
  label: string;
  checked: boolean;
  disabled?: boolean;
};

function SidebarPanelHeader({
  title,
  menuAriaLabel,
  menuItems,
}: {
  title: string;
  menuAriaLabel?: string;
  menuItems?: SidebarPanelHeaderMenuItem[];
}) {
  const [open, setOpen] = useState(false);
  const headerRef = useRef<HTMLDivElement | null>(null);
  const hasMenu = Boolean(menuAriaLabel && menuItems?.length);

  useEffect(() => {
    if (!open) {
      return;
    }
    const close = (event: PointerEvent) => {
      const target = event.target instanceof Node ? event.target : null;
      if (target && headerRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    };
    const closeOnEscape = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpen(false);
      }
    };
    const closeOnBlur = () => setOpen(false);
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", closeOnEscape);
    window.addEventListener("blur", closeOnBlur);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", closeOnEscape);
      window.removeEventListener("blur", closeOnBlur);
    };
  }, [open]);

  useEffect(() => {
    if (!hasMenu) {
      setOpen(false);
    }
  }, [hasMenu]);

  return (
    <div className="sidebar-panel-header" ref={headerRef}>
      <h2>{title}</h2>
      {hasMenu ? (
        <>
          <button
            type="button"
            className="icon-button sidebar-panel-header__menu-button"
            title={menuAriaLabel}
            aria-label={menuAriaLabel}
            aria-haspopup="menu"
            aria-expanded={open}
            onClick={() => setOpen((current) => !current)}
          >
            <Ellipsis size={15} strokeWidth={2} />
          </button>
          {open ? (
            <div className="sidebar-panel-header__menu" role="menu">
              {menuItems?.map((item) => (
                <button
                  key={item.label}
                  type="button"
                  role="menuitemcheckbox"
                  aria-checked={item.checked}
                  className="sidebar-panel-header__menu-item"
                  disabled={item.disabled}
                >
                  {item.checked ? <Check size={13} strokeWidth={2} aria-hidden="true" /> : <span />}
                  <span>{item.label}</span>
                </button>
              ))}
            </div>
          ) : null}
        </>
      ) : (
        <span aria-hidden="true" />
      )}
    </div>
  );
}

function LeftSidebarTabs({
  activeTab,
  searchBadge,
  sourceControlBadge,
  labels,
  onClose,
  onSelectTab,
}: {
  activeTab: LeftSidebarTab;
  searchBadge?: number;
  sourceControlBadge?: number;
  labels: SidebarLabels;
  onClose: () => void;
  onSelectTab: (tab: LeftSidebarTab) => void;
}) {
  return (
    <div className="left-sidebar-tabs" role="tablist" aria-label={labels.leftTabList}>
      <div className="left-sidebar-tabs__actions" aria-label={labels.leftActions}>
        <button
          type="button"
          className="left-sidebar-tabs__action"
          onClick={onClose}
          aria-label={labels.closeLeft}
          title={labels.closeLeft}
        >
          <PanelLeftClose size={16} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>
      <button
        type="button"
        className={`left-sidebar-tabs__tab${
          activeTab === "explorer" ? " left-sidebar-tabs__tab--active" : ""
        }`}
        role="tab"
        aria-selected={activeTab === "explorer"}
        aria-label={labels.explorer}
        title={labels.explorer}
        onClick={() => onSelectTab("explorer")}
      >
        <FolderTree size={16} strokeWidth={2} aria-hidden="true" />
      </button>
      <button
        type="button"
        className={`left-sidebar-tabs__tab${
          activeTab === "sourceControl" ? " left-sidebar-tabs__tab--active" : ""
        }`}
        role="tab"
        aria-selected={activeTab === "sourceControl"}
        aria-label={labels.sourceControl}
        title={labels.sourceControl}
        onClick={() => onSelectTab("sourceControl")}
      >
        <GitBranch size={16} strokeWidth={2} aria-hidden="true" />
        {sourceControlBadge ? (
          <span className="left-sidebar-tabs__badge">{sourceControlBadge}</span>
        ) : null}
      </button>
      <button
        type="button"
        className={`left-sidebar-tabs__tab${
          activeTab === "search" ? " left-sidebar-tabs__tab--active" : ""
        }`}
        role="tab"
        aria-selected={activeTab === "search"}
        aria-label={labels.search}
        title={labels.search}
        onClick={() => onSelectTab("search")}
      >
        <SearchIcon size={16} strokeWidth={2} aria-hidden="true" />
        {searchBadge ? (
          <span className="left-sidebar-tabs__badge">{searchBadge}</span>
        ) : null}
      </button>
    </div>
  );
}

function RightSidebarTabs({
  activeTab,
  debugActive,
  labels,
  onSelectTab,
  onOpenSettings,
  onClose,
}: {
  activeTab: RightSidebarTab;
  debugActive?: boolean;
  labels: SidebarLabels;
  onSelectTab: (tab: RightSidebarTab) => void;
  onOpenSettings: () => void;
  onClose: () => void;
}) {
  return (
    <div className="right-sidebar-tabs" role="tablist" aria-label={labels.rightTabList}>
      <button
        type="button"
        className={`right-sidebar-tabs__tab${
          activeTab === "debug" ? " right-sidebar-tabs__tab--active" : ""
        }`}
        role="tab"
        aria-selected={activeTab === "debug"}
        aria-label={labels.debug}
        title={labels.debug}
        onClick={() => onSelectTab("debug")}
      >
        <Bug size={16} strokeWidth={2} aria-hidden="true" />
        {debugActive ? <span className="right-sidebar-tabs__run-dot" /> : null}
      </button>
      <button
        type="button"
        className={`right-sidebar-tabs__tab${
          activeTab === "project" ? " right-sidebar-tabs__tab--active" : ""
        }`}
        role="tab"
        aria-selected={activeTab === "project"}
        aria-label={labels.project}
        title={labels.project}
        onClick={() => onSelectTab("project")}
      >
        <SquareChartGantt size={16} strokeWidth={2} aria-hidden="true" />
      </button>
      <button
        type="button"
        className={`right-sidebar-tabs__tab${
          activeTab === "info" ? " right-sidebar-tabs__tab--active" : ""
        }`}
        role="tab"
        aria-selected={activeTab === "info"}
        aria-label={labels.info}
        title={labels.info}
        onClick={() => onSelectTab("info")}
      >
        <Info size={16} strokeWidth={2} aria-hidden="true" />
      </button>
      <div className="right-sidebar-tabs__actions" aria-label={labels.rightActions}>
        <button
          type="button"
          className="right-sidebar-tabs__action"
          onClick={onOpenSettings}
          aria-label={labels.settings}
          title={labels.settings}
        >
          <Settings size={16} strokeWidth={2} aria-hidden="true" />
        </button>
        <button
          type="button"
          className="right-sidebar-tabs__action"
          onClick={onClose}
          aria-label={labels.closeRight}
          title={labels.closeRight}
        >
          <PanelRightClose size={16} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

function ExplorerTreeView({
  nodes,
  rootPath,
  activePath,
  onOpenFile,
  onOpenFilePinned,
  onOpenFileBeside,
  onCreateFile,
  onCreateDirectory,
  onDeleteEntry,
  onRenameEntry,
  onConfirmDestructive,
  onRequestTextInput,
  onRefresh,
  onLoadChildren,
  gitStatusForPath,
  diagnosticsSummaryForPath,
}: {
  nodes: WorkspaceTreeNode[];
  rootPath: string;
  activePath: string | null;
  onOpenFile: (path: string) => void;
  onOpenFilePinned: (path: string) => void;
  onOpenFileBeside: (path: string) => void;
  onCreateFile: (parentPath: string, name: string) => Promise<void>;
  onCreateDirectory: (parentPath: string, name: string) => Promise<void>;
  onDeleteEntry: (targetPath: string, isDir: boolean) => Promise<void>;
  onRenameEntry: (targetPath: string, isDir: boolean, nextName: string) => Promise<void>;
  onConfirmDestructive: (title: string, detail?: string) => Promise<boolean>;
  onRequestTextInput: (state: TextInputDialogState) => Promise<string | null>;
  onRefresh: () => void;
  onLoadChildren: (path: string) => Promise<WorkspaceTreeNode[]>;
  gitStatusForPath: (path: string) => string | null;
  diagnosticsSummaryForPath: (path: string) => DiagnosticsSummary;
}) {
  const labels = EXPLORER_CONTEXT_LABELS[uiLocale()];
  const [lazyChildren, setLazyChildren] = useState<Map<string, WorkspaceTreeNode[]>>(new Map());
  const [lazyLoadedPaths, setLazyLoadedPaths] = useState<Set<string>>(new Set());
  const [loadingPaths, setLoadingPaths] = useState<Set<string>>(new Set());
  const rootNode = useMemo<ExplorerTreeItem>(
    () => ({
      name: basename(rootPath),
      path: rootPath,
      isDir: true,
      children: nodes.map((node) =>
        toExplorerTreeItem(node, rootPath, lazyChildren, lazyLoadedPaths),
      ),
    }),
    [lazyChildren, lazyLoadedPaths, nodes, rootPath],
  );
  const [expandedPaths, setExpandedPaths] = useState<Set<string>>(
    () => createInitialExpandedPaths(rootNode, activePath),
  );
  const [focusedPath, setFocusedPath] = useState<string>(activePath ?? rootPath);
  const [contextMenu, setContextMenu] = useState<{
    nodePath: string;
    x: number;
    y: number;
  } | null>(null);

  useEffect(() => {
    setExpandedPaths((current) => {
      const next = new Set(current);
      for (const path of createInitialExpandedPaths(rootNode, activePath)) {
        next.add(path);
      }
      return next;
    });
  }, [activePath, rootNode]);

  useEffect(() => {
    if (activePath) {
      setFocusedPath(activePath);
      return;
    }
    setFocusedPath((current) => current || rootPath);
  }, [activePath, rootPath]);

  const flatNodes = useMemo(
    () => flattenVisibleExplorerTree(rootNode, expandedPaths),
    [expandedPaths, rootNode],
  );

  const focusedIndex = useMemo(
    () => Math.max(0, flatNodes.findIndex((node) => node.path === focusedPath)),
    [flatNodes, focusedPath],
  );
  const contextNode = useMemo(
    () => (contextMenu ? flatNodes.find((node) => node.path === contextMenu.nodePath) ?? null : null),
    [contextMenu, flatNodes],
  );

  useEffect(() => {
    if (!contextMenu) {
      return;
    }

    const close = () => setContextMenu(null);
    window.addEventListener("pointerdown", close);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  }, [contextMenu]);

  const setExpanded = (path: string, expanded: boolean) => {
    setExpandedPaths((current) => {
      const next = new Set(current);
      if (expanded) {
        next.add(path);
      } else {
        next.delete(path);
      }
      return next;
    });
  };

  const ensureChildrenLoaded = async (node: FlatExplorerTreeItem) => {
    if (!node.isDir || lazyLoadedPaths.has(node.path) || loadingPaths.has(node.path)) {
      return;
    }
    setLoadingPaths((current) => new Set(current).add(node.path));
    try {
      const children = await onLoadChildren(node.path);
      setLazyChildren((current) => {
        const next = new Map(current);
        next.set(node.path, children);
        return next;
      });
      setLazyLoadedPaths((current) => new Set(current).add(node.path));
    } finally {
      setLoadingPaths((current) => {
        const next = new Set(current);
        next.delete(node.path);
        return next;
      });
    }
  };

  const focusNodeAt = (index: number) => {
    const node = flatNodes[index];
    if (!node) {
      return;
    }
    setFocusedPath(node.path);
  };

  const handleTreeKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const current = flatNodes[focusedIndex];
    if (!current) {
      return;
    }

    switch (event.key) {
      case "ArrowDown":
        focusNodeAt(Math.min(flatNodes.length - 1, focusedIndex + 1));
        event.preventDefault();
        break;
      case "ArrowUp":
        focusNodeAt(Math.max(0, focusedIndex - 1));
        event.preventDefault();
        break;
      case "ArrowRight":
        if (current.isDir) {
          if (!expandedPaths.has(current.path) && current.children.length > 0) {
            setExpanded(current.path, true);
            void ensureChildrenLoaded(current);
          } else {
            focusNodeAt(Math.min(flatNodes.length - 1, focusedIndex + 1));
          }
        }
        event.preventDefault();
        break;
      case "ArrowLeft":
        if (current.isDir && expandedPaths.has(current.path)) {
          setExpanded(current.path, false);
        } else if (current.parentPath) {
          const parentIndex = flatNodes.findIndex((node) => node.path === current.parentPath);
          if (parentIndex >= 0) {
            focusNodeAt(parentIndex);
          }
        }
        event.preventDefault();
        break;
      case "Enter":
      case " ":
        if (current.isDir) {
          setExpanded(current.path, !expandedPaths.has(current.path));
        } else {
          onOpenFile(current.path);
        }
        event.preventDefault();
        break;
      case "ContextMenu":
        setContextMenu({ nodePath: current.path, x: 24, y: 96 });
        event.preventDefault();
        break;
      default:
        break;
    }
  };

  return (
    <div
      className="explorer-tree"
      role="tree"
      aria-label="Workspace files"
      tabIndex={0}
      onKeyDown={handleTreeKeyDown}
    >
      <ul className="explorer-tree__list">
        {flatNodes.map((node) => {
          const isExpanded = node.isDir && expandedPaths.has(node.path);
          const isActive = !node.isDir && activePath === node.path;
          const isFocused = node.path === focusedPath;

          const toggle = () => {
            if (!node.isDir) {
              onOpenFile(node.path);
              return;
            }

            setExpandedPaths((current) => {
              const next = new Set(current);
            if (next.has(node.path)) {
              next.delete(node.path);
            } else {
              next.add(node.path);
              void ensureChildrenLoaded(node);
            }
            return next;
          });
        };

          const isLoading = loadingPaths.has(node.path);
          const diagnosticsSummary = diagnosticsSummaryForPath(node.path);
          const hasChildren =
            node.children.length > 0 || (node.isDir && !lazyLoadedPaths.has(node.path));

          return (
            <li
              key={node.path}
              className="explorer-tree__item"
              role="treeitem"
              aria-expanded={node.isDir ? isExpanded : undefined}
            >
              <button
                type="button"
                className={[
                  "explorer-tree__row",
                  node.isDir ? "explorer-tree__row--dir" : "",
                  isActive ? "explorer-tree__row--active" : "",
                  isFocused ? "explorer-tree__row--focused" : "",
                ]
                  .filter(Boolean)
                  .join(" ")}
                style={{ paddingLeft: `${4 + node.depth * 12}px` }}
                tabIndex={isFocused ? 0 : -1}
                onFocus={() => setFocusedPath(node.path)}
                onClick={toggle}
                onDoubleClick={() => {
                  if (!node.isDir) {
                    onOpenFilePinned(node.path);
                  }
                }}
                onContextMenu={(event) => {
                  event.preventDefault();
                  setFocusedPath(node.path);
                  setContextMenu({
                    nodePath: node.path,
                    x: event.clientX,
                    y: event.clientY,
                  });
                }}
              >
                <span className="explorer-tree__chevron" aria-hidden="true">
                  {node.isDir ? (
                    hasChildren ? (
                      isExpanded ? (
                        <ChevronDown size={14} strokeWidth={2} />
                      ) : (
                        <ChevronRight size={14} strokeWidth={2} />
                      )
                    ) : (
                      <span className="explorer-tree__chevron-spacer" />
                    )
                  ) : (
                    <span className="explorer-tree__chevron-spacer" />
                  )}
                </span>
                <span className="explorer-tree__icon" aria-hidden="true">
                  {node.isDir ? (
                    isExpanded ? (
                      <FolderOpen size={14} strokeWidth={2} />
                    ) : (
                      <Folder size={14} strokeWidth={2} />
                    )
                  ) : (
                    <FileCode2 size={14} strokeWidth={2} />
                  )}
                </span>
                <span className="explorer-tree__label">
                  {node.name}
                  {isLoading ? " loading" : ""}
                </span>
                {gitStatusForPath(node.path) ? (
                  <span
                    className={`git-decoration${
                      gitStatusForPath(node.path) === "C" ? " git-decoration--conflict" : ""
                    }`}
                  >
                    {gitStatusForPath(node.path)}
                  </span>
                ) : null}
                {diagnosticsSummary.errors > 0 ? (
                  <span className="diagnostic-decoration diagnostic-decoration--error">
                    {diagnosticsSummary.errors}
                  </span>
                ) : null}
                {diagnosticsSummary.errors === 0 && diagnosticsSummary.warnings > 0 ? (
                  <span className="diagnostic-decoration diagnostic-decoration--warning">
                    {diagnosticsSummary.warnings}
                  </span>
                ) : null}
                {diagnosticsSummary.stale > 0 ? (
                  <span className="diagnostic-decoration diagnostic-decoration--stale">stale</span>
                ) : null}
              </button>
            </li>
          );
        })}
      </ul>
      {contextMenu && contextNode ? (
        <div
          className="explorer-tree__context-menu"
          style={{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }}
          role="menu"
          onPointerDown={(event) => event.stopPropagation()}
        >
          {contextNode.isDir ? (
            <>
              <button
                type="button"
                className="explorer-tree__context-item"
                onClick={async () => {
                  const name = await onRequestTextInput({
                    title: labels.newFile,
                    initialValue: "new.reml",
                    placeholder: labels.fileName,
                    confirmLabel: labels.create,
                  });
                  if (!name) {
                    setContextMenu(null);
                    return;
                  }
                  void onCreateFile(contextNode.path, name).finally(() => setContextMenu(null));
                }}
              >
                <FilePlus2 size={14} strokeWidth={2} />
                <span>{labels.newFile}</span>
              </button>
              <button
                type="button"
                className="explorer-tree__context-item"
                onClick={async () => {
                  const name = await onRequestTextInput({
                    title: labels.newFolder,
                    initialValue: "new-folder",
                    placeholder: labels.folderName,
                    confirmLabel: labels.create,
                  });
                  if (!name) {
                    setContextMenu(null);
                    return;
                  }
                  void onCreateDirectory(contextNode.path, name).finally(() =>
                    setContextMenu(null),
                  );
                }}
              >
                <FolderPlus size={14} strokeWidth={2} />
                <span>{labels.newFolder}</span>
              </button>
            </>
          ) : (
            <button
              type="button"
              className="explorer-tree__context-item"
              onClick={async () => {
                const name = await onRequestTextInput({
                  title: labels.newFileNearby,
                  initialValue: "new.reml",
                  placeholder: labels.fileName,
                  confirmLabel: labels.create,
                });
                if (!name) {
                  setContextMenu(null);
                  return;
                }
                void onCreateFile(dirname(contextNode.path, rootPath), name).finally(() =>
                  setContextMenu(null),
                );
              }}
            >
              <FilePlus2 size={14} strokeWidth={2} />
              <span>{labels.newFileNearby}</span>
            </button>
          )}
          {contextNode.isDir ? (
            <button
              type="button"
              className="explorer-tree__context-item"
              onClick={() => {
                setExpanded(contextNode.path, !expandedPaths.has(contextNode.path));
                setContextMenu(null);
              }}
            >
              <FolderOpen size={14} strokeWidth={2} />
              <span>{expandedPaths.has(contextNode.path) ? labels.collapse : labels.expand}</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                className="explorer-tree__context-item"
                onClick={() => {
                  onOpenFile(contextNode.path);
                  setContextMenu(null);
                }}
              >
                <FileCode2 size={14} strokeWidth={2} />
                <span>{labels.openFile}</span>
              </button>
              <button
                type="button"
                className="explorer-tree__context-item"
                onClick={() => {
                  onOpenFileBeside(contextNode.path);
                  setContextMenu(null);
                }}
              >
                <Columns2 size={14} strokeWidth={2} />
                <span>{labels.openBeside}</span>
              </button>
            </>
          )}
          {contextNode.path !== rootPath ? (
            <button
              type="button"
              className="explorer-tree__context-item"
              onClick={async () => {
                const name = await onRequestTextInput({
                  title: labels.renameEntry,
                  initialValue: contextNode.name,
                  placeholder: labels.newName,
                  confirmLabel: labels.rename,
                });
                if (!name || name === contextNode.name) {
                  setContextMenu(null);
                  return;
                }
                void onRenameEntry(contextNode.path, contextNode.isDir, name).finally(() =>
                  setContextMenu(null),
                );
              }}
            >
              <Pencil size={14} strokeWidth={2} />
              <span>{labels.rename}</span>
            </button>
          ) : null}
          <button
            type="button"
            className="explorer-tree__context-item"
            onClick={() => {
              void navigator.clipboard.writeText(contextNode.path).finally(() => {
                setContextMenu(null);
              });
            }}
          >
            <Copy size={14} strokeWidth={2} />
            <span>{labels.copyPath}</span>
          </button>
          <button
            type="button"
            className="explorer-tree__context-item"
            onClick={() => {
              onRefresh();
              setContextMenu(null);
            }}
          >
            <RefreshCw size={14} strokeWidth={2} />
            <span>{labels.refresh}</span>
          </button>
          {contextNode.path !== rootPath ? (
            <button
              type="button"
              className="explorer-tree__context-item explorer-tree__context-item--danger"
              onClick={async () => {
                const confirmed = await onConfirmDestructive(
                  contextNode.isDir
                    ? contextLabel(labels, "deleteDirectoryConfirm", { name: contextNode.name })
                    : contextLabel(labels, "deleteFileConfirm", { name: contextNode.name }),
                  labels.deleteCannotUndo,
                );
                if (!confirmed) {
                  setContextMenu(null);
                  return;
                }
                void onDeleteEntry(contextNode.path, contextNode.isDir).finally(() =>
                  setContextMenu(null),
                );
              }}
            >
              <Trash2 size={14} strokeWidth={2} />
              <span>{labels.delete}</span>
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

type ExplorerTreeItem = {
  name: string;
  path: string;
  isDir: boolean;
  children: ExplorerTreeItem[];
  depth?: number;
};

type FlatExplorerTreeItem = ExplorerTreeItem & {
  depth: number;
  parentPath: string | null;
};

function toExplorerTreeItem(
  node: WorkspaceTreeNode,
  rootPath: string,
  lazyChildren: Map<string, WorkspaceTreeNode[]> = new Map(),
  lazyLoadedPaths: Set<string> = new Set(),
): ExplorerTreeItem {
  const absolutePath = resolveWorkspaceNodePath(rootPath, node.path);
  const children =
    lazyChildren.get(absolutePath) ??
    (lazyLoadedPaths.has(absolutePath) ? [] : node.children);
  return {
    name: node.name,
    path: absolutePath,
    isDir: node.isDir,
    children: children.map((child) =>
      toExplorerTreeItem(child, rootPath, lazyChildren, lazyLoadedPaths),
    ),
  };
}

function createInitialExpandedPaths(rootNode: ExplorerTreeItem, activePath: string | null) {
  const expanded = new Set<string>([rootNode.path]);
  for (const path of collectAncestorPaths(activePath, rootNode.path)) {
    expanded.add(path);
  }
  return expanded;
}

function collectAncestorPaths(path: string | null, rootPath: string) {
  if (!path || !path.startsWith(rootPath)) {
    return [];
  }

  const relative = path.slice(rootPath.length).replace(/^\/+/, "");
  if (!relative) {
    return [rootPath];
  }

  const segments = relative.split("/");
  const ancestors = [rootPath];
  let current = rootPath.replace(/\/+$/, "");
  for (const segment of segments.slice(0, -1)) {
    current = `${current}/${segment}`;
    ancestors.push(current);
  }
  return ancestors;
}

function flattenVisibleExplorerTree(
  rootNode: ExplorerTreeItem,
  expandedPaths: Set<string>,
) {
  const result: FlatExplorerTreeItem[] = [];

  const visit = (node: ExplorerTreeItem, depth: number, parentPath: string | null) => {
    result.push({ ...node, depth, parentPath });
    if (!node.isDir || !expandedPaths.has(node.path)) {
      return;
    }
    for (const child of node.children) {
      visit(child, depth + 1, node.path);
    }
  };

  visit(rootNode, 0, null);
  return result;
}

function resolveWorkspaceNodePath(rootPath: string, nodePath: string) {
  if (!nodePath) {
    return rootPath;
  }
  return `${rootPath.replace(/\/+$/, "")}/${nodePath.replace(/^\/+/, "")}`;
}

function basename(path: string) {
  const normalized = path.replace(/\/+$/, "");
  const parts = normalized.split("/");
  return parts[parts.length - 1] || normalized;
}

function dirname(path: string, rootPath: string) {
  if (path === rootPath) {
    return rootPath;
  }
  const normalized = path.replace(/\/+$/, "");
  const index = normalized.lastIndexOf("/");
  if (index <= 0) {
    return rootPath;
  }
  return normalized.slice(0, index);
}

function severityLabel(severity?: number | null) {
  switch (severity) {
    case 1:
      return "Error";
    case 2:
      return "Warning";
    case 3:
      return "Info";
    case 4:
      return "Hint";
    default:
      return "Diagnostic";
  }
}

function isTaskEventPayload(value: unknown): value is TaskEventPayload {
  if (!value || typeof value !== "object") {
    return false;
  }
  const candidate = value as Partial<TaskEventPayload>;
  return (
    typeof candidate.taskId === "string" &&
    typeof candidate.taskKind === "string" &&
    typeof candidate.outputChannel === "string" &&
    typeof candidate.streamChannel === "string" &&
    typeof candidate.phase === "string" &&
    typeof candidate.line === "string" &&
    typeof candidate.timestampUnixMs === "number"
  );
}

function isCommandId(value: string): value is CommandId {
  return COMMAND_DEFINITIONS.some((definition) => definition.id === value);
}

function commandRequiredCapability(command: CommandId): LspCapabilityToggle | null {
  switch (command) {
    case "navigation.definition":
      return "definition";
    case "navigation.references":
      return "references";
    case "navigation.documentSymbols":
      return "documentSymbols";
    case "navigation.workspaceSymbols":
      return "workspaceSymbols";
    case "language.rename":
      return "rename";
    case "lsp.restart":
      return null;
    default:
      return null;
  }
}

function registerMonacoCommandKeybindings(
  monaco: typeof import("monaco-editor"),
  editor: MonacoEditorApi.IStandaloneCodeEditor,
  commandActions: Record<CommandId, () => void | Promise<void>>,
  keybindingOverrides: Record<string, string | null>,
) {
  for (const definition of COMMAND_DEFINITIONS) {
    const keybinding = toMonacoKeybinding(
      monaco,
      effectiveKeybinding(definition, keybindingOverrides),
    );
    if (!keybinding) {
      continue;
    }
    editor.addCommand(keybinding, () => {
      void commandActions[definition.id]();
    });
  }
}

function toMonacoKeybinding(
  monaco: typeof import("monaco-editor"),
  keybinding?: string,
) {
  switch (keybinding) {
    case "Cmd/Ctrl+S":
      return monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS;
    case "Cmd/Ctrl+,":
      return monaco.KeyMod.CtrlCmd | monaco.KeyCode.Comma;
    case "Cmd/Ctrl+O":
      return monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyO;
    case "Cmd/Ctrl+P":
      return monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyP;
    case "Cmd/Ctrl+Shift+P":
      return monaco.KeyMod.CtrlCmd | monaco.KeyMod.Shift | monaco.KeyCode.KeyP;
    case "Cmd/Ctrl+Shift+F":
      return monaco.KeyMod.CtrlCmd | monaco.KeyMod.Shift | monaco.KeyCode.KeyF;
    case "Cmd/Ctrl+Shift+B":
      return monaco.KeyMod.CtrlCmd | monaco.KeyMod.Shift | monaco.KeyCode.KeyB;
    case "Cmd/Ctrl+Enter":
      return monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter;
    case "F12":
      return monaco.KeyCode.F12;
    case "F2":
      return monaco.KeyCode.F2;
    default:
      return null;
  }
}

function matchesKeybinding(event: globalThis.KeyboardEvent, keybinding?: string) {
  if (!keybinding) {
    return false;
  }
  const parts = keybinding.split("+").map((part) => part.trim().toLowerCase());
  const key = parts[parts.length - 1];
  const wantsCtrlCmd = parts.includes("cmd/ctrl") || parts.includes("cmdorctrl");
  const wantsShift = parts.includes("shift");
  const wantsAlt = parts.includes("alt") || parts.includes("option");
  const normalizedEventKey = event.key === "," ? "," : event.key.toLowerCase();
  return (
    (!wantsCtrlCmd || event.metaKey || event.ctrlKey) &&
    event.shiftKey === wantsShift &&
    event.altKey === wantsAlt &&
    normalizedEventKey === key
  );
}

function toMonacoTextEdit(
  monaco: typeof import("monaco-editor"),
  value: unknown,
): MonacoLanguages.TextEdit[] {
  if (!value || typeof value !== "object") {
    return [];
  }
  const edit = value as {
    range?: {
      start?: { line?: number; character?: number };
      end?: { line?: number; character?: number };
    };
    newText?: string;
  };
  const start = edit.range?.start;
  const end = edit.range?.end;
  if (!start || !end || typeof edit.newText !== "string") {
    return [];
  }
  return [
    {
      range: new monaco.Range(
        (start.line ?? 0) + 1,
        (start.character ?? 0) + 1,
        (end.line ?? 0) + 1,
        (end.character ?? 0) + 1,
      ),
      text: edit.newText,
    },
  ];
}

function toMonacoCodeAction(value: unknown): MonacoLanguages.CodeAction | null {
  if (!value || typeof value !== "object") {
    return null;
  }
  const action = value as { title?: string; edit?: unknown };
  if (!action.title) {
    return null;
  }
  return {
    title: action.title,
    diagnostics: [],
    edit: action.edit as MonacoLanguages.WorkspaceEdit | undefined,
  };
}

function deriveImportAliasConflictProblems(tabs: EditorTab[]): ProblemEntry[] {
  return tabs.flatMap((tab) => {
    const seen = new Map<string, { line: number; column: number; text: string }>();
    const problems: ProblemEntry[] = [];
    for (const [lineIndex, line] of tab.content.split(/\r?\n/).entries()) {
      const bindings = importBindingsFromLine(line);
      for (const binding of bindings) {
        if (!binding) {
          continue;
        }
        const column = Math.max(0, line.indexOf(binding));
        const previous = seen.get(binding);
        if (previous) {
          problems.push({
            key: `index-import-alias-conflict-${tab.path}-${binding}-${lineIndex}-${column}`,
            uri: pathToFileUri(tab.path),
            path: tab.path,
            source: "index",
            sourceLabel: "Project Index",
            freshness: "fresh",
            updatedAt: null,
            generation: null,
            kind: "import.alias_conflict",
            diagnosticCode: "import.alias_conflict",
            diagnosticCategory: "import",
            diagnosticSchema: PROJECT_INDEX_DIAGNOSTIC_SCHEMA_ID,
            severity: 2,
            message: `Import alias conflict: ${binding} is already imported`,
            detail: `previous: ${previous.text.trim()}`,
            suggestion: "片方の import alias を変更するか、重複 import を削除してください。",
            range: {
              start: { line: lineIndex, character: column },
              end: { line: lineIndex, character: column + binding.length },
            },
          });
        } else {
          seen.set(binding, { line: lineIndex, column, text: line });
        }
      }
    }
    return problems;
  });
}

async function projectIndexHover(
  monaco: typeof import("monaco-editor"),
  model: MonacoEditorApi.ITextModel,
  position: { lineNumber: number; column: number },
): Promise<MonacoLanguages.Hover | null> {
  const settings = useSettingsStore.getState().effectiveSettings;
  const root = useWorkspaceStore.getState().rootPath;
  const word = model.getWordAtPosition(position);
  if (!root || !settings.projectIndex.enabled || !word?.word) {
    return null;
  }
  try {
    const result = await projectIndexSearchSymbols(
      word.word,
      Math.min(settings.projectIndex.maxWorkspaceSymbols, 20),
    );
    const symbol = bestProjectIndexHoverSymbol(result.symbols, model.uri.fsPath, word.word);
    if (!symbol) {
      return null;
    }
    return {
      range: new monaco.Range(
        position.lineNumber,
        word.startColumn,
        position.lineNumber,
        word.endColumn,
      ),
      contents: [{ value: projectIndexHoverMarkdown(symbol, root) }],
    };
  } catch {
    return null;
  }
}

function bestProjectIndexHoverSymbol(
  symbols: ProjectIndexedSymbol[],
  currentPath: string,
  word: string,
) {
  const exact = symbols.filter((symbol) => symbol.name === word);
  return (
    exact.find((symbol) => symbol.path === currentPath) ??
    exact.find((symbol) => currentPath.endsWith(symbol.path)) ??
    exact[0] ??
    null
  );
}

function projectIndexHoverMarkdown(symbol: ProjectIndexedSymbol, rootPath: string) {
  const doc = projectIndexHoverData(symbol, rootPath);
  return [
    "---",
    `**Project Index** \`${doc.name}\``,
    "",
    `- namespace: \`${doc.namespace}\``,
    `- kind: \`${doc.kind}\``,
    `- qualified: \`${doc.qualifiedName}\``,
    `- location: \`${doc.path}:${doc.line}:${doc.column}\``,
    doc.containerName ? `- container: \`${doc.containerName}\`` : "",
    doc.docTarget ? `- docs: \`${doc.docTarget}\`` : "",
    doc.specTarget ? `- spec: \`${doc.specTarget}\`` : "",
  ].filter(Boolean).join("\n");
}

function projectIndexHoverData(symbol: ProjectIndexedSymbol, rootPath: string) {
  return {
    name: symbol.name,
    namespace: symbol.namespace || "unknown",
    kind: symbol.kind || "unknown",
    qualifiedName: symbol.qualifiedName || symbol.name,
    path: resolveWorkspacePath(rootPath, symbol.path),
    line: symbol.line,
    column: symbol.column,
    containerName: symbol.containerName ?? null,
    typeSummary: null,
    effectSummary: null,
    docTarget: stdlibDocTarget(symbol, rootPath),
    specTarget: specTargetForSymbol(symbol, rootPath),
  };
}

function stdlibDocTarget(symbol: ProjectIndexedSymbol, rootPath: string) {
  const target = stdlibSpecTarget(symbol.qualifiedName);
  if (!target) {
    return null;
  }
  return markdownFileLink(target.label, rootPath, target.path);
}

function specTargetForSymbol(symbol: ProjectIndexedSymbol, rootPath: string) {
  const target = namespaceSpecTarget(symbol.namespace || symbol.kind);
  if (!target) {
    return null;
  }
  return markdownFileLink(target.label, rootPath, target.path);
}

function markdownFileLink(label: string, rootPath: string, relativePath: string) {
  return `[${label}](${pathToFileUri(resolveWorkspacePath(rootPath, relativePath))})`;
}

function pathToFileUri(path: string) {
  return `file://${path.split("/").map(encodeURIComponent).join("/")}`;
}

function wordAtTextPosition(content: string, lineNumber: number, column: number) {
  const line = content.split(/\r?\n/)[Math.max(0, lineNumber - 1)] ?? "";
  const index = Math.max(0, Math.min(line.length, column - 1));
  const isWord = (char: string) => /[A-Za-z0-9_]/.test(char);
  let start = index;
  if (!isWord(line[start] ?? "") && start > 0 && isWord(line[start - 1] ?? "")) {
    start -= 1;
  }
  while (start > 0 && isWord(line[start - 1] ?? "")) {
    start -= 1;
  }
  let end = index;
  while (end < line.length && isWord(line[end] ?? "")) {
    end += 1;
  }
  return line.slice(start, end) || null;
}

async function projectIndexCodeActions(
  monaco: typeof import("monaco-editor"),
  model: MonacoEditorApi.ITextModel,
  range: { startLineNumber: number; startColumn: number },
): Promise<MonacoLanguages.CodeAction[]> {
  const settings = useSettingsStore.getState().effectiveSettings;
  const root = useWorkspaceStore.getState().rootPath;
  if (!root || !settings.projectIndex.enabled) {
    return [];
  }
  const content = model.getValue();
  const actions: MonacoLanguages.CodeAction[] = [];
  const organizeImports = organizeImportsCodeAction(monaco, model, content);
  if (organizeImports) {
    actions.push(organizeImports);
  }

  const wordAtCursor =
    model.getWordAtPosition({
      lineNumber: range.startLineNumber,
      column: range.startColumn,
    })?.word ?? "";
  const word = wordAtCursor.trim();
  if (!word) {
    return actions;
  }
  actions.push(...importAliasConflictCodeActions(monaco, model, content, word, range.startLineNumber));

  try {
    const result = await projectIndexSearchSymbols(
      word,
      Math.min(settings.projectIndex.maxWorkspaceSymbols, 40),
    );
    actions.push(...addMissingImportCodeActions(monaco, model, content, word, result.symbols));
  } catch {
    return actions;
  }
  return actions;
}

function importAliasConflictCodeActions(
  monaco: typeof import("monaco-editor"),
  model: MonacoEditorApi.ITextModel,
  content: string,
  word: string,
  lineNumber: number,
): MonacoLanguages.CodeAction[] {
  const items = importAliasConflictPreviewItems(model.uri.fsPath, content, word, lineNumber - 1);
  return items.map((item) => ({
    title: item.title,
    kind: "quickfix",
    diagnostics: [],
    edit: toMonacoWorkspaceEdit(monaco, item.workspaceEdits),
  }));
}

function importAliasConflictPreviewItems(
  path: string,
  content: string,
  word: string,
  lineIndex: number,
): CodeActionPreviewItem[] {
  const occurrences = importBindingOccurrences(content, word) as Array<{
    line: string;
    index: number;
    bindings: string[];
    column: number;
  }>;
  if (occurrences.length < 2) {
    return [];
  }
  const current = occurrences.find((occurrence) => occurrence.index === lineIndex);
  if (!current) {
    return [];
  }

  const uri = pathToFileUri(path);
  const actions: CodeActionPreviewItem[] = [];
  const duplicate = current.index === occurrences[0].index ? occurrences[1] : current;
  if (duplicate) {
    const lines = content.split(/\r?\n/);
    const deleteRange =
      duplicate.index + 1 < lines.length
        ? {
            start: { line: duplicate.index, character: 0 },
            end: { line: duplicate.index + 1, character: 0 },
          }
        : {
            start: { line: duplicate.index, character: 0 },
            end: { line: duplicate.index, character: lines[duplicate.index]?.length ?? 0 },
          };
    actions.push({
      title: `Remove conflicting import: ${duplicate.line.trim()}`,
      actionKind: "quickfix",
      sourcePath: path,
      action: null,
      workspaceEdits: [
        {
          uri,
          path,
          edits: [{
          range: deleteRange,
          newText: "",
          }],
        },
      ],
      command: null,
    });
  }

  const nextAlias = nextImportAlias(content, word);
  const renamedLine = renameImportBindingInLine(current.line, word, nextAlias);
  if (renamedLine && renamedLine !== current.line) {
    actions.push({
      title: `Rename import alias to ${nextAlias}`,
      actionKind: "quickfix",
      sourcePath: path,
      action: null,
      workspaceEdits: [
        {
          uri,
          path,
          edits: [{
          range: {
            start: { line: current.index, character: 0 },
            end: { line: current.index, character: current.line.length },
          },
          newText: renamedLine,
          }],
        },
      ],
      command: null,
    });
  }

  return actions;
}

function addMissingImportCodeActions(
  monaco: typeof import("monaco-editor"),
  model: MonacoEditorApi.ITextModel,
  content: string,
  word: string,
  symbols: ProjectIndexedSymbol[],
): MonacoLanguages.CodeAction[] {
  const insertLine = importInsertLine(content);
  const seen = new Set<string>();
  const actions: MonacoLanguages.CodeAction[] = [];
  for (const symbol of symbols) {
    if (symbol.namespace !== "import" || symbol.name !== word || actions.length >= 5) {
      continue;
    }
    const line = importLineForSymbol(symbol);
    if (!line || seen.has(line) || hasImportLine(content, line)) {
      continue;
    }
    seen.add(line);
    const conflicts = importBindingConflicts(content, word, line);
    if (conflicts.length > 0) {
      actions.push({
          title: `Import alias conflict: ${word} is already imported`,
          kind: "quickfix",
          diagnostics: [],
          disabled: `既存 import と競合します: ${conflicts[0].line.trim()}`,
      });
      continue;
    }
    if (hasImportBinding(content, word)) {
      continue;
    }
    const workspaceEdit = singleFileWorkspaceEdit(model, {
      range: {
        start: { line: insertLine, character: 0 },
        end: { line: insertLine, character: 0 },
      },
      newText: `${line}\n`,
    });
    actions.push({
      title: `Add import: ${line}`,
      kind: "quickfix",
      diagnostics: [],
      edit: toMonacoWorkspaceEdit(monaco, [workspaceEdit]),
    });
  }
  return actions;
}

function organizeImportsCodeAction(
  monaco: typeof import("monaco-editor"),
  model: MonacoEditorApi.ITextModel,
  content: string,
): MonacoLanguages.CodeAction | null {
  const block = findOrganizableUseBlock(content);
  if (!block) {
    return null;
  }
  const uniqueSorted = organizeImportLines(block.lines);
  if (uniqueSorted.join("\n") === block.lines.join("\n")) {
    return null;
  }
  const workspaceEdit = singleFileWorkspaceEdit(model, {
    range: block.range,
    newText: `${uniqueSorted.join("\n")}${block.trailingNewline}`,
  });
  return {
    title: "Organize imports",
    kind: "source.organizeImports",
    diagnostics: [],
    edit: toMonacoWorkspaceEdit(monaco, [workspaceEdit]),
  };
}

function singleFileWorkspaceEdit(
  model: MonacoEditorApi.ITextModel,
  edit: NormalizedWorkspaceEdit["edits"][number],
): NormalizedWorkspaceEdit {
  return {
    uri: model.uri.toString(),
    path: model.uri.fsPath,
    edits: [edit],
  };
}

function codeActionEdit(value: unknown) {
  return isRecord(value) ? value.edit : undefined;
}

function codeActionTitle(value: unknown) {
  return isRecord(value) && typeof value.title === "string" ? value.title : "Code action";
}

function codeActionKind(value: unknown) {
  return isRecord(value) && typeof value.kind === "string" ? value.kind : null;
}

function codeActionCommand(value: unknown) {
  if (!isRecord(value)) {
    return null;
  }
  const command = isRecord(value.command) ? value.command : value;
  if (typeof command.command !== "string") {
    return null;
  }
  return {
    command: command.command,
    arguments: Array.isArray(command.arguments) ? command.arguments : [],
  };
}

function collectWorkspaceFixCandidates(problems: ProblemEntry[], base: ProblemEntry) {
  const baseKind = base.kind ?? null;
  const baseMessage = normalizeCodeActionGroupText(base.message);
  return problems.filter((problem) => {
    if (problem.source !== base.source || problem.freshness !== "fresh" || !problem.path) {
      return false;
    }
    if (baseKind && problem.kind === baseKind) {
      return true;
    }
    return !baseKind && normalizeCodeActionGroupText(problem.message) === baseMessage;
  });
}

function codeActionMatchesWorkspaceGroup(action: unknown, selected: CodeActionPreviewItem) {
  if (normalizeCodeActionGroupText(codeActionTitle(action)) !== normalizeCodeActionGroupText(selected.title)) {
    return false;
  }
  const selectedKind = selected.actionKind ?? null;
  const actionKind = codeActionKind(action);
  return !selectedKind || !actionKind || selectedKind === actionKind;
}

function aliasConflictActionMatchesWorkspaceGroup(
  item: CodeActionPreviewItem,
  selected: CodeActionPreviewItem,
) {
  if (selected.title.startsWith("Remove conflicting import:")) {
    return item.title.startsWith("Remove conflicting import:");
  }
  if (selected.title.startsWith("Rename import alias to ")) {
    return item.title.startsWith("Rename import alias to ");
  }
  return item.title === selected.title;
}

function countWorkspaceEditConflicts(items: CodeActionPreviewItem[]) {
  const editsByPath = new Map<string, Array<{ start: number; end: number }>>();
  for (const item of items) {
    for (const workspaceEdit of item.workspaceEdits) {
      const ranges = editsByPath.get(workspaceEdit.path) ?? [];
      for (const edit of workspaceEdit.edits) {
        ranges.push({
          start: positionSortKey(edit.range.start),
          end: positionSortKey(edit.range.end),
        });
      }
      editsByPath.set(workspaceEdit.path, ranges);
    }
  }

  let conflicts = 0;
  for (const ranges of editsByPath.values()) {
    ranges.sort((left, right) => left.start - right.start || left.end - right.end);
    for (let index = 1; index < ranges.length; index += 1) {
      if (ranges[index].start < ranges[index - 1].end) {
        conflicts += 1;
      }
    }
  }
  return conflicts;
}

function positionSortKey(position: { line: number; character: number }) {
  return position.line * 1_000_000 + position.character;
}

function normalizeCodeActionGroupText(value: string) {
  return value.trim().replace(/\s+/g, " ").toLowerCase();
}

function toMonacoInlayHints(
  monaco: typeof import("monaco-editor"),
  value: unknown,
): MonacoLanguages.InlayHint[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.flatMap((item) => {
    if (!isRecord(item) || !isRecord(item.position)) {
      return [];
    }
    const label = typeof item.label === "string" ? item.label : "";
    if (!label) {
      return [];
    }
    return [
      {
        label,
        position: {
          lineNumber: numberOr(item.position.line, 0) + 1,
          column: numberOr(item.position.character, 0) + 1,
        },
        kind: monaco.languages.InlayHintKind.Type,
        whitespaceBefore: true,
      },
    ];
  });
}

function semanticTokenData(value: unknown) {
  if (!isRecord(value) || !Array.isArray(value.data)) {
    return null;
  }
  return new Uint32Array(
    value.data.map((item) => (typeof item === "number" && Number.isFinite(item) ? item : 0)),
  );
}

function semanticTokensLegend(capabilities: Partial<LspServerCapabilities>) {
  return {
    tokenTypes:
      capabilities.semanticTokenTypes && capabilities.semanticTokenTypes.length > 0
        ? capabilities.semanticTokenTypes
        : ["namespace", "type", "class", "enum", "function", "variable", "keyword"],
    tokenModifiers:
      capabilities.semanticTokenModifiers && capabilities.semanticTokenModifiers.length > 0
        ? capabilities.semanticTokenModifiers
        : ["declaration", "readonly", "static"],
  };
}

function toWorkspaceSymbolPaletteItems(value: unknown): DocumentSymbolPaletteItem[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.flatMap((item, index) => {
    if (!isRecord(item) || typeof item.name !== "string" || !isRecord(item.location)) {
      return [];
    }
    const uri = typeof item.location.uri === "string" ? item.location.uri : "";
    const range = isRecord(item.location.range) ? item.location.range : {};
    const start = isRecord(range.start) ? range.start : {};
    const path = uri ? fileUriToPath(uri) : "";
    if (!path) {
      return [];
    }
    return [
      {
        name: item.name,
        path,
        line: numberOr(start.line, 0) + 1,
        column: numberOr(start.character, 0) + 1,
      },
    ];
  });
}

function toLspCompletionSuggestion(
  monaco: typeof import("monaco-editor"),
  item: LspCompletionItem,
  range: MonacoLanguages.CompletionItem["range"],
): MonacoLanguages.CompletionItem {
  const completionRange = (span: NonNullable<LspCompletionItem["textEdit"]>["range"]) =>
    new monaco.Range(
      span.start.line + 1, span.start.character + 1,
      span.end.line + 1, span.end.character + 1,
    );
  return {
    label: item.label,
    kind: monaco.languages.CompletionItemKind.Text,
    detail: item.detail ?? undefined,
    documentation: item.documentation ?? undefined,
    insertText: item.textEdit?.newText ?? item.insertText ?? item.label,
    range: item.textEdit ? completionRange(item.textEdit.range) : range,
    additionalTextEdits: item.additionalTextEdits?.map((edit) => ({
      range: completionRange(edit.range),
      text: edit.newText,
    })),
    filterText: item.filterText ?? undefined,
    sortText: `0_${item.sortText ?? item.label}`,
  };
}

function toProjectIndexCompletionSuggestion(
  monaco: typeof import("monaco-editor"),
  symbol: ProjectIndexedSymbol,
  range: MonacoLanguages.CompletionItem["range"],
): MonacoLanguages.CompletionItem {
  return {
    label: symbol.name,
    kind: completionKindForProjectSymbol(monaco, symbol),
    detail: `${symbol.namespace || symbol.kind} - ${symbol.qualifiedName}`,
    documentation: [
      `Project Index: ${symbol.path}:${symbol.line}:${symbol.column}`,
      symbol.containerName ? `container: ${symbol.containerName}` : "",
    ].filter(Boolean).join("\n\n"),
    insertText: symbol.name,
    range,
    sortText: `1_${symbol.name}`,
  };
}

function completionKindForProjectSymbol(
  monaco: typeof import("monaco-editor"),
  symbol: ProjectIndexedSymbol,
) {
  switch (symbol.namespace || symbol.kind) {
    case "module":
      return monaco.languages.CompletionItemKind.Module;
    case "type":
    case "trait":
      return monaco.languages.CompletionItemKind.Class;
    case "variant":
    case "constructor":
      return monaco.languages.CompletionItemKind.Constructor;
    case "import":
      return monaco.languages.CompletionItemKind.Reference;
    case "value":
    default:
      return monaco.languages.CompletionItemKind.Function;
  }
}

function mergeCompletionItems(
  ...groups: MonacoLanguages.CompletionItem[][]
): MonacoLanguages.CompletionItem[] {
  const seen = new Set<string>();
  const merged: MonacoLanguages.CompletionItem[] = [];
  for (const group of groups) {
    for (const item of group) {
      const key = completionLabelKey(item.label);
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      merged.push(item);
    }
  }
  return merged;
}

function completionLabelKey(label: MonacoLanguages.CompletionItem["label"]) {
  return typeof label === "string" ? label.toLowerCase() : label.label.toLowerCase();
}

function projectSymbolsToPaletteItems(
  rootPath: string | null,
  symbols: ProjectIndexedSymbol[],
): DocumentSymbolPaletteItem[] {
  return symbols.map((symbol) => ({
    name: `${symbol.name} (${symbol.namespace || symbol.kind})`,
    path: resolveWorkspacePath(rootPath, symbol.path),
    line: symbol.line,
    column: symbol.column,
  }));
}

function mergePaletteItems(
  ...groups: DocumentSymbolPaletteItem[][]
): DocumentSymbolPaletteItem[] {
  const seen = new Set<string>();
  const merged: DocumentSymbolPaletteItem[] = [];
  for (const group of groups) {
    for (const item of group) {
      const key = [
        normalizePaletteName(item.name),
        item.path,
        item.line,
        item.column,
      ].join(":");
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      merged.push(item);
    }
  }
  return merged;
}

function normalizePaletteName(name: string) {
  return name.replace(/\s+\([^)]*\)$/, "").trim().toLowerCase();
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value && typeof value === "object" && !Array.isArray(value));
}

function numberOr(value: unknown, fallback: number) {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function fileUriToPath(uri: string) {
  if (uri.startsWith("file://")) {
    return decodeURIComponent(uri.slice("file://".length));
  }
  return uri;
}

function summarizeProblemsByPath(problems: ProblemEntry[]) {
  const summaries = new Map<string, DiagnosticsSummary>();
  for (const problem of problems) {
    if (!problem.path) {
      continue;
    }
    for (const path of [problem.path, ...collectAncestorPaths(problem.path, "")]) {
      if (!path) {
        continue;
      }
      const summary = summaries.get(path) ?? { ...EMPTY_DIAGNOSTICS_SUMMARY };
      if (problem.severity === 1) {
        summary.errors += 1;
      } else if (problem.severity === 2) {
        summary.warnings += 1;
      } else {
        summary.infos += 1;
      }
      if (problem.freshness === "stale") {
        summary.stale += 1;
      }
      if (problem.freshness === "running") {
        summary.running += 1;
      }
      summaries.set(path, summary);
    }
  }
  return summaries;
}

function toMarker(
  monaco: typeof import("monaco-editor"),
  diagnostic: LspDiagnosticItem,
): MonacoEditorApi.IMarkerData {
  return {
    startLineNumber: diagnostic.range.start.line + 1,
    startColumn: diagnostic.range.start.character + 1,
    endLineNumber: diagnostic.range.end.line + 1,
    endColumn: diagnostic.range.end.character + 1,
    message: diagnostic.message,
    severity: toMarkerSeverity(monaco, diagnostic.severity),
    source: diagnostic.source ?? undefined,
  };
}

function toDiagnosticEditorDecoration(
  monaco: typeof import("monaco-editor"),
  problem: ProblemEntry,
): MonacoEditorApi.IModelDeltaDecoration {
  return {
    range: new monaco.Range(
      problem.range.start.line + 1,
      problem.range.start.character + 1,
      problem.range.end.line + 1,
      Math.max(problem.range.end.character + 1, problem.range.start.character + 2),
    ),
    options: {
      inlineClassName: diagnosticInlineClassName(problem),
      glyphMarginClassName: diagnosticGlyphClassName(problem),
      overviewRuler: {
        color: diagnosticOverviewColor(problem),
        position: monaco.editor.OverviewRulerLane.Right,
      },
      hoverMessage: {
        value: `**${problem.sourceLabel}** ${problem.freshness}\n\n${problem.message}`,
      },
    },
  };
}

function toGitConflictMarkerDecorations(
  monaco: typeof import("monaco-editor"),
  content: string,
): MonacoEditorApi.IModelDeltaDecoration[] {
  return content
    .split(/\r?\n/)
    .flatMap((line, index) => {
      if (!/^(<<<<<<<|=======|>>>>>>>)/.test(line)) {
        return [];
      }
      const lineNumber = index + 1;
      return [{
        range: new monaco.Range(lineNumber, 1, lineNumber, Math.max(line.length + 1, 2)),
        options: {
          className: "reml-git-conflict-line",
          glyphMarginClassName: "reml-git-conflict-glyph",
          overviewRuler: {
            color: "rgba(244, 135, 113, 0.95)",
            position: monaco.editor.OverviewRulerLane.Right,
          },
          hoverMessage: {
            value: "Merge conflict marker",
          },
        },
      }];
    });
}

function toBreakpointEditorDecoration(
  monaco: typeof import("monaco-editor"),
  line: number,
  verified?: boolean,
  enabled?: boolean,
): MonacoEditorApi.IModelDeltaDecoration {
  const disabled = enabled === false;
  return {
    range: new monaco.Range(line, 1, line, 1),
    options: {
      glyphMarginClassName:
        disabled
          ? "reml-breakpoint-glyph reml-breakpoint-glyph--disabled"
          : verified === false
            ? "reml-breakpoint-glyph reml-breakpoint-glyph--unverified"
            : "reml-breakpoint-glyph",
      hoverMessage: {
        value: disabled ? "Disabled breakpoint" : verified === false ? "Unverified breakpoint" : "Breakpoint",
      },
    },
  };
}

function toExecutionLineDecoration(
  monaco: typeof import("monaco-editor"),
  line: number,
): MonacoEditorApi.IModelDeltaDecoration {
  return {
    range: new monaco.Range(line, 1, line, 1),
    options: {
      isWholeLine: true,
      className: "reml-debug-current-line",
      glyphMarginClassName: "reml-debug-current-line-glyph",
      overviewRuler: {
        color: "rgba(240, 193, 91, 0.9)",
        position: monaco.editor.OverviewRulerLane.Center,
      },
    },
  };
}

function toDebugArtifactLineDecorations(
  monaco: typeof import("monaco-editor"),
  lineIndexes: number[],
  preview: DebugArtifactLocationPreview,
): MonacoEditorApi.IModelDeltaDecoration[] {
  return contiguousLineIndexRanges(lineIndexes).map((range) =>
    toDebugArtifactLineDecoration(monaco, range.start + 1, range.end + 1, preview),
  );
}

function toDebugArtifactLineDecoration(
  monaco: typeof import("monaco-editor"),
  startLine: number,
  endLine: number,
  preview: DebugArtifactLocationPreview,
): MonacoEditorApi.IModelDeltaDecoration {
  const isRange = startLine !== endLine;
  const matchClassName = preview.exact === false
    ? "reml-debug-artifact-line reml-debug-artifact-line--nearest"
    : "reml-debug-artifact-line";
  const glyphClassName = preview.exact === false
    ? "reml-debug-artifact-line-glyph reml-debug-artifact-line-glyph--nearest"
    : "reml-debug-artifact-line-glyph";
  return {
    range: new monaco.Range(startLine, 1, endLine, 1),
    options: {
      isWholeLine: true,
      className: isRange ? `${matchClassName} reml-debug-artifact-line--range` : matchClassName,
      glyphMarginClassName: isRange
        ? `${glyphClassName} reml-debug-artifact-line-glyph--range`
        : glyphClassName,
      linesDecorationsClassName: isRange
        ? preview.exact === false
          ? "reml-debug-artifact-line-range-marker reml-debug-artifact-line-range-marker--nearest"
          : "reml-debug-artifact-line-range-marker"
        : undefined,
      overviewRuler: {
        color: preview.exact === false ? "rgba(240, 193, 91, 0.85)" : "rgba(78, 201, 176, 0.85)",
        position: monaco.editor.OverviewRulerLane.Center,
      },
      hoverMessage: {
        value: preview.exact === false
          ? `Nearest debug artifact location\n\n${preview.detail}`
          : `Debug artifact location\n\n${preview.detail}`,
      },
    },
  };
}

function contiguousLineIndexRanges(lineIndexes: number[]) {
  const sorted = uniqueSortedLineIndexes(lineIndexes.map((lineIndex) => ({ lineIndex })));
  const ranges: Array<{ start: number; end: number }> = [];
  for (const lineIndex of sorted) {
    const previous = ranges[ranges.length - 1];
    if (previous && lineIndex === previous.end + 1) {
      previous.end = lineIndex;
      continue;
    }
    ranges.push({ start: lineIndex, end: lineIndex });
  }
  return ranges;
}

function formatDurationLabel(durationMs: number) {
  if (durationMs < 1000) {
    return `${durationMs}ms`;
  }
  return `${(durationMs / 1000).toFixed(1)}s`;
}

function diagnosticGlyphClassName(problem: ProblemEntry) {
  return [
    "reml-diagnostic-glyph",
    `reml-diagnostic-glyph--${problem.source}`,
    `reml-diagnostic-glyph--${problem.freshness}`,
    problem.severity === 1 ? "reml-diagnostic-glyph--error" : "",
    problem.severity === 2 ? "reml-diagnostic-glyph--warning" : "",
  ].filter(Boolean).join(" ");
}

function diagnosticInlineClassName(problem: ProblemEntry) {
  return [
    "reml-diagnostic-inline",
    `reml-diagnostic-inline--${problem.source}`,
    `reml-diagnostic-inline--${problem.freshness}`,
    problem.severity === 1 ? "reml-diagnostic-inline--error" : "",
    problem.severity === 2 ? "reml-diagnostic-inline--warning" : "",
  ].filter(Boolean).join(" ");
}

function diagnosticOverviewColor(problem: ProblemEntry) {
  if (problem.freshness === "stale") {
    return "rgba(139, 148, 158, 0.8)";
  }
  if (problem.freshness === "running") {
    return "rgba(67, 180, 255, 0.8)";
  }
  if (problem.severity === 1) {
    return "rgba(229, 115, 115, 0.9)";
  }
  if (problem.severity === 2) {
    return "rgba(240, 193, 91, 0.9)";
  }
  return "rgba(78, 201, 176, 0.8)";
}

function toMarkerSeverity(
  monaco: typeof import("monaco-editor"),
  severity?: number | null,
) {
  switch (severity) {
    case 1:
      return monaco.MarkerSeverity.Error;
    case 2:
      return monaco.MarkerSeverity.Warning;
    case 3:
      return monaco.MarkerSeverity.Info;
    case 4:
      return monaco.MarkerSeverity.Hint;
    default:
      return MarkerSeverity.Info;
  }
}

function statusText(state: LoadState) {
  switch (state.phase) {
    case "loading":
      return "backend connecting";
    case "error":
      return "backend error";
    case "ready":
      return `backend ${state.health.status}`;
    default:
      return "unknown";
  }
}

function modeForCommandQuery(query: string): CommandPaletteMode {
  const trimmedStart = query.trimStart();
  if (trimmedStart.startsWith(">")) {
    return "commands";
  }
  if (trimmedStart.startsWith("@")) {
    return "documentSymbols";
  }
  if (trimmedStart.startsWith("#")) {
    return "workspaceSymbols";
  }
  if (trimmedStart.startsWith(":")) {
    return "line";
  }
  if (trimmedStart.startsWith("?")) {
    return "help";
  }
  return "files";
}

function searchTextForCommandQuery(query: string) {
  const trimmedStart = query.trimStart();
  if (/^[>@#:?]/.test(trimmedStart)) {
    return trimmedStart.slice(1).trimStart();
  }
  return query.trim();
}

function commandPaletteModeLabel(mode: CommandPaletteMode, labels: CommandPaletteLabels) {
  return labels.mode[mode];
}

function commandPalettePlaceholder(mode: CommandPaletteMode, labels: CommandPaletteLabels) {
  return labels.placeholder[mode];
}

function lineJumpItem(
  query: string,
  path: string | null | undefined,
  reveal: (path: string, line: number, column: number) => Promise<void>,
  labels: CommandPaletteDynamicLabels,
): CommandPaletteItem | null {
  const line = Number.parseInt(query.trim(), 10);
  if (!path || !Number.isFinite(line) || line <= 0) {
    return null;
  }
  return {
    id: `line-${path}-${line}`,
    group: labels.lineJumpGroup,
    label: labels.goToLine(line),
    description: path,
    keywords: ["line", "jump", String(line), path],
    hint: ":",
    action: () => reveal(path, line, 1),
  };
}

function replaceSearchMatches(
  content: string,
  query: string,
  replacement: string,
  caseSensitive: boolean,
  wholeWord: boolean,
  regex: boolean,
) {
  if (!query) {
    return content;
  }
  const escaped = regex ? query : escapeRegExp(query);
  const pattern = wholeWord ? `\\b${escaped}\\b` : escaped;
  const flags = caseSensitive ? "g" : "gi";
  return content.replace(new RegExp(pattern, flags), replacement);
}

function extractDiffHunks(diff: string): DiffHunk[] {
  if (!diff.trim()) {
    return [];
  }
  const lines = diff.split("\n");
  const fileHeader: string[] = [];
  const hunks: DiffHunk[] = [];
  let current: string[] | null = null;
  for (const line of lines) {
    if (line.startsWith("diff --git")) {
      fileHeader.length = 0;
      fileHeader.push(line);
      current = null;
      continue;
    }
    if (!current && (line.startsWith("index ") || line.startsWith("--- ") || line.startsWith("+++ "))) {
      fileHeader.push(line);
      continue;
    }
    if (line.startsWith("@@ ")) {
      if (current) {
        hunks.push({
          header: current.find((item) => item.startsWith("@@ ")) ?? "hunk",
          patch: [...fileHeader, ...current].join("\n") + "\n",
        });
      }
      current = [line];
      continue;
    }
    if (current) {
      current.push(line);
    }
  }
  if (current) {
    hunks.push({
      header: current.find((item) => item.startsWith("@@ ")) ?? "hunk",
      patch: [...fileHeader, ...current].join("\n") + "\n",
    });
  }
  return hunks;
}

function buildSourceControlDiffDisplay(
  diffs: Record<SourceControlDiffMode, string>,
  mode: SourceControlDiffMode,
): {
  text: string;
  hunks: DiffHunk[];
  noticeKind: SourceControlDiffNoticeKind | null;
} {
  const diff = diffs[mode];
  if (!diff) {
    return {
      text: mode === "staged"
        ? "staged diff はありません。"
        : "unstaged diff はありません。新規ファイルは stage 後に表示されます。",
      hunks: [],
      noticeKind: null,
    };
  }
  if (isBinaryGitDiff(diff)) {
    return {
      text: diff,
      hunks: [],
      noticeKind: "binary",
    };
  }
  if (diff.length > SOURCE_CONTROL_DIFF_DISPLAY_LIMIT) {
    return {
      text: `${diff.slice(0, SOURCE_CONTROL_DIFF_DISPLAY_LIMIT)}\n\n... diff truncated for preview ...`,
      hunks: [],
      noticeKind: "large",
    };
  }
  const hunks = extractDiffHunks(diff);
  return {
    text: diff,
    hunks,
    noticeKind: hunks.length === 0 ? "noHunks" : null,
  };
}

function isBinaryGitDiff(diff: string) {
  return diff.includes("Binary files ") || diff.includes("GIT binary patch") || diff.includes("Binary file ");
}

function sourceControlDiffNoticeText(kind: SourceControlDiffNoticeKind, locale: UiLocale) {
  const labels = {
    en: {
      binary: "Binary diff is not shown as editable hunks. Use file-level stage / unstage actions.",
      large: "This diff is large, so hunk actions are disabled in the preview. Use file-level actions or open the diff editor.",
      noHunks: "No editable hunks were detected for this diff mode.",
    },
    ja: {
      binary: "binary diff は編集可能な hunk として表示できません。file 単位の stage / unstage を使ってください。",
      large: "diff が大きいため preview での hunk 操作を無効化しています。file 単位の操作、または DiffEditor を使ってください。",
      noHunks: "この diff mode では操作可能な hunk が見つかりませんでした。",
    },
  } satisfies Record<UiLocale, Record<SourceControlDiffNoticeKind, string>>;
  return labels[locale][kind];
}

function gitShortStatus(entry: GitStatusEntry) {
  if (entry.conflicted) {
    return "C";
  }
  const combined = `${entry.indexStatus}${entry.worktreeStatus}`.trim();
  if (combined === "??") {
    return "U";
  }
  if (entry.indexStatus === "D" || entry.worktreeStatus === "D") {
    return "D";
  }
  if (entry.indexStatus === "A" || entry.worktreeStatus === "A") {
    return "A";
  }
  if (entry.indexStatus === "R" || entry.worktreeStatus === "R") {
    return "R";
  }
  return "M";
}

function formatGitCommandFailure(title: string, stderr: string, stdout: string) {
  return [
    title,
    stderr.trim() ? `stderr:\n${stderr.trim()}` : "",
    stdout.trim() ? `stdout:\n${stdout.trim()}` : "",
  ].filter(Boolean).join("\n\n");
}

function sameNavigationLocation(left: NavigationLocation, right: NavigationLocation) {
  return left.path === right.path && left.line === right.line && left.column === right.column;
}

function mergeLocations(...locationGroups: LspDefinitionLocation[][]) {
  const seen = new Set<string>();
  const merged: LspDefinitionLocation[] = [];
  for (const locations of locationGroups) {
    for (const location of locations) {
      const key = [
        location.uri,
        location.range.start.line,
        location.range.start.character,
        location.range.end.line,
        location.range.end.character,
      ].join(":");
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      merged.push(location);
    }
  }
  return merged;
}

function mergeWorkspaceEdits(edits: NormalizedWorkspaceEdit[]) {
  const byUri = new Map<string, NormalizedWorkspaceEdit>();
  const seen = new Set<string>();
  for (const edit of edits) {
    const current = byUri.get(edit.uri) ?? {
      uri: edit.uri,
      path: edit.path,
      edits: [],
    };
    for (const textEdit of edit.edits) {
      const key = [
        edit.uri,
        textEdit.range.start.line,
        textEdit.range.start.character,
        textEdit.range.end.line,
        textEdit.range.end.character,
        textEdit.newText,
      ].join(":");
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      current.edits.push(textEdit);
    }
    byUri.set(edit.uri, current);
  }
  return [...byUri.values()].filter((edit) => edit.edits.length > 0);
}

function formatRenameSourceSummary(
  lspEdits: NormalizedWorkspaceEdit[],
  indexEdits: NormalizedWorkspaceEdit[],
) {
  const lspCount = countNormalizedTextEdits(lspEdits);
  const indexCount = countNormalizedTextEdits(indexEdits);
  if (lspCount === 0 && indexCount === 0) {
    return null;
  }
  return `sources: LSP ${lspCount} edits / Project Index ${indexCount} edits`;
}

function countNormalizedTextEdits(edits: NormalizedWorkspaceEdit[]) {
  return edits.reduce((total, item) => total + item.edits.length, 0);
}

function toMonacoWorkspaceEdit(
  monaco: typeof import("monaco-editor"),
  workspaceEdits: NormalizedWorkspaceEdit[],
): MonacoLanguages.WorkspaceEdit {
  return {
    edits: workspaceEdits.flatMap((workspaceEdit) =>
      workspaceEdit.edits.map((edit) => ({
        resource: monaco.Uri.file(workspaceEdit.path),
        versionId: undefined,
        textEdit: {
          range: new monaco.Range(
            edit.range.start.line + 1,
            edit.range.start.character + 1,
            edit.range.end.line + 1,
            edit.range.end.character + 1,
          ),
          text: edit.newText,
        },
      })),
    ),
  };
}

function currentSymbolName(symbols: LspDocumentSymbolItem[], lineNumber?: number | null) {
  const symbol = findSymbolForLine(symbols, lineNumber ?? 1);
  return symbol?.name ?? null;
}

function findSymbolForLine(
  symbols: LspDocumentSymbolItem[],
  lineNumber: number,
): LspDocumentSymbolItem | null {
  const zeroBased = Math.max(0, lineNumber - 1);
  for (const symbol of symbols) {
    if (zeroBased < symbol.range.start.line || zeroBased > symbol.range.end.line) {
      continue;
    }
    return findSymbolForLine(symbol.children ?? [], lineNumber) ?? symbol;
  }
  return null;
}

function resolveWorkspacePath(rootPath: string | null, path: string) {
  if (!rootPath || path.startsWith("/") || /^[A-Za-z]:[\\/]/.test(path)) {
    return path;
  }
  return `${rootPath.replace(/\/$/, "")}/${path.replace(/^\.\//, "")}`;
}

function limitVisibleLogText(text: string, maxBytes: number) {
  if (text.length <= maxBytes) {
    return text;
  }
  const omitted = text.length - maxBytes;
  return `[log truncated: omitted ${omitted} characters]\n${text.slice(text.length - maxBytes)}`;
}

async function runRendererRegexSearch({
  rootPath,
  query,
  caseSensitive,
  wholeWord,
  includePattern,
  excludePattern,
  maxResults,
  maxFileResults,
}: {
  rootPath: string;
  query: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  includePattern: string;
  excludePattern: string;
  maxResults: number;
  maxFileResults: number;
}) {
  const files = await workspaceSearchFiles(rootPath, "", maxFileResults);
  const flags = caseSensitive ? "g" : "gi";
  const pattern = wholeWord ? `\\b${query}\\b` : query;
  const regexp = new RegExp(pattern, flags);
  const results: WorkspaceTextSearchResult[] = [];
  for (const file of files) {
    if (!pathMatchesSearchPatterns(file.path, includePattern, excludePattern)) {
      continue;
    }
    let content = "";
    try {
      content = (await documentOpenFile(file.path)).content;
    } catch {
      continue;
    }
    const lines = content.split(/\r?\n/);
    for (let index = 0; index < lines.length; index += 1) {
      regexp.lastIndex = 0;
      const match = regexp.exec(lines[index]);
      if (!match) {
        continue;
      }
      results.push({
        path: file.path,
        line: index + 1,
        column: match.index + 1,
        preview: lines[index].trim().slice(0, 240),
      });
      if (results.length >= maxResults) {
        return results;
      }
    }
  }
  return results;
}

function pathMatchesSearchPatterns(path: string, includePattern: string, excludePattern: string) {
  const include = includePattern.trim();
  const exclude = excludePattern.trim();
  if (include && !globLikeMatch(path, include)) {
    return false;
  }
  if (exclude && globLikeMatch(path, exclude)) {
    return false;
  }
  return true;
}

function globLikeMatch(path: string, pattern: string) {
  const normalized = path.replace(/\\/g, "/");
  const alternatives = pattern
    .split(",")
    .map((value) => value.trim())
    .filter(Boolean);
  return alternatives.some((item) => {
    if (!item.includes("*")) {
      return normalized.includes(item);
    }
    const regexp = new RegExp(`^${item.split("*").map(escapeRegExp).join(".*")}$`);
    return regexp.test(normalized);
  });
}

function escapeRegExp(value: string) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function formatEditorSelection(
  editor: MonacoEditorApi.IStandaloneCodeEditor,
  selection = editor.getSelection(),
) {
  if (!selection) {
    return "未選択";
  }

  const start = `${selection.startLineNumber}:${selection.startColumn}`;
  const end = `${selection.endLineNumber}:${selection.endColumn}`;
  const isSinglePoint =
    selection.startLineNumber === selection.endLineNumber &&
    selection.startColumn === selection.endColumn;

  return isSinglePoint ? `Ln ${start}` : `Ln ${start} -> ${end}`;
}

function formatEditorCursorLabel(editor: MonacoEditorApi.IStandaloneCodeEditor) {
  const position = editor.getPosition();
  if (!position) {
    return "Ln 1, Col 1";
  }
  return `Ln ${position.lineNumber}, Col ${position.column}`;
}

function phaseForState(state: LoadState): TaskPhase | undefined {
  switch (state.phase) {
    case "loading":
      return "running";
    case "ready":
      return "succeeded";
    case "error":
      return "failed";
    default:
      return undefined;
  }
}

type TaskChannelKey = Exclude<OutputChannel, "system">;

function phaseForExecutionTask(phase: ExecutionTaskPhase): TaskPhase | undefined {
  switch (phase) {
    case "running":
      return "running";
    case "succeeded":
      return "succeeded";
    case "failed":
      return "failed";
    case "idle":
    default:
      return undefined;
  }
}

function taskStateForOutputChannel(
  activeChannel: OutputChannel,
  tasks: ReturnType<typeof useExecutionStore.getState>["tasks"],
) {
  switch (activeChannel) {
    case "check":
      return tasks.check;
    case "build":
      return tasks.build;
    case "run":
      return tasks.run;
    case "system":
    default:
      return systemTaskState(tasks);
  }
}

function resultHistoryForOutputChannel(
  activeChannel: OutputChannel,
  history: ReturnType<typeof useExecutionStore.getState>["resultHistory"],
) {
  switch (activeChannel) {
    case "check":
      return history.check;
    case "build":
      return history.build;
    case "run":
      return history.run;
    case "system":
    default:
      return [...history.check, ...history.build, ...history.run]
        .sort((left, right) => right.finishedAt.localeCompare(left.finishedAt))
        .slice(0, 20);
  }
}

function latestResultRunId(
  history: ReturnType<typeof useExecutionStore.getState>["resultHistory"][TaskChannelKey],
) {
  return history[0]?.runId ?? null;
}

function normalizeBottomTab(value: unknown): BottomTab {
  switch (value) {
    case "problems":
    case "runConfig":
    case "terminal":
    case "system":
    case "check":
    case "build":
    case "run":
      return "system";
    default:
      return "problems";
  }
}

function systemTaskState(tasks: ReturnType<typeof useExecutionStore.getState>["tasks"]) {
  if (tasks.build.phase === "running") {
    return tasks.build;
  }
  if (tasks.run.phase === "running") {
    return tasks.run;
  }
  if (tasks.check.phase === "running") {
    return tasks.check;
  }
  if (tasks.run.finishedAt) {
    return tasks.run;
  }
  if (tasks.build.finishedAt) {
    return tasks.build;
  }
  if (tasks.check.finishedAt) {
    return tasks.check;
  }
  return tasks.check;
}

function throwIfDebugPreviewAborted(signal?: AbortSignal) {
  if (signal?.aborted) {
    throw createDebugPreviewAbortError();
  }
}

function isDebugPreviewAbortError(error: unknown) {
  return error instanceof DOMException && error.name === "AbortError";
}

function createDebugPreviewAbortError() {
  return new DOMException("debug artifact preview parse aborted", "AbortError");
}

function artifactPreviewForPath(
  previews: Partial<Record<DebugArtifactItem["id"], DebugArtifactLocationPreview>>,
  path: string,
) {
  const normalizedPath = normalizeDebugArtifactPath(path);
  return [previews.llvm, previews.assembly].find(
    (preview) => preview?.path && normalizeDebugArtifactPath(preview.path) === normalizedPath,
  ) ?? null;
}

function refreshHealth(setState: (state: LoadState) => void) {
  setState({ phase: "loading" });
  void healthCheck()
    .then((health) => setState({ phase: "ready", health }))
    .catch((error) => setState({ phase: "error", message: String(error) }));
}
