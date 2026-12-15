import { create } from "zustand";
import { documentOpen, documentSave } from "../electron";
import type { EditorTab, OpenDocumentResult, SaveDocumentResult } from "../types";

type EditorState = {
  tabs: EditorTab[];
  activePath: string | null;
  status: string;
  openDocument: (path: string, options?: { preview?: boolean }) => Promise<void>;
  openVirtualDocument: (path: string, title: string, content: string, options?: { preview?: boolean }) => void;
  setActivePath: (path: string) => void;
  closeTab: (path: string) => void;
  closeSavedTabs: () => void;
  closeOtherTabs: (path: string) => void;
  closeTabsToRight: (path: string) => void;
  moveTab: (path: string, direction: -1 | 1) => void;
  reorderTab: (sourcePath: string, targetPath: string, position?: "before" | "after") => void;
  togglePinnedTab: (path: string) => void;
  pinTab: (path: string) => void;
  updateActiveContent: (content: string) => void;
  saveActiveDocument: () => Promise<void>;
  replaceDocumentContent: (path: string, content: string, markSaved: boolean) => void;
  isTabDirty: (path: string) => boolean;
  removePath: (path: string) => void;
  removePathTree: (path: string) => void;
  renamePath: (oldPath: string, newPath: string) => void;
  renamePathTree: (oldPath: string, newPath: string) => void;
};

function basename(path: string) {
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/");
  return parts.length > 0 ? parts[parts.length - 1] : path;
}

export const useEditorStore = create<EditorState>((set, get) => ({
  tabs: [],
  activePath: null,
  status: "ファイル未選択",
  openDocument: async (path, options) => {
    const existing = get().tabs.find((tab) => tab.path === path);
    if (existing) {
      set({
        tabs: get().tabs.map((tab) =>
          tab.path === existing.path && !options?.preview ? { ...tab, preview: false } : tab,
        ),
        activePath: existing.path,
        status: `編集中: ${existing.path}`,
      });
      return;
    }

    set({ status: "ファイルを開いています..." });

    try {
      const result = await documentOpen(path);
      const nextTab: EditorTab = {
        path: result.path,
        title: basename(result.path),
        content: result.content,
        savedContent: result.content,
        pinned: false,
        preview: Boolean(options?.preview),
      };
      set((state) => ({
        tabs: upsertOpenedTab(state.tabs, nextTab),
        activePath: nextTab.path,
        status: `編集中: ${nextTab.path}`,
      }));
    } catch (error) {
      set({
        status: `ファイルを開けません: ${String(error)}`,
      });
    }
  },
  openVirtualDocument: (path, title, content, options) => {
    const nextTab: EditorTab = {
      path,
      title,
      content,
      savedContent: content,
      pinned: false,
      preview: Boolean(options?.preview),
    };
    set((state) => ({
      tabs: upsertOpenedTab(state.tabs, nextTab),
      activePath: nextTab.path,
      status: `編集中: ${nextTab.path}`,
    }));
  },
  setActivePath: (path) => {
    const activeTab = get().tabs.find((tab) => tab.path === path);
    set({
      activePath: path,
      status: activeTab ? `編集中: ${activeTab.path}` : "ファイル未選択",
    });
  },
  closeTab: (path) => {
    const { tabs, activePath } = get();
    const tabIndex = tabs.findIndex((tab) => tab.path === path);
    if (tabIndex === -1) {
      return;
    }

    const nextTabs = tabs.filter((tab) => tab.path !== path);
    const nextActivePath =
      activePath === path
        ? nextTabs[tabIndex]?.path ?? nextTabs[tabIndex - 1]?.path ?? null
        : activePath;
    const nextActiveTab = nextTabs.find((tab) => tab.path === nextActivePath);

    set({
      tabs: nextTabs,
      activePath: nextActivePath,
      status: nextActiveTab ? `編集中: ${nextActiveTab.path}` : "ファイル未選択",
    });
  },
  closeSavedTabs: () => {
    const { tabs, activePath } = get();
    const nextTabs = tabs.filter((tab) => tab.pinned || tab.content !== tab.savedContent);
    const nextActivePath =
      activePath && nextTabs.some((tab) => tab.path === activePath)
        ? activePath
        : nextTabs[nextTabs.length - 1]?.path ?? null;
    set({
      tabs: nextTabs,
      activePath: nextActivePath,
      status: nextActivePath ? `編集中: ${nextActivePath}` : "ファイル未選択",
    });
  },
  closeOtherTabs: (path) => {
    const { tabs } = get();
    const nextTabs = tabs.filter(
      (tab) => tab.path === path || tab.pinned || tab.content !== tab.savedContent,
    );
    const nextActiveTab = nextTabs.find((tab) => tab.path === path) ?? nextTabs[0] ?? null;
    set({
      tabs: nextTabs,
      activePath: nextActiveTab?.path ?? null,
      status: nextActiveTab ? `編集中: ${nextActiveTab.path}` : "ファイル未選択",
    });
  },
  closeTabsToRight: (path) => {
    const { tabs, activePath } = get();
    const index = tabs.findIndex((tab) => tab.path === path);
    if (index < 0) {
      return;
    }
    const nextTabs = tabs.filter(
      (tab, tabIndex) =>
        tabIndex <= index || tab.pinned || tab.content !== tab.savedContent,
    );
    const nextActivePath =
      activePath && nextTabs.some((tab) => tab.path === activePath)
        ? activePath
        : path;
    const nextActiveTab = nextTabs.find((tab) => tab.path === nextActivePath);
    set({
      tabs: nextTabs,
      activePath: nextActiveTab?.path ?? null,
      status: nextActiveTab ? `編集中: ${nextActiveTab.path}` : "ファイル未選択",
    });
  },
  moveTab: (path, direction) => {
    const tabs = [...get().tabs];
    const index = tabs.findIndex((tab) => tab.path === path);
    const nextIndex = index + direction;
    if (index < 0 || nextIndex < 0 || nextIndex >= tabs.length) {
      return;
    }
    const [tab] = tabs.splice(index, 1);
    tabs.splice(nextIndex, 0, tab);
    set({ tabs });
  },
  reorderTab: (sourcePath, targetPath, position = "before") => {
    if (sourcePath === targetPath) {
      return;
    }
    const tabs = [...get().tabs];
    const sourceIndex = tabs.findIndex((tab) => tab.path === sourcePath);
    const targetIndex = tabs.findIndex((tab) => tab.path === targetPath);
    if (sourceIndex < 0 || targetIndex < 0) {
      return;
    }
    const [tab] = tabs.splice(sourceIndex, 1);
    const insertionIndex = targetIndex + (position === "after" ? 1 : 0);
    const adjustedInsertionIndex =
      sourceIndex < insertionIndex ? insertionIndex - 1 : insertionIndex;
    tabs.splice(adjustedInsertionIndex, 0, tab);
    set({ tabs });
  },
  togglePinnedTab: (path) => {
    set((state) => ({
      tabs: state.tabs.map((tab) =>
        tab.path === path
          ? { ...tab, pinned: !tab.pinned, preview: tab.pinned ? tab.preview : false }
          : tab,
      ),
    }));
  },
  pinTab: (path) => {
    set((state) => ({
      tabs: state.tabs.map((tab) =>
        tab.path === path ? { ...tab, pinned: true, preview: false } : tab,
      ),
    }));
  },
  updateActiveContent: (content) => {
    const activePath = get().activePath;
    if (!activePath) {
      return;
    }

    set((state) => ({
      tabs: state.tabs.map((tab) =>
        tab.path === activePath ? { ...tab, content, preview: false } : tab,
      ),
    }));
  },
  saveActiveDocument: async () => {
    const activePath = get().activePath;
    const activeTab = get().tabs.find((tab) => tab.path === activePath);
    if (!activePath || !activeTab) {
      set({ status: "保存対象がありません。" });
      return;
    }

    set({ status: "保存しています..." });

    try {
      const result = await documentSave(activeTab.path, activeTab.content);
      set((state) => ({
        tabs: state.tabs.map((tab) =>
          tab.path === activeTab.path
            ? { ...tab, path: result.path, savedContent: tab.content, preview: false }
            : tab,
        ),
        activePath: result.path,
        status: `保存済み: ${result.path}`,
      }));
    } catch (error) {
      set({
        status: `保存に失敗しました: ${String(error)}`,
      });
    }
  },
  replaceDocumentContent: (path, content, markSaved) => {
    set((state) => ({
      tabs: state.tabs.map((tab) =>
        tab.path === path
          ? {
              ...tab,
              content,
              savedContent: markSaved ? content : tab.savedContent,
            }
          : tab,
      ),
      status:
        state.activePath === path
          ? markSaved
            ? `保存済み: ${path}`
            : `編集中: ${path}`
          : state.status,
    }));
  },
  isTabDirty: (path) => {
    const tab = get().tabs.find((item) => item.path === path);
    return Boolean(tab && tab.content !== tab.savedContent);
  },
  removePath: (path) => {
    set((state) => removeTabs(state, (tabPath) => tabPath === path));
  },
  removePathTree: (path) => {
    set((state) => removeTabs(state, (tabPath) => isSamePathOrChild(tabPath, path)));
  },
  renamePath: (oldPath, newPath) => {
    set((state) => renameTabs(state, oldPath, newPath, false));
  },
  renamePathTree: (oldPath, newPath) => {
    set((state) => renameTabs(state, oldPath, newPath, true));
  },
}));

function removeTabs(
  state: Pick<EditorState, "tabs" | "activePath">,
  predicate: (path: string) => boolean,
) {
  const nextTabs = state.tabs.filter((tab) => !predicate(tab.path));
  const activeRemoved = state.activePath ? predicate(state.activePath) : false;
  const nextActivePath = activeRemoved
    ? nextTabs[nextTabs.length - 1]?.path ?? null
    : state.activePath;
  const nextActiveTab = nextTabs.find((tab) => tab.path === nextActivePath);

  return {
    tabs: nextTabs,
    activePath: nextActivePath,
    status: nextActiveTab ? `編集中: ${nextActiveTab.path}` : "ファイル未選択",
  };
}

function insertOrReplacePreviewTab(tabs: EditorTab[], nextTab: EditorTab) {
  if (!nextTab.preview) {
    return [...tabs, nextTab];
  }
  const previewIndex = tabs.findIndex(
    (tab) => tab.preview && !tab.pinned && tab.content === tab.savedContent,
  );
  if (previewIndex < 0) {
    return [...tabs, nextTab];
  }
  return tabs.map((tab, index) => (index === previewIndex ? nextTab : tab));
}

function upsertOpenedTab(tabs: EditorTab[], nextTab: EditorTab) {
  const existing = tabs.find((tab) => tab.path === nextTab.path);
  if (!existing) {
    return insertOrReplacePreviewTab(tabs, nextTab);
  }
  return tabs.map((tab) =>
    tab.path === nextTab.path
      ? {
          ...tab,
          title: nextTab.title,
          content: tab.content === tab.savedContent ? nextTab.content : tab.content,
          savedContent:
            tab.content === tab.savedContent ? nextTab.savedContent : tab.savedContent,
          preview: nextTab.preview ? tab.preview : false,
        }
      : tab,
  );
}

function renameTabs(
  state: Pick<EditorState, "tabs" | "activePath">,
  oldPath: string,
  newPath: string,
  recursive: boolean,
) {
  const nextTabs = state.tabs.map((tab) => {
    if (!matchesRenameTarget(tab.path, oldPath, recursive)) {
      return tab;
    }

    const nextPath = recursive
      ? `${newPath}${tab.path.slice(oldPath.length)}`
      : newPath;
    return {
      ...tab,
      path: nextPath,
      title: basename(nextPath),
    };
  });

  const nextActivePath =
    state.activePath && matchesRenameTarget(state.activePath, oldPath, recursive)
      ? recursive
        ? `${newPath}${state.activePath.slice(oldPath.length)}`
        : newPath
      : state.activePath;
  const nextActiveTab = nextTabs.find((tab) => tab.path === nextActivePath);

  return {
    tabs: nextTabs,
    activePath: nextActivePath,
    status: nextActiveTab ? `編集中: ${nextActiveTab.path}` : "ファイル未選択",
  };
}

function matchesRenameTarget(path: string, target: string, recursive: boolean) {
  return recursive ? isSamePathOrChild(path, target) : path === target;
}

function isSamePathOrChild(path: string, prefix: string) {
  return path === prefix || path.startsWith(`${prefix}/`);
}
