import { _electron as electron, expect, test, type Locator, type Page } from "@playwright/test";
import { execFile } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const BOTTOM_PANEL_TEST_LABELS = {
  en: {
    problems: "Problems",
    terminal: "Terminal",
    output: "Output",
    config: "Run Config",
    taskActions: "Task actions",
    check: "Check",
    run: "Run",
    cancel: "Cancel",
    tabList: "Bottom panel",
    closeBottomPanel: "Close bottom panel",
    openBottomPanel: "Open bottom panel",
    runTitle: "Run active file",
    summary: "Bottom panel summary",
  },
  ja: {
    problems: "問題",
    terminal: "ターミナル",
    output: "出力",
    config: "実行設定",
    taskActions: "タスク操作",
    check: "チェック",
    run: "実行",
    cancel: "キャンセル",
    tabList: "ボトムパネル",
    closeBottomPanel: "下部パネルを閉じる",
    openBottomPanel: "下部パネルを開く",
    runTitle: "アクティブファイルを実行",
    summary: "ボトムパネル概要",
  },
} as const;

const SHELL_PANEL_TEST_LABELS = {
  en: {
    commandPalette: "Command Palette",
    explorer: "Explorer",
    explorerActions: "Explorer actions",
    explorerFoldersView: "Folders",
    sourceControlActions: "Source Control actions",
    sourceControlChangesView: "Changes",
    sourceControlTab: "Git",
    sourceControl: "Source Control",
    commitMessage: "Commit message",
    search: "Search",
    debug: "Debug",
    project: "Project",
    info: "Info",
    searchQuery: "Search query",
    replaceText: "Replace text",
    terminal: "Terminal",
    restartTerminal: "Restart Terminal",
    openLeftSidebar: "Open left sidebar",
    closeLeftSidebar: "Close left sidebar",
    openRightSidebar: "Open right sidebar",
    closeRightSidebar: "Close right sidebar",
    settings: "Settings",
  },
  ja: {
    commandPalette: "コマンドパレット",
    explorer: "エクスプローラー",
    explorerActions: "エクスプローラー操作",
    explorerFoldersView: "フォルダ",
    sourceControlActions: "ソース管理操作",
    sourceControlChangesView: "変更",
    sourceControlTab: "Git",
    sourceControl: "ソース管理",
    commitMessage: "コミットメッセージ",
    search: "検索",
    debug: "デバッグ",
    project: "プロジェクト",
    info: "情報",
    searchQuery: "検索語",
    replaceText: "置換テキスト",
    terminal: "ターミナル",
    restartTerminal: "ターミナルを再起動",
    openLeftSidebar: "左サイドバーを開く",
    closeLeftSidebar: "左サイドバーを閉じる",
    openRightSidebar: "右サイドバーを開く",
    closeRightSidebar: "右サイドバーを閉じる",
    settings: "設定",
  },
} as const;

const SOURCE_CONTROL_TEST_LABELS = {
  en: {
    stagedDiff: "Staged",
    unstagedDiff: "Unstaged",
    changesView: "Changes",
    graphView: "Graph",
    graphEmptyTitle: "Git graph is not connected yet.",
    graphLoaded: "1 commits loaded",
    graphSearch: "Search graph",
    graphLoadMore: "More",
    graphBranchFilter: "Branch filter",
    graphDetails: "Commit details",
    commit: "Commit",
    stageHunk: "Stage Hunk",
    unstageHunk: "Unstage Hunk",
    binaryNotice: "Binary diff is not shown as editable hunks.",
    deletedDiff: "Deleted",
    openDiff: "Open diff",
    openFile: "Open File",
    stageAll: "Stage All",
    discardFile: "Discard File",
    discardDialogTitle: "Discard file changes",
    discardConfirm: "Discard",
    mergeConflicts: "Merge Conflicts",
    conflictResolveHint: "Open the file, resolve conflict markers, then stage the file to mark it resolved.",
    conflictCommitBlocked: "Resolve 1 merge conflict before committing.",
  },
  ja: {
    stagedDiff: "ステージ済み",
    unstagedDiff: "未ステージ",
    changesView: "変更",
    graphView: "グラフ",
    graphEmptyTitle: "Git グラフはまだ接続されていません。",
    graphLoaded: "1 件の commit を読み込みました",
    graphSearch: "グラフ検索",
    graphLoadMore: "追加",
    graphBranchFilter: "Branch filter",
    graphDetails: "Commit 詳細",
    commit: "コミット",
    stageHunk: "Hunk をステージ",
    unstageHunk: "Hunk のステージ解除",
    binaryNotice: "binary diff は編集可能な hunk として表示できません。",
    deletedDiff: "削除",
    openDiff: "diff を開く",
    openFile: "ファイルを開く",
    stageAll: "すべてステージ",
    discardFile: "ファイルを破棄",
    discardDialogTitle: "ファイルの変更を破棄",
    discardConfirm: "破棄",
    mergeConflicts: "競合",
    conflictResolveHint: "ファイルを開いて conflict marker を解決し、ステージすると解決済みになります。",
    conflictCommitBlocked: "コミット前に 1 件の競合を解決してください。",
  },
} as const;

const RUN_CONFIG_TEST_LABELS = {
  en: {
    heading: "Run Configurations",
    runSelected: "Run Selected",
    debugSelected: "Debug Selected",
    cancel: "Cancel",
    new: "New",
    newConfiguration: "New Run Configuration",
    save: "Save",
    nameInput: "Run configuration name",
    targetPathInput: "Run configuration target path",
    workingDirectoryInput: "Run configuration working directory",
    engineInput: "Run configuration engine",
    profileInput: "Run configuration profile",
    capabilitiesInput: "Run configuration capabilities",
    argumentsInput: "Run configuration arguments",
    add: "Add",
    environmentNameInput: "Environment variable name",
    environmentValueInput: "Environment variable value for REML_IDE_E2E",
    stdinInput: "Run configuration stdin",
    timeoutInput: "Run configuration timeout",
  },
  ja: {
    heading: "実行設定",
    runSelected: "選択を実行",
    debugSelected: "選択をデバッグ",
    cancel: "キャンセル",
    new: "新規",
    newConfiguration: "新しい実行設定",
    save: "保存",
    nameInput: "実行設定名",
    targetPathInput: "実行設定の対象パス",
    workingDirectoryInput: "実行設定の作業ディレクトリ",
    engineInput: "実行設定の実行エンジン",
    profileInput: "実行設定のプロファイル",
    capabilitiesInput: "実行設定のCapability",
    argumentsInput: "実行設定の引数",
    add: "追加",
    environmentNameInput: "環境変数名",
    environmentValueInput: "REML_IDE_E2E の環境変数値",
    stdinInput: "実行設定の標準入力",
    timeoutInput: "実行設定のタイムアウト",
  },
} as const;

const PROBLEMS_TEST_LABELS = {
  en: {
    heading: "Problems",
    workspaceScope: "Workspace",
    activeScope: "Active file",
    emptyTitle: "No problems yet.",
    severityFilter: "Severity filter",
    sourceFilter: "Source filter",
    quickFix: "Quick Fix",
    output: "Output",
    outputWithLog: "Log location",
    runId: "run",
    stale: "Stale",
  },
  ja: {
    heading: "問題",
    workspaceScope: "ワークスペース全体",
    activeScope: "アクティブファイル",
    emptyTitle: "問題はまだありません。",
    severityFilter: "重要度フィルター",
    sourceFilter: "ソースフィルター",
    quickFix: "クイック修正",
    output: "出力",
    outputWithLog: "ログ位置あり",
    runId: "run",
    stale: "古い",
  },
} as const;

const STATUS_BAR_TEST_LABELS = {
  en: {
    status: "IDE status",
    clearProblems: "0 errors",
    resourceWarnings: (count: number) => `${count} resource warnings`,
  },
  ja: {
    status: "IDE status",
    clearProblems: "エラー 0",
    resourceWarnings: (count: number) => `リソース警告 ${count}`,
  },
} as const;

const RESOURCE_MONITOR_TEST_LABELS = {
  en: {
    title: "Resource Monitor",
    statusButton: "Resource Monitor",
    infoTab: "Info",
    warning: "warning",
    warningSummary: "1/2 warnings",
    runResource: "CPU 13% MEM 64.0MiB Peak 80.0MiB",
  },
  ja: {
    title: "リソースモニター",
    statusButton: "リソースモニター",
    infoTab: "情報",
    warning: "警告",
    warningSummary: "警告 1/2",
    runResource: "CPU 13% MEM 64.0MiB Peak 80.0MiB",
  },
} as const;

const OUTPUT_PANEL_TEST_LABELS = {
  en: {
    heading: "Output",
    build: "Build",
    revealed: "Shown from Problems",
    history: "Task Result History",
    run: "run",
  },
  ja: {
    heading: "出力",
    build: "ビルド",
    revealed: "Problems から表示",
    history: "タスク結果履歴",
    run: "run",
  },
} as const;

const PROJECT_INSPECTOR_TEST_LABELS = {
  en: {
    search: "Search workspace symbols",
    title: "Project Index",
    detail: "Symbol Detail",
    references: "References",
    openDocs: "Docs / Spec",
    rename: "Rename...",
    issues: "Project Index Issues",
    quickFix: "Quick Fix",
  },
  ja: {
    search: "ワークスペース symbol 検索",
    title: "プロジェクトインデックス",
    detail: "Symbol 詳細",
    references: "参照",
    openDocs: "Docs / Spec",
    rename: "名前変更...",
    issues: "Project Index 問題",
    quickFix: "クイック修正",
  },
} as const;

const CODE_ACTION_TEST_LABELS = {
  en: {
    title: "Quick Fix",
    previewWorkspaceFixes: "Preview workspace fixes",
  },
  ja: {
    title: "クイック修正",
    previewWorkspaceFixes: "Workspace 修正をプレビュー",
  },
} as const;

const WORKSPACE_WELCOME_TEST_LABELS = {
  en: {
    title: "Reml IDE",
    openWorkspace: "Open Workspace",
    health: "Health",
    performance: "Performance",
    resourceMonitor: "Resource Monitor",
    workspace: "Workspace",
    lsp: "LSP",
    projectIndex: "Project Index",
    runConfig: "Run Config",
    debug: "Debug",
    debugAdapter: "Debug Adapter",
    git: "Git",
    terminal: "Terminal",
    search: "Search",
    settings: "Settings",
    close: "Close",
    actionProject: "Project",
    actionRunConfig: "Run Config",
    actionDebug: "Debug",
    actionGit: "Git",
  },
  ja: {
    title: "Reml IDE",
    openWorkspace: "ワークスペースを開く",
    health: "状態",
    performance: "パフォーマンス",
    resourceMonitor: "リソースモニター",
    workspace: "ワークスペース",
    lsp: "LSP",
    projectIndex: "プロジェクトインデックス",
    runConfig: "実行設定",
    debug: "デバッグ",
    debugAdapter: "デバッグアダプタ",
    git: "Git",
    terminal: "ターミナル",
    search: "検索",
    settings: "設定",
    close: "閉じる",
    actionProject: "プロジェクト",
    actionRunConfig: "実行設定",
    actionDebug: "デバッグ",
    actionGit: "Git",
  },
} as const;

const SETTINGS_PERFORMANCE_TEST_LABELS = {
  en: {
    title: "Settings",
    done: "Done",
    performance: "Performance",
    profile: "Performance profile",
    full: "Full",
    light: "Light",
    projectIndexEnabled: "Enable Project Index",
    projectIndexAutoBuild: "Build Project Index when opening a workspace",
    gitEnabled: "Enable Git integration",
    gitRefreshOnFileWatcher: "Refresh Git status from file changes",
    gitDecorations: "Show Git decorations",
    terminalEnabled: "Enable Terminal",
    terminalAutoStart: "Start Terminal automatically",
    searchEnabled: "Enable Search",
    searchPreloadFiles: "Preload workspace files",
    resourceMonitorEnabled: "Enable Resource Monitor",
    resourceMonitorTrackIde: "Track IDE processes",
    debugDisassembly: "Enable Disassembly",
    decorationsArtifactMatches: "Artifact match decorations",
  },
  ja: {
    title: "設定",
    done: "完了",
    performance: "パフォーマンス",
    profile: "パフォーマンスプロファイル",
    full: "フル",
    light: "軽量",
    projectIndexEnabled: "プロジェクトインデックスを有効化",
    projectIndexAutoBuild: "ワークスペースを開いた時にプロジェクトインデックスを構築",
    gitEnabled: "Git 連携を有効化",
    gitRefreshOnFileWatcher: "ファイル変更で Git 状態を更新",
    gitDecorations: "Git 装飾を表示",
    terminalEnabled: "ターミナルを有効化",
    terminalAutoStart: "ターミナルを自動開始",
    searchEnabled: "検索を有効化",
    searchPreloadFiles: "ワークスペースファイルを先読み",
    resourceMonitorEnabled: "リソースモニターを有効化",
    resourceMonitorTrackIde: "IDE プロセスを追跡",
    debugDisassembly: "逆アセンブルを有効化",
    decorationsArtifactMatches: "成果物対応位置装飾",
  },
} as const;

const TUNABLE_DISABLED_STATE_TEST_LABELS = {
  en: {
    projectIndex: "Project Index is disabled.",
    sourceControl: "Git integration is disabled.",
    search: "Search is disabled.",
    terminal: "Terminal is disabled.",
  },
  ja: {
    projectIndex: "プロジェクトインデックスは無効です。",
    sourceControl: "Git 連携は無効です。",
    search: "検索は無効です。",
    terminal: "ターミナルは無効です。",
  },
} as const;

const RENAME_SYMBOL_TEST_LABELS = {
  en: {
    title: "Rename Symbol",
    close: "Close",
  },
  ja: {
    title: "Symbol 名変更",
    close: "閉じる",
  },
} as const;

const DEBUG_PANEL_TEST_LABELS = {
  en: {
    heading: "Debug",
    controls: "Debug controls",
    variables: "Variables",
    watch: "Watch",
    watchExpression: "Watch expression",
    artifacts: "Source / IR / Assembly / Disassembly",
    artifactMatch: "match",
    debugConsole: "Debug Console",
    debugConsoleExpression: "Debug console expression",
    disable: "Disable",
    enable: "Enable",
    remove: "Remove",
    clear: "Clear",
    expandVariable: "Expand Variable",
  },
  ja: {
    heading: "デバッグ",
    controls: "デバッグ操作",
    variables: "変数",
    watch: "ウォッチ",
    watchExpression: "ウォッチ式",
    artifacts: "ソース / IR / Assembly / Disassembly",
    artifactMatch: "対応あり",
    debugConsole: "デバッグコンソール",
    debugConsoleExpression: "デバッグコンソール式",
    disable: "無効化",
    enable: "有効化",
    remove: "削除",
    clear: "全削除",
    expandVariable: "変数を展開",
  },
} as const;

const RIGHT_SIDEBAR_TEST_LABELS = {
  en: {
    workspace: "Workspace",
    editor: "Editor",
  },
  ja: {
    workspace: "ワークスペース",
    editor: "エディタ",
  },
} as const;

declare global {
  interface Window {
    __remlIdeTest?: {
      openVirtualWorkspace: (
        rootPath: string,
        files: Array<{ path: string; content: string }>,
      ) => void;
      publishDiagnostics: (
        events: Array<{
          uri: string;
          diagnostics: Array<{
            range: {
              start: { line: number; character: number };
              end: { line: number; character: number };
            };
            severity: number;
            code: string;
            source: string;
            message: string;
          }>;
        }>,
      ) => void;
      setCheckResult: (result: {
        targetPath: string;
        exitCode?: number | null;
        success: boolean;
        stdout: string;
        stderr: string;
        durationMs: number;
      }) => void;
      setBuildRunResult: (result: {
        targetPath: string;
        executablePath: string;
        success: boolean;
        message: string;
        stages: Array<{
          stage: string;
          command: string;
          args: string[];
          exitCode?: number | null;
          success: boolean;
          stdout: string;
          stderr: string;
          durationMs: number;
          issues?: Array<{
            kind: string;
            severity: "error" | "warning" | "info";
            stage: string;
            summary: string;
            detail: string;
            filePath?: string | null;
            line?: number | null;
            column?: number | null;
            exitCode?: number | null;
            outputChannel?: "check" | "build" | "run" | "system" | null;
            streamChannel?: string | null;
            logLineStart?: number | null;
            logLineEnd?: number | null;
          }>;
        }>;
        execution?: null;
        durationMs: number;
        issues?: Array<{
          kind: string;
          severity: "error" | "warning" | "info";
          stage: string;
          summary: string;
          detail: string;
          filePath?: string | null;
          line?: number | null;
          column?: number | null;
          exitCode?: number | null;
          outputChannel?: "check" | "build" | "run" | "system" | null;
          streamChannel?: string | null;
          logLineStart?: number | null;
          logLineEnd?: number | null;
        }>;
      }) => void;
      startTask: (task: "check" | "build" | "run", targetPath: string) => void;
      invalidateTaskResultsForPath: (path: string) => void;
      setResourceSnapshot: (snapshot: {
        sampledAt: string;
        enabled: boolean;
        samples: Array<{
          id: string;
          role:
            | "ide-main"
            | "ide-renderer"
            | "ide-gpu"
            | "ide-utility"
            | "rust-backend"
            | "lsp"
            | "terminal"
            | "lldb-dap"
            | "debuggee"
            | "run-target"
            | "build-stage";
          pid: number;
          label: string;
          sampledAt: string;
          cpuPercent: number | null;
          memoryBytes: number | null;
          peakMemoryBytes: number | null;
          source: "mock";
          state: "running" | "exited" | "unavailable";
          startedAt: string;
          runId?: string;
          targetPath?: string;
        }>;
        summaries: Array<unknown>;
      }) => void;
      publishDebugEvents: (
        events: Array<
          | { kind: "sessionState"; state: string; reason?: string; message?: string }
          | {
              kind: "stack";
              threadId: number;
              frames: Array<{
                id: number;
                name: string;
                sourcePath?: string | null;
                line: number;
                column: number;
                instructionPointerReference?: string;
              }>;
            }
          | {
              kind: "scopes";
              frameId: number;
              scopes: Array<{ name: string; variablesReference: number; expensive?: boolean }>;
            }
          | {
              kind: "variables";
              variablesReference: number;
              variables: Array<{
                name: string;
                value: string;
                type?: string;
                variablesReference: number;
              }>;
            }
        >,
      ) => void;
      setDebugArtifacts: (artifacts: {
        targetPath: string;
        buildDir: string;
        mirPath: string;
        llvmPath: string;
        assemblyPath?: string | null;
        executablePath: string;
      }) => void;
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

async function launchIdeApp({
  workspaceRoot,
  env = {},
}: {
  workspaceRoot?: string;
  env?: NodeJS.ProcessEnv;
} = {}) {
  const userDataDir =
    env.REML_IDE_USER_DATA_DIR ??
    join(tmpdir(), `reml-ide-e2e-user-data-${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2)}`);
  await mkdir(userDataDir, { recursive: true });
  const launchOptions = {
    args: [resolve("out/main/index.js")],
    env: {
      ...process.env,
      ...env,
      REML_IDE_USER_DATA_DIR: userDataDir,
      ...(workspaceRoot ? { REML_IDE_SMOKE_WORKSPACE: workspaceRoot } : {}),
    },
  };
  let lastError: unknown = null;
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      return await electron.launch(launchOptions);
    } catch (error) {
      lastError = error;
      await new Promise((resolveRetry) => setTimeout(resolveRetry, 750 * (attempt + 1)));
    }
  }
  throw lastError;
}

async function readFileIfExists(path: string) {
  try {
    return await readFile(path, "utf8");
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") {
      return "";
    }
    throw error;
  }
}

test("Reml IDE launches and exposes core IDE surfaces", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const outputLabels = await outputPanelLabels(window);
    const problemsLabels = await problemsPanelLabels(window);
    const statusLabels = await statusBarLabels(window);
    const debugLabels = await debugPanelLabels(window);
    const projectLabels = await projectInspectorLabels(window);
    const renameLabels = await renameSymbolLabels(window);
    const rightSidebarLabels = await rightSidebarInfoLabels(window);
    const shellLabels = await shellPanelLabels(window);
    await expect
      .poll(() => window.evaluate(() => typeof window.remlIDE.task.debugBuild), {
        timeout: 5_000,
      })
      .toBe("function");
    await expect
      .poll(() => window.evaluate(() => typeof window.remlIDE.debug.start), {
        timeout: 5_000,
      })
      .toBe("function");

    await expect(window).toHaveTitle(/Reml IDE/);
    await expect(window.getByLabel(statusLabels.status)).toBeVisible();
    await expect(window.getByLabel(statusLabels.status).getByText(statusLabels.clearProblems)).toBeVisible();
    await expect(window.getByRole("tab", { name: shellLabels.explorer })).toBeVisible();
    await window.getByText("main.reml").first().click();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toBeVisible();
    await expect(window.getByRole("tab", { name: shellLabels.debug })).toBeVisible();
    await window.getByRole("tab", { name: shellLabels.debug }).click();
    await expect(window.getByRole("heading", { name: debugLabels.heading, exact: true })).toBeVisible();
    await expect(window.getByLabel(debugLabels.controls)).toBeVisible();
    await window.evaluate(() => window.__remlIdeTest?.toggleBreakpoint(3));
    await expect(window.getByText(/main\.reml:3/)).toBeVisible();
    await window.getByRole("tab", { name: shellLabels.explorer }).click();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toBeVisible();
    await expect(window.getByRole("tab", { name: shellLabels.project })).toBeVisible();
    await window.evaluate(() => window.__remlIdeTest?.buildProjectIndex());
    await window.getByRole("tab", { name: shellLabels.project }).click();
    await expect(window.getByRole("heading", { name: projectLabels.title })).toBeVisible();
    await window.getByLabel(projectLabels.search).fill("main");
    await expect(window.locator(".project-inspector__symbols").getByText("main").first()).toBeVisible({
      timeout: 12000,
    });
    await window.locator(".project-inspector__symbols button").filter({ hasText: "main" }).first().click();
    await expect(window.getByRole("heading", { name: projectLabels.detail })).toBeVisible();
    await expect(window.getByText("smoke.main").first()).toBeVisible();
    await expect(window.getByRole("button", { name: projectLabels.openDocs })).toBeVisible();
    await window.getByRole("button", { name: projectLabels.rename }).click();
    const renameDialog = window.getByRole("dialog", { name: renameLabels.title });
    await expect(renameDialog).toBeVisible();
    await renameDialog.getByRole("button", { name: renameLabels.close, exact: true }).click();
    await expect(window.getByRole("heading", { name: projectLabels.references })).toBeVisible();
    await expect(window.getByRole("tab", { name: bottomLabels.problems })).toBeVisible();
    const taskActions = window.getByLabel(bottomLabels.taskActions);
    await expect(taskActions).toBeVisible();
    await expect(taskActions.getByRole("button", { name: bottomLabels.check })).toBeVisible();
    await expect(taskActions.getByRole("button", { name: bottomLabels.run })).toBeVisible();
    await expect(taskActions.getByRole("button", { name: bottomLabels.cancel })).toBeDisabled();
    await window.getByRole("button", { name: bottomLabels.closeBottomPanel }).click();
    await expect(window.getByRole("tab", { name: bottomLabels.problems })).toHaveCount(0);
    await expect(window.getByRole("button", { name: bottomLabels.openBottomPanel })).toBeVisible();
    await expect(window.getByRole("button", { name: bottomLabels.runTitle })).toBeVisible();
    await window.getByRole("button", { name: bottomLabels.openBottomPanel }).click();
    await expect(window.getByRole("tab", { name: bottomLabels.problems })).toBeVisible();
    await expect(window.getByRole("tab", { name: shellLabels.info })).toBeVisible();
    await window.getByRole("tab", { name: shellLabels.info }).click();
    await expect(window.getByRole("heading", { name: rightSidebarLabels.workspace })).toBeVisible();
    await expect(window.getByRole("heading", { name: rightSidebarLabels.editor })).toBeVisible();
    await expect(window.getByRole("heading", { name: "Backend" })).toHaveCount(0);
    await expect(window.getByRole("button", { name: shellLabels.openLeftSidebar })).toHaveCount(0);
    await window.getByRole("button", { name: shellLabels.closeLeftSidebar }).click();
    await expect(window.getByRole("tab", { name: shellLabels.explorer })).toHaveCount(0);
    await expect(window.getByRole("button", { name: shellLabels.openLeftSidebar })).toBeVisible();
    await window.getByRole("button", { name: shellLabels.openLeftSidebar }).click();
    await expect(window.getByRole("tab", { name: shellLabels.explorer })).toBeVisible();
    await expect(window.getByRole("button", { name: shellLabels.openLeftSidebar })).toHaveCount(0);
    const topSettingsTitle = await window.evaluate(() =>
      navigator.language.toLowerCase().startsWith("ja") ? "設定" : "Settings",
    );
    const topDoneLabel = await window.evaluate(() =>
      navigator.language.toLowerCase().startsWith("ja") ? "完了" : "Done",
    );
    await appSettingsButton(window, shellLabels.settings).click();
    await expect(window.getByRole("dialog", { name: topSettingsTitle })).toBeVisible();
    await window.getByRole("button", { name: topDoneLabel }).click();
    await expect(window.getByRole("button", { name: shellLabels.openRightSidebar })).toHaveCount(0);
    await window.getByRole("button", { name: shellLabels.closeRightSidebar }).click();
    await expect(window.getByRole("tab", { name: shellLabels.info })).toHaveCount(0);
    await expect(appSettingsButton(window, shellLabels.settings)).toBeVisible();
    await expect(window.getByRole("button", { name: shellLabels.openRightSidebar })).toBeVisible();
    await window.getByRole("button", { name: shellLabels.openRightSidebar }).click();
    await expect(window.getByRole("tab", { name: shellLabels.info })).toBeVisible();
    await expect(window.getByRole("button", { name: shellLabels.openRightSidebar })).toHaveCount(0);

    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    await expect(window.getByRole("dialog", { name: shellLabels.commandPalette })).toBeVisible();
    await expect(window.getByText("Workspace 文字列検索")).toBeVisible();

    await window.keyboard.press("Escape");
    await expect(window.getByRole("dialog", { name: shellLabels.commandPalette })).toHaveCount(0);

    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    const commandPalette = window.getByRole("dialog", { name: shellLabels.commandPalette });
    await expect(commandPalette).toBeVisible();
    await commandPalette.getByRole("textbox").fill(">preferences");
    const settingsCommand = window.locator(".command-action").filter({ hasText: "Settings" }).first();
    await expect(settingsCommand).toBeVisible();
    await settingsCommand.click();
    const settingsTitle = await window.evaluate(() =>
      navigator.language.toLowerCase().startsWith("ja") ? "設定" : "Settings",
    );
    const doneLabel = await window.evaluate(() =>
      navigator.language.toLowerCase().startsWith("ja") ? "完了" : "Done",
    );
    await expect(window.getByRole("dialog", { name: settingsTitle })).toBeVisible();
    await expect(window.getByRole("button", { name: doneLabel })).toBeVisible();
    await window.getByRole("button", { name: doneLabel }).click();

    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    await expect(commandPalette).toBeVisible();
    await commandPalette.getByRole("textbox").fill(">debug build");
    await expect(window.locator(".command-action").filter({ hasText: "Debug Build" }).first()).toBeVisible();
    await window.keyboard.press("Escape");

    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    await expect(commandPalette).toBeVisible();
    await commandPalette.getByRole("textbox").fill(">debug");
    await expect(window.locator(".command-action").filter({ hasText: "Debug を開始" }).first()).toBeVisible();
    await window.keyboard.press("Escape");
  } finally {
    await app.close();
  }
});

test("saving the active editor writes current Monaco content without reverting", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const mainPath = join(workspaceRoot, "main.reml");
    const updatedContent = [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  42",
      "}",
      "",
    ].join("\n");

    await window.getByText("main.reml").first().click();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toBeVisible();
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelValue() ?? null), {
        timeout: 12000,
      })
      .toContain("fn main() -> Int");

    await window.evaluate((content) => window.__remlIdeTest?.setActiveModelValue(content), updatedContent);
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelValue() ?? null), {
        timeout: 12000,
      })
      .toBe(updatedContent);

    await window.evaluate(() => window.__remlIdeTest?.saveActiveDocument());

    await expect.poll(() => readFile(mainPath, "utf8"), { timeout: 12000 }).toBe(updatedContent);
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelValue() ?? null), {
        timeout: 12000,
      })
      .toBe(updatedContent);
  } finally {
    await app.close();
  }
});

test("breakpoint glyphs follow active files across file switches and reopen", async () => {
  const workspaceRoot = await createSplitWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const debugLabels = await debugPanelLabels(window);
    const shellLabels = await shellPanelLabels(window);
    await window.getByText("main.reml").first().click();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toBeVisible();
    await window.getByRole("tab", { name: /main\.reml/ }).dblclick();
    await window.evaluate(() => window.__remlIdeTest?.toggleBreakpoint(3));
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeBreakpointGlyphCount() ?? 0)).toBe(1);

    await window.getByText("side.reml").first().click();
    await expect(window.getByRole("tab", { name: /side\.reml/ })).toBeVisible();
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeBreakpointGlyphCount() ?? 0)).toBe(0);

    await window.evaluate(() => window.__remlIdeTest?.toggleBreakpoint(4));
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeBreakpointGlyphCount() ?? 0)).toBe(1);
    await expect
      .poll(() =>
        window.evaluate(
          () => {
            const breakpoints = window.__remlIdeTest?.breakpointsByPath() ?? {};
            const findLines = (name: string) =>
              Object.entries(breakpoints)
                .filter(([path]) => path.replace(/\\/g, "/").endsWith(`/${name}`))
                .flatMap(([, entries]) => entries.map((breakpoint) => breakpoint.line));
            return {
              main: findLines("main.reml"),
              side: findLines("side.reml"),
            };
          },
        ),
      )
      .toEqual({ main: [3], side: [4] });

    await window.getByRole("button", { name: "side.reml を閉じる" }).click();
    await expect(window.getByRole("tab", { name: /main\.reml/ })).toHaveAttribute("aria-selected", "true");
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeBreakpointGlyphCount() ?? 0)).toBe(1);

    await window.getByText("side.reml").first().click();
    await expect(window.getByRole("tab", { name: /side\.reml/ })).toBeVisible();
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeBreakpointGlyphCount() ?? 0)).toBe(1);

    await window.getByRole("tab", { name: shellLabels.debug }).click();
    await expect(window.getByText(/main\.reml:3/)).toBeVisible();
    await expect(window.getByText(/side\.reml:4/)).toBeVisible();
    const sideBreakpoint = window.locator(".debug-panel__breakpoint").filter({ hasText: "side.reml:4" });
    await sideBreakpoint.getByRole("button", { name: debugLabels.disable }).click();
    await expect
      .poll(() =>
        window.evaluate(() => {
          const breakpoints = window.__remlIdeTest?.breakpointsByPath() ?? {};
          return Object.entries(breakpoints)
            .filter(([path]) => path.replace(/\\/g, "/").endsWith("/side.reml"))
            .flatMap(([, entries]) => entries.map((breakpoint) => breakpoint.enabled));
        }),
      )
      .toEqual([false]);
    await expect(window.locator(".reml-breakpoint-glyph--disabled")).toHaveCount(1);

    await sideBreakpoint.getByRole("button", { name: debugLabels.enable }).click();
    await expect
      .poll(() =>
        window.evaluate(() => {
          const breakpoints = window.__remlIdeTest?.breakpointsByPath() ?? {};
          return Object.entries(breakpoints)
            .filter(([path]) => path.replace(/\\/g, "/").endsWith("/side.reml"))
            .flatMap(([, entries]) => entries.map((breakpoint) => breakpoint.enabled));
        }),
      )
      .toEqual([true]);
    await expect(window.locator(".reml-breakpoint-glyph--disabled")).toHaveCount(0);

    await sideBreakpoint.getByRole("button", { name: debugLabels.remove }).click();
    await expect
      .poll(() =>
        window.evaluate(() => {
          const breakpoints = window.__remlIdeTest?.breakpointsByPath() ?? {};
          return Object.entries(breakpoints)
            .filter(([path]) => path.replace(/\\/g, "/").endsWith("/side.reml"))
            .flatMap(([, entries]) => entries.map((breakpoint) => breakpoint.line));
        }),
      )
      .toEqual([]);
    await expect(window.getByText(/side\.reml:4/)).toHaveCount(0);

    await window.getByRole("button", { name: debugLabels.clear }).click();
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.breakpointsByPath() ?? {})).toEqual({});
    await expect(window.getByText(/main\.reml:3/)).toHaveCount(0);
  } finally {
    await app.close();
  }
});

test("debug variables render by scope and expand child variables", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const sourcePath = join(workspaceRoot, "main.reml");
  const artifactRoot = join(workspaceRoot, ".reml-debug");
  await mkdir(artifactRoot, { recursive: true });
  const mirPath = join(artifactRoot, "main.mir");
  const llvmPath = join(artifactRoot, "main.ll");
  const assemblyPath = join(artifactRoot, "main.s");
  const executablePath = join(artifactRoot, "main");
  await writeFile(mirPath, "mir fixture\n", "utf8");
  await writeFile(
    llvmPath,
    [
      "define i64 @main() !dbg !1 {",
      "  call void @trace(), !dbg !5",
      "  ret i64 0, !dbg !5",
      "}",
      "!5 = !DILocation(line: 3, column: 3, scope: !1)",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(
    assemblyPath,
    [
      ".file \"legacy.reml\"",
      ".file 1 \"other.reml\"",
      ".file 2 \"main.reml\" md5 0x11111111111111111111111111111111",
      `.file 3 "${workspaceRoot}" "main.reml" md5 0x22222222222222222222222222222222`,
      ".loc 1 3 3",
      "  nop",
      ".loc 3 3 3",
      "_main:",
      "  mov x0, #0",
      ".loc 3 3 7",
      "  ret",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(executablePath, "", "utf8");
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const debugLabels = await debugPanelLabels(window);
    const shellLabels = await shellPanelLabels(window);
    await window.getByRole("tab", { name: shellLabels.debug }).click();
    await window.evaluate((sourcePath) => {
      window.__remlIdeTest?.publishDebugEvents([
        { kind: "sessionState", state: "stopped", reason: "breakpoint" },
        {
          kind: "stack",
          threadId: 1,
          frames: [
            {
              id: 11,
              name: "main",
              sourcePath,
              line: 3,
              column: 3,
              instructionPointerReference: "0x1000",
            },
          ],
        },
        {
          kind: "scopes",
          frameId: 11,
          scopes: [
            { name: "Locals", variablesReference: 101 },
            { name: "Globals", variablesReference: 102, expensive: true },
          ],
        },
        {
          kind: "variables",
          variablesReference: 101,
          variables: [
            { name: "x", value: "42", type: "Int", variablesReference: 0 },
            { name: "pair", value: "{...}", type: "Pair", variablesReference: 201 },
          ],
        },
        {
          kind: "variables",
          variablesReference: 102,
          variables: [{ name: "g", value: "1", type: "Int", variablesReference: 0 }],
        },
        {
          kind: "variables",
          variablesReference: 201,
          variables: [
            { name: "left", value: "1", type: "Int", variablesReference: 0 },
            { name: "right", value: "2", type: "Int", variablesReference: 0 },
          ],
        },
      ]);
    }, sourcePath);
    await window.evaluate(() => {
      window.__remlIdeTest?.setDebugDisassembly([
        "# Reml IDE disassembly",
        "# pc: 0x1000",
        "0x0ff0:             sub sp, sp, #16",
        "0x1000:             mov x0, #0",
        "0x1004:             ret",
        "",
      ].join("\n"));
    });
    await window.evaluate(
      ({ workspaceRoot, mirPath, llvmPath, assemblyPath, executablePath }) => {
        window.__remlIdeTest?.setDebugArtifacts({
          targetPath: `${workspaceRoot}/main.reml`,
          buildDir: `${workspaceRoot}/.reml-debug`,
          mirPath,
          llvmPath,
          assemblyPath,
          executablePath,
        });
      },
      { workspaceRoot, mirPath, llvmPath, assemblyPath, executablePath },
    );

    const variablesSection = window.locator(".debug-panel__section").filter({ hasText: debugLabels.variables });
    await expect(variablesSection.getByText("Locals")).toBeVisible();
    await expect(variablesSection.getByText("Globals")).toBeVisible();
    await expect(variablesSection.getByText("expensive")).toBeVisible();
    await expect(variablesSection.getByText("x", { exact: true })).toBeVisible();
    await expect(variablesSection.getByText("42")).toBeVisible();
    await expect(variablesSection.locator("small").getByText("Pair", { exact: true })).toBeVisible();
    await expect(variablesSection.getByText("left")).toHaveCount(0);

    await variablesSection
      .locator(".debug-panel__variable")
      .filter({ hasText: "pair" })
      .getByRole("button", { name: debugLabels.expandVariable })
      .click();
    await expect(variablesSection.getByText("left")).toBeVisible();
    await expect(variablesSection.getByText("right")).toBeVisible();

    await window.getByLabel(debugLabels.watchExpression).fill("x");
    await window.getByLabel(debugLabels.watchExpression).press("Enter");
    const watchSection = window.locator(".debug-panel__section").filter({ hasText: debugLabels.watch });
    await expect(watchSection.getByText("x", { exact: true })).toBeVisible();
    await expect(watchSection.getByText(/debug session is not running/i)).toBeVisible();

    const artifactsSection = window.locator(".debug-panel__section").filter({ hasText: debugLabels.artifacts });
    await expect(artifactsSection.getByRole("button", { name: /Source/ })).toBeVisible();
    await expect(artifactsSection.getByRole("button", { name: /LLVM IR/ })).toBeVisible();
    await expect(
      artifactsSection.getByText(new RegExp(`${escapeRegex(debugLabels.artifactMatch)}: source line 3 -> 2 artifact lines`)),
    ).toHaveCount(2);
    await artifactsSection.getByRole("button", { name: /LLVM IR/ }).click();
    const llvmTab = window.getByRole("tab", { name: /main\.ll/ });
    await expect(llvmTab).toBeVisible();
    await expect(llvmTab).toHaveAttribute("aria-selected", "true", { timeout: 12000 });
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelValue() ?? "")).toContain(
      "define i64 @main()",
    );
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeCursorPosition()?.lineNumber ?? 0))
      .toBe(2);
    await expect(window.locator(".reml-debug-artifact-line")).toHaveCount(2);
    await expect(window.locator(".reml-debug-artifact-line--range")).toHaveCount(2);
    await window.getByRole("tab", { name: shellLabels.debug }).click();
    await artifactsSection.getByRole("button", { name: /Assembly/ }).click();
    const assemblyTab = window.getByRole("tab", { name: /main\.s/ });
    await expect(assemblyTab).toBeVisible();
    await expect(assemblyTab).toHaveAttribute("aria-selected", "true", { timeout: 12000 });
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelValue() ?? "")).toContain(
      ".loc 3 3 3",
    );
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeCursorPosition()?.lineNumber ?? 0))
      .toBe(9);
    await expect(window.locator(".reml-debug-artifact-line")).toHaveCount(2);
    await expect(window.locator(".reml-debug-artifact-line--range")).toHaveCount(0);
    await window.getByRole("tab", { name: shellLabels.debug }).click();
    await artifactsSection.getByRole("button", { name: /Disassembly/ }).click();
    const disassemblyTab = window.getByRole("tab", { name: /current-frame-11\.disasm\.s/ });
    await expect(disassemblyTab).toBeVisible();
    await expect(disassemblyTab).toHaveAttribute("aria-selected", "true", { timeout: 12000 });
    await expect.poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelValue() ?? "")).toContain(
      "0x1000:             mov x0, #0",
    );
    await expect(window.locator(".reml-debug-current-line")).toHaveCount(1);
    await window.getByRole("tab", { name: shellLabels.debug }).click();

    await window.getByLabel(debugLabels.debugConsoleExpression).fill("x");
    await window.getByLabel(debugLabels.debugConsoleExpression).press("Enter");
    const consoleSection = window.locator(".debug-panel__section").filter({ hasText: debugLabels.debugConsole });
    await expect(consoleSection.getByText("> x")).toBeVisible();
    await expect(consoleSection.getByText(/debug session is not running/i)).toBeVisible();
  } finally {
    await app.close();
  }
});

test("sidebars resize without recursive layout updates", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    const warnings: string[] = [];
    window.on("console", (message) => {
      if (message.type() === "warning" || message.type() === "error") {
        warnings.push(message.text());
      }
    });
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    await expect(window.getByRole("tab", { name: shellLabels.explorer })).toBeVisible();
    await expect(window.getByRole("tab", { name: shellLabels.info })).toBeVisible();

    const handles = window.locator(".resize-handle--vertical");
    await expect(handles).toHaveCount(2);
    await dragHandle(window, handles.nth(0), 36);
    await dragHandle(window, handles.nth(1), -36);
    await window.waitForTimeout(100);

    expect(warnings.join("\n")).not.toContain("Maximum update depth exceeded");
  } finally {
    await app.close();
  }
});

test("restores persisted workspace on renderer startup", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp();

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.evaluate((rootPath) => {
      window.localStorage.clear();
      window.localStorage.setItem(
        "reml-ide-prototype-v5-session",
        JSON.stringify({
          state: {
            workspaceRoot: rootPath,
            openPaths: [],
            activePath: null,
            recentPaths: [],
            bottomTab: "problems",
            splitEditorOpen: false,
            secondaryActivePath: null,
          },
          version: 1,
        }),
      );
      window.localStorage.setItem(
        "reml-ide-prototype-v5-layout",
        JSON.stringify({ state: { explorerSize: 19, rightSize: 21, bottomSize: 27 }, version: 0 }),
      );
      window.localStorage.setItem(
        "reml-ide-prototype-v5-editor-groups",
        JSON.stringify({ state: { splitEditorOpen: false }, version: 1 }),
      );
      window.location.reload();
    }, workspaceRoot);
    await window.waitForLoadState("domcontentloaded");

    await expect(window.locator(".sidebar-body").getByText(workspaceRoot).first()).toBeVisible();
    await expect(window.getByText("main.reml")).toBeVisible();
    const migratedKeys = await window.evaluate(() => ({
      session: window.localStorage.getItem("reml-ide-session") !== null,
      layout: window.localStorage.getItem("reml-ide-layout") !== null,
      editorGroups: window.localStorage.getItem("reml-ide-editor-groups") !== null,
      legacySession: window.localStorage.getItem("reml-ide-prototype-v5-session") !== null,
    }));
    expect(migratedKeys).toEqual({
      session: true,
      layout: true,
      editorGroups: true,
      legacySession: true,
    });
  } finally {
    await app.close();
  }
});

test("migrates user settings from the legacy Prototype v5 user data path", async () => {
  const userDataRoot = join(tmpdir(), `reml-ide-user-data-${Date.now()}`);
  const legacyUserData = join(userDataRoot, "legacy");
  const currentUserData = join(userDataRoot, "current");
  await mkdir(legacyUserData, { recursive: true });
  await writeFile(
    join(legacyUserData, "settings.json"),
    `${JSON.stringify({ editor: { fontSize: 19, tabSize: 3 } }, null, 2)}\n`,
    "utf8",
  );

  const app = await launchIdeApp({
    env: {
      REML_IDE_USER_DATA_DIR: currentUserData,
      REML_IDE_LEGACY_USER_DATA_DIR: legacyUserData,
    },
  });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const welcomeLabels = await workspaceWelcomeLabels(window);
    await expect(window.getByRole("heading", { name: welcomeLabels.title })).toBeVisible();
    await expect(window.getByRole("button", { name: welcomeLabels.openWorkspace })).toBeVisible();
    await expect(window.locator(".workspace-welcome").getByRole("heading", { name: welcomeLabels.health })).toBeVisible();
    await expect(window.getByText(welcomeLabels.workspace).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.performance).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.lsp).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.projectIndex).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.runConfig).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.debug).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.debugAdapter).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.git).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.terminal).first()).toBeVisible();
    await expect(window.getByText(welcomeLabels.search).first()).toBeVisible();
    await window
      .locator(".workspace-welcome__health-row")
      .filter({ hasText: welcomeLabels.debugAdapter })
      .getByRole("button", { name: welcomeLabels.settings })
      .click();
    const settingsDialog = window.getByRole("dialog", { name: welcomeLabels.settings });
    await expect(settingsDialog).toBeVisible();
    await settingsDialog.getByRole("button", { name: welcomeLabels.close, exact: true }).click();

    const migrated = JSON.parse(await readFile(join(currentUserData, "settings.json"), "utf8"));
    expect(migrated.editor.fontSize).toBe(19);
    expect(migrated.editor.tabSize).toBe(3);
  } finally {
    await app.close();
  }
});

test("performance settings presets update tunable feature controls and disabled panel states", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const shellLabels = await shellPanelLabels(window);
    const settingsLabels = await settingsPerformanceLabels(window);
    const disabledLabels = await tunableDisabledStateLabels(window);

    await appSettingsButton(window, shellLabels.settings).click();
    const settingsDialog = window.getByRole("dialog", { name: settingsLabels.title });
    await expect(settingsDialog).toBeVisible();
    await expect(settingsDialog.getByRole("group", { name: settingsLabels.performance })).toBeVisible();

    await settingsDialog.getByLabel(settingsLabels.profile).selectOption("light");
    await expect(settingsDialog.getByLabel(settingsLabels.projectIndexEnabled)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.projectIndexAutoBuild)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.gitRefreshOnFileWatcher)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.gitDecorations)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.terminalAutoStart)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.searchPreloadFiles)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.resourceMonitorEnabled)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.resourceMonitorTrackIde)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.debugDisassembly)).not.toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.decorationsArtifactMatches)).not.toBeChecked();

    await settingsDialog.getByLabel(settingsLabels.profile).selectOption("full");
    await expect(settingsDialog.getByLabel(settingsLabels.projectIndexAutoBuild)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.gitRefreshOnFileWatcher)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.terminalAutoStart)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.searchPreloadFiles)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.resourceMonitorTrackIde)).toBeChecked();
    await expect(settingsDialog.getByLabel(settingsLabels.debugDisassembly)).toBeChecked();

    await settingsDialog.getByLabel(settingsLabels.projectIndexEnabled).uncheck();
    await settingsDialog.getByLabel(settingsLabels.gitEnabled).uncheck();
    await settingsDialog.getByLabel(settingsLabels.terminalEnabled).uncheck();
    await settingsDialog.getByLabel(settingsLabels.searchEnabled).uncheck();
    await settingsDialog.getByRole("button", { name: settingsLabels.done }).click();

    await window.getByRole("tab", { name: shellLabels.project }).click();
    await expect(window.getByText(disabledLabels.projectIndex)).toBeVisible();

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    await expect(window.getByText(disabledLabels.sourceControl)).toBeVisible();

    await window.getByRole("tab", { name: shellLabels.search }).click();
    await expect(window.getByText(disabledLabels.search)).toBeVisible();

    await window.getByRole("tab", { name: bottomLabels.terminal }).click();
    await expect(window.getByText(disabledLabels.terminal).first()).toBeVisible();
  } finally {
    await app.close();
  }
});

test("unpinned tabs render italic and double click pins tabs", async () => {
  const workspaceRoot = await createSplitWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");

    await window.getByText("main.reml").first().click();
    const mainTab = window.getByRole("tab", { name: /main\.reml/ });
    await expect(mainTab.locator(".tabbar-v3__label")).toHaveCSS("font-style", "italic");
    await expect(window.getByRole("button", { name: "Pin" })).toHaveCount(0);

    await mainTab.dblclick();
    await expect(mainTab.locator(".tabbar-v3__label")).toHaveCSS("font-style", "normal");
    await expect(window.locator(".tabbar-v3").getByText("Saved")).toHaveCount(0);
    await expect(window.getByTitle("他のタブを閉じる")).toHaveCount(0);
    await expect(window.getByTitle("右側の保存済みタブを閉じる")).toHaveCount(0);

    await window.getByText("side.reml").first().dblclick();
    const sideTab = window.getByRole("tab", { name: /side\.reml/ });
    await expect(sideTab.locator(".tabbar-v3__label")).toHaveCSS("font-style", "normal");
  } finally {
    await app.close();
  }
});

test("editor split actions are available from toolbar and file context menu", async () => {
  const workspaceRoot = await createSplitWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");

    const mainEntry = window.getByText("main.reml").first();
    const sideEntry = window.getByText("side.reml").first();
    await mainEntry.click();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toHaveCount(1);
    const splitButton = window.getByRole("button", { name: "エディターを右に分割" });
    await expect(splitButton).toBeVisible();
    await expect(splitButton).toBeEnabled();
    await splitButton.click();
    await expect(window.locator(".editor-group-pane")).toBeVisible();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toHaveCount(2);
    await window.locator(".editor-group-pane").getByRole("button", { name: "Close" }).click();
    await expect(window.locator(".editor-group-pane")).toHaveCount(0);
    await expect(window.locator(".editor-group-layout")).toBeVisible();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toHaveCount(1);

    const openBesideLabel = await window.evaluate(() =>
      navigator.language.toLowerCase().startsWith("ja") ? "横に並べて開く" : "Open Beside",
    );
    await sideEntry.click({ button: "right" });
    await window.getByRole("menu").getByText(openBesideLabel).click();
    await expect(window.locator(".editor-group-pane")).toBeVisible();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toHaveCount(2);
    await window.locator(".editor-group-pane").getByRole("button", { name: "Close" }).click();
    await expect(window.locator(".editor-group-pane")).toHaveCount(0);
    await expect(window.locator(".editor-group-layout")).toBeVisible();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toHaveCount(1);
    await expect(window.getByRole("tab", { name: /main\.reml/ })).toHaveAttribute("aria-selected", "true");
  } finally {
    await app.close();
  }
});

test("resource monitor mock snapshot drives info, status, and compact run summary", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const shellLabels = await shellPanelLabels(window);
    const statusLabels = await statusBarLabels(window);
    const resourceLabels = await resourceMonitorLabels(window);
    const targetPath = join(workspaceRoot, "main.reml");
    const sampledAt = new Date().toISOString();

    await window.evaluate(
      ({ targetPath, sampledAt }) => {
        window.__remlIdeTest?.setResourceSnapshot({
          sampledAt,
          enabled: true,
          samples: [
            {
              id: "run-target-fixture",
              role: "run-target",
              pid: 41001,
              label: "run: main",
              targetPath,
              runId: "run-fixture",
              startedAt: sampledAt,
              sampledAt,
              cpuPercent: 12.5,
              memoryBytes: 64 * 1024 * 1024,
              peakMemoryBytes: 80 * 1024 * 1024,
              source: "mock",
              state: "running",
            },
            {
              id: "backend-hot-fixture",
              role: "rust-backend",
              pid: 41002,
              label: "hot backend",
              startedAt: sampledAt,
              sampledAt,
              cpuPercent: 250,
              memoryBytes: 128 * 1024 * 1024,
              peakMemoryBytes: 160 * 1024 * 1024,
              source: "mock",
              state: "running",
            },
          ],
          summaries: [],
        });
      },
      { targetPath, sampledAt },
    );

    await window.getByRole("button", { name: bottomLabels.closeBottomPanel }).click();
    await expect(window.getByLabel(bottomLabels.summary)).toContainText(resourceLabels.runResource);

    const statusBar = window.getByLabel(statusLabels.status);
    await expect(statusBar.getByText(statusLabels.resourceWarnings(1))).toBeVisible();
    const resourceStatus = statusBar.getByRole("button", { name: resourceLabels.statusButton });
    await window.getByRole("button", { name: shellLabels.closeRightSidebar }).click();
    await resourceStatus.click();
    await expect(window.getByRole("tab", { name: resourceLabels.infoTab })).toHaveAttribute("aria-selected", "true");

    const rightPanel = window.locator("#reml-ide-right-panel");
    await expect(rightPanel.getByRole("heading", { name: resourceLabels.title })).toBeVisible();
    await expect(rightPanel.getByText(resourceLabels.warningSummary).first()).toBeVisible();
    await expect(rightPanel.getByText("hot backend").first()).toBeVisible();
    await expect(rightPanel.getByText(resourceLabels.warning).first()).toBeVisible();
  } finally {
    await app.close();
  }
});

test("editor context menu follows browser locale", async () => {
  const workspaceRoot = await createSplitWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));

    const mainEntry = window.getByText("main.reml").first();
    await expect(mainEntry).toBeVisible();
    await mainEntry.click();
    await expect(window.locator(".editor-group-layout .monaco-editor")).toBeVisible();
    const copyLabel = await window.evaluate(() =>
      navigator.language.toLowerCase().startsWith("ja") ? "コピー" : "Copy",
    );

    const editor = window.locator(".editor-group-layout .monaco-editor").first();
    await editor.click({ button: "right", position: { x: 140, y: 120 } });
    await expect(window.getByRole("menu").getByText(copyLabel)).toBeVisible();
  } finally {
    await app.close();
  }
});

test("non-reml files open as plain text without Reml diagnostics", async () => {
  const workspaceRoot = await createLanguageWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);

    await window.getByText("notes.txt").first().click();
    await expect(window.getByRole("tab", { name: /notes\.txt/ })).toBeVisible();
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelLanguage() ?? null), {
        timeout: 12000,
      })
      .toBe("plaintext");

    await window.getByRole("tab", { name: bottomLabels.problems }).click();
    await expect(window.getByText("Import alias conflict: Text is already imported")).toHaveCount(0);

    await window.getByText("main.reml").first().click();
    await expect(window.getByRole("tab", { name: /main\.reml/ })).toBeVisible();
    await expect
      .poll(() => window.evaluate(() => window.__remlIdeTest?.activeModelLanguage() ?? null), {
        timeout: 12000,
      })
      .toBe("reml");
  } finally {
    await app.close();
  }
});

test("phase b panels expose git, search, run configuration, and navigation surfaces", async () => {
  const workspaceRoot = await createGitSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const bottomLabels = await bottomPanelLabels(window);
    const problemsLabels = await problemsPanelLabels(window);
    const outputLabels = await outputPanelLabels(window);
    const welcomeLabels = await workspaceWelcomeLabels(window);
    const projectLabels = await projectInspectorLabels(window);
    const debugLabels = await debugPanelLabels(window);
    const shellLabels = await shellPanelLabels(window);

    await window.getByRole("tab", { name: shellLabels.explorer }).click();
    await expect(window.locator(".panel-shell--explorer").getByRole("heading", { name: shellLabels.explorer })).toBeVisible();
    await window.getByRole("button", { name: shellLabels.explorerActions }).click();
    const explorerMenuItem = window.getByRole("menuitemcheckbox", { name: shellLabels.explorerFoldersView });
    await expect(explorerMenuItem).toHaveAttribute("aria-checked", "true");
    await expect(explorerMenuItem).toBeDisabled();

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();
    await window.getByRole("button", { name: shellLabels.sourceControlActions }).click();
    const sourceControlMenuItem = window.getByRole("menuitemcheckbox", { name: shellLabels.sourceControlChangesView });
    await expect(sourceControlMenuItem).toHaveAttribute("aria-checked", "true");
    await expect(sourceControlMenuItem).toBeDisabled();
    await expect(window.getByLabel(shellLabels.commitMessage)).toBeVisible();

    await window.getByRole("tab", { name: shellLabels.search }).click();
    await expect(window.getByRole("heading", { name: shellLabels.search })).toBeVisible();
    await window.getByLabel(shellLabels.searchQuery).fill("fn");
    await expect(window.getByLabel(shellLabels.replaceText)).toBeVisible();

    await expect(window.getByRole("tablist", { name: bottomLabels.tabList })).toBeVisible();
    await window.getByRole("tab", { name: bottomLabels.problems }).click();
    await expect(window.getByRole("heading", { name: problemsLabels.heading })).toBeVisible();
    await expect(window.getByLabel(problemsLabels.severityFilter)).toBeVisible();
    await expect(window.getByLabel(problemsLabels.sourceFilter)).toBeVisible();
    await window.getByRole("tab", { name: bottomLabels.output }).click();
    await expect(window.getByRole("heading", { name: outputLabels.heading })).toBeVisible();
    await window.getByRole("tab", { name: bottomLabels.terminal }).click();
    await expect(window.getByRole("heading", { name: shellLabels.terminal })).toBeVisible();

    await window.getByRole("tab", { name: bottomLabels.config }).click();
    const runConfigLabels = await runConfigurationLabels(window);
    await expect(window.getByRole("heading", { name: runConfigLabels.heading })).toBeVisible();
    const runConfigPanel = window.locator(".run-config-panel");
    await expect(runConfigPanel.getByRole("button", { name: runConfigLabels.runSelected })).toBeVisible();
    await expect(runConfigPanel.getByRole("button", { name: runConfigLabels.debugSelected })).toBeVisible();
    await expect(runConfigPanel.getByRole("button", { name: runConfigLabels.cancel })).toBeVisible();

    await window.getByRole("tab", { name: bottomLabels.terminal }).click();
    await expect(window.getByRole("heading", { name: shellLabels.terminal })).toBeVisible();
    await expect(window.getByRole("button", { name: shellLabels.restartTerminal })).toBeVisible();

    const rightTabs = window.locator(".right-sidebar-tabs");
    await rightTabs.getByRole("tab", { name: shellLabels.info }).click();
    await expect(window.locator("#reml-ide-right-panel").getByRole("heading", { name: welcomeLabels.health })).toBeVisible();
    const sidebarHealth = window.locator(".sidebar-health");
    await expect(sidebarHealth.locator(".sidebar-health__row")).toHaveCount(12);
    await expect(sidebarHealth.getByText(welcomeLabels.performance).first()).toBeVisible();
    await expect(sidebarHealth.getByText(welcomeLabels.resourceMonitor).first()).toBeVisible();
    await expect(sidebarHealth.getByText(welcomeLabels.terminal).first()).toBeVisible();
    await expect(sidebarHealth.getByText(welcomeLabels.search).first()).toBeVisible();

    await sidebarHealth
      .locator(".sidebar-health__row")
      .filter({ hasText: welcomeLabels.runConfig })
      .getByRole("button", { name: `${welcomeLabels.runConfig}: ${welcomeLabels.actionRunConfig}` })
      .click();
    await expect(window.getByRole("heading", { name: runConfigLabels.heading })).toBeVisible();

    await rightTabs.getByRole("tab", { name: shellLabels.info }).click();
    await sidebarHealth
      .locator(".sidebar-health__row")
      .filter({ hasText: welcomeLabels.projectIndex })
      .getByRole("button", { name: `${welcomeLabels.projectIndex}: ${welcomeLabels.actionProject}` })
      .click();
    await expect(window.getByRole("heading", { name: projectLabels.title })).toBeVisible();

    await rightTabs.getByRole("tab", { name: shellLabels.info }).click();
    await sidebarHealth
      .locator(".sidebar-health__row")
      .filter({ hasText: welcomeLabels.debugAdapter })
      .getByRole("button", { name: `${welcomeLabels.debugAdapter}: ${welcomeLabels.actionDebug}` })
      .click();
    await expect(
      window.locator("#reml-ide-right-panel").getByRole("heading", { name: debugLabels.heading, exact: true }),
    ).toBeVisible();

    await rightTabs.getByRole("tab", { name: shellLabels.info }).click();
    await sidebarHealth
      .locator(".sidebar-health__row")
      .filter({ hasText: welcomeLabels.git })
      .getByRole("button", { name: `${welcomeLabels.git}: ${welcomeLabels.actionGit}` })
      .click();
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();

    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    await expect(window.getByRole("button", { name: /^戻る / })).toBeVisible();
    await expect(window.getByRole("button", { name: /^進む / })).toBeVisible();
  } finally {
    await app.close();
  }
});

test("source control graph view loads commit history without hiding changes view", async () => {
  const workspaceRoot = await createGitSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await expect(sourcePanel.getByRole("tab", { name: sourceLabels.changesView })).toHaveAttribute("aria-selected", "true");
    await sourcePanel.getByRole("tab", { name: sourceLabels.graphView }).click();
    await expect(sourcePanel.getByText(sourceLabels.graphLoaded)).toBeVisible();
    await expect(sourcePanel.getByLabel(sourceLabels.graphSearch)).toBeVisible();
    await expect(sourcePanel.getByRole("button", { name: sourceLabels.graphLoadMore, exact: true })).toBeVisible();
    await sourcePanel.getByLabel(sourceLabels.graphSearch).fill("initial");
    const initialCommit = sourcePanel.getByRole("option", { name: /initial/ });
    await expect(initialCommit).toBeVisible();
    await expect(initialCommit).toHaveAttribute("aria-selected", "true");
    await expect(sourcePanel.getByText("main.reml")).toBeVisible();
    await sourcePanel.getByText("main.reml").click();
    await expect(window.getByText("diff --git")).toBeVisible();
    await sourcePanel.getByRole("tab", { name: sourceLabels.changesView }).click();
    await expect(window.getByLabel(shellLabels.commitMessage)).toBeVisible();
  } finally {
    await app.close();
  }
});

test("source control graph view shows branch merge tag details and filters", async () => {
  const workspaceRoot = await createGitGraphWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await sourcePanel.getByRole("tab", { name: sourceLabels.graphView }).click();

    await expect(sourcePanel.getByRole("option", { name: /merge feature/ })).toBeVisible();
    await expect(sourcePanel.getByText("HEAD").first()).toBeVisible();
    await expect(sourcePanel.locator(".source-control-panel__graph-ref--tag").filter({ hasText: "v1.0" }).first()).toBeVisible();
    await expect(sourcePanel.getByText("merge").first()).toBeVisible();
    await expect(sourcePanel.getByLabel(sourceLabels.graphDetails)).toBeVisible();

    const mergeCommit = sourcePanel.getByRole("option", { name: /merge feature.*merge commit/ });
    await mergeCommit.click();
    await expect(mergeCommit).toHaveAttribute("aria-selected", "true");

    await sourcePanel.getByLabel(sourceLabels.graphSearch).fill("feature work");
    const featureCommit = sourcePanel.getByRole("option", { name: /feature work/ });
    await expect(featureCommit).toBeVisible();
    await featureCommit.click();
    await expect(sourcePanel.getByText("feature.reml").first()).toBeVisible();
    await sourcePanel.getByLabel(sourceLabels.graphSearch).fill("");

    await sourcePanel.getByLabel(sourceLabels.graphBranchFilter).selectOption("feature");
    await expect(sourcePanel.getByRole("option", { name: /feature work/ })).toBeVisible();
    await sourcePanel.getByRole("button", { name: sourceLabels.graphLoadMore, exact: true }).click();
    await expect(sourcePanel.getByRole("option", { name: /feature work/ })).toBeVisible();
  } finally {
    await app.close();
  }
});

test("source control hunk actions follow staged and unstaged diff mode", async () => {
  const workspaceRoot = await createGitHunkWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();

    await sourcePanel.getByText("main.reml").first().click();
    await expect(sourcePanel.getByRole("tab", { name: sourceLabels.unstagedDiff })).toHaveAttribute("aria-selected", "true");
    await sourcePanel.getByRole("button", { name: sourceLabels.stageHunk }).click();
    await expect
      .poll(async () => {
        const { stdout } = await execFileAsync("git", ["-C", workspaceRoot, "diff", "--cached", "--", "main.reml"]);
        return stdout;
      }, { timeout: 12000 })
      .toContain("  10");

    await expect(sourcePanel.getByRole("tab", { name: sourceLabels.stagedDiff })).toHaveAttribute("aria-selected", "true");
    await sourcePanel.getByRole("button", { name: sourceLabels.unstageHunk }).click();
    await expect
      .poll(async () => {
        const { stdout } = await execFileAsync("git", ["-C", workspaceRoot, "diff", "--cached", "--", "main.reml"]);
        return stdout.trim();
      }, { timeout: 12000 })
      .toBe("");
  } finally {
    await app.close();
  }
});

test("source control binary diff explains unavailable hunk actions", async () => {
  const workspaceRoot = await createGitBinaryWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();

    await sourcePanel.getByText("blob.bin").first().click();
    await expect(sourcePanel.getByText(sourceLabels.binaryNotice)).toBeVisible();
    await expect(sourcePanel.getByRole("button", { name: sourceLabels.stageHunk })).toHaveCount(0);
    await expect(sourcePanel.getByRole("button", { name: sourceLabels.unstageHunk })).toHaveCount(0);
  } finally {
    await app.close();
  }
});

test("source control deleted file diff editor shows deleted state", async () => {
  const workspaceRoot = await createGitDeletedWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();

    const deletedRow = sourcePanel.locator(".source-control-panel__row").filter({ hasText: "old.reml" }).first();
    await expect(deletedRow).toBeVisible();
    await deletedRow.hover();
    await deletedRow.getByTitle(sourceLabels.openDiff).click();
    await expect(window.locator(".git-diff-editor__bar").getByText("old.reml")).toBeVisible();
    await expect(window.locator(".git-diff-editor__bar").getByText(sourceLabels.deletedDiff)).toBeVisible();
  } finally {
    await app.close();
  }
});

test("source control file actions stage all and discard with confirmation", async () => {
  const workspaceRoot = await createGitHunkWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();

    await sourcePanel.getByRole("button", { name: sourceLabels.stageAll }).first().click();
    await expect
      .poll(async () => {
        const { stdout } = await execFileAsync("git", ["-C", workspaceRoot, "diff", "--cached", "--", "main.reml"]);
        return stdout;
      }, { timeout: 12000 })
      .toContain("  10");
    await expect(sourcePanel.locator(".source-control-panel__section--staged").filter({ hasText: "main.reml" })).toBeVisible();
    await expect(sourcePanel.locator(".source-control-panel__section--changes").filter({ hasText: "main.reml" })).toHaveCount(0);

    const stagedRow = sourcePanel.locator(".source-control-panel__section--staged .source-control-panel__row").filter({ hasText: "main.reml" }).first();
    await expect(stagedRow).toBeVisible();
    await stagedRow.hover();
    await stagedRow.getByTitle(sourceLabels.discardFile).click();
    await window
      .getByRole("dialog", { name: sourceLabels.discardDialogTitle })
      .getByRole("button", { name: sourceLabels.discardConfirm })
      .click();
    await expect
      .poll(async () => {
        const { stdout } = await execFileAsync("git", ["-C", workspaceRoot, "status", "--porcelain=v1"]);
        return stdout.trim();
      }, { timeout: 12000 })
      .toBe("");
  } finally {
    await app.close();
  }
});

test("source control merge conflicts stay isolated and block commits", async () => {
  const workspaceRoot = await createGitConflictWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const shellLabels = await shellPanelLabels(window);
    const sourceLabels = await sourceControlLabels(window);

    await window.getByRole("tab", { name: shellLabels.sourceControlTab }).click();
    const sourcePanel = window.locator(".source-control-panel");
    await expect(window.getByRole("heading", { name: shellLabels.sourceControl })).toBeVisible();

    const conflictSection = sourcePanel.locator(".source-control-panel__section--conflicts");
    await expect(conflictSection.getByText(sourceLabels.mergeConflicts)).toBeVisible();
    await expect(conflictSection.locator(".source-control-panel__row").filter({ hasText: "main.reml" })).toBeVisible();
    await expect(sourcePanel.locator(".source-control-panel__section--changes").filter({ hasText: "main.reml" })).toHaveCount(0);
    await expect(sourcePanel.getByText(sourceLabels.conflictCommitBlocked)).toBeVisible();

    const conflictRow = conflictSection.locator(".source-control-panel__row").filter({ hasText: "main.reml" }).first();
    await conflictRow.locator(".source-control-panel__entry").click();
    await expect(sourcePanel.getByText(sourceLabels.conflictResolveHint)).toBeVisible();
    await conflictRow.hover();
    await conflictSection.getByTitle(sourceLabels.openFile).click();
    await expect(window.locator(".tabbar-v3__tab-button").filter({ hasText: "main.reml" }).locator(".git-decoration--conflict")).toBeVisible();
    await expect(window.locator(".reml-git-conflict-line")).toHaveCount(3);

    await window.getByLabel(shellLabels.commitMessage).fill("try conflict commit");
    await expect(sourcePanel.getByRole("button", { name: sourceLabels.commit })).toBeDisabled();
  } finally {
    await app.close();
  }
});

test("run configuration editor creates and saves workspace configuration", async () => {
  const workspaceRoot = await createSmokeWorkspace();
  const app = await launchIdeApp({ workspaceRoot });
  let appClosed = false;

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const bottomLabels = await bottomPanelLabels(window);
    const runConfigLabels = await runConfigurationLabels(window);
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    await window.evaluate(
      (rootPath) => {
        window.__remlIdeTest?.openVirtualWorkspace(rootPath, [
          {
            path: `${rootPath}/main.reml`,
            content: [
              "module smoke.main",
              "",
              "fn main() -> Int {",
              "  0",
              "}",
              "",
            ].join("\n"),
          },
        ]);
        window.__remlIdeTest?.setExecutionEngineDescriptors([
          { engine: "aot", support: "supported", profiles: ["normal", "deterministic", "debug", "const"], required_capabilities: [], run_supported: true, debug_supported: true, trace_supported: false, artifact_kinds: ["executable"], debug_adapter: "lldb_dap" },
          { engine: "llvm_jit", support: "experimental", profiles: ["normal", "deterministic", "debug", "const"], required_capabilities: ["jit"], run_supported: true, debug_supported: false, trace_supported: false, artifact_kinds: ["mir", "llvm_ir"] },
          { engine: "mir", support: "supported", profiles: ["normal", "deterministic", "debug", "const"], required_capabilities: [], run_supported: true, debug_supported: true, trace_supported: true, artifact_kinds: ["source", "mir", "trace"], debug_adapter: "reml_mir_dap" },
        ]);
      },
      workspaceRoot,
    );
    await expect(window.getByRole("tab", { name: /main\.reml/ })).toBeVisible({ timeout: 12000 });

    await window.getByRole("tab", { name: bottomLabels.config }).click();
    const runConfigPanel = window.locator(".run-config-panel");
    await runConfigPanel
      .getByRole("button", { name: new RegExp(`^(${escapeRegex(runConfigLabels.new)}|${escapeRegex(runConfigLabels.newConfiguration)})$`) })
      .click();
    await runConfigPanel.getByLabel(runConfigLabels.nameInput).fill("");
    await expect(runConfigPanel.getByRole("button", { name: runConfigLabels.save })).toBeDisabled();
    await runConfigPanel.getByLabel(runConfigLabels.nameInput).fill("Saved Smoke Run");
    await runConfigPanel.getByLabel(runConfigLabels.targetPathInput).fill("main.reml");
    await runConfigPanel.getByLabel(runConfigLabels.workingDirectoryInput).fill(".");
    await runConfigPanel.getByLabel(runConfigLabels.engineInput).selectOption("mir");
    await runConfigPanel.getByLabel(runConfigLabels.profileInput).selectOption("debug");
    await runConfigPanel.getByLabel(runConfigLabels.capabilitiesInput).fill("console\nclock");
    await runConfigPanel.getByLabel(runConfigLabels.argumentsInput).fill("--smoke\n--verbose");
    await runConfigPanel.getByRole("button", { name: runConfigLabels.add }).click();
    await runConfigPanel.getByLabel(runConfigLabels.environmentNameInput).fill("REML_IDE_E2E");
    await runConfigPanel.getByLabel(runConfigLabels.environmentValueInput).fill("1");
    await runConfigPanel.getByLabel(runConfigLabels.stdinInput).fill("hello stdin");
    await runConfigPanel.getByLabel(runConfigLabels.timeoutInput).fill("5000");
    await runConfigPanel.getByRole("button", { name: runConfigLabels.save }).click();

    await expect
      .poll(() => readFileIfExists(join(workspaceRoot, ".reml/ide/run-configurations.json")), {
        timeout: 12000,
      })
      .toContain("Saved Smoke Run");
    const configContent = await readFile(
      join(workspaceRoot, ".reml/ide/run-configurations.json"),
      "utf8",
    );
    expect(JSON.parse(configContent)).toMatchObject({
      version: 3,
      configurations: [
        {
          name: "Saved Smoke Run",
          target_path: "main.reml",
          args: ["--smoke", "--verbose"],
          env: { REML_IDE_E2E: "1" },
          cwd: ".",
          stdin: "hello stdin",
          timeout_ms: 5000,
          engine: "mir",
          profile: "debug",
          capabilities: ["console", "clock"],
        },
      ],
    });

    await app.close();
    appClosed = true;
    const reopenedApp = await launchIdeApp({ workspaceRoot });
    try {
      const reopenedWindow = await reopenedApp.firstWindow();
      await reopenedWindow.waitForLoadState("domcontentloaded");
      const reopenedBottomLabels = await bottomPanelLabels(reopenedWindow);
      await reopenedWindow.getByRole("tab", { name: reopenedBottomLabels.config }).click();
      await expect(
        reopenedWindow.locator(".run-config-panel").getByRole("button", { name: /Saved Smoke Run/ }).first(),
      ).toBeVisible();
    } finally {
      await reopenedApp.close();
    }
  } finally {
    if (!appClosed) {
      await app.close();
    }
  }
});

test("diagnostics view invalidates on active file switch, tab close, and workspace close", async () => {
  const workspaceRoot = await createDiagnosticsWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    const brokenPath = join(workspaceRoot, "broken.reml");
    const okPath = join(workspaceRoot, "ok.reml");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const problemsLabels = await problemsPanelLabels(window);
    const outputLabels = await outputPanelLabels(window);
    await window.evaluate(
      ({ rootPath, brokenPath, okPath }) => {
        window.__remlIdeTest?.openVirtualWorkspace(rootPath, [
          { path: brokenPath, content: "fn broken( =\n" },
          { path: okPath, content: "module diagnostics.ok\n" },
        ]);
        window.__remlIdeTest?.publishDiagnostics([
          {
            uri: `file://${brokenPath}`,
            diagnostics: [
              {
                range: {
                  start: { line: 0, character: 10 },
                  end: { line: 0, character: 11 },
                },
                severity: 1,
                code: "parser.expected-token",
                source: "Reml LSP",
                message: "expected token",
              },
            ],
          },
        ]);
      },
      { rootPath: workspaceRoot, brokenPath, okPath },
    );

    await window.getByRole("tab", { name: bottomLabels.problems }).click();
    const problemItems = window.locator(".problem-item");
    await expect(problemItems.first()).toBeVisible({ timeout: 12000 });
    await expect(window.locator(".diagnostic-decoration--error").first()).toBeVisible();

    await window.getByRole("button", { name: problemsLabels.activeScope }).click();
    await expect(problemItems.first()).toBeVisible();

    await window.getByRole("tab", { name: /ok.reml/ }).click();
    await expect(window.getByText(problemsLabels.emptyTitle)).toBeVisible();

    await window.getByRole("button", { name: problemsLabels.workspaceScope }).click();
    await expect(problemItems.first()).toBeVisible();

    await window.getByRole("button", { name: "broken.reml を閉じる" }).click();
    await window
      .getByRole("dialog", { name: /未保存の変更があります。/ })
      .getByRole("button", { name: "Continue" })
      .click({ timeout: 1000 })
      .catch(() => {});
    await window.evaluate((path) => window.__remlIdeTest?.closeDocument(path), brokenPath);
    await expect(problemItems).toHaveCount(0, { timeout: 12000 });

    await window.evaluate((brokenPath) => {
      window.__remlIdeTest?.publishDiagnostics([
        {
          uri: `file://${brokenPath}`,
          diagnostics: [
            {
              range: {
                start: { line: 0, character: 10 },
                end: { line: 0, character: 11 },
              },
              severity: 1,
              code: "parser.expected-token",
              source: "Reml LSP",
              message: "expected token",
            },
          ],
        },
      ]);
    }, brokenPath);
    await expect(problemItems.first()).toBeVisible({ timeout: 12000 });

    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    await window.locator(".command-palette__input").fill(">フォルダを閉じる");
    await expect(window.locator(".command-action").filter({ hasText: "フォルダを閉じる" })).toBeVisible();
    await window.keyboard.press("Enter");
    await window
      .getByRole("dialog", { name: /未保存の変更があります。/ })
      .getByRole("button", { name: "Continue" })
      .click({ timeout: 1000 })
      .catch(() => {});
    await window.evaluate(() => window.__remlIdeTest?.closeWorkspace());
    await expect(window.locator(".workspace-welcome").getByText("Workspace 未選択").first()).toBeVisible({
      timeout: 12000,
    });
    await expect(problemItems).toHaveCount(0);
  } finally {
    await app.close();
  }
});

test("task problems reveal output logs and invalidate stale task results", async () => {
  const workspaceRoot = await createDiagnosticsWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const problemsLabels = await problemsPanelLabels(window);
    const outputLabels = await outputPanelLabels(window);
    const targetPath = join(workspaceRoot, "broken.reml");
    const checkStdout = JSON.stringify(
      {
        diagnostics: [
          {
            code: "parser.expected-token",
            domain: "parser",
            severity: "error",
            message: "expected token from check",
            location: {
              file: targetPath,
              line: 1,
              column: 11,
            },
          },
        ],
      },
      null,
      2,
    );

    await window.evaluate(
      ({ rootPath, targetPath, checkStdout }) => {
        window.__remlIdeTest?.openVirtualWorkspace(rootPath, [
          { path: targetPath, content: "fn broken( =\n" },
        ]);
        window.__remlIdeTest?.setCheckResult({
          targetPath,
          exitCode: 1,
          success: false,
          stdout: checkStdout,
          stderr: "",
          durationMs: 42,
        });
      },
      { rootPath: workspaceRoot, targetPath, checkStdout },
    );

    await window.getByRole("tab", { name: bottomLabels.problems }).click();
    await expect(window.getByText("expected token from check").first()).toBeVisible({ timeout: 12000 });
    await expect(window.getByText(problemsLabels.outputWithLog).first()).toBeVisible();
    await expect(window.getByText(new RegExp(`${problemsLabels.runId} #`)).first()).toBeVisible();
    await window.getByRole("button", { name: problemsLabels.output }).first().click();

    await expect(window.getByRole("tab", { name: bottomLabels.output })).toHaveAttribute("aria-selected", "true");
    await expect(window.getByText(outputLabels.revealed)).toBeVisible();
    await expect(window.getByText(new RegExp(`${outputLabels.run} #`)).first()).toBeVisible();
    await expect(window.getByText(outputLabels.history)).toBeVisible();
    await expect(window.getByText(/stdout:log/).first()).toBeVisible();
    await expect(window.getByText("parser.expected-token").first()).toBeVisible();

    await window.evaluate((targetPath) => {
      window.__remlIdeTest?.startTask("check", targetPath);
    }, targetPath);
    await window.getByRole("tab", { name: bottomLabels.problems }).click();
    await expect(window.getByText(problemsLabels.stale).first()).toBeVisible();

    await window.evaluate((targetPath) => {
      window.__remlIdeTest?.invalidateTaskResultsForPath(targetPath);
    }, targetPath);
    await expect(window.getByText("expected token from check")).toHaveCount(0);
  } finally {
    await app.close();
  }
});

test("build output keeps issues and history below expanded logs", async () => {
  const workspaceRoot = await createDiagnosticsWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const outputLabels = await outputPanelLabels(window);
    const targetPath = join(workspaceRoot, "broken.reml");
    const stderr = Array.from({ length: 36 }, (_, index) => `llc error line ${index + 1}`).join("\n");

    await window.evaluate(
      ({ rootPath, targetPath, stderr }) => {
        window.__remlIdeTest?.openVirtualWorkspace(rootPath, [
          { path: targetPath, content: "fn broken() -> i32 { 1 }\n" },
        ]);
        window.__remlIdeTest?.startTask("build", targetPath);
        window.__remlIdeTest?.setBuildRunResult({
          targetPath,
          executablePath: `${rootPath}/.reml/build/broken`,
          success: false,
          message: "llc failed",
          stages: [
            {
              stage: "frontend",
              command: "reml_frontend",
              args: [targetPath],
              exitCode: 0,
              success: true,
              stdout: "frontend ok\n".repeat(12),
              stderr: "",
              durationMs: 12,
            },
            {
              stage: "llc",
              command: "llc",
              args: ["broken.ll"],
              exitCode: 1,
              success: false,
              stdout: "",
              stderr,
              durationMs: 42,
            },
          ],
          execution: null,
          durationMs: 54,
          issues: [
            {
              kind: "tool_error",
              severity: "error",
              stage: "llc",
              summary: "llc failed",
              detail: "llc failed while compiling broken.ll",
              filePath: targetPath,
              line: 1,
              column: 1,
              exitCode: 1,
              outputChannel: "build",
              streamChannel: "stderr",
              logLineStart: 1,
              logLineEnd: 2,
            },
          ],
        });
      },
      { rootPath: workspaceRoot, targetPath, stderr },
    );

    await window.getByRole("tab", { name: bottomLabels.output }).click();
    await window.getByRole("button", { name: outputLabels.build }).click();

    const logs = window.locator(".raw-log-card").first();
    const issues = window.locator(".issue-list-card").first();
    const history = window.locator(".output-history").first();
    await expect(logs).toBeVisible();
    await expect(issues).toBeVisible();
    await expect(history).toBeVisible();

    const boxes = await Promise.all([logs.boundingBox(), issues.boundingBox(), history.boundingBox()]);
    expect(boxes[0]).not.toBeNull();
    expect(boxes[1]).not.toBeNull();
    expect(boxes[2]).not.toBeNull();
    expect(boxes[0]!.y + boxes[0]!.height).toBeLessThanOrEqual(boxes[1]!.y + 1);
    expect(boxes[1]!.y + boxes[1]!.height).toBeLessThanOrEqual(boxes[2]!.y + 1);
  } finally {
    await app.close();
  }
});

test("symbol docs command opens mapped reference chapter", async () => {
  const workspaceRoot = await createDocsJumpWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const mainPath = join(workspaceRoot, "main.reml");
    await window.evaluate(
      ({ rootPath, mainPath }) => {
        window.__remlIdeTest?.openVirtualWorkspace(rootPath, [
          {
            path: mainPath,
            content: [
              "module docs.jump",
              "use std.text as Text",
              "fn run() -> Int {",
              "  Text.length(\"a\")",
              "}",
              "",
            ].join("\n"),
          },
        ]);
      },
      { rootPath: workspaceRoot, mainPath },
    );
    await window.evaluate(() => window.__remlIdeTest?.buildProjectIndex());
    await expect(window.getByRole("tab", { name: /main.reml/ })).toBeVisible({ timeout: 12000 });

    await expect
      .poll(async () => window.evaluate(() => window.__remlIdeTest?.setCursor(4, 3) ?? false), {
        timeout: 12000,
      })
      .toBe(true);
    await window.keyboard.press(process.platform === "darwin" ? "Meta+Shift+P" : "Control+Shift+P");
    await window.locator(".command-palette__input").fill(">Symbol Docs");
    await window.locator(".command-action").filter({ hasText: "Symbol Docs / Spec を開く" }).click();

    await expect(window.getByRole("tab", { name: /reference\.md/ })).toBeVisible({ timeout: 12000 });
  } finally {
    await app.close();
  }
});

test("project index alias conflict supports workspace fix all preview", async () => {
  const workspaceRoot = await createAliasConflictWorkspace();
  const app = await launchIdeApp({ workspaceRoot });

  try {
    const window = await app.firstWindow();
    await window.waitForLoadState("domcontentloaded");
    await window.waitForFunction(() => Boolean(window.__remlIdeTest));
    const bottomLabels = await bottomPanelLabels(window);
    const projectLabels = await projectInspectorLabels(window);
    const codeActionLabels = await codeActionLabelsForPage(window);
    const shellLabels = await shellPanelLabels(window);
    const firstPath = join(workspaceRoot, "one.reml");
    const secondPath = join(workspaceRoot, "two.reml");
    await window.evaluate(
      ({ rootPath, firstPath, secondPath }) => {
        window.__remlIdeTest?.openVirtualWorkspace(rootPath, [
          {
            path: firstPath,
            content: [
              "module alias.one",
              "use std.text as Text",
              "use other.text as Text",
              "fn run() -> Int { Text.length(\"a\") }",
              "",
            ].join("\n"),
          },
          {
            path: secondPath,
            content: [
              "module alias.two",
              "use std.text as Text",
              "use local.text as Text",
              "fn run() -> Int { Text.length(\"b\") }",
              "",
            ].join("\n"),
          },
        ]);
      },
      { rootPath: workspaceRoot, firstPath, secondPath },
    );

    await window.getByRole("tab", { name: bottomLabels.problems }).click();
    await expect(window.getByText("Import alias conflict: Text is already imported").first()).toBeVisible({
      timeout: 12000,
    });
    await expect(window.getByText("import.alias_conflict").first()).toBeVisible();
    await window.getByRole("tab", { name: shellLabels.project }).click();
    await expect(window.getByRole("heading", { name: projectLabels.issues })).toBeVisible();
    await expect(window.getByText("Import alias conflict: Text is already imported").first()).toBeVisible();
    await window.getByRole("button", { name: projectLabels.quickFix }).first().click();

    const quickFixDialog = window.getByRole("dialog", { name: codeActionLabels.title });
    await expect(quickFixDialog).toBeVisible();
    await expect(window.getByText("Remove conflicting import: use other.text as Text").first()).toBeVisible();
    await quickFixDialog.getByRole("button", { name: codeActionLabels.previewWorkspaceFixes }).click();
    await expect(window.getByText(/Workspace preview: 2 diagnostics/)).toBeVisible({ timeout: 12000 });
    const modalItems = quickFixDialog.locator(".code-action-modal__item");
    await expect(modalItems.filter({ hasText: "one.reml" }).first()).toBeVisible();
    await expect(modalItems.filter({ hasText: "two.reml" }).first()).toBeVisible();
  } finally {
    await app.close();
  }
});

async function createDocsJumpWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-docs-jump-${Date.now()}`);
  await mkdir(join(root, "libraries/std/text"), { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module docs.jump",
      "use std.text as Text",
      "fn run() -> Int {",
      "  Text.length(\"a\")",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(join(root, "libraries/std/text/reference.md"), "# std.text\n", "utf8");
  return root;
}

async function createAliasConflictWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-alias-conflict-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "one.reml"),
    [
      "module alias.one",
      "use std.text as Text",
      "use other.text as Text",
      "fn run() -> Int { Text.length(\"a\") }",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(
    join(root, "two.reml"),
    [
      "module alias.two",
      "use std.text as Text",
      "use local.text as Text",
      "fn run() -> Int { Text.length(\"b\") }",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function createSmokeWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-smoke-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function createSplitWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-split-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(
    join(root, "side.reml"),
    [
      "module smoke.side",
      "",
      "fn side() -> Int {",
      "  1",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function createLanguageWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-language-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(
    join(root, "notes.txt"),
    [
      "use std.text as Text",
      "use other.text as Text",
      "fn not_reml( =",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function createDiagnosticsWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-diagnostics-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(join(root, "broken.reml"), "fn broken( =\n", "utf8");
  await writeFile(
    join(root, "ok.reml"),
    [
      "module diagnostics.ok",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function dragHandle(page: Page, handle: Locator, deltaX: number) {
  const box = await handle.boundingBox();
  expect(box).not.toBeNull();
  if (!box) {
    throw new Error("resize handle is not visible");
  }
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + deltaX, y, { steps: 6 });
  await page.mouse.up();
}

async function bottomPanelLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return BOTTOM_PANEL_TEST_LABELS[locale];
}

async function shellPanelLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return SHELL_PANEL_TEST_LABELS[locale];
}

async function sourceControlLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return SOURCE_CONTROL_TEST_LABELS[locale];
}

async function runConfigurationLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return RUN_CONFIG_TEST_LABELS[locale];
}

async function problemsPanelLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return PROBLEMS_TEST_LABELS[locale];
}

async function statusBarLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return STATUS_BAR_TEST_LABELS[locale];
}

async function resourceMonitorLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return RESOURCE_MONITOR_TEST_LABELS[locale];
}

async function outputPanelLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return OUTPUT_PANEL_TEST_LABELS[locale];
}

async function projectInspectorLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return PROJECT_INSPECTOR_TEST_LABELS[locale];
}

async function codeActionLabelsForPage(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return CODE_ACTION_TEST_LABELS[locale];
}

async function workspaceWelcomeLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return WORKSPACE_WELCOME_TEST_LABELS[locale];
}

async function settingsPerformanceLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return SETTINGS_PERFORMANCE_TEST_LABELS[locale];
}

async function tunableDisabledStateLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return TUNABLE_DISABLED_STATE_TEST_LABELS[locale];
}

async function renameSymbolLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return RENAME_SYMBOL_TEST_LABELS[locale];
}

async function debugPanelLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return DEBUG_PANEL_TEST_LABELS[locale];
}

async function rightSidebarInfoLabels(page: Page) {
  const locale = await page.evaluate(() =>
    navigator.language.toLowerCase().startsWith("ja") ? "ja" : "en",
  );
  return RIGHT_SIDEBAR_TEST_LABELS[locale];
}

function appSettingsButton(page: Page, label: string) {
  return page
    .locator(".right-sidebar-tabs__actions, .tabbar-v3__toolbar")
    .getByRole("button", { name: label, exact: true });
}

function escapeRegex(value: string) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

async function createGitSmokeWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-phase-b-${Date.now()}`);
  await mkdir(join(root, ".reml/ide"), { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await writeFile(
    join(root, ".reml/ide/run-configurations.json"),
    JSON.stringify(
      {
        configurations: [
          {
            id: "smoke-run",
            name: "Smoke Run",
            targetPath: "main.reml",
            args: ["--smoke"],
            env: { REML_IDE_E2E: "1" },
            timeoutMs: 5000,
          },
        ],
      },
      null,
      2,
    ),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "init"]);
  await execFileAsync("git", ["-C", root, "config", "user.name", "Reml IDE Smoke"]);
  await execFileAsync("git", ["-C", root, "config", "user.email", "smoke@example.invalid"]);
  await execFileAsync("git", ["-C", root, "add", "."]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "initial"]);
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  1",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function createGitGraphWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-git-graph-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module graph.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "init", "-b", "main"]);
  await execFileAsync("git", ["-C", root, "config", "user.name", "Reml IDE Graph"]);
  await execFileAsync("git", ["-C", root, "config", "user.email", "graph@example.invalid"]);
  await execFileAsync("git", ["-C", root, "add", "."]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "initial"]);

  await writeFile(
    join(root, "main.reml"),
    [
      "module graph.main",
      "",
      "fn main() -> Int {",
      "  1",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "commit", "-am", "main work"]);

  await execFileAsync("git", ["-C", root, "checkout", "-b", "feature"]);
  await writeFile(
    join(root, "feature.reml"),
    [
      "module graph.feature",
      "",
      "fn feature() -> Int {",
      "  2",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "add", "feature.reml"]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "feature work"]);

  await execFileAsync("git", ["-C", root, "checkout", "main"]);
  await writeFile(join(root, "main-note.md"), "main branch note\n", "utf8");
  await execFileAsync("git", ["-C", root, "add", "main-note.md"]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "main after branch"]);
  await execFileAsync("git", ["-C", root, "merge", "--no-ff", "feature", "-m", "merge feature"]);
  await execFileAsync("git", ["-C", root, "tag", "v1.0"]);
  await writeFile(join(root, "working-tree-change.txt"), "not committed\n", "utf8");
  return root;
}

async function createGitHunkWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-git-hunk-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "init"]);
  await execFileAsync("git", ["-C", root, "config", "user.name", "Reml IDE Smoke"]);
  await execFileAsync("git", ["-C", root, "config", "user.email", "smoke@example.invalid"]);
  await execFileAsync("git", ["-C", root, "add", "."]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "initial"]);
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  10",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  return root;
}

async function createGitBinaryWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-git-binary-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(join(root, "blob.bin"), Buffer.from([0, 1, 2, 3, 4, 5]), "binary");
  await execFileAsync("git", ["-C", root, "init"]);
  await execFileAsync("git", ["-C", root, "config", "user.name", "Reml IDE Smoke"]);
  await execFileAsync("git", ["-C", root, "config", "user.email", "smoke@example.invalid"]);
  await execFileAsync("git", ["-C", root, "add", "."]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "initial"]);
  await writeFile(join(root, "blob.bin"), Buffer.from([0, 1, 2, 9, 10, 11]), "binary");
  return root;
}

async function createGitDeletedWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-git-deleted-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "old.reml"),
    [
      "module smoke.old",
      "",
      "fn old() -> Int {",
      "  1",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "init"]);
  await execFileAsync("git", ["-C", root, "config", "user.name", "Reml IDE Smoke"]);
  await execFileAsync("git", ["-C", root, "config", "user.email", "smoke@example.invalid"]);
  await execFileAsync("git", ["-C", root, "add", "."]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "initial"]);
  await execFileAsync("git", ["-C", root, "rm", "old.reml"]);
  return root;
}

async function createGitConflictWorkspace() {
  const root = join(tmpdir(), `reml-ide-v5-git-conflict-${Date.now()}`);
  await mkdir(root, { recursive: true });
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  0",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "init"]);
  await execFileAsync("git", ["-C", root, "config", "user.name", "Reml IDE Smoke"]);
  await execFileAsync("git", ["-C", root, "config", "user.email", "smoke@example.invalid"]);
  await execFileAsync("git", ["-C", root, "add", "."]);
  await execFileAsync("git", ["-C", root, "commit", "-m", "initial"]);
  await execFileAsync("git", ["-C", root, "checkout", "-b", "incoming"]);
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  2",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "commit", "-am", "incoming change"]);
  await execFileAsync("git", ["-C", root, "checkout", "-b", "current", "HEAD~1"]);
  await writeFile(
    join(root, "main.reml"),
    [
      "module smoke.main",
      "",
      "fn main() -> Int {",
      "  1",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await execFileAsync("git", ["-C", root, "commit", "-am", "current change"]);
  await execFileAsync("git", ["-C", root, "merge", "incoming"]).catch(() => undefined);
  return root;
}
