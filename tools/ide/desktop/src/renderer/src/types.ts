import type { ResourceUsageSummary } from "../../shared/resourceMonitorModel";

export type WorkspaceSelection = {
  rootPath: string;
};

export type WorkspaceTreeNode = {
  name: string;
  path: string;
  isDir: boolean;
  children: WorkspaceTreeNode[];
};

export type WorkspacePathResult = {
  path: string;
};

export type WorkspaceFileSearchResult = {
  path: string;
  name: string;
  score: number;
};

export type WorkspaceTextSearchResult = {
  path: string;
  line: number;
  column: number;
  preview: string;
};

export type ProjectIndexedSymbol = {
  name: string;
  kind: string;
  namespace: string;
  qualifiedName: string;
  path: string;
  line: number;
  column: number;
  containerName?: string | null;
};

export type ProjectModuleDependency = {
  fromModule: string;
  toModule: string;
  fromPath: string;
  line: number;
  column: number;
  kind: string;
  alias?: string | null;
};

export type ProjectIndexStatus = {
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
};

export type ProjectIndexBuildResult = ProjectIndexStatus & {
  rootPath: string;
  builtAtUnixMs: number;
  symbols: ProjectIndexedSymbol[];
  moduleDependencies: ProjectModuleDependency[];
};

export type ProjectIndexBenchmarkResult = {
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
};

export type ProjectIndexMutationResult = {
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
};

export type ProjectIndexIncrementalBenchmarkResult = {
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
};

export type ProjectSymbolSearchResult = {
  symbols: ProjectIndexedSymbol[];
};

export type ProjectIndexedLocation = {
  uri: string;
  path: string;
  range: {
    start: { line: number; character: number };
    end: { line: number; character: number };
  };
};

export type ProjectReferenceSearchResult = {
  symbol: string;
  locations: ProjectIndexedLocation[];
};

export type ProjectRenamePreviewResult = {
  symbol: string;
  edit: unknown;
  locationCount: number;
};

export type GitStatusEntry = {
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
};

export type GitBranchDetail = {
  name?: string | null;
  upstream?: string | null;
  ahead: number;
  behind: number;
  detached: boolean;
};

export type GitStatusCounts = {
  staged: number;
  unstaged: number;
  untracked: number;
  conflicted: number;
  renamed: number;
  deleted: number;
};

export type GitStatusResult = {
  isRepository: boolean;
  branch?: string | null;
  branchDetail: GitBranchDetail;
  counts: GitStatusCounts;
  entries: GitStatusEntry[];
};

export type GitDiffResult = {
  path: string;
  diff: string;
};

export type GitFileContentResult = {
  path: string;
  content: string;
};

export type GitCommandResult = {
  success: boolean;
  stdout: string;
  stderr: string;
};

export type {
  GitCommitFileDiffResult,
  GitCommitFileChange,
  GitCommitFilesResult,
  GitGraphCommit,
  GitGraphOptions,
  GitGraphResult,
} from "../../shared/gitGraphModel";

export type { RunConfiguration } from "../../shared/runConfigurationModel";

export type DebugBuildOptions = {
  args?: string[];
  env?: Record<string, string>;
  cwd?: string;
  stdin?: string;
  timeoutMs?: number;
  keepArtifacts?: boolean;
  emitAssembly?: boolean;
  debugInfo?: boolean;
  optimization?: string;
};

export type DebugSessionState =
  | "idle"
  | "starting"
  | "running"
  | "stopped"
  | "terminated"
  | "failed";

export type DebugBreakpointInput = {
  line: number;
  column?: number;
  condition?: string;
  logMessage?: string;
  enabled?: boolean;
};

export type DebugBreakpoint = DebugBreakpointInput & {
  id?: number;
  requestedLine?: number;
  requestedColumn?: number;
  verified: boolean;
  message?: string;
};

export type DebugLaunchConfig = {
  program: string;
  engine?: ExecutionEngineId;
  profile?: ExecutionProfileId;
  capabilities?: string[];
  engineOptions?: Record<string, unknown>;
  timeoutMs?: number;
  adapterPath?: string | null;
  cwd?: string | null;
  args?: string[];
  env?: Record<string, string>;
  stopOnEntry?: boolean;
  breakpoints?: Record<string, DebugBreakpointInput[]>;
};

export type DebugStackFrame = {
  id: number;
  name: string;
  sourcePath?: string | null;
  line: number;
  column: number;
  instructionPointerReference?: string;
};

export type DebugScope = {
  name: string;
  variablesReference: number;
  expensive?: boolean;
};

export type DebugVariable = {
  name: string;
  value: string;
  type?: string;
  variablesReference: number;
};

export type DebugEvaluateResult = {
  result: string;
  type?: string;
  variablesReference: number;
};

export type DebugDisassembledInstruction = {
  address: string;
  instruction: string;
  symbol?: string;
  location?: string;
  line?: number;
  column?: number;
};

export type DebugDisassembleResult = {
  frameId: number;
  memoryReference: string;
  instructions: DebugDisassembledInstruction[];
};

export type DebugArtifactLocationPreview = {
  status: "matched" | "nearest" | "missing" | "unknown";
  detail: string;
  path?: string;
  lineIndex?: number;
  lineIndexes?: number[];
  exact?: boolean;
};

export type DebugSessionSnapshot = {
  sessionId: string;
  state: DebugSessionState;
  adapterPath?: string;
  adapterId?: string;
  engine?: "aot" | "llvm_jit" | "mir";
  message?: string;
  activeThreadId?: number;
  activeFrame?: DebugStackFrame | null;
};

export type DebugEvent =
  | { kind: "sessionState"; state: DebugSessionState; reason?: string; message?: string }
  | { kind: "output"; category?: string; text: string }
  | { kind: "stopped"; reason: string; threadId?: number }
  | { kind: "continued"; threadId?: number }
  | { kind: "terminated"; reason?: string }
  | { kind: "artifacts"; mirPath?: string; tracePath?: string }
  | {
      kind: "breakpoint";
      path?: string;
      line?: number;
      requestedLine?: number;
      requestedColumn?: number;
      verified: boolean;
      message?: string;
    }
  | { kind: "stack"; threadId: number; frames: DebugStackFrame[] }
  | { kind: "scopes"; frameId: number; scopes: DebugScope[] }
  | { kind: "variables"; variablesReference: number; variables: DebugVariable[] };

export type DebugSetBreakpointsResult = {
  path: string;
  breakpoints: DebugBreakpoint[];
};

export type DiffHunk = {
  header: string;
  patch: string;
};

export type BackendEvent = {
  kind: "event";
  event: string;
  payload: unknown;
};

export type TaskEventPayload = {
  taskId: string;
  taskKind: "check" | "build" | "run" | string;
  outputChannel: "check" | "build" | "run" | "system" | string;
  streamChannel: "stdout" | "stderr" | "system" | string;
  phase: "running" | "succeeded" | "failed" | string;
  line: string;
  timestampUnixMs: number;
};

export type TaskProcessEventPayload = {
  taskId: string;
  taskKind: "check" | "build" | "run" | string;
  stage: string;
  pid: number;
  targetPath: string;
  command?: string;
  args?: string[];
  exitCode?: number | null;
  success?: boolean;
  timestampUnixMs: number;
};

export type OpenDocumentResult = {
  path: string;
  content: string;
};

export type SaveDocumentResult = {
  path: string;
};

export type CheckResult = {
  targetPath: string;
  exitCode?: number | null;
  success: boolean;
  stdout: string;
  stderr: string;
  durationMs: number;
  issues?: TaskIssue[];
};

export type TaskIssueKind =
  | "compiler_diagnostic"
  | "execution_diagnostic"
  | "tool_error"
  | "linker_error"
  | "runtime_error"
  | "panic"
  | "system_error";

export type TaskIssueSeverity = "error" | "warning" | "info";

export type TaskIssueStage =
  | "check"
  | "frontend"
  | "backend"
  | "llc"
  | "llc-asm"
  | "clang"
  | "run"
  | "execute"
  | "system";

export type TaskIssue = {
  kind: TaskIssueKind;
  severity: TaskIssueSeverity;
  stage: TaskIssueStage;
  summary: string;
  detail: string;
  diagnosticCode?: string | null;
  diagnosticDomain?: string | null;
  diagnosticCategory?: string | null;
  diagnosticSchema?: string | null;
  notes?: string[] | null;
  expected?: string[] | null;
  fixits?: unknown[] | null;
  filePath?: string | null;
  line?: number | null;
  column?: number | null;
  exitCode?: number | null;
  outputChannel?: "check" | "build" | "run" | "system" | null;
  streamChannel?: "stdout" | "stderr" | "system" | string | null;
  logLineStart?: number | null;
  logLineEnd?: number | null;
  rawSnippet?: string | null;
  suggestion?: string | null;
};

export type BuildStageResult = {
  stage: string;
  command: string;
  args: string[];
  exitCode?: number | null;
  success: boolean;
  stdout: string;
  stderr: string;
  durationMs: number;
  issues?: TaskIssue[];
  resourceSummary?: ResourceUsageSummary | null;
};

export type ExecuteResult = {
  exitCode?: number | null;
  success: boolean;
  stdout: string;
  stderr: string;
  durationMs: number;
  issues?: TaskIssue[];
  resourceSummary?: ResourceUsageSummary | null;
};

export type BuildRunResult = {
  runId?: string;
  targetPath: string;
  executablePath: string;
  success: boolean;
  message: string;
  stages: BuildStageResult[];
  execution?: ExecuteResult | null;
  durationMs: number;
  issues?: TaskIssue[];
};

type TestRunDiagnostic = { code: string; message: string; stage?: string };

export type TestRunSummary = {
  process_exit_code: number | null;
  counts: {
    test_declarations: number | null;
    selected_tests: number | null;
    excluded_tests: number | null;
    main_candidates: number | null;
    main_executions: number | null;
    assertions: number | null;
    operations: number | null;
  };
} & (
  | {
      mode: "first_class";
      tests: {
        test_id: string;
        status: string;
        diagnostic_code?: string;
        failure_phase?: string;
        attachments?: { name: string; content?: string }[];
      }[];
    }
  | {
      mode: "compat_main";
      cases: {
        name: string;
        status: string;
        phases: { source_checked: boolean; harness_accepted: boolean; main_executed: boolean };
        diagnostics: TestRunDiagnostic[];
      }[];
    }
  | {
      mode: "run_error";
      execution_mode: "first_class" | "compat_main";
      stage: string;
      diagnostic: TestRunDiagnostic;
      causes: TestRunDiagnostic[];
    }
);

export type ExecutionEngineId = "aot" | "llvm_jit" | "mir";
export type ExecutionProfileId = "normal" | "deterministic" | "debug" | "const";
export type ExecutionTerminationKind =
  | "exited"
  | "signaled"
  | "timed_out"
  | "rejected"
  | "internal_failure";

export type ExecutionDiagnostic = {
  code: string;
  message: string;
  stage?: string | null;
};

export type ExecutionOutcome = {
  compatibility: {
    contract_version: string;
    compiler_version: string;
    mir_schema_version: string;
    runtime_abi_version: number;
  };
  engine: ExecutionEngineId;
  profile: ExecutionProfileId;
  target: string;
  termination: ExecutionTerminationKind;
  exit_status?: number | null;
  signal?: number | null;
  stdout: string;
  stderr: string;
  diagnostics: ExecutionDiagnostic[];
  audit: unknown[];
  timings: Array<{ stage: string; elapsed_ns: number }>;
  artifact_directory?: string | null;
  cache_key?: string | null;
  cache_status: "disabled" | "hit" | "miss" | "rebuilt";
};

export type ExecutionTaskResult = {
  runId?: string;
  targetPath: string;
  taskCompleted: boolean;
  processExitCode?: number | null;
  outcome: ExecutionOutcome;
  durationMs: number;
  issues?: TaskIssue[];
};

export type ExecutionEngineDescriptor = {
  engine: ExecutionEngineId;
  support: "supported" | "experimental" | "unavailable";
  profiles: ExecutionProfileId[];
  required_capabilities: string[];
  run_supported: boolean;
  debug_supported: boolean;
  trace_supported: boolean;
  artifact_kinds: string[];
  debug_adapter?: "lldb_dap" | "reml_mir_dap" | null;
  unavailable_reason?: string | null;
  unavailable_code?: string | null;
};

export type EngineInspectionResult = {
  descriptors: {
    schema: string;
    compatibility: ExecutionOutcome["compatibility"];
    host_target: string;
    engines: ExecutionEngineDescriptor[];
  };
  durationMs: number;
};

export type DebugBuildResult = {
  targetPath: string;
  buildDir: string;
  mirPath: string;
  llvmPath: string;
  objectPath: string;
  assemblyPath?: string | null;
  executablePath: string;
  sourceMapPath?: string | null;
  success: boolean;
  message: string;
  stages: BuildStageResult[];
  durationMs: number;
  issues?: TaskIssue[];
};

export type EditorTab = {
  path: string;
  title: string;
  content: string;
  savedContent: string;
  pinned?: boolean;
  preview?: boolean;
};

export type LspProcessState = {
  running: boolean;
  pid?: number | null;
  workspaceRoot?: string | null;
  command: string;
  args: string[];
  capabilities: LspServerCapabilities;
};

export type LspServerCapabilities = {
  hover: boolean;
  definition: boolean;
  references: boolean;
  documentSymbols: boolean;
  rename: boolean;
  formatting: boolean;
  rangeFormatting: boolean;
  codeActions: boolean;
  completion: boolean;
  semanticTokens: boolean;
  inlayHints: boolean;
  signatureHelp: boolean;
  workspaceSymbols: boolean;
  semanticTokenTypes: string[];
  semanticTokenModifiers: string[];
};

export type LspPosition = {
  line: number;
  character: number;
};

export type LspRange = {
  start: LspPosition;
  end: LspPosition;
};

export type LspDiagnosticItem = {
  range: LspRange;
  severity?: number | null;
  code?: unknown;
  source?: string | null;
  message: string;
};

export type LspDiagnosticsEvent = {
  uri: string;
  diagnostics: LspDiagnosticItem[];
  version?: number | null;
};

export type ProblemSource = "lsp" | "check" | "build" | "run" | "index";
export type DiagnosticFreshness = "running" | "fresh" | "stale" | "cleared";

export type DiagnosticOwnerState = {
  source: ProblemSource;
  owner: string;
  freshness: DiagnosticFreshness;
  updatedAt: string;
  generation?: number | null;
};

export type LspHoverResult = {
  uri: string;
  line: number;
  character: number;
  contents?: string | null;
  range?: LspRange | null;
};

export type LspDefinitionLocation = {
  uri: string;
  range: LspRange;
};

export type LspDefinitionResult = {
  uri: string;
  line: number;
  character: number;
  locations: LspDefinitionLocation[];
};

export type LspReferencesResult = LspDefinitionResult;

export type LspDocumentSymbolItem = {
  name: string;
  kind?: number | null;
  range: LspRange;
  selectionRange: LspRange;
  children: LspDocumentSymbolItem[];
};

export type LspDocumentSymbolsResult = {
  uri: string;
  symbols: LspDocumentSymbolItem[];
};

export type ReferenceListItem = {
  key: string;
  uri: string;
  path: string;
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
};

export type LspRenameResult = {
  uri: string;
  line: number;
  character: number;
  edit?: unknown;
};

export type LspFormattingResult = {
  uri: string;
  edits: unknown[];
};

export type LspCodeActionsResult = {
  uri: string;
  line: number;
  character: number;
  actions: unknown[];
};

export type LspCompletionItem = {
  label: string;
  detail?: string | null;
  documentation?: string | null;
  insertText?: string | null;
  filterText?: string | null;
  sortText?: string | null;
  textEdit?: LspCompletionEdit | null;
  additionalTextEdits?: LspCompletionEdit[];
};

export type LspCompletionEdit = { range: LspRange; newText: string };

export type LspCompletionResult = {
  uri: string;
  line: number;
  character: number;
  items: LspCompletionItem[];
};

export type LspRawResult = {
  method: string;
  result?: unknown;
};

export type ProblemEntry = {
  key: string;
  uri: string;
  path: string;
  source: ProblemSource;
  sourceLabel: string;
  freshness: DiagnosticFreshness;
  updatedAt?: string | null;
  generation?: number | null;
  taskStage?: TaskIssueStage | null;
  kind?: string | null;
  diagnosticCode?: string | null;
  diagnosticDomain?: string | null;
  diagnosticCategory?: string | null;
  diagnosticSchema?: string | null;
  notes?: string[] | null;
  expected?: string[] | null;
  fixits?: unknown[] | null;
  severity?: number | null;
  message: string;
  detail?: string | null;
  suggestion?: string | null;
  outputChannel?: "check" | "build" | "run" | "system" | null;
  streamChannel?: "stdout" | "stderr" | "system" | string | null;
  runId?: string | null;
  logLineStart?: number | null;
  logLineEnd?: number | null;
  range: LspRange;
};
