import type {
  BuildRunResult,
  CheckResult,
  DebugBuildResult,
  EngineInspectionResult,
  ExecutionTaskResult,
  TestRunSummary,
  DebugEvaluateResult,
  DebugDisassembleResult,
  DebugArtifactLocationPreview,
  DebugEvent,
  DebugBreakpointInput,
  DebugLaunchConfig,
  DebugScope,
  DebugSessionSnapshot,
  DebugSetBreakpointsResult,
  DebugStackFrame,
  DebugVariable,
  GitCommandResult,
  GitCommitFileDiffResult,
  GitCommitFilesResult,
  GitDiffResult,
  GitFileContentResult,
  GitGraphOptions,
  GitGraphResult,
  GitStatusResult,
  OpenDocumentResult,
  SaveDocumentResult,
  LspCompletionResult,
  LspCodeActionsResult,
  LspDefinitionResult,
  LspDiagnosticsEvent,
  LspDocumentSymbolsResult,
  LspFormattingResult,
  LspHoverResult,
  LspProcessState,
  LspRawResult,
  LspReferencesResult,
  LspRenameResult,
  WorkspaceSelection,
  WorkspacePathResult,
  WorkspaceFileSearchResult,
  WorkspaceTextSearchResult,
  ProjectIndexBuildResult,
  ProjectIndexBenchmarkResult,
  ProjectIndexIncrementalBenchmarkResult,
  ProjectIndexMutationResult,
  ProjectIndexStatus,
  ProjectReferenceSearchResult,
  ProjectRenamePreviewResult,
  ProjectSymbolSearchResult,
  BackendEvent,
  WorkspaceTreeNode,
} from "./types";
import type { RemlIDESettingsPatch, RemlIDEUserSettings } from "../../shared/settingsSchema";
import type {
  ResourceProcessSummary,
  ResourceSnapshot,
} from "../../shared/resourceMonitorModel";

export type BackendHealth = {
  name: string;
  protocolVersion: number;
  status: string;
};

export async function healthCheck() {
  return window.remlIDE.health.check() as Promise<BackendHealth>;
}

export async function workspaceOpen(path: string) {
  return window.remlIDE.workspace.open(path) as Promise<WorkspaceSelection>;
}

export async function workspaceSelectFolder() {
  return window.remlIDE.workspace.selectFolder();
}

export async function workspaceListTree(rootPath: string) {
  return window.remlIDE.workspace.listTree(rootPath) as Promise<WorkspaceTreeNode[]>;
}

export async function workspaceListChildren(rootPath: string, parentPath: string) {
  return window.remlIDE.workspace.listChildren(rootPath, parentPath) as Promise<WorkspaceTreeNode[]>;
}

export async function workspaceCreateFile(rootPath: string, parentPath: string, name: string) {
  return window.remlIDE.workspace.createFile(
    rootPath,
    parentPath,
    name,
  ) as Promise<WorkspacePathResult>;
}

export async function workspaceCreateDirectory(
  rootPath: string,
  parentPath: string,
  name: string,
) {
  return window.remlIDE.workspace.createDirectory(
    rootPath,
    parentPath,
    name,
  ) as Promise<WorkspacePathResult>;
}

export async function workspaceDeleteEntry(rootPath: string, targetPath: string) {
  return window.remlIDE.workspace.deleteEntry(rootPath, targetPath);
}

export async function workspaceRenameEntry(
  rootPath: string,
  targetPath: string,
  newName: string,
) {
  return window.remlIDE.workspace.renameEntry(
    rootPath,
    targetPath,
    newName,
  ) as Promise<WorkspacePathResult>;
}

export async function workspaceSearchFiles(
  rootPath: string,
  query = "",
  maxResults = 120,
) {
  return window.remlIDE.workspace.searchFiles(
    rootPath,
    query,
    maxResults,
  ) as Promise<WorkspaceFileSearchResult[]>;
}

export async function workspaceSearchText(
  rootPath: string,
  query: string,
  caseSensitive = false,
  wholeWord = false,
  maxResults = 120,
) {
  return window.remlIDE.workspace.searchText(
    rootPath,
    query,
    caseSensitive,
    wholeWord,
    maxResults,
  ) as Promise<WorkspaceTextSearchResult[]>;
}

export async function projectIndexBuild(rootPath: string) {
  return window.remlIDE.projectIndex.build(rootPath) as Promise<ProjectIndexBuildResult>;
}

export async function projectIndexStatus() {
  return window.remlIDE.projectIndex.status() as Promise<ProjectIndexStatus>;
}

export async function projectIndexBenchmark(rootPath: string, iterations = 3) {
  return window.remlIDE.projectIndex.benchmark(
    rootPath,
    iterations,
  ) as Promise<ProjectIndexBenchmarkResult>;
}

export async function projectIndexUpdateFile(
  rootPath: string,
  path: string,
  content?: string,
) {
  return window.remlIDE.projectIndex.updateFile(
    rootPath,
    path,
    content,
  ) as Promise<ProjectIndexMutationResult>;
}

export async function projectIndexRemoveFile(rootPath: string, path: string) {
  return window.remlIDE.projectIndex.removeFile(rootPath, path) as Promise<ProjectIndexMutationResult>;
}

export async function projectIndexBenchmarkIncremental(
  rootPath: string,
  path: string,
  content: string,
  iterations = 5,
) {
  return window.remlIDE.projectIndex.benchmarkIncremental(
    rootPath,
    path,
    content,
    iterations,
  ) as Promise<ProjectIndexIncrementalBenchmarkResult>;
}

export async function projectIndexSearchSymbols(query = "", maxResults = 120) {
  return window.remlIDE.projectIndex.searchSymbols(
    query,
    maxResults,
  ) as Promise<ProjectSymbolSearchResult>;
}

export async function projectIndexSearchReferences(
  rootPath: string,
  symbol: string,
  maxResults = 1000,
  target?: { path: string; line: number; character: number },
) {
  return window.remlIDE.projectIndex.searchReferences(
    rootPath,
    symbol,
    maxResults,
    target,
  ) as Promise<ProjectReferenceSearchResult>;
}

export async function projectIndexRenamePreview(
  rootPath: string,
  symbol: string,
  newName: string,
  maxResults = 1000,
  target?: { path: string; line: number; character: number },
) {
  return window.remlIDE.projectIndex.renamePreview(
    rootPath,
    symbol,
    newName,
    maxResults,
    target,
  ) as Promise<ProjectRenamePreviewResult>;
}

export function onBackendEvent(callback: (event: BackendEvent) => void) {
  return window.remlIDE.events.onBackendEvent(callback as (event: unknown) => void);
}

export function onAppCommand(callback: (command: string) => void) {
  return window.remlIDE.events.onAppCommand(callback);
}

export type WorkspaceFileChangedEvent = {
  rootPath: string;
  path: string;
  eventType: string;
  exists?: boolean;
  isDir?: boolean;
};

export function onWorkspaceFileChanged(callback: (event: WorkspaceFileChangedEvent) => void) {
  return window.remlIDE.events.onWorkspaceFileChanged(callback as (event: unknown) => void);
}

export function onWorkspaceOpenFolder(callback: (path: string) => void) {
  return window.remlIDE.events.onWorkspaceOpenFolder(callback);
}

export type TabContextCommandEvent = {
  action:
    | "open"
    | "togglePinned"
    | "close"
    | "closeOthers"
    | "closeToRight"
    | "closeSaved";
  path: string;
};

export async function showTabContextMenu(path: string, pinned: boolean) {
  return window.remlIDE.tab.showContextMenu(path, pinned);
}

export function onTabContextCommand(callback: (event: TabContextCommandEvent) => void) {
  return window.remlIDE.events.onTabContextCommand(
    callback as (event: { action: string; path: string }) => void,
  );
}

export async function documentOpen(path: string) {
  return window.remlIDE.document.open(path) as Promise<OpenDocumentResult>;
}

export async function documentSave(path: string, content: string) {
  return window.remlIDE.document.save(path, content) as Promise<SaveDocumentResult>;
}

export async function runConfigSave(rootPath: string, content: string) {
  return window.remlIDE.runConfig.save(rootPath, content) as Promise<SaveDocumentResult>;
}

export async function taskRunCheck(targetPath: string) {
  return window.remlIDE.task.runCheck(targetPath) as Promise<CheckResult>;
}

export async function taskRunTests(targetPath: string, workingDirectory: string | null, compatMain: boolean) {
  return window.remlIDE.task.runTests(targetPath, workingDirectory, compatMain) as Promise<TestRunSummary>;
}

export async function taskEngineInspect() {
  return window.remlIDE.task.engineInspect() as Promise<EngineInspectionResult>;
}

export async function taskExecute(targetPath: string, options: unknown, runId?: string | null) {
  return window.remlIDE.task.execute(targetPath, options, runId) as Promise<ExecutionTaskResult>;
}

export async function taskBuildRun(targetPath: string, options?: unknown) {
  return window.remlIDE.task.buildRun(targetPath, options) as Promise<BuildRunResult>;
}

export async function taskDebugBuild(targetPath: string, options?: unknown) {
  return window.remlIDE.task.debugBuild(targetPath, options) as Promise<DebugBuildResult>;
}

export async function taskCancel(runId?: string | null) {
  return window.remlIDE.task.cancel(runId);
}

export async function debugState() {
  return window.remlIDE.debug.state() as Promise<DebugSessionSnapshot>;
}

export async function debugStart(config: DebugLaunchConfig) {
  return window.remlIDE.debug.start(config) as Promise<DebugSessionSnapshot>;
}

export async function debugStop() {
  return window.remlIDE.debug.stop();
}

export async function debugSetBreakpoints(path: string, breakpoints: DebugBreakpointInput[]) {
  return window.remlIDE.debug.setBreakpoints(
    path,
    breakpoints,
  ) as Promise<DebugSetBreakpointsResult>;
}

export async function debugContinue(threadId?: number) {
  return window.remlIDE.debug.continue(threadId);
}

export async function debugPause(threadId?: number) {
  return window.remlIDE.debug.pause(threadId);
}

export async function debugStepOver(threadId?: number) {
  return window.remlIDE.debug.stepOver(threadId);
}

export async function debugStepInto(threadId?: number) {
  return window.remlIDE.debug.stepInto(threadId);
}

export async function debugStepOut(threadId?: number) {
  return window.remlIDE.debug.stepOut(threadId);
}

export async function debugStackTrace(threadId: number) {
  return window.remlIDE.debug.stackTrace(threadId) as Promise<DebugStackFrame[]>;
}

export async function debugScopes(frameId: number) {
  return window.remlIDE.debug.scopes(frameId) as Promise<DebugScope[]>;
}

export async function debugVariables(variablesReference: number) {
  return window.remlIDE.debug.variables(variablesReference) as Promise<DebugVariable[]>;
}

export async function debugEvaluate(
  expression: string,
  frameId?: number,
  context: "repl" | "watch" = "repl",
) {
  return window.remlIDE.debug.evaluate(expression, frameId, context) as Promise<DebugEvaluateResult>;
}

export async function debugDisassemble(frameId?: number, instructionCount = 32, instructionOffset = -16) {
  return window.remlIDE.debug.disassemble(
    frameId,
    instructionCount,
    instructionOffset,
  ) as Promise<DebugDisassembleResult>;
}

export async function debugPreviewArtifactLocation(
  artifactId: "llvm" | "assembly",
  path: string,
  frameLine: number,
  sourcePath?: string | null,
) {
  return window.remlIDE.debug.previewArtifactLocation(
    artifactId,
    path,
    frameLine,
    sourcePath,
  ) as Promise<DebugArtifactLocationPreview>;
}

export function onDebugEvent(callback: (event: DebugEvent) => void) {
  return window.remlIDE.debug.onEvent(callback as (event: unknown) => void);
}

export type TerminalCreateResult = {
  id: string;
  shell: string;
  cwd: string;
  pid: number;
};

export type TerminalDataEvent = {
  id: string;
  data: string;
};

export type TerminalExitEvent = {
  id: string;
  exitCode: number | null;
  signal?: number | string | null;
};

export async function terminalCreate(options: {
  cwd?: string | null;
  cols?: number;
  rows?: number;
}) {
  return window.remlIDE.terminal.create(options) as Promise<TerminalCreateResult>;
}

export async function terminalWrite(id: string, data: string) {
  return window.remlIDE.terminal.write(id, data);
}

export async function terminalResize(id: string, cols: number, rows: number) {
  return window.remlIDE.terminal.resize(id, cols, rows);
}

export async function terminalKill(id: string) {
  return window.remlIDE.terminal.kill(id);
}

export function onTerminalData(callback: (event: TerminalDataEvent) => void) {
  return window.remlIDE.terminal.onData(callback);
}

export function onTerminalExit(callback: (event: TerminalExitEvent) => void) {
  return window.remlIDE.terminal.onExit(callback);
}

export async function gitStatus(rootPath: string) {
  return window.remlIDE.git.status(rootPath) as Promise<GitStatusResult>;
}

export async function gitGraph(rootPath: string, options: GitGraphOptions = {}) {
  return window.remlIDE.git.graph(rootPath, options) as Promise<GitGraphResult>;
}

export async function gitCommitFiles(rootPath: string, commitHash: string) {
  return window.remlIDE.git.commitFiles(rootPath, commitHash) as Promise<GitCommitFilesResult>;
}

export async function gitCommitFileDiff(rootPath: string, commitHash: string, path: string) {
  return window.remlIDE.git.commitFileDiff(rootPath, commitHash, path) as Promise<GitCommitFileDiffResult>;
}

export async function gitDiff(rootPath: string, path: string, staged = false) {
  return window.remlIDE.git.diff(rootPath, path, staged) as Promise<GitDiffResult>;
}

export async function gitShowFile(rootPath: string, path: string, revision = "HEAD") {
  return window.remlIDE.git.showFile(rootPath, path, revision) as Promise<GitFileContentResult>;
}

export async function gitStage(rootPath: string, path: string) {
  return window.remlIDE.git.stage(rootPath, path) as Promise<GitCommandResult>;
}

export async function gitStageAll(rootPath: string) {
  return window.remlIDE.git.stageAll(rootPath) as Promise<GitCommandResult>;
}

export async function gitUnstage(rootPath: string, path: string) {
  return window.remlIDE.git.unstage(rootPath, path) as Promise<GitCommandResult>;
}

export async function gitUnstageAll(rootPath: string) {
  return window.remlIDE.git.unstageAll(rootPath) as Promise<GitCommandResult>;
}

export async function gitDiscard(rootPath: string, path: string, untracked = false) {
  return window.remlIDE.git.discard(rootPath, path, untracked) as Promise<GitCommandResult>;
}

export async function gitApplyPatch(
  rootPath: string,
  patch: string,
  staged = false,
  reverse = false,
) {
  return window.remlIDE.git.applyPatch(rootPath, patch, staged, reverse) as Promise<GitCommandResult>;
}

export async function gitCommit(rootPath: string, message: string) {
  return window.remlIDE.git.commit(rootPath, message) as Promise<GitCommandResult>;
}

export async function revealFile(path: string) {
  return window.remlIDE.file.reveal(path) as Promise<{ success: boolean }>;
}

export async function lspStart(workspaceRoot: string) {
  return window.remlIDE.lsp.start(workspaceRoot) as Promise<LspProcessState>;
}

export async function lspState() {
  return window.remlIDE.lsp.state() as Promise<LspProcessState>;
}

export async function lspNotifyDidOpen(path: string, content: string, languageId?: string) {
  return window.remlIDE.lsp.notifyDidOpen(path, content, languageId);
}

export async function lspNotifyDidChange(path: string, content: string) {
  return window.remlIDE.lsp.notifyDidChange(path, content);
}

export async function lspNotifyDidSave(path: string, content?: string) {
  return window.remlIDE.lsp.notifyDidSave(path, content);
}

export async function lspNotifyDidClose(path: string) {
  return window.remlIDE.lsp.notifyDidClose(path);
}

export async function lspDrainDiagnostics() {
  return window.remlIDE.lsp.drainDiagnostics() as Promise<LspDiagnosticsEvent[]>;
}

export async function lspRequestHover(path: string, line: number, character: number) {
  return window.remlIDE.lsp.requestHover(path, line, character) as Promise<LspHoverResult>;
}

export async function lspRequestDefinition(path: string, line: number, character: number) {
  return window.remlIDE.lsp.requestDefinition(
    path,
    line,
    character,
  ) as Promise<LspDefinitionResult>;
}

export async function lspRequestReferences(path: string, line: number, character: number) {
  return window.remlIDE.lsp.requestReferences(
    path,
    line,
    character,
  ) as Promise<LspReferencesResult>;
}

export async function lspRequestDocumentSymbols(path: string) {
  return window.remlIDE.lsp.requestDocumentSymbols(path) as Promise<LspDocumentSymbolsResult>;
}

export async function lspRequestRename(
  path: string,
  line: number,
  character: number,
  newName: string,
) {
  return window.remlIDE.lsp.requestRename(
    path,
    line,
    character,
    newName,
  ) as Promise<LspRenameResult>;
}

export async function lspRequestFormatting(path: string) {
  return window.remlIDE.lsp.requestFormatting(path) as Promise<LspFormattingResult>;
}

export async function lspRequestRangeFormatting(
  path: string,
  startLine: number,
  startCharacter: number,
  endLine: number,
  endCharacter: number,
) {
  return window.remlIDE.lsp.requestRangeFormatting(
    path,
    startLine,
    startCharacter,
    endLine,
    endCharacter,
  ) as Promise<LspFormattingResult>;
}

export async function lspRequestCodeActions(path: string, line: number, character: number) {
  return window.remlIDE.lsp.requestCodeActions(
    path,
    line,
    character,
  ) as Promise<LspCodeActionsResult>;
}

export async function lspRequestCommandDryRun(command: string, argumentsValue?: unknown[]) {
  return window.remlIDE.lsp.requestCommandDryRun(command, argumentsValue) as Promise<LspRawResult>;
}

export async function lspRequestCompletion(path: string, line: number, character: number) {
  return window.remlIDE.lsp.requestCompletion(
    path,
    line,
    character,
  ) as Promise<LspCompletionResult>;
}

export async function lspRequestSignatureHelp(path: string, line: number, character: number) {
  return window.remlIDE.lsp.requestSignatureHelp(path, line, character) as Promise<LspRawResult>;
}

export async function lspRequestInlayHints(path: string) {
  return window.remlIDE.lsp.requestInlayHints(path) as Promise<LspRawResult>;
}

export async function lspRequestSemanticTokens(path: string) {
  return window.remlIDE.lsp.requestSemanticTokens(path) as Promise<LspRawResult>;
}

export async function lspRequestWorkspaceSymbols(query: string) {
  return window.remlIDE.lsp.requestWorkspaceSymbols(query) as Promise<LspRawResult>;
}

export async function lspRequestExecuteCommand(command: string, argumentsValue: unknown[] = []) {
  return window.remlIDE.lsp.requestExecuteCommand(
    command,
    argumentsValue,
  ) as Promise<LspRawResult>;
}

export async function settingsReadUser() {
  return window.remlIDE.settings.readUser() as Promise<RemlIDEUserSettings>;
}

export async function settingsWriteUser(settings: RemlIDEUserSettings) {
  return window.remlIDE.settings.writeUser(settings) as Promise<RemlIDEUserSettings>;
}

export async function settingsReadWorkspace(rootPath: string) {
  return window.remlIDE.settings.readWorkspace(rootPath) as Promise<RemlIDESettingsPatch>;
}

export async function settingsWriteWorkspace(
  rootPath: string,
  settings: RemlIDESettingsPatch,
) {
  return window.remlIDE.settings.writeWorkspace(
    rootPath,
    settings,
  ) as Promise<RemlIDESettingsPatch>;
}

export async function resourceSnapshot() {
  return window.remlIDE.resource.snapshot() as Promise<ResourceSnapshot>;
}

export async function resourceHistory() {
  return window.remlIDE.resource.history() as Promise<ResourceProcessSummary[]>;
}

export async function resourceSetEnabled(enabled: boolean) {
  return window.remlIDE.resource.setEnabled(enabled) as Promise<ResourceSnapshot>;
}

export async function resourceSetSamplingInterval(intervalMs: number) {
  return window.remlIDE.resource.setSamplingInterval(intervalMs) as Promise<ResourceSnapshot>;
}

export async function resourceSetHistorySamples(historySamples: number) {
  return window.remlIDE.resource.setHistorySamples(historySamples) as Promise<ResourceSnapshot>;
}

export async function resourceSetTrackIdeProcesses(enabled: boolean) {
  return window.remlIDE.resource.setTrackIdeProcesses(enabled) as Promise<ResourceSnapshot>;
}

export async function resourceSetTrackTerminalProcesses(enabled: boolean) {
  return window.remlIDE.resource.setTrackTerminalProcesses(enabled) as Promise<ResourceSnapshot>;
}

export async function resourceSetTrackDebugProcesses(enabled: boolean) {
  return window.remlIDE.resource.setTrackDebugProcesses(enabled) as Promise<ResourceSnapshot>;
}

export async function resourceSetTrackRunProcesses(enabled: boolean) {
  return window.remlIDE.resource.setTrackRunProcesses(enabled) as Promise<ResourceSnapshot>;
}

export function resourceOnSample(callback: (snapshot: ResourceSnapshot) => void) {
  return window.remlIDE.resource.onSample(callback as (snapshot: unknown) => void);
}
