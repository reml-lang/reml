import { useEffect, useState } from "react";
import type { PerformanceProfile, RemlIDEUserSettings } from "../../../../shared/settingsSchema";
import { COMMAND_DEFINITIONS, type CommandId } from "../../../../shared/commandRegistry";
import { commandKeybindingMap, type KeybindingConflict } from "../../../../shared/keybindings";
import type { DeepPartial } from "../../stores/settingsStore";

type SettingsLocale = "en" | "ja";

type SettingsModalProps = {
  open: boolean;
  locale: SettingsLocale;
  settings: RemlIDEUserSettings;
  status: string;
  error: string | null;
  keybindingConflicts: KeybindingConflict[];
  onClose: () => void;
  onPatch: (patch: DeepPartial<RemlIDEUserSettings>) => Promise<void>;
  onReset: () => Promise<void>;
};

const SETTINGS_LABELS = {
  en: {
    title: "Settings",
    subtitle: "User settings",
    saving: "Saving",
    close: "Close",
    editor: "Editor",
    fontSize: "Font size",
    tabSize: "Tab size",
    wordWrap: "Word wrap",
    wordWrapOff: "Off",
    wordWrapOn: "On",
    wordWrapColumn: "Word wrap column",
    wordWrapBounded: "Bounded",
    minimap: "Minimap",
    smoothScrolling: "Smooth scrolling",
    autoSave: "Auto save",
    autoSaveDelay: "Auto save delay",
    performance: "Performance",
    performanceProfile: "Performance profile",
    performanceDescription: "Tune automatic background work for this machine and workspace.",
    profileFull: "Full",
    profileBalanced: "Balanced",
    profileLight: "Light",
    profileManual: "Manual",
    projectIndex: "Project Index",
    projectIndexEnabled: "Enable Project Index",
    projectIndexAutoBuild: "Build Project Index when opening a workspace",
    projectIndexIncrementalUpdates: "Update Project Index from file changes",
    projectIndexFallbackFullRebuild: "Fallback to full Project Index rebuild",
    projectIndexMaxWorkspaceSymbols: "Max workspace symbols",
    projectIndexDescription: "Controls indexing used by symbols, references, and inspector features.",
    git: "Git / Source Control",
    gitEnabled: "Enable Git integration",
    gitAutoRefresh: "Refresh Git status automatically",
    gitRefreshOnFileWatcher: "Refresh Git status from file changes",
    gitRefreshDebounce: "Git refresh delay",
    gitDecorations: "Show Git decorations",
    gitGraphEnabled: "Enable Git Graph",
    gitGraphMaxCommits: "Initial Git Graph commits",
    gitGraphShowRemotes: "Include remote refs",
    gitGraphShowTags: "Include tag refs",
    gitDescription: "Controls repository status refresh and source control decorations.",
    terminal: "Terminal",
    terminalEnabled: "Enable Terminal",
    terminalAutoStart: "Start Terminal automatically",
    terminalBufferLimit: "Terminal buffer limit",
    terminalFitOnResize: "Fit Terminal on resize",
    terminalDescription: "Controls pty startup, rendering, resize, and retained output.",
    search: "Search",
    searchEnabled: "Enable Search",
    searchPreloadFiles: "Preload workspace files",
    searchMaxFileResults: "Max file results",
    searchMaxTextResults: "Max text results",
    searchDescription: "Controls workspace scan and search result limits.",
    resourceMonitor: "Resource Monitor",
    resourceMonitorEnabled: "Enable Resource Monitor",
    resourceMonitorTrackIde: "Track IDE processes",
    resourceMonitorTrackRun: "Track Run processes",
    resourceMonitorTrackDebug: "Track Debug processes",
    resourceMonitorTrackTerminal: "Track Terminal processes",
    resourceMonitorSamplingInterval: "Sampling interval",
    resourceMonitorHistorySamples: "History samples",
    resourceMonitorWarningCpu: "CPU warning threshold",
    resourceMonitorWarningMemory: "Memory warning threshold",
    resourceMonitorDescription: "Controls process resource sampling and warning thresholds.",
    debug: "Debug",
    debugEnabled: "Enable Debug",
    debugArtifactsPreview: "Preview artifact source locations",
    debugDisassembly: "Enable Disassembly",
    debugMaxVariableChildren: "Max variable children",
    debugDescription: "Controls debug sessions, artifact previews, and disassembly requests.",
    output: "Output",
    outputMaxVisibleLogBytes: "Max visible log bytes",
    outputDescription: "Controls how much log text is rendered at once.",
    decorations: "Editor decorations",
    decorationsDiagnostics: "Diagnostics decorations",
    decorationsGitConflicts: "Git conflict decorations",
    decorationsBreakpoints: "Breakpoint decorations",
    decorationsExecutionLine: "Execution line decorations",
    decorationsArtifactMatches: "Artifact match decorations",
    decorationsDescription: "Controls editor markers and highlighted source locations.",
    languageTasks: "Language / Tasks",
    lspEnabled: "LSP enabled",
    restartLsp: "Restart LSP on workspace change",
    completion: "Completion capability",
    formatting: "Formatting capability",
    signatureHelp: "Signature help capability",
    inlayHints: "Inlay hints capability",
    semanticTokens: "Semantic tokens capability",
    workspaceSymbols: "Workspace symbols capability",
    formatOnSave: "Format on save",
    autoSaveBeforeTask: "Auto save before task",
    defaultOutput: "Default output",
    logRetention: "Log retention",
    keybindings: "Keybindings",
    capturing: "Press keys...",
    unset: "Unset",
    record: "Record",
    reset: "Reset to defaults",
    done: "Done",
  },
  ja: {
    title: "設定",
    subtitle: "ユーザー設定",
    saving: "保存中",
    close: "閉じる",
    editor: "エディター",
    fontSize: "フォントサイズ",
    tabSize: "タブサイズ",
    wordWrap: "折り返し",
    wordWrapOff: "オフ",
    wordWrapOn: "オン",
    wordWrapColumn: "指定列で折り返し",
    wordWrapBounded: "境界付き",
    minimap: "ミニマップ",
    smoothScrolling: "スムーズスクロール",
    autoSave: "自動保存",
    autoSaveDelay: "自動保存の遅延",
    performance: "パフォーマンス",
    performanceProfile: "パフォーマンスプロファイル",
    performanceDescription: "この環境とワークスペースに合わせて自動バックグラウンド処理を調整します。",
    profileFull: "フル",
    profileBalanced: "バランス",
    profileLight: "軽量",
    profileManual: "手動",
    projectIndex: "プロジェクトインデックス",
    projectIndexEnabled: "プロジェクトインデックスを有効化",
    projectIndexAutoBuild: "ワークスペースを開いた時にプロジェクトインデックスを構築",
    projectIndexIncrementalUpdates: "ファイル変更でプロジェクトインデックスを更新",
    projectIndexFallbackFullRebuild: "失敗時にプロジェクトインデックス全体を再構築",
    projectIndexMaxWorkspaceSymbols: "ワークスペースシンボルの最大数",
    projectIndexDescription: "シンボル、参照、インスペクター機能で使うインデックス処理を制御します。",
    git: "Git / ソース管理",
    gitEnabled: "Git 連携を有効化",
    gitAutoRefresh: "Git 状態を自動更新",
    gitRefreshOnFileWatcher: "ファイル変更で Git 状態を更新",
    gitRefreshDebounce: "Git 更新の遅延",
    gitDecorations: "Git 装飾を表示",
    gitGraphEnabled: "Git グラフを有効化",
    gitGraphMaxCommits: "Git グラフ初期 commit 数",
    gitGraphShowRemotes: "remote ref を含める",
    gitGraphShowTags: "tag ref を含める",
    gitDescription: "リポジトリ状態の更新とソース管理装飾を制御します。",
    terminal: "ターミナル",
    terminalEnabled: "ターミナルを有効化",
    terminalAutoStart: "ターミナルを自動開始",
    terminalBufferLimit: "ターミナルバッファ上限",
    terminalFitOnResize: "リサイズ時にターミナルを調整",
    terminalDescription: "pty 起動、描画、リサイズ、保持する出力を制御します。",
    search: "検索",
    searchEnabled: "検索を有効化",
    searchPreloadFiles: "ワークスペースファイルを先読み",
    searchMaxFileResults: "ファイル検索結果の最大数",
    searchMaxTextResults: "テキスト検索結果の最大数",
    searchDescription: "ワークスペース走査と検索結果数を制御します。",
    resourceMonitor: "リソースモニター",
    resourceMonitorEnabled: "リソースモニターを有効化",
    resourceMonitorTrackIde: "IDE プロセスを追跡",
    resourceMonitorTrackRun: "実行プロセスを追跡",
    resourceMonitorTrackDebug: "デバッグプロセスを追跡",
    resourceMonitorTrackTerminal: "ターミナルプロセスを追跡",
    resourceMonitorSamplingInterval: "サンプリング間隔",
    resourceMonitorHistorySamples: "履歴サンプル数",
    resourceMonitorWarningCpu: "CPU 警告しきい値",
    resourceMonitorWarningMemory: "メモリ警告しきい値",
    resourceMonitorDescription: "プロセスのリソース計測と警告しきい値を制御します。",
    debug: "デバッグ",
    debugEnabled: "デバッグを有効化",
    debugArtifactsPreview: "成果物のソース対応位置を先読み",
    debugDisassembly: "逆アセンブルを有効化",
    debugMaxVariableChildren: "変数の子要素最大数",
    debugDescription: "デバッグセッション、成果物プレビュー、逆アセンブル取得を制御します。",
    output: "出力",
    outputMaxVisibleLogBytes: "表示するログの最大バイト数",
    outputDescription: "一度に描画するログテキスト量を制御します。",
    decorations: "エディター装飾",
    decorationsDiagnostics: "診断装飾",
    decorationsGitConflicts: "Git conflict 装飾",
    decorationsBreakpoints: "ブレークポイント装飾",
    decorationsExecutionLine: "実行行装飾",
    decorationsArtifactMatches: "成果物対応位置装飾",
    decorationsDescription: "エディター上のマーカーと対応位置ハイライトを制御します。",
    languageTasks: "言語 / タスク",
    lspEnabled: "LSP を有効化",
    restartLsp: "ワークスペース変更時に LSP を再起動",
    completion: "補完機能",
    formatting: "フォーマット機能",
    signatureHelp: "シグネチャヘルプ機能",
    inlayHints: "インレイヒント機能",
    semanticTokens: "セマンティックトークン機能",
    workspaceSymbols: "ワークスペースシンボル機能",
    formatOnSave: "保存時にフォーマット",
    autoSaveBeforeTask: "タスク実行前に自動保存",
    defaultOutput: "既定の出力",
    logRetention: "ログ保持行数",
    keybindings: "キーバインド",
    capturing: "キー入力待ち...",
    unset: "未設定",
    record: "記録",
    reset: "デフォルトに戻す",
    done: "完了",
  },
} satisfies Record<SettingsLocale, Record<string, string>>;

const COMMAND_LABELS: Record<SettingsLocale, Partial<Record<CommandId, string>>> = {
  en: {
    "editor.save": "Save",
    "settings.open": "Open Settings",
    "task.check": "Run reml check",
    "task.buildRun": "Build / Run",
    "workspace.open": "Reload Workspace",
    "workspace.close": "Close Folder",
    "commandPalette.open": "Command Palette",
    "quickOpen.open": "Open File",
    "search.workspace": "Search Workspace",
    "panel.problems": "Show Problems Panel",
    "panel.system": "Show System Output",
    "panel.check": "Show Check Output",
    "panel.build": "Show Build Output",
    "panel.run": "Show Run Output",
    "navigation.definition": "Go to Definition",
    "navigation.back": "Go Back",
    "navigation.forward": "Go Forward",
    "lsp.restart": "Restart LSP",
    "navigation.documentSymbols": "Document Symbols",
    "navigation.workspaceSymbols": "Workspace Symbols",
    "navigation.symbolDocs": "Open Symbol Docs / Spec",
    "panel.sourceControl": "Show Source Control Panel",
    "panel.runConfig": "Show Run Configurations Panel",
    "panel.terminal": "Show Terminal Panel",
    "navigation.references": "Find References",
    "language.rename": "Rename Symbol",
    "layout.reset": "Reset Layout",
    "layout.splitRight": "Split Editor Right",
    "layout.splitDown": "Split Editor Down",
    "layout.closeEditorGroup": "Close Split Editor",
  },
  ja: {
    "editor.save": "保存",
    "settings.open": "設定を開く",
    "task.check": "reml check を実行",
    "task.buildRun": "ビルド / 実行",
    "workspace.open": "ワークスペースを再読込",
    "workspace.close": "フォルダを閉じる",
    "commandPalette.open": "コマンドパレットを開く",
    "quickOpen.open": "ファイルを開く",
    "search.workspace": "ワークスペースを検索",
    "panel.problems": "Problems パネルを表示",
    "panel.system": "system 出力を表示",
    "panel.check": "check 出力を表示",
    "panel.build": "build 出力を表示",
    "panel.run": "run 出力を表示",
    "navigation.definition": "定義へジャンプ",
    "navigation.back": "戻る",
    "navigation.forward": "進む",
    "lsp.restart": "LSP を再起動",
    "navigation.documentSymbols": "ドキュメントシンボルを取得",
    "navigation.workspaceSymbols": "ワークスペースシンボルを検索",
    "navigation.symbolDocs": "シンボルのドキュメント / 仕様を開く",
    "panel.sourceControl": "ソース管理パネルを表示",
    "panel.runConfig": "実行設定パネルを表示",
    "panel.terminal": "ターミナルパネルを表示",
    "navigation.references": "参照を検索",
    "language.rename": "シンボル名を変更",
    "layout.reset": "レイアウトをリセット",
    "layout.splitRight": "エディタを右に分割",
    "layout.splitDown": "エディタを下に分割",
    "layout.closeEditorGroup": "分割エディタを閉じる",
  },
};

export function SettingsModal({
  open,
  locale,
  settings,
  status,
  error,
  keybindingConflicts,
  onClose,
  onPatch,
  onReset,
}: SettingsModalProps) {
  const [capturingCommand, setCapturingCommand] = useState<string | null>(null);

  useEffect(() => {
    if (!capturingCommand) {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      const keybinding = formatCapturedKeybinding(event);
      if (keybinding) {
        void onPatch({ keybindings: { [capturingCommand]: keybinding } });
      }
      setCapturingCommand(null);
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [capturingCommand, onPatch]);

  if (!open) {
    return null;
  }
  const keybindings = commandKeybindingMap(settings.keybindings);
  const labels = SETTINGS_LABELS[locale];
  const patchManualSettings = (patch: DeepPartial<RemlIDEUserSettings>) =>
    onPatch({ performance: { profile: "manual" }, ...patch });
  const applyPerformanceProfile = (profile: PerformanceProfile) =>
    onPatch(performanceProfilePatch(profile));

  return (
    <div className="settings-modal-overlay" role="presentation" onMouseDown={onClose}>
      <section
        className="settings-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-modal-title"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <header className="settings-modal__header">
          <div>
            <h2 id="settings-modal-title">{labels.title}</h2>
            <span>{status === "saving" ? labels.saving : labels.subtitle}</span>
          </div>
          <button type="button" onClick={onClose}>
            {labels.close}
          </button>
        </header>

        {error ? <div className="settings-modal__error">{error}</div> : null}

        <div className="settings-modal__body">
          <fieldset className="settings-section">
            <legend>{labels.editor}</legend>
            <label className="settings-field">
              <span>{labels.fontSize}</span>
              <input
                type="number"
                min={8}
                max={32}
                value={settings.editor.fontSize}
                onChange={(event) =>
                  void onPatch({ editor: { fontSize: Number(event.currentTarget.value) } })
                }
              />
            </label>
            <label className="settings-field">
              <span>{labels.tabSize}</span>
              <input
                type="number"
                min={1}
                max={8}
                value={settings.editor.tabSize}
                onChange={(event) =>
                  void onPatch({ editor: { tabSize: Number(event.currentTarget.value) } })
                }
              />
            </label>
            <label className="settings-field">
              <span>{labels.wordWrap}</span>
              <select
                value={settings.editor.wordWrap}
                onChange={(event) =>
                  void onPatch({
                    editor: {
                      wordWrap: event.currentTarget.value as RemlIDEUserSettings["editor"]["wordWrap"],
                    },
                  })
                }
              >
                <option value="off">{labels.wordWrapOff}</option>
                <option value="on">{labels.wordWrapOn}</option>
                <option value="wordWrapColumn">{labels.wordWrapColumn}</option>
                <option value="bounded">{labels.wordWrapBounded}</option>
              </select>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.editor.minimap}
                onChange={(event) =>
                  void onPatch({ editor: { minimap: event.currentTarget.checked } })
                }
              />
              <span>{labels.minimap}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.editor.smoothScrolling}
                onChange={(event) =>
                  void onPatch({ editor: { smoothScrolling: event.currentTarget.checked } })
                }
              />
              <span>{labels.smoothScrolling}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.editor.autoSave}
                onChange={(event) =>
                  void onPatch({ editor: { autoSave: event.currentTarget.checked } })
                }
              />
              <span>{labels.autoSave}</span>
            </label>
            <label className="settings-field">
              <span>{labels.autoSaveDelay}</span>
              <input
                type="number"
                min={300}
                max={10000}
                step={100}
                value={settings.editor.autoSaveDelayMs}
                onChange={(event) =>
                  void onPatch({
                    editor: { autoSaveDelayMs: Number(event.currentTarget.value) },
                  })
                }
              />
            </label>
          </fieldset>

          <fieldset className="settings-section settings-section--wide">
            <legend>{labels.performance}</legend>
            <p className="settings-section__description">{labels.performanceDescription}</p>
            <label className="settings-field">
              <span>{labels.performanceProfile}</span>
              <select
                value={settings.performance.profile}
                onChange={(event) =>
                  void applyPerformanceProfile(event.currentTarget.value as PerformanceProfile)
                }
              >
                <option value="full">{labels.profileFull}</option>
                <option value="balanced">{labels.profileBalanced}</option>
                <option value="light">{labels.profileLight}</option>
                <option value="manual">{labels.profileManual}</option>
              </select>
            </label>
            <div className="settings-performance-grid">
              <section className="settings-subsection">
                <h3>{labels.projectIndex}</h3>
                <p>{labels.projectIndexDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.projectIndex.enabled}
                    onChange={(event) =>
                      void patchManualSettings({
                        projectIndex: { enabled: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.projectIndexEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.projectIndex.autoBuildOnWorkspaceOpen}
                    onChange={(event) =>
                      void patchManualSettings({
                        projectIndex: { autoBuildOnWorkspaceOpen: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.projectIndexAutoBuild}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.projectIndex.incrementalUpdates}
                    onChange={(event) =>
                      void patchManualSettings({
                        projectIndex: { incrementalUpdates: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.projectIndexIncrementalUpdates}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.projectIndex.fallbackFullRebuild}
                    onChange={(event) =>
                      void patchManualSettings({
                        projectIndex: { fallbackFullRebuild: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.projectIndexFallbackFullRebuild}</span>
                </label>
                <label className="settings-field">
                  <span>{labels.projectIndexMaxWorkspaceSymbols}</span>
                  <input
                    type="number"
                    min={10}
                    max={1000}
                    step={10}
                    value={settings.projectIndex.maxWorkspaceSymbols}
                    onChange={(event) =>
                      void patchManualSettings({
                        projectIndex: { maxWorkspaceSymbols: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.git}</h3>
                <p>{labels.gitDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.enabled}
                    onChange={(event) =>
                      void patchManualSettings({ git: { enabled: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.gitEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.autoRefresh}
                    onChange={(event) =>
                      void patchManualSettings({ git: { autoRefresh: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.gitAutoRefresh}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.refreshOnFileWatcher}
                    onChange={(event) =>
                      void patchManualSettings({
                        git: { refreshOnFileWatcher: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.gitRefreshOnFileWatcher}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.decorations}
                    onChange={(event) =>
                      void patchManualSettings({ git: { decorations: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.gitDecorations}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.graphEnabled}
                    onChange={(event) =>
                      void patchManualSettings({ git: { graphEnabled: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.gitGraphEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.graphShowRemotes}
                    onChange={(event) =>
                      void patchManualSettings({ git: { graphShowRemotes: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.gitGraphShowRemotes}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.git.graphShowTags}
                    onChange={(event) =>
                      void patchManualSettings({ git: { graphShowTags: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.gitGraphShowTags}</span>
                </label>
                <label className="settings-field">
                  <span>{labels.gitRefreshDebounce}</span>
                  <input
                    type="number"
                    min={100}
                    max={5000}
                    step={50}
                    value={settings.git.refreshDebounceMs}
                    onChange={(event) =>
                      void patchManualSettings({
                        git: { refreshDebounceMs: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
                <label className="settings-field">
                  <span>{labels.gitGraphMaxCommits}</span>
                  <input
                    type="number"
                    min={30}
                    max={1000}
                    step={30}
                    value={settings.git.graphMaxCommits}
                    onChange={(event) =>
                      void patchManualSettings({
                        git: { graphMaxCommits: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.terminal}</h3>
                <p>{labels.terminalDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.terminal.enabled}
                    onChange={(event) =>
                      void patchManualSettings({
                        terminal: { enabled: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.terminalEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.terminal.autoStart}
                    onChange={(event) =>
                      void patchManualSettings({
                        terminal: { autoStart: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.terminalAutoStart}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.terminal.fitOnResize}
                    onChange={(event) =>
                      void patchManualSettings({
                        terminal: { fitOnResize: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.terminalFitOnResize}</span>
                </label>
                <label className="settings-field">
                  <span>{labels.terminalBufferLimit}</span>
                  <input
                    type="number"
                    min={10000}
                    max={2000000}
                    step={10000}
                    value={settings.terminal.bufferLimitChars}
                    onChange={(event) =>
                      void patchManualSettings({
                        terminal: { bufferLimitChars: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.search}</h3>
                <p>{labels.searchDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.search.enabled}
                    onChange={(event) =>
                      void patchManualSettings({ search: { enabled: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.searchEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.search.preloadFilesOnWorkspaceOpen}
                    onChange={(event) =>
                      void patchManualSettings({
                        search: { preloadFilesOnWorkspaceOpen: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.searchPreloadFiles}</span>
                </label>
                <label className="settings-field">
                  <span>{labels.searchMaxFileResults}</span>
                  <input
                    type="number"
                    min={10}
                    max={5000}
                    step={10}
                    value={settings.search.maxFileResults}
                    onChange={(event) =>
                      void patchManualSettings({
                        search: { maxFileResults: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
                <label className="settings-field">
                  <span>{labels.searchMaxTextResults}</span>
                  <input
                    type="number"
                    min={10}
                    max={5000}
                    step={10}
                    value={settings.search.maxTextResults}
                    onChange={(event) =>
                      void patchManualSettings({
                        search: { maxTextResults: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.resourceMonitor}</h3>
                <p>{labels.resourceMonitorDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.resourceMonitor.enabled}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { enabled: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.resourceMonitorEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.resourceMonitor.trackIdeProcesses}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { trackIdeProcesses: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.resourceMonitorTrackIde}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.resourceMonitor.trackRunProcesses}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { trackRunProcesses: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.resourceMonitorTrackRun}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.resourceMonitor.trackDebugProcesses}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { trackDebugProcesses: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.resourceMonitorTrackDebug}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.resourceMonitor.trackTerminalProcesses}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { trackTerminalProcesses: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.resourceMonitorTrackTerminal}</span>
                </label>
                <label className="settings-field">
                  <span>{labels.resourceMonitorSamplingInterval}</span>
                  <input
                    type="number"
                    min={250}
                    max={60000}
                    step={250}
                    value={settings.resourceMonitor.samplingIntervalMs}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { samplingIntervalMs: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
                <label className="settings-field">
                  <span>{labels.resourceMonitorHistorySamples}</span>
                  <input
                    type="number"
                    min={1}
                    max={1000}
                    step={10}
                    value={settings.resourceMonitor.historySamples}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { historySamples: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
                <label className="settings-field">
                  <span>{labels.resourceMonitorWarningCpu}</span>
                  <input
                    type="number"
                    min={1}
                    max={2000}
                    step={10}
                    value={settings.resourceMonitor.warningCpuPercent}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { warningCpuPercent: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
                <label className="settings-field">
                  <span>{labels.resourceMonitorWarningMemory}</span>
                  <input
                    type="number"
                    min={16}
                    max={65536}
                    step={16}
                    value={settings.resourceMonitor.warningMemoryMb}
                    onChange={(event) =>
                      void patchManualSettings({
                        resourceMonitor: { warningMemoryMb: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.debug}</h3>
                <p>{labels.debugDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.debug.enabled}
                    onChange={(event) =>
                      void patchManualSettings({ debug: { enabled: event.currentTarget.checked } })
                    }
                  />
                  <span>{labels.debugEnabled}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.debug.artifactsPreviewEnabled}
                    onChange={(event) =>
                      void patchManualSettings({
                        debug: { artifactsPreviewEnabled: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.debugArtifactsPreview}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.debug.disassemblyEnabled}
                    onChange={(event) =>
                      void patchManualSettings({
                        debug: { disassemblyEnabled: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.debugDisassembly}</span>
                </label>
                <label className="settings-field">
                  <span>{labels.debugMaxVariableChildren}</span>
                  <input
                    type="number"
                    min={20}
                    max={2000}
                    step={20}
                    value={settings.debug.maxVariableChildren}
                    onChange={(event) =>
                      void patchManualSettings({
                        debug: { maxVariableChildren: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.output}</h3>
                <p>{labels.outputDescription}</p>
                <label className="settings-field">
                  <span>{labels.outputMaxVisibleLogBytes}</span>
                  <input
                    type="number"
                    min={10000}
                    max={5000000}
                    step={10000}
                    value={settings.output.maxVisibleLogBytes}
                    onChange={(event) =>
                      void patchManualSettings({
                        output: { maxVisibleLogBytes: Number(event.currentTarget.value) },
                      })
                    }
                  />
                </label>
              </section>

              <section className="settings-subsection">
                <h3>{labels.decorations}</h3>
                <p>{labels.decorationsDescription}</p>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.decorations.diagnostics}
                    onChange={(event) =>
                      void patchManualSettings({
                        decorations: { diagnostics: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.decorationsDiagnostics}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.decorations.gitConflicts}
                    onChange={(event) =>
                      void patchManualSettings({
                        decorations: { gitConflicts: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.decorationsGitConflicts}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.decorations.breakpoints}
                    onChange={(event) =>
                      void patchManualSettings({
                        decorations: { breakpoints: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.decorationsBreakpoints}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.decorations.executionLine}
                    onChange={(event) =>
                      void patchManualSettings({
                        decorations: { executionLine: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.decorationsExecutionLine}</span>
                </label>
                <label className="settings-check">
                  <input
                    type="checkbox"
                    checked={settings.decorations.artifactMatches}
                    onChange={(event) =>
                      void patchManualSettings({
                        decorations: { artifactMatches: event.currentTarget.checked },
                      })
                    }
                  />
                  <span>{labels.decorationsArtifactMatches}</span>
                </label>
              </section>
            </div>
          </fieldset>

          <fieldset className="settings-section">
            <legend>{labels.languageTasks}</legend>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.enabled}
                onChange={(event) => void onPatch({ lsp: { enabled: event.currentTarget.checked } })}
              />
              <span>{labels.lspEnabled}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.restartOnWorkspaceChange}
                onChange={(event) =>
                  void onPatch({ lsp: { restartOnWorkspaceChange: event.currentTarget.checked } })
                }
              />
              <span>{labels.restartLsp}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.capabilities.completion}
                onChange={(event) =>
                  void onPatch({
                    lsp: { capabilities: { completion: event.currentTarget.checked } },
                  })
                }
              />
              <span>{labels.completion}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.capabilities.formatting}
                onChange={(event) =>
                  void onPatch({
                    lsp: { capabilities: { formatting: event.currentTarget.checked } },
                  })
                }
              />
              <span>{labels.formatting}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.capabilities.signatureHelp}
                onChange={(event) =>
                  void onPatch({
                    lsp: { capabilities: { signatureHelp: event.currentTarget.checked } },
                  })
                }
              />
              <span>{labels.signatureHelp}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.capabilities.inlayHints}
                onChange={(event) =>
                  void onPatch({
                    lsp: { capabilities: { inlayHints: event.currentTarget.checked } },
                  })
                }
              />
              <span>{labels.inlayHints}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.capabilities.semanticTokens}
                onChange={(event) =>
                  void onPatch({
                    lsp: { capabilities: { semanticTokens: event.currentTarget.checked } },
                  })
                }
              />
              <span>{labels.semanticTokens}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.lsp.capabilities.workspaceSymbols}
                onChange={(event) =>
                  void onPatch({
                    lsp: { capabilities: { workspaceSymbols: event.currentTarget.checked } },
                  })
                }
              />
              <span>{labels.workspaceSymbols}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.formatter.formatOnSave}
                onChange={(event) =>
                  void onPatch({ formatter: { formatOnSave: event.currentTarget.checked } })
                }
              />
              <span>{labels.formatOnSave}</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.task.autoSaveBeforeRun}
                onChange={(event) =>
                  void onPatch({ task: { autoSaveBeforeRun: event.currentTarget.checked } })
                }
              />
              <span>{labels.autoSaveBeforeTask}</span>
            </label>
            <label className="settings-field">
              <span>{labels.defaultOutput}</span>
              <select
                value={settings.task.defaultOutputChannel}
                onChange={(event) =>
                  void onPatch({
                    task: {
                      defaultOutputChannel:
                        event.currentTarget.value as RemlIDEUserSettings["task"]["defaultOutputChannel"],
                    },
                  })
                }
              >
                <option value="check">check</option>
                <option value="build">build</option>
                <option value="run">run</option>
                <option value="system">system</option>
              </select>
            </label>
            <label className="settings-field">
              <span>{labels.logRetention}</span>
              <input
                type="number"
                min={500}
                max={50000}
                step={500}
                value={settings.task.logRetentionLines}
                onChange={(event) =>
                  void onPatch({ task: { logRetentionLines: Number(event.currentTarget.value) } })
                }
              />
            </label>
          </fieldset>

          <fieldset className="settings-section settings-section--wide">
            <legend>{labels.keybindings}</legend>
            {keybindingConflicts.length > 0 ? (
              <div className="settings-modal__error">
                {keybindingConflicts
                  .map((conflict) => `${conflict.keybinding}: ${conflict.commandIds.join(", ")}`)
                  .join(" / ")}
              </div>
            ) : null}
            <div className="keybinding-list">
              {COMMAND_DEFINITIONS.map((definition) => (
                <label className="settings-field keybinding-row" key={definition.id}>
                  <span>{commandLabel(definition.id, locale, definition.label)}</span>
                  <span className="keybinding-row__controls">
                    <input
                      type="text"
                      value={
                        capturingCommand === definition.id
                          ? labels.capturing
                          : keybindings[definition.id] ?? ""
                      }
                      placeholder={definition.defaultKeybinding ?? labels.unset}
                      onChange={(event) =>
                        void onPatch({
                          keybindings: {
                            [definition.id]: event.currentTarget.value.trim() || null,
                          },
                        })
                      }
                    />
                    <button type="button" onClick={() => setCapturingCommand(definition.id)}>
                      {labels.record}
                    </button>
                  </span>
                </label>
              ))}
            </div>
          </fieldset>
        </div>

        <footer className="settings-modal__footer">
          <button type="button" onClick={() => void onReset()}>
            {labels.reset}
          </button>
          <button type="button" onClick={onClose}>
            {labels.done}
          </button>
        </footer>
      </section>
    </div>
  );
}

function commandLabel(id: CommandId, locale: SettingsLocale, fallback: string) {
  return COMMAND_LABELS[locale][id] ?? fallback;
}

function performanceProfilePatch(
  profile: PerformanceProfile,
): DeepPartial<RemlIDEUserSettings> {
  switch (profile) {
    case "full":
      return {
        performance: { profile },
        lsp: {
          capabilities: {
            semanticTokens: true,
            inlayHints: true,
            workspaceSymbols: true,
          },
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
          graphMaxCommits: 90,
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
      };
    case "balanced":
      return {
        performance: { profile },
        lsp: {
          capabilities: {
            semanticTokens: true,
            inlayHints: true,
            workspaceSymbols: true,
          },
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
          refreshDebounceMs: 750,
          decorations: true,
          graphEnabled: true,
          graphMaxCommits: 30,
          graphShowRemotes: true,
          graphShowTags: true,
        },
        terminal: {
          enabled: true,
          autoStart: false,
          bufferLimitChars: 150_000,
          fitOnResize: true,
        },
        search: {
          enabled: true,
          preloadFilesOnWorkspaceOpen: true,
          maxFileResults: 120,
          maxTextResults: 300,
        },
        resourceMonitor: {
          enabled: true,
          trackIdeProcesses: true,
          trackRunProcesses: true,
          trackDebugProcesses: true,
          trackTerminalProcesses: true,
          samplingIntervalMs: 1500,
          historySamples: 60,
          warningCpuPercent: 200,
          warningMemoryMb: 512,
        },
        debug: {
          enabled: true,
          artifactsPreviewEnabled: true,
          disassemblyEnabled: false,
          maxVariableChildren: 120,
        },
        output: {
          maxVisibleLogBytes: 600_000,
        },
        decorations: {
          diagnostics: true,
          gitConflicts: true,
          breakpoints: true,
          executionLine: true,
          artifactMatches: true,
        },
      };
    case "light":
      return {
        performance: { profile },
        lsp: {
          capabilities: {
            semanticTokens: false,
            inlayHints: false,
            workspaceSymbols: false,
          },
        },
        projectIndex: {
          enabled: true,
          autoBuildOnWorkspaceOpen: false,
          incrementalUpdates: false,
          fallbackFullRebuild: false,
          maxWorkspaceSymbols: 80,
        },
        git: {
          enabled: true,
          autoRefresh: false,
          refreshOnFileWatcher: false,
          refreshDebounceMs: 1200,
          decorations: false,
          graphEnabled: true,
          graphMaxCommits: 30,
          graphShowRemotes: false,
          graphShowTags: false,
        },
        terminal: {
          enabled: true,
          autoStart: false,
          bufferLimitChars: 80_000,
          fitOnResize: false,
        },
        search: {
          enabled: true,
          preloadFilesOnWorkspaceOpen: false,
          maxFileResults: 80,
          maxTextResults: 150,
        },
        resourceMonitor: {
          enabled: true,
          trackIdeProcesses: false,
          trackRunProcesses: true,
          trackDebugProcesses: true,
          trackTerminalProcesses: true,
          samplingIntervalMs: 3000,
          historySamples: 30,
          warningCpuPercent: 200,
          warningMemoryMb: 512,
        },
        debug: {
          enabled: true,
          artifactsPreviewEnabled: false,
          disassemblyEnabled: false,
          maxVariableChildren: 60,
        },
        output: {
          maxVisibleLogBytes: 250_000,
        },
        decorations: {
          diagnostics: true,
          gitConflicts: false,
          breakpoints: true,
          executionLine: true,
          artifactMatches: false,
        },
      };
    case "manual":
      return { performance: { profile } };
  }
}

function formatCapturedKeybinding(event: KeyboardEvent) {
  const parts: string[] = [];
  if (event.metaKey || event.ctrlKey) {
    parts.push("Cmd/Ctrl");
  }
  if (event.altKey) {
    parts.push("Alt");
  }
  if (event.shiftKey) {
    parts.push("Shift");
  }
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  if (key === "Meta" || key === "Control" || key === "Alt" || key === "Shift") {
    return null;
  }
  parts.push(key);
  return parts.join("+");
}
