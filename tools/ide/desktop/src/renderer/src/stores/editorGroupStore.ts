import { create } from "zustand";
import { persist } from "zustand/middleware";
import { migrateLegacyPersistKeys } from "./persistMigration";

const EDITOR_GROUP_SCHEMA_VERSION = 2;

migrateLegacyPersistKeys();

export type EditorGroupLayoutDirection = "right" | "down";

export type EditorGroup = {
  id: string;
  activePath: string | null;
};

export const PRIMARY_GROUP_ID = "primary";
export const SECONDARY_GROUP_ID = "secondary";

function defaultGroups(secondaryActivePath: string | null = null): EditorGroup[] {
  return [
    { id: PRIMARY_GROUP_ID, activePath: null },
    { id: SECONDARY_GROUP_ID, activePath: secondaryActivePath },
  ];
}

type EditorGroupState = {
  splitEditorOpen: boolean;
  splitDirection: EditorGroupLayoutDirection;
  secondaryActivePath: string | null;
  groups: EditorGroup[];
  activeGroupId: string;
  setSplitEditorOpen: (open: boolean) => void;
  openSplitEditor: (direction: EditorGroupLayoutDirection, fallbackPath: string | null) => void;
  closeSplitEditor: () => void;
  toggleSplitEditor: (direction: EditorGroupLayoutDirection, fallbackPath: string | null) => void;
  setSecondaryActivePath: (path: string | null) => void;
  setActiveGroupId: (groupId: string) => void;
  setGroupActivePath: (groupId: string, path: string | null) => void;
  addEditorGroup: (fallbackPath: string | null) => string;
  removeEditorGroup: (groupId: string) => void;
};

export const useEditorGroupStore = create<EditorGroupState>()(
  persist(
    (set) => ({
      splitEditorOpen: false,
      splitDirection: "right",
      secondaryActivePath: null,
      groups: defaultGroups(),
      activeGroupId: PRIMARY_GROUP_ID,
      setSplitEditorOpen: (open) => set({ splitEditorOpen: open }),
      openSplitEditor: (direction, fallbackPath) =>
        set((state) => ({
          splitEditorOpen: true,
          splitDirection: direction,
          secondaryActivePath: state.secondaryActivePath ?? fallbackPath,
          groups: state.groups.map((group) =>
            group.id === SECONDARY_GROUP_ID
              ? { ...group, activePath: group.activePath ?? state.secondaryActivePath ?? fallbackPath }
              : group,
          ),
          activeGroupId: SECONDARY_GROUP_ID,
        })),
      closeSplitEditor: () =>
        set({
          splitEditorOpen: false,
          activeGroupId: PRIMARY_GROUP_ID,
        }),
      toggleSplitEditor: (direction, fallbackPath) =>
        set((state) => ({
          splitEditorOpen: state.splitDirection === direction ? !state.splitEditorOpen : true,
          splitDirection: direction,
          secondaryActivePath: state.secondaryActivePath ?? fallbackPath,
          groups: state.groups.map((group) =>
            group.id === SECONDARY_GROUP_ID
              ? { ...group, activePath: group.activePath ?? state.secondaryActivePath ?? fallbackPath }
              : group,
          ),
          activeGroupId:
            state.splitDirection === direction && state.splitEditorOpen
              ? PRIMARY_GROUP_ID
              : SECONDARY_GROUP_ID,
        })),
      setSecondaryActivePath: (path) =>
        set((state) => ({
          secondaryActivePath: path,
          groups: state.groups.map((group) =>
            group.id === SECONDARY_GROUP_ID ? { ...group, activePath: path } : group,
          ),
          activeGroupId: SECONDARY_GROUP_ID,
        })),
      setActiveGroupId: (groupId) => set({ activeGroupId: groupId }),
      setGroupActivePath: (groupId, path) =>
        set((state) => ({
          groups: state.groups.map((group) =>
            group.id === groupId ? { ...group, activePath: path } : group,
          ),
          secondaryActivePath:
            groupId === SECONDARY_GROUP_ID ? path : state.secondaryActivePath,
          activeGroupId: groupId,
        })),
      addEditorGroup: (fallbackPath) => {
        const groupId = `group-${Date.now().toString(36)}`;
        set((state) => ({
          groups: [...state.groups, { id: groupId, activePath: fallbackPath }],
          activeGroupId: groupId,
          splitEditorOpen: true,
        }));
        return groupId;
      },
      removeEditorGroup: (groupId) =>
        set((state) => {
          if (groupId === PRIMARY_GROUP_ID) {
            return {};
          }
          const groups = state.groups.filter((group) => group.id !== groupId);
          return {
            groups: groups.length > 0 ? groups : defaultGroups(),
            secondaryActivePath:
              groupId === SECONDARY_GROUP_ID ? null : state.secondaryActivePath,
            activeGroupId:
              state.activeGroupId === groupId ? PRIMARY_GROUP_ID : state.activeGroupId,
            splitEditorOpen:
              groupId === SECONDARY_GROUP_ID ? false : state.splitEditorOpen,
          };
        }),
    }),
    {
      name: "reml-ide-editor-groups",
      version: EDITOR_GROUP_SCHEMA_VERSION,
      migrate: (persistedState) => {
        const state = persistedState as Partial<EditorGroupState> | undefined;
        const secondaryActivePath = state?.secondaryActivePath ?? null;
        return {
          splitEditorOpen: state?.splitEditorOpen ?? false,
          splitDirection: state?.splitDirection ?? "right",
          secondaryActivePath,
          groups:
            Array.isArray(state?.groups) && state.groups.length > 0
              ? state.groups
              : defaultGroups(secondaryActivePath),
          activeGroupId: state?.activeGroupId ?? PRIMARY_GROUP_ID,
        };
      },
    },
  ),
);
