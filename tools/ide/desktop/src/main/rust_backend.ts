import { once } from "node:events";
import { EventEmitter } from "node:events";
import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { app } from "electron";
import type {
  GitCommitFileDiffResult,
  GitCommitFilesResult,
  GitGraphOptions,
  GitGraphResult,
} from "../shared/gitGraphModel";

type BackendRequest = {
  id: string;
  method: string;
  params?: Record<string, unknown>;
};

type BackendResponse = {
  id: string;
  ok: boolean;
  result?: unknown;
  error?: string;
};

type BackendEvent = {
  kind: "event";
  event: string;
  payload: unknown;
};

type BackendHealth = {
  name: string;
  protocolVersion: number;
  status: string;
};

type WorkspaceSelection = {
  rootPath: string;
};

type WorkspaceTreeNode = {
  name: string;
  path: string;
  isDir: boolean;
  children: WorkspaceTreeNode[];
};

type WorkspaceFileSearchResult = {
  path: string;
  name: string;
  score: number;
};

type WorkspaceTextSearchResult = {
  path: string;
  line: number;
  column: number;
  preview: string;
};

type ProjectIndexedSymbol = {
  name: string;
  kind: string;
  namespace: string;
  qualifiedName: string;
  path: string;
  line: number;
  column: number;
  containerName?: string | null;
};

type ProjectModuleDependency = {
  fromModule: string;
  toModule: string;
  fromPath: string;
  line: number;
  column: number;
  kind: string;
  alias?: string | null;
};

type ProjectIndexStatus = {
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

type ProjectIndexBuildResult = ProjectIndexStatus & {
  rootPath: string;
  builtAtUnixMs: number;
  symbols: ProjectIndexedSymbol[];
  moduleDependencies: ProjectModuleDependency[];
};

type ProjectIndexBenchmarkResult = {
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

type ProjectIndexMutationResult = {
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

type ProjectIndexIncrementalBenchmarkResult = {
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

type ProjectSymbolSearchResult = {
  symbols: ProjectIndexedSymbol[];
};

type ProjectIndexedLocation = {
  uri: string;
  path: string;
  range: LspRange;
};

type ProjectReferenceSearchResult = {
  symbol: string;
  locations: ProjectIndexedLocation[];
};

type ProjectRenamePreviewResult = {
  symbol: string;
  edit: unknown;
  locationCount: number;
};

type GitStatusEntry = {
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

type GitBranchDetail = {
  name?: string | null;
  upstream?: string | null;
  ahead: number;
  behind: number;
  detached: boolean;
};

type GitStatusCounts = {
  staged: number;
  unstaged: number;
  untracked: number;
  conflicted: number;
  renamed: number;
  deleted: number;
};

type GitStatusResult = {
  isRepository: boolean;
  branch?: string | null;
  branchDetail: GitBranchDetail;
  counts: GitStatusCounts;
  entries: GitStatusEntry[];
};

type GitDiffResult = {
  path: string;
  diff: string;
};

type GitFileContentResult = {
  path: string;
  content: string;
};

type GitCommandResult = {
  success: boolean;
  stdout: string;
  stderr: string;
};

type WorkspacePathResult = {
  path: string;
};

type OpenDocumentResult = {
  path: string;
  content: string;
};

type SaveDocumentResult = {
  path: string;
};

type CheckResult = {
  targetPath: string;
  exitCode?: number | null;
  success: boolean;
  stdout: string;
  stderr: string;
  durationMs: number;
  issues?: TaskIssue[];
};

type TaskIssueKind =
  | "compiler_diagnostic"
  | "tool_error"
  | "linker_error"
  | "runtime_error"
  | "panic"
  | "system_error";

type TaskIssueSeverity = "error" | "warning" | "info";

type TaskIssueStage =
  | "check"
  | "frontend"
  | "backend"
  | "llc"
  | "llc-asm"
  | "clang"
  | "run"
  | "system";

type TaskIssue = {
  kind: TaskIssueKind;
  severity: TaskIssueSeverity;
  stage: TaskIssueStage;
  summary: string;
  detail: string;
  filePath?: string | null;
  line?: number | null;
  column?: number | null;
  exitCode?: number | null;
  rawSnippet?: string | null;
  suggestion?: string | null;
};

type BuildStageResult = {
  stage: string;
  command: string;
  args: string[];
  exitCode?: number | null;
  success: boolean;
  stdout: string;
  stderr: string;
  durationMs: number;
  issues?: TaskIssue[];
  resourceSummary?: unknown;
};

type ExecuteResult = {
  exitCode?: number | null;
  success: boolean;
  stdout: string;
  stderr: string;
  durationMs: number;
  issues?: TaskIssue[];
  resourceSummary?: unknown;
};

type BuildRunResult = {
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

type DebugBuildResult = {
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

type RunConfigurationOptions = {
  args?: string[];
  env?: Record<string, string>;
  cwd?: string;
  stdin?: string;
  timeoutMs?: number;
};

type DebugBuildOptions = RunConfigurationOptions & {
  keepArtifacts?: boolean;
  emitAssembly?: boolean;
  debugInfo?: boolean;
  optimization?: string;
};

type LspProcessState = {
  running: boolean;
  pid?: number | null;
  workspaceRoot?: string | null;
  command: string;
  args: string[];
};

type LspPosition = {
  line: number;
  character: number;
};

type LspRange = {
  start: LspPosition;
  end: LspPosition;
};

type LspDiagnosticItem = {
  range: LspRange;
  severity?: number | null;
  code?: unknown;
  source?: string | null;
  message: string;
};

type LspDiagnosticsEvent = {
  uri: string;
  diagnostics: LspDiagnosticItem[];
  version?: number | null;
};

type LspHoverResult = {
  uri: string;
  line: number;
  character: number;
  contents?: string | null;
  range?: LspRange | null;
};

type LspDefinitionLocation = {
  uri: string;
  range: LspRange;
};

type LspDefinitionResult = {
  uri: string;
  line: number;
  character: number;
  locations: LspDefinitionLocation[];
};

type LspReferencesResult = LspDefinitionResult;

type LspDocumentSymbolItem = {
  name: string;
  kind?: number | null;
  range: LspRange;
  selectionRange: LspRange;
  children: LspDocumentSymbolItem[];
};

type LspDocumentSymbolsResult = {
  uri: string;
  symbols: LspDocumentSymbolItem[];
};

type LspRenameResult = {
  uri: string;
  line: number;
  character: number;
  edit?: unknown;
};

type LspFormattingResult = {
  uri: string;
  edits: unknown[];
};

type LspCodeActionsResult = {
  uri: string;
  line: number;
  character: number;
  actions: unknown[];
};

type LspCompletionItem = {
  label: string;
  detail?: string | null;
  documentation?: string | null;
  insertText?: string | null;
  filterText?: string | null;
  sortText?: string | null;
  textEdit?: unknown;
  additionalTextEdits?: unknown[];
};

type LspCompletionResult = {
  uri: string;
  line: number;
  character: number;
  items: LspCompletionItem[];
};

type LspRawResult = {
  method?: string;
  command?: string;
  result?: unknown;
};

let backendProcess: ChildProcessWithoutNullStreams | null = null;
let executionTaskProcess: ChildProcessWithoutNullStreams | null = null;
let executionTaskRunId: string | null = null;
let nextRequestId = 1;
let readBuffer = "";
const backendEvents = new EventEmitter();
const pendingRequests = new Map<
  string,
  {
    resolve: (value: unknown) => void;
    reject: (error: Error) => void;
  }
>();

function backendManifestPath() {
  const candidates = [
    resolve(app.getAppPath(), "rust/Cargo.toml"),
    resolve(app.getAppPath(), "../../rust/Cargo.toml"),
  ];
  return candidates.find((candidate) => existsSync(candidate)) ?? candidates[0];
}

function bundledToolchainRoot() {
  return resolve(process.resourcesPath, "reml-toolchain");
}

function bundledBackendCandidates() {
  const extension = process.platform === "win32" ? ".exe" : "";
  return ["reml_ide_backend", "reml_ide_prototype_v5_backend"].map((name) =>
    resolve(bundledToolchainRoot(), "bin", `${name}${extension}`),
  );
}

function bundledToolPath(name: string) {
  const executable = process.platform === "win32" ? `${name}.exe` : name;
  return resolve(bundledToolchainRoot(), "bin", executable);
}

function createBackendEnvironment() {
  const toolchainRoot = bundledToolchainRoot();
  const binDir = resolve(toolchainRoot, "bin");
  const libDir = resolve(toolchainRoot, "lib");
  const pathSeparator = process.platform === "win32" ? ";" : ":";
  const repoRoot = resolve(app.getAppPath(), "../../..");
  const preferExisting = (bundled: string, repository: string) => existsSync(bundled) ? bundled : repository;
  const frontend = preferExisting(
    bundledToolPath("reml_frontend"),
    resolve(repoRoot, "compiler/frontend/target/debug/reml_frontend"),
  );
  const backend = preferExisting(
    bundledToolPath("reml_backend"),
    resolve(repoRoot, "compiler/backend/llvm/target/debug/reml_backend"),
  );
  const reml = preferExisting(
    bundledToolPath("reml"),
    resolve(repoRoot, "tools/reml/target/debug/reml"),
  );
  const nativeRuntime = preferExisting(
    resolve(libDir, "libreml_runtime_native.a"),
    resolve(repoRoot, "runtime/native/build/libreml_runtime.a"),
  );
  const rustRuntime = preferExisting(
    resolve(libDir, "libreml_runtime_rust.a"),
    resolve(repoRoot, "runtime/target/debug/libreml_runtime.a"),
  );

  return {
    ...process.env,
    REML_IDE_TOOLCHAIN_ROOT: toolchainRoot,
    REML_IDE_LSP_BIN: process.env.REML_IDE_LSP_BIN ?? frontend,
    REML_FRONTEND: process.env.REML_FRONTEND ?? frontend,
    REML_BACKEND: process.env.REML_BACKEND ?? backend,
    REML_IDE_REML_BIN: process.env.REML_IDE_REML_BIN ?? reml,
    REML_RUNTIME_PATH: process.env.REML_RUNTIME_PATH ?? nativeRuntime,
    REML_RUST_RUNTIME_PATH: process.env.REML_RUST_RUNTIME_PATH ?? rustRuntime,
    PATH: [binDir, process.env.PATH ?? ""].filter(Boolean).join(pathSeparator),
  };
}

function createBackendSpawnSpec() {
  const bundledBackend = bundledBackendCandidates().find((candidate) => existsSync(candidate));
  if (app.isPackaged && bundledBackend) {
    return {
      command: bundledBackend,
      args: [] as string[],
      cwd: dirname(bundledBackend),
      env: createBackendEnvironment(),
    };
  }

  const manifestPath = backendManifestPath();
  return {
    command: "cargo",
    args: ["run", "--quiet", "--manifest-path", manifestPath],
    cwd: app.getAppPath(),
    env: createBackendEnvironment(),
  };
}

function createRequest(method: string, params?: Record<string, unknown>): BackendRequest {
  return {
    id: `req-${nextRequestId++}`,
    method,
    params,
  };
}

function handleStdout(chunk: string) {
  readBuffer += chunk;

  let newlineIndex = readBuffer.indexOf("\n");
  while (newlineIndex >= 0) {
    const line = readBuffer.slice(0, newlineIndex).trim();
    readBuffer = readBuffer.slice(newlineIndex + 1);

    if (line.length > 0) {
      handleLine(line);
    }

    newlineIndex = readBuffer.indexOf("\n");
  }
}

function handleLine(line: string) {
  let message: BackendResponse | BackendEvent;
  try {
    message = JSON.parse(line) as BackendResponse | BackendEvent;
  } catch (error) {
    console.warn("[reml-ide] failed to parse backend line", line, error);
    return;
  }

  if ("kind" in message && message.kind === "event") {
    backendEvents.emit("event", message);
    return;
  }

  const response = message as BackendResponse;
  const pending = pendingRequests.get(response.id);
  if (!pending) {
    return;
  }

  pendingRequests.delete(response.id);
  if (response.ok) {
    pending.resolve(response.result);
    return;
  }

  pending.reject(new Error(response.error ?? "backend request failed"));
}

function rejectAllPending(reason: string, reject = true) {
  for (const [id, pending] of pendingRequests.entries()) {
    if (reject) {
      pending.reject(new Error(reason));
    }
    pendingRequests.delete(id);
  }
}

export async function ensureRustBackendReady() {
  if (backendProcess && backendProcess.exitCode === null && !backendProcess.killed) {
    return;
  }

  const spawnSpec = createBackendSpawnSpec();
  backendProcess = spawn(spawnSpec.command, spawnSpec.args, {
    cwd: spawnSpec.cwd,
    stdio: "pipe",
    env: spawnSpec.env,
  });

  backendProcess.stdout.setEncoding("utf8");
  backendProcess.stderr.setEncoding("utf8");
  backendProcess.stdout.on("data", (chunk: string) => {
    handleStdout(chunk);
  });
  backendProcess.stderr.on("data", (chunk: string) => {
    console.error("[reml-ide][rust]", chunk.trim());
  });
  backendProcess.on("exit", (code, signal) => {
    rejectAllPending(`backend exited (code=${String(code)}, signal=${String(signal)})`);
    backendProcess = null;
  });

  await once(backendProcess.stdout, "data");
}

export function rustBackendProcessInfo() {
  if (!backendProcess || backendProcess.exitCode !== null || backendProcess.killed) {
    return null;
  }
  return {
    pid: backendProcess.pid ?? null,
  };
}

async function sendRequest(method: string, params?: Record<string, unknown>) {
  await ensureRustBackendReady();
  if (!backendProcess) {
    throw new Error("backend process is not running");
  }

  const request = createRequest(method, params);
  const payload = `${JSON.stringify(request)}\n`;

  const responsePromise = new Promise<unknown>((resolve, reject) => {
    pendingRequests.set(request.id, { resolve, reject });
  });

  backendProcess.stdin.write(payload);
  return responsePromise;
}

export async function healthCheck() {
  const result = await sendRequest("health.check");
  return result as BackendHealth;
}

export async function workspaceOpen(path: string) {
  const result = await sendRequest("workspace.open", { path });
  return result as WorkspaceSelection;
}

export async function workspaceListTree(rootPath: string) {
  const result = await sendRequest("workspace.listTree", { rootPath });
  return result as WorkspaceTreeNode[];
}

export async function workspaceListChildren(rootPath: string, parentPath: string) {
  const result = await sendRequest("workspace.listChildren", { rootPath, parentPath });
  return result as WorkspaceTreeNode[];
}

export async function workspaceCreateFile(rootPath: string, parentPath: string, name: string) {
  const result = await sendRequest("workspace.createFile", { rootPath, parentPath, name });
  return result as WorkspacePathResult;
}

export async function workspaceCreateDirectory(
  rootPath: string,
  parentPath: string,
  name: string,
) {
  const result = await sendRequest("workspace.createDirectory", { rootPath, parentPath, name });
  return result as WorkspacePathResult;
}

export async function workspaceDeleteEntry(rootPath: string, targetPath: string) {
  await sendRequest("workspace.deleteEntry", { rootPath, targetPath });
}

export async function workspaceRenameEntry(
  rootPath: string,
  targetPath: string,
  newName: string,
) {
  const result = await sendRequest("workspace.renameEntry", { rootPath, targetPath, newName });
  return result as WorkspacePathResult;
}

export async function workspaceSearchFiles(
  rootPath: string,
  query = "",
  maxResults = 120,
) {
  const result = await sendRequest("workspace.searchFiles", {
    rootPath,
    query,
    maxResults,
  });
  return result as WorkspaceFileSearchResult[];
}

export async function workspaceSearchText(
  rootPath: string,
  query: string,
  caseSensitive = false,
  wholeWord = false,
  maxResults = 120,
) {
  const result = await sendRequest("workspace.searchText", {
    rootPath,
    query,
    caseSensitive,
    wholeWord,
    maxResults,
  });
  return result as WorkspaceTextSearchResult[];
}

export async function projectIndexBuild(rootPath: string) {
  const result = await sendRequest("projectIndex.build", { rootPath });
  return result as ProjectIndexBuildResult;
}

export async function projectIndexStatus() {
  const result = await sendRequest("projectIndex.status");
  return result as ProjectIndexStatus;
}

export async function projectIndexBenchmark(rootPath: string, iterations = 3) {
  const result = await sendRequest("projectIndex.benchmark", { rootPath, iterations });
  return result as ProjectIndexBenchmarkResult;
}

export async function projectIndexUpdateFile(
  rootPath: string,
  path: string,
  content?: string,
) {
  const result = await sendRequest("projectIndex.updateFile", { rootPath, path, content });
  return result as ProjectIndexMutationResult;
}

export async function projectIndexRemoveFile(rootPath: string, path: string) {
  const result = await sendRequest("projectIndex.removeFile", { rootPath, path });
  return result as ProjectIndexMutationResult;
}

export async function projectIndexBenchmarkIncremental(
  rootPath: string,
  path: string,
  content: string,
  iterations = 5,
) {
  const result = await sendRequest("projectIndex.benchmarkIncremental", {
    rootPath,
    path,
    content,
    iterations,
  });
  return result as ProjectIndexIncrementalBenchmarkResult;
}

export async function projectIndexSearchSymbols(query = "", maxResults = 120) {
  const result = await sendRequest("projectIndex.searchSymbols", {
    query,
    maxResults,
  });
  return result as ProjectSymbolSearchResult;
}

export async function projectIndexSearchReferences(
  rootPath: string,
  symbol: string,
  maxResults = 1000,
  target?: { path: string; line: number; character: number },
) {
  const result = await sendRequest("projectIndex.searchReferences", {
    rootPath,
    symbol,
    maxResults,
    targetPath: target?.path,
    targetLine: target?.line,
    targetCharacter: target?.character,
  });
  return result as ProjectReferenceSearchResult;
}

export async function projectIndexRenamePreview(
  rootPath: string,
  symbol: string,
  newName: string,
  maxResults = 1000,
  target?: { path: string; line: number; character: number },
) {
  const result = await sendRequest("projectIndex.renamePreview", {
    rootPath,
    symbol,
    newName,
    maxResults,
    targetPath: target?.path,
    targetLine: target?.line,
    targetCharacter: target?.character,
  });
  return result as ProjectRenamePreviewResult;
}

export async function gitStatus(rootPath: string) {
  const result = await sendRequest("git.status", { rootPath });
  return result as GitStatusResult;
}

export async function gitGraph(rootPath: string, options: GitGraphOptions = {}) {
  const result = await sendRequest("git.graph", { rootPath, options });
  return result as GitGraphResult;
}

export async function gitCommitFiles(rootPath: string, commitHash: string) {
  const result = await sendRequest("git.commitFiles", { rootPath, commitHash });
  return result as GitCommitFilesResult;
}

export async function gitCommitFileDiff(rootPath: string, commitHash: string, path: string) {
  const result = await sendRequest("git.commitFileDiff", { rootPath, commitHash, path });
  return result as GitCommitFileDiffResult;
}

export async function gitDiff(rootPath: string, path: string, staged = false) {
  const result = await sendRequest("git.diff", { rootPath, path, staged });
  return result as GitDiffResult;
}

export async function gitShowFile(rootPath: string, path: string, revision = "HEAD") {
  const result = await sendRequest("git.showFile", { rootPath, path, revision });
  return result as GitFileContentResult;
}

export async function gitStage(rootPath: string, path: string) {
  const result = await sendRequest("git.stage", { rootPath, path });
  return result as GitCommandResult;
}

export async function gitStageAll(rootPath: string) {
  const result = await sendRequest("git.stageAll", { rootPath });
  return result as GitCommandResult;
}

export async function gitUnstage(rootPath: string, path: string) {
  const result = await sendRequest("git.unstage", { rootPath, path });
  return result as GitCommandResult;
}

export async function gitUnstageAll(rootPath: string) {
  const result = await sendRequest("git.unstageAll", { rootPath });
  return result as GitCommandResult;
}

export async function gitDiscard(rootPath: string, path: string, untracked = false) {
  const result = await sendRequest("git.discard", { rootPath, path, untracked });
  return result as GitCommandResult;
}

export async function gitApplyPatch(
  rootPath: string,
  patch: string,
  staged = false,
  reverse = false,
) {
  const result = await sendRequest("git.applyPatch", { rootPath, patch, staged, reverse });
  return result as GitCommandResult;
}

export async function gitCommit(rootPath: string, message: string) {
  const result = await sendRequest("git.commit", { rootPath, message });
  return result as GitCommandResult;
}

export async function documentOpen(path: string) {
  const result = await sendRequest("document.open", { path });
  return result as OpenDocumentResult;
}

export async function documentSave(path: string, content: string) {
  const result = await sendRequest("document.save", { path, content });
  return result as SaveDocumentResult;
}

export async function taskRunCheck(targetPath: string) {
  const result = await sendRequest("task.runCheck", { targetPath });
  return result as CheckResult;
}

export async function taskBuildRun(targetPath: string, options?: RunConfigurationOptions) {
  const result = await sendRequest("task.buildRun", { targetPath, options });
  return result as BuildRunResult;
}

export async function taskEngineInspect() {
  return sendRequest("task.engineInspect", {});
}

export async function taskExecute(targetPath: string, options: unknown, runId?: string | null) {
  return runExecutionTask("task.execute", { targetPath, options }, runId);
}

export async function taskRunTests(targetPath: string, workingDirectory: string | null, compatMain: boolean) {
  return runExecutionTask("task.runTests", { targetPath, workingDirectory, compatMain });
}

async function runExecutionTask(method: string, params: Record<string, unknown>, runId?: string | null) {
  if (executionTaskProcess && executionTaskProcess.exitCode === null && !executionTaskProcess.killed) {
    throw new Error("another execution task is already running");
  }

  const spawnSpec = createBackendSpawnSpec();
  const process = spawn(spawnSpec.command, spawnSpec.args, {
    cwd: spawnSpec.cwd,
    stdio: "pipe",
    env: spawnSpec.env,
  });
  executionTaskProcess = process;
  executionTaskRunId = runId ?? null;
  process.stdout.setEncoding("utf8");
  process.stderr.setEncoding("utf8");
  const request = createRequest(method, params);
  let buffer = "";
  let stderr = "";
  let settled = false;

  return new Promise<unknown>((resolvePromise, rejectPromise) => {
    const finish = (action: () => void) => {
      if (settled) {
        return;
      }
      settled = true;
      if (executionTaskProcess === process) {
        executionTaskProcess = null;
        executionTaskRunId = null;
      }
      action();
    };
    const consumeLine = (line: string) => {
      let message: BackendResponse | BackendEvent;
      try {
        message = JSON.parse(line) as BackendResponse | BackendEvent;
      } catch (error) {
        finish(() => rejectPromise(new Error(`execution backend response is invalid: ${String(error)}`)));
        return;
      }
      if ("kind" in message && message.kind === "event") {
        backendEvents.emit("event", message);
        return;
      }
      const response = message as BackendResponse;
      if (response.id !== request.id) {
        return;
      }
      finish(() => response.ok
        ? resolvePromise(response.result)
        : rejectPromise(new Error(response.error ?? "execution backend request failed")));
    };

    process.stdout.on("data", (chunk: string) => {
      buffer += chunk;
      let newlineIndex = buffer.indexOf("\n");
      while (newlineIndex >= 0) {
        const line = buffer.slice(0, newlineIndex).trim();
        buffer = buffer.slice(newlineIndex + 1);
        if (line) {
          consumeLine(line);
        }
        newlineIndex = buffer.indexOf("\n");
      }
    });
    process.stderr.on("data", (chunk: string) => {
      stderr += chunk;
    });
    process.on("error", (error) => {
      finish(() => rejectPromise(error));
    });
    process.on("exit", (code, signal) => {
      finish(() => rejectPromise(new Error(
        `execution backend exited before responding (code=${String(code)}, signal=${String(signal)})${stderr.trim() ? `: ${stderr.trim()}` : ""}`,
      )));
    });
    process.stdin.end(`${JSON.stringify(request)}\n`);
  });
}

export function executionTaskProcessInfo() {
  return executionTaskProcess?.pid
    ? { pid: executionTaskProcess.pid, runId: executionTaskRunId }
    : null;
}

export async function taskDebugBuild(targetPath: string, options?: DebugBuildOptions) {
  const result = await sendRequest("task.debugBuild", { targetPath, options });
  return result as DebugBuildResult;
}

export function taskCancel(runId?: string | null) {
  if (runId && executionTaskRunId && runId !== executionTaskRunId) {
    return false;
  }
  if (executionTaskProcess && executionTaskProcess.exitCode === null && !executionTaskProcess.killed) {
    executionTaskProcess.kill();
    return true;
  }
  return false;
}

export async function lspStart(workspaceRoot: string) {
  const result = await sendRequest("lsp.start", { workspaceRoot });
  return result as LspProcessState;
}

export async function lspState() {
  const result = await sendRequest("lsp.state");
  return result as LspProcessState;
}

export async function lspNotifyDidOpen(path: string, content: string, languageId?: string) {
  return sendRequest("lsp.notifyDidOpen", { path, content, languageId });
}

export async function lspNotifyDidChange(path: string, content: string) {
  return sendRequest("lsp.notifyDidChange", { path, content });
}

export async function lspNotifyDidSave(path: string, content?: string) {
  return sendRequest("lsp.notifyDidSave", { path, content });
}

export async function lspNotifyDidClose(path: string) {
  return sendRequest("lsp.notifyDidClose", { path });
}

export async function lspDrainDiagnostics() {
  const result = await sendRequest("lsp.drainDiagnostics");
  return result as LspDiagnosticsEvent[];
}

export async function lspRequestHover(path: string, line: number, character: number) {
  const result = await sendRequest("lsp.requestHover", { path, line, character });
  return result as LspHoverResult;
}

export async function lspRequestDefinition(path: string, line: number, character: number) {
  const result = await sendRequest("lsp.requestDefinition", { path, line, character });
  return result as LspDefinitionResult;
}

export async function lspRequestReferences(path: string, line: number, character: number) {
  const result = await sendRequest("lsp.requestReferences", { path, line, character });
  return result as LspReferencesResult;
}

export async function lspRequestDocumentSymbols(path: string) {
  const result = await sendRequest("lsp.requestDocumentSymbols", { path });
  return result as LspDocumentSymbolsResult;
}

export async function lspRequestRename(
  path: string,
  line: number,
  character: number,
  newName: string,
) {
  const result = await sendRequest("lsp.requestRename", { path, line, character, newName });
  return result as LspRenameResult;
}

export async function lspRequestFormatting(path: string) {
  const result = await sendRequest("lsp.requestFormatting", { path });
  return result as LspFormattingResult;
}

export async function lspRequestRangeFormatting(
  path: string,
  startLine: number,
  startCharacter: number,
  endLine: number,
  endCharacter: number,
) {
  const result = await sendRequest("lsp.requestRangeFormatting", {
    path,
    startLine,
    startCharacter,
    endLine,
    endCharacter,
  });
  return result as LspFormattingResult;
}

export async function lspRequestCodeActions(path: string, line: number, character: number) {
  const result = await sendRequest("lsp.requestCodeActions", { path, line, character });
  return result as LspCodeActionsResult;
}

export async function lspRequestCommandDryRun(command: string, argumentsValue?: unknown[]) {
  const result = await sendRequest("lsp.requestCommandDryRun", {
    command,
    arguments: Array.isArray(argumentsValue) ? argumentsValue : [],
  });
  return result as LspRawResult;
}

export async function lspRequestCompletion(path: string, line: number, character: number) {
  const result = await sendRequest("lsp.requestCompletion", { path, line, character });
  return result as LspCompletionResult;
}

export async function lspRequestSignatureHelp(path: string, line: number, character: number) {
  return sendRequest("lsp.requestSignatureHelp", { path, line, character });
}

export async function lspRequestInlayHints(path: string) {
  return sendRequest("lsp.requestInlayHints", { path });
}

export async function lspRequestSemanticTokens(path: string) {
  return sendRequest("lsp.requestSemanticTokens", { path });
}

export async function lspRequestWorkspaceSymbols(query: string) {
  return sendRequest("lsp.requestWorkspaceSymbols", { query });
}

export async function lspRequestExecuteCommand(command: string, argumentsValue: unknown[] = []) {
  return sendRequest("lsp.requestExecuteCommand", { command, arguments: argumentsValue });
}

export async function disposeRustBackend(options?: { rejectPending?: boolean }) {
  if (executionTaskProcess) {
    executionTaskProcess.kill();
    executionTaskProcess = null;
    executionTaskRunId = null;
  }
  if (!backendProcess) {
    return;
  }

  backendProcess.kill();
  backendProcess = null;
  rejectAllPending("backend disposed", options?.rejectPending ?? true);
}

export function onBackendEvent(listener: (event: BackendEvent) => void) {
  backendEvents.on("event", listener);
  return () => backendEvents.off("event", listener);
}
