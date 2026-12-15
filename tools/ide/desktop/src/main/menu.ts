import { app, BrowserWindow, dialog, Menu, type MenuItemConstructorOptions } from "electron";
import { getCommandDefinition, type CommandId } from "../shared/commandRegistry";

export type AppCommand = CommandId;
export type TabContextCommand =
  | "open"
  | "togglePinned"
  | "close"
  | "closeOthers"
  | "closeToRight"
  | "closeSaved";

type MenuLocale = "en" | "ja";

const MENU_LABELS: Record<MenuLocale, Record<string, string>> = {
  en: {
    file: "File",
    edit: "Edit",
    view: "View",
    run: "Run",
    navigate: "Navigate",
    help: "Help",
    openFolder: "Open Folder...",
    undo: "Undo",
    redo: "Redo",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    toggleDevTools: "Toggle Developer Tools",
    about: `About ${app.name}`,
    services: "Services",
    hide: `Hide ${app.name}`,
    hideOthers: "Hide Others",
    unhide: "Show All",
    quit: `Quit ${app.name}`,
  },
  ja: {
    file: "ファイル",
    edit: "編集",
    view: "表示",
    run: "実行",
    navigate: "移動",
    help: "ヘルプ",
    openFolder: "フォルダを開く...",
    undo: "取り消す",
    redo: "やり直す",
    cut: "切り取り",
    copy: "コピー",
    paste: "貼り付け",
    toggleDevTools: "開発者ツールを切り替え",
    about: `${app.name} について`,
    services: "サービス",
    hide: `${app.name} を隠す`,
    hideOthers: "ほかを隠す",
    unhide: "すべてを表示",
    quit: `${app.name} を終了`,
  },
};

const COMMAND_MENU_LABELS: Record<MenuLocale, Partial<Record<AppCommand, string>>> = {
  en: {
    "workspace.close": "Close Folder",
    "workspace.open": "Reload Workspace",
    "editor.save": "Save",
    "settings.open": "Open Settings",
    "commandPalette.open": "Command Palette",
    "quickOpen.open": "Quick Open",
    "search.workspace": "Search in Workspace",
    "panel.problems": "Problems",
    "panel.system": "System Output",
    "layout.reset": "Reset Layout",
    "task.check": "Run Check",
    "task.buildRun": "Build / Run",
    "navigation.definition": "Go to Definition",
    "navigation.references": "Find References",
    "language.rename": "Rename Symbol",
  },
  ja: {
    "workspace.close": "フォルダを閉じる",
    "workspace.open": "ワークスペースを再読込",
    "editor.save": "保存",
    "settings.open": "設定を開く",
    "commandPalette.open": "コマンドパレット",
    "quickOpen.open": "ファイルを開く",
    "search.workspace": "ワークスペース内を検索",
    "panel.problems": "Problems パネル",
    "panel.system": "System 出力",
    "layout.reset": "レイアウトをリセット",
    "task.check": "Check を実行",
    "task.buildRun": "Build / Run を実行",
    "navigation.definition": "定義へジャンプ",
    "navigation.references": "参照を検索",
    "language.rename": "シンボル名を変更",
  },
};

const TAB_CONTEXT_LABELS: Record<MenuLocale, Record<string, string>> = {
  en: {
    open: "Open",
    pin: "Pin Tab",
    unpin: "Unpin Tab",
    close: "Close",
    closeOthers: "Close Others",
    closeToRight: "Close to the Right",
    closeSaved: "Close Saved Tabs",
  },
  ja: {
    open: "開く",
    pin: "タブをピン留め",
    unpin: "タブのピン留めを解除",
    close: "閉じる",
    closeOthers: "他のタブを閉じる",
    closeToRight: "右側のタブを閉じる",
    closeSaved: "保存済みタブを閉じる",
  },
};

export function installApplicationMenu(window: BrowserWindow) {
  Menu.setApplicationMenu(Menu.buildFromTemplate(createMenuTemplate(window)));
}

export function popupTabContextMenu(
  window: BrowserWindow,
  path: string,
  pinned: boolean,
) {
  const send = (action: TabContextCommand) => {
    window.webContents.send("tab:contextCommand", { action, path });
  };
  const locale = menuLocale();
  const labels = TAB_CONTEXT_LABELS[locale];
  Menu.buildFromTemplate([
    { label: labels.open, click: () => send("open") },
    { type: "separator" },
    { label: pinned ? labels.unpin : labels.pin, click: () => send("togglePinned") },
    { label: labels.close, click: () => send("close") },
    { label: labels.closeOthers, click: () => send("closeOthers") },
    { label: labels.closeToRight, click: () => send("closeToRight") },
    { type: "separator" },
    { label: labels.closeSaved, click: () => send("closeSaved") },
  ]).popup({ window });
}

function createMenuTemplate(window: BrowserWindow): MenuItemConstructorOptions[] {
  const locale = menuLocale();
  const template: MenuItemConstructorOptions[] = [
    {
      label: menuLabel(locale, "file"),
      submenu: [
        openFolderItem(window, locale),
        commandItem(window, "workspace.close", locale),
        commandItem(window, "workspace.open", locale),
        commandItem(window, "editor.save", locale),
        { type: "separator" },
        commandItem(window, "settings.open", locale),
        { type: "separator" },
        ...(process.platform === "darwin"
          ? []
          : [{ role: "quit", label: menuLabel(locale, "quit") } as MenuItemConstructorOptions]),
      ],
    },
    {
      label: menuLabel(locale, "edit"),
      submenu: [
        { role: "undo", label: menuLabel(locale, "undo") },
        { role: "redo", label: menuLabel(locale, "redo") },
        { type: "separator" },
        { role: "cut", label: menuLabel(locale, "cut") },
        { role: "copy", label: menuLabel(locale, "copy") },
        { role: "paste", label: menuLabel(locale, "paste") },
      ],
    },
    {
      label: menuLabel(locale, "view"),
      submenu: [
        commandItem(window, "commandPalette.open", locale),
        commandItem(window, "quickOpen.open", locale),
        commandItem(window, "search.workspace", locale),
        { type: "separator" },
        commandItem(window, "panel.problems", locale),
        commandItem(window, "panel.system", locale),
        commandItem(window, "layout.reset", locale),
        { type: "separator" },
        { role: "toggleDevTools", label: menuLabel(locale, "toggleDevTools") },
      ],
    },
    {
      label: menuLabel(locale, "run"),
      submenu: [
        commandItem(window, "task.check", locale),
        commandItem(window, "task.buildRun", locale),
      ],
    },
    {
      label: menuLabel(locale, "navigate"),
      submenu: [
        commandItem(window, "navigation.definition", locale),
        commandItem(window, "navigation.references", locale),
        commandItem(window, "language.rename", locale),
      ],
    },
    {
      label: menuLabel(locale, "help"),
      submenu: [{ role: "about", label: menuLabel(locale, "about") }],
    },
  ];
  return process.platform === "darwin" ? [macApplicationMenu(locale), ...template] : template;
}

function macApplicationMenu(locale: MenuLocale): MenuItemConstructorOptions {
  return {
    label: app.name,
    submenu: [
      { role: "about", label: menuLabel(locale, "about") },
      { type: "separator" },
      { role: "services", label: menuLabel(locale, "services") },
      { type: "separator" },
      { role: "hide", label: menuLabel(locale, "hide") },
      { role: "hideOthers", label: menuLabel(locale, "hideOthers") },
      { role: "unhide", label: menuLabel(locale, "unhide") },
      { type: "separator" },
      { role: "quit", label: menuLabel(locale, "quit") },
    ],
  };
}

function openFolderItem(window: BrowserWindow, locale: MenuLocale): MenuItemConstructorOptions {
  return {
    label: menuLabel(locale, "openFolder"),
    accelerator: "CmdOrCtrl+O",
    click: async () => {
      const result = await dialog.showOpenDialog(window, {
        properties: ["openDirectory"],
      });
      const folderPath = result.filePaths[0];
      if (!result.canceled && folderPath) {
        window.webContents.send("workspace:openFolder", folderPath);
      }
    },
  };
}

function commandItem(
  window: BrowserWindow,
  command: AppCommand,
  locale: MenuLocale,
): MenuItemConstructorOptions {
  const definition = getCommandDefinition(command);
  return {
    label: commandMenuLabel(locale, command) ?? definition?.label ?? command,
    accelerator: definition?.defaultKeybinding?.replace("Cmd/Ctrl", "CmdOrCtrl"),
    click: () => {
      window.webContents.send("app:command", command);
    },
  };
}

function menuLocale(): MenuLocale {
  return app.getLocale().toLowerCase().startsWith("ja") ? "ja" : "en";
}

function menuLabel(locale: MenuLocale, key: string) {
  return MENU_LABELS[locale][key] ?? MENU_LABELS.en[key] ?? key;
}

function commandMenuLabel(locale: MenuLocale, command: AppCommand) {
  return COMMAND_MENU_LABELS[locale][command] ?? COMMAND_MENU_LABELS.en[command];
}
