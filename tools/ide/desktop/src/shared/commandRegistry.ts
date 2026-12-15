export type CommandId =
  | "workspace.open"
  | "workspace.close"
  | "editor.save"
  | "settings.open"
  | "commandPalette.open"
  | "quickOpen.open"
  | "search.workspace"
  | "task.check"
  | "task.test"
  | "task.testCompatMain"
  | "task.buildRun"
  | "task.debugBuild"
  | "debug.start"
  | "navigation.definition"
  | "navigation.back"
  | "navigation.forward"
  | "navigation.references"
  | "navigation.documentSymbols"
  | "navigation.workspaceSymbols"
  | "navigation.symbolDocs"
  | "language.rename"
  | "lsp.restart"
  | "panel.problems"
  | "panel.sourceControl"
  | "panel.debug"
  | "panel.runConfig"
  | "panel.terminal"
  | "panel.system"
  | "panel.check"
  | "panel.build"
  | "panel.run"
  | "layout.splitRight"
  | "layout.splitDown"
  | "layout.closeEditorGroup"
  | "layout.reset";

export type CommandDefinition = {
  id: CommandId;
  group: string;
  label: string;
  description: string;
  keywords: string[];
  defaultKeybinding?: string;
  palette: boolean;
};

export const COMMAND_DEFINITIONS: CommandDefinition[] = [
  {
    id: "editor.save",
    group: "Editor",
    label: "保存",
    description: "現在のアクティブファイルを保存します。",
    keywords: ["save", "document", "write"],
    defaultKeybinding: "Cmd/Ctrl+S",
    palette: true,
  },
  {
    id: "settings.open",
    group: "Settings",
    label: "Settings を開く",
    description: "User settings を開き、エディタ・LSP・タスクの設定を変更します。",
    keywords: ["settings", "preferences", "config", "editor", "lsp"],
    defaultKeybinding: "Cmd/Ctrl+,",
    palette: true,
  },
  {
    id: "task.check",
    group: "Tasks",
    label: "reml check を実行",
    description: "現在ファイルに対して check を実行します。",
    keywords: ["check", "diagnostics", "problems"],
    defaultKeybinding: "Cmd/Ctrl+Shift+B",
    palette: true,
  },
  {
    id: "task.buildRun",
    group: "Tasks",
    label: "Build / Run を実行",
    description: "ビルドから実行までを行います。",
    keywords: ["build", "run", "execute"],
    defaultKeybinding: "Cmd/Ctrl+Enter",
    palette: true,
  },
  {
    id: "task.test",
    group: "Tasks",
    label: "現在ファイルのテストを実行",
    description: "第一級テストを実行し、選択件数と結果を表示します。",
    keywords: ["test", "reml test"],
    palette: true,
  },
  {
    id: "task.testCompatMain",
    group: "Tasks",
    label: "現在ファイルの互換 main テストを実行",
    description: "互換 main を実行し、起動件数・検査件数・操作件数を表示します。",
    keywords: ["test", "compat-main"],
    palette: true,
  },
  {
    id: "task.debugBuild",
    group: "Tasks",
    label: "Debug Build を実行",
    description: "現在ファイルをデバッグ用にビルドし、成果物パスを出力します。",
    keywords: ["debug", "build", "lldb", "dap", "artifacts"],
    palette: true,
  },
  {
    id: "debug.start",
    group: "Debug",
    label: "Debug を開始",
    description: "現在ファイルを debug build し、lldb-dap でデバッグ実行を開始します。",
    keywords: ["debug", "start", "lldb", "dap", "breakpoint"],
    palette: true,
  },
  {
    id: "workspace.open",
    group: "Workspace",
    label: "ワークスペースを再読込",
    description: "現在の入力パスで workspace tree を読み直します。",
    keywords: ["workspace", "reload", "refresh", "tree"],
    palette: true,
  },
  {
    id: "workspace.close",
    group: "Workspace",
    label: "フォルダを閉じる",
    description: "現在開いている workspace folder を閉じます。",
    keywords: ["workspace", "folder", "close"],
    palette: true,
  },
  {
    id: "commandPalette.open",
    group: "Navigation",
    label: "Command Palette",
    description: "Command Palette を開きます。",
    keywords: ["command", "palette", "cmd", "shift", "p"],
    defaultKeybinding: "Cmd/Ctrl+Shift+P",
    palette: false,
  },
  {
    id: "quickOpen.open",
    group: "Navigation",
    label: "ファイルを開く",
    description: "workspace 内のファイル候補を Command Palette に表示します。",
    keywords: ["quick", "open", "file", "cmdp"],
    defaultKeybinding: "Cmd/Ctrl+P",
    palette: true,
  },
  {
    id: "search.workspace",
    group: "Search",
    label: "Workspace 文字列検索",
    description: "workspace 内のテキストを検索し、結果を Command Palette に表示します。",
    keywords: ["search", "find", "grep", "workspace"],
    defaultKeybinding: "Cmd/Ctrl+Shift+F",
    palette: true,
  },
  {
    id: "panel.problems",
    group: "Panels",
    label: "Problems パネルを表示",
    description: "診断一覧へ切り替えます。",
    keywords: ["problems", "diagnostics", "panel"],
    palette: true,
  },
  {
    id: "panel.debug",
    group: "Panels",
    label: "Debug パネルを表示",
    description: "Debug sidebar に切り替えます。",
    keywords: ["debug", "breakpoint", "stack", "variables"],
    palette: true,
  },
  {
    id: "panel.system",
    group: "Panels",
    label: "system 出力を表示",
    description: "内部ログと LSP 状態を表示します。",
    keywords: ["system", "output", "log"],
    palette: true,
  },
  {
    id: "panel.check",
    group: "Panels",
    label: "check 出力を表示",
    description: "check の結果とログへ切り替えます。",
    keywords: ["check", "output", "diagnostics"],
    palette: true,
  },
  {
    id: "panel.build",
    group: "Panels",
    label: "build 出力を表示",
    description: "build stage のログへ切り替えます。",
    keywords: ["build", "output", "stages"],
    palette: true,
  },
  {
    id: "panel.run",
    group: "Panels",
    label: "run 出力を表示",
    description: "実行結果へ切り替えます。",
    keywords: ["run", "output", "execution"],
    palette: true,
  },
  {
    id: "navigation.definition",
    group: "Navigation",
    label: "定義へジャンプ",
    description: "現在カーソル位置から定義位置へ移動します。",
    keywords: ["definition", "goto", "f12"],
    defaultKeybinding: "F12",
    palette: true,
  },
  {
    id: "navigation.back",
    group: "Navigation",
    label: "戻る",
    description: "直前の editor navigation 位置へ戻ります。",
    keywords: ["back", "navigation", "history"],
    defaultKeybinding: "Ctrl+-",
    palette: true,
  },
  {
    id: "navigation.forward",
    group: "Navigation",
    label: "進む",
    description: "戻る前の editor navigation 位置へ進みます。",
    keywords: ["forward", "navigation", "history"],
    defaultKeybinding: "Ctrl+Shift+-",
    palette: true,
  },
  {
    id: "lsp.restart",
    group: "Language",
    label: "LSP を再起動",
    description: "現在の workspace に対して LSP を再起動します。",
    keywords: ["lsp", "restart", "language"],
    palette: true,
  },
  {
    id: "navigation.documentSymbols",
    group: "Navigation",
    label: "Document Symbols を取得",
    description: "現在ファイルの documentSymbol を LSP に問い合わせます。",
    keywords: ["symbol", "outline", "document", "lsp"],
    palette: true,
  },
  {
    id: "navigation.workspaceSymbols",
    group: "Navigation",
    label: "Workspace Symbols を検索",
    description: "workspace/symbol を LSP に問い合わせ、結果を Command Palette に表示します。",
    keywords: ["symbol", "workspace", "search", "lsp"],
    palette: true,
  },
  {
    id: "navigation.symbolDocs",
    group: "Navigation",
    label: "Symbol Docs / Spec を開く",
    description: "カーソル位置のシンボルに対応する言語仕様書または参照資料を開きます。",
    keywords: ["symbol", "docs", "spec", "hover", "project index"],
    palette: true,
  },
  {
    id: "panel.sourceControl",
    group: "Panels",
    label: "Source Control パネルを表示",
    description: "Git status と diff を表示します。",
    keywords: ["git", "source", "control", "diff"],
    palette: true,
  },
  {
    id: "panel.runConfig",
    group: "Panels",
    label: "Run Configurations パネルを表示",
    description: "保存済み run configuration を表示します。",
    keywords: ["run", "configuration", "tasks"],
    palette: true,
  },
  {
    id: "panel.terminal",
    group: "Panels",
    label: "Terminal パネルを表示",
    description: "workspace root で OS shell を開きます。",
    keywords: ["terminal", "shell", "pty", "console"],
    palette: true,
  },
  {
    id: "navigation.references",
    group: "Navigation",
    label: "References を検索",
    description: "現在カーソル位置の references を LSP に問い合わせます。",
    keywords: ["references", "usage", "find", "lsp"],
    palette: true,
  },
  {
    id: "language.rename",
    group: "Language",
    label: "Symbol を rename",
    description: "現在カーソル位置の symbol rename を LSP に問い合わせ、preview 後に適用します。",
    keywords: ["rename", "symbol", "workspaceedit", "lsp"],
    defaultKeybinding: "F2",
    palette: true,
  },
  {
    id: "layout.reset",
    group: "View",
    label: "レイアウトをリセット",
    description: "Explorer / Right / Bottom のパネルサイズを初期値へ戻します。",
    keywords: ["layout", "reset", "panels"],
    palette: true,
  },
  {
    id: "layout.splitRight",
    group: "View",
    label: "エディタを右に分割",
    description: "現在のファイルを右側 editor group にも表示します。",
    keywords: ["split", "editor", "group", "right"],
    palette: true,
  },
  {
    id: "layout.splitDown",
    group: "View",
    label: "エディタを下に分割",
    description: "現在のファイルを下側 editor group にも表示します。",
    keywords: ["split", "editor", "group", "down"],
    palette: true,
  },
  {
    id: "layout.closeEditorGroup",
    group: "View",
    label: "分割エディタを閉じる",
    description: "secondary editor group を閉じます。",
    keywords: ["split", "editor", "group", "close"],
    palette: true,
  },
];

export function getCommandDefinition(id: CommandId) {
  return COMMAND_DEFINITIONS.find((definition) => definition.id === id);
}

export function commandHint(definition: CommandDefinition) {
  return definition.defaultKeybinding ?? definition.group;
}
