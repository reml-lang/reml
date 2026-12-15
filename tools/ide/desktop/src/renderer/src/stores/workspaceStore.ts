import { create } from "zustand";
import { workspaceListTree, workspaceOpen } from "../electron";
import type { WorkspaceSelection, WorkspaceTreeNode } from "../types";

export const INITIAL_WORKSPACE_PATH =
  new URLSearchParams(window.location.search).get("workspace") ?? "";

type WorkspaceState = {
  inputPath: string;
  rootPath: string | null;
  tree: WorkspaceTreeNode[];
  status: string;
  setInputPath: (value: string) => void;
  reloadTree: () => Promise<void>;
  openWorkspace: (path?: string) => Promise<void>;
  closeWorkspace: () => void;
};

export const useWorkspaceStore = create<WorkspaceState>((set, get) => ({
  inputPath: INITIAL_WORKSPACE_PATH,
  rootPath: null,
  tree: [],
  status: "ワークスペース未選択",
  setInputPath: (value) => {
    set({ inputPath: value });
  },
  reloadTree: async () => {
    const rootPath = get().rootPath;
    if (!rootPath) {
      set({ tree: [] });
      return;
    }

    const tree = await workspaceListTree(rootPath);
    set({ tree });
  },
  openWorkspace: async (path) => {
    const candidate = (path ?? get().inputPath).trim();
    if (!candidate) {
      set({ status: "ワークスペースのパスが空です。" });
      return;
    }

    set({ status: "ワークスペースを開いています..." });

    try {
      const workspace = await workspaceOpen(candidate);
      const tree = await workspaceListTree(workspace.rootPath);
      set({
        inputPath: workspace.rootPath,
        rootPath: workspace.rootPath,
        tree,
        status: `ワークスペース: ${workspace.rootPath}`,
      });
    } catch (error) {
      set({
        status: `ワークスペースを開けません: ${String(error)}`,
      });
    }
  },
  closeWorkspace: () => {
    set({
      inputPath: "",
      rootPath: null,
      tree: [],
      status: "ワークスペース未選択",
    });
  },
}));
