import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { BottomTab } from "../components/layout/bottomPanelTypes";
import { migrateLegacyPersistKeys } from "./persistMigration";

const SESSION_SCHEMA_VERSION = 1;

migrateLegacyPersistKeys();

type SessionState = {
  hasHydrated: boolean;
  workspaceRoot: string | null;
  openPaths: string[];
  activePath: string | null;
  recentPaths: string[];
  bottomTab: BottomTab;
  splitEditorOpen: boolean;
  secondaryActivePath: string | null;
  setWorkspaceRoot: (path: string | null) => void;
  setEditorSession: (openPaths: string[], activePath: string | null) => void;
  markRecentPath: (path: string) => void;
  setBottomTab: (tab: BottomTab) => void;
  setSplitEditorOpen: (open: boolean) => void;
  setSecondaryActivePath: (path: string | null) => void;
  setHasHydrated: (hydrated: boolean) => void;
};

function normalizeBottomTab(value: unknown): BottomTab {
  switch (value) {
    case "problems":
    case "runConfig":
    case "terminal":
    case "system":
    case "check":
    case "build":
    case "run":
      return value === "check" || value === "build" || value === "run" ? "system" : value;
    default:
      return "problems";
  }
}

export const useSessionStore = create<SessionState>()(
  persist(
    (set) => ({
      hasHydrated: false,
      workspaceRoot: null,
      openPaths: [],
      activePath: null,
      recentPaths: [],
      bottomTab: "problems",
      splitEditorOpen: false,
      secondaryActivePath: null,
      setWorkspaceRoot: (path) => set({ workspaceRoot: path }),
      setEditorSession: (openPaths, activePath) =>
        set({
          openPaths: Array.from(new Set(openPaths)),
          activePath,
        }),
      markRecentPath: (path) =>
        set((state) => ({
          recentPaths: [path, ...state.recentPaths.filter((entry) => entry !== path)].slice(0, 80),
        })),
      setBottomTab: (tab) => set({ bottomTab: tab }),
      setSplitEditorOpen: (open) => set({ splitEditorOpen: open }),
      setSecondaryActivePath: (path) => set({ secondaryActivePath: path }),
      setHasHydrated: (hydrated) => set({ hasHydrated: hydrated }),
    }),
    {
      name: "reml-ide-session",
      version: SESSION_SCHEMA_VERSION,
      partialize: (state) => ({
        workspaceRoot: state.workspaceRoot,
        openPaths: state.openPaths,
        activePath: state.activePath,
        recentPaths: state.recentPaths,
        bottomTab: state.bottomTab,
        splitEditorOpen: state.splitEditorOpen,
        secondaryActivePath: state.secondaryActivePath,
      }),
      migrate: (persistedState) => {
        const state = persistedState as Partial<SessionState> | undefined;
        return {
          workspaceRoot: state?.workspaceRoot ?? null,
          openPaths: Array.isArray(state?.openPaths) ? state.openPaths : [],
          activePath: state?.activePath ?? null,
          recentPaths: Array.isArray(state?.recentPaths) ? state.recentPaths : [],
          bottomTab: normalizeBottomTab(state?.bottomTab),
          splitEditorOpen: state?.splitEditorOpen ?? false,
          secondaryActivePath: state?.secondaryActivePath ?? null,
        };
      },
      onRehydrateStorage: () => (state) => {
        state?.setHasHydrated(true);
      },
    },
  ),
);
